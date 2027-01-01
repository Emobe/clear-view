//! A colour without a mouse (ADR 0074): a row of named colours, and red, green and blue sliders for
//! any other.

use egui::{Color32, Rect, Stroke, StrokeKind, Ui, accesskit, vec2};

use super::{beside, SWATCH, named, pick, rail_and_number, wrap_block};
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

/// Short enough for the three to stand side by side, also beside the scroll bar.
const RAIL: f32 = 140.0;
/// One part: its slider, number and text.
const PART: f32 = 284.0;

/// The colour's name, or "Custom colour".
fn title(value: [u8; 3]) -> &'static str {
    NAMED.iter().find(|(_, rgb)| *rgb == value).map_or("Custom colour", |(name, _)| name)
}

fn swatch(ui: &Ui, rect: Rect, [r, g, b]: [u8; 3]) {
    // The line shows where a swatch is that has the window's colour.
    let line = Stroke::new(1.5, look::palette(ui.ctx()).line);
    ui.painter().rect(rect, 3, Color32::from_rgb(r, g, b), line, StrokeKind::Outside);
}

/// Picks a colour. `name`, such as "Fill colour", stands in front and names the group and its sliders.
pub fn colour(ui: &mut Ui, name: &str, value: &mut [u8; 3]) {
    ui.push_id(name, |ui| {
        named(ui, accesskit::Role::Group, name);
        // Always there, so that nothing moves when a slider leaves a named colour.
        ui.horizontal(|ui| {
            beside(ui, name);
            let (rect, _) = ui.allocate_exact_size(vec2(2.0 * SWATCH, SWATCH), egui::Sense::hover());
            swatch(ui, rect, *value);
            ui.label(title(*value));
        });
        ui.horizontal_wrapped(|ui| {
            named(ui, accesskit::Role::RadioGroup, name);
            pick(ui, value, &NAMED.map(|(label, rgb)| (rgb, label, Some(rgb))))
        });
        ui.horizontal_wrapped(|ui| {
            for (part, shown) in value.iter_mut().zip(["Red", "Green", "Blue"]) {
                channel(ui, shown, &format!("{name}, {}", shown.to_lowercase()), part);
            }
        });
        // After the controls, so it says what they were just set to.
        ui.ctx().accesskit_node_builder(ui.unique_id(), |n| n.set_description(title(*value)));
    });
}

/// One of the three parts: a slider, a box for typing the number, and `shown` after them. Both
/// controls are called `name`, which also says whose part it is.
fn channel(ui: &mut Ui, shown: &str, name: &str, value: &mut u8) {
    // One block, so the parts wrap to the next line together.
    wrap_block(ui, PART);
    let size = vec2(PART, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(PART);
        rail_and_number(ui, name, value, 0..=255, 1.0, "", RAIL);
        beside(ui, shown);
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
