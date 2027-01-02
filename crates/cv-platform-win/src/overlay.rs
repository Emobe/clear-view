use std::{
    ffi::c_void,
    mem::size_of,
    num::NonZeroIsize,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc::Receiver,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::{Console::SetConsoleCtrlHandler, LibraryLoader::GetModuleHandleW},
        UI::{
            Magnification::{MagInitialize, MagShowSystemCursor, MagUninitialize},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
                HTTRANSPARENT, IDC_ARROW, KillTimer, LWA_ALPHA, LoadCursorW, MSG, PostMessageW,
                PostQuitMessage, RegisterClassExW, SW_HIDE, SW_SHOW, SW_SHOWNA, SWP_NOACTIVATE,
                SWP_NOZORDER, SetLayeredWindowAttributes, SetTimer, SetWindowDisplayAffinity,
                SetWindowPos, ShowWindow, TranslateMessage, UnregisterClassW,
                WDA_EXCLUDEFROMCAPTURE, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION,
                WM_NCHITTEST, WM_POWERBROADCAST, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST,
                WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{BOOL, PCWSTR, w},
};

use cv_core::{
    CoreEvent, OutputInfo, PointerLook, PointerSource, ScreenPoint, ScreenRect, SharedState,
    geometry,
    picture::{News, Trouble},
    screen_text::TextShare,
};
use cv_magnifier::{CaptureLink, Layout, Magnifier, OverlayHost, Tell};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};

use crate::{
    capture::try_enumerate_outputs,
    display::DisplayWatch,
    perf::PerfReporter,
    pointer::CursorPointer,
    sysinfo::log_outputs,
    watched,
};

const CLASS_NAME: PCWSTR = w!("clear_view_overlay");

/// The tick timer on the overlay window.
const TIMER_ID: usize = 1;
const TICK_MS: u32 = 16;

/// The overlay window, as an integer so other threads can post `WM_CLOSE` to it. 0 = none.
/// There is one overlay per process.
static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);
/// Set by `wnd_proc` on `WM_DISPLAYCHANGE`; the loop takes it before the next tick (ADR 0009).
static DISPLAY_CHANGED: AtomicBool = AtomicBool::new(false);
/// Set when `teardown` has finished, so the console handler knows it may return.
static TEARDOWN_DONE: AtomicBool = AtomicBool::new(false);

/// How long to wait for the render thread to restore the machine before giving up.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(2);

/// Handle to the render thread started by [`spawn_overlay`].
pub struct OverlayHandle {
    thread: JoinHandle<()>,
}

impl OverlayHandle {
    /// Asks the render thread to restore the machine and exit, then waits for it.
    /// If the thread does not finish in time, shows the system cursor from the calling thread
    /// (it is system-wide).
    pub fn shutdown(self) {
        request_close();
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        while !self.thread.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.thread.is_finished() {
            let _ = self.thread.join();
        } else {
            eprintln!("[render] thread did not stop in time; restoring cursor only");
            let _ = unsafe { MagShowSystemCursor(true) };
        }
    }
}

/// Starts the render thread: it creates the overlay window and runs its message loop.
/// It also installs a console handler so Ctrl+C and closing the console window restore the
/// machine before the process ends.
///
/// `events` is the render thread's core event subscription; each tick drains it (ADR 0008).
/// `text` is what it shares with the text thread (ADR 0067). `tell` hears on the render thread when
/// the magnifier has no picture to show, and when it is back (ADR 0080).
pub fn spawn_overlay(
    link: CaptureLink,
    app_state: SharedState,
    outputs: Vec<OutputInfo>,
    events: Receiver<CoreEvent>,
    text: Arc<TextShare>,
    tell: Tell,
) -> OverlayHandle {
    // Best-effort: with no console attached there is nothing to hook.
    let _ = unsafe { SetConsoleCtrlHandler(Some(console_ctrl_handler), true) };
    let thread = std::thread::spawn(move || {
        let told = tell.clone();
        // A panic has already shown the system cursor and removed the windows when it arrives here
        // (`WinHost`'s `Drop`), and was printed.
        let run = AssertUnwindSafe(|| run_overlay(link, app_state, outputs, events, text, tell));
        if catch_unwind(run).unwrap_or(false) {
            return;
        }
        eprintln!("[render] the render thread has ended");
        told(News::Gone(Trouble::Stopped));
    });
    OverlayHandle { thread }
}

