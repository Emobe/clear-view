//! When the magnified view goes to the toolbar (ADR 0076): decides each frame whether app publishes
//! a `CoreEvent::ToolbarFocus`. The toolbar says itself where its keyboard focus is; no thread asks
//! our window.

use std::time::{Duration, Instant};

use cv_core::ScreenRect;
use egui::Id;

/// How long after a key press a control that moves is followed: its area is still opening, the
/// window growing, the content scrolling.
const SETTLE: Duration = Duration::from_secs(1);
/// How long the return hotkey waits for Windows to bring the toolbar to the front.
const CALL: Duration = Duration::from_secs(2);

/// What one frame saw.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    /// Not egui's clock, which stands still while the window is minimised.
    pub now: Instant,
    /// The toolbar has the keyboard.
    pub front: bool,
    /// The return hotkey was pressed since the last frame.
    pub called: bool,
    /// A key was pressed, or a screen reader did something.
    pub key: bool,
    /// The mouse was pressed.
    pub mouse: bool,
    /// The control with the keyboard focus and where it is on the screen, in physical pixels.
    pub focus: Option<(Id, ScreenRect)>,
}

impl Seen {
    /// The toolbar is not in front.
    pub fn away(now: Instant, called: bool) -> Self {
        Self { now, front: false, called, key: false, mouse: false, focus: None }
    }
}

#[derive(Debug, Default)]
pub struct Follow {
    /// When the return hotkey was pressed, until the view went to the toolbar for it.
    called: Option<Instant>,
    /// When a key was last pressed. `None`: the mouse was pressed after it.
    key: Option<Instant>,
    /// The control that had the focus in the last frame with the toolbar in front.
    at: Option<Id>,
    /// The last rectangle published, until the toolbar was left.
    sent: Option<ScreenRect>,
}

impl Follow {
    /// What to publish: `Some(Some(rect))` to show a control, `Some(None)` when the toolbar was left.
    pub fn frame(&mut self, seen: Seen) -> Option<Option<ScreenRect>> {
        if seen.called {
            self.called = Some(seen.now);
        }
        self.called = self.called.filter(|t| seen.now.saturating_duration_since(*t) <= CALL);
        if !seen.front {
            (self.key, self.at) = (None, None);
            return self.sent.take().map(|_| None);
        }
        if seen.mouse {
            self.key = None;
        } else if seen.key {
            self.key = Some(seen.now);
        }
        let (id, rect) = seen.focus?;
        // Alt+Tab to the toolbar does not move the view; the first Tab does.
        let moved = self.at.replace(id).is_some_and(|before| before != id);
        let recent = self.key.is_some_and(|t| seen.now.saturating_duration_since(t) <= SETTLE);
        let called = self.called.take().is_some();
        if called {
            self.key = Some(seen.now);
        }
        let shifted = self.sent.is_some_and(|sent| sent != rect);
        (called || (recent && (moved || shifted))).then(|| {
            self.sent = Some(rect);
            Some(rect)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: &str, left: i32) -> Option<(Id, ScreenRect)> {
        Some((Id::new(id), rect(left)))
    }

    fn rect(left: i32) -> ScreenRect {
        ScreenRect { left, top: 10, width: 100, height: 90 }
    }

    /// `seconds` after a fixed moment.
    fn time(seconds: f32) -> Instant {
        static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *START.get_or_init(Instant::now) + Duration::from_secs_f32(seconds)
    }

    fn front(now: f32, focus: Option<(Id, ScreenRect)>) -> Seen {
        Seen { front: true, focus, ..away(now, false) }
    }

    fn away(now: f32, called: bool) -> Seen {
        Seen::away(time(now), called)
    }

    #[test]
    fn a_key_that_moves_the_focus_takes_the_view_along() {
        let mut f = Follow::default();
        assert_eq!(f.frame(front(0.0, at("a", 0))), None, "Alt+Tab");
        assert_eq!(f.frame(Seen { key: true, ..front(1.0, at("b", 100)) }), Some(Some(rect(100))));
        assert_eq!(f.frame(front(1.1, at("b", 100))), None);
        assert_eq!(f.frame(Seen { key: true, ..front(1.2, at("b", 100)) }), None, "a key that moves nothing");
        assert_eq!(f.frame(away(2.0, false)), Some(None));
        assert_eq!(f.frame(away(2.1, false)), None, "once");
    }

    #[test]
    fn a_mouse_click_does_not() {
        let mut f = Follow::default();
        f.frame(front(0.0, at("a", 0)));
        assert_eq!(f.frame(Seen { mouse: true, ..front(1.0, at("b", 100)) }), None);
        assert_eq!(f.frame(front(1.1, at("b", 300))), None);
        // Nothing was shown, so there is nothing to give back.
        assert_eq!(f.frame(away(2.0, false)), None);
    }

    #[test]
    fn the_hotkey_waits_for_the_window_and_shows_what_has_the_focus() {
        let mut f = Follow::default();
        assert_eq!(f.frame(away(1.0, true)), None);
        assert_eq!(f.frame(front(1.1, None)), None, "not drawn yet");
        assert_eq!(f.frame(front(1.2, at("a", 0))), Some(Some(rect(0))));
        assert_eq!(f.frame(front(1.3, at("a", 0))), None);
        assert_eq!(f.frame(Seen { called: true, ..front(9.0, at("a", 0)) }), Some(Some(rect(0))), "already in front");
    }

    #[test]
    fn a_hotkey_windows_refused_is_forgotten() {
        let mut f = Follow::default();
        f.frame(away(1.0, true));
        assert_eq!(f.frame(front(8.0, at("a", 0))), None);
    }

    #[test]
    fn a_control_that_still_moves_after_a_key_is_followed_and_later_not() {
        let mut f = Follow::default();
        f.frame(front(0.0, at("a", 0)));
        f.frame(Seen { key: true, ..front(1.0, at("b", 100)) });
        assert_eq!(f.frame(front(1.3, at("b", 90))), Some(Some(rect(90))), "the window grew and moved");
        assert_eq!(f.frame(front(5.0, at("b", 500))), None, "dragged by its title bar");
    }
}
