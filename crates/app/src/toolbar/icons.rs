//! The toolbar's icons. They are our own, drawn in code, so they are sharp at every size and take
//! the button's colours.
//!
//! Made for low vision: solid shapes, strokes that grow with the icon, one idea each, and a
//! different shape for each, so none is told apart by colour alone. An icon is decoration: the
//! button that shows it carries the name, the role and the state for screen readers.

use cv_core::{DisplayMode, Edge};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

/// Every icon is laid out on a square of this many units.
const GRID: f32 = 24.0;
/// The width of a normal stroke, in units.
const LINE: f32 = 2.6;
/// The width of a stroke that is an icon's main shape.
const BOLD: f32 = 3.6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Icon {
    /// Three bars.
    Menu,
    /// A magnifying glass, crossed out when the magnifier is off.
    Magnifier { on: bool },
    /// A screen on its stand, filled where the magnified view is.
    Window(DisplayMode),
    /// A disc, half filled.
    Colour,
    /// A picture in its frame: hills and a sun.
    Picture,
    /// The mouse pointer.
    Pointer,
    /// A block in the corners of a frame.
    Focus,
    /// A loudspeaker with two waves.
    Speech,
    /// A key with a letter on it, sounding.
    TypingEcho,
    /// A mouse, sounding.
    MouseEcho,
    /// A text cursor, sounding.
    Caret,
    /// An open book.
    Reading,
    /// The arrow of a split button: down when its settings are closed, up when they are open.
    Arrow { open: bool },
    /// A bar at the bottom.
    Minimise,
    /// A cross.
    Exit,
}

/// The two colours of an icon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colours {
    /// The icon itself. Must be opaque: shapes overlap.
    pub ink: Color32,
    /// What the icon stands on, for the parts cut out of it.
    pub ground: Color32,
}

impl Icon {
    /// Draws the icon in the largest square in the middle of `rect`.
    pub fn paint(self, painter: &Painter, rect: Rect, colours: Colours) {
        painter.extend(self.shapes(rect, colours));
    }

