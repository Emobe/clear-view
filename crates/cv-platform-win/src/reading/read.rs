//! The reader thread's UI Automation calls (ADR 0028): the document that has focus, where reading
//! starts, and the text a chunk at a time. The rules are in map.rs; what is said and when is
//! cv-core's `reading::Session`.
//!
//! [`guarded_text`] is the only place that calls `GetText`, and only after the range guard
//! (ADR 0024) allowed the range. Nothing here moves the app's caret or selection.

use cv_core::reading::{ChunkEnd, clean, sentence_start};
use windows::{
    Win32::{
        Foundation::POINT,
        UI::{
            Accessibility::{
                IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement,
                IUIAutomationTextPattern, IUIAutomationTextPattern2, IUIAutomationTextRange,
                IUIAutomationTextRange3, IUIAutomationTreeWalker, TextPatternRangeEndpoint,
                TextPatternRangeEndpoint_End as END, TextPatternRangeEndpoint_Start as START, TextUnit,
                TextUnit_Character, TextUnit_Line, TextUnit_Paragraph, TreeScope_Descendants,
                UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
                UIA_EditControlTypeId, UIA_IsPasswordPropertyId, UIA_ProcessIdPropertyId,
                UIA_RuntimeIdPropertyId, UIA_TextPattern2Id, UIA_TextPatternId,
            },
            WindowsAndMessaging::GetPhysicalCursorPos,
        },
    },
    core::{BOOL, Interface, Result},
};

use super::map::{
    self, CHUNK_LINES, READ_CHILDREN_MAX, READ_CHUNK_MAX, READ_WALK, START_ORDER, Seen, StartAt, Take, utf16_head,
    utf16_len,
};
use crate::hover::{
    map::RangeFacts,
    read::{Failed, cached_password, runtime_id, timed, timed_opt},
};

type Range = IUIAutomationTextRange;
type Outcome<T> = std::result::Result<T, Failed>;

/// A failure that is not a timeout means "there is none".
fn soft<T>(result: Outcome<Option<T>>) -> Outcome<Option<T>> {
    match result {
        Err(Failed { hung: false }) => Ok(None),
        other => other,
    }
}

/// The UI Automation object, the one cache request every element read uses, the control-view
/// walker, and the range guard's `IsPassword == true` condition.
pub(super) struct Reader {
    uia: IUIAutomation,
    request: IUIAutomationCacheRequest,
    walker: IUIAutomationTreeWalker,
    password_condition: IUIAutomationCondition,
}

/// The Edit or Document that is read.
pub(super) struct Holder {
    element: IUIAutomationElement,
    pattern: IUIAutomationTextPattern,
    id: Option<Vec<i32>>,
    document: Range,
    pub(super) pid: u32,
}

impl Holder {
    /// The same element, by runtime id. One that can't be read is never the same.
    pub(super) fn same(&self, other: &Holder) -> bool {
        self.id.is_some() && self.id == other.id
    }
}

/// What has the focus.
pub(super) enum Found {
    Holder(Holder),
    /// No Edit or Document with a Text pattern.
    Nothing,
    /// A password field is on the way, or one that can't be told from it.
    Password,
}

/// One chunk of the document.
pub(super) struct Chunk {
    /// How it was made, for the log.
    pub(super) how: &'static str,
    /// `None` when the guard refused it.
    pub(super) text: Option<String>,
    pub(super) end: ChunkEnd,
    /// Where the next one starts.
    pub(super) next: Range,
    /// The next one does not follow on from the end of `text`.
    pub(super) gap: bool,
    pub(super) seen: Seen,
}

/// Where reading is in the document.
pub(super) struct Position {
    pub(super) at: Range,
    /// While set, `at` is in a refused paragraph, which is read line by line up to its end.
    lines_until: Option<Range>,
}

impl Position {
    pub(super) fn new(at: Range) -> Self {
        Self { at, lines_until: None }
    }
}

