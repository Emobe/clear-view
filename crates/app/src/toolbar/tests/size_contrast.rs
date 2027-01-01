//! Menu > Toolbar size and contrast (ADR 0075, roadmap 15.9).

use cv_core::{ToolbarContrast, ToolbarSize};

use super::*;

const OPEN: Option<Area> = Some(Area::SizeContrast);

fn open(h: &mut Harness<Rig>) {
    enter(h, "Menu, closed");
    enter(h, "Toolbar size and contrast");
}

fn choice<'a>(h: &'a Harness<Rig>, name: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::RadioButton, name)
}

fn chosen(h: &Harness<Rig>) -> Vec<String> {
    h.query_all_by_role(Role::RadioButton)
        .filter(|n| n.accesskit_node().toggled() == Some(Toggled::True))
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}

#[test]
fn the_menu_opens_two_groups_of_choices() {
    let mut h = rig();
    open(&mut h);
    assert_eq!(h.state().bar.open, OPEN);
    assert_eq!(focused(&h), "Normal", "opened by keyboard: its first control");
    h.get_by_role_and_label(Role::Group, "Toolbar size and contrast");
    for (group, names) in [("Size", ["Normal", "Large", "Largest"]), ("High contrast", ["Automatic", "On", "Off"])] {
        let group = h.get_by_role_and_label(Role::RadioGroup, group);
        let radios = group.children_recursive().filter(|n| n.accesskit_node().role() == Role::RadioButton);
        assert_eq!(radios.filter_map(|n| n.accesskit_node().label()).collect::<Vec<_>>(), names);
    }
    assert_eq!(chosen(&h), ["Normal", "Automatic"]);
}

#[test]
fn esc_goes_back_to_menu() {
    let mut h = rig();
    open(&mut h);
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Menu, closed"));
    assert_eq!(h.state().asked, []);
}

#[test]
fn a_size_by_keyboard_counts_at_once_and_keeps_the_focus() {
    let mut h = rig();
    open(&mut h);
    for (name, size) in [("Large", ToolbarSize::Large), ("Largest", ToolbarSize::Largest)] {
        press(&mut h, Key::Tab);
        assert_eq!(focused(&h), name);
        press(&mut h, Key::Space);
        assert_eq!(h.state().s, AppState { toolbar_size: size, ..AppState::default() });
        assert_eq!(h.ctx.zoom_factor(), size.scale());
        assert_eq!((h.state().bar.open, focused(&h).as_str()), (OPEN, name));
        assert_eq!(chosen(&h), [name, "Automatic"]);
    }
    h.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    h.run();
    press(&mut h, Key::Enter);
    assert_eq!((h.state().s.toolbar_size, h.ctx.zoom_factor()), (ToolbarSize::Large, 1.5));
}

#[test]
fn high_contrast_by_keyboard_changes_the_colours_at_once() {
    let mut h = rig();
    open(&mut h);
    for _ in 0..4 {
        press(&mut h, Key::Tab);
    }
    assert_eq!(focused(&h), "On");
    assert_eq!(look::palette(&h.ctx), look::DARK);
    press(&mut h, Key::Space);
    assert_eq!(h.state().s, AppState { toolbar_contrast: ToolbarContrast::On, ..AppState::default() });
    assert_eq!(look::palette(&h.ctx), look::CONTRAST);
    assert_eq!(focused(&h), "On");
    press(&mut h, Key::Tab);
    press(&mut h, Key::Space);
    assert_eq!(h.state().s.toolbar_contrast, ToolbarContrast::Off);
    assert_eq!(look::palette(&h.ctx), look::DARK);
}

