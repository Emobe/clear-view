//! Where reading starts on a scrolled web page (ADR 0036): the points tried in the visible part of
//! the page and what is made of the places found there. No Windows calls, so all of it is
//! unit-tested. Shared with the `read_probe` example by `#[path]`, so the probe decides as the app
//! does.

use std::time::Duration;

use cv_core::{ScreenPoint, ScreenRect};

/// No new point is tried this long after the search began.
pub(crate) const PAGE_START_MAX: Duration = Duration::from_millis(150);
/// Less of the page than this on the screen, in pixels either way, is not searched.
const BOX_MIN: i64 = 50;
/// How far down the visible part each point is, in percent, in the order they are tried. The top one
/// is last: a fixed header is most likely there.
pub(crate) const PAGE_DOWN: [u32; 7] = [15, 30, 45, 60, 75, 90, 5];

/// Whether the page is scrolled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scrolled {
    Yes,
    /// It can scroll, and is at the top.
    Top,
    /// It does not scroll as a whole, or does not say.
    Unknown,
}

/// `percent` is the document's vertical scroll position. One that can't scroll says -1.
pub(crate) fn scrolled(percent: Option<f64>) -> Scrolled {
    match percent {
        Some(p) if p > 0.0 => Scrolled::Yes,
        Some(0.0) => Scrolled::Top,
        _ => Scrolled::Unknown,
    }
}

/// The edges of a rectangle: left, top, right, bottom.
fn edges(r: ScreenRect) -> [i64; 4] {
    let (left, top) = (i64::from(r.left), i64::from(r.top));
    [left, top, left + i64::from(r.width), top + i64::from(r.height)]
}

/// The part of the page on the screen: what its rectangle, its window and the window's monitor have in
/// common. `None` when that is too small to look for text in.
pub(crate) fn visible_box(document: ScreenRect, window: ScreenRect, monitor: ScreenRect) -> Option<ScreenRect> {
    let [mut left, mut top, mut right, mut bottom] = edges(document);
    for r in [window, monitor] {
        let [l, t, r, b] = edges(r);
        (left, top, right, bottom) = (left.max(l), top.max(t), right.min(r), bottom.min(b));
    }
    let (width, height) = (right - left, bottom - top);
    (width >= BOX_MIN && height >= BOX_MIN).then_some(ScreenRect {
        left: left as i32,
        top: top as i32,
        width: width as u32,
        height: height as u32,
    })
}

/// The points tried, one for each of [`PAGE_DOWN`], in the middle of the box from side to side: away
/// from side menus.
pub(crate) fn page_points(shown: ScreenRect) -> [ScreenPoint; 7] {
    let [left, top, ..] = edges(shown);
    PAGE_DOWN.map(|down| ScreenPoint {
        x: (left + i64::from(shown.width / 2)) as i32,
        y: (top + i64::from(shown.height) * i64::from(down) / 100) as i32,
    })
}

/// Whether the line found at a point is on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnScreen {
    Hit,
    Miss,
    /// The app gave no rectangle for it.
    NoRects,
}

/// `rects` are the line's. One counts when its middle is between the top and bottom of the box and
/// some of it is between the sides.
pub(crate) fn on_screen(rects: &[ScreenRect], shown: ScreenRect) -> OnScreen {
    if rects.is_empty() {
        return OnScreen::NoRects;
    }
    let [left, top, right, bottom] = edges(shown);
    let hit = rects.iter().any(|&r| {
        let [l, t, r, b] = edges(r);
        // Twice the middle, so that nothing is rounded.
        (2 * top..2 * bottom).contains(&(t + b)) && l < right && r > left
    });
    if hit { OnScreen::Hit } else { OnScreen::Miss }
}

/// How the search ended. A number is the point's place in [`PAGE_DOWN`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageEnd {
    /// The page is at the top, so reading starts there and no point is tried.
    Top,
    /// The text at this point is on the screen.
    Hit(usize),
    /// No point was a hit. The place nearest to this one has no rectangle to tell by.
    Weak(usize),
    None,
}

