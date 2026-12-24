//! What the caret thread does with each read, as pure logic: which event to publish, which line
//! to log, and whether to keep polling (ADR 0008). No Windows calls, so it is unit-tested.

use std::time::Instant;

use cv_core::{AppId, CaretSource, CoreEvent, ScreenRect};

/// One answer from the source chain: where the caret is and which source said so.
pub(crate) type Found = (ScreenRect, CaretSource);

/// What one read leads to.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Outcome {
    pub event: Option<CoreEvent>,
    pub log: Option<String>,
}

#[derive(Default)]
pub(crate) struct Tracker {
    /// The last caret published, and in which app. `None` after `CaretLost` or before the first.
    last: Option<(Found, AppId)>,
    /// The last source logged since the foreground changed.
    logged_source: Option<CaretSource>,
    /// Whether "no source" was logged since the foreground changed.
    logged_none: bool,
    /// Whether "off screen" was logged since the foreground changed.
    logged_off_screen: bool,
    /// Set once uia or the focus rectangle answers; cleared by a focus or foreground change.
    polling: bool,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the thread should read again on a timer: no WinEvent announces a caret that
    /// only uia or the focus rectangle can see.
    pub fn polling(&self) -> bool {
        self.polling
    }

    /// Keyboard focus moved. Call before the read it triggers.
    pub fn focus_changed(&mut self) {
        self.polling = false;
    }

    /// The foreground window changed. Call before the read it triggers. Logging starts over, so
    /// each app gets its source line and at most one "no source" line.
    pub fn foreground_changed(&mut self) {
        self.polling = false;
        self.logged_source = None;
        self.logged_none = false;
        self.logged_off_screen = false;
    }

    /// Takes one read of the chain for `app` and says what to publish and log. Events go out
    /// only on change: a new rectangle or app, a caret where a focus rectangle was or the other
    /// way round, or the caret going away. Another caret source at the same place is logged and
    /// not published: the caret did not move (ADR 0045).
    ///
    /// `on_a_monitor` says whether a rectangle touches a monitor. A caret that touches none is
    /// scrolled out of view: it counts as no caret, so the view holds (ADR 0045). A focus
    /// rectangle is not asked about: it is a control, and still a place when partly off the screen.
    pub fn update(
        &mut self,
        at: Instant,
        app: &AppId,
        found: Option<Found>,
        on_a_monitor: impl FnOnce(ScreenRect) -> bool,
    ) -> Outcome {
        let mut outcome = Outcome::default();
        let off_screen = matches!(found, Some((rect, source)) if is_caret(source) && !on_a_monitor(rect));
        match found {
            Some(found) => {
                if matches!(found.1, CaretSource::Uia | CaretSource::FocusRect) {
                    self.polling = true;
                }
                if off_screen {
                    if !self.logged_off_screen {
                        self.logged_off_screen = true;
                        outcome.log = Some(format!("[caret] off screen in {}", app.exe));
                    }
                    outcome.event = self.lose(at, app);
                    return outcome;
                }
                if self.logged_source != Some(found.1) {
                    self.logged_source = Some(found.1);
                    outcome.log =
                        Some(format!("[caret] {} in {} at {}", found.1.name(), app.exe, found.0));
                }
                let same = self.last.as_ref().is_some_and(|((rect, source), last_app)| {
                    *rect == found.0 && is_caret(*source) == is_caret(found.1) && last_app == app
                });
                if !same {
                    outcome.event = Some(CoreEvent::CaretMoved {
                        at,
                        rect: found.0,
                        source: found.1,
                        app: app.clone(),
                    });
                }
                self.last = Some((found, app.clone()));
            }
            None => {
                if !self.logged_none {
                    self.logged_none = true;
                    outcome.log = Some(format!("[caret] no source in {}", app.exe));
                }
                outcome.event = self.lose(at, app);
            }
        }
        outcome
    }

    /// `CaretLost` if a caret was published before.
    fn lose(&mut self, at: Instant, app: &AppId) -> Option<CoreEvent> {
        self.last.take().map(|_| CoreEvent::CaretLost { at, app: app.clone() })
    }
}

