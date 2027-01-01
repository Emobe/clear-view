//! A colour without a mouse (ADR 0074, 0078): a row of named colours and "Custom colour", which has a
//! number each for red, green and blue.

use egui::{Color32, Context, Id, Rect, Stroke, StrokeKind, Ui, accesskit, vec2};

use super::{Number, SWATCH, beside, named, number_width, pick, slider_with_bar, wrap_block};
use crate::toolbar::look;

/// The colours with a name: strong ones that can be told apart. Blue and Amber are the first
/// settings of the pointer and of the word being read, so those have a name too.
const NAMED: [(&str, [u8; 3]); 11] = [
    ("Black", [0, 0, 0]),
    ("White", [255, 255, 255]),
    ("Grey", [128, 128, 128]),
    ("Yellow", [255, 255, 0]),
    ("Amber", [255, 200, 0]),
    ("Orange", [255, 128, 0]),
    ("Red", [255, 0, 0]),
    ("Magenta", [255, 0, 255]),
    ("Blue", [26, 102, 255]),
    ("Cyan", [0, 255, 255]),
    ("Green", [0, 255, 0]),
];

const CUSTOM: &str = "Custom colour";

/// Short enough for the three to stand side by side, also beside the scroll bar.
const BAR: f32 = 200.0;

/// The colour's name, or "Custom colour".
fn title(value: [u8; 3]) -> &'static str {
    NAMED.iter().find(|(_, rgb)| *rgb == value).map_or(CUSTOM, |(name, _)| name)
}

fn swatch(ui: &Ui, rect: Rect, [r, g, b]: [u8; 3]) {
    // The line shows where a swatch is that has the window's colour.
    let line = Stroke::new(1.5, look::palette(ui.ctx()).line);
    ui.painter().rect(rect, 3, Color32::from_rgb(r, g, b), line, StrokeKind::Outside);
}

/// The colours that "Custom colour" was chosen for since the settings area opened. It is not saved.
fn customs() -> Id {
    Id::new("toolbar-custom-colours")
}

/// Another settings area opened: a colour with a name shows that name again.
pub fn forget_custom(ctx: &Context) {
    ctx.data_mut(|d| d.remove_temp::<Vec<Id>>(customs()));
}

/// Picks a colour. `name`, such as "Fill colour", stands in front and names the group and its numbers.
pub fn colour(ui: &mut Ui, name: &str, value: &mut [u8; 3]) {
    ui.push_id(name, |ui| {
        named(ui, accesskit::Role::Group, name);
        let id = ui.unique_id();
        // Once it is custom it stays so, also when the numbers come to those of a named colour: else
        // they would go away while they are being set.
        let was = ui.data(|d| d.get_temp::<Vec<Id>>(customs())).is_some_and(|all| all.contains(&id));
        let mut custom = was || title(*value) == CUSTOM;
        let shown = |custom, value| if custom { CUSTOM } else { title(value) };
        ui.horizontal(|ui| {
            beside(ui, name);
            let (rect, _) = ui.allocate_exact_size(vec2(2.0 * SWATCH, SWATCH), egui::Sense::hover());
            swatch(ui, rect, *value);
            ui.label(shown(custom, *value));
        });
        ui.horizontal_wrapped(|ui| {
            named(ui, accesskit::Role::RadioGroup, name);
            let mut all = NAMED.map(|(label, rgb)| (Some(rgb), label, Some(rgb))).to_vec();
            all.push((None, CUSTOM, None));
            let mut choice = (!custom).then_some(*value);
            if pick(ui, &mut choice, &all) {
                custom = choice.is_none();
                // Custom keeps the colour as it is.
                *value = choice.unwrap_or(*value);
                // The name above was drawn already.
                ui.ctx().request_repaint();
            }
        });
        ui.data_mut(|d| {
            let all = d.get_temp_mut_or_default::<Vec<Id>>(customs());
            all.retain(|other| *other != id);
            all.extend(custom.then_some(id));
        });
        if custom {
            // With `horizontal_wrapped` each would stand in the middle of the line, lower than the last.
            let (size, top) = (vec2(ui.available_width(), 0.0), egui::Layout::left_to_right(egui::Align::Min));
            ui.allocate_ui_with_layout(size, top.with_main_wrap(true), |ui| {
                for (part, shown) in value.iter_mut().zip(["Red", "Green", "Blue"]) {
                    channel(ui, shown, &format!("{name}, {}", shown.to_lowercase()), part);
                }
            });
        }
        // After the controls, so it says what they were just set to.
        ui.ctx().accesskit_node_builder(ui.unique_id(), |n| n.set_description(shown(custom, *value)));
    });
}

/// One of the three parts, with `shown` over its number. `name` also says whose part it is.
fn channel(ui: &mut Ui, shown: &str, name: &str, value: &mut u8) {
    let number = Number { shown, ..Number::new(name, 5.0, 50.0, "") };
    // One block, so the parts wrap to the next line together.
    let width = number_width(ui, &(0..=255_u8), &number) + ui.spacing().item_spacing.x + BAR;
    wrap_block(ui, width);
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        slider_with_bar(ui, value, 0..=255, &number, BAR);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_core::AppState;

    #[test]
    fn the_first_settings_have_a_name() {
        let s = AppState::default();
        assert_eq!(title(s.pointer_fill), "Blue");
        assert_eq!(title(s.pointer_outline_colour), "White");
        assert_eq!(title(s.tts_read_highlight_colour), "Amber");
        assert_eq!(title([26, 102, 254]), "Custom colour");
    }

    #[test]
    fn no_name_and_no_colour_is_there_twice() {
        for (i, (name, rgb)) in NAMED.iter().enumerate() {
            assert!(NAMED[..i].iter().all(|(n, c)| n != name && c != rgb), "{name}");
        }
    }
}
