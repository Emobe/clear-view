use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};

use cv_core::{
    AppState, ColorFilter, DisplayMode, Edge, Interpolation, PANEL_SIZE_MAX, PANEL_SIZE_MIN,
    POINTER_OUTLINE_MAX, POINTER_SIZE_MAX, POINTER_SIZE_MIN, SharedState, ZOOM_MAX, ZOOM_MIN,
};
use eframe::egui;

use crate::platform::TOGGLE_LABEL;

/// Filled with the egui context once the window exists. Threads that change state the panel
/// shows (the hotkey thread flips `enabled`) call `request_repaint()` on it afterwards.
pub type RepaintSlot = Arc<OnceLock<egui::Context>>;

/// One line per binding that failed to register, for the settings panel. Filled once at startup
/// by the hotkey thread; never saved.
pub type HotkeyFailures = Arc<Mutex<Vec<String>>>;

/// Which keystrokes the hotkey thread passes on (ADR 0020, 0021): characters while
/// `AppState::typing_echo_on`, navigation keys while `AppState::nav_keys_wanted`. Updated wherever
/// speech, typing echo or caret echo is switched, so the hotkey thread reads two atomics per key and
/// takes no lock. Both stay false without the `tts` feature.
#[derive(Debug, Default)]
pub struct KeyFlags {
    chars: AtomicBool,
    nav: AtomicBool,
}

impl KeyFlags {
    pub fn new(state: &AppState) -> Self {
        let flags = Self::default();
        flags.update(state);
        flags
    }

    pub fn update(&self, state: &AppState) {
        self.chars.store(state.typing_echo_on(), Ordering::Relaxed);
        self.nav.store(state.nav_keys_wanted(), Ordering::Relaxed);
    }

    pub fn get(&self) -> crate::platform::WantedKeys {
        crate::platform::WantedKeys {
            chars: self.chars.load(Ordering::Relaxed),
            nav: self.nav.load(Ordering::Relaxed),
        }
    }
}

pub struct ClearViewApp {
    state: SharedState,
    hotkey_failures: HotkeyFailures,
    /// A changed `tts_*` field wakes the speech thread (ADR 0013).
    #[cfg(feature = "tts")]
    speech: cv_tts::SpeechHandle,
    /// Speech on or off wakes the focus thread, which reads `tts_enabled` (ADR 0015).
    #[cfg(feature = "tts")]
    focus: crate::platform::FocusWaker,
    /// Speech or mouse echo switched wakes the hover thread, which reads `mouse_echo_on` (ADR 0022).
    #[cfg(feature = "tts")]
    hover: crate::platform::HoverWaker,
    /// Stop goes here before speech, and turning speech off ends reading (ADR 0028).
    #[cfg(feature = "tts")]
    reader: crate::platform::ReaderWaker,
    /// Which keystrokes the hotkey thread forwards (ADR 0020, 0021).
    #[cfg(feature = "tts")]
    key_flags: Arc<KeyFlags>,
    /// The voice dropdown was open last frame, so opening it reads the voice list again.
    #[cfg(feature = "tts")]
    voice_list_open: bool,
}

/// The speech side's handles the panel uses (ADR 0013, 0015, 0020, 0022). Only with `tts`.
#[cfg(feature = "tts")]
pub struct SpeechParts {
    pub speech: cv_tts::SpeechHandle,
    pub focus: crate::platform::FocusWaker,
    pub hover: crate::platform::HoverWaker,
    pub reader: crate::platform::ReaderWaker,
    pub key_flags: Arc<KeyFlags>,
}

/// What "Test voice" says: long enough to try Stop and the silence key on.
#[cfg(feature = "tts")]
const TEST_SENTENCE: &str = "This is a test of the clear view voice. It goes on for a few seconds so that there is time to press Stop, or the Control key, and hear it end at once.";

