//! The caret text read (ADR 0021, 0038, 0048, roadmap 10.4c). When the typing gate lets a navigation key through
//! and asks for a `CaretRead`, the focus thread reads the character, word or line at the caret of
//! the focused element, the same read the 10.4a probe measured:
//!
//! 1. One `GetFocusedElementBuildCache` with `IsPassword`, the control type, the process id,
//!    `ValueIsReadOnly`, the runtime id and both Text patterns in the request.
//! 2. [`element_verdict`]: the element says `IsPassword` false in that same read ("can't tell"
//!    speaks nothing), it is editable text (Edit, or a Document that says it is not read-only), and
//!    it belongs to the app the gate let the key through for.
//! 3. The caret: `TextPattern2.GetCaretRange`, else the first `TextPattern.GetSelection` range;
//!    [`active_verdict`]: where `GetCaretRange` answered, `isActive` is true.
//! 4. A copy of the caret range collapsed to its start, `ExpandToEnclosingUnit` by the key's unit.
//! 5. [`fit`]: in a browser that range can reach past the focused element, into a password field
//!    next to it. It is cut to the element's `DocumentRange`; with nothing left there is no text.
//!    A range that starts after the element's text ends is the end of the field, with no text,
//!    when it is the unit at the document's end ([`at_end_unit`], ADR 0048); else it is outside.
//! 6. The range guard (range_guard.rs, ADR 0031, 0037): a password field may also sit inside
//!    the element's text. A refused range speaks nothing.
//! 7. One `GetText` capped at `CARET_LINE_MAX` plus one character, so a cut can be told. The only
//!    call of `GetText` on this thread.
//!
//! Every call runs with the focus thread's 500 ms UI Automation timeouts; a timeout stops the read
//! and marks the window hung, as a focus read does. Nothing here logs or formats the text: it
//! leaves only inside `CoreEvent::CaretText`'s `HiddenText`. The checks are pure and tested here;
//! what is spoken is built in cv-core (`wording::caret_text`).

use cv_core::{CaretRead, CaretUnit, wording::CARET_LINE_MAX};
use windows::{
    Win32::{
        System::Variant::{VARIANT, VT_BOOL, VariantClear},
        UI::Accessibility::{
            IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement,
            IUIAutomationTextPattern, IUIAutomationTextPattern2, IUIAutomationTextRange,
            IUIAutomationTreeWalker, TextPatternRangeEndpoint_End as END,
            TextPatternRangeEndpoint_Start as START, TextUnit, TextUnit_Character, TextUnit_Line, TextUnit_Word,
            UIA_CONTROLTYPE_ID, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
            UIA_IsPasswordPropertyId, UIA_ProcessIdPropertyId, UIA_RuntimeIdPropertyId, UIA_TextPattern2Id,
            UIA_TextPatternId, UIA_ValueIsReadOnlyPropertyId,
        },
    },
    core::{BOOL, Result},
};

use crate::{
    hover::read::{Failed, runtime_id, timed},
    range_guard::{TextElement, Tools, guard, rules::range_allowed},
};

/// The most control-view parents the range guard walks up to the focused element; the reader
/// thread's limit, as web editors nest deeply.
const CARET_WALK: usize = 32;

/// What every caret read uses, made once on the focus thread.
pub(super) struct CaretTools {
    /// The focused element: its password flag, type, process, read-only state and runtime id, and
    /// both Text patterns. No value property.
    element: IUIAutomationCacheRequest,
    /// The elements the range guard looks at: `IsPassword` and the runtime id.
    around: IUIAutomationCacheRequest,
    walker: IUIAutomationTreeWalker,
    /// `IsPassword == true`.
    password_condition: IUIAutomationCondition,
}

