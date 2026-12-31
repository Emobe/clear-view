//! Whether a run of redrawn text is what the picture shows (ADR 0063, 0065, 0068, 0071). The run is
//! drawn at 1x by the caller and compared with the pixels of its rectangle; only a run that passes
//! every test is redrawn, else the picture stays. Pure: pixels in, a verdict out.
//!
//! 1. **Background**: the most common colour covers at least [`BACKGROUND_MIN`] of the rectangle.
//! 2. **Score**: how well the two go together (correlation), with the drawn run moved by up to a
//!    pixel each way; at least [`SCORE_MIN`]. For an underlined run a line is tried at every place
//!    it can have, as programs do not agree on it, and the best one counts from here on. One that
//!    goes better with the picture without any line fails: there is none to see.
//! 3. **Ink**: as much of it in the picture as in the drawn run, by [`INK`].
//! 4. **Parts**: the same for each small square of the run, so that one word that differs (selected,
//!    marked, covered) fails the line it stands in.

use std::ops::RangeInclusive;

use crate::{Frame, OutputInfo, ScreenRect, screen_text::TextRun};

/// The least part of the rectangle its most common colour covers (ADR 0063).
pub const BACKGROUND_MIN: f32 = 0.30;
/// The least correlation (ADR 0065).
pub const SCORE_MIN: f32 = 0.70;
/// The picture's ink for one of the drawn run's (ADR 0065).
pub const INK: RangeInclusive<f32> = 0.6..=1.6;
/// The most a square's mean ink may be off (ADR 0068).
pub const PART_INK_MAX: f32 = 0.20;
/// The most of a square's empty ground that may have another colour than the background (ADR 0068).
pub const PART_GROUND_MAX: f32 = 0.50;
/// How far a channel may be from the background's before a pixel has another colour.
const GROUND_NEAR: u8 = 12;
/// Drawn coverage under this, around a pixel too, is empty ground.
const GROUND_EMPTY: f32 = 0.02;
/// Ground is looked at only in a square that has at least one in this many pixels of it.
const GROUND_PART: usize = 5;
/// The least side of a square.
const PART_MIN: usize = 4;
/// How far under the baseline, and how thick, an underline is looked for, in letter sizes.
const LINE_BELOW: f32 = 0.3;
const LINE_THICK: f32 = 0.12;

/// How much of each pixel the letters cover, 0 to 1, row by row.
#[derive(Clone, PartialEq)]
pub struct Coverage {
    pub width: usize,
    pub height: usize,
    /// `width * height` values.
    pub values: Vec<f32>,
}

/// Never the values: they are a picture of the text.
impl std::fmt::Debug for Coverage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Coverage({}x{})", self.width, self.height)
    }
}

impl Coverage {
    fn row(&self, y: usize) -> &[f32] {
        &self.values[y * self.width..][..self.width]
    }

    /// The same moved by `shift`, with `line` across it; empty where nothing was drawn.
    fn moved(&self, (dx, dy): (i8, i8), line: Option<Line>) -> Coverage {
        let mut values = vec![0.0; self.values.len()];
        for (y, to) in values.chunks_exact_mut(self.width.max(1)).enumerate() {
            let Some(from) = y.checked_add_signed(-isize::from(dy)).filter(|y| *y < self.height) else { continue };
            let lined = line.is_some_and(|l| l.rows().contains(&from));
            let row = self.row(from);
            for (x, to) in to.iter_mut().enumerate() {
                if let Some(value) = x.checked_add_signed(-isize::from(dx)).and_then(|x| row.get(x)) {
                    *to = if lined { 1.0 } else { *value };
                }
            }
        }
        Coverage { values, ..*self }
    }
}

/// A run drawn at 1x, as big as its rectangle, without its underline.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub coverage: Coverage,
    /// The row the letters stand on, from the rectangle's top.
    pub baseline: i32,
    /// The letter size it was drawn at.
    pub size_px: f32,
    /// What was added after each character to reach the rectangle's width, in pixels.
    pub spread: f32,
}

/// A run's rectangle cut out of the picture: `width` x `height` colours (red, green, blue), row by
/// row.
#[derive(Clone, PartialEq)]
pub struct Cut {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 3]>,
}

/// Never the pixels: they are a picture of the text.
impl std::fmt::Debug for Cut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cut({}x{})", self.width, self.height)
    }
}

impl Cut {
    /// `rect` (screen pixels) out of a frame of `output`; `None` when some of it lies outside.
    pub fn of(frame: &Frame, output: &OutputInfo, rect: &ScreenRect) -> Option<Cut> {
        let from = |at: i32, start: i32| usize::try_from(i64::from(at) - i64::from(start)).ok();
        let (x, y) = (from(rect.left, output.left)?, from(rect.top, output.top)?);
        let (width, height) = (rect.width as usize, rect.height as usize);
        let (whole_width, whole_height) = (frame.width as usize, frame.height as usize);
        if width == 0 || height == 0 || x + width > whole_width || y + height > whole_height {
            return None;
        }
        let mut pixels = Vec::with_capacity(width * height);
        for row in y..y + height {
            let row = &frame.data.get((row * whole_width + x) * 4..)?.get(..width * 4)?;
            pixels.extend(row.as_chunks::<4>().0.iter().map(|[b, g, r, _]| [*r, *g, *b]));
        }
        Some(Cut { width, height, pixels })
    }

