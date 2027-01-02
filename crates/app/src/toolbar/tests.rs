//! The toolbar run by `egui_kittest`: the real code without a window. Names, roles and states are what
//! AccessKit hands to Windows.

mod colour_pointer_focus;
#[cfg(feature = "tts")]
mod reader;
#[cfg(feature = "tts")]
mod say;

use cv_core::toolbar::Autostart;
use cv_core::{AppState, SpeechStatus, picture::Trouble};
use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::{Area, Around, Request, Toolbar, look};

mod high_zoom;
mod size_contrast;
mod sliders;
mod window;

pub struct Rig {
    pub bar: Toolbar,
    pub s: AppState,
    pub speech: SpeechStatus,
    pub failures: Vec<String>,
    pub trouble: Option<Trouble>,
    pub asked: Vec<Request>,
    pub autostart: Autostart,
    /// What Windows makes of a change of it.
    pub autostart_answer: Option<Autostart>,
    pub palette: look::Palette,
    font: bool,
}

impl Rig {
    pub fn new(s: AppState) -> Self {
        Self {
            bar: Toolbar::default(),
            s,
            speech: SpeechStatus::default(),
            failures: Vec::new(),
            trouble: None,
            asked: Vec::new(),
            autostart: Autostart::Off,
            autostart_answer: None,
            palette: look::DARK,
            font: false,
        }
    }

    pub fn harness(self) -> Harness<'static, Rig> {
        self.sized(vec2(look::WIDTH, 700.0))
    }

    pub fn sized(self, size: Vec2) -> Harness<'static, Rig> {
        let mut h = Harness::builder().with_size(size).build_ui_state(
            |ui, rig: &mut Rig| {
                if !rig.font {
                    rig.font = true;
                    look::install_font(ui.ctx(), crate::platform::ui_font());
                }
                look::apply(ui.ctx(), look::with_contrast(rig.palette, rig.s.toolbar_contrast.is_on(false)));
                egui::CentralPanel::default().show(ui, |ui| {
                    let around = Around { failures: &rig.failures, trouble: rig.trouble, speech: &rig.speech, autostart: rig.autostart };
                    // On a copy that is written back, as app does it.
                    let before = rig.s.clone();
                    let mut s = before.clone();
                    let asked = rig.bar.show(ui, &mut s, &around);
                    crate::app::apply_changes(&mut rig.s, &before, &s);
                    if asked.iter().any(|a| matches!(a, Request::StartWithWindows(_))) {
                        rig.autostart = rig.autostart_answer.unwrap_or(rig.autostart);
                    }
                    rig.asked.extend(asked);
                });
                // As app.rs does.
                ui.ctx().set_zoom_factor(rig.s.toolbar_size.scale());
            },
            self,
        );
        h.run();
        h
    }
}

fn rig() -> Harness<'static, Rig> {
    Rig::new(AppState::default()).harness()
}

const CONTROLS: [Role; 6] = [
    Role::Button,
    Role::Tab,
    Role::SpinButton,
    Role::CheckBox,
    Role::RadioButton,
    Role::Slider,
];

/// Every control a screen reader finds, as "Role name", in the order it is drawn.
pub fn controls(h: &Harness<Rig>) -> Vec<String> {
    h.root()
        .children_recursive()
        .filter(|n| CONTROLS.contains(&n.accesskit_node().role()))
        .map(|n| format!("{:?} {}", n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default()))
        .collect()
}

pub fn focused(h: &Harness<Rig>) -> String {
    let node = h.root().children_recursive().find(|n| n.is_focused());
    node.and_then(|n| n.accesskit_node().label()).unwrap_or_default()
}

pub fn press(h: &mut Harness<Rig>, key: Key) {
    h.key_press(key);
    h.run();
}

/// Presses the control with the keyboard.
pub fn enter(h: &mut Harness<Rig>, name: &str) {
    h.get_by_label(name).focus();
    h.run();
    press(h, Key::Enter);
}

/// In a group of choices that has the focus: presses Right until `name` has it.
pub fn arrow_to(h: &mut Harness<Rig>, name: &str) {
    for _ in 0..12 {
        if focused(h) == name {
            return;
        }
        press(h, Key::ArrowRight);
    }
    panic!("Right never comes to {name}");
}

pub fn click(h: &mut Harness<Rig>, name: &str) {
    h.get_by_label(name).click();
    h.run();
}

#[test]
fn every_control_has_a_role_and_a_name() {
    let h = rig();
    let all = controls(&h);
    assert_eq!(
        all,
        [
            "Button Menu, closed",
            "Tab Magnifier",
            "Tab Reader",
            "Button Magnifier",
            "Button Zoom out",
            "SpinButton Zoom",
            "Button Zoom in",
            "Button Zoom 1x",
            "Button Window, full screen",
            "Button Window settings, closed",
            "Button Colour",
            "Button Colour settings, closed",
            "Button Picture and text, closed",
            "Button Pointer, real shape",
            "Button Pointer settings, closed",
            "Button Follow keyboard focus",
        ]
    );
}

#[test]
fn the_containers_say_what_they_are() {
    let h = rig();
    let tabs = h.get_by_role(Role::TabList);
    assert!(tabs.children().any(|n| n.accesskit_node().role() == Role::Tab), "the tabs are in the tab list");
    let bar = h.get_by_role(Role::Toolbar);
    assert_eq!(bar.accesskit_node().label().as_deref(), Some("Magnifier"));
    assert!(bar.children_recursive().any(|n| n.accesskit_node().role() == Role::SpinButton));
}

#[test]
fn the_chosen_tab_is_selected_and_an_empty_one_is_hidden() {
    let h = rig();
    let selected = |name| h.get_by_role_and_label(Role::Tab, name).accesskit_node().is_selected();
    assert_eq!(selected("Magnifier"), Some(true));
    #[cfg(feature = "tts")]
    assert_eq!(selected("Reader"), Some(false));
    assert!(h.query_by_label("Tools").is_none());
}

#[test]
fn on_and_off_is_a_toggle_state() {
    let mut h = rig();
    let state = |h: &Harness<Rig>| {
        let node = h.get_by_role_and_label(Role::Button, "Magnifier");
        (node.accesskit_node().toggled(), node.accesskit_node().description())
    };
    assert_eq!(state(&h), (Some(Toggled::False), None));
    h.get_by_role_and_label(Role::Button, "Magnifier").click();
    h.run();
    assert!(h.state().s.enabled);
    assert_eq!(state(&h), (Some(Toggled::True), None));
}

#[test]
fn the_magnifier_button_has_the_focus_at_the_start_and_space_switches_it() {
    let mut h = rig();
    assert_eq!(focused(&h), "Magnifier");
    press(&mut h, Key::Space);
    assert!(h.state().s.enabled);
}