impl CaretTools {
    pub(super) fn new(uia: &IUIAutomation) -> Result<Self> {
        let element = unsafe { uia.CreateCacheRequest() }?;
        for property in [
            UIA_IsPasswordPropertyId,
            UIA_ControlTypePropertyId,
            UIA_ProcessIdPropertyId,
            UIA_ValueIsReadOnlyPropertyId,
            UIA_RuntimeIdPropertyId,
        ] {
            unsafe { element.AddProperty(property) }?;
        }
        for pattern in [UIA_TextPattern2Id, UIA_TextPatternId] {
            unsafe { element.AddPattern(pattern) }?;
        }
        let around = unsafe { uia.CreateCacheRequest() }?;
        for property in [UIA_IsPasswordPropertyId, UIA_RuntimeIdPropertyId] {
            unsafe { around.AddProperty(property) }?;
        }
        let walker = unsafe { uia.ControlViewWalker() }?;
        let password_condition = unsafe { uia.CreatePropertyCondition(UIA_IsPasswordPropertyId, &true.into()) }?;
        Ok(Self { element, around, walker, password_condition })
    }
}

/// How a caret read ended, for the `[focus]` line. Only `Spoken` publishes anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Spoken,
    /// The element says it is a password field.
    Password,
    /// The element's password flag could not be read.
    CantTell,
    /// Not an Edit, or a Document that does not say it is writable (ADR 0021 condition 2).
    NotEditable,
    /// The focused element belongs to another process than the key was let through for.
    OtherApp,
    /// `GetCaretRange` said the control does not have keyboard focus.
    Inactive,
    NoTextPattern,
    /// The Text pattern gave no caret or selection range.
    NoCaret,
    /// The text at the caret lies outside the focused element (ADR 0038), and is not the unit at
    /// the end of its text (ADR 0048).
    Outside,
    /// The range guard refused it: some of it may be a password field's (ADR 0038).
    Refused,
    /// A call failed in another way.
    Failed,
    /// A call timed out: the window is marked hung.
    TimedOut,
    /// The window was marked hung by an earlier read: no call made.
    Hung,
    /// The focus thread has no UI Automation, or the caret request could not be made.
    NoUia,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Self::Spoken => "spoken",
            Self::Password => "not spoken: password",
            Self::CantTell => "not spoken: can't tell",
            Self::NotEditable => "not spoken: not editable text",
            Self::OtherApp => "not spoken: another program",
            Self::Inactive => "not spoken: caret not active",
            Self::NoTextPattern => "not spoken: no text pattern",
            Self::NoCaret => "not spoken: no caret",
            Self::Outside => "not spoken: outside the field",
            Self::Refused => "not spoken: may hold a password",
            Self::Failed => "not spoken: a call failed",
            Self::TimedOut => "not spoken: timed out",
            Self::Hung => "not spoken: window hung",
            Self::NoUia => "not spoken: no UI Automation",
        }
    }
}

/// The element's control type, as far as condition 2 cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextKind {
    Edit,
    Document,
    Other,
}

impl TextKind {
    fn of(id: UIA_CONTROLTYPE_ID) -> Self {
        match id {
            id if id == UIA_EditControlTypeId => Self::Edit,
            id if id == UIA_DocumentControlTypeId => Self::Document,
            _ => Self::Other,
        }
    }
}

/// What the cached read of the focused element said. `None` for a property that could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Element {
    pub password: Option<bool>,
    pub kind: Option<TextKind>,
    pub read_only: Option<bool>,
    pub pid: Option<u32>,
}

/// ADR 0021's conditions 1 to 3, the password flag first.
pub(super) fn element_verdict(element: &Element, app_pid: u32) -> std::result::Result<(), Outcome> {
    match element.password {
        Some(false) => {}
        Some(true) => return Err(Outcome::Password),
        None => return Err(Outcome::CantTell),
    }
    let editable = match element.kind {
        Some(TextKind::Edit) => true,
        // A read-only document (a web page, a PDF) is Phase 12; one that can't say is treated so.
        Some(TextKind::Document) => element.read_only == Some(false),
        Some(TextKind::Other) | None => false,
    };
    if !editable {
        return Err(Outcome::NotEditable);
    }
    if element.pid != Some(app_pid) {
        return Err(Outcome::OtherApp);
    }
    Ok(())
}

