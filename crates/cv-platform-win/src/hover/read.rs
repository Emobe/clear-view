//! The hover thread's one read per rest (ADR 0022, 0023). Every UI Automation call is made here,
//! on the hover thread; the rules are in map.rs.
//!
//! Order: the root window under the point (our own, or none: no UI Automation call; hung:
//! skipped), one `ElementFromPointBuildCache`, the element's process (ours: nothing), a Text
//! element (the element or at most `HOVER_WALK` control-view parents), the word or line at the
//! point when both elements say `IsPassword` false, a rectangle of it contains the point and the
//! range guard allows it (ADR 0024: the range's enclosing chain up to the Text element and its
//! children say `IsPassword` false and hold no password field); with no Text element under a
//! LibreOffice root, the word or line through IAccessible2 (ia2.rs, ADR 0025); with no Text
//! element and an Edit under the point whose cached `IsPassword` is false, its value (ADR 0026);
//! else the element by name, role and password mark. No other value is read.

use std::time::Instant;

use cv_core::{AppId, HiddenText, PointerTarget, PointerUnit, ScreenPoint, ScreenRect, Verbosity, wording};
use windows::{
    Win32::{
        Foundation::{POINT, RECT},
        System::{
            Com::SAFEARRAY,
            Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Variant::{VARENUM, VARIANT, VT_ARRAY, VT_I4, VariantClear},
        },
        UI::{
            Accessibility::{
                IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement,
                IUIAutomationTextPattern, IUIAutomationTextRange, IUIAutomationTextRange3, IUIAutomationTreeWalker,
                TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Line, TextUnit_Word,
                TreeScope_Descendants, UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId,
                UIA_IsPasswordPropertyId, UIA_NamePropertyId, UIA_ProcessIdPropertyId, UIA_RuntimeIdPropertyId,
                UIA_TextPatternId, UIA_ValueValuePropertyId,
            },
            WindowsAndMessaging::{
                GA_ROOT, GetAncestor, GetClassNameW, GetWindowThreadProcessId, WindowFromPhysicalPoint,
            },
        },
    },
    core::{Interface, Result},
};

use super::{
    ia2,
    map::{self, Guarded, HOVER_WALK, Ia2Miss, NoText, Outcome, Pick, Plan, RANGE_CHILDREN_MAX, RangeFacts, Via, Why},
};
use crate::{
    caret::{UIA_TIMEOUT_MS, exe_name},
    focus::map::{cut_value, is_hung, uia_role},
};

/// The UI Automation object, the one cache request every element read uses, the control-view
/// walker, and the `IsPassword == true` condition the range guard searches with (ADR 0024).
pub(super) struct Reader {
    uia: IUIAutomation,
    request: IUIAutomationCacheRequest,
    walker: IUIAutomationTreeWalker,
    password_condition: IUIAutomationCondition,
}

impl Reader {
    pub(super) fn new(uia: IUIAutomation) -> Result<Self> {
        let request = unsafe { uia.CreateCacheRequest() }?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_ProcessIdPropertyId,
            UIA_IsPasswordPropertyId,
            UIA_RuntimeIdPropertyId,
            // For the element a refused range speaks instead (ADR 0024 step 5).
            UIA_BoundingRectanglePropertyId,
        ] {
            unsafe { request.AddProperty(property) }?;
        }
        // The pattern itself in the cache also answers whether it is there.
        unsafe { request.AddPattern(UIA_TextPatternId) }?;
        let walker = unsafe { uia.ControlViewWalker() }?;
        let password_condition = unsafe { uia.CreatePropertyCondition(UIA_IsPasswordPropertyId, &true.into()) }?;
        Ok(Self { uia, request, walker, password_condition })
    }
}

/// What a rest found to say.
pub(super) struct Found {
    pub(super) app: AppId,
    pub(super) target: PointerTarget,
    pub(super) key: u64,
}

/// One rest's read: how it ended, the program under the pointer (empty when not known or ours),
/// and what to publish.
pub(super) struct Read {
    pub(super) outcome: Outcome,
    pub(super) exe: String,
    pub(super) found: Option<Found>,
}

impl Read {
    fn nothing(outcome: Outcome, exe: String) -> Self {
        Self { outcome, exe, found: None }
    }
}

/// A call failed. `hung`: it timed out (ADR 0022 marks the root hung).
pub(crate) struct Failed {
    pub(crate) hung: bool,
}

/// Runs one UI Automation call and classifies its failure.
pub(crate) fn timed<T>(call: impl FnOnce() -> Result<T>) -> std::result::Result<T, Failed> {
    let started = Instant::now();
    call().map_err(|e| Failed { hung: is_hung(e.code().0, started.elapsed().as_millis() as u64, UIA_TIMEOUT_MS) })
}

