//! Clearview speaks its own toolbar (ADR 0077). After each frame this reads what the keyboard is on
//! from the tree egui has just made for screen readers, and publishes a `CoreEvent::ToolbarControl`
//! when there is something new. Nothing is asked of our window. What is said is cv-core's `wording`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use cv_core::focus::{Checked, Control, FocusSource, Password, Position, Role, Value};
use cv_core::{CoreEvent, EventHub, SharedState};
use egui::{Event, Key, accesskit};

/// How long after a key or the mouse a change of the focused control is taken to come from it. What a
/// hotkey changes is not said here: the hotkey says it itself.
const TOUCHED: Duration = Duration::from_secs(1);

/// What is new is said once it has stood this long. Opening an area changes its arrow first and moves
/// the focus a frame later, and a held arrow key would start the voice thirty times a second.
const SETTLE: Duration = Duration::from_millis(60);

/// The focused control and the named groups around it, the outermost first.
#[derive(Debug, Clone, PartialEq)]
struct Heard {
    id: accesskit::NodeId,
    groups: Vec<(accesskit::NodeId, String)>,
    control: Control,
}

/// What one frame saw.
#[derive(Debug, Clone, Default)]
struct Seen {
    /// The toolbar has the keyboard.
    front: bool,
    /// A key was pressed, the mouse used, or a screen reader did something.
    touched: bool,
    /// Ctrl, Alt and Shift are down together: one of our hotkeys.
    hotkey: bool,
    /// The return hotkey was pressed.
    called: bool,
    /// The toolbar itself asked speech for something, which the control's name must not cut off.
    asked: bool,
    focus: Option<Heard>,
}

// Made once a frame, so its size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
enum Next {
    Nothing,
    /// Look again after this time: it may not be finished.
    Again(Duration),
    /// `quiet`: only to be remembered, for "say again".
    Say { quiet: bool, arrived: bool, entered: Vec<String>, control: Control, before: Option<Control> },
}

#[derive(Debug, Default)]
struct Say {
    /// What was said last. `None`: the toolbar was not in front.
    said: Option<Heard>,
    /// What is not said yet, and since when it has been so.
    pending: Option<(Heard, Duration)>,
    touched: Option<Duration>,
    /// When one of our hotkeys was last held, and nothing touched since.
    hotkey: Option<Duration>,
}

impl Say {
    /// `now`: egui's time of the frame.
    fn frame(&mut self, now: Duration, seen: Seen) -> Next {
        if !seen.front {
            *self = Self::default();
            return Next::Nothing;
        }
        if seen.hotkey {
            (self.touched, self.hotkey) = (None, Some(now));
        } else if seen.touched {
            (self.touched, self.hotkey) = (Some(now), None);
        }
        if seen.called {
            self.said = None;
        }
        let Some(heard) = seen.focus else { return Next::Nothing };
        if self.said.as_ref() == Some(&heard) {
            self.pending = None;
            return Next::Nothing;
        }
        if !seen.asked {
            match &self.pending {
                Some((pending, since)) if *pending == heard => {
                    let stood = now.saturating_sub(*since);
                    if stood < SETTLE {
                        return Next::Again(SETTLE - stood);
                    }
                }
                _ => {
                    self.pending = Some((heard, now));
                    return Next::Again(SETTLE);
                }
            }
        }
        self.pending = None;
        let before = self.said.replace(heard.clone());
        let lately = |t: Option<Duration>| t.is_some_and(|t| now.saturating_sub(t) <= TOUCHED);
        match before {
            Some(before) if before.id == heard.id => {
                let quiet = seen.asked || !lately(self.touched);
                Next::Say { quiet, arrived: false, entered: Vec::new(), control: heard.control, before: Some(before.control) }
            }
            before => {
                // By name too: another area is drawn in the place of the last one and gets its id.
                // A hotkey that chooses another one in a group takes the focus there with it, and one
                // that greys the control with the focus sends it back to the arrow.
                let quiet = seen.asked || (before.is_some() && lately(self.hotkey));
                let was_in = |group: &(accesskit::NodeId, String)| before.as_ref().is_some_and(|b| b.groups.contains(group));
                let entered = heard.groups.into_iter().filter(|group| !was_in(group)).map(|(_, name)| name).collect();
                Next::Say { quiet, arrived: before.is_none(), entered, control: heard.control, before: None }
            }
        }
    }
}

