//! The Menu: what is not a button of a tab.

use egui::{Ui, vec2};

use crate::toolbar::icons::Icon;
use crate::toolbar::{Area, Frame, MENU, Request, Toolbar, look, widgets};

const LOOK: &str = "Toolbar size and contrast";

pub fn show(ui: &mut Ui, bar: &mut Toolbar, frame: &mut Frame) {
    widgets::area(ui, "Menu", |ui| {
        ui.horizontal_wrapped(|ui| {
            let mut entry = |icon: Option<Icon>, text: &str| {
                // The longest text sets its own width.
                let size = vec2(if text == LOOK { 260.0 } else { 180.0 }, look::STEP.y);
                widgets::first(widgets::icon_button(ui, &format!("menu {text}"), size, icon, text, text, false))
            };
            let all = entry(None, "All settings");
            if all.clicked() {
                bar.turn(Area::AllSettings, false, &all);
            }
            let size_contrast = entry(None, LOOK);
            if size_contrast.clicked() {
                bar.turn(Area::SizeContrast, false, &size_contrast);
            }
            let minimise = entry(Some(Icon::Minimise), "Minimise");
            if minimise.clicked() {
                bar.open = None;
                // Where it is when the toolbar comes back: this entry is gone then.
                minimise.ctx.memory_mut(|m| m.request_focus(widgets::id(MENU)));
                frame.asked.push(Request::Minimise);
            }
            if entry(Some(Icon::Exit), "Exit").clicked() {
                frame.asked.push(Request::Exit);
            }
        });
    });
}
