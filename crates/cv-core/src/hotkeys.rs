//! The default hotkey bindings as data, and the lone-Ctrl silence rule (ADR 0014, roadmap 8.6a).
//!
//! Platform-neutral. A backend maps `Key` to its own key codes and registers `DEFAULT_BINDINGS`;
//! the rule that turns Ctrl presses into `Action::Silence` is `SilenceKey`, which the backend
//! feeds from whatever it observes (raw input on Windows, 8.6b).

use crate::Action;

/// A key a binding can use. Neutral: the backend maps it to a virtual key or keycode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// An upper-case letter, `'A'` to `'Z'`.
    Letter(char),
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
}

impl Key {
    /// The name used in labels, for example `Z` or `PageUp`.
    pub fn name(self) -> String {
        match self {
            Key::Letter(c) => c.to_string(),
            Key::Up => "Up".to_string(),
            Key::Down => "Down".to_string(),
            Key::Left => "Left".to_string(),
            Key::Right => "Right".to_string(),
            Key::PageUp => "PageUp".to_string(),
            Key::PageDown => "PageDown".to_string(),
        }
    }
}

/// Ctrl+Alt+Shift plus one key. Every binding uses that modifier set (ADR 0005, 0014), so a
/// chord carries only its key; a Caps Lock layer or a key picker would add a field in a new ADR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    pub key: Key,
}

/// One hotkey: what it does and how to show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub chord: Chord,
    pub action: Action,
    /// The chord as shown to the user, for example `Ctrl+Alt+Shift+Z`.
    pub label: &'static str,
    /// A speech command: registered only when the backend is told to register speech keys
    /// (the `tts` feature).
    pub speech: bool,
}

/// What the silence key is called on the list of hotkeys, next to [`what`] of `Action::Silence`.
pub const SILENCE_LABEL: &str = "Ctrl on its own";

/// What a hotkey does, in the words of the toolbar's list of hotkeys (ADR 0074).
pub fn what(action: Action) -> &'static str {
    match action {
        Action::Toggle => "Magnifier on and off",
        Action::ZoomIn => "Zoom in",
        Action::ZoomOut => "Zoom out",
        Action::ShowToolbar => "Bring this toolbar back",
        Action::Silence => "Stop speaking",
        Action::ToggleSpeech => "Speech on and off",
        Action::ReadTitle => "Say the title of the window",
        Action::RepeatFocus => "Say again where the keyboard is",
        Action::ReadWindow => "Read the whole window or dialog",
        Action::CycleTypingEcho => "Typing echo: off, characters, words, both",
        Action::CycleMouseEcho => "Mouse echo: off, word, line",
        Action::ReadToggle => "Read the document aloud, pause and go on",
        Action::ReadNext => "Read the next word, line, sentence or paragraph",
        Action::ReadPrevious => "Read the previous word, line, sentence or paragraph",
        Action::CycleReadUnit => "Reading step: word, line, sentence, paragraph",
    }
}

const fn letter(c: char) -> Chord {
    Chord { key: Key::Letter(c) }
}

