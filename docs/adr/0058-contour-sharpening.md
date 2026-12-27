# 0058: Sharpen text edges from their grey pixels

Status: Proposed
Date: 2026-12-27
Item: 6.9 (from free text: text smoothing at high zoom)
Supersedes: in part 0006: a multi-pass pipeline as the next step if cleanEdge fails on anti-aliased text

## Context

- Finding 14: text at 10x to 20x is blurry with Bicubic (the default). Sharp is blocky. Smooth edges (cleanEdge) "just makes things rounder". PRODUCT principle 1: 10x must be smooth and readable.
- Anti-aliased text says where its edge is: a pixel that is 30% grey is about 30% covered. No mode today uses that. docs/later/text-smoothing.md names contour sharpening as the first thing to try, and says you want enhancements you can switch on and off.
- Green (Valve, 2007) sharpens at a 0.5 threshold, but on a distance field, because coverage is not linear and gives "wiggles" ([paper](https://cdn.akamai.steamstatic.com/apps/valve/2007/SIGGRAPH2007_AlphaTestedMagnification.pdf)). A screen only gives us coverage.
- Code: one pass, `fs` in shader.wgsl; Bicubic already reads 4x4 texels. The 144-byte uniforms end in two unused words, `pad0` (offset 136) and `pad1` (140). The pan window has its own uniforms, always Bilinear.
- Tried offscreen on 2026-12-27 with a throwaway CPU version (GDI+ text, 12 to 16 px, 10x; not a browser screenshot, not on a GPU):
  - Error against the same text drawn at 10x (RMSE, 0 to 255; Segoe UI, Calibri, Times New Roman): Bilinear 34.6 to 40.9, Bicubic 32.2 to 37.6, this filter 27.9 to 34.4, at 60% strength 27.4 to 33.3.
  - By eye: much crisper than Bicubic. Thin strokes vary in width, some look broken (the "g", the arm of the "k"), and a faint stroke stays grey.
  - Total ink stayed constant while the view moved by tenths of a texel. Shimmer was not judged by eye.
  - ClearType text gets coloured strokes. ADR 0059 deals with that. Sharpening each colour channel by itself made it worse.

## Options

1. **Do nothing.** Free. Finding 14 stays.
2. **Contour sharpening on top of Bilinear or Bicubic.** One pass, no new texture, no dependency, about 40 lines of WGSL, two settings. Easy to back out. Thin strokes can look uneven.
3. **Super-xBR, multi-pass** (0006 option 4). Six passes, intermediate textures, a restructured gfx.rs. A pixel-art filter like cleanEdge, so it may fail in the same way. Hard to back out.
4. **AMD FSR 1 (EASU, MIT).** One pass, but its [source](https://github.com/GPUOpen-Effects/FidelityFX-FSR/blob/master/ffx-fsr/ffx_fsr1.h) gives good quality only for "1x to 4x area scaling", which is 2x each way. We need 10x to 20x. Not tried.

No option breaks an Invariant. Redrawing the text (xFont) stays out of v1 (0006).

## Decision

Recommendation: **option 2**, as a switch with a strength, not as a fifth interpolation mode.

**Settings** (cv-core `AppState`, saved, in `apply_changes`): `sharpen_text: bool`, default false; `sharpen_strength: f32`, default 1.0, clamped to 0..=1 in `sanitize`, non-finite gives the default. An old settings file loads with both defaults. You choose the final defaults after comparing, as in 1.5.

**Panel**: under Interpolation, a checkbox "Sharpen text edges" and a slider "Strength". Both are greyed out with Sharp or Smooth edges, which the filter does not apply to; the saved values are kept.

**Uniforms**: `pad0` becomes `sharpen: f32`. The magnifier writes the strength when `sharpen_text` is on and the mode is Bilinear or Bicubic, else 0. The pan window always writes 0. The size stays 144.

**Shader**, when `u.sharpen > 0`, before the colour filter. `L` is the luma already used by the filters (0.299, 0.587, 0.114):

1. `o` = the Bilinear or Bicubic colour, clamped to 0..1.
2. Read the 4x4 texels Bicubic reads (clamped to the frame). For each of the middle 2x2 texels, find the texel with the lowest and the one with the highest `L` in its 3x3; on a tie, the first in row order.
3. `lo` and `hi` = those four colours, blended with the bilinear weights of the position. Without this blend the result jumps at texel borders.
4. `con = L(hi) - L(lo)`. `t = clamp((L(o) - L(lo)) / con, 0, 1)`; when `con <= 0.0001`, return `o`.
5. `s = clamp((t - 0.5) * max(1, scale / 1.5) + 0.5, 0, 1)`, with `scale` the smaller of `fs`'s `scale.x` and `scale.y`.
6. `k = u.sharpen * smoothstep(0.05, 0.15, con) * smoothstep(1.5, 3.0, scale)`: nothing at low contrast or below 1.5x.
7. Return `mix(o, mix(lo, hi, s), k)`, alpha from `o`.

**Tests**
- cv-core: round trip, clamping, NaN, an old file. app: `apply_changes` copies both fields.
- cv-magnifier with the fake renderer: the uniform is the strength for Bilinear and Bicubic; 0 when off, for Sharp and Smooth edges, and for the pan window.
- naga validation (exists). GPU tests, `#[ignore]` like `mark_shader_draws_each_style`: strength 0 equals today's output for all modes; a flat frame is unchanged; at 10x, columns of black, mid grey and white go from under 10% to over 90% in at most 4 output pixels.
- `bench_modes_4k` gets a sharpened Bicubic row. Stop and report if it costs more than cleanEdge on the same run (0.9 to 1.5 ms in PR #23).

**Stop condition**: if you find it no better than Bicubic for reading at 10x, it is not merged, and the next step needs a new ADR.

## Consequences

- Easier: crisp edges without a new pass, and a strength you can turn down when strokes look uneven.
- Harder: Bilinear and Bicubic each have a second path to keep tested.
- Pictures are sharpened too, and may look painted. Not tried. If it bothers you, a two-colour check needs its own decision.
- Text far under 12 px has too little information for any pixel filter.
- Revisit after the tester's week (6.8).
