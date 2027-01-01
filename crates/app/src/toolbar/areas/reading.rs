//! Reading settings: what the step keys move by, and how the word being read is shown (ADR 0029, 0030).

use cv_core::{HIGHLIGHT_THICKNESS_MAX, HIGHLIGHT_THICKNESS_MIN, HighlightStyle, ReadUnit};
use egui::Ui;

use crate::toolbar::{Frame, widgets};
use crate::toolbar::widgets::Number;

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    let s = &mut *frame.s;
    ui.label("What Ctrl+Alt+Shift+Right and Left move by in a document. Ctrl+Alt+Shift+U goes through these.");
    widgets::choices(ui, "Reading step", &mut s.tts_read_unit, &ReadUnit::ALL.map(|u| (u, u.label())));
    ui.label(
        "While the Reading button says Follow on, the view moves with the voice while a document is read aloud, and the \
         document scrolls to the word when it is out of view. The document also scrolls while the word is \
         highlighted: to stop that, turn both off.",
    );
    let styles = HighlightStyle::ALL.map(|h| (h, h.label()));
    widgets::choices(ui, "Highlight the word being read", &mut s.tts_read_highlight, &styles);
    ui.add_enabled_ui(s.tts_read_highlight.has_thickness(), |ui| {
        let sizes = HIGHLIGHT_THICKNESS_MIN..=HIGHLIGHT_THICKNESS_MAX;
        // The whole name is too long for a docked view at 14x (ADR 0078), and the group above says the rest.
        let number = Number { shown: "Thickness", ..Number::new("Highlight thickness", 1.0, 3.0, " px") };
        widgets::slider(ui, &mut s.tts_read_highlight_thickness, sizes, &number);
    });
    ui.add_enabled_ui(s.tts_read_highlight != HighlightStyle::Off, |ui| {
        widgets::colour(ui, "Highlight colour", &mut s.tts_read_highlight_colour);
    });
}
