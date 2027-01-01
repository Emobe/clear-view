//! What is under the buttons while settings are open, one file for each area.

pub mod all_settings;
pub mod menu;
pub mod size_contrast;

use cv_core::toolbar::Button;
use egui::Ui;

use super::{Frame, Toolbar};

/// The settings of `button`, inside the area that has its heading.
pub fn settings(_ui: &mut Ui, _bar: &mut Toolbar, button: Button, _frame: &mut Frame) {
    // Roadmap 15.7, 15.8 and Phase 17 add theirs, and the button to `buttons::BUILT`.
    debug_assert!(false, "{button:?} has no settings yet");
}
