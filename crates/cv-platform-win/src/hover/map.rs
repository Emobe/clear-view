//! The hover thread's pure rules (ADR 0022, 0023): the read plan, the hung root, the password
//! mark, the hit test, the keys, the stale check and the log line. No Windows calls, so all of it
//! is unit-tested.

use cv_core::{PointerUnit, Role, ScreenPoint, ScreenRect, focus::value_allowed, wording::CARET_LINE_MAX};

use crate::focus::map::key_of;

/// How far the pointer may move from where it stopped and still be resting, in physical pixels on
/// either axis (ADR 0022).
pub(super) const HOVER_RADIUS: i32 = 3;
/// The most control-view parents looked at for a Text pattern (ADR 0022).
pub(super) const HOVER_WALK: usize = 8;
/// `GetText` cap for a word (ADR 0022). A line is capped at `CARET_LINE_MAX + 1`.
pub(super) const WORD_CAP: usize = 64;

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
                };
                format!("unnamed {role:?} ({text})")
            }
        }
    }
}

/// What one rest came to, for the `[hover]` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    /// The word or line under the pointer was published.
    Text,
    /// The element was published.
    Element,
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
            Self::Text => "text",
            Self::Element => "element",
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
            log_line(Outcome::Text, PointerUnit::Word, "Notepad.exe", p(194, 152), false, 12),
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
            [(NoText::NoPattern, "no text pattern"), (NoText::Refused, "text refused"), (NoText::BlankText, "blank text")]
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
            log_line(Outcome::Element, PointerUnit::Word, "explorer.exe", p(10, 20), true, 7),
            "[hover] element (word) in explorer.exe at 10,20, fg ours, 7 ms"
        );
        let none = Outcome::Nothing(Why::Blank { rects: 1 });
        assert_eq!(
            log_line(none, PointerUnit::Word, "Notepad.exe", p(10, 20), true, 7),
            "[hover] none (word) in Notepad.exe at 10,20, blank (1 rects), fg ours, 7 ms"
        );
    }
}
