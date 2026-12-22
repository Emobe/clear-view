//! The hover thread (ADR 0022, 0023, roadmap 11.4b): mouse echo. When the pointer rests it reads
//! what lies under it once and publishes `CoreEvent::PointerText` to the core's `EventHub`.
//!
//! - MTA COM first; it owns no window, hooks nothing and adds no UI Automation event handlers. It
//!   has its own `CUIAutomation8` with the caret thread's 500 ms timeouts, so a hung app under the
//!   pointer delays only mouse echo. No COM object leaves the thread.
//! - Active only while `AppState::mouse_echo_on()`. While inactive it waits for a wake with no
//!   timeout; while active it polls `GetPhysicalCursorPos` every `HOVER_POLL`.
//! - A rest (rest.rs) is the pointer staying within `HOVER_RADIUS` for `tts_mouse_echo_delay_ms`;
//!   one read per rest (read.rs). Our own windows are never read: the root window under the point
//!   is checked first, with no UI Automation call (ADR 0023). Under a LibreOffice root with no
//!   UI Automation Text element, the word or line comes through IAccessible2 (ADR 0025).
//! - A result is dropped when, as the read ends, the pointer has moved away or mouse echo was
//!   switched. A timeout marks the root window hung until the pointer rests over another root.
//! - `CV_HOVER_LOG=1` gives one `[hover]` line per rest: outcome, unit, program, the point, why
//!   `none` said nothing, `fg ours` when the foreground window is ours (B-006a), and ms. Never text
//!   or names.
//! - It changes nothing system-wide.

mod ia2;
mod ia2_iface;
pub(crate) mod map;
pub(crate) mod read;
mod rest;

use std::{
    sync::{Arc, OnceLock, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use cv_core::{CoreEvent, EventHub, PointerUnit, ScreenPoint, SharedState};
use windows::Win32::{
    Foundation::{LPARAM, POINT, WPARAM},
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        Threading::{GetCurrentProcessId, GetCurrentThreadId, INFINITE},
    },
    UI::WindowsAndMessaging::{
        DispatchMessageW, GetForegroundWindow, GetPhysicalCursorPos, GetWindowThreadProcessId, MSG,
        MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PM_REMOVE, PeekMessageW,
        PostThreadMessageW, QS_ALLINPUT, TranslateMessage, WM_QUIT, WM_USER,
    },
};

use crate::caret::create_uia;
use map::Outcome;
use read::Reader;
use rest::Rest;

/// How often the pointer is read while mouse echo is on (ADR 0022).
const HOVER_POLL: Duration = Duration::from_millis(20);
/// How long `shutdown` waits for the thread. A read blocked in a hung app can take up to about
/// twice the UI Automation timeout; after this the thread is left to end with the process.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);

/// True when `CV_HOVER_LOG=1`. Read once.
fn log_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("CV_HOVER_LOG").is_ok_and(|v| v == "1"))
}

/// Handle to the hover thread started by [`spawn_hover_source`].
pub struct HoverHandle {
    thread: JoinHandle<()>,
    /// The thread's id, for `PostThreadMessageW`. 0 if it never reported one.
    tid: u32,
}

/// Wakes the hover thread so it reads the mouse echo settings again. Cheap to copy; safe to call
/// from any thread, also after the thread has ended.
#[derive(Clone, Copy)]
pub struct HoverWaker {
    tid: u32,
}

impl HoverWaker {
    pub fn wake(&self) {
        if self.tid != 0 {
            let _ = unsafe { PostThreadMessageW(self.tid, WM_USER, WPARAM(0), LPARAM(0)) };
        }
    }
}

impl HoverHandle {
    pub fn waker(&self) -> HoverWaker {
        HoverWaker { tid: self.tid }
    }

