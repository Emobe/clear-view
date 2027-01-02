//! Colour, Pointer and Focus on the Magnifier tab (roadmap 15.8).

use cv_core::toolbar::Button;
use cv_core::ColorFilter;

use super::pictures::{fitted, save};
use super::*;

const COLOUR: Area = Area::Settings(Button::Colour);
const POINTER: Area = Area::Settings(Button::Pointer);

/// Tall enough for the Pointer settings.
fn tall(s: AppState) -> Harness<'static, Rig> {
    Rig::new(s).sized(vec2(look::WIDTH, 1000.0))
}

fn button(h: &Harness<Rig>, name: &str) -> (Option<Toggled>, Option<String>) {
    let node = h.get_by_role_and_label(Role::Button, name);
    (node.accesskit_node().toggled(), node.accesskit_node().description())
}

/// The names under the group `name`, by role.
fn in_group(h: &Harness<Rig>, name: &str, role: Role) -> Vec<String> {
    let group = h.get_by_role_and_label(Role::Group, name);
    let all = group.children_recursive().filter(|n| n.accesskit_node().role() == role);
    all.map(|n| n.accesskit_node().label().unwrap_or_default()).collect()
}

fn described(h: &Harness<Rig>, group: &str) -> Option<String> {
    h.get_by_role_and_label(Role::Group, group).accesskit_node().description()
}

/// Tabs until `name` has the focus, and never uses anything else.
fn tab_to(h: &mut Harness<Rig>, name: &str) {
    for _ in 0..80 {
        if focused(h) == name {
            return;
        }
        press(h, Key::Tab);
    }
    panic!("Tab never comes to {name}");
}

/// What is different between the two, as JSON fields.
fn changed(before: &AppState, after: &AppState) -> Vec<String> {
    let [a, b] = [before, after].map(|s| serde_json::to_value(s).unwrap());
    let a = a.as_object().unwrap();
    b.as_object().unwrap().iter().filter(|(k, v)| a.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect()
}

#[test]
fn colour_switches_between_none_and_the_last_filter() {
    let mut h = tall(AppState::default());
    assert_eq!(button(&h, "Colour"), (Some(Toggled::False), Some("None".into())));
    click(&mut h, "Colour");
    assert_eq!(h.state().s.color_filter, ColorFilter::Inverted);
    assert_eq!(button(&h, "Colour"), (Some(Toggled::True), Some("Inverted".into())));
    assert_eq!(h.state().bar.open, None, "a click opens nothing");
    click(&mut h, "Colour settings, closed");
    click(&mut h, "Greyscale");
    enter(&mut h, "Colour");
    assert_eq!(h.state().s.color_filter, ColorFilter::None);
    enter(&mut h, "Colour");
    assert_eq!(h.state().s.color_filter, ColorFilter::Greyscale);
    assert_eq!(h.state().bar.open, Some(COLOUR), "nor closes it");
}

#[test]
fn the_filter_is_chosen_by_keyboard_and_esc_goes_back_to_the_arrow() {
    let mut h = tall(AppState::default());
    tab_to(&mut h, "Colour settings, closed");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().bar.open, Some(COLOUR));
    assert_eq!(focused(&h), "None", "the first choice");
    h.get_by_role_and_label(Role::Group, "Colour settings");
    let choices = h.get_by_role_and_label(Role::RadioGroup, "Colour filter");
    assert_eq!(choices.children_recursive().filter(|n| n.accesskit_node().role() == Role::RadioButton).count(), 4);
    for (name, filter) in [
        ("Inverted", ColorFilter::Inverted),
        ("Greyscale", ColorFilter::Greyscale),
        ("Greyscale inverted", ColorFilter::GreyscaleInverted),
    ] {
        press(&mut h, Key::ArrowRight);
        assert_eq!(focused(&h), name);
        assert_ne!(h.state().s.color_filter, filter, "only passed");
        press(&mut h, Key::Space);
        assert_eq!(h.state().s.color_filter, filter);
        assert_eq!(h.get_by_role_and_label(Role::RadioButton, name).accesskit_node().toggled(), Some(Toggled::True));
    }
    assert_eq!(button(&h, "Colour").1.as_deref(), Some("Greyscale inverted"), "in full for a screen reader");
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Colour settings, closed"));
    assert_eq!(h.state().asked, []);
}

