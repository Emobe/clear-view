//! The toolbar's window as big as what it shows (ADR 0074, 0075). Only the sums: app.rs asks egui and
//! Windows where the window is, and sends the commands.

use egui::{Pos2, Rect, Vec2, ViewportCommand, vec2};

use crate::toolbar::look::{MIN_SIZE, WIDTH};

/// Where the window is, in points at `zoom`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// egui's zoom factor, which is the toolbar's size.
    pub zoom: f32,
    /// The corner of the whole window, with its title bar and borders.
    pub corner: Pos2,
    /// Its size inside them.
    pub inner: Vec2,
    /// The size of the title bar and borders together.
    pub frame: Vec2,
    /// The part of the screen the taskbar leaves free. `None` when it is not known.
    pub free: Option<Rect>,
}

/// What the window was last made to fit.
#[derive(Debug)]
pub struct Fit {
    /// The width it should have: the first one, or the one the user gave it.
    width: f32,
    /// The width it got. Less than `width` when the screen has no room for that.
    got: f32,
    /// The zoom factor it was made for.
    zoom: Option<f32>,
    /// The height it was made for.
    height: Option<f32>,
}

impl Default for Fit {
    fn default() -> Self {
        Self { width: WIDTH, got: WIDTH, zoom: None, height: None }
    }
}

impl Fit {
    /// Makes the window as tall as `wanted` when that changes: a settings area opened or closed. When
    /// the toolbar's size changes, its width grows and shrinks with it, so the rows of buttons stay as
    /// they are. Between changes the window's size is the user's. A window that would leave the
    /// screen moves back onto it.
    pub fn next(&mut self, at: Place, wanted: f32) -> Vec<ViewportCommand> {
        let mut commands = Vec::new();
        let mut corner = at.corner;
        if self.zoom != Some(at.zoom) {
            if let Some(old) = self.zoom {
                let now = at.inner.x * at.zoom / old;
                if (now - self.got).abs() > 2.0 {
                    self.width = now;
                }
            }
            self.zoom = Some(at.zoom);
            self.height = None;
            let room = at.free.map_or(Vec2::INFINITY, |f| (f.size() - at.frame).floor());
            // First, or the old smallest size would hold a window that shrinks.
            commands.push(ViewportCommand::MinInnerSize(MIN_SIZE.min(room)));
            let free = at.free.map(|f| (f.left(), f.right()));
            (self.got, corner.x) = span(corner.x, at.frame.x, self.width, MIN_SIZE.x, free);
            if (self.got - at.inner.x).abs() > 1.0 {
                // Its height comes in the next frame: what it shows is laid out for the old width.
                commands.push(ViewportCommand::InnerSize(vec2(self.got, at.inner.y)));
                if corner != at.corner {
                    commands.push(ViewportCommand::OuterPosition(corner));
                }
                return commands;
            }
        }
        if self.height.is_some_and(|h| (h - wanted).abs() <= 1.0) {
            return commands;
        }
        self.height = Some(wanted);
        let free = at.free.map(|f| (f.top(), f.bottom()));
        let height;
        (height, corner.y) = span(corner.y, at.frame.y, wanted, MIN_SIZE.y, free);
        commands.push(ViewportCommand::InnerSize(vec2(at.inner.x, height)));
        if corner != at.corner {
            commands.push(ViewportCommand::OuterPosition(corner));
        }
        commands
    }
}