/// Posts `WM_CLOSE` to the overlay window. Returns false if there is no window (yet, or any more).
fn request_close() -> bool {
    let raw = OVERLAY_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return false;
    }
    let hwnd = HWND(raw as *mut c_void);
    unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Runs on a thread the system creates for the event. Waits for the render thread to restore
/// the machine, then returns FALSE so the default handler ends the process.
unsafe extern "system" fn console_ctrl_handler(_event: u32) -> BOOL {
    if request_close() {
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        while !TEARDOWN_DONE.load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    BOOL(0)
}

/// Restores what the overlay changed, the system cursor, then destroys the windows. Runs from
/// `WinHost`'s `Drop`, so it also runs when the render thread panics. The work area and the
/// cursor clip are never changed (ADR 0007), so there is nothing to restore for them; releasing
/// the clip here would free one another app set.
fn teardown(hwnd: HWND, pan_hwnd: HWND) {
    OVERLAY_HWND.store(0, Ordering::SeqCst);
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_ID);
    }
    // Cursor hiding is best-effort: a failed call leaves nothing more to do.
    let _ = unsafe { MagShowSystemCursor(true) };
    let _ = unsafe { MagUninitialize() };
    unsafe {
        // Both windows go before the class: `UnregisterClassW` fails while one still exists.
        let _ = DestroyWindow(pan_hwnd);
        let _ = DestroyWindow(hwnd);
        if let Ok(hinstance) = GetModuleHandleW(None) {
            let _ = UnregisterClassW(CLASS_NAME, Some(hinstance.into()));
        }
    }
    TEARDOWN_DONE.store(true, Ordering::SeqCst);
}

/// The overlay window as the magnifier sees it (ADR 0004). Owns window placement and system
/// cursor hiding. Dropping it restores the machine and destroys the window.
struct WinHost {
    hwnd: HWND,
    /// The pan window (ADR 0011): over the part of the monitor the docked panel does not cover.
    /// Hidden after every `apply_layout`; `set_pan_visible` shows it.
    pan_hwnd: HWND,
    /// Whether the pan window is shown.
    pan_shown: bool,
    /// What `apply_layout` last made the window.
    applied: Layout,
    /// Reads the pointer's position and shape; keeps the last shape between ticks.
    pointer: CursorPointer,
}

impl PointerSource for WinHost {
    fn position(&self) -> Option<ScreenPoint> {
        self.pointer.position()
    }

    fn look(&mut self) -> PointerLook {
        self.pointer.look()
    }
}

impl OverlayHost for WinHost {
    fn apply_layout(&mut self, layout: &Layout) -> (u32, u32) {
        let was_hidden = self.applied == Layout::Hidden;
        // The pan window is hidden by every layout change; the magnifier shows it again.
        if self.pan_shown {
            unsafe {
                let _ = ShowWindow(self.pan_hwnd, SW_HIDE);
            }
            self.pan_shown = false;
        }
        if let Some(rect) = pan_placement(layout) {
            move_window(self.pan_hwnd, to_rect(rect));
        }
        let size = match layout {
            Layout::Hidden => {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                (0, 0)
            }
            Layout::Fullscreen { monitor } => {
                let rect = RECT {
                    left: monitor.left,
                    top: monitor.top,
                    right: monitor.left + monitor.width as i32,
                    bottom: monitor.top + monitor.height as i32,
                };
                move_window(self.hwnd, rect);
                rect_dims(rect)
            }
            // Overlay docking (ADR 0007): the panel sits on top of the desktop at the monitor
            // edge. The work area is not changed and the cursor is not clipped.
            Layout::Docked { monitor, edge, thickness } => {
                let rect = to_rect(geometry::docked_rect(monitor, *edge, *thickness));
                move_window(self.hwnd, rect);
                rect_dims(rect)
            }
        };

        if was_hidden && *layout != Layout::Hidden {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
        }
        // Hidden in fullscreen, shown otherwise; while docked the magnifier then hides it inside
        // the panel through `set_system_cursor`. No reference count, so a repeated call is
        // harmless.
        let show_cursor = !matches!(layout, Layout::Fullscreen { .. });
        let _ = unsafe { MagShowSystemCursor(show_cursor) };

        self.applied = layout.clone();
        size
    }

