//! How the text to redraw is found (ADR 0064, 0066, 0072): which element holds it, the walk down its
//! element tree to the text in and around the view, which of what is found counts, and in which
//! order it is read. Pure rules: the caller asks the program and hands in what it said.
//!
//! 1. [`holder`]: the outermost Document around the tracked point, or the nearest Edit when there
//!    is none, with everything from the point up to it known not to be a password field.
//! 2. [`find`]: from the holder down, every box that [`is_walked`], to the text elements with
//!    nothing in them that meet the area ([`read_area`]). A tall box above the area is no way
//!    down, but what hangs out of it into the area is walked ([`is_looked_into`]). Only when no such
//!    text is found are the nine [`points`] asked, and the walk done once more past the elements
//!    around them.
//! 3. [`in_order`]: the leaves in the view first, the nearest to the tracked point first.
//! 4. [`accepts`]: a leaf counts only when its text is known to lie in elements the walk has
//!    looked at. This and the password rule of 1 and 2 are what keeps password fields out.
//!
//! All rectangles are in screen pixels.

use std::time::Duration;

use crate::{ScreenPoint, ScreenRect};

/// How long one read may take; then what is there is used.
pub const READ_MAX: Duration = Duration::from_secs(1);
/// The most elements one walk looks at.
pub const ELEMENTS_MAX: usize = 4000;
/// The most lines looked at in one leaf.
pub const LEAF_LINES_MAX: usize = 300;
/// The most control-view parents walked up from the tracked point to the holder.
pub const HOLDER_PARENTS_MAX: usize = 32;
/// The most raw parents walked up from one of the nine points.
pub const POINT_PARENTS_MAX: usize = 64;

/// What tells one element from another in its program (a UI Automation runtime id).
pub type ElementId = Vec<i32>;

// ── The holder ───────────────────────────────────────────────────────────────

/// What an element on the way up from the tracked point is to [`holder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    /// A Document whose text can be read.
    Document,
    /// A text box whose text can be read.
    Edit,
    /// Anything else.
    Other,
}

/// One element on the way up from the tracked point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub kind: StepKind,
    /// `None` when it can't be told, which counts as a password field.
    pub password: Option<bool>,
}

/// Which element holds the text around the tracked point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    /// The one at this place in `way`.
    At(usize),
    /// A password field, or it can't be told: the read ends, no other point is tried.
    Password,
    /// No text there: the next of [`holder_points`] is tried.
    Nothing,
}

/// The holder among the elements of `way`, from the one at the point up: the outermost Document,
/// or the nearest Edit when there is no Document. Everything from the point up to it must be known
/// not to be a password field. An element that is not ends the search: with nothing found below it
/// the read ends, else what was found below it is the holder. So the caller may stop walking up
/// there. At most [`HOLDER_PARENTS_MAX`] parents count.
pub fn holder(way: &[Step]) -> Holder {
    let mut best: Option<(usize, StepKind)> = None;
    for (i, step) in way.iter().enumerate().take(HOLDER_PARENTS_MAX + 1) {
        if step.password != Some(false) {
            return best.map_or(Holder::Password, |(i, _)| Holder::At(i));
        }
        match (step.kind, best) {
            (StepKind::Document, _) | (StepKind::Edit, None) => best = Some((i, step.kind)),
            _ => {}
        }
    }
    best.map_or(Holder::Nothing, |(i, _)| Holder::At(i))
}

/// Where the holder is looked for, in this order until one is found: the tracked point, the middle
/// of the view, and the middles of its four quarters.
pub fn holder_points(target: ScreenPoint, view: &ScreenRect) -> [ScreenPoint; 6] {
    let at = |x: u32, y: u32| part_of(view, (x, 4), (y, 4));
    [target, at(2, 2), at(1, 1), at(3, 1), at(1, 3), at(3, 3)]
}

/// The point `x` and `y` of the way through `r`, each given as a fraction.
fn part_of(r: &ScreenRect, x: (u32, u32), y: (u32, u32)) -> ScreenPoint {
    let at = |size: u32, (up, down): (u32, u32)| (u64::from(size) * u64::from(up) / u64::from(down)) as i32;
    ScreenPoint { x: r.left + at(r.width, x), y: r.top + at(r.height, y) }
}

// ── The area ─────────────────────────────────────────────────────────────────

