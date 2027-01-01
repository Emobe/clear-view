//! The Window button and its settings (roadmap 15.7).

use cv_core::toolbar::Button;
use cv_core::{DisplayMode, Edge};

use super::*;

const PLACES: [(&str, DisplayMode); 5] = [
    ("Full screen", DisplayMode::Fullscreen),
    ("Docked top", DisplayMode::Docked(Edge::Top)),
    ("Docked bottom", DisplayMode::Docked(Edge::Bottom)),
    ("Docked left", DisplayMode::Docked(Edge::Left)),
    ("Docked right", DisplayMode::Docked(Edge::Right)),
];

const SIZE: &str = "Panel size";
const FOLLOW: &str = "Move the panel to the monitor being magnified";
/// What is greyed in full screen.
const OF_THE_PANEL: [(Role, &str); 3] = [(Role::Slider, SIZE), (Role::SpinButton, SIZE), (Role::CheckBox, FOLLOW)];
const OPEN: Option<Area> = Some(Area::Settings(Button::Window));

fn docked(edge: Edge) -> AppState {
    AppState { display_mode: DisplayMode::Docked(edge), last_edge: edge, ..AppState::default() }
}

fn disabled(h: &Harness<Rig>, role: Role, name: &str) -> bool {
    h.get_by_role_and_label(role, name).accesskit_node().is_disabled()
}

/// Presses Tab until `name` has the focus.
fn tab_to(h: &mut Harness<Rig>, name: &str) {
    for _ in 0..30 {
        if focused(h) == name {
            return;
        }
        press(h, Key::Tab);
    }
    panic!("Tab never reaches {name}");
}

#[test]
fn a_click_goes_to_the_last_edge_and_back() {
    let start = AppState { last_edge: Edge::Left, ..AppState::default() };
    let mut h = Rig::new(start.clone()).harness();
    click(&mut h, "Window, full screen");
    assert_eq!(h.state().s, AppState { display_mode: DisplayMode::Docked(Edge::Left), ..start.clone() });
    assert_eq!(focused(&h), "Window, docked left");
    assert_eq!(h.state().bar.open, None, "a click opens no settings");
    press(&mut h, Key::Space);
    assert_eq!(h.state().s, start);
}

#[test]
fn the_name_says_the_place_and_there_is_no_on_or_off() {
    for (place, mode) in PLACES {
        let h = Rig::new(AppState { display_mode: mode, ..AppState::default() }).harness();
        let name = format!("Window, {}", place.to_lowercase());
        let n = h.get_by_role_and_label(Role::Button, &name);
        assert_eq!(n.accesskit_node().description(), None, "the name says it");
        assert_eq!(n.accesskit_node().toggled(), None);
    }
}

#[test]
fn every_place_fits_on_the_button() {
    let h = rig();
    for (place, _) in PLACES {
        let font = egui::FontId::proportional(look::STATE);
        let width = h.ctx.fonts_mut(|f| f.layout_no_wrap(place.into(), font, egui::Color32::WHITE).size().x);
        // Not on the line around it either.
        let name = Button::Window.name(&h.state().s);
        assert!(width <= h.get_by_label(&name).rect().width() - 6.0, "{place} is {width} wide");
    }
}

/// Else everything on its right would move with each click.
#[test]
fn the_button_is_as_wide_in_every_place() {
    let places = PLACES.map(|(place, mode)| {
        let h = Rig::new(AppState { display_mode: mode, ..AppState::default() }).harness();
        let name = format!("Window, {}", place.to_lowercase());
        h.get_by_label(&name).rect()
    });
    assert_eq!(places, [places[0]; 5]);
}

#[test]
fn the_arrow_opens_and_closes_and_changes_nothing() {
    let mut h = rig();
    click(&mut h, "Window settings, closed");
    assert_eq!(h.state().bar.open, OPEN);
    assert_eq!(focused(&h), "Window settings, open", "opened by mouse: the focus stays");
    let area = h.get_by_role_and_label(Role::Group, "Window settings");
    assert!(area.children_recursive().any(|n| n.accesskit_node().role() == Role::RadioButton));
    click(&mut h, "Window settings, open");
    assert_eq!(h.state().bar.open, None);
    assert_eq!(h.state().s, AppState::default());
}

