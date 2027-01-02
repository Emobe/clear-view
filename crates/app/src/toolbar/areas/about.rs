//! Menu > About: which Clearview this is, for a tester to pass on (ADR 0079).

use egui::Ui;

use crate::toolbar::TITLE;
use crate::toolbar::widgets::{self, Line};

/// The day and the id of the commit it was built from. Empty when git was not there (build.rs).
const BUILD: &str = env!("CV_BUILD");

/// A list, so that the keyboard can come to it, and the magnified view with it.
pub fn show(ui: &mut Ui) {
    let version = format!("{TITLE} {}", env!("CARGO_PKG_VERSION"));
    let mut lines = vec![Line { text: &version, keys: "Version", problem: None }];
    if !BUILD.is_empty() {
        lines.push(Line { text: BUILD, keys: "Build", problem: None });
    }
    // As the address bar of a folder window takes it.
    lines.push(Line { text: r"%LOCALAPPDATA%\clear-view", keys: "Log files, in this folder", problem: None });
    widgets::area(ui, "About", |ui| widgets::lines(ui, "About", &lines));
}
