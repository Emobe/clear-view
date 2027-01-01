//! Menu > Hotkeys: every hotkey and what it does, from cv-core's list, with any that failed.

use cv_core::Action;
use cv_core::hotkeys::{DEFAULT_BINDINGS, SILENCE_LABEL, what};
use egui::Ui;

use crate::toolbar::widgets::{self, Line};
use crate::toolbar::{Frame, look};

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    let speech = cfg!(feature = "tts");
    // A failure is "<label>: <why>" (ADR 0005).
    let problem = |label: &str| {
        let why = frame.around.failures.iter().find_map(|f| f.strip_prefix(label)?.strip_prefix(": "));
        why.map(|why| format!("Does not work: {why}."))
    };
    let mut lines: Vec<Line> = DEFAULT_BINDINGS
        .iter()
        .filter(|b| speech || !b.speech)
        .map(|b| Line { head: b.label, text: what(b.action), problem: problem(b.label) })
        .collect();
    if speech {
        lines.push(Line { head: SILENCE_LABEL, text: what(Action::Silence), problem: problem("Silence key (Ctrl)") });
    }
    widgets::area(ui, "Hotkeys", |ui| {
        if lines.iter().any(|l| l.problem.is_some()) {
            let p = look::palette(ui.ctx());
            ui.colored_label(p.error, "If another program uses a key, close it and start Clearview again.");
        }
        widgets::lines(ui, "Hotkeys", &lines);
    });
}
