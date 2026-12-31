//! The zoom: minus, the number, plus, and 1x under them (ADR 0074).

use cv_core::toolbar::Button;
use cv_core::{ZOOM_COARSE_FROM, ZOOM_MAX, ZOOM_MIN, ZOOM_STEP_COARSE, ZOOM_STEP_FINE};
use egui::{DragValue, FontFamily, FontId, Key, Modifiers, TextStyle, Ui, accesskit, vec2};

use super::key;
use crate::toolbar::{Frame, look, widgets};

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    let width = 2.0 * look::STEP.x + look::ZOOM_BOX.x + 2.0 * look::SPLIT_GAP;
    let size = vec2(width, look::BUTTON.y);
    widgets::wrap_block(ui, width);
    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(look::SPLIT_GAP);
        ui.horizontal(|ui| {
            if widgets::step_button(ui, "\u{2212}", "Zoom out").clicked() {
                frame.s.step_zoom(-1);
            }
            number(ui, frame);
            if widgets::step_button(ui, "+", "Zoom in").clicked() {
                frame.s.step_zoom(1);
            }
        });
        let one = Button::Zoom1x;
        let on = one.is_on(frame.s) == Some(true);
        let size = vec2(width, look::BUTTON.y - look::STEP.y - look::SPLIT_GAP);
        let r = widgets::text_button(ui, &key(one), size, one.label(), &one.name(frame.s), on);
        ui.ctx().accesskit_node_builder(r.id, |n| {
            n.set_toggled(if on { accesskit::Toggled::True } else { accesskit::Toggled::False });
        });
        if r.clicked() {
            one.click(frame.s);
        }
    });
}

/// The box with the number: type it, or change it with Up and Down, or drag it with the mouse.
fn number(ui: &mut Ui, frame: &mut Frame) {
    ui.push_id("zoom", |ui| {
        ui.spacing_mut().interact_size = look::ZOOM_BOX;
        ui.spacing_mut().button_padding.x = 8.0;
        let big = TextStyle::Name("zoom".into());
        ui.style_mut().text_styles.insert(big.clone(), FontId::new(look::NUMBER, FontFamily::Proportional));
        ui.style_mut().drag_value_text_style = big;

        // Up and Down take the hotkeys' steps, so they are taken before the box sees them.
        let id = ui.next_auto_id();
        if ui.memory(|m| m.has_focus(id)) {
            let (up, down) = ui.input_mut(|i| {
                (i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp), i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown))
            });
            (0..up).for_each(|_| frame.s.step_zoom(1));
            (0..down).for_each(|_| frame.s.step_zoom(-1));
        }
        // What a screen reader's own "increase" adds.
        let step = if frame.s.zoom < ZOOM_COARSE_FROM { ZOOM_STEP_FINE } else { ZOOM_STEP_COARSE };
        let r = ui.add(
            DragValue::new(&mut frame.s.zoom)
                .range(ZOOM_MIN..=ZOOM_MAX)
                .speed(step)
                .max_decimals(1)
                .custom_formatter(|v, _| format!("{}x", (v * 10.0).round() / 10.0))
                .custom_parser(parse)
                // Else "10" would show 1x first.
                .update_while_editing(false),
        );
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label("Zoom"));
        if r.changed() {
            frame.s.zoom = (frame.s.zoom * 10.0).round() / 10.0;
        }
        // Enter takes the number and leaves the box; the focus stays here.
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            r.request_focus();
        }
    });
}

/// "5", "5x", "2.5" or "2,5".
fn parse(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches(['x', 'X']).trim_end().replace(',', ".");
    text.parse().ok().filter(|v: &f64| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn a_zoom_can_be_typed_the_way_it_is_shown_or_with_a_comma() {
        assert_eq!(parse("5"), Some(5.0));
        assert_eq!(parse(" 2.5x "), Some(2.5));
        assert_eq!(parse("2,5"), Some(2.5));
        for not in ["", "x", "ten", "1.2.3", "inf", "nan"] {
            assert_eq!(parse(not), None, "{not:?}");
        }
    }
}