#[test]
fn opened_by_keyboard_the_first_place_has_the_focus_and_esc_goes_back_to_the_arrow() {
    let mut h = rig();
    enter(&mut h, "Window settings, closed");
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (OPEN, "Full screen"));
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Window settings, closed"));
    assert_eq!(h.state().asked, []);
}

#[test]
fn the_settings_have_names_and_roles() {
    let mut h = Rig::new(docked(Edge::Bottom)).harness();
    click(&mut h, "Window settings, closed");
    let all = controls(&h);
    let at = all.iter().position(|c| c == "RadioButton Full screen").unwrap();
    assert_eq!(
        all[at..],
        [
            "RadioButton Full screen",
            "RadioButton Docked top",
            "RadioButton Docked bottom",
            "RadioButton Docked left",
            "RadioButton Docked right",
            "Slider Panel size",
            "SpinButton Panel size",
            "CheckBox Move the panel to the monitor being magnified",
        ]
    );
    h.get_by_role_and_label(Role::RadioGroup, "Place");
    for (place, mode) in PLACES {
        let on = h.get_by_role_and_label(Role::RadioButton, place).accesskit_node().toggled();
        let want = if mode == h.state().s.display_mode { Toggled::True } else { Toggled::False };
        assert_eq!(on, Some(want), "{place}");
    }
}

#[test]
fn every_place_can_be_chosen_by_keyboard_and_only_that_changes() {
    for (place, mode) in PLACES {
        // From another place than this one.
        let start = docked(if mode == DisplayMode::Docked(Edge::Top) { Edge::Left } else { Edge::Top });
        let mut h = Rig::new(start.clone()).harness();
        tab_to(&mut h, "Window settings, closed");
        press(&mut h, Key::Enter);
        arrow_to(&mut h, place);
        assert_eq!(h.state().s, start, "only passed");
        press(&mut h, Key::Space);
        // Not the last one it came by on the way.
        let last_edge = if let DisplayMode::Docked(edge) = mode { edge } else { start.last_edge };
        assert_eq!(h.state().s, AppState { display_mode: mode, last_edge, ..start }, "{place}");
        assert_eq!((h.state().bar.open, focused(&h).as_str()), (OPEN, place));
    }
}

#[test]
fn the_panel_size_by_keyboard_goes_in_steps_of_one_and_stays_in_range() {
    let start = AppState { panel_size: 40, ..docked(Edge::Top) };
    let mut h = Rig::new(start.clone()).harness();
    enter(&mut h, "Window settings, closed");
    // The slider and its box have the same name; the slider comes first.
    tab_to(&mut h, SIZE);
    for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft] {
        press(&mut h, key);
    }
    assert_eq!(h.state().s, AppState { panel_size: 41, ..start });

    press(&mut h, Key::Tab);
    for (typed, size) in [("55", 55), ("5", 10), ("95", 90)] {
        // Still there after Enter, and what is typed takes the place of the last number.
        assert!(h.get_by_role_and_label(Role::SpinButton, SIZE).is_focused(), "before {typed}");
        h.get_by_role_and_label(Role::SpinButton, SIZE).type_text(typed);
        h.run();
        press(&mut h, Key::Enter);
        assert_eq!(h.state().s.panel_size, size, "{typed} typed");
    }
}

#[test]
fn moving_the_panel_along_is_ticked_by_keyboard_and_by_mouse() {
    let start = docked(Edge::Right);
    let mut h = Rig::new(start.clone()).harness();
    enter(&mut h, "Window settings, closed");
    tab_to(&mut h, FOLLOW);
    press(&mut h, Key::Space);
    assert_eq!(h.state().s, AppState { panel_follows_monitor: true, ..start.clone() });
    click(&mut h, FOLLOW);
    assert_eq!(h.state().s, start);
}

#[test]
fn in_full_screen_the_panels_settings_are_greyed_and_tab_passes_them() {
    let start = AppState { panel_size: 60, panel_follows_monitor: true, ..AppState::default() };
    let mut h = Rig::new(start.clone()).harness();
    enter(&mut h, "Window settings, closed");
    for (role, name) in OF_THE_PANEL {
        assert!(disabled(&h, role, name), "{name}");
    }
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Menu, closed");
    click(&mut h, FOLLOW);
    assert_eq!(h.state().s, start, "their values are kept");

    click(&mut h, "Docked top");
    for (role, name) in OF_THE_PANEL {
        assert!(!disabled(&h, role, name), "{name}");
    }
}