    /// The most common colour and how much of the rectangle it covers.
    pub fn background(&self) -> ([u8; 3], f32) {
        let mut sorted = self.pixels.clone();
        sorted.sort_unstable();
        let most = sorted.chunk_by(|a, b| a == b).max_by_key(|c| c.len());
        most.map_or(([0; 3], 0.0), |c| (c[0], c.len() as f32 / sorted.len() as f32))
    }

    /// How far each pixel lies from `background` towards `colour`; `None` when the two are the same.
    fn coverage(&self, background: [u8; 3], colour: [u8; 3]) -> Option<Coverage> {
        let from = background.map(f32::from);
        let way: [f32; 3] = std::array::from_fn(|i| f32::from(colour[i]) - from[i]);
        let length: f32 = way.iter().map(|v| v * v).sum();
        if length == 0.0 {
            return None;
        }
        let along = |p: &[u8; 3]| {
            let dot: f32 = (0..3).map(|i| (f32::from(p[i]) - from[i]) * way[i]).sum();
            (dot / length).clamp(0.0, 1.0)
        };
        Some(Coverage { width: self.width, height: self.height, values: self.pixels.iter().map(along).collect() })
    }
}

/// How a run that passed is drawn, in source pixels (ADR 0068): at the zoomed size from exactly
/// these values times the scale, so that what is drawn large is what was checked small.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// How far the picture lies from the drawn run, right and down. Not yet in `baseline`.
    pub shift: (i8, i8),
    /// The row the letters stand on, from the rectangle's top.
    pub baseline: i32,
    pub size_px: f32,
    /// What is added after each character.
    pub spread: f32,
    /// Where the underline starts under the baseline, and how thick it is.
    pub underline: Option<(u8, u8)>,
}

impl Fit {
    /// The underline of a run at `rect`, with the shift in it.
    pub fn underline_rect(&self, rect: &ScreenRect) -> Option<ScreenRect> {
        let (from, thick) = self.underline?;
        let line = ScreenRect {
            left: rect.left + i32::from(self.shift.0),
            top: rect.top + self.baseline + i32::from(from) + i32::from(self.shift.1),
            width: rect.width,
            height: thick.into(),
        };
        line.intersection(rect)
    }
}

/// What the small squares of a run say: the worst of each.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Parts {
    /// How far the mean ink of the picture and of the drawn run are apart.
    pub ink: f32,
    /// How much of the empty ground has another colour than the background.
    pub ground: f32,
}

/// What the check says about one run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict {
    /// How to draw it; `None` when it failed.
    pub fit: Option<Fit>,
    /// The most common colour, and how much of the rectangle it covers.
    pub background: [u8; 3],
    pub share: f32,
    /// The best correlation; `None` when it was not asked for: too little background, text in the
    /// background's own colour, or an underline the picture does not have.
    pub score: Option<f32>,
    /// The picture's ink for one of the drawn run's; `None` when that has none.
    pub ink: Option<f32>,
    /// `None` when the tests before had failed.
    pub parts: Option<Parts>,
}

/// ADR 0065's limits for the whole run. No score or no ink fails.
fn whole_passes(score: Option<f32>, ink: Option<f32>) -> bool {
    score.is_some_and(|s| s >= SCORE_MIN) && ink.is_some_and(|i| INK.contains(&i))
}

/// ADR 0068's limits for the worst of its squares.
fn parts_pass(parts: Parts) -> bool {
    parts.ink <= PART_INK_MAX && parts.ground <= PART_GROUND_MAX
}

/// Compares a run in `colour` with the picture. `underlined` is what the program says of it.
///
/// `drawn` must be as big as `cut`; one of another size fails.
pub fn check(cut: &Cut, colour: [u8; 3], drawn: &Drawn, underlined: bool) -> Verdict {
    let (background, share) = cut.background();
    let none = Verdict { fit: None, background, share, score: None, ink: None, parts: None };
    let letters = &drawn.coverage;
    let fits = |c: &Coverage| (c.width, c.height, c.values.len()) == (cut.width, cut.height, cut.pixels.len());
    if share < BACKGROUND_MIN || !fits(letters) {
        return none;
    }
    let Some(seen) = cut.coverage(background, colour) else { return none };
    let lines = if underlined { lines(drawn) } else { Vec::new() };
    let best = best(&seen, letters, &lines);
    if underlined && best.line.is_none() {
        return none;
    }

    let sum = |values: &[f32]| values.iter().map(|v| f64::from(*v)).sum::<f64>();
    let drawn_ink = sum(&letters.moved((0, 0), best.line).values);
    let ink = (drawn_ink > 0.0).then(|| (sum(&seen.values) / drawn_ink) as f32);
    let score = Some(best.score);
    let parts = whole_passes(score, ink).then(|| parts(cut, background, &seen, &letters.moved(best.shift, best.line)));
    let fit = parts.is_some_and(parts_pass).then_some(Fit {
        shift: best.shift,
        baseline: drawn.baseline,
        size_px: drawn.size_px,
        spread: drawn.spread,
        underline: best.line.map(|line| (line.below, line.thick)),
    });
    Verdict { fit, score, ink, parts, ..none }
}

