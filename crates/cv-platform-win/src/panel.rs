//! Bringing the panel window back to the front (roadmap 15.5, ADR 0074): the answer to
//! `Action::ShowToolbar`. The main thread owns the window; the hotkey thread makes the call.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
};

/// The app's own window, as a value any thread can keep. It does not keep the window alive, and
/// [`bring_to_front`] checks that it is still there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelWindow(isize);

impl PanelWindow {
    /// The window behind `window`, or `None` when it has no Win32 handle.
    pub fn of(window: &impl HasWindowHandle) -> Option<Self> {
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(Self(handle.hwnd.get())),
            _ => None,
        }
    }

    fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }
}

/// What a press of the return hotkey does to the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Nothing,
    Front,
    RestoreAndFront,
}

/// `ours`: the handle is still a window of this process. A window that is not visible has not been
/// shown yet, or is closing; a minimised one still counts as visible.
fn step(ours: bool, visible: bool, minimised: bool) -> Step {
    match (ours && visible, minimised) {
        (false, _) => Step::Nothing,
        (true, false) => Step::Front,
        (true, true) => Step::RestoreAndFront,
    }
}

/// Restores the window if it is minimised, and brings it to the front with the keyboard focus.
/// Does nothing when it no longer exists or was never shown.
///
/// Call it from the hotkey thread, while it handles the key press: that press is what gives this
/// process the right to set the foreground window. Hold no lock during the call: the thread that
/// owns the window may be busy closing. The restore is posted, so it does not wait for that thread.
/// When Windows refuses, one line is logged and Windows flashes the taskbar button. Nothing is
/// forced: no faked input, no attached thread input.
pub fn bring_to_front(window: PanelWindow) {
    let hwnd = window.hwnd();
    unsafe {
        let mut pid = 0;
        let ours = GetWindowThreadProcessId(hwnd, Some(&mut pid)) != 0 && pid == GetCurrentProcessId();
        let step = step(ours, IsWindowVisible(hwnd).as_bool(), IsIconic(hwnd).as_bool());
        if step == Step::Nothing {
            return;
        }
        // Not `ShowWindow`, which would wait for the window's thread.
        if step == Step::RestoreAndFront && !ShowWindowAsync(hwnd, SW_RESTORE).as_bool() {
            eprintln!("[panel] the window could not be restored");
        }
        if !SetForegroundWindow(hwnd).as_bool() {
            eprintln!("[panel] Windows did not let the window come to the front");
        }
    }
}

/// Whether the window has not answered Windows for some seconds.
pub fn is_hung(window: PanelWindow) -> bool {
    unsafe { IsHungAppWindow(window.hwnd()) }.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::{Duration, Instant};

    use raw_window_handle::{HandleError, WebWindowHandle, Win32WindowHandle, WindowHandle};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWMINNOACTIVE, ShowWindow,
        WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use windows::core::{PCWSTR, w};

    struct Fake(Result<RawWindowHandle, HandleError>);

    impl HasWindowHandle for Fake {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            self.0.clone().map(|raw| unsafe { WindowHandle::borrow_raw(raw) })
        }
    }

    #[test]
    fn only_a_win32_handle_is_kept() {
        let win32 = RawWindowHandle::Win32(Win32WindowHandle::new(0x1234.try_into().unwrap()));
        assert_eq!(PanelWindow::of(&Fake(Ok(win32))), Some(PanelWindow(0x1234)));
        assert_eq!(PanelWindow::of(&Fake(Err(HandleError::Unavailable))), None);
        assert_eq!(PanelWindow::of(&Fake(Ok(RawWindowHandle::Web(WebWindowHandle::new(1))))), None);
    }

    #[test]
    fn a_minimised_window_is_restored_and_any_other_only_fronted() {
        assert_eq!(step(true, true, true), Step::RestoreAndFront);
        assert_eq!(step(true, true, false), Step::Front);
    }

    #[test]
    fn a_window_that_is_gone_or_not_shown_yet_is_left_alone() {
        for minimised in [false, true] {
            assert_eq!(step(false, true, minimised), Step::Nothing);
            assert_eq!(step(false, false, minimised), Step::Nothing);
            assert_eq!(step(true, false, minimised), Step::Nothing);
        }
    }

    // The tests below use a desktop of their own, never the one on the screen, so they cannot take
    // the focus from anybody. They say nothing about what Windows allows on the real desktop.

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, sa: *const u8) -> isize;
        fn SetThreadDesktop(desktop: isize) -> i32;
        fn CloseDesktop(desktop: isize) -> i32;
    }
    const GENERIC_ALL: u32 = 0x1000_0000;

    /// Runs `test` on a new thread, on a desktop of its own, with a minimised window that another
    /// thread owns. That thread handles messages only while `pump` is true, and destroys the window
    /// when `test` sends to it or returns.
    fn with_minimised_window(name: PCWSTR, pump: bool, test: impl FnOnce(HWND, Sender<()>) + Send) {
        let desktop = unsafe { CreateDesktopW(name, PCWSTR::null(), std::ptr::null(), 0, GENERIC_ALL, std::ptr::null()) };
        assert_ne!(desktop, 0, "CreateDesktopW");
        let (made, window) = channel::<isize>();
        let (end, ended): (Sender<()>, Receiver<()>) = channel();
        std::thread::scope(|threads| {
            threads.spawn(move || unsafe {
                assert_ne!(SetThreadDesktop(desktop), 0, "SetThreadDesktop");
                let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
                let hwnd =
                    CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("panel test"), style, 0, 0, 200, 200, None, None, None, None)
                        .expect("window");
                let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
                made.send(hwnd.0 as isize).unwrap();
                while ended.recv_timeout(Duration::from_millis(5)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    let mut msg = MSG::default();
                    while pump && PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                }
                let _ = DestroyWindow(hwnd);
            });
            threads.spawn(move || {
                assert_ne!(unsafe { SetThreadDesktop(desktop) }, 0, "SetThreadDesktop");
                let hwnd = HWND(window.recv_timeout(Duration::from_secs(5)).expect("window made") as *mut _);
                test(hwnd, end);
            });
        });
        unsafe { CloseDesktop(desktop) };
    }

    fn becomes(what: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn a_minimised_window_of_another_thread_is_restored() {
        with_minimised_window(w!("cv-panel-restore"), true, |hwnd, _end| unsafe {
            assert!(IsIconic(hwnd).as_bool(), "minimised at the start");
            bring_to_front(PanelWindow(hwnd.0 as isize));
            assert!(becomes(|| !IsIconic(hwnd).as_bool()), "still minimised");
        });
    }

    /// The main thread at exit: the window is still there, but nobody handles its messages.
    #[test]
    fn a_window_whose_thread_is_stuck_is_not_waited_for() {
        with_minimised_window(w!("cv-panel-stuck"), false, |hwnd, _end| {
            let start = Instant::now();
            bring_to_front(PanelWindow(hwnd.0 as isize));
            assert!(start.elapsed() < Duration::from_secs(1), "took {:?}", start.elapsed());
        });
    }

    #[test]
    fn a_destroyed_window_is_left_alone() {
        with_minimised_window(w!("cv-panel-gone"), true, |hwnd, end| unsafe {
            end.send(()).unwrap();
            assert!(becomes(|| GetWindowThreadProcessId(hwnd, None) == 0), "window still there");
            bring_to_front(PanelWindow(hwnd.0 as isize));
        });
    }
}
