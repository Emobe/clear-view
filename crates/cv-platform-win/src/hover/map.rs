//! The hover thread's pure rules (ADR 0022, 0023, 0025, 0026, 0027, 0031): the read plan, the hung
//! root, the password mark, what a refused range speaks instead, the IAccessible2 rules, the value
//! echo rule, the search in a .NET text box (ADR 0054), the hit test, the keys, the stale check and the log line. No Windows calls, so all of
//! it is unit-tested. The range guard's rules are in range_guard/rules.rs.

use std::time::Duration;

use cv_core::{PointerUnit, Role, ScreenPoint, ScreenRect, focus::value_allowed, wording::CARET_LINE_MAX};
use windows::Win32::{
    System::Variant::{VARIANT, VT_BSTR, VT_EMPTY, VT_I4},
    UI::WindowsAndMessaging::{CHILDID_SELF, STATE_SYSTEM_PROTECTED},
};

use super::ia2_iface::{IA2_TEXT_BOUNDARY_LINE, IA2_TEXT_BOUNDARY_WORD};
use crate::focus::map::key_of;

/// How far the pointer may move from where it stopped and still be resting, in physical pixels on
/// either axis (ADR 0022).
pub(super) const HOVER_RADIUS: i32 = 3;
/// The most control-view parents looked at for a Text pattern (ADR 0022).
pub(super) const HOVER_WALK: usize = 8;
/// `GetText` cap for a word (ADR 0022). A line is capped at `CARET_LINE_MAX + 1`.
pub(super) const WORD_CAP: usize = 64;
/// How long the search for the text at a point may go on (ADR 0054).
pub(super) const SEARCH_MAX: Duration = Duration::from_millis(150);

/// Whether `p` has left the radius around `anchor`.
pub(super) fn moved_away(anchor: ScreenPoint, p: ScreenPoint) -> bool {
    (p.x - anchor.x).abs() > HOVER_RADIUS || (p.y - anchor.y).abs() > HOVER_RADIUS
}

/// The `GetText` cap for `unit`, in characters.
pub(super) fn text_cap(unit: PointerUnit) -> usize {
    match unit {
        PointerUnit::Word => WORD_CAP,
        PointerUnit::Line => CARET_LINE_MAX + 1,
    }
}

/// What a rest does with the root window under the point, before any UI Automation call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Plan {
    /// No root window, or one in our own process (overlay, pan window, settings panel): no UI
    /// Automation call, so no `WM_GETOBJECT` reaches our main thread (ADR 0023).
    Own,
    /// A call into this root timed out and the pointer has not rested over another root since.
    Hung,
    Read,
}

/// `root` is the root window under the point and `root_pid` its process; `hung` the root a call
/// last timed out in, already cleared by [`clear_hung`].
pub(super) fn read_plan(root: Option<isize>, root_pid: u32, own_pid: u32, hung: Option<isize>) -> Plan {
    match root {
        None => Plan::Own,
        Some(_) if root_pid == own_pid => Plan::Own,
        Some(r) if hung == Some(r) => Plan::Hung,
        Some(_) => Plan::Read,
    }
}

/// A hung root is skipped until the pointer rests over a different root (ADR 0022).
pub(super) fn clear_hung(hung: Option<isize>, root: Option<isize>) -> Option<isize> {
    hung.filter(|h| root == Some(*h))
}

/// The password mark on an Element (ADR 0023): set unless `IsPassword` was read as false.
pub(super) fn password_mark(is_password: Option<bool>) -> bool {
    is_password != Some(false)
}

/// Text may be read only when the element under the point and the element holding the Text
/// pattern both say `IsPassword` false (ADR 0022 step 4). "Can't tell" counts as a password.
pub(super) fn text_allowed(point: Option<bool>, holder: Option<bool>) -> bool {
    value_allowed(point, holder) && value_allowed(holder, point)
}

/// With no Text element, the value of the element under the point may be fetched and spoken only
/// when it is an Edit whose cached `IsPassword` is `false` (ADR 0026 step 1). "Can't tell" counts
/// as a password.
pub(super) fn value_echo_allowed(role: Role, point_password: Option<bool>) -> bool {
    role == Role::Edit && point_password == Some(false)
}

/// Whether `RangeFromPoint` must not be called on this element: in a .NET `TextBox` it crashes in the
/// other program, whose window then stands still while Windows writes a crash report (ADR 0054,
/// B-012, dotnet/winforms#15043). A WinForms `RichTextBox` is a Document and is fine.
pub(crate) fn point_crashes(role: Role, framework: &str) -> bool {
    role == Role::Edit && framework == "WinForm"
}