/// As [`timed`], for a call that may give a null element: that comes back as an error with a
/// success code, and is `None` here.
pub(crate) fn timed_opt<T>(call: impl FnOnce() -> Result<T>) -> std::result::Result<Option<T>, Failed> {
    let started = Instant::now();
    match call() {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.code().is_ok() => Ok(None),
        Err(e) => Err(Failed { hung: is_hung(e.code().0, started.elapsed().as_millis() as u64, UIA_TIMEOUT_MS) }),
    }
}

/// Reads what is under `p`. `hung` is the root a call last timed out in; it is cleared when the
/// root under the point differs and set when a call here times out.
pub(super) fn read(
    reader: Option<&Reader>,
    own_pid: u32,
    hung: &mut Option<isize>,
    p: ScreenPoint,
    unit: PointerUnit,
) -> Read {
    let (root, root_pid, class) = root_at(p);
    *hung = map::clear_hung(*hung, root);
    match map::read_plan(root, root_pid, own_pid, *hung) {
        Plan::Own => return Read::nothing(Outcome::Own, String::new()),
        Plan::Hung => return Read::nothing(Outcome::Hung, exe_name(root_pid)),
        Plan::Read => {}
    }
    let Some(reader) = reader else {
        return Read::nothing(Outcome::Error, exe_name(root_pid));
    };
    // `read_plan` gave `Read`, so there is a root.
    let Some(root_window) = root else {
        return Read::nothing(Outcome::Own, String::new());
    };
    match read_uia(reader, own_pid, root_window, &class, p, unit) {
        Ok(read) => read,
        Err(Failed { hung: true }) => {
            *hung = root;
            Read::nothing(Outcome::TimedOut, exe_name(root_pid))
        }
        Err(Failed { hung: false }) => Read::nothing(Outcome::Error, exe_name(root_pid)),
    }
}

/// The root window under `p`, its process and its class name (`GetClassNameW`, a local call; for
/// ADR 0025's class check). `None` when there is no window there.
fn root_at(p: ScreenPoint) -> (Option<isize>, u32, String) {
    let window = unsafe { WindowFromPhysicalPoint(POINT { x: p.x, y: p.y }) };
    if window.is_invalid() {
        return (None, 0, String::new());
    }
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    let root = if root.is_invalid() { window } else { root };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(root, Some(&mut pid)) };
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(root, &mut buf) }.max(0) as usize;
    (Some(root.0 as isize), pid, String::from_utf16_lossy(&buf[..len]))
}