#[test]
fn tab_goes_through_everything_and_round() {
    let mut h = rig();
    let mut seen = Vec::new();
    for _ in 0..17 {
        press(&mut h, Key::Tab);
        seen.push(focused(&h));
    }
    assert_eq!(
        seen,
        [
            "Zoom out",
            "Zoom",
            "Zoom in",
            "Zoom 1x",
            "Window, full screen",
            "Window settings, closed",
            "Colour",
            "Colour settings, closed",
            "Picture and text, closed",
            "Pointer, real shape",
            "Pointer settings, closed",
            "Follow keyboard focus",
            "Menu, closed",
            "Magnifier",
            "Reader",
            "Magnifier",
            "Zoom out",
        ],
        "the two tabs, then the button Magnifier"
    );
}

#[test]
fn a_mouse_click_takes_the_focus() {
    let mut h = rig();
    click(&mut h, "Zoom in");
    assert_eq!(focused(&h), "Zoom in");
}

#[test]
fn zoom_by_buttons_and_arrows_takes_the_hotkeys_steps() {
    let mut h = rig();
    click(&mut h, "Zoom in");
    assert_eq!(h.state().s.zoom, 2.5);
    h.get_by_label("Zoom").focus();
    h.run();
    for _ in 0..4 {
        press(&mut h, Key::ArrowUp);
    }
    assert_eq!(h.state().s.zoom, 5.0, "3, 3.5, 4, then whole steps");
    press(&mut h, Key::ArrowDown);
    assert_eq!(h.state().s.zoom, 4.0);
    assert_eq!(focused(&h), "Zoom");
}

#[test]
fn the_zoom_box_stands_in_line_with_minus_and_plus() {
    let mut h = rig();
    for _ in 0..2 {
        let all = ["Zoom out", "Zoom", "Zoom in"].map(|name| h.get_by_label(name).rect().y_range());
        assert_eq!(all, [all[0]; 3]);
        // And while typing.
        h.get_by_label("Zoom").focus();
        h.run();
    }
}

fn type_zoom(h: &mut Harness<Rig>, text: &str) {
    h.get_by_label("Zoom").focus();
    h.run();
    h.get_by_label("Zoom").type_text(text);
    h.run();
}

#[test]
fn a_typed_zoom_counts_on_enter_and_not_digit_by_digit() {
    let mut h = rig();
    type_zoom(&mut h, "12");
    assert_eq!(h.state().s.zoom, 2.0, "still typing");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().s.zoom, 12.0);
    assert_eq!(focused(&h), "Zoom");
    // The next number takes the place of this one.
    h.get_by_label("Zoom").type_text("5");
    h.run();
    press(&mut h, Key::Enter);
    assert_eq!(h.state().s.zoom, 5.0);
}

#[test]
fn a_typed_zoom_counts_when_the_focus_leaves_and_stays_in_range() {
    let mut h = rig();
    type_zoom(&mut h, "99");
    press(&mut h, Key::Tab);
    assert_eq!(h.state().s.zoom, 20.0);
}

#[test]
fn esc_drops_a_typed_zoom() {
    let mut h = rig();
    type_zoom(&mut h, "12");
    press(&mut h, Key::Escape);
    assert_eq!(h.state().s.zoom, 2.0);
    assert_eq!(focused(&h), "Zoom");
    let shown = |h: &Harness<Rig>| h.get_by_label("Zoom").accesskit_node().value();
    assert_eq!(shown(&h).as_deref(), Some("2x"), "the box shows it too");
    press(&mut h, Key::Tab);
    assert_eq!(h.state().s.zoom, 2.0, "and does not take it after all");
    type_zoom(&mut h, "12");
    press(&mut h, Key::Escape);
    h.event(egui::Event::Text("5".into()));
    h.run();
    press(&mut h, Key::Enter);
    assert_eq!(h.state().s.zoom, 5.0, "the next one starts afresh");
    type_zoom(&mut h, "99");
    press(&mut h, Key::Enter);
    assert_eq!((h.state().s.zoom, shown(&h).as_deref()), (20.0, Some("20x")), "the box shows what it became");
    h.event(egui::Event::Text("7".into()));
    h.run();
    press(&mut h, Key::Enter);
    assert_eq!(h.state().s.zoom, 7.0);
    assert_eq!(focused(&h), "Zoom");
}

#[test]
fn one_x_goes_there_and_back() {
    let mut h = Rig::new(AppState { zoom: 10.0, ..AppState::default() }).harness();
    let on = |h: &Harness<Rig>| h.get_by_label("Zoom 1x").accesskit_node().toggled();
    assert_eq!(on(&h), Some(Toggled::False));
    click(&mut h, "Zoom 1x");
    assert_eq!((h.state().s.zoom, on(&h)), (1.0, Some(Toggled::True)));
    enter(&mut h, "Zoom 1x");
    assert_eq!((h.state().s.zoom, on(&h)), (10.0, Some(Toggled::False)));
}

#[test]
fn esc_closes_the_menu_first_and_then_minimises() {
    let mut h = rig();
    enter(&mut h, "Menu, closed");
    assert_eq!(h.state().bar.open, Some(Area::Menu));
    assert_eq!(focused(&h), "Toolbar size and contrast", "opened by keyboard: its first entry");
    press(&mut h, Key::Escape);
    assert_eq!(h.state().bar.open, None);
    assert_eq!(focused(&h), "Menu, closed");
    assert_eq!(h.state().asked, []);
    press(&mut h, Key::Escape);
    assert_eq!(h.state().asked, [Request::Minimise]);
    assert_eq!(focused(&h), "Menu, closed", "still there when it comes back");
}

#[test]
fn the_menu_opened_by_mouse_keeps_the_focus_on_menu() {
    let mut h = rig();
    click(&mut h, "Menu, closed");
    assert_eq!(focused(&h), "Menu, open");
    click(&mut h, "Menu, open");
    assert_eq!(h.state().bar.open, None);
}

#[test]
fn minimise_and_exit_ask_the_app() {
    let mut h = rig();
    click(&mut h, "Menu, closed");
    click(&mut h, "Exit");
    click(&mut h, "Minimise");
    assert_eq!(h.state().asked, [Request::Exit, Request::Minimise]);
    assert_eq!(h.state().bar.open, None);
}

#[test]
fn a_menu_page_opens_by_keyboard_and_esc_goes_back_to_menu() {
    let mut h = rig();
    enter(&mut h, "Menu, closed");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().bar.open, Some(Area::SizeContrast));
    assert_eq!(focused(&h), "Normal", "the chosen one of its first group");
    h.get_by_label("Menu, open");
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Menu, closed"));
}

