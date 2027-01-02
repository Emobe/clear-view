//! What Clearview says about its own toolbar (roadmap 18.1), from the real controls to the words.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use cv_core::speech::{FocusMemory, ReadCommand, SpeechSettings, utterances_for};
use cv_core::{CoreEvent, EventHub, SharedState, Verbosity};

use super::*;
use crate::toolbar::say::Voice;

struct Spoken {
    h: Harness<'static, Rig>,
    events: Receiver<CoreEvent>,
    live: SharedState,
}

impl Spoken {
    fn new(s: AppState, size: Vec2) -> Self {
        let live: SharedState = cv_core::shared_from(s.clone());
        let hub = Arc::new(EventHub::new());
        let events = hub.subscribe();
        let mut rig = Rig::new(s);
        rig.speech = voices();
        let h = rig.sized(size);
        h.ctx.add_plugin(Voice::new(crate::toolbar::TITLE, hub, live.clone()));
        let mut spoken = Self { h, events, live };
        spoken.front(true);
        spoken
    }

    fn front(&mut self, front: bool) {
        self.h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().focused = Some(front);
    }

    /// What is said after a few more frames.
    fn said(&mut self) -> Vec<String> {
        // A request made after a frame is not in that frame's answer, so `run` may stop too early.
        self.h.run_steps(4);
        let settings = SpeechSettings { enabled: true, verbosity: Verbosity::Normal, caret_echo: false };
        self.events.try_iter().flat_map(|e| utterances_for(&e, &settings)).map(|u| u.text).collect()
    }

    /// What the "say again" hotkey would answer after all that happened in a few more frames.
    fn again(&mut self) -> Vec<String> {
        self.h.run_steps(4);
        let settings = SpeechSettings { enabled: true, verbosity: Verbosity::Normal, caret_echo: false };
        let mut memory = FocusMemory::new();
        self.events.try_iter().for_each(|e| memory.observe(&e));
        memory.utterances(ReadCommand::Item, &settings).into_iter().map(|u| u.text).collect()
    }

    fn press(&mut self, key: Key) -> Vec<String> {
        self.h.key_press(key);
        self.said()
    }
}

fn spoken() -> Spoken {
    Spoken::new(AppState::default(), vec2(look::WIDTH, 1200.0))
}

#[test]
fn it_says_each_control_by_its_name_kind_and_state() {
    let mut t = spoken();
    assert_eq!(t.said(), ["Clearview", "Magnifier, button, Off"]);
    assert!(t.said().is_empty());
    for want in [
        "Zoom out, button, 2x",
        "Zoom, edit, 2x",
        "Zoom in, button, 2x",
        "Zoom 1x, button, 2x",
        "Window, full screen, button",
        "Window settings, closed, button",
        "Colour, button, None",
    ] {
        assert_eq!(t.press(Key::Tab), [want]);
    }
    t.h.key_press_modifiers(Modifiers::CTRL, Key::Tab);
    assert_eq!(t.said(), ["Reader, tab, selected, 2 of 2"]);
}

#[test]
fn a_press_says_what_it_changed() {
    let mut t = spoken();
    t.said();
    assert_eq!(t.press(Key::Space), ["On"]);
    assert_eq!(t.press(Key::Space), ["Off"]);
    t.press(Key::Tab);
    t.press(Key::Tab);
    assert_eq!(t.press(Key::ArrowUp), ["2.5x"]);
    t.press(Key::Tab);
    assert_eq!(t.press(Key::Enter), ["3x"]);
    t.press(Key::Tab);
    assert_eq!(t.press(Key::Enter), ["1x"]);
    t.press(Key::Tab);
    assert_eq!(t.press(Key::Enter), ["Window, docked top"]);
}

#[test]
fn a_settings_area_says_its_name_and_its_groups() {
    let mut t = spoken();
    click(&mut t.h, "Reader");
    t.said();
    t.h.get_by_label("Speech settings, closed").focus();
    t.said();
    assert_eq!(t.press(Key::Enter), ["Speech settings, Voice, Hazel, radio button, checked, 1 of 2"]);
    assert_eq!(t.press(Key::ArrowRight), ["George, radio button, checked, 2 of 2"]);
    assert_eq!(t.press(Key::Tab), ["Volume, edit, 80"]);
    assert_eq!(t.press(Key::ArrowUp), ["85"], "only the new number");
    assert_eq!(t.press(Key::PageDown), ["65"]);
    t.h.event(egui::Event::Text("7".into()));
    assert_eq!(t.said(), ["7"], "as it is typed");
    let esc = t.press(Key::Escape);
    assert_eq!(esc, ["65"], "dropped");
    assert_eq!(t.press(Key::Escape), ["Speech settings, closed, button"]);
    // A number that has a unit is said with it, like the zoom.
    click(&mut t.h, "Mouse echo settings, closed");
    t.said();
    t.h.get_by_role_and_label(Role::SpinButton, "Hover delay").focus();
    assert_eq!(t.said(), ["Mouse echo settings, Hover delay, edit, 300 ms"]);
    assert_eq!(t.press(Key::ArrowUp), ["350 ms"]);
}

