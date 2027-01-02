//! Whether the magnified view shows the words of every control (ADR 0078, roadmap 19.2): the keyboard goes
//! through all of them, and the view goes along as it does in the app.

use std::collections::BTreeSet;
use std::time::Instant;

use cv_core::tracking::Tracker;
use cv_core::{ColorFilter, CoreEvent, DisplayMode, Edge, Interpolation, ScreenPoint, ScreenRect};
use cv_core::{MouseEchoMode, TypingEchoMode};
use egui::{Id, Rect, Shape, pos2};

use super::*;

/// The owner's view: 14x, docked over 75% of a 2560 by 1440 screen. In physical pixels.
const VIEW: Vec2 = vec2(2560.0 / 14.0, 1080.0 / 14.0);
/// How much of a long name has to be in view, in points.
const START: f32 = 100.0;

/// What the magnified view shows when the keyboard comes to the control that has it, in the window's
/// points. cv-core's own `Tracker` says where the view goes.
pub fn view(h: &Harness<Rig>) -> Rect {
    // Away from the edges of the screen, where the view would stop.
    const WINDOW: Vec2 = vec2(1000.0, 1000.0);
    let scale = h.ctx.pixels_per_point();
    let (_, part) = h.state().bar.focused(&h.ctx).expect("a control with the focus");
    // As app.rs does.
    let at = part.translate(WINDOW) * scale;
    let rect = ScreenRect {
        left: at.left().round() as i32,
        top: at.top().round() as i32,
        width: at.width().round() as u32,
        height: at.height().round() as u32,
    };
    let now = Instant::now();
    let shown = CoreEvent::ToolbarFocus { at: now, rect: Some(rect) };
    let (x, y) = Tracker::new().update(now, ScreenPoint { x: 0, y: 0 }, [shown], (VIEW.x, VIEW.y));
    (Rect::from_center_size(pos2(x, y), VIEW) / scale).translate(-WINDOW)
}

/// A text on the toolbar.
struct Text {
    text: String,
    rows: Vec<Rect>,
    /// Outside this it is scrolled away.
    clip: Rect,
}

/// What is drawn inside `control`: its texts, and the rectangle of its icon.
fn drawn(h: &Harness<Rig>, control: Rect) -> (Vec<Text>, Option<Rect>) {
    let (mut texts, mut icon) = (Vec::new(), None::<Rect>);
    for clipped in &h.output().shapes {
        let around = clipped.shape.visual_bounding_rect();
        match &clipped.shape {
            // What is scrolled under Menu and the tabs is not theirs.
            Shape::Text(t) if control.intersect(clipped.clip_rect).contains(around.center()) => {
                let rows = t.galley.rows.iter().map(|r| r.rect().translate(t.pos.to_vec2())).collect();
                texts.push(Text { text: t.galley.text().to_owned(), rows, clip: clipped.clip_rect });
            }
            Shape::Path(_) if control.contains_rect(around) => icon = Some(icon.map_or(around, |i| i.union(around))),
            _ => {}
        }
    }
    (texts, icon)
}