/// ADR 0078.
#[test]
fn menu_goes_from_a_page_back_to_its_entries_and_then_closes() {
    let pages = [
        ("Toolbar size and contrast", Area::SizeContrast), ("Hotkeys", Area::Hotkeys), ("Reset settings", Area::Reset),
        ("Starting", Area::Starting), ("About", Area::About),
    ];
    for (entry, page) in pages {
        let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 1000.0));
        enter(&mut h, "Menu, closed");
        enter(&mut h, entry);
        assert_eq!(h.state().bar.open, Some(page));
        enter(&mut h, "Menu, open");
        assert_eq!((h.state().bar.open, focused(&h).as_str()), (Some(Area::Menu), entry), "where it was left");
        // And by mouse, which leaves the focus on Menu.
        click(&mut h, entry);
        click(&mut h, "Menu, open");
        assert_eq!((h.state().bar.open, focused(&h).as_str()), (Some(Area::Menu), "Menu, open"));
        press(&mut h, Key::Space);
        assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Menu, closed"));
        // Opened anew it starts at the first again, also after the settings of a button.
        click(&mut h, "Colour settings, closed");
        enter(&mut h, "Menu, closed");
        assert_eq!((h.state().bar.open, focused(&h).as_str()), (Some(Area::Menu), "Toolbar size and contrast"));
        // Esc on a page still closes all of it.
        enter(&mut h, entry);
        press(&mut h, Key::Escape);
        assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Menu, closed"));
    }
}

#[test]
fn a_menu_page_opened_by_mouse_gives_the_focus_to_menu() {
    let mut h = rig();
    click(&mut h, "Menu, closed");
    click(&mut h, "Hotkeys");
    assert_eq!(focused(&h), "Menu, open", "the entry that was clicked is gone");
}

/// ADR 0079.
#[test]
fn the_picture_button_opens_and_closes_its_settings_and_changes_none() {
    let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 1000.0));
    enter(&mut h, "Picture and text, closed");
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (Some(Area::Picture), "Medium"));
    h.get_by_label("Menu, closed");
    let node = h.get_by_label("Picture and text, open");
    assert_eq!((node.accesskit_node().toggled(), node.accesskit_node().description()), (None, None), "neither on nor off");
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Picture and text, closed"));
    click(&mut h, "Picture and text, closed");
    assert_eq!(focused(&h), "Picture and text, open", "by mouse the focus stays on it");
    click(&mut h, "Picture and text, open");
    assert_eq!(h.state().bar.open, None);
    assert_eq!(h.state().s, AppState::default());
}

/// Also beside a scroll bar, at the width the window starts with.
#[test]
fn the_buttons_of_the_magnifier_tab_are_in_one_row() {
    let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 300.0));
    open(&mut h, "Pointer");
    h.get_by_label("Scroll bar");
    h.get_by_role_and_label(Role::Button, "Magnifier").focus();
    h.run();
    let top = |name| h.get_by_role_and_label(Role::Button, name).rect().top();
    for name in ["Zoom out", "Window, full screen", "Colour", "Picture and text, closed", "Pointer settings, open", "Follow keyboard focus"] {
        assert_eq!(top(name), top("Magnifier"), "{name}");
    }
}

/// ADR 0079: what is kept is cv-core's rule.
#[test]
fn a_reset_keeps_the_zoom_and_can_be_undone() {
    use cv_core::{ColorFilter, Edge, Interpolation};
    let mut mine = AppState {
        enabled: true,
        zoom: 14.0,
        color_filter: ColorFilter::Greyscale,
        interpolation: Interpolation::Sharp,
        tts_volume: 7,
        ..AppState::default()
    };
    mine.note_last_used();
    let mut h = Rig::new(mine.clone()).sized(vec2(look::WIDTH, 1000.0));
    enter(&mut h, "Menu, closed");
    enter(&mut h, "Reset settings");
    assert_eq!(focused(&h), "Reset now");
    assert_eq!(h.state().s, mine, "opening the page changes nothing");
    assert!(h.query_by_label("Undo reset").is_none());
    let place = h.get_by_label("Reset now").rect();
    press(&mut h, Key::Enter);
    let reset = AppState { interpolation: Interpolation::default(), tts_volume: AppState::default().tts_volume, ..mine.clone() };
    assert_eq!((&h.state().s, focused(&h).as_str()), (&reset, "Undo reset"));
    assert_eq!(h.get_by_label("Reset now").rect(), place, "nothing moved");
    // A second time, when there is nothing left to reset: what the first put away is still there.
    enter(&mut h, "Reset now");
    assert_eq!((&h.state().s, focused(&h).as_str()), (&reset, "Undo reset"));
    // Nor does it count that another edge was tried and left again: only the remembered edge differs.
    h.state_mut().s.last_edge = Edge::Left;
    enter(&mut h, "Reset now");
    assert_eq!((&h.state().s, focused(&h).as_str()), (&reset, "Undo reset"));
    // Still there after something else was open, and the zoom that was changed since is kept.
    press(&mut h, Key::Escape);
    h.state_mut().s.zoom = 3.0;
    open(&mut h, "Reset settings");
    enter(&mut h, "Undo reset");
    assert_eq!((h.state().s.clone(), focused(&h).as_str()), (AppState { zoom: 3.0, ..mine }, "Reset now"));
    assert!(h.query_by_label("Undo reset").is_none());
}

/// ADR 0082.
#[test]
fn starting_shows_what_windows_says_and_asks_for_the_change() {
    let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 1000.0));
    enter(&mut h, "Menu, closed");
    enter(&mut h, "Starting");
    assert_eq!(h.state().asked, [Request::ReadAutostart], "once, when it opens");
    assert_eq!(focused(&h), "Start with Windows");
    press(&mut h, Key::Space);
    assert_eq!(h.state().asked[1..], [Request::StartWithWindows(true)]);
    let shown = |h: &Harness<Rig>| h.get_by_label("Start with Windows").accesskit_node().toggled();
    assert_eq!(shown(&h), Some(Toggled::False), "as Windows says, not as it was pressed");
    h.state_mut().autostart = Autostart::On;
    h.run();
    assert_eq!(shown(&h), Some(Toggled::True));
    press(&mut h, Key::Space);
    assert_eq!(h.state().asked[2..], [Request::StartWithWindows(false)]);
    assert_eq!(h.state().s, AppState::default(), "none of our settings");

    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Start magnified");
    press(&mut h, Key::Space);
    assert_eq!(h.state().s, AppState { start_magnified: true, ..AppState::default() }, "and it does not magnify now");

    for (now, on) in [(Autostart::SwitchedOffInWindows, true), (Autostart::PathTooLong, false), (Autostart::Refused, false)] {
        h.state_mut().autostart = now;
        h.run();
        let node = h.get_by_label("Start with Windows");
        assert_eq!(node.accesskit_node().toggled(), Some(on.into()));
        assert_eq!(node.accesskit_node().description().as_deref(), now.problem());
        h.get_by_label(now.problem().unwrap());
    }
}

