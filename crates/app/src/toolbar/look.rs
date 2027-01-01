//! The toolbar's look (ADR 0075): its colours, sizes and font. Everything is drawn in code; nothing is
//! copied from another program.

use egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme, Vec2, vec2};

/// The colours. The tests hold the contrast ADR 0075 asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Behind everything.
    pub window: Color32,
    /// A button that is off.
    pub button: Color32,
    /// The same with the pointer over it.
    pub hover: Color32,
    /// A button that is on, and the tab that is chosen.
    pub on: Color32,
    pub text: Color32,
    /// Text and icon on `on`.
    pub on_text: Color32,
    /// The line around a button and a settings area.
    pub line: Color32,
    /// The ring around the control with the keyboard focus, drawn on `window`.
    pub focus: Color32,
    /// A message that something failed, on `window`.
    pub error: Color32,
}

pub const DARK: Palette = Palette {
    dark: true,
    window: Color32::from_rgb(0x1B, 0x1D, 0x21),
    button: Color32::from_rgb(0x2B, 0x2F, 0x36),
    hover: Color32::from_rgb(0x3D, 0x44, 0x4F),
    on: Color32::from_rgb(0x9C, 0xCB, 0xFF),
    text: Color32::WHITE,
    on_text: Color32::from_rgb(0x08, 0x14, 0x24),
    line: Color32::from_rgb(0x9A, 0xA3, 0xB0),
    focus: Color32::from_rgb(0xFF, 0xD4, 0x00),
    error: Color32::from_rgb(0xFF, 0xB4, 0xA8),
};

pub const LIGHT: Palette = Palette {
    dark: false,
    window: Color32::from_rgb(0xF1, 0xF3, 0xF6),
    button: Color32::WHITE,
    hover: Color32::from_rgb(0xDC, 0xE4, 0xEF),
    on: Color32::from_rgb(0x0B, 0x4A, 0x94),
    text: Color32::from_rgb(0x10, 0x13, 0x18),
    on_text: Color32::WHITE,
    line: Color32::from_rgb(0x56, 0x60, 0x6D),
    focus: Color32::from_rgb(0xB0, 0x00, 0x5C),
    error: Color32::from_rgb(0x9B, 0x12, 0x12),
};

/// High contrast: on is yellow and the focus is cyan, which nothing else is.
pub const CONTRAST: Palette = Palette {
    dark: true,
    window: Color32::BLACK,
    button: Color32::BLACK,
    hover: Color32::from_rgb(0x00, 0x38, 0x5C),
    on: Color32::from_rgb(0xFF, 0xFF, 0x00),
    text: Color32::WHITE,
    on_text: Color32::BLACK,
    line: Color32::WHITE,
    focus: Color32::from_rgb(0x00, 0xFF, 0xFF),
    error: Color32::from_rgb(0xFF, 0xB0, 0xB0),
};

// Sizes in points, at the Normal button size. The Large ones scale the whole window.
pub const BUTTON: Vec2 = vec2(132.0, 98.0);
pub const ARROW_WIDTH: f32 = 36.0;
pub const TAB: Vec2 = vec2(132.0, 48.0);
pub const MENU: Vec2 = vec2(116.0, 42.0);
pub const ICON: f32 = 38.0;
/// A step of the zoom, and the row of the zoom box.
pub const STEP: Vec2 = vec2(44.0, 50.0);
pub const ZOOM_BOX: Vec2 = vec2(96.0, 50.0);
/// The zoom number, the biggest text there is.
pub const NUMBER: f32 = 28.0;
/// Between the halves of a split button, so the focus ring fits.
pub const SPLIT_GAP: f32 = 6.0;
/// Room around a button, which also holds the focus ring.
pub const GAP: f32 = 10.0;
pub const RING: f32 = 3.0;
pub const LABEL: f32 = 18.0;
pub const STATE: f32 = 17.0;
/// How much of a control that can't be used now is drawn. Its text stays readable.
pub const DISABLED: f32 = 0.72;
pub const ROUND: CornerRadius = CornerRadius::same(6);
/// The window's width at the start: one row of the Magnifier tab's buttons, also beside a scroll bar.
pub const WIDTH: f32 = 1090.0;
pub const MIN_SIZE: Vec2 = vec2(440.0, 190.0);

