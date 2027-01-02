//! Whether the user can see our desktop (ADR 0080): not while the lock screen or an admin prompt is
//! up, and not while the display is off. Without it a locked machine would say that there is no
//! picture of the screen.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::{
    Foundation::{HANDLE, HWND, LPARAM, WPARAM},
    System::{
        Power::{HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification, UnregisterPowerSettingNotification},
        StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_IO},
        SystemServices::GUID_SESSION_DISPLAY_STATUS,
        Threading::GetCurrentThreadId,
    },
    UI::WindowsAndMessaging::{DEVICE_NOTIFY_WINDOW_HANDLE, PBT_POWERSETTINGCHANGE},
};
use windows::core::BOOL;

/// Set from `wnd_proc`. Until Windows says so the display counts as on.
static DISPLAY_OFF: AtomicBool = AtomicBool::new(false);

/// The display's data value for off (`MONITOR_DISPLAY_STATE`).
const OFF: u32 = 0;

/// Asks Windows to tell the window of `hwnd` when the display goes off or on. Ends when dropped.
pub(crate) struct DisplayNotice(HPOWERNOTIFY);

impl DisplayNotice {
    /// `None` when Windows refuses: then the display counts as on.
    pub(crate) fn of(hwnd: HWND) -> Option<Self> {
        let made = unsafe {
            RegisterPowerSettingNotification(
                HANDLE(hwnd.0),
                &GUID_SESSION_DISPLAY_STATUS,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        };
        made.inspect_err(|e| eprintln!("[display] no notice of the display going off: {e}")).ok().map(Self)
    }
}

impl Drop for DisplayNotice {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterPowerSettingNotification(self.0) };
    }
}

/// Takes a `WM_POWERBROADCAST` message.
///
/// # Safety
/// `wparam` and `lparam` must be those of the message, while it is handled.
pub(crate) unsafe fn on_power_message(wparam: WPARAM, lparam: LPARAM) {
    if wparam.0 as u32 != PBT_POWERSETTINGCHANGE || lparam.0 == 0 {
        return;
    }
    // SAFETY: for this message `lparam` points to a setting with `DataLength` bytes of data.
    unsafe {
        let setting = lparam.0 as *const POWERBROADCAST_SETTING;
        if (*setting).PowerSetting == GUID_SESSION_DISPLAY_STATUS && (*setting).DataLength as usize >= size_of::<u32>() {
            let state = (&raw const (*setting).Data).cast::<u32>().read_unaligned();
            if DISPLAY_OFF.swap(state == OFF, Ordering::Relaxed) != (state == OFF) {
                eprintln!("[display] display {}", if state == OFF { "off" } else { "on" });
            }
        }
    }
}

pub(crate) fn watched() -> bool {
    !DISPLAY_OFF.load(Ordering::Relaxed) && has_input()
}

/// Whether the desktop of this thread is the one that gets the user's input. True when Windows does
/// not say: better a line too many than a stuck screen.
fn has_input() -> bool {
    let mut io = BOOL(1);
    let asked = unsafe {
        GetThreadDesktop(GetCurrentThreadId()).and_then(|desktop| {
            GetUserObjectInformationW(
                HANDLE(desktop.0),
                UOI_IO,
                Some((&raw mut io).cast()),
                size_of::<BOOL>() as u32,
                None,
            )
        })
    };
    asked.is_err() || io.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::StationsAndDesktops::{
        CloseDesktop, CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop,
    };
    use windows::core::w;

    /// A desktop nobody looks at is what ours is while the lock screen is up.
    #[test]
    fn a_hidden_desktop_has_no_input() {
        let io = std::thread::spawn(|| unsafe {
            const GENERIC_ALL: u32 = 0x1000_0000;
            let desktop =
                CreateDesktopW(w!("cv-test-watched"), None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL, None)
                    .expect("a desktop of our own");
            SetThreadDesktop(desktop).expect("this thread has no windows");
            let io = has_input();
            let _ = CloseDesktop(desktop);
            io
        });
        assert!(!io.join().unwrap());
    }

    #[test]
    fn the_display_message_is_read() {
        let send = |state: u32| {
            #[repr(C)]
            struct Setting {
                head: POWERBROADCAST_SETTING,
                room: [u8; 8],
            }
            let mut setting = Setting { head: POWERBROADCAST_SETTING::default(), room: [0; 8] };
            setting.head.PowerSetting = GUID_SESSION_DISPLAY_STATUS;
            setting.head.DataLength = 4;
            unsafe {
                let at = (&raw mut setting).cast::<u8>().add(std::mem::offset_of!(POWERBROADCAST_SETTING, Data));
                at.cast::<u32>().write_unaligned(state);
                on_power_message(WPARAM(PBT_POWERSETTINGCHANGE as usize), LPARAM(&raw const setting as isize));
            }
            DISPLAY_OFF.load(Ordering::Relaxed)
        };
        assert!(send(0));
        assert!(!watched());
        assert!(!send(2), "dimmed is on");
        assert!(send(0));
        assert!(!send(1));
    }
}
