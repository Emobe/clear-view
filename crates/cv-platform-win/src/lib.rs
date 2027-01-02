//! Windows backend (ADR 0004): DXGI capture, the pointer, DPI awareness, global hotkeys, the
//! startup system log, the overlay window (its thread and loop, fullscreen and docked
//! placement, cursor hiding, clean exit), the caret thread (ADR 0008), the focus thread
//! (ADR 0015), the hover thread (mouse echo, ADR 0022), the reader thread (reading a document,
//! ADR 0028), the text thread (redrawn text, ADR 0061 to 0069), bringing the panel window to the
//! front (ADR 0074), and the one running copy, its log file and starting with Windows (ADR 0082).
//! Empty on other targets, so a `--workspace` build elsewhere still resolves.
#![cfg(windows)]

mod appearance;
mod autostart;
mod capture;
mod caret;
mod display;
mod dpi;
mod focus;
mod hotkey;
mod hover;
mod keys;
mod log_file;
mod one_copy;
mod overlay;
mod panel;
mod perf;
mod pointer;
mod pointer_shape;
mod range_guard;
mod reading;
mod sysinfo;
pub mod text;
mod watched;

pub use appearance::{contrast_theme_on, free_area_at, ui_font};
pub use autostart::{autostart, set_autostart};
pub use capture::{Capturer, enumerate_outputs};
pub use caret::{CaretHandle, spawn_caret_source};
pub use dpi::set_dpi_awareness;
pub use focus::{FocusHandle, FocusWaker, spawn_focus_source};
pub use hotkey::{TOGGLE_LABEL, spawn_hotkey_thread};
pub use hover::{HoverHandle, HoverWaker, spawn_hover_source};
pub use keys::WantedKeys;
pub use log_file::log_to;
pub use one_copy::{FirstCopy, Start, claim, message};
pub use overlay::{OverlayHandle, spawn_overlay};
pub use panel::{PanelWindow, bring_to_front, is_hung};
pub use reading::{ReaderCommand, ReaderHandle, ReaderWaker, spawn_reader};
pub use sysinfo::log_system_info;
pub use text::{TextHandle, spawn_text_source};