    fn set_system_cursor(&mut self, visible: bool) {
        // Best-effort, like every other `MagShowSystemCursor` call: teardown shows it again.
        let _ = unsafe { MagShowSystemCursor(visible) };
    }

    fn set_pan_visible(&mut self, visible: bool) {
        // Only a docked panel with an uncovered area has anything to pan (ADR 0011).
        let show = visible && pan_placement(&self.applied).is_some();
        if show != self.pan_shown {
            unsafe {
                let _ = ShowWindow(self.pan_hwnd, if show { SW_SHOWNA } else { SW_HIDE });
            }
            self.pan_shown = show;
        }
    }

    fn watched(&self) -> bool {
        watched::watched()
    }

    fn raw_handles(&self) -> (RawDisplayHandle, RawWindowHandle) {
        window_handles(self.hwnd)
    }

    fn pan_handles(&self) -> (RawDisplayHandle, RawWindowHandle) {
        window_handles(self.pan_hwnd)
    }
}

impl Drop for WinHost {
    fn drop(&mut self) {
        teardown(self.hwnd, self.pan_hwnd);
    }
}

fn window_handles(hwnd: HWND) -> (RawDisplayHandle, RawWindowHandle) {
    let display = RawDisplayHandle::Windows(WindowsDisplayHandle::new());
    let window = RawWindowHandle::Win32(Win32WindowHandle::new(
        NonZeroIsize::new(hwnd.0 as isize).expect("overlay window handle is non-null"),
    ));
    (display, window)
}

/// Where the pan window goes for `layout`: the part of the monitor the docked panel does not
/// cover (ADR 0011). `None` when there is no docked panel or it covers the whole monitor.
fn pan_placement(layout: &Layout) -> Option<ScreenRect> {
    match layout {
        Layout::Docked { monitor, edge, thickness } => {
            let rect = geometry::uncovered_rect(monitor, *edge, *thickness);
            (rect.width > 0 && rect.height > 0).then_some(rect)
        }
        Layout::Hidden | Layout::Fullscreen { .. } => None,
    }
}