/// The caret itself, from any of the three caret sources, and not the focused control's rectangle.
/// cv-core's `Tracker` tells only these two apart.
fn is_caret(source: CaretSource) -> bool {
    !matches!(source, CaretSource::FocusRect)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(exe: &str, pid: u32) -> AppId {
        AppId { pid, exe: exe.into() }
    }

    fn rect(left: i32) -> ScreenRect {
        ScreenRect { left, top: 100, width: 2, height: 20 }
    }

    /// Rectangles further left than this count as off every monitor in these tests.
    const SCREEN_LEFT: i32 = -100;

    impl Tracker {
        /// One read now, on a screen that starts at `SCREEN_LEFT`.
        fn read(&mut self, app: &AppId, found: Option<Found>) -> Outcome {
            self.update(Instant::now(), app, found, |r| r.left + r.width as i32 > SCREEN_LEFT)
        }
    }

    fn is_moved(o: &Outcome, want: ScreenRect, want_source: CaretSource, want_app: &AppId) -> bool {
        matches!(&o.event, Some(CoreEvent::CaretMoved { rect, source, app, .. })
            if *rect == want && *source == want_source && app == want_app)
    }

    fn is_lost(o: &Outcome, want_app: &AppId) -> bool {
        matches!(&o.event, Some(CoreEvent::CaretLost { app, .. }) if app == want_app)
    }

    #[test]
    fn first_caret_is_published_and_logged() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        let o = t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &notepad));
        assert_eq!(o.log.as_deref(), Some("[caret] msaa in notepad.exe at (10, 100) 2x20"));
    }

    #[test]
    fn same_caret_again_publishes_nothing() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        let o = t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        assert_eq!(o, Outcome::default());
    }

    #[test]
    fn a_move_is_published_but_not_logged() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        let o = t.read(&notepad, Some((rect(18), CaretSource::Msaa)));
        assert!(is_moved(&o, rect(18), CaretSource::Msaa, &notepad));
        assert_eq!(o.log, None);
    }

    /// B-018: msaa answering where uia did is not a caret that moved (ADR 0045).
    #[test]
    fn a_new_caret_source_at_the_same_place_is_logged_and_not_published() {
        for (first, second, name) in [
            (CaretSource::Msaa, CaretSource::Uia, "uia"),
            (CaretSource::Uia, CaretSource::Msaa, "msaa"),
            (CaretSource::Msaa, CaretSource::Gui, "gui"),
        ] {
            let mut t = Tracker::new();
            let notepad = app("notepad.exe", 1);
            t.read(&notepad, Some((rect(10), first)));
            let o = t.read(&notepad, Some((rect(10), second)));
            assert_eq!(o.event, None, "{first:?} then {second:?}");
            assert_eq!(o.log, Some(format!("[caret] {name} in notepad.exe at (10, 100) 2x20")));
            // The new source at another place is a move.
            let o = t.read(&notepad, Some((rect(18), second)));
            assert!(is_moved(&o, rect(18), second, &notepad));
        }
    }

    #[test]
    fn a_focus_rect_where_a_caret_was_is_published_and_the_other_way_round() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        let o = t.read(&notepad, Some((rect(10), CaretSource::FocusRect)));
        assert!(is_moved(&o, rect(10), CaretSource::FocusRect, &notepad));
        let o = t.read(&notepad, Some((rect(10), CaretSource::Uia)));
        assert!(is_moved(&o, rect(10), CaretSource::Uia, &notepad));
    }

    /// B-018: Notepad gave a caret scrolled out of view as 1x1 far above the screen.
    #[test]
    fn a_caret_off_every_monitor_is_lost_and_logged_once() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        let o = t.read(&notepad, Some((rect(-5000), CaretSource::Gui)));
        assert!(is_lost(&o, &notepad));
        assert_eq!(o.log.as_deref(), Some("[caret] off screen in notepad.exe"));
        // Still off the screen, somewhere else: nothing more.
        let o = t.read(&notepad, Some((rect(-6000), CaretSource::Gui)));
        assert_eq!(o, Outcome::default());
        // A new foreground logs it again.
        t.foreground_changed();
        let o = t.read(&notepad, Some((rect(-6000), CaretSource::Gui)));
        assert_eq!(o.event, None);
        assert_eq!(o.log.as_deref(), Some("[caret] off screen in notepad.exe"));
    }

    #[test]
    fn a_caret_off_screen_from_the_start_publishes_nothing() {
        let mut t = Tracker::new();
        let o = t.read(&app("notepad.exe", 1), Some((rect(-5000), CaretSource::Msaa)));
        assert_eq!(o.event, None);
    }

    #[test]
    fn a_caret_partly_on_a_monitor_is_published() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        // 2 wide from -101: its right edge is on the screen.
        let o = t.read(&notepad, Some((rect(SCREEN_LEFT - 1), CaretSource::Msaa)));
        assert!(is_moved(&o, rect(SCREEN_LEFT - 1), CaretSource::Msaa, &notepad));
    }

    #[test]
    fn a_caret_back_on_the_screen_is_published() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        t.read(&notepad, Some((rect(-5000), CaretSource::Msaa)));
        // At the place it was before it went: it was lost in between, so it is published.
        let o = t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &notepad));
    }

    #[test]
    fn an_off_screen_focus_rect_is_published() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        let o = t.read(&notepad, Some((rect(-5000), CaretSource::FocusRect)));
        assert!(is_moved(&o, rect(-5000), CaretSource::FocusRect, &notepad));
    }

    #[test]
    fn an_off_screen_uia_caret_is_still_polled() {
        let mut t = Tracker::new();
        t.read(&app("WindowsTerminal.exe", 5), Some((rect(-5000), CaretSource::Uia)));
        assert!(t.polling(), "no WinEvent says when it comes back");
    }

    #[test]
    fn a_new_app_at_the_same_place_is_published() {
        let mut t = Tracker::new();
        let a = app("notepad.exe", 1);
        let b = app("notepad.exe", 2);
        t.read(&a, Some((rect(10), CaretSource::Msaa)));
        let o = t.read(&b, Some((rect(10), CaretSource::Msaa)));
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &b));
    }

    #[test]
    fn losing_the_caret_publishes_caret_lost_once() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        let o = t.read(&notepad, None);
        assert!(is_lost(&o, &notepad));
        let o = t.read(&notepad, None);
        assert_eq!(o.event, None);
    }

    #[test]
    fn no_caret_from_the_start_publishes_nothing() {
        let mut t = Tracker::new();
        let o = t.read(&app("soffice.bin", 3), None);
        assert_eq!(o.event, None);
    }

    #[test]
    fn caret_lost_names_the_current_app() {
        let mut t = Tracker::new();
        t.read(&app("notepad.exe", 1), Some((rect(10), CaretSource::Msaa)));
        t.foreground_changed();
        let office = app("soffice.bin", 3);
        let o = t.read(&office, None);
        assert!(is_lost(&o, &office));
    }

    #[test]
    fn caret_back_after_lost_is_published_again() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        t.read(&notepad, None);
        let o = t.read(&notepad, Some((rect(10), CaretSource::Msaa)));
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &notepad));
    }

    #[test]
    fn no_source_is_logged_once_per_foreground_change() {
        let mut t = Tracker::new();
        let office = app("soffice.bin", 3);
        let o = t.read(&office, None);
        assert_eq!(o.log.as_deref(), Some("[caret] no source in soffice.bin"));
        assert_eq!(t.read(&office, None).log, None);
        t.focus_changed();
        assert_eq!(t.read(&office, None).log, None);
        t.foreground_changed();
        let o = t.read(&office, None);
        assert_eq!(o.log.as_deref(), Some("[caret] no source in soffice.bin"));
    }

    #[test]
    fn the_same_source_is_not_logged_again_after_a_gap() {
        let mut t = Tracker::new();
        let edge = app("msedge.exe", 4);
        t.read(&edge, Some((rect(10), CaretSource::Msaa)));
        t.read(&edge, None);
        let o = t.read(&edge, Some((rect(30), CaretSource::Msaa)));
        assert_eq!(o.log, None);
    }

    #[test]
    fn a_foreground_change_logs_the_source_again() {
        let mut t = Tracker::new();
        let a = app("notepad.exe", 1);
        let b = app("notepad.exe", 2);
        t.read(&a, Some((rect(10), CaretSource::Msaa)));
        t.foreground_changed();
        let o = t.read(&b, Some((rect(40), CaretSource::Msaa)));
        assert_eq!(o.log.as_deref(), Some("[caret] msaa in notepad.exe at (40, 100) 2x20"));
    }

    #[test]
    fn polling_starts_with_uia_or_focus_rect_only() {
        let notepad = app("notepad.exe", 1);
        for (source, polls) in [
            (CaretSource::Msaa, false),
            (CaretSource::Gui, false),
            (CaretSource::Uia, true),
            (CaretSource::FocusRect, true),
        ] {
            let mut t = Tracker::new();
            t.read(&notepad, Some((rect(10), source)));
            assert_eq!(t.polling(), polls, "{source:?}");
        }
    }

    #[test]
    fn polling_survives_a_lost_caret_until_focus_or_foreground_changes() {
        let term = app("WindowsTerminal.exe", 5);
        let mut t = Tracker::new();
        t.read(&term, Some((rect(10), CaretSource::Uia)));
        t.read(&term, None);
        assert!(t.polling());
        t.read(&term, Some((rect(10), CaretSource::Msaa)));
        assert!(t.polling());
        t.focus_changed();
        assert!(!t.polling());

        t.read(&term, Some((rect(10), CaretSource::Uia)));
        assert!(t.polling());
        t.foreground_changed();
        assert!(!t.polling());
    }
}
