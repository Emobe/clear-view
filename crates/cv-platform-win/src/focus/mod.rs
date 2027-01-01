//! The focus thread (ADR 0015, roadmap 9.4b). It reads the control that has focus and publishes
//! `CoreEvent::FocusChanged` to the core's `EventHub`.
//!
//! - MTA COM first; it owns no window and adds no UI Automation event handlers. It has its own
//!   `CUIAutomation8` with the caret thread's 500 ms timeouts, so a hung app's focus read never
//!   delays caret tracking. No COM object leaves the thread.
//! - It hooks foreground and focus WinEvents out of context. The callback only queues the event;
//!   a pure `FocusFilter` in cv-core decides when to read (after the burst settles) and what to
//!   publish.
//! - It reads only while `tts_enabled` or `follow_focus` is true (roadmap 9.9), and never when the
//!   foreground window is ours. With both off it takes the WinEvents and drops them. With only
//!   `follow_focus` on it reads the control and no more: no dialog text, no value (nothing is
//!   spoken, and the magnifier needs only the rectangle).
//! - One read: UI Automation for the control that has focus now (one cached call, no value), MSAA
//!   for the newest event's object, values only after `value_allowed`, then `focus::merge`.
//! - A window that comes to the front is also read as a dialog, once (ADR 0016, dialog.rs): its
//!   text is found by a bounded walk and kept per (window, inner dialog) pair (cache.rs), so every
//!   later read there carries it.
//! - The dialog inside the foreground window that holds the focus (a property page, a XAML prompt)
//!   is found by inner.rs (ADR 0018). `Reading` carries the window and dialog keys so the filter
//!   sees a new window or dialog even when its WinEvent did not come.
//! - A window read (ADR 0019, window.rs) is asked for with [`FocusWaker::read_window`]: the press
//!   time goes into a slot and a `WM_APP` wakes the thread, which reads the foreground window's
//!   controls when no focus read is due and publishes `CoreEvent::WindowRead`. It is dropped when
//!   speech is off, and when a foreground WinEvent arrived while it ran.
//! - Typing echo (ADR 0020, roadmap 10.2b1): while `AppState::typing_echo_on`, the strokes the
//!   hotkey thread passes to [`FocusWaker::typed`] go through cv-core's `TypingGate` with every
//!   WinEvent (and its own time) and every merged reading; what passes is published as
//!   `CoreEvent::KeyTyped`. The gate may ask for a forced read, which runs as a focus read does.
//!   No character is ever logged: `[focus] typing` lines give how many keys passed in a window and
//!   only whether any were dropped, never how many.
//! - Caret speech (ADR 0021, roadmap 10.4c): the gate also runs while only caret echo is on
//!   (`AppState::nav_keys_wanted`). When it lets a navigation key through and asks for a
//!   `CaretRead` (only while `AppState::caret_echo_on`), the thread reads the text at the caret
//!   (caret_text.rs: same-call `IsPassword`, editable text only, same app, `isActive`, cut to the
//!   focused element, then the range guard, ADR 0038, 0048) and publishes `CoreEvent::CaretText`. `CV_FOCUS_LOG=1` gives one `[focus] caret` line per read, never the
//!   text.
//! - It changes nothing system-wide; its hooks are removed when it ends.

mod cache;
pub(crate) mod dialog;
mod caret_text;
mod inner;
// The hover thread shares the role table, the key hash and the hung rule (ADR 0022).
pub(crate) mod map;
mod read;
mod walk;
mod window;

use std::{
    cell::RefCell,
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock, PoisonError, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use cv_core::{
    AppId, CaretRead, Control, CoreEvent, EventHub, FocusFilter, GateReading, HiddenText, KeyStroke, Password,
    Reading, SharedState, TypedKey, TypingGate, Value, WindowInfo,
    focus::{merge, value_allowed},
    typing::no_echo,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        Threading::{GetCurrentProcessId, GetCurrentThreadId, INFINITE},
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, IUIAutomation, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{
            DispatchMessageW, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, GA_ROOT, GetAncestor,
            GetWindowThreadProcessId, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PM_REMOVE,
            PeekMessageW, PostThreadMessageW, QS_ALLINPUT, TranslateMessage,
            WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_QUIT, WM_USER,
        },
    },
};

use crate::caret::{UIA_TIMEOUT_MS, create_uia, exe_name, foreground};
use cache::DialogCache;
use dialog::{Target, window_class};
use map::Plan;
use read::{Requests, Stored, UiaReading};