    fn shapes(self, rect: Rect, colours: Colours) -> Vec<Shape> {
        let mut pen = Pen::new(rect, colours);
        match self {
            Self::Menu => {
                for y in [5.0, 12.0, 19.0] {
                    pen.line(&[(4.0, y), (20.0, y)], BOLD);
                }
            }
            Self::Magnifier { on } => {
                pen.ring((10.0, 10.0), 7.4, 3.2);
                pen.line(&[(15.6, 15.6), (20.4, 20.4)], 4.2);
                if !on {
                    pen.cut_line((18.2, 1.8), (1.8, 18.2), 2.8);
                }
            }
            Self::Window(mode) => {
                pen.frame((1.5, 2.5), (22.5, 18.0), LINE);
                pen.block((10.0, 18.0), (14.0, 20.0));
                pen.block((6.0, 19.6), (18.0, 22.4));
                match mode {
                    DisplayMode::Fullscreen => pen.block((5.8, 6.8), (18.2, 13.7)),
                    DisplayMode::Docked(Edge::Top) => pen.block((2.0, 3.0), (22.0, 9.6)),
                    DisplayMode::Docked(Edge::Bottom) => pen.block((2.0, 10.9), (22.0, 17.5)),
                    DisplayMode::Docked(Edge::Left) => pen.block((2.0, 3.0), (10.6, 17.5)),
                    DisplayMode::Docked(Edge::Right) => pen.block((13.4, 3.0), (22.0, 17.5)),
                }
            }
            Self::Colour => {
                pen.ring((12.0, 12.0), 9.4, 3.0);
                pen.polygon(&arc((12.0, 12.0), 9.4, 90.0, 270.0));
            }
            Self::Picture => {
                pen.frame((1.5, 3.0), (22.5, 21.0), LINE);
                pen.polygon(&[(5.4, 17.2), (10.4, 9.4), (15.4, 17.2)]);
                pen.polygon(&[(12.0, 17.2), (15.8, 12.6), (19.2, 17.2)]);
                pen.polygon(&arc((16.6, 8.8), 1.9, 0.0, 360.0));
            }
            Self::Pointer => {
                // The head, then the tail.
                pen.polygon(&[(5.2, 1.4), (5.2, 19.0), (18.6, 14.0)]);
                pen.polygon(&[(9.3, 14.0), (13.1, 12.4), (17.1, 21.0), (13.3, 22.6)]);
            }
            Self::Focus => {
                pen.block((8.0, 8.0), (16.0, 16.0));
                for (x, dx) in [(3.0, 4.2), (21.0, -4.2)] {
                    for (y, dy) in [(3.0, 4.2), (21.0, -4.2)] {
                        pen.line(&[(x + dx, y), (x, y), (x, y + dy)], 3.0);
                    }
                }
            }
            Self::Speech => {
                pen.block((1.5, 8.4), (6.5, 15.6));
                pen.polygon(&[(5.0, 8.4), (11.6, 3.0), (11.6, 21.0), (5.0, 15.6)]);
                pen.line(&arc((11.0, 12.0), 5.4, -45.0, 45.0), LINE);
                pen.line(&arc((11.0, 12.0), 10.2, -48.0, 48.0), LINE);
            }
            Self::TypingEcho => {
                pen.round_block((1.2, 4.0), (14.4, 20.0), 2.6);
                pen.cut(&[(4.4, 16.4), (7.8, 7.4), (11.2, 16.4)], 2.2);
                pen.cut(&[(5.4, 13.6), (10.2, 13.6)], 2.0);
                pen.waves();
            }
            Self::MouseEcho => {
                pen.round_block((1.6, 2.5), (14.0, 21.5), 6.2);
                pen.cut(&[(7.8, 2.4), (7.8, 10.6)], 1.8);
                pen.cut(&[(2.4, 10.6), (13.2, 10.6)], 1.8);
                pen.waves();
            }
            Self::Caret => {
                pen.line(&[(7.6, 4.4), (7.6, 19.6)], BOLD);
                for y in [3.4, 20.6] {
                    pen.line(&[(3.0, y), (12.2, y)], LINE);
                }
                pen.waves();
            }
            Self::Reading => {
                for side in [-1.0, 1.0] {
                    let at = |x: f32, y: f32| (12.0 + side * x, y);
                    pen.line(&[at(0.0, 6.4), at(4.0, 4.2), at(9.4, 4.2), at(9.4, 17.6), at(4.0, 17.6), at(0.0, 19.8)], LINE);
                }
                pen.line(&[(12.0, 6.4), (12.0, 19.8)], LINE);
            }
            Self::Arrow { open } => {
                let (base, tip) = if open { (17.0, 7.0) } else { (7.0, 17.0) };
                pen.polygon(&[(3.0, base), (21.0, base), (12.0, tip)]);
            }
            Self::Minimise => pen.line(&[(4.0, 18.5), (20.0, 18.5)], 4.2),
            Self::Exit => {
                pen.line(&[(4.8, 4.8), (19.2, 19.2)], 4.2);
                pen.line(&[(19.2, 4.8), (4.8, 19.2)], 4.2);
            }
        }
        pen.shapes
    }
}

/// A point on the grid.
type At = (f32, f32);

/// The points of an arc, in degrees clockwise from the right, one at least every 8 degrees.
fn arc(centre: At, radius: f32, from: f32, to: f32) -> Vec<At> {
    let steps = ((to - from) / 8.0).ceil() as usize;
    (0..=steps)
        .map(|i| {
            let angle = (from + (to - from) * i as f32 / steps as f32).to_radians();
            (centre.0 + radius * angle.cos(), centre.1 + radius * angle.sin())
        })
        .collect()
}

/// Collects shapes given in grid units.
struct Pen {
    origin: Pos2,
    unit: f32,
    colours: Colours,
    shapes: Vec<Shape>,
}

impl Pen {
    fn new(rect: Rect, colours: Colours) -> Self {
        let side = rect.width().min(rect.height()).max(0.0);
        Self { origin: rect.center() - vec2(side, side) / 2.0, unit: side / GRID, colours, shapes: Vec::new() }
    }

