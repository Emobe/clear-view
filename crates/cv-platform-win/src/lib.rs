//! Windows backend (ADR 0004): DXGI capture, the pointer, DPI awareness, global hotkeys, the
//! startup system log, the overlay window (its thread and loop, fullscreen and docked
//! placement, cursor hiding, clean exit), the caret thread (ADR 0008) and the focus thread
//! (ADR 0015).
//! Empty on other targets, so a `--workspace` build elsewhere still resolves.
#![cfg(windows)]

mod capture;
mod caret;
mod display;
mod dpi;
mod focus;
mod hotkey;
mod keys;
mod overlay;
mod perf;
mod pointer;
mod pointer_shape;
mod sysinfo;

pub use capture::{Capturer, enumerate_outputs};
pub use caret::{CaretHandle, spawn_caret_source};
pub use dpi::set_dpi_awareness;
pub use focus::{FocusHandle, FocusWaker, spawn_focus_source};
pub use hotkey::{TOGGLE_LABEL, spawn_hotkey_thread};
pub use keys::WantedKeys;
pub use overlay::{OverlayHandle, spawn_overlay};
pub use sysinfo::log_system_info;