impl ClearViewApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        state: SharedState,
        repaint: RepaintSlot,
        hotkey_failures: HotkeyFailures,
        #[cfg(feature = "tts")] parts: SpeechParts,
    ) -> Self {
        // egui only repaints on input or an explicit request, so the panel does not poll.
        // Anything that changes displayed state from another thread must wake it via `repaint`.
        let _ = repaint.set(cc.egui_ctx.clone());
        #[cfg(feature = "tts")]
        let SpeechParts { speech, focus, hover, reader, key_flags } = parts;
        Self {
            state,
            hotkey_failures,
            #[cfg(feature = "tts")]
            speech,
            #[cfg(feature = "tts")]
            focus,
            #[cfg(feature = "tts")]
            hover,
            #[cfg(feature = "tts")]
            reader,
            #[cfg(feature = "tts")]
            key_flags,
            #[cfg(feature = "tts")]
            voice_list_open: false,
        }
    }

    /// The voice dropdown and its note (ADR 0012). Usable only while speech is on, because the
    /// engines (and so the list) exist only then. A pick is saved in `tts_voice`.
    #[cfg(feature = "tts")]
    fn voice_picker(&mut self, ui: &mut egui::Ui, s: &mut AppState) {
        use cv_core::voice::{SpeechState, voice_label, voice_note};

        let status = self.speech.status();
        let speaking = status
            .speaking_with
            .as_ref()
            .and_then(|id| status.voices.iter().find(|v| &v.id == id));
        let current = speaking.map_or_else(|| "Default voice".to_string(), voice_label);
        let mut open = false;
        ui.add_enabled_ui(s.tts_enabled && status.state == SpeechState::On, |ui| {
            let shown = egui::ComboBox::from_id_salt("tts_voice")
                .selected_text(current)
                .width(220.0)
                .show_ui(ui, |ui| {
                    for voice in &status.voices {
                        let picked = speaking.is_some_and(|v| v.id == voice.id);
                        if ui.selectable_label(picked, voice_label(voice)).clicked() {
                            s.tts_voice = Some(voice.id.clone());
                        }
                    }
                });
            open = shown.inner.is_some();
        });
        // Rising edge only: the list is read when it is opened, not polled.
        if open && !self.voice_list_open {
            self.speech.refresh_voices();
        }
        self.voice_list_open = open;
        // With speech switched off the thread publishes Off, whose note says to turn it on.
        if let Some(note) = voice_note(&status) {
            ui.colored_label(egui::Color32::GRAY, note);
        }
    }
}

