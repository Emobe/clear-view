//! The toolbar's controls (ADR 0074, 0075): big buttons with an icon, a label and a line that says the
//! state, split buttons, tabs, settings areas and what goes in them. Each has a name, a role and a
//! state for screen readers. The buttons change nothing themselves: the caller acts on the `Response`.

use std::ops::RangeInclusive;

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Key, PointerButton, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, WidgetType, accesskit, emath, pos2, vec2,
};

use super::icons::{Colours, Icon};
use super::look::{self, ARROW_WIDTH, BUTTON, GAP, ICON, LABEL, ROUND, SPLIT_GAP, STATE, TAB};

/// What a big button shows and tells a screen reader.
#[derive(Debug, Clone, PartialEq)]
pub struct Face<'a> {
    pub icon: Icon,
    /// The text on the button.
    pub label: &'a str,
    /// The line under it: "On", "Inverted", "Docked top". Also the button's description.
    pub state: &'a str,
    /// The longest `state` there is. The button is wide enough for it, so its width never changes.
    pub longest: &'a str,
    /// Its name for a screen reader. It holds the label.
    pub name: &'a str,
    /// `Some` for a button that is on or off, `None` for one that switches between two things and
    /// says which in its name.
    pub on: Option<bool>,
}

/// The id of a toolbar control. Not egui's own numbering, which shifts when a button is added: the
/// keyboard focus is kept by id.
pub fn id(key: &str) -> Id {
    Id::new(("toolbar", key))
}

/// Whether `r` was pressed with the keyboard or by a screen reader, and not with the mouse.
pub fn by_keyboard(r: &Response) -> bool {
    r.clicked() && !r.clicked_by(PointerButton::Primary)
}

/// Room for one button. A click with the mouse gives it the focus, as in Windows (ADR 0074).
fn press(ui: &mut Ui, id: Id, size: Vec2) -> (Rect, Response) {
    let (_, rect) = ui.allocate_space(size);
    let r = ui.interact(rect, id, Sense::click());
    if r.clicked() {
        r.request_focus();
    }
    (rect, r)
}

/// The colours of a button and of what is drawn on it.
fn colours(ui: &Ui, r: &Response, on: bool) -> Colours {
    let p = look::palette(ui.ctx());
    let (ground, ink) = match (on, r.hovered()) {
        (true, _) => (p.on, p.on_text),
        (false, true) => (p.hover, p.text),
        (false, false) => (p.button, p.text),
    };
    Colours { ink, ground }
}

fn frame(ui: &Ui, rect: Rect, round: CornerRadius, fill: Color32) {
    let line = Stroke::new(1.5, look::palette(ui.ctx()).line);
    ui.painter().rect(rect, round, fill, line, StrokeKind::Inside);
}

fn text(ui: &Ui, at: egui::Pos2, text: &str, size: f32, ink: Color32) {
    ui.painter().text(at, Align2::CENTER_CENTER, text, FontId::proportional(size), ink);
}

/// The room a big button takes, with its arrow if it has one. Wider than [`BUTTON`] only when the
/// longest state asks for it: that text is never made smaller (ADR 0075).
pub fn size(ui: &Ui, face: &Face, arrow: bool) -> Vec2 {
    let longest = ui.painter().layout_no_wrap(face.longest.to_owned(), FontId::proportional(STATE), Color32::WHITE);
    let width = BUTTON.x.max((longest.size().x + 12.0).ceil());
    vec2(if arrow { width + SPLIT_GAP + ARROW_WIDTH } else { width }, BUTTON.y)
}

