//! Dev switches that make things fail on purpose, so that the way out can be tried (ADR 0080):
//! `CV_FAIL_CAPTURE=10,8` and `CV_FAIL_GRAPHICS=10,3`. Times are seconds from the start of the program.

use std::time::{Duration, Instant};

use cv_core::Frame;

use crate::capture::{CaptureError, CaptureSource};

/// From when, and for how long. `None`: for good.
type Plan = (Duration, Option<Duration>);

/// Reads `10` or `10,8`.
fn plan(text: &str) -> Option<Plan> {
    let secs = |t: &str| t.trim().parse().ok().and_then(|s| Duration::try_from_secs_f32(s).ok());
    match text.split_once(',') {
        Some((from, span)) => Some((secs(from)?, Some(secs(span)?))),
        None => Some((secs(text)?, None)),
    }
}

/// The capture failure asked for with `CV_FAIL_CAPTURE`, counted from `start`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CaptureFault {
    start: Instant,
    plan: Plan,
}

impl CaptureFault {
    pub(crate) fn from_env(start: Instant) -> Option<Self> {
        let text = std::env::var("CV_FAIL_CAPTURE").ok()?;
        let plan = plan(&text);
        match plan {
            Some(plan) => eprintln!("[capture] CV_FAIL_CAPTURE: failing on purpose, {plan:?}"),
            None => eprintln!("[capture] CV_FAIL_CAPTURE: not understood, give seconds such as 10 or 10,8"),
        }
        Some(Self { start, plan: plan? })
    }

    pub(crate) fn check(&self, now: Instant) -> Result<(), CaptureError> {
        let (from, span) = self.plan;
        let at = now.saturating_duration_since(self.start);
        let fails = at >= from && span.is_none_or(|span| at < from + span);
        if fails { Err(CaptureError::Other("made to fail by CV_FAIL_CAPTURE".into())) } else { Ok(()) }
    }
}

/// The graphics devices to lose, asked for with `CV_FAIL_GRAPHICS`: `10` loses the one in use at
/// second 10, `10,3` also the next two that are made.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GraphicsFault {
    start: Instant,
    from: Duration,
    left: u32,
}

impl GraphicsFault {
    pub(crate) fn from_env(start: Instant) -> Option<Self> {
        let text = std::env::var("CV_FAIL_GRAPHICS").ok()?;
        let fault = Self::read(&text, start);
        match &fault {
            Some(f) => eprintln!("[render] CV_FAIL_GRAPHICS: losing {} devices from {:?}", f.left, f.from),
            None => eprintln!("[render] CV_FAIL_GRAPHICS: not understood, give 10 or 10,3"),
        }
        fault
    }

    fn read(text: &str, start: Instant) -> Option<Self> {
        let (from, times) = text.split_once(',').unwrap_or((text, "1"));
        Some(Self { start, from: plan(from)?.0, left: times.trim().parse().ok()? })
    }

    /// Whether the device in use is to be lost now. Counts it.
    pub(crate) fn is_due(&mut self, now: Instant) -> bool {
        let due = self.left > 0 && now.saturating_duration_since(self.start) >= self.from;
        if due {
            self.left -= 1;
        }
        due
    }
}

/// A source that fails when it is told to.
pub(crate) struct Faulty<S> {
    pub(crate) source: S,
    pub(crate) fault: Option<CaptureFault>,
}

impl<S> Faulty<S> {
    fn check(&self) -> Result<(), CaptureError> {
        self.fault.map_or(Ok(()), |fault| fault.check(Instant::now()))
    }
}

impl<S: CaptureSource> CaptureSource for Faulty<S> {
    fn next_frame(&mut self, timeout_ms: u32) -> Result<Option<Frame>, CaptureError> {
        self.check()?;
        self.source.next_frame(timeout_ms)
    }

    fn switch_output(&mut self, idx: u32) -> Result<(), CaptureError> {
        self.check()?;
        self.source.switch_output(idx)
    }

    fn reconnect(&mut self) -> Result<(), CaptureError> {
        self.check()?;
        self.source.reconnect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn a_plan_is_one_or_two_numbers() {
        assert_eq!(plan("10"), Some((secs(10), None)));
        assert_eq!(plan(" 10 , 8"), Some((secs(10), Some(secs(8)))));
        assert_eq!(plan("0.5"), Some((Duration::from_millis(500), None)));
        for bad in ["", "x", "10,", ",8", "-1", "1,2,3"] {
            assert_eq!(plan(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn so_many_devices_are_lost_and_no_more() {
        let start = Instant::now();
        let lost = |text| {
            let mut fault = GraphicsFault::read(text, start).unwrap();
            assert!(!fault.is_due(start + secs(9)));
            (0..5).filter(|_| fault.is_due(start + secs(10))).count()
        };
        assert_eq!((lost("10"), lost("10,3"), lost(" 10 , 0")), (1, 3, 0));
        assert!(["", "x", "10,", "10,x", "1,2,3"].iter().all(|t| GraphicsFault::read(t, start).is_none()));
    }

    #[test]
    fn it_fails_only_in_its_time() {
        let start = Instant::now();
        let fault = CaptureFault { start, plan: (secs(10), Some(secs(8))) };
        let fails = |at| fault.check(start + secs(at)).is_err();
        assert_eq!([0, 9, 10, 17, 18, 60].map(fails), [false, false, true, true, false, false]);
        let for_good = CaptureFault { start, plan: (secs(1), None) };
        assert!(for_good.check(start + secs(9999)).is_err());
    }
}
