//! What is under the buttons while settings are open, one file for each area.

pub mod all_settings;
mod colour;
pub mod menu;
mod pointer;

use cv_core::toolbar::Button;
use egui::Ui;

use super::{Frame, Toolbar};

/// The settings of `button`, inside the area that has its heading.
pub fn settings(ui: &mut Ui, _bar: &mut Toolbar, button: Button, frame: &mut Frame) {
    match button {
        Button::Colour => colour::show(ui, frame),
        Button::Pointer => pointer::show(ui, frame),
        // Roadmap 15.7 and Phase 17 add theirs, and the button to `buttons::BUILT`.
        _ => debug_assert!(false, "{button:?} has no settings yet"),
    }
}
