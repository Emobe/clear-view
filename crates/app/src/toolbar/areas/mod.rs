//! What is under the buttons while settings are open, one file for each area.

pub mod all_settings;
mod colour;
#[cfg(feature = "tts")]
mod echo;
pub mod menu;
mod pointer;
pub mod size_contrast;
#[cfg(feature = "tts")]
mod speech;
mod window;

use cv_core::toolbar::Button;
use egui::Ui;

use super::{Frame, Toolbar};

/// The settings of `button`, inside the area that has its heading.
pub fn settings(ui: &mut Ui, _bar: &mut Toolbar, button: Button, frame: &mut Frame) {
    match button {
        Button::Window => window::show(ui, frame),
        Button::Colour => colour::show(ui, frame),
        Button::Pointer => pointer::show(ui, frame),
        #[cfg(feature = "tts")]
        Button::Speech => speech::show(ui, frame),
        #[cfg(feature = "tts")]
        Button::TypingEcho => echo::typing(ui, frame),
        #[cfg(feature = "tts")]
        Button::MouseEcho => echo::mouse(ui, frame),
        // Phase 17 adds the Reader tab's, and the buttons to `buttons::BUILT`.
        _ => debug_assert!(false, "{button:?} has no settings yet"),
    }
}
