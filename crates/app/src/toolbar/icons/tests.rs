use egui::{Align2, ColorImage, FontId, Vec2};

use super::super::picture;
use super::*;

/// Every icon, with its name in the pictures.
const ALL: [(&str, Icon); 21] = [
    ("Menu", Icon::Menu),
    ("Magnifier on", Icon::Magnifier { on: true }),
    ("Magnifier off", Icon::Magnifier { on: false }),
    ("Window, full", Icon::Window(DisplayMode::Fullscreen)),
    ("Window, docked top", Icon::Window(DisplayMode::Docked(Edge::Top))),
    ("Window, docked bottom", Icon::Window(DisplayMode::Docked(Edge::Bottom))),
    ("Window, docked left", Icon::Window(DisplayMode::Docked(Edge::Left))),
    ("Window, docked right", Icon::Window(DisplayMode::Docked(Edge::Right))),
    ("Colour", Icon::Colour),
    ("Picture", Icon::Picture),
    ("Pointer", Icon::Pointer),
    ("Focus", Icon::Focus),
    ("Speech", Icon::Speech),
    ("Typing echo", Icon::TypingEcho),
    ("Mouse echo", Icon::MouseEcho),
    ("Text cursor", Icon::Caret),
    ("Follow word", Icon::Reading),
    ("Arrow, closed", Icon::Arrow { open: false }),
    ("Arrow, open", Icon::Arrow { open: true }),
    ("Minimise", Icon::Minimise),
    ("Exit", Icon::Exit),
];

const SIZES: [usize; 3] = [24, 48, 96];
const WHITE_ON_BLACK: Colours = Colours { ink: Color32::WHITE, ground: Color32::BLACK };

/// `icon` in white on black, `size` pixels large in the middle of a picture twice as large.
fn drawn(icon: Icon, size: usize) -> ColorImage {
    let rect = Rect::from_min_size(pos2(size as f32 / 2.0, size as f32 / 2.0), Vec2::splat(size as f32));
    picture::draw([size * 2, size * 2], Color32::BLACK, |p| icon.paint(p, rect, WHITE_ON_BLACK))
}

/// How much of the icon's square is ink, and the edges of the ink, all as parts of the square.
fn measure(picture: &ColorImage) -> (f32, Rect) {
    let [width, height] = picture.size;
    let size = width as f32 / 2.0;
    let (mut ink, mut edges) = (0.0, Rect::NOTHING);
    for y in 0..height {
        for x in 0..width {
            let light = f32::from(picture[(x, y)].r()) / 255.0;
            ink += light;
            if light >= 0.5 {
                edges.extend_with(pos2(x as f32, y as f32));
                edges.extend_with(pos2(x as f32 + 1.0, y as f32 + 1.0));
            }
        }
    }
    let part = |p: Pos2| ((p - vec2(size / 2.0, size / 2.0)).to_vec2() / size).to_pos2();
    (ink / (size * size), Rect::from_min_max(part(edges.min), part(edges.max)))
}

#[test]
fn every_icon_draws_something() {
    for (name, icon) in ALL {
        for size in SIZES {
            let (ink, _) = measure(&drawn(icon, size));
            assert!((0.1..0.7).contains(&ink), "{name} at {size}: {ink} of the square is ink");
        }
    }
}

#[test]
fn every_icon_stays_inside_its_square() {
    for (name, icon) in ALL {
        for size in SIZES {
            let picture = drawn(icon, size);
            let inside = size / 2..size / 2 + size;
            for y in 0..size * 2 {
                for x in 0..size * 2 {
                    if !(inside.contains(&x) && inside.contains(&y)) {
                        assert_eq!(picture[(x, y)], Color32::BLACK, "{name} at {size}: ink at {x}, {y}");
                    }
                }
            }
        }
    }
}

/// The strokes grow with the icon: the same part of the square is ink, up to the same edges.
#[test]
fn every_icon_scales() {
    for (name, icon) in ALL {
        let (ink, edges) = measure(&drawn(icon, 96));
        for size in [24, 48] {
            let (small_ink, small_edges) = measure(&drawn(icon, size));
            assert!((ink - small_ink).abs() < 0.02, "{name} at {size}: {small_ink} ink, {ink} at 96");
            // One pixel of the small picture, and what rounding adds.
            let slack = 1.05 / size as f32;
            let off = (edges.min - small_edges.min).abs().max((edges.max - small_edges.max).abs());
            assert!(off.x <= slack && off.y <= slack, "{name} at {size}: {small_edges:?}, {edges:?} at 96");
        }
    }
}