fn read_uia(
    reader: &Reader,
    own_pid: u32,
    root: isize,
    class: &str,
    p: ScreenPoint,
    unit: PointerUnit,
) -> std::result::Result<Read, Failed> {
    let pt = POINT { x: p.x, y: p.y };
    let element = timed(|| unsafe { reader.uia.ElementFromPointBuildCache(pt, &reader.request) })?;
    let pid = unsafe { element.CachedProcessId() }.map_or(0, |pid| pid as u32);
    // The second check (ADR 0022): an element of ours under a root that is not.
    if pid == own_pid {
        return Ok(Read::nothing(Outcome::Own, String::new()));
    }
    let exe = exe_name(pid);
    let app = AppId { pid, exe: exe.clone() };
    let point_password = cached_password(&element);
    // The element spoken when there is no text to speak: the one under the point, unless the range
    // guard refused a range and picked another (ADR 0024 step 5).
    let mut element = element;
    // Why no text was spoken, for the log when the element says nothing too (B-006a).
    let mut no_text = NoText::NoPattern;
    // Why IAccessible2 gave no text, when it was tried (ADR 0025), for the log.
    let mut ia2_miss: Option<Ia2Miss> = None;

    let holder = find_holder(reader, &element)?;
    if holder.is_none() && map::ia2_class(class) {
        match ia2::text_at(root, p, unit) {
            Ok(found) => {
                let target = PointerTarget::Text { unit, text: HiddenText(found.text) };
                let found = Found { app, target, key: found.key };
                return Ok(Read { outcome: Outcome::Text { via: Via::Ia2 }, exe, found: Some(found) });
            }
            // No character under the point: blank space, as UI Automation's (ADR 0025).
            Err(Ia2Miss::NoChar) => return Ok(Read::nothing(Outcome::Nothing(Why::Blank { rects: 0 }), exe)),
            Err(miss) => {
                ia2_miss = Some(miss);
                no_text = NoText::Ia2(miss);
            }
        }
    }
    // An Edit with no Text element: its value, once the password check allows it (ADR 0026).
    if holder.is_none() {
        let role = uia_role(unsafe { element.CachedControlType() }.map_or(0, |t| t.0));
        if map::value_echo_allowed(role, point_password) {
            match edit_value(&element)? {
                Some(value) if !wording::pointer_text_is_blank(&value) => {
                    let value = cut_value(&value);
                    let rect = cached_rect(&element).unwrap_or(ScreenRect { left: 0, top: 0, width: 0, height: 0 });
                    let key = map::text_key(runtime_id(&element).as_deref(), rect, &value);
                    let target = PointerTarget::Text { unit, text: HiddenText(value) };
                    let found = Found { app, target, key };
                    return Ok(Read { outcome: Outcome::Text { via: Via::Value }, exe, found: Some(found) });
                }
                _ => no_text = NoText::NoValue,
            }
        }
    }
    if let Some(holder) = holder {
        if map::text_allowed(point_password, holder.password) {
            match text_at(reader, &holder, p, unit)? {
                // Blank space: `RangeFromPoint` gave the nearest text, which is not under the pointer.
                TextAt::Blank { rects } => return Ok(Read::nothing(Outcome::Nothing(Why::Blank { rects }), exe)),
                TextAt::Text(text, rect) if !wording::pointer_text_is_blank(&text) => {
                    let key = map::text_key(holder.id.as_deref(), rect, &text);
                    let target = PointerTarget::Text { unit, text: HiddenText(text) };
                    return Ok(Read { outcome: Outcome::Text { via: Via::Uia }, exe, found: Some(Found { app, target, key }) });
                }
                // Only spaces, line ends or an object character: an image in a page says its name.
                TextAt::Text(..) => no_text = NoText::BlankText,
                TextAt::Refused(picked) => {
                    no_text = NoText::Refused;
                    if let Some(picked) = picked {
                        element = picked;
                    }
                }
            }
        } else {
            no_text = NoText::Refused;
        }
    }
    let password = cached_password(&element);

    let name = unsafe { element.CachedName() }.map(|n| n.to_string()).unwrap_or_default();
    let role = uia_role(unsafe { element.CachedControlType() }.map_or(0, |t| t.0));
    let key = map::element_key(runtime_id(&element).as_deref(), role, &name);
    let target = PointerTarget::Element { name, role, password: map::password_mark(password) };
    // An unnamed element says nothing (ADR 0022); cv-core's wording is the one place that says
    // which ones.
    if wording::pointer_text(&target, Verbosity::Normal).is_empty() {
        return Ok(Read::nothing(Outcome::Nothing(Why::Unnamed { role, text: no_text }), exe));
    }
    Ok(Read { outcome: Outcome::Element { ia2: ia2_miss }, exe, found: Some(Found { app, target, key }) })
}

/// The element's value (`UIA_ValueValuePropertyId`, one call); `None` when it is not a string.
/// Called only after `map::value_echo_allowed` (ADR 0026). The variant is cleared after.
fn edit_value(element: &IUIAutomationElement) -> std::result::Result<Option<String>, Failed> {
    let mut variant = timed(|| unsafe { element.GetCurrentPropertyValue(UIA_ValueValuePropertyId) })?;
    let value = map::bstr_value(&variant);
    let _ = unsafe { VariantClear(&mut variant) };
    Ok(value)
}

/// What `find_holder` found on the element holding a Text pattern: the pattern, `IsPassword`, the
/// runtime id, and the path walked to it.
struct Holder {
    pattern: IUIAutomationTextPattern,
    password: Option<bool>,
    id: Option<Vec<i32>>,
    path: Vec<PathEntry>,
}

/// One element on the way from the element under the point (first) up to, not including, the
/// Text element (ADR 0024 step 2).
struct PathEntry {
    id: Option<Vec<i32>>,
    element: IUIAutomationElement,
}

/// The element itself when it has a Text pattern, else the nearest control-view parent that does,
/// at most `HOVER_WALK` steps up. `None` when there is none by the root or within the walk.
fn find_holder(
    reader: &Reader,
    element: &IUIAutomationElement,
) -> std::result::Result<Option<Holder>, Failed> {
    let mut current = element.clone();
    let mut path = Vec::new();
    for step in 0..=HOVER_WALK {
        if let Ok(pattern) = unsafe { current.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) } {
            let password = cached_password(&current);
            let id = runtime_id(&current);
            return Ok(Some(Holder { pattern, password, id, path }));
        }
        if step == HOVER_WALK {
            break;
        }
        let parent = timed_opt(|| unsafe { reader.walker.GetParentElementBuildCache(&current, &reader.request) })?;
        path.push(PathEntry { id: runtime_id(&current), element: current });
        // A null parent: the root was reached.
        let Some(parent) = parent else { return Ok(None) };
        current = parent;
    }
    Ok(None)
}

