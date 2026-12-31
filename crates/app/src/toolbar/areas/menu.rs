//! The Menu: what is not a button of a tab.

use egui::{Ui, vec2};

use crate::toolbar::icons::Icon;
use crate::toolbar::{Area, Frame, Request, Toolbar, look, widgets};

pub fn show(ui: &mut Ui, bar: &mut Toolbar, frame: &mut Frame) {
    widgets::area(ui, "Menu", |ui| {
        ui.horizontal_wrapped(|ui| {
            let mut entry = |icon: Option<Icon>, text: &str| {
                let size = vec2(180.0, look::STEP.y);
                widgets::first(widgets::icon_button(ui, &format!("menu {text}"), size, icon, text, text, false))
            };
            let all = entry(None, "All settings");
            if all.clicked() {
                bar.turn(Area::AllSettings, false, &all);
            }
            if entry(Some(Icon::Minimise), "Minimise").clicked() {
                bar.open = None;
                frame.asked.push(Request::Minimise);
            }
            if entry(Some(Icon::Exit), "Exit").clicked() {
                frame.asked.push(Request::Exit);
            }
        });
    });
}
