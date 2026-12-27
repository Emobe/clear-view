//! The range guard (ADR 0031, 0037): may the text of a range be read, or could some of it be a password
//! field's? One guard for the hover and the reader thread, run before every `GetText`, on the
//! thread that calls it. The rules are in rules.rs.
//!
//! The range is split into its last character and the rest. A line break at the end otherwise makes
//! the whole page the enclosing element, and the field before it goes unseen (B-013). Then:
//! the elements around both parts must say `IsPassword` false, and no password field under the
//! rest's enclosing element may overlap the range. A range of one character has no rest: its last
//! character's enclosing element is searched instead, because its two ends can lie on either side of
//! a one-character field (B-014).

use windows::{
    Win32::UI::Accessibility::{
        IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement, IUIAutomationTextPattern,
        IUIAutomationTextRange, IUIAutomationTextRange3, IUIAutomationTreeWalker, TextPatternRangeEndpoint,
        TextPatternRangeEndpoint_End as END, TextPatternRangeEndpoint_Start as START, TextUnit_Character,
        TreeScope_Descendants,
    },
    core::Interface,
};

use crate::hover::read::{Failed, cached_password, runtime_id, timed, timed_opt};

// The path is spelled out so that `text_probe` can take this file by `#[path]` too.
#[path = "range_guard/rules.rs"]
pub(crate) mod rules;

use rules::{Chain, RANGE_FIELDS_MAX, RangeFacts, chain_join, overlaps};

type Outcome<T> = Result<T, Failed>;

/// What the guard asks UI Automation with: the calling thread's own objects.
pub(crate) struct Tools<'a> {
    pub(crate) walker: &'a IUIAutomationTreeWalker,
    /// Must cache `IsPassword` and the runtime id.
    pub(crate) request: &'a IUIAutomationCacheRequest,
    /// `IsPassword == true`.
    pub(crate) password_condition: &'a IUIAutomationCondition,
    /// The most control-view parents looked at on the way up to the Text element.
    pub(crate) walk: usize,
}

/// The Text element the range belongs to. Its own `IsPassword` is for the caller to check.
pub(crate) struct TextElement<'a> {
    pub(crate) pattern: &'a IUIAutomationTextPattern,
    pub(crate) id: Option<&'a [i32]>,
    /// The elements already walked through on the way up to it, it not included. May be empty.
    pub(crate) path: &'a [PathEntry],
}

/// One element on the way up to the Text element.
pub(crate) struct PathEntry {
    pub(crate) id: Option<Vec<i32>>,
    pub(crate) element: IUIAutomationElement,
}

/// What the guard looked at: the facts it is decided on, and the elements behind them, in the
/// facts' order.
#[derive(Default)]
pub(crate) struct Guard {
    pub(crate) facts: RangeFacts,
    pub(crate) last: Vec<IUIAutomationElement>,
    pub(crate) body: Vec<IUIAutomationElement>,
    /// The password fields that overlap the range; at most one, as the first ends the search.
    pub(crate) fields: Vec<IUIAutomationElement>,
}

/// Looks at `range`; `rules::range_allowed` on the facts then says whether its text may be read.
/// Whatever can't be read leaves the facts refusing. Only a timeout is a failure.
pub(crate) fn guard(tools: &Tools, holder: &TextElement, range: &IUIAutomationTextRange) -> Outcome<Guard> {
    let mut guard = Guard::default();
    let Some((last, body)) = soft(split(range))? else { return Ok(guard) };

    let walked = walk_up(tools, holder, &last)?;
    let mut clean = walked.chain.clean();
    let mut enclosing = walked.enclosing;
    guard.facts.last = walked.chain;
    guard.last = walked.elements;
    if let Some(body) = body {
        let walked = walk_up(tools, holder, &body)?;
        clean = walked.chain.clean();
        enclosing = walked.enclosing;
        guard.facts.body = Some(walked.chain);
        guard.body = walked.elements;
    }
    if clean && let Some(enclosing) = enclosing {
        // A failure leaves `searched` false, which refuses.
        soft(search(tools, holder, range, &enclosing, &mut guard))?;
    }
    Ok(guard)
}

/// `None` for a failure that is not a timeout.
fn soft<T>(result: Outcome<T>) -> Outcome<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Failed { hung: false }) => Ok(None),
        Err(hung) => Err(hung),
    }
}

