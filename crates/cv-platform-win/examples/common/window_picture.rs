//! The windows of this thread's desktop and their pictures, for `text_probe` and `text_events`.
//! Titles and pictures are for the caller's eyes: nothing here prints them.

use std::ffi::c_void;

use cv_core::ScreenRect;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
            GdiFlush, HBITMAP, HDC, SelectObject,
        },
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
        },
    },
    core::{BOOL, Result},
};

/// Draws DirectComposition content too. Not in Microsoft's page for `PrintWindow`.
const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

/// The largest window whose title holds `title` and, if given, of the process `pid`: a program may
/// have small helper windows too.
pub fn window_of(title: &str, pid: Option<u32>) -> Option<HWND> {
    let wanted = |w: &HWND| title_of(*w).contains(title) && pid.is_none_or(|pid| pid_of(*w) == pid);
    let area = |w: &HWND| rect_of(*w).map_or(0, |r| u64::from(r.width) * u64::from(r.height));
    windows().into_iter().filter(wanted).max_by_key(area)
}

/// Where a window is and its picture (blue, green, red and one unused byte for each pixel). `None`
/// when it can't be made, or comes back in one colour.
pub fn picture_of(window: HWND) -> Option<(ScreenRect, Vec<u8>)> {
    let rect = rect_of(window)?;
    let dib = Dib::new(rect.width as usize, rect.height as usize).ok()?;
    if !unsafe { PrintWindow(window, dib.dc, PW_RENDERFULLCONTENT) }.as_bool() {
        return None;
    }
    let pixels = dib.pixels();
    let first = pixels[pixels.len() / 2];
    let blank = pixels.iter().filter(|p| **p != first).count() < pixels.len() / 1000;
    (!blank).then(|| (rect, pixels.as_flattened().to_vec()))
}

pub fn place(window: HWND, after: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    if let Err(e) = unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, flags) } {
        eprintln!("[probe] could not bring the window to the front: {e}");
    }
}

/// The visible top-level windows of this thread's desktop, front to back.
pub fn windows() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        if unsafe { IsWindowVisible(window) }.as_bool() {
            // SAFETY: `list` is the vector below, which outlives the enumeration.
            unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
        }
        true.into()
    }
    let mut found: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut found as isize)) };
    found
}

pub fn title_of(window: HWND) -> String {
    let mut buffer = [0u16; 512];
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

pub fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

pub fn rect_of(window: HWND) -> Option<ScreenRect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(window, &mut r) }.ok()?;
    whole(&r)
}

/// A picture in memory, 32 bits a pixel, that GDI can draw into.
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    width: usize,
    height: usize,
}

impl Dib {
    fn new(width: usize, height: usize) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // Negative: the top row first.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => bitmap,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, bits: bits.cast(), width, height })
        }
    }

    /// Blue, green, red and one unused byte for each pixel.
    fn pixels(&self) -> &[[u8; 4]] {
        let _ = unsafe { GdiFlush() };
        // SAFETY: the section is `width * height` pixels of 4 bytes and lives as long as `self`.
        unsafe { std::slice::from_raw_parts(self.bits.cast(), self.width * self.height) }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

pub fn whole(r: &RECT) -> Option<ScreenRect> {
    (r.right > r.left && r.bottom > r.top).then(|| ScreenRect {
        left: r.left,
        top: r.top,
        width: (r.right - r.left) as u32,
        height: (r.bottom - r.top) as u32,
    })
}
