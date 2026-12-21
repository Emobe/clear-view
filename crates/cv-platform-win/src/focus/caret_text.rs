//! The caret text read (ADR 0021, roadmap 10.4c). When the typing gate lets a navigation key through
//! and asks for a `CaretRead`, the focus thread reads the character, word or line at the caret of
//! the focused element, the same read the 10.4a probe measured:
//!
//! 1. One `GetFocusedElementBuildCache` with `IsPassword`, the control type, the process id,
//!    `ValueIsReadOnly` and both Text patterns in the request.
//! 2. [`element_verdict`]: the element says `IsPassword` false in that same read ("can't tell"
//!    speaks nothing), it is editable text (Edit, or a Document that says it is not read-only), and
//!    it belongs to the app the gate let the key through for.
//! 3. The caret: `TextPattern2.GetCaretRange`, else the first `TextPattern.GetSelection` range;
//!    [`active_verdict`]: where `GetCaretRange` answered, `isActive` is true.
//! 4. A copy of the caret range collapsed to its start, `ExpandToEnclosingUnit` by the key's unit,
//!    and one `GetText` capped at `CARET_LINE_MAX` plus one character, so a cut can be told.
//!
//! Every call runs with the focus thread's 500 ms UI Automation timeouts; a timeout stops the read
//! and marks the window hung, as a focus read does. Nothing here logs or formats the text: it
//! leaves only inside `CoreEvent::CaretText`'s `HiddenText`. The checks are pure and tested here;
//! what is spoken is built in cv-core (`wording::caret_text`).

use std::time::Instant;

use cv_core::{CaretRead, CaretUnit, wording::CARET_LINE_MAX};
use windows::{
    Win32::{
        System::Variant::{VARIANT, VT_BOOL, VariantClear},
        UI::Accessibility::{
            IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement, IUIAutomationTextPattern,
            IUIAutomationTextPattern2, IUIAutomationTextRange, TextPatternRangeEndpoint_End,
            TextPatternRangeEndpoint_Start, TextUnit, TextUnit_Character, TextUnit_Line, TextUnit_Word,
            UIA_CONTROLTYPE_ID, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
            UIA_IsPasswordPropertyId, UIA_ProcessIdPropertyId, UIA_TextPattern2Id, UIA_TextPatternId,
            UIA_ValueIsReadOnlyPropertyId,
        },
    },
    core::{BOOL, Error, Result},
};

use super::map::is_hung;
use crate::caret::UIA_TIMEOUT_MS;

/// The cache request every caret read uses: the element's password flag, type, process and
/// read-only state, and both Text patterns. No value property.
pub(super) fn request(uia: &IUIAutomation) -> Result<IUIAutomationCacheRequest> {
    let request = unsafe { uia.CreateCacheRequest() }?;
    for property in [
        UIA_IsPasswordPropertyId,
        UIA_ControlTypePropertyId,
        UIA_ProcessIdPropertyId,
        UIA_ValueIsReadOnlyPropertyId,
    ] {
        unsafe { request.AddProperty(property) }?;
    }
    for pattern in [UIA_TextPattern2Id, UIA_TextPatternId] {
        unsafe { request.AddPattern(pattern) }?;
    }
    Ok(request)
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

/// The `[focus]` line for one read. It takes no text, so it can never print one.
pub(super) fn log_line(unit: CaretUnit, exe: &str, outcome: Outcome, ms: u128) -> String {
    format!("[focus] caret {} in {exe}: {}, {ms} ms", unit.name(), outcome.name())
}

/// One caret read for `request`. `Ok` holds the text to publish; `Err` says why there is none.
pub(super) fn read(
    uia: &IUIAutomation,
    cache: &IUIAutomationCacheRequest,
    request: &CaretRead,
) -> std::result::Result<String, Outcome> {
    let started = Instant::now();
    // A failed call: a timeout marks the window hung, anything else is `otherwise`.
    let fail = |e: Error, otherwise: Outcome| {
        if is_hung(e.code().0, started.elapsed().as_millis() as u64, UIA_TIMEOUT_MS) {
            Outcome::TimedOut
        } else {
            otherwise
        }
    };

    let element = unsafe { uia.GetFocusedElementBuildCache(cache) }.map_err(|e| fail(e, Outcome::Failed))?;
    element_verdict(&cached(&element), request.app.pid)?;

    let (caret, active) = caret_range(&element).map_err(|(e, outcome)| match e {
        Some(e) => fail(e, outcome),
        None => outcome,
    })?;
    active_verdict(active)?;

    unit_text(&caret, request.unit).map_err(|e| fail(e, Outcome::Failed))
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

/// The caret range and `isActive` from the element's cached Text patterns: `GetCaretRange`, else
/// the first selection range (degenerate at the insertion point when nothing is selected).
type CaretError = (Option<Error>, Outcome);

fn caret_range(
    element: &IUIAutomationElement,
) -> std::result::Result<(IUIAutomationTextRange, Option<bool>), CaretError> {
    if let Ok(pattern) = unsafe { element.GetCachedPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) } {
        let mut active = BOOL(0);
        let range = unsafe { pattern.GetCaretRange(&mut active) }.map_err(|e| (Some(e), Outcome::NoCaret))?;
        return Ok((range, Some(active.as_bool())));
    }
    let Ok(pattern) = (unsafe { element.GetCachedPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }) else {
        return Err((None, Outcome::NoTextPattern));
    };
    let ranges = unsafe { pattern.GetSelection() }.map_err(|e| (Some(e), Outcome::NoCaret))?;
    if unsafe { ranges.Length() }.map_err(|e| (Some(e), Outcome::NoCaret))? == 0 {
        return Err((None, Outcome::NoCaret));
    }
    let range = unsafe { ranges.GetElement(0) }.map_err(|e| (Some(e), Outcome::NoCaret))?;
    Ok((range, None))
}

fn text_unit(unit: CaretUnit) -> TextUnit {
    match unit {
        CaretUnit::Character => TextUnit_Character,
        CaretUnit::Word => TextUnit_Word,
        CaretUnit::Line => TextUnit_Line,
    }
}

/// The unit at the caret: a copy collapsed to its start, expanded, read with the cap.
fn unit_text(caret: &IUIAutomationTextRange, unit: CaretUnit) -> Result<String> {
    let range = unsafe { caret.Clone() }?;
    unsafe { range.MoveEndpointByRange(TextPatternRangeEndpoint_End, &range, TextPatternRangeEndpoint_Start) }?;
    unsafe { range.ExpandToEnclosingUnit(text_unit(unit)) }?;
    let cap = CARET_LINE_MAX + 1;
    let text = unsafe { range.GetText(cap as i32) }?.to_string();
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
}
