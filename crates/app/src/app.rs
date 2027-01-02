use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use cv_core::toolbar::Autostart;
use cv_core::{AppState, CoreEvent, EventHub, ScreenRect, SharedState, picture::Trouble};
use eframe::egui;

use crate::toolbar::follow::{Follow, Seen};
#[cfg(feature = "tts")]
use crate::toolbar::say::Voice;
use crate::toolbar::{Around, Request, Toolbar, look};
use crate::window::{Fit, Place};

/// Filled with the egui context once the window exists. Threads that change state the panel
/// shows (the hotkey thread flips `enabled`) call `request_repaint()` on it afterwards.
pub type RepaintSlot = Arc<OnceLock<egui::Context>>;

/// What the hotkey thread and the render thread share with the toolbar.
#[derive(Debug, Default)]
pub struct Panel {
    /// `None` until the window exists, and again once eframe has ended.
    pub window: Mutex<Option<crate::platform::PanelWindow>>,
    /// The hotkey was pressed: the next frame with the toolbar in front moves the view there (ADR
    /// 0076).
    pub called: AtomicBool,
    /// The window has closed and the program is ending (ADR 0082).
    pub closing: AtomicBool,
    /// Why the magnifier is away, while it is (ADR 0080). Filled on the render thread; never saved.
    pub trouble: Mutex<Option<Trouble>>,
}

pub type PanelSlot = Arc<Panel>;

/// One line per binding that failed to register, for the toolbar. Filled once at startup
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
    toolbar: Toolbar,
    panel: PanelSlot,
    /// Where the toolbar says that the view should come to it (ADR 0076).
    events: Arc<EventHub>,
    follow: Follow,
    fit: Fit,
    /// The zoom factor of the last frame: egui measures the window before it takes a new one.
    zoom: f32,
    /// A Windows contrast theme is on. Read at the start and when the toolbar comes to the front.
    contrast_theme: bool,
    /// Read when Menu > Starting opens, and after each change (ADR 0082).
    autostart: Autostart,
    in_front: bool,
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
        panel: PanelSlot,
        events: Arc<EventHub>,
        hotkey_failures: HotkeyFailures,
        #[cfg(feature = "tts")] parts: SpeechParts,
    ) -> Self {
        // egui only repaints on input or an explicit request, so the panel does not poll.
        // Anything that changes displayed state from another thread must wake it via `repaint`.
        let _ = repaint.set(cc.egui_ctx.clone());
        look::install_font(&cc.egui_ctx, crate::platform::ui_font());
        *panel.window.lock().unwrap() = crate::platform::PanelWindow::of(cc);
        let zoom = state.read().toolbar_size.scale();
        cc.egui_ctx.options_mut(|o| {
            // Not `set_zoom_factor`: that comes after the first frame has measured the window.
            o.zoom_factor = zoom;
            // Ctrl with plus, minus and 0 would change it behind the setting's back.
            o.zoom_with_keyboard = false;
        });
        #[cfg(feature = "tts")]
        cc.egui_ctx.add_plugin(Voice::new(crate::toolbar::TITLE, events.clone(), state.clone()));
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
            toolbar: Toolbar::default(),
            panel,
            events,
            follow: Follow::default(),
            fit: Fit::default(),
            zoom,
            contrast_theme: crate::platform::contrast_theme_on(),
            autostart: Autostart::default(),
            in_front: false,
        }
    }
}

impl eframe::App for ClearViewApp {
    /// Also runs while the window is minimised, when `ui` does not.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !in_front(ctx) {
            // `ui` does not run while the window is minimised.
            self.in_front = false;
            #[cfg(feature = "tts")]
            ctx.with_plugin(Voice::left);
            let seen = Seen::away(Instant::now(), self.panel.called.swap(false, Ordering::Relaxed));
            self.show_focus(seen);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let in_front = in_front(ui.ctx());
        if in_front && !self.in_front {
            self.contrast_theme = crate::platform::contrast_theme_on();
        }
        self.in_front = in_front;

