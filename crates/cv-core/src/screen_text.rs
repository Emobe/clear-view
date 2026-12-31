//! Redrawn text (roadmap Phase 14, ADR 0061 to 0071): what a run of text on the screen is, which
//! text may be redrawn, and what the text thread and the render thread hand each other. How the
//! text is found is in [`crate::text_walk`], whether it matches the picture in
//! [`crate::text_check`], when it is read again in [`crate::read_again`].
//!
//! All rectangles are in screen pixels, the monitor's place included; a [`Frame`] is looked into
//! with the [`OutputInfo`] of its monitor.
//!
//! Text from other programs is never logged: `Debug` of a run prints its length only.

use std::{
    sync::Arc,
    thread::{self, Thread},
};

use parking_lot::Mutex;

use crate::{CaretSource, Frame, OutputInfo, ScreenPoint, ScreenRect, text_check::Fit};

/// The zoom from which text is redrawn (ADR 0061).
pub const REDRAW_ZOOM_MIN: f32 = 2.0;
/// The most a run's width may be off and still be spread between its letters (ADR 0062).
pub const SPREAD_MAX: f32 = 0.15;

// ── A run ────────────────────────────────────────────────────────────────────

/// What a program says of how a text looks. `None` for what it does not support or left empty. A
/// mixed value has no place here: such a text is split first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Look {
    pub font: Option<String>,
    pub points: Option<f64>,
    pub weight: Option<i32>,
    pub italic: Option<bool>,
    /// Red, green, blue.
    pub colour: Option<[u8; 3]>,
    /// The three lines are styles: 0 none, 1 one plain line, others double, dotted, wavy and so on.
    /// A value of a type a style can't have is [`ODD_STYLE`].
    pub underline: Option<i32>,
    pub strikethrough: Option<i32>,
    pub overline: Option<i32>,
}

/// A line's style that could not be made out: like any style but 0 and 1, it gives no run.
pub const ODD_STYLE: i32 = -1;

/// Why a text is not redrawn. The picture stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRun {
    /// Nothing but spaces.
    Blank,
    /// It holds a picture: a letter of an icon font, or the sign that stands for an object.
    Icon,
    /// The program does not name its font.
    Font,
    /// No size or no colour.
    Look,
    /// Struck through, a line over it, or an underline that is not one plain line.
    Lines,
}

/// A piece of text on one row of the screen, with one look.
#[derive(Clone, PartialEq)]
pub struct TextRun {
    pub text: String,
    pub rect: ScreenRect,
    /// Named by the program. Whether it is installed is for the caller to find out; a font that is
    /// not gives no run either.
    pub font: String,
    /// The letter size in pixels, before the display scale (see [`width_fit`]).
    pub size_px: f32,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub colour: [u8; 3],
}

/// The length, never the text.
impl std::fmt::Debug for TextRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TextRun({} characters at {}, {} px)", self.text.chars().count(), self.rect, self.size_px)
    }
}

impl TextRun {
    /// The run of `text` at `rect`, or why there is none.
    pub fn new(text: &str, rect: ScreenRect, look: &Look) -> Result<Self, NoRun> {
        if text.trim().is_empty() {
            return Err(NoRun::Blank);
        }
        if has_icon(text) {
            return Err(NoRun::Icon);
        }
        let font = look.font.as_deref().filter(|f| is_font_named(f)).ok_or(NoRun::Font)?;
        let points = look.points.filter(|p| p.is_finite() && *p > 0.0).ok_or(NoRun::Look)?;
        let colour = look.colour.ok_or(NoRun::Look)?;
        let none = |style: Option<i32>| style.is_none_or(|s| s == 0);
        if !none(look.strikethrough) || !none(look.overline) || !matches!(look.underline, None | Some(0 | 1)) {
            return Err(NoRun::Lines);
        }
        Ok(Self {
            text: text.into(),
            rect,
            font: font.into(),
            size_px: size_px(points as f32),
            weight: look.weight.and_then(|w| u16::try_from(w).ok()).filter(|w| (1..=999).contains(w)).unwrap_or(400),
            italic: look.italic.unwrap_or(false),
            underline: look.underline == Some(1),
            colour,
        })
    }
}

/// Whether a program names a font at all (ADR 0066). A browser gives an empty name, or one that
/// starts with ".", for a font that comes with the page.
pub fn is_font_named(font: &str) -> bool {
    !font.is_empty() && !font.starts_with('.')
}

/// Icon fonts put their pictures in the private-use characters; the object character stands for a
/// picture in the text.
fn has_icon(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{10FFFD}' | '\u{FFFC}'))
}

/// A letter size in pixels at 100% from the reported points, which browsers round to half a point:
/// the whole pixel size when it rounds to the same half point (ADR 0061).
pub fn size_px(points: f32) -> f32 {
    let half = |v: f32| (v * 2.0).round() / 2.0;
    let px = points * 96.0 / 72.0;
    let whole = px.round();
    if half(whole * 72.0 / 96.0) == half(points) { whole } else { px }
}

