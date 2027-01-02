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
#[cfg(feature = "tts")]
pub mod say;
#[cfg(test)]
mod tests;
mod widgets;

use cv_core::toolbar::{Autostart, Button, Tab};
use cv_core::voice::VoiceList;
use cv_core::{AppState, SpeechStatus, picture::Trouble};
use egui::{Id, Key, Modifiers, Ui, accesskit};

/// What the toolbar asks app for, besides changed settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    TestVoice,
    StopSpeech,
    /// The voices are on show: read the list again.
    RefreshVoices,
    /// Menu > Starting is on show: ask Windows whether it starts Clearview.
    ReadAutostart,
    StartWithWindows(bool),
    Minimise,
    Exit,
}

/// What can be open under the buttons. At most one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Area {
    Menu,
    /// The Picture button of the Magnifier tab.
    Picture,
    /// Menu > Toolbar size and contrast.
    SizeContrast,
    /// Menu > Hotkeys.
    Hotkeys,
    /// Menu > Starting.
    Starting,
    /// Menu > Reset settings.
    Reset,
    /// Menu > About.
    About,
    Settings(Button),
}

impl Area {
    fn of_the_menu(self) -> bool {
        !matches!(self, Self::Settings(_) | Self::Picture)
    }

    /// The control that opens it, which gets the focus back.
    fn opener(self) -> Id {
        match self {
            Self::Settings(button) => widgets::id(&widgets::arrow_key(&buttons::key(button))),
            Self::Picture => widgets::id(buttons::PICTURE),
            Self::Menu | Self::SizeContrast | Self::Hotkeys | Self::Starting | Self::Reset | Self::About => widgets::id(MENU),
        }
    }
}

const MENU: &str = "menu";

/// The title of the window, which is also what is said when it comes to the front.
pub const TITLE: &str = "Clearview";

/// What the toolbar shows besides the settings.
pub struct Around<'a> {
    /// One line per hotkey that could not be registered.
    pub failures: &'a [String],
    /// Why the magnifier is away, while it is (ADR 0080).
    pub trouble: Option<Trouble>,
    pub speech: &'a SpeechStatus,
    pub autostart: Autostart,
}

/// What one frame works on.
struct Frame<'a> {
    s: &'a mut AppState,
    #[cfg_attr(not(feature = "tts"), allow(dead_code))]
    around: &'a Around<'a>,
    asked: Vec<Request>,
    /// Which voices the speech settings show first.
    #[cfg_attr(not(feature = "tts"), allow(dead_code))]
    voice_list: VoiceList,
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
    /// How far the part under the tabs is scrolled.
    offset: f32,
    /// What was open in the last frame.
    shown: Option<Area>,
    /// Something was typed in the number box with the focus, and not taken yet.
    typed: bool,
    /// Esc or Enter ended what was typed in a number box. The box shows the number that counts only
    /// when it gets the focus anew, so it goes without for a frame.
    refocus: bool,
    /// The tab and the area to show from the next frame on. Not at once: a number box that is left
    /// takes what was typed in it only while it is still drawn.
    next: Option<(Tab, Option<Area>)>,
    /// How many voices there were in the last frame.
    voices: usize,
    /// Kept while one area is open, and "More voices" with it.
    voice_list: VoiceList,
    /// The settings from before the last reset, until it is undone. Not saved.
    before_reset: Option<AppState>,
    /// It was reset in the last frame, so the button that undoes it gets the focus when it is drawn.
    just_reset: bool,
}

impl Default for Toolbar {
    fn default() -> Self {
        let focus = widgets::id(&buttons::key(buttons::FIRST));
        Self {
            tab: Tab::Magnifier,
            open: None,
            enter: false,
            focus,
            room: egui::Vec2::ZERO,
            height: 0.0,
            offset: 0.0,
            shown: None,
            typed: false,
            refocus: false,
            next: None,
            voices: 0,
            voice_list: VoiceList::default(),
            before_reset: None,
            just_reset: false,
        }
    }
}

