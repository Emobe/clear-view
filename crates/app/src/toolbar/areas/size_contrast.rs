//! Menu > Toolbar size and contrast: how the toolbar itself looks (ADR 0075). app.rs acts on both
//! settings from the next frame on.

use cv_core::{ToolbarContrast, ToolbarSize};
use egui::Ui;

use crate::toolbar::{Frame, widgets};

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    widgets::area(ui, "Toolbar size and contrast", |ui| {
        let sizes = ToolbarSize::ALL.map(|s| (s, s.label()));
        widgets::choices(ui, "Size", &mut frame.s.toolbar_size, &sizes);
        let contrasts = ToolbarContrast::ALL.map(|c| (c, c.label()));
        ui.label("High contrast, Automatic: on while a Windows contrast theme is on.");
        widgets::choices(ui, "High contrast", &mut frame.s.toolbar_contrast, &contrasts);
    });
}