/// How a drawn run gets to the width of its rectangle (ADR 0061, 0062).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WidthFit {
    /// This many pixels are spread evenly between its letters.
    Spread(f32),
    /// The size is off by the display scale: draw it again at the size times the scale, and ask
    /// again with a scale of 1.
    Rescale,
    /// Too far off: left out.
    No,
}

/// `drawn` are the widths the run has by itself, without and with the spaces at its end: the
/// nearer one counts, as programs differ in whether a rectangle covers them.
pub fn width_fit(drawn: [f32; 2], rect_width: u32, scale: f32) -> WidthFit {
    let wanted = rect_width as f32;
    let [without, with] = drawn;
    let drawn = if (with - wanted).abs() < (without - wanted).abs() { with } else { without };
    if !(drawn > 0.0 && wanted > 0.0) {
        return WidthFit::No;
    }
    let ratio = wanted / drawn;
    if scale != 1.0 && (ratio / scale - 1.0).abs() < (ratio - 1.0).abs() {
        WidthFit::Rescale
    } else if (ratio - 1.0).abs() <= SPREAD_MAX {
        WidthFit::Spread(wanted - drawn)
    } else {
        WidthFit::No
    }
}

/// The letter sizes at which a run may really have been drawn (ADR 0071), as a browser rounds what it
/// reports to half a point: those that make it as wide as its rectangle, or 1 pixel less, without and
/// with the spaces at its end, and lie within a quarter of a point of the reported size.
///
/// `size_px` is the run's own, `drawn` its two widths at `scale` times that size, as for [`width_fit`].
pub fn rounded_sizes(size_px: f32, scale: f32, drawn: [f32; 2], rect_width: u32) -> Vec<f32> {
    // Back from the whole pixel size to the half point it was made from.
    let points = size_px * 72.0 / 96.0;
    let points = if size_px.fract() == 0.0 { (points * 2.0).round() / 2.0 } else { points };
    let (from, to) = ((points - 0.25) * 96.0 / 72.0 * scale, (points + 0.25) * 96.0 / 72.0 * scale);
    let mut sizes: Vec<f32> = Vec::new();
    for wanted in [rect_width as f32, rect_width as f32 - 1.0] {
        for drawn in drawn {
            let size = size_px * scale * wanted / drawn;
            if (from..=to).contains(&size) && !sizes.iter().any(|s| (s - size).abs() < 0.001) {
                sizes.push(size);
            }
        }
    }
    sizes
}

/// The zoom levels of the browsers' menus, in percent; 33 and 67 stand for a third and two thirds.
const PAGE_ZOOMS: [f32; 17] = [
    25.0, 100.0 / 3.0, 50.0, 200.0 / 3.0, 75.0, 80.0, 90.0, 100.0, 110.0, 125.0, 150.0, 175.0, 200.0, 250.0, 300.0,
    400.0, 500.0,
];
/// How far a text's width may be from one of them, or from the other texts'.
const PAGE_ZOOM_OFF: f32 = 0.04;
/// The least characters of a run whose width tells the page's zoom. Wrong words of this length never
/// passed the check (ADR 0065), and rounding counts for little in them.
pub const PAGE_ZOOM_CHARS: usize = 8;
/// How many runs are asked, the longest first.
pub const PAGE_ZOOM_RUNS: usize = 9;

/// The scale to give [`width_fit`] for a page (ADR 0070): the display scale times the browser's own
/// zoom, which it leaves out of the letter sizes it reports. One for the whole page, from `ratios`:
/// how much wider than drawn at the reported size its longer runs are. `None` when they do not say.
pub fn page_scale(ratios: &mut [f32], display: f32) -> Option<f32> {
    ratios.sort_by(f32::total_cmp);
    let middle = *ratios.get(ratios.len() / 2)?;
    let off = |a: f32, b: f32| (a / b - 1.0).abs();
    let alike = ratios.iter().filter(|r| off(**r, middle) <= PAGE_ZOOM_OFF).count();
    let nearest = PAGE_ZOOMS.iter().map(|z| z / 100.0 * display).min_by(|a, b| off(middle, *a).total_cmp(&off(middle, *b)))?;
    (alike * 2 > ratios.len() && off(middle, nearest) <= PAGE_ZOOM_OFF).then_some(nearest)
}

/// The row a run's letters stand on, from its rectangle's top (ADR 0068): the font's ascent and
/// descent, given for a size of 1, in whole pixels in the middle of the rectangle.
pub fn baseline(rect_height: u32, ascent: f32, descent: f32, size_px: f32) -> i32 {
    let (ascent, descent) = ((ascent * size_px).round(), (descent * size_px).round());
    ((rect_height as f32 - ascent - descent) / 2.0 + ascent).round() as i32
}

// ── Which programs ───────────────────────────────────────────────────────────

