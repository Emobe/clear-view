//! Menu > Reset settings: everything back to how it was at first, and the way back (ADR 0079).

use cv_core::AppState;
use egui::{Ui, vec2};

use crate::toolbar::{Frame, Toolbar, look, widgets};

pub const TITLE: &str = "Reset settings";

const RESET: &str = "Reset now";
const UNDO: &str = "Undo reset";

pub fn show(ui: &mut Ui, bar: &mut Toolbar, frame: &mut Frame) {
    widgets::area(ui, TITLE, |ui| {
        ui.label(
            "Puts the settings back to how they were at first: the view goes to full screen, and speech on. Zoom, the \
             colour filter and the toolbar's size and contrast stay, so that you can still read the screen. \
             Starting with Windows is a setting of Windows, and stays too.",
        );
        ui.horizontal_wrapped(|ui| {
            // What a press did, or will do, is its description: speech says that too.
            let button = |ui: &mut Ui, name: &str, about: &str| {
                let r = widgets::first(widgets::text_button(ui, name, vec2(150.0, look::STEP.y), name, name, false));
                ui.ctx().accesskit_node_builder(r.id, |n| n.set_description(about));
                r.clicked()
            };
            // Undo is drawn from the next frame on, and gets the focus only then. In this one it would take the
            // same press of Enter, and a focus on what is not drawn ends the program in AccessKit.
            let can_undo = bar.before_reset.is_some();
            if button(ui, RESET, "Full screen, speech on. Keeps zoom and colour filter") {
                let before = frame.s.clone();
                frame.s.take_settings_of(AppState::default());
                // A second press that changes nothing must not take the place of what the first one put away.
                // What only remembers the last edge and echo used is no change that anyone sees.
                let seen = AppState {
                    last_edge: frame.s.last_edge,
                    last_typing_echo: frame.s.last_typing_echo,
                    last_mouse_echo: frame.s.last_mouse_echo,
                    ..before.clone()
                };
                if !can_undo || seen != *frame.s {
                    bar.before_reset = Some(before);
                }
                bar.just_reset = true;
                ui.ctx().request_repaint();
            }
            if !can_undo {
                return;
            }
            let undo = button(ui, UNDO, "The settings were reset");
            if std::mem::take(&mut bar.just_reset) {
                ui.memory_mut(|m| m.request_focus(widgets::id(UNDO)));
            }
            if undo && let Some(before) = bar.before_reset.take() {
                frame.s.take_settings_of(before);
                ui.memory_mut(|m| m.request_focus(widgets::id(RESET)));
                ui.ctx().request_repaint();
            }
        });
        // Below them, so that they stay where they were.
        if bar.before_reset.is_some() {
            ui.label("The settings were reset. Undo reset brings back those from before, until you exit Clearview.");
        }
    });
}
