//! When the text in the view is read again (ADR 0067, 0071): pure rules over the time, what the picture
//! did and what the last read gave. The text thread says what happened and asks if a read is due.
//!
//! A read is due when there was none yet, when the view has left the area last read, or when the
//! picture changed since the last read began. It starts once the picture has been still for
//! [`STILL`], or has been changing for [`FILM`] without a pause, and the wait since the last read
//! began is over.
//!
//! While nothing changes, a read that found nothing is repeated a few times, and one with a run that
//! did not match the picture once. One that a limit ended before the view's own text was done is
//! repeated for the view alone, counted together with those that found nothing. What a read did not
//! finish does not count as read: the view has then left the area last read as soon as it moves.

use std::time::{Duration, Instant};

use crate::{ScreenRect, text_walk::with_margin};

/// How long the picture must be still before the text is read.
pub const STILL: Duration = Duration::from_millis(150);
/// How long it must have been changing without a pause to be read all the same.
pub const FILM: Duration = Duration::from_secs(1);
/// The least time from the start of one read to the next.
pub const WAIT: Duration = Duration::from_millis(500);
/// The longest it grows to beside something that never stops moving.
pub const WAIT_MAX: Duration = Duration::from_secs(4);
/// How often a read that found nothing, or was cut short in the view, is repeated.
const NOTHING_MAX: u32 = 3;
/// How often one with a run that failed the check is.
const FAILED_MAX: u32 = 1;
/// How long a window is left alone after two reads in a row that timed out (ADR 0064).
pub const LEFT_ALONE: Duration = Duration::from_secs(5);

/// Why a read is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    First,
    /// The view is no longer inside the area last read.
    View,
    /// The picture changed.
    Change,
    /// The last read found nothing.
    Nothing,
    /// A limit ended the last read before the view's own text was done.
    Cut,
    /// A run of the last read did not match the picture.
    Failed,
}

/// What a limit left out of a read. The view's own text is read before the margin's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum CutShort {
    #[default]
    No,
    /// The view's own text was done.
    Margin,
    View,
}

/// What a read gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gave {
    /// At least one run with a rectangle.
    pub found: bool,
    /// Some run did not match the picture.
    pub failed: bool,
    /// The runs to draw are those that were there already ([`crate::screen_text::same_runs`]).
    pub same: bool,
    /// Whether a limit ended it, and where.
    pub cut: CutShort,
    /// The program did not answer in time.
    pub timed_out: bool,
    /// A run was left out because its pixels changed while it was read.
    pub changed: bool,
}

struct Last {
    began: Instant,
    view: ScreenRect,
    /// What counts as read.
    area: ScreenRect,
    why: Why,
    /// The picture changed since it began.
    changed: bool,
    gave: Option<Gave>,
    /// How many reads in a row were repeats, by what they were for.
    nothing: u32,
    failed: u32,
}

/// The whole rule. A new one is made when the view comes back.
pub struct ReadAgain {
    /// When the picture last changed, and since when it has been changing without a pause.
    changed_at: Instant,
    changing_since: Instant,
    last: Option<Last>,
    wait: Duration,
}

impl ReadAgain {
    /// Nothing is known of the picture before `now`, so it counts as changed then.
    pub fn new(now: Instant) -> Self {
        Self { changed_at: now, changing_since: now, last: None, wait: WAIT }
    }

    /// The picture inside the view changed ([`crate::screen_text::has_changed`]).
    pub fn changed(&mut self, now: Instant) {
        if now.saturating_duration_since(self.changed_at) >= STILL {
            self.changing_since = now;
        }
        self.changed_at = now;
        if let Some(last) = &mut self.last {
            last.changed = true;
        }
    }