/// A big button without settings. `key` names it for the focus.
pub fn button(ui: &mut Ui, key: &str, face: &Face) -> Response {
    let (rect, r) = press(ui, id(key), size(ui, face, false));
    let enabled = ui.is_enabled();
    r.widget_info(|| match face.on {
        Some(on) => WidgetInfo::selected(WidgetType::Button, enabled, on, face.name),
        None => WidgetInfo::labeled(WidgetType::Button, enabled, face.name),
    });
    ui.ctx().accesskit_node_builder(r.id, |n| n.set_description(face.state));
    let c = colours(ui, &r, face.on == Some(true));
    frame(ui, rect, ROUND, c.ground);
    let x = rect.center().x;
    let icon = Rect::from_center_size(pos2(x, rect.top() + 9.0 + ICON / 2.0), Vec2::splat(ICON));
    face.icon.paint(ui.painter(), icon, c);
    text(ui, pos2(x, rect.top() + 62.0), face.label, LABEL, c.ink);
    text(ui, pos2(x, rect.top() + 83.0), face.state, STATE, c.ink);
    r
}

/// The arrow half's key.
pub fn arrow_key(key: &str) -> String {
    format!("{key} settings")
}

/// The two halves of a split button.
pub struct Split {
    /// The big half, which switches.
    pub main: Response,
    /// The arrow, which opens and closes the settings.
    pub arrow: Response,
}

/// A big button with an arrow beside it. `open`: its settings are showing, which `arrow_name` says
/// too, because our AccessKit reports no expanded state (ADR 0073).
pub fn split_button(ui: &mut Ui, key: &str, face: &Face, arrow_name: &str, open: bool) -> Split {
    // One block, so the halves wrap to the next line together.
    ui.allocate_ui_with_layout(size(ui, face, true), egui::Layout::left_to_right(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing.x = SPLIT_GAP;
        let main = button(ui, key, face);
        let (rect, arrow) = press(ui, id(&arrow_key(key)), vec2(ARROW_WIDTH, BUTTON.y));
        let enabled = ui.is_enabled();
        arrow.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, arrow_name));
        let c = colours(ui, &arrow, open);
        frame(ui, rect, ROUND, c.ground);
        let icon = Rect::from_center_size(rect.center(), Vec2::splat(ARROW_WIDTH - 12.0));
        Icon::Arrow { open }.paint(ui.painter(), icon, c);
        Split { main, arrow }
    })
    .inner
}

/// Minus or plus, as big as the number between them.
pub fn step_button(ui: &mut Ui, sign: &str, name: &str) -> Response {
    let (rect, r) = press(ui, id(name), look::STEP);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    let c = colours(ui, &r, false);
    frame(ui, rect, ROUND, c.ground);
    text(ui, rect.center(), sign, look::NUMBER, c.ink);
    r
}

/// A flat button with text only.
pub fn text_button(ui: &mut Ui, key: &str, size: Vec2, shown: &str, name: &str, on: bool) -> Response {
    icon_button(ui, key, size, None, shown, name, on)
}

/// A flat button with text and, on its left, an icon: Menu and its entries.
pub fn icon_button(ui: &mut Ui, key: &str, size: Vec2, icon: Option<Icon>, shown: &str, name: &str, on: bool) -> Response {
    let (rect, r) = press(ui, id(key), size);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    let c = colours(ui, &r, on);
    frame(ui, rect, ROUND, c.ground);
    match icon {
        None => text(ui, rect.center(), shown, LABEL, c.ink),
        Some(icon) => {
            let side = 24.0;
            let square = Rect::from_center_size(pos2(rect.left() + 12.0 + side / 2.0, rect.center().y), Vec2::splat(side));
            icon.paint(ui.painter(), square, c);
            let at = pos2(square.right() + 10.0, rect.center().y);
            ui.painter().text(at, Align2::LEFT_CENTER, shown, FontId::proportional(LABEL), c.ink);
        }
    }
    r
}

pub fn tab_key(name: &str) -> String {
    format!("tab {name}")
}