/// Whether a window's text may be asked for (ADR 0067), from its root window's class, its
/// program's file name, and whether it is our own. Other programs use a browser's window class too,
/// so both must be right.
pub fn is_asked(class: &str, exe: &str, ours: bool) -> bool {
    let known = ["brave.exe", "chrome.exe", "msedge.exe"];
    !ours && class == "Chrome_WidgetWin_1" && known.iter().any(|k| exe.eq_ignore_ascii_case(k))
}

/// Whether a caret from `source` keeps the text it stands in from being redrawn (ADR 0067): a real
/// caret, not the rectangle of a whole control.
pub fn is_real_caret(source: CaretSource) -> bool {
    match source {
        CaretSource::Msaa | CaretSource::Uia | CaretSource::Gui => true,
        CaretSource::FocusRect => false,
    }
}

// ── Runs that passed ─────────────────────────────────────────────────────────

/// A run that matched the picture, and how it is drawn. The text thread keeps these: new masks for
/// another zoom need no new read.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedRun {
    pub run: TextRun,
    pub fit: Fit,
    /// The colour its rectangle is filled with first.
    pub background: [u8; 3],
}

/// Drops the earlier runs that do not go into the new scene (ADR 0067). One stays when it lies in
/// the new area, its pixels are the same in the frame the new runs were checked against
/// (`unchanged`), and it overlaps none of `given`: the rectangles of everything the read gave,
/// whether it passed or not. Neighbours may share a pixel, as rectangles are rounded outwards: else a
/// read that was cut short between two of them would take the other away (ADR 0071). The new runs that
/// passed are added by the caller.
pub fn keep_runs(
    earlier: &mut Vec<CheckedRun>,
    given: &[ScreenRect],
    area: &ScreenRect,
    mut unchanged: impl FnMut(&ScreenRect) -> bool,
) {
    earlier.retain(|kept| {
        let rect = &kept.run.rect;
        let is_edge = |o: &ScreenRect| (o.width == 1 && rect.width > 1) || (o.height == 1 && rect.height > 1);
        let in_place = |g: &ScreenRect| g.intersection(rect).is_some_and(|o| !is_edge(&o));
        rect.intersects(area) && !given.iter().any(in_place) && unchanged(rect)
    });
}

/// Whether two sets hold the same runs, in any order: then a read gave nothing new.
pub fn same_runs(a: &[CheckedRun], b: &[CheckedRun]) -> bool {
    a.len() == b.len() && a.iter().all(|a| b.iter().any(|b| a.run == b.run))
}

// ── Comparing frames ─────────────────────────────────────────────────────────

/// Whether two frames show the same inside `rect`. Never for frames of two monitors or two sizes.
/// What lies outside the frame counts as the same.
pub fn same_pixels(a: &Frame, b: &Frame, output: &OutputInfo, rect: &ScreenRect) -> bool {
    same_except(a, b, output, rect, None)
}

/// Whether the picture changed inside `view` from one frame to the next (ADR 0067). A caret that is
/// where it was is left out, so that its blinking is no change.
pub fn has_changed(
    before: &Frame,
    now: &Frame,
    output: &OutputInfo,
    view: &ScreenRect,
    caret_before: Option<ScreenRect>,
    caret_now: Option<ScreenRect>,
) -> bool {
    let caret = caret_now.filter(|_| caret_now == caret_before);
    !same_except(before, now, output, view, caret.as_ref())
}

fn same_except(a: &Frame, b: &Frame, output: &OutputInfo, rect: &ScreenRect, except: Option<&ScreenRect>) -> bool {
    if (a.output, a.width, a.height) != (b.output, b.width, b.height) || a.data.len() != b.data.len() {
        return false;
    }
    let whole = ScreenRect { left: output.left, top: output.top, width: a.width, height: a.height };
    let Some(rect) = rect.intersection(&whole) else { return true };
    let except = except.and_then(|e| e.intersection(&rect));
    let end = |r: &ScreenRect| r.left + r.width as i32;
    let row_same = |y: i32, from: i32, to: i32| {
        let at = |x: i32| ((y - whole.top) as usize * a.width as usize + (x - whole.left) as usize) * 4;
        a.data.get(at(from)..at(to)) == b.data.get(at(from)..at(to))
    };
    (rect.top..rect.top + rect.height as i32).all(|y| match &except {
        Some(e) if (e.top..e.top + e.height as i32).contains(&y) => {
            row_same(y, rect.left, e.left) && row_same(y, end(e), end(&rect))
        }
        _ => row_same(y, rect.left, end(&rect)),
    })
}

// ── The scene ────────────────────────────────────────────────────────────────

/// How much of each pixel of a glyph is covered, 0 to 255, row by row, at the scene's scale.
#[derive(Clone, PartialEq, Eq)]
pub struct GlyphMask {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Never the mask: it is a picture of a letter.
impl std::fmt::Debug for GlyphMask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GlyphMask({}x{})", self.width, self.height)
    }
}

