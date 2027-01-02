//! The capture loop (ADR 0004). The backend supplies a `CaptureSource`; the loop here publishes
//! its frames to the shared slot and follows the monitor the render thread asks for.

use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use cv_core::{Frame, FrameState, picture::CaptureHealth};

use crate::fault::{CaptureFault, Faulty};

/// How long one `next_frame` call waits for a new frame before the loop checks for a monitor
/// switch again.
const FRAME_TIMEOUT_MS: u32 = 100;

/// How long the thread waits between attempts to make or rebuild a source that failed, for
/// example while the lock screen or a UAC prompt is up (STATUS Finding 16).
const RECONNECT_RETRY: Duration = Duration::from_millis(250);

/// Waits without an error after which capture works again although nothing changed on the screen:
/// one second of `FRAME_TIMEOUT_MS`. A single one is not enough, because some failures come every
/// other call (ADR 0080).
const CALM_WAITS: u32 = 10;

/// What the capture thread and the render thread share. A clone is the same one.
#[derive(Clone, Default)]
pub struct CaptureLink {
    /// The newest frame. The text thread reads it too.
    pub frames: FrameState,
    /// The monitor the render thread wants captured.
    pub output: Arc<AtomicU32>,
    pub health: Arc<CaptureHealth>,
}

/// Why a capture call failed. Each variant keeps the platform's message for the log.
#[derive(Debug, Clone, PartialEq)]
pub enum CaptureError {
    /// The duplication is no longer valid (desktop switch, mode change, full-screen app).
    AccessLost(String),
    /// The graphics device was removed or reset.
    DeviceLost(String),
    Other(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccessLost(m) => write!(f, "access lost: {m}"),
            Self::DeviceLost(m) => write!(f, "device lost: {m}"),
            Self::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// One monitor's desktop image, as CPU frames (ADR 0001).
pub trait CaptureSource {
    /// Waits up to `timeout_ms` for a new frame. `Ok(None)` means no new frame in time.
    fn next_frame(&mut self, timeout_ms: u32) -> Result<Option<Frame>, CaptureError>;
    /// Captures output `idx` from now on. On error the source keeps its current output.
    fn switch_output(&mut self, idx: u32) -> Result<(), CaptureError>;
    /// Rebuilds the source for its current output after an error.
    fn reconnect(&mut self) -> Result<(), CaptureError>;
}

/// Starts the capture thread. `factory` runs on that thread with the output to start on, so
/// the source and any OS objects in it never cross threads. The thread is meant to be left
/// running and never ends on its own: a factory or reconnect that fails is retried every
/// `RECONNECT_RETRY` until capture is available again. `link.health` says whether it fails.
pub fn spawn_capture<S, F>(mut factory: F, link: CaptureLink) -> JoinHandle<()>
where
    S: CaptureSource,
    F: FnMut(u32) -> Result<S, CaptureError> + Send + 'static,
{
    let fault = CaptureFault::from_env(Instant::now());
    let factory = move |idx| {
        if let Some(fault) = &fault {
            fault.check(Instant::now())?;
        }
        Ok(Faulty { source: factory(idx)?, fault })
    };
    spawn_capture_with(factory, link, Arc::new(AtomicBool::new(false)), RECONNECT_RETRY)
}

/// `spawn_capture` with the stop flag and retry delay the tests need to end the thread.
fn spawn_capture_with<S, F>(
    mut factory: F,
    link: CaptureLink,
    stop: Arc<AtomicBool>,
    retry: Duration,
) -> JoinHandle<()>
where
    S: CaptureSource,
    F: FnMut(u32) -> Result<S, CaptureError> + Send + 'static,
{
    std::thread::spawn(move || {
        if let Some((mut source, start)) = make_source(&mut factory, &link, &stop, retry) {
            run_capture(&mut source, start, &link, &stop, retry);
        }
    })
}

/// Calls `factory` for the wanted output until it succeeds. `None` only if `stop` is set.
fn make_source<S, F>(
    factory: &mut F,
    link: &CaptureLink,
    stop: &AtomicBool,
    retry: Duration,
) -> Option<(S, u32)>
where
    F: FnMut(u32) -> Result<S, CaptureError>,
{
    let mut failed = 0u32;
    while !stop.load(Ordering::Relaxed) {
        let start = link.output.load(Ordering::Relaxed);
        match factory(start) {
            Ok(source) => {
                if failed > 0 {
                    eprintln!("[capture] started after {} attempts", failed + 1);
                }
                return Some((source, start));
            }
            Err(e) => {
                if failed == 0 {
                    eprintln!("[capture] init failed: {e} — retrying every {} ms", retry.as_millis());
                }
                failed += 1;
                link.health.set_failing(true);
                std::thread::sleep(retry);
            }
        }
    }
    None
}

/// The loop itself. A failed frame call puts it in an outage: each pass then tries `reconnect`
/// and sleeps `retry` if that fails, without reading frames, until a reconnect succeeds. When the
/// render thread wants another monitor by then, that one is tried too: the old one may be gone. An
/// error straight after a reconnect also sleeps, so no failure makes a fast loop (ADR 0080).
/// Returns only when `stop` is set.
fn run_capture<S: CaptureSource>(
    source: &mut S,
    mut current: u32,
    link: &CaptureLink,
    stop: &AtomicBool,
    retry: Duration,
) {
    let health = &link.health;
    // Failed reconnects in the current outage; `None` while capture works.
    let mut failed_reconnects: Option<u32> = None;
    // No frame call has worked since the last reconnect.
    let mut untried = false;
    // Waits in a row without an error.
    let mut calm = 0;
    // The monitor whose switch was last reported as failed, so it is logged once.
    let mut refused: Option<u32> = None;

    while !stop.load(Ordering::Relaxed) {
        if let Some(failed) = failed_reconnects {
            let back = match source.reconnect() {
                Ok(()) => true,
                Err(e) => {
                    // Logged once per outage, not on every retry.
                    if failed == 0 {
                        eprintln!(
                            "[capture] reconnect failed: {e} — retrying every {} ms",
                            retry.as_millis()
                        );
                    }
                    follow_output(source, &mut current, link, &mut refused)
                }
            };
            if !back {
                failed_reconnects = Some(failed + 1);
                std::thread::sleep(retry);
                continue;
            }
            if failed > 0 {
                eprintln!("[capture] reconnected after {} attempts", failed + 1);
            }
            failed_reconnects = None;
            untried = true;
        }

        follow_output(source, &mut current, link, &mut refused);

        match source.next_frame(FRAME_TIMEOUT_MS) {
            Ok(Some(frame)) => {
                *link.frames.lock().unwrap() = Some(Arc::new(frame));
                health.set_failing(false);
                untried = false;
                calm = 0;
            }
            Ok(None) => {
                untried = false;
                calm += 1;
                if calm >= CALM_WAITS {
                    health.set_failing(false);
                }
            }
            Err(e) => {
                // Logged once until capture works again.
                if !health.failing() {
                    eprintln!("[capture] {e} — reconnecting");
                }
                health.set_failing(true);
                calm = 0;
                failed_reconnects = Some(0);
                if untried {
                    std::thread::sleep(retry);
                }
            }
        }
    }
}

/// Switches to the monitor the render thread wants, if that is another one. True when it did.
/// `refused`: the monitor whose failure was last logged.
fn follow_output<S: CaptureSource>(
    source: &mut S,
    current: &mut u32,
    link: &CaptureLink,
    refused: &mut Option<u32>,
) -> bool {
    let wanted = link.output.load(Ordering::Relaxed);
    if wanted == *current {
        return false;
    }
    match source.switch_output(wanted) {
        Ok(()) => {
            *current = wanted;
            *refused = None;
            true
        }
        Err(e) => {
            if refused.replace(wanted) != Some(wanted) {
                eprintln!("[capture] switch_output({wanted}) failed: {e} — trying on");
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::VecDeque,
        sync::{Mutex, mpsc},
    };

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Call {
        Next,
        Switch(u32),
        Reconnect,
    }

    /// A scripted source. When `frames` runs out, `next_frame` sets `stop`, which ends the loop.
    /// `switches` and `reconnects` succeed once their scripts run out.
    struct Fake {
        frames: VecDeque<Result<Option<Frame>, CaptureError>>,
        switches: VecDeque<bool>,
        reconnects: VecDeque<bool>,
        /// Runs on every `reconnect` call, before its result is decided.
        on_reconnect: Option<Box<dyn FnMut()>>,
        stop: Arc<AtomicBool>,
        calls: Arc<Mutex<Vec<Call>>>,
    }

    impl Fake {
        fn new(frames: Vec<Result<Option<Frame>, CaptureError>>) -> Self {
            Self {
                frames: frames.into(),
                switches: VecDeque::new(),
                reconnects: VecDeque::new(),
                on_reconnect: None,
                stop: Arc::new(AtomicBool::new(false)),
                calls: Arc::new(Mutex::new(Vec::new())),
            }
        }

        fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl CaptureSource for Fake {
        fn next_frame(&mut self, timeout_ms: u32) -> Result<Option<Frame>, CaptureError> {
            assert_eq!(timeout_ms, FRAME_TIMEOUT_MS);
            self.calls.lock().unwrap().push(Call::Next);
            self.frames.pop_front().unwrap_or_else(|| {
                self.stop.store(true, Ordering::Relaxed);
                Ok(None)
            })
        }

        fn switch_output(&mut self, idx: u32) -> Result<(), CaptureError> {
            self.calls.lock().unwrap().push(Call::Switch(idx));
            if self.switches.pop_front().unwrap_or(true) {
                Ok(())
            } else {
                Err(CaptureError::Other("switch refused".into()))
            }
        }

        fn reconnect(&mut self) -> Result<(), CaptureError> {
            self.calls.lock().unwrap().push(Call::Reconnect);
            if let Some(hook) = &mut self.on_reconnect {
                hook();
            }
            if self.reconnects.pop_front().unwrap_or(true) {
                Ok(())
            } else {
                Err(CaptureError::DeviceLost("reconnect refused".into()))
            }
        }
    }

    /// A frame told apart from others by its width.
    fn frame(marker: u32) -> Result<Option<Frame>, CaptureError> {
        Ok(Some(Frame { width: marker, height: 1, data: Vec::new(), output: 0 }))
    }

    fn slot() -> FrameState {
        Arc::new(Mutex::new(None))
    }

    fn slot_marker(slot: &FrameState) -> Option<u32> {
        slot.lock().unwrap().as_ref().map(|f| f.width)
    }

    /// Runs the loop with no retry delay until the fake's script ends.
    fn run(fake: &mut Fake, current: u32, slot: &FrameState, desired_output: u32) -> CaptureLink {
        let link = CaptureLink {
            frames: slot.clone(),
            output: Arc::new(AtomicU32::new(desired_output)),
            ..CaptureLink::default()
        };
        run_link(fake, current, &link);
        link
    }

    fn run_link(fake: &mut Fake, current: u32, link: &CaptureLink) {
        let stop = fake.stop.clone();
        run_capture(fake, current, link, &stop, Duration::ZERO);
    }

    /// `n` waits without a frame.
    fn calm(n: u32) -> Vec<Result<Option<Frame>, CaptureError>> {
        (0..n).map(|_| Ok(None)).collect()
    }

    fn lost() -> Result<Option<Frame>, CaptureError> {
        Err(CaptureError::AccessLost("gone".into()))
    }

    #[test]
    fn frames_reach_the_slot_newest_last() {
        let mut fake = Fake::new(vec![frame(1), frame(2)]);
        let s = slot();
        run(&mut fake, 0, &s, 0);
        assert_eq!(slot_marker(&s), Some(2));
        assert_eq!(fake.calls(), [Call::Next, Call::Next, Call::Next]);
    }

    #[test]
    fn timeout_leaves_the_slot_alone() {
        let mut fake = Fake::new(vec![Ok(None)]);
        let s = slot();
        *s.lock().unwrap() = Some(Arc::new(Frame { width: 7, height: 1, data: Vec::new(), output: 0 }));
        run(&mut fake, 0, &s, 0);
        assert_eq!(slot_marker(&s), Some(7));
    }

    #[test]
    fn requested_output_is_switched_to_once() {
        let mut fake = Fake::new(vec![Ok(None), Ok(None)]);
        run(&mut fake, 0, &slot(), 1);
        assert_eq!(fake.calls(), [Call::Switch(1), Call::Next, Call::Next, Call::Next]);
    }

    #[test]
    fn same_output_is_not_switched() {
        let mut fake = Fake::new(vec![Ok(None)]);
        run(&mut fake, 2, &slot(), 2);
        assert!(!fake.calls().iter().any(|c| matches!(c, Call::Switch(_))));
    }

    #[test]
    fn failed_switch_is_retried_on_the_next_pass() {
        let mut fake = Fake::new(vec![Ok(None), Ok(None)]);
        fake.switches = [false, true].into();
        run(&mut fake, 0, &slot(), 1);
        assert_eq!(
            fake.calls(),
            [Call::Switch(1), Call::Next, Call::Switch(1), Call::Next, Call::Next]
        );
    }

    #[test]
    fn error_reconnects_and_carries_on() {
        let mut fake = Fake::new(vec![lost(), frame(3)]);
        let s = slot();
        run(&mut fake, 0, &s, 0);
        assert_eq!(slot_marker(&s), Some(3));
        assert_eq!(fake.calls(), [Call::Next, Call::Reconnect, Call::Next, Call::Next]);
    }

    #[test]
    fn failed_reconnect_is_retried_then_capture_resumes() {
        let mut fake = Fake::new(vec![lost(), frame(4)]);
        fake.reconnects = [false, false, true].into();
        let s = slot();
        run(&mut fake, 0, &s, 0);
        assert_eq!(slot_marker(&s), Some(4));
        // No frame is asked for while the reconnect keeps failing.
        assert_eq!(
            fake.calls(),
            [
                Call::Next,
                Call::Reconnect,
                Call::Reconnect,
                Call::Reconnect,
                Call::Next,
                Call::Next
            ]
        );
    }

    /// The monitor that was captured may be unplugged: it never comes back then.
    #[test]
    fn a_switch_asked_for_during_an_outage_does_not_wait_for_the_old_monitor() {
        let link = CaptureLink::default();
        let mut fake = Fake::new(vec![lost(), Ok(None)]);
        fake.reconnects = [false, false, false].into();
        let output = link.output.clone();
        fake.on_reconnect = Some(Box::new(move || output.store(1, Ordering::Relaxed)));
        run_link(&mut fake, 0, &link);
        assert_eq!(
            fake.calls(),
            [Call::Next, Call::Reconnect, Call::Switch(1), Call::Next, Call::Next]
        );
    }

    #[test]
    fn when_neither_monitor_can_be_captured_both_are_tried_again() {
        let mut fake = Fake::new(vec![lost()]);
        fake.reconnects = [false, false].into();
        fake.switches = [false, true].into();
        let link = CaptureLink::default();
        let output = link.output.clone();
        fake.on_reconnect = Some(Box::new(move || output.store(1, Ordering::Relaxed)));
        run_link(&mut fake, 0, &link);
        use Call::*;
        assert_eq!(fake.calls(), [Next, Reconnect, Switch(1), Reconnect, Switch(1), Next]);
    }

    #[test]
    fn health_fails_from_an_error_to_the_next_frame() {
        let mut fake = Fake::new(vec![lost()]);
        assert!(run(&mut fake, 0, &slot(), 0).health.failing());
        let mut fake = Fake::new(vec![lost(), frame(1)]);
        assert!(!run(&mut fake, 0, &slot(), 0).health.failing());
    }

    #[test]
    fn a_still_screen_is_no_failure() {
        let mut fake = Fake::new(calm(50));
        assert!(!run(&mut fake, 0, &slot(), 0).health.failing());
    }

    #[test]
    fn after_an_error_a_second_of_calm_is_as_good_as_a_frame() {
        // The run itself ends with one more wait.
        let after = |waits| {
            let mut frames = vec![lost()];
            frames.extend(calm(waits));
            run(&mut Fake::new(frames), 0, &slot(), 0).health.failing()
        };
        assert!(after(CALM_WAITS - 2));
        assert!(!after(CALM_WAITS - 1));
    }

    #[test]
    fn errors_with_waits_between_them_stay_a_failure() {
        let mut frames = Vec::new();
        for _ in 0..20 {
            frames.push(lost());
            frames.extend(calm(2));
        }
        assert!(run(&mut Fake::new(frames), 0, &slot(), 0).health.failing());
    }

    #[test]
    fn an_error_straight_after_a_reconnect_waits() {
        const RETRY: Duration = Duration::from_millis(20);
        let mut fake = Fake::new(vec![lost(), lost(), lost(), lost()]);
        let stop = fake.stop.clone();
        let t = Instant::now();
        run_capture(&mut fake, 0, &CaptureLink::default(), &stop, RETRY);
        assert!(t.elapsed() >= RETRY * 3, "the first one reconnects at once: {:?}", t.elapsed());
    }

    #[test]
    fn spawned_thread_starts_on_the_requested_output_and_publishes() {
        let (tx, rx) = mpsc::channel();
        let s = slot();
        let stop = Arc::new(AtomicBool::new(false));
        let fake_stop = stop.clone();
        let handle = spawn_capture_with(
            move |idx| {
                tx.send(idx).unwrap();
                let mut fake = Fake::new(vec![frame(5)]);
                fake.stop = fake_stop.clone();
                Ok(fake)
            },
            CaptureLink { frames: s.clone(), output: Arc::new(AtomicU32::new(2)), ..CaptureLink::default() },
            stop,
            Duration::ZERO,
        );
        handle.join().unwrap();
        assert_eq!(rx.recv().unwrap(), 2);
        assert_eq!(slot_marker(&s), Some(5));
    }

    #[test]
    fn failed_factory_is_retried_then_frames_publish() {
        let s = slot();
        let stop = Arc::new(AtomicBool::new(false));
        let fake_stop = stop.clone();
        let attempts = Arc::new(AtomicU32::new(0));
        let counted = attempts.clone();
        let handle = spawn_capture_with(
            move |_| {
                if counted.fetch_add(1, Ordering::Relaxed) < 2 {
                    return Err(CaptureError::Other("locked".into()));
                }
                let mut fake = Fake::new(vec![frame(6)]);
                fake.stop = fake_stop.clone();
                Ok(fake)
            },
            CaptureLink { frames: s.clone(), ..CaptureLink::default() },
            stop,
            Duration::ZERO,
        );
        handle.join().unwrap();
        assert_eq!(attempts.load(Ordering::Relaxed), 3);
        assert_eq!(slot_marker(&s), Some(6));
    }

    #[test]
    fn spawned_thread_that_never_gets_a_source_ends_when_stopped() {
        let s = slot();
        let stop = Arc::new(AtomicBool::new(false));
        let factory_stop = stop.clone();
        let attempts = Arc::new(AtomicU32::new(0));
        let counted = attempts.clone();
        let handle = spawn_capture_with(
            move |_| {
                if counted.fetch_add(1, Ordering::Relaxed) == 4 {
                    factory_stop.store(true, Ordering::Relaxed);
                }
                Err::<Fake, _>(CaptureError::Other("no device".into()))
            },
            CaptureLink { frames: s.clone(), ..CaptureLink::default() },
            stop,
            Duration::ZERO,
        );
        handle.join().unwrap();
        assert_eq!(attempts.load(Ordering::Relaxed), 5);
        assert_eq!(slot_marker(&s), None);
    }

    #[test]
    fn errors_print_their_kind_and_message() {
        assert_eq!(CaptureError::AccessLost("x".into()).to_string(), "access lost: x");
        assert_eq!(CaptureError::DeviceLost("y".into()).to_string(), "device lost: y");
        assert_eq!(CaptureError::Other("z".into()).to_string(), "z");
    }
}
