//! Reading settings: what the step keys move by, and how the word being read is shown (ADR 0029, 0030).

use cv_core::{HIGHLIGHT_THICKNESS_MAX, HIGHLIGHT_THICKNESS_MIN, HighlightStyle, ReadUnit};
use egui::Ui;

use crate::toolbar::{Frame, widgets};

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    let s = &mut *frame.s;
    widgets::choices(ui, "Reading step", &mut s.tts_read_unit, &ReadUnit::ALL.map(|u| (u, u.label())));
    ui.label("What Ctrl+Alt+Shift+Right and Left move by in a document. Ctrl+Alt+Shift+U goes through these.");
    widgets::check(ui, "Follow the word being read", &mut s.tts_read_follow);
    ui.label(
        "While a document is read aloud, the view moves with the voice, and the document scrolls to the \
         word when it is out of view. The document also scrolls while the word is highlighted: to stop \
         that, turn both off.",
    );
    let styles = HighlightStyle::ALL.map(|h| (h, h.label()));
    widgets::choices(ui, "Highlight the word being read", &mut s.tts_read_highlight, &styles);
    ui.add_enabled_ui(s.tts_read_highlight.has_thickness(), |ui| {
        let sizes = HIGHLIGHT_THICKNESS_MIN..=HIGHLIGHT_THICKNESS_MAX;
        widgets::slider(ui, "Highlight thickness", &mut s.tts_read_highlight_thickness, sizes, 1.0, " px");
    });
    ui.add_enabled_ui(s.tts_read_highlight != HighlightStyle::Off, |ui| {
        widgets::colour(ui, "Highlight colour", &mut s.tts_read_highlight_colour);
    });
}