#[test]
fn more_voices_says_the_first_new_one() {
    let mut t = spoken();
    t.h.state_mut().speech = super::reader::sixteen();
    click(&mut t.h, "Reader");
    t.h.get_by_label("Speech settings, closed").focus();
    t.said();
    assert_eq!(t.press(Key::Enter), ["Speech settings, Voice, George, radio button, checked, 1 of 10"]);
    assert_eq!(t.press(Key::Tab), ["More voices, 6, button"]);
    assert_eq!(t.press(Key::Enter), ["More voices, Ayumi, Japanese, radio button, not checked, 1 of 6"]);
    assert_eq!(t.press(Key::ArrowRight), ["Haruka, Japanese, radio button, checked, 2 of 6"]);
}

/// ADR 0078: the arrows only move there, which is heard, and choosing says only what changed.
#[test]
fn where_space_chooses_moving_says_that_it_is_not_chosen() {
    let mut t = spoken();
    t.h.get_by_label("Colour settings, closed").focus();
    t.said();
    assert_eq!(t.press(Key::Enter), ["Colour settings, Colour filter, None, radio button, checked, 1 of 4"]);
    assert_eq!(t.press(Key::ArrowRight), ["Inverted, radio button, not checked, 2 of 4"]);
    assert_eq!(t.press(Key::ArrowRight), ["Greyscale, radio button, not checked, 3 of 4"]);
    assert_eq!(t.press(Key::Space), ["checked"]);
    assert!(t.press(Key::Space).is_empty(), "nothing changed");
    assert_eq!(t.press(Key::ArrowLeft), ["Inverted, radio button, not checked, 2 of 4"]);
    t.press(Key::Tab);
    t.h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    assert_eq!(t.said(), ["Colour settings, Colour filter, Greyscale, radio button, checked, 3 of 4"]);
}

#[test]
fn every_kind_of_control_is_said() {
    let mut t = spoken();
    t.h.get_by_label("Menu, closed").focus();
    t.said();
    assert_eq!(t.press(Key::Enter), ["Menu, Toolbar size and contrast, button"]);
    assert_eq!(t.press(Key::Tab), ["Hotkeys, button"]);
    assert_eq!(t.press(Key::Enter), ["Hotkeys, Ctrl+Alt+Shift+Z: Magnifier on and off, 1 of 15"]);
    t.h.get_by_label("Menu, open").focus();
    assert_eq!(t.said(), ["Menu, open, button"]);
    assert_eq!(t.press(Key::Enter), ["Menu, Hotkeys, button"], "back to where it was opened");
    click(&mut t.h, "Picture and text, closed");
    t.said();
    t.h.get_by_label("Remove colour fringes from text").focus();
    assert_eq!(t.said(), ["Picture and text, Remove colour fringes from text, check box, not checked"]);
    assert_eq!(t.press(Key::Space), ["checked"]);
}

#[test]
fn leaving_and_coming_back_says_it_again() {
    let mut t = spoken();
    t.said();
    t.front(false);
    assert!(t.said().is_empty());
    t.front(true);
    assert_eq!(t.said(), ["Clearview", "Magnifier, button, Off"]);
}

/// The toolbar sees the three keys that are held down, and Windows keeps the last one. main.rs says
/// what a hotkey did where it has to be said, and the toolbar must not cut that off.
#[test]
fn what_a_hotkey_changes_is_not_said_here_and_is_remembered() {
    use cv_core::{Action, TypingEchoMode};
    let hotkey = |t: &mut Spoken, action| {
        let modifiers = Modifiers { ctrl: true, command: true, alt: true, shift: true, ..Modifiers::NONE };
        for key in [Key::ControlLeft, Key::AltLeft, Key::ShiftLeft] {
            t.h.event(egui::Event::ModifiersChanged(modifiers));
            t.h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        }
        t.h.step();
        t.h.state_mut().s.apply(action);
        t.h.step();
        t.h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    };
    let mut t = spoken();
    t.said();
    hotkey(&mut t, Action::Toggle);
    assert_eq!(t.again(), ["Magnifier, button, On"]);

    // In the group of choices it moves the focus too, also right after a key press.
    click(&mut t.h, "Reader");
    t.h.get_by_label("Typing echo settings, closed").focus();
    t.said();
    assert_eq!(t.press(Key::Enter), ["Typing echo settings, Typing echo, Characters, radio button, checked, 2 of 4"]);
    hotkey(&mut t, Action::CycleTypingEcho);
    assert!(t.said().is_empty());
    assert_eq!((t.h.state().s.tts_typing_echo, focused(&t.h)), (TypingEchoMode::Words, "Words".into()));
    hotkey(&mut t, Action::CycleTypingEcho);
    assert_eq!(t.again(), ["Characters and words, radio button, checked, 4 of 4"]);

    // Mouse echo off greys the delay, and the focus goes back to the arrow.
    click(&mut t.h, "Mouse echo settings, closed");
    t.h.get_by_role_and_label(Role::SpinButton, "Hover delay").focus();
    t.said();
    while t.h.state().s.tts_mouse_echo != cv_core::MouseEchoMode::Off {
        hotkey(&mut t, Action::CycleMouseEcho);
        assert!(t.said().is_empty());
    }
    assert_eq!(focused(&t.h), "Mouse echo settings, open");
}