        // Draw against a local copy so no lock is held while egui runs. Only fields the toolbar
        // changed are written back, so a hotkey toggle of `enabled` is never overwritten.
        let mut s = self.state.read().clone();
        let before = s.clone();
        let colours = look::for_theme(ui.ctx().system_theme());
        look::apply(ui.ctx(), look::with_contrast(colours, s.toolbar_contrast.is_on(self.contrast_theme)));
        // Set once at startup by the hotkey thread; a lock failure just hides the lines.
        let failures = self.hotkey_failures.lock().map(|f| f.clone()).unwrap_or_default();
        #[cfg(feature = "tts")]
        let speech = self.speech.status();
        #[cfg(not(feature = "tts"))]
        let speech = cv_core::SpeechStatus::default();
        let trouble = self.panel.trouble.lock().ok().and_then(|t| *t);
        let around = Around { failures: &failures, trouble, speech: &speech, autostart: self.autostart };

        let mut asked = Vec::new();
        egui::CentralPanel::default().show(ui, |ui| asked = self.toolbar.show(ui, &mut s, &around));
        self.fit_window(ui.ctx(), self.toolbar.height());
        if in_front {
            let seen = self.seen(ui.ctx());
            self.show_focus(seen);
        }
        // Both show from the next frame on.
        ui.ctx().set_zoom_factor(s.toolbar_size.scale());
        if s.toolbar_contrast != before.toolbar_contrast {
            ui.ctx().request_repaint();
        }

        self.write_back(&before, &s);
        for request in asked {
            self.answer(ui.ctx(), request);
        }
    }
}

impl ClearViewApp {
    /// Makes the window fit what it shows (`Fit`). `content`: how tall that is.
    fn fit_window(&mut self, ctx: &egui::Context, content: f32) {
        let (width, info, scale) =
            ctx.input(|i| (i.content_rect().width(), i.viewport().clone(), i.pixels_per_point()));
        let zoom = ctx.zoom_factor();
        // In the first frame with a new zoom factor the window is still measured with the old one.
        let measured = std::mem::replace(&mut self.zoom, zoom) / zoom;
        if info.minimized == Some(true) || info.maximized == Some(true) {
            return;
        }
        let margins = ctx.global_style().spacing.window_margin.sum().y.max(16.0) + 2.0;
        let wanted = content + margins;
        let place = match info.outer_rect.zip(info.inner_rect) {
            Some((outer, inner)) => {
                let (outer, inner) = (outer * measured, inner * measured);
                let at = outer.center() * scale;
                let free = crate::platform::free_area_at(at.x as i32, at.y as i32).map(|free| {
                    let min = egui::pos2(free.left as f32, free.top as f32) / scale;
                    egui::Rect::from_min_size(min, egui::vec2(free.width as f32, free.height as f32) / scale)
                });
                Place { zoom, corner: outer.min, inner: inner.size(), frame: outer.size() - inner.size(), free }
            }
            // The first frame may not know yet where the window is.
            None => Place {
                zoom,
                corner: egui::Pos2::ZERO,
                inner: egui::vec2(width, wanted),
                frame: egui::Vec2::ZERO,
                free: None,
            },
        };
        let commands = self.fit.next(place, wanted);
        if !commands.is_empty() {
            // Its height may come after its width.
            ctx.request_repaint();
        }
        for command in commands {
            ctx.send_viewport_cmd(command);
        }
    }

