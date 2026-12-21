//! When the pointer has rested (ADR 0022). Pure: the clock and the point are passed in, so the
//! rule is unit-tested without Windows. Taken from the 11.1 probe's `Rest`.

use std::time::{Duration, Instant};

use cv_core::ScreenPoint;

use super::map::moved_away;

/// The pointer rests when it stays within `map::HOVER_RADIUS` of the point where it stopped for the
/// delay. One rest per stay: the next needs it to leave the radius and stop again. Slow drift
/// counts as movement, because the anchor is where the stay started.
#[derive(Debug, Default)]
pub(super) struct Rest {
    /// Where and when the current stay started.
    anchor: Option<(ScreenPoint, Instant)>,
    /// This stay has had its rest.
    rested: bool,
}

impl Rest {
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Forget the stay: mouse echo went off. The next poll starts a new one.
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Where the current stay started, for the stale check after a read.
    pub(super) fn anchor(&self) -> Option<ScreenPoint> {
        self.anchor.map(|(p, _)| p)
    }

    /// One poll of the pointer at `p`. True once per stay, on the first poll at least `delay` after
    /// the stay started. `delay` is read on every poll, so a change applies at once.
    pub(super) fn tick(&mut self, p: ScreenPoint, now: Instant, delay: Duration) -> bool {
        match self.anchor {
            Some((a, since)) if !moved_away(a, p) => {
                if !self.rested && now.saturating_duration_since(since) >= delay {
                    self.rested = true;
                    true
                } else {
                    false
                }
            }
            _ => {
                self.anchor = Some((p, now));
                self.rested = false;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELAY: Duration = Duration::from_millis(300);

    fn p(x: i32, y: i32) -> ScreenPoint {
        ScreenPoint { x, y }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn rests_after_the_delay() {
        let t0 = Instant::now();
        let mut rest = Rest::new();
        assert!(!rest.tick(p(10, 10), t0, DELAY), "the first poll only starts the stay");
        assert!(!rest.tick(p(10, 10), t0 + ms(280), DELAY));
        assert!(rest.tick(p(10, 10), t0 + ms(300), DELAY));
        assert_eq!(rest.anchor(), Some(p(10, 10)));
    }

    #[test]
    fn jitter_inside_the_radius_is_still() {
        let t0 = Instant::now();
        let mut rest = Rest::new();
        rest.tick(p(100, 100), t0, DELAY);
        assert!(!rest.tick(p(103, 97), t0 + ms(100), DELAY));
        assert!(!rest.tick(p(97, 103), t0 + ms(200), DELAY));
        assert!(rest.tick(p(102, 101), t0 + ms(320), DELAY));
        assert_eq!(rest.anchor(), Some(p(100, 100)), "the anchor stays where the stay began");
    }

    #[test]
    fn one_rest_per_stay() {
        let t0 = Instant::now();
        let mut rest = Rest::new();
        rest.tick(p(5, 5), t0, DELAY);
        assert!(rest.tick(p(5, 5), t0 + ms(300), DELAY));
        for n in 1..20 {
            assert!(!rest.tick(p(5, 5), t0 + ms(300 + n * 20), DELAY));
        }
    }

    #[test]
    fn leaving_rearms() {
        let t0 = Instant::now();
        let mut rest = Rest::new();
        rest.tick(p(5, 5), t0, DELAY);
        assert!(rest.tick(p(5, 5), t0 + ms(300), DELAY));
        // Four pixels is outside the radius: a new stay starts there.
        assert!(!rest.tick(p(9, 5), t0 + ms(320), DELAY));
        assert!(!rest.tick(p(9, 5), t0 + ms(600), DELAY));
        assert!(rest.tick(p(9, 5), t0 + ms(620), DELAY));
    }

    #[test]
    fn slow_drift_is_movement() {
        let t0 = Instant::now();
        let mut rest = Rest::new();
        // Two pixels per poll: each poll is inside the last one's radius, but not the anchor's
        // for long, so no stay lasts the delay.
        for n in 0..40 {
            assert!(!rest.tick(p(2 * n, 0), t0 + ms(20 * n as u64), DELAY), "poll {n}");
        }
    }

    #[test]
    fn the_delay_is_read_on_each_poll() {
        let t0 = Instant::now();
        let mut rest = Rest::new();
        rest.tick(p(1, 1), t0, ms(1000));
        assert!(!rest.tick(p(1, 1), t0 + ms(200), ms(1000)));
        assert!(rest.tick(p(1, 1), t0 + ms(220), ms(200)));
    }

    #[test]
    fn reset_starts_a_new_stay() {
        let t0 = Instant::now();
        let mut rest = Rest::new();
        rest.tick(p(1, 1), t0, DELAY);
        assert!(rest.tick(p(1, 1), t0 + ms(300), DELAY));
        rest.reset();
        assert_eq!(rest.anchor(), None);
        assert!(!rest.tick(p(1, 1), t0 + ms(320), DELAY));
        assert!(rest.tick(p(1, 1), t0 + ms(620), DELAY));
    }
}
