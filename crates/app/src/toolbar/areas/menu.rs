//! The Menu: what is not a button of a tab.

use egui::{Id, Ui, vec2};

use crate::toolbar::icons::Icon;
use crate::toolbar::{Area, Frame, MENU, Request, Toolbar, look, widgets};

const LOOK: &str = "Toolbar size and contrast";

/// The entries that open a page.
const PAGES: [(&str, Area); 5] = [
    (LOOK, Area::SizeContrast),
    ("Hotkeys", Area::Hotkeys),
    (super::starting::TITLE, Area::Starting),
    (super::reset::TITLE, Area::Reset),
    ("About", Area::About),
];

fn key(entry: &str) -> String {
    format!("menu {entry}")
}

/// The entry that opens `page`, if it is a page of the Menu.
pub fn entry(page: Area) -> Option<Id> {
    PAGES.iter().find(|(_, area)| *area == page).map(|(text, _)| widgets::id(&key(text)))
}

pub fn show(ui: &mut Ui, bar: &mut Toolbar, frame: &mut Frame) {
    widgets::area(ui, "Menu", |ui| {
        ui.horizontal_wrapped(|ui| {
            let mut entry = |icon: Option<Icon>, text: &str| {
                // The longest text sets its own width.
                let size = vec2(if text == LOOK { 260.0 } else { 164.0 }, look::STEP.y);
                widgets::first(widgets::icon_button(ui, &key(text), size, icon, text, text, false))
            };
            for (text, area) in PAGES {
                let r = entry(None, text);
                if r.clicked() {
                    bar.turn(area, false, &r);
                }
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