#[test]
fn about_says_the_version_and_the_build() {
    let mut h = rig();
    enter(&mut h, "Menu, closed");
    enter(&mut h, "About");
    assert_eq!(focused(&h), format!("Version: Clearview {}", env!("CARGO_PKG_VERSION")));
    // The tests run where the source is, so git knows the commit.
    press(&mut h, Key::ArrowDown);
    let build = focused(&h);
    let (day, id) = build.strip_prefix("Build: ").and_then(|b| b.split_once(' ')).expect("a day and a commit");
    assert!(day.len() == 10 && id.len() >= 7 && id.chars().all(|c| c.is_ascii_hexdigit()), "{build}");
}

/// Opens what a user calls `area`, on whichever tab or in the Menu.
fn open(h: &mut Harness<Rig>, area: &str) {
    if area == "Picture and text" {
        click(h, "Picture and text, closed");
    } else if ["Toolbar size and contrast", "Hotkeys", "Starting", "Reset settings", "About"].contains(&area) {
        click(h, "Menu, closed");
        click(h, area);
    } else if area == "Menu" {
        click(h, "Menu, closed");
    } else {
        let reader = ["Speech", "Typing echo", "Mouse echo", "Follow word"].contains(&area);
        h.get_by_role_and_label(Role::Tab, if reader { "Reader" } else { "Magnifier" }).click();
        h.run();
        click(h, &format!("{area} settings, closed"));
    }
}

const AREAS: [&str; 14] = [
    "Menu", "Picture and text", "Toolbar size and contrast", "Hotkeys", "Starting", "Reset settings", "About", "Window", "Colour",
    "Pointer", "Speech", "Typing echo", "Mouse echo", "Follow word",
];

/// Each control of the old settings panel, and where it is now (roadmap 17.4).
#[test]
fn every_setting_of_the_old_panel_has_a_place() {
    for (area, names) in [
        ("Window", "Full screen|Docked top|Docked bottom|Docked left|Docked right|Panel size|\
                    Move the panel to the monitor being magnified"),
        ("Colour", "None|Inverted|Greyscale|Greyscale inverted"),
        ("Pointer", "Real shape|Circle|Pointer size|Outline width|Fill colour|Outline colour|Custom colour"),
        ("Picture and text", "Follow speed|Soft|Medium|Sharp|Smooth edges|Edge smoothing|Sharpen text edges|\
                              Strength|Remove colour fringes from text|Redraw text from its font (Brave, Chrome, Edge)"),
        ("Speech", "Hazel|Volume|Speed|Brief|Normal|Full|Test voice|Stop"),
        ("Typing echo", "Off|Characters|Words|Characters and words"),
        ("Mouse echo", "Off|Word|Line|Hover delay"),
        ("Follow word", "Word|Line|Sentence|Paragraph|Off|Frame|Underline|Block|\
                     Highlight thickness|Highlight colour|Custom colour"),
    ] {
        let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 2000.0));
        h.state_mut().speech = voices();
        open(&mut h, area);
        for name in names.split('|') {
            assert!(h.query_all_by_label(name).next().is_some(), "{name} is not under {area}");
        }
    }
    // What is a button of its own.
    let mut h = rig();
    for name in ["Magnifier", "Zoom", "Follow keyboard focus"] {
        assert!(h.query_all_by_label(name).next().is_some(), "{name}");
    }
    click(&mut h, "Reader");
    for name in ["Speech", "Speak text cursor moves", "Follow word"] {
        assert!(h.query_all_by_label(name).next().is_some(), "{name}");
    }
}

#[test]
fn every_picture_setting_works_by_keyboard() {
    use cv_core::Interpolation;
    let d = AppState::default();
    let mut h = Rig::new(d.clone()).sized(vec2(look::WIDTH, 1000.0));
    enter(&mut h, "Picture and text, closed");
    let mut to = |name: &str, key| {
        while focused(&h) != name {
            press(&mut h, Key::Tab);
        }
        press(&mut h, key);
    };
    to("Sharpen text edges", Key::Space);
    to("Strength", Key::ArrowDown);
    to("Remove colour fringes from text", Key::Space);
    to("Redraw text from its font (Brave, Chrome, Edge)", Key::Space);
    to("Follow speed", Key::ArrowUp);
    // Right twice from Medium: what is for the others is greyed then, and the edge smoothing is not.
    to("Medium", Key::ArrowRight);
    to("Sharp", Key::ArrowRight);
    to("Edge smoothing", Key::ArrowUp);
    let s = h.state().s.clone();
    let want = AppState {
        interpolation: Interpolation::CleanEdge,
        edge_threshold: s.edge_threshold,
        sharpen_text: !d.sharpen_text,
        sharpen_strength: s.sharpen_strength,
        remove_fringes: !d.remove_fringes,
        redraw_text: !d.redraw_text,
        smooth_speed: s.smooth_speed,
        ..d.clone()
    };
    assert_eq!(s, want);
    assert!(s.edge_threshold > d.edge_threshold && s.sharpen_strength < d.sharpen_strength && s.smooth_speed > d.smooth_speed);
    assert!(h.get_by_label("Sharpen text edges").accesskit_node().is_disabled());
}

#[test]
fn the_hotkeys_are_read_with_the_arrows_and_say_what_failed() {
    use cv_core::hotkeys::DEFAULT_BINDINGS;
    let mut rig = Rig::new(AppState::default());
    rig.failures = vec!["Ctrl+Alt+Shift+Up: in use by another program".into()];
    let mut h = rig.sized(vec2(look::WIDTH, 900.0));
    enter(&mut h, "Menu, closed");
    press(&mut h, Key::Tab);
    press(&mut h, Key::Enter);
    assert_eq!(focused(&h), "Ctrl+Alt+Shift+Z: Magnifier on and off");
    press(&mut h, Key::ArrowDown);
    assert_eq!(focused(&h), "Ctrl+Alt+Shift+Up: Zoom in. Does not work: in use by another program.");
    press(&mut h, Key::ArrowUp);
    press(&mut h, Key::ArrowUp);
    assert_eq!(focused(&h), "Ctrl+Alt+Shift+Z: Magnifier on and off", "it stops at the first");
    press(&mut h, Key::End);
    assert_eq!(focused(&h), "Ctrl on its own: Stop speaking");
    let list = h.get_by_role_and_label(Role::ListBox, "Hotkeys");
    let lines = list.children_recursive().filter(|n| n.accesskit_node().role() == Role::ListItem);
    assert_eq!(lines.count(), DEFAULT_BINDINGS.len() + 1, "every one of them, and the silence key");
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Menu, open", "the list is one stop");
    assert_eq!(h.state().s, AppState::default());
}