/// How a search through the lines or the words of a text ended (ADR 0054).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Search {
    /// The unit looked at last contains the point.
    Hit,
    /// None does; `rects` is how many rectangles they had.
    Miss { rects: usize },
}

/// Goes through units until a rectangle of one contains `p`. `next` moves to the next unit and gives
/// its rectangles, or `None` at the end of the text or of the time.
pub(super) fn search<E>(
    p: ScreenPoint,
    mut next: impl FnMut() -> Result<Option<Vec<ScreenRect>>, E>,
) -> Result<Search, E> {
    let mut seen = 0;
    while let Some(rects) = next()? {
        if hit(&rects, p).is_some() {
            return Ok(Search::Hit);
        }
        seen += rects.len();
    }
    Ok(Search::Miss { rects: seen })
}

/// The string in a `UIA_ValueValuePropertyId` variant: `VT_BSTR` gives it, anything else (empty,
/// the reserved "not supported" value, another type) `None` (ADR 0026 step 3). Reads only; the
/// caller clears the variant.
pub(super) fn bstr_value(variant: &VARIANT) -> Option<String> {
    // SAFETY: the union field read is the one `vt` says is set.
    unsafe {
        let inner = &*variant.Anonymous.Anonymous;
        (inner.vt == VT_BSTR).then(|| inner.Anonymous.bstrVal.to_string())
    }
}

/// One element the guard looked at: its cached `IsPassword` and bounding rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Guarded {
    pub(super) password: Option<bool>,
    pub(super) rect: Option<ScreenRect>,
}

/// The element a refused range speaks instead (ADR 0031), by index into the lists given to
/// [`refusal_pick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pick {
    Body(usize),
    Last(usize),
    Field(usize),
}

/// The first, in this order, whose rectangle contains `p`: elements around the range's body not
/// saying `IsPassword` false, outermost first; the same around its last character; fields that
/// overlap the range. `None`: the element under the point is spoken. `body` and `last` are
/// innermost first, as the walk gives them.
pub(super) fn refusal_pick(
    body: &[Guarded],
    last: &[Guarded],
    fields: &[Option<ScreenRect>],
    p: ScreenPoint,
) -> Option<Pick> {
    let holds = |rect: Option<ScreenRect>| rect.is_some_and(|r| r.contains(p));
    let outermost = |chain: &[Guarded]| chain.iter().rposition(|g| g.password != Some(false) && holds(g.rect));
    outermost(body)
        .map(Pick::Body)
        .or_else(|| outermost(last).map(Pick::Last))
        .or_else(|| fields.iter().position(|r| holds(*r)).map(Pick::Field))
}

/// Root window classes whose text is read through IAccessible2 when UI Automation finds no Text
/// element (ADR 0025): LibreOffice.
pub(super) const IA2_CLASSES: &[&str] = &["SALFRAME"];

/// The object character: an embedded object, perhaps a form field (ADR 0025 step 7).
const OBJECT_CHAR: char = '\u{FFFC}';

/// Whether a root window of class `class` is read through IAccessible2 (ADR 0025).
pub(super) fn ia2_class(class: &str) -> bool {
    IA2_CLASSES.contains(&class)
}

/// What the IAccessible2 chain check found (ADR 0025 step 4): `accState` of the object under the
/// point and each `accParent` up to and including the first with role document, innermost first
/// (`None` when unreadable), and whether that document was reached within `HOVER_WALK` steps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Ia2Facts {
    pub(super) states: Vec<Option<u32>>,
    pub(super) reached: bool,
}

/// IAccessible2 text may be read only when the chain reached the document and every state on it
/// was read and has no `STATE_SYSTEM_PROTECTED` (ADR 0025 step 6). "Can't tell" counts as a
/// password, so the default (nothing known) refuses.
pub(super) fn ia2_allowed(facts: &Ia2Facts) -> bool {
    facts.reached
        && !facts.states.is_empty()
        && facts.states.iter().all(|s| s.is_some_and(|s| s & STATE_SYSTEM_PROTECTED == 0))
}

/// The chain check (ADR 0027), run before any character is asked for: a chain that never reached
/// a document is not document text (a menu, the status bar), `NotDocument`; one that reached it
/// but is not [`ia2_allowed`] is `Refused`.
pub(super) fn ia2_chain_check(facts: &Ia2Facts) -> Result<(), Ia2Miss> {
    if !facts.reached {
        Err(Ia2Miss::NotDocument)
    } else if !ia2_allowed(facts) {
        Err(Ia2Miss::Refused)
    } else {
        Ok(())
    }
}