/// The palette for the Windows app theme. egui says `None` when Windows does not tell.
pub fn for_theme(theme: Option<Theme>) -> Palette {
    if theme == Some(Theme::Light) { LIGHT } else { DARK }
}

/// `colours`, or the high contrast ones when those are on (ADR 0075).
pub fn with_contrast(colours: Palette, on: bool) -> Palette {
    if on { CONTRAST } else { colours }
}

fn palette_id() -> egui::Id {
    egui::Id::new("toolbar-palette")
}

/// The palette in use; [`DARK`] before [`apply`] ran.
pub fn palette(ctx: &egui::Context) -> Palette {
    ctx.data(|d| d.get_temp(palette_id())).unwrap_or(DARK)
}

/// Makes `p` the look of everything drawn from now on. Cheap when nothing changed.
pub fn apply(ctx: &egui::Context, p: Palette) {
    if ctx.data(|d| d.get_temp::<Palette>(palette_id())) == Some(p) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(palette_id(), p));
    ctx.options_mut(|o| {
        // egui takes no click that is held for 0.8 s or moves 6 points. Windows' own buttons do, and a
        // slow or shaking hand needs it.
        o.input_options.max_click_duration = f64::INFINITY;
        o.input_options.max_click_dist = 30.0;
    });
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    // No `override_text_color`: it would also colour the text on what is chosen in a list, which stands
    // on `on`. The text colours below reach everything else.
    v.weak_text_color = Some(p.text);
    v.panel_fill = p.window;
    v.window_fill = p.window;
    v.window_stroke = Stroke::new(2.0, p.line);
    v.extreme_bg_color = p.button;
    v.faint_bg_color = p.button;
    v.selection.bg_fill = p.on;
    v.selection.stroke = Stroke::new(2.0, p.on_text);
    v.slider_trailing_fill = true;
    v.warn_fg_color = p.error;
    v.error_fg_color = p.error;
    v.disabled_alpha = DISABLED;
    for (w, fill) in [
        (&mut v.widgets.noninteractive, p.window),
        (&mut v.widgets.inactive, p.button),
        (&mut v.widgets.hovered, p.hover),
        (&mut v.widgets.active, p.hover),
        (&mut v.widgets.open, p.hover),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.5, p.line);
        w.fg_stroke = Stroke::new(2.0, p.text);
        w.corner_radius = ROUND;
        w.expansion = 0.0;
    }
    // Both, so it does not matter which one egui takes from Windows.
    ctx.set_visuals_of(Theme::Dark, v.clone());
    ctx.set_visuals_of(Theme::Light, v);
    ctx.all_styles_mut(|s| {
        for (style, size) in [
            (TextStyle::Small, STATE),
            (TextStyle::Body, LABEL),
            (TextStyle::Button, LABEL),
            (TextStyle::Monospace, LABEL),
            (TextStyle::Heading, 21.0),
        ] {
            s.text_styles.insert(style, FontId::new(size, FontFamily::Proportional));
        }
        s.spacing.item_spacing = vec2(GAP, GAP);
        s.spacing.button_padding = vec2(12.0, 7.0);
        s.spacing.interact_size = vec2(64.0, 36.0);
        s.spacing.icon_width = 26.0;
        s.spacing.icon_width_inner = 16.0;
        s.spacing.icon_spacing = 8.0;
        s.spacing.slider_width = 240.0;
        s.spacing.slider_rail_height = 10.0;
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.spacing.scroll.bar_width = 16.0;
        // Else the handle has the colour of the bar.
        s.spacing.scroll.foreground_color = true;
        // A label is not a control: no selecting, no extra stop for a screen reader.
        s.interaction.selectable_labels = false;
    });
}

/// Puts `font` (Segoe UI Semibold from Windows) before egui's own fonts, whose letters are thin.
/// Without it egui's stay.
pub fn install_font(ctx: &egui::Context, font: Option<Vec<u8>>) {
    let Some(bytes) = font else { return };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("toolbar".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, "toolbar".into());
    }
    ctx.set_fonts(fonts);
}