/// What the range at the point gave.
enum TextAt {
    /// No rectangle of the unit contains the point; `rects` is how many it had (for the log).
    Blank { rects: usize },
    /// The unit's text and the rectangle of it that contains the point.
    Text(String, ScreenRect),
    /// The range guard refused it (ADR 0024); the element to speak instead, if one was picked.
    Refused(Option<IUIAutomationElement>),
}

/// The word or line at `p`. The range from `RangeFromPoint` is copied, collapsed to its start and
/// expanded to the unit, as the 11.1 probe measured it; its text is fetched only after the hit test
/// and the range guard pass.
fn text_at(
    reader: &Reader,
    holder: &Holder,
    p: ScreenPoint,
    unit: PointerUnit,
) -> std::result::Result<TextAt, Failed> {
    let at = timed(|| unsafe { holder.pattern.RangeFromPoint(POINT { x: p.x, y: p.y }) })?;
    let range: IUIAutomationTextRange = timed(|| unsafe { at.Clone() })?;
    timed(|| unsafe {
        range.MoveEndpointByRange(TextPatternRangeEndpoint_End, &range, TextPatternRangeEndpoint_Start)
    })?;
    let text_unit = match unit {
        PointerUnit::Word => TextUnit_Word,
        PointerUnit::Line => TextUnit_Line,
    };
    timed(|| unsafe { range.ExpandToEnclosingUnit(text_unit) })?;
    let rects = timed(|| bounding_rects(&range))?;
    let Some(rect) = map::hit(&rects, p) else {
        return Ok(TextAt::Blank { rects: rects.len() });
    };
    let guard = guard(reader, &range, holder)?;
    if !map::range_allowed(&guard.facts) {
        return Ok(TextAt::Refused(guard.pick(p)));
    }
    let text = timed(|| unsafe { range.GetText(map::text_cap(unit) as i32) })?;
    Ok(TextAt::Text(text.to_string(), rect))
}

/// What the range guard looked at: the facts it decides on, and the elements behind them for the
/// refusal pick.
#[derive(Default)]
struct Guard {
    facts: RangeFacts,
    chain: Vec<(Guarded, IUIAutomationElement)>,
    children: Vec<(Guarded, IUIAutomationElement)>,
    found: Vec<(Option<ScreenRect>, IUIAutomationElement)>,
}

impl Guard {
    fn push_chain(&mut self, element: IUIAutomationElement) {
        let guarded = guarded(&element);
        self.facts.chain.push(guarded.password);
        self.chain.push((guarded, element));
    }

    /// The element a refused range speaks instead (ADR 0024 step 5).
    fn pick(self, p: ScreenPoint) -> Option<IUIAutomationElement> {
        let chain: Vec<Guarded> = self.chain.iter().map(|(g, _)| *g).collect();
        let children: Vec<Guarded> = self.children.iter().map(|(g, _)| *g).collect();
        let found: Vec<Option<ScreenRect>> = self.found.iter().map(|(r, _)| *r).collect();
        Some(match map::refusal_pick(&chain, &children, &found, p)? {
            Pick::Chain(i) => self.chain.into_iter().nth(i)?.1,
            Pick::Child(i) => self.children.into_iter().nth(i)?.1,
            Pick::Found(i) => self.found.into_iter().nth(i)?.1,
        })
    }
}

