//! The hover thread's one read per rest (ADR 0022, 0023). Every UI Automation call is made here,
//! on the hover thread; the rules are in map.rs.
//!
//! Order: the root window under the point (our own, or none: no UI Automation call; hung:
//! skipped), one `ElementFromPointBuildCache`, the element's process (ours: nothing), a Text
//! element (the element or at most `HOVER_WALK` control-view parents), the word or line at the
//! point when both elements say `IsPassword` false and a rectangle of it contains the point, else
//! the element by name, role and password mark. Never a value.

use std::time::Instant;

use cv_core::{AppId, HiddenText, PointerTarget, PointerUnit, ScreenPoint, ScreenRect, Verbosity, wording};
use windows::{
    Win32::{
        Foundation::POINT,
        System::{
            Com::SAFEARRAY,
            Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound},
            Variant::{VARENUM, VARIANT, VT_ARRAY, VT_I4, VariantClear},
        },
        UI::{
            Accessibility::{
                IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement, IUIAutomationTextPattern,
                IUIAutomationTextRange, IUIAutomationTreeWalker, TextPatternRangeEndpoint_End,
                TextPatternRangeEndpoint_Start, TextUnit_Line, TextUnit_Word, UIA_ControlTypePropertyId,
                UIA_IsPasswordPropertyId, UIA_NamePropertyId, UIA_ProcessIdPropertyId, UIA_RuntimeIdPropertyId,
                UIA_TextPatternId,
            },
            WindowsAndMessaging::{GA_ROOT, GetAncestor, GetWindowThreadProcessId, WindowFromPhysicalPoint},
        },
    },
    core::Result,
};

use super::map::{self, HOVER_WALK, NoText, Outcome, Plan, Why};
use crate::{
    caret::{UIA_TIMEOUT_MS, exe_name},
    focus::map::{is_hung, uia_role},
};

/// The UI Automation object, the one cache request every element read uses, and the control-view
/// walker.
pub(super) struct Reader {
    uia: IUIAutomation,
    request: IUIAutomationCacheRequest,
    walker: IUIAutomationTreeWalker,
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
        ] {
            unsafe { request.AddProperty(property) }?;
        }
        // The pattern itself in the cache also answers whether it is there.
        unsafe { request.AddPattern(UIA_TextPatternId) }?;
        let walker = unsafe { uia.ControlViewWalker() }?;
        Ok(Self { uia, request, walker })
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
struct Failed {
    hung: bool,
}

/// Runs one UI Automation call and classifies its failure.
fn timed<T>(call: impl FnOnce() -> Result<T>) -> std::result::Result<T, Failed> {
    let started = Instant::now();
    call().map_err(|e| Failed { hung: is_hung(e.code().0, started.elapsed().as_millis() as u64, UIA_TIMEOUT_MS) })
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
    let (root, root_pid) = root_at(p);
    *hung = map::clear_hung(*hung, root);
    match map::read_plan(root, root_pid, own_pid, *hung) {
        Plan::Own => return Read::nothing(Outcome::Own, String::new()),
        Plan::Hung => return Read::nothing(Outcome::Hung, exe_name(root_pid)),
        Plan::Read => {}
    }
    let Some(reader) = reader else {
        return Read::nothing(Outcome::Error, exe_name(root_pid));
    };
    match read_uia(reader, own_pid, p, unit) {
        Ok(read) => read,
        Err(Failed { hung: true }) => {
            *hung = root;
            Read::nothing(Outcome::TimedOut, exe_name(root_pid))
        }
        Err(Failed { hung: false }) => Read::nothing(Outcome::Error, exe_name(root_pid)),
    }
}

/// The root window under `p` and its process. `None` when there is no window there.
fn root_at(p: ScreenPoint) -> (Option<isize>, u32) {
    let window = unsafe { WindowFromPhysicalPoint(POINT { x: p.x, y: p.y }) };
    if window.is_invalid() {
        return (None, 0);
    }
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    let root = if root.is_invalid() { window } else { root };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(root, Some(&mut pid)) };
    (Some(root.0 as isize), pid)
}