/// One glyph of a run.
#[derive(Clone, Copy, PartialEq)]
pub struct PlacedGlyph {
    /// Which of the scene's masks.
    pub mask: usize,
    /// The mask's top left corner from the run's rectangle's, in screen pixels.
    pub x: f32,
    pub y: f32,
}

/// A run ready to be drawn: `rect` in `background`, then the glyphs and the underline in `colour`.
#[derive(Clone, PartialEq)]
pub struct PlacedRun {
    pub rect: ScreenRect,
    pub background: [u8; 3],
    pub colour: [u8; 3],
    pub glyphs: Vec<PlacedGlyph>,
    pub underline: Option<ScreenRect>,
}

/// How many glyphs, not which: the masks they share would tell the text.
impl std::fmt::Debug for PlacedRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PlacedRun({} glyphs at {})", self.glyphs.len(), self.rect)
    }
}

/// All text that is redrawn, made by the text thread and drawn by the render thread.
#[derive(Clone)]
pub struct TextScene {
    /// Another one for each scene: a new one means new masks.
    pub id: u64,
    /// The [`TextView::epoch`] it was made for.
    pub epoch: u64,
    /// The monitor it lies on.
    pub output: u32,
    /// Output pixels for one screen pixel the masks were made for.
    pub scale: f32,
    pub runs: Vec<PlacedRun>,
    /// One for each font, glyph and size.
    pub masks: Vec<Arc<GlyphMask>>,
    /// The frame the runs were checked against.
    pub frame: Arc<Frame>,
}

impl std::fmt::Debug for TextScene {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { id, epoch, output, scale, .. } = self;
        let (runs, masks) = (self.runs.len(), self.masks.len());
        write!(f, "TextScene({id}, epoch {epoch}, output {output}, scale {scale}, {runs} runs, {masks} masks)")
    }
}

impl TextScene {
    /// Whether it may be drawn over `frame` while the view has `epoch`: neither from before the
    /// magnifier was switched off and on, nor of another monitor or resolution. Its runs still have
    /// to be compared one by one with [`same_pixels`].
    pub fn is_for(&self, epoch: u64, frame: &Frame) -> bool {
        let of = |frame: &Frame| (frame.output, frame.width, frame.height);
        self.epoch == epoch && self.output == frame.output && of(&self.frame) == of(frame)
    }
}

// ── What the two threads share ───────────────────────────────────────────────

/// What the magnified view shows, written by the render thread.
#[derive(Debug, Clone, PartialEq)]
pub struct TextView {
    /// Goes up each time the view comes back after it was `None`.
    pub epoch: u64,
    /// The captured monitor and where it lies.
    pub output: OutputInfo,
    /// The crop, rounded outwards.
    pub view: ScreenRect,
    /// The window's width divided by the crop's: what is really drawn, not always the zoom set.
    pub scale: f32,
    /// The point the view follows.
    pub target: ScreenPoint,
    /// A real caret ([`is_real_caret`]).
    pub caret: Option<ScreenRect>,
}

/// One slot each way between the render thread and the text thread (ADR 0067). The locks are held
/// only to copy.
#[derive(Debug, Default)]
pub struct TextShare {
    view: Mutex<Option<TextView>>,
    scene: Mutex<Option<Arc<TextScene>>>,
    /// The thread to unpark when a view comes back.
    sleeper: Mutex<Option<Thread>>,
}

impl TextShare {
    /// `None` while no text is to be redrawn. A view after none unparks the thread that called
    /// [`wake_me`](Self::wake_me).
    pub fn set_view(&self, view: Option<TextView>) {
        let some = view.is_some();
        let before = std::mem::replace(&mut *self.view.lock(), view);
        if some && before.is_none() && let Some(sleeper) = &*self.sleeper.lock() {
            sleeper.unpark();
        }
    }

    /// Has the calling thread unparked each time a view comes back. Call it before looking at the
    /// view: one that comes between the look and `thread::park` then ends that `park` at once.
    pub fn wake_me(&self) {
        *self.sleeper.lock() = Some(thread::current());
    }

    pub fn view(&self) -> Option<TextView> {
        self.view.lock().clone()
    }

    pub fn set_scene(&self, scene: Option<Arc<TextScene>>) {
        // The old one is freed after the lock is given back: it may hold the last of a frame.
        let old = std::mem::replace(&mut *self.scene.lock(), scene);
        drop(old);
    }

