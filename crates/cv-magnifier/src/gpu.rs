//! The drawing side with its losses (ADR 0080): the graphics device can go at any time, after a driver
//! update or reset, and nothing wgpu reports may end the program. Holds the `WgpuState` while there is
//! one and makes it again when the magnifier says so.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use cv_core::screen_text::TextScene;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use crate::{
    fault::GraphicsFault,
    gfx::WgpuState,
    magnifier::{Drawn, LayerView, Renderer, Uniforms},
};

/// Says that a device can no longer be used. One per device, so that an old one can't speak for the
/// new one.
#[derive(Debug, Clone, Default)]
pub(crate) struct LostFlag(Arc<AtomicBool>);

impl LostFlag {
    fn is_set(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    fn set(&self, why: &str) {
        // Every later call fails too: one line is enough.
        if !self.0.swap(true, Ordering::AcqRel) {
            eprintln!("[render] graphics device lost: {why}");
        }
    }

    /// Hears of `device`'s loss, and of every error nobody else took. Without this wgpu panics on
    /// those.
    pub(crate) fn watch(&self, device: &wgpu::Device) {
        let flag = self.clone();
        device.set_device_lost_callback(move |why, text| flag.set(&format!("{why:?} {text}")));
        let flag = self.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| flag.set(&error.to_string())));
    }
}

pub(crate) struct Gpu {
    display: RawDisplayHandle,
    window: RawWindowHandle,
    pan: (RawDisplayHandle, RawWindowHandle),
    /// `None` while there is no usable device.
    state: Option<WgpuState>,
    lost: LostFlag,
    /// Size of the frame texture, also while there is none.
    frame: (u32, u32),
    fault: Option<GraphicsFault>,
}

impl Gpu {
    /// A device that can't be made is a lost one: no error, no panic.
    ///
    /// # Safety
    /// As for `WgpuState::new`: the handles must stay valid until this is dropped.
    pub(crate) unsafe fn new(
        display: RawDisplayHandle,
        window: RawWindowHandle,
        pan: (RawDisplayHandle, RawWindowHandle),
        frame: (u32, u32),
    ) -> Self {
        let fault = GraphicsFault::from_env(Instant::now());
        let mut gpu = Self { display, window, pan, state: None, lost: LostFlag::default(), frame, fault };
        gpu.make();
        gpu
    }

    fn make(&mut self) {
        // The old one first: a window takes one swapchain at a time.
        self.state = None;
        self.lost = LostFlag::default();
        let (w, h) = self.frame;
        // SAFETY: the caller of `new` keeps the handles valid for as long as `self` lives.
        let made = unsafe { WgpuState::new(self.display, self.window, self.pan, w, h, w, h, &self.lost) };
        match made {
            Ok(state) => self.state = Some(state),
            Err(why) => self.lost.set(&why),
        }
    }

    /// The state while it can be used.
    fn usable(&mut self) -> Option<&mut WgpuState> {
        let lost = self.lost.is_set();
        self.state.as_mut().filter(|_| !lost)
    }

    fn draw(&mut self, draw: impl FnOnce(&WgpuState) -> Drawn) -> Drawn {
        if let (Some(fault), Some(state)) = (&mut self.fault, &self.state)
            && fault.is_due(Instant::now())
        {
            state.lose();
        }
        self.usable().map_or(Drawn::No, |state| draw(state))
    }
}

impl Renderer for Gpu {
    fn frame_size(&self) -> (u32, u32) {
        self.frame
    }

    fn resize(&mut self, width: u32, height: u32) {
        if let Some(state) = self.usable() {
            state.resize(width, height);
        }
    }

    fn recreate_frame_texture(&mut self, width: u32, height: u32) {
        self.frame = (width, height);
        if let Some(state) = self.usable() {
            state.recreate_frame_texture(width, height);
        }
    }

    fn upload_frame(&mut self, data: &[u8], width: u32, height: u32) {
        if let Some(state) = self.usable() {
            state.upload_frame(data, width, height);
        }
    }

    fn upload_pointer_mask(&mut self, data: &[u8], width: u32, height: u32) {
        if let Some(state) = self.usable() {
            state.upload_pointer_mask(data, width, height);
        }
    }

    fn write_uniforms(&mut self, uniforms: &Uniforms) {
        if let Some(state) = self.usable() {
            state.write_uniforms(uniforms);
        }
    }

    fn upload_text(&mut self, scene: &TextScene) {
        if let Some(state) = self.usable() {
            state.upload_text(scene);
        }
    }

    fn draw_text(&mut self, view: &LayerView) {
        if let Some(state) = self.usable() {
            state.draw_text(view);
        }
    }

    fn free_text(&mut self) {
        if let Some(state) = self.usable() {
            state.free_text();
        }
    }

    fn render(&mut self) -> Drawn {
        self.draw(WgpuState::render)
    }

    fn lost(&self) -> bool {
        self.lost.is_set()
    }

    fn rebuild(&mut self, width: u32, height: u32) {
        let t = Instant::now();
        self.frame = (width, height);
        self.make();
        // One draw while the window is still hidden, so that a device that is lost at once is not
        // shown first.
        self.render();
        let ok = if self.lost() { "failed" } else { "done" };
        eprintln!("[render] making the graphics device again: {ok}, {} ms", t.elapsed().as_millis());
    }

    fn pan_available(&self) -> bool {
        self.state.as_ref().is_some_and(WgpuState::pan_available)
    }

    fn resize_pan(&mut self, width: u32, height: u32) {
        if let Some(state) = self.usable() {
            state.resize_pan(width, height);
        }
    }

    fn write_pan_uniforms(&mut self, uniforms: &Uniforms) {
        if let Some(state) = self.usable() {
            state.write_pan_uniforms(uniforms);
        }
    }

    fn render_pan(&mut self) -> Drawn {
        self.draw(WgpuState::render_pan)
    }
}
