//! Menu > Starting: with Windows, and magnified (ADR 0082).

use egui::Ui;

use crate::toolbar::{Frame, Request, look, widgets};

pub const TITLE: &str = "Starting";

pub fn show(ui: &mut Ui, frame: &mut Frame) {
    widgets::area(ui, TITLE, |ui| {
        ui.label("Start with Windows: Clearview starts some seconds after you sign in.");
        // Not one of our settings: what Windows says, read when this page opens.
        let now = frame.around.autostart;
        let mut on = now.is_on();
        let switch = widgets::check(ui, "Start with Windows", &mut on);
        if let Some(problem) = now.problem() {
            // Speech says it with the switch.
            ui.ctx().accesskit_node_builder(switch.id, |n| n.set_description(problem));
            ui.colored_label(look::palette(ui.ctx()).error, problem);
        }
        if switch.changed() {
            frame.asked.push(Request::StartWithWindows(on));
        }
        ui.label("Start magnified: the magnifier is on as soon as Clearview starts, at the zoom you used last.");
        widgets::check(ui, "Start magnified", &mut frame.s.start_magnified);
    });
}
