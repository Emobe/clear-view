// The text layer (ADR 0062): rectangles in one colour and glyphs from the atlas, drawn into a texture
// as big as the window. shader.wgsl lays that over the picture. Colours are premultiplied.

// Left, top, width and height of the magnified view, in screen pixels.
@group(0) @binding(0) var<uniform> view:       vec4<f32>;
@group(0) @binding(1) var          atlas_tex:  texture_2d<f32>;
@group(0) @binding(2) var          atlas_samp: sampler;

struct Quad {
    // Left, top, right and bottom in screen pixels.
    @location(0) rect:   vec4<f32>,
    // The same of its part of the atlas, 0 to 1.
    @location(1) uv:     vec4<f32>,
    // Red, green, blue; the last is 1 for a plain rectangle and 0 for a glyph.
    @location(2) colour: vec4<f32>,
}

struct VOut {
    @builtin(position)              pos:    vec4<f32>,
    @location(0)                    uv:     vec2<f32>,
    @location(1) @interpolate(flat) colour: vec4<f32>,
}

// A strip of two triangles: 4 vertices.
@vertex
fn vs(@builtin(vertex_index) vi: u32, quad: Quad) -> VOut {
    let corner = vec2(f32(vi & 1u), f32(vi >> 1u));
    let at     = (mix(quad.rect.xy, quad.rect.zw, corner) - view.xy) / view.zw;
    var out: VOut;
    out.pos    = vec4(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    out.uv     = mix(quad.uv.xy, quad.uv.zw, corner);
    out.colour = quad.colour;
    return out;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    let covered = max(textureSampleLevel(atlas_tex, atlas_samp, in.uv, 0.0).r, in.colour.a);
    return vec4(in.colour.rgb * covered, covered);
}
