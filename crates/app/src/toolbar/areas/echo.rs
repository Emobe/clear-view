//! Typing echo and mouse echo settings (ADR 0020, 0022).

use cv_core::{MOUSE_ECHO_DELAY_MAX, MOUSE_ECHO_DELAY_MIN, MouseEchoMode, TypingEchoMode};
use egui::Ui;

use crate::toolbar::{Frame, widgets};
use crate::toolbar::widgets::Number;

pub fn typing(ui: &mut Ui, frame: &mut Frame) {
    let modes = TypingEchoMode::ALL.map(|m| (m, m.label()));
    // What explains a control stands before it, so that it is in view when Tab scrolls to the control.
    ui.label("Says what you type. Ctrl+Alt+Shift+K goes through these.");
    widgets::choices(ui, "Typing echo", &mut frame.s.tts_typing_echo, &modes);
}

pub fn mouse(ui: &mut Ui, frame: &mut Frame) {
    let s = &mut *frame.s;
    ui.label("Says the word, line or item under the pointer when it rests. Ctrl+Alt+Shift+M goes through these.");
    widgets::choices(ui, "Mouse echo", &mut s.tts_mouse_echo, &MouseEchoMode::ALL.map(|m| (m, m.label())));
    ui.label("The hover delay is how long the pointer rests before mouse echo speaks.");
    ui.add_enabled_ui(s.tts_mouse_echo != MouseEchoMode::Off, |ui| {
        let delays = MOUSE_ECHO_DELAY_MIN..=MOUSE_ECHO_DELAY_MAX;
        let number = Number::new("Hover delay", 50.0, 250.0, " ms");
        widgets::slider(ui, &mut s.tts_mouse_echo_delay_ms, delays, &number);
    });
}
