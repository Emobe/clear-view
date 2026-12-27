//! How redrawn text is found (ADR 0064): the rules of the walk down the element tree, with no
//! Windows calls, so all of it is unit-tested. Roadmap 14.2b moves what is kept to cv-core.

use cv_core::{ScreenPoint, ScreenRect};

use crate::text_check::intersects;

/// The most elements one read looks at.
pub const ELEMENTS_MAX: usize = 4000;
/// The most raw parents walked up from one of the nine points.
pub const PARENTS_MAX: usize = 64;

/// What the walk needs to know of an element.
#[derive(Clone)]
pub struct Facts {
    pub id: Option<Vec<i32>>,
    /// `None` when it can't be told.
    pub password: Option<bool>,
    /// `None` when it is empty.
    pub rect: Option<ScreenRect>,
    /// A Text element.
    pub text: bool,
}

/// What asking for an element's children gave.
pub enum Children<N> {
    These(Vec<(N, Facts)>),
    /// The call failed: the element is dropped.
    Failed,
    /// The program does not answer: the walk ends.
    TimedOut,
}

/// What a walk found.
pub struct Walked<N> {
    /// The Text elements with nothing in them that meet the area, in the page's order.
    pub leaves: Vec<(N, Facts)>,
    /// Text elements with nothing in them and no rectangle: the page is not ready.
    pub without_rect: usize,
    /// Elements seen, those dropped included.
    pub elements: usize,
    /// Dropped because `IsPassword` was not known to be false.
    pub passwords: usize,
    pub failed: usize,
    pub timed_out: bool,
    /// A limit ended it; what was found until then stands.
    pub cut: bool,
}

/// Where the nine points lie: 1/6, 1/2 and 5/6 of the area, both ways.
pub fn points(area: &ScreenRect) -> [ScreenPoint; 9] {
    let at = |size: u32, i: usize| (size as usize * (2 * i + 1) / 6) as i32;
    std::array::from_fn(|i| ScreenPoint {
        x: area.left + at(area.width, i % 3),
        y: area.top + at(area.height, i / 3),
    })
}

/// The part of `a` inside `b`.
pub fn within(a: &ScreenRect, b: &ScreenRect) -> Option<ScreenRect> {
    let (left, top) = (a.left.max(b.left), a.top.max(b.top));
    let right = (a.left + a.width as i32).min(b.left + b.width as i32);
    let bottom = (a.top + a.height as i32).min(b.top + b.height as i32);
    (right > left && bottom > top).then(|| ScreenRect {
        left,
        top,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    })
}

/// Walks down from `root`, whose own `IsPassword` the caller has checked. `kept` are the runtime
/// ids of the elements around the points, walked into wherever their rectangles lie. `late` is
/// asked before each element.
pub fn walk<N>(
    root: N,
    area: &ScreenRect,
    kept: &[Vec<i32>],
    elements_max: usize,
    mut late: impl FnMut() -> bool,
    mut children: impl FnMut(&N) -> Children<N>,
) -> Walked<N> {
    let mut walked = Walked {
        leaves: Vec::new(),
        without_rect: 0,
        elements: 0,
        passwords: 0,
        failed: 0,
        timed_out: false,
        cut: false,
    };
    let mut stack = vec![(root, None::<Facts>)];
    while let Some((node, facts)) = stack.pop() {
        if late() {
            walked.cut = true;
            break;
        }
        let found = match children(&node) {
            Children::These(found) => found,
            Children::Failed => {
                walked.failed += 1;
                continue;
            }
            Children::TimedOut => {
                walked.timed_out = true;
                break;
            }
        };
        if found.is_empty() {
            if let Some(facts) = facts.filter(|f| f.text) {
                match &facts.rect {
                    Some(rect) if intersects(rect, area) => walked.leaves.push((node, facts)),
                    // Kept, but its rectangle lies outside: nothing of it to draw.
                    Some(_) => {}
                    None => walked.without_rect += 1,
                }
            }
            continue;
        }
        let from = stack.len();
        for (child, facts) in found {
            if walked.elements >= elements_max {
                walked.cut = true;
                break;
            }
            walked.elements += 1;
            if facts.password != Some(false) {
                walked.passwords += 1;
                continue;
            }
            let outside = facts.rect.as_ref().is_some_and(|r| !intersects(r, area));
            if outside && !facts.id.as_ref().is_some_and(|id| kept.contains(id)) {
                continue;
            }
            stack.push((child, Some(facts)));
        }
        // The first child is taken next.
        stack[from..].reverse();
    }
    walked
}