/// Creates the overlay window and blocks on its message loop. False when it ended although nobody
/// asked for it.
fn run_overlay(
    link: CaptureLink,
    app_state: SharedState,
    outputs: Vec<OutputInfo>,
    events: Receiver<CoreEvent>,
    text: Arc<TextShare>,
    tell: Tell,
) -> bool {
    // Use primary monitor (first in list) as the starting monitor.
    let primary = outputs.first().cloned().unwrap_or(OutputInfo {
        idx: 0,
        left: 0,
        top: 0,
        width: 1920,
        height: 1080,
    });

    let (hwnd, pan_hwnd) = unsafe {
        let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: CLASS_NAME,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        // The pan window (ADR 0011) is made like the panel and also starts hidden; if it cannot
        // be made nothing system-wide has changed yet, so the process just ends.
        let hwnd = create_overlay_window(hinstance, &primary);
        let pan_hwnd = create_overlay_window(hinstance, &primary);
        (hwnd, pan_hwnd)
    };
    OVERLAY_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    // From here on, any exit from this function (including a panic) restores the machine when
    // `host` is dropped.
    let mut host = WinHost {
        hwnd,
        pan_hwnd,
        pan_shown: false,
        applied: Layout::Hidden,
        pointer: CursorPointer::new(),
    };
    // After `host`, so it ends before the window does.
    let _display = watched::DisplayNotice::of(hwnd);

    // wgpu init (blocking): the window starts primary-monitor-sized.
    // SAFETY: `magnifier` is declared after `host`, so it (and its wgpu surface) is dropped
    // first; the window is destroyed in `host`'s `Drop`.
    let mut magnifier = unsafe {
        Magnifier::new(
            &host,
            primary,
            outputs.clone(),
            app_state,
            link,
            events,
            text,
            tell,
        )
    };
    // The list the magnifier has, to tell whether a re-read differs (ADR 0009).
    let mut known = outputs;
    let mut watch = DisplayWatch::default();

    // Cursor hiding is best-effort: a failed Mag* call leaves nothing to act on.
    let _ = unsafe { MagInitialize() };

    unsafe { SetTimer(Some(hwnd), TIMER_ID, TICK_MS, None) };

    // The `[perf]` line, only with CV_PERF=1 (roadmap 5.5a).
    let mut perf_line = PerfReporter::new(Instant::now());

    // The loop runs the tick itself rather than dispatching WM_TIMER to `wnd_proc`, so the host
    // and magnifier are plain locals and `wnd_proc` never touches them.
    let mut msg = MSG::default();
    loop {
        let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if ret.0 == 0 {
            return true; // WM_QUIT
        }
        if ret.0 == -1 {
            eprintln!("[render] GetMessageW failed: {}", windows::core::Error::from_thread());
            return false;
        }
        if msg.message == WM_TIMER && msg.hwnd == hwnd && msg.wParam.0 == TIMER_ID {
            let now = Instant::now();
            if DISPLAY_CHANGED.swap(false, Ordering::SeqCst) {
                eprintln!("[display] WM_DISPLAYCHANGE received");
                watch.on_message(now);
            }
            if watch.poll(now) {
                refresh_outputs(&mut magnifier, &mut known, &mut watch, now);
            }
            magnifier.tick(&mut host, now);
            if let Some(line) = &mut perf_line {
                line.poll(now);
            }
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    // On every return `magnifier` drops, then `host`, which runs `teardown`.
}

/// Creates one hidden overlay window on `monitor`: click-through, never activated, topmost,
/// excluded from capture. The panel and the pan window are both made with it.
///
/// # Safety
/// The window class must be registered, and `hinstance` must be this module's.
unsafe fn create_overlay_window(hinstance: HINSTANCE, monitor: &OutputInfo) -> HWND {
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT,
            CLASS_NAME,
            w!("clear-view"),
            WS_POPUP, // starts hidden
            monitor.left,
            monitor.top,
            monitor.width as i32,
            monitor.height as i32,
            None,
            None,
            Some(hinstance),
            None,
        )
        .expect("CreateWindowExW failed");

        SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).ok();
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA).ok();
        hwnd
    }
}