// The Win key is avoided: the shell owns those combinations (Win+= is Windows Magnifier).
// Silence is not here: it is a lone Ctrl, not a chord (`SilenceKey`).
pub const DEFAULT_BINDINGS: [Binding; 14] = [
    Binding { chord: letter('Z'), action: Action::Toggle, label: "Ctrl+Alt+Shift+Z", speech: false },
    Binding {
        chord: Chord { key: Key::Up },
        action: Action::ZoomIn,
        label: "Ctrl+Alt+Shift+Up",
        speech: false,
    },
    Binding {
        chord: Chord { key: Key::Down },
        action: Action::ZoomOut,
        label: "Ctrl+Alt+Shift+Down",
        speech: false,
    },
    // Bring the toolbar back (roadmap 15.5, ADR 0074). Not a speech key: it works with speech off.
    Binding { chord: letter('C'), action: Action::ShowToolbar, label: "Ctrl+Alt+Shift+C", speech: false },
    Binding { chord: letter('S'), action: Action::ToggleSpeech, label: "Ctrl+Alt+Shift+S", speech: true },
    // The reading commands (roadmap 9.8a). The chords are ADR 0014's table: T for the title, F for
    // the focused item. W (read the active window, roadmap 9.8b2) goes to the focus thread, which
    // reads the window; the answer is spoken like any core event (ADR 0019).
    Binding { chord: letter('T'), action: Action::ReadTitle, label: "Ctrl+Alt+Shift+T", speech: true },
    Binding { chord: letter('F'), action: Action::RepeatFocus, label: "Ctrl+Alt+Shift+F", speech: true },
    Binding { chord: letter('W'), action: Action::ReadWindow, label: "Ctrl+Alt+Shift+W", speech: true },
    // Cycle typing echo (roadmap 10.3): ADR 0014's K, ZoomText's keyboard echo key.
    Binding {
        chord: letter('K'),
        action: Action::CycleTypingEcho,
        label: "Ctrl+Alt+Shift+K",
        speech: true,
    },
    // Cycle mouse echo (roadmap 11.4b, ADR 0022): ADR 0014's M, ZoomText's mouse echo key.
    Binding {
        chord: letter('M'),
        action: Action::CycleMouseEcho,
        label: "Ctrl+Alt+Shift+M",
        speech: true,
    },
    // Start, pause or resume reading the document (roadmap 12.2c, ADR 0028): ADR 0014's R.
    Binding { chord: letter('R'), action: Action::ReadToggle, label: "Ctrl+Alt+Shift+R", speech: true },
    // Step through the document, and change what a step moves by (roadmap 12.3a, ADR 0029). The
    // steps themselves are roadmap 12.3b.
    Binding {
        chord: Chord { key: Key::Right },
        action: Action::ReadNext,
        label: "Ctrl+Alt+Shift+Right",
        speech: true,
    },
    Binding {
        chord: Chord { key: Key::Left },
        action: Action::ReadPrevious,
        label: "Ctrl+Alt+Shift+Left",
        speech: true,
    },
    Binding { chord: letter('U'), action: Action::CycleReadUnit, label: "Ctrl+Alt+Shift+U", speech: true },
];

/// The magnifier on/off binding.
pub const TOGGLE_LABEL: &str = DEFAULT_BINDINGS[0].label;

/// A key the silence rule cares about. Everything but the two Ctrl keys is `Other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyId {
    LeftCtrl,
    RightCtrl,
    Other,
}

/// The silence rule (ADR 0014): a Ctrl going down while no Ctrl was held asks for silence once.
/// Auto-repeat of a held Ctrl, a second Ctrl pressed while one is held, a Ctrl release and every
/// other key ask for nothing. Observe only: the key is never swallowed.
#[derive(Debug, Default)]
pub struct SilenceKey {
    left: bool,
    right: bool,
}