    /// Whether a read starts now, and why.
    pub fn due(&self, now: Instant, view: &ScreenRect) -> Option<Why> {
        let since = |at: Instant| now.saturating_duration_since(at);
        let settled = since(self.changed_at) >= STILL || since(self.changing_since) >= FILM;
        let Some(last) = &self.last else { return settled.then_some(Why::First) };
        // Only what a change asks for waits longer: new places are not what the wait has grown for.
        if !last.area.contains_rect(view) {
            return (settled && since(last.began) >= WAIT).then_some(Why::View);
        }
        if last.changed {
            return (settled && since(last.began) >= self.wait).then_some(Why::Change);
        }
        let gave = last.gave.filter(|_| since(last.began) >= WAIT)?;
        if gave.cut != CutShort::No {
            let again = gave.cut == CutShort::View && !gave.timed_out && last.nothing < NOTHING_MAX;
            return again.then_some(Why::Cut);
        }
        if !gave.found {
            (last.nothing < NOTHING_MAX).then_some(Why::Nothing)
        } else {
            (gave.failed && last.failed < FAILED_MAX).then_some(Why::Failed)
        }
    }

    /// A read for `why` starts. Gives the area it is for: the view with its margin, or the view alone
    /// after a read that was cut short in it. *Not* cut to the element that holds the text: a view that
    /// sticks out of it would else never lie in the area.
    pub fn began(&mut self, now: Instant, view: ScreenRect, why: Why) -> ScreenRect {
        let area = if why == Why::Cut { view } else { with_margin(&view) };
        let before = self.last.as_ref().map_or((0, 0), |last| (last.nothing, last.failed));
        let (nothing, failed) = match why {
            Why::Nothing | Why::Cut => (before.0 + 1, before.1),
            Why::Failed => (before.0, before.1 + 1),
            Why::First | Why::View | Why::Change => (0, 0),
        };
        self.last = Some(Last { began: now, view, area, why, changed: false, gave: None, nothing, failed });
        area
    }

    /// The read is done. The wait doubles when only a change had asked for it and it gave nothing
    /// new, as beside a film; anything else sets it back.
    pub fn done(&mut self, now: Instant, gave: Gave) {
        let Some(last) = &mut self.last else { return };
        last.gave = Some(gave);
        if gave.cut != CutShort::No || gave.timed_out || !gave.found {
            last.area = last.view;
        }
        let for_nothing = last.why == Why::Change && gave.same;
        self.wait = if for_nothing { (self.wait * 2).min(WAIT_MAX) } else { WAIT };
        if gave.changed {
            self.changed(now);
        }
    }
}

/// Which windows are left alone because they do not answer (ADR 0064): after two reads in a row that
/// timed out, for [`LEFT_ALONE`]. `W` tells one window from another.
#[derive(Debug, Default)]
pub struct Timeouts<W> {
    /// The window whose last read timed out, and how many in a row did.
    last: Option<(W, u32)>,
    left_alone: Vec<(W, Instant)>,
}

impl<W: PartialEq + Clone> Timeouts<W> {
    pub fn new() -> Self {
        Self { last: None, left_alone: Vec::new() }
    }

    /// Whether `window` may be read.
    pub fn may_read(&self, window: &W, now: Instant) -> bool {
        !self.left_alone.iter().any(|(w, until)| w == window && now < *until)
    }

