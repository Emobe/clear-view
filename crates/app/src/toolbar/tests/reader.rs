//! The Reader tab: roadmap 17.1 to 17.3.

use cv_core::toolbar::Button;

use super::*;

const SPEECH: Area = Area::Settings(Button::Speech);

/// On the Reader tab, in a window that has room for everything.
fn reader(s: AppState) -> Harness<'static, Rig> {
    let mut h = Rig::new(s).sized(vec2(look::WIDTH, 1200.0));
    h.state_mut().speech = voices();
    click(&mut h, "Reader");
    h
}

fn off() -> AppState {
    AppState { tts_enabled: false, ..AppState::default() }
}

/// The toggle state and the line under the name.
fn button(h: &Harness<Rig>, name: &str) -> (Option<Toggled>, Option<String>) {
    let n = h.get_by_role_and_label(Role::Button, name);
    (n.accesskit_node().toggled(), n.accesskit_node().description())
}

#[test]
fn a_click_switches_speech_and_nothing_else() {
    let d = AppState::default();
    let mut h = reader(d.clone());
    assert_eq!(button(&h, "Speech"), (Some(Toggled::True), Some("On".into())));
    click(&mut h, "Speech");
    assert_eq!(h.state().s, off());
    assert_eq!(button(&h, "Speech"), (Some(Toggled::False), Some("Off".into())));
    press(&mut h, Key::Space);
    assert_eq!(h.state().s, d);
    assert_eq!((h.state().bar.open, h.state().asked.as_slice()), (None, [].as_slice()));
}

#[test]
fn every_speech_setting_works_by_keyboard() {
    let d = AppState::default();
    let mut h = reader(d.clone());
    enter(&mut h, "Speech settings, closed");
    assert_eq!(h.state().bar.open, Some(SPEECH));
    assert_eq!(h.state().asked, [Request::RefreshVoices]);
    assert_eq!(focused(&h), "Hazel (OneCore)", "the voice that speaks");
    press(&mut h, Key::ArrowRight);
    for (name, key) in [("Volume", Key::ArrowLeft), ("Rate", Key::ArrowRight), ("Normal", Key::ArrowRight)] {
        while focused(&h) != name {
            press(&mut h, Key::Tab);
        }
        press(&mut h, key);
    }
    let want = AppState {
        tts_voice: Some(voices().voices[1].id.clone()),
        tts_volume: d.tts_volume - 1,
        tts_rate_neutral: d.tts_rate_neutral + 1,
        tts_verbosity: cv_core::Verbosity::Full,
        ..d
    };
    assert_eq!(h.state().s, want);
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Test voice");
    press(&mut h, Key::Enter);
    press(&mut h, Key::Tab);
    press(&mut h, Key::Enter);
    assert_eq!(h.state().asked, [Request::RefreshVoices, Request::TestVoice, Request::StopSpeech]);
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Speech settings, closed"));
}

#[test]
fn with_speech_off_its_settings_open_greyed_and_say_why() {
    let mut h = reader(off());
    h.state_mut().speech = SpeechStatus::default();
    enter(&mut h, "Speech settings, closed");
    assert_eq!(focused(&h), "Speech settings, open", "nothing in there can have the focus");
    h.get_by_label("Turn speech on to choose a voice.");
    for name in ["Test voice", "Stop"] {
        assert!(h.get_by_label(name).accesskit_node().is_disabled(), "{name}");
    }
    // The button itself is not greyed, and the settings wake up where they are.
    click(&mut h, "Speech");
    assert!(h.state().s.tts_enabled);
    assert!(!h.get_by_label("Stop").accesskit_node().is_disabled());
}