impl eframe::App for ClearViewApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            // The panel is taller than a small window once everything is shown (docked, smooth
            // edges, pointer settings), so it scrolls instead of cutting controls off.
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.heading("clear-view");
                ui.separator();

                // Draw against a local copy so no lock is held while egui runs. Only fields the
                // panel changed are written back, so a hotkey toggle of `enabled` is never overwritten.
                let mut s = self.state.read().clone();
                let before = s.clone();

                // Enable / disable toggle
                ui.horizontal(|ui| {
                    ui.label("Magnifier");
                    let label = if s.enabled { "On" } else { "Off" };
                    if ui.button(label).clicked() {
                        s.enabled = !s.enabled;
                    }
                    ui.label(format!("  ({TOGGLE_LABEL} to toggle)"));
                });

                // Set once at startup by the hotkey thread; a lock failure just hides the lines.
                if let Ok(failures) = self.hotkey_failures.lock() {
                    for line in failures.iter() {
                        ui.colored_label(egui::Color32::LIGHT_RED, format!("Hotkey {line}"));
                    }
                }

                ui.add_space(8.0);

                // Zoom slider
                ui.add(
                    egui::Slider::new(&mut s.zoom, ZOOM_MIN..=ZOOM_MAX)
                        .step_by(0.1)
                        .text("Zoom"),
                );

                ui.add_space(4.0);

                // Smooth follow speed
                ui.add(
                    egui::Slider::new(&mut s.smooth_speed, 0.01..=1.0)
                        .step_by(0.01)
                        .text("Follow speed"),
                );

                ui.add_space(8.0);

                // Display mode
                ui.label("Display mode");
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(&mut s.display_mode, DisplayMode::Fullscreen,        "Fullscreen");
                    ui.radio_value(&mut s.display_mode, DisplayMode::Docked(Edge::Top),    "Top");
                    ui.radio_value(&mut s.display_mode, DisplayMode::Docked(Edge::Bottom), "Bottom");
                    ui.radio_value(&mut s.display_mode, DisplayMode::Docked(Edge::Left),   "Left");
                    ui.radio_value(&mut s.display_mode, DisplayMode::Docked(Edge::Right),  "Right");
                });

                // Panel size — only shown when docked
                if s.display_mode != DisplayMode::Fullscreen {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Slider::new(&mut s.panel_size, PANEL_SIZE_MIN..=PANEL_SIZE_MAX)
                            .text("Panel size (%)"),
                    );
                    // Off: the panel stays on the primary monitor (roadmap 5.2).
                    ui.checkbox(
                        &mut s.panel_follows_monitor,
                        "Move the panel to the monitor being magnified",
                    );
                }

                ui.add_space(8.0);

                // Colour filter
                ui.label("Colour filter");
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(&mut s.color_filter, ColorFilter::None,              "None");
                    ui.radio_value(&mut s.color_filter, ColorFilter::Inverted,          "Inverted");
                    ui.radio_value(&mut s.color_filter, ColorFilter::Greyscale,         "Greyscale");
                    ui.radio_value(&mut s.color_filter, ColorFilter::GreyscaleInverted, "Grey+Inv");
                });

                ui.add_space(8.0);

                // Interpolation selector
                ui.label("Interpolation");
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(&mut s.interpolation, Interpolation::Bilinear,  "Bilinear");
                    ui.radio_value(&mut s.interpolation, Interpolation::Bicubic,   "Bicubic");
                    ui.radio_value(&mut s.interpolation, Interpolation::Sharp,     "Sharp");
                    ui.radio_value(&mut s.interpolation, Interpolation::CleanEdge, "Smooth edges");
                });

                // cleanEdge similarity threshold — only shown for that mode
                if s.interpolation == Interpolation::CleanEdge {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Slider::new(&mut s.edge_threshold, 0.0..=1.0)
                            .step_by(0.01)
                            .text("Edge threshold"),
                    );
                }

                // Sharpening (ADR 0058) works on the Bilinear and Bicubic picture only. The saved
                // values are kept while it is greyed out.
                ui.add_space(4.0);
                ui.add_enabled_ui(s.interpolation.can_sharpen(), |ui| {
                    ui.checkbox(&mut s.sharpen_text, "Sharpen text edges");
                    ui.add_enabled_ui(s.sharpen_text, |ui| {
                        ui.add(
                            egui::Slider::new(&mut s.sharpen_strength, 0.0..=1.0)
                                .step_by(0.05)
                                .text("Strength"),
                        );
                    });
                });
                // Works in every interpolation mode, so it is never greyed out (ADR 0059).
                ui.checkbox(&mut s.remove_fringes, "Remove colour fringes from text");
                // Off by default (ADR 0061). Which programs: cv-core's `screen_text::is_asked`.
                ui.checkbox(&mut s.redraw_text, "Redraw text from its font (Brave, Chrome, Edge)")
                    .on_hover_text(
                        "From 2x zoom, text in these browsers is drawn again at the zoomed size, so it stays sharp. \
                         Text that does not match the picture stays as it is.",
                    );

                ui.add_space(8.0);

                // Pointer in the magnified view (ADR 0010). Off: the circle, which has no settings.
                ui.label("Pointer");
                ui.checkbox(&mut s.pointer_shape, "Draw the real pointer shape (off: circle)");
                ui.add_enabled_ui(s.pointer_shape, |ui| {
                    ui.add(
                        egui::Slider::new(&mut s.pointer_size, POINTER_SIZE_MIN..=POINTER_SIZE_MAX)
                            .step_by(0.5)
                            .text("Pointer size"),
                    );
                    ui.add(
                        egui::Slider::new(&mut s.pointer_outline, 0.0..=POINTER_OUTLINE_MAX)
                            .step_by(0.5)
                            .text("Outline width (px)"),
                    );
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgb(&mut s.pointer_fill);
                        ui.label("Fill colour");
                    });
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgb(&mut s.pointer_outline_colour);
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
                    ui.checkbox(&mut s.follow_focus, "Follow keyboard focus")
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
                        let label = if s.tts_enabled { "On" } else { "Off" };
                        if ui.button(label).clicked() {
                            s.tts_enabled = !s.tts_enabled;
                        }
                    });

                    ui.add_space(4.0);
                    self.voice_picker(ui, &mut s);

                    ui.add_space(4.0);

                    ui.add_enabled(
                        s.tts_enabled,
                        egui::Slider::new(&mut s.tts_volume, 0..=100).text("Volume"),
                    );
                    ui.add_enabled(
                        s.tts_enabled,
                        egui::Slider::new(&mut s.tts_rate_neutral, 0..=100).text("Rate"),
                    );
                    ui.add_enabled_ui(s.tts_enabled, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Detail");
                            egui::ComboBox::from_id_salt("tts_verbosity")
                                .selected_text(s.tts_verbosity.label())
                                .show_ui(ui, |ui| {
                                    for level in cv_core::Verbosity::ALL {
                                        ui.selectable_value(&mut s.tts_verbosity, level, level.label());
                                    }
                                });
                        });
                        // Typing echo (ADR 0020). Ctrl+Alt+Shift+K cycles it too (roadmap 10.3).
                        ui.horizontal(|ui| {
                            ui.label("Typing echo");
                            egui::ComboBox::from_id_salt("tts_typing_echo")
                                .selected_text(s.tts_typing_echo.label())
                                .show_ui(ui, |ui| {
                                    for mode in cv_core::TypingEchoMode::ALL {
                                        ui.selectable_value(&mut s.tts_typing_echo, mode, mode.label());
                                    }
                                })
                                .response
                                .on_hover_text("Ctrl+Alt+Shift+K cycles it: off, characters, words, both.");
                        });
                        // Caret speech (ADR 0021).
                        ui.checkbox(&mut s.tts_caret_echo, "Speak caret moves").on_hover_text(
                            "Arrows, Home, End, Page Up and Page Down say the character, word or line at the caret \
                             in a text box. Not in windows run as administrator.",
                        );
                        // Mouse echo (ADR 0022). Ctrl+Alt+Shift+M cycles it too.
                        ui.horizontal(|ui| {
                            ui.label("Mouse echo");
                            egui::ComboBox::from_id_salt("tts_mouse_echo")
                                .selected_text(s.tts_mouse_echo.label())
                                .show_ui(ui, |ui| {
                                    for mode in cv_core::MouseEchoMode::ALL {
                                        ui.selectable_value(&mut s.tts_mouse_echo, mode, mode.label());
                                    }
                                })
                                .response
                                .on_hover_text(
                                    "Says the word, line or item under the pointer when it rests. \
                                     Ctrl+Alt+Shift+M cycles it: off, word, line.",
                                );
                        });
                        ui.add_enabled(
                            s.tts_mouse_echo != cv_core::MouseEchoMode::Off,
                            egui::Slider::new(
                                &mut s.tts_mouse_echo_delay_ms,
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
                                .selected_text(s.tts_read_unit.label())
                                .show_ui(ui, |ui| {
                                    for unit in cv_core::ReadUnit::ALL {
                                        ui.selectable_value(&mut s.tts_read_unit, unit, unit.label());
                                    }
                                })
                                .response
                                .on_hover_text(
                                    "What Ctrl+Alt+Shift+Right and Left move by in a document. \
                                     Ctrl+Alt+Shift+U cycles it: word, line, sentence, paragraph.",
                                );
                        });
                        // The view follows the voice while a document is read (ADR 0030, 0032).
                        ui.checkbox(&mut s.tts_read_follow, "Follow the word being read")
                            .on_hover_text(
                                "While a document is read aloud, the view moves with the voice, and the \
                                 document scrolls to the word when it is out of view. The document also \
                                 scrolls while the word is highlighted: to stop that, turn both off.",
                            );
                        // The mark on that word (ADR 0030).
                        ui.horizontal(|ui| {
                            ui.label("Highlight the word being read");
                            egui::ComboBox::from_id_salt("tts_read_highlight")
                                .selected_text(s.tts_read_highlight.label())
                                .show_ui(ui, |ui| {
                                    for style in cv_core::HighlightStyle::ALL {
                                        ui.selectable_value(&mut s.tts_read_highlight, style, style.label());
                                    }
                                })
                                .response
                                .on_hover_text("Marks the word in the magnified view while a document is read aloud.");
                        });
                        ui.add_enabled_ui(s.tts_read_highlight != cv_core::HighlightStyle::Off, |ui| {
                            ui.horizontal(|ui| {
                                ui.color_edit_button_srgb(&mut s.tts_read_highlight_colour);
                                ui.label("Highlight colour");
                            });
                        });
                        ui.add_enabled(
                            s.tts_read_highlight.has_thickness(),
                            egui::Slider::new(
                                &mut s.tts_read_highlight_thickness,
                                cv_core::HIGHLIGHT_THICKNESS_MIN..=cv_core::HIGHLIGHT_THICKNESS_MAX,
                            )
                            .text("Highlight thickness (px)"),
                        );
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(s.tts_enabled, |ui| {
                            if ui.button("Test voice").clicked() {
                                self.speech.say(cv_core::Utterance::new(cv_core::Kind::Test, TEST_SENTENCE));
                            }
                            if ui.button("Stop").clicked() {
                                // The reader before speech (ADR 0028).
                                let now = std::time::Instant::now();
                                self.reader.command(crate::platform::ReaderCommand::Silence, now);
                                self.speech.silence();
                            }
                        });
                    });
                }

                if s != before {
                    apply_changes(&mut self.state.write(), &before, &s);
                    // After the lock is released: the thread reads the fields again.
                    #[cfg(feature = "tts")]
                    if s.tts_enabled != before.tts_enabled
                        || s.tts_volume != before.tts_volume
                        || s.tts_rate_neutral != before.tts_rate_neutral
                        || s.tts_voice != before.tts_voice
                    {
                        self.speech.wake();
                    }
                    // The focus thread reads while speech or following focus is on, and runs the typing
                    // gate while typing echo or caret echo is on.
                    #[cfg(feature = "tts")]
                    if s.tts_enabled != before.tts_enabled
                        || s.follow_focus != before.follow_focus
                        || s.tts_typing_echo != before.tts_typing_echo
                        || s.tts_caret_echo != before.tts_caret_echo
                    {
                        self.key_flags.update(&self.state.read());
                        self.focus.wake();
                    }
                    // The hover thread polls only while mouse echo is on (ADR 0022). The delay is
                    // read on every poll, so it needs no wake.
                    #[cfg(feature = "tts")]
                    if s.tts_enabled != before.tts_enabled || s.tts_mouse_echo != before.tts_mouse_echo {
                        self.hover.wake();
                    }
                    // Turning speech off ends reading a document (ADR 0028). Turning following off gives
                    // the view back to the caret (ADR 0033); with the highlight off too, no word is
                    // looked up.
                    #[cfg(feature = "tts")]
                    if s.tts_enabled != before.tts_enabled
                        || s.tts_read_follow != before.tts_read_follow
                        || s.tts_read_highlight != before.tts_read_highlight
                    {
                        self.reader.wake();
                    }
                }
            });
        });
    }
}