/// The text that names a number box: what its name ends with, drawn nearest to it. It is not inside the
/// box, so the view has to show it too.
fn name_beside(h: &Harness<Rig>, name: &str, control: Rect) -> Option<Text> {
    let name = name.to_lowercase();
    let (texts, _) = drawn(h, Rect::EVERYTHING);
    let named = texts.into_iter().filter(|t| !t.text.is_empty() && name.ends_with(&t.text.to_lowercase()));
    let far = |t: &Text| (t.rows[0].center() - control.center()).length();
    named.min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// What of the control with the keyboard focus the view at 14x does not show and has to: `None` when all
/// of it is there. That is every text on it, or the first 100 points of one that is a choice, a line of
/// a list or longer than the view; and the icon of a control without text. Of a line of a list only what
/// it does and its keys: a third line, which says what is wrong, is partly cut off at 14x.
pub fn not_in_view(h: &Harness<Rig>) -> Option<String> {
    let (id, _) = h.state().bar.focused(&h.ctx).expect("a control with the focus");
    let (role, name) = role_and_name(h);
    let control = h.ctx.read_response(id).expect("drawn").rect;
    let view = view(h);
    let (mut texts, icon) = drawn(h, control);
    if role == Role::SpinButton && name != "Zoom" {
        match name_beside(h, &name, control) {
            Some(beside) => texts.push(beside),
            None => return Some(format!("{role:?} {name}: no name is drawn beside it")),
        }
    }
    // Of an arrow also the name of its button, else it can't be told whose arrow it is.
    let arrow = name.split_once(" settings, ").filter(|_| role == Role::Button);
    if let Some((button, _)) = arrow {
        match name_beside(h, button, control) {
            Some(beside) => texts.push(beside),
            None => return Some(format!("{role:?} {name}: its button has no name")),
        }
    }
    let only_start = matches!(role, Role::RadioButton | Role::CheckBox | Role::ListItem);
    if role == Role::ListItem {
        texts.truncate(2);
    }
    // The magnifier goes to whole pixels.
    let view = view.expand(0.5);
    let mut parts: Vec<(String, Rect, Rect)> = Vec::new();
    for Text { text, rows, clip } in texts {
        let clip = clip.expand(0.5);
        let Some(mut first) = rows.first().copied() else { continue };
        let whole = rows.iter().fold(first, |all, row| all.union(*row));
        if only_start || whole.width() > view.width() {
            first.max.x = first.max.x.min(first.min.x + START);
            parts.push((text, first, clip));
        } else {
            parts.push((text, whole, clip));
        }
    }
    if parts.is_empty() || arrow.is_some() {
        // Of an arrow all of it, else the ring around the button's half would not be told from its own.
        let all = if arrow.is_some() { Some(control) } else { icon };
        // In height it is a whole button, which does not fit.
        let all = all.zip(icon).map(|(wide, icon)| Rect::from_x_y_ranges(wide.x_range(), icon.y_range()));
        parts.extend(all.map(|i| ("its icon".to_owned(), i, Rect::EVERYTHING)));
    }
    if parts.is_empty() {
        return Some(format!("{role:?} {name}: nothing is drawn on it"));
    }
    let cut: Vec<String> = parts
        .iter()
        .filter(|(_, part, clip)| !view.intersect(*clip).contains_rect(*part))
        .map(|(text, part, clip)| {
            let seen = view.intersect(*clip).intersect(*part);
            let (wide, high) = (seen.width().max(0.0) / part.width(), seen.height().max(0.0) / part.height());
            format!("{text:?}: {:.0}% of its width and {:.0}% of its height are in view", wide * 100.0, high * 100.0)
        })
        .collect();
    (!cut.is_empty()).then(|| format!("{role:?} {name}: {}", cut.join("; ")))
}

fn role_and_name(h: &Harness<Rig>) -> (Role, String) {
    let node = h.root().children_recursive().find(|n| n.is_focused()).expect("a control with the focus");
    (node.accesskit_node().role(), node.accesskit_node().label().unwrap_or_default())
}

/// What one way round found.
#[derive(Default)]
pub struct Walk {
    /// The controls that were reached: see [`named`].
    pub reached: BTreeSet<String>,
    /// What the view did not show.
    pub cut: Vec<String>,
}

impl Walk {
    fn look(&mut self, h: &Harness<Rig>) -> Id {
        let node = h.root().children_recursive().find(|n| n.is_focused()).expect("a control with the focus");
        if self.reached.insert(named(&node)) {
            self.cut.extend(not_in_view(h));
        }
        h.state().bar.focused(&h.ctx).expect("a control with the focus").0
    }

    /// From the control with the focus by Tab until it is there again, and by the arrow keys through each
    /// group of choices and each list on the way.
    pub fn round(h: &mut Harness<Rig>) -> Self {
        let mut walk = Self::default();
        let start = walk.look(h);
        for _ in 0..80 {
            let first = walk.look(h);
            let arrow = match role_and_name(h).0 {
                Role::RadioButton => Some(Key::ArrowRight),
                Role::ListItem => Some(Key::ArrowDown),
                _ => None,
            };
            let mut at = first;
            while let Some(arrow) = arrow {
                press(h, arrow);
                let next = walk.look(h);
                // Round a group, or at the end of a list.
                if next == first || next == at {
                    break;
                }
                at = next;
            }
            press(h, Key::Tab);
            if h.state().bar.focused(&h.ctx).map(|f| f.0) == Some(start) {
                return walk;
            }
        }
        panic!("Tab never comes back: {:?}", walk.reached);
    }
}

/// Two settings with the longest texts, in which between them nothing is greyed.
fn busy() -> [AppState; 2] {
    let one = AppState {
        enabled: true,
        zoom: 12.5,
        display_mode: DisplayMode::Docked(Edge::Bottom),
        color_filter: ColorFilter::GreyscaleInverted,
        interpolation: Interpolation::Bicubic,
        sharpen_text: true,
        // A colour without a name.
        pointer_fill: [1, 2, 3],
        tts_read_highlight_colour: [1, 2, 3],
        tts_typing_echo: TypingEchoMode::Both,
        tts_mouse_echo: MouseEchoMode::Line,
        ..AppState::default()
    };
    let other = AppState {
        display_mode: DisplayMode::Docked(Edge::Right),
        color_filter: ColorFilter::Greyscale,
        interpolation: Interpolation::CleanEdge,
        pointer_outline_colour: [1, 2, 3],
        tts_typing_echo: TypingEchoMode::Characters,
        tts_mouse_echo: MouseEchoMode::Word,
        ..one.clone()
    };
    [one, other]
}

fn busy_rig(s: AppState) -> Rig {
    use cv_core::voice::{Engine, SpeechState, VoiceId, VoiceInfo};
    let voice = |engine, name: &str, language: &str| VoiceInfo {
        id: VoiceId { engine, id: name.into() },
        name: name.into(),
        language: language.into(),
    };
    let voices = vec![
        voice(Engine::OneCore, "Microsoft Hazel", "en-GB"),
        voice(Engine::Sapi, LONG, "en-GB"),
        voice(Engine::Sapi, "Microsoft Hedda Desktop - German", "de-DE"),
    ];
    // So that "More voices" is there.
    let display_language = "en-GB".into();
    let speaking_with = Some(voices[0].id.clone());
    let speech = SpeechStatus { state: SpeechState::On, voices, speaking_with, display_language, ..SpeechStatus::default() };
    let failures = vec!["Ctrl+Alt+Shift+Up: in use by another program".into()];
    let autostart = cv_core::toolbar::Autostart::SwitchedOffInWindows;
    Rig { speech, failures, autostart, trouble: Some(cv_core::picture::Trouble::Capture), ..Rig::new(s) }
}

/// Opens `area` by keyboard, on whichever tab or in the Menu. "": nothing is open.
fn go(h: &mut Harness<Rig>, tab: &str, area: &str) {
    h.get_by_role_and_label(Role::Tab, tab).focus();
    h.run();
    press(h, Key::Enter);
    match area {
        "" => {}
        "Menu" => enter(h, "Menu, closed"),
        "Picture and text" => enter(h, "Picture and text, closed"),
        "Toolbar size and contrast" | "Hotkeys" | "Starting" | "Reset settings" | "About" => {
            enter(h, "Menu, closed");
            enter(h, area);
        }
        _ => enter(h, &format!("{area} settings, closed")),
    }
}

/// Everything there is to open, by tab.
fn places() -> Vec<(&'static str, &'static str)> {
    let mut all: Vec<_> = [
        "", "Menu", "Picture and text", "Toolbar size and contrast", "Hotkeys", "Starting", "Reset settings", "About", "Window", "Colour",
        "Pointer",
    ]
        .map(|area| ("Magnifier", area))
        .into();
    if cfg!(feature = "tts") {
        all.extend(["", "Speech", "Typing echo", "Mouse echo", "Follow word"].map(|area| ("Reader", area)));
    }
    all
}

#[test]
fn the_words_of_every_control_are_in_view_at_14x() {
    // Side by side, because it is thousands of frames.
    let found: Vec<(String, Walk, Vec<String>)> = std::thread::scope(|scope| {
        let walks: Vec<_> = places()
            .into_iter()
            .map(|(tab, area)| {
                scope.spawn(move || {
                    busy().map(|s| {
                        let mut h = busy_rig(s).sized(vec2(look::WIDTH, 860.0));
                        go(&mut h, tab, area);
                        let walk = Walk::round(&mut h);
                        (format!("{tab}, {area}"), walk, everything(&h))
                    })
                })
            })
            .collect();
        walks.into_iter().flat_map(|w| w.join().expect("a way round")).collect()
    });
    let mut cut = BTreeSet::new();
    for pair in found.chunks(2) {
        let reached: BTreeSet<_> = pair.iter().flat_map(|(_, walk, _)| walk.reached.iter()).collect();
        for (place, walk, all) in pair {
            let missed: Vec<_> = all.iter().filter(|c| !reached.contains(c)).collect();
            assert!(missed.is_empty(), "{place}: the keyboard never came to {missed:?}");
            cut.extend(walk.cut.iter().cloned());
        }
    }
    let cut: Vec<_> = cut.into_iter().collect();
    assert!(cut.is_empty(), "{} are cut off:\n{}", cut.len(), cut.join("\n"));
}

/// "Role name in group": two colours have choices of the same names.
fn named(node: &egui_kittest::Node) -> String {
    let node = node.accesskit_node();
    let mut group = node.parent();
    while let Some(around) = group.filter(|g| g.label().is_none_or(|l| l.is_empty())) {
        group = around.parent();
    }
    let group = group.and_then(|g| g.label()).unwrap_or_default();
    format!("{:?} {} in {group}", node.role(), node.label().unwrap_or_default())
}

/// Every control and every line of a list, greyed ones too: see [`named`].
fn everything(h: &Harness<Rig>) -> Vec<String> {
    let all = h.root().children_recursive().filter(|n| {
        let n = n.accesskit_node();
        !n.is_hidden() && (CONTROLS.contains(&n.role()) || n.role() == Role::ListItem)
    });
    all.map(|n| named(&n)).collect()
}

/// The hotkeys list: what each does, its keys under it and then what is wrong, all from the same left edge.
#[test]
fn a_hotkey_says_first_what_it_does_and_under_it_the_keys() {
    let mut h = busy_rig(AppState::default()).sized(vec2(look::WIDTH, 2000.0));
    go(&mut h, "Magnifier", "Hotkeys");
    let lines: Vec<Vec<Text>> = h.query_all_by_role(Role::ListItem).map(|n| drawn(&h, n.rect()).0).collect();
    let text = |line: &[Text]| line.iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    assert_eq!(text(&lines[0]), ["Magnifier on and off", "Ctrl+Alt+Shift+Z"]);
    assert_eq!(text(&lines[1]), ["Zoom in", "Ctrl+Alt+Shift+Up", "Does not work: in use by another program."]);
    for line in &lines {
        for pair in line.windows(2) {
            let (above, below) = (pair[0].rows[0], pair[1].rows[0]);
            assert!(above.bottom() <= below.top() + 0.5 && above.left() == below.left(), "{:?}", text(line));
        }
    }
}

/// What the view at 14x shows of a dozen controls, half as big as on the screen:
/// `CV_SHOTS=<folder> cargo test -p app pictures_of_19_2 -- --ignored`
#[test]
#[ignore = "writes pictures"]
fn pictures_of_19_2() {
    use image::imageops::{FilterType, overlay, resize};
    let Some(dir) = std::env::var_os("CV_SHOTS") else { return };
    for (file, tab, area, name) in [
        ("big-button", "Magnifier", "", "Window, docked bottom"),
        ("arrow", "Magnifier", "", "Window settings, closed"),
        ("arrow-long-name", "Reader", "", "Typing echo settings, closed"),
        ("zoom", "Magnifier", "", "Zoom"),
        ("zoom-1x", "Magnifier", "", "Zoom 1x"),
        ("tab", "Magnifier", "", "Reader"),
        ("menu", "Magnifier", "", "Menu, closed"),
        ("picture", "Magnifier", "", "Picture and text, closed"),
        ("reset", "Magnifier", "Reset settings", "Reset now"),
        ("start-with-windows", "Magnifier", "Starting", "Start with Windows"),
        ("about", "Magnifier", "About", "Version: Clearview 0.1.0"),
        ("menu-entry", "Magnifier", "Menu", "Toolbar size and contrast"),
        ("hotkey", "Magnifier", "Hotkeys", "Ctrl+Alt+Shift+Z: Magnifier on and off"),
        ("hotkey-failed", "Magnifier", "Hotkeys", "Ctrl+Alt+Shift+Up: Zoom in. Does not work: in use by another program."),
        ("choice", "Magnifier", "Window", "Docked bottom"),
        ("colour", "Magnifier", "Pointer", "White"),
        ("box-to-tick", "Magnifier", "Window", "Move the panel to the monitor being magnified"),
        ("button-long-state", "Reader", "", "Typing echo"),
        ("reader-button", "Reader", "", "Follow word"),
        ("slider", "Reader", "Mouse echo", "Hover delay"),
        ("slider-colour", "Magnifier", "Pointer", "Fill colour, green"),
    ] {
        let [mut s, _] = busy();
        s.pointer_outline_colour = [255, 255, 255];
        s.tts_typing_echo = TypingEchoMode::Characters;
        let mut h = busy_rig(s).sized(vec2(look::WIDTH, 860.0));
        go(&mut h, tab, area);
        for _ in 0..40 {
            if role_and_name(&h).1 == name {
                break;
            }
            let down = role_and_name(&h).0 == Role::ListItem;
            press(&mut h, if down { Key::ArrowDown } else { Key::Tab });
        }
        assert_eq!(role_and_name(&h).1, name);
        h.remove_cursor();
        h.run();
        let view = view(&h);
        let whole = h.render().expect("a picture");
        // Around the window is a grey desktop.
        let (wide, high) = (VIEW.x.round() as u32, VIEW.y.round() as u32);
        let mut seen = image::RgbaImage::from_pixel(wide, high, image::Rgba([90, 90, 90, 255]));
        overlay(&mut seen, &whole, -(view.left().round() as i64), -(view.top().round() as i64));
        let big = resize(&seen, 1280, 540, FilterType::CatmullRom);
        big.save(std::path::Path::new(&dir).join(format!("19.2-{file}.png"))).expect("saved");
    }
}