#[test]
fn opened_by_mouse_the_arrow_keeps_the_focus_and_a_clicked_choice_takes_it() {
    let mut h = tall(AppState::default());
    click(&mut h, "Colour settings, closed");
    assert_eq!(focused(&h), "Colour settings, open");
    click(&mut h, "Greyscale");
    assert_eq!(focused(&h), "Greyscale");
    click(&mut h, "Colour settings, open");
    assert_eq!(h.state().bar.open, None);
}

#[test]
fn pointer_switches_between_the_real_shape_and_the_circle() {
    let mut h = tall(AppState::default());
    assert_eq!(button(&h, "Pointer, real shape"), (None, None), "no on and off");
    click(&mut h, "Pointer, real shape");
    assert!(!h.state().s.pointer_shape);
    assert_eq!(button(&h, "Pointer, circle"), (None, None));
    enter(&mut h, "Pointer, circle");
    assert!(h.state().s.pointer_shape);
}

#[test]
fn every_pointer_setting_works_by_keyboard() {
    let mut h = tall(AppState::default());
    tab_to(&mut h, "Pointer settings, closed");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().bar.open, Some(POINTER));
    assert_eq!(focused(&h), "Real shape");

    let d = AppState::default();
    tab_to(&mut h, "Pointer size");
    press(&mut h, Key::ArrowUp);
    assert_eq!(h.state().s.pointer_size, d.pointer_size + 0.5);
    tab_to(&mut h, "Outline width");
    press(&mut h, Key::ArrowDown);
    assert_eq!(h.state().s.pointer_outline, d.pointer_outline - 0.5);

    // The fill's, from its first setting on.
    tab_to(&mut h, "Blue");
    arrow_to(&mut h, "Yellow");
    assert_eq!(h.state().s.pointer_fill, [255, 255, 0]);
    arrow_to(&mut h, "Custom colour");
    assert_eq!(h.state().s.pointer_fill, [0, 255, 0], "it keeps the last one on the way, Green");
    tab_to(&mut h, "Fill colour, blue");
    press(&mut h, Key::ArrowUp);
    assert_eq!(h.state().s.pointer_fill, [0, 255, 5]);
    tab_to(&mut h, "White");
    arrow_to(&mut h, "Black");
    assert_eq!(h.state().s.pointer_outline_colour, [0, 0, 0]);
    press(&mut h, Key::ArrowLeft);
    assert_eq!(focused(&h), "Custom colour");
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Outline colour, red");
    h.event(egui::Event::Text("200".into()));
    h.run();
    assert_eq!(h.state().s.pointer_outline_colour, [0, 0, 0], "still typing");
    press(&mut h, Key::Tab);
    assert_eq!(h.state().s.pointer_outline_colour, [200, 0, 0]);

    let fields = changed(&d, &h.state().s);
    assert_eq!(fields, ["pointer_fill", "pointer_outline", "pointer_outline_colour", "pointer_size"]);
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Pointer settings, closed"));
}

#[test]
fn a_colour_says_whose_it_is_and_what_it_is() {
    let mut h = tall(AppState { pointer_fill: [12, 34, 56], ..AppState::default() });
    click(&mut h, "Pointer settings, closed");
    for group in ["Fill colour", "Outline colour"] {
        let names = in_group(&h, group, Role::RadioButton);
        assert_eq!((names.len(), names[11].as_str()), (12, "Custom colour"));
    }
    let parts = ["Fill colour, red", "Fill colour, green", "Fill colour, blue"];
    assert_eq!(in_group(&h, "Fill colour", Role::SpinButton), parts);
    assert_eq!(in_group(&h, "Outline colour", Role::SpinButton), [""; 0], "it has a name");
    assert_eq!(colour(&h, "Outline colour"), ("White".into(), vec!["White".into()]));
    assert_eq!(colour(&h, "Fill colour"), (CUSTOM.into(), vec![CUSTOM.into()]));
    assert_eq!(h.state().s.pointer_fill, [12, 34, 56], "drawing it changes nothing");
}