/// Draws the ring around whatever has the keyboard focus. Called last, so every control gets the same
/// ring, egui's own ones too. `clip`: where the controls of `ui` can be seen, so that the ring of one
/// that is scrolled away is not drawn over others. A list that is open is not cut off.
pub fn focus_ring(ui: &egui::Ui, clip: egui::Rect) {
    let ctx = ui.ctx();
    let Some(r) = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)) else { return };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("focus-ring")));
    let clip = if r.layer_id == ui.layer_id() { clip.expand(2.0 * RING) } else { ctx.content_rect() };
    let painter = painter.with_clip_rect(clip);
    painter.rect_stroke(
        r.rect.expand(RING),
        CornerRadius::same(8),
        Stroke::new(RING, palette(ctx).focus),
        egui::StrokeKind::Middle,
    );
}

/// `c` on `on` as a control that can't be used shows it.
#[cfg(test)]
fn faded(c: Color32, on: Color32) -> Color32 {
    on.lerp_to_gamma(c, DISABLED)
}

/// The contrast of two colours as WCAG counts it, 1 to 21.
#[cfg(test)]
fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let c = egui::Rgba::from(c);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is chosen in an open list, or in the zoom box, has the text colour that goes with it.
    #[test]
    fn egui_draws_chosen_text_in_the_colour_for_it() {
        for p in [DARK, LIGHT, CONTRAST] {
            let ctx = egui::Context::default();
            apply(&ctx, p);
            let v = ctx.global_style().visuals.clone();
            assert_eq!((v.selection.bg_fill, v.selection.stroke.color), (p.on, p.on_text));
            assert_eq!(v.override_text_color, None);
            let plain = [&v.widgets.noninteractive, &v.widgets.inactive, &v.widgets.hovered, &v.widgets.active, &v.widgets.open];
            assert!(plain.iter().all(|w| w.fg_stroke.color == p.text));
        }
    }

    #[test]
    fn high_contrast_replaces_both_themes_and_only_while_it_is_on() {
        for theme in [Some(Theme::Light), Some(Theme::Dark), None] {
            assert_eq!(with_contrast(for_theme(theme), true), CONTRAST);
            assert_eq!(with_contrast(for_theme(theme), false), for_theme(theme));
        }
    }

    /// ADR 0075: text at least 7 to 1, and lines and the focus ring at least 3 to 1.
    #[test]
    fn every_palette_has_the_contrast_the_adr_asks_for() {
        for p in [DARK, LIGHT, CONTRAST] {
            for (what, text, on) in [
                ("text on the window", p.text, p.window),
                ("text on a button", p.text, p.button),
                ("text on a button under the pointer", p.text, p.hover),
                ("text on a button that is on", p.on_text, p.on),
                ("an error", p.error, p.window),
                ("the zoom number while it is selected, and a list's choice", p.on_text, p.on),
            ] {
                assert!(contrast(text, on) >= 7.0, "{what}: {} in {p:?}", contrast(text, on));
            }
            for (what, line, on) in [
                ("a line", p.line, p.window),
                ("a line on a button", p.line, p.button),
                ("the edge of a slider's empty part", p.line, p.window),
                ("the focus ring", p.focus, p.window),
                ("on against off", p.on, p.button),
                ("a slider's filled part, and the chosen tab", p.on, p.window),
                ("the line of a disabled button", faded(p.line, p.window), p.window),
                ("a disabled button that is on", faded(p.on, p.window), p.window),
                ("text on a disabled button that is on", faded(p.on_text, faded(p.on, p.window)), faded(p.on, p.window)),
            ] {
                assert!(contrast(line, on) >= 3.0, "{what}: {} in {p:?}", contrast(line, on));
            }
            // WCAG asks nothing of it, but it says why the button can't be used.
            for on in [p.window, faded(p.button, p.window)] {
                assert!(contrast(faded(p.text, on), on) >= 4.5, "disabled text: {} in {p:?}", contrast(faded(p.text, on), on));
            }
        }
    }
}
