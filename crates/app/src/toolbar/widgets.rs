//! The toolbar's controls (ADR 0074, 0075): big buttons with an icon, a label and a line that says the
//! state, split buttons, tabs, settings areas and what goes in them. Each has a name, a role and a
//! state for screen readers. The buttons change nothing themselves: the caller acts on the `Response`.

mod colour;

use std::ops::RangeInclusive;

use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Key, Modifiers, PointerButton, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, WidgetType, accesskit, emath, pos2, vec2,
};

use super::icons::{Colours, Icon};
use super::look::{self, ARROW_WIDTH, BUTTON, GAP, ICON, LABEL, ROUND, SPLIT_GAP, STATE, TAB};
pub use colour::{colour, forget_custom};

/// What a big button shows and tells a screen reader.
#[derive(Debug, Clone, PartialEq)]
pub struct Face<'a> {
    pub icon: Icon,
    /// The text on the button.
    pub label: &'a str,
    /// The line under it: "On", "Inverted", "Docked top". Short enough for the button.
    pub shown: &'a str,
    /// The same in full, which is the button's description.
    pub state: &'a str,
    /// Its name for a screen reader. It holds the label.
    pub name: &'a str,
    /// `Some` for a button that is on or off, `None` for one that switches between two things and
    /// says which in its name.
    pub on: Option<bool>,
    /// It is drawn as on because what it opens is showing, which its name says.
    pub open: bool,
}

/// The id of a toolbar control. Not egui's own numbering, which shifts when a button is added: the
/// keyboard focus is kept by id.
pub fn id(key: &str) -> Id {
    Id::new(("toolbar", key))
}

/// Says which part of a control has to be seen when the keyboard comes to it: what it is called and how
/// it is set. The magnified view goes there (ADR 0078). Without it the whole control is shown.
pub fn words(r: &Response, part: Rect) {
    r.ctx.data_mut(|d| d.insert_temp(r.id.with("words"), part));
}