impl Reader {
    pub(super) fn new(uia: IUIAutomation) -> Result<Self> {
        let request = unsafe { uia.CreateCacheRequest() }?;
        for property in [
            UIA_ControlTypePropertyId,
            UIA_ProcessIdPropertyId,
            UIA_IsPasswordPropertyId,
            UIA_RuntimeIdPropertyId,
            UIA_BoundingRectanglePropertyId,
        ] {
            unsafe { request.AddProperty(property) }?;
        }
        for pattern in [UIA_TextPatternId, UIA_TextPattern2Id] {
            unsafe { request.AddPattern(pattern) }?;
        }
        let walker = unsafe { uia.ControlViewWalker() }?;
        let password_condition = unsafe { uia.CreatePropertyCondition(UIA_IsPasswordPropertyId, &true.into()) }?;
        Ok(Self { uia, request, walker, password_condition })
    }

    fn parent(&self, element: &IUIAutomationElement) -> Outcome<Option<IUIAutomationElement>> {
        timed_opt(|| unsafe { self.walker.GetParentElementBuildCache(element, &self.request) })
    }

    /// The focused element, else the nearest of its control-view parents, that is an Edit or a
    /// Document with a Text pattern.
    pub(super) fn find(&self) -> Outcome<Found> {
        let focused = timed_opt(|| unsafe { self.uia.GetFocusedElementBuildCache(&self.request) })?;
        let Some(mut current) = focused else { return Ok(Found::Nothing) };
        let mut passwords = Vec::new();
        for step in 0..=READ_WALK {
            passwords.push(cached_password(&current));
            let kind = unsafe { current.CachedControlType() }.ok();
            let pattern = unsafe { current.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
            if (kind == Some(UIA_EditControlTypeId) || kind == Some(UIA_DocumentControlTypeId))
                && let Ok(pattern) = pattern
            {
                // Before the pattern is asked for anything.
                if !map::path_allowed(&passwords) {
                    return Ok(Found::Password);
                }
                let document = timed(|| unsafe { pattern.DocumentRange() })?;
                let id = runtime_id(&current);
                let pid = unsafe { current.CachedProcessId() }.map_or(0, |pid| pid as u32);
                return Ok(Found::Holder(Holder { element: current, pattern, id, document, pid }));
            }
            if step == READ_WALK {
                break;
            }
            let Some(parent) = self.parent(&current)? else { break };
            current = parent;
        }
        // A password field with no text to read at all still says what it is.
        Ok(if passwords.first() == Some(&Some(true)) { Found::Password } else { Found::Nothing })
    }

    /// Where reading starts: the beginning of the sentence at the first start point there is.
    pub(super) fn start(&self, holder: &Holder) -> Outcome<(StartAt, Range)> {
        for from in START_ORDER {
            let point = match from {
                StartAt::Caret => caret(holder)?,
                StartAt::Pointer => soft(at_pointer(holder))?,
                StartAt::Visible => soft(first_visible(holder))?,
                StartAt::Document => Some(collapsed(&holder.document, START)?),
            };
            if let Some(point) = point {
                return Ok((from, self.sentence_at(holder, &point)?));
            }
        }
        // `START_ORDER` ends with the document, which always gives a point.
        Err(Failed { hung: false })
    }

    /// The beginning of the sentence holding `point`. The text around it is read from the start of
    /// its paragraph, or from 8 lines back in a long one. The point itself when that text may not
    /// be read, and the start of its line when Characters and the text do not match.
    fn sentence_at(&self, holder: &Holder, point: &Range) -> Outcome<Range> {
        let paragraph = expanded(point, TextUnit_Paragraph)?;
        if order(&paragraph, START, point, START)? > 0 {
            return collapsed(point, START);
        }
        let mut from = collapsed(&paragraph, START)?;
        let mut before = self.text_between(holder, &from, point)?;
        if before.as_deref().is_some_and(|t| utf16_len(t) > READ_CHUNK_MAX) {
            let back = collapsed(point, START)?;
            timed(|| unsafe { back.MoveEndpointByUnit(START, TextUnit_Line, -CHUNK_LINES) })?;
            if order(&back, START, &paragraph, START)? > 0 {
                from = collapsed(&back, START)?;
            }
            before = self.text_between(holder, &from, point)?;
        }
        let Some(before) = before else { return collapsed(point, START) };
        let at = utf16_len(&before);
        if at > READ_CHUNK_MAX {
            return line_start(point);
        }
        let Some(around) = self.text_between(holder, &from, &collapsed(&paragraph, END)?)? else {
            return collapsed(point, START);
        };
        let sentence = sentence_start(&clean(&around), at);
        if sentence == at {
            return collapsed(point, START);
        }
        match self.forward(holder, &from, utf16_head(&around, sentence))? {
            Some(start) => Ok(start),
            None => line_start(point),
        }
    }

    fn text_between(&self, holder: &Holder, from: &Range, to: &Range) -> Outcome<Option<String>> {
        let range = collapsed(from, START)?;
        set_end(&range, to, START)?;
        Ok(self.guarded_text(holder, &range)?.0)
    }

    /// The place right after `text`, which starts at `from`: moved there by Characters, one for
    /// each UTF-16 unit, and checked. `None` when the app's text there is not `text`.
    pub(super) fn forward(&self, holder: &Holder, from: &Range, text: &str) -> Outcome<Option<Range>> {
        let range = collapsed(from, START)?;
        if text.is_empty() {
            return Ok(Some(range));
        }
        let units = utf16_len(text) as i32;
        timed(|| unsafe { range.MoveEndpointByUnit(END, TextUnit_Character, units) })?;
        if self.guarded_text(holder, &range)?.0.as_deref() != Some(text) {
            return Ok(None);
        }
        Ok(Some(collapsed(&range, END)?))
    }

    /// The next chunk, or `None` at the document's end. The caller moves `position.at` on to
    /// `next`; a failure that is not a timeout is also what a place that does not advance gives.
    pub(super) fn chunk(&self, holder: &Holder, position: &mut Position) -> Outcome<Option<Chunk>> {
        if order(&position.at, START, &holder.document, END)? >= 0 {
            return Ok(None);
        }
        let chunk = self.make_chunk(holder, position)?;
        if order(&chunk.next, START, &position.at, START)? <= 0 {
            return Err(Failed { hung: false });
        }
        Ok(Some(chunk))
    }

    fn make_chunk(&self, holder: &Holder, position: &mut Position) -> Outcome<Chunk> {
        let at = position.at.clone();
        if let Some(until) = &position.lines_until
            && order(&at, START, until, END)? >= 0
        {
            position.lines_until = None;
        }
        if position.lines_until.is_none() {
            let paragraph = to_end_of(&at, &expanded(&at, TextUnit_Paragraph)?)?;
            if let Some(chunk) = self.paragraph_chunk(holder, &at, &paragraph)? {
                return Ok(chunk);
            }
            // Refused: the position stays, and the paragraph is read line by line.
            position.lines_until = Some(paragraph);
        }
        let until = position.lines_until.as_ref().ok_or(Failed { hung: false })?;
        let line = to_end_of(&at, &expanded(&at, TextUnit_Line)?)?;
        clamp_end(&line, until)?;
        let (text, seen) = self.guarded_text(holder, &line)?;
        let (text, gap) = match text {
            // A line this long is cut; what is left of it is not read.
            Some(text) if utf16_len(&text) > READ_CHUNK_MAX => (Some(map::chunk_cut(&text).to_string()), true),
            text => (text, false),
        };
        Self::made("line", text, holder, &line, until, gap, seen)
    }

    /// A chunk of a paragraph's rest; `None` when the guard refused it.
    fn paragraph_chunk(&self, holder: &Holder, at: &Range, paragraph: &Range) -> Outcome<Option<Chunk>> {
        let (Some(text), seen) = self.guarded_text(holder, paragraph)? else { return Ok(None) };
        let units = utf16_len(&text);
        if map::take(units, None) == Take::Paragraph {
            return Self::made("paragraph", Some(text), holder, paragraph, paragraph, false, seen).map(Some);
        }

        let lines = collapsed(at, START)?;
        timed(|| unsafe { lines.MoveEndpointByUnit(END, TextUnit_Line, CHUNK_LINES) })?;
        clamp_end(&lines, paragraph)?;
        let (Some(text), seen) = self.guarded_text(holder, &lines)? else { return Ok(None) };
        if map::take(units, Some(utf16_len(&text))) == Take::Lines {
            return Self::made("lines", Some(text), holder, &lines, paragraph, false, seen).map(Some);
        }

        let kept = map::chunk_cut(&text);
        if let Some(next) = self.forward(holder, at, kept)? {
            let text = Some(kept.to_string());
            return Ok(Some(Chunk { how: "cut", text, end: ChunkEnd::Inside, next, gap: false, seen }));
        }
        // Characters and the text do not match: one line instead, and on from the next.
        let line = to_end_of(at, &expanded(at, TextUnit_Line)?)?;
        clamp_end(&line, paragraph)?;
        let (Some(text), seen) = self.guarded_text(holder, &line)? else { return Ok(None) };
        let gap = utf16_len(&text) > READ_CHUNK_MAX;
        let text = if gap { map::chunk_cut(&text).to_string() } else { text };
        Self::made("line", Some(text), holder, &line, paragraph, gap, seen).map(Some)
    }

    /// The chunk that `range` covers, in a paragraph that ends where `paragraph` does.
    fn made(
        how: &'static str,
        text: Option<String>,
        holder: &Holder,
        range: &Range,
        paragraph: &Range,
        gap: bool,
        seen: Seen,
    ) -> Outcome<Chunk> {
        let end = map::chunk_end(
            order(range, END, &holder.document, END)? >= 0,
            order(range, END, paragraph, END)? >= 0,
        );
        Ok(Chunk { how, text, end, next: collapsed(range, END)?, gap, seen })
    }

    /// The range's text, at most one unit more than `READ_CHUNK_MAX`, so that more can be told.
    /// `None` when the guard refuses it. The only call of `GetText` on this thread.
    fn guarded_text(&self, holder: &Holder, range: &Range) -> Outcome<(Option<String>, Seen)> {
        let facts = self.guard(holder, range)?;
        let seen = Seen { steps: facts.chain.len(), children: facts.children.len() };
        if !map::guard_allowed(&facts) {
            return Ok((None, seen));
        }
        let text = timed(|| unsafe { range.GetText(READ_CHUNK_MAX as i32 + 1) })?;
        Ok((Some(text.to_string()), seen))
    }

    /// ADR 0024's facts about a range, with this thread's limits: the enclosing element and its
    /// parents up to the document, then the range's children and any password field under each.
    /// Whatever can't be read leaves the facts refusing.
    fn guard(&self, holder: &Holder, range: &Range) -> Outcome<RangeFacts> {
        let mut facts = RangeFacts::default();
        let Ok(range) = range.cast::<IUIAutomationTextRange3>() else { return Ok(facts) };
        let enclosing = timed_opt(|| unsafe { range.GetEnclosingElementBuildCache(&self.request) })?;
        let Some(mut current) = enclosing else { return Ok(facts) };
        loop {
            let Some(id) = runtime_id(&current) else { return Ok(facts) };
            if holder.id.as_ref() == Some(&id) {
                break;
            }
            facts.chain.push(cached_password(&current));
            if facts.chain.len() > READ_WALK {
                return Ok(facts);
            }
            let Some(parent) = self.parent(&current)? else { return Ok(facts) };
            current = parent;
        }
        facts.reached = true;

        // No list means no children, as on the hover thread.
        let Some(children) = timed_opt(|| unsafe { range.GetChildrenBuildCache(&self.request) })? else {
            return Ok(facts);
        };
        let count = timed(|| unsafe { children.Length() })?.max(0) as usize;
        if count > READ_CHILDREN_MAX {
            facts.too_many = true;
            return Ok(facts);
        }
        for i in 0..count {
            let child = timed(|| unsafe { children.GetElement(i as i32) })?;
            facts.children.push(cached_password(&child));
            let found = timed_opt(|| unsafe {
                child.FindFirstBuildCache(TreeScope_Descendants, &self.password_condition, &self.request)
            })?;
            facts.found_inside |= found.is_some();
        }
        Ok(facts)
    }
}

/// The app's caret as an empty range: `GetCaretRange`, else the start of the first selection.
/// `None` when there is none, as on a web page.
pub(super) fn caret(holder: &Holder) -> Outcome<Option<Range>> {
    let pattern =
        unsafe { holder.element.GetCachedPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) };
    if let Ok(pattern) = pattern {
        let mut active = BOOL(0);
        if let Some(range) = soft(timed_opt(|| unsafe { pattern.GetCaretRange(&mut active) }))? {
            return collapsed(&range, START).map(Some);
        }
    }
    soft(first_selection(holder))
}

