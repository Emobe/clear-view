# 0060: Darker text on thin strokes

Status: Proposed
Date: 2026-12-27
Item: 6.11 (from free text: "it could be blacker")
Supersedes: none (extends 0058 and builds on 0059)

## Context

- You like Bicubic with sharpening (ADR 0058), but black text is not black enough. The cause is in 0058: `lo` is the darkest texel nearby, and a stem one texel wide is often only partly covered, so its darkest texel is grey.
- Windows has a text contrast setting ("Adjust ClearType text"). It changes how programs draw text, for the whole PC ([Microsoft](https://blogs.windows.com/msedgedev/2025/01/30/better-text-contrast-for-all-chromium-based-browsers-on-windows/)); Chrome has used the higher contrast by default [since 132](https://developer.chrome.com/blog/better-text-rendering-in-chromium-based-browsers-on-windows). Brave draws the text below; which contrast it used was not checked.
- ZoomText's 2005 patent takes the text itself from the display driver ([US7483592B2](https://patents.google.com/patent/US7483592B2/en)). Those drivers do not install since Windows 8, and their replacement is "no longer recommended for new products" ([Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/mirror-drivers)).
- Tried on 2026-12-27 with a throwaway CPU version on one Brave screenshot (ClearType, 10x, Bicubic, sharpening 1.0; not the shader, not on a GPU). Brightness from 0 to 255 of the pixels that are under half grey as built, in black text on white:

| | Mean | Lightest 5% start at |
|---|---|---|
| Fringes removed, as built | 29.6 | 105 |
| Fringes removed, this at 0.5 | 17.0 | 82 |
| Fringes removed, this at 1.0 | 14.1 | 79 |
| Same page in grey, as built, then 1.0 | 28.4, 11.2 | 104, 77 |
| Fringes kept, as built, then 1.0 | 28.4, 27.4 | 104, 104 |

- By eye: grey stems turn black, except part of the "r" and "t". The dark background stays clean apart from the faint fringe shadows it already had. Coloured text and lines keep their colour but get clearly darker.
- Total ink changed by 2.1% over ten shifts of a tenth of a texel (1.9% as built). Movement was not seen.

## Options

1. **Do nothing, or tell people to use the Windows setting.** Free. It cannot make a partly covered pixel black, and it changes the whole PC.
2. **Push `lo` and `hi` apart everywhere.** Cheapest. In the trial it left dark blocks around white text on dark grey, and turned thin coloured lines black.
3. **Push only thin strokes, and only by their grey part.** About 16 more texel reads, one setting, a larger uniform buffer. Easy to back out.
4. **Redraw the text** from UI Automation with DirectWrite. The best result if it works, but a large project, and out of v1 (0006). It needs its own trial and ADR.

No option breaks an Invariant.

## Decision

Recommendation: **option 3**, as a strength slider that works only while sharpening does.

**Setting** (cv-core `AppState`, saved, in `apply_changes`): `darken_text: f32`, default 0.0, clamped to 0..=1 in `sanitize`, non-finite gives the default; an old file loads with 0. `AppState::darkening()` returns it while `sharpening() > 0`, else 0. You choose the final default after comparing.

**Panel**: a slider "Darker text" under "Strength", greyed out when "Strength" is. The saved value is kept.

**Uniforms**: `darken: f32` at offset 144, then three unused words. The size grows from 144 to 160. The pan window always writes 0.

**Shader**, in `sharpen_edges`, only when `u.darken > 0`:

1. Read the 6x6 texels around the 4x4, without the corners, through `load_texel` (clamped to the frame), so fringes are removed first when that is on. Test `u.defringe` once around the reads, as `load_4x4` does.
2. `L0` and `H0` are the lumas of `lo` and `hi` before step 4. The contrast, `t`, `s` and `k` of 0058 use these, so the letters keep their shape.
3. For the texel `c` picked as darkest for each of the middle four, with `l`, `r`, `a`, `b` the lumas left, right, above and below it: `d = max(0, min(l - L(c), r - L(c)), min(a - L(c), b - L(c)))`. It is above 0 only where the texel is darker than both sides, so a flat area is never changed. For the lightest texel, the same with the signs turned round.
4. Darkest: `rgb -= min(d * u.darken, min(r, g, b))`. Lightest: `rgb += min(d * u.darken, 1 - max(r, g, b))`. The limit takes out only grey, so a colour gets darker but does not turn black. Then blend the four into `lo` and `hi` as before.

**Tests**
- cv-core: round trip, clamping, NaN, an old file, and `darkening()` for all four modes and with sharpening off. app: `apply_changes`.
- cv-magnifier: the uniform follows `darkening()`; 0 for the pan window; the buffer is 160 bytes.
- GPU tests, `#[ignore]`: 0 equals today's output for all modes; a flat frame is unchanged at 1.0; at 10x a grey (100) column one texel wide on white is under 5 at its centre at 1.0; a (120, 45, 45) column keeps red at least 60 above green; a two-texel black and a two-texel white band next to each other are unchanged.
- `bench_modes_4k` gets a row with sharpening, fringe removal and this on. Over 3 ms: stop and report. Report the pipeline's creation time too.

**Stop condition**: if you find it no better at 10x, it is not merged.

## Consequences

- Easier: black text is close to black, and white text on dark close to white, without changing Windows.
- Harder: the uniforms change size, and the slowest path gets slower. The shader's real cost is not known.
- It does little on ClearType text while fringe removal is off: the stems are coloured, and only grey is taken out.
- Deliberately light grey text gets darker too, so it looks less faint than its author meant.
- Strokes two texels wide with both texels grey stay grey.