/// One tab of the row. It is flat at the bottom, where the row's line is; the chosen one has a bar
/// there, so it is not told by colour alone.
pub fn tab(ui: &mut Ui, name: &str, chosen: bool) -> Response {
    let (rect, r) = press(ui, id(&tab_key(name)), TAB);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    ui.ctx().accesskit_node_builder(r.id, |n| {
        n.set_role(accesskit::Role::Tab);
        n.set_selected(chosen);
    });
    let c = colours(ui, &r, chosen);
    frame(ui, rect, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, c.ground);
    text(ui, rect.center(), name, LABEL, c.ink);
    if chosen {
        let bar = Rect::from_min_max(pos2(rect.left() + 12.0, rect.bottom() - 7.0), pos2(rect.right() - 12.0, rect.bottom() - 3.0));
        ui.painter().rect_filled(bar, 0, c.ink);
    }
    r
}

/// Gives this `Ui` a role and a name for screen readers. Call it before drawing in it: only what is
/// drawn afterwards becomes its child.
pub fn named(ui: &Ui, role: accesskit::Role, name: &str) {
    ui.ctx().accesskit_node_builder(ui.unique_id(), |n| {
        n.set_role(role);
        n.set_label(name);
    });
}

/// A settings area with its heading, inside the window.
pub fn area<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = look::palette(ui.ctx());
    egui::Frame::new()
        .fill(p.window)
        .stroke(Stroke::new(2.0, p.line))
        .corner_radius(ROUND)
        .inner_margin(GAP + 4.0)
        .show(ui, |ui| {
            named(ui, accesskit::Role::Group, title);
            ui.set_min_width(ui.available_width());
            ui.heading(title);
            add(ui)
        })
        .inner
}

fn first_id() -> Id {
    Id::new("toolbar-first-control")
}

/// The next control that calls [`first`] gets the keyboard focus: an area was opened by keyboard.
pub fn focus_the_first(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(first_id(), true));
}

/// Every control of a settings area passes through here, so that the first can take the focus.
pub fn first(r: Response) -> Response {
    if r.ctx.data_mut(|d| d.remove_temp::<bool>(first_id())).is_some() {
        r.request_focus();
    }
    r
}

/// Nobody took the focus [`focus_the_first`] gave away.
pub fn forget_first(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_temp::<bool>(first_id()));
}

/// One choice out of a few, side by side: `name` in front, then a round button for each.
pub fn choices<T: PartialEq + Copy>(ui: &mut Ui, name: &str, value: &mut T, all: &[(T, &str)]) {
    ui.horizontal_wrapped(|ui| {
        named(ui, accesskit::Role::RadioGroup, name);
        ui.label(name);
        for (choice, label) in all {
            first(ui.radio_value(value, *choice, *label));
        }
    });
}

/// A slider with its name and a box for typing the number, which counts on Enter or when the focus
/// leaves.
pub fn slider<N: emath::Numeric>(ui: &mut Ui, name: &str, value: &mut N, range: RangeInclusive<N>, step: f64, unit: &str) -> Response {
    // In a narrow window the rail gets shorter, else the name behind it would be cut off.
    let wide = |t: String| ui.painter().layout_no_wrap(t, FontId::proportional(LABEL), Color32::WHITE).size().x;
    let number = wide(format!("{}{unit}", range.end().to_f64())) + 2.0 * ui.spacing().button_padding.x;
    let rest = number.max(ui.spacing().interact_size.x) + wide(name.to_owned()) + 2.0 * ui.spacing().item_spacing.x;
    let rail = (ui.available_width() - rest).clamp(100.0, ui.spacing().slider_width);
    let slider = egui::Slider::new(value, range).step_by(step).suffix(unit).text(name).update_while_editing(false);
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = rail;
            ui.add(slider)
        })
        .inner;
    // After Enter in the box the focus stays there: egui marks the text only when the focus comes from
    // somewhere else, and the next number typed would go behind this one. `r` has the box's id then.
    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        let mut edit = TextEditState::load(ui.ctx(), r.id).unwrap_or_default();
        edit.cursor.set_char_range(Some(CCursorRange::two(CCursor::default(), CCursor::new(usize::MAX))));
        edit.store(ui.ctx(), r.id);
        r.request_focus();
    }
    first(r)
}

/// A box to tick.
pub fn check(ui: &mut Ui, name: &str, value: &mut bool) -> Response {
    first(ui.checkbox(value, name))
}