fn first_selection(holder: &Holder) -> Outcome<Option<Range>> {
    let Some(ranges) = timed_opt(|| unsafe { holder.pattern.GetSelection() })? else { return Ok(None) };
    if timed(|| unsafe { ranges.Length() })? <= 0 {
        return Ok(None);
    }
    let first = timed(|| unsafe { ranges.GetElement(0) })?;
    collapsed(&first, START).map(Some)
}

/// The text nearest the pointer, only while the pointer is inside the document's rectangle.
fn at_pointer(holder: &Holder) -> Outcome<Option<Range>> {
    let mut pt = POINT::default();
    if unsafe { GetPhysicalCursorPos(&mut pt) }.is_err() {
        return Ok(None);
    }
    let inside = unsafe { holder.element.CachedBoundingRectangle() }
        .is_ok_and(|r| (r.left..r.right).contains(&pt.x) && (r.top..r.bottom).contains(&pt.y));
    if !inside {
        return Ok(None);
    }
    match timed_opt(|| unsafe { holder.pattern.RangeFromPoint(pt) })? {
        Some(range) => collapsed(&range, START).map(Some),
        None => Ok(None),
    }
}

/// The start of the first visible range. An empty one means that no text is visible.
fn first_visible(holder: &Holder) -> Outcome<Option<Range>> {
    let Some(ranges) = timed_opt(|| unsafe { holder.pattern.GetVisibleRanges() })? else { return Ok(None) };
    if timed(|| unsafe { ranges.Length() })? <= 0 {
        return Ok(None);
    }
    let first = timed(|| unsafe { ranges.GetElement(0) })?;
    if order(&first, START, &first, END)? == 0 {
        return Ok(None);
    }
    collapsed(&first, START).map(Some)
}