    pub fn scene(&self) -> Option<Arc<TextScene>> {
        self.scene.lock().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    /// What a browser says of plain text, 16 px high.
    fn look() -> Look {
        Look {
            font: Some("Segoe UI".into()),
            points: Some(12.0),
            weight: Some(400),
            italic: Some(false),
            colour: Some([1, 2, 3]),
            underline: Some(0),
            strikethrough: Some(0),
            overline: Some(0),
        }
    }

    fn run(text: &str, look: &Look) -> Result<TextRun, NoRun> {
        TextRun::new(text, rect(10, 20, 60, 21), look)
    }

    // ── A run ────────────────────────────────────────────────────────────────

    #[test]
    fn a_run_has_what_the_program_said() {
        let bold = Look { weight: Some(700), italic: Some(true), underline: Some(1), ..look() };
        let run = run("Some text", &bold).unwrap();
        assert_eq!((run.font.as_str(), run.size_px, run.weight), ("Segoe UI", 16.0, 700));
        assert!(run.italic && run.underline);
        assert_eq!((run.colour, run.rect), ([1, 2, 3], rect(10, 20, 60, 21)));
    }

    #[test]
    fn what_may_be_missing_has_a_usual_value() {
        let bare = Look { font: Some("Arial".into()), points: Some(12.0), colour: Some([0; 3]), ..Look::default() };
        let plain = run("a", &bare).unwrap();
        assert_eq!((plain.weight, plain.italic, plain.underline), (400, false, false));
        for weight in [0, 1000, -1] {
            assert_eq!(run("a", &Look { weight: Some(weight), ..look() }).unwrap().weight, 400);
        }
        for missing in [
            Look { points: None, ..look() },
            Look { points: Some(0.0), ..look() },
            Look { points: Some(f64::NAN), ..look() },
            Look { colour: None, ..look() },
        ] {
            assert_eq!(run("a", &missing), Err(NoRun::Look));
        }
    }

    #[test]
    fn a_font_not_known_gives_no_run() {
        // BBC News gives a dot and one more character.
        for font in [None, Some(""), Some("."), Some(".\u{7F}"), Some(".SF NS")] {
            let look = Look { font: font.map(Into::into), ..look() };
            assert_eq!(run("a", &look), Err(NoRun::Font), "{font:?}");
        }
        assert!(is_font_named("Segoe UI") && !is_font_named(""));
    }

    #[test]
    fn only_a_plain_underline_gives_a_run() {
        for (underline, expected) in [(None, Some(false)), (Some(0), Some(false)), (Some(1), Some(true))] {
            assert_eq!(run("a", &Look { underline, ..look() }).ok().map(|r| r.underline), expected);
        }
        // Double, dotted, wavy, and one that can't be made out.
        for style in [3, 4, 8, 18, ODD_STYLE] {
            assert_eq!(run("a", &Look { underline: Some(style), ..look() }), Err(NoRun::Lines), "{style}");
        }
    }

    #[test]
    fn struck_and_overlined_text_gives_no_run() {
        for style in [1, 8, ODD_STYLE] {
            assert_eq!(run("a", &Look { strikethrough: Some(style), ..look() }), Err(NoRun::Lines), "{style}");
            assert_eq!(run("a", &Look { overline: Some(style), ..look() }), Err(NoRun::Lines), "{style}");
        }
        assert!(run("a", &Look { strikethrough: None, overline: None, ..look() }).is_ok());
    }

    #[test]
    fn icons_and_blanks_give_no_run() {
        for text in ["\u{E700}", "Menu \u{F0C9}", "a picture \u{FFFC} here", "\u{F0001}"] {
            assert_eq!(run(text, &look()), Err(NoRun::Icon));
        }
        assert_eq!(run(" \u{A0}\t", &look()), Err(NoRun::Blank));
        assert!(run("Plain text, 1 \u{20AC}", &look()).is_ok());
    }

    #[test]
    fn debug_shows_the_length_and_never_the_text() {
        let run = run("secret words", &look()).unwrap();
        let fit = Fit { shift: (0, 0), baseline: 16, size_px: 16.0, spread: 0.0, underline: None };
        let checked = CheckedRun { run, fit, background: [255; 3] };
        let text = format!("{checked:?} {:?}", vec![checked.run.clone()]);
        assert!(text.contains("12 characters") && !text.contains("secret") && !text.contains("words"), "{text}");
    }

    #[test]
    fn half_point_sizes_round_to_whole_pixels() {
        // 13, 14, 15 and 16 px, as a browser reports them.
        for (points, px) in [(10.0, 13.0), (10.5, 14.0), (11.5, 15.0), (12.0, 16.0)] {
            assert_eq!(size_px(points), px, "{points} pt");
        }
        // No whole size gives 9.5 pt: 12 px is 9 pt, 13 px is 10 pt.
        assert!((size_px(9.5) - 12.667).abs() < 0.001);
    }

    #[test]
    fn rounded_sizes_are_those_the_width_asks_for() {
        let near = |sizes: Vec<f32>, wanted: &[f32]| {
            let same = sizes.len() == wanted.len() && sizes.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.001);
            assert!(same, "{sizes:?}, wanted {wanted:?}");
        };
        // 10 pixels wide for each of the size, no space at the end: the width and 1 less.
        near(rounded_sizes(14.0, 1.0, [140.0, 140.0], 142), &[14.2, 14.1]);
        // With a space of 4 pixels at the end.
        near(rounded_sizes(14.0, 1.0, [140.0, 144.0], 142), &[14.2, 14.0 * 142.0 / 144.0, 14.1, 14.0 * 141.0 / 144.0]);
        // On a page at 150% the size and what rounding hides are half as much again.
        near(rounded_sizes(14.0, 1.5, [210.0, 210.0], 214), &[21.0 * 214.0 / 210.0, 21.3]);
        // 14 px is 10.5 points: 10.25 to 10.75 are 13.667 to 14.333 px.
        near(rounded_sizes(14.0, 1.0, [1400.0, 1400.0], 1434), &[14.33]);
        near(rounded_sizes(14.0, 1.0, [1400.0, 1400.0], 1435), &[]);
        near(rounded_sizes(14.0, 1.0, [1400.0, 1400.0], 1366), &[]);
        // 11.5 points is taken for 15 px, but may be up to 11.75, 15.667 px.
        near(rounded_sizes(15.0, 1.0, [1500.0, 1500.0], 1566), &[15.66, 15.65]);
        // Nothing drawn.
        near(rounded_sizes(14.0, 1.0, [0.0, 0.0], 140), &[]);
    }

