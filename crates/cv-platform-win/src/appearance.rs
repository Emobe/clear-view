//! What the toolbar takes from Windows for its look and its place on the screen (ADR 0074, 0075).

use std::path::PathBuf;

use cv_core::ScreenRect;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};

/// Segoe UI Semibold, whose letters are thicker than those of egui's own fonts. Read from this PC,
/// not shipped with the program. `None` when it is not there.
pub fn ui_font() -> Option<Vec<u8>> {
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let path = windows.join("Fonts").join("seguisb.ttf");
    std::fs::read(&path)
        .map_err(|e| eprintln!("[toolbar] cannot read {}: {e}; using egui's font", path.display()))
        .ok()
}

/// The part of the monitor nearest to `x`, `y` that the taskbar leaves free, in physical pixels. Only
/// read: Clearview never changes it (ADR 0007).
pub fn free_area_at(x: i32, y: i32) -> Option<ScreenRect> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let read = unsafe { GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut info) };
    let r = info.rcWork;
    read.as_bool().then(|| ScreenRect {
        left: r.left,
        top: r.top,
        width: (r.right - r.left).max(0) as u32,
        height: (r.bottom - r.top).max(0) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::free_area_at;

    #[test]
    fn a_point_on_no_monitor_gives_the_nearest_one() {
        let here = free_area_at(0, 0).expect("a monitor");
        assert!(here.width > 0 && here.height > 0, "{here:?}");
        assert!(free_area_at(-1_000_000, 0).is_some());
    }
}