/// A voice that is not installed any more: the one that speaks is shown, and the note says it.
#[test]
fn a_missing_voice_is_said_and_the_one_that_speaks_is_chosen() {
    use cv_core::voice::{Engine, VoiceId};
    let gone = VoiceId { engine: Engine::Sapi, id: "gone".into() };
    let mut h = reader(AppState { tts_voice: Some(gone.clone()), ..AppState::default() });
    h.state_mut().speech.saved_missing = true;
    h.state_mut().speech.speaking_with = Some(voices().voices[1].id.clone());
    click(&mut h, "Speech settings, closed");
    let chosen = h.get_by_role_and_label(Role::RadioButton, "George (OneCore)");
    assert_eq!(chosen.accesskit_node().toggled(), Some(Toggled::True));
    h.get_by_label("The saved voice is not installed. Speaking with George (OneCore).");
    assert_eq!(h.state().s.tts_voice, Some(gone), "the saved choice is kept");
}

#[test]
fn the_echoes_go_off_and_back_to_the_last_mode() {
    use cv_core::{MouseEchoMode as Mouse, TypingEchoMode as Typing};
    let start = AppState { tts_typing_echo: Typing::Both, tts_mouse_echo: Mouse::Line, ..AppState::default() };
    let mut h = reader(start.clone());
    assert_eq!(button(&h, "Typing echo"), (Some(Toggled::True), Some("Characters and words".into())));
    click(&mut h, "Typing echo");
    assert_eq!(h.state().s.tts_typing_echo, Typing::Off);
    assert_eq!(button(&h, "Typing echo"), (Some(Toggled::False), Some("Off".into())));
    press(&mut h, Key::Space);
    assert_eq!(h.state().s.tts_typing_echo, Typing::Both);
    click(&mut h, "Mouse echo");
    assert_eq!((h.state().s.tts_mouse_echo, button(&h, "Mouse echo").1), (Mouse::Off, Some("Off".into())));
    press(&mut h, Key::Space);
    assert_eq!(h.state().s.tts_mouse_echo, Mouse::Line);
    click(&mut h, "Speak caret moves");
    assert!(!h.state().s.tts_caret_echo);
    press(&mut h, Key::Space);
    let same = AppState { last_typing_echo: Typing::Both, last_mouse_echo: Mouse::Line, ..start };
    assert_eq!(h.state().s, same, "and nothing else changed");
}

#[test]
fn the_hotkeys_change_what_the_echo_buttons_show() {
    use cv_core::Action;
    let mut h = reader(AppState::default());
    enter(&mut h, "Typing echo settings, closed");
    assert_eq!(focused(&h), "Characters");
    h.state_mut().s.apply(Action::CycleTypingEcho);
    h.state_mut().s.apply(Action::CycleMouseEcho);
    h.run();
    assert_eq!(button(&h, "Typing echo").1.as_deref(), Some("Words"));
    assert_eq!(button(&h, "Mouse echo").1.as_deref(), Some("Line"));
    assert_eq!(focused(&h), "Words", "the focus goes along in the open settings");
}

#[test]
fn every_echo_setting_works_by_keyboard() {
    use cv_core::{MouseEchoMode as Mouse, TypingEchoMode as Typing};
    let mut h = reader(AppState::default());
    enter(&mut h, "Typing echo settings, closed");
    for mode in [Typing::Words, Typing::Both, Typing::Off, Typing::Characters] {
        press(&mut h, Key::ArrowRight);
        assert_eq!((h.state().s.tts_typing_echo, focused(&h).as_str()), (mode, mode.label()));
    }
    press(&mut h, Key::Escape);
    assert_eq!(focused(&h), "Typing echo settings, closed");

    enter(&mut h, "Mouse echo settings, closed");
    press(&mut h, Key::ArrowRight);
    assert_eq!(h.state().s.tts_mouse_echo, Mouse::Line);
    press(&mut h, Key::Tab);
    press(&mut h, Key::ArrowRight);
    let d = AppState::default();
    assert_eq!(h.state().s.tts_mouse_echo_delay_ms, d.tts_mouse_echo_delay_ms + 1);
    // With mouse echo off the delay is greyed.
    press(&mut h, Key::Escape);
    click(&mut h, "Mouse echo");
    enter(&mut h, "Mouse echo settings, closed");
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Menu, closed");
}