/// The least characters of a run that is tried at other sizes (ADR 0071). Wrong words of this length
/// never passed the check (ADR 0065).
const OTHER_SIZES_CHARS: usize = 8;

/// [`check`] for `run`, whose letter size may have been rounded (ADR 0071): when `drawn` was compared
/// and refused, and the run is long enough, `others` gives it at the other sizes it may have
/// ([`rounded_sizes`](crate::screen_text::rounded_sizes)). They have the same limits; the best that
/// passes counts, and with none that does the first verdict.
pub fn check_run(cut: &Cut, run: &TextRun, drawn: &Drawn, others: impl FnOnce() -> Vec<Drawn>) -> Verdict {
    let first = check(cut, run.colour, drawn, run.underline);
    if first.fit.is_some() || first.score.is_none() || run.text.trim().chars().count() < OTHER_SIZES_CHARS {
        return first;
    }
    let passed = others().into_iter().map(|d| check(cut, run.colour, &d, run.underline)).filter(|v| v.fit.is_some());
    passed.max_by(|a, b| a.score.unwrap_or(0.0).total_cmp(&b.score.unwrap_or(0.0))).unwrap_or(first)
}

// ── The underline ────────────────────────────────────────────────────────────

/// A line across the whole run.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Line {
    baseline: usize,
    below: u8,
    thick: u8,
}

impl Line {
    fn rows(self) -> std::ops::Range<usize> {
        let from = self.baseline + usize::from(self.below);
        from..from + usize::from(self.thick)
    }
}

/// Every place an underline is tried at: whole pixels, from the baseline to 0.3 of the letter size
/// under it, 1 pixel to 0.12 of the size thick, both rounded up, inside the rectangle.
fn lines(drawn: &Drawn) -> Vec<Line> {
    let Ok(baseline) = usize::try_from(drawn.baseline) else { return Vec::new() };
    let most = |part: f32| (drawn.size_px * part).ceil().clamp(0.0, 255.0) as u8;
    let all = (0..=most(LINE_BELOW))
        .flat_map(|below| (1..=most(LINE_THICK)).map(move |thick| Line { baseline, below, thick }));
    all.filter(|line| line.rows().end <= drawn.coverage.height).collect()
}

// ── The score ────────────────────────────────────────────────────────────────

/// No move first, so that it wins a tie.
const MOVES: [i8; 3] = [0, -1, 1];

struct Best {
    score: f32,
    shift: (i8, i8),
    line: Option<Line>,
}

/// One row's sums for the correlation: of the drawn run, of its squares, and of its products with
/// the picture.
#[derive(Clone, Copy, Default)]
struct Row {
    drawn: f64,
    squares: f64,
    products: f64,
}

