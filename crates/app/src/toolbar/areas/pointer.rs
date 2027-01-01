//! Pointer settings: how the pointer looks in the magnified picture (ADR 0010).

use cv_core::{POINTER_OUTLINE_MAX, POINTER_SIZE_MAX, POINTER_SIZE_MIN};
use egui::Ui;

use crate::toolbar::{Frame, widgets};

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    let s = &mut *frame.s;
    widgets::choices(ui, "Pointer shape", &mut s.pointer_shape, &[(true, "Real shape"), (false, "Circle")]);
    // The circle has no settings.
    ui.add_enabled_ui(s.pointer_shape, |ui| {
        widgets::slider(ui, "Pointer size", &mut s.pointer_size, POINTER_SIZE_MIN..=POINTER_SIZE_MAX, 0.5, "");
        widgets::slider(ui, "Outline width", &mut s.pointer_outline, 0.0..=POINTER_OUTLINE_MAX, 0.5, " px");
        widgets::colour(ui, "Fill colour", &mut s.pointer_fill);
        widgets::colour(ui, "Outline colour", &mut s.pointer_outline_colour);
    });
}