/// The part of the control that has to be seen, where it was drawn last.
pub fn part_to_see(r: &Response) -> Rect {
    r.ctx.data(|d| d.get_temp(r.id.with("words"))).unwrap_or(r.rect)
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

/// Goes to the next line of a wrapping row when `width` does not fit on this one. egui wraps single
/// controls itself, but not a block of them.
pub fn wrap_block(ui: &mut Ui, width: f32) {
    let begun = ui.cursor().left() > ui.max_rect().left();
    if begun && width > ui.available_size_before_wrap().x {
        ui.end_row();
    }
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

/// Draws `text` around `at`. Returns where it is.
fn text(ui: &Ui, at: egui::Pos2, text: &str, size: f32, ink: Color32) -> Rect {
    ui.painter().text(at, Align2::CENTER_CENTER, text, FontId::proportional(size), ink)
}

/// A big button without settings. `key` names it for the focus.
pub fn button(ui: &mut Ui, key: &str, face: &Face) -> Response {
    button_and_name(ui, key, face).0
}

/// The button, and where its name is.
fn button_and_name(ui: &mut Ui, key: &str, face: &Face) -> (Response, Rect) {
    let (rect, r) = press(ui, id(key), BUTTON);
    let enabled = ui.is_enabled();
    r.widget_info(|| match face.on {
        Some(on) => WidgetInfo::selected(WidgetType::Button, enabled, on, face.name),
        None => WidgetInfo::labeled(WidgetType::Button, enabled, face.name),
    });
    // Only when it says more than the pressed state or the name.
    if !matches!(face.state, "" | "On" | "Off") && !face.name.to_lowercase().ends_with(&face.state.to_lowercase()) {
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_description(face.state));
    }
    let c = colours(ui, &r, face.open || face.on == Some(true));
    frame(ui, rect, ROUND, c.ground);
    let x = rect.center().x;
    let icon = Rect::from_center_size(pos2(x, rect.top() + 9.0 + ICON / 2.0), Vec2::splat(ICON));
    face.icon.paint(ui.painter(), icon, c);
    let name = text(ui, pos2(x, rect.top() + 62.0), face.label, LABEL, c.ink);
    let state = text(ui, pos2(x, rect.top() + 83.0), face.shown, STATE, c.ink);
    words(&r, name.union(state));
    (r, name)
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

/// Both halves of a split button.
pub const SPLIT_WIDTH: f32 = BUTTON.x + SPLIT_GAP + ARROW_WIDTH;

/// A big button with an arrow beside it. `open`: its settings are showing, which `arrow_name` says
/// too, because our AccessKit reports no expanded state (ADR 0073).
pub fn split_button(ui: &mut Ui, key: &str, face: &Face, arrow_name: &str, open: bool) -> Split {
    // One block, so the halves stay together.
    let size = vec2(SPLIT_WIDTH, BUTTON.y);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Min), |ui| {
        ui.spacing_mut().item_spacing.x = SPLIT_GAP;
        let (main, name) = button_and_name(ui, key, face);
        let (rect, arrow) = press(ui, id(&arrow_key(key)), vec2(ARROW_WIDTH, BUTTON.y));
        let enabled = ui.is_enabled();
        arrow.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, arrow_name));
        let c = colours(ui, &arrow, open);
        frame(ui, rect, ROUND, c.ground);
        let icon = Rect::from_center_size(rect.center(), Vec2::splat(ARROW_WIDTH - 12.0));
        Icon::Arrow { open }.paint(ui.painter(), icon, c);
        // With the button's name, else it can't be told whose arrow it is. Only the middle of the two, which
        // the view is centred on: put at its left, they would be cut off at the arrow at 14x, and the ring
        // around the arrow with it.
        words(&arrow, Rect::from_center_size(pos2(name.left().midpoint(rect.right()), name.center().y), Vec2::splat(2.0)));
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
    let text = match icon {
        None => text(ui, rect.center(), shown, LABEL, c.ink),
        Some(icon) => {
            let side = 24.0;
            let square = Rect::from_center_size(pos2(rect.left() + 12.0 + side / 2.0, rect.center().y), Vec2::splat(side));
            icon.paint(ui.painter(), square, c);
            let at = pos2(square.right() + 10.0, rect.center().y);
            ui.painter().text(at, Align2::LEFT_CENTER, shown, FontId::proportional(LABEL), c.ink)
        }
    };
    words(&r, text);
    r
}

pub fn tab_key(name: &str) -> String {
    format!("tab {name}")
}