    #[test]
    fn a_run_stays_beside_a_neighbour_that_shares_a_pixel_with_it() {
        // B-023: a read that was cut short gave the neighbour only. Rectangles are rounded outwards.
        let at = |rect: ScreenRect| {
            let run = TextRun::new("word", rect, &look()).unwrap();
            let fit = Fit { shift: (0, 0), baseline: 13, size_px: 16.0, spread: 0.0, underline: None };
            CheckedRun { run, fit, background: [255; 3] }
        };
        let rect = |left, top, width, height| ScreenRect { left, top, width, height };
        let stays = |shown, given| {
            let mut kept = vec![at(shown)];
            keep_runs(&mut kept, &[given], &rect(0, 0, 400, 400), |_| true);
            !kept.is_empty()
        };
        let shown = rect(100, 100, 40, 17);
        assert!(stays(shown, rect(139, 100, 30, 17)) && stays(shown, rect(61, 100, 40, 17)));
        assert!(stays(shown, rect(100, 116, 40, 17)) && stays(shown, rect(100, 84, 40, 17)));
        // Two pixels are more than rounding, and one is all there is of a narrow one.
        assert!(!stays(shown, rect(138, 100, 30, 17)) && !stays(shown, rect(100, 115, 40, 17)));
        assert!(!stays(rect(100, 100, 1, 17), rect(100, 100, 1, 17)));
    }

    #[test]
    fn a_pages_zoom_is_told_from_its_longer_texts() {
        // Each of the browsers' levels, with the display at 100% and 150%.
        for zoom in PAGE_ZOOMS {
            for display in [1.0, 1.5] {
                let scale = zoom / 100.0 * display;
                assert_eq!(page_scale(&mut [scale * 1.01, scale * 0.985, scale], display), Some(scale));
            }
        }
        // One text of another width does not count, half of them do.
        assert_eq!(page_scale(&mut [1.5, 1.51, 0.7], 1.0), Some(1.5));
        assert_eq!(page_scale(&mut [1.5, 1.5, 0.7, 2.6], 1.0), None);
        // Between two levels, or nothing to go by.
        assert_eq!(page_scale(&mut [1.36], 1.0), None);
        assert_eq!(page_scale(&mut [f32::NAN], 1.0), None);
        assert_eq!(page_scale(&mut [], 1.0), None);
    }

    #[test]
    fn width_limits() {
        for (wanted, spread) in [(84, None), (86, Some(-14.0)), (100, Some(0.0)), (114, Some(14.0)), (116, None)] {
            let expected = spread.map_or(WidthFit::No, WidthFit::Spread);
            assert_eq!(width_fit([100.0, 100.0], wanted, 1.0), expected, "{wanted}");
        }
        assert_eq!(width_fit([0.0, 0.0], 10, 1.0), WidthFit::No);
        assert_eq!(width_fit([100.0, 100.0], 0, 1.0), WidthFit::No);
    }

    #[test]
    fn spaces_at_the_end_count_when_the_rectangle_covers_them() {
        assert_eq!(width_fit([100.0, 104.0], 104, 1.0), WidthFit::Spread(0.0));
        assert_eq!(width_fit([100.0, 104.0], 101, 1.0), WidthFit::Spread(1.0));
    }

    #[test]
    fn width_off_by_the_scale_rescales() {
        assert_eq!(width_fit([100.0; 2], 150, 1.5), WidthFit::Rescale);
        assert_eq!(width_fit([150.0; 2], 150, 1.0), WidthFit::Spread(0.0));
        assert_eq!(width_fit([100.0; 2], 101, 1.5), WidthFit::Spread(1.0));
        assert_eq!(width_fit([100.0; 2], 150, 1.0), WidthFit::No);
    }