const CUSTOM: &str = "Custom colour";

/// What the group says the colour is, and which of its choices are chosen.
fn colour(h: &Harness<Rig>, group: &str) -> (String, Vec<String>) {
    let radios = h.get_by_role_and_label(Role::Group, group);
    let radios = radios.children_recursive().filter(|n| n.accesskit_node().toggled() == Some(Toggled::True));
    (described(h, group).unwrap_or_default(), radios.map(|n| n.accesskit_node().label().unwrap_or_default()).collect())
}

/// Pointer settings open, with the focus on the fill's chosen colour.
fn on_the_fill(fill: [u8; 3]) -> Harness<'static, Rig> {
    let mut h = tall(AppState { pointer_fill: fill, ..AppState::default() });
    tab_to(&mut h, "Pointer settings, closed");
    press(&mut h, Key::Enter);
    tab_to(&mut h, "Outline width");
    press(&mut h, Key::Tab);
    h
}

fn parts(h: &Harness<Rig>) -> usize {
    in_group(h, "Fill colour", Role::SpinButton).len()
}

#[test]
fn custom_colour_keeps_the_colour_and_brings_its_numbers() {
    let mut h = on_the_fill([0, 255, 0]);
    assert_eq!((focused(&h).as_str(), parts(&h)), ("Green", 0));
    press(&mut h, Key::ArrowRight);
    assert_eq!((focused(&h).as_str(), parts(&h)), (CUSTOM, 3));
    assert_eq!(h.state().s.pointer_fill, [0, 255, 0]);
    assert_eq!(colour(&h, "Fill colour"), (CUSTOM.into(), vec![CUSTOM.into()]));
    // Back to the one before it, which is picked as ever.
    press(&mut h, Key::ArrowLeft);
    assert_eq!((focused(&h).as_str(), parts(&h), h.state().s.pointer_fill), ("Green", 0, [0, 255, 0]));
    // And on from it, to the first.
    press(&mut h, Key::ArrowRight);
    press(&mut h, Key::ArrowRight);
    assert_eq!((focused(&h).as_str(), parts(&h), h.state().s.pointer_fill), ("Black", 0, [0, 0, 0]));
}

#[test]
fn a_colour_without_a_name_is_custom_from_the_start() {
    let mut h = on_the_fill([12, 34, 56]);
    assert_eq!((focused(&h).as_str(), parts(&h)), (CUSTOM, 3));
    press(&mut h, Key::ArrowLeft);
    assert_eq!((focused(&h).as_str(), parts(&h), h.state().s.pointer_fill), ("Green", 0, [0, 255, 0]));
}

/// Else the number being set would go away with the focus.
#[test]
fn the_numbers_of_a_named_colour_do_not_close_them() {
    let mut h = on_the_fill([250, 0, 0]);
    tab_to(&mut h, "Fill colour, red");
    press(&mut h, Key::ArrowUp);
    assert_eq!(h.state().s.pointer_fill, [255, 0, 0], "Red");
    assert_eq!((focused(&h).as_str(), parts(&h)), ("Fill colour, red", 3));
    assert_eq!(colour(&h, "Fill colour"), (CUSTOM.into(), vec![CUSTOM.into()]));
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Fill colour, green");
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.run();
    assert_eq!((focused(&h).as_str(), parts(&h)), (CUSTOM, 3), "nor when the focus leaves them");
    // That it was custom is not saved: opened again it has its name.
    press(&mut h, Key::Escape);
    press(&mut h, Key::Enter);
    assert_eq!((h.state().bar.open, parts(&h)), (Some(POINTER), 0));
    assert_eq!(colour(&h, "Fill colour"), ("Red".into(), vec!["Red".into()]));
}

/// One colour has nothing to do with the other.
#[test]
fn custom_is_chosen_for_one_colour_only() {
    let mut h = on_the_fill([0, 255, 0]);
    press(&mut h, Key::ArrowRight);
    assert_eq!((parts(&h), in_group(&h, "Outline colour", Role::SpinButton).len()), (3, 0));
    assert_eq!(colour(&h, "Outline colour").0, "White");
}