/// ADR 0021's condition 4: `active` is `GetCaretRange`'s `isActive`, `None` on the `GetSelection`
/// path, where there is none to check.
pub(super) fn active_verdict(active: Option<bool>) -> std::result::Result<(), Outcome> {
    if active == Some(false) { Err(Outcome::Inactive) } else { Ok(()) }
}

/// Which ends of a range to move so that it lies inside the focused element's own text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Fit {
    pub move_start: bool,
    pub move_end: bool,
}

/// How a range fits in the focused element's `DocumentRange` (ADR 0038), from four
/// `CompareEndpoints` answers (negative: the range's endpoint is earlier). `None` when it lies
/// outside. A range that starts exactly at the document's end is kept: there the caret is at the
/// end of the text, and nothing is left of the range once its end is moved.
pub(super) fn fit(
    start_to_doc_end: i32,
    end_to_doc_start: i32,
    start_to_doc_start: i32,
    end_to_doc_end: i32,
) -> Option<Fit> {
    if start_to_doc_end > 0 || end_to_doc_start < 0 {
        return None;
    }
    Some(Fit { move_start: start_to_doc_start < 0, move_end: end_to_doc_end > 0 })
}

/// Whether a unit that starts after the document's end is the one at the end of the field (ADR
/// 0048), from two `CompareEndpoints` answers against the same unit taken at the document's end:
/// it ends where that one ends and does not start before it. A browser's text box answers so for
/// End and Right at the end of its text (1, 0); there is no text there, which is "blank".
pub(super) fn at_end_unit(start_to_start: i32, end_to_end: i32) -> bool {
    start_to_start >= 0 && end_to_end == 0
}

/// The `[focus]` line for one read. It takes no text, so it can never print one.
pub(super) fn log_line(unit: CaretUnit, exe: &str, outcome: Outcome, ms: u128) -> String {
    format!("[focus] caret {} in {exe}: {}, {ms} ms", unit.name(), outcome.name())
}

/// One caret read for `request`. `Ok` holds the text to publish; `Err` says why there is none.
pub(super) fn read(
    uia: &IUIAutomation,
    tools: &CaretTools,
    request: &CaretRead,
) -> std::result::Result<String, Outcome> {
    let element = timed(|| unsafe { uia.GetFocusedElementBuildCache(&tools.element) })?;
    element_verdict(&cached(&element), request.app.pid)?;

    let caret = caret_range(&element)?;
    active_verdict(caret.active)?;

    let range = unit_range(&caret.range, request.unit)?;
    if !fit_to_document(&range, &caret.pattern, request.unit)? {
        return Ok(String::new());
    }
    guarded_text(tools, &element, &caret.pattern, &range)
}

/// A failed call: a timeout marks the window hung.
impl From<Failed> for Outcome {
    fn from(Failed { hung }: Failed) -> Self {
        if hung { Self::TimedOut } else { Self::Failed }
    }
}

/// The cached properties, nothing more fetched.
fn cached(element: &IUIAutomationElement) -> Element {
    Element {
        password: unsafe { element.CachedIsPassword() }.ok().map(|b| b.as_bool()),
        kind: unsafe { element.CachedControlType() }.ok().map(TextKind::of),
        read_only: unsafe { element.GetCachedPropertyValue(UIA_ValueIsReadOnlyPropertyId) }
            .ok()
            .and_then(variant_bool),
        pid: unsafe { element.CachedProcessId() }.ok().and_then(|p| u32::try_from(p).ok()),
    }
}

/// A VT_BOOL's value; anything else (UIA's "not supported" value is a VT_UNKNOWN) is `None`. The
/// VARIANT is cleared either way.
fn variant_bool(mut v: VARIANT) -> Option<bool> {
    // SAFETY: `vt` says which union field is live; `boolVal` is read only for VT_BOOL.
    let value = unsafe {
        let inner = &v.Anonymous.Anonymous;
        (inner.vt == VT_BOOL).then(|| inner.Anonymous.boolVal.as_bool())
    };
    let _ = unsafe { VariantClear(&mut v) };
    value
}

