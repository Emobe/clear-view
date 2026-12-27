//! The rules of redrawn text (ADR 0061, 0063) that `text_probe` measures with: no Windows calls,
//! so all of it is unit-tested. Roadmap 14.2 moves what is kept to cv-core.

use cv_core::ScreenRect;

/// ADR 0063's starting values.
pub const BACKGROUND_MIN: f32 = 0.30;
pub const SCORE_NAMED: f32 = 0.60;
pub const SCORE_SIMILAR: f32 = 0.40;
/// How many pixels each side the similar font's check blurs.
pub const BLUR: usize = 3;
/// ADR 0062: the most a run's width may be off and still be spread between its letters.
pub const SPREAD_MAX: f32 = 0.15;

/// Every element from the one at the point up to the Text element, it included, must say
/// `IsPassword` false. "Can't tell" counts as a password, and so does an empty path.
pub fn may_read(passwords: &[Option<bool>]) -> bool {
    !passwords.is_empty() && passwords.iter().all(|p| *p == Some(false))
}

/// A font size in pixels at 100% from the reported points, which browsers round to half a point:
/// the whole pixel size when it rounds to the same half point.
pub fn size_px(points: f32) -> f32 {
    let half = |v: f32| (v * 2.0).round() / 2.0;
    let px = points * 96.0 / 72.0;
    let whole = px.round();
    if half(whole * 72.0 / 96.0) == half(points) { whole } else { px }
}

/// The view with half a view more on every side: what is read first.
pub fn with_margin(view: ScreenRect) -> ScreenRect {
    ScreenRect {
        left: view.left - (view.width / 2) as i32,
        top: view.top - (view.height / 2) as i32,
        width: view.width * 2,
        height: view.height * 2,
    }
}

pub fn intersects(a: &ScreenRect, b: &ScreenRect) -> bool {
    let end = |at: i32, size: u32| i64::from(at) + i64::from(size);
    i64::from(a.left) < end(b.left, b.width)
        && i64::from(b.left) < end(a.left, a.width)
        && i64::from(a.top) < end(b.top, b.height)
        && i64::from(b.top) < end(a.top, a.height)
}

/// The order the lines are read in, as indexes: those in `first` as they come, then the rest.
/// Also how many are in `first`.
pub fn read_order(lines: &[Vec<ScreenRect>], first: &ScreenRect) -> (Vec<usize>, usize) {
    let (mut order, rest): (Vec<usize>, Vec<usize>) =
        (0..lines.len()).partition(|&i| lines[i].iter().any(|r| intersects(r, first)));
    let count = order.len();
    order.extend(rest);
    (order, count)
}

/// One rectangle for a run whose rectangles lie side by side on one row; `None` when they lie on
/// several rows or with a gap wider than the row is high.
pub fn joined(rects: &[ScreenRect]) -> Option<ScreenRect> {
    let mut rects = rects.to_vec();
    rects.sort_by_key(|r| r.left);
    let mut all = *rects.first()?;
    for r in &rects[1..] {
        let (right, bottom) = (all.left + all.width as i32, all.top + all.height as i32);
        let r_bottom = r.top + r.height as i32;
        let overlap = bottom.min(r_bottom) - all.top.max(r.top);
        if overlap * 2 < all.height.min(r.height) as i32 || r.left - right > all.height as i32 {
            return None;
        }
        let (top, bottom) = (all.top.min(r.top), bottom.max(r_bottom));
        all.width = (right.max(r.left + r.width as i32) - all.left) as u32;
        (all.top, all.height) = (top, (bottom - top) as u32);
    }
    Some(all)
}

/// Icon fonts put their pictures here; such a run is never replaced. The object character stands
/// for a picture in the text.
pub fn has_icon(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{10FFFD}' | '\u{FFFC}')
    })
}

/// How a run of natural width `drawn` gets to the width of its rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    /// The page's own font: the difference is spread between the letters.
    Spread,
    /// The size is off by the display scale: draw it again at the size times the scale.
    Rescale,
    /// A similar font: the picture of the run is stretched or squeezed.
    Stretch,
    /// Left out.
    No,
}