/// ADR 0074: with speech off only Speech can be used.
#[test]
fn with_speech_off_the_other_buttons_are_greyed_and_their_settings_close() {
    let mut h = reader(AppState::default());
    enter(&mut h, "Typing echo settings, closed");
    // By the hotkey, while the focus is in there.
    h.state_mut().s.tts_enabled = false;
    h.run();
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Speech"));
    let mut seen = Vec::new();
    for _ in 0..3 {
        press(&mut h, Key::Tab);
        seen.push(focused(&h));
    }
    assert_eq!(seen, ["Speech settings, closed", "Menu, closed", "Magnifier"]);
    for name in ["Typing echo", "Typing echo settings, closed", "Mouse echo", "Speak caret moves", "Reading, follow the word"] {
        assert!(h.get_by_role_and_label(Role::Button, name).accesskit_node().is_disabled(), "{name}");
        click(&mut h, name);
    }
    assert_eq!(h.state().s, off());
}

#[test]
fn a_click_on_reading_switches_following_the_word_only() {
    let d = AppState::default();
    let mut h = reader(d.clone());
    assert_eq!(button(&h, "Reading, follow the word"), (Some(Toggled::True), Some("On".into())));
    click(&mut h, "Reading, follow the word");
    assert_eq!(h.state().s, AppState { tts_read_follow: false, ..d.clone() });
    press(&mut h, Key::Space);
    assert_eq!(h.state().s, d);
}

#[test]
fn every_reading_setting_works_by_keyboard() {
    use cv_core::{HighlightStyle, ReadUnit};
    let d = AppState::default();
    let mut h = reader(d.clone());
    enter(&mut h, "Reading settings, closed");
    assert_eq!(focused(&h), d.tts_read_unit.label());
    press(&mut h, Key::ArrowRight);
    assert_eq!(h.state().s.tts_read_unit, ReadUnit::Paragraph);
    press(&mut h, Key::Tab);
    press(&mut h, Key::Space);
    press(&mut h, Key::Tab);
    press(&mut h, Key::ArrowRight);
    press(&mut h, Key::Tab);
    press(&mut h, Key::ArrowRight);
    // Past the box with the number.
    press(&mut h, Key::Tab);
    press(&mut h, Key::Tab);
    press(&mut h, Key::ArrowRight);
    let want = AppState {
        tts_read_unit: ReadUnit::Paragraph,
        tts_read_follow: !d.tts_read_follow,
        tts_read_highlight: HighlightStyle::Underline,
        tts_read_highlight_thickness: d.tts_read_highlight_thickness + 1,
        tts_read_highlight_colour: h.state().s.tts_read_highlight_colour,
        ..d.clone()
    };
    assert_eq!(h.state().s, want);
    assert_ne!(want.tts_read_highlight_colour, d.tts_read_highlight_colour, "the next named colour");
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Reading settings, closed"));
}

/// A block has no thickness, and no mark has no colour either.
#[test]
fn what_the_highlight_does_not_use_is_greyed() {
    use cv_core::HighlightStyle::*;
    for (style, thickness, colour) in [(Off, true, true), (Frame, false, false), (Underline, false, false), (Block, true, false)] {
        let mut h = reader(AppState { tts_read_highlight: style, ..AppState::default() });
        click(&mut h, "Reading settings, closed");
        let greyed = |name| h.get_by_role_and_label(Role::Slider, name).accesskit_node().is_disabled();
        assert_eq!((greyed("Highlight thickness"), greyed("Highlight colour, red")), (thickness, colour), "{style:?}");
    }
}

const NORMAL: Vec2 = vec2(look::WIDTH, 860.0);
/// What a 1920 by 1080 screen has room for at 2 times, in points.
const LARGEST: Vec2 = vec2(952.0, 500.0);