/// Speech is on, with two voices.
pub fn voices() -> SpeechStatus {
    use cv_core::voice::{Engine, SpeechState, VoiceId, VoiceInfo};
    let voice = |name: &str| VoiceInfo {
        id: VoiceId { engine: Engine::OneCore, id: name.into() },
        name: name.into(),
        language: "en-GB".into(),
    };
    let voices = vec![voice("Hazel"), voice("George")];
    let speaking_with = Some(voices[0].id.clone());
    SpeechStatus { state: SpeechState::On, voices, speaking_with, ..SpeechStatus::default() }
}

/// Presses `key` and never lets go: what Windows sends then.
fn hold(h: &mut Harness<Rig>, key: Key) {
    for _ in 0..8 {
        h.event(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
        h.run();
    }
}

#[test]
fn a_key_held_down_is_one_press() {
    for key in [Key::Enter, Key::Space] {
        let mut h = rig();
        hold(&mut h, key);
        assert!(h.state().s.enabled, "{key:?}: once, not on and off");
    }
    let mut h = rig();
    click(&mut h, "Colour settings, closed");
    hold(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, h.state().asked.len()), (None, 0), "the area and not the window");
}

/// What a hotkey does while the toolbar is in front.
#[test]
fn the_focus_leaves_a_control_that_is_greyed_and_tab_goes_on() {
    for name in ["Stop", "Volume", "Test voice"] {
        let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 3600.0));
        open(&mut h, "Speech");
        h.get_all_by_label(name).next().unwrap().focus();
        h.run();
        h.state_mut().s.tts_enabled = false;
        // Panics when it goes on asking for frames.
        h.run();
        assert_eq!(focused(&h), "Speech settings, open", "after {name}");
        press(&mut h, Key::Tab);
        assert_eq!(focused(&h), "Menu, closed");
    }
}

#[test]
fn a_choice_made_by_a_hotkey_takes_the_focus_along() {
    use cv_core::Interpolation;
    let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 1000.0));
    enter(&mut h, "Picture and text, closed");
    assert_eq!(focused(&h), "Medium");
    h.state_mut().s.interpolation = Interpolation::CleanEdge;
    h.run();
    assert_eq!(focused(&h), "Smooth edges");
}

#[test]
fn esc_drops_a_typed_number_and_nothing_else() {
    let mut h = rig();
    type_zoom(&mut h, "12");
    press(&mut h, Key::Escape);
    assert_eq!((h.state().asked.len(), focused(&h).as_str()), (0, "Zoom"));
    press(&mut h, Key::Escape);
    assert_eq!(h.state().asked, [Request::Minimise]);
    // A number that Enter took is not in the way.
    let mut h = rig();
    type_zoom(&mut h, "12");
    press(&mut h, Key::Enter);
    press(&mut h, Key::Escape);
    assert_eq!((h.state().s.zoom, h.state().asked.as_slice()), (12.0, [Request::Minimise].as_slice()));
}

#[test]
fn a_slow_click_that_moves_a_little_counts() {
    let mut h = rig();
    let at = h.get_by_role_and_label(Role::Button, "Magnifier").rect().center();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.hover_at(at);
    h.event(button(at, true));
    h.step();
    // Each step is a quarter of a second.
    for _ in 0..12 {
        h.step();
    }
    let to = at + vec2(12.0, 3.0);
    h.hover_at(to);
    h.step();
    h.event(button(to, false));
    h.run();
    assert!(h.state().s.enabled);
}

#[test]
fn minimised_by_keyboard_the_focus_waits_on_menu() {
    let mut h = rig();
    enter(&mut h, "Menu, closed");
    h.get_by_label("Minimise").focus();
    h.run();
    press(&mut h, Key::Enter);
    assert_eq!((h.state().asked.as_slice(), focused(&h).as_str()), ([Request::Minimise].as_slice(), "Menu, closed"));
}

/// ADR 0074: a typed number counts on Enter or when the focus leaves, whatever it leaves for.
#[test]
fn a_typed_number_counts_when_the_focus_leaves() {
    let typed = |h: &mut Harness<Rig>, text: &str| {
        h.event(egui::Event::Text(text.into()));
        h.run();
    };
    let ctrl_tab = |h: &mut Harness<Rig>| {
        h.key_press_modifiers(Modifiers::CTRL, Key::Tab);
        h.run();
    };
    for leave in ["Ctrl+Tab", "Reader", "Menu, closed", "Window settings, closed"] {
        let mut h = rig();
        h.get_by_label("Zoom").focus();
        h.run();
        typed(&mut h, "12");
        if leave == "Ctrl+Tab" { ctrl_tab(&mut h) } else { click(&mut h, leave) }
        assert_eq!(h.state().s.zoom, 12.0, "{leave}");
    }
    for leave in ["Ctrl+Tab", "Magnifier", "Menu, closed", "Speech settings, closed"] {
        let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 800.0));
        open(&mut h, "Mouse echo");
        h.get_by_role_and_label(Role::SpinButton, "Hover delay").focus();
        h.run();
        typed(&mut h, "900");
        if leave == "Ctrl+Tab" { ctrl_tab(&mut h) } else { click(&mut h, leave) }
        assert_eq!(h.state().s.tts_mouse_echo_delay_ms, 900, "{leave}");
    }
}

/// What UI Automation was found to lack on a hidden desktop (roadmap 18.2): numbers as they are shown,
/// each name once, and a name for the scroll bar.
#[test]
fn a_screen_reader_gets_tidy_numbers_and_each_name_once() {
    let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 400.0));
    open(&mut h, "Picture and text");
    let n = h.get_by_role_and_label(Role::SpinButton, "Follow speed");
    let n = n.accesskit_node();
    assert_eq!((n.numeric_value(), n.min_numeric_value(), n.max_numeric_value()), (Some(0.15), Some(0.01), Some(1.0)));
    assert_eq!(n.value().as_deref(), Some("0.15"));
    let names = |role| -> Vec<String> {
        let all = h.root().children_recursive().filter(|n| n.accesskit_node().role() == role && !n.accesskit_node().is_hidden());
        all.filter_map(|n| n.accesskit_node().label().or(n.accesskit_node().value())).collect()
    };
    assert!(!names(Role::Label).contains(&"Follow speed".to_owned()), "the text beside it");
    assert_eq!(names(Role::ScrollBar), ["Scroll bar"]);
    for area in AREAS {
        let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 400.0));
        h.state_mut().speech = voices();
        open(&mut h, area);
        for n in h.root().children_recursive() {
            let n = n.accesskit_node();
            let named = n.label().or(n.value()).is_some_and(|name| !name.trim().is_empty());
            assert!(named || [Role::Unknown, Role::GenericContainer, Role::Pane, Role::Window].contains(&n.role()), "{area}: {:?}", n.role());
        }
    }
}

/// As long as the names of other makers' voices can be.
const LONG: &str = "Vocalizer Expressive Serena Premium - 22 kilohertz";