/// A bar that is being dragged must not move away from under the pointer.
#[test]
fn nothing_moves_while_a_custom_colour_is_set() {
    let mut h = tall(AppState { pointer_fill: [1, 2, 3], ..AppState::default() });
    click(&mut h, "Pointer settings, closed");
    let places = |h: &Harness<Rig>| h.query_all_by_role(Role::SpinButton).map(|n| n.rect()).collect::<Vec<_>>();
    let before = places(&h);
    h.state_mut().s.pointer_fill = [255, 255, 0];
    h.run();
    assert_eq!(places(&h), before);
}

/// In a line where there is room, and one below the other where there is not.
#[test]
fn red_green_and_blue_stand_in_line() {
    for (width, in_a_row) in [(look::WIDTH, true), (look::MIN_SIZE.x, false)] {
        let mut h = Rig::new(AppState { pointer_fill: [1, 2, 3], ..AppState::default() }).sized(vec2(width, 2000.0));
        click(&mut h, "Pointer settings, closed");
        let [red, green, blue] =
            ["red", "green", "blue"].map(|part| h.get_by_label(&format!("Fill colour, {part}")).rect());
        if in_a_row {
            assert_eq!([green.top(), blue.top()], [red.top(); 2]);
        } else {
            assert_eq!([green.left(), blue.left()], [red.left(); 2]);
            assert_eq!(green.top() - red.top(), blue.top() - green.top());
        }
    }
}

/// A named colour chosen with the mouse takes the numbers away, also the one with the focus.
#[test]
fn the_focus_does_not_go_with_the_numbers() {
    let mut h = on_the_fill([12, 34, 56]);
    tab_to(&mut h, "Fill colour, green");
    let yellow = h.get_all_by_label("Yellow").next().unwrap().rect().center();
    for pressed in [true, false] {
        h.hover_at(yellow);
        let button = egui::PointerButton::Primary;
        h.event(egui::Event::PointerButton { pos: yellow, button, pressed, modifiers: Modifiers::NONE });
        h.run();
    }
    assert_eq!((focused(&h).as_str(), parts(&h), h.state().s.pointer_fill), ("Yellow", 0, [255, 255, 0]));
}

/// ADR 0078: 19 before.
#[test]
fn pointer_settings_have_few_stops_for_tab() {
    for (fill, want) in [([26, 102, 255], 5), ([12, 34, 56], 8)] {
        let mut h = tall(AppState { pointer_fill: fill, ..AppState::default() });
        enter(&mut h, "Pointer settings, closed");
        let mut stops = Vec::new();
        while focused(&h) != "Menu, open" && focused(&h) != "Menu, closed" {
            stops.push(focused(&h));
            press(&mut h, Key::Tab);
        }
        assert_eq!(stops.len(), want, "{stops:?}");
    }
}

#[test]
fn the_circle_has_no_settings_and_keeps_them() {
    let mut h = tall(AppState { pointer_fill: [255, 255, 1], ..AppState::default() });
    click(&mut h, "Pointer settings, closed");
    click(&mut h, "Circle");
    assert_eq!(changed(&AppState::default(), &h.state().s), ["pointer_fill", "pointer_shape"]);
    assert!(h.query_all_by_role(Role::SpinButton).filter(|n| n.accesskit_node().label().as_deref() != Some("Zoom")).all(|n| n.accesskit_node().is_disabled()));
    for name in ["Real shape", "Circle"] {
        assert!(!h.get_by_role_and_label(Role::RadioButton, name).accesskit_node().is_disabled());
    }
    press(&mut h, Key::Escape);
    assert_eq!(focused(&h), "Pointer settings, closed");
}

#[test]
fn focus_is_a_plain_on_and_off() {
    let mut h = tall(AppState::default());
    let was = h.state().s.follow_focus;
    let name = "Follow keyboard focus";
    let state = |on: bool| match on {
        true => (Some(Toggled::True), None),
        false => (Some(Toggled::False), None),
    };
    assert_eq!(button(&h, name), state(was));
    click(&mut h, name);
    assert_eq!(button(&h, name), state(!was));
    assert_eq!(changed(&AppState::default(), &h.state().s), ["follow_focus"]);
    press(&mut h, Key::Space);
    assert_eq!(h.state().s.follow_focus, was);
    assert!(h.query_by_label("Focus settings, closed").is_none());
}

