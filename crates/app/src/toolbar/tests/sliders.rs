//! Numbers with a bar (ADR 0078, roadmap 19.3).

use cv_core::{DisplayMode, Edge, Interpolation};
use egui::accesskit::{Action, ActionRequest, TreeId};
use egui::{Event, PointerButton, Pos2, Rect, pos2};

use super::*;
use crate::toolbar::widgets;

/// Every slider can be used, and every one is there.
fn start() -> AppState {
    AppState {
        display_mode: DisplayMode::Docked(Edge::Top),
        interpolation: Interpolation::CleanEdge,
        pointer_fill: [100, 101, 102],
        ..AppState::default()
    }
}

fn sharpened() -> AppState {
    AppState { interpolation: Interpolation::Bicubic, sharpen_text: true, ..AppState::default() }
}

/// With the settings `area` open, in a window that has room for all of it.
fn opened(s: AppState, area: &str) -> Harness<'static, Rig> {
    opened_in(vec2(look::WIDTH, 1600.0), s, area)
}

fn opened_in(size: Vec2, s: AppState, area: &str) -> Harness<'static, Rig> {
    let mut h = Rig::new(s).sized(vec2(look::WIDTH, 1600.0));
    h.state_mut().speech = voices();
    open(&mut h, area);
    h.set_size(size);
    h.run();
    h
}

fn number<'a>(h: &'a Harness<Rig>, name: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::SpinButton, name)
}

fn go_to(h: &mut Harness<Rig>, name: &str) {
    number(h, name).focus();
    h.run();
    assert_eq!(focused(h), name);
}

fn shown(h: &Harness<Rig>, name: &str) -> String {
    number(h, name).accesskit_node().value().unwrap_or_default()
}

fn type_text(h: &mut Harness<Rig>, text: &str) {
    h.event(Event::Text(text.into()));
    h.run();
}

/// The bars that are drawn: their edges.
fn bars(h: &Harness<Rig>) -> Vec<Rect> {
    let shapes = h.output().shapes.iter();
    let edges = shapes.filter_map(|s| match &s.shape {
        // Of a greyed slider it is fainter, as everything on it.
        egui::Shape::Rect(r) if r.fill == egui::Color32::TRANSPARENT && r.stroke.width == 1.5 => Some(r.rect),
        _ => None,
    });
    edges.collect()
}

/// The bar beside the number.
fn bar(h: &Harness<Rig>, name: &str) -> Rect {
    let number = number(h, name).rect();
    let beside = |b: &Rect| (b.center().y - number.center().y).abs() < 1.0 && b.left() > number.right();
    let mut all: Vec<_> = bars(h).into_iter().filter(beside).collect();
    all.sort_by(|a, b| a.left().total_cmp(&b.left()));
    *all.first().unwrap_or_else(|| panic!("{name} has no bar"))
}

fn mouse(h: &mut Harness<Rig>, pos: Pos2, pressed: bool) {
    h.hover_at(pos);
    h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    h.run();
}

const IN_WINDOW: &[&str] = &["Panel size"];
const IN_POINTER: &[&str] =
    &["Pointer size", "Outline width", "Fill colour, red", "Fill colour, green", "Fill colour, blue"];

