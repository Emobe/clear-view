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

/// `CV_SHOTS=<folder> cargo test -p app pictures_of_17_1 -- --ignored`
#[test]
#[ignore = "writes pictures"]
fn pictures_of_17_1() {
    use super::pictures::{fitted_in, save};
    let normal = vec2(look::WIDTH, 860.0);
    let shot = |name: &str, room, rig: Rig, then: &dyn Fn(&mut Harness<Rig>)| {
        let then = |h: &mut Harness<Rig>| {
            h.state_mut().speech = voices();
            click(h, "Reader");
            then(h);
        };
        save(&mut fitted_in(room, rig, then), name);
    };
    let d = AppState::default;
    shot("17.1-reader-tab", normal, Rig::new(d()), &|_| {});
    shot("17.1-speech-open", normal, Rig::new(d()), &|h| enter(h, "Speech settings, closed"));
    shot("17.1-speech-open-light", normal, Rig { palette: look::LIGHT, ..Rig::new(d()) }, &|h| {
        enter(h, "Speech settings, closed");
        press(h, Key::Tab);
    });
    shot("17.1-speech-off-open", normal, Rig::new(off()), &|h| {
        h.state_mut().speech = SpeechStatus::default();
        enter(h, "Speech settings, closed");
    });
    let contrast = AppState { toolbar_contrast: cv_core::ToolbarContrast::On, ..d() };
    shot("17.1-speech-open-high-contrast", normal, Rig::new(contrast.clone()), &|h| enter(h, "Speech settings, closed"));
    let largest = AppState { toolbar_size: cv_core::ToolbarSize::Largest, ..d() };
    shot("17.1-speech-open-largest", vec2(952.0, 500.0), Rig::new(largest), &|h| enter(h, "Speech settings, closed"));
}
