//! The magnifier (ADR 0004): the per-tick logic, the wgpu pipeline and its shaders, the capture
//! loop, and the traits the platform backend implements. Platform-neutral: the backend creates
//! the window, hands over raw handles and calls `Magnifier::tick`.

mod capture;
mod fault;
mod gfx;
mod gpu;
mod host;
mod magnifier;
pub mod perf;
mod redraw;
mod text_layer;

pub use capture::{CaptureError, CaptureLink, CaptureSource, spawn_capture};
pub use host::{Layout, OverlayHost};
pub use magnifier::{Magnifier, Tell};
