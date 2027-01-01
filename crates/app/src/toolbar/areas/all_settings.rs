//! Menu > All settings: everything the old settings panel had, until each has its own place on the
//! toolbar (ADR 0074, roadmap 17.4). What has one already is drawn by the same code.

use cv_core::hotkeys::TOGGLE_LABEL;
use cv_core::{Interpolation, ZOOM_MAX, ZOOM_MIN};
use egui::Ui;

use super::{colour, pointer, window};
use crate::toolbar::{Frame, widgets};

const INTERPOLATIONS: [(Interpolation, &str); 4] = [
    (Interpolation::Bilinear, "Bilinear"),
    (Interpolation::Bicubic, "Bicubic"),
    (Interpolation::Sharp, "Sharp"),
    (Interpolation::CleanEdge, "Smooth edges"),
];

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    widgets::area(ui, "All settings", |ui| {
        widgets::check(ui, "Magnifier on", &mut frame.s.enabled);
        ui.label(format!("{TOGGLE_LABEL} switches it too."));
        widgets::slider(ui, "Zoom", &mut frame.s.zoom, ZOOM_MIN..=ZOOM_MAX, 0.1, "x");
        widgets::slider(ui, "Follow speed", &mut frame.s.smooth_speed, 0.01..=1.0, 0.01, "");

        part(ui, "Window");
        window::show(ui, frame);

        part(ui, "Picture");
        colour::show(ui, frame);
        picture(ui, frame);

        part(ui, "Pointer");
        pointer::show(ui, frame);

        #[cfg(feature = "tts")]
        {
            // Read by the focus thread, which is built with `tts`.
            part(ui, "Keyboard focus");
            widgets::check(ui, "Follow keyboard focus", &mut frame.s.follow_focus);
            ui.label("When focus moves to a control (Tab, arrows, menus), the view goes to it.");

            part(ui, "Speech");
            speech(ui, frame);
        }
    });
}

fn part(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.separator();
    ui.heading(title);
}

fn picture(ui: &mut Ui, frame: &mut Frame) {
    let s = &mut *frame.s;
    widgets::choices(ui, "Interpolation", &mut s.interpolation, &INTERPOLATIONS);
    if s.interpolation == Interpolation::CleanEdge {
        widgets::slider(ui, "Edge threshold", &mut s.edge_threshold, 0.0..=1.0, 0.01, "");
    }
    // Sharpening (ADR 0058) works on the Bilinear and Bicubic picture only. The saved values are kept
    // while it is greyed out.
    ui.add_enabled_ui(s.interpolation.can_sharpen(), |ui| {
        widgets::check(ui, "Sharpen text edges", &mut s.sharpen_text);
        ui.add_enabled_ui(s.sharpen_text, |ui| {
            widgets::slider(ui, "Strength", &mut s.sharpen_strength, 0.0..=1.0, 0.05, "");
        });
    });
    // Works in every interpolation mode, so it is never greyed out (ADR 0059).
    widgets::check(ui, "Remove colour fringes from text", &mut s.remove_fringes);
    // Off by default (ADR 0061). Which programs: cv-core's `screen_text::is_asked`.
    widgets::check(ui, "Redraw text from its font (Brave, Chrome, Edge)", &mut s.redraw_text);
    ui.label(
        "From 2x zoom, text in these browsers is drawn again at the zoomed size, so it stays sharp. \
         Text that does not match the picture stays as it is.",
    );
}

#[cfg(feature = "tts")]
fn speech(ui: &mut Ui, frame: &mut Frame) {
    use cv_core::{
        HIGHLIGHT_THICKNESS_MAX, HIGHLIGHT_THICKNESS_MIN, HighlightStyle, MOUSE_ECHO_DELAY_MAX, MOUSE_ECHO_DELAY_MIN,
        MouseEchoMode, ReadUnit, TypingEchoMode,
    };

    widgets::check(ui, "Speech on", &mut frame.s.tts_enabled);
    super::speech::show(ui, frame);
    ui.add_enabled_ui(frame.s.tts_enabled, |ui| {
        let s = &mut *frame.s;
        // ADR 0020.
        widgets::choices(ui, "Typing echo", &mut s.tts_typing_echo, &TypingEchoMode::ALL.map(|m| (m, m.label())));
        ui.label("Ctrl+Alt+Shift+K goes through them.");
        // ADR 0021.
        widgets::check(ui, "Speak caret moves", &mut s.tts_caret_echo);
        ui.label(
            "Arrows, Home, End, Page Up and Page Down say the character, word or line at the caret in a \
             text box. Not in windows run as administrator.",
        );
        // ADR 0022.
        widgets::choices(ui, "Mouse echo", &mut s.tts_mouse_echo, &MouseEchoMode::ALL.map(|m| (m, m.label())));
        ui.label("Says the word, line or item under the pointer when it rests. Ctrl+Alt+Shift+M goes through them.");
        ui.add_enabled_ui(s.tts_mouse_echo != MouseEchoMode::Off, |ui| {
            let delays = MOUSE_ECHO_DELAY_MIN..=MOUSE_ECHO_DELAY_MAX;
            widgets::slider(ui, "Hover delay", &mut s.tts_mouse_echo_delay_ms, delays, 1.0, " ms");
        });
        ui.label("The hover delay is how long the pointer rests before mouse echo speaks.");

        // ADR 0029.
        widgets::choices(ui, "Reading step", &mut s.tts_read_unit, &ReadUnit::ALL.map(|u| (u, u.label())));
        ui.label("What Ctrl+Alt+Shift+Right and Left move by in a document. Ctrl+Alt+Shift+U goes through them.");
        // ADR 0030, 0032.
        widgets::check(ui, "Follow the word being read", &mut s.tts_read_follow);
        ui.label(
            "While a document is read aloud, the view moves with the voice, and the document scrolls to \
             the word when it is out of view. The document also scrolls while the word is highlighted: to \
             stop that, turn both off.",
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
    });
}