fn read_uia(
    reader: &Reader,
    own_pid: u32,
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
    // Why no text was spoken, for the log when the element says nothing too (B-006a).
    let mut no_text = NoText::NoPattern;

    if let Some(holder) = find_holder(reader, &element)? {
        if map::text_allowed(point_password, holder.password) {
            match text_at(&holder.pattern, p, unit)? {
                // Blank space: `RangeFromPoint` gave the nearest text, which is not under the pointer.
                TextAt::Blank { rects } => return Ok(Read::nothing(Outcome::Nothing(Why::Blank { rects }), exe)),
                TextAt::Text(text, rect) if !wording::pointer_text_is_blank(&text) => {
                    let key = map::text_key(runtime_id(&holder.element).as_deref(), rect, &text);
                    let target = PointerTarget::Text { unit, text: HiddenText(text) };
                    return Ok(Read { outcome: Outcome::Text, exe, found: Some(Found { app, target, key }) });
                }
                // Only spaces, line ends or an object character: an image in a page says its name.
                TextAt::Text(..) => no_text = NoText::BlankText,
            }
        } else {
            no_text = NoText::Refused;
        }
    }

    let name = unsafe { element.CachedName() }.map(|n| n.to_string()).unwrap_or_default();
    let role = uia_role(unsafe { element.CachedControlType() }.map_or(0, |t| t.0));
    let key = map::element_key(runtime_id(&element).as_deref(), role, &name);
    let target = PointerTarget::Element { name, role, password: map::password_mark(point_password) };
    // An unnamed element says nothing (ADR 0022); cv-core's wording is the one place that says
    // which ones.
    if wording::pointer_text(&target, Verbosity::Normal).is_empty() {
        return Ok(Read::nothing(Outcome::Nothing(Why::Unnamed { role, text: no_text }), exe));
    }
    Ok(Read { outcome: Outcome::Element, exe, found: Some(Found { app, target, key }) })
}

/// The element holding a Text pattern.
struct Holder {
    element: IUIAutomationElement,
    pattern: IUIAutomationTextPattern,
    password: Option<bool>,
}

/// The element itself when it has a Text pattern, else the nearest control-view parent that does,
/// at most `HOVER_WALK` steps up. `None` when there is none by the root or within the walk.
fn find_holder(
    reader: &Reader,
    element: &IUIAutomationElement,
) -> std::result::Result<Option<Holder>, Failed> {
    let mut current = element.clone();
    for step in 0..=HOVER_WALK {
        if let Ok(pattern) = unsafe { current.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) } {
            let password = cached_password(&current);
            return Ok(Some(Holder { element: current, pattern, password }));
        }
        if step == HOVER_WALK {
            break;
        }
        let started = Instant::now();
        current = match unsafe { reader.walker.GetParentElementBuildCache(&current, &reader.request) } {
            Ok(parent) => parent,
            // A null parent comes back as an error with a success code: the root was reached.
            Err(e) if e.code().is_ok() => return Ok(None),
            Err(e) => {
                let hung = is_hung(e.code().0, started.elapsed().as_millis() as u64, UIA_TIMEOUT_MS);
                return Err(Failed { hung });
            }
        };
    }
    Ok(None)
}

/// What the range at the point gave.
enum TextAt {
    /// No rectangle of the unit contains the point; `rects` is how many it had (for the log).
    Blank { rects: usize },
    /// The unit's text and the rectangle of it that contains the point.
    Text(String, ScreenRect),
}

/// The word or line at `p`. The range from `RangeFromPoint` is copied, collapsed to its start and
/// expanded to the unit, as the 11.1 probe measured it.
fn text_at(
    pattern: &IUIAutomationTextPattern,
    p: ScreenPoint,
    unit: PointerUnit,
) -> std::result::Result<TextAt, Failed> {
    let at = timed(|| unsafe { pattern.RangeFromPoint(POINT { x: p.x, y: p.y }) })?;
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
    let text = timed(|| unsafe { range.GetText(map::text_cap(unit) as i32) })?;
    Ok(TextAt::Text(text.to_string(), rect))
}

fn cached_password(element: &IUIAutomationElement) -> Option<bool> {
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
fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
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
