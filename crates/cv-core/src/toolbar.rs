//! The toolbar's rules (roadmap 15.3): which tabs and buttons show, what a click does to the
//! `AppState`, what each button says, and the values a second click goes back to.
//!
//! Pure: the toolbar draws a [`Button`] and calls [`Button::click`] on the copy of the state it
//! drew. Menu, the zoom box and the settings
//! areas are the toolbar's own; they change `AppState` fields directly.

use crate::{
    AppState, ColorFilter, DisplayMode, Edge, MouseEchoMode, TypingEchoMode, ZOOM_MAX, ZOOM_MIN,
};

/// Used when there is no value to go back to: nothing was used yet, or the saved one makes no sense.
pub(crate) const FIRST_EDGE: Edge = Edge::Top;
pub(crate) const FIRST_FILTER: ColorFilter = ColorFilter::Inverted;
pub(crate) const FIRST_ZOOM: f32 = 2.0;

/// What a button that [can't be used](Button::usable) says under its name.
pub const NEEDS_SPEECH: &str = "Speech off";

/// A tab of the toolbar. There is no Tools tab until there is a tool to put in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Magnifier,
    Reader,
}

impl Tab {
    /// The tabs to show, in order. `speech`: the program was built with speech (the `tts` feature,
    /// which cv-core does not know), not whether speech is switched on.
    pub fn shown(speech: bool) -> &'static [Tab] {
        if speech { &[Self::Magnifier, Self::Reader] } else { &[Self::Magnifier] }
    }

    /// The tab's text, which is also its name for a screen reader.
    pub fn label(self) -> &'static str {
        match self {
            Self::Magnifier => "Magnifier",
            Self::Reader => "Reader",
        }
    }

    /// The buttons to show on this tab, in order. `speech` as in [`shown`](Self::shown). The zoom box
    /// is no [`Button`]; it goes with [`Button::Zoom1x`].
    pub fn buttons(self, speech: bool) -> &'static [Button] {
        use Button::*;
        match self {
            // Keyboard focus is read by the focus thread, which is built with speech.
            Self::Magnifier if speech => &[Magnifier, Zoom1x, Window, Colour, Pointer, Focus],
            Self::Magnifier => &[Magnifier, Zoom1x, Window, Colour, Pointer],
            Self::Reader if speech => &[Speech, TypingEcho, MouseEcho, Caret, Reading],
            Self::Reader => &[],
        }
    }
}

/// A button that switches something with a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    /// The magnifier on and off.
    Magnifier,
    /// Zoom 1x, and back to the zoom it replaced.
    Zoom1x,
    /// Full screen, and docked at the last edge.
    Window,
    /// No colour filter, and the last one used.
    Colour,
    /// The real pointer shape, and the circle.
    Pointer,
    /// The view follows keyboard focus.
    Focus,
    /// Speech on and off.
    Speech,
    /// Typing echo off, and the last mode used.
    TypingEcho,
    /// Mouse echo off, and the last mode used.
    MouseEcho,
    /// Caret moves are spoken.
    Caret,
    /// The view follows the word being read.
    Reading,
}

impl Button {
    /// Does what a click on the button does. The Reader buttons change their own setting whether
    /// speech is on or off.
    pub fn click(self, state: &mut AppState) {
        // First, so that what is switched off here is what the next click brings back.
        state.note_last_used();
        match self {
            Self::Magnifier => state.enabled = !state.enabled,
            Self::Zoom1x if is_1x(state.zoom) => state.zoom = state.last_zoom,
            Self::Zoom1x => {
                state.last_zoom = state.zoom;
                state.zoom = ZOOM_MIN;
            }
            Self::Window => {
                state.display_mode = match state.display_mode {
                    DisplayMode::Fullscreen => DisplayMode::Docked(state.last_edge),
                    DisplayMode::Docked(_) => DisplayMode::Fullscreen,
                }
            }
            Self::Colour => {
                state.color_filter = match state.color_filter {
                    ColorFilter::None => state.last_filter,
                    _ => ColorFilter::None,
                }
            }
            Self::Pointer => state.pointer_shape = !state.pointer_shape,
            Self::Focus => state.follow_focus = !state.follow_focus,
            Self::Speech => state.tts_enabled = !state.tts_enabled,
            Self::TypingEcho => {
                state.tts_typing_echo = match state.tts_typing_echo {
                    TypingEchoMode::Off => state.last_typing_echo,
                    _ => TypingEchoMode::Off,
                }
            }
            Self::MouseEcho => {
                state.tts_mouse_echo = match state.tts_mouse_echo {
                    MouseEchoMode::Off => state.last_mouse_echo,
                    _ => MouseEchoMode::Off,
                }
            }
            Self::Caret => state.tts_caret_echo = !state.tts_caret_echo,
            Self::Reading => state.tts_read_follow = !state.tts_read_follow,
        }
    }