/// How long `shutdown` waits for the thread. A read blocked in a hung app can take up to about
/// twice `UIA_TIMEOUT_MS`; after this the thread is left to end with the process.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);

/// True when `CV_FOCUS_LOG=1`: the `[focus]` lines also give the control's name, and each read
/// gets a line with its timings, and each typed key that passed the gate a `[keys]` line with
/// its kind. Never a value or a character. Read once.
fn log_names() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("CV_FOCUS_LOG").is_ok_and(|v| v == "1"))
}

/// What the hook callback saw, queued for the loop.
struct Event {
    at: Instant,
    /// The event's own time (`dwmsEventTime`), compared with each stroke's message time by the
    /// typing gate (ADR 0020).
    time_ms: u32,
    foreground: bool,
    stored: Stored,
}

/// Strokes from the hotkey thread, until the focus thread takes them (ADR 0020). One focus thread
/// per process, so one queue. A static keeps `FocusWaker` `Copy`, as `WINDOW_REQUEST` does.
static STROKES: Mutex<VecDeque<KeyStroke>> = Mutex::new(VecDeque::new());
/// The queue holds at most this many strokes; the oldest go first. The thread may be blocked in a
/// read of a hung window for about a second.
const STROKES_MAX: usize = 64;
/// `CV_FOCUS_LOG`: a focus event this soon after a key that can move focus gives a clock line.
const CLOCK_WINDOW: Duration = Duration::from_secs(2);
/// Posted with each stroke, only to wake the thread.
const WM_TYPED: u32 = WM_APP + 1;

fn put_stroke(stroke: KeyStroke) {
    let mut queue = STROKES.lock().unwrap_or_else(PoisonError::into_inner);
    if queue.len() == STROKES_MAX {
        queue.pop_front();
    }
    queue.push_back(stroke);
}

fn take_strokes() -> VecDeque<KeyStroke> {
    std::mem::take(&mut *STROKES.lock().unwrap_or_else(PoisonError::into_inner))
}

/// When the window-read key was pressed, until the thread takes it (ADR 0019). A newer press
/// overwrites an older one that has not been taken. One focus thread per process, so one slot.
static WINDOW_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

fn put_window_request(at: Instant) {
    *WINDOW_REQUEST.lock().unwrap_or_else(PoisonError::into_inner) = Some(at);
}

fn take_window_request() -> Option<Instant> {
    WINDOW_REQUEST.lock().unwrap_or_else(PoisonError::into_inner).take()
}

thread_local! {
    /// Filled by `on_win_event`, drained by the loop. Out-of-context events arrive on the thread
    /// that set the hook, inside its message retrieval, so the two never overlap.
    static QUEUE: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

/// Handle to the focus thread started by [`spawn_focus_source`].
pub struct FocusHandle {
    thread: JoinHandle<()>,
    /// The thread's id, for `PostThreadMessageW`. 0 if it never reported one.
    tid: u32,
}

/// Wakes the focus thread so it reads `tts_enabled` again. Cheap to copy; safe to call from any
/// thread, also after the thread has ended.
#[derive(Clone, Copy)]
pub struct FocusWaker {
    tid: u32,
}

impl FocusWaker {
    pub fn wake(&self) {
        if self.tid != 0 {
            let _ = unsafe { PostThreadMessageW(self.tid, WM_USER, WPARAM(0), LPARAM(0)) };
        }
    }

    /// Asks the thread to read the foreground window's controls (ADR 0019, Ctrl+Alt+Shift+W). The
    /// answer is a `CoreEvent::WindowRead` on the hub, stamped with the time of this call. Does
    /// nothing while speech is off: the thread drops the request.
    pub fn read_window(&self) {
        put_window_request(Instant::now());
        if self.tid != 0 {
            let _ = unsafe { PostThreadMessageW(self.tid, WM_APP, WPARAM(0), LPARAM(0)) };
        }
    }

    /// Passes a keystroke to the typing gate (ADR 0020). Called by app from the hotkey thread for
    /// each wanted key down; the thread drops it when typing echo is off there.
    pub fn typed(&self, stroke: KeyStroke) {
        put_stroke(stroke);
        if self.tid != 0 {
            let _ = unsafe { PostThreadMessageW(self.tid, WM_TYPED, WPARAM(0), LPARAM(0)) };
        }
    }
}

impl FocusHandle {
    pub fn waker(&self) -> FocusWaker {
        FocusWaker { tid: self.tid }
    }

    /// Asks the thread to unhook and exit, then waits up to `SHUTDOWN_WAIT` for it.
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
            eprintln!("[focus] thread did not stop in time; it ends with the process");
        }
    }
}