impl SilenceKey {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one key event; returns true when speech should be silenced now.
    pub fn feed(&mut self, key: KeyId, down: bool) -> bool {
        let held = match key {
            KeyId::LeftCtrl => &mut self.left,
            KeyId::RightCtrl => &mut self.right,
            KeyId::Other => return false,
        };
        if !down {
            *held = false;
            return false;
        }
        let was_held = self.left || self.right;
        match key {
            KeyId::LeftCtrl => self.left = true,
            _ => self.right = true,
        }
        !was_held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hotkey_says_what_it_does_and_no_two_say_the_same() {
        let mut all: Vec<&str> = DEFAULT_BINDINGS.iter().map(|b| what(b.action)).collect();
        all.push(what(Action::Silence));
        assert!(all.iter().all(|t| !t.is_empty() && !t.ends_with('.')));
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    /// The first-launch line names this key in words (ADR 0039), so it must not go stale.
    #[test]
    fn the_speech_key_label_matches_the_first_launch_line() {
        let speech: Vec<_> = DEFAULT_BINDINGS.iter().filter(|b| b.action == Action::ToggleSpeech).collect();
        assert_eq!(speech.len(), 1);
        assert_eq!(speech[0].label, "Ctrl+Alt+Shift+S");
        assert!(crate::wording::first_launch_spoken().contains("Control, Alt, Shift, S switches speech off"));
    }

    #[test]
    fn no_two_bindings_share_a_chord() {
        for (i, a) in DEFAULT_BINDINGS.iter().enumerate() {
            for b in &DEFAULT_BINDINGS[i + 1..] {
                assert_ne!(a.chord, b.chord, "{} and {}", a.label, b.label);
            }
        }
    }

    #[test]
    fn every_label_matches_its_chord() {
        for b in &DEFAULT_BINDINGS {
            assert_eq!(b.label, format!("Ctrl+Alt+Shift+{}", b.chord.key.name()));
        }
    }

    #[test]
    fn speech_bindings_are_marked_speech() {
        for b in &DEFAULT_BINDINGS {
            let is_speech = matches!(
                b.action,
                Action::Silence
                    | Action::ToggleSpeech
                    | Action::ReadTitle
                    | Action::RepeatFocus
                    | Action::ReadWindow
                    | Action::CycleTypingEcho
                    | Action::CycleMouseEcho
                    | Action::ReadToggle
                    | Action::ReadNext
                    | Action::ReadPrevious
                    | Action::CycleReadUnit
            );
            assert_eq!(b.speech, is_speech, "{}", b.label);
        }
    }

    #[test]
    fn silence_is_not_a_chord() {
        assert!(DEFAULT_BINDINGS.iter().all(|b| b.action != Action::Silence));
    }

    #[test]
    fn letters_are_upper_case_a_to_z() {
        for b in &DEFAULT_BINDINGS {
            if let Key::Letter(c) = b.chord.key {
                assert!(c.is_ascii_uppercase(), "{}", b.label);
            }
        }
    }

    #[test]
    fn the_toggle_label_is_the_first_binding_and_is_the_toggle() {
        assert_eq!(DEFAULT_BINDINGS[0].action, Action::Toggle);
        assert_eq!(TOGGLE_LABEL, "Ctrl+Alt+Shift+Z");
    }

    #[test]
    fn the_magnifier_bindings_are_these() {
        let magnifier: Vec<_> = DEFAULT_BINDINGS.iter().filter(|b| !b.speech).map(|b| (b.label, b.action)).collect();
        assert_eq!(
            magnifier,
            [
                ("Ctrl+Alt+Shift+Z", Action::Toggle),
                ("Ctrl+Alt+Shift+Up", Action::ZoomIn),
                ("Ctrl+Alt+Shift+Down", Action::ZoomOut),
                ("Ctrl+Alt+Shift+C", Action::ShowToolbar),
            ]
        );
    }

    #[test]
    fn the_first_ctrl_down_silences() {
        let mut s = SilenceKey::new();
        assert!(s.feed(KeyId::LeftCtrl, true));
        let mut s = SilenceKey::new();
        assert!(s.feed(KeyId::RightCtrl, true));
    }

    #[test]
    fn repeats_while_held_do_nothing() {
        let mut s = SilenceKey::new();
        assert!(s.feed(KeyId::LeftCtrl, true));
        assert!(!s.feed(KeyId::LeftCtrl, true));
        assert!(!s.feed(KeyId::LeftCtrl, true));
    }

    #[test]
    fn a_second_tap_after_release_silences_again() {
        let mut s = SilenceKey::new();
        assert!(s.feed(KeyId::LeftCtrl, true));
        assert!(!s.feed(KeyId::LeftCtrl, false));
        assert!(s.feed(KeyId::LeftCtrl, true));
    }

    #[test]
    fn left_and_right_held_together_silence_once() {
        let mut s = SilenceKey::new();
        assert!(s.feed(KeyId::LeftCtrl, true));
        assert!(!s.feed(KeyId::RightCtrl, true));
        // Releasing one while the other is held does not arm a new silence.
        assert!(!s.feed(KeyId::LeftCtrl, false));
        assert!(!s.feed(KeyId::RightCtrl, true));
        assert!(!s.feed(KeyId::RightCtrl, false));
        assert!(s.feed(KeyId::RightCtrl, true));
    }

    #[test]
    fn an_up_without_a_down_does_nothing() {
        let mut s = SilenceKey::new();
        assert!(!s.feed(KeyId::LeftCtrl, false));
        assert!(s.feed(KeyId::LeftCtrl, true));
    }

    #[test]
    fn other_keys_do_nothing_and_do_not_disturb_the_rule() {
        let mut s = SilenceKey::new();
        assert!(!s.feed(KeyId::Other, true));
        assert!(s.feed(KeyId::LeftCtrl, true));
        assert!(!s.feed(KeyId::Other, true));
        assert!(!s.feed(KeyId::Other, false));
        assert!(!s.feed(KeyId::LeftCtrl, true));
    }

    #[test]
    fn the_reading_commands_use_the_chords_of_adr_0014() {
        let by_action = |a: Action| DEFAULT_BINDINGS.iter().find(|b| b.action == a).map(|b| (b.label, b.speech));
        assert_eq!(by_action(Action::ReadTitle), Some(("Ctrl+Alt+Shift+T", true)));
        assert_eq!(by_action(Action::RepeatFocus), Some(("Ctrl+Alt+Shift+F", true)));
        assert_eq!(by_action(Action::ReadWindow), Some(("Ctrl+Alt+Shift+W", true)));
        assert_eq!(by_action(Action::CycleTypingEcho), Some(("Ctrl+Alt+Shift+K", true)));
    }

    #[test]
    fn read_toggle_is_bound_to_r() {
        let b = DEFAULT_BINDINGS.iter().find(|b| b.action == Action::ReadToggle).expect("bound");
        assert_eq!((b.chord, b.label, b.speech), (letter('R'), "Ctrl+Alt+Shift+R", true));
    }

    #[test]
    fn step_bindings_use_the_chords_of_adr_0029() {
        let by_action = |a: Action| {
            let b = DEFAULT_BINDINGS.iter().find(|b| b.action == a).expect("bound");
            (b.chord, b.label, b.speech)
        };
        let key = |key| Chord { key };
        assert_eq!(by_action(Action::ReadNext), (key(Key::Right), "Ctrl+Alt+Shift+Right", true));
        assert_eq!(by_action(Action::ReadPrevious), (key(Key::Left), "Ctrl+Alt+Shift+Left", true));
        assert_eq!(by_action(Action::CycleReadUnit), (letter('U'), "Ctrl+Alt+Shift+U", true));
    }

    #[test]
    fn only_the_reading_actions_have_a_read_command() {
        use crate::ReadCommand;
        assert_eq!(Action::ReadTitle.read_command(), Some(ReadCommand::Title));
        assert_eq!(Action::RepeatFocus.read_command(), Some(ReadCommand::Item));
        // The window read is answered by the focus thread, not the speech thread.
        for a in [
            Action::Toggle,
            Action::ZoomIn,
            Action::ZoomOut,
            Action::ShowToolbar,
            Action::Silence,
            Action::ToggleSpeech,
            Action::ReadWindow,
            Action::CycleTypingEcho,
            Action::CycleMouseEcho,
            // Answered by the reader thread (ADR 0028).
            Action::ReadToggle,
            Action::ReadNext,
            Action::ReadPrevious,
            Action::CycleReadUnit,
        ] {
            assert_eq!(a.read_command(), None);
        }
    }
}
