# 0068: Check every part of a run, and put underlines where the page has them

Status: Accepted (auto: /flow:yolo, 2026-12-28)
Date: 2026-12-28
Item: 14.2b, 14.3 and 14.4 (Phase 14, M7)
Supersedes: in part 0063 and 0065 ("The check": the tests below are added, none is taken away); in part 0061 (the list of attributes, and what `underline` means); in part 0062 (where the underline is drawn and what else the check hands on)

## Context

- The check gives one score for a whole run. A line that is right except for one word still scores high, and drawing it would paint over what is different there: PRODUCT.md "It must never show wrong text".
- A local test page on 2026-12-28 (Brave, hidden desktop), today's check at 100% and 150%:

| Line | Score | Today |
|---|---|---|
| One word selected | 0.81, 0.86 | drawn, the selection gone |
| One word marked by a search | 0.90 to 0.96 | drawn, the mark gone |
| Words marked in a pale colour | 0.96, 0.97 | drawn, the mark gone |
| Right end, lower half or first letters covered | 0.76 to 0.94 | drawn over what covers it |
| Struck through | 0.79 to 0.85 | drawn without the line |
| Link with an underline | 0.67 to 0.81 | half of them refused |

- Links: DirectWrite puts the underline elsewhere than Brave. With the line moved to where the picture has it, all 4 links on the local page passed (0.90 to 0.94), and all 14 underlined runs on GitHub (1 of 14 without). Without this, reading links (ADR 0066) gains little where they are underlined.
- UI Automation reports strikethrough, overline and the [style of an underline](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/ne-uiautomationcore-textdecorationlinestyle). Brave gave 1 for strikethrough and 8 for a wavy underline.

## Options

1. **Add a test of each small part.** No calls, a little arithmetic per run.
2. **Raise the score limit.** Selected and covered lines reach 0.94; a limit above that refuses most right text (on "United States" half of the clear runs scored under 0.80).
3. **Ask for the selection (`GetSelection`).** One more call, and it does not know search marks or what lies on top.

## Decision

Recommendation: **option 1**, and two more attributes.

**Attributes.** Strikethrough and overline ([40026 and 40024](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-textattribute-ids)) are asked for in the same call. If either is anything but 0, not supported or empty: no run. Underline: 0 or not supported is none, **1 is a line, any other value: no run** (wavy, double, dotted).

**Parts**, in `text_check`, after 0065's score and ink, with the best shift. The run's rectangle is laid out in squares half its height wide, at least 4 px, the last one in a row or column moved back inside. In each square:
- **Ink:** the picture's coverage and the drawn run's, summed and divided by the square's pixels, differ by at most **0.20**.
- **Ground:** the pixels where the drawn run has less than 0.02 in the pixel and its eight neighbours. If they are at least 20% of the square, at most **half** may differ from the background by more than 12 in any channel.

One square that fails fails the run.

**Underline.** The glyphs are drawn without it. Then a full line is tried at whole pixels, from the baseline to 0.3 of the letter size below it, 1 px to 0.12 of the size thick (both rounded up); the best score counts, and all tests run with that line.

**What the check hands on**, `Fit { shift: (i8, i8), baseline: i32, size_px: f32, spread: f32, underline: Option<(u8, u8)> }`, in source pixels. The baseline is the font's ascent and descent centred in the rectangle, rounded to a whole pixel, as `text_probe` does. The run is drawn at the zoomed size from exactly these values: the size, the spread and the underline's place and thickness times the scale. So what is drawn large is what was checked small.

**What it gives.** Of 1318 runs with their own font that passed the old check (Wikipedia, GitHub, "United States" at 100%, still and at 45%; Wikipedia and GitHub at 150%, still and at 80%), the two tests refuse **none**: the worst had 0.15 and 0.36. On the local page they refuse every selected, marked and covered line: 0.26 to 0.35 in ink, or all of the ground.

**Tests.** cv-core: one word on another ground; a pale mark; a covered end, a covered lower half; a struck line and each underline style; each limit just under and just over; a run shorter than one square; a line at the right place and one with none in the picture.

## Consequences

- Easier: a selection, a search mark or a box over part of a line keeps the picture for that line, and underlined links turn sharp.
- A selected line looks as it does today until the selection goes.
- Text with a soft shadow may be refused (it was at 150%, not at 100%).
- It does little against other words of the same shape: 77 of the 78 short wrong texts that passed still pass. 0065's figures stand for those.
- A line that the page breaks around the tails of letters is drawn whole.
- An emoji of the same darkness as the drawn one passes the check; ADR 0067's rule for colour letters keeps it out.