/// The caret, and the Text pattern it came from.
struct Caret {
    pattern: IUIAutomationTextPattern,
    range: IUIAutomationTextRange,
    /// `GetCaretRange`'s `isActive`; `None` on the `GetSelection` path.
    active: Option<bool>,
}

/// The caret from the element's cached Text patterns: `GetCaretRange`, else the first selection
/// range (degenerate at the insertion point when nothing is selected).
fn caret_range(element: &IUIAutomationElement) -> std::result::Result<Caret, Outcome> {
    // A failure here means there is no caret, unless it timed out.
    let no_caret = |Failed { hung }: Failed| if hung { Outcome::TimedOut } else { Outcome::NoCaret };
    if let Ok(pattern) = unsafe { element.GetCachedPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) } {
        let mut active = BOOL(0);
        let range = timed(|| unsafe { pattern.GetCaretRange(&mut active) }).map_err(no_caret)?;
        return Ok(Caret { pattern: (*pattern).clone(), range, active: Some(active.as_bool()) });
    }
    let Ok(pattern) = (unsafe { element.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }) else {
        return Err(Outcome::NoTextPattern);
    };
    let ranges = timed(|| unsafe { pattern.GetSelection() }).map_err(no_caret)?;
    if timed(|| unsafe { ranges.Length() }).map_err(no_caret)? == 0 {
        return Err(Outcome::NoCaret);
    }
    let range = timed(|| unsafe { ranges.GetElement(0) }).map_err(no_caret)?;
    Ok(Caret { pattern, range, active: None })
}

fn text_unit(unit: CaretUnit) -> TextUnit {
    match unit {
        CaretUnit::Character => TextUnit_Character,
        CaretUnit::Word => TextUnit_Word,
        CaretUnit::Line => TextUnit_Line,
    }
}

/// The unit at the caret: a copy collapsed to its start, expanded. Nothing is read.
fn unit_range(
    caret: &IUIAutomationTextRange,
    unit: CaretUnit,
) -> std::result::Result<IUIAutomationTextRange, Failed> {
    let range = timed(|| unsafe { caret.Clone() })?;
    timed(|| unsafe { range.MoveEndpointByRange(END, &range, START) })?;
    timed(|| unsafe { range.ExpandToEnclosingUnit(text_unit(unit)) })?;
    Ok(range)
}

/// Cuts `range` to the focused element's own text ([`fit`]). False when nothing is left of it: the
/// caret is at the end of the text, or the text is empty. A range that starts after the document's
/// end is also "nothing left" when it is the unit at the end of the field ([`at_end_unit`], ADR
/// 0048); any other range outside the document is `Outside`. Nothing is read either way.
fn fit_to_document(
    range: &IUIAutomationTextRange,
    pattern: &IUIAutomationTextPattern,
    unit: CaretUnit,
) -> std::result::Result<bool, Outcome> {
    let document = timed(|| unsafe { pattern.DocumentRange() })?;
    let to = |end, document_end| timed(|| unsafe { range.CompareEndpoints(end, &document, document_end) });
    let start_to_doc_end = to(START, END)?;
    let Some(fit) = fit(start_to_doc_end, to(END, START)?, to(START, START)?, to(END, END)?) else {
        if start_to_doc_end <= 0 {
            // The range ends before the document starts.
            return Err(Outcome::Outside);
        }
        // The same unit taken at the document's end.
        let at_end = timed(|| unsafe { document.Clone() })?;
        timed(|| unsafe { at_end.MoveEndpointByRange(START, &at_end, END) })?;
        timed(|| unsafe { at_end.ExpandToEnclosingUnit(text_unit(unit)) })?;
        let start_to_start = timed(|| unsafe { range.CompareEndpoints(START, &at_end, START) })?;
        let end_to_end = timed(|| unsafe { range.CompareEndpoints(END, &at_end, END) })?;
        return if at_end_unit(start_to_start, end_to_end) { Ok(false) } else { Err(Outcome::Outside) };
    };
    if fit.move_start {
        timed(|| unsafe { range.MoveEndpointByRange(START, &document, START) })?;
    }
    if fit.move_end {
        timed(|| unsafe { range.MoveEndpointByRange(END, &document, END) })?;
    }
    Ok(timed(|| unsafe { range.CompareEndpoints(END, range, START) })? > 0)
}