/// Re-reads the monitor list and, if it differs from `known`, logs it and tells the magnifier
/// (ADR 0009). Called from the loop between ticks, never from inside `apply_layout`.
fn refresh_outputs(
    magnifier: &mut Magnifier,
    known: &mut Vec<OutputInfo>,
    watch: &mut DisplayWatch,
    now: Instant,
) {
    match try_enumerate_outputs() {
        Some(list) if list != *known => {
            eprintln!("[display] outputs changed: {} -> {}", known.len(), list.len());
            log_outputs();
            magnifier.outputs_changed(list.clone());
            *known = list;
        }
        Some(_) => {}
        None => {
            eprintln!("[display] could not read the outputs; trying again shortly");
            watch.retry(now);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        // Close is a request from another thread. The window is destroyed in `teardown`,
        // after the message loop ends, so nothing is torn down while a tick is running.
        WM_CLOSE => unsafe {
            PostQuitMessage(0);
            LRESULT(0)
        },
        WM_DESTROY => unsafe {
            PostQuitMessage(0);
            LRESULT(0)
        },
        // The user signs out or Windows shuts down, and may end the process as soon as this returns
        // (ADR 0082). The console handler is not told. The cursor first, then out of the loop.
        WM_ENDSESSION => unsafe {
            if wparam.0 != 0 {
                let _ = MagShowSystemCursor(true);
                PostQuitMessage(0);
            }
            LRESULT(0)
        },
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // Sent when the window lands on a monitor with other scaling (fullscreen, or a docked
        // panel that follows the target, roadmap 5.2). The suggested rect in lParam is the old
        // size scaled for the new DPI; the magnifier places the window in physical pixels and
        // already gave it the right rect, so the suggestion is ignored. The window is resized
        // only if this handler calls `SetWindowPos` with it (Microsoft docs, WM_DPICHANGED), so
        // `WM_GETDPISCALEDSIZE`, which only changes that suggestion, needs no handler (5.3).
        WM_DPICHANGED => LRESULT(0),
        // The topology changed (plug, unplug, resolution, primary). Only a flag: the loop
        // re-reads the monitors between ticks (ADR 0009).
        WM_DISPLAYCHANGE => {
            DISPLAY_CHANGED.store(true, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_POWERBROADCAST => unsafe {
            // SAFETY: the parameters of this message, which is being handled.
            watched::on_power_message(wparam, lparam);
            LRESULT(1)
        },
        // The message loop runs the tick; nothing to do if a timer message is dispatched.
        WM_TIMER => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn to_rect(r: ScreenRect) -> RECT {
    RECT {
        left: r.left,
        top: r.top,
        right: r.left + r.width as i32,
        bottom: r.top + r.height as i32,
    }
}

fn rect_dims(r: RECT) -> (u32, u32) {
    (
        (r.right - r.left).max(16) as u32,
        (r.bottom - r.top).max(16) as u32,
    )
}

fn move_window(hwnd: HWND, r: RECT) {
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .ok();
    }
}

#[cfg(test)]
mod tests {
    use cv_core::Edge;

    use super::*;

    fn monitor() -> OutputInfo {
        OutputInfo { idx: 0, left: 0, top: 0, width: 1920, height: 1080 }
    }

    fn docked(edge: Edge, thickness: u32) -> Layout {
        Layout::Docked { monitor: monitor(), edge, thickness }
    }

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    /// Places real windows, but leaves the system cursor alone: `WinHost` would hide the user's.
    struct HiddenHost {
        hwnd: HWND,
        pan_hwnd: HWND,
        shown: Vec<bool>,
    }

    impl PointerSource for HiddenHost {
        fn position(&self) -> Option<ScreenPoint> {
            Some(ScreenPoint { x: 100, y: 100 })
        }

        fn look(&mut self) -> PointerLook {
            PointerLook::Unknown
        }
    }

    impl OverlayHost for HiddenHost {
        fn apply_layout(&mut self, layout: &Layout) -> (u32, u32) {
            let show = *layout != Layout::Hidden;
            self.shown.push(show);
            let _ = unsafe { ShowWindow(self.hwnd, if show { SW_SHOWNA } else { SW_HIDE }) };
            if show { (monitor().width, monitor().height) } else { (0, 0) }
        }

        fn set_system_cursor(&mut self, _visible: bool) {}

        fn set_pan_visible(&mut self, _visible: bool) {}

        fn watched(&self) -> bool {
            true
        }

        fn raw_handles(&self) -> (RawDisplayHandle, RawWindowHandle) {
            window_handles(self.hwnd)
        }

        fn pan_handles(&self) -> (RawDisplayHandle, RawWindowHandle) {
            window_handles(self.pan_hwnd)
        }
    }

    /// The real drawing side loses its device twice and is made again (ADR 0080), in windows on a
    /// desktop of its own that nobody sees. Needs a DirectX 12 adapter. Run with
    /// `cargo test -p cv-platform-win a_real_device -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a graphics card"]
    fn a_real_device_is_lost_and_made_again() {
        use cv_core::Frame;
        use windows::Win32::System::StationsAndDesktops::{
            CloseDesktop, CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop,
        };
        const GENERIC_ALL: u32 = 0x1000_0000;
        // SAFETY: the only test of this crate that reads or writes the environment, run by itself.
        unsafe { std::env::set_var("CV_FAIL_GRAPHICS", "3,2") };
        let run = std::thread::spawn(|| unsafe {
            let desktop =
                CreateDesktopW(w!("cv-test-device"), None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL, None)
                    .expect("a desktop of our own");
            SetThreadDesktop(desktop).expect("this thread has no windows");
            let hinstance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance,
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            RegisterClassExW(&class);
            let hwnd = create_overlay_window(hinstance, &monitor());
            let pan_hwnd = create_overlay_window(hinstance, &monitor());
            let mut host = HiddenHost { hwnd, pan_hwnd, shown: Vec::new() };
            let link = CaptureLink::default();
            let OutputInfo { width, height, .. } = monitor();
            let data = vec![128; (width * height * 4) as usize];
            *link.frames.lock().unwrap() = Some(Arc::new(Frame { width, height, data, output: 0 }));
            let state = cv_core::new_shared();
            state.write().enabled = true;
            let (_events, events) = std::sync::mpsc::channel();
            let news = Arc::new(std::sync::Mutex::new(Vec::new()));
            let told = news.clone();
            {
                let mut magnifier = Magnifier::new(
                    &host,
                    monitor(),
                    vec![monitor()],
                    state,
                    link,
                    events,
                    Arc::default(),
                    Arc::new(move |n| told.lock().unwrap().push(n)),
                );
                let end = Instant::now() + Duration::from_secs(20);
                while Instant::now() < end && news.lock().unwrap().last() != Some(&News::Back) {
                    magnifier.tick(&mut host, Instant::now());
                    std::thread::sleep(Duration::from_millis(TICK_MS.into()));
                }
            }
            let _ = DestroyWindow(pan_hwnd);
            let _ = DestroyWindow(hwnd);
            let _ = UnregisterClassW(CLASS_NAME, Some(hinstance));
            let _ = CloseDesktop(desktop);
            let news = news.lock().unwrap().clone();
            (news, host.shown)
        });
        let (news, shown) = run.join().unwrap();
        assert_eq!(news, [News::Gone(Trouble::Graphics), News::Back]);
        assert_eq!(shown, [true, false, true], "hidden once, not once for each try");
    }

    #[test]
    fn the_pan_window_covers_what_the_panel_does_not_on_each_edge() {
        assert_eq!(pan_placement(&docked(Edge::Top, 270)), Some(rect(0, 270, 1920, 810)));
        assert_eq!(pan_placement(&docked(Edge::Bottom, 270)), Some(rect(0, 0, 1920, 810)));
        assert_eq!(pan_placement(&docked(Edge::Left, 480)), Some(rect(480, 0, 1440, 1080)));
        assert_eq!(pan_placement(&docked(Edge::Right, 480)), Some(rect(0, 0, 1440, 1080)));
    }

    #[test]
    fn the_pan_window_has_no_place_without_a_docked_panel() {
        assert_eq!(pan_placement(&Layout::Hidden), None);
        assert_eq!(pan_placement(&Layout::Fullscreen { monitor: monitor() }), None);
    }

    #[test]
    fn the_pan_window_has_no_place_when_the_panel_covers_the_monitor() {
        assert_eq!(pan_placement(&docked(Edge::Top, 1080)), None);
        assert_eq!(pan_placement(&docked(Edge::Bottom, 5000)), None);
        assert_eq!(pan_placement(&docked(Edge::Left, 1920)), None);
        assert_eq!(pan_placement(&docked(Edge::Right, 5000)), None);
    }
}
