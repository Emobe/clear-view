//! Colour settings: the filter over the magnified picture.

use cv_core::ColorFilter;
use egui::Ui;

use crate::toolbar::{Frame, widgets};

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    let all = [ColorFilter::None, ColorFilter::Inverted, ColorFilter::Greyscale, ColorFilter::GreyscaleInverted];
    widgets::choices_by_space(ui, "Colour filter", &mut frame.s.color_filter, &all.map(|f| (f, f.label())));
}