/// Whether the child `AccessibleObjectFromPoint` gave means the object itself (ADR 0027): an
/// empty variant, which LibreOffice 25.2 and later leave when nothing smaller is under the
/// point, or `VT_I4` with `CHILDID_SELF`. `vt` is the variant's type and `value` its `lVal`.
pub(super) fn ia2_child_is_self(vt: u16, value: i32) -> bool {
    vt == VT_EMPTY.0 || (vt == VT_I4.0 && value == CHILDID_SELF as i32)
}

/// The `IA2TextBoundaryType` for `unit`.
pub(super) fn ia2_boundary(unit: PointerUnit) -> i32 {
    match unit {
        PointerUnit::Word => IA2_TEXT_BOUNDARY_WORD,
        PointerUnit::Line => IA2_TEXT_BOUNDARY_LINE,
    }
}

/// Text from `textAtOffset` holding an object character is refused (ADR 0025 step 7).
pub(super) fn ia2_refuses_text(text: &str) -> bool {
    text.contains(OBJECT_CHAR)
}

/// `textAtOffset` has no cap, so the text is cut to the unit's cap here (ADR 0025 step 7).
pub(super) fn cut_to_cap(text: &str, unit: PointerUnit) -> String {
    text.chars().take(text_cap(unit)).collect()
}

/// Why the IAccessible2 read gave no text (ADR 0025).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ia2Miss {
    /// `IsHungAppWindow` said the root is hung; nothing was asked.
    Hung,
    /// No object, a child id, no IAccessible2 or no `IAccessibleText`, or any COM error.
    NoIa2,
    /// The chain never reached a document: a menu or the status bar, not document text
    /// (ADR 0027).
    NotDocument,
    /// No character under the point, or its extents do not contain the point: blank space in a
    /// document.
    NoChar,
    /// The chain check or the object character refused it.
    Refused,
    /// The word or line was empty or only spaces and line ends.
    BlankText,
}

impl Ia2Miss {
    fn describe(self) -> &'static str {
        match self {
            Self::Hung => "ia2 hung",
            Self::NoIa2 => "ia2 none",
            Self::NotDocument => "ia2 not document",
            Self::NoChar => "ia2 no char",
            Self::Refused => "ia2 refused",
            Self::BlankText => "ia2 blank text",
        }
    }
}

/// The first of the unit's rectangles that contains `p`: `RangeFromPoint` gives the nearest text
/// even over blank space, so no hit means nothing is under the pointer.
pub(super) fn hit(rects: &[ScreenRect], p: ScreenPoint) -> Option<ScreenRect> {
    rects.iter().copied().find(|r| r.contains(p))
}

/// The key of text under the pointer: the Text element's runtime id, the rectangle hit and the
/// text. Equal keys mean the same words in the same place (ADR 0022).
pub(super) fn text_key(runtime_id: Option<&[i32]>, rect: ScreenRect, text: &str) -> u64 {
    let id = runtime_id.unwrap_or_default().iter().flat_map(|part| part.to_le_bytes());
    let rect = [rect.left, rect.top, rect.width as i32, rect.height as i32].into_iter().flat_map(i32::to_le_bytes);
    key_of(b"text".iter().copied().chain(id).chain(rect).chain(text.bytes()))
}

/// The key of an element: its runtime id, role and name (ADR 0022, 0023).
pub(super) fn element_key(runtime_id: Option<&[i32]>, role: Role, name: &str) -> u64 {
    let id = runtime_id.unwrap_or_default().iter().flat_map(|part| part.to_le_bytes());
    let role = format!("{role:?}");
    key_of(b"element".iter().copied().chain(id).chain(role.bytes()).chain([0]).chain(name.bytes()))
}

/// What a read gives is dropped when, as it ends, the pointer has left the rest's radius, or
/// mouse echo was switched (speech off, or another mode) while it ran (ADR 0022).
pub(super) fn stale(
    anchor: ScreenPoint,
    now: ScreenPoint,
    before: (bool, Option<PointerUnit>),
    after: (bool, Option<PointerUnit>),
) -> bool {
    moved_away(anchor, now) || before != after
}

/// Why a rest said nothing, for the `[hover]` line (B-006a). No text and no names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Why {
    /// No rectangle of the word or line contains the point; `rects` is how many it had.
    Blank { rects: usize },
    /// The element under the point has no name, so it says nothing; `text` is why no text was
    /// spoken first.
    Unnamed { role: Role, text: NoText },
}

