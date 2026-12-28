//! The render thread's side of redrawn text (ADR 0062, 0063, 0067): it writes down what the view
//! shows for the text thread, takes that thread's scenes, and draws only the runs whose pixels are
//! still those they were checked against. Nothing here reads text or waits for another thread.

use std::sync::Arc;

use cv_core::{
    CoreEvent, Frame, OutputInfo, ScreenPoint, ScreenRect,
    geometry::Crop,
    screen_text::{TextScene, TextShare, TextView, is_real_caret, same_pixels},
};

use crate::magnifier::{LayerView, Renderer};

pub(crate) struct Redraw {
    share: Arc<TextShare>,
    /// Whether the text thread has a view.
    on: bool,
    /// Goes up each time the view comes back: a scene made before that is never drawn.
    epoch: u64,
    /// Where the caret is, as last heard of, enabled or not.
    caret: Option<ScreenRect>,
    scene: Option<Shown>,
    /// Whether the renderer holds an atlas and a layer.
    on_gpu: bool,
}

/// The scene that is drawn.
struct Shown {
    scene: Arc<TextScene>,
    /// The runs that never differed from the picture since.
    kept: Vec<bool>,
    /// Whether the frame was not compared yet.
    compare: bool,
    uploaded: bool,
    /// What is in the layer.
    drawn: Option<LayerView>,
}

/// What one tick shows.
pub(crate) struct Now<'a> {
    /// The captured monitor.
    pub output: &'a OutputInfo,
    pub crop: &'a Crop,
    pub window: (u32, u32),
    /// The point the view follows.
    pub target: ScreenPoint,
    /// The frame about to be drawn, and whether it is another one than at the last tick.
    pub frame: Option<&'a Arc<Frame>>,
    pub new_frame: bool,
}

impl Redraw {
    pub fn new(share: Arc<TextShare>) -> Self {
        Self { share, on: false, epoch: 0, caret: None, scene: None, on_gpu: false }
    }

    /// Keeps the caret from a tick's `events`. Only a real one counts, not a whole control that has
    /// the focus. One pixel at least each way, as some programs give a caret no width.
    pub fn note_caret(&mut self, events: &[CoreEvent]) {
        for event in events {
            match event {
                CoreEvent::CaretMoved { rect, source, .. } => {
                    let rect = ScreenRect { width: rect.width.max(1), height: rect.height.max(1), ..*rect };
                    self.caret = is_real_caret(*source).then_some(rect);
                }
                CoreEvent::CaretLost { .. } => self.caret = None,
                _ => {}
            }
        }
    }

    /// No text is to be redrawn, or what was read no longer holds because the monitors changed: takes
    /// the view back once, and lets go of the scene and of what the renderer holds.
    pub fn stop(&mut self, renderer: &mut impl Renderer) {
        if !self.on {
            return;
        }
        self.on = false;
        self.share.set_view(None);
        self.scene = None;
        if self.on_gpu {
            self.on_gpu = false;
            renderer.free_text();
        }
    }

    /// Writes the view, then draws what is left of the newest scene into the text layer if that
    /// changed. Whether the layer goes over the picture: the shader's `text_layer`.
    pub fn tick(&mut self, renderer: &mut impl Renderer, now: &Now) -> bool {
        if !self.on {
            self.on = true;
            self.epoch += 1;
        }
        let view = view_rect(now.output, now.crop);
        self.share.set_view(Some(TextView {
            epoch: self.epoch,
            output: now.output.clone(),
            view,
            scale: now.window.0 as f32 / now.crop.src_w,
            target: now.target,
            caret: self.caret,
        }));

        if now.new_frame && let Some(shown) = &mut self.scene {
            shown.compare = true;
        }
        let Some(frame) = now.frame else { return false };
        // A frame of another size than the texture is not drawn: the monitor just changed.
        let drawn = renderer.frame_size() == (frame.width, frame.height);
        let fits = |scene: &TextScene| drawn && scene.is_for(self.epoch, frame) && scene.output == now.output.idx;
        if let Some(scene) = self.share.scene() {
            let known = self.scene.as_ref().is_some_and(|s| Arc::ptr_eq(&s.scene, &scene));
            if !known && fits(&scene) {
                let kept = vec![true; scene.runs.len()];
                self.scene = Some(Shown { scene, kept, compare: true, uploaded: false, drawn: None });
            }
        }
        let Some(shown) = self.scene.as_mut().filter(|s| fits(&s.scene)) else { return false };
        let runs = &shown.scene.runs;
        if std::mem::take(&mut shown.compare) && !Arc::ptr_eq(&shown.scene.frame, frame) {
            for (kept, run) in shown.kept.iter_mut().zip(runs) {
                *kept = *kept && same_pixels(&shown.scene.frame, frame, now.output, &run.rect);
            }
        }

        let has_caret = |rect: &ScreenRect| self.caret.is_some_and(|c| c.intersects(rect));
        let is_shown = |(kept, rect): (&bool, &ScreenRect)| *kept && rect.intersects(&view) && !has_caret(rect);
        let seen: Vec<bool> = shown.kept.iter().zip(runs.iter().map(|r| &r.rect)).map(is_shown).collect();
        if !seen.contains(&true) {
            return false;
        }
        if !shown.uploaded {
            renderer.upload_text(&shown.scene);
            shown.uploaded = true;
            self.on_gpu = true;
        }
        let crop = now.crop;
        let (left, top) = (now.output.left as f32 + crop.src_x, now.output.top as f32 + crop.src_y);
        let layer = LayerView { window: now.window, view: [left, top, crop.src_w, crop.src_h], shown: seen };
        if shown.drawn.as_ref() != Some(&layer) {
            renderer.draw_text(&layer);
            shown.drawn = Some(layer);
        }
        true
    }

    /// The runs in the layer, for tests.
    #[cfg(test)]
    pub fn shown_runs(&self) -> Option<Vec<bool>> {
        self.scene.as_ref()?.drawn.as_ref().map(|d| d.shown.clone())
    }
}

/// The crop in screen pixels, rounded outwards.
fn view_rect(output: &OutputInfo, crop: &Crop) -> ScreenRect {
    let (left, top) = (crop.src_x.floor(), crop.src_y.floor());
    ScreenRect {
        left: output.left + left as i32,
        top: output.top + top as i32,
        width: ((crop.src_x + crop.src_w).ceil() - left) as u32,
        height: ((crop.src_y + crop.src_h).ceil() - top) as u32,
    }
}