/// The tab number `at` of the row. It is flat at the bottom, where the row's line is; the chosen one has a bar
/// there, so it is not told by colour alone.
pub fn tab(ui: &mut Ui, name: &str, at: usize, chosen: bool) -> Response {
    let (rect, r) = press(ui, id(&tab_key(name)), TAB);
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    ui.ctx().accesskit_node_builder(r.id, |n| {
        n.set_role(accesskit::Role::Tab);
        n.set_selected(chosen);
        n.set_position_in_set(at);
    });
    let c = colours(ui, &r, chosen);
    frame(ui, rect, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, c.ground);
    words(&r, text(ui, rect.center(), name, LABEL, c.ink));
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

/// Says how many choices, tabs or lines there are in this `Ui`, for "2 of 3".
pub fn set_of(ui: &Ui, count: usize) {
    ui.ctx().accesskit_node_builder(ui.unique_id(), |n| n.set_size_of_set(count));
}

/// The name of a control or group beside it. A screen reader has it from the control already.
pub fn beside(ui: &mut Ui, name: &str) {
    let r = ui.label(name);
    ui.ctx().accesskit_node_builder(r.id, |n| n.set_hidden());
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

/// Every control of a settings area passes through here, so that the first usable one can take the focus. One
/// that is clicked takes it too, as the big buttons do.
pub fn first(r: Response) -> Response {
    // A greyed one can't have it.
    let entered = r.enabled() && r.ctx.data_mut(|d| d.remove_temp::<bool>(first_id())).is_some();
    if entered || r.clicked() {
        r.request_focus();
    }
    r
}

/// Nobody took the focus [`focus_the_first`] gave away.
pub fn forget_first(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_temp::<bool>(first_id()));
}

/// Between two choices: more than between a circle and its text, so it shows which belong together.
const CHOICE_GAP: f32 = 22.0;

/// One choice out of a few, side by side: `name` in front, then a round button for each. Returns
/// whether the user chose, also when it was the same one again.
pub fn choices<T: PartialEq + Copy>(ui: &mut Ui, name: &str, value: &mut T, all: &[(T, &str)]) -> bool {
    choices_with(ui, name, value, all, Arrows::Choose)
}

/// The same for a setting that changes the whole screen: the arrow keys only move, and Space, Enter
/// or a click chooses, which a line above says (ADR 0078).
pub fn choices_by_space<T: PartialEq + Copy>(ui: &mut Ui, name: &str, value: &mut T, all: &[(T, &str)]) -> bool {
    ui.label("Arrow keys move, Space chooses.");
    choices_with(ui, name, value, all, Arrows::Move)
}

fn choices_with<T: PartialEq + Copy>(ui: &mut Ui, name: &str, value: &mut T, all: &[(T, &str)], arrows: Arrows) -> bool {
    ui.horizontal_wrapped(|ui| {
        named(ui, accesskit::Role::RadioGroup, name);
        beside(ui, name);
        let all: Vec<_> = all.iter().map(|(choice, label)| (*choice, *label, None)).collect();
        pick_with(ui, value, &all, arrows)
    })
    .inner
}

/// For a control with the focus that takes the arrow keys itself: egui does not move the focus with them in
/// this frame. Its own filter for that works only from the second frame with the focus on, which is too
/// late when a key is held down.
pub fn keep_arrows(ctx: &egui::Context) {
    let arrows = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight];
    if ctx.input(|i| arrows.iter().any(|key| i.key_pressed(*key))) {
        ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    }
}

/// What the arrow keys do in a group of choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arrows {
    /// Go to the next one and choose it, as in Windows.
    Choose,
    /// Only go there.
    Move,
}

/// The round buttons of a group, each with its text and, for a colour, a swatch. As in Windows the
/// group is one stop for Tab, at the chosen one or, when there is none, the first; and the arrow
/// keys choose the one before or after it (ADR 0074).
fn pick<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, all: &[(T, &str, Option<[u8; 3]>)]) -> bool {
    pick_with(ui, value, all, Arrows::Choose)
}

/// [`pick`], with a say in what the arrow keys do. Where they only move, the stop is the one they came
/// to, until the focus leaves the group.
fn pick_with<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, all: &[(T, &str, Option<[u8; 3]>)], arrows: Arrows) -> bool {
    ui.spacing_mut().item_spacing.x = CHOICE_GAP;
    set_of(ui, all.len());
    let group = ui.unique_id();
    let id = |at: usize| group.with(at);
    let mut picked = false;
    let chosen = |value: &T| all.iter().position(|c| c.0 == *value);
    let mut stop = chosen(value).unwrap_or(0);
    if let Some(at) = (0..all.len()).find(|at| *at != stop && ui.memory(|m| m.has_focus(id(*at)))) {
        match arrows {
            // A hotkey chose another one while this group had the focus.
            Arrows::Choose => ui.memory_mut(|m| m.request_focus(id(stop))),
            Arrows::Move => stop = at,
        }
    }
    if ui.memory(|m| m.has_focus(id(stop))) {
        keep_arrows(ui.ctx());
        let steps = ui.input_mut(|i| {
            let mut count = |key| i.count_and_consume_key(Modifiers::NONE, key) as isize;
            count(Key::ArrowRight) + count(Key::ArrowDown) - count(Key::ArrowLeft) - count(Key::ArrowUp)
        });
        if steps != 0 {
            stop = (stop as isize + steps).rem_euclid(all.len() as isize) as usize;
            if arrows == Arrows::Choose {
                *value = all[stop].0;
                picked = true;
            }
            ui.memory_mut(|m| m.request_focus(id(stop)));
        }
        // Else egui moves the focus with the arrows too.
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(id(stop), filter));
    }
    let drawn = chosen(value);
    for (at, (choice, label, swatch)) in all.iter().enumerate() {
        let r = round(ui, id(at), at == stop, drawn == Some(at), label, *swatch);
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_position_in_set(at));
        if r.clicked() {
            *value = *choice;
            picked = true;
            // It is a stop for Tab from the next frame on, and may have the focus now.
            ui.memory_mut(|m| m.interested_in_focus(r.id, r.layer_id));
        }
        if at == stop || r.clicked() {
            first(r);
        }
    }
    picked
}