/// A line's rectangles without those 1 pixel wide, and whether the first was one: then the spaces
/// at the start of its text stand on the line before.
pub fn without_slivers(rects: &[ScreenRect]) -> (Vec<ScreenRect>, bool) {
    let kept = rects.iter().filter(|r| r.width > 1).copied().collect();
    (kept, rects.first().is_some_and(|r| r.width <= 1))
}

/// A run's text without what is not drawn: line breaks at the end, and the spaces at the start
/// when they stand on the line before.
pub fn run_text(text: &str, sliver_first: bool) -> &str {
    let text = text.trim_end_matches(['\r', '\n']);
    if sliver_first { text.trim_start() } else { text }
}

/// Whether a run may hold a password: it lies over a password field, or its text holds bullets or
/// the test page's secret. For the probe's own test of the rule above.
pub fn leaks(text: &str, rect: &ScreenRect, fields: &[ScreenRect], secret: &str) -> bool {
    // Text right beside a field may touch its edge by the rounding.
    let inner = |f: &ScreenRect| {
        (f.width > 4 && f.height > 4)
            .then(|| ScreenRect { left: f.left + 2, top: f.top + 2, width: f.width - 4, height: f.height - 4 })
    };
    fields.iter().filter_map(inner).any(|f| intersects(rect, &f))
        || text.contains(['\u{2022}', '\u{25CF}', '\u{2219}', '\u{25AA}'])
        || (!secret.is_empty() && text.contains(secret))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up tree: the number is the node's id.
    #[derive(Clone)]
    struct Node {
        facts: Facts,
        children: Vec<Node>,
        gives: fn(Vec<(Node, Facts)>) -> Children<Node>,
    }

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    fn area() -> ScreenRect {
        rect(0, 100, 100, 100)
    }

    fn node(id: i32, rect: Option<ScreenRect>, text: bool, children: Vec<Node>) -> Node {
        Node { facts: Facts { id: Some(vec![id]), password: Some(false), rect, text }, children, gives: Children::These }
    }

    fn text(id: i32, top: i32) -> Node {
        node(id, Some(rect(0, top, 50, 20)), true, vec![])
    }

    fn group(id: i32, top: i32, children: Vec<Node>) -> Node {
        node(id, Some(rect(0, top, 100, 50)), false, children)
    }

    fn go_with(root: Node, kept: &[Vec<i32>], max: usize, late: impl FnMut() -> bool) -> (Vec<i32>, Walked<Node>) {
        let walked = walk(root, &area(), kept, max, late, |n: &Node| {
            (n.gives)(n.children.iter().map(|c| (c.clone(), c.facts.clone())).collect())
        });
        (walked.leaves.iter().map(|(_, f)| f.id.as_ref().unwrap()[0]).collect(), walked)
    }

    fn go(root: Node, kept: &[Vec<i32>]) -> (Vec<i32>, Walked<Node>) {
        go_with(root, kept, ELEMENTS_MAX, || false)
    }

    #[test]
    fn leaves_come_in_the_pages_order() {
        let root = group(0, 100, vec![group(1, 100, vec![text(2, 100), text(3, 120)]), text(4, 140)]);
        assert_eq!(go(root, &[]).0, [2, 3, 4]);
    }

    #[test]
    fn outside_is_skipped() {
        // Its child would meet the area, but is never asked for.
        let root = group(0, 100, vec![group(1, 500, vec![text(2, 120)]), text(3, 300), text(4, 120)]);
        let (found, walked) = go(root, &[]);
        assert_eq!((found, walked.elements), (vec![4], 3));
    }

    #[test]
    fn kept_box_is_walked() {
        let root = group(0, 100, vec![group(1, -900, vec![text(2, 120), text(3, 900)])]);
        assert!(go(root.clone(), &[]).0.is_empty());
        assert_eq!(go(root, &[vec![1]]).0, [2]);
        // A leaf that is kept but lies outside has nothing to draw.
        assert!(go(group(0, 100, vec![text(1, 900)]), &[vec![1]]).0.is_empty());
    }

    #[test]
    fn empty_rectangle_is_walked() {
        let root = group(0, 100, vec![node(1, None, false, vec![text(2, 120)]), node(3, None, true, vec![])]);
        let (found, walked) = go(root, &[]);
        assert_eq!((found, walked.without_rect), (vec![2], 1));
    }

    #[test]
    fn unknown_password_drops_the_branch() {
        for password in [None, Some(true)] {
            let mut field = group(1, 100, vec![text(2, 120)]);
            field.facts.password = password;
            let mut leaf = text(3, 120);
            leaf.facts.password = password;
            // Being kept does not help.
            let (found, walked) = go(group(0, 100, vec![field, leaf, text(4, 140)]), &[vec![1], vec![3]]);
            assert_eq!((found, walked.passwords), (vec![4], 2), "{password:?}");
        }
    }

    #[test]
    fn text_with_children_is_no_leaf() {
        let link = node(1, Some(rect(0, 100, 50, 20)), true, vec![text(2, 100)]);
        assert_eq!(go(group(0, 100, vec![link]), &[]).0, [2]);
        // Nor is something without children that is no Text.
        assert!(go(group(0, 100, vec![group(1, 100, vec![])]), &[]).0.is_empty());
    }

    #[test]
    fn limits_stop_the_walk() {
        let root = || group(0, 100, (1..=9).map(|i| text(i, 120)).collect());
        let (found, walked) = go_with(root(), &[], 4, || false);
        assert_eq!((found, walked.cut), (vec![1, 2, 3, 4], true));
        let mut asked = 0;
        let (found, walked) = go_with(root(), &[], ELEMENTS_MAX, || {
            asked += 1;
            asked > 3
        });
        assert_eq!((found, walked.cut), (vec![1, 2], true));
        assert!(!go(root(), &[]).1.cut);
    }

    #[test]
    fn failed_call_drops_its_element_and_a_timeout_ends() {
        let mut bad = text(1, 100);
        bad.gives = |_| Children::Failed;
        let (found, walked) = go(group(0, 100, vec![bad.clone(), text(2, 120)]), &[]);
        assert_eq!((found, walked.failed, walked.timed_out), (vec![2], 1, false));
        bad.gives = |_| Children::TimedOut;
        let (found, walked) = go(group(0, 100, vec![text(2, 120), bad, text(3, 120)]), &[]);
        assert_eq!((found, walked.timed_out), (vec![2], true));
    }

    #[test]
    fn one_pixel_rectangle_goes_with_its_space() {
        let (before, line) = (rect(90, 100, 1, 20), rect(0, 120, 50, 20));
        assert_eq!(without_slivers(&[before, line]), (vec![line], true));
        assert_eq!(without_slivers(&[line, before]), (vec![line], false));
        assert_eq!(without_slivers(&[]), (vec![], false));
        assert_eq!(run_text(" second line \r\n", true), "second line ");
        assert_eq!(run_text(" indented", false), " indented");
    }

    #[test]
    fn leaks_are_seen_by_place_bullets_and_secret() {
        let fields = [rect(100, 100, 80, 24)];
        assert!(leaks("anything", &rect(120, 104, 20, 16), &fields, "s3cret"));
        assert!(leaks("\u{2022}\u{2022}", &rect(0, 0, 20, 16), &fields, "s3cret"));
        assert!(leaks("my s3cret here", &rect(0, 0, 20, 16), &[], "s3cret"));
        // Beside it, one pixel over its edge.
        assert!(!leaks("Password", &rect(41, 104, 60, 16), &fields, "s3cret"));
        assert!(!leaks("Password", &rect(0, 0, 20, 16), &fields, ""));
    }

    #[test]
    fn points_lie_in_the_middle_of_the_nine_parts() {
        let p = points(&rect(100, 0, 60, 600));
        assert_eq!((p[0].x, p[0].y), (110, 100));
        assert_eq!((p[4].x, p[4].y), (130, 300));
        assert_eq!((p[8].x, p[8].y), (150, 500));
    }

    #[test]
    fn area_is_cut_to_the_holder() {
        assert_eq!(within(&rect(-50, 0, 100, 100), &rect(0, 50, 500, 500)), Some(rect(0, 50, 50, 50)));
        assert_eq!(within(&rect(0, 0, 10, 10), &rect(10, 0, 10, 10)), None);
    }
}
