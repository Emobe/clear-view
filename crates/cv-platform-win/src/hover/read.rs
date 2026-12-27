//! The hover thread's one read per rest (ADR 0022, 0023). Every UI Automation call is made here,
//! on the hover thread; the rules are in map.rs.
//!
//! Order: the root window under the point (our own, or none: no UI Automation call; hung:
//! skipped), one `ElementFromPointBuildCache`, the element's process (ours: nothing), a Text
//! element (the element or at most `HOVER_WALK` control-view parents), the word or line at the
//! point when both elements say `IsPassword` false, a rectangle of it contains the point and the
//! range guard allows it (range_guard.rs, ADR 0031: the elements around it say `IsPassword` false
//! and no password field overlaps it; in a .NET text box the point is looked for line by line,
//! ADR 0054); with no Text element under a
//! LibreOffice root, the word or line through IAccessible2 (ia2.rs, ADR 0025); with no Text
//! element, or a .NET text box where no word's place was found, and an Edit under the point whose cached
//! `IsPassword` is false, its value (ADR 0026, 0054);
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
                IUIAutomationTextPattern, IUIAutomationTextRange, IUIAutomationTreeWalker,
                TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit, TextUnit_Line, TextUnit_Word,
                UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_FrameworkIdPropertyId,
                UIA_IsPasswordPropertyId, UIA_NamePropertyId, UIA_ProcessIdPropertyId, UIA_RuntimeIdPropertyId,
                UIA_TextPatternId, UIA_ValueValuePropertyId,
            },
            WindowsAndMessaging::{
                GA_ROOT, GetAncestor, GetClassNameW, GetWindowThreadProcessId, WindowFromPhysicalPoint,
            },
        },
    },
    core::Result,
};

use super::{
    ia2,
    map::{self, Guarded, HOVER_WALK, Ia2Miss, NoText, Outcome, Pick, Plan, SEARCH_MAX, Search, Via, Why},
};
use crate::{
    caret::{UIA_TIMEOUT_MS, exe_name},
    focus::map::{cut_value, is_hung, uia_role},
    range_guard::{self, Guard, PathEntry, TextElement, Tools, rules::range_allowed},
};