/// The range's text with the cap, once the range guard allows it. The only call of `GetText` here.
fn guarded_text(
    tools: &CaretTools,
    element: &IUIAutomationElement,
    pattern: &IUIAutomationTextPattern,
    range: &IUIAutomationTextRange,
) -> std::result::Result<String, Outcome> {
    let id = runtime_id(element);
    let guard_tools = Tools {
        walker: &tools.walker,
        request: &tools.around,
        password_condition: &tools.password_condition,
        walk: CARET_WALK,
    };
    let focused = TextElement { pattern, id: id.as_deref(), path: &[] };
    if !range_allowed(&guard(&guard_tools, &focused, range)?.facts) {
        return Err(Outcome::Refused);
    }
    let cap = CARET_LINE_MAX + 1;
    let text = timed(|| unsafe { range.GetText(cap as i32) })?.to_string();
    // In case a provider ignores the cap.
    Ok(text.chars().take(cap).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: u32 = 1234;

    fn edit() -> Element {
        Element { password: Some(false), kind: Some(TextKind::Edit), read_only: Some(false), pid: Some(APP) }
    }

    #[test]
    fn only_is_password_false_speaks() {
        assert_eq!(element_verdict(&edit(), APP), Ok(()));
        let password = Element { password: Some(true), ..edit() };
        assert_eq!(element_verdict(&password, APP), Err(Outcome::Password));
        let cant_tell = Element { password: None, ..edit() };
        assert_eq!(element_verdict(&cant_tell, APP), Err(Outcome::CantTell));
        // The password flag is checked before anything else.
        let all_wrong = Element { password: None, kind: None, read_only: None, pid: None };
        assert_eq!(element_verdict(&all_wrong, APP), Err(Outcome::CantTell));
    }

    #[test]
    fn edit_or_a_writable_document_only() {
        // Brave's text boxes and address bar say read-only no; an Edit speaks either way (ADR 0021).
        assert_eq!(element_verdict(&Element { read_only: Some(true), ..edit() }, APP), Ok(()));
        assert_eq!(element_verdict(&Element { read_only: None, ..edit() }, APP), Ok(()));
        // Notepad's text area is a writable Document; a web page is a read-only one.
        let document = |read_only| Element { kind: Some(TextKind::Document), read_only, ..edit() };
        assert_eq!(element_verdict(&document(Some(false)), APP), Ok(()));
        assert_eq!(element_verdict(&document(Some(true)), APP), Err(Outcome::NotEditable));
        assert_eq!(element_verdict(&document(None), APP), Err(Outcome::NotEditable));
        // Terminal's Text, Explorer's Pane, a link, or no type at all.
        for kind in [Some(TextKind::Other), None] {
            assert_eq!(element_verdict(&Element { kind, ..edit() }, APP), Err(Outcome::NotEditable));
        }
    }

    #[test]
    fn another_process_speaks_nothing() {
        assert_eq!(element_verdict(&Element { pid: Some(APP + 1), ..edit() }, APP), Err(Outcome::OtherApp));
        assert_eq!(element_verdict(&Element { pid: None, ..edit() }, APP), Err(Outcome::OtherApp));
    }

    #[test]
    fn an_inactive_caret_speaks_nothing_and_no_is_active_is_fine() {
        assert_eq!(active_verdict(Some(true)), Ok(()));
        assert_eq!(active_verdict(Some(false)), Err(Outcome::Inactive));
        // Brave's Edit fields answer only through `GetSelection`.
        assert_eq!(active_verdict(None), Ok(()));
    }

    /// `fit` for a range and a document given as places in a text.
    fn fitted(range: (i32, i32), document: (i32, i32)) -> Option<Fit> {
        fit(range.0 - document.1, range.1 - document.0, range.0 - document.0, range.1 - document.1)
    }

    fn moves(move_start: bool, move_end: bool) -> Option<Fit> {
        Some(Fit { move_start, move_end })
    }

    #[test]
    fn fit_inside_or_equal_moves_nothing() {
        assert_eq!(fitted((12, 15), (10, 20)), moves(false, false));
        assert_eq!(fitted((10, 20), (10, 20)), moves(false, false));
    }

    #[test]
    fn fit_over_either_end_moves_it() {
        assert_eq!(fitted((5, 15), (10, 20)), moves(true, false));
        assert_eq!(fitted((15, 25), (10, 20)), moves(false, true));
        assert_eq!(fitted((5, 25), (10, 20)), moves(true, true));
    }

    #[test]
    fn fit_starting_at_the_end_is_kept() {
        // End in a text box: the character after the caret is the next field's.
        assert_eq!(fitted((20, 21), (10, 20)), moves(false, true));
        assert_eq!(fitted((20, 20), (10, 20)), moves(false, false));
    }

    #[test]
    fn fit_outside_is_none() {
        assert_eq!(fitted((21, 25), (10, 20)), None);
        assert_eq!(fitted((2, 9), (10, 20)), None);
    }

    #[test]
    fn fit_empty_field() {
        assert_eq!(fitted((10, 10), (10, 10)), moves(false, false));
        assert_eq!(fitted((10, 11), (10, 10)), moves(false, true));
    }

    #[test]
    fn at_end_unit_same_unit() {
        // Notepad's numbers, and what ADR 0047 expected.
        assert!(at_end_unit(0, 0));
    }

    #[test]
    fn at_end_unit_later_start_same_end() {
        // Brave and Edge, End and Right at the end of a text box (measured 2026-12-25).
        assert!(at_end_unit(1, 0));
    }

    #[test]
    fn at_end_unit_earlier_start() {
        assert!(!at_end_unit(-1, 0));
    }

    #[test]
    fn at_end_unit_other_end() {
        for (start, end) in [(1, 1), (0, 1), (1, -1), (0, -1)] {
            assert!(!at_end_unit(start, end), "{start} {end}");
        }
    }

    #[test]
    fn failed_call_outcomes() {
        assert_eq!(Outcome::from(Failed { hung: true }), Outcome::TimedOut);
        assert_eq!(Outcome::from(Failed { hung: false }), Outcome::Failed);
    }

    #[test]
    fn control_types_map_to_text_kinds() {
        assert_eq!(TextKind::of(UIA_EditControlTypeId), TextKind::Edit);
        assert_eq!(TextKind::of(UIA_DocumentControlTypeId), TextKind::Document);
        assert_eq!(TextKind::of(windows::Win32::UI::Accessibility::UIA_TextControlTypeId), TextKind::Other);
    }

    #[test]
    fn the_log_line_names_unit_outcome_and_ms_only() {
        assert_eq!(
            log_line(CaretUnit::Line, "notepad.exe", Outcome::Spoken, 4),
            "[focus] caret line in notepad.exe: spoken, 4 ms"
        );
        assert_eq!(
            log_line(CaretUnit::Character, "brave.exe", Outcome::Password, 12),
            "[focus] caret character in brave.exe: not spoken: password, 12 ms"
        );
    }

    #[test]
    fn new_outcomes_log_no_text() {
        assert_eq!(
            log_line(CaretUnit::Line, "brave.exe", Outcome::Refused, 9),
            "[focus] caret line in brave.exe: not spoken: may hold a password, 9 ms"
        );
        assert_eq!(
            log_line(CaretUnit::Word, "brave.exe", Outcome::Outside, 3),
            "[focus] caret word in brave.exe: not spoken: outside the field, 3 ms"
        );
    }
}