/// One round button, with a little room after its text for the focus ring. Only the `stop` of its group can have the keyboard focus.
fn round(ui: &mut Ui, id: Id, stop: bool, chosen: bool, label: &str, swatch: Option<[u8; 3]>) -> Response {
    let (circle, gap) = (ui.spacing().icon_width, ui.spacing().icon_spacing);
    let before = circle + gap + swatch.map_or(0.0, |_| SWATCH + gap);
    // The name of a voice can be longer than a narrow window is wide.
    let room = ui.max_rect().width() - before - 5.0;
    let text = ui.painter().layout(label.to_owned(), FontId::proportional(LABEL), Color32::PLACEHOLDER, room);
    let height = ui.spacing().interact_size.y.max(text.size().y);
    let (_, rect) = ui.allocate_space(vec2(before + text.size().x + 5.0, height));
    let r = ui.interact(rect, id, if stop { Sense::click() } else { Sense::CLICK });
    let enabled = ui.is_enabled();
    r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, enabled, chosen, label));
    let c = colours(ui, &r, false);
    let centre = pos2(rect.left() + circle / 2.0, rect.center().y);
    let line = Stroke::new(1.5, look::palette(ui.ctx()).line);
    ui.painter().circle(centre, circle / 2.0, c.ground, line);
    if chosen {
        ui.painter().circle_filled(centre, circle / 4.0, c.ink);
    }
    if let Some([red, green, blue]) = swatch {
        let at = Rect::from_center_size(pos2(rect.left() + circle + gap + SWATCH / 2.0, centre.y), Vec2::splat(SWATCH));
        ui.painter().rect(at, 3, Color32::from_rgb(red, green, blue), line, StrokeKind::Outside);
    }
    ui.painter().galley(pos2(rect.left() + before, centre.y - text.size().y / 2.0), text, c.ink);
    words(&r, without_mark(ui, rect));
    r
}

/// One line of a list that is only read.
pub struct Line<'a> {
    pub text: &'a str,
    /// Shown below the text, and said before it.
    pub keys: &'a str,
    /// What is wrong with it, shown below the keys.
    pub problem: Option<String>,
}