#[test]
fn a_click_with_the_mouse_puts_the_focus_on_the_choice() {
    let mut h = rig();
    click(&mut h, "Menu, closed");
    click(&mut h, "Toolbar size and contrast");
    assert_eq!(focused(&h), "Menu, open");
    choice(&h, "Largest").click();
    h.run();
    assert_eq!((h.state().s.toolbar_size, focused(&h).as_str()), (ToolbarSize::Largest, "Largest"));
    choice(&h, "Off").click();
    h.run();
    assert_eq!((h.state().s.toolbar_contrast, focused(&h).as_str()), (ToolbarContrast::Off, "Off"));
    assert_eq!(h.state().s.toolbar_size, ToolbarSize::Largest);
}

/// In a small window the choice made is scrolled to when everything around it grows.
#[test]
fn the_choice_stays_in_view_when_the_window_shrinks() {
    let mut h = rig();
    open(&mut h);
    let room = vec2(look::MIN_SIZE.x, 250.0);
    h.set_size(room);
    h.run();
    let r = choice(&h, "Normal").rect();
    assert!(r.top() >= 0.0 && r.bottom() <= room.y, "{r:?}");
}

#[test]
fn everything_stays_inside_the_smallest_window() {
    let mut h = Rig::new(AppState { toolbar_size: ToolbarSize::Largest, ..AppState::default() })
        .sized(vec2(look::MIN_SIZE.x, 700.0));
    enter(&mut h, "Menu, closed");
    let check = |h: &Harness<Rig>| {
        for n in h.root().children_recursive().filter(|n| CONTROLS.contains(&n.accesskit_node().role())) {
            let r = n.rect();
            assert!(r.left() >= 0.0 && r.right() <= look::MIN_SIZE.x, "{:?} at {r:?}", n.accesskit_node().label());
        }
    };
    check(&h);
    enter(&mut h, "Toolbar size and contrast");
    check(&h);
}

/// `CV_SHOTS=<folder> cargo test -p app size_contrast -- --ignored`
#[test]
#[ignore = "writes pictures"]
fn pictures_of_size_and_contrast() {
    use super::pictures::{fitted_in, save};
    let on = AppState { enabled: true, zoom: 10.0, ..AppState::default() };
    let normal = vec2(look::WIDTH, 860.0);
    // What a 1920 by 1080 screen has room for at 2 times, in points.
    let largest = vec2(952.0, 500.0);
    let narrow = vec2(look::MIN_SIZE.x, 500.0);
    let big = AppState { toolbar_size: ToolbarSize::Largest, ..on.clone() };
    let contrast = AppState { toolbar_contrast: ToolbarContrast::On, ..on.clone() };
    let both = AppState { toolbar_contrast: ToolbarContrast::On, ..big.clone() };
    let choose = |name: &'static str| {
        move |h: &mut Harness<Rig>| {
            open(h);
            choice(h, name).focus();
            h.run();
        }
    };
    let shot = |name: &str, room, s: &AppState, then: &dyn Fn(&mut Harness<Rig>)| {
        save(&mut fitted_in(room, Rig::new(s.clone()), then), name);
    };
    shot("15.9-menu-open", normal, &on, &|h| enter(h, "Menu, closed"));
    shot("15.9-size-contrast-open", normal, &on, &choose("Large"));
    shot("15.9-high-contrast", normal, &contrast, &choose("On"));
    shot("15.9-largest", largest, &big, &choose("Largest"));
    shot("15.9-largest-narrow", narrow, &big, &|_| {});
    shot("15.9-largest-narrow-open", narrow, &big, &choose("Largest"));
    shot("15.9-high-contrast-largest", largest, &both, &choose("On"));
    shot("15.9-high-contrast-zoom", normal, &AppState { enabled: false, ..contrast.clone() }, &|h| {
        h.get_by_label("Zoom").focus();
        h.run();
    });
    // egui's own controls, greyed ones and an open list too.
    shot("15.9-high-contrast-controls", vec2(look::WIDTH, 2000.0), &contrast, &|h| {
        click(h, "Menu, closed");
        click(h, "All settings");
        let detail = h.state().s.tts_verbosity.label();
        h.query_all_by_role(Role::ComboBox).find(|n| n.value().as_deref() == Some(detail)).expect("Detail").click();
        h.run();
    });
}
