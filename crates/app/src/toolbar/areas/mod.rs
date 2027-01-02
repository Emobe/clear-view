//! What is under the buttons while settings are open, one file for each area.

pub mod about;
mod colour;
#[cfg(feature = "tts")]
mod echo;
pub mod hotkeys;
pub mod menu;
pub mod picture;
mod pointer;
#[cfg(feature = "tts")]
mod reading;
pub mod reset;
pub mod size_contrast;
pub mod starting;
#[cfg(feature = "tts")]
pub mod speech;
mod window;

use cv_core::toolbar::Button;
use egui::Ui;

use super::Frame;

/// The settings of `button`, inside the area that has its heading.
pub fn settings(ui: &mut Ui, button: Button, frame: &mut Frame) {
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
        #[cfg(feature = "tts")]
        Button::Reading => reading::show(ui, frame),
        // No arrow opens them.
        _ => debug_assert!(false, "{button:?} has no settings"),
    }
}