/// A list to read, which a keyboard user can go through too: else nothing in a long one could be
/// scrolled to, and the magnified view would not follow. Like a group of choices it is one stop for
/// Tab; the arrow keys, Home and End go through its lines.
pub fn lines(ui: &mut Ui, name: &str, all: &[Line]) {
    ui.vertical(|ui| {
        // Not `List`: AccessKit gives Windows the size of the set only for this one.
        named(ui, accesskit::Role::ListBox, name);
        set_of(ui, all.len());
        ui.spacing_mut().item_spacing.y = 6.0;
        let group = ui.unique_id();
        let id = |at: usize| group.with(all[at].keys);
        let mut stop = 0;
        if let Some(at) = (0..all.len()).find(|at| ui.memory(|m| m.has_focus(id(*at)))) {
            keep_arrows(ui.ctx());
            let last = all.len() - 1;
            stop = ui.input_mut(|i| {
                let mut count = |key| i.count_and_consume_key(Modifiers::NONE, key);
                let to = (at + count(Key::ArrowDown)).saturating_sub(count(Key::ArrowUp)).min(last);
                let to = if count(Key::Home) > 0 { 0 } else { to };
                if count(Key::End) > 0 { last } else { to }
            });
            let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
            ui.memory_mut(|m| {
                m.request_focus(id(stop));
                m.set_focus_lock_filter(id(stop), filter);
            });
        }
        let p = look::palette(ui.ctx());
        let room = (ui.available_width() - 8.0).max(80.0);
        for (at, line) in all.iter().enumerate() {
            let lay = |text: &str, size, ink| ui.painter().layout(text.to_owned(), FontId::proportional(size), ink, room);
            let text = lay(line.text, LABEL, p.text);
            let keys = lay(line.keys, STATE, p.text);
            let problem = line.problem.as_ref().map(|t| lay(t, LABEL, p.error));
            let below = problem.as_ref().map_or(0.0, |t| t.size().y);
            let (_, rect) = ui.allocate_space(vec2(ui.available_width(), text.size().y + keys.size().y + below + 6.0));
            let sense = if at == stop { Sense::focusable_noninteractive() } else { Sense::hover() };
            let r = ui.interact(rect, id(at), sense);
            r.widget_info(|| WidgetInfo::new(WidgetType::Other));
            ui.ctx().accesskit_node_builder(r.id, |n| {
                n.set_role(accesskit::Role::ListItem);
                let problem = line.problem.as_ref().map(|t| format!(". {t}")).unwrap_or_default();
                n.set_label(format!("{}: {}{problem}", line.keys, line.text));
                n.set_position_in_set(at);
            });
            let first_line = Rect::from_min_size(rect.min + vec2(4.0, 3.0), text.size());
            let second_line = Rect::from_min_size(first_line.left_bottom(), keys.size());
            ui.painter().galley(first_line.min, text, p.text);
            ui.painter().galley(second_line.min, keys, p.text);
            if let Some(problem) = problem {
                ui.painter().galley(second_line.left_bottom(), problem, p.error);
            }
            words(&r, first_line.union(second_line));
            if at == stop {
                first(r);
            }
        }
    });
}

/// The side of a colour's square.
const SWATCH: f32 = 24.0;

/// How a number is set by [`slider`].
pub struct Number<'a> {
    /// Its name for a screen reader.
    pub name: &'a str,
    /// What stands over the number: the name, or a part of it.
    pub shown: &'a str,
    /// What Up and Down, and a screen reader's own "increase" and "decrease", add or take.
    pub step: f64,
    /// The same for Page Up and Page Down.
    pub large: f64,
    /// Stands after the number, with its space: " ms".
    pub unit: &'a str,
}

impl<'a> Number<'a> {
    pub fn new(name: &'a str, step: f64, large: f64, unit: &'a str) -> Self {
        Self { name, shown: name, step, large, unit }
    }
}

/// From a slider's name to its number. The focus ring around the number fits between them.
const NAME_GAP: f32 = 5.0;
/// Lower than other controls: the name and the number fit in the part of the view that shows them, at
/// 14x in a docked view (ADR 0078).
const NUMBER_HEIGHT: f32 = 32.0;

/// A number to set (ADR 0078): its name, under it the box with the number, and beside that a bar for the
/// mouse. The box is the one stop for Tab: type a number, which counts on Enter or when the focus
/// leaves, or press Up, Down, Page Up and Page Down.
pub fn slider<N: emath::Numeric>(ui: &mut Ui, value: &mut N, range: RangeInclusive<N>, number: &Number) {
    let room = ui.available_width() - number_width(ui, &range, number) - ui.spacing().item_spacing.x;
    let bar = room.clamp(100.0, ui.spacing().slider_width);
    slider_with_bar(ui, value, range, number, bar);
}