/// The UI Automation object, the one cache request every element read uses, the control-view
/// walker, and the `IsPassword == true` condition the range guard searches with (ADR 0031).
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
            // For the element a refused range speaks instead (ADR 0031).
            UIA_BoundingRectanglePropertyId,
            // For `map::point_crashes` (ADR 0054).
            UIA_FrameworkIdPropertyId,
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
    // guard refused a range and picked another (ADR 0031).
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
    let mut speak_value = holder.is_none();
    if let Some(holder) = holder {
        if map::text_allowed(point_password, holder.password) {
            match text_at(reader, &holder, p, unit)? {
                // Blank space: `RangeFromPoint` gave the nearest text, which is not under the pointer.
                TextAt::Blank { rects } => return Ok(Read::nothing(Outcome::Nothing(Why::Blank { rects }), exe)),
                TextAt::Text(text, rect) if !wording::pointer_text_is_blank(&text) => {
                    let key = map::text_key(holder.id.as_deref(), rect, &text);
                    let target = PointerTarget::Text { unit, text: HiddenText(text) };
                    let via = if holder.point_crashes { Via::Lines } else { Via::Uia };
                    return Ok(Read { outcome: Outcome::Text { via }, exe, found: Some(Found { app, target, key }) });
                }
                // Only spaces, line ends or an object character: an image in a page says its name.
                TextAt::Text(..) => no_text = NoText::BlankText,
                TextAt::NoPlaces => speak_value = true,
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
    // An Edit with no Text element, or where no word's place was found: its value, once the password check
    // allows it (ADR 0026, 0054).
    if speak_value {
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
/// runtime id, the path walked to it, the element under the point first, and whether
/// `RangeFromPoint` must not be called on it (ADR 0054).
struct Holder {
    pattern: IUIAutomationTextPattern,
    password: Option<bool>,
    id: Option<Vec<i32>>,
    path: Vec<PathEntry>,
    point_crashes: bool,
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
            let point_crashes = point_crashes(&current);
            return Ok(Some(Holder { pattern, password, id, path, point_crashes }));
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
    /// The point is in a line, but no word looked at has a rectangle (ADR 0054).
    NoPlaces,
    /// The range guard refused it (ADR 0031); the element to speak instead, if one was picked.
    Refused(Option<IUIAutomationElement>),
}

/// The word or line at `p`, from `RangeFromPoint` or, where that crashes the program, from a search
/// through the visible lines (ADR 0054). Its text is fetched only after the hit test and the range
/// guard pass.
fn text_at(
    reader: &Reader,
    holder: &Holder,
    p: ScreenPoint,
    unit: PointerUnit,
) -> std::result::Result<TextAt, Failed> {
    let range = if holder.point_crashes {
        match find_by_lines(&holder.pattern, p, unit)? {
            ByLines::Found(range) => range,
            ByLines::Blank { rects } => return Ok(TextAt::Blank { rects }),
            ByLines::NoPlaces => return Ok(TextAt::NoPlaces),
        }
    } else {
        let at = timed(|| unsafe { holder.pattern.RangeFromPoint(POINT { x: p.x, y: p.y }) })?;
        // Copied, collapsed to its start and expanded, as the 11.1 probe measured it.
        let range: IUIAutomationTextRange = timed(|| unsafe { at.Clone() })?;
        expand_at_start(&range, text_unit(unit))?;
        range
    };
    let rects = timed(|| bounding_rects(&range))?;
    let Some(rect) = map::hit(&rects, p) else {
        return Ok(TextAt::Blank { rects: rects.len() });
    };
    let tools = Tools {
        walker: &reader.walker,
        request: &reader.request,
        password_condition: &reader.password_condition,
        walk: HOVER_WALK,
    };
    let text_element = TextElement { pattern: &holder.pattern, id: holder.id.as_deref(), path: &holder.path };
    let guard = range_guard::guard(&tools, &text_element, &range)?;
    if !range_allowed(&guard.facts) {
        return Ok(TextAt::Refused(pick(guard, p)));
    }
    let text = timed(|| unsafe { range.GetText(map::text_cap(unit) as i32) })?;
    Ok(TextAt::Text(text.to_string(), rect))
}

fn text_unit(unit: PointerUnit) -> TextUnit {
    match unit {
        PointerUnit::Word => TextUnit_Word,
        PointerUnit::Line => TextUnit_Line,
    }
}

/// Collapses `range` to its start and expands it to `unit`.
fn expand_at_start(range: &IUIAutomationTextRange, unit: TextUnit) -> std::result::Result<(), Failed> {
    timed(|| unsafe {
        range.MoveEndpointByRange(TextPatternRangeEndpoint_End, range, TextPatternRangeEndpoint_Start)
    })?;
    timed(|| unsafe { range.ExpandToEnclosingUnit(unit) })
}

/// Whether `RangeFromPoint` crashes the program `element` is in (ADR 0054), from its cached control
/// type and framework.
pub(crate) fn point_crashes(element: &IUIAutomationElement) -> bool {
    let role = uia_role(unsafe { element.CachedControlType() }.map_or(0, |t| t.0));
    let framework = unsafe { element.CachedFrameworkId() }.map(|f| f.to_string()).unwrap_or_default();
    map::point_crashes(role, &framework)
}

/// What the search through the visible lines gave.
enum ByLines {
    Found(IUIAutomationTextRange),
    Blank { rects: usize },
    /// The line is under the point, but no word looked at has a rectangle: a long line scrolled so far
    /// that the time ran out before the first word in sight.
    NoPlaces,
}

/// The word or line at `p`, found by the rectangles of the visible lines and then of the line's words
/// (ADR 0054). Fetches no text. The next line is taken from the end of the last, because `Move` by
/// Line passes over every other one there; and a range is expanded again after `Move`, because it is
/// empty.
fn find_by_lines(
    pattern: &IUIAutomationTextPattern,
    p: ScreenPoint,
    unit: PointerUnit,
) -> std::result::Result<ByLines, Failed> {
    use TextPatternRangeEndpoint_End as END;
    use TextPatternRangeEndpoint_Start as START;
    let began = Instant::now();
    let in_time = || began.elapsed() < SEARCH_MAX;

    let Some(ranges) = timed_opt(|| unsafe { pattern.GetVisibleRanges() })? else {
        return Ok(ByLines::Blank { rects: 0 });
    };
    if timed(|| unsafe { ranges.Length() })? <= 0 {
        return Ok(ByLines::Blank { rects: 0 });
    }
    let visible = timed(|| unsafe { ranges.GetElement(0) })?;

    let line = timed(|| unsafe { visible.Clone() })?;
    let mut first = true;
    let found = map::search(p, || {
        if !in_time() {
            return Ok(None);
        }
        if !std::mem::take(&mut first) {
            let before = timed(|| unsafe { line.Clone() })?;
            timed(|| unsafe { line.MoveEndpointByRange(START, &before, END) })?;
            if timed(|| unsafe { line.CompareEndpoints(START, &visible, END) })? >= 0 {
                return Ok(None);
            }
            expand_at_start(&line, TextUnit_Line)?;
            // No further than the last one: the end of the text.
            if timed(|| unsafe { line.CompareEndpoints(START, &before, START) })? <= 0 {
                return Ok(None);
            }
        } else {
            expand_at_start(&line, TextUnit_Line)?;
        }
        timed(|| bounding_rects(&line)).map(Some)
    })?;
    if let Search::Miss { rects } = found {
        return Ok(ByLines::Blank { rects });
    }
    if unit == PointerUnit::Line {
        return Ok(ByLines::Found(line));
    }

    let word = timed(|| unsafe { line.Clone() })?;
    let mut first = true;
    let found = map::search(p, || {
        if !in_time() {
            return Ok(None);
        }
        if !std::mem::take(&mut first)
            && (timed(|| unsafe { word.Move(TextUnit_Word, 1) })? == 0
                || timed(|| unsafe { word.CompareEndpoints(START, &line, END) })? >= 0)
        {
            return Ok(None);
        }
        expand_at_start(&word, TextUnit_Word)?;
        timed(|| bounding_rects(&word)).map(Some)
    })?;
    Ok(match found {
        Search::Hit => ByLines::Found(word),
        Search::Miss { rects: 0 } => ByLines::NoPlaces,
        Search::Miss { rects } => ByLines::Blank { rects },
    })
}

/// The element a refused range speaks instead (ADR 0031).
fn pick(guard: Guard, p: ScreenPoint) -> Option<IUIAutomationElement> {
    let body: Vec<Guarded> = guard.body.iter().map(guarded).collect();
    let last: Vec<Guarded> = guard.last.iter().map(guarded).collect();
    let fields: Vec<Option<ScreenRect>> = guard.fields.iter().map(cached_rect).collect();
    let (elements, i) = match map::refusal_pick(&body, &last, &fields, p)? {
        Pick::Body(i) => (guard.body, i),
        Pick::Last(i) => (guard.last, i),
        Pick::Field(i) => (guard.fields, i),
    };
    elements.into_iter().nth(i)
}

fn guarded(element: &IUIAutomationElement) -> Guarded {
    Guarded { password: cached_password(element), rect: cached_rect(element) }
}

/// The cached bounding rectangle; `None` when not there or empty.
pub(crate) fn cached_rect(element: &IUIAutomationElement) -> Option<ScreenRect> {
    screen_rect(unsafe { element.CachedBoundingRectangle() }.ok()?)
}

/// `None` when it is empty.
pub(crate) fn screen_rect(RECT { left, top, right, bottom }: RECT) -> Option<ScreenRect> {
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
pub(crate) fn bounding_rects(range: &IUIAutomationTextRange) -> Result<Vec<ScreenRect>> {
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