/// Full screen, a restart, and a click on the button: back to `edge`.
fn comes_back(mut h: Harness<Rig>, edge: Edge, how: &str) {
    if h.state().s.display_mode != DisplayMode::Fullscreen {
        let name = Button::Window.name(&h.state().s);
        click(&mut h, &name);
    }
    // What the settings file keeps.
    let mut s: AppState = serde_json::from_str(&serde_json::to_string(&h.state().s).unwrap()).unwrap();
    s.sanitize();
    let mut h = Rig::new(s).harness();
    click(&mut h, "Window, full screen");
    assert_eq!(h.state().s.display_mode, DisplayMode::Docked(edge), "{how}");
}

#[test]
fn the_edge_is_remembered_and_saved_wherever_it_was_chosen() {
    for (place, edge) in [
        ("Docked top", Edge::Top),
        ("Docked bottom", Edge::Bottom),
        ("Docked left", Edge::Left),
        ("Docked right", Edge::Right),
    ] {
        // Another one first, so that no edge comes back by chance.
        let other = if edge == Edge::Top { Edge::Left } else { Edge::Top };
        let start = || Rig::new(AppState { last_edge: other, ..AppState::default() }).harness();

        let mut h = start();
        click(&mut h, "Window settings, closed");
        click(&mut h, place);
        comes_back(h, edge, "chosen in the settings, left by the button");

        let mut h = start();
        click(&mut h, "Window settings, closed");
        click(&mut h, place);
        click(&mut h, "Full screen");
        comes_back(h, edge, "chosen and left in the settings");
    }
}

/// The button and the choices go to the next line in a narrow window, and nothing is cut off, the
/// text beside the slider included.
#[test]
fn a_narrow_window_cuts_nothing_off() {
    let mut h = Rig::new(docked(Edge::Top)).sized(vec2(look::MIN_SIZE.x, 700.0));
    click(&mut h, "Window settings, closed");
    let shows = |r: Role| CONTROLS.contains(&r) || r == Role::Label;
    assert!(h.query_by_role_and_label(Role::Label, SIZE).is_some());
    for n in h.root().children_recursive().filter(|n| shows(n.accesskit_node().role())) {
        let r = n.rect();
        assert!(r.left() >= 0.0 && r.right() <= look::MIN_SIZE.x, "{:?} at {r:?}", n.accesskit_node().label());
    }
}

/// As the module `pictures` beside this one.
#[test]
#[ignore = "writes pictures"]
fn window_pictures() {
    use super::pictures::{fitted, save};
    let bottom = AppState { enabled: true, ..docked(Edge::Bottom) };
    let full = AppState { enabled: true, ..AppState::default() };
    let light = Rig { palette: look::LIGHT, ..Rig::new(docked(Edge::Left)) };
    let open = |h: &mut Harness<Rig>| enter(h, "Window settings, closed");
    save(&mut fitted(Rig::new(bottom.clone()), |h| tab_to(h, "Window, docked bottom")), "15.7-window-button");
    save(&mut fitted(Rig::new(bottom), open), "15.7-window-open");
    save(&mut fitted(Rig::new(full), open), "15.7-window-open-fullscreen");
    let mut narrow = Rig::new(docked(Edge::Top)).sized(vec2(look::MIN_SIZE.x, 620.0));
    open(&mut narrow);
    save(&mut narrow, "15.7-window-narrow");
    save(&mut fitted(light, |h| {
        open(h);
        tab_to(h, SIZE);
    }), "15.7-window-open-light");
}

/// ADR 0074: a typed number counts on Enter or when the focus leaves, whatever it leaves for.
#[test]
fn a_typed_panel_size_counts_when_another_area_opens() {
    for leave in ["Menu, closed", "Pointer settings, closed"] {
        let docked = AppState { display_mode: DisplayMode::Docked(Edge::Top), ..AppState::default() };
        let mut h = Rig::new(docked).sized(vec2(look::WIDTH, 800.0));
        click(&mut h, "Window settings, closed");
        h.get_by_role_and_label(Role::SpinButton, "Panel size").focus();
        h.run();
        h.event(egui::Event::Text("35".into()));
        h.run();
        click(&mut h, leave);
        assert_eq!(h.state().s.panel_size, 35, "{leave}");
    }
}