/// As many as the step has: 0.5 gives one.
fn decimals(number: &Number) -> usize {
    (-number.step.log10()).ceil().max(0.0) as usize
}

/// The box is as wide as the longest number in it, so that the bar beside it stays where it is.
fn number_width<N: emath::Numeric>(ui: &Ui, range: &RangeInclusive<N>, number: &Number) -> f32 {
    let longest = format!("{:.*}{}", decimals(number), range.end().to_f64(), number.unit);
    let text = ui.painter().layout_no_wrap(longest, FontId::proportional(LABEL), Color32::PLACEHOLDER);
    (text.size().x + 2.0 * ui.spacing().button_padding.x + 4.0).ceil().max(ui.spacing().interact_size.x)
}

/// A slider with a bar that is `bar` points long.
fn slider_with_bar<N: emath::Numeric>(ui: &mut Ui, value: &mut N, range: RangeInclusive<N>, number: &Number, bar: f32) {
    let (from, to) = (range.start().to_f64(), range.end().to_f64());
    let width = number_width(ui, &range, number);
    // A saved 0.1 is 0.10000000149 in an f64. This takes that away, and nothing that was saved.
    let tidy = |v: f64| (v * 1e6).round() / 1e6;
    let held = |v: f64| N::from_f64(tidy(v.clamp(from, to)));
    ui.vertical(|ui| {
        let gap = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.y = NAME_GAP;
        beside(ui, number.shown);
        let over = ui.min_rect();
        let (_, row) = ui.allocate_space(vec2(width + gap + bar, NUMBER_HEIGHT));
        let place = Rect::from_min_size(row.min, vec2(width, NUMBER_HEIGHT));
        let centred = egui::Layout::left_to_right(egui::Align::Center);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(centred));
        let ui = &mut ui;
        let id = ui.next_auto_id();

        // The bar comes first, so that the box shows at once what it sets.
        let rail = Rect::from_min_max(pos2(place.right() + gap, row.top()), row.max);
        let handle = NUMBER_HEIGHT / 2.5;
        let track = rail.x_range().shrink(handle);
        // No stop for Tab, and nothing for a screen reader: the box is both.
        let r = ui.interact(rail, id.with("bar"), Sense::DRAG);
        if r.drag_started() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if let Some(at) = r.interact_pointer_pos() {
            // The roundest number that is under the pointer.
            let half = (to - from) / f64::from(track.span()) / 2.0;
            let exact = emath::remap_clamp(f64::from(at.x), f64::from(track.min)..=f64::from(track.max), from..=to);
            let round = emath::smart_aim::best_in_range_f64(exact - half, exact + half);
            *value = held(emath::round_to_decimals(round, decimals(number)));
        }
        let steps = steps(ui, id, number);
        let mut asked = value.to_f64() + steps;
        if steps != 0.0 {
            *value = held(asked);
            if (from..=to).contains(&asked) {
                asked = value.to_f64();
            }
        }
        paint_bar(ui, rail, &r, emath::lerp(track, emath::remap_clamp(value.to_f64(), from..=to, 0.0..=1.0) as f32));

        ui.spacing_mut().interact_size = place.size();
        ui.spacing_mut().button_padding.y = 0.0;
        let as_text = |v: f64| format!("{}{}", emath::round_to_decimals(v, decimals(number)), number.unit);
        if steps != 0.0 {
            // What is typed next takes the place of this number, which may be longer than the last one.
            let mut edit = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            let end = as_text(value.to_f64()).chars().count();
            let all = egui::text::CCursorRange::two(egui::text::CCursor::default(), egui::text::CCursor::new(end));
            edit.cursor.set_char_range(Some(all));
            edit.store(ui.ctx(), id);
        }
        let before = *value;
        let r = ui.add(
            // At the end of the range it is given more than that, and holds it there. A number that stays the
            // same would leave what was typed before the step in the box, to count later.
            egui::DragValue::new(&mut asked)
                .range(from..=to)
                // For a drag with the mouse only.
                .speed(0.1_f64.powi(decimals(number) as i32))
                .max_decimals(decimals(number))
                .custom_formatter(|v, _| as_text(v))
                .custom_parser(parse)
                .update_while_editing(false),
        );
        // The box takes its own text when the focus leaves, which may show less than what is saved.
        *value = if as_text(before.to_f64()) == as_text(asked) { before } else { held(asked) };
        ui.ctx().accesskit_node_builder(r.id, |n| {
            n.set_label(number.name);
            n.set_numeric_value(tidy(value.to_f64()));
            n.set_min_numeric_value(tidy(from));
            n.set_max_numeric_value(tidy(to));
            n.set_numeric_value_step(number.step);
        });
        words(&r, over.union(r.rect));
        first(r);
    });
}