    /// Whether the button is on, to draw it pressed and to tell a screen reader. `None` for Window
    /// and Pointer, which switch between two things of which neither is "off": their
    /// [`name`](Self::name) says which one it is. The Reader buttons give their own setting, also
    /// while speech is off: the toolbar shows them as off then, see [`usable`](Self::usable).
    pub fn is_on(self, state: &AppState) -> Option<bool> {
        match self {
            Self::Magnifier => Some(state.enabled),
            Self::Zoom1x => Some(is_1x(state.zoom)),
            Self::Window | Self::Pointer => None,
            Self::Colour => Some(state.color_filter != ColorFilter::None),
            Self::Focus => Some(state.follow_focus),
            Self::Speech => Some(state.tts_enabled),
            Self::TypingEcho => Some(state.tts_typing_echo != TypingEchoMode::Off),
            Self::MouseEcho => Some(state.tts_mouse_echo != MouseEchoMode::Off),
            Self::Caret => Some(state.tts_caret_echo),
            Self::Reading => Some(state.tts_read_follow),
        }
    }

    /// Whether the button can be used now: with speech off, the other Reader buttons do nothing (ADR
    /// 0074). They show [`NEEDS_SPEECH`] in place of their own setting then, which is kept (ADR 0079).
    pub fn usable(self, state: &AppState) -> bool {
        match self {
            Self::TypingEcho | Self::MouseEcho | Self::Caret | Self::Reading => state.tts_enabled,
            _ => true,
        }
    }

    /// Whether the button has an arrow that opens its settings.
    pub fn has_settings(self) -> bool {
        match self {
            Self::Window | Self::Colour | Self::Pointer => true,
            Self::Speech | Self::TypingEcho | Self::MouseEcho | Self::Reading => true,
            Self::Magnifier | Self::Zoom1x | Self::Focus | Self::Caret => false,
        }
    }

    /// The text on the button.
    pub fn label(self) -> &'static str {
        match self {
            Self::Magnifier => "Magnifier",
            Self::Zoom1x => "1x",
            Self::Window => "Window",
            Self::Colour => "Colour",
            Self::Pointer => "Pointer",
            Self::Focus => "Focus",
            Self::Speech => "Speech",
            Self::TypingEcho => "Typing echo",
            Self::MouseEcho => "Mouse echo",
            Self::Caret => "Text cursor",
            Self::Reading => "Follow word",
        }
    }

    /// What the button is set to, for the line under its label: "On", "Docked top", "Inverted".
    pub fn setting(self, state: &AppState) -> &'static str {
        match self {
            Self::Window => state.display_mode.label(),
            Self::Pointer if state.pointer_shape => "Real shape",
            Self::Pointer => "Circle",
            Self::Colour => state.color_filter.label(),
            Self::TypingEcho => state.tts_typing_echo.label(),
            Self::MouseEcho => state.tts_mouse_echo.label(),
            _ if self.is_on(state) == Some(true) => "On",
            _ => "Off",
        }
    }

    /// [`setting`](Self::setting) as it fits on the button. Colour's and Typing echo's longest ones are cut short.
    pub fn short_setting(self, state: &AppState) -> &'static str {
        match self {
            Self::Colour if state.color_filter == ColorFilter::GreyscaleInverted => "Grey inverted",
            Self::TypingEcho if state.tts_typing_echo == TypingEchoMode::Both => "Both",
            _ => self.setting(state),
        }
    }

    /// The button's name for a screen reader. It holds the [`label`](Self::label), so that speech
    /// input finds the button by the text on it. Window and Pointer have no on or off to report, so
    /// their name says what they are set to.
    pub fn name(self, state: &AppState) -> String {
        match self {
            Self::Zoom1x => "Zoom 1x".into(),
            Self::Window | Self::Pointer => {
                format!("{}, {}", self.label(), self.setting(state).to_lowercase())
            }
            Self::Focus => "Follow keyboard focus".into(),
            Self::Caret => "Speak text cursor moves".into(),
            Self::Magnifier | Self::Colour | Self::Speech | Self::TypingEcho | Self::MouseEcho | Self::Reading => {
                self.label().into()
            }
        }
    }

    /// The heading of the button's settings: "Colour settings".
    pub fn settings_title(self) -> String {
        format!("{} settings", self.label())
    }

    /// The arrow's name for a screen reader: "Colour settings, open". The name says it because the
    /// AccessKit version in use tells Windows no expanded or collapsed state.
    pub fn arrow_name(self, open: bool) -> String {
        format!("{}, {}", self.settings_title(), if open { "open" } else { "closed" })
    }
}