    fn seen(&self, ctx: &egui::Context) -> Seen {
        let (key, mouse, scale, inner) = ctx.input(|i| {
            // The raw events, because the toolbar takes some keys out of the others.
            let any = |is: fn(&egui::Event) -> bool| i.raw.events.iter().any(is);
            (
                any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::AccessKitActionRequest(_))),
                any(|e| matches!(e, egui::Event::PointerButton { pressed: true, .. })),
                i.pixels_per_point(),
                i.viewport().inner_rect,
            )
        });
        let focus = self.toolbar.focused(ctx).zip(inner).map(|((id, rect), inner)| {
            let at = rect.translate(inner.min.to_vec2()) * scale;
            let at = ScreenRect {
                left: at.left().round() as i32,
                top: at.top().round() as i32,
                width: at.width().round() as u32,
                height: at.height().round() as u32,
            };
            (id, at)
        });
        let called = self.panel.called.swap(false, Ordering::Relaxed);
        #[cfg(feature = "tts")]
        if called {
            ctx.with_plugin(Voice::called);
        }
        Seen { now: Instant::now(), front: true, called, key, mouse, focus }
    }

    /// Moves the magnified view to the control with the keyboard focus, or gives it back.
    fn show_focus(&mut self, seen: Seen) {
        if let Some(rect) = self.follow.frame(seen) {
            self.events.publish(CoreEvent::ToolbarFocus { at: seen.now, rect });
        }
    }

    /// Writes the changed fields back and wakes the threads that read them.
    fn write_back(&mut self, before: &AppState, s: &AppState) {
        if s == before {
            return;
        }
        apply_changes(&mut self.state.write(), before, s);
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

    /// What the toolbar asked for, besides settings.
    fn show_autostart(&mut self, ctx: &egui::Context, now: Autostart) {
        self.autostart = now;
        ctx.request_repaint();
    }

    fn answer(&mut self, ctx: &egui::Context, request: Request) {
        #[cfg(feature = "tts")]
        if matches!(request, Request::TestVoice | Request::StopSpeech) {
            ctx.with_plugin(Voice::asked);
        }
        match request {
            Request::Minimise => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            Request::ReadAutostart => self.show_autostart(ctx, crate::platform::autostart()),
            Request::StartWithWindows(on) => self.show_autostart(ctx, crate::platform::set_autostart(on)),
            Request::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            #[cfg(feature = "tts")]
            Request::TestVoice => self.speech.say(cv_core::Utterance::new(cv_core::Kind::Test, TEST_SENTENCE)),
            #[cfg(feature = "tts")]
            Request::StopSpeech => {
                // The reader before speech (ADR 0028).
                self.reader.command(crate::platform::ReaderCommand::Silence, Instant::now());
                self.speech.silence();
            }
            #[cfg(feature = "tts")]
            Request::RefreshVoices => self.speech.refresh_voices(),
            #[cfg(not(feature = "tts"))]
            Request::TestVoice | Request::StopSpeech | Request::RefreshVoices => {}
        }
    }
}

/// Whether the toolbar has the keyboard.
fn in_front(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().focused == Some(true) && i.viewport().minimized != Some(true))
}

/// Copies into `live` every field where `after` differs from `before`; other fields keep
/// whatever other threads wrote since `before` was taken. Then notes what is in use now as what the
/// toolbar's buttons go back to, because the settings under them don't (roadmap 15.3).
pub(crate) fn apply_changes(live: &mut AppState, before: &AppState, after: &AppState) {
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
        start_magnified,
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
        toolbar_size,
        toolbar_contrast,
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
    use cv_core::{ColorFilter, DisplayMode, Edge, Interpolation};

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
    fn the_toolbars_size_and_contrast_are_copied() {
        let before = AppState::default();
        let size = AppState { toolbar_size: cv_core::ToolbarSize::Large, ..before.clone() };
        let contrast = AppState { toolbar_contrast: cv_core::ToolbarContrast::On, ..before.clone() };
        for after in [size, contrast] {
            let mut live = AppState { enabled: true, ..before.clone() };
            apply_changes(&mut live, &before, &after);
            assert_eq!(live, AppState { enabled: true, ..after });
        }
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

    /// Roadmap 15.3: what the settings pick is what the toolbar's buttons go back to,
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

    /// A toolbar click on its copy of the state reaches the live one whole.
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