impl Toolbar {
    /// Draws the toolbar and does what was clicked and pressed. Returns what app has to do.
    pub fn show(&mut self, ui: &mut Ui, s: &mut AppState, around: &Around) -> Vec<Request> {
        let ctx = ui.ctx().clone();
        one_press_one_step(&ctx);
        self.typing(&ctx);
        if std::mem::take(&mut self.refocus) {
            ctx.memory_mut(|m| m.request_focus(self.focus));
        }
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        self.tab_keys(&ctx);

        let mut frame = Frame { s, around, asked: Vec::new(), voice_list: std::mem::take(&mut self.voice_list) };
        // A hotkey may switch off what an open area belongs to, and then its arrow is greyed too.
        self.open = self.open.filter(|area| !matches!(area, Area::Settings(b) if !b.usable(frame.s)));
        self.top_row(ui);
        let above = ui.cursor().top() - ui.max_rect().top();
        // When the window can't be tall enough the rest scrolls, and Menu and the tabs stay.
        let rest = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            self.button_row(ui, &mut frame);
            if let Some(why) = around.trouble {
                ui.colored_label(look::palette(&ctx).error, cv_core::wording::picture_shown(why));
            }
            for line in around.failures {
                ui.colored_label(look::palette(&ctx).error, format!("Hotkey {line}"));
            }
            // Also with the speech settings closed: the Speech button says On, and nothing is heard.
            #[cfg(feature = "tts")]
            if let Some(why) = areas::speech::failure(&frame).filter(|_| self.tab == Tab::Reader) {
                ui.colored_label(look::palette(&ctx).error, why);
            }
            self.area(ui, &mut frame);
            if let Some((tab, open)) = self.next.take() {
                (self.tab, self.open) = (tab, open);
                ctx.request_repaint();
            }
            if esc {
                self.escape(&mut frame);
            }
            self.keep_focus(ui);
            self.keep_focus_in_view(ui);
        });
        self.height = above + rest.content_size.y;
        if rest.content_size.y > rest.inner_rect.height() {
            // egui gives its scroll bar no name.
            ctx.accesskit_node_builder(rest.id.with(1_usize), |n| n.set_label("Scroll bar"));
        }
        let voices = around.speech.voices.len();
        if std::mem::replace(&mut self.voices, voices) != voices {
            // The one with the focus may be gone, which shows in the next frame.
            ctx.request_repaint();
        }
        let offset = rest.state.offset.y;
        if std::mem::replace(&mut self.offset, offset) != offset {
            // In a window that grew, egui takes back what was scrolled too far only after drawing.
            ctx.request_repaint();
        }
        let clip = if self.in_top_row() { ui.clip_rect() } else { rest.inner_rect };
        look::focus_ring(ui, clip);
        self.voice_list = frame.voice_list;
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
    /// Esc, what had it before; and after a control went away or was greyed, what opened the area that
    /// is showing, or else the tab's first button.
    fn keep_focus(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        match ctx.memory(|m| m.focused()) {
            Some(id) => {
                let moved = std::mem::replace(&mut self.focus, id) != id;
                if moved {
                    self.typed = false;
                    // egui does not scroll to what Tab reaches.
                    self.scroll_to_focus(ui);
                }
            }
            // Only a number box gives the focus away on Enter.
            None if self.refocus || ctx.input(|i| i.key_pressed(Key::Enter)) => {
                self.refocus = true;
                ctx.request_repaint();
            }
            None => {
                // egui takes it from a greyed control in every frame.
                let can = |id: &Id| ctx.read_response(*id).is_some_and(|r| r.enabled() && r.sense.is_focusable());
                if !can(&self.focus) {
                    let first = || buttons::on(self.tab).next().unwrap_or(buttons::FIRST);
                    let opener = self.open.map(Area::opener).filter(can);
                    self.focus = opener.unwrap_or_else(|| widgets::id(&buttons::key(first())));
                }
                ctx.memory_mut(|m| m.request_focus(self.focus));
                ctx.request_repaint();
            }
        }
    }

    /// The control with the keyboard focus, and where the part of it was drawn that has to be seen.
    pub fn focused(&self, ctx: &egui::Context) -> Option<(Id, egui::Rect)> {
        ctx.read_response(self.focus).map(|r| (self.focus, widgets::part_to_see(&r)))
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
            // The name of a slider stands over the box with the number, which has the focus.
            let part = r.rect.union(widgets::part_to_see(&r));
            ui.scroll_to_rect(part.expand(look::GAP), None);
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
                // From one of its pages back to its entries, and only from those to closed (ADR 0078).
                self.turn(Area::Menu, self.open == Some(Area::Menu), &menu);
            }
            ui.add_space(look::GAP);
            ui.horizontal(|ui| {
                widgets::named(ui, accesskit::Role::TabList, "Tabs");
                widgets::set_of(ui, buttons::tabs().count());
                for (at, tab) in buttons::tabs().enumerate() {
                    if widgets::tab(ui, tab.label(), at, self.tab == tab).clicked() {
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
            self.next = Some((tab, None));
        }
    }

    /// Ctrl+Tab and Ctrl+Shift+Tab from anywhere, Left and Right on a tab.
    fn tab_keys(&mut self, ctx: &egui::Context) {
        let on_a_tab = self.on_a_tab();
        if on_a_tab {
            // Else egui moves the focus with the arrows as well.
            let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
            ctx.memory_mut(|m| m.set_focus_lock_filter(self.focus, filter));
            widgets::keep_arrows(ctx);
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
                // Beside Colour: both change how the picture looks.
                if button == Button::Colour {
                    buttons::picture(ui, self);
                }
            }
        });
    }

    fn area(&mut self, ui: &mut Ui, frame: &mut Frame) {
        if self.next.is_none() && std::mem::take(&mut self.enter) {
            // Back from a page of the Menu: the entry of the page that is still on show here.
            let left = self.shown.filter(|_| self.open == Some(Area::Menu)).and_then(areas::menu::entry);
            match left {
                Some(entry) => ui.memory_mut(|m| m.request_focus(entry)),
                None => widgets::focus_the_first(ui.ctx()),
            }
        }
        let opened = std::mem::replace(&mut self.shown, self.open) != self.open;
        if opened {
            // Something with the focus may be gone, which shows in the next frame.
            ui.ctx().request_repaint();
            frame.voice_list = VoiceList::default();
            widgets::forget_custom(ui.ctx());
        }
        if opened && self.open == Some(Area::Settings(Button::Speech)) {
            // Read when it is opened, not polled.
            frame.asked.push(Request::RefreshVoices);
        }
        if opened && self.open == Some(Area::Starting) {
            frame.asked.push(Request::ReadAutostart);
        }
        match self.open {
            None => {}
            Some(Area::Menu) => areas::menu::show(ui, self, frame),
            Some(Area::Picture) => areas::picture::show(ui, frame),
            Some(Area::Hotkeys) => areas::hotkeys::show(ui, frame),
            Some(Area::SizeContrast) => areas::size_contrast::show(ui, frame),
            Some(Area::Starting) => areas::starting::show(ui, frame),
            Some(Area::Reset) => areas::reset::show(ui, self, frame),
            Some(Area::About) => areas::about::show(ui),
            Some(Area::Settings(button)) => {
                widgets::area(ui, &button.settings_title(), |ui| areas::settings(ui, button, frame));
            }
        }
        widgets::forget_first(ui.ctx());
    }

    /// The control that opens `area` was pressed: `open` says whether it was showing. Opened by
    /// keyboard, the area's first control gets the focus.
    fn turn(&mut self, area: Area, open: bool, by: &egui::Response) {
        self.next = Some((self.tab, (!open).then_some(area)));
        self.enter = !open && widgets::by_keyboard(by);
    }

    /// Notes whether a number box holds something typed that does not count yet.
    fn typing(&mut self, ctx: &egui::Context) {
        // The zoom has no large step.
        let pages = widgets::takes_pages(ctx, self.focus);
        let (typed, taken) = ctx.input(|i| {
            let typed = i.events.iter().any(|e| {
                use egui::Event::{Cut, Key as Pressed, Paste, Text};
                matches!(e, Text(_) | Paste(_) | Cut | Pressed { key: Key::Backspace | Key::Delete, pressed: true, .. })
            });
            // A step in the box takes the place of what was typed there.
            let taken = [Key::Enter, Key::ArrowUp, Key::ArrowDown].iter().any(|key| i.key_pressed(*key));
            (typed, taken || pages && (i.key_pressed(Key::PageUp) || i.key_pressed(Key::PageDown)))
        });
        self.typed = !taken && (self.typed || typed && ctx.text_edit_focused());
    }

    /// One press, one step (ADR 0074): the number being typed, then the settings area, then the
    /// window. What has the focus afterwards gets it back from egui, which dropped it.
    fn escape(&mut self, frame: &mut Frame) {
        if std::mem::take(&mut self.typed) {
            self.refocus = true;
            return;
        }
        match self.open.take() {
            Some(area) => self.focus = area.opener(),
            None => frame.asked.push(Request::Minimise),
        }
    }
}

/// A key held down repeats, and egui counts each as a press. Held on a button that would switch it on
/// and off many times a second, which with the magnifier or a colour filter flashes the whole screen;
/// and Esc would go through all its steps. The arrows, Tab and typing go on repeating.
fn one_press_one_step(ctx: &egui::Context) {
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            !matches!(e, egui::Event::Key { key: Key::Enter | Key::Space | Key::Escape, repeat: true, pressed: true, .. })
        });
    });
}