/// The plugin egui calls after each frame.
pub struct Voice {
    title: &'static str,
    events: Arc<EventHub>,
    state: SharedState,
    say: Say,
    called: bool,
    asked: bool,
}

impl Voice {
    pub fn new(title: &'static str, events: Arc<EventHub>, state: SharedState) -> Self {
        Self { title, events, state, say: Say::default(), called: false, asked: false }
    }

    /// The return hotkey was pressed: say where the keyboard is, also when the toolbar was in front.
    pub fn called(&mut self) {
        self.called = true;
    }

    /// In this frame the toolbar asked speech for something: a test, or silence.
    pub fn asked(&mut self) {
        self.asked = true;
    }

    /// Another window is in front. Frames stop while ours is minimised, so app says it.
    pub fn left(&mut self) {
        self.say = Say::default();
    }
}

impl egui::Plugin for Voice {
    fn debug_name(&self) -> &'static str {
        "toolbar speech"
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let (called, asked) = (std::mem::take(&mut self.called), std::mem::take(&mut self.asked));
        if !self.state.read().tts_enabled {
            self.left();
            return;
        }
        let Some(tree) = &output.platform_output.accesskit_update else {
            // Never switched off again: a screen reader may be using it. When one ends, eframe does
            // that, and the next frame comes here.
            ctx.enable_accesskit();
            ctx.request_repaint();
            return;
        };
        let (now, front, touched, hotkey) = ctx.input(|i| {
            let by = |e: &Event| match e {
                Event::Key { key, pressed, .. } => *pressed && !is_modifier(*key),
                Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) | Event::AccessKitActionRequest(_) => true,
                _ => false,
            };
            let mouse = i.pointer.any_down() || i.pointer.any_released();
            let front = i.viewport().focused == Some(true) && i.viewport().minimized != Some(true);
            // They can come and go within one frame.
            let ours = |m: egui::Modifiers| m.ctrl && m.alt && m.shift;
            let hotkey = ours(i.modifiers)
                || i.raw.events.iter().any(|e| matches!(e, Event::ModifiersChanged(m) if ours(*m)));
            (Duration::from_secs_f64(i.time), front, mouse || i.raw.events.iter().any(by), hotkey)
        });
        match self.say.frame(now, Seen { front, touched, hotkey, called, asked, focus: heard(tree) }) {
            Next::Nothing => {}
            Next::Again(after) => ctx.request_repaint_after(after),
            Next::Say { quiet, arrived, entered, control, before } => {
                let (at, title) = (Instant::now(), self.title.into());
                self.events.publish(CoreEvent::ToolbarControl { at, title, quiet, arrived, entered, control, before });
            }
        }
    }
}

/// egui reports these as keys too. A hotkey of ours is only these to the toolbar: Windows takes the
/// last key.
fn is_modifier(key: Key) -> bool {
    use Key::{AltLeft, AltRight, ControlLeft, ControlRight, ShiftLeft, ShiftRight, SuperLeft, SuperRight};
    matches!(key, AltLeft | AltRight | ControlLeft | ControlRight | ShiftLeft | ShiftRight | SuperLeft | SuperRight)
}

fn heard(tree: &accesskit::TreeUpdate) -> Option<Heard> {
    let node = |id| tree.nodes.iter().find(|(n, _)| *n == id).map(|(_, node)| node);
    let focused = node(tree.focus)?;
    if focused.role() == accesskit::Role::Window {
        return None;
    }
    let (mut groups, mut size, mut at) = (Vec::new(), None, tree.focus);
    while let Some((id, around)) = tree.nodes.iter().find(|(_, n)| n.children().contains(&at)) {
        use accesskit::Role::{Group, ListBox, RadioGroup};
        if let (Group | ListBox | RadioGroup, Some(name)) = (around.role(), around.label()) {
            groups.push((*id, name.to_owned()));
        }
        size = size.or(around.size_of_set());
        at = *id;
    }
    groups.reverse();
    Some(Heard { id: tree.focus, groups, control: control(focused, size) })
}