/// Every slider there is: the area, the settings it can be used with, and its names.
fn all() -> [(&'static str, AppState, &'static [&'static str]); 7] {
    [
        ("Window", start(), IN_WINDOW),
        ("Pointer", start(), IN_POINTER),
        ("Picture and text", start(), &["Edge smoothing", "Follow speed"]),
        ("Picture and text", sharpened(), &["Strength", "Follow speed"]),
        ("Speech", start(), &["Volume", "Speed"]),
        ("Mouse echo", start(), &["Hover delay"]),
        ("Follow word", start(), &["Highlight thickness"]),
    ]
}

/// ADR 0078: Up and Down take a step, Page Up and Page Down a large one.
#[test]
fn every_slider_takes_its_steps() {
    for (area, name, up, page_up, page_down, down) in [
        ("Speech", "Volume", "85", "100", "80", "75"),
        ("Speech", "Speed", "55", "75", "55", "50"),
        ("Mouse echo", "Hover delay", "350 ms", "600 ms", "350 ms", "300 ms"),
        ("Window", "Panel size", "40%", "60%", "40%", "35%"),
        ("Picture and text", "Follow speed", "0.2", "0.45", "0.2", "0.15"),
        ("Picture and text", "Edge smoothing", "0.12", "0.22", "0.12", "0.1"),
        ("Pointer", "Pointer size", "1.5", "2.5", "1.5", "1"),
        ("Pointer", "Outline width", "2 px", "4 px", "2 px", "1.5 px"),
        ("Pointer", "Fill colour, green", "106", "156", "106", "101"),
        ("Follow word", "Highlight thickness", "4 px", "7 px", "4 px", "3 px"),
    ] {
        let s = AppState {
            panel_size: 35,
            tts_rate_neutral: 50,
            edge_threshold: 0.1,
            pointer_size: 1.0,
            pointer_outline: 1.5,
            tts_read_highlight_thickness: 3,
            ..start()
        };
        let mut h = opened(s, area);
        go_to(&mut h, name);
        for (key, want) in [(Key::ArrowUp, up), (Key::PageUp, page_up), (Key::PageDown, page_down), (Key::ArrowDown, down)] {
            press(&mut h, key);
            assert_eq!((shown(&h, name).as_str(), focused(&h).as_str()), (want, name), "{name}: {key:?}");
        }
    }
    let mut h = opened(AppState { sharpen_strength: 0.5, ..sharpened() }, "Picture and text");
    go_to(&mut h, "Strength");
    for (key, want) in [(Key::ArrowUp, 0.55), (Key::PageUp, 0.8), (Key::PageUp, 1.0), (Key::ArrowDown, 0.95)] {
        press(&mut h, key);
        assert_eq!(h.state().s.sharpen_strength, want);
    }
}

#[test]
fn a_step_adds_to_the_number_and_never_rounds_it() {
    let s = AppState { tts_mouse_echo_delay_ms: 125, smooth_speed: 0.123, ..start() };
    let mut h = opened(s.clone(), "Mouse echo");
    go_to(&mut h, "Hover delay");
    press(&mut h, Key::ArrowUp);
    assert_eq!(h.state().s.tts_mouse_echo_delay_ms, 175);

    let mut h = opened(s, "Picture and text");
    go_to(&mut h, "Follow speed");
    press(&mut h, Key::Tab);
    assert_eq!(h.state().s.smooth_speed, 0.123, "the box shows 0.12, and passing it changes nothing");
    go_to(&mut h, "Follow speed");
    press(&mut h, Key::ArrowUp);
    assert_eq!(h.state().s.smooth_speed, 0.173);
}

/// 0.15 and 0.05 are not exact numbers, and nothing of that is shown or saved.
#[test]
fn many_steps_leave_no_noise() {
    let mut h = opened(AppState { smooth_speed: 0.15, ..start() }, "Picture and text");
    go_to(&mut h, "Follow speed");
    for at in 4..=20 {
        press(&mut h, Key::ArrowUp);
        let want = (at * 5) as f64 / 100.0;
        let saved = serde_json::to_string(&h.state().s.smooth_speed).unwrap();
        assert_eq!(saved.parse::<f64>().unwrap(), want, "{saved}");
        assert!(saved.len() <= 4, "{saved}");
        assert_eq!(shown(&h, "Follow speed"), want.to_string());
    }
}

#[test]
fn a_step_stays_in_the_range() {
    let mut h = opened(AppState { tts_volume: 97, ..start() }, "Speech");
    go_to(&mut h, "Volume");
    press(&mut h, Key::ArrowUp);
    press(&mut h, Key::PageUp);
    assert_eq!(h.state().s.tts_volume, 100);
    for _ in 0..7 {
        press(&mut h, Key::PageDown);
    }
    assert_eq!(h.state().s.tts_volume, 0);
    let mut h = opened(AppState { smooth_speed: 0.03, ..start() }, "Picture and text");
    go_to(&mut h, "Follow speed");
    press(&mut h, Key::ArrowDown);
    assert_eq!(h.state().s.smooth_speed, 0.01);
}

#[test]
fn a_held_key_goes_on_stepping() {
    let mut h = opened(AppState { tts_volume: 20, ..start() }, "Speech");
    go_to(&mut h, "Volume");
    hold(&mut h, Key::ArrowUp);
    assert_eq!(h.state().s.tts_volume, 60);
    hold(&mut h, Key::PageDown);
    assert_eq!(h.state().s.tts_volume, 0);
}

/// Left and Right go through the number that is being typed, as in every box.
#[test]
fn left_and_right_change_nothing() {
    let mut h = opened(start(), "Speech");
    go_to(&mut h, "Volume");
    for key in [Key::ArrowLeft, Key::ArrowRight, Key::ArrowRight] {
        press(&mut h, key);
        assert_eq!((h.state().s.tts_volume, focused(&h).as_str()), (80, "Volume"));
    }
}

#[test]
fn page_up_and_down_do_not_scroll() {
    let mut h = opened_in(vec2(look::WIDTH, 300.0), start(), "Speech");
    go_to(&mut h, "Volume");
    let at = number(&h, "Volume").rect();
    for key in [Key::PageUp, Key::PageDown, Key::PageDown, Key::ArrowDown] {
        press(&mut h, key);
        assert_eq!(number(&h, "Volume").rect(), at, "{key:?}");
    }
}

#[test]
fn a_number_is_typed_as_it_is_shown_or_with_a_comma() {
    let mut h = opened(start(), "Pointer");
    go_to(&mut h, "Outline width");
    for (text, want) in [("3", 3.0), ("2.5 px", 2.5), ("1,5", 1.5), ("none", 1.5), ("99", 8.0)] {
        type_text(&mut h, text);
        press(&mut h, Key::Enter);
        assert_eq!((h.state().s.pointer_outline, focused(&h).as_str()), (want, "Outline width"), "{text}");
    }
    type_text(&mut h, "4");
    assert_eq!(h.state().s.pointer_outline, 8.0, "still typing");
    press(&mut h, Key::Escape);
    assert_eq!((h.state().s.pointer_outline, shown(&h, "Outline width").as_str()), (8.0, "8 px"));
    assert!(h.state().bar.open.is_some(), "Esc dropped the number and nothing else");
}

#[test]
fn what_is_typed_after_a_step_takes_the_place_of_the_whole_number() {
    let mut h = opened(AppState { tts_volume: 95, ..start() }, "Speech");
    go_to(&mut h, "Volume");
    // One digit longer than before.
    press(&mut h, Key::ArrowUp);
    type_text(&mut h, "4");
    press(&mut h, Key::Enter);
    assert_eq!(h.state().s.tts_volume, 4);
    // A step drops what was typed, so Esc closes the area at once.
    type_text(&mut h, "9");
    press(&mut h, Key::ArrowUp);
    assert_eq!((h.state().s.tts_volume, shown(&h, "Volume").as_str()), (9, "9"));
    press(&mut h, Key::Escape);
    assert_eq!((h.state().bar.open, focused(&h).as_str()), (None, "Speech settings, closed"));
}

/// Also where the number is at the end of its range, and stays what it was.
#[test]
fn a_step_that_changes_nothing_drops_what_was_typed() {
    for (volume, key) in [(100, Key::ArrowUp), (100, Key::PageUp), (0, Key::ArrowDown), (0, Key::PageDown)] {
        let mut h = opened(AppState { tts_volume: volume, ..start() }, "Speech");
        go_to(&mut h, "Volume");
        type_text(&mut h, "9");
        press(&mut h, key);
        assert_eq!(shown(&h, "Volume"), volume.to_string(), "{key:?}");
        press(&mut h, Key::Tab);
        assert_eq!(h.state().s.tts_volume, volume, "{key:?}: 9 does not count later");
    }
    for (zoom, key) in [(20.0, Key::ArrowUp), (1.0, Key::ArrowDown)] {
        let mut h = opened(AppState { zoom, ..start() }, "Pointer");
        go_to(&mut h, "Zoom");
        type_text(&mut h, "9");
        press(&mut h, key);
        press(&mut h, Key::Tab);
        assert_eq!(h.state().s.zoom, zoom, "{key:?}");
    }
}

/// The zoom has no large step, so Page Up leaves there what was typed, and Esc drops only that.
#[test]
fn page_up_in_the_zoom_takes_nothing() {
    let mut h = opened(AppState { zoom: 2.0, ..start() }, "Pointer");
    go_to(&mut h, "Zoom");
    type_text(&mut h, "12");
    press(&mut h, Key::PageUp);
    press(&mut h, Key::Escape);
    assert_eq!((h.state().s.zoom, shown(&h, "Zoom").as_str()), (2.0, "2x"));
    assert!(h.state().bar.open.is_some(), "Esc dropped the number and nothing else");
}

/// Presses `key` in each of the next frames, as when it is held down.
fn in_a_row(h: &mut Harness<Rig>, key: Key, times: usize) {
    for _ in 0..times {
        h.event(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    }
    // One frame for each event.
    h.run();
}

/// The arrow keys stay in the group, the list or the box also when one comes in every frame.
#[test]
fn a_held_arrow_key_skips_nothing_and_leaves_nothing() {
    for (times, want) in [(2, "Greyscale"), (3, "Greyscale inverted"), (4, "None")] {
        let mut h = opened(start(), "Colour");
        h.get_by_role_and_label(Role::RadioButton, "None").focus();
        h.run();
        in_a_row(&mut h, Key::ArrowRight, times);
        assert_eq!(focused(&h), want, "{times}");
    }
    let mut h = opened(start(), "Speech");
    h.get_by_role_and_label(Role::RadioButton, "Normal").focus();
    h.run();
    let volume = h.state().s.tts_volume;
    in_a_row(&mut h, Key::ArrowDown, 7);
    assert_eq!((focused(&h).as_str(), h.state().s.tts_volume), ("Full", volume));
    // The box gets the focus and the keys one after the other.
    number(&h, "Volume").focus();
    in_a_row(&mut h, Key::ArrowDown, 3);
    assert_eq!((focused(&h).as_str(), h.state().s.tts_volume), ("Volume", volume - 15));
    let mut h = opened(start(), "Speech");
    h.get_by_label("Menu, closed").focus();
    h.run();
    press(&mut h, Key::Enter);
    enter(&mut h, "Hotkeys");
    let lines: Vec<String> =
        h.query_all_by_role(Role::ListItem).map(|n| n.accesskit_node().label().unwrap_or_default()).collect();
    assert_eq!(focused(&h), lines[0]);
    in_a_row(&mut h, Key::ArrowDown, 5);
    assert_eq!(focused(&h), lines[5]);
}

#[test]
fn the_bar_is_for_the_mouse_and_gives_the_number_the_focus() {
    let mut h = opened(start(), "Speech");
    let rail = bar(&h, "Volume");
    mouse(&mut h, rail.center(), true);
    assert_eq!((h.state().s.tts_volume, focused(&h).as_str()), (50, "Volume"));
    for (x, want) in [(rail.right() + 50.0, 100), (rail.left() - 50.0, 0)] {
        h.hover_at(pos2(x, rail.center().y));
        h.run();
        assert_eq!((h.state().s.tts_volume, shown(&h, "Volume")), (want, want.to_string()));
    }
    mouse(&mut h, rail.center(), false);
    assert_eq!((h.state().s.tts_volume, focused(&h).as_str()), (50, "Volume"));
    press(&mut h, Key::ArrowUp);
    assert_eq!(h.state().s.tts_volume, 55);
}

#[test]
fn the_bar_gives_round_numbers() {
    let mut h = opened(start(), "Mouse echo");
    let rail = bar(&h, "Hover delay");
    for part in [0.13, 0.4, 0.77] {
        let at = pos2(egui::lerp(rail.x_range(), part), rail.center().y);
        mouse(&mut h, at, true);
        mouse(&mut h, at, false);
        assert_eq!(h.state().s.tts_mouse_echo_delay_ms % 10, 0);
    }
    let mut h = opened(start(), "Picture and text");
    let rail = bar(&h, "Follow speed");
    mouse(&mut h, pos2(egui::lerp(rail.x_range(), 0.33), rail.center().y), true);
    assert!(serde_json::to_string(&h.state().s.smooth_speed).unwrap().len() <= 4);
}

#[test]
fn a_greyed_bar_does_nothing() {
    let s = AppState { tts_enabled: false, ..start() };
    let mut h = opened(s.clone(), "Speech");
    let rail = bar(&h, "Volume");
    mouse(&mut h, rail.center(), true);
    mouse(&mut h, rail.center(), false);
    let target_node = number(&h, "Volume").accesskit_node().locate().0;
    let action = Action::Increment;
    h.event(Event::AccessKitActionRequest(ActionRequest { action, target_tree: TreeId::ROOT, target_node, data: None }));
    h.run();
    assert_eq!(h.state().s, s);
}

/// A number typed in one box counts when the bar of another one is used, before it or after it.
#[test]
fn a_typed_number_counts_when_a_bar_takes_the_focus() {
    for (typed, used) in [("Volume", "Speed"), ("Speed", "Volume")] {
        let mut h = opened(AppState { tts_volume: 1, tts_rate_neutral: 1, ..start() }, "Speech");
        go_to(&mut h, typed);
        type_text(&mut h, "33");
        let at = bar(&h, used).center();
        mouse(&mut h, at, true);
        mouse(&mut h, at, false);
        let s = &h.state().s;
        let want = if typed == "Volume" { (33, 50) } else { (50, 33) };
        assert_eq!((s.tts_volume, s.tts_rate_neutral, focused(&h).as_str()), (want.0, want.1, used));
    }
}

/// One stop for Tab, and no slider for a screen reader.
#[test]
fn a_slider_is_one_number_and_nothing_else() {
    for (area, s, names) in all() {
        let h = opened(s, area);
        assert!(h.query_by_role(Role::Slider).is_none(), "{area}");
        for name in names {
            assert_eq!(h.query_all_by_label(name).filter(|n| !n.accesskit_node().is_hidden()).count(), 1, "{name}");
        }
    }
    let mut h = opened(start(), "Speech");
    go_to(&mut h, "Volume");
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Speed");
    press(&mut h, Key::Tab);
    assert_eq!(focused(&h), "Normal");
}

#[test]
fn a_screen_reader_takes_the_same_step_and_hears_the_same_number() {
    let mut h = opened(AppState { smooth_speed: 0.15, ..start() }, "Picture and text");
    let name = "Follow speed";
    for (action, want) in [(Action::Increment, 0.2), (Action::Increment, 0.25), (Action::Decrement, 0.2)] {
        // Without the keyboard focus.
        let target_node = number(&h, name).accesskit_node().locate().0;
        h.event(Event::AccessKitActionRequest(ActionRequest { action, target_tree: TreeId::ROOT, target_node, data: None }));
        h.run();
        assert_eq!(h.state().s.smooth_speed, want);
        assert_eq!(number(&h, name).accesskit_node().numeric_value(), Some(f64::from(want * 100.0).round() / 100.0));
    }
    assert_eq!(number(&h, name).accesskit_node().numeric_value_step(), Some(0.05));
    // With its unit, also while it has the focus.
    let mut h = opened(start(), "Mouse echo");
    assert_eq!(shown(&h, "Hover delay"), "300 ms");
    go_to(&mut h, "Hover delay");
    assert_eq!(shown(&h, "Hover delay"), "300 ms");
}

/// The box keeps its size when it gets the focus, and so the bar its place.
#[test]
fn nothing_moves_when_the_number_gets_the_focus() {
    for (area, s, names) in all() {
        let mut h = opened(s, area);
        for name in names {
            let before = (number(&h, name).rect(), bar(&h, name));
            go_to(&mut h, name);
            assert_eq!((number(&h, name).rect(), bar(&h, name)), before, "{name}");
        }
    }
}

/// Also in a window where the area scrolls.
#[test]
fn the_name_and_the_number_are_in_view_at_14x() {
    for size in [vec2(look::WIDTH, 1600.0), vec2(look::WIDTH, 260.0), vec2(look::MIN_SIZE.x, 260.0)] {
        for (area, s, names) in all() {
            let mut h = opened_in(size, s, area);
            for name in names {
                // By Tab, which scrolls.
                for _ in 0..40 {
                    if focused(&h) == *name {
                        break;
                    }
                    press(&mut h, Key::Tab);
                }
                let (_, part) = h.state().bar.focused(&h.ctx).unwrap();
                let view = super::high_zoom::view(&h);
                let number = number(&h, name).rect();
                // "Red" stands over "Fill colour, red".
                let of_the_name = |text: String| name.to_lowercase().ends_with(&text.to_lowercase());
                let text = |n: &egui_kittest::Node| n.accesskit_node().value().is_some_and(of_the_name);
                let names = h.query_all_by_role(Role::Label).filter(text).map(|n| n.rect());
                let above = names.filter(|r| r.left() == number.left() && r.bottom() <= number.top());
                let label = above.max_by(|a, b| a.top().total_cmp(&b.top())).expect("the name stands over the number");
                assert!(part.contains_rect(label) && part.contains_rect(number), "{name}");
                assert!(view.contains_rect(label) && view.contains_rect(number), "{name}: {label:?} {number:?} in {view:?}");
                let window = Rect::from_min_size(Pos2::ZERO, size);
                assert!(window.contains_rect(part), "{name}: {part:?} in {size:?}");
                // The ring around the number is not drawn over the name.
                assert!(number.top() - label.bottom() >= 1.5 * look::RING, "{name}");
            }
        }
    }
}

/// ADR 0075: the empty part of a slider has an edge of the line's colour, in every palette and every
/// area.
#[test]
fn every_bar_has_an_edge() {
    for palette in [look::DARK, look::LIGHT, look::CONTRAST] {
        for (area, s, names) in all() {
            let mut h = Rig { palette, ..Rig::new(s) }.sized(vec2(look::WIDTH, 1600.0));
            open(&mut h, area);
            for name in names {
                let rail = bar(&h, name);
                let line = h.output().shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.rect == rail && r.stroke.width == 1.5 => Some(r.stroke.color),
                    _ => None,
                });
                assert_eq!(line, Some(palette.line), "{name}");
            }
        }
    }
}

/// In the narrowest window the bar gets shorter and nothing is cut off.
#[test]
fn a_bar_ends_inside_the_narrowest_window() {
    for (area, s, names) in all() {
        let h = opened_in(vec2(look::MIN_SIZE.x, 3000.0), s, area);
        for name in names {
            let rail = bar(&h, name);
            assert!(rail.width() >= 100.0 && rail.right() <= look::MIN_SIZE.x - 20.0, "{name}: {rail:?}");
        }
    }
}

#[test]
fn a_control_without_words_is_shown_whole() {
    let mut h = opened(start(), "Picture and text");
    h.get_by_role_and_label(Role::SpinButton, "Zoom").focus();
    h.run();
    let r = h.ctx.read_response(h.state().bar.focused(&h.ctx).unwrap().0).unwrap();
    assert_eq!(widgets::part_to_see(&r), r.rect);
}

/// `CV_SHOTS=<folder> cargo test -p app pictures_of_19_3 -- --ignored`
#[test]
#[ignore = "writes pictures"]
fn pictures_of_19_3() {
    use super::pictures::{fitted, fitted_in, save};
    let narrow = vec2(look::MIN_SIZE.x, 1400.0);
    let to = |area: &'static str, name: &'static str| {
        move |h: &mut Harness<Rig>| {
            h.state_mut().speech = voices();
            open(h, area);
            if !name.is_empty() {
                go_to(h, name);
            }
        }
    };
    let named = || Rig::new(AppState::default());
    let custom = || Rig::new(AppState { pointer_fill: [120, 40, 90], ..AppState::default() });
    save(&mut fitted(named(), to("Pointer", "Pointer size")), "19.3-pointer-named");
    save(&mut fitted(custom(), to("Pointer", "Fill colour, green")), "19.3-pointer-custom");
    save(&mut fitted(Rig { palette: look::LIGHT, ..custom() }, to("Pointer", "")), "19.3-pointer-custom-light");
    save(&mut fitted(named(), to("Speech", "Volume")), "19.3-speech");
    let contrast = AppState { toolbar_contrast: cv_core::ToolbarContrast::On, ..AppState::default() };
    save(&mut fitted(Rig::new(contrast), to("Speech", "Speed")), "19.3-speech-high-contrast");
    save(&mut fitted(named(), to("Picture and text", "Follow speed")), "19.3-picture-and-text");
    save(&mut fitted_in(narrow, custom(), to("Pointer", "Fill colour, blue")), "19.3-pointer-custom-narrow");
    save(&mut fitted_in(narrow, named(), to("Speech", "Volume")), "19.3-speech-narrow");
    save(&mut fitted_in(narrow, named(), to("Mouse echo", "Hover delay")), "19.3-mouse-echo-narrow");
}