pub fn fit(drawn: f32, wanted: f32, scale: f32, similar: bool) -> Fit {
    if drawn <= 0.0 || wanted <= 0.0 {
        return Fit::No;
    }
    let ratio = wanted / drawn;
    if scale != 1.0 && (ratio / scale - 1.0).abs() < (ratio - 1.0).abs() {
        Fit::Rescale
    } else if similar && (0.7..=1.4).contains(&ratio) {
        Fit::Stretch
    } else if !similar && (ratio - 1.0).abs() <= SPREAD_MAX {
        Fit::Spread
    } else {
        Fit::No
    }
}

/// How much of each pixel a letter covers, 0 to 1, row by row.
#[derive(Clone)]
pub struct Coverage {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

impl Coverage {
    /// The same picture `width` pixels wide.
    pub fn stretched(&self, width: usize) -> Coverage {
        let mut values = Vec::with_capacity(width * self.height);
        for row in self.values.chunks_exact(self.width.max(1)) {
            for x in 0..width {
                let at = (x as f32 + 0.5) * self.width as f32 / width as f32 - 0.5;
                let low = at.floor().max(0.0) as usize;
                let part = (at - low as f32).max(0.0);
                let high = (low + 1).min(self.width - 1);
                values.push(row[low] * (1.0 - part) + row[high] * part);
            }
        }
        Coverage { width, height: self.height, values }
    }

    /// The mean of the pixels up to `radius` away, outside counting as empty.
    fn blurred(&self, radius: usize) -> Coverage {
        let (w, h, r) = (self.width as isize, self.height as isize, radius as isize);
        let area = ((2 * radius + 1) as f32).powi(2);
        let mut values = Vec::with_capacity(self.values.len());
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0.0;
                for yy in (y - r).max(0)..=(y + r).min(h - 1) {
                    let row = (yy * w) as usize;
                    sum += self.values[row + (x - r).max(0) as usize..=row + (x + r).min(w - 1) as usize]
                        .iter()
                        .sum::<f32>();
                }
                values.push(sum / area);
            }
        }
        Coverage { values, ..*self }
    }

    fn at(&self, x: isize, y: isize) -> f32 {
        if x < 0 || y < 0 || x >= self.width as isize || y >= self.height as isize {
            return 0.0;
        }
        self.values[y as usize * self.width + x as usize]
    }
}

/// A run's rectangle cut out of the picture: `width` x `height` colours, row by row.
pub struct Cut {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 3]>,
}

impl Cut {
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

/// What the check says about one run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict {
    pub pass: bool,
    /// How much of the rectangle the background colour covers.
    pub background: f32,
    /// The best correlation; `None` when it was not asked for: too little background, or text in
    /// the background's own colour.
    pub score: Option<f32>,
    /// How far the drawn run was moved for the best one.
    pub shift: (isize, isize),
}

/// ADR 0063's check of one run: `drawn` is the run at 1x, as big as the rectangle `cut` is of.
pub fn check(cut: &Cut, colour: [u8; 3], drawn: &Coverage, similar: bool) -> Verdict {
    let (background, share) = cut.background();
    let none = Verdict { pass: false, background: share, score: None, shift: (0, 0) };
    if share < BACKGROUND_MIN {
        return none;
    }
    let Some(seen) = cut.coverage(background, colour) else { return none };
    let blurred = similar.then(|| (seen.blurred(BLUR), drawn.blurred(BLUR)));
    let (seen, drawn) = blurred.as_ref().map_or((&seen, drawn), |(s, d)| (s, d));

    let mut best = (f32::MIN, (0, 0));
    // No move first, so that it wins a tie.
    for dy in [0, -1, 1] {
        for dx in [0, -1, 1] {
            let score = correlation(seen, drawn, dx, dy);
            if score > best.0 {
                best = (score, (dx, dy));
            }
        }
    }
    let wanted = if similar { SCORE_SIMILAR } else { SCORE_NAMED };
    Verdict { pass: best.0 >= wanted, background: share, score: Some(best.0), shift: best.1 }
}