/// The view with half a view more on every side: what one read is for, but for a repeat of one that
/// was cut short (ADR 0071).
pub fn with_margin(view: &ScreenRect) -> ScreenRect {
    ScreenRect {
        left: view.left - (view.width / 2) as i32,
        top: view.top - (view.height / 2) as i32,
        width: view.width * 2,
        height: view.height * 2,
    }
}

/// The part of the view with its margin that lies in the holder; `None` when there is none.
pub fn read_area(view: &ScreenRect, holder: &ScreenRect) -> Option<ScreenRect> {
    with_margin(view).intersection(holder)
}

/// Where the nine points lie: 1/6, 1/2 and 5/6 of the area, both ways.
pub fn points(area: &ScreenRect) -> [ScreenPoint; 9] {
    std::array::from_fn(|i| part_of(area, (2 * (i as u32 % 3) + 1, 6), (2 * (i as u32 / 3) + 1, 6)))
}

// ── The walk ─────────────────────────────────────────────────────────────────

/// What the walk needs to know of an element.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub id: Option<ElementId>,
    /// `None` when it can't be told, which counts as a password field.
    pub password: Option<bool>,
    /// `None` when it has none or an empty one.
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

/// A Text element with nothing in it, whose rectangle meets the area.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf<N> {
    pub node: N,
    pub id: Option<ElementId>,
    pub rect: ScreenRect,
    /// The element it was found under, when it is the only one there.
    pub only_child_of: Option<ElementId>,
}

/// What a walk found.
#[derive(Debug)]
pub struct Walked<N> {
    /// In the page's order.
    pub leaves: Vec<Leaf<N>>,
    /// Text elements with nothing in them and no rectangle: the page is not ready.
    pub without_rect: usize,
    /// Elements seen, those dropped included.
    pub elements: usize,
    /// Dropped because they were not known not to be a password field.
    pub passwords: usize,
    pub failed: usize,
    pub timed_out: bool,
    /// A limit ended it; what was found until then stands.
    pub cut: bool,
    /// The nine points were asked.
    pub asked_points: bool,
}

/// Whether the walk goes into a box, by where it lies. A box outside the area is walked when its
/// content may be in it all the same: one about as big as the document, which scrolls away although
/// the page goes on (at least 80% of the holder's width and 80 to 130% of its height), and one at
/// least as tall as the area that overlaps the area's rows, wherever it lies sideways.
pub fn is_walked(rect: Option<&ScreenRect>, area: &ScreenRect, holder: &ScreenRect) -> bool {
    let Some(r) = rect else { return true };
    let percent = |part: u32, of: u32| (u64::from(part) * 100, u64::from(of));
    let (width, whole_width) = percent(r.width, holder.width);
    let (height, whole_height) = percent(r.height, holder.height);
    let as_the_page =
        width >= whole_width * 80 && (whole_height * 80..=whole_height * 130).contains(&height);
    let beside = ScreenRect { left: area.left, width: area.width, ..*r };
    r.intersects(area) || as_the_page || (r.height >= area.height && beside.intersects(area))
}

/// Whether a box that is not walked is asked for its children all the same, for those that hang out
/// of it into the area (ADR 0072), like the box beside an article that is longer than its section:
/// one that ends above the area and is at least half as tall. Asking the shorter ones too would
/// take up to a second on a long page. A Text element holds no such boxes.
pub fn is_looked_into(facts: &Facts, area: &ScreenRect) -> bool {
    !facts.text
        && facts.rect.is_some_and(|r| {
            i64::from(r.top) + i64::from(r.height) <= i64::from(area.top)
                && u64::from(r.height) * 2 >= u64::from(area.height)
        })
}

/// One element the walk has still to ask for its children.
struct ToAsk<N> {
    node: N,
    facts: Facts,
    only_child_of: Option<ElementId>,
    /// Only the children whose own rectangle meets the area are walked ([`is_looked_into`]).
    looked_into: bool,
}