    fn at(&self, (x, y): At) -> Pos2 {
        pos2(self.origin.x + x * self.unit, self.origin.y + y * self.unit)
    }

    /// A line with round ends.
    fn line(&mut self, points: &[At], width: f32) {
        self.stroke(points, width, self.colours.ink);
    }

    /// The same, cut out of what is already there.
    fn cut(&mut self, points: &[At], width: f32) {
        self.stroke(points, width, self.colours.ground);
    }

    /// A line across the icon with a gap on both sides of it.
    fn cut_line(&mut self, from: At, to: At, width: f32) {
        self.cut(&[from, to], width + 2.8);
        self.line(&[from, to], width);
    }

    fn stroke(&mut self, points: &[At], width: f32, colour: Color32) {
        let [first, second, ..] = points else { return };
        let [.., before, last] = points else { return };
        // The half disc past `end`, seen from `from`.
        let cap = |from: &At, end: &At| {
            let ahead = (end.1 - from.1).atan2(end.0 - from.0).to_degrees();
            arc(*end, width / 2.0, ahead - 90.0, ahead + 90.0)
        };
        let (start, finish) = (cap(second, first), cap(before, last));
        if points.len() == 2 {
            // One shape, so nothing shows where the ends meet the line.
            self.fill(&[start, finish].concat(), colour);
            return;
        }
        self.fill(&start, colour);
        self.fill(&finish, colour);
        let points = points.iter().map(|&p| self.at(p)).collect();
        self.shapes.push(Shape::line(points, Stroke::new(width * self.unit, colour)));
    }

    /// `radius` is that of the middle of the line.
    fn ring(&mut self, centre: At, radius: f32, width: f32) {
        let stroke = Stroke::new(width * self.unit, self.colours.ink);
        // egui draws a circle's line outside its radius.
        self.shapes.push(Shape::circle_stroke(self.at(centre), (radius - width / 2.0) * self.unit, stroke));
    }

    /// A filled shape. It must be convex.
    fn polygon(&mut self, points: &[At]) {
        self.fill(points, self.colours.ink);
    }

    fn fill(&mut self, points: &[At], colour: Color32) {
        // Two points in one place, as where two arcs meet, have no direction between them, and egui
        // then draws a spike.
        let near = |a: &mut At, b: &mut At| (a.0 - b.0).hypot(a.1 - b.1) < 0.01;
        let mut points = points.to_vec();
        points.dedup_by(near);
        if let [first, .., last] = points.as_mut_slice() && near(first, last) {
            points.pop();
        }
        let points = points.iter().map(|&p| self.at(p)).collect();
        self.shapes.push(Shape::convex_polygon(points, colour, Stroke::NONE));
    }

    fn block(&mut self, (x0, y0): At, (x1, y1): At) {
        self.polygon(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
    }

    fn round_block(&mut self, (x0, y0): At, (x1, y1): At, r: f32) {
        let mut points = arc((x0 + r, y0 + r), r, 180.0, 270.0);
        points.extend(arc((x1 - r, y0 + r), r, 270.0, 360.0));
        points.extend(arc((x1 - r, y1 - r), r, 0.0, 90.0));
        points.extend(arc((x0 + r, y1 - r), r, 90.0, 180.0));
        self.polygon(&points);
    }

    /// The outline of a rectangle, inside its edges.
    fn frame(&mut self, (x0, y0): At, (x1, y1): At, width: f32) {
        self.block((x0, y0), (x1, y0 + width));
        self.block((x0, y1 - width), (x1, y1));
        self.block((x0, y0), (x0 + width, y1));
        self.block((x1 - width, y0), (x1, y1));
    }

    /// Two sound waves on the right, for whatever stands on the left and speaks.
    fn waves(&mut self) {
        self.line(&arc((9.0, 12.0), 8.8, -24.0, 24.0), LINE);
        self.line(&arc((9.0, 12.0), 13.1, -33.0, 33.0), LINE);
    }
}

#[cfg(test)]
mod tests;