/// Pearson's correlation with `drawn` moved by `dx`, `dy`; 0 when either is flat.
fn correlation(seen: &Coverage, drawn: &Coverage, dx: isize, dy: isize) -> f32 {
    let n = seen.values.len() as f64;
    let (mut a, mut b, mut aa, mut bb, mut ab) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for y in 0..seen.height as isize {
        for x in 0..seen.width as isize {
            let (s, d) = (f64::from(seen.at(x, y)), f64::from(drawn.at(x - dx, y - dy)));
            a += s;
            b += d;
            aa += s * s;
            bb += d * d;
            ab += s * d;
        }
    }
    let spread = (n * aa - a * a) * (n * bb - b * b);
    if spread <= 1e-9 { 0.0 } else { ((n * ab - a * b) / spread.sqrt()) as f32 }
}

/// The middle value; the higher of the two for an even count. `None` for no values.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 3] = [0; 3];
    const WHITE: [u8; 3] = [255; 3];
    const W: usize = 48;
    const H: usize = 16;

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    /// Something like letters: uprights at uneven distances, and a few crossbars.
    fn letters(dx: isize) -> Coverage {
        let on = |x: isize, y: isize| {
            let x = x - dx;
            let upright = [4, 9, 15, 18, 27, 33, 41].contains(&x) && (3..13).contains(&y);
            let bar = ((4..9).contains(&x) && y == 7) || ((18..27).contains(&x) && y == 3) || ((33..41).contains(&x) && y == 12);
            f32::from(u8::from(upright || bar))
        };
        let values = (0..H * W).map(|i| on((i % W) as isize, (i / W) as isize)).collect();
        Coverage { width: W, height: H, values }
    }

    fn picture(of: &Coverage, colour: [u8; 3], background: [u8; 3]) -> Cut {
        let mix = |c: f32| std::array::from_fn(|i| (f32::from(background[i]) * (1.0 - c) + f32::from(colour[i]) * c) as u8);
        Cut { width: of.width, height: of.height, pixels: of.values.iter().map(|c| mix(*c)).collect() }
    }

    #[test]
    fn matching_run_passes() {
        let verdict = check(&picture(&letters(0), BLACK, WHITE), BLACK, &letters(0), false);
        assert!(verdict.pass && verdict.score.unwrap() > 0.99, "{verdict:?}");
        assert_eq!(verdict.shift, (0, 0));
    }

    #[test]
    fn white_on_dark_passes() {
        let dark = [30, 32, 40];
        assert!(check(&picture(&letters(0), WHITE, dark), WHITE, &letters(0), false).pass);
        // Selected text: the reported colour is the text's own, the background the selection's.
        assert!(check(&picture(&letters(0), WHITE, [0, 120, 215]), WHITE, &letters(0), false).pass);
    }

    #[test]
    fn covered_run_fails() {
        // A plain banner over it, and a banner with other text on it.
        let plain = Cut { width: W, height: H, pixels: vec![[40, 40, 40]; W * H] };
        let mut mirrored = letters(0);
        mirrored.values.reverse();
        for similar in [false, true] {
            assert!(!check(&plain, BLACK, &letters(0), similar).pass, "{similar}");
        }
        assert!(!check(&picture(&mirrored, BLACK, WHITE), BLACK, &letters(0), false).pass);
    }

    #[test]
    fn one_px_off_passes_with_correction() {
        for by in [-1, 1] {
            let verdict = check(&picture(&letters(by), BLACK, WHITE), BLACK, &letters(0), false);
            assert!(verdict.pass, "{verdict:?}");
            assert_eq!(verdict.shift, (by, 0));
        }
    }

    #[test]
    fn three_px_off_fails() {
        for by in [-3, 3] {
            let verdict = check(&picture(&letters(by), BLACK, WHITE), BLACK, &letters(0), false);
            assert!(!verdict.pass, "{verdict:?}");
        }
    }

    #[test]
    fn run_over_photo_fails() {
        // Every pixel another colour: no background to tell the letters from.
        let pixels = (0..W * H).map(|i| [(i % 251) as u8, (i % 83) as u8, (i % 17) as u8]).collect();
        let verdict = check(&Cut { width: W, height: H, pixels }, WHITE, &letters(0), false);
        assert!(!verdict.pass && verdict.score.is_none(), "{verdict:?}");
    }

    #[test]
    fn text_in_the_background_colour_fails() {
        let plain = Cut { width: W, height: H, pixels: vec![WHITE; W * H] };
        assert_eq!(check(&plain, WHITE, &letters(0), false).score, None);
    }

    #[test]
    fn similar_font_width_limits() {
        for (wanted, expected) in [(69.0, Fit::No), (71.0, Fit::Stretch), (139.0, Fit::Stretch), (141.0, Fit::No)] {
            assert_eq!(fit(100.0, wanted, 1.0, true), expected, "{wanted}");
        }
        for (wanted, expected) in [(84.0, Fit::No), (86.0, Fit::Spread), (114.0, Fit::Spread), (116.0, Fit::No)] {
            assert_eq!(fit(100.0, wanted, 1.0, false), expected, "{wanted}");
        }
        assert_eq!(fit(0.0, 10.0, 1.0, true), Fit::No);
    }

    #[test]
    fn width_off_by_the_scale_rescales() {
        assert_eq!(fit(100.0, 150.0, 1.5, false), Fit::Rescale);
        assert_eq!(fit(100.0, 101.0, 1.5, false), Fit::Spread);
        assert_eq!(fit(100.0, 150.0, 1.0, false), Fit::No);
    }

    #[test]
    fn private_use_is_never_replaced() {
        assert!(has_icon("\u{E700}"));
        assert!(has_icon("Menu \u{F0C9}"));
        assert!(has_icon("a picture \u{FFFC} here"));
        assert!(!has_icon("Plain text, 1 \u{20AC}"));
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
    fn view_lines_come_first() {
        let view = rect(100, 100, 100, 50);
        let lines = vec![
            vec![rect(0, 0, 300, 20)],
            vec![rect(0, 110, 300, 20)],
            vec![],
            vec![rect(0, 500, 50, 20), rect(150, 120, 50, 20)],
            vec![rect(200, 110, 50, 20)],
        ];
        assert_eq!(read_order(&lines, &view), (vec![1, 3, 0, 2, 4], 2));
        assert_eq!(with_margin(view), rect(50, 75, 200, 100));
    }

    #[test]
    fn password_or_unknown_is_not_read() {
        assert!(may_read(&[Some(false), Some(false)]));
        assert!(!may_read(&[Some(false), Some(true)]));
        assert!(!may_read(&[None, Some(false)]));
        assert!(!may_read(&[]));
    }

    #[test]
    fn joins_neighbours_on_one_row_only() {
        assert_eq!(joined(&[rect(50, 11, 20, 18), rect(10, 10, 38, 20)]), Some(rect(10, 10, 60, 20)));
        assert_eq!(joined(&[rect(10, 10, 40, 20), rect(10, 30, 40, 20)]), None);
        assert_eq!(joined(&[rect(10, 10, 40, 20), rect(200, 10, 40, 20)]), None);
        assert_eq!(joined(&[]), None);
    }

    #[test]
    fn stretching_keeps_the_ends() {
        let two = Coverage { width: 2, height: 1, values: vec![0.0, 1.0] };
        let four = two.stretched(4);
        assert_eq!((four.width, four.values[0], four.values[3]), (4, 0.0, 1.0));
        assert_eq!(two.stretched(2).values, two.values);
    }

    #[test]
    fn median_takes_the_middle() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0]), Some(4.0));
        assert_eq!(median(&[]), None);
    }
}