fn shot(name: &str, room: Vec2, rig: Rig, then: &dyn Fn(&mut Harness<Rig>)) {
    let then = |h: &mut Harness<Rig>| {
        h.state_mut().speech = voices();
        click(h, "Reader");
        then(h);
    };
    super::pictures::save(&mut super::pictures::fitted_in(room, rig, then), name);
}

fn contrast() -> AppState {
    AppState { toolbar_contrast: cv_core::ToolbarContrast::On, ..AppState::default() }
}

fn largest() -> AppState {
    AppState { toolbar_size: cv_core::ToolbarSize::Largest, ..AppState::default() }
}

/// `CV_SHOTS=<folder> cargo test -p app pictures_of_17_1 -- --ignored`
#[test]
#[ignore = "writes pictures"]
fn pictures_of_17_1() {
    let d = AppState::default;
    shot("17.1-reader-tab", NORMAL, Rig::new(d()), &|_| {});
    shot("17.1-speech-open", NORMAL, Rig::new(d()), &|h| enter(h, "Speech settings, closed"));
    shot("17.1-speech-open-light", NORMAL, Rig { palette: look::LIGHT, ..Rig::new(d()) }, &|h| {
        enter(h, "Speech settings, closed");
        press(h, Key::Tab);
    });
    shot("17.1-speech-off-open", NORMAL, Rig::new(off()), &|h| {
        h.state_mut().speech = SpeechStatus::default();
        enter(h, "Speech settings, closed");
    });
    shot("17.1-speech-open-high-contrast", NORMAL, Rig::new(contrast()), &|h| enter(h, "Speech settings, closed"));
    shot("17.1-speech-open-largest", LARGEST, Rig::new(largest()), &|h| enter(h, "Speech settings, closed"));
}

/// `CV_SHOTS=<folder> cargo test -p app pictures_of_17_2 -- --ignored`
#[test]
#[ignore = "writes pictures"]
fn pictures_of_17_2() {
    let both = AppState { tts_typing_echo: cv_core::TypingEchoMode::Both, ..AppState::default() };
    shot("17.2-reader-tab", NORMAL, Rig::new(both.clone()), &|_| {});
    shot("17.2-speech-off", NORMAL, Rig::new(off()), &|_| {});
    shot("17.2-typing-echo-open", NORMAL, Rig::new(both), &|h| enter(h, "Typing echo settings, closed"));
    let light = Rig { palette: look::LIGHT, ..Rig::new(AppState::default()) };
    shot("17.2-mouse-echo-open-light", NORMAL, light, &|h| enter(h, "Mouse echo settings, closed"));
    shot("17.2-mouse-echo-open-high-contrast", NORMAL, Rig::new(contrast()), &|h| enter(h, "Mouse echo settings, closed"));
    shot("17.2-mouse-echo-open-largest", LARGEST, Rig::new(largest()), &|h| enter(h, "Mouse echo settings, closed"));
}

/// `CV_SHOTS=<folder> cargo test -p app pictures_of_17_3 -- --ignored`
#[test]
#[ignore = "writes pictures"]
fn pictures_of_17_3() {
    let d = AppState::default;
    shot("17.3-reader-tab", NORMAL, Rig::new(d()), &|_| {});
    shot("17.3-reading-open", NORMAL, Rig::new(d()), &|h| enter(h, "Reading settings, closed"));
    let light = Rig { palette: look::LIGHT, ..Rig::new(AppState { tts_read_follow: false, ..d() }) };
    shot("17.3-reading-off-open-light", NORMAL, light, &|h| enter(h, "Reading settings, closed"));
    shot("17.3-reading-open-high-contrast", NORMAL, Rig::new(contrast()), &|h| enter(h, "Reading settings, closed"));
    shot("17.3-reader-tab-largest", LARGEST, Rig::new(largest()), &|_| {});
}
