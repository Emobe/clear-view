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
    press(&mut h, Key::ArrowRight);
    assert_eq!(h.state().s.pointer_size, d.pointer_size + 0.5);
    tab_to(&mut h, "Outline width");
    press(&mut h, Key::ArrowLeft);
    assert_eq!(h.state().s.pointer_outline, d.pointer_outline - 0.5);

    // The fill's, from its first setting on.
    tab_to(&mut h, "Blue");
    arrow_to(&mut h, "Yellow");
    assert_eq!(h.state().s.pointer_fill, [255, 255, 0]);
    tab_to(&mut h, "Fill colour, blue");
    press(&mut h, Key::ArrowRight);
    assert_eq!(h.state().s.pointer_fill, [255, 255, 1]);
    tab_to(&mut h, "White");
    arrow_to(&mut h, "Black");
    assert_eq!(h.state().s.pointer_outline_colour, [0, 0, 0]);
    // The slider, then its box.
    tab_to(&mut h, "Outline colour, red");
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
    for (group, rest) in [("Fill colour", "red"), ("Outline colour", "red")] {
        assert_eq!(in_group(&h, group, Role::RadioButton).len(), 11);
        for role in [Role::Slider, Role::SpinButton] {
            let names = in_group(&h, group, role);
            assert_eq!(names.len(), 3);
            assert_eq!(names[0], format!("{group}, {rest}"));
        }
    }
    let chosen = |h: &Harness<Rig>, group: &str| -> Vec<String> {
        let group = h.get_by_role_and_label(Role::Group, group);
        let radios = group.children_recursive().filter(|n| n.accesskit_node().toggled() == Some(Toggled::True));
        radios.map(|n| n.accesskit_node().label().unwrap_or_default()).collect()
    };
    assert_eq!((described(&h, "Outline colour").as_deref(), chosen(&h, "Outline colour")), (Some("White"), vec!["White".into()]));
    assert_eq!((described(&h, "Fill colour").as_deref(), chosen(&h, "Fill colour")), (Some("Custom colour"), vec![]));
    h.get_by_label("Custom colour");
    assert_eq!(h.state().s.pointer_fill, [12, 34, 56], "drawing it changes nothing");
}

/// Else a slider that is being dragged would move away from under the pointer.
#[test]
fn nothing_moves_when_a_colour_becomes_a_custom_one() {
    let mut h = tall(AppState::default());
    click(&mut h, "Pointer settings, closed");
    let places = |h: &Harness<Rig>| h.query_all_by_role(Role::Slider).map(|n| n.rect()).collect::<Vec<_>>();
    let before = places(&h);
    h.state_mut().s.pointer_fill = [1, 2, 3];
    h.run();
    assert_eq!(places(&h), before);
}

#[test]
fn the_circle_has_no_settings_and_keeps_them() {
    let mut h = tall(AppState { pointer_fill: [255, 255, 0], ..AppState::default() });
    click(&mut h, "Pointer settings, closed");
    click(&mut h, "Circle");
    assert_eq!(changed(&AppState::default(), &h.state().s), ["pointer_fill", "pointer_shape"]);
    assert!(h.query_all_by_role(Role::Slider).all(|n| n.accesskit_node().is_disabled()));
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