#[test]
fn a_voice_that_stands_in_for_a_missing_one_can_be_chosen() {
    use cv_core::voice::{Engine, VoiceId};
    for press_it in [true, false] {
        let gone = VoiceId { engine: Engine::Sapi, id: "gone".into() };
        let s = AppState { tts_voice: Some(gone), ..AppState::default() };
        let mut h = Rig::new(s).sized(vec2(look::WIDTH, 800.0));
        let mut one = voices();
        one.voices.truncate(1);
        one.saved_missing = true;
        h.state_mut().speech = one.clone();
        open(&mut h, "Speech");
        if press_it {
            h.get_by_label("Hazel").focus();
            h.run();
            press(&mut h, Key::Space);
        } else {
            click(&mut h, "Hazel");
        }
        assert_eq!(h.state().s.tts_voice, one.speaking_with);
    }
}

#[test]
fn two_voices_with_one_name_are_two_choices() {
    let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 800.0));
    let mut two = voices();
    two.voices[1].name = "Hazel".into();
    h.state_mut().speech = two.clone();
    open(&mut h, "Speech");
    h.get_all_by_label("Hazel (OneCore)").next().unwrap().focus();
    h.run();
    press(&mut h, Key::ArrowRight);
    assert_eq!(h.state().s.tts_voice, Some(two.voices[1].id.clone()));
    assert_eq!(focused(&h), "Hazel (OneCore)");
}

#[test]
fn a_reader_that_cannot_speak_says_why_with_its_settings_closed() {
    use cv_core::voice::SpeechState;
    for state in [SpeechState::NoVoices, SpeechState::NoUsableVoice, SpeechState::Failed] {
        let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 800.0));
        h.state_mut().speech = SpeechStatus { state, ..SpeechStatus::default() };
        let why = cv_core::voice::voice_note(&h.state().speech).unwrap();
        h.run();
        assert!(h.query_by_label(&why).is_none(), "not on the Magnifier tab");
        click(&mut h, "Reader");
        h.get_by_label(&why);
        click(&mut h, "Speech settings, closed");
        assert_eq!(h.query_all_by_label(&why).count(), 1, "once");
    }
}

/// Text can't have the focus, so Tab has to scroll it into view on its way (at the largest size).
#[test]
fn every_text_comes_into_view_by_tab() {
    for area in AREAS {
        for size in [vec2(952.0, 500.0), vec2(look::MIN_SIZE.x, 400.0)] {
            let mut rig = Rig::new(AppState::default());
            rig.speech = voices();
            rig.failures = vec!["Ctrl+Alt+Shift+M: in use by another program".into()];
            let mut h = rig.sized(size);
            open(&mut h, area);
            let labels = |h: &Harness<Rig>, all: bool| -> Vec<String> {
                let root = h.root();
                let labels = root.children_recursive().filter(|n| n.accesskit_node().role() == Role::Label && !n.accesskit_node().is_disabled());
                labels
                    .filter(|n| all || n.rect().top() >= 60.0 && n.rect().bottom() <= size.y)
                    .filter_map(|n| n.accesskit_node().value())
                    .collect()
            };
            let mut seen = labels(&h, false);
            for _ in 0..40 {
                press(&mut h, Key::Tab);
                seen.extend(labels(&h, false));
            }
            let missed: Vec<_> = labels(&h, true).into_iter().filter(|l| !seen.contains(l)).collect();
            assert!(missed.is_empty(), "{area} at {size:?}: {missed:?}");
        }
    }
}

#[test]
fn a_group_of_choices_is_one_stop_and_the_arrows_choose() {
    use cv_core::TypingEchoMode::*;
    let start = AppState { tts_typing_echo: Words, ..AppState::default() };
    let mut h = Rig::new(start).harness();
    click(&mut h, "Reader");
    enter(&mut h, "Typing echo settings, closed");
    assert_eq!(focused(&h), "Words", "the chosen one, not the first");
    for (key, name, mode) in [
        (Key::ArrowLeft, "Characters", Characters),
        (Key::ArrowDown, "Words", Words),
        (Key::ArrowRight, "Characters and words", Both),
        (Key::ArrowRight, "Off", Off),
        (Key::ArrowUp, "Characters and words", Both),
    ] {
        press(&mut h, key);
        assert_eq!((focused(&h).as_str(), h.state().s.tts_typing_echo), (name, mode));
    }
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Menu, closed", "past the whole group");
    // With Shift it comes back to the chosen one.
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.run();
    assert_eq!(focused(&h), "Characters and words");
    // By mouse any of them can be chosen, and has the focus then.
    click(&mut h, "Characters");
    assert_eq!((focused(&h).as_str(), h.state().s.tts_typing_echo), ("Characters", Characters));
    press(&mut h, Key::ArrowLeft);
    assert_eq!(h.state().s.tts_typing_echo, Off);
}

/// ADR 0078: what changes the whole screen is only passed by the arrow keys.
#[test]
fn where_space_chooses_the_arrows_change_nothing() {
    use cv_core::{ColorFilter, DisplayMode, Edge};
    let chosen = |h: &Harness<Rig>| -> Vec<String> {
        let radios = h.root().children_recursive().filter(|n| n.accesskit_node().role() == Role::RadioButton);
        radios.filter(|n| n.accesskit_node().toggled() == Some(Toggled::True)).filter_map(|n| n.accesskit_node().label()).collect()
    };
    let bottom = DisplayMode::Docked(Edge::Bottom);
    let mut start = AppState { color_filter: ColorFilter::Greyscale, display_mode: bottom, ..AppState::default() };
    start.note_last_used();
    let filter = AppState { color_filter: ColorFilter::None, ..start.clone() };
    let place = AppState { display_mode: DisplayMode::Docked(Edge::Right), ..start.clone() };
    for (area, now, passed, next, after, then) in [
        ("Colour", "Greyscale", "Greyscale inverted", "None", "Menu, closed", filter),
        ("Window", "Docked bottom", "Docked left", "Docked right", "Panel size", place),
    ] {
        for key in [Key::Space, Key::Enter] {
            let mut h = Rig::new(start.clone()).harness();
            enter(&mut h, &format!("{area} settings, closed"));
            h.get_by_label("Arrow keys move, Space chooses.");
            assert_eq!(focused(&h), now, "the chosen one");
            press(&mut h, Key::ArrowRight);
            assert_eq!((focused(&h).as_str(), chosen(&h)), (passed, vec![now.to_owned()]), "the dot stays");
            press(&mut h, Key::ArrowDown);
            press(&mut h, Key::ArrowUp);
            assert_eq!((focused(&h).as_str(), &h.state().s), (passed, &start), "nothing is remembered either");
            // Tab leaves it unchosen, and comes back to the chosen one.
            press(&mut h, Key::Tab);
            assert_eq!(focused(&h), after, "one stop");
            h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
            h.run();
            assert_eq!((focused(&h).as_str(), &h.state().s), (now, &start));

            press(&mut h, Key::ArrowRight);
            press(&mut h, Key::ArrowRight);
            press(&mut h, key);
            let mut want = then.clone();
            want.note_last_used();
            assert_eq!((focused(&h).as_str(), chosen(&h), &h.state().s), (next, vec![next.to_owned()], &want), "{key:?}");
            press(&mut h, Key::ArrowRight);
            press(&mut h, Key::Escape);
            assert_eq!((&h.state().s, h.state().bar.open), (&want, None), "Esc chooses nothing");

            // By mouse, and by a screen reader, which presses one that does not have the focus.
            enter(&mut h, &format!("{area} settings, closed"));
            click(&mut h, passed);
            assert_eq!((focused(&h).as_str(), chosen(&h)), (passed, vec![passed.to_owned()]));
            h.get_by_label(now).click_accesskit();
            h.run();
            assert_eq!((focused(&h).as_str(), chosen(&h)), (now, vec![now.to_owned()]));
            press(&mut h, Key::ArrowRight);
            assert_eq!((focused(&h).as_str(), chosen(&h)), (passed, vec![now.to_owned()]), "from there on");
        }
    }
}