/// Starts the focus thread. Returns once the thread has a message queue, so `shutdown` and
/// `wake` can always reach it.
pub fn spawn_focus_source(hub: Arc<EventHub>, state: SharedState) -> FocusHandle {
    let (ready_tx, ready_rx) = mpsc::channel();
    let thread = thread::spawn(move || run(&hub, &state, ready_tx));
    let tid = ready_rx.recv().unwrap_or(0);
    FocusHandle { thread, tid }
}

fn run(hub: &EventHub, state: &SharedState, ready: mpsc::Sender<u32>) {
    // PostThreadMessageW fails until the thread has a message queue; this creates it.
    let mut msg = MSG::default();
    let _ = unsafe { PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE) };
    let _ = ready.send(unsafe { GetCurrentThreadId() });

    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
    if let Err(e) = &com {
        eprintln!("[focus] CoInitializeEx failed: {e}; msaa and uia may not answer");
    }
    let uia = create_uia("focus", "uia off");
    let requests = uia.as_ref().and_then(|uia| match Requests::new(uia) {
        Ok(requests) => Some(requests),
        Err(e) => {
            eprintln!("[focus] cache request failed: {e}; uia off");
            None
        }
    });
    let hooks = install_hooks();

    run_loop(hub, state, uia.as_ref().zip(requests.as_ref()));

    for hook in hooks {
        let _ = unsafe { UnhookWinEvent(hook) };
    }
    drop(requests);
    drop(uia);
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
}

