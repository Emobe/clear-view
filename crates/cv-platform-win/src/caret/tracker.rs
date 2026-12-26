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
    /// Its source is the one it was published with, which a later answer at the same place may
    /// no longer be (ADR 0051).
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
    /// each app gets its source line and at most one "no source" and one "off screen" line.
    pub fn foreground_changed(&mut self) {
        self.polling = false;
        self.logged_source = None;
        self.logged_none = false;
        self.logged_off_screen = false;
    }

    /// Takes one read of the chain for `app` and says what to publish and log. Events go out
    /// only on change: a new rectangle, kind (caret or focus rectangle) or app, or the caret
    /// going away. A caret at the same place from another caret source is not a change
    /// (ADR 0051), and a caret for which `on_a_monitor` says false counts as no caret
    /// (ADR 0052); a focus rectangle is never asked about.
    pub fn update(
        &mut self,
        at: Instant,
        app: &AppId,
        found: Option<Found>,
        on_a_monitor: impl Fn(ScreenRect) -> bool,
    ) -> Outcome {
        let mut outcome = Outcome::default();
        let Some(found) = found else {
            if !self.logged_none {
                self.logged_none = true;
                outcome.log = Some(format!("[caret] no source in {}", app.exe));
            }
            outcome.event = self.lose(at, app);
            return outcome;
        };
        let (rect, source) = found;
        // Before the monitor check, so a uia caret that comes back into view is seen.
        if matches!(source, CaretSource::Uia | CaretSource::FocusRect) {
            self.polling = true;
        }
        if !is_focus_rect(source) && !on_a_monitor(rect) {
            if !self.logged_off_screen {
                self.logged_off_screen = true;
                outcome.log = Some(format!("[caret] off screen in {}", app.exe));
            }
            outcome.event = self.lose(at, app);
            return outcome;
        }
        if self.logged_source != Some(source) {
            self.logged_source = Some(source);
            outcome.log = Some(format!("[caret] {} in {} at {}", source.name(), app.exe, rect));
        }
        let same = self.last.as_ref().is_some_and(|((last_rect, last_source), last_app)| {
            *last_rect == rect
                && last_app == app
                && is_focus_rect(*last_source) == is_focus_rect(source)
        });
        if !same {
            outcome.event = Some(CoreEvent::CaretMoved { at, rect, source, app: app.clone() });
            self.last = Some((found, app.clone()));
        }
        outcome
    }

    /// Forgets the last caret; `CaretLost` when there was one.
    fn lose(&mut self, at: Instant, app: &AppId) -> Option<CoreEvent> {
        self.last.take().map(|_| CoreEvent::CaretLost { at, app: app.clone() })
    }
}