#[test]
fn tab_scrolls_to_what_it_reaches() {
    let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 400.0));
    enter(&mut h, "Menu, closed");
    press(&mut h, Key::Enter);
    for i in 0..30 {
        press(&mut h, Key::Tab);
        let node = h.root().children_recursive().find(|n| n.is_focused()).expect("a focused control");
        let r = node.rect();
        assert!(r.top() >= 0.0 && r.bottom() <= 400.0, "Tab {i}: {:?} at {r:?}", node.accesskit_node().label());
    }
}

#[test]
fn menu_and_the_tabs_stay_when_the_rest_scrolls() {
    let mut h = Rig::new(AppState::default()).sized(vec2(look::WIDTH, 300.0));
    click(&mut h, "Picture and text, closed");
    h.get_by_role_and_label(Role::SpinButton, "Follow speed").focus();
    h.run();
    let menu = h.get_by_label("Menu, closed").rect();
    assert!(menu.top() >= 0.0 && menu.bottom() <= 70.0, "{menu:?}");
    let last = h.get_by_role_and_label(Role::SpinButton, "Follow speed").rect();
    assert!(last.top() >= menu.bottom() && last.bottom() <= 300.0, "{last:?}");
}

#[test]
fn nothing_stays_scrolled_when_the_window_grows() {
    let custom = AppState { pointer_outline_colour: [1, 2, 3], ..AppState::default() };
    let mut h = Rig::new(custom).sized(vec2(look::WIDTH, 260.0));
    enter(&mut h, "Pointer settings, closed");
    let top = |h: &Harness<Rig>| h.get_by_role_and_label(Role::Button, "Magnifier").rect().top();
    h.get_all_by_label("Outline colour, blue").next().unwrap().focus();
    h.run();
    assert!(top(&h) < 0.0, "scrolled");
    h.set_size(vec2(look::WIDTH, 1400.0));
    h.run();
    assert!(top(&h) > 60.0, "{}", top(&h));
}

#[test]
fn a_failed_hotkey_is_always_shown() {
    let mut rig = Rig::new(AppState::default());
    rig.failures = vec!["Ctrl+Alt+Shift+Z: in use by another program".into()];
    let h = rig.harness();
    h.get_by_label("Hotkey Ctrl+Alt+Shift+Z: in use by another program");
}

#[test]
fn why_the_magnifier_is_away_is_on_every_tab_while_it_is() {
    let why = Trouble::Capture;
    let line = cv_core::wording::picture_shown(why);
    let mut h = Rig { trouble: Some(why), ..Rig::new(AppState::default()) }.harness();
    for tab in ["Magnifier", "Reader"] {
        h.get_by_role_and_label(Role::Tab, tab).click();
        h.run();
        h.get_by_label(line);
    }
    h.state_mut().trouble = None;
    h.run();
    assert!(h.query_by_label(line).is_none());
}

#[test]
fn ctrl_tab_goes_round_the_tabs_from_anywhere() {
    let mut h = rig();
    enter(&mut h, "Colour settings, closed");
    // Windows' Ctrl is both for egui.
    let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
    for (modifiers, tab) in
        [(ctrl, "Reader"), (ctrl, "Magnifier"), (ctrl | Modifiers::SHIFT, "Reader"), (ctrl | Modifiers::SHIFT, "Magnifier")]
    {
        h.key_press_modifiers(modifiers, Key::Tab);
        h.run();
        let n = h.get_by_role_and_label(Role::Tab, tab);
        assert!(n.is_focused() && n.accesskit_node().is_selected() == Some(true), "{tab}, but {} has the focus", focused(&h));
        assert_eq!(h.get_by_role(Role::Toolbar).accesskit_node().label().as_deref(), Some(tab));
        assert_eq!(h.state().bar.open, None, "the other tab's settings are closed");
    }
    // On the tabs the arrows do the same.
    press(&mut h, Key::ArrowRight);
    assert!(h.get_by_role_and_label(Role::Tab, "Reader").is_focused());
    press(&mut h, Key::ArrowLeft);
    assert!(h.get_by_role_and_label(Role::Tab, "Magnifier").is_focused());
}

/// Buttons that don't fit go to the next line, and stay whole.
#[test]
fn a_narrow_window_wraps_the_buttons() {
    let h = Rig::new(AppState::default()).sized(vec2(look::MIN_SIZE.x, 500.0));
    for n in h.root().children_recursive().filter(|n| n.accesskit_node().role() == Role::Button) {
        let r = n.rect();
        assert!(r.left() >= 0.0 && r.right() <= look::MIN_SIZE.x, "{:?} at {r:?}", n.accesskit_node().label());
    }
}

/// Text and controls of every area stay inside the smallest window, beside its scroll bar.
#[test]
fn no_area_is_cut_off_in_the_smallest_window() {
    for area in AREAS {
        let mut h = Rig::new(AppState::default()).sized(vec2(look::MIN_SIZE.x, 400.0));
        h.state_mut().speech = voices();
        h.state_mut().speech.voices[1].name = LONG.into();
        open(&mut h, area);
        for n in h.root().children_recursive() {
            let node = n.accesskit_node();
            if [Role::Label, Role::ListItem].contains(&node.role()) || CONTROLS.contains(&node.role()) {
                let r = n.rect();
                let text = node.label().or(node.value());
                // The tabs are above the scroll bar.
                let bar = if node.role() == Role::Tab { 8.0 } else { 20.0 };
                assert!(r.left() >= 0.0 && r.right() <= look::MIN_SIZE.x - bar, "{area}: {text:?} at {r:?}");
            }
        }
    }
}