/// A control in cv-core's terms. `size`: of the set it is one of.
fn control(node: &accesskit::Node, size: Option<usize>) -> Control {
    use accesskit::Role as R;
    let role = match node.role() {
        R::Button => Role::Button,
        R::CheckBox => Role::CheckBox,
        R::RadioButton => Role::RadioButton,
        R::Slider => Role::Slider,
        R::SpinButton | R::TextInput | R::PasswordInput => Role::Edit,
        R::Tab => Role::TabItem,
        R::ListItem => Role::ListItem,
        _ => Role::Custom,
    };
    let name = node.label().unwrap_or_default();
    let mut c = Control::new(name, role, FocusSource::Toolbar);
    c.states.enabled = Some(!node.is_disabled());
    c.states.selected = node.is_selected();
    c.states.password = if node.role() == R::PasswordInput { Password::Yes } else { Password::No };
    c.position = node.position_in_set().zip(size).and_then(|(at, size)| {
        Position::from_raw(i32::try_from(at + 1).ok()?, i32::try_from(size).ok()?)
    });
    // A button says in words what its pressed look shows, and is not "checked".
    let pressed = match node.toggled() {
        _ if role != Role::Button => None,
        Some(accesskit::Toggled::True) => Some("On"),
        Some(_) => Some("Off"),
        None => None,
    };
    let described = node.description().or(pressed);
    if role != Role::Button {
        c.states.checked = node.toggled().map(|t| match t {
            accesskit::Toggled::True => Checked::On,
            accesskit::Toggled::False => Checked::Off,
            accesskit::Toggled::Mixed => Checked::Mixed,
        });
    }
    let number = || node.numeric_value().map(|v| ((v * 100.0).round() / 100.0).to_string());
    c.value = if c.states.password != Password::No {
        Value::Withheld
    } else {
        let value = described.or(node.value()).map(str::to_owned).or_else(number);
        value.map_or(Value::None, Value::Text)
    };
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(id: u64, groups: &[&str], value: &str) -> Option<Heard> {
        let mut control = Control::new(format!("control {id}"), Role::Button, FocusSource::Toolbar);
        control.value = Value::Text(value.into());
        let groups = groups.iter().map(|g| (accesskit::NodeId(1000 + g.len() as u64), g.to_string())).collect();
        Some(Heard { id: accesskit::NodeId(id), groups, control })
    }

    fn front(focus: Option<Heard>) -> Seen {
        Seen { front: true, focus, ..Seen::default() }
    }

    const T: Duration = Duration::from_secs(5);

    /// What is said once it has stood long enough.
    fn twice(s: &mut Say, now: Duration, seen: Seen) -> Next {
        assert_eq!(s.frame(now, seen.clone()), Next::Again(SETTLE));
        s.frame(now + SETTLE, Seen { touched: false, hotkey: false, called: false, ..seen })
    }

    #[test]
    fn it_says_where_the_keyboard_is_and_then_what_it_goes_to() {
        let (mut s, t) = (Say::default(), T);
        let Next::Say { arrived: true, entered, before: None, .. } = twice(&mut s, t, front(on(1, &[], "Off"))) else {
            panic!()
        };
        assert!(entered.is_empty());
        assert_eq!(s.frame(t, front(on(1, &[], "Off"))), Next::Nothing, "once");
        let Next::Say { arrived: false, entered, before: None, .. } = twice(&mut s, t, front(on(2, &["a", "bb"], "")))
        else {
            panic!()
        };
        assert_eq!(entered, ["a", "bb"]);
        let Next::Say { entered, .. } = twice(&mut s, t, front(on(3, &["a", "ccc"], ""))) else { panic!() };
        assert_eq!(entered, ["ccc"], "it was in the other one already");
        assert_eq!(s.frame(t, Seen::default()), Next::Nothing, "left");
        assert!(matches!(twice(&mut s, t, front(on(3, &["a"], ""))), Next::Say { arrived: true, .. }));
        let called = Seen { called: true, ..front(on(3, &["a"], "")) };
        assert!(matches!(twice(&mut s, t, called), Next::Say { arrived: true, .. }), "already in front");
    }

    #[test]
    fn a_change_is_said_after_a_key_and_not_after_a_hotkey() {
        let (mut s, t) = (Say::default(), T);
        twice(&mut s, t, front(on(1, &[], "Off")));
        let pressed = Seen { touched: true, ..front(on(1, &[], "On")) };
        let Next::Say { quiet: false, before: Some(before), control, .. } = twice(&mut s, t, pressed.clone()) else { panic!() };
        assert_eq!((before.value, control.value), (Value::Text("Off".into()), Value::Text("On".into())));
        let later = t + TOUCHED + Duration::from_millis(1);
        let Next::Say { quiet: true, control, .. } = twice(&mut s, later, front(on(1, &[], "Off"))) else { panic!() };
        assert_eq!(control.value, Value::Text("Off".into()), "say again has to know");
        assert_eq!(s.frame(later, front(on(1, &[], "Off"))), Next::Nothing);
        // A hotkey right after a key press.
        s.frame(later, Seen { touched: true, ..front(on(1, &[], "Off")) });
        assert!(matches!(twice(&mut s, later, Seen { hotkey: true, ..pressed }), Next::Say { quiet: true, .. }));
    }

    #[test]
    fn a_hotkey_that_chooses_another_one_in_a_group_is_not_said_here() {
        let (mut s, t) = (Say::default(), T);
        twice(&mut s, t, front(on(1, &["a"], "")));
        let hotkey = Seen { hotkey: true, ..front(on(2, &["a"], "")) };
        assert!(matches!(twice(&mut s, t, hotkey.clone()), Next::Say { quiet: true, .. }));
        let arrow = Seen { touched: true, ..front(on(1, &["a"], "")) };
        assert!(matches!(twice(&mut s, t, arrow), Next::Say { quiet: false, .. }));
        // The one that brings the toolbar back.
        let back = Seen { called: true, ..hotkey };
        assert!(matches!(twice(&mut s, t, back), Next::Say { quiet: false, arrived: true, .. }));
    }

    #[test]
    fn a_held_key_is_said_when_it_rests() {
        let (mut s, mut t) = (Say::default(), T);
        twice(&mut s, t, front(on(1, &[], "0")));
        for value in 1..30 {
            t += Duration::from_millis(33);
            let seen = Seen { touched: true, ..front(on(1, &[], &value.to_string())) };
            assert_eq!(s.frame(t, seen), Next::Again(SETTLE));
        }
        t += Duration::from_millis(50);
        assert_eq!(s.frame(t, front(on(1, &[], "29"))), Next::Again(Duration::from_millis(10)));
        t += Duration::from_millis(10);
        assert!(matches!(s.frame(t, front(on(1, &[], "29"))), Next::Say { quiet: false, .. }));
    }

    #[test]
    fn what_lasts_one_frame_is_not_said() {
        let (mut s, t) = (Say::default(), T);
        twice(&mut s, t, front(on(1, &[], "closed")));
        assert_eq!(s.frame(t, front(on(1, &[], "open"))), Next::Again(SETTLE));
        assert!(matches!(twice(&mut s, t, front(on(2, &["a"], ""))), Next::Say { before: None, .. }));
    }

    #[test]
    fn a_test_of_the_voice_is_not_cut_off_by_its_button() {
        let (mut s, t) = (Say::default(), T);
        twice(&mut s, t, front(on(1, &[], "")));
        let asked = s.frame(t, Seen { asked: true, touched: true, ..front(on(2, &[], "")) });
        assert!(matches!(asked, Next::Say { quiet: true, .. }));
        assert_eq!(s.frame(t, front(on(2, &[], ""))), Next::Nothing);
    }

    #[test]
    fn a_secret_is_never_handed_on() {
        let mut node = accesskit::Node::new(accesskit::Role::PasswordInput);
        node.set_label("Key");
        node.set_value("hunter2");
        let c = control(&node, None);
        assert_eq!((c.states.password, c.value), (Password::Yes, Value::Withheld));
    }
}