/// The place and the line, or none, that go best with the picture, by Pearson's correlation; 0 when
/// either is flat. The sums are kept by row, so that a line, which changes only a few rows, costs
/// next to nothing.
fn best(seen: &Coverage, drawn: &Coverage, lines: &[Line]) -> Best {
    let (width, height) = (seen.width, seen.height);
    let (mut a, mut aa) = (0.0, 0.0);
    for s in &seen.values {
        a += f64::from(*s);
        aa += f64::from(*s) * f64::from(*s);
    }
    // For each move sideways and each row of the picture: that row's part of the drawn run is the
    // columns both have.
    let columns = |dx: i8| {
        let off = usize::from(dx.unsigned_abs()).min(width);
        if dx > 0 { (off..width, 0..width - off) } else { (0..width - off, off..width) }
    };
    // A row under the line, for every row of the picture.
    let under = MOVES.map(|dx| {
        let (here, _) = columns(dx);
        let n = here.len() as f64;
        let row = |y| seen.row(y)[here.clone()].iter().map(|s| f64::from(*s)).sum();
        (0..height).map(|y| Row { drawn: n, squares: n, products: row(y) }).collect::<Vec<_>>()
    });
    let row_there = |y: usize, dy: i8| y.checked_add_signed(-isize::from(dy)).filter(|y| *y < height);
    let mut moves = Vec::with_capacity(9);
    for dy in MOVES {
        for (i, dx) in MOVES.into_iter().enumerate() {
            let (here, there) = columns(dx);
            let row = |y: usize| {
                let mut row = Row::default();
                if let Some(from) = row_there(y, dy) {
                    for (s, d) in seen.row(y)[here.clone()].iter().zip(&drawn.row(from)[there.clone()]) {
                        let (s, d) = (f64::from(*s), f64::from(*d));
                        row.drawn += d;
                        row.squares += d * d;
                        row.products += s * d;
                    }
                }
                row
            };
            moves.push(((dx, dy), &under[i], (0..height).map(row).collect::<Vec<_>>()));
        }
    }

    let n = (width * height) as f64;
    let mut best = Best { score: f32::MIN, shift: (0, 0), line: None };
    // No line first, so that it wins a tie too.
    for line in std::iter::once(None).chain(lines.iter().copied().map(Some)) {
        for (shift, under, rows) in &moves {
            let (mut b, mut bb, mut ab) = (0.0, 0.0, 0.0);
            for y in 0..height {
                let lined = line.is_some_and(|l| row_there(y, shift.1).is_some_and(|y| l.rows().contains(&y)));
                let row = if lined { under[y] } else { rows[y] };
                b += row.drawn;
                bb += row.squares;
                ab += row.products;
            }
            let spread = (n * aa - a * a) * (n * bb - b * b);
            let score = if spread <= 1e-9 { 0.0 } else { ((n * ab - a * b) / spread.sqrt()) as f32 };
            if score > best.score {
                best = Best { score, shift: *shift, line };
            }
        }
    }
    best
}

// ── The parts ────────────────────────────────────────────────────────────────

/// The worst squares of a run. They are half its height wide, at least [`PART_MIN`], side by side;
/// the last in a row or a column is moved back inside. `drawn` is the run where it matched best.
fn parts(cut: &Cut, background: [u8; 3], seen: &Coverage, drawn: &Coverage) -> Parts {
    let (width, height) = (cut.width, cut.height);
    let empty = ground(drawn);
    let side = (height / 2).max(PART_MIN);
    let starts = |size: usize| (0..size).step_by(side).map(move |at| at.min(size.saturating_sub(side)));
    let mut worst = Parts::default();
    for top in starts(height) {
        for left in starts(width) {
            let (mut inks, mut pixels, mut ground, mut other) = ((0.0, 0.0), 0usize, 0usize, 0usize);
            for y in top..(top + side).min(height) {
                for x in left..(left + side).min(width) {
                    let at = y * width + x;
                    inks.0 += seen.values[at];
                    inks.1 += drawn.values[at];
                    pixels += 1;
                    if empty[at] {
                        ground += 1;
                        let far = |i: usize| cut.pixels[at][i].abs_diff(background[i]) > GROUND_NEAR;
                        other += usize::from((0..3).any(far));
                    }
                }
            }
            worst.ink = worst.ink.max((inks.0 - inks.1).abs() / pixels as f32);
            if ground * GROUND_PART >= pixels {
                worst.ground = worst.ground.max(other as f32 / ground as f32);
            }
        }
    }
    worst
}