/// The range's last character, and the range without it. With nothing left without it, the whole
/// range and `None`.
fn split(range: &IUIAutomationTextRange) -> Outcome<(IUIAutomationTextRange, Option<IUIAutomationTextRange>)> {
    let body = timed(|| unsafe { range.Clone() })?;
    let moved = timed(|| unsafe { body.MoveEndpointByUnit(END, TextUnit_Character, -1) })?;
    let last = timed(|| unsafe { range.Clone() })?;
    if moved == 0 || order(&body, END, &body, START)? <= 0 {
        return Ok((last, None));
    }
    timed(|| unsafe { last.MoveEndpointByRange(START, &body, END) })?;
    Ok((last, Some(body)))
}

/// A walk from a range's enclosing element up to the Text element.
#[derive(Default)]
struct Walked {
    enclosing: Option<IUIAutomationElement>,
    chain: Chain,
    elements: Vec<IUIAutomationElement>,
}

impl Walked {
    fn push(&mut self, element: IUIAutomationElement) {
        self.chain.passwords.push(cached_password(&element));
        self.elements.push(element);
    }
}

/// Not `reached` when the range can't be cast, when an element or a runtime id can't be read, and
/// when the root or the walk's end comes before the Text element.
fn walk_up(tools: &Tools, holder: &TextElement, range: &IUIAutomationTextRange) -> Outcome<Walked> {
    let mut walked = Walked::default();
    let Ok(range) = range.cast::<IUIAutomationTextRange3>() else { return Ok(walked) };
    let enclosing = soft(timed_opt(|| unsafe { range.GetEnclosingElementBuildCache(tools.request) }))?;
    let Some(mut current) = enclosing.flatten() else { return Ok(walked) };
    walked.enclosing = Some(current.clone());
    loop {
        let Some(id) = runtime_id(&current) else { return Ok(walked) };
        if holder.id == Some(id.as_slice()) {
            break;
        }
        if let Some(i) = chain_join(holder.path.iter().map(|entry| entry.id.as_deref()), &id) {
            for entry in &holder.path[i..] {
                walked.push(entry.element.clone());
            }
            break;
        }
        walked.push(current.clone());
        if walked.elements.len() > tools.walk {
            return Ok(walked);
        }
        let parent = soft(timed_opt(|| unsafe {
            tools.walker.GetParentElementBuildCache(&current, tools.request)
        }))?;
        let Some(parent) = parent.flatten() else { return Ok(walked) };
        current = parent;
    }
    walked.chain.reached = true;
    Ok(walked)
}

/// The password fields under `enclosing`, each compared with the whole `range`, up to the first
/// that overlaps it.
fn search(
    tools: &Tools,
    holder: &TextElement,
    range: &IUIAutomationTextRange,
    enclosing: &IUIAutomationElement,
    guard: &mut Guard,
) -> Outcome<()> {
    let found = timed_opt(|| unsafe {
        enclosing.FindAllBuildCache(TreeScope_Descendants, tools.password_condition, tools.request)
    })?;
    // No list: no fields.
    if let Some(found) = found {
        let count = timed(|| unsafe { found.Length() })?.max(0) as usize;
        guard.facts.too_many = count > RANGE_FIELDS_MAX;
        if !guard.facts.too_many {
            for i in 0..count {
                let field = timed(|| unsafe { found.GetElement(i as i32) })?;
                // One that can't be compared counts as an overlap.
                let overlap = soft(field_overlaps(holder.pattern, &field, range))?.unwrap_or(true);
                guard.facts.fields.push(overlap);
                if overlap {
                    guard.fields.push(field);
                    break;
                }
            }
        }
    }
    guard.facts.searched = true;
    Ok(())
}

fn field_overlaps(
    pattern: &IUIAutomationTextPattern,
    field: &IUIAutomationElement,
    range: &IUIAutomationTextRange,
) -> Outcome<bool> {
    let field = timed(|| unsafe { pattern.RangeFromChild(field) })?;
    Ok(overlaps(
        order(&field, START, range, END)?,
        order(&field, END, range, START)?,
        order(&field, START, range, START)?,
    ))
}

/// Below 0 when `a`'s endpoint is earlier in the text than `b`'s, 0 when the same.
fn order(
    a: &IUIAutomationTextRange,
    a_end: TextPatternRangeEndpoint,
    b: &IUIAutomationTextRange,
    b_end: TextPatternRangeEndpoint,
) -> Outcome<i32> {
    timed(|| unsafe { a.CompareEndpoints(a_end, b, b_end) })
}