/// Whether Windows starts Clearview when the user signs in (ADR 0082). Kept by Windows, not in our
/// settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Autostart {
    #[default]
    Off,
    On,
    /// On, but off in Windows' own list of startup apps, which wins.
    SwitchedOffInWindows,
    /// Asked for, and off: Windows takes no command as long as the exe's path.
    PathTooLong,
    /// Windows did not let it be changed.
    Refused,
}

impl Autostart {
    pub fn is_on(self) -> bool {
        matches!(self, Self::On | Self::SwitchedOffInWindows)
    }

    /// Why it does not do what was asked.
    pub fn problem(self) -> Option<&'static str> {
        match self {
            Self::Off | Self::On => None,
            Self::SwitchedOffInWindows => {
                Some("Switched off in Windows. Switch it on in Windows Settings, under Apps, Startup.")
            }
            Self::PathTooLong => Some("Not possible: the path of the folder Clearview is in is too long."),
            Self::Refused => Some("Windows did not allow the change."),
        }
    }
}

impl AppState {
    /// Every setting as it is in `other`, except what a person needs to go on seeing the screen: the
    /// magnifier on or off, the zoom, the colour filter, and the toolbar's size and contrast (ADR 0079).
    /// With the default state it is a reset, and with the state from before that it undoes it.
    pub fn take_settings_of(&mut self, other: AppState) {
        *self = AppState {
            enabled: self.enabled,
            zoom: self.zoom,
            last_zoom: self.last_zoom,
            color_filter: self.color_filter,
            last_filter: self.last_filter,
            toolbar_size: self.toolbar_size,
            toolbar_contrast: self.toolbar_contrast,
            ..other
        };
        self.note_last_used();
    }

    /// Notes the docked edge, colour filter and echo modes in use as the ones the toolbar goes back
    /// to, and repairs a remembered value there is no going back to, such as Off.
    ///
    /// [`apply`](Self::apply), [`sanitize`](Self::sanitize) and [`Button::click`] call it. Code that
    /// writes these settings any other way calls it afterwards. `last_zoom` is only repaired: it is
    /// the zoom that the 1x button replaced, not the last one passed on the way down to 1x.
    pub fn note_last_used(&mut self) {
        if let DisplayMode::Docked(edge) = self.display_mode {
            self.last_edge = edge;
        }
        if self.color_filter != ColorFilter::None {
            self.last_filter = self.color_filter;
        } else if self.last_filter == ColorFilter::None {
            self.last_filter = FIRST_FILTER;
        }
        if self.tts_typing_echo != TypingEchoMode::Off {
            self.last_typing_echo = self.tts_typing_echo;
        } else if self.last_typing_echo == TypingEchoMode::Off {
            self.last_typing_echo = TypingEchoMode::default();
        }
        if self.tts_mouse_echo != MouseEchoMode::Off {
            self.last_mouse_echo = self.tts_mouse_echo;
        } else if self.last_mouse_echo == MouseEchoMode::Off {
            self.last_mouse_echo = MouseEchoMode::default();
        }
        if !self.last_zoom.is_finite() || is_1x(self.last_zoom) {
            self.last_zoom = FIRST_ZOOM;
        }
        self.last_zoom = self.last_zoom.min(ZOOM_MAX);
    }
}