    /// Asks the thread to exit, then waits up to `SHUTDOWN_WAIT` for it.
    pub fn shutdown(self) {
        if self.tid != 0 {
            let _ = unsafe { PostThreadMessageW(self.tid, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        while !self.thread.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        if self.thread.is_finished() {
            let _ = self.thread.join();
        } else {
            eprintln!("[hover] thread did not stop in time; it ends with the process");
        }
    }
}

/// Starts the hover thread. Returns once the thread has a message queue, so `shutdown` and `wake`
/// can always reach it.
pub fn spawn_hover_source(hub: Arc<EventHub>, state: SharedState) -> HoverHandle {
    let (ready_tx, ready_rx) = mpsc::channel();
    let thread = thread::spawn(move || run(&hub, &state, ready_tx));
    let tid = ready_rx.recv().unwrap_or(0);
    HoverHandle { thread, tid }
}

fn run(hub: &EventHub, state: &SharedState, ready: mpsc::Sender<u32>) {
    // PostThreadMessageW fails until the thread has a message queue; this creates it.
    let mut msg = MSG::default();
    let _ = unsafe { PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE) };
    let _ = ready.send(unsafe { GetCurrentThreadId() });

    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
    if let Err(e) = &com {
        eprintln!("[hover] CoInitializeEx failed: {e}; uia may not answer");
    }
    let reader = create_uia("hover", "mouse echo off").and_then(|uia| match Reader::new(uia) {
        Ok(reader) => Some(reader),
        Err(e) => {
            eprintln!("[hover] cache request failed: {e}; mouse echo off");
            None
        }
    });

    run_loop(hub, state, reader.as_ref());

    drop(reader);
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
}

/// Takes every queued message. False on `WM_QUIT`. The thread has no window, so the messages are
/// only wakes.
fn pump() -> bool {
    let mut msg = MSG::default();
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        if msg.message == WM_QUIT {
            return false;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

/// Whether mouse echo is on and which unit it reads; the stale check compares these.
fn settings(state: &SharedState) -> ((bool, Option<PointerUnit>), Duration) {
    let s = state.read();
    let on = s.mouse_echo_on();
    ((on, s.tts_mouse_echo.unit().filter(|_| on)), Duration::from_millis(u64::from(s.tts_mouse_echo_delay_ms)))
}

fn cursor() -> Option<ScreenPoint> {
    let mut pt = POINT::default();
    unsafe { GetPhysicalCursorPos(&mut pt) }.ok()?;
    Some(ScreenPoint { x: pt.x, y: pt.y })
}

fn run_loop(hub: &EventHub, state: &SharedState, reader: Option<&Reader>) {
    let own_pid = unsafe { GetCurrentProcessId() };
    let mut rest = Rest::new();
    let mut hung: Option<isize> = None;

    loop {
        if !pump() {
            return;
        }
        let (before, delay) = settings(state);
        let (true, Some(unit)) = before else {
            // Off: forget the stay and the hung root, and sleep until woken.
            rest.reset();
            hung = None;
            wait(INFINITE);
            continue;
        };

        let now = Instant::now();
        if let Some(p) = cursor()
            && rest.tick(p, now, delay)
            && let Some(anchor) = rest.anchor()
        {
            let result = read::read(reader, own_pid, &mut hung, p, unit);
            let (after, _) = settings(state);
            // Only a read that found something can be stale; a pointer that can't be read counts
            // as moved.
            let stale = result.found.is_some() && cursor().is_none_or(|q| map::stale(anchor, q, before, after));
            let outcome = if stale { Outcome::Stale } else { result.outcome };
            if log_on() {
                let fg_ours = foreground_pid() == Some(own_pid);
                eprintln!("{}", map::log_line(outcome, unit, &result.exe, p, fg_ours, now.elapsed().as_millis()));
            }
            if !stale && let Some(found) = result.found {
                hub.publish(CoreEvent::PointerText { at: now, app: found.app, target: found.target, key: found.key });
            }
        }
        wait(HOVER_POLL.as_millis() as u32);
    }
}

/// The process of the foreground window, for the log (B-006a). No UI Automation call. `None` when
/// there is no foreground window.
fn foreground_pid() -> Option<u32> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

fn wait(timeout_ms: u32) {
    let _ = unsafe { MsgWaitForMultipleObjectsEx(None, timeout_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
}
