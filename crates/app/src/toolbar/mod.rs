//! The toolbar (PRODUCT.md "Toolbar (M8 to M10)", ADR 0073 to 0076): Menu and the tabs, the tab's
//! buttons, and at most one settings area under them.
//!
//! This is only the picture and what a key or a click means. It changes the `AppState` copy it is
//! given and collects [`Request`]s; app.rs writes the changes back and does what is asked. It holds
//! no thread handles, so `egui_kittest` runs all of it in tests.

mod areas;
mod buttons;
pub mod follow;
pub mod icons;
pub mod look;
#[cfg(test)]
mod picture;
#[cfg(test)]
mod tests;
mod widgets;

use cv_core::toolbar::{Button, Tab};
use cv_core::{AppState, SpeechStatus};
use egui::{Id, Key, Modifiers, Ui, accesskit};

/// What the toolbar asks app for, besides changed settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    TestVoice,
    StopSpeech,
    /// The voice list was opened: read it again.
    RefreshVoices,
    Minimise,
    Exit,
}

/// What can be open under the buttons. At most one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Area {
    Menu,
    /// Menu > All settings: what the old panel had, until roadmap 17.4.
    AllSettings,
    /// Menu > Toolbar size and contrast.
    SizeContrast,
    Settings(Button),
}

impl Area {
    fn of_the_menu(self) -> bool {
        !matches!(self, Self::Settings(_))
    }

    /// The control that opens it, which gets the focus back.
    fn opener(self) -> Id {
        match self {
            Self::Settings(button) => widgets::id(&widgets::arrow_key(&buttons::key(button))),
            Self::Menu | Self::AllSettings | Self::SizeContrast => widgets::id(MENU),
        }
    }
}

const MENU: &str = "menu";

/// What the toolbar shows besides the settings.
pub struct Around<'a> {
    /// One line per hotkey that could not be registered.
    pub failures: &'a [String],
    pub speech: &'a SpeechStatus,
}

/// What one frame works on.
struct Frame<'a> {
    s: &'a mut AppState,
    #[cfg_attr(not(feature = "tts"), allow(dead_code))]
    around: &'a Around<'a>,
    asked: Vec<Request>,
}

/// What stays between two frames.
#[derive(Debug)]
pub struct Toolbar {
    tab: Tab,
    open: Option<Area>,
    /// The area was opened by keyboard, so its first control gets the focus when it is drawn.
    enter: bool,
    /// The control that had the keyboard focus last. egui drops the focus on Esc.
    focus: Id,
    /// The room in the window, in points. It changes with the toolbar's size too.
    room: egui::Vec2,
    height: f32,
    /// The voice dropdown was open last frame, so opening it reads the voice list again.
    #[cfg_attr(not(feature = "tts"), allow(dead_code))]
    voice_list_open: bool,
}

impl Default for Toolbar {
    fn default() -> Self {
        let focus = widgets::id(&buttons::key(buttons::FIRST));
        Self { tab: Tab::Magnifier, open: None, enter: false, focus, room: egui::Vec2::ZERO, height: 0.0, voice_list_open: false }
    }
}