/// Why an unnamed element had no text to speak instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoText {
    /// No Text pattern on the element or within `HOVER_WALK` parents.
    NoPattern,
    /// A Text element was found, but the password check refused it (ADR 0022 step 4).
    Refused,
    /// The word or line was only spaces, line ends or an object character.
    BlankText,
    /// No Text element, and the IAccessible2 read gave nothing (ADR 0025).
    Ia2(Ia2Miss),
    /// The Edit's value was to be spoken (ADR 0026, 0054), but was not a string or was blank.
    NoValue,
}

impl Why {
    fn describe(self) -> String {
        match self {
            Self::Blank { rects } => format!("blank ({rects} rects)"),
            Self::Unnamed { role, text } => {
                let text = match text {
                    NoText::NoPattern => "no text pattern",
                    NoText::Refused => "text refused",
                    NoText::BlankText => "blank text",
                    NoText::Ia2(miss) => miss.describe(),
                    NoText::NoValue => "no value",
                };
                format!("unnamed {role:?} ({text})")
            }
        }
    }
}

/// Where published text came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Via {
    /// UI Automation's Text pattern (ADR 0022).
    Uia,
    /// The Text pattern, found line by line in a .NET text box (ADR 0054).
    Lines,
    /// IAccessible2 under a LibreOffice root (ADR 0025).
    Ia2,
    /// The value of an Edit with no Text element (ADR 0026), or where no word's place was found (ADR 0054).
    Value,
}

/// What one rest came to, for the `[hover]` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    /// The word or line under the pointer was published; `via` says where it came from.
    Text { via: Via },
    /// The element was published; `ia2` is why IAccessible2 gave no text, when it was tried.
    Element { ia2: Option<Ia2Miss> },
    /// Nothing to say: blank space, or an element with no name.
    Nothing(Why),
    /// Our own window, or no window.
    Own,
    /// The root under the point is marked hung.
    Hung,
    /// A call timed out; the root is now marked hung.
    TimedOut,
    /// Any other failure. No retry.
    Error,
    /// The pointer moved, or mouse echo was switched, while the read ran.
    Stale,
}

impl Outcome {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Text { .. } => "text",
            Self::Element { .. } => "element",
            Self::Nothing(_) => "none",
            Self::Own => "own",
            Self::Hung => "hung",
            Self::TimedOut => "timed out",
            Self::Error => "error",
            Self::Stale => "stale",
        }
    }
}

