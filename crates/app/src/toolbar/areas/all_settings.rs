//! Menu > All settings: the controls of the old settings panel, as they were, until each has its own
//! place on the toolbar (ADR 0074, roadmap 17.4).

use cv_core::hotkeys::TOGGLE_LABEL;
use cv_core::{
    ColorFilter, DisplayMode, Edge, Interpolation, PANEL_SIZE_MAX, PANEL_SIZE_MIN, POINTER_OUTLINE_MAX,
    POINTER_SIZE_MAX, POINTER_SIZE_MIN, ZOOM_MAX, ZOOM_MIN,
};
use egui::Ui;

#[cfg(feature = "tts")]
use crate::toolbar::Request;
use crate::toolbar::{Frame, Toolbar, widgets};

pub fn show(ui: &mut Ui, #[cfg_attr(not(feature = "tts"), allow(unused_variables))] bar: &mut Toolbar, frame: &mut Frame) {
    widgets::area(ui, "All settings", |ui| {
    // Enable / disable toggle
    ui.horizontal(|ui| {
        ui.label("Magnifier");
        let label = if frame.s.enabled { "On" } else { "Off" };
        if widgets::first(ui.button(label)).clicked() {
            frame.s.enabled = !frame.s.enabled;
        }
        ui.label(format!("  ({TOGGLE_LABEL} to toggle)"));
    });

    ui.add_space(8.0);

    // Zoom slider
    ui.add(
        egui::Slider::new(&mut frame.s.zoom, ZOOM_MIN..=ZOOM_MAX)
            .step_by(0.1)
            .text("Zoom"),
    );

    ui.add_space(4.0);

    // Smooth follow speed
    ui.add(
        egui::Slider::new(&mut frame.s.smooth_speed, 0.01..=1.0)
            .step_by(0.01)
            .text("Follow speed"),
    );

    ui.add_space(8.0);

    // Display mode
    ui.label("Display mode");
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(&mut frame.s.display_mode, DisplayMode::Fullscreen,        "Fullscreen");
        ui.radio_value(&mut frame.s.display_mode, DisplayMode::Docked(Edge::Top),    "Top");
        ui.radio_value(&mut frame.s.display_mode, DisplayMode::Docked(Edge::Bottom), "Bottom");
        ui.radio_value(&mut frame.s.display_mode, DisplayMode::Docked(Edge::Left),   "Left");
        ui.radio_value(&mut frame.s.display_mode, DisplayMode::Docked(Edge::Right),  "Right");
    });

    // Panel size — only shown when docked
    if frame.s.display_mode != DisplayMode::Fullscreen {
        ui.add_space(4.0);
        ui.add(
            egui::Slider::new(&mut frame.s.panel_size, PANEL_SIZE_MIN..=PANEL_SIZE_MAX)
                .text("Panel size (%)"),
        );
        // Off: the panel stays on the primary monitor (roadmap 5.2).
        ui.checkbox(
            &mut frame.s.panel_follows_monitor,
            "Move the panel to the monitor being magnified",
        );
    }

    ui.add_space(8.0);

    // Colour filter
    ui.label("Colour filter");
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(&mut frame.s.color_filter, ColorFilter::None,              "None");
        ui.radio_value(&mut frame.s.color_filter, ColorFilter::Inverted,          "Inverted");
        ui.radio_value(&mut frame.s.color_filter, ColorFilter::Greyscale,         "Greyscale");
        ui.radio_value(&mut frame.s.color_filter, ColorFilter::GreyscaleInverted, "Grey+Inv");
    });

    ui.add_space(8.0);

    // Interpolation selector
    ui.label("Interpolation");
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(&mut frame.s.interpolation, Interpolation::Bilinear,  "Bilinear");
        ui.radio_value(&mut frame.s.interpolation, Interpolation::Bicubic,   "Bicubic");
        ui.radio_value(&mut frame.s.interpolation, Interpolation::Sharp,     "Sharp");
        ui.radio_value(&mut frame.s.interpolation, Interpolation::CleanEdge, "Smooth edges");
    });

    // cleanEdge similarity threshold — only shown for that mode
    if frame.s.interpolation == Interpolation::CleanEdge {
        ui.add_space(4.0);
        ui.add(
            egui::Slider::new(&mut frame.s.edge_threshold, 0.0..=1.0)
                .step_by(0.01)
                .text("Edge threshold"),
        );
    }

    // Sharpening (ADR 0058) works on the Bilinear and Bicubic picture only. The saved
    // values are kept while it is greyed out.
    ui.add_space(4.0);
    ui.add_enabled_ui(frame.s.interpolation.can_sharpen(), |ui| {
        ui.checkbox(&mut frame.s.sharpen_text, "Sharpen text edges");
        ui.add_enabled_ui(frame.s.sharpen_text, |ui| {
            ui.add(
                egui::Slider::new(&mut frame.s.sharpen_strength, 0.0..=1.0)
                    .step_by(0.05)
                    .text("Strength"),
            );
        });
    });
    // Works in every interpolation mode, so it is never greyed out (ADR 0059).
    ui.checkbox(&mut frame.s.remove_fringes, "Remove colour fringes from text");
    // Off by default (ADR 0061). Which programs: cv-core's `screen_text::is_asked`.
    ui.checkbox(&mut frame.s.redraw_text, "Redraw text from its font (Brave, Chrome, Edge)")
        .on_hover_text(
            "From 2x zoom, text in these browsers is drawn again at the zoomed size, so it stays sharp. \
             Text that does not match the picture stays as it is.",
        );

    ui.add_space(8.0);

    // Pointer in the magnified view (ADR 0010). Off: the circle, which has no settings.
    ui.label("Pointer");
    ui.checkbox(&mut frame.s.pointer_shape, "Draw the real pointer shape (off: circle)");
    ui.add_enabled_ui(frame.s.pointer_shape, |ui| {
        ui.add(
            egui::Slider::new(&mut frame.s.pointer_size, POINTER_SIZE_MIN..=POINTER_SIZE_MAX)
                .step_by(0.5)
                .text("Pointer size"),
        );
        ui.add(
            egui::Slider::new(&mut frame.s.pointer_outline, 0.0..=POINTER_OUTLINE_MAX)
                .step_by(0.5)
                .text("Outline width (px)"),
        );
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut frame.s.pointer_fill);
            ui.label("Fill colour");
        });
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut frame.s.pointer_outline_colour);
            ui.label("Outline colour");
        });
    });

    // Keyboard focus is read by the focus thread, which is built with `tts`.
    #[cfg(feature = "tts")]
    {
        ui.add_space(8.0);
        ui.separator();
        ui.heading("Keyboard focus");
        ui.add_space(4.0);
        ui.checkbox(&mut frame.s.follow_focus, "Follow keyboard focus")
            .on_hover_text("When focus moves to a control (Tab, arrows, menus), the view goes to it.");
    }

    #[cfg(feature = "tts")]
    {
        ui.add_space(8.0);
        ui.separator();
        ui.heading("Speech");
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            ui.label("Speech");
            let label = if frame.s.tts_enabled { "On" } else { "Off" };
            if ui.button(label).clicked() {
                frame.s.tts_enabled = !frame.s.tts_enabled;
            }
        });

        ui.add_space(4.0);
        voice_picker(ui, bar, frame);

        ui.add_space(4.0);

        ui.add_enabled(
            frame.s.tts_enabled,
            egui::Slider::new(&mut frame.s.tts_volume, 0..=100).text("Volume"),
        );
        ui.add_enabled(
            frame.s.tts_enabled,
            egui::Slider::new(&mut frame.s.tts_rate_neutral, 0..=100).text("Rate"),
        );
        ui.add_enabled_ui(frame.s.tts_enabled, |ui| {
            ui.horizontal(|ui| {
                ui.label("Detail");
                egui::ComboBox::from_id_salt("tts_verbosity")
                    .selected_text(frame.s.tts_verbosity.label())
                    .show_ui(ui, |ui| {
                        for level in cv_core::Verbosity::ALL {
                            ui.selectable_value(&mut frame.s.tts_verbosity, level, level.label());
                        }
                    });
            });
            // Typing echo (ADR 0020). Ctrl+Alt+Shift+K cycles it too (roadmap 10.3).
            ui.horizontal(|ui| {
                ui.label("Typing echo");
                egui::ComboBox::from_id_salt("tts_typing_echo")
                    .selected_text(frame.s.tts_typing_echo.label())
                    .show_ui(ui, |ui| {
                        for mode in cv_core::TypingEchoMode::ALL {
                            ui.selectable_value(&mut frame.s.tts_typing_echo, mode, mode.label());
                        }
                    })
                    .response
                    .on_hover_text("Ctrl+Alt+Shift+K cycles it: off, characters, words, both.");
            });
            // Caret speech (ADR 0021).
            ui.checkbox(&mut frame.s.tts_caret_echo, "Speak caret moves").on_hover_text(
                "Arrows, Home, End, Page Up and Page Down say the character, word or line at the caret \
                 in a text box. Not in windows run as administrator.",
            );
            // Mouse echo (ADR 0022). Ctrl+Alt+Shift+M cycles it too.
            ui.horizontal(|ui| {
                ui.label("Mouse echo");
                egui::ComboBox::from_id_salt("tts_mouse_echo")
                    .selected_text(frame.s.tts_mouse_echo.label())
                    .show_ui(ui, |ui| {
                        for mode in cv_core::MouseEchoMode::ALL {
                            ui.selectable_value(&mut frame.s.tts_mouse_echo, mode, mode.label());
                        }
                    })
                    .response
                    .on_hover_text(
                        "Says the word, line or item under the pointer when it rests. \
                         Ctrl+Alt+Shift+M cycles it: off, word, line.",
                    );
            });
            ui.add_enabled(
                frame.s.tts_mouse_echo != cv_core::MouseEchoMode::Off,
                egui::Slider::new(
                    &mut frame.s.tts_mouse_echo_delay_ms,
                    cv_core::MOUSE_ECHO_DELAY_MIN..=cv_core::MOUSE_ECHO_DELAY_MAX,
                )
                .text("Hover delay")
                .suffix(" ms"),
            )
            .on_hover_text("How long the pointer rests before mouse echo speaks.");
            // What the step keys move by (ADR 0029). Ctrl+Alt+Shift+U cycles it too.
            ui.horizontal(|ui| {
                ui.label("Reading step");
                egui::ComboBox::from_id_salt("tts_read_unit")
                    .selected_text(frame.s.tts_read_unit.label())
                    .show_ui(ui, |ui| {
                        for unit in cv_core::ReadUnit::ALL {
                            ui.selectable_value(&mut frame.s.tts_read_unit, unit, unit.label());
                        }
                    })
                    .response
                    .on_hover_text(
                        "What Ctrl+Alt+Shift+Right and Left move by in a document. \
                         Ctrl+Alt+Shift+U cycles it: word, line, sentence, paragraph.",
                    );
            });
            // The view follows the voice while a document is read (ADR 0030, 0032).
            ui.checkbox(&mut frame.s.tts_read_follow, "Follow the word being read")
                .on_hover_text(
                    "While a document is read aloud, the view moves with the voice, and the \
                     document scrolls to the word when it is out of view. The document also \
                     scrolls while the word is highlighted: to stop that, turn both off.",
                );
            // The mark on that word (ADR 0030).
            ui.horizontal(|ui| {
                ui.label("Highlight the word being read");
                egui::ComboBox::from_id_salt("tts_read_highlight")
                    .selected_text(frame.s.tts_read_highlight.label())
                    .show_ui(ui, |ui| {
                        for style in cv_core::HighlightStyle::ALL {
                            ui.selectable_value(&mut frame.s.tts_read_highlight, style, style.label());
                        }
                    })
                    .response
                    .on_hover_text("Marks the word in the magnified view while a document is read aloud.");
            });
            ui.add_enabled_ui(frame.s.tts_read_highlight != cv_core::HighlightStyle::Off, |ui| {
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgb(&mut frame.s.tts_read_highlight_colour);
                    ui.label("Highlight colour");
                });
            });
            ui.add_enabled(
                frame.s.tts_read_highlight.has_thickness(),
                egui::Slider::new(
                    &mut frame.s.tts_read_highlight_thickness,
                    cv_core::HIGHLIGHT_THICKNESS_MIN..=cv_core::HIGHLIGHT_THICKNESS_MAX,
                )
                .text("Highlight thickness (px)"),
            );
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(frame.s.tts_enabled, |ui| {
                if ui.button("Test voice").clicked() {
                    frame.asked.push(Request::TestVoice);
                }
                if ui.button("Stop").clicked() {
                        frame.asked.push(Request::StopSpeech);
                }
            });
        });
    }
    });
}