impl Toolbar {
    /// Draws the toolbar and does what was clicked and pressed. Returns what app has to do.
    pub fn show(&mut self, ui: &mut Ui, s: &mut AppState, around: &Around) -> Vec<Request> {
        let ctx = ui.ctx().clone();
        // Before anything is drawn: a list that is open closes itself on Esc.
        let list_open = egui::Popup::is_any_open(&ctx);
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        self.tab_keys(&ctx);

        let mut frame = Frame { s, around, asked: Vec::new() };
        self.top_row(ui);
        let above = ui.cursor().top() - ui.max_rect().top();
        // When the window can't be tall enough the rest scrolls, and Menu and the tabs stay.
        let rest = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            self.button_row(ui, &mut frame);
            for line in around.failures {
                ui.colored_label(look::palette(&ctx).error, format!("Hotkey {line}"));
            }
            self.area(ui, &mut frame);
            if esc {
                self.escape(&mut frame, list_open);
            }
            self.keep_focus(ui);
            self.keep_focus_in_view(ui);
        });
        self.height = above + rest.content_size.y;
        let clip = if self.in_top_row() { ui.clip_rect() } else { rest.inner_rect };
        look::focus_ring(ui, clip);
        frame.asked
    }

    /// How tall everything is, also what is scrolled out of view.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// The focus is on Menu or a tab, which don't scroll.
    fn in_top_row(&self) -> bool {
        self.focus == widgets::id(MENU) || self.on_a_tab()
    }

    fn on_a_tab(&self) -> bool {
        buttons::tabs().any(|t| widgets::id(&widgets::tab_key(t.label())) == self.focus)
    }

    /// Something always has the keyboard focus: at the start the first button; after egui took it on
    /// Esc, what had it before; and after a control went away, what opened the area that is showing.
    fn keep_focus(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        match ctx.memory(|m| m.focused()) {
            Some(id) => {
                let moved = std::mem::replace(&mut self.focus, id) != id;
                if moved {
                    // egui does not scroll to what Tab reaches.
                    self.scroll_to_focus(ui);
                }
            }
            None => {
                if ctx.read_response(self.focus).is_none() {
                    // What had it is not drawn any more.
                    self.focus = self.open.map_or(Self::default().focus, Area::opener);
                }
                ctx.memory_mut(|m| m.request_focus(self.focus));
                ctx.request_repaint();
            }
        }
    }

    /// The control with the keyboard focus and where it was drawn.
    pub fn focused(&self, ctx: &egui::Context) -> Option<(Id, egui::Rect)> {
        ctx.read_response(self.focus).map(|r| (self.focus, r.rect))
    }

    /// In a window that got another size, or shows everything at another one, what has the focus may be
    /// outside the part that is scrolled to.
    fn keep_focus_in_view(&mut self, ui: &Ui) {
        let room = ui.ctx().content_rect().size();
        if std::mem::replace(&mut self.room, room) != room {
            self.scroll_to_focus(ui);
        }
    }

    fn scroll_to_focus(&self, ui: &Ui) {
        if !self.in_top_row()
            && let Some(r) = ui.ctx().read_response(self.focus)
        {
            ui.scroll_to_rect(r.rect.expand(look::GAP), None);
        }
    }

    fn top_row(&mut self, ui: &mut Ui) {
        let row = ui.horizontal(|ui| {
            // The tabs stand on the line below.
            ui.spacing_mut().item_spacing.y = 0.0;
            let open = self.open.is_some_and(Area::of_the_menu);
            let name = if open { "Menu, open" } else { "Menu, closed" };
            let menu = widgets::icon_button(ui, MENU, look::MENU, Some(icons::Icon::Menu), "Menu", name, open);
            if menu.clicked() {
                self.turn(Area::Menu, open, &menu);
            }
            ui.add_space(look::GAP);
            ui.horizontal(|ui| {
                widgets::named(ui, accesskit::Role::TabList, "Tabs");
                for tab in buttons::tabs() {
                    if widgets::tab(ui, tab.label(), self.tab == tab).clicked() {
                        self.choose(tab);
                    }
                }
            });
        });
        let y = row.response.rect.bottom();
        let line = egui::Stroke::new(2.0, look::palette(ui.ctx()).line);
        ui.painter().hline(ui.max_rect().x_range(), y, line);
        ui.add_space(2.0);
    }

    fn choose(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.open = None;
        }
    }

    /// Ctrl+Tab and Ctrl+Shift+Tab from anywhere, Left and Right on a tab.
    fn tab_keys(&mut self, ctx: &egui::Context) {
        let on_a_tab = self.on_a_tab();
        if on_a_tab {
            // Else egui moves the focus with the arrows as well.
            let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
            ctx.memory_mut(|m| m.set_focus_lock_filter(self.focus, filter));
        }
        let steps = ctx.input_mut(|i| {
            let mut count = |modifiers, key| i.count_and_consume_key(modifiers, key) as isize;
            let back = count(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
            let mut steps = count(Modifiers::CTRL, Key::Tab) - back;
            if on_a_tab {
                steps += count(Modifiers::NONE, Key::ArrowRight) - count(Modifiers::NONE, Key::ArrowLeft);
            }
            steps
        });
        if steps == 0 {
            return;
        }
        let tabs: Vec<Tab> = buttons::tabs().collect();
        let at = tabs.iter().position(|t| *t == self.tab).unwrap_or(0) as isize;
        let tab = tabs[(at + steps).rem_euclid(tabs.len() as isize) as usize];
        self.choose(tab);
        ctx.memory_mut(|m| m.request_focus(widgets::id(&widgets::tab_key(tab.label()))));
    }

    fn button_row(&mut self, ui: &mut Ui, frame: &mut Frame) {
        ui.horizontal_wrapped(|ui| {
            widgets::named(ui, accesskit::Role::Toolbar, self.tab.label());
            for button in buttons::on(self.tab) {
                buttons::show(ui, self, button, frame);
            }
        });
    }

    fn area(&mut self, ui: &mut Ui, frame: &mut Frame) {
        if std::mem::take(&mut self.enter) {
            widgets::focus_the_first(ui.ctx());
        }
        match self.open {
            None => {}
            Some(Area::Menu) => areas::menu::show(ui, self, frame),
            Some(Area::AllSettings) => areas::all_settings::show(ui, self, frame),
            Some(Area::SizeContrast) => areas::size_contrast::show(ui, frame),
            Some(Area::Settings(button)) => {
                widgets::area(ui, &button.settings_title(), |ui| areas::settings(ui, self, button, frame));
            }
        }
        widgets::forget_first(ui.ctx());
        if self.enter {
            // The Menu opened another area, which is drawn from the next frame on.
            ui.ctx().request_repaint();
        }
    }

    /// The control that opens `area` was pressed: `open` says whether it was showing. Opened by
    /// keyboard, the area's first control gets the focus.
    fn turn(&mut self, area: Area, open: bool, by: &egui::Response) {
        self.open = (!open).then_some(area);
        self.enter = !open && widgets::by_keyboard(by);
    }

    /// One press, one step (ADR 0074): the open list, then the settings area, then the window. What
    /// has the focus afterwards gets it back from egui, which dropped it.
    fn escape(&mut self, frame: &mut Frame, list_open: bool) {
        if list_open {
            return;
        }
        match self.open.take() {
            Some(area) => self.focus = area.opener(),
            None => frame.asked.push(Request::Minimise),
        }
    }
}