/// Whether a zoom shows as 1x on the 0.1 grid of the zoom controls.
fn is_1x(zoom: f32) -> bool {
    zoom < ZOOM_MIN + 0.05
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;

    const EDGES: [Edge; 4] = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];
    const FILTERS: [ColorFilter; 3] =
        [ColorFilter::Inverted, ColorFilter::Greyscale, ColorFilter::GreyscaleInverted];

    fn all_buttons() -> Vec<Button> {
        Tab::shown(true).iter().flat_map(|t| t.buttons(true)).copied().collect()
    }

    fn load(json: &str) -> AppState {
        let mut s: AppState = serde_json::from_str(json).unwrap();
        s.sanitize();
        s
    }

    fn clicked(button: Button, state: &AppState) -> AppState {
        let mut s = state.clone();
        button.click(&mut s);
        s
    }

    #[test]
    fn tabs_and_buttons_with_speech_built_in() {
        use Button::*;
        assert_eq!(Tab::shown(true), [Tab::Magnifier, Tab::Reader]);
        assert_eq!(Tab::Magnifier.buttons(true), [Magnifier, Zoom1x, Window, Colour, Pointer, Focus]);
        assert_eq!(Tab::Reader.buttons(true), [Speech, TypingEcho, MouseEcho, Caret, Reading]);
    }

    #[test]
    fn without_speech_there_is_no_reader_tab_and_no_focus_button() {
        assert_eq!(Tab::shown(false), [Tab::Magnifier]);
        assert!(!Tab::Magnifier.buttons(false).contains(&Button::Focus));
        assert_eq!(Tab::Magnifier.buttons(false).len(), 5);
        assert!(Tab::Reader.buttons(false).is_empty());
    }

    #[test]
    fn no_tab_that_shows_is_empty() {
        for speech in [false, true] {
            for tab in Tab::shown(speech) {
                assert!(!tab.buttons(speech).is_empty(), "{tab:?} speech {speech}");
            }
        }
    }

    /// No click is dead, and a second one undoes it, from the defaults and from a state with
    /// everything the other way round.
    #[test]
    fn two_clicks_go_back_to_where_it_was() {
        let mut other = AppState {
            enabled: true,
            zoom: 7.5,
            display_mode: DisplayMode::Docked(Edge::Right),
            color_filter: ColorFilter::Greyscale,
            pointer_shape: false,
            follow_focus: true,
            tts_enabled: false,
            tts_typing_echo: TypingEchoMode::Both,
            tts_caret_echo: false,
            tts_mouse_echo: MouseEchoMode::Line,
            tts_read_follow: false,
            ..AppState::default()
        };
        other.note_last_used();
        for start in [AppState::default(), other] {
            for button in all_buttons() {
                let once = clicked(button, &start);
                assert_ne!(once, start, "{button:?}");
                let twice = clicked(button, &once);
                // The zoom to go back to is new after the first click on 1x.
                assert_eq!(twice, AppState { last_zoom: twice.last_zoom, ..start.clone() }, "{button:?}");
            }
        }
    }

    #[test]
    fn a_click_changes_only_its_own_setting() {
        let d = AppState::default();
        let expect = |button, want: AppState| assert_eq!(clicked(button, &d), want, "{button:?}");
        expect(Button::Magnifier, AppState { enabled: true, ..d.clone() });
        expect(Button::Zoom1x, AppState { zoom: 1.0, ..d.clone() });
        expect(Button::Window, AppState { display_mode: DisplayMode::Docked(Edge::Top), ..d.clone() });
        expect(Button::Colour, AppState { color_filter: ColorFilter::Inverted, ..d.clone() });
        expect(Button::Pointer, AppState { pointer_shape: false, ..d.clone() });
        expect(Button::Focus, AppState { follow_focus: true, ..d.clone() });
        expect(Button::Speech, AppState { tts_enabled: false, ..d.clone() });
        expect(Button::TypingEcho, AppState { tts_typing_echo: TypingEchoMode::Off, ..d.clone() });
        expect(Button::MouseEcho, AppState { tts_mouse_echo: MouseEchoMode::Off, ..d.clone() });
        expect(Button::Caret, AppState { tts_caret_echo: false, ..d.clone() });
        expect(Button::Reading, AppState { tts_read_follow: false, ..d.clone() });
    }

    /// Every value comes back, also when it was set without a click and never noted.
    #[test]
    fn off_and_on_again_brings_back_the_same_value() {
        for edge in EDGES {
            let s = AppState { display_mode: DisplayMode::Docked(edge), ..AppState::default() };
            let off = clicked(Button::Window, &s);
            assert_eq!(off.display_mode, DisplayMode::Fullscreen);
            assert_eq!(clicked(Button::Window, &off).display_mode, DisplayMode::Docked(edge));
        }
        for filter in FILTERS {
            let s = AppState { color_filter: filter, ..AppState::default() };
            let off = clicked(Button::Colour, &s);
            assert_eq!(off.color_filter, ColorFilter::None);
            assert_eq!(clicked(Button::Colour, &off).color_filter, filter);
        }
        for mode in TypingEchoMode::ALL.into_iter().filter(|m| *m != TypingEchoMode::Off) {
            let s = AppState { tts_typing_echo: mode, ..AppState::default() };
            let off = clicked(Button::TypingEcho, &s);
            assert_eq!(off.tts_typing_echo, TypingEchoMode::Off);
            assert_eq!(clicked(Button::TypingEcho, &off).tts_typing_echo, mode);
        }
        for mode in MouseEchoMode::ALL.into_iter().filter(|m| *m != MouseEchoMode::Off) {
            let s = AppState { tts_mouse_echo: mode, ..AppState::default() };
            let off = clicked(Button::MouseEcho, &s);
            assert_eq!(off.tts_mouse_echo, MouseEchoMode::Off);
            assert_eq!(clicked(Button::MouseEcho, &off).tts_mouse_echo, mode);
        }
    }

    #[test]
    fn the_button_says_the_setting_except_where_it_is_too_long_or_unclear() {
        for (filter, short) in [
            (ColorFilter::None, "None"),
            (ColorFilter::Inverted, "Inverted"),
            (ColorFilter::Greyscale, "Greyscale"),
            (ColorFilter::GreyscaleInverted, "Grey inverted"),
        ] {
            let s = AppState { color_filter: filter, ..AppState::default() };
            assert_eq!(Button::Colour.short_setting(&s), short);
            assert_eq!(Button::Colour.setting(&s), filter.label());
        }
        for mode in TypingEchoMode::ALL {
            let s = AppState { tts_typing_echo: mode, ..AppState::default() };
            let short = if mode == TypingEchoMode::Both { "Both" } else { mode.label() };
            assert_eq!(Button::TypingEcho.short_setting(&s), short);
        }
        let s = AppState::default();
        for b in all_buttons() {
            assert_eq!(b.short_setting(&s), b.setting(&s), "{b:?}");
        }
    }

    #[test]
    fn only_the_other_reader_buttons_need_speech() {
        let off = AppState { tts_enabled: false, ..AppState::default() };
        for b in all_buttons() {
            assert!(b.usable(&AppState::default()), "{b:?}");
            let needs = Tab::Reader.buttons(true).contains(&b) && b != Button::Speech;
            assert_eq!(b.usable(&off), !needs, "{b:?}");
        }
    }

    /// Every setting is another one than the default, so that one that is forgotten shows.
    #[test]
    fn a_reset_keeps_only_what_the_screen_is_seen_with_and_can_be_undone() {
        use crate::{HighlightStyle, Interpolation, ReadUnit, ToolbarContrast, ToolbarSize, Verbosity};
        let mut mine = AppState {
            enabled: true,
            zoom: 14.0,
            smooth_speed: 0.5,
            interpolation: Interpolation::Sharp,
            edge_threshold: 0.9,
            sharpen_text: true,
            sharpen_strength: 0.9,
            remove_fringes: true,
            redraw_text: true,
            display_mode: DisplayMode::Docked(Edge::Left),
            panel_size: 75,
            panel_follows_monitor: true,
            color_filter: ColorFilter::Greyscale,
            pointer_shape: false,
            pointer_size: 6.0,
            pointer_outline: 8.0,
            pointer_fill: [1, 2, 3],
            pointer_outline_colour: [4, 5, 6],
            tts_enabled: false,
            tts_volume: 7,
            tts_rate_neutral: 93,
            tts_voice: Some(crate::VoiceId { engine: crate::Engine::Sapi, id: "v".into() }),
            tts_verbosity: Verbosity::Full,
            follow_focus: true,
            start_magnified: true,
            tts_typing_echo: TypingEchoMode::Both,
            tts_caret_echo: false,
            tts_mouse_echo: MouseEchoMode::Line,
            tts_mouse_echo_delay_ms: 900,
            tts_read_unit: ReadUnit::Paragraph,
            tts_read_follow: false,
            tts_read_highlight: HighlightStyle::Block,
            tts_read_highlight_colour: [7, 8, 9],
            tts_read_highlight_thickness: 9,
            last_zoom: 5.0,
            toolbar_size: ToolbarSize::Largest,
            toolbar_contrast: ToolbarContrast::On,
            ..AppState::default()
        };
        mine.note_last_used();
        let fields = |s: &AppState| serde_json::to_value(s).unwrap().as_object().unwrap().clone();
        let d = fields(&AppState::default());
        for (name, value) in fields(&mine) {
            assert_ne!(Some(&value), d.get(&name), "{name}: the test needs another value than the default");
        }

        let mut s = mine.clone();
        s.take_settings_of(AppState::default());
        assert!(s.enabled, "the magnifier stays on");
        let kept: Vec<_> = fields(&s).into_iter().filter(|(name, v)| d.get(name) != Some(v)).map(|(name, _)| name).collect();
        let mut want = ["zoom", "last_zoom", "color_filter", "last_filter", "toolbar_size", "toolbar_contrast"];
        want.sort_unstable();
        let mut kept: Vec<_> = kept.iter().map(String::as_str).collect();
        kept.sort_unstable();
        assert_eq!(kept, want);

        // The zoom that was changed since stays as it is now.
        s.zoom = 3.0;
        s.take_settings_of(mine.clone());
        assert_eq!(s, AppState { zoom: 3.0, ..mine });
    }

    #[test]
    fn what_was_off_comes_back_after_a_restart() {
        let mut s = AppState {
            zoom: 8.0,
            display_mode: DisplayMode::Docked(Edge::Left),
            color_filter: ColorFilter::Greyscale,
            tts_typing_echo: TypingEchoMode::Words,
            tts_mouse_echo: MouseEchoMode::Line,
            ..AppState::default()
        };
        let buttons =
            [Button::Zoom1x, Button::Window, Button::Colour, Button::TypingEcho, Button::MouseEcho];
        for b in buttons {
            b.click(&mut s);
        }
        let mut s = load(&serde_json::to_string(&s).unwrap());
        assert_eq!((s.zoom, s.display_mode), (1.0, DisplayMode::Fullscreen));
        for b in buttons {
            b.click(&mut s);
        }
        assert_eq!(s.zoom, 8.0);
        assert_eq!(s.display_mode, DisplayMode::Docked(Edge::Left));
        assert_eq!(s.color_filter, ColorFilter::Greyscale);
        assert_eq!(s.tts_typing_echo, TypingEchoMode::Words);
        assert_eq!(s.tts_mouse_echo, MouseEchoMode::Line);
    }

    #[test]
    fn zoom_1x_goes_back_to_the_zoom_it_replaced() {
        let mut s = AppState { zoom: 8.0, ..AppState::default() };
        Button::Zoom1x.click(&mut s);
        assert_eq!(s.zoom, 1.0);
        // Moved by hand in between and back down to 1x: the zooms on the way are not remembered.
        s.apply(Action::ZoomIn);
        s.apply(Action::ZoomOut);
        assert_eq!(s.zoom, 1.0);
        Button::Zoom1x.click(&mut s);
        assert_eq!(s.zoom, 8.0);
    }

    #[test]
    fn zoom_1x_with_nothing_to_go_back_to_gives_2x() {
        let mut s = load(r#"{"zoom": 1.0}"#);
        Button::Zoom1x.click(&mut s);
        assert_eq!(s.zoom, 2.0);
        assert_eq!(FIRST_ZOOM, AppState::default().zoom);
    }

    /// A zoom that shows as 1.0 counts as 1x, so a click there is not dead.
    #[test]
    fn zoom_1x_is_on_when_the_zoom_shows_as_1x() {
        for (zoom, on) in [(1.0, true), (1.04, true), (1.1, false), (20.0, false)] {
            let s = AppState { zoom, ..AppState::default() };
            assert_eq!(Button::Zoom1x.is_on(&s), Some(on), "{zoom}");
        }
        let s = AppState { zoom: 1.04, last_zoom: 6.0, ..AppState::default() };
        assert_eq!(clicked(Button::Zoom1x, &s).zoom, 6.0);
    }

    /// What `apply` leaves behind is what a click brings back.
    #[test]
    fn the_cycle_hotkeys_are_remembered() {
        let mut s = AppState::default();
        s.apply(Action::CycleTypingEcho);
        assert_eq!((s.tts_typing_echo, s.last_typing_echo), (TypingEchoMode::Words, TypingEchoMode::Words));
        s.apply(Action::CycleTypingEcho);
        s.apply(Action::CycleTypingEcho);
        assert_eq!((s.tts_typing_echo, s.last_typing_echo), (TypingEchoMode::Off, TypingEchoMode::Both));
        s.apply(Action::CycleMouseEcho);
        s.apply(Action::CycleMouseEcho);
        assert_eq!((s.tts_mouse_echo, s.last_mouse_echo), (MouseEchoMode::Off, MouseEchoMode::Line));
    }

    #[test]
    fn a_file_from_before_the_toolbar_takes_what_it_has_in_use() {
        let s = load(
            r#"{"display_mode": {"Docked": "Left"}, "color_filter": "Greyscale",
                "tts_typing_echo": "Words", "tts_mouse_echo": "Line"}"#,
        );
        assert_eq!(s.last_edge, Edge::Left);
        assert_eq!(s.last_filter, ColorFilter::Greyscale);
        assert_eq!(s.last_typing_echo, TypingEchoMode::Words);
        assert_eq!(s.last_mouse_echo, MouseEchoMode::Line);

        let s = load(r#"{"tts_typing_echo": "Off", "tts_mouse_echo": "Off"}"#);
        assert_eq!(s.last_edge, Edge::Top);
        assert_eq!(s.last_filter, ColorFilter::Inverted);
        assert_eq!(s.last_typing_echo, TypingEchoMode::Characters);
        assert_eq!(s.last_mouse_echo, MouseEchoMode::Word);
        assert_eq!(s.last_zoom, 2.0);
    }

    #[test]
    fn sanitize_repairs_the_remembered_values() {
        let s = load(
            r#"{"tts_typing_echo": "Off", "tts_mouse_echo": "Off", "last_filter": "None",
                "last_typing_echo": "Off", "last_mouse_echo": "Off", "last_zoom": 0.3}"#,
        );
        assert_eq!(s.last_filter, ColorFilter::Inverted);
        assert_eq!(s.last_typing_echo, TypingEchoMode::Characters);
        assert_eq!(s.last_mouse_echo, MouseEchoMode::Word);
        assert_eq!(s.last_zoom, 2.0);

        for (bad, good) in [(f32::NAN, 2.0), (f32::INFINITY, 2.0), (1.0, 2.0), (99.0, ZOOM_MAX), (6.5, 6.5)] {
            let mut s = AppState { last_zoom: bad, ..AppState::default() };
            s.sanitize();
            assert_eq!(s.last_zoom, good, "{bad}");
        }
    }

    /// A remembered value that differs from the one in use is wrong: the one in use wins.
    #[test]
    fn what_is_in_use_wins_over_what_was_remembered() {
        let s = load(r#"{"color_filter": "Greyscale", "last_filter": "Inverted"}"#);
        assert_eq!(s.last_filter, ColorFilter::Greyscale);
    }

    #[test]
    fn noting_twice_changes_nothing_more() {
        let mut s = AppState { color_filter: ColorFilter::Greyscale, ..AppState::default() };
        s.note_last_used();
        let once = s.clone();
        s.note_last_used();
        assert_eq!(s, once);
        let mut d = AppState::default();
        d.note_last_used();
        assert_eq!(d, AppState::default());
    }

    #[test]
    fn on_or_off_follows_the_setting() {
        let d = AppState::default();
        for button in all_buttons() {
            match button.is_on(&d) {
                Some(on) => assert_eq!(button.is_on(&clicked(button, &d)), Some(!on), "{button:?}"),
                None => assert!(matches!(button, Button::Window | Button::Pointer), "{button:?}"),
            }
        }
        // The setting, not whether it can be heard.
        let off = AppState { tts_enabled: false, ..d };
        assert_eq!(Button::TypingEcho.is_on(&off), Some(true));
    }

    #[test]
    fn the_setting_under_the_label() {
        let mut s = AppState { display_mode: DisplayMode::Docked(Edge::Left), ..AppState::default() };
        assert_eq!(Button::Magnifier.setting(&s), "Off");
        assert_eq!(Button::Window.setting(&s), "Docked left");
        assert_eq!(Button::Colour.setting(&s), "None");
        assert_eq!(Button::Pointer.setting(&s), "Real shape");
        assert_eq!(Button::TypingEcho.setting(&s), "Characters");
        assert_eq!(Button::MouseEcho.setting(&s), "Word");
        assert_eq!(Button::Speech.setting(&s), "On");
        s.pointer_shape = false;
        s.display_mode = DisplayMode::Fullscreen;
        s.color_filter = ColorFilter::GreyscaleInverted;
        assert_eq!(Button::Pointer.setting(&s), "Circle");
        assert_eq!(Button::Window.setting(&s), "Full screen");
        assert_eq!(Button::Colour.setting(&s), "Greyscale inverted");
    }

    #[test]
    fn names_for_screen_readers() {
        let s = AppState { display_mode: DisplayMode::Docked(Edge::Top), ..AppState::default() };
        assert_eq!(Button::Window.name(&s), "Window, docked top");
        assert_eq!(Button::Pointer.name(&s), "Pointer, real shape");
        assert_eq!(Button::Colour.name(&s), "Colour");
        assert_eq!(Button::Zoom1x.name(&s), "Zoom 1x");
        assert_eq!(Button::Colour.settings_title(), "Colour settings");
        assert_eq!(Button::Colour.arrow_name(true), "Colour settings, open");
        assert_eq!(Button::TypingEcho.arrow_name(false), "Typing echo settings, closed");
    }

    /// Speech input finds a button by the text on it, and no two buttons share a name.
    #[test]
    fn every_name_holds_its_label_and_is_its_own() {
        let s = AppState::default();
        let mut names: Vec<String> = all_buttons().iter().map(|b| b.name(&s)).collect();
        for (button, name) in all_buttons().iter().zip(&names) {
            assert!(name.to_lowercase().contains(&button.label().to_lowercase()), "{name}");
        }
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all_buttons().len());
    }

    /// A name that changes with a click would be read as another button, so only the two with no on
    /// or off to report do that.
    #[test]
    fn a_name_changes_only_when_there_is_no_on_or_off() {
        let d = AppState::default();
        for button in all_buttons() {
            let same = button.name(&d) == button.name(&clicked(button, &d));
            assert_eq!(same, button.is_on(&d).is_some(), "{button:?}");
        }
    }

    #[test]
    fn plain_buttons_have_no_settings() {
        let plain: Vec<Button> = all_buttons().into_iter().filter(|b| !b.has_settings()).collect();
        assert_eq!(plain, [Button::Magnifier, Button::Zoom1x, Button::Focus, Button::Caret]);
    }
}
