# 0062: Draw the text with DirectWrite into a layer under the pointer

Status: Proposed
Date: 2026-12-27
Item: 14.3 (Phase 14, M7)
Supersedes: none (extends 0002; needs 0061)

## Context

- `fs` in shader.wgsl draws everything in one pass: the picture, sharpening, the colour filter, the reading mark, then the pointer. Text has to go in after sharpening and before the colour filter, so filters apply to it and the mark and pointer stay on top.
- While following, the crop moves by fractions of a pixel every tick, and the text must move with it.
- `cv-magnifier` may not use `windows` (ADR 0004).
- DirectWrite is what Chromium has used on Windows since version 37 ([Wikipedia](https://en.wikipedia.org/wiki/DirectWrite)). `IDWriteFactory2::CreateGlyphRunAnalysis` takes a transform, an antialias mode and a grid-fit mode ([Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/dwrite_2/nf-dwrite_2-idwritefactory2-createglyphrunanalysis)) and needs a raster rendering mode. Not verified: that it gives 8-bit grey coverage at letter sizes of 100 to 400 px. The page for `CreateAlphaTexture` only describes [aliased and ClearType textures](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/ne-dwrite-dwrite_texture_type).

## Options

1. **DirectWrite makes grey masks per glyph; wgpu draws them into a layer.** Same shaping and fonts as the programs, no new dependency. Windows only, behind plain data.
2. **A Rust font stack (glyphon, cosmic-text).** Would also serve Linux. New dependencies that must match wgpu 22, and shaping that may differ from the browser's. Versions not checked.
3. **A second window on top, drawn with Direct2D.** Crisp and simple to draw, but it covers the pointer and the mark, skips the colour filters and can be a frame out of step.

## Decision

Recommendation: **option 1.**

**Glyphs** are made on the text thread, never the render thread. An `IDWriteTextLayout` per run, at the source size times the zoom, no hinting, grey antialiasing, gives glyphs and positions. If the masks are not grey at 160 and 320 px (the first thing 14.3 checks), draw them with Direct2D into a WIC bitmap instead.

**Data**, cv-core: `TextScene { id: u64, output, scale: f32, runs: Vec<PlacedRun>, masks: Vec<Arc<GlyphMask>> }`; `PlacedRun { rect, background: [u8; 3], colour: [u8; 3], glyphs: Vec<PlacedGlyph { mask, x, y }>, underline }` in source pixels; `GlyphMask { width, height, data: Vec<u8> }`. One mask per font, glyph and size. The newest scene is in `Arc<Mutex<Option<Arc<TextScene>>>>`, like the captured frame.

**Fit.** The run starts at its rectangle's left edge. A width difference up to 15% is spread evenly between the glyphs; over that the run is left out.

**Drawing**, gfx.rs: the masks go into one R8 atlas, uploaded once per scene. A text layer (RGBA8, output size) is cleared to transparent; each run draws its background rectangle, then its glyphs with linear sampling, using the same crop as the picture. Redrawn only when the crop or the scene changed. `fs` reads the layer at the pixel and mixes it in after sharpening, before the colour filter, when `u.text_layer` is 1. The uniforms grow from 144 to 160 bytes. The pan window always sends 0.

**Zoom.** New masks are made 150 ms after the zoom stops changing; until then the old ones are stretched.

**Limits.** The atlas is at most 8192x8192. Glyphs that do not fit drop their run. A run with no visible glyph is left out.

**Tests.** cv-magnifier with the fake renderer: a scene is uploaded once, the layer follows the crop, no scene sends 0, the pan window sends 0, the size is 160. GPU tests, `#[ignore]`: no scene is byte for byte today's output in all modes and colour filters; a glyph lands on the right pixel at 10x; Inverted inverts it; the pointer is drawn over it. A bench row at 3840x2160 with 100 runs: **over 3 ms in all, stop and report.**

## Consequences

- Easier: any later source of text only has to fill a `TextScene`.
- Harder: a second render pass and about 33 MB more GPU memory at 4K.
- Colour emoji and icon fonts are not drawn; the picture stays there.
