//! Typing echo and mouse echo settings (ADR 0020, 0022).

use cv_core::{MOUSE_ECHO_DELAY_MAX, MOUSE_ECHO_DELAY_MIN, MouseEchoMode, TypingEchoMode};
use egui::Ui;

use crate::toolbar::{Frame, widgets};

pub fn typing(ui: &mut Ui, frame: &mut Frame) {
    let modes = TypingEchoMode::ALL.map(|m| (m, m.label()));
    widgets::choices(ui, "Typing echo", &mut frame.s.tts_typing_echo, &modes);
    ui.label("Says what you type. Ctrl+Alt+Shift+K goes through these.");
}

pub fn mouse(ui: &mut Ui, frame: &mut Frame) {
    let s = &mut *frame.s;
    widgets::choices(ui, "Mouse echo", &mut s.tts_mouse_echo, &MouseEchoMode::ALL.map(|m| (m, m.label())));
    ui.label("Says the word, line or item under the pointer when it rests. Ctrl+Alt+Shift+M goes through these.");
    ui.add_enabled_ui(s.tts_mouse_echo != MouseEchoMode::Off, |ui| {
        let delays = MOUSE_ECHO_DELAY_MIN..=MOUSE_ECHO_DELAY_MAX;
        widgets::slider(ui, "Hover delay", &mut s.tts_mouse_echo_delay_ms, delays, 1.0, " ms");
    });
    ui.label("The hover delay is how long the pointer rests before mouse echo speaks.");
}