/// In the narrowest window everything wraps, and the halves of a split button stay together.
#[test]
fn a_narrow_window_cuts_nothing_off() {
    let mut h = Rig::new(AppState::default()).sized(vec2(look::MIN_SIZE.x, 1600.0));
    let halves = |name: &str, arrow: &str| (h.get_by_label(name).rect(), h.get_by_label(arrow).rect());
    let (main, arrow) = halves("Colour", "Colour settings, closed");
    assert_eq!(main.top(), arrow.top());
    assert!(main.top() > h.get_by_label("Zoom out").rect().top());
    click(&mut h, "Pointer settings, closed");
    let shown = |r: Role| CONTROLS.contains(&r) || r == Role::Label;
    for n in h.root().children_recursive().filter(|n| shown(n.accesskit_node().role())) {
        let r = n.rect();
        assert!(r.left() >= 0.0 && r.right() <= look::MIN_SIZE.x, "{:?} at {r:?}", n.accesskit_node().label());
    }
}

/// Measured with the font Windows has, and with egui's where it has none.
#[test]
fn every_state_fits_on_its_button() {
    let h = rig();
    let mut states = vec![AppState::default(), AppState { pointer_shape: false, ..AppState::default() }];
    for f in [ColorFilter::Inverted, ColorFilter::Greyscale, ColorFilter::GreyscaleInverted] {
        states.push(AppState { color_filter: f, ..AppState::default() });
    }
    for mode in cv_core::TypingEchoMode::ALL {
        states.push(AppState { tts_typing_echo: mode, ..AppState::default() });
    }
    let width = |text: &str| {
        let font = egui::FontId::proportional(look::STATE);
        h.ctx.fonts_mut(|f| f.layout_no_wrap(text.into(), font, egui::Color32::WHITE).size().x)
    };
    let room = look::BUTTON.x - 10.0;
    for s in &states {
        for b in [Button::Colour, Button::Pointer, Button::Focus, Button::TypingEcho, Button::MouseEcho] {
            let text = b.short_setting(s);
            assert!(width(text) <= room, "{text} is {} wide", width(text));
        }
    }
    assert!(width(cv_core::toolbar::NEEDS_SPEECH) <= room);
    for b in cv_core::toolbar::Tab::Reader.buttons(true) {
        let font = egui::FontId::proportional(look::LABEL);
        let wide = h.ctx.fonts_mut(|f| f.layout_no_wrap(b.label().into(), font, egui::Color32::WHITE).size().x);
        assert!(wide <= room, "{} is {wide} wide", b.label());
    }
    let full = ColorFilter::GreyscaleInverted.label();
    assert!(width(full) > room, "{full} fits now: no need to cut it short");
}

/// `CV_SHOTS=<folder> cargo test -p app colour_pointer_focus -- --ignored`.
#[test]
#[ignore = "writes pictures"]
fn pictures_of_15_8() {
    let s = AppState { enabled: true, ..AppState::default() };
    save(&mut fitted(Rig::new(s.clone()), |h| enter(h, "Colour settings, closed")), "15.8-colour-open");
    save(&mut fitted(Rig::new(s.clone()), |h| enter(h, "Pointer settings, closed")), "15.8-pointer-open");
    let changed = AppState {
        color_filter: ColorFilter::GreyscaleInverted,
        pointer_shape: false,
        follow_focus: true,
        ..s.clone()
    };
    save(&mut fitted(Rig::new(changed.clone()), |_| {}), "15.8-buttons-changed");
    let custom = AppState { pointer_fill: [120, 40, 90], pointer_shape: true, ..changed };
    let light = Rig { palette: look::LIGHT, ..Rig::new(custom) };
    save(&mut fitted(light, |h| {
        click(h, "Pointer settings, closed");
        h.get_all_by_label("Yellow").next().unwrap().focus();
        h.run();
    }), "15.8-pointer-open-light");
    let circle = AppState { pointer_shape: false, ..s };
    save(&mut fitted(Rig::new(circle), |h| enter(h, "Pointer settings, closed")), "15.8-pointer-open-circle");
}