    #[test]
    fn the_letters_stand_in_the_middle_of_the_rectangle() {
        // Segoe UI at 16 px: 17.3 and 4.0, so 17 and 4 fill a 21 px high rectangle.
        assert_eq!(baseline(21, 1.079, 0.251, 16.0), 17);
        assert_eq!(baseline(25, 1.079, 0.251, 16.0), 19);
        // An odd rest: half a pixel, rounded up.
        assert_eq!(baseline(24, 1.079, 0.251, 16.0), 19);
        assert_eq!(baseline(11, 1.079, 0.251, 16.0), 12, "a rectangle lower than the font");
    }

    // ── Which programs, which caret ──────────────────────────────────────────

    #[test]
    fn only_the_three_browsers_are_asked() {
        for exe in ["brave.exe", "chrome.exe", "msedge.exe", "Brave.EXE"] {
            assert!(is_asked("Chrome_WidgetWin_1", exe, false), "{exe}");
            assert!(!is_asked("Chrome_WidgetWin_0", exe, false), "{exe}");
            assert!(!is_asked("Chrome_WidgetWin_1", exe, true), "{exe}: our own");
        }
        // An editor with the same window class, and no name.
        for exe in ["Code.exe", "", "chrome", "notchrome.exe"] {
            assert!(!is_asked("Chrome_WidgetWin_1", exe, false), "{exe}");
        }
    }

    #[test]
    fn a_whole_control_is_no_caret() {
        assert!([CaretSource::Msaa, CaretSource::Uia, CaretSource::Gui].into_iter().all(is_real_caret));
        assert!(!is_real_caret(CaretSource::FocusRect));
    }

    // ── Runs that passed ─────────────────────────────────────────────────────

    fn checked(text: &str, rect: ScreenRect) -> CheckedRun {
        let fit = Fit { shift: (0, 0), baseline: 16, size_px: 16.0, spread: 0.0, underline: None };
        CheckedRun { run: TextRun::new(text, rect, &look()).unwrap(), fit, background: [255; 3] }
    }

    #[test]
    fn earlier_runs_stay_where_nothing_new_was_read() {
        let area = rect(0, 0, 500, 300);
        let all = vec![
            checked("read again", rect(10, 10, 80, 20)),
            checked("something else there now", rect(10, 60, 80, 20)),
            checked("not read this time", rect(10, 110, 80, 20)),
            checked("changed", rect(10, 160, 80, 20)),
            checked("half in the area", rect(-60, 210, 80, 20)),
            checked("outside", rect(10, 300, 80, 20)),
        ];
        let given = [rect(10, 10, 80, 20), rect(80, 70, 200, 20)];
        let mut kept = all.clone();
        keep_runs(&mut kept, &given, &area, |r| r.top != 160);
        assert_eq!(kept, [all[2].clone(), all[4].clone()]);
        // Beside what the read gave, touching it, is not over it.
        let mut kept = all.clone();
        keep_runs(&mut kept, &[rect(90, 110, 50, 20)], &area, |_| true);
        assert_eq!(kept.len(), 5);
    }

    #[test]
    fn the_same_runs_in_any_order_are_nothing_new() {
        let (a, b) = (checked("one", rect(0, 0, 30, 20)), checked("two", rect(0, 30, 30, 20)));
        assert!(same_runs(&[a.clone(), b.clone()], &[b.clone(), a.clone()]));
        assert!(same_runs(&[], &[]));
        assert!(!same_runs(std::slice::from_ref(&a), &[a.clone(), b.clone()]));
        assert!(!same_runs(std::slice::from_ref(&a), std::slice::from_ref(&b)));
        assert!(!same_runs(&[a], &[checked("one", rect(0, 1, 30, 20))]), "moved");
    }

    // ── Frames ───────────────────────────────────────────────────────────────

    /// A 10x10 frame of a monitor at (100, -50), one byte of each pixel in `other` changed.
    fn frame(other: &[(i32, i32)]) -> Frame {
        let mut data = vec![0; 10 * 10 * 4];
        for (x, y) in other {
            data[(((y + 50) * 10 + (x - 100)) * 4 + 2) as usize] = 9;
        }
        Frame { width: 10, height: 10, data, output: 1 }
    }

    fn output() -> OutputInfo {
        OutputInfo { idx: 1, left: 100, top: -50, width: 10, height: 10 }
    }

    #[test]
    fn only_a_change_inside_the_rectangle_counts() {
        let run = rect(102, -48, 4, 3);
        let same = |x, y| same_pixels(&frame(&[]), &frame(&[(x, y)]), &output(), &run);
        for (x, y) in [(102, -48), (105, -46), (103, -47)] {
            assert!(!same(x, y), "({x}, {y})");
        }
        for (x, y) in [(101, -48), (106, -48), (102, -49), (102, -45)] {
            assert!(same(x, y), "({x}, {y})");
        }
    }

    #[test]
    fn a_rectangle_that_sticks_out_is_compared_where_the_frame_is() {
        let all = rect(90, -60, 100, 100);
        assert!(same_pixels(&frame(&[]), &frame(&[]), &output(), &all));
        assert!(!same_pixels(&frame(&[]), &frame(&[(109, -41)]), &output(), &all));
        assert!(same_pixels(&frame(&[]), &frame(&[(109, -41)]), &output(), &rect(0, 0, 5, 5)));
    }