/// Whether `id` is a number box in which Page Up and Page Down take a step.
pub fn takes_pages(ctx: &egui::Context, id: Id) -> bool {
    ctx.data(|d| d.get_temp(id.with("pages"))).unwrap_or(false)
}

/// What the keys and a screen reader add to the number in the box `id`. egui's box would round it, so
/// they are taken before it sees them.
fn steps(ui: &Ui, id: Id, number: &Number) -> f64 {
    ui.data_mut(|d| d.insert_temp(id.with("pages"), true));
    let focused = ui.memory(|m| m.has_focus(id));
    if focused {
        keep_arrows(ui.ctx());
    }
    let (small, large) = ui.input_mut(|i| {
        use accesskit::Action::{Decrement, Increment};
        let asked = |action| i.num_accesskit_action_requests(id, action) as f64;
        let mut small = asked(Increment) - asked(Decrement);
        i.consume_accesskit_action_requests(id, |r| matches!(r.action, Increment | Decrement));
        if !focused {
            return (small, 0.0);
        }
        let mut count = |key| i.count_and_consume_key(Modifiers::NONE, key) as f64;
        small += count(Key::ArrowUp) - count(Key::ArrowDown);
        (small, count(Key::PageUp) - count(Key::PageDown))
    });
    if ui.is_enabled() { small * number.step + large * number.large } else { 0.0 }
}

/// A slider's bar, filled up to `x`, where its handle is. The empty part is hardly there on the window's
/// colour, so it has an edge.
fn paint_bar(ui: &Ui, rect: Rect, r: &Response, x: f32) {
    let p = look::palette(ui.ctx());
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width(), ui.spacing().slider_rail_height));
    ui.painter().rect_filled(rail, ROUND, p.button);
    ui.painter().rect_filled(rail.with_max_x(x), ROUND, p.on);
    ui.painter().rect_stroke(rail, ROUND, Stroke::new(1.5, p.line), StrokeKind::Outside);
    let fill = if r.hovered() || r.dragged() { p.hover } else { p.button };
    ui.painter().circle(pos2(x, rail.center().y), rect.height() / 2.5, fill, Stroke::new(2.0, p.text));
}

/// A number as it is shown, with or without its unit, or with a comma.
fn parse(text: &str) -> Option<f64> {
    let number = text.trim().trim_end_matches(|c: char| c.is_alphabetic() || c == '%' || c.is_whitespace());
    number.replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

/// A box to tick.
pub fn check(ui: &mut Ui, name: &str, value: &mut bool) -> Response {
    let r = ui.checkbox(value, name);
    words(&r, without_mark(ui, r.rect));
    first(r)
}

/// `rect` without the round button or the box at its left. The view leaves room before what it goes to,
/// where that shows too, so more of a long name is in view.
fn without_mark(ui: &Ui, mut rect: Rect) -> Rect {
    rect.min.x += ui.spacing().icon_width + ui.spacing().icon_spacing;
    rect
}
