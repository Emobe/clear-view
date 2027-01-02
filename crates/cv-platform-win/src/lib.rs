//! Windows backend (ADR 0004): DXGI capture, the pointer, DPI awareness, global hotkeys, the
//! startup system log, the overlay window (its thread and loop, fullscreen and docked
//! placement, cursor hiding, clean exit), the caret thread (ADR 0008), the focus thread
//! (ADR 0015), the hover thread (mouse echo, ADR 0022), the reader thread (reading a document,
//! ADR 0028), the text thread (redrawn text, ADR 0061 to 0069) and bringing the panel window to the
//! front (ADR 0074).
//! Empty on other targets, so a `--workspace` build elsewhere still resolves.
#![cfg(windows)]

mod appearance;
mod capture;
mod caret;
mod display;
mod dpi;
mod focus;
mod hotkey;
mod hover;
mod keys;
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
pub use capture::{Capturer, enumerate_outputs};
pub use caret::{CaretHandle, spawn_caret_source};
pub use dpi::set_dpi_awareness;
pub use focus::{FocusHandle, FocusWaker, spawn_focus_source};
pub use hotkey::{TOGGLE_LABEL, spawn_hotkey_thread};
pub use hover::{HoverHandle, HoverWaker, spawn_hover_source};
pub use keys::WantedKeys;
pub use overlay::{OverlayHandle, spawn_overlay};
pub use panel::{PanelWindow, bring_to_front};
pub use reading::{ReaderCommand, ReaderHandle, ReaderWaker, spawn_reader};
pub use sysinfo::log_system_info;
pub use text::{TextHandle, spawn_text_source};