    #[test]
    fn frames_of_another_monitor_or_size_are_never_the_same() {
        let run = rect(102, -48, 4, 3);
        let other = Frame { output: 0, ..frame(&[]) };
        assert!(!same_pixels(&frame(&[]), &other, &output(), &run));
        let wide = Frame { width: 20, height: 5, ..frame(&[]) };
        assert!(!same_pixels(&frame(&[]), &wide, &output(), &run));
    }

    #[test]
    fn a_blinking_caret_is_no_change_and_a_moved_one_is() {
        let view = rect(100, -50, 10, 10);
        let caret = Some(rect(104, -48, 1, 3));
        let blink = frame(&[(104, -48), (104, -47), (104, -46)]);
        let changed = |now: &Frame, before, after| has_changed(&frame(&[]), now, &output(), &view, before, after);
        assert!(!changed(&blink, caret, caret));
        assert!(changed(&blink, None, None), "not known to be a caret");
        assert!(changed(&blink, None, caret), "it has just come here");
        assert!(changed(&blink, Some(rect(103, -48, 1, 3)), caret));
        // Beside it, on its rows, and above it.
        for at in [(103, -47), (105, -47), (104, -49), (104, -45)] {
            assert!(changed(&frame(&[at]), caret, caret), "{at:?}");
        }
        // Outside the view.
        let view = rect(100, -50, 5, 10);
        assert!(!has_changed(&frame(&[]), &frame(&[(105, -45)]), &output(), &view, None, None));
    }

    // ── The scene ────────────────────────────────────────────────────────────

    fn scene() -> TextScene {
        let glyph = PlacedGlyph { mask: 0, x: 1.5, y: 2.0 };
        let run = PlacedRun {
            rect: rect(102, -48, 4, 3),
            background: [255; 3],
            colour: [0; 3],
            glyphs: vec![glyph; 3],
            underline: None,
        };
        let mask = GlyphMask { width: 2, height: 1, data: vec![123, 45] };
        TextScene {
            id: 7,
            epoch: 3,
            output: 1,
            scale: 10.0,
            runs: vec![run],
            masks: vec![Arc::new(mask)],
            frame: Arc::new(frame(&[])),
        }
    }

    #[test]
    fn a_scene_is_drawn_only_for_its_epoch_monitor_and_size() {
        let scene = scene();
        assert!(scene.is_for(3, &frame(&[(100, -50)])));
        assert!(!scene.is_for(4, &frame(&[])));
        assert!(!scene.is_for(3, &Frame { output: 0, ..frame(&[]) }));
        assert!(!scene.is_for(3, &Frame { width: 20, height: 5, ..frame(&[]) }));
    }

    #[test]
    fn a_scene_prints_no_glyphs() {
        let scene = scene();
        let text = format!("{scene:?} {:?} {:?}", scene.runs, scene.masks);
        assert!(text.contains("3 glyphs") && text.contains("2x1") && !text.contains("123"), "{text}");
    }

    fn view() -> TextView {
        TextView {
            epoch: 1,
            output: output(),
            view: rect(100, -50, 10, 10),
            scale: 10.0,
            target: ScreenPoint { x: 105, y: -45 },
            caret: None,
        }
    }

    #[test]
    fn a_view_that_comes_back_wakes_the_sleeper() {
        let share = Arc::new(TextShare::default());
        // With no sleeper known, a view is only kept.
        share.set_view(Some(view()));
        share.set_view(None);
        let (woken, wakes) = std::sync::mpsc::channel();
        let (ready, is_ready) = std::sync::mpsc::channel();
        let sleeper = {
            let share = Arc::clone(&share);
            thread::spawn(move || {
                share.wake_me();
                ready.send(()).unwrap();
                while share.view().is_none() {
                    thread::park();
                }
                woken.send(()).unwrap();
            })
        };
        is_ready.recv().unwrap();
        assert!(wakes.recv_timeout(std::time::Duration::from_millis(50)).is_err(), "no view, no wake");
        share.set_view(Some(view()));
        wakes.recv_timeout(std::time::Duration::from_secs(10)).expect("a view wakes it");
        sleeper.join().unwrap();
    }

    #[test]
    fn each_slot_holds_the_newest() {
        let share = TextShare::default();
        assert!(share.view().is_none() && share.scene().is_none());
        let view = view();
        share.set_view(Some(view.clone()));
        assert_eq!(share.view(), Some(view));
        let new = Arc::new(scene());
        share.set_scene(Some(new.clone()));
        assert!(Arc::ptr_eq(&share.scene().unwrap(), &new));
        share.set_scene(None);
        share.set_view(None);
        assert!(share.view().is_none() && share.scene().is_none());
        assert_eq!(Arc::strong_count(&new), 1);
    }
}