/// The voice dropdown and its note (ADR 0012). Usable only while speech is on, because the
/// engines (and so the list) exist only then. A pick is saved in `tts_voice`.
#[cfg(feature = "tts")]
fn voice_picker(ui: &mut Ui, bar: &mut Toolbar, frame: &mut Frame) {
    use cv_core::voice::{SpeechState, voice_label, voice_note};

    let status = frame.around.speech;
    let speaking = status
        .speaking_with
        .as_ref()
        .and_then(|id| status.voices.iter().find(|v| &v.id == id));
    let current = speaking.map_or_else(|| "Default voice".to_string(), voice_label);
    let mut open = false;
    ui.add_enabled_ui(frame.s.tts_enabled && status.state == SpeechState::On, |ui| {
        let shown = egui::ComboBox::from_id_salt("tts_voice")
            .selected_text(current)
            .width(220.0)
            .show_ui(ui, |ui| {
                for voice in &status.voices {
                    let picked = speaking.is_some_and(|v| v.id == voice.id);
                    if ui.selectable_label(picked, voice_label(voice)).clicked() {
                        frame.s.tts_voice = Some(voice.id.clone());
                    }
                }
            });
        open = shown.inner.is_some();
    });
    // Rising edge only: the list is read when it is opened, not polled.
    if open && !bar.voice_list_open {
        frame.asked.push(Request::RefreshVoices);
    }
    bar.voice_list_open = open;
    // With speech switched off the thread publishes Off, whose note says to turn it on.
    if let Some(note) = voice_note(status) {
        ui.colored_label(egui::Color32::GRAY, note);
    }
}