/// The length inside a window that starts at `start` and should be `wanted` long, and where it has to
/// start to end inside `free`. `frame`: the length of its borders. Both ways, across and down.
fn span(start: f32, frame: f32, wanted: f32, smallest: f32, free: Option<(f32, f32)>) -> (f32, f32) {
    let wanted = wanted.max(smallest);
    let Some((first, last)) = free else { return (wanted.round(), start) };
    let length = wanted.round().min((last - first - frame).floor());
    let over = start + frame + length - last;
    (length, if over > 0.0 { (start - over).max(first).min(start) } else { start })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    const FRAME: Vec2 = vec2(16.0, 39.0);
    /// The first width here, so that the sums don't change with `WIDTH`.
    const WIDE: f32 = 960.0;

    /// A window and its screen in pixels, which does what the commands say, as winit does: with the
    /// zoom factor in every number.
    struct Desk {
        fit: Fit,
        zoom: f32,
        corner: Pos2,
        inner: Vec2,
        smallest: Vec2,
        free: Rect,
    }

    impl Desk {
        fn new(corner: Pos2) -> Self {
            let free = Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1040.0));
            let fit = Fit { width: WIDE, got: WIDE, ..Fit::default() };
            Self { fit, zoom: 1.0, corner, inner: vec2(WIDE, 240.0), smallest: MIN_SIZE, free }
        }

        /// Frames until nothing changes. `content`: how tall the content is in points when it is
        /// `width` points wide.
        fn settle(&mut self, content: impl Fn(f32) -> f32) {
            for _ in 0..4 {
                let z = self.zoom;
                let at = Place {
                    zoom: z,
                    corner: self.corner / z,
                    inner: self.inner / z,
                    frame: FRAME / z,
                    free: Some(self.free / z),
                };
                for command in self.fit.next(at, content(self.inner.x / z)) {
                    match command {
                        ViewportCommand::MinInnerSize(s) => self.smallest = s * z,
                        ViewportCommand::InnerSize(s) => self.inner = (s * z).max(self.smallest),
                        ViewportCommand::OuterPosition(p) => self.corner = p * z,
                        other => panic!("{other:?}"),
                    }
                }
            }
        }

        fn size(&self) -> (f32, f32) {
            (self.inner.x, self.inner.y)
        }
    }

    /// One row of buttons from 900 points on, else two.
    fn rows(width: f32) -> f32 {
        if width >= 900.0 { 220.0 } else { 330.0 }
    }

    #[test]
    fn the_window_grows_downward_and_moves_up_only_when_it_must() {
        let free = Some((0.0, 1040.0));
        assert_eq!(span(200.0, 30.0, 500.0, 190.0, free), (500.0, 200.0));
        assert_eq!(span(700.0, 30.0, 500.0, 190.0, free), (500.0, 510.0));
        // Too tall for the screen: all of it, and the content scrolls.
        assert_eq!(span(200.0, 30.0, 3000.0, 190.0, free), (1010.0, 0.0));
        // Never smaller than the smallest, unless the screen is.
        assert_eq!(span(200.0, 30.0, 50.0, 190.0, free), (190.0, 200.0));
        assert_eq!(span(0.0, 30.0, 50.0, 190.0, Some((0.0, 150.0))), (120.0, 0.0));
        // A monitor above the first one.
        assert_eq!(span(-300.0, 30.0, 500.0, 190.0, Some((-1080.0, -40.0))), (500.0, -570.0));
        // Already past the edge: it does not jump forward.
        assert_eq!(span(-8.0, 16.0, 3000.0, 190.0, free), (1024.0, -8.0));
        assert_eq!(span(200.0, 30.0, 500.0, 190.0, None), (500.0, 200.0));
    }

    #[test]
    fn a_settings_area_changes_the_height_only() {
        let mut desk = Desk::new(pos2(100.0, 100.0));
        desk.settle(rows);
        assert_eq!((desk.size(), desk.corner), ((960.0, 220.0), pos2(100.0, 100.0)));
        // The user makes it narrower, which stays when an area opens and closes.
        desk.inner = vec2(920.0, 400.0);
        desk.settle(rows);
        assert_eq!(desk.size(), (920.0, 400.0));
        desk.settle(|w| rows(w) + 200.0);
        assert_eq!(desk.size(), (920.0, 420.0));
        desk.settle(rows);
        assert_eq!((desk.size(), desk.corner), ((920.0, 220.0), pos2(100.0, 100.0)));
    }

    #[test]
    fn a_bigger_toolbar_is_wider_too_and_shrinks_back() {
        let mut desk = Desk::new(pos2(100.0, 100.0));
        desk.settle(rows);
        desk.zoom = 1.5;
        desk.settle(rows);
        assert_eq!((desk.size(), desk.corner), ((1440.0, 330.0), pos2(100.0, 100.0)));
        assert_eq!(desk.smallest, MIN_SIZE * 1.5);
        desk.zoom = 1.0;
        desk.settle(rows);
        assert_eq!((desk.size(), desk.smallest), ((960.0, 220.0), MIN_SIZE));
    }

    /// 960 points at 2 times are 1920 pixels, and the borders need 16 more.
    #[test]
    fn the_largest_takes_what_the_screen_has_and_gives_it_back() {
        let mut desk = Desk::new(pos2(100.0, 700.0));
        desk.settle(rows);
        desk.zoom = 2.0;
        desk.settle(rows);
        assert_eq!(desk.size(), (1904.0, 440.0));
        assert_eq!(desk.corner, pos2(0.0, 1040.0 - 39.0 - 440.0), "only as far up as one row needs");
        desk.zoom = 1.0;
        desk.settle(rows);
        assert_eq!(desk.size(), (960.0, 220.0), "not the 952 there was room for");
    }

    #[test]
    fn the_users_own_width_grows_and_shrinks_as_well() {
        let mut desk = Desk::new(pos2(0.0, 0.0));
        desk.settle(rows);
        desk.inner.x = 600.0;
        desk.zoom = 1.5;
        desk.settle(rows);
        assert_eq!(desk.size(), (900.0, 495.0));
        desk.zoom = 1.0;
        desk.settle(rows);
        assert_eq!(desk.size(), (600.0, 330.0));
    }

    #[test]
    fn a_small_screen_holds_the_whole_window() {
        let mut desk = Desk::new(pos2(50.0, 50.0));
        desk.free = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 340.0));
        desk.settle(rows);
        desk.zoom = 2.0;
        desk.settle(rows);
        assert_eq!((desk.size(), desk.corner), ((784.0, 300.0), Pos2::ZERO));
    }

    /// A start with a saved size: the window is made that big, and the zoom factor is there at once.
    #[test]
    fn a_start_at_a_bigger_size_takes_one_frame() {
        let mut fit = Fit::default();
        let place = Place {
            zoom: 1.5,
            corner: pos2(10.0, 10.0),
            inner: vec2(WIDTH, 240.0),
            frame: FRAME / 1.5,
            free: Some(Rect::from_min_max(Pos2::ZERO, pos2(1280.0, 693.0))),
        };
        assert_eq!(
            fit.next(place, 220.0),
            [ViewportCommand::MinInnerSize(MIN_SIZE), ViewportCommand::InnerSize(vec2(WIDTH, 220.0))]
        );
        assert_eq!(fit.next(Place { inner: vec2(WIDTH, 220.0), ..place }, 220.0), []);
    }

    #[test]
    fn a_window_whose_place_is_not_known_still_gets_its_size() {
        let place = Place { zoom: 2.0, corner: Pos2::ZERO, inner: vec2(WIDTH, 240.0), frame: Vec2::ZERO, free: None };
        let commands = Fit::default().next(place, 500.0);
        assert_eq!(commands[1..], [ViewportCommand::InnerSize(vec2(WIDTH, 500.0))]);
    }
}