/// Walks down from `holder`, which the caller has checked with [`holder`]. `kept` are the elements
/// walked into wherever they lie: those on the way from the tracked point up to the holder.
/// `late` is asked before each element whether the read has gone on for [`READ_MAX`]. `points` gives
/// the elements around the nine [`points`] up to the holder, or `None` when the program did not
/// answer; it is asked at most once, when the walk found no leaf.
pub fn find<N: Clone>(
    holder: (&N, &Facts),
    area: &ScreenRect,
    kept: &[ElementId],
    mut late: impl FnMut() -> bool,
    mut children: impl FnMut(&N) -> Children<N>,
    points: impl FnOnce() -> Option<Vec<ElementId>>,
) -> Walked<N> {
    let walked = walk(holder, area, kept, ELEMENTS_MAX, &mut late, &mut children);
    if !walked.leaves.is_empty() || walked.timed_out {
        return walked;
    }
    match points() {
        Some(more) if more.iter().any(|id| !kept.contains(id)) => {
            let kept: Vec<_> = kept.iter().cloned().chain(more).collect();
            Walked { asked_points: true, ..walk(holder, area, &kept, ELEMENTS_MAX, late, children) }
        }
        // Nothing new to walk into: the same walk would find the same.
        Some(_) => Walked { asked_points: true, ..walked },
        None => Walked { asked_points: true, timed_out: true, ..walked },
    }
}

/// One walk, at most `elements_max` elements long.
fn walk<N: Clone>(
    (root, holder): (&N, &Facts),
    area: &ScreenRect,
    kept: &[ElementId],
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
        asked_points: false,
    };
    let page = holder.rect.unwrap_or(*area);
    // The holder itself is no leaf.
    let holder = Facts { text: false, ..holder.clone() };
    let mut stack = vec![ToAsk { node: root.clone(), facts: holder, only_child_of: None, looked_into: false }];
    while let Some(ToAsk { node, facts, only_child_of, looked_into }) = stack.pop() {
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
            match facts.rect {
                _ if !facts.text => {}
                Some(rect) if rect.intersects(area) => {
                    walked.leaves.push(Leaf { node, id: facts.id, rect, only_child_of });
                }
                // Walked into, but its rectangle lies outside: nothing of it to draw.
                Some(_) => {}
                None => walked.without_rect += 1,
            }
            continue;
        }
        let alone = if found.len() == 1 { facts.id } else { None };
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
            if looked_into && !facts.rect.is_some_and(|r| r.intersects(area)) {
                continue;
            }
            let walks = is_walked(facts.rect.as_ref(), area, &page)
                || facts.id.as_ref().is_some_and(|id| kept.contains(id));
            if walks || is_looked_into(&facts, area) {
                stack.push(ToAsk { node: child, facts, only_child_of: alone.clone(), looked_into: !walks });
            }
        }
        // The first child is taken next.
        stack[from..].reverse();
    }
    walked
}

/// Whether a leaf's text may be read, from the innermost element around its range: the leaf
/// itself, or the element it is the only child of, as for the text of a link. The walk has checked
/// both. Anything else, or not knowing, is no.
pub fn accepts<N>(leaf: &Leaf<N>, enclosing: Option<&ElementId>) -> bool {
    leaf.id.is_some() && enclosing.is_some() && (enclosing == leaf.id.as_ref() || enclosing == leaf.only_child_of.as_ref())
}

/// The leaves in the order they are read: those that meet the view, then those in the margin
/// around it, each the nearest to the tracked point first.
pub fn in_order<N>(leaves: Vec<Leaf<N>>, view: &ScreenRect, target: ScreenPoint) -> (Vec<Leaf<N>>, Vec<Leaf<N>>) {
    // From the point to the nearest edge; 0 inside.
    let off = |at: i32, start: i32, size: u32| {
        let (at, start) = (i64::from(at), i64::from(start));
        (start - at).max(at - (start + i64::from(size) - 1)).max(0)
    };
    let far = |r: &ScreenRect| off(target.x, r.left, r.width).pow(2) + off(target.y, r.top, r.height).pow(2);
    let (mut seen, mut around): (Vec<_>, Vec<_>) = leaves.into_iter().partition(|leaf| leaf.rect.intersects(view));
    seen.sort_by_key(|leaf| far(&leaf.rect));
    around.sort_by_key(|leaf| far(&leaf.rect));
    (seen, around)
}

// ── A leaf's lines ───────────────────────────────────────────────────────────

/// One rectangle for text whose rectangles lie side by side on one row; `None` when they lie on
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

/// A line's rectangles without those 1 pixel wide, and whether the first was one: then the spaces
/// at the start of its text stand on the line before.
pub fn without_slivers(rects: &[ScreenRect]) -> (Vec<ScreenRect>, bool) {
    let kept = rects.iter().filter(|r| r.width > 1).copied().collect();
    (kept, rects.first().is_some_and(|r| r.width <= 1))
}

