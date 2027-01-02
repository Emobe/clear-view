//! Picture and text: how the magnified picture is made, and how fast the view follows.

use cv_core::Interpolation;
use egui::Ui;

use crate::toolbar::{Frame, widgets};
use crate::toolbar::widgets::Number;

/// From soft to hard, and then the one that is drawn in its own way.
const INTERPOLATIONS: [(Interpolation, &str); 4] = [
    (Interpolation::Bilinear, "Soft"),
    (Interpolation::Bicubic, "Medium"),
    (Interpolation::Sharp, "Sharp"),
    (Interpolation::CleanEdge, "Smooth edges"),
];

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    let s = &mut *frame.s;
    widgets::area(ui, "Picture and text", |ui| {
        widgets::choices(ui, "Sharpness", &mut s.interpolation, &INTERPOLATIONS);
        // Greyed and not hidden, so nothing moves when another one is chosen.
        ui.add_enabled_ui(s.interpolation == Interpolation::CleanEdge, |ui| {
            let number = Number::new("Edge smoothing", 0.02, 0.1, "");
            widgets::slider(ui, &mut s.edge_threshold, 0.0..=1.0, &number);
        });
        // Sharpening (ADR 0058) works on the Bilinear and Bicubic picture only. The saved values are kept
        // while it is greyed out.
        ui.add_enabled_ui(s.interpolation.can_sharpen(), |ui| {
            widgets::check(ui, "Sharpen text edges", &mut s.sharpen_text);
            ui.add_enabled_ui(s.sharpen_text, |ui| {
                let number = Number::new("Strength", 0.05, 0.25, "");
                widgets::slider(ui, &mut s.sharpen_strength, 0.0..=1.0, &number);
            });
        });
        // Works in every interpolation mode, so it is never greyed out (ADR 0059).
        widgets::check(ui, "Remove colour fringes from text", &mut s.remove_fringes);
        ui.label(
            "Redrawn text: from 2x zoom, text in Brave, Chrome and Edge is drawn again at the zoomed size, so it stays sharp. \
             Text that does not match the picture stays as it is.",
        );
        // Off by default (ADR 0061). Which programs: cv-core's `screen_text::is_asked`.
        widgets::check(ui, "Redraw text from its font (Brave, Chrome, Edge)", &mut s.redraw_text);
        ui.label("Follow speed is how fast the view goes after the pointer. At 1 it is there at once.");
        let number = Number::new("Follow speed", 0.05, 0.25, "");
        widgets::slider(ui, &mut s.smooth_speed, 0.01..=1.0, &number);
    });
}