/// The range guard (ADR 0024 steps 1 to 3). Anything it cannot read leaves the facts refusing:
/// the cast failing, no enclosing element, an unreadable runtime id, the root or the walk's end
/// before the Text element.
fn guard(reader: &Reader, range: &IUIAutomationTextRange, holder: &Holder) -> std::result::Result<Guard, Failed> {
    let mut guard = Guard::default();
    let Ok(range) = range.cast::<IUIAutomationTextRange3>() else {
        return Ok(guard);
    };

    // The chain: the enclosing element and its parents up to the Text element.
    let Some(mut current) = timed_opt(|| unsafe { range.GetEnclosingElementBuildCache(&reader.request) })? else {
        return Ok(guard);
    };
    let path_ids: Vec<Option<Vec<i32>>> = holder.path.iter().map(|entry| entry.id.clone()).collect();
    for step in 0..=HOVER_WALK {
        let Some(id) = runtime_id(&current) else {
            return Ok(guard);
        };
        if holder.id.as_deref() == Some(id.as_slice()) {
            break;
        }
        if let Some(i) = map::chain_join(&path_ids, &id) {
            for entry in &holder.path[i..] {
                guard.push_chain(entry.element.clone());
            }
            break;
        }
        guard.push_chain(current.clone());
        if step == HOVER_WALK {
            return Ok(guard);
        }
        let parent = timed_opt(|| unsafe { reader.walker.GetParentElementBuildCache(&current, &reader.request) })?;
        let Some(parent) = parent else {
            return Ok(guard);
        };
        current = parent;
    }
    guard.facts.reached = true;

    // The children, and any password field under each.
    let Some(children) = timed_opt(|| unsafe { range.GetChildrenBuildCache(&reader.request) })? else {
        return Ok(guard);
    };
    let count = timed(|| unsafe { children.Length() })?.max(0) as usize;
    if count > RANGE_CHILDREN_MAX {
        guard.facts.too_many = true;
        return Ok(guard);
    }
    for i in 0..count {
        let child = timed(|| unsafe { children.GetElement(i as i32) })?;
        let found = timed_opt(|| unsafe {
            child.FindFirstBuildCache(TreeScope_Descendants, &reader.password_condition, &reader.request)
        })?;
        let guarded = guarded(&child);
        guard.facts.children.push(guarded.password);
        guard.children.push((guarded, child));
        if let Some(found) = found {
            guard.facts.found_inside = true;
            guard.found.push((cached_rect(&found), found));
        }
    }
    Ok(guard)
}

fn guarded(element: &IUIAutomationElement) -> Guarded {
    Guarded { password: cached_password(element), rect: cached_rect(element) }
}

/// The cached bounding rectangle; `None` when not there or empty.
fn cached_rect(element: &IUIAutomationElement) -> Option<ScreenRect> {
    let RECT { left, top, right, bottom } = unsafe { element.CachedBoundingRectangle() }.ok()?;
    (right > left && bottom > top).then(|| ScreenRect {
        left,
        top,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

pub(crate) fn cached_password(element: &IUIAutomationElement) -> Option<bool> {
    unsafe { element.CachedIsPassword() }.ok().map(|b| b.as_bool())
}

/// `GetBoundingRectangles` gives doubles, four per line of text: left, top, width, height, in
/// physical screen pixels (the process is per-monitor aware).
fn bounding_rects(range: &IUIAutomationTextRange) -> Result<Vec<ScreenRect>> {
    let array = unsafe { range.GetBoundingRectangles() }?;
    if array.is_null() {
        return Ok(Vec::new());
    }
    let values = read_doubles(array);
    let _ = unsafe { SafeArrayDestroy(array) };
    Ok(values?
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|r| r[2] > 0.0 && r[3] > 0.0)
        .map(|r| ScreenRect {
            left: r[0].round() as i32,
            top: r[1].round() as i32,
            width: r[2].round() as u32,
            height: r[3].round() as u32,
        })
        .collect())
}

fn read_doubles(array: *const SAFEARRAY) -> Result<Vec<f64>> {
    let lower = unsafe { SafeArrayGetLBound(array, 1) }?;
    let upper = unsafe { SafeArrayGetUBound(array, 1) }?;
    let mut values = Vec::new();
    for i in lower..=upper {
        let mut value = 0f64;
        unsafe { SafeArrayGetElement(array, &i, (&mut value as *mut f64).cast()) }?;
        values.push(value);
    }
    Ok(values)
}

/// The cached runtime id, a `SAFEARRAY` of `i32`. `None` when it is not there or not that shape.
/// The variant is cleared after, which frees the array.
pub(crate) fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
    let mut variant = unsafe { element.GetCachedPropertyValue(UIA_RuntimeIdPropertyId) }.ok()?;
    let id = int_array(&variant);
    let _ = unsafe { VariantClear(&mut variant) };
    id
}

fn int_array(variant: &VARIANT) -> Option<Vec<i32>> {
    // SAFETY: the union field reads are the ones `vt` says are set.
    let (vt, array): (VARENUM, *mut SAFEARRAY) = unsafe {
        let inner = &*variant.Anonymous.Anonymous;
        (inner.vt, inner.Anonymous.parray)
    };
    if vt != VARENUM(VT_ARRAY.0 | VT_I4.0) || array.is_null() {
        return None;
    }
    let low = unsafe { SafeArrayGetLBound(array, 1) }.ok()?;
    let high = unsafe { SafeArrayGetUBound(array, 1) }.ok()?;
    let mut out = Vec::new();
    for i in low..=high {
        let mut value = 0i32;
        unsafe { SafeArrayGetElement(array, &i, (&mut value as *mut i32).cast()) }.ok()?;
        out.push(value);
    }
    Some(out)
}
