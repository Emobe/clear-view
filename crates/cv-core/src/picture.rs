//! Whether the magnifier has a picture to show, and when it steps aside without one (ADR 0080).
//! Pure: the time and what the render thread sees are passed in.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long capture may fail before the magnifier steps aside.
pub const FAILING_FOR: Duration = Duration::from_secs(2);
/// How long the magnifier waits for the first picture of a monitor.
pub const NONE_FOR: Duration = Duration::from_secs(3);
/// It stays away at least this long, so that it can't blink.
pub const AWAY_AT_LEAST: Duration = Duration::from_secs(1);
/// A longer time between two ticks was no waiting: the machine slept, or the thread stood still.
pub const GAP: Duration = Duration::from_secs(1);

/// Whether capture fails at the moment. The capture thread writes it, the render thread reads it.
#[derive(Debug, Default)]
pub struct CaptureHealth(AtomicBool);

impl CaptureHealth {
    /// From an error until there is a new frame or capture waits for one without an error. Set it to
    /// false only after the frame is in its place.
    pub fn set_failing(&self, failing: bool) {
        self.0.store(failing, Ordering::Release);
    }

    pub fn failing(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Why there is nothing to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Windows gives no picture of the screen.
    Capture,
}

/// What the magnifier tells the program about its picture. The words are `wording::picture_spoken`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    /// The magnifier stepped aside. Another `Gone` may follow when the reason changes.
    Gone(Trouble),
    Back,
    /// It was switched off while it was away.
    Off,
}

/// What the render thread sees in one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// The magnifier is switched on.
    pub wanted: bool,
    /// The user can see our desktop: no lock screen, no admin prompt, and the display is on.
    pub watched: bool,
    /// The newest frame is one of the monitor being magnified, and has its size.
    pub picture: bool,
    /// Capture fails ([`CaptureHealth`]).
    pub failing: bool,
}

/// Decides in each tick whether the magnifier is on the screen.
#[derive(Debug, Default)]
pub struct PictureWatch {
    shown: bool,
    trouble: Option<Trouble>,
    /// When it stepped aside.
    away_since: Option<Instant>,
    failing_since: Option<Instant>,
    none_since: Option<Instant>,
    last: Option<Instant>,
    news: Option<News>,
}

impl PictureWatch {
    /// Something is wrong or may be, so it matters whether the user can see our desktop.
    pub fn in_doubt(&self, picture: bool, failing: bool) -> bool {
        self.trouble.is_some() || failing || !picture
    }

    /// One tick. True: the magnifier is shown. It is never shown before the first good picture after
    /// it was switched on, and then stays through a short failure, so that nothing flashes.
    pub fn tick(&mut self, now: Instant, seen: Seen) -> bool {
        if !seen.wanted {
            let news = self.trouble.map(|_| News::Off).or(self.news.take());
            *self = Self { news, ..Self::default() };
            return false;
        }
        let slept = self.last.replace(now).is_some_and(|last| now.saturating_duration_since(last) > GAP);
        if slept || !seen.watched {
            self.failing_since = None;
            self.none_since = None;
        }
        if !seen.watched {
            return self.shown;
        }
        if seen.picture && !seen.failing {
            self.good(now);
        } else if self.trouble.is_none() {
            self.bad(now, seen);
        }
        self.shown
    }

    fn good(&mut self, now: Instant) {
        self.failing_since = None;
        self.none_since = None;
        if self.away_since.is_some_and(|since| now.saturating_duration_since(since) < AWAY_AT_LEAST) {
            return;
        }
        self.away_since = None;
        self.shown = true;
        if self.trouble.take().is_some() {
            self.news = Some(News::Back);
        }
    }

    fn bad(&mut self, now: Instant, seen: Seen) {
        let over = |since: &mut Option<Instant>, bad: bool, limit: Duration| {
            *since = bad.then(|| since.unwrap_or(now));
            since.is_some_and(|since| now.saturating_duration_since(since) >= limit)
        };
        let failing = over(&mut self.failing_since, seen.failing, FAILING_FOR);
        let none = over(&mut self.none_since, !seen.picture, NONE_FOR);
        if failing || none {
            self.leave(now, Trouble::Capture);
        }
    }

    fn leave(&mut self, now: Instant, why: Trouble) {
        self.shown = false;
        self.away_since = Some(now);
        self.trouble = Some(why);
        self.news = Some(News::Gone(why));
    }