#[test]
fn a_number_that_had_to_be_changed_is_said_after_enter() {
    let mut t = spoken();
    t.h.get_by_label("Zoom").focus();
    t.said();
    t.h.event(egui::Event::Text("99".into()));
    assert_eq!(t.said(), ["99"]);
    assert_eq!(t.press(Key::Enter), ["20x"]);
}

#[test]
fn the_button_of_the_voice_test_is_not_said_over_the_test() {
    let mut t = spoken();
    click(&mut t.h, "Reader");
    click(&mut t.h, "Speech settings, closed");
    t.said();
    // As app.rs does when the toolbar asks for it.
    let at = t.h.get_by_label("Test voice").rect().center();
    for pressed in [true, false] {
        t.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        if !pressed {
            t.h.ctx.with_plugin(Voice::asked);
        }
        t.h.step();
    }
    assert_eq!(t.h.state().asked, [Request::RefreshVoices, Request::TestVoice]);
    assert_eq!(focused(&t.h), "Test voice");
    assert_eq!(t.again(), ["Test voice, button"], "silent, and known to say again");
}

#[test]
fn with_speech_off_nothing_is_said_and_no_tree_is_asked_for() {
    let mut t = Spoken::new(AppState { tts_enabled: false, ..AppState::default() }, vec2(look::WIDTH, 800.0));
    assert!(t.press(Key::Tab).is_empty());
    t.live.write().tts_enabled = true;
    assert_eq!(t.said(), ["Clearview", "Zoom out, button, 2x"], "switched on by its hotkey");

    let ctx = egui::Context::default();
    let live = cv_core::shared_from(AppState { tts_enabled: false, ..AppState::default() });
    ctx.add_plugin(Voice::new("", Arc::new(EventHub::new()), live.clone()));
    let tree = || {
        let mut drawn = ctx.run_ui(egui::RawInput::default(), |ui| drop(ui.button("one")));
        drawn.textures_delta.clear();
        drawn.platform_output.accesskit_update.is_some()
    };
    assert_eq!([tree(), tree()], [false, false]);
    live.write().tts_enabled = true;
    assert_eq!([tree(), tree()], [false, true]);
    // As eframe does when a screen reader ends.
    ctx.disable_accesskit();
    assert_eq!([tree(), tree()], [false, true]);
}

/// The longest way round: nothing that Tab reaches is silent or without a name.
#[test]
fn nothing_that_tab_reaches_is_silent() {
    for area in AREAS {
        let mut t = spoken();
        open(&mut t.h, area);
        t.said();
        for _ in 0..40 {
            let said = t.press(Key::Tab);
            assert_eq!(said.len(), 1, "{area}: {said:?} at {}", focused(&t.h));
            assert!(said[0].contains(&focused(&t.h)), "{area}: {said:?}");
        }
    }
}

/// What Windows does not allow is said with the switch (ADR 0082).
#[test]
fn a_start_with_windows_that_is_refused_is_said() {
    let mut t = spoken();
    click(&mut t.h, "Menu, closed");
    t.h.get_by_label("Starting").focus();
    t.said();
    assert_eq!(t.press(Key::Enter), ["Starting, Start with Windows, check box, not checked"]);
    t.h.state_mut().autostart_answer = Some(Autostart::Refused);
    assert_eq!(t.press(Key::Space), ["Windows did not allow the change."]);
    t.h.state_mut().autostart_answer = Some(Autostart::On);
    assert_eq!(t.press(Key::Space), ["checked"]);
}

/// What a reset did is said, and where the keyboard went.
#[test]
fn a_reset_and_its_undoing_are_said() {
    let mut t = spoken();
    click(&mut t.h, "Menu, closed");
    t.h.get_by_label("Reset settings").focus();
    t.said();
    assert_eq!(t.press(Key::Enter), ["Reset settings, Reset now, button, Full screen, speech on. Keeps zoom and colour filter"]);
    assert_eq!(t.press(Key::Enter), ["Undo reset, button, The settings were reset"]);
    assert_eq!(t.press(Key::Enter), ["Reset now, button, Full screen, speech on. Keeps zoom and colour filter"]);
}

/// The Menu's pages are drawn in the same place, so egui gives them one id.
#[test]
fn another_page_of_the_menu_is_named() {
    let mut t = spoken();
    t.h.get_by_label("Menu, closed").focus();
    t.said();
    t.press(Key::Enter);
    assert_eq!(t.press(Key::Enter), ["Toolbar size and contrast, Size, Normal, radio button, checked, 1 of 3"]);
    t.h.get_by_label("Picture and text, closed").focus();
    assert_eq!(t.said(), ["Picture and text, closed, button"]);
    assert_eq!(t.press(Key::Enter), ["Picture and text, Sharpness, Medium, radio button, checked, 2 of 4"]);
}