/// In one colour, so by shape alone.
#[test]
fn every_icon_has_its_own_shape() {
    const SIZE: usize = 32;
    let pictures = ALL.map(|(name, icon)| (name, drawn(icon, SIZE)));
    for (i, (name, picture)) in pictures.iter().enumerate() {
        for (other_name, other) in &pictures[i + 1..] {
            let differs: f32 =
                picture.pixels.iter().zip(&other.pixels).map(|(a, b)| f32::from(a.r().abs_diff(b.r())) / 255.0).sum();
            let differs = differs / (SIZE * SIZE) as f32;
            assert!(differs > 0.08, "{name} and {other_name} differ in {differs} of the square");
        }
    }
}

#[test]
fn an_icon_uses_only_the_colours_it_is_given() {
    let ground = Color32::from_rgb(0x9C, 0xCB, 0xFF);
    for (name, icon) in ALL {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(48.0));
        let picture = picture::draw([48, 48], ground, |p| icon.paint(p, rect, Colours { ink: ground, ground }));
        let same = |c: &Color32| c.to_array().iter().zip(ground.to_array()).all(|(a, b)| a.abs_diff(b) <= 2);
        assert!(picture.pixels.iter().all(same), "{name} has a colour of its own");
    }
}

#[test]
fn an_icon_sits_in_the_middle_of_a_rectangle_that_is_not_square() {
    let square = drawn(Icon::Pointer, 48);
    for rect in [Rect::from_min_size(pos2(0.0, 24.0), vec2(96.0, 48.0)), Rect::from_min_size(pos2(24.0, 0.0), vec2(48.0, 96.0))] {
        let picture = picture::draw([96, 96], Color32::BLACK, |p| Icon::Pointer.paint(p, rect, WHITE_ON_BLACK));
        assert!(picture == square, "{rect:?}");
    }
}

/// Not a check: saves pictures of all icons in the folder `CV_ICON_SHEETS`, to be looked at.
#[test]
#[ignore = "writes pictures to the folder CV_ICON_SHEETS"]
fn contact_sheets() {
    use eframe::icon_data::IconDataExt;

    let folder = std::path::PathBuf::from(std::env::var_os("CV_ICON_SHEETS").expect("CV_ICON_SHEETS names a folder"));
    let rgb = Color32::from_rgb;
    // Behind everything, a button that is off, one that is on, and the ink on each.
    let themes = [
        ("dark", rgb(0x1B, 0x1D, 0x21), rgb(0x2B, 0x2F, 0x36), Color32::WHITE, rgb(0x9C, 0xCB, 0xFF), rgb(0x08, 0x14, 0x24)),
        ("light", rgb(0xF1, 0xF3, 0xF6), Color32::WHITE, rgb(0x10, 0x13, 0x18), rgb(0x0B, 0x4A, 0x94), Color32::WHITE),
        ("high-contrast", Color32::BLACK, Color32::BLACK, Color32::WHITE, rgb(0xFF, 0xFF, 0x00), Color32::BLACK),
    ];
    const COLUMNS: usize = 4;
    const CELL: Vec2 = vec2(330.0, 158.0);
    let size = [CELL.x as usize * COLUMNS + 10, CELL.y as usize * ALL.len().div_ceil(COLUMNS) + 10];
    for (theme, window, button, ink, on, on_ink) in themes {
        let sheet = picture::draw(size, window, |p| {
            for (i, (name, icon)) in ALL.into_iter().enumerate() {
                let corner = pos2((i % COLUMNS) as f32 * CELL.x + 10.0, (i / COLUMNS) as f32 * CELL.y + 10.0);
                let cell = Rect::from_min_size(corner, CELL - vec2(10.0, 10.0));
                p.rect_filled(cell, 0.0, button);
                p.text(cell.left_top() + vec2(10.0, 6.0), Align2::LEFT_TOP, name, FontId::proportional(20.0), ink);
                let mut left = cell.left() + 10.0;
                for (size, colours, ground) in [(32.0, ink, button), (48.0, ink, button), (96.0, ink, button), (48.0, on_ink, on)] {
                    let rect = Rect::from_min_size(pos2(left, cell.bottom() - 58.0 - size / 2.0), Vec2::splat(size));
                    if ground == on {
                        p.rect_filled(rect.expand(8.0), 0.0, on);
                    }
                    icon.paint(p, rect, Colours { ink: colours, ground });
                    left += size + 24.0;
                }
            }
        });
        let rgba = sheet.pixels.iter().flat_map(|c| c.to_array()).collect();
        let png = egui::IconData { rgba, width: size[0] as u32, height: size[1] as u32 }.to_png_bytes().unwrap();
        std::fs::write(folder.join(format!("15.4-icons-{theme}.png")), png).unwrap();
    }
}