fn install_hooks() -> Vec<HWINEVENTHOOK> {
    let mut hooks = Vec::new();
    for event in [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_FOCUS] {
        let hook = unsafe {
            SetWinEventHook(
                event,
                event,
                None,
                Some(on_win_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_invalid() {
            eprintln!("[focus] SetWinEventHook failed for event {event:#x}");
        } else {
            hooks.push(hook);
        }
    }
    hooks
}

/// Only records what happened: out-of-context callbacks must return quickly (Microsoft docs),
/// and the loop does the reading.
unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    time: u32,
) {
    QUEUE.with(|queue| {
        queue.borrow_mut().push(Event {
            at: Instant::now(),
            time_ms: time,
            foreground: event == EVENT_SYSTEM_FOREGROUND,
            stored: Stored { hwnd, id_object, id_child },
        })
    });
}

/// What the loop keeps between reads.
#[derive(Default)]
struct Session {
    filter: FocusFilter,
    /// The newest event since the last read, for the MSAA half.
    newest: Option<Stored>,
    /// The foreground window a UI Automation call timed out in; skipped until the foreground
    /// window changes.
    hung: Option<isize>,
    /// Foreground WinEvents taken while speech was on: a window read that sees this change while
    /// it runs belongs to a window that is no longer in front (ADR 0019).
    foreground_events: u64,
    /// The text the dialog check gave for each (foreground window, inner dialog) pair, empty for a
    /// window that is not a dialog, so the walk runs once per pair (ADR 0016, 0018).
    dialog: DialogCache,
    /// The password gate for typing echo (ADR 0020), fed only while typing echo is on.
    gate: TypingGate,
    typing: TypingLog,
}

/// What the `[focus] typing` lines say. Per foreground window: how many keys passed, and only
/// whether any were dropped (a count would give a password's length, ADR 0020).
#[derive(Default)]
struct TypingLog {
    /// The window the counts are for: its key and program.
    window: Option<(u64, String)>,
    passed: u32,
    dropped: bool,
    /// `CV_FOCUS_LOG`: the last gate verdict logged and its window, so a line comes only on a change.
    verdict: Option<(u64, &'static str)>,
    /// `CV_FOCUS_LOG`: the last key that can move focus, by message time and by receipt, for the
    /// clock line (ADR 0020 asks whether message times and WinEvent times share a clock).
    barrier_key: Option<(u32, Instant)>,
}

impl TypingLog {
    /// Prints the counts for the window so far, if anything was typed, and starts again.
    fn flush(&mut self) {
        if let Some((_, exe)) = &self.window
            && (self.passed > 0 || self.dropped)
        {
            let dropped = if self.dropped { ", some dropped" } else { "" };
            eprintln!("[focus] typing in {exe}: {} passed{dropped}", self.passed);
        }
        self.passed = 0;
        self.dropped = false;
    }

    /// A reading of `window_key` in `exe`: a new window prints the old one's counts.
    fn window(&mut self, window_key: u64, exe: &str) {
        if self.window.as_ref().map(|(key, _)| *key) != Some(window_key) {
            self.flush();
            self.window = Some((window_key, exe.to_string()));
        }
    }
}

/// Why the gate lets keys through in a reading or not, for `CV_FOCUS_LOG`. Anything it can't name
/// is "can't tell", as the gate treats it.
fn verdict(reading: &GateReading) -> &'static str {
    match (&reading.app, reading.password) {
        (None, _) => "no echo: no program, or our own window",
        (Some(_), None) => "no echo: no control",
        (Some(app), Some(Password::No)) => {
            if no_echo(&app.exe, &reading.class) { "no echo: on the no-echo list" } else { "echo" }
        }
        (Some(_), Some(Password::Yes)) => "no echo: password",
        _ => "no echo: can't tell",
    }
}

/// Runs messages (the WinEvent callbacks run inside `PeekMessageW`), then moves the queued strokes
/// into the typing gate and the queued events into the filter and the gate. Returns false on
/// `WM_QUIT`. While speech is off the events are dropped, and while the gate is off (neither typing
/// echo nor caret echo) the strokes.
fn pump(session: &mut Session, wanted: bool, typing: bool) -> bool {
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
    for stroke in take_strokes() {
        if typing {
            if stroke.key.is_barrier() {
                session.typing.barrier_key = Some((stroke.time_ms, stroke.at));
            }
            session.gate.stroke(stroke);
        }
    }
    for event in QUEUE.take() {
        if typing {
            session.gate.winevent(event.at, event.time_ms);
            // The same gap twice: by the two Windows times, and by our receipt times. If the
            // Windows times share a clock the two are close (ours a little longer: it includes
            // how long the event waited to be pumped). A key older than `CLOCK_WINDOW` tells
            // nothing about the clock, so it gives no line.
            if let Some((key_time, key_at)) = session.typing.barrier_key.take()
                && log_names()
            {
                let ours = event.at.saturating_duration_since(key_at);
                if ours < CLOCK_WINDOW {
                    let windows = event.time_ms.wrapping_sub(key_time) as i32;
                    eprintln!(
                        "[focus] typing clock: focus event {windows} ms after the key by Windows times, {} ms by ours",
                        ours.as_millis()
                    );
                }
            }
        }
        if wanted {
            session.filter.winevent(event.at, event.foreground);
            if event.foreground {
                session.foreground_events += 1;
            }
            if event.foreground && log_names() {
                eprintln!("[focus] foreground event: class {:?}", window_class(event.stored.hwnd));
            }
            session.newest = Some(event.stored);
        }
    }
    true
}

fn run_loop(hub: &EventHub, state: &SharedState, uia: Option<(&IUIAutomation, &Requests)>) {
    let own_pid = unsafe { GetCurrentProcessId() };
    let mut session = Session::default();
    let mut was_wanted = false;
    let mut was_speech = false;
    let mut was_keys = (false, false);

    loop {
        // `typing` is whether the gate runs: for typing echo, and for caret speech (ADR 0021).
        let (speech, follow, chars, typing, caret_reads) = {
            let s = state.read();
            (s.tts_enabled, s.follow_focus, s.typing_echo_on(), s.nav_keys_wanted(), s.caret_echo_on())
        };
        let wanted = speech || follow;
        // Either switch changes what a read does, so the session starts over.
        if wanted != was_wanted || speech != was_speech {
            was_wanted = wanted;
            was_speech = speech;
            session.typing.flush();
            session = Session::default();
            if wanted {
                // Read once, as if the foreground window had just changed.
                session.filter.winevent(Instant::now(), true);
            }
        }
        // The gate forgets what it held when typing echo or caret echo turns on or off (ADR 0020,
        // 0021): the keys the hotkey thread forwards change with them.
        if (chars, typing) != was_keys {
            was_keys = (chars, typing);
            session.typing.flush();
            session.gate.reset();
            session.typing = TypingLog::default();
        }
        session.gate.set_caret_reads(caret_reads);
        if !pump(&mut session, wanted, typing) {
            return;
        }

        // After the pump, so the gate has every WinEvent received so far (ADR 0020, rule 1).
        let forced = typing && release(&mut session, hub, own_pid, uia);
        let due = session.filter.due(Instant::now());
        if wanted && (forced || due) {
            let started = Instant::now();
            session.filter.begin_read();
            let newest = session.newest.take();
            let (reading, class) =
                read_focus(uia, own_pid, &mut session.hung, &mut session.dialog, newest, speech);
            // Events that arrived while the read ran make it stale (the filter drops it).
            if !pump(&mut session, wanted, typing) {
                return;
            }
            // Every reading, before the filter drops any as stale or a duplicate (ADR 0020).
            if typing {
                feed_gate(&mut session, started, &reading, class);
            }
            // A read only the gate asked for does not announce the same control again because
            // its text changed as the user typed (roadmap 10.3).
            let event = if due {
                session.filter.finish_read(Instant::now(), reading)
            } else {
                session.filter.finish_forced_read(Instant::now(), reading)
            };
            // Our own window raises no WinEvent here, so a read it came in front of is not stale to
            // the filter. The toolbar says itself where the keyboard is (ADR 0077).
            let ours = foreground().is_some_and(|f| f.pid == own_pid);
            if let Some(event) = event.filter(|_| !ours) {
                log_event(&event);
                hub.publish(event);
            }
            continue;
        }

        // A key press asking for the window read. Taken every time round while speech is off, so
        // a press made then is not answered later. With speech on it waits for the focus read
        // that is due or still settling (at most `SETTLE_MAX`), so the answer and the last focus
        // event describe the same window and the focus announcement does not cut the answer off.
        if !speech {
            let _ = take_window_request();
        } else if session.filter.next_deadline().is_none()
            && let Some(at) = take_window_request()
        {
            let before = session.foreground_events;
            let event = window::read(uia, own_pid, &mut session.hung, &session.dialog, at);
            // Events that arrived while the read ran are counted here.
            if !pump(&mut session, wanted, typing) {
                return;
            }
            if session.foreground_events == before {
                log_event(&event);
                hub.publish(event);
            } else {
                eprintln!("[focus] window read dropped: the foreground window changed while it ran");
            }
            continue;
        }

        let now = Instant::now();
        let deadline = [
            session.filter.next_deadline().filter(|_| wanted),
            session.gate.next_deadline(now).filter(|_| typing),
        ]
        .into_iter()
        .flatten()
        .min();
        let timeout = match deadline {
            Some(deadline) => deadline.saturating_duration_since(now).as_millis() as u32,
            None => INFINITE,
        };
        let _ = unsafe {
            MsgWaitForMultipleObjectsEx(None, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
    }
}

/// Lets through or drops what the typing gate can decide now and publishes what passed, then makes
/// the caret read the gate asks for, if any (ADR 0021). Returns whether the gate asks for a forced
/// read.
fn release(
    session: &mut Session,
    hub: &EventHub,
    own_pid: u32,
    uia: Option<(&IUIAutomation, &Requests)>,
) -> bool {
    // Our own windows raise no WinEvent and give no reading (`WINEVENT_SKIPOWNPROCESS`), so this
    // is checked directly, with no cross-process call (ADR 0020, rule 6).
    let ours = foreground().is_some_and(|f| f.pid == own_pid);
    let step = session.gate.poll(Instant::now(), ours);
    for event in step.publish {
        if let CoreEvent::KeyTyped { key, .. } = &event
            && *key != TypedKey::Break
        {
            session.typing.passed += 1;
        }
        // The dev check of 10.2b1, behind `CV_FOCUS_LOG` since 10.2b2 speaks the keys: the kind
        // of key only, never the character. Only keys that passed the gate.
        if log_names() {
            eprintln!("[keys] {}", event.describe());
        }
        hub.publish(event);
    }
    session.typing.dropped |= session.gate.take_any_dropped();
    if let Some(request) = step.caret {
        caret_read(session, hub, uia, &request);
    }
    step.read
}

/// The caret text read for a navigation key the gate let through (ADR 0021). Publishes
/// `CoreEvent::CaretText` only when the read's own checks pass. A timeout marks the foreground
/// window hung, as a focus read does, and no read is made there until the foreground changes.
fn caret_read(
    session: &mut Session,
    hub: &EventHub,
    uia: Option<(&IUIAutomation, &Requests)>,
    request: &CaretRead,
) {
    let started = Instant::now();
    let fg = foreground();
    let hung = fg.as_ref().is_some_and(|f| session.hung == Some(f.hwnd.0 as isize));
    let result = match uia.and_then(|(uia, requests)| Some(uia).zip(requests.caret.as_ref())) {
        _ if hung => Err(caret_text::Outcome::Hung),
        None => Err(caret_text::Outcome::NoUia),
        Some((uia, tools)) => caret_text::read(uia, tools, request),
    };
    let outcome = match &result {
        Ok(_) => caret_text::Outcome::Spoken,
        Err(outcome) => *outcome,
    };
    if outcome == caret_text::Outcome::TimedOut
        && let Some(f) = &fg
    {
        eprintln!("[focus] uia timed out in {} (caret read); skipped until the foreground changes", f.pid);
        session.hung = Some(f.hwnd.0 as isize);
    }
    if log_names() {
        let ms = started.elapsed().as_millis();
        eprintln!("{}", caret_text::log_line(request.unit, &request.app.exe, outcome, ms));
    }
    if let Ok(text) = result {
        hub.publish(CoreEvent::CaretText {
            at: request.at,
            app: request.app.clone(),
            unit: request.unit,
            text: HiddenText(text),
        });
    }
}

/// Gives the gate one merged reading from a read that started at `started`.
fn feed_gate(session: &mut Session, started: Instant, reading: &Reading, class: String) {
    let gate_reading = GateReading {
        app: reading.app.clone(),
        class,
        password: reading.control.as_ref().map(|c| c.states.password),
    };
    if let Some(app) = &reading.app {
        session.typing.window(reading.window_key, &app.exe);
    }
    if log_names() {
        let v = verdict(&gate_reading);
        if session.typing.verdict != Some((reading.window_key, v)) {
            session.typing.verdict = Some((reading.window_key, v));
            let exe = reading.app.as_ref().map_or("?", |a| a.exe.as_str());
            eprintln!("[focus] typing gate: {exe} class {:?}: {v}", gate_reading.class);
        }
    }
    session.gate.reading(started, gate_reading);
}

fn log_event(event: &CoreEvent) {
    let mut line = format!("[focus] {}", event.describe());
    if log_names()
        && let CoreEvent::FocusChanged { control: Some(c), .. } = event
    {
        line.push_str(&format!(" name {:?}", c.name));
    }
    eprintln!("{line}");
}

/// One read of the foreground window, the dialog inside it that holds the focus, and the focused
/// control. The window stays the foreground window (ADR 0015); `window_key` and `dialog_key` let
/// the filter see a new window or dialog (ADR 0018). Also returns the foreground window's class
/// for the typing gate's no-echo list (ADR 0020), empty when there is none or it is ours.
fn read_focus(
    uia: Option<(&IUIAutomation, &Requests)>,
    own_pid: u32,
    hung: &mut Option<isize>,
    cache: &mut DialogCache,
    newest: Option<Stored>,
    speech: bool,
) -> (Reading, String) {
    let nothing = || {
        let reading = Reading { app: None, window: WindowInfo::new(""), control: None, window_key: 0, dialog_key: None };
        (reading, String::new())
    };
    let Some(fg) = foreground() else {
        return nothing();
    };
    // The foreground window changed: the old hung mark no longer applies.
    if hung.is_some_and(|h| h != fg.hwnd.0 as isize) {
        *hung = None;
    }
    match map::read_plan(true, fg.pid, own_pid, fg.hwnd.0 as isize, *hung) {
        // No call into our own windows, and nothing to say about them.
        Plan::Own | Plan::Off => return nothing(),
        Plan::Hung | Plan::Read => {}
    }
    if log_names() {
        log_event_root(newest.as_ref(), fg.hwnd);
    }

    let exe = exe_name(fg.pid);
    let mut window = WindowInfo::new(read::window_title(fg.hwnd));
    // The shell's staging window and the desktop have no program name: nothing to say.
    let app = (exe != "?").then_some(AppId { pid: fg.pid, exe });
    let key = fg.hwnd.0 as isize;
    let window_key = key as usize as u64;
    let (control, focused) = if app.is_none() || *hung == Some(key) {
        (None, None)
    } else {
        read_control(uia, &fg, hung, newest, speech)
    };

    // The control is kept if the dialog read hangs (ADR 0016); a hung control read skips it.
    let mut dialog_key = None;
    // Dialog text is for speech only.
    if speech && app.is_some() && *hung != Some(key) {
        // A handle can be reused by another dialog later, so another window's pairs go.
        cache.keep_window(window_key);
        let lookup = inner::find(uia, fg.hwnd, focused.as_ref());
        if log_names() {
            log_lookup(&lookup);
        }
        if lookup.hung {
            eprintln!("[focus] dialog ancestor lookup timed out in {}; skipped until the foreground changes", fg.pid);
            *hung = Some(key);
        } else {
            dialog_key = lookup.inner.as_ref().map(|inner| inner.key);
            if let Some(inner) = &lookup.inner {
                window.dialog_name = inner.name.clone();
            }
            window.dialog_text = match cache.get(window_key, dialog_key) {
                Some(text) => text.to_vec(),
                None => {
                    // The inner dialog if there is one, else the window when the check says it is
                    // a dialog (ADR 0018).
                    let fg_target = Target::Window(fg.hwnd);
                    let target = lookup.inner.as_ref().map_or(&fg_target, |inner| &inner.target);
                    let outcome = dialog::read_dialog(uia, target, &window.title);
                    if outcome.hung {
                        *hung = Some(key);
                    } else {
                        cache.put(window_key, dialog_key, outcome.text.clone());
                    }
                    outcome.text
                }
            };
        }
    }
    (Reading { app, window, control, window_key, dialog_key }, window_class(fg.hwnd))
}

/// `CV_FOCUS_LOG` only: the newest focus event's window root when it is not the foreground window
/// (ADR 0018). Classes only; titles stay in the `new window` line.
fn log_event_root(newest: Option<&Stored>, fg: HWND) {
    let Some(newest) = newest else {
        return;
    };
    let root = unsafe { GetAncestor(newest.hwnd, GA_ROOT) };
    if !root.is_invalid() && root != fg {
        eprintln!("[focus] event root class {:?} is not the foreground", window_class(root));
    }
}

/// `CV_FOCUS_LOG` only: how the inner dialog lookup went and what it cost. Nothing for a read in
/// which the lookup found nothing and made no UI Automation call.
fn log_lookup(lookup: &inner::Lookup) {
    if lookup.inner.is_none() && lookup.normalize.is_none() {
        return;
    }
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let (via, name) = lookup.inner.as_ref().map_or(("none", ""), |inner| (inner.via, inner.name.as_str()));
    let normalize = lookup.normalize.map_or("not run".to_string(), |d| format!("{:.1} ms", ms(d)));
    eprintln!(
        "[focus] inner dialog via {via}: name {name:?}, chain {:.1} ms, normalize {normalize}",
        ms(lookup.chain),
    );
}

/// Both sources, the values the password rule allows, and the merge.
fn read_control(
    uia: Option<(&IUIAutomation, &Requests)>,
    fg: &crate::caret::Foreground,
    hung: &mut Option<isize>,
    newest: Option<Stored>,
    speech: bool,
) -> (Option<Control>, Option<UiaReading>) {
    let started = Instant::now();
    let mut uia_reading = None;
    let mut uia_error = None;
    if let Some((uia, requests)) = uia {
        match read::uia_read(uia, requests) {
            // The desktop itself as the focused element (Finding 29) is no reading of a control.
            Ok(r) if map::is_desktop_pane(r.control.role, &r.class) => {
                if log_names() {
                    eprintln!("[focus] uia answered the desktop pane (class {:?}); not used", r.class);
                }
            }
            Ok(r) => uia_reading = Some(r),
            Err(e) => {
                if map::is_hung(e.code().0, started.elapsed().as_millis() as u64, UIA_TIMEOUT_MS) {
                    eprintln!("[focus] uia timed out in {}; skipped until the foreground changes", fg.pid);
                    *hung = Some(fg.hwnd.0 as isize);
                    return (None, None);
                }
                uia_error = Some(e);
            }
        }
    }
    let uia_ms = started.elapsed().as_millis();

    // The event's object, only if it belongs to the foreground program: a focus event from a
    // background window is not what the user is looking at.
    let msaa_started = Instant::now();
    let msaa_reading = newest
        .filter(|s| {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(s.hwnd, Some(&mut pid)) };
            pid == fg.pid
        })
        .and_then(|s| read::msaa_read(&s));
    let msaa_ms = msaa_started.elapsed().as_millis();

    // Both password answers first: each one gates the other's value.
    let uia_password = uia_reading.as_ref().and_then(|u| u.password);
    let msaa_protected = msaa_reading.as_ref().and_then(|m| m.protected);

    let uia_control = uia_reading.as_ref().map(|u| {
        let mut control = u.control.clone();
        // A value is read for speech only; following focus needs the rectangle.
        control.value = if !speech {
            Value::None
        } else if value_allowed(uia_password, msaa_protected) {
            match uia.map(|(_, requests)| read::uia_value(u, requests)) {
                Some(Ok(text)) => read::value_of(text),
                Some(Err(e)) => {
                    if map::is_hung(e.code().0, 0, UIA_TIMEOUT_MS) {
                        *hung = Some(fg.hwnd.0 as isize);
                    }
                    Value::None
                }
                None => Value::None,
            }
        } else {
            Value::Withheld
        };
        control
    });
    let msaa_control = msaa_reading.as_ref().map(|m| {
        let mut control = m.control.clone();
        control.value = if !speech {
            Value::None
        } else if value_allowed(msaa_protected, uia_password) {
            read::value_of(read::msaa_value(m))
        } else {
            Value::Withheld
        };
        control
    });

    let merged = merge(uia_control, msaa_control);
    if log_names() {
        let source = merged.as_ref().map_or("none", |c| c.source.name());
        let framework = uia_reading.as_ref().map_or("?", |u| u.framework.as_str());
        let error = uia_error.map_or(String::new(), |e| format!(" (uia error {:#010x})", e.code().0));
        eprintln!(
            "[focus] read: uia {uia_ms} ms{error}, msaa {msaa_ms} ms ({}), uia framework {framework:?}, merged {source}",
            if msaa_reading.is_some() { "answered" } else { "none" },
        );
    }
    (merged, uia_reading)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_core::StrokeKey;

    fn stroke(time_ms: u32) -> KeyStroke {
        KeyStroke { at: Instant::now(), time_ms, key: StrokeKey::Char("a".into()) }
    }

    #[test]
    fn the_stroke_queue_keeps_the_newest_64_and_empties_when_taken() {
        for t in 0..(STROKES_MAX as u32 + 10) {
            put_stroke(stroke(t));
        }
        let taken = take_strokes();
        assert_eq!(taken.len(), STROKES_MAX);
        assert_eq!(taken.front().map(|s| s.time_ms), Some(10), "the oldest went first");
        assert_eq!(taken.back().map(|s| s.time_ms), Some(STROKES_MAX as u32 + 9));
        assert!(take_strokes().is_empty());
    }

    fn gate_reading(exe: Option<&str>, class: &str, password: Option<Password>) -> GateReading {
        GateReading {
            app: exe.map(|exe| AppId { pid: 1, exe: exe.into() }),
            class: class.into(),
            password,
        }
    }

    #[test]
    fn the_logged_verdict_names_why_keys_are_dropped() {
        assert_eq!(verdict(&gate_reading(Some("notepad.exe"), "Notepad", Some(Password::No))), "echo");
        assert_eq!(verdict(&gate_reading(Some("brave.exe"), "Chrome_WidgetWin_1", Some(Password::Yes))), "no echo: password");
        assert_eq!(verdict(&gate_reading(Some("x.exe"), "", Some(Password::CantTell))), "no echo: can't tell");
        assert_eq!(verdict(&gate_reading(Some("Taskmgr.exe"), "TaskManagerWindow", None)), "no echo: no control");
        assert_eq!(verdict(&gate_reading(None, "", Some(Password::No))), "no echo: no program, or our own window");
        assert_eq!(
            verdict(&gate_reading(Some("WindowsTerminal.exe"), "CASCADIA_HOSTING_WINDOW_CLASS", Some(Password::No))),
            "no echo: on the no-echo list"
        );
    }

    #[test]
    fn the_typing_lines_count_per_window() {
        let mut log = TypingLog::default();
        log.window(1, "notepad.exe");
        log.passed = 3;
        log.window(1, "notepad.exe");
        assert_eq!(log.passed, 3, "the same window keeps its count");
        log.window(2, "brave.exe");
        assert_eq!(log.passed, 0, "a new window starts again");
        assert_eq!(log.window.as_ref().map(|(k, _)| *k), Some(2));
    }
}