/// A line's text without what is not drawn: line breaks at the end, and the spaces at the start
/// when they stand on the line before.
pub fn line_text(text: &str, sliver_first: bool) -> &str {
    let text = text.trim_end_matches(['\r', '\n']);
    if sliver_first { text.trim_start() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up tree: the number is the node's id.
    #[derive(Clone, Debug)]
    struct Node {
        facts: Facts,
        children: Vec<Node>,
        gives: fn(Vec<(Node, Facts)>) -> Children<Node>,
    }

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    fn area() -> ScreenRect {
        rect(1000, 1000, 100, 100)
    }

    /// The document: far bigger than the area, so that a box is "as big as the page" only when the
    /// test says so.
    fn page() -> ScreenRect {
        rect(0, 0, 2000, 1500)
    }

    fn node(id: i32, rect: Option<ScreenRect>, text: bool, children: Vec<Node>) -> Node {
        Node { facts: Facts { id: Some(vec![id]), password: Some(false), rect, text }, children, gives: Children::These }
    }

    fn text(id: i32, top: i32) -> Node {
        node(id, Some(rect(1000, top, 50, 20)), true, vec![])
    }

    /// A small box: less than half as tall as the area, so not looked into when it lies above.
    fn group(id: i32, top: i32, children: Vec<Node>) -> Node {
        node(id, Some(rect(1000, top, 100, 49)), false, children)
    }

    fn document(children: Vec<Node>) -> Node {
        node(0, Some(page()), false, children)
    }

    fn ids(leaves: &[Leaf<Node>]) -> Vec<i32> {
        leaves.iter().map(|l| l.id.as_ref().map_or(-1, |id| id[0])).collect()
    }

    fn children(n: &Node) -> Children<Node> {
        (n.gives)(n.children.iter().map(|c| (c.clone(), c.facts.clone())).collect())
    }

    fn go_with(root: &Node, kept: &[ElementId], max: usize, late: impl FnMut() -> bool) -> (Vec<i32>, Walked<Node>) {
        let walked = walk((root, &root.facts), &area(), kept, max, late, children);
        (ids(&walked.leaves), walked)
    }

    fn go(root: &Node, kept: &[ElementId]) -> (Vec<i32>, Walked<Node>) {
        go_with(root, kept, ELEMENTS_MAX, || false)
    }

    // ── The holder ───────────────────────────────────────────────────────────

    const fn step(kind: StepKind) -> Step {
        Step { kind, password: Some(false) }
    }

    const OTHER: Step = step(StepKind::Other);
    const DOCUMENT: Step = step(StepKind::Document);
    const EDIT: Step = step(StepKind::Edit);

    #[test]
    fn outermost_document_holds_the_text() {
        assert_eq!(holder(&[OTHER, DOCUMENT, OTHER]), Holder::At(1));
        // A frame in the page, and a text box in it.
        assert_eq!(holder(&[OTHER, DOCUMENT, OTHER, DOCUMENT, OTHER]), Holder::At(3));
        assert_eq!(holder(&[EDIT, OTHER, DOCUMENT, OTHER]), Holder::At(2));
        // Below a text box, the document still counts.
        assert_eq!(holder(&[DOCUMENT, EDIT]), Holder::At(0));
    }

    #[test]
    fn nearest_edit_holds_it_without_a_document() {
        assert_eq!(holder(&[OTHER, EDIT, OTHER, EDIT]), Holder::At(1));
        assert_eq!(holder(&[OTHER, OTHER]), Holder::Nothing);
        assert_eq!(holder(&[]), Holder::Nothing);
    }

    #[test]
    fn a_password_below_ends_the_read_and_one_above_the_search() {
        for password in [None, Some(true)] {
            let field = |kind| Step { kind, password };
            // At the point, on the way, and the first text box itself.
            assert_eq!(holder(&[field(StepKind::Other), DOCUMENT]), Holder::Password, "{password:?}");
            assert_eq!(holder(&[OTHER, field(StepKind::Other), DOCUMENT]), Holder::Password, "{password:?}");
            assert_eq!(holder(&[field(StepKind::Edit), OTHER, DOCUMENT]), Holder::Password, "{password:?}");
            assert_eq!(holder(&[OTHER, field(StepKind::Other)]), Holder::Password, "{password:?}");
            // Above one that was allowed.
            assert_eq!(holder(&[EDIT, field(StepKind::Other), DOCUMENT]), Holder::At(0), "{password:?}");
            assert_eq!(holder(&[DOCUMENT, OTHER, field(StepKind::Document)]), Holder::At(0), "{password:?}");
        }
    }

    #[test]
    fn holder_is_at_most_32_parents_up() {
        let mut way = vec![OTHER; 32];
        way.push(DOCUMENT);
        assert_eq!(holder(&way), Holder::At(32));
        way.insert(0, OTHER);
        assert_eq!(holder(&way), Holder::Nothing);
    }

    #[test]
    fn holder_is_looked_for_at_the_target_then_in_the_view() {
        let target = ScreenPoint { x: 7, y: 9 };
        let at = holder_points(target, &rect(100, 0, 400, 80)).map(|p| (p.x, p.y));
        assert_eq!(at, [(7, 9), (300, 40), (200, 20), (400, 20), (200, 60), (400, 60)]);
    }

    // ── The walk ─────────────────────────────────────────────────────────────

    #[test]
    fn leaves_come_in_the_pages_order() {
        let root = document(vec![group(1, 1000, vec![text(2, 1000), text(3, 1020)]), text(4, 1040)]);
        assert_eq!(go(&root, &[]).0, [2, 3, 4]);
    }

    #[test]
    fn a_box_that_meets_the_area_is_walked_and_one_outside_is_not() {
        // The last pixel row of the box, and one pixel further up. The text in both would meet it.
        let at = |top| document(vec![group(1, top, vec![text(2, 1010)]), text(3, 1300), text(4, 1020)]);
        assert_eq!(go(&at(952), &[]).0, [2, 4]);
        let (found, walked) = go(&at(951), &[]);
        assert_eq!((found, walked.elements), (vec![4], 3), "nor is anything in it asked for");
    }

    /// B-024: the box beside an article hangs out below its section, which has scrolled away above the
    /// area, as on Wikipedia's "United States".
    #[test]
    fn a_box_that_hangs_out_of_one_above_the_area_is_found() {
        let row = group(3, 1000, vec![text(4, 1000), text(5, 1020)]);
        let info = node(2, Some(rect(1050, 200, 50, 1200)), false, vec![row, group(6, 1300, vec![text(7, 1300)])]);
        let paragraph = node(8, Some(rect(0, 500, 1000, 300)), false, vec![text(9, 600)]);
        let lead = node(1, Some(rect(0, 200, 1100, 600)), false, vec![info, paragraph]);
        assert_eq!(go(&document(vec![lead, text(10, 1040)]), &[]).0, [4, 5, 10]);
    }

    #[test]
    fn a_box_half_as_tall_as_the_area_that_ends_above_it_is_looked_into() {
        // The area is 100 high and starts at row 1000.
        for (top, height, looked) in [
            (950, 50, true),
            (951, 49, false),
            (951, 50, false),
            (0, 50, true),
            (0, 1000, true),
            (0, 1001, false),
            (1100, 50, false),
        ] {
            // Beside the area's columns, so that no box here meets it.
            let facts = |text| Facts { id: None, password: Some(false), rect: Some(rect(0, top, 30, height)), text };
            assert_eq!(is_looked_into(&facts(false), &area()), looked, "{top} {height}");
            assert!(!is_looked_into(&facts(true), &area()), "a Text element, {top} {height}");
        }
        let nowhere = Facts { id: None, password: Some(false), rect: None, text: false };
        assert!(!is_looked_into(&nowhere, &area()));
    }

    /// A box that ends well above the area, with `children`.
    fn above(id: i32, children: Vec<Node>) -> Node {
        node(id, Some(rect(1000, 200, 100, 600)), false, children)
    }

    #[test]
    fn of_a_box_looked_into_only_what_meets_the_area_is_walked() {
        let out = |id, rect| node(id, rect, false, vec![text(20, 1020), text(21, 1020)]);
        let root = document(vec![above(
            1,
            vec![
                // Above, no rectangle, as big as the page, and beside the area: walked anywhere else.
                out(2, Some(rect(1000, 300, 100, 100))),
                out(3, None),
                out(4, Some(rect(0, -1500, 2000, 1500))),
                out(5, Some(rect(0, 900, 50, 500))),
                group(6, 1000, vec![text(7, 1000)]),
                text(8, 1040),
            ],
        )]);
        let (found, walked) = go(&root, &[]);
        assert_eq!((found, walked.elements), (vec![7, 8], 8), "nothing in the others is asked for");
    }

    #[test]
    fn looking_into_a_box_keeps_the_password_rule() {
        for password in [None, Some(true)] {
            let mut hidden = above(1, vec![text(2, 1020)]);
            hidden.facts.password = password;
            let mut field = group(4, 1000, vec![text(5, 1020)]);
            field.facts.password = password;
            let mut leaf = text(6, 1020);
            leaf.facts.password = password;
            let (found, walked) = go(&document(vec![hidden, above(3, vec![field, leaf, text(7, 1040)])]), &[]);
            assert_eq!((found, walked.passwords), (vec![7], 3), "{password:?}");
        }
    }

    #[test]
    fn an_only_child_of_a_box_looked_into_is_told_from_all_its_children() {
        let one = |children| go(&document(vec![above(1, children)]), &[]).1.leaves.remove(0);
        assert_eq!(one(vec![text(2, 1020)]).only_child_of, Some(vec![1]));
        assert_eq!(one(vec![text(2, 1020), text(3, 300)]).only_child_of, None);
    }

    #[test]
    fn empty_rectangle_is_walked() {
        let root = document(vec![node(1, None, false, vec![text(2, 1020)]), node(3, None, true, vec![])]);
        let (found, walked) = go(&root, &[]);
        assert_eq!((found, walked.without_rect), (vec![2], 1));
    }

    #[test]
    fn kept_box_is_walked() {
        let root = document(vec![group(1, 0, vec![text(2, 1020), text(3, 1300)])]);
        assert!(go(&root, &[]).0.is_empty());
        assert_eq!(go(&root, &[vec![1]]).0, [2]);
        // A leaf that is kept but lies outside has nothing to draw.
        assert!(go(&document(vec![text(1, 1300)]), &[vec![1]]).0.is_empty());
    }

    #[test]
    fn a_box_as_big_as_the_page_is_walked_wherever_it_lies() {
        // The page is 2000x1500: 80% is 1600x1200, and 130% of its height 1950.
        for (width, height, walked) in [
            (1600, 1200, true),
            (1599, 1200, false),
            (1600, 1199, false),
            (1600, 1950, true),
            (1600, 1951, false),
            (9000, 1500, true),
        ] {
            let far = rect(5000, -9000, width, height);
            assert_eq!(is_walked(Some(&far), &area(), &page()), walked, "{width}x{height}");
            // The box between has no rectangle, so looking into the far one finds nothing.
            let root = document(vec![node(1, Some(far), false, vec![node(3, None, false, vec![text(2, 1020)])])]);
            assert_eq!(!go(&root, &[]).0.is_empty(), walked, "{width}x{height}");
        }
    }

    #[test]
    fn a_tall_box_beside_the_area_is_walked() {
        // The area is 100 high, at rows 1000 to 1099.
        for (top, height, walked) in
            [(1000, 100, true), (1000, 99, false), (901, 100, true), (900, 100, false), (1099, 100, true), (1100, 100, false)]
        {
            for left in [0, 1900] {
                let beside = rect(left, top, 30, height);
                assert_eq!(is_walked(Some(&beside), &area(), &page()), walked, "{top} {height}");
            }
        }
    }

    #[test]
    fn unknown_password_drops_the_branch() {
        for password in [None, Some(true)] {
            let mut field = group(1, 1000, vec![text(2, 1020)]);
            field.facts.password = password;
            let mut leaf = text(3, 1020);
            leaf.facts.password = password;
            // As big as the page, and beside the area.
            let mut big = node(5, Some(rect(0, -1500, 2000, 1500)), false, vec![text(6, 1020)]);
            big.facts.password = password;
            let mut tall = node(7, Some(rect(0, 900, 50, 500)), false, vec![text(8, 1020)]);
            tall.facts.password = password;
            let mut empty = node(9, None, false, vec![text(10, 1020)]);
            empty.facts.password = password;
            // Being kept does not help.
            let kept: Vec<ElementId> = [1, 3, 5, 7, 9].map(|id| vec![id]).into();
            let (found, walked) = go(&document(vec![field, leaf, text(4, 1040), big, tall, empty]), &kept);
            assert_eq!((found, walked.passwords), (vec![4], 5), "{password:?}");
        }
    }

    #[test]
    fn text_with_children_is_no_leaf() {
        let link = node(1, Some(rect(1000, 1000, 50, 20)), true, vec![text(2, 1000)]);
        assert_eq!(go(&document(vec![link]), &[]).0, [2]);
        // Nor is something without children that is no Text, or the holder.
        assert!(go(&document(vec![group(1, 1000, vec![])]), &[]).0.is_empty());
        assert!(go(&node(0, Some(page()), true, vec![]), &[]).0.is_empty());
    }

    #[test]
    fn limits_stop_the_walk() {
        let root = document((1..=9).map(|i| text(i, 1020)).collect());
        let (found, walked) = go_with(&root, &[], 4, || false);
        assert_eq!((found, walked.cut), (vec![1, 2, 3, 4], true));
        let mut asked = 0;
        let (found, walked) = go_with(&root, &[], ELEMENTS_MAX, || {
            asked += 1;
            asked > 3
        });
        assert_eq!((found, walked.cut), (vec![1, 2], true));
        assert!(!go(&root, &[]).1.cut);
    }

    #[test]
    fn failed_call_drops_its_element_and_a_timeout_ends() {
        let mut bad = text(1, 1000);
        bad.gives = |_| Children::Failed;
        let (found, walked) = go(&document(vec![bad.clone(), text(2, 1020)]), &[]);
        assert_eq!((found, walked.failed, walked.timed_out), (vec![2], 1, false));
        bad.gives = |_| Children::TimedOut;
        let (found, walked) = go(&document(vec![text(2, 1020), bad, text(3, 1020)]), &[]);
        assert_eq!((found, walked.timed_out), (vec![2], true));
    }

    // ── The nine points ──────────────────────────────────────────────────────

    /// `find` with what the points give; also how often they were asked.
    fn find_with(root: &Node, kept: &[ElementId], late: bool, points: Option<Vec<ElementId>>) -> (Vec<i32>, usize, Walked<Node>) {
        let mut asked = 0;
        let walked = find((root, &root.facts), &area(), kept, || late, children, || {
            asked += 1;
            points
        });
        (ids(&walked.leaves), asked, walked)
    }

    #[test]
    fn points_are_asked_only_when_no_leaf_was_found() {
        let (found, asked, walked) = find_with(&document(vec![text(1, 1020)]), &[], false, Some(vec![]));
        assert_eq!((found, asked, walked.asked_points), (vec![1], 0, false));

        // In a small box that has scrolled away: only the points get past it.
        let hidden = document(vec![group(1, 0, vec![text(2, 1020)])]);
        let (found, asked, walked) = find_with(&hidden, &[], false, Some(vec![vec![1]]));
        assert_eq!((found, asked, walked.asked_points), (vec![2], 1, true));
        // Once, whatever they give.
        for more in [vec![], vec![vec![9]]] {
            let (found, asked, _) = find_with(&hidden, &[], false, Some(more));
            assert_eq!((found, asked), (vec![], 1));
        }
        // The way from the tracked point still counts in the second walk.
        let deep = document(vec![group(1, 0, vec![group(2, 0, vec![text(3, 1020)])])]);
        assert_eq!(find_with(&deep, &[vec![1]], false, Some(vec![vec![2]])).0, [3]);
    }

    #[test]
    fn a_timeout_asks_no_points_and_one_at_the_points_ends_the_read() {
        let mut root = document(vec![]);
        root.gives = |_| Children::TimedOut;
        let (_, asked, walked) = find_with(&root, &[], false, Some(vec![]));
        assert_eq!((asked, walked.timed_out), (0, true));
        let (_, asked, walked) = find_with(&document(vec![]), &[], false, None);
        assert_eq!((asked, walked.timed_out), (1, true));
    }

    #[test]
    fn the_time_limit_covers_both_walks() {
        let hidden = document(vec![group(1, 0, vec![text(2, 1020)])]);
        let (found, _, walked) = find_with(&hidden, &[], true, Some(vec![vec![1]]));
        assert!(found.is_empty() && walked.cut);
    }

    #[test]
    fn points_lie_in_the_middle_of_the_nine_parts() {
        let p = points(&rect(100, 0, 60, 600)).map(|p| (p.x, p.y));
        assert_eq!((p[0], p[1], p[4], p[8]), ((110, 100), (130, 100), (130, 300), (150, 500)));
    }

    // ── What counts, and in which order ──────────────────────────────────────

    #[test]
    fn an_only_child_is_accepted_by_its_parent() {
        let link = |children| node(1, Some(rect(1000, 1000, 50, 20)), true, children);
        let one = |root: Node| go(&root, &[]).1.leaves.remove(0);

        let alone = one(document(vec![link(vec![text(2, 1000)]), text(3, 1040)]));
        assert_eq!(alone.only_child_of, Some(vec![1]));
        assert!(accepts(&alone, Some(&vec![2])), "its own text");
        assert!(accepts(&alone, Some(&vec![1])), "a link's text");
        assert!(!accepts(&alone, Some(&vec![0])), "anything further up");
        assert!(!accepts(&alone, None), "can't tell");

        // One of two, also when the other one is dropped or lies outside.
        let mut field = text(3, 1000);
        field.facts.password = Some(true);
        for other in [text(3, 1000), text(3, 1300), field] {
            let leaf = one(document(vec![link(vec![text(2, 1000), other])]));
            assert_eq!(leaf.only_child_of, None);
            assert!(accepts(&leaf, Some(&vec![2])));
            assert!(!accepts(&leaf, Some(&vec![1])));
        }
    }

    #[test]
    fn an_unknown_id_is_not_accepted() {
        let mut leaf = text(2, 1000);
        leaf.facts.id = None;
        let mut link = group(1, 1000, vec![leaf]);
        let leaf = go(&document(vec![link.clone()]), &[]).1.leaves.remove(0);
        assert!(!accepts(&leaf, Some(&vec![1])) && !accepts(&leaf, None));
        // The parent's is unknown.
        link.children = vec![text(2, 1000)];
        link.facts.id = None;
        let leaf = go(&document(vec![link]), &[]).1.leaves.remove(0);
        assert!(!accepts(&leaf, None));
        assert!(accepts(&leaf, Some(&vec![2])));
    }

    #[test]
    fn the_view_is_read_first_from_the_target_out() {
        let leaf = |id, left, top| Leaf { node: (), id: Some(vec![id]), rect: rect(left, top, 20, 10), only_child_of: None };
        let view = rect(100, 100, 100, 100);
        let leaves = vec![
            leaf(1, 0, 150),
            leaf(2, 110, 110),
            leaf(3, 170, 150),
            leaf(4, 60, 150),
            leaf(5, 140, 150),
            // On the view's edge, one pixel in it.
            leaf(6, 81, 100),
        ];
        let (seen, around) = in_order(leaves, &view, ScreenPoint { x: 150, y: 155 });
        let ids = |leaves: &[Leaf<()>]| leaves.iter().map(|l| l.id.as_ref().unwrap()[0]).collect::<Vec<_>>();
        assert_eq!((ids(&seen), ids(&around)), (vec![5, 3, 2, 6], vec![4, 1]));
    }

    // ── Areas and lines ──────────────────────────────────────────────────────

    #[test]
    fn margin_is_half_a_view_on_every_side_cut_to_the_holder() {
        let view = rect(100, 100, 100, 50);
        assert_eq!(with_margin(&view), rect(50, 75, 200, 100));
        assert_eq!(read_area(&view, &rect(0, 90, 500, 500)), Some(rect(50, 90, 200, 85)));
        assert_eq!(read_area(&view, &rect(250, 0, 500, 500)), None);
    }

    #[test]
    fn joins_neighbours_on_one_row_only() {
        assert_eq!(joined(&[rect(50, 11, 20, 18), rect(10, 10, 38, 20)]), Some(rect(10, 10, 60, 20)));
        assert_eq!(joined(&[rect(10, 10, 40, 20), rect(10, 30, 40, 20)]), None);
        assert_eq!(joined(&[rect(10, 10, 40, 20), rect(200, 10, 40, 20)]), None);
        assert_eq!(joined(&[]), None);
    }

    #[test]
    fn one_pixel_rectangle_goes_with_its_space() {
        let (before, line) = (rect(90, 100, 1, 20), rect(0, 120, 50, 20));
        assert_eq!(without_slivers(&[before, line]), (vec![line], true));
        assert_eq!(without_slivers(&[line, before]), (vec![line], false));
        assert_eq!(without_slivers(&[]), (vec![], false));
        assert_eq!(line_text(" second line \r\n", true), "second line ");
        assert_eq!(line_text(" indented", false), " indented");
    }
}
