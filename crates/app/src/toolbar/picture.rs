//! Draws egui's shapes into a picture on the CPU, for tests: no window and no graphics card.

use egui::epaint::{ClippedPrimitive, ImageData, ImageDelta, Primitive, Vertex};
use egui::{Color32, ColorImage, Context, Painter, RawInput, Rect, Vec2};

/// The picture of what `draw` paints on `ground`, `size` pixels large at 1 pixel a point.
pub fn draw(size: [usize; 2], ground: Color32, draw: impl Fn(&Painter)) -> ColorImage {
    let ctx = Context::default();
    let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(size[0] as f32, size[1] as f32));
    let mut output = ctx.run_ui(RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| draw(ui.painter()));

    // Only the font texture is used. It comes whole first, then in patches.
    let mut font = ColorImage::default();
    for (_, deltas) in output.textures_delta.set.drain() {
        for ImageDelta { image: ImageData::Color(image), pos, .. } in deltas {
            match pos {
                None => font = ColorImage::clone(&image),
                Some([left, top]) => {
                    for y in 0..image.size[1] {
                        for x in 0..image.size[0] {
                            font[(left + x, top + y)] = image[(x, y)];
                        }
                    }
                }
            }
        }
    }

    let mut picture = ColorImage::filled(size, ground);
    for ClippedPrimitive { clip_rect, primitive } in ctx.tessellate(output.shapes, output.pixels_per_point) {
        let Primitive::Mesh(mesh) = primitive else { continue };
        for corners in mesh.indices.as_chunks::<3>().0 {
            triangle(&mut picture, &font, clip_rect, corners.map(|i| mesh.vertices[i as usize]));
        }
    }
    picture
}

/// Fills one triangle, with colours and texture between its corners, as egui's shaders do.
fn triangle(picture: &mut ColorImage, font: &ColorImage, clip: Rect, [a, b, c]: [Vertex; 3]) {
    let cross = |p: egui::Pos2, q: egui::Pos2, r: egui::Pos2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let area = cross(a.pos, b.pos, c.pos);
    if area == 0.0 {
        return;
    }
    let [width, height] = picture.size;
    let span = Rect::from_points(&[a.pos, b.pos, c.pos]).intersect(clip);
    for y in span.top().max(0.0) as usize..(span.bottom().ceil().max(0.0) as usize).min(height) {
        for x in span.left().max(0.0) as usize..(span.right().ceil().max(0.0) as usize).min(width) {
            let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
            // How much of each corner is in this pixel. A pixel on an edge that two triangles share
            // goes to one of them only.
            let parts = [(b, c), (c, a), (a, b)].map(|(p0, p1)| (cross(p0.pos, p1.pos, p) / area, p0, p1));
            let inside = parts.iter().all(|&(part, p0, p1)| {
                let first = (p0.pos.y, p0.pos.x) < (p1.pos.y, p1.pos.x);
                part > 0.0 || (part == 0.0 && first == (area > 0.0))
            });
            if !inside || !clip.contains(p) {
                continue;
            }
            let [wa, wb, wc] = parts.map(|(part, ..)| part);
            let uv = a.uv.to_vec2() * wa + b.uv.to_vec2() * wb + c.uv.to_vec2() * wc;
            let texel = texel(font, uv);
            let [ca, cb, cc] = [a, b, c].map(|v| v.color.to_array());
            let colour: [f32; 4] = std::array::from_fn(|i| {
                (f32::from(ca[i]) * wa + f32::from(cb[i]) * wb + f32::from(cc[i]) * wc) * texel[i]
            });
            let below = picture[(x, y)].to_array();
            let mixed = [0, 1, 2].map(|i| (colour[i] + f32::from(below[i]) * (1.0 - colour[3] / 255.0)).round() as u8);
            picture[(x, y)] = Color32::from_rgb(mixed[0], mixed[1], mixed[2]);
        }
    }
}

/// The texture at `uv`, 0 to 1, taken between its four nearest texels.
fn texel(font: &ColorImage, uv: Vec2) -> [f32; 4] {
    let [width, height] = font.size;
    let (x, y) = (uv.x * width as f32 - 0.5, uv.y * height as f32 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |dx: f32, dy: f32| {
        let clamp = |v: f32, size: usize| v.clamp(0.0, size as f32 - 1.0) as usize;
        font[(clamp(x.floor() + dx, width), clamp(y.floor() + dy, height))].to_array()
    };
    let near = [
        (at(0.0, 0.0), (1.0 - fx) * (1.0 - fy)),
        (at(1.0, 0.0), fx * (1.0 - fy)),
        (at(0.0, 1.0), (1.0 - fx) * fy),
        (at(1.0, 1.0), fx * fy),
    ];
    std::array::from_fn(|i| near.iter().map(|(t, part)| f32::from(t[i]) / 255.0 * part).sum())
}