/// Pictures for the owner, off screen, in the folder `CV_SHOTS` names:
/// `CV_SHOTS=<folder> cargo test -p app pictures -- --ignored`.
mod pictures {
    use super::*;

    pub fn save(h: &mut Harness<Rig>, name: &str) {
        let Some(dir) = std::env::var_os("CV_SHOTS") else { return };
        h.run();
        let picture = h.render().expect("a picture");
        picture.save(std::path::Path::new(&dir).join(format!("{name}.png"))).expect("saved");
    }

    /// As tall as the window would be.
    pub fn fitted(rig: Rig, open: impl FnOnce(&mut Harness<Rig>)) -> Harness<'static, Rig> {
        fitted_in(vec2(look::WIDTH, 860.0), rig, open)
    }

    /// The same as wide as `room`, and at most as tall.
    pub fn fitted_in(room: Vec2, rig: Rig, open: impl FnOnce(&mut Harness<Rig>)) -> Harness<'static, Rig> {
        let mut h = rig.sized(room);
        open(&mut h);
        h.remove_cursor();
        h.run();
        // `fit_window`'s sum, and the margin that egui_kittest adds.
        let height = h.state().bar.height() + 18.0 + 16.0;
        h.set_size(vec2(room.x, height.max(look::MIN_SIZE.y).min(room.y)));
        h
    }

    #[test]
    #[ignore = "writes pictures"]
    fn magnifier_tab() {
        let on = AppState { enabled: true, zoom: 10.0, ..AppState::default() };
        save(&mut fitted(Rig::new(on.clone()), |_| {}), "15.4-magnifier-tab");
        save(&mut fitted(Rig { palette: look::LIGHT, ..Rig::new(AppState::default()) }, |h| {
            h.get_by_label("Zoom").focus();
            h.run();
        }), "15.4-light-zoom-focus");
        save(&mut fitted(Rig::new(on.clone()), |h| enter(h, "Menu, closed")), "15.4-menu-open");
    }

    /// `CV_SHOTS=<folder> cargo test -p app pictures_of_17_5 -- --ignored`
    #[test]
    #[ignore = "writes pictures"]
    fn pictures_of_17_5() {
        let mut failed = Rig::new(AppState::default());
        failed.speech = SpeechStatus { state: cv_core::voice::SpeechState::NoVoices, ..SpeechStatus::default() };
        save(&mut fitted(failed, |h| click(h, "Reader")), "17.5-no-voices");
        let mut long = Rig::new(AppState::default());
        long.speech = voices();
        long.speech.voices[1].name = LONG.into();
        let narrow = vec2(look::MIN_SIZE.x, 900.0);
        save(&mut fitted_in(narrow, long, |h| open(h, "Speech")), "17.5-long-voice-narrow");
    }

    /// `CV_SHOTS=<folder> cargo test -p app pictures_of_20 -- --ignored`
    #[test]
    #[ignore = "writes pictures"]
    fn pictures_of_20() {
        let on = || AppState { enabled: true, zoom: 14.0, ..AppState::default() };
        let contrast = || AppState { toolbar_contrast: cv_core::ToolbarContrast::On, ..on() };
        let off = |s: AppState| AppState { tts_enabled: false, ..s };
        save(&mut fitted(Rig::new(on()), |_| {}), "20-magnifier");
        save(&mut fitted(Rig::new(on()), |h| enter(h, "Picture and text, closed")), "20-picture-open");
        save(&mut fitted(Rig::new(on()), |h| click(h, "Reader")), "20-reader");
        save(&mut fitted(Rig::new(off(on())), |h| click(h, "Reader")), "20-reader-speech-off");
        save(&mut fitted(Rig { palette: look::LIGHT, ..Rig::new(off(on())) }, |h| click(h, "Reader")), "20-reader-speech-off-light");
        save(&mut fitted(Rig::new(off(contrast())), |h| click(h, "Reader")), "20-reader-speech-off-contrast");
        save(&mut fitted(Rig::new(on()), |h| enter(h, "Menu, closed")), "20-menu");
        save(&mut fitted(Rig::new(on()), |h| open(h, "Reset settings")), "20-reset");
        save(&mut fitted(Rig::new(on()), |h| {
            open(h, "Reset settings");
            enter(h, "Reset now");
        }), "20-reset-done");
        save(&mut fitted(Rig::new(on()), |h| open(h, "About")), "20-about");
        save(&mut fitted(Rig::new(on()), |h| open(h, "Starting")), "21-starting");
        let refused = Rig { autostart: Autostart::SwitchedOffInWindows, ..Rig::new(on()) };
        save(&mut fitted(refused, |h| open(h, "Starting")), "21-starting-off-in-windows");
        let mut speech = Rig::new(on());
        speech.speech = voices();
        save(&mut fitted(speech, |h| open(h, "Speech")), "20-speech");
    }

    /// `CV_SHOTS=<folder> cargo test -p app pictures_of_17_4 -- --ignored`
    #[test]
    #[ignore = "writes pictures"]
    fn pictures_of_17_4() {
        use cv_core::{ToolbarContrast, ToolbarSize};
        let d = AppState::default;
        let failed = || Rig {
            failures: vec!["Ctrl+Alt+Shift+M: in use by another program".into()],
            ..Rig::new(d())
        };
        save(&mut fitted(Rig::new(d()), |h| enter(h, "Menu, closed")), "17.4-menu-open");
        save(&mut fitted(Rig::new(d()), |h| open(h, "Picture and text")), "17.4-picture-and-text");
        save(&mut fitted(failed(), |h| {
            enter(h, "Menu, closed");
            for key in [Key::Tab, Key::Enter, Key::ArrowDown] {
                press(h, key);
            }
        }), "17.4-hotkeys");
        let light = Rig { palette: look::LIGHT, ..failed() };
        save(&mut fitted(light, |h| open(h, "Hotkeys")), "17.4-hotkeys-light");
        let contrast = AppState { toolbar_contrast: ToolbarContrast::On, ..d() };
        save(&mut fitted(Rig::new(contrast), |h| open(h, "Picture and text")), "17.4-picture-and-text-high-contrast");
        let largest = AppState { toolbar_size: ToolbarSize::Largest, ..d() };
        save(&mut fitted_in(vec2(952.0, 500.0), Rig::new(largest.clone()), |h| {
            enter(h, "Menu, closed");
            for key in [Key::Tab, Key::Enter] {
                press(h, key);
            }
        }), "17.4-hotkeys-largest");
        save(&mut fitted_in(vec2(look::MIN_SIZE.x, 500.0), Rig::new(largest), |h| {
            enter(h, "Menu, closed");
            for key in [Key::Tab, Key::Enter, Key::End] {
                press(h, key);
            }
        }), "17.4-hotkeys-largest-narrow");
    }
}
