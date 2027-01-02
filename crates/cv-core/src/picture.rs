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
/// How often the drawing side is made again before the magnifier gives up on it.
pub const REBUILDS: usize = 3;
/// Older rebuilds no longer count.
pub const REBUILDS_WITHIN: Duration = Duration::from_secs(5 * 60);

/// How long to wait before the next rebuild, after `done` of them: 1 s, 2 s, 4 s.
fn pause(done: usize) -> Duration {
    Duration::from_secs(1 << done)
}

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
    /// The graphics device is lost. The drawing side is made again.
    Graphics,
    /// That did not help. It is tried again when the user switches the magnifier off and on.
    GraphicsGone,
    /// The render thread has ended. Only a new start of the program helps.
    Stopped,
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
    /// Nothing can be drawn: the graphics device is lost, or could not be made.
    pub lost: bool,
}

/// What the render thread does in this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Show,
    Hide,
    /// Stay hidden, and make the drawing side again now.
    Rebuild,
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
    /// When the drawing side is made again.
    rebuild_at: Option<Instant>,
    /// When it was, since the magnifier was switched on.
    rebuilds: Vec<Instant>,
    last: Option<Instant>,
    news: Option<News>,
}

impl PictureWatch {
    /// Something is wrong or may be, so it matters whether the user can see our desktop.
    pub fn in_doubt(&self, picture: bool, failing: bool) -> bool {
        self.trouble.is_some() || failing || !picture
    }

    /// One tick. The magnifier is never shown before the first good picture after it was switched on,
    /// and then stays through a short failure of capture, so that nothing flashes.
    pub fn tick(&mut self, now: Instant, seen: Seen) -> Act {
        if !seen.wanted {
            let news = self.trouble.map(|_| News::Off).or(self.news.take());
            *self = Self { news, ..Self::default() };
            return Act::Hide;
        }
        let slept = self.last.replace(now).is_some_and(|last| now.saturating_duration_since(last) > GAP);
        if slept || !seen.watched {
            self.failing_since = None;
            self.none_since = None;
        }
        if seen.watched {
            if seen.lost {
                return self.lost(now);
            }
            if seen.picture && !seen.failing {
                self.good(now);
            } else if self.trouble != Some(Trouble::Capture) {
                self.bad(now, seen);
            }
        }
        if self.shown { Act::Show } else { Act::Hide }
    }

    /// Nothing can be drawn, so it steps aside at once. Three rebuilds within five minutes, also ones
    /// that worked and were lost again, are the most: more would flash.
    fn lost(&mut self, now: Instant) -> Act {
        self.failing_since = None;
        self.none_since = None;
        if self.trouble == Some(Trouble::GraphicsGone) {
            return Act::Hide;
        }
        self.rebuilds.retain(|at| now.saturating_duration_since(*at) < REBUILDS_WITHIN);
        if self.rebuilds.len() >= REBUILDS {
            self.leave(now, Trouble::GraphicsGone);
            return Act::Hide;
        }
        if self.trouble != Some(Trouble::Graphics) {
            self.leave(now, Trouble::Graphics);
        }
        if now < *self.rebuild_at.get_or_insert(now + pause(self.rebuilds.len())) {
            return Act::Hide;
        }
        self.rebuild_at = None;
        self.rebuilds.push(now);
        Act::Rebuild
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

    const GOOD: Seen = Seen { wanted: true, watched: true, picture: true, failing: false, lost: false };
    /// The last picture is still there, and capture fails.
    const FAILING: Seen = Seen { failing: true, ..GOOD };
    const NONE: Seen = Seen { picture: false, ..GOOD };
    const OFF: Seen = Seen { wanted: false, ..GOOD };
    const LOST: Seen = Seen { lost: true, ..GOOD };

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
                shown = self.watch.tick(self.now, seen) == Act::Show;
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

    /// Ticks of 100 ms with the device lost: after how many of them it was made again.
    fn rebuilds(run: &mut Run, ms: u64) -> Vec<u64> {
        let mut at = Vec::new();
        for i in 1..=ms / 100 {
            run.now += Duration::from_millis(100);
            match run.watch.tick(run.now, LOST) {
                Act::Show => panic!("shown with nothing to draw with"),
                Act::Rebuild => at.push(i),
                Act::Hide => {}
            }
        }
        at
    }

    #[test]
    fn a_lost_device_hides_at_once_and_is_made_again_after_a_second() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        assert_eq!(rebuilds(&mut run, 1100), [11]);
        assert_eq!(run.news(), Some(News::Gone(Trouble::Graphics)));
        // Making it takes about two seconds, with no tick in between.
        run.now += Duration::from_secs(2);
        assert!(run.go(GOOD, 100));
        assert_eq!(run.news(), Some(News::Back));
    }

    #[test]
    fn after_three_rebuilds_it_gives_up_until_it_is_switched_off_and_on() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        // 1 s, 2 s and 4 s, each from the tick that found it lost again.
        assert_eq!(rebuilds(&mut run, 60_000), [11, 32, 73]);
        assert_eq!(run.news(), Some(News::Gone(Trouble::GraphicsGone)));
        assert!(rebuilds(&mut run, 600_000).is_empty(), "not after five minutes either");
        assert_eq!(run.news(), None);
        run.go(OFF, 100);
        assert_eq!(run.news(), Some(News::Off));
        assert_eq!(rebuilds(&mut run, 1100), [11]);
    }

    #[test]
    fn rebuilds_that_work_count_too() {
        let mut run = Run::new();
        for ms in [1100, 2100, 4100] {
            assert!(run.go(GOOD, 20_000));
            assert_eq!(rebuilds(&mut run, ms), [ms / 100]);
        }
        assert!(run.go(GOOD, 20_000));
        run.news();
        assert!(rebuilds(&mut run, 20_000).is_empty());
        assert_eq!(run.news(), Some(News::Gone(Trouble::GraphicsGone)));
    }

    #[test]
    fn old_rebuilds_no_longer_count() {
        let mut run = Run::new();
        for _ in 0..REBUILDS * 2 {
            assert!(run.go(GOOD, 400_000));
            assert_eq!(rebuilds(&mut run, 1100), [11]);
        }
    }

    #[test]
    fn nothing_is_made_again_while_nobody_can_see_it() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        let locked = Seen { watched: false, ..LOST };
        run.go(locked, 60_000);
        assert_eq!(run.news(), None);
        assert_eq!(rebuilds(&mut run, 1100), [11]);
    }

    #[test]
    fn made_again_but_without_a_picture_it_says_that_instead() {
        let mut run = Run::new();
        run.go(GOOD, 100);
        rebuilds(&mut run, 1100);
        run.news();
        assert!(!run.go(FAILING, 2100));
        assert_eq!(run.news(), Some(News::Gone(Trouble::Capture)));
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
