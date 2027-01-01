//! Pointer settings: how the pointer looks in the magnified picture (ADR 0010).

use cv_core::{POINTER_OUTLINE_MAX, POINTER_SIZE_MAX, POINTER_SIZE_MIN};
use egui::Ui;

use crate::toolbar::{Frame, widgets};
use crate::toolbar::widgets::Number;

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    let s = &mut *frame.s;
    widgets::choices(ui, "Pointer shape", &mut s.pointer_shape, &[(true, "Real shape"), (false, "Circle")]);
    // The circle has no settings.
    ui.add_enabled_ui(s.pointer_shape, |ui| {
        let size = Number::new("Pointer size", 0.5, 1.0, "");
        widgets::slider(ui, &mut s.pointer_size, POINTER_SIZE_MIN..=POINTER_SIZE_MAX, &size);
        let outline = Number::new("Outline width", 0.5, 2.0, " px");
        widgets::slider(ui, &mut s.pointer_outline, 0.0..=POINTER_OUTLINE_MAX, &outline);
        widgets::colour(ui, "Fill colour", &mut s.pointer_fill);
        widgets::colour(ui, "Outline colour", &mut s.pointer_outline_colour);
    });
}