    /// What happened since the last call, to be told once.
    pub fn take_news(&mut self) -> Option<News> {
        self.news.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: Seen = Seen { wanted: true, watched: true, picture: true, failing: false };
    /// The last picture is still there, and capture fails.
    const FAILING: Seen = Seen { failing: true, ..GOOD };
    const NONE: Seen = Seen { picture: false, ..GOOD };
    const OFF: Seen = Seen { wanted: false, ..GOOD };

    struct Run {
        watch: PictureWatch,
        now: Instant,
    }

    impl Run {
        fn new() -> Self {
            Self { watch: PictureWatch::default(), now: Instant::now() }
        }

        /// Ticks of 100 ms for `ms`, and what the last one said.
        fn go(&mut self, seen: Seen, ms: u64) -> bool {
            let mut shown = false;
            for _ in 0..ms / 100 {
                self.now += Duration::from_millis(100);
                shown = self.watch.tick(self.now, seen);
            }
            shown
        }

        fn news(&mut self) -> Option<News> {
            self.watch.take_news()
        }
    }

    fn away() -> Run {
        let mut run = Run::new();
        assert!(run.go(GOOD, 100));
        assert!(!run.go(FAILING, 2100));
        assert_eq!(run.news(), Some(News::Gone(Trouble::Capture)));
        run
    }

    #[test]
    fn a_good_picture_shows_at_once_and_says_nothing() {
        let mut run = Run::new();
        assert!(run.go(GOOD, 100));
        assert!(run.go(GOOD, 60_000), "a still screen stays");
        assert_eq!(run.news(), None);
    }

    #[test]
    fn a_short_failure_changes_nothing() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        assert!(run.go(FAILING, 1900));
        assert!(run.go(GOOD, 100));
        assert!(run.go(FAILING, 1900), "the time starts anew");
        assert_eq!(run.news(), None);
    }

    #[test]
    fn two_seconds_of_failing_step_aside_and_the_next_picture_comes_back() {
        let mut run = away();
        assert!(!run.go(FAILING, 20_000));
        assert_eq!(run.news(), None, "said once");
        assert!(run.go(GOOD, 100));
        assert_eq!(run.news(), Some(News::Back));
    }

    #[test]
    fn it_stays_away_for_a_second() {
        let mut run = away();
        assert!(!run.go(GOOD, 800));
        assert!(run.go(GOOD, 300));
        assert_eq!(run.news(), Some(News::Back));
    }

    #[test]
    fn switched_on_without_a_picture_it_stays_hidden_and_says_why_after_three_seconds() {
        let mut run = Run::new();
        assert!(!run.go(NONE, 2900));
        assert_eq!(run.news(), None);
        assert!(!run.go(NONE, 200));
        assert_eq!(run.news(), Some(News::Gone(Trouble::Capture)));
    }

    #[test]
    fn switched_on_while_capture_fails_the_old_picture_is_not_shown() {
        let mut run = Run::new();
        assert!(!run.go(FAILING, 1000));
        assert!(run.go(GOOD, 100), "never shown, so nothing to wait for");
        assert_eq!(run.news(), None);
    }

    #[test]
    fn another_monitor_without_a_picture_stays_up_for_three_seconds() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        assert!(run.go(NONE, 2900), "hiding it would flash");
        assert!(!run.go(NONE, 200));
        assert_eq!(run.news(), Some(News::Gone(Trouble::Capture)));
    }

    #[test]
    fn nothing_happens_while_nobody_can_see_it() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        let locked = Seen { watched: false, ..FAILING };
        assert!(run.go(locked, 60_000));
        assert!(run.go(FAILING, 1900), "the time starts when our desktop is back");
        assert!(run.go(GOOD, 100));
        assert_eq!(run.news(), None);
    }

    #[test]
    fn away_when_the_lock_screen_comes_it_is_back_only_after_it() {
        let mut run = away();
        assert!(!run.go(Seen { watched: false, ..GOOD }, 5000));
        assert_eq!(run.news(), None);
        assert!(run.go(GOOD, 100));
        assert_eq!(run.news(), Some(News::Back));
    }

    #[test]
    fn sleep_is_no_waiting() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        run.go(FAILING, 500);
        run.now += Duration::from_secs(8 * 3600);
        assert!(run.go(FAILING, 1900));
        assert_eq!(run.news(), None);
    }

    #[test]
    fn switched_off_while_away_it_says_so_once_and_starts_anew() {
        let mut run = away();
        assert!(!run.go(OFF, 100));
        assert_eq!(run.news(), Some(News::Off));
        assert!(!run.go(OFF, 100));
        assert_eq!(run.news(), None);
        assert!(run.go(GOOD, 100));
        assert_eq!(run.news(), None, "no \"back\" after the user switched it on");
    }

    #[test]
    fn switched_off_without_trouble_says_nothing() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        assert!(!run.go(OFF, 100));
        assert_eq!(run.news(), None);
    }

    #[test]
    fn a_failure_while_it_is_off_is_nobodys_business() {
        let mut run = Run::new();
        assert!(!run.go(Seen { wanted: false, ..FAILING }, 10_000));
        assert_eq!(run.news(), None);
    }

    #[test]
    fn health_is_what_was_set_last() {
        let health = CaptureHealth::default();
        assert!(!health.failing());
        health.set_failing(true);
        assert!(health.failing());
        health.set_failing(false);
        assert!(!health.failing());
    }
}