    /// A read of `window` ended at `now`.
    pub fn read(&mut self, window: &W, timed_out: bool, now: Instant) {
        self.left_alone.retain(|(_, until)| now < *until);
        if !timed_out {
            self.last = None;
            return;
        }
        let before = self.last.take().filter(|(w, _)| w == window).map_or(0, |(_, n)| n);
        self.last = Some((window.clone(), before + 1));
        if before >= 1 {
            self.left_alone.push((window.clone(), now + LEFT_ALONE));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    const VIEW: ScreenRect = ScreenRect { left: 100, top: 100, width: 200, height: 100 };
    /// With its margin.
    const AREA: ScreenRect = ScreenRect { left: 0, top: 50, width: 400, height: 200 };
    /// The view after a small move, still inside the margin.
    const NEAR: ScreenRect = ScreenRect { left: 100, top: 120, width: 200, height: 100 };

    /// All runs matched and are new.
    const GOOD: Gave = Gave {
        found: true,
        failed: false,
        same: false,
        cut: CutShort::No,
        timed_out: false,
        changed: false,
    };
    const SAME: Gave = Gave { same: true, ..GOOD };
    const NOTHING: Gave = Gave { found: false, same: true, ..GOOD };
    const FAILED: Gave = Gave { failed: true, ..GOOD };
    const CUT: Gave = Gave { cut: CutShort::View, ..GOOD };
    const MARGIN_CUT: Gave = Gave { cut: CutShort::Margin, ..GOOD };
    const TIMED_OUT: Gave = Gave { timed_out: true, ..GOOD };

    /// The rule with a clock in ms. Reads take no time.
    struct Rig {
        rule: ReadAgain,
        start: Instant,
    }

    impl Rig {
        fn new() -> Self {
            let start = Instant::now();
            Self { rule: ReadAgain::new(start), start }
        }

        /// One that has read at 150 ms.
        fn read(gave: Gave) -> Self {
            let mut rig = Self::new();
            rig.go(150, Why::First, gave);
            rig
        }

        fn at(&self, ms: u64) -> Instant {
            self.start + Duration::from_millis(ms)
        }

        fn due(&self, ms: u64) -> Option<Why> {
            self.rule.due(self.at(ms), &VIEW)
        }

        fn change(&mut self, ms: u64) {
            self.rule.changed(self.at(ms));
        }

        /// A read that must be due, for `why`, at `ms` and not a millisecond before.
        fn go(&mut self, ms: u64, why: Why, gave: Gave) {
            assert_eq!(self.due(ms - 1), None, "{} ms", ms - 1);
            assert_eq!(self.due(ms), Some(why), "{ms} ms");
            let area = self.rule.began(self.at(ms), VIEW, why);
            assert_eq!(area, if why == Why::Cut { VIEW } else { AREA });
            self.rule.done(self.at(ms), gave);
        }

        /// A film from `from` to `to`, a change every 40 ms, read whenever it is due. The reads.
        fn film(&mut self, from: u64, to: u64, gave: Gave) -> Vec<u64> {
            let mut reads = Vec::new();
            for ms in (from..to).step_by(40) {
                self.change(ms);
                if let Some(why) = self.due(ms) {
                    self.rule.began(self.at(ms), VIEW, why);
                    self.rule.done(self.at(ms), gave);
                    reads.push(ms);
                }
            }
            reads
        }
    }

    #[test]
    fn a_still_picture_is_read_once() {
        let rig = Rig::read(GOOD);
        for ms in [151, 650, 5_000, 3_600_000] {
            assert_eq!(rig.due(ms), None, "{ms} ms");
        }
    }

    #[test]
    fn a_change_is_read_when_it_has_been_still() {
        let mut rig = Rig::read(GOOD);
        rig.change(2_000);
        rig.change(2_100);
        rig.go(2_250, Why::Change, GOOD);
        // Half a second at least from read to read.
        rig.change(2_300);
        rig.go(2_750, Why::Change, GOOD);
        assert_eq!(rig.due(10_000), None);
    }

    #[test]
    fn a_change_during_the_read_is_read_again() {
        let mut rig = Rig::read(GOOD);
        rig.change(2_000);
        rig.go(2_150, Why::Change, Gave { changed: true, ..GOOD });
        rig.go(2_650, Why::Change, GOOD);
    }

    #[test]
    fn a_film_is_read_after_a_second_and_then_every_four() {
        let mut rig = Rig::read(GOOD);
        let reads = rig.film(10_000, 40_000, SAME);
        assert_eq!(reads[0], 11_000);
        let gaps: Vec<u64> = reads.windows(2).map(|w| w[1] - w[0]).collect();
        // 1, 2 and 4 s, up to the next change.
        assert_eq!(gaps[..4], [1_000, 2_000, 4_000, 4_000], "{gaps:?}");
        assert!(gaps[2..].iter().all(|g| *g == 4_000), "{gaps:?}");
    }

    #[test]
    fn a_film_from_the_start_is_read_after_a_second() {
        let mut rig = Rig::new();
        assert_eq!(rig.film(0, 1_100, GOOD), [1_000]);
        // With a pause of 150 ms it is no film: the pause is when it is read.
        let mut rig = Rig::new();
        rig.change(120);
        rig.change(240);
        rig.go(390, Why::First, GOOD);
        rig.change(1_000);
        assert_eq!(rig.due(1_149), None, "changing since 1000 ms, not since 0");
    }

    #[test]
    fn a_read_that_gives_something_new_sets_the_wait_back() {
        let mut rig = Rig::read(GOOD);
        rig.film(10_000, 20_000, SAME);
        // A new text beside the film: after this read the waits start at half a second again.
        let reads = rig.film(20_000, 26_000, GOOD);
        assert!(reads.len() > 3 && reads.windows(2).all(|w| w[1] - w[0] <= 520), "{reads:?}");
    }

    #[test]
    fn a_view_inside_the_area_is_not_read_and_one_outside_is() {
        let mut rig = Rig::read(GOOD);
        let due = |rig: &Rig, view| rig.rule.due(rig.at(2_000), &view);
        for (left, top, width, height) in [(0, 50, 200, 100), (200, 150, 200, 100), (0, 50, 400, 200), (150, 120, 20, 10)] {
            assert_eq!(due(&rig, rect(left, top, width, height)), None);
        }
        for (left, top, width, height) in
            [(-1, 100, 200, 100), (201, 100, 200, 100), (100, 49, 200, 100), (100, 151, 200, 100), (50, 50, 401, 200)]
        {
            assert_eq!(due(&rig, rect(left, top, width, height)), Some(Why::View));
        }
        // Not sooner than half a second after the last one, and only once the picture is still.
        let away = rect(900, 100, 200, 100);
        assert_eq!(rig.rule.due(rig.at(649), &away), None);
        assert_eq!(rig.rule.due(rig.at(650), &away), Some(Why::View));
        rig.change(2_000);
        assert_eq!(rig.rule.due(rig.at(2_149), &away), None);
        assert_eq!(rig.rule.due(rig.at(2_150), &away), Some(Why::View));
    }

    #[test]
    fn a_new_place_does_not_wait_for_what_a_film_has_grown() {
        let mut rig = Rig::read(GOOD);
        let last = *rig.film(10_000, 30_000, SAME).last().unwrap();
        rig.change(last + 480);
        rig.change(last + 520);
        let away = rect(900, 100, 200, 100);
        assert_eq!(rig.rule.due(rig.at(last + 520), &VIEW), None);
        assert_eq!(rig.rule.due(rig.at(last + 520), &away), Some(Why::View));
        // And that read sets it back.
        rig.rule.began(rig.at(last + 520), VIEW, Why::View);
        rig.rule.done(rig.at(last + 520), SAME);
        assert_eq!(rig.rule.wait, WAIT);
    }

    #[test]
    fn nothing_found_is_read_three_times_more() {
        let mut rig = Rig::read(NOTHING);
        for ms in [650, 1_150, 1_650] {
            rig.go(ms, Why::Nothing, NOTHING);
        }
        assert_eq!(rig.due(60_000), None);
        // A change starts afresh.
        rig.change(70_000);
        rig.go(70_150, Why::Change, NOTHING);
        rig.go(70_650, Why::Nothing, GOOD);
        assert_eq!(rig.due(90_000), None);
    }

    #[test]
    fn a_failed_run_is_read_once_more() {
        let mut rig = Rig::read(FAILED);
        rig.go(650, Why::Failed, FAILED);
        assert_eq!(rig.due(60_000), None);
        rig.change(70_000);
        rig.go(70_150, Why::Change, FAILED);
        rig.go(70_650, Why::Failed, GOOD);
        assert_eq!(rig.due(90_000), None);
        // One found only at the second try still has its own.
        let mut rig = Rig::read(NOTHING);
        rig.go(650, Why::Nothing, FAILED);
        rig.go(1_150, Why::Failed, FAILED);
        assert_eq!(rig.due(60_000), None);
    }

    #[test]
    fn a_view_that_moves_after_a_cut_read_is_read_again() {
        // B-023: what lies in the margin was never read, so a small move must ask for it.
        for gave in [CUT, MARGIN_CUT, TIMED_OUT, NOTHING] {
            let rig = Rig::read(gave);
            assert_eq!(rig.rule.due(rig.at(649), &NEAR), None, "{gave:?}");
            assert_eq!(rig.rule.due(rig.at(650), &NEAR), Some(Why::View), "{gave:?}");
        }
        // After a whole read it does not.
        for gave in [GOOD, SAME, FAILED] {
            let rig = Rig::read(gave);
            assert_ne!(rig.rule.due(rig.at(2_000), &NEAR), Some(Why::View), "{gave:?}");
        }
    }

    #[test]
    fn a_read_cut_short_in_the_view_is_repeated_three_times() {
        for gave in [CUT, Gave { failed: true, ..CUT }, Gave { found: false, ..CUT }] {
            let mut rig = Rig::read(gave);
            for ms in [650, 1_150, 1_650] {
                rig.go(ms, Why::Cut, gave);
            }
            assert_eq!(rig.due(60_000), None);
            // A change starts afresh.
            rig.change(70_000);
            rig.go(70_150, Why::Change, gave);
            rig.go(70_650, Why::Cut, gave);
        }
    }

    #[test]
    fn repeats_of_cut_and_of_empty_reads_are_counted_together() {
        let mut rig = Rig::read(CUT);
        rig.go(650, Why::Cut, NOTHING);
        rig.go(1_150, Why::Nothing, CUT);
        rig.go(1_650, Why::Cut, CUT);
        assert_eq!(rig.due(60_000), None);
    }

    #[test]
    fn a_repeat_that_was_whole_is_the_last_and_only_the_view_is_read() {
        let mut rig = Rig::read(CUT);
        rig.go(650, Why::Cut, GOOD);
        assert_eq!(rig.due(60_000), None);
        assert_eq!(rig.rule.due(rig.at(60_000), &NEAR), Some(Why::View));
    }

    #[test]
    fn a_read_cut_in_the_margin_or_by_a_timeout_is_not_repeated() {
        let margin_failed = Gave { failed: true, ..MARGIN_CUT };
        for gave in [MARGIN_CUT, margin_failed, TIMED_OUT, Gave { timed_out: true, ..CUT }] {
            let mut rig = Rig::read(gave);
            assert_eq!(rig.due(60_000), None, "{gave:?}");
            rig.change(70_000);
            assert_eq!(rig.due(70_150), Some(Why::Change));
        }
    }

    #[test]
    fn a_blink_asks_for_nothing() {
        // As the text thread does it: the caret is left out of the comparison, so there is no
        // change to report.
        use crate::{Frame, OutputInfo, screen_text::has_changed};
        let output = OutputInfo { idx: 0, left: 0, top: 0, width: 20, height: 10 };
        let caret = Some(rect(5, 2, 1, 6));
        let frame = |shown: bool| {
            let on = |i: usize| shown && i % 20 == 5 && (2..8).contains(&(i / 20));
            Frame { width: 20, height: 10, output: 0, data: (0..200).flat_map(|i| [u8::from(on(i)); 4]).collect() }
        };
        let mut rig = Rig::read(GOOD);
        for ms in (1_000..10_000).step_by(500) {
            let on = ms % 1_000 == 0;
            if has_changed(&frame(!on), &frame(on), &output, &rect(0, 0, 20, 10), caret, caret) {
                rig.change(ms);
            }
            assert_eq!(rig.due(ms + 400), None, "{ms} ms");
        }
    }

    #[test]
    fn two_timeouts_in_a_row_leave_the_window_alone() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut timeouts = Timeouts::new();
        timeouts.read(&1, true, at(0));
        assert!(timeouts.may_read(&1, at(0)));
        // An answer in between, or another window.
        timeouts.read(&1, false, at(500));
        timeouts.read(&1, true, at(1_000));
        timeouts.read(&2, true, at(1_500));
        timeouts.read(&1, true, at(2_000));
        assert!(timeouts.may_read(&1, at(2_000)) && timeouts.may_read(&2, at(2_000)));

        timeouts.read(&1, true, at(3_000));
        assert!(!timeouts.may_read(&1, at(7_999)) && timeouts.may_read(&2, at(4_000)));
        // Reading another one meanwhile changes nothing.
        timeouts.read(&2, false, at(4_000));
        assert!(!timeouts.may_read(&1, at(7_999)));
        assert!(timeouts.may_read(&1, at(8_000)));
    }
}