/// The `CV_HOVER_LOG` line: outcome, unit, program and ms. Never text or names.
pub(super) fn log_line(outcome: Outcome, unit: PointerUnit, exe: &str, at: ScreenPoint, fg_ours: bool, ms: u128) -> String {
    let exe = if exe.is_empty() { "?" } else { exe };
    let why = match outcome {
        Outcome::Nothing(why) => format!(", {}", why.describe()),
        Outcome::Text { via: Via::Lines } => ", via lines".to_string(),
        Outcome::Text { via: Via::Ia2 } => ", via ia2".to_string(),
        Outcome::Text { via: Via::Value } => ", via value".to_string(),
        Outcome::Element { ia2: Some(miss) } => format!(", {}", miss.describe()),
        _ => String::new(),
    };
    let fg = if fg_ours { ", fg ours" } else { "" };
    format!("[hover] {} ({}) in {exe} at {},{}{why}{fg}, {ms} ms", outcome.name(), unit.name(), at.x, at.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: u32 = 100;

    fn p(x: i32, y: i32) -> ScreenPoint {
        ScreenPoint { x, y }
    }

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    #[test]
    fn own_root_is_own_before_any_read() {
        assert_eq!(read_plan(Some(7), OWN, OWN, None), Plan::Own);
        // Even when it is also the hung one: our own windows are never read.
        assert_eq!(read_plan(Some(7), OWN, OWN, Some(7)), Plan::Own);
    }

    #[test]
    fn no_root_is_own() {
        assert_eq!(read_plan(None, 0, OWN, None), Plan::Own);
    }

    #[test]
    fn hung_root_is_hung() {
        assert_eq!(read_plan(Some(7), 5, OWN, Some(7)), Plan::Hung);
    }

    #[test]
    fn other_root_reads() {
        assert_eq!(read_plan(Some(7), 5, OWN, None), Plan::Read);
        assert_eq!(read_plan(Some(7), 5, OWN, Some(8)), Plan::Read);
    }

    #[test]
    fn a_different_root_clears_hung() {
        assert_eq!(clear_hung(Some(7), Some(7)), Some(7));
        assert_eq!(clear_hung(Some(7), Some(8)), None);
        assert_eq!(clear_hung(Some(7), None), None);
        assert_eq!(clear_hung(None, Some(7)), None);
    }

    #[test]
    fn password_mark_is_true_for_true_or_unreadable() {
        assert!(password_mark(Some(true)));
        assert!(password_mark(None));
        assert!(!password_mark(Some(false)));
    }

    #[test]
    fn text_is_allowed_only_when_both_elements_say_not_password() {
        assert!(text_allowed(Some(false), Some(false)));
        for (point, holder) in [
            (Some(true), Some(false)),
            (Some(false), Some(true)),
            (None, Some(false)),
            (Some(false), None),
            (None, None),
            (Some(true), Some(true)),
        ] {
            assert!(!text_allowed(point, holder), "{point:?} {holder:?}");
        }
    }

    fn g(password: Option<bool>, r: Option<ScreenRect>) -> Guarded {
        Guarded { password, rect: r }
    }

    #[test]
    fn refusal_pick_outermost_chain_first() {
        let big = Some(rect(0, 0, 100, 100));
        let small = Some(rect(10, 10, 20, 20));
        // Innermost first: the small one is the enclosing element, the big one its parent.
        let chain = [g(Some(true), small), g(None, big)];
        assert_eq!(refusal_pick(&chain, &[], &[], p(15, 15)), Some(Pick::Body(1)));
        assert_eq!(refusal_pick(&chain[..1], &[], &[], p(15, 15)), Some(Pick::Body(0)));
        assert_eq!(refusal_pick(&[], &chain, &[], p(15, 15)), Some(Pick::Last(1)));
    }

    #[test]
    fn refusal_pick_body_before_last_before_field() {
        let r = Some(rect(0, 0, 100, 100));
        let bad = [g(Some(true), r)];
        assert_eq!(refusal_pick(&bad, &bad, &[r], p(5, 5)), Some(Pick::Body(0)));
        assert_eq!(refusal_pick(&[], &bad, &[r], p(5, 5)), Some(Pick::Last(0)));
        assert_eq!(refusal_pick(&[], &[], &[None, r], p(5, 5)), Some(Pick::Field(1)));
    }

    #[test]
    fn refusal_pick_skips_false_elements() {
        let r = Some(rect(0, 0, 100, 100));
        let fine = [g(Some(false), r)];
        assert_eq!(refusal_pick(&fine, &[g(None, r)], &[], p(5, 5)), Some(Pick::Last(0)));
        assert_eq!(refusal_pick(&fine, &fine, &[r], p(5, 5)), Some(Pick::Field(0)));
    }

    #[test]
    fn refusal_pick_none_when_no_rect_holds_point() {
        let r = Some(rect(0, 0, 10, 10));
        assert_eq!(refusal_pick(&[g(Some(true), r)], &[g(None, None)], &[r], p(50, 50)), None);
        assert_eq!(refusal_pick(&[], &[], &[], p(0, 0)), None);
    }

    #[test]
    fn hit_only_inside_a_rect() {
        let rects = [rect(0, 0, 10, 10), rect(0, 20, 50, 10)];
        assert_eq!(hit(&rects, p(5, 5)), Some(rects[0]));
        assert_eq!(hit(&rects, p(40, 25)), Some(rects[1]));
        assert_eq!(hit(&rects, p(40, 5)), None, "beside the first line's text");
        assert_eq!(hit(&rects, p(5, 15)), None, "between the lines");
        assert_eq!(hit(&[], p(0, 0)), None);
    }

    #[test]
    fn keys_are_stable_and_differ_by_text_rect_and_id() {
        let id = [42, 1, 2];
        let r = rect(10, 20, 30, 15);
        let k = text_key(Some(&id), r, "hello");
        assert_eq!(k, text_key(Some(&id), r, "hello"));
        assert_ne!(k, text_key(Some(&id), r, "hellp"));
        assert_ne!(k, text_key(Some(&id), rect(10, 40, 30, 15), "hello"), "the same word on another line");
        assert_ne!(k, text_key(Some(&[42, 1, 3]), r, "hello"));
        assert_ne!(k, text_key(None, r, "hello"));

        let e = element_key(Some(&id), Role::Button, "Save");
        assert_eq!(e, element_key(Some(&id), Role::Button, "Save"));
        assert_ne!(e, element_key(Some(&id), Role::Link, "Save"));
        assert_ne!(e, element_key(Some(&id), Role::Button, "Open"));
        assert_ne!(e, element_key(Some(&[7]), Role::Button, "Save"));
    }

    #[test]
    fn stale_when_moved_or_mode_or_speech_changed() {
        let word = (true, Some(PointerUnit::Word));
        assert!(!stale(p(0, 0), p(3, -3), word, word));
        assert!(stale(p(0, 0), p(4, 0), word, word), "moved away");
        assert!(stale(p(0, 0), p(0, 0), word, (true, Some(PointerUnit::Line))), "mode changed");
        assert!(stale(p(0, 0), p(0, 0), word, (false, Some(PointerUnit::Word))), "speech turned off");
        assert!(stale(p(0, 0), p(0, 0), word, (false, None)), "mouse echo turned off");
    }

    #[test]
    fn the_caps_follow_the_adr() {
        assert_eq!(text_cap(PointerUnit::Word), 64);
        assert_eq!(text_cap(PointerUnit::Line), CARET_LINE_MAX + 1);
    }

    #[test]
    fn the_log_line_has_no_text() {
        assert_eq!(
            log_line(Outcome::Text { via: Via::Uia }, PointerUnit::Word, "Notepad.exe", p(194, 152), false, 12),
            "[hover] text (word) in Notepad.exe at 194,152, 12 ms"
        );
        assert_eq!(log_line(Outcome::Own, PointerUnit::Line, "", p(-5, 0), false, 0), "[hover] own (line) in ? at -5,0, 0 ms");
        assert_eq!(Outcome::Nothing(Why::Blank { rects: 0 }).name(), "none");
        assert_eq!(Outcome::Stale.name(), "stale");
    }

    #[test]
    fn log_line_none_blank() {
        let none = Outcome::Nothing(Why::Blank { rects: 3 });
        assert_eq!(
            log_line(none, PointerUnit::Word, "Notepad.exe", p(238, 792), false, 9),
            "[hover] none (word) in Notepad.exe at 238,792, blank (3 rects), 9 ms"
        );
    }

    #[test]
    fn log_line_none_unnamed() {
        for (text, said) in
            [
                (NoText::NoPattern, "no text pattern"),
                (NoText::Refused, "text refused"),
                (NoText::BlankText, "blank text"),
                (NoText::NoValue, "no value"),
            ]
        {
            let none = Outcome::Nothing(Why::Unnamed { role: Role::Pane, text });
            assert_eq!(
                log_line(none, PointerUnit::Line, "Notepad.exe", p(1, 2), false, 4),
                format!("[hover] none (line) in Notepad.exe at 1,2, unnamed Pane ({said}), 4 ms")
            );
        }
    }

    #[test]
    fn log_line_has_point_and_foreground() {
        assert_eq!(
            log_line(Outcome::Element { ia2: None }, PointerUnit::Word, "explorer.exe", p(10, 20), true, 7),
            "[hover] element (word) in explorer.exe at 10,20, fg ours, 7 ms"
        );
        let none = Outcome::Nothing(Why::Blank { rects: 1 });
        assert_eq!(
            log_line(none, PointerUnit::Word, "Notepad.exe", p(10, 20), true, 7),
            "[hover] none (word) in Notepad.exe at 10,20, blank (1 rects), fg ours, 7 ms"
        );
    }

    #[test]
    fn ia2_class_is_salframe_only() {
        assert!(ia2_class("SALFRAME"));
        assert!(!ia2_class("Notepad"));
        assert!(!ia2_class("salframe"));
        assert!(!ia2_class(""));
    }

    fn ia2_facts(states: &[Option<u32>], reached: bool) -> Ia2Facts {
        Ia2Facts { states: states.to_vec(), reached }
    }

    #[test]
    fn ia2_allowed_when_clear_and_reached() {
        // Focusable and read-only states don't matter; only PROTECTED does.
        assert!(ia2_allowed(&ia2_facts(&[Some(0), Some(0x0010_0040)], true)));
    }

    #[test]
    fn ia2_refuses_unknown_state() {
        assert!(!ia2_allowed(&ia2_facts(&[Some(0), None], true)));
    }

    #[test]
    fn ia2_refuses_protected_state() {
        assert!(!ia2_allowed(&ia2_facts(&[Some(STATE_SYSTEM_PROTECTED | 0x40), Some(0)], true)));
        assert!(!ia2_allowed(&ia2_facts(&[Some(0), Some(STATE_SYSTEM_PROTECTED)], true)));
    }

    #[test]
    fn ia2_refuses_not_reached() {
        assert!(!ia2_allowed(&ia2_facts(&[Some(0), Some(0)], false)));
    }

    #[test]
    fn ia2_refuses_empty_chain() {
        assert!(!ia2_allowed(&Ia2Facts::default()));
        assert!(!ia2_allowed(&ia2_facts(&[], true)));
    }

    #[test]
    fn ia2_child_is_self_for_empty_and_self() {
        assert!(ia2_child_is_self(VT_EMPTY.0, 0));
        assert!(ia2_child_is_self(VT_I4.0, 0));
    }

    #[test]
    fn ia2_child_is_not_self_for_child_id_or_dispatch() {
        assert!(!ia2_child_is_self(VT_I4.0, 3));
        assert!(!ia2_child_is_self(windows::Win32::System::Variant::VT_DISPATCH.0, 0));
    }

    #[test]
    fn ia2_chain_check_not_document_when_not_reached() {
        assert_eq!(ia2_chain_check(&ia2_facts(&[Some(0), Some(0)], false)), Err(Ia2Miss::NotDocument));
        // Not reached wins over a PROTECTED state: it is still not document text.
        assert_eq!(ia2_chain_check(&ia2_facts(&[Some(STATE_SYSTEM_PROTECTED)], false)), Err(Ia2Miss::NotDocument));
        assert_eq!(ia2_chain_check(&Ia2Facts::default()), Err(Ia2Miss::NotDocument));
    }

    #[test]
    fn ia2_chain_check_refused_when_reached_but_protected_or_unknown() {
        assert_eq!(ia2_chain_check(&ia2_facts(&[Some(STATE_SYSTEM_PROTECTED), Some(0)], true)), Err(Ia2Miss::Refused));
        assert_eq!(ia2_chain_check(&ia2_facts(&[Some(0), None], true)), Err(Ia2Miss::Refused));
    }

    #[test]
    fn ia2_chain_check_ok_when_reached_and_clear() {
        assert_eq!(ia2_chain_check(&ia2_facts(&[Some(0), Some(0x40)], true)), Ok(()));
    }

    #[test]
    fn log_line_ia2_not_document() {
        assert_eq!(
            log_line(
                Outcome::Element { ia2: Some(Ia2Miss::NotDocument) },
                PointerUnit::Word,
                "soffice.bin",
                p(5, 6),
                false,
                8
            ),
            "[hover] element (word) in soffice.bin at 5,6, ia2 not document, 8 ms"
        );
    }

    #[test]
    fn ia2_boundary_word_and_line() {
        assert_eq!(ia2_boundary(PointerUnit::Word), 1);
        assert_eq!(ia2_boundary(PointerUnit::Line), 4);
    }

    #[test]
    fn ia2_refuses_object_character() {
        assert!(ia2_refuses_text("a \u{FFFC} b"));
        assert!(ia2_refuses_text("\u{FFFC}"));
        assert!(!ia2_refuses_text("plain words "));
    }

    #[test]
    fn ia2_text_is_cut_to_the_cap() {
        let long = "é".repeat(400);
        assert_eq!(cut_to_cap(&long, PointerUnit::Word).chars().count(), WORD_CAP);
        assert_eq!(cut_to_cap(&long, PointerUnit::Line).chars().count(), CARET_LINE_MAX + 1);
        assert_eq!(cut_to_cap("word ", PointerUnit::Word), "word ");
    }

    #[test]
    fn log_line_text_via_ia2() {
        assert_eq!(
            log_line(Outcome::Text { via: Via::Ia2 }, PointerUnit::Word, "soffice.bin", p(300, 400), false, 11),
            "[hover] text (word) in soffice.bin at 300,400, via ia2, 11 ms"
        );
    }

    #[test]
    fn log_line_via_value() {
        assert_eq!(
            log_line(Outcome::Text { via: Via::Value }, PointerUnit::Line, "explorer.exe", p(640, 300), false, 6),
            "[hover] text (line) in explorer.exe at 640,300, via value, 6 ms"
        );
    }

    #[test]
    fn log_line_none_no_value() {
        let none = Outcome::Nothing(Why::Unnamed { role: Role::Edit, text: NoText::NoValue });
        assert_eq!(
            log_line(none, PointerUnit::Word, "explorer.exe", p(1, 2), false, 3),
            "[hover] none (word) in explorer.exe at 1,2, unnamed Edit (no value), 3 ms"
        );
    }

    #[test]
    fn value_echo_only_for_edit_not_password() {
        assert!(value_echo_allowed(Role::Edit, Some(false)));
        assert!(!value_echo_allowed(Role::Edit, Some(true)));
        assert!(!value_echo_allowed(Role::Edit, None));
        for role in [Role::Text, Role::Document, Role::ListItem, Role::Pane] {
            assert!(!value_echo_allowed(role, Some(false)), "{role:?}");
        }
    }

    #[test]
    fn bstr_value_gives_bstr_only() {
        use std::mem::ManuallyDrop;
        use windows::{
            Win32::System::Variant::{VARIANT_0_0, VT_I4},
            core::BSTR,
        };

        let mut variant = VARIANT::default();
        assert_eq!(bstr_value(&variant), None, "VT_EMPTY");

        let mut inner = VARIANT_0_0 { vt: VT_I4, ..Default::default() };
        inner.Anonymous.lVal = 7;
        variant.Anonymous.Anonymous = ManuallyDrop::new(inner);
        assert_eq!(bstr_value(&variant), None, "VT_I4");

        let mut inner = VARIANT_0_0 { vt: VT_BSTR, ..Default::default() };
        inner.Anonymous.bstrVal = ManuallyDrop::new(BSTR::from("report.docx"));
        variant.Anonymous.Anonymous = ManuallyDrop::new(inner);
        assert_eq!(bstr_value(&variant).as_deref(), Some("report.docx"));
        // The variant owns the string: its `Drop` (windows 0.62.2) runs `VariantClear`, which
        // frees it. Freeing it here as well would free it twice (B-009).
    }

    #[test]
    fn log_line_ia2_refused() {
        assert_eq!(
            log_line(
                Outcome::Element { ia2: Some(Ia2Miss::Refused) },
                PointerUnit::Line,
                "soffice.bin",
                p(5, 6),
                false,
                8
            ),
            "[hover] element (line) in soffice.bin at 5,6, ia2 refused, 8 ms"
        );
        let none = Outcome::Nothing(Why::Unnamed { role: Role::Pane, text: NoText::Ia2(Ia2Miss::NoIa2) });
        assert_eq!(
            log_line(none, PointerUnit::Word, "soffice.bin", p(5, 6), false, 8),
            "[hover] none (word) in soffice.bin at 5,6, unnamed Pane (ia2 none), 8 ms"
        );
    }

    #[test]
    fn only_a_winforms_edit_is_not_asked_for_a_point() {
        assert!(point_crashes(Role::Edit, "WinForm"));
        // The rich text box, and text boxes of other frameworks, answer.
        assert!(!point_crashes(Role::Document, "WinForm"));
        for framework in ["", "Win32", "WPF", "XAML", "Chrome", "DirectUI"] {
            assert!(!point_crashes(Role::Edit, framework), "{framework}");
        }
    }

    /// Runs a search over fixed units; gives how it ended and how many units were looked at.
    fn search_in(units: &[Vec<ScreenRect>], p: ScreenPoint) -> (Search, usize) {
        let mut looked = 0;
        let end = search(p, || {
            let unit = units.get(looked).cloned();
            looked += usize::from(unit.is_some());
            Ok::<_, ()>(unit)
        });
        (end.unwrap(), looked)
    }

    #[test]
    fn a_search_stops_at_the_unit_under_the_point() {
        let units = [vec![rect(0, 0, 50, 20)], vec![], vec![rect(60, 0, 50, 20)], vec![rect(120, 0, 50, 20)]];
        assert_eq!(search_in(&units, p(70, 10)), (Search::Hit, 3));
        assert_eq!(search_in(&units, p(10, 10)), (Search::Hit, 1));
    }

    #[test]
    fn a_search_with_no_hit_counts_the_rectangles() {
        let units = [vec![rect(0, 0, 50, 20)], vec![rect(60, 0, 50, 20)]];
        assert_eq!(search_in(&units, p(55, 10)), (Search::Miss { rects: 2 }, 2), "blank space");
        // Only words scrolled out of sight were looked at, so the value is spoken.
        assert_eq!(search_in(&[vec![], vec![]], p(55, 10)), (Search::Miss { rects: 0 }, 2));
        assert_eq!(search_in(&[], p(55, 10)), (Search::Miss { rects: 0 }, 0));
    }

    #[test]
    fn a_failed_search_fails() {
        assert_eq!(search(p(1, 1), || Err::<Option<Vec<ScreenRect>>, _>("no")), Err("no"));
    }

    #[test]
    fn log_line_names_the_lines() {
        assert_eq!(
            log_line(Outcome::Text { via: Via::Lines }, PointerUnit::Word, "app.exe", p(5, 6), false, 20),
            "[hover] text (word) in app.exe at 5,6, via lines, 20 ms"
        );
    }
}
