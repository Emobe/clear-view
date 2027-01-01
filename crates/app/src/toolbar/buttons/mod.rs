//! The big buttons. What they are called, what they say and what a click does is in cv-core's
//! `toolbar`; here is how each is drawn.

mod zoom;

use cv_core::toolbar::{Button, Tab};
use cv_core::{AppState, DisplayMode, Edge};
use egui::Ui;

use super::icons::Icon;
use super::widgets::{self, Face};
use super::{Area, Frame, Toolbar};

/// The buttons that are finished. A tab without any stays hidden (PRODUCT.md: no dead buttons).
const BUILT: &[Button] = &[Button::Magnifier, Button::Zoom1x, Button::Window];

/// The control that has the focus at the start.
pub const FIRST: Button = Button::Magnifier;

const SPEECH_BUILT: bool = cfg!(feature = "tts");

/// The tabs that have a button to show, in order.
pub fn tabs() -> impl Iterator<Item = Tab> {
    Tab::shown(SPEECH_BUILT).iter().copied().filter(|t| on(*t).next().is_some())
}

/// The buttons of `tab`, in order.
pub fn on(tab: Tab) -> impl Iterator<Item = Button> {
    tab.buttons(SPEECH_BUILT).iter().copied().filter(|b| BUILT.contains(b))
}

/// The button's key for the keyboard focus.
pub fn key(button: Button) -> String {
    format!("{button:?}")
}

pub fn icon(button: Button, s: &AppState) -> Icon {
    match button {
        Button::Magnifier => Icon::Magnifier { on: s.enabled },
        // It has no icon: `zoom` draws it.
        Button::Zoom1x => Icon::Magnifier { on: true },
        Button::Window => Icon::Window(s.display_mode),
        Button::Colour => Icon::Colour,
        Button::Pointer => Icon::Pointer,
        Button::Focus => Icon::Focus,
        Button::Speech => Icon::Speech,
        Button::TypingEcho => Icon::TypingEcho,
        Button::MouseEcho => Icon::MouseEcho,
        Button::Caret => Icon::Caret,
        Button::Reading => Icon::Reading,
    }
}

/// Whether `button` can be used now: with speech off, the other Reader buttons do nothing (ADR 0074).
fn usable(button: Button, s: &AppState) -> bool {
    match button {
        Button::TypingEcho | Button::MouseEcho | Button::Caret | Button::Reading => s.tts_enabled,
        _ => true,
    }
}

/// The longest line `button` can have under its label, if it is too long for the usual width.
fn longest(button: Button) -> &'static str {
    match button {
        Button::Window => DisplayMode::Docked(Edge::Bottom).label(),
        _ => "",
    }
}

/// Draws `button` and does what was clicked.
pub fn show(ui: &mut Ui, bar: &mut Toolbar, button: Button, frame: &mut Frame) {
    if button == Button::Zoom1x {
        return zoom::show(ui, frame);
    }
    let name = button.name(frame.s);
    let face = Face {
        icon: icon(button, frame.s),
        label: button.label(),
        state: button.setting(frame.s),
        longest: longest(button),
        name: &name,
        on: button.is_on(frame.s),
    };
    let key = key(button);
    let usable = usable(button, frame.s);
    // Its room is taken first: what is drawn in a `Ui` of its own does not go to the next line.
    let size = widgets::size(ui, &face, button.has_settings());
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Min), |ui| {
        if !usable {
            ui.disable();
        }
        if !button.has_settings() {
            if widgets::button(ui, &key, &face).clicked() {
                button.click(frame.s);
            }
            return;
        }
        let area = Area::Settings(button);
        let open = bar.open == Some(area);
        let split = widgets::split_button(ui, &key, &face, &button.arrow_name(open), open);
        if split.main.clicked() {
            button.click(frame.s);
        }
        if split.arrow.clicked() {
            bar.turn(area, open, &split.arrow);
        }
    });
}
