//! Window settings: full screen or docked, and on which edge; the panel's size and its monitor.

use cv_core::{DisplayMode, Edge, PANEL_SIZE_MAX, PANEL_SIZE_MIN};
use egui::Ui;

use crate::toolbar::{Frame, widgets};
use crate::toolbar::widgets::Number;

const PLACES: [DisplayMode; 5] = [
    DisplayMode::Fullscreen,
    DisplayMode::Docked(Edge::Top),
    DisplayMode::Docked(Edge::Bottom),
    DisplayMode::Docked(Edge::Left),
    DisplayMode::Docked(Edge::Right),
];

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    widgets::choices_by_space(ui, "Place", &mut frame.s.display_mode, &PLACES.map(|p| (p, p.label())));
    // Greyed and not hidden in full screen, so nothing moves when the place changes.
    ui.add_enabled_ui(frame.s.display_mode != DisplayMode::Fullscreen, |ui| {
        let number = Number::new("Panel size", 5.0, 20.0, "%");
        widgets::slider(ui, &mut frame.s.panel_size, PANEL_SIZE_MIN..=PANEL_SIZE_MAX, &number);
        // Off: the panel stays on the primary monitor (roadmap 5.2).
        widgets::check(ui, "Move the panel to the monitor being magnified", &mut frame.s.panel_follows_monitor);
    });
}
