# 0059: Remove ClearType colour fringes

Status: Proposed
Date: 2026-12-27
Item: 6.10 (from free text: text smoothing at high zoom)
Supersedes: none

## Context

- ClearType sets red, green and blue separately, a third of a pixel apart ([Microsoft](https://learn.microsoft.com/en-us/typography/cleartype/)). Magnified, that shows as coloured edges. ADR 0006 left this for a later item.
- ClearType is on on your PC (`FontSmoothingType` 2, read 2026-12-27). The tester's PC is not known. Chromium draws some text layers in grey instead ([web.dev](https://web.dev/articles/antialiasing-101)), so one screen can hold both kinds.
- It matters more with ADR 0058. In the offscreen trial of 2026-12-27 (GDI+ ClearType text, 10x) the sharpened "k", "i" and "l" were solid purple and the "t" orange, because a thin stem has no black pixel to take its colour from.
- In the same trial, averaging each texel's colour (not its brightness) with its left and right neighbours made those stems near black. White text on dark grey became near white, and blue text stayed blue, slightly duller on thin stems. Weights 1:1:1 worked better than 1:2:1, which left some purple.

## Options

1. **Do nothing.** Free. ADR 0058 then gives coloured letters on ClearType text.
2. **Tell people to turn ClearType off in Windows.** No code and no loss of colour. It changes the whole PC for everyone who uses it, each user has to do it, and which programs follow the setting is unverified.
3. **Average the colour over three texels in the shader.** A few lines and one setting. Costs extra texel reads and dulls thin coloured detail by up to two thirds.
4. **Turn text grey.** Simplest filter, but it needs to know what is text, or it takes the colour out of everything. The greyscale colour filter already does the second.

No option breaks an Invariant or PRODUCT.md. Changing the Windows setting ourselves is not an option (PRODUCT principle 2).

## Decision

Recommendation: **option 3**, as its own switch, for every interpolation mode.

**Setting** (cv-core `AppState`, saved, in `apply_changes`): `remove_fringes: bool`, default false; an old file loads with false. You choose the final default after comparing. Panel: a checkbox "Remove colour fringes from text", under "Sharpen text edges", never greyed out.

**Uniforms**: `pad1` (offset 140) becomes `defringe: u32`, 0 or 1. The pan window always writes 0. The size stays 144.

**Shader**: a helper `load_texel(coord) -> vec4<f32>`:
- Off: `textureLoad` at `coord`, clamped to the frame.
- On: with `l`, `c`, `r` the texels at x-1, x and x+1 (each clamped to the frame), `rgb = clamp(L(c) + ((l - L(l)) + (c - L(c)) + (r - L(r))) / 3, 0, 1)`, alpha from `c`. `L` is the luma of ADR 0058.

Bicubic, ADR 0058's 4x4 read and `ce_load` in clean_edge.wgsl use the helper. Bilinear and Sharp keep the hardware sampler when it is off; when on, they blend four `load_texel` results at the same position by hand. The 4x4 read with sharpening may load its 6x4 source texels once instead of 48 times, if the result is the same.

It assumes stripes that run side by side (RGB or BGR). Screens turned to portrait are not handled.

**Tests**
- cv-core: round trip and an old file. app: `apply_changes`. cv-magnifier: the uniform follows the setting for all four modes, 0 for the pan window.
- GPU tests, `#[ignore]`: off equals today's output for all modes; on, a flat grey and a flat blue frame are unchanged (within 1); a (120, 0, 120) column between white ones, read at its centre in Sharp at 10x, has a spread between its highest and lowest channel of 40 (within 2), not 120, and the same luma (within 2).
- `bench_modes_4k` gets rows for Bicubic with fringes removed, and with both switches on. Report the numbers. Over 3 ms with both on: stop and report.

## Consequences

- Easier: sharpened ClearType text is close to one colour; it also helps without sharpening.
- Harder: every new filter must read texels through `load_texel`.
- One-pixel coloured detail (icons, thin coloured lines) looks duller while it is on.
- If the tester's PC turns out to use grey text everywhere, this can stay off.