/// Copies into `live` every field where `after` differs from `before`; other fields keep
/// whatever other threads wrote since `before` was taken. Then notes what is in use now as what the
/// toolbar's buttons go back to, because the panel's own controls don't (roadmap 15.3).
fn apply_changes(live: &mut AppState, before: &AppState, after: &AppState) {
    macro_rules! merge {
        ($($field:ident),+ $(,)?) => {
            $(if after.$field != before.$field { live.$field = after.$field; })+
        };
    }
    merge!(
        enabled,
        zoom,
        smooth_speed,
        interpolation,
        edge_threshold,
        sharpen_text,
        sharpen_strength,
        remove_fringes,
        redraw_text,
        display_mode,
        panel_size,
        panel_follows_monitor,
        color_filter,
        pointer_shape,
        pointer_size,
        pointer_outline,
        pointer_fill,
        pointer_outline_colour,
        tts_enabled,
        tts_volume,
        tts_rate_neutral,
        tts_verbosity,
        follow_focus,
        tts_typing_echo,
        tts_caret_echo,
        tts_mouse_echo,
        tts_mouse_echo_delay_ms,
        tts_read_unit,
        tts_read_follow,
        tts_read_highlight,
        tts_read_highlight_colour,
        tts_read_highlight_thickness,
        last_edge,
        last_filter,
        last_typing_echo,
        last_mouse_echo,
        last_zoom,
    );
    // Not `Copy`, so outside the macro.
    if after.tts_voice != before.tts_voice {
        live.tts_voice = after.tts_voice.clone();
    }
    live.note_last_used();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_field_is_copied() {
        let before = AppState::default();
        let after = AppState { zoom: 5.0, ..before.clone() };
        let mut live = before.clone();
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, after);
    }

    #[test]
    fn unchanged_fields_keep_the_live_value() {
        // The hotkey flipped `enabled` after the panel took its snapshot.
        let before = AppState::default();
        let after = AppState { zoom: 5.0, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert!(live.enabled);
        assert_eq!(live.zoom, 5.0);
    }

    #[test]
    fn several_fields_at_once() {
        let before = AppState::default();
        let after = AppState {
            enabled: true,
            tts_voice: Some(cv_core::VoiceId { engine: cv_core::Engine::Sapi, id: "v".into() }),
            display_mode: DisplayMode::Docked(Edge::Left),
            panel_size: 20,
            panel_follows_monitor: true,
            color_filter: ColorFilter::Inverted,
            interpolation: Interpolation::CleanEdge,
            edge_threshold: 0.4,
            tts_rate_neutral: 80,
            last_edge: Edge::Left,
            ..before.clone()
        };
        let mut live = before.clone();
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, after);
    }

    #[test]
    fn follow_focus_is_copied_and_leaves_other_live_fields_alone() {
        let before = AppState::default();
        let after = AppState { follow_focus: true, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_typing_echo_mode_is_copied() {
        let before = AppState::default();
        let after = AppState { tts_typing_echo: cv_core::TypingEchoMode::Off, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_caret_echo_setting_is_copied() {
        let before = AppState::default();
        let after = AppState { tts_caret_echo: false, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_mouse_echo_settings_are_copied() {
        let before = AppState::default();
        let after = AppState {
            tts_mouse_echo: cv_core::MouseEchoMode::Line,
            tts_mouse_echo_delay_ms: 800,
            last_mouse_echo: cv_core::MouseEchoMode::Line,
            ..before.clone()
        };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_reading_step_is_copied() {
        let before = AppState::default();
        let after = AppState { tts_read_unit: cv_core::ReadUnit::Paragraph, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_follow_reading_setting_is_copied() {
        let before = AppState::default();
        let after = AppState { tts_read_follow: false, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_highlight_settings_are_copied() {
        let before = AppState::default();
        let after = AppState {
            tts_read_highlight: cv_core::HighlightStyle::Block,
            tts_read_highlight_colour: [1, 2, 3],
            tts_read_highlight_thickness: 9,
            ..before.clone()
        };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn key_flags_follow_the_state() {
        use crate::platform::WantedKeys;
        use cv_core::TypingEchoMode;
        let flags = |s: AppState| KeyFlags::new(&s).get();
        let on = AppState { tts_enabled: true, ..AppState::default() };
        assert_eq!(flags(AppState { tts_enabled: false, ..on.clone() }), WantedKeys::default(), "speech off");
        assert_eq!(
            flags(AppState { tts_typing_echo: TypingEchoMode::Off, tts_caret_echo: true, ..on.clone() }),
            WantedKeys { chars: false, nav: true },
            "caret speech only: no character is translated"
        );
        assert_eq!(
            flags(AppState { tts_typing_echo: TypingEchoMode::Words, tts_caret_echo: false, ..on.clone() }),
            WantedKeys { chars: true, nav: true },
            "typing echo only: navigation keys still clear the word"
        );
        assert_eq!(
            flags(AppState { tts_typing_echo: TypingEchoMode::Off, tts_caret_echo: false, ..on.clone() }),
            WantedKeys::default()
        );
        let live = KeyFlags::new(&on);
        live.update(&AppState { tts_enabled: false, ..on });
        assert_eq!(live.get(), WantedKeys::default(), "update follows a change");
    }

    #[test]
    fn the_speech_detail_is_copied() {
        let before = AppState::default();
        let after = AppState { tts_verbosity: cv_core::Verbosity::Full, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_sharpening_settings_are_copied() {
        let before = AppState::default();
        let after = AppState { sharpen_text: true, sharpen_strength: 0.6, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_fringe_setting_is_copied() {
        let before = AppState::default();
        let after = AppState { remove_fringes: true, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_redrawn_text_setting_is_copied() {
        let before = AppState::default();
        let after = AppState { redraw_text: true, ..before.clone() };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn the_pointer_settings_are_copied() {
        let before = AppState::default();
        let after = AppState {
            pointer_shape: false,
            pointer_size: 4.0,
            pointer_outline: 5.5,
            pointer_fill: [1, 2, 3],
            pointer_outline_colour: [4, 5, 6],
            ..before.clone()
        };
        let mut live = AppState { enabled: true, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live, AppState { enabled: true, ..after });
    }

    #[test]
    fn one_pointer_setting_leaves_the_others_live() {
        let before = AppState::default();
        let after = AppState { pointer_outline: 7.0, ..before.clone() };
        let mut live = AppState { pointer_size: 3.0, ..before.clone() };
        apply_changes(&mut live, &before, &after);
        assert_eq!(live.pointer_outline, 7.0);
        assert_eq!(live.pointer_size, 3.0);
    }

    /// Roadmap 15.3: what the panel's own controls pick is what the toolbar's buttons go back to,
    /// also after it is switched off here.
    #[test]
    fn what_the_panel_picks_is_remembered() {
        let start = AppState::default();
        let picked = AppState {
            display_mode: DisplayMode::Docked(Edge::Right),
            color_filter: ColorFilter::Greyscale,
            tts_typing_echo: cv_core::TypingEchoMode::Words,
            tts_mouse_echo: cv_core::MouseEchoMode::Line,
            ..start.clone()
        };
        let mut live = start.clone();
        apply_changes(&mut live, &start, &picked);
        let before = live.clone();
        let off = AppState {
            display_mode: DisplayMode::Fullscreen,
            color_filter: ColorFilter::None,
            tts_typing_echo: cv_core::TypingEchoMode::Off,
            tts_mouse_echo: cv_core::MouseEchoMode::Off,
            ..before.clone()
        };
        apply_changes(&mut live, &before, &off);
        assert_eq!(live.color_filter, ColorFilter::None);
        assert_eq!(live.last_edge, Edge::Right);
        assert_eq!(live.last_filter, ColorFilter::Greyscale);
        assert_eq!(live.last_typing_echo, cv_core::TypingEchoMode::Words);
        assert_eq!(live.last_mouse_echo, cv_core::MouseEchoMode::Line);
    }

    /// A toolbar click on the panel's copy of the state reaches the live one whole.
    #[test]
    fn every_toolbar_click_is_copied() {
        use cv_core::toolbar::Tab;
        let before = AppState { zoom: 8.0, ..AppState::default() };
        for button in Tab::shown(true).iter().flat_map(|t| t.buttons(true)) {
            let mut after = before.clone();
            button.click(&mut after);
            let mut live = before.clone();
            apply_changes(&mut live, &before, &after);
            assert_eq!(live, after, "{button:?}");
        }
    }

    #[test]
    fn no_change_leaves_live_alone() {
        let before = AppState::default();
        let mut live = AppState { zoom: 7.0, enabled: true, ..before.clone() };
        let expected = live.clone();
        apply_changes(&mut live, &before, &before.clone());
        assert_eq!(live, expected);
    }
}