/// The two kinds of answer: a control's rectangle standing in for a caret, or a caret (msaa,
/// uia and gui alike). cv-core's `Tracker` treats only these two differently.
fn is_focus_rect(source: CaretSource) -> bool {
    source == CaretSource::FocusRect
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

    /// Every rectangle is on a monitor.
    fn on(_: ScreenRect) -> bool {
        true
    }

    /// One monitor whose top edge is 0: anything above it is off screen.
    fn below_the_top(rect: ScreenRect) -> bool {
        rect.top >= 0
    }

    /// The caret Notepad gave through gui after a scroll (B-018, second sighting).
    fn off_screen() -> ScreenRect {
        ScreenRect { left: 106, top: -31225, width: 1, height: 1 }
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
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &notepad));
        assert_eq!(o.log.as_deref(), Some("[caret] msaa in notepad.exe at (10, 100) 2x20"));
    }

    #[test]
    fn same_caret_again_publishes_nothing() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        assert_eq!(o, Outcome::default());
    }

    #[test]
    fn a_move_is_published_but_not_logged() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        let o = t.update(Instant::now(), &notepad, Some((rect(18), CaretSource::Msaa)), on);
        assert!(is_moved(&o, rect(18), CaretSource::Msaa, &notepad));
        assert_eq!(o.log, None);
    }

    #[test]
    fn a_new_caret_source_at_the_same_place_is_logged_and_not_published() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Uia)), on);
        assert_eq!(o.event, None);
        assert_eq!(o.log.as_deref(), Some("[caret] uia in notepad.exe at (10, 100) 2x20"));
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Gui)), on);
        assert_eq!(o.event, None);
        assert_eq!(o.log.as_deref(), Some("[caret] gui in notepad.exe at (10, 100) 2x20"));
    }

    #[test]
    fn a_new_caret_source_at_another_place_is_published_with_the_new_source() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Uia)), on);
        let o = t.update(Instant::now(), &notepad, Some((rect(18), CaretSource::Msaa)), on);
        assert!(is_moved(&o, rect(18), CaretSource::Msaa, &notepad));
    }

    #[test]
    fn a_focus_rect_where_a_caret_was_is_published() {
        let mut t = Tracker::new();
        let explorer = app("explorer.exe", 6);
        t.update(Instant::now(), &explorer, Some((rect(10), CaretSource::Gui)), on);
        let o = t.update(Instant::now(), &explorer, Some((rect(10), CaretSource::FocusRect)), on);
        assert!(is_moved(&o, rect(10), CaretSource::FocusRect, &explorer));
    }

    #[test]
    fn a_caret_where_a_focus_rect_was_is_published() {
        let mut t = Tracker::new();
        let explorer = app("explorer.exe", 6);
        t.update(Instant::now(), &explorer, Some((rect(10), CaretSource::FocusRect)), on);
        let o = t.update(Instant::now(), &explorer, Some((rect(10), CaretSource::Msaa)), on);
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &explorer));
    }

    #[test]
    fn the_same_place_from_another_source_in_another_app_is_published() {
        let mut t = Tracker::new();
        let a = app("notepad.exe", 1);
        let b = app("notepad.exe", 2);
        t.update(Instant::now(), &a, Some((rect(10), CaretSource::Msaa)), on);
        let o = t.update(Instant::now(), &b, Some((rect(10), CaretSource::Uia)), on);
        assert!(is_moved(&o, rect(10), CaretSource::Uia, &b));
    }

    #[test]
    fn after_an_unpublished_source_change_the_same_caret_again_publishes_nothing() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Uia)), on);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        assert_eq!(o, Outcome::default());
        // Back to the first source: still the same place, so still nothing published.
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Uia)), on);
        assert_eq!(o.event, None);
    }

    #[test]
    fn polling_starts_on_an_unpublished_uia_answer() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        assert!(!t.polling());
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Uia)), on);
        assert_eq!(o.event, None);
        assert!(t.polling());
    }

    #[test]
    fn a_caret_off_every_monitor_is_lost() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), below_the_top);
        let o =
            t.update(Instant::now(), &notepad, Some((off_screen(), CaretSource::Gui)), below_the_top);
        assert!(is_lost(&o, &notepad));
        let o =
            t.update(Instant::now(), &notepad, Some((off_screen(), CaretSource::Gui)), below_the_top);
        assert_eq!(o, Outcome::default());
    }

    #[test]
    fn an_off_screen_caret_from_the_start_publishes_nothing() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        let o =
            t.update(Instant::now(), &notepad, Some((off_screen(), CaretSource::Gui)), below_the_top);
        assert_eq!(o.event, None);
    }

    #[test]
    fn off_screen_is_logged_once_per_foreground_change() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        let gone = Some((off_screen(), CaretSource::Gui));
        let o = t.update(Instant::now(), &notepad, gone, below_the_top);
        assert_eq!(o.log.as_deref(), Some("[caret] off screen in notepad.exe"));
        assert_eq!(t.update(Instant::now(), &notepad, gone, below_the_top).log, None);
        t.focus_changed();
        assert_eq!(t.update(Instant::now(), &notepad, gone, below_the_top).log, None);
        t.foreground_changed();
        let o = t.update(Instant::now(), &notepad, gone, below_the_top);
        assert_eq!(o.log.as_deref(), Some("[caret] off screen in notepad.exe"));
        // A read with no source at all still gets its own line.
        let o = t.update(Instant::now(), &notepad, None, below_the_top);
        assert_eq!(o.log.as_deref(), Some("[caret] no source in notepad.exe"));
    }

    #[test]
    fn a_caret_back_on_the_screen_is_published() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), below_the_top);
        t.update(Instant::now(), &notepad, Some((off_screen(), CaretSource::Gui)), below_the_top);
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), below_the_top);
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &notepad));
    }

    #[test]
    fn an_off_screen_focus_rect_is_published() {
        let mut t = Tracker::new();
        let explorer = app("explorer.exe", 6);
        let o = t.update(
            Instant::now(),
            &explorer,
            Some((off_screen(), CaretSource::FocusRect)),
            below_the_top,
        );
        assert!(is_moved(&o, off_screen(), CaretSource::FocusRect, &explorer));
        assert_eq!(o.log.as_deref(), Some("[caret] focus rect in explorer.exe at (106, -31225) 1x1"));
    }

    #[test]
    fn polling_starts_on_an_off_screen_uia_caret() {
        let mut t = Tracker::new();
        let term = app("WindowsTerminal.exe", 5);
        let o =
            t.update(Instant::now(), &term, Some((off_screen(), CaretSource::Uia)), below_the_top);
        assert_eq!(o.event, None);
        assert!(t.polling());
    }

    #[test]
    fn a_new_app_at_the_same_place_is_published() {
        let mut t = Tracker::new();
        let a = app("notepad.exe", 1);
        let b = app("notepad.exe", 2);
        t.update(Instant::now(), &a, Some((rect(10), CaretSource::Msaa)), on);
        let o = t.update(Instant::now(), &b, Some((rect(10), CaretSource::Msaa)), on);
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &b));
    }

    #[test]
    fn losing_the_caret_publishes_caret_lost_once() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        let o = t.update(Instant::now(), &notepad, None, on);
        assert!(is_lost(&o, &notepad));
        let o = t.update(Instant::now(), &notepad, None, on);
        assert_eq!(o.event, None);
    }

    #[test]
    fn no_caret_from_the_start_publishes_nothing() {
        let mut t = Tracker::new();
        let o = t.update(Instant::now(), &app("soffice.bin", 3), None, on);
        assert_eq!(o.event, None);
    }

    #[test]
    fn caret_lost_names_the_current_app() {
        let mut t = Tracker::new();
        t.update(Instant::now(), &app("notepad.exe", 1), Some((rect(10), CaretSource::Msaa)), on);
        t.foreground_changed();
        let office = app("soffice.bin", 3);
        let o = t.update(Instant::now(), &office, None, on);
        assert!(is_lost(&o, &office));
    }

    #[test]
    fn caret_back_after_lost_is_published_again() {
        let mut t = Tracker::new();
        let notepad = app("notepad.exe", 1);
        t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        t.update(Instant::now(), &notepad, None, on);
        let o = t.update(Instant::now(), &notepad, Some((rect(10), CaretSource::Msaa)), on);
        assert!(is_moved(&o, rect(10), CaretSource::Msaa, &notepad));
    }

    #[test]
    fn no_source_is_logged_once_per_foreground_change() {
        let mut t = Tracker::new();
        let office = app("soffice.bin", 3);
        let o = t.update(Instant::now(), &office, None, on);
        assert_eq!(o.log.as_deref(), Some("[caret] no source in soffice.bin"));
        assert_eq!(t.update(Instant::now(), &office, None, on).log, None);
        t.focus_changed();
        assert_eq!(t.update(Instant::now(), &office, None, on).log, None);
        t.foreground_changed();
        let o = t.update(Instant::now(), &office, None, on);
        assert_eq!(o.log.as_deref(), Some("[caret] no source in soffice.bin"));
    }

    #[test]
    fn the_same_source_is_not_logged_again_after_a_gap() {
        let mut t = Tracker::new();
        let edge = app("msedge.exe", 4);
        t.update(Instant::now(), &edge, Some((rect(10), CaretSource::Msaa)), on);
        t.update(Instant::now(), &edge, None, on);
        let o = t.update(Instant::now(), &edge, Some((rect(30), CaretSource::Msaa)), on);
        assert_eq!(o.log, None);
    }

    #[test]
    fn a_foreground_change_logs_the_source_again() {
        let mut t = Tracker::new();
        let a = app("notepad.exe", 1);
        let b = app("notepad.exe", 2);
        t.update(Instant::now(), &a, Some((rect(10), CaretSource::Msaa)), on);
        t.foreground_changed();
        let o = t.update(Instant::now(), &b, Some((rect(40), CaretSource::Msaa)), on);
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
            t.update(Instant::now(), &notepad, Some((rect(10), source)), on);
            assert_eq!(t.polling(), polls, "{source:?}");
        }
    }

    #[test]
    fn polling_survives_a_lost_caret_until_focus_or_foreground_changes() {
        let term = app("WindowsTerminal.exe", 5);
        let mut t = Tracker::new();
        t.update(Instant::now(), &term, Some((rect(10), CaretSource::Uia)), on);
        t.update(Instant::now(), &term, None, on);
        assert!(t.polling());
        t.update(Instant::now(), &term, Some((rect(10), CaretSource::Msaa)), on);
        assert!(t.polling());
        t.focus_changed();
        assert!(!t.polling());

        t.update(Instant::now(), &term, Some((rect(10), CaretSource::Uia)), on);
        assert!(t.polling());
        t.foreground_changed();
        assert!(!t.polling());
    }
}
