//! The big buttons. What they are called, what they say and what a click does is in cv-core's
//! `toolbar`; here is how each is drawn.

mod zoom;

use cv_core::AppState;
use cv_core::toolbar::{Button, NEEDS_SPEECH, Tab};
use egui::Ui;

use super::icons::Icon;
use super::widgets::{self, Face};
use super::{Area, Frame, Toolbar, look};

/// The control that has the focus at the start.
pub const FIRST: Button = Button::Magnifier;

const SPEECH_BUILT: bool = cfg!(feature = "tts");

/// The tabs that have a button to show, in order.
pub fn tabs() -> impl Iterator<Item = Tab> {
    Tab::shown(SPEECH_BUILT).iter().copied()
}

/// The buttons of `tab`, in order.
pub fn on(tab: Tab) -> impl Iterator<Item = Button> {
    tab.buttons(SPEECH_BUILT).iter().copied()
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

/// The key of the button that opens Picture and text.
pub const PICTURE: &str = "picture";

/// Picture and text. It switches nothing, so it is no [`Button`], has no arrow, and opens its settings with
/// a click on any part of it (ADR 0079).
pub fn picture(ui: &mut Ui, bar: &mut Toolbar) {
    let open = bar.open == Some(Area::Picture);
    let face = Face {
        icon: Icon::Picture,
        label: "Picture",
        shown: "and text",
        state: "",
        name: if open { "Picture and text, open" } else { "Picture and text, closed" },
        on: None,
        open,
    };
    widgets::wrap_block(ui, look::BUTTON.x);
    let r = widgets::button(ui, PICTURE, &face);
    if r.clicked() {
        bar.turn(Area::Picture, open, &r);
    }
}

/// Draws `button` and does what was clicked.
pub fn show(ui: &mut Ui, bar: &mut Toolbar, button: Button, frame: &mut Frame) {
    if button == Button::Zoom1x {
        return zoom::show(ui, frame);
    }
    let name = button.name(frame.s);
    let usable = button.usable(frame.s);
    let face = Face {
        icon: icon(button, frame.s),
        label: button.label(),
        // One that can't be used does nothing, whatever it is set to.
        shown: if usable { button.short_setting(frame.s) } else { NEEDS_SPEECH },
        state: if usable { button.setting(frame.s) } else { NEEDS_SPEECH },
        name: &name,
        on: button.is_on(frame.s).map(|on| on && usable),
        open: false,
    };
    let key = key(button);
    widgets::wrap_block(ui, if button.has_settings() { widgets::SPLIT_WIDTH } else { look::BUTTON.x });
    ui.add_enabled_ui(usable, |ui| {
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