/// Which pixels have no letter in them or in the eight around them.
fn ground(drawn: &Coverage) -> Vec<bool> {
    let (width, height) = (drawn.width, drawn.height);
    // Along the rows first, then along the columns.
    let inked = |at: usize| drawn.values[at] >= GROUND_EMPTY;
    let near = |at: usize, last: usize| at.saturating_sub(1)..=(at + 1).min(last);
    let mut rows = Vec::with_capacity(drawn.values.len());
    for y in 0..height {
        rows.extend((0..width).map(|x| near(x, width - 1).any(|x| inked(y * width + x))));
    }
    (0..width * height).map(|at| !near(at / width, height - 1).any(|y| rows[y * width + at % width])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 3] = [0; 3];
    const WHITE: [u8; 3] = [255; 3];
    /// Three words of letters, on a baseline at row 16.
    const W: usize = 96;
    const H: usize = 22;
    const BASELINE: usize = 16;

    /// Something like letters: uprights at uneven distances, and a few crossbars.
    fn letters(dx: isize) -> Coverage {
        let on = |x: isize, y: isize| {
            let x = x - dx;
            let upright = [2, 7, 11, 16, 20, 25, 35, 39, 44, 48, 53, 64, 68, 73, 78, 82, 87, 91]
                .iter()
                .any(|from| (*from..from + 2).contains(&x) && (4..16).contains(&y));
            let bar = ((2..9).contains(&x) && y == 9)
                || ((16..22).contains(&x) && y == 4)
                || ((39..46).contains(&x) && y == 15)
                || ((73..80).contains(&x) && y == 9)
                || ((82..89).contains(&x) && y == 4);
            f32::from(u8::from(upright || bar))
        };
        coverage(|x, y| on(x as isize, y as isize))
    }

    fn coverage(value: impl Fn(usize, usize) -> f32) -> Coverage {
        Coverage { width: W, height: H, values: (0..H * W).map(|i| value(i % W, i / W)).collect() }
    }

    fn drawn(coverage: Coverage) -> Drawn {
        Drawn { coverage, baseline: BASELINE as i32, size_px: 16.0, spread: 0.25 }
    }

    /// `of` in `colour` on `background`.
    fn picture(of: &Coverage, colour: [u8; 3], background: [u8; 3]) -> Cut {
        let mix = |c: f32| std::array::from_fn(|i| (f32::from(background[i]) * (1.0 - c) + f32::from(colour[i]) * c) as u8);
        Cut { width: of.width, height: of.height, pixels: of.values.iter().map(|c| mix(*c)).collect() }
    }

    fn black_on_white(of: &Coverage) -> Cut {
        picture(of, BLACK, WHITE)
    }

    /// The letters against a picture of black text on white.
    fn go(cut: &Cut) -> Verdict {
        check(cut, BLACK, &drawn(letters(0)), false)
    }

    /// The columns of the second word.
    fn second_word(x: usize) -> bool {
        (33..58).contains(&x)
    }

    /// `cut` with `change` made to the pixels `there` says.
    fn changed(mut cut: Cut, there: impl Fn(usize, usize) -> bool, change: impl Fn([u8; 3]) -> [u8; 3]) -> Cut {
        for (i, p) in cut.pixels.iter_mut().enumerate() {
            if there(i % W, i / W) {
                *p = change(*p);
            }
        }
        cut
    }

    // ── Other sizes ──────────────────────────────────────────────────────────

    fn run_of(text: &str) -> TextRun {
        use crate::screen_text::Look;
        let look = Look { font: Some("Made".into()), points: Some(12.0), colour: Some(BLACK), ..Look::default() };
        TextRun::new(text, ScreenRect { left: 0, top: 0, width: W as u32, height: H as u32 }, &look).unwrap()
    }

    #[test]
    fn a_refused_run_is_tried_at_other_sizes_and_the_best_counts() {
        let cut = black_on_white(&letters(0));
        let sized = |dx, size_px| Drawn { size_px, spread: 0.0, ..drawn(letters(dx)) };
        // Three pixels off is refused, one is let through, none is the best.
        let others = || vec![sized(3, 16.1), sized(1, 16.2), sized(0, 16.3), sized(-3, 16.4)];
        let fit = check_run(&cut, &run_of("made up words"), &sized(3, 16.0), others).fit.unwrap();
        assert_eq!((fit.size_px, fit.shift, fit.spread), (16.3, (0, 0), 0.0));
        // None passes: what was said of the first.
        let first = check(&cut, BLACK, &sized(3, 16.0), false);
        assert!(first.fit.is_none() && first.score.is_some());
        assert_eq!(check_run(&cut, &run_of("made up words"), &sized(3, 16.0), || vec![sized(-3, 16.4)]), first);
    }

    #[test]
    fn other_sizes_are_only_for_a_longer_run_that_was_compared_and_refused() {
        let never = || -> Vec<Drawn> { panic!("asked for other sizes") };
        let cut = black_on_white(&letters(0));
        // It passed.
        assert!(check_run(&cut, &run_of("made up words"), &drawn(letters(0)), never).fit.is_some());
        // Seven characters; the spaces around them do not count.
        assert!(check_run(&cut, &run_of(" made up "), &drawn(letters(3)), never).fit.is_none());
        // Nothing to compare: one colour only.
        let blank = black_on_white(&coverage(|_, _| 0.0));
        let blank = Cut { pixels: blank.pixels.iter().enumerate().map(|(i, _)| [(i % 7 * 30) as u8; 3]).collect(), ..blank };
        assert_eq!(check_run(&blank, &run_of("made up words"), &drawn(letters(3)), never).score, None);
        // Eight are enough.
        let asked = std::cell::Cell::new(false);
        check_run(&cut, &run_of("made ups"), &drawn(letters(3)), || {
            asked.set(true);
            Vec::new()
        });
        assert!(asked.get());
    }

    // ── The whole run ────────────────────────────────────────────────────────

    #[test]
    fn matching_run_passes() {
        let verdict = go(&black_on_white(&letters(0)));
        let fit = Fit { shift: (0, 0), baseline: 16, size_px: 16.0, spread: 0.25, underline: None };
        assert_eq!(verdict.fit, Some(fit), "{verdict:?}");
        assert!(verdict.score.unwrap() > 0.99 && verdict.background == WHITE, "{verdict:?}");
        assert_eq!(verdict.parts, Some(Parts::default()));
    }

    #[test]
    fn white_on_dark_passes() {
        // On a dark page, and all of a line selected: the reported colour is the text's own, the
        // background the selection's.
        for dark in [[30, 32, 40], [0, 120, 215]] {
            let verdict = check(&picture(&letters(0), WHITE, dark), WHITE, &drawn(letters(0)), false);
            assert!(verdict.fit.is_some() && verdict.background == dark, "{verdict:?}");
        }
    }

    #[test]
    fn covered_run_fails() {
        // A plain banner over it, and a banner with other text on it.
        let plain = Cut { width: W, height: H, pixels: vec![[40, 40, 40]; W * H] };
        assert_eq!(go(&plain).fit, None);
        let mut mirrored = letters(0);
        mirrored.values.reverse();
        assert_eq!(go(&black_on_white(&mirrored)).fit, None);
    }

    #[test]
    fn one_px_off_passes_with_correction() {
        for by in [-1, 1] {
            let fit = go(&black_on_white(&letters(by))).fit;
            assert_eq!(fit.map(|f| f.shift), Some((by as i8, 0)));
        }
        let mut down = letters(0);
        down.values.rotate_right(W);
        assert_eq!(go(&black_on_white(&down)).fit.map(|f| f.shift), Some((0, 1)));
    }

    #[test]
    fn three_px_off_fails() {
        for by in [-3, 3] {
            let verdict = go(&black_on_white(&letters(by)));
            assert!(verdict.fit.is_none() && verdict.score.unwrap() < SCORE_MIN, "{verdict:?}");
        }
    }

    #[test]
    fn run_over_photo_fails() {
        // Every pixel another colour: no background to tell the letters from.
        let pixels = (0..W * H).map(|i| [(i % 251) as u8, (i % 83) as u8, (i % 17) as u8]).collect();
        let verdict = go(&Cut { width: W, height: H, pixels });
        assert!(verdict.fit.is_none() && verdict.score.is_none(), "{verdict:?}");
    }

    #[test]
    fn text_in_the_background_colour_fails() {
        let plain = Cut { width: W, height: H, pixels: vec![WHITE; W * H] };
        let verdict = check(&plain, WHITE, &drawn(letters(0)), false);
        assert_eq!((verdict.fit, verdict.score), (None, None));
    }

    #[test]
    fn background_limit() {
        // One colour for some of the pixels, the rest all different.
        let with = |plain: usize| {
            let pixels = (0..1000).map(|i| if i < plain { WHITE } else { [(i / 250) as u8, (i % 250) as u8, 7] });
            let cut = Cut { width: 100, height: 10, pixels: pixels.collect() };
            check(&cut, BLACK, &drawn(Coverage { width: 100, height: 10, values: vec![0.5; 1000] }), false)
        };
        assert!(with(299).score.is_none());
        assert!(with(301).score.is_some());
    }

    #[test]
    fn score_and_ink_limits() {
        for (score, ink, pass) in [
            (Some(0.701), Some(1.0), true),
            (Some(0.699), Some(1.0), false),
            (None, Some(1.0), false),
            (Some(1.0), Some(0.59), false),
            (Some(1.0), Some(0.61), true),
            (Some(1.0), Some(1.59), true),
            (Some(1.0), Some(1.61), false),
            (Some(1.0), None, false),
        ] {
            assert_eq!(whole_passes(score, ink), pass, "{score:?} {ink:?}");
        }
    }

    #[test]
    fn quarter_of_the_ink_fails() {
        // The same letters a quarter as strong: the shape matches, the ink does not.
        let mut faint = letters(0);
        faint.values.iter_mut().for_each(|v| *v *= 0.25);
        let verdict = go(&black_on_white(&faint));
        assert!(verdict.score.unwrap() > 0.95 && verdict.ink.unwrap() < 0.3, "{verdict:?}");
        assert!(verdict.fit.is_none());
    }

    #[test]
    fn no_ink_fails() {
        let verdict = check(&black_on_white(&letters(0)), BLACK, &drawn(coverage(|_, _| 0.0)), false);
        assert!(verdict.fit.is_none() && verdict.ink.is_none(), "{verdict:?}");
    }

    #[test]
    fn a_run_of_another_size_fails() {
        let mut other = letters(0);
        other.width = W / 2;
        other.values.truncate(W / 2 * H);
        assert_eq!(check(&black_on_white(&letters(0)), BLACK, &drawn(other), false).fit, None);
        let nothing = Coverage { width: 0, height: 0, values: vec![] };
        let cut = Cut { width: 0, height: 0, pixels: vec![] };
        assert_eq!(check(&cut, BLACK, &drawn(nothing), true).fit, None);
    }

    // ── Its parts ────────────────────────────────────────────────────────────

    /// The run passes the tests of the whole and fails one of its parts.
    fn only_parts_fail(verdict: Verdict) -> Parts {
        assert!(whole_passes(verdict.score, verdict.ink), "the whole must pass: {verdict:?}");
        assert!(verdict.fit.is_none(), "{verdict:?}");
        verdict.parts.unwrap()
    }

    #[test]
    fn one_word_on_another_ground_fails() {
        // A mark that leaves the letters as they are.
        let marked = changed(black_on_white(&letters(0)), |x, _| second_word(x), |p| if p == WHITE { [205, 205, 0] } else { p });
        let parts = only_parts_fail(go(&marked));
        assert!(parts.ground > 0.9, "{parts:?}");
    }

    #[test]
    fn a_pale_mark_fails() {
        // 20 off in one channel: next to no ink, and all of the ground.
        let pale = changed(black_on_white(&letters(0)), |x, _| second_word(x), |p| if p == WHITE { [255, 255, 235] } else { p });
        let parts = only_parts_fail(go(&pale));
        assert!(parts.ink < 0.05 && parts.ground > 0.9, "{parts:?}");
        // 12 off is still the background.
        let near = changed(black_on_white(&letters(0)), |x, _| second_word(x), |p| if p == WHITE { [255, 255, 243] } else { p });
        assert!(go(&near).fit.is_some());
    }

    #[test]
    fn a_covered_end_and_a_covered_lower_half_fail() {
        let whole = black_on_white(&letters(0));
        let end = changed(whole.clone(), |x, _| x >= 78, |_| WHITE);
        let parts = only_parts_fail(go(&end));
        assert!(parts.ink > PART_INK_MAX && parts.ground == 0.0, "{parts:?}");
        // Of all three words this would fail the whole run's ink already.
        let lower = changed(whole, |x, y| y >= 11 && x < 60, |_| WHITE);
        let parts = only_parts_fail(go(&lower));
        assert!(parts.ink > PART_INK_MAX && parts.ground == 0.0, "{parts:?}");
    }

    #[test]
    fn part_limits() {
        for (ink, ground, pass) in [(0.199, 0.0, true), (0.201, 0.0, false), (0.0, 0.499, true), (0.0, 0.501, false)] {
            assert_eq!(parts_pass(Parts { ink, ground }), pass, "{ink} {ground}");
        }
    }

    /// A picture of nothing but ground, 40x20, so squares of 10x10, `other` pixels of the first
    /// one in another colour.
    fn ground_with(other: usize, drawn: &Coverage) -> Parts {
        let mut cut = Cut { width: 40, height: 20, pixels: vec![WHITE; 800] };
        (0..other).for_each(|i| cut.pixels[i / 10 * 40 + i % 10] = [255, 255, 200]);
        parts(&cut, WHITE, &Coverage { width: 40, height: 20, values: vec![0.0; 800] }, drawn)
    }

    #[test]
    fn a_squares_ground_is_counted_by_its_own_pixels() {
        let nothing = Coverage { width: 40, height: 20, values: vec![0.0; 800] };
        assert_eq!(ground_with(49, &nothing), Parts { ink: 0.0, ground: 0.49 });
        assert_eq!(ground_with(51, &nothing), Parts { ink: 0.0, ground: 0.51 });
        // Letters over the first square's last 7 rows and the row next to them: 2 of its 10 rows
        // are ground, which is just enough. One row more, and it is not looked at.
        let letters = |from: usize, ink: f32| {
            let on = |i: usize| i % 40 < 11 && (from..11).contains(&(i / 40));
            Coverage { width: 40, height: 20, values: (0..800).map(|i| if on(i) { ink } else { 0.0 }).collect() }
        };
        assert_eq!(ground_with(20, &letters(3, 0.05)).ground, 1.0);
        assert_eq!(ground_with(20, &letters(2, 0.05)).ground, 0.0);
        // Hardly any ink still counts as ground.
        assert_eq!(ground_with(100, &letters(0, 0.019)).ground, 1.0);
        assert_eq!(ground_with(100, &letters(0, 0.021)).ground, 0.0);
    }

    #[test]
    fn the_last_squares_are_moved_back_inside() {
        // 25x20: columns at 0, 10 and 15. The last five columns are half of the last square.
        let cut = Cut { width: 25, height: 20, pixels: vec![WHITE; 500] };
        let of = |values: Vec<f32>| Coverage { width: 25, height: 20, values };
        let end = of((0..500).map(|i| f32::from(u8::from(i % 25 >= 20))).collect());
        assert_eq!(parts(&cut, WHITE, &of(vec![0.0; 500]), &end).ink, 0.5);
    }

    #[test]
    fn a_run_smaller_than_one_square_is_checked() {
        // 3x3, under the least side: one square of nine pixels.
        let stroke = |i: usize| f32::from(u8::from(i % 3 == 1));
        let small = Coverage { width: 3, height: 3, values: (0..9).map(stroke).collect() };
        let run = Drawn { coverage: small.clone(), baseline: 2, size_px: 4.0, spread: 0.0 };
        assert!(check(&black_on_white(&small), BLACK, &run, false).fit.is_some());
        // One narrower than a square, "l", and the same with its lower third covered.
        let on = |i: usize| f32::from(u8::from(i % 3 >= 1 && (4..16).contains(&(i / 3))));
        let thin = Coverage { width: 3, height: 22, values: (0..66).map(on).collect() };
        assert!(check(&black_on_white(&thin), BLACK, &drawn(thin.clone()), false).fit.is_some());
        let covered = Coverage { values: (0..66).map(|i| if i / 3 < 12 { on(i) } else { 0.0 }).collect(), ..thin };
        assert_eq!(check(&black_on_white(&covered), BLACK, &drawn(thin), false).fit, None);
    }

    // ── Lines ────────────────────────────────────────────────────────────────

    /// The letters with a line across rows `from` to `to`.
    fn lined(from: usize, to: usize) -> Coverage {
        let letters = letters(0);
        coverage(|x, y| if (from..to).contains(&y) { 1.0 } else { letters.values[y * W + x] })
    }

    #[test]
    fn an_underline_is_drawn_where_the_picture_has_it() {
        for (below, thick) in [(0, 1), (2, 1), (2, 2), (4, 2), (5, 1)] {
            let from = BASELINE + below;
            let cut = black_on_white(&lined(from, from + thick));
            let verdict = check(&cut, BLACK, &drawn(letters(0)), true);
            assert_eq!(verdict.fit.and_then(|f| f.underline), Some((below as u8, thick as u8)), "{verdict:?}");
            assert!(verdict.score.unwrap() > 0.99);
        }
    }

    #[test]
    fn an_underline_the_picture_does_not_have_fails() {
        // A page may say it for one that is not to be seen. A thin line at the letters' feet would
        // still pass every limit.
        let verdict = check(&black_on_white(&letters(0)), BLACK, &drawn(letters(0)), true);
        assert_eq!((verdict.fit, verdict.score), (None, None));
    }

    #[test]
    fn an_underline_with_no_room_fails() {
        let cut = black_on_white(&letters(0));
        for baseline in [H as i32, -1] {
            let run = Drawn { baseline, ..drawn(letters(0)) };
            assert_eq!(check(&cut, BLACK, &run, true).score, None);
        }
    }

    #[test]
    fn an_underline_is_looked_for_near_the_baseline_only() {
        // 16 px letters: at most 5 px under the baseline and 2 px thick; the rectangle ends 6 under.
        let tried = lines(&drawn(letters(0)));
        assert_eq!(tried.len(), 6 + 5);
        assert!(tried.iter().all(|l| l.rows().start >= 16 && l.rows().end <= H && l.thick <= 2));
    }

    #[test]
    fn the_underline_moves_with_the_run() {
        let mut down = lined(18, 19);
        down.values.rotate_right(W);
        let run = drawn(letters(0));
        let fit = check(&black_on_white(&down), BLACK, &run, true).fit.unwrap();
        let rect = ScreenRect { left: 100, top: 200, width: W as u32, height: H as u32 };
        let line = fit.underline_rect(&rect).unwrap();
        // Letters and line one lower, or the line alone: either way it is on the picture's row.
        assert_eq!((line.left, line.top, line.width, line.height), (100, 219, W as u32, 1));
        assert_eq!(Fit { underline: None, ..fit }.underline_rect(&rect), None);
        let right = Fit { shift: (1, 0), ..fit };
        assert_eq!(right.underline_rect(&rect).unwrap().width, W as u32 - 1, "cut to the run");
    }

    // ── The picture ──────────────────────────────────────────────────────────

    #[test]
    fn a_rectangle_is_cut_out_of_its_monitors_frame() {
        let data = (0..4 * 3).flat_map(|i| [i, 100 + i, 200 + i, 255]).collect();
        let frame = Frame { width: 4, height: 3, data, output: 1 };
        // A monitor left of the primary one.
        let output = OutputInfo { idx: 1, left: -4, top: 10, width: 4, height: 3 };
        let at = |left, top, width, height| Cut::of(&frame, &output, &ScreenRect { left, top, width, height });
        let cut = at(-3, 11, 2, 2).unwrap();
        assert_eq!((cut.width, cut.height), (2, 2));
        // Red, green, blue; the pixels 5, 6, 9 and 10.
        assert_eq!(cut.pixels, [[205, 105, 5], [206, 106, 6], [209, 109, 9], [210, 110, 10]]);
        assert!(at(-4, 10, 4, 3).is_some());
        for (left, top, width, height) in [(-5, 10, 2, 2), (-3, 9, 2, 2), (-3, 11, 4, 1), (-3, 11, 2, 3), (-3, 11, 0, 2)] {
            assert_eq!(at(left, top, width, height), None, "({left}, {top}) {width}x{height}");
        }
    }

    #[test]
    fn pictures_of_text_are_not_printed() {
        let run = drawn(letters(0));
        let text = format!("{run:?} {:?}", black_on_white(&run.coverage));
        assert!(text.contains("Coverage(96x22)") && text.contains("Cut(96x22)") && text.len() < 200, "{text}");
    }
}