/// Whether two empty ranges are at the same place. `false` when that can't be told.
pub(super) fn same_place(a: &Range, b: &Range) -> bool {
    matches!(order(a, START, b, START), Ok(0))
}

/// An empty copy at one end of `range`.
fn collapsed(range: &Range, at: TextPatternRangeEndpoint) -> Outcome<Range> {
    let copy = timed(|| unsafe { range.Clone() })?;
    let other = if at == START { END } else { START };
    timed(|| unsafe { copy.MoveEndpointByRange(other, &copy, at) })?;
    Ok(copy)
}

/// The whole unit at the start of `at`.
fn expanded(at: &Range, unit: TextUnit) -> Outcome<Range> {
    let range = collapsed(at, START)?;
    timed(|| unsafe { range.ExpandToEnclosingUnit(unit) })?;
    Ok(range)
}

fn line_start(point: &Range) -> Outcome<Range> {
    collapsed(&expanded(point, TextUnit_Line)?, START)
}

/// From the start of `at` to the end of `unit`.
fn to_end_of(at: &Range, unit: &Range) -> Outcome<Range> {
    let range = collapsed(at, START)?;
    set_end(&range, unit, END)?;
    Ok(range)
}

fn set_end(range: &Range, to: &Range, at: TextPatternRangeEndpoint) -> Outcome<()> {
    timed(|| unsafe { range.MoveEndpointByRange(END, to, at) })
}

/// Pulls the end back to the end of `until` when it is past it.
fn clamp_end(range: &Range, until: &Range) -> Outcome<()> {
    if order(range, END, until, END)? > 0 {
        set_end(range, until, END)?;
    }
    Ok(())
}

/// Below 0 when `a`'s endpoint is earlier in the text than `b`'s, 0 when the same.
fn order(a: &Range, a_end: TextPatternRangeEndpoint, b: &Range, b_end: TextPatternRangeEndpoint) -> Outcome<i32> {
    timed(|| unsafe { a.CompareEndpoints(a_end, b, b_end) })
}