/// Tries the points until one is a hit, else gives the first weak place. `in_time` is asked before each
/// point; `look` gives the place there, or `None` when it has none that is in the document.
pub(crate) fn search<T, E>(
    points: &[ScreenPoint],
    mut in_time: impl FnMut() -> bool,
    mut look: impl FnMut(ScreenPoint) -> Result<Option<(T, OnScreen)>, E>,
) -> Result<(PageEnd, Option<T>), E> {
    let mut weak = None;
    for (i, &point) in points.iter().enumerate() {
        if !in_time() {
            break;
        }
        match look(point)? {
            Some((place, OnScreen::Hit)) => return Ok((PageEnd::Hit(i), Some(place))),
            Some((place, OnScreen::NoRects)) if weak.is_none() => weak = Some((i, place)),
            _ => {}
        }
    }
    Ok(match weak {
        Some((i, place)) => (PageEnd::Weak(i), Some(place)),
        None => (PageEnd::None, None),
    })
}

/// The `[read]` line for the search. It takes no text, so it can never print one.
pub(crate) fn page_line(percent: Option<f64>, end: PageEnd, took: Duration) -> String {
    let scroll = match percent {
        Some(percent) => format!("scrolled {percent:.0}%"),
        None => "scroll not known".to_string(),
    };
    let point = |i: usize| format!("point {} of {} ({}%)", i + 1, PAGE_DOWN.len(), PAGE_DOWN[i]);
    let end = match end {
        PageEnd::Top => "top".to_string(),
        PageEnd::Hit(i) => format!("{}, hit", point(i)),
        PageEnd::Weak(i) => format!("{}, weak", point(i)),
        PageEnd::None => "none".to_string(),
    };
    format!("[read] page start: {scroll}, {end}, {:.1} ms", took.as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    const MONITOR: ScreenRect = ScreenRect { left: 0, top: 0, width: 1920, height: 1080 };
    const BOX: ScreenRect = ScreenRect { left: 100, top: 200, width: 1000, height: 800 };

    #[test]
    fn visible_box_is_clipped_to_window_and_monitor() {
        // An iframe's document can reach past the window, and the window past the monitor.
        let document = rect(-50, 100, 3000, 5000);
        let window = rect(200, 50, 2000, 900);
        assert_eq!(visible_box(document, window, MONITOR), Some(rect(200, 100, 1720, 850)));
        assert_eq!(visible_box(BOX, MONITOR, MONITOR), Some(BOX));
        // A monitor left of the primary one.
        let left = rect(-1920, -200, 1920, 1080);
        assert_eq!(visible_box(rect(-2000, 0, 1000, 500), left, left), Some(rect(-1920, 0, 920, 500)));
    }

    #[test]
    fn small_or_empty_box_gives_none() {
        assert_eq!(visible_box(rect(0, 0, 49, 500), MONITOR, MONITOR), None);
        assert_eq!(visible_box(rect(0, 0, 500, 49), MONITOR, MONITOR), None);
        assert_eq!(visible_box(rect(0, 0, 50, 50), MONITOR, MONITOR), Some(rect(0, 0, 50, 50)));
        assert_eq!(visible_box(rect(0, 0, 0, 0), MONITOR, MONITOR), None);
        // Nothing in common.
        assert_eq!(visible_box(rect(3000, 0, 500, 500), MONITOR, MONITOR), None);
    }

    #[test]
    fn points_are_in_order_with_the_top_one_last() {
        let ys = page_points(rect(0, 0, 200, 1000)).map(|p| p.y);
        assert_eq!(ys, [150, 300, 450, 600, 750, 900, 50]);
    }

    #[test]
    fn points_lie_inside_the_box() {
        for shown in [BOX, rect(0, 0, 50, 50), rect(-1920, -1080, 1920, 1080), rect(-70, -60, 51, 53)] {
            for point in page_points(shown) {
                assert!(shown.contains(point), "{point} in {shown}");
            }
        }
        assert_eq!(page_points(rect(-1000, -500, 400, 100))[0], ScreenPoint { x: -800, y: -485 });
    }

    #[test]
    fn scroll_zero_is_top_and_minus_one_is_unknown() {
        assert_eq!(scrolled(Some(43.0)), Scrolled::Yes);
        assert_eq!(scrolled(Some(0.01)), Scrolled::Yes);
        assert_eq!(scrolled(Some(0.0)), Scrolled::Top);
        assert_eq!(scrolled(Some(-1.0)), Scrolled::Unknown);
        assert_eq!(scrolled(None), Scrolled::Unknown);
    }

    #[test]
    fn a_scroll_percent_that_is_not_a_number_is_unknown() {
        assert_eq!(scrolled(Some(f64::NAN)), Scrolled::Unknown);
    }

    #[test]
    fn line_half_above_the_box_is_a_miss() {
        // The box starts at 200: the middle of the first line is above it, of the second on its edge.
        assert_eq!(on_screen(&[rect(200, 189, 300, 21)], BOX), OnScreen::Miss);
        assert_eq!(on_screen(&[rect(200, 190, 300, 20)], BOX), OnScreen::Hit);
        // Past the bottom, at 1000.
        assert_eq!(on_screen(&[rect(200, 990, 300, 20)], BOX), OnScreen::Miss);
        assert_eq!(on_screen(&[rect(200, 189, 300, 21), rect(200, 210, 300, 20)], BOX), OnScreen::Hit);
    }

    #[test]
    fn a_line_beside_the_box_is_a_miss() {
        assert_eq!(on_screen(&[rect(0, 400, 100, 20)], BOX), OnScreen::Miss);
        assert_eq!(on_screen(&[rect(1100, 400, 100, 20)], BOX), OnScreen::Miss);
        assert_eq!(on_screen(&[rect(0, 400, 101, 20)], BOX), OnScreen::Hit);
    }

    const POINTS: [ScreenPoint; 3] = [ScreenPoint { x: 0, y: 0 }, ScreenPoint { x: 0, y: 1 }, ScreenPoint { x: 0, y: 2 }];

    /// Searches three points that give these.
    fn found(looks: [Option<OnScreen>; 3], in_time: usize) -> (PageEnd, Option<i32>) {
        let mut asked = 0;
        let in_time = || {
            asked += 1;
            asked <= in_time
        };
        search(&POINTS, in_time, |p| Ok::<_, ()>(looks[p.y as usize].map(|on| (p.y, on)))).unwrap()
    }

    #[test]
    fn no_rectangles_is_weak_not_a_hit() {
        use OnScreen::{Hit, Miss, NoRects};
        assert_eq!(on_screen(&[], BOX), NoRects);
        assert_eq!(found([Some(NoRects), Some(Hit), None], 3), (PageEnd::Hit(1), Some(1)), "a hit wins");
        assert_eq!(found([Some(Miss), Some(NoRects), Some(NoRects)], 3), (PageEnd::Weak(1), Some(1)), "the first");
        assert_eq!(found([Some(Miss), None, Some(Miss)], 3), (PageEnd::None, None));
    }

    #[test]
    fn no_point_is_tried_after_the_limit() {
        use OnScreen::{Hit, NoRects};
        assert_eq!(found([None, None, Some(Hit)], 2), (PageEnd::None, None));
        assert_eq!(found([Some(NoRects), None, Some(Hit)], 2), (PageEnd::Weak(0), Some(0)), "a weak place is kept");
        assert_eq!(found([Some(Hit); 3], 0), (PageEnd::None, None));
    }

    #[test]
    fn a_failed_point_ends_the_search() {
        // Only a timeout comes this far: the caller makes any other failure "no place".
        let mut looked = 0;
        let end = search(&POINTS, || true, |_| {
            looked += 1;
            Err::<Option<((), OnScreen)>, _>("hung")
        });
        assert_eq!((end, looked), (Err("hung"), 1));
    }

    #[test]
    fn page_line_has_only_numbers() {
        let took = Duration::from_micros(6100);
        assert_eq!(
            page_line(Some(43.2), PageEnd::Hit(1), took),
            "[read] page start: scrolled 43%, point 2 of 7 (30%), hit, 6.1 ms"
        );
        assert_eq!(
            page_line(Some(43.2), PageEnd::Weak(6), took),
            "[read] page start: scrolled 43%, point 7 of 7 (5%), weak, 6.1 ms"
        );
        assert_eq!(page_line(Some(0.0), PageEnd::Top, took), "[read] page start: scrolled 0%, top, 6.1 ms");
        assert_eq!(page_line(None, PageEnd::None, took), "[read] page start: scroll not known, none, 6.1 ms");
    }
}
