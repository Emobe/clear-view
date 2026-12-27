# 0061: Redraw text from its font, read through UI Automation

Status: Proposed
Date: 2026-12-27
Item: Phase 14 (M7), first used by 14.1
Supersedes: 0006 in part (its paragraph "Not an option for v1: text re-rendering"; the filters it chose stay as the fallback)

## Context

- Enlarged pixels stay uneven and wobbly at 10x (your words, on the "h" in "The"). Measured on that "h" with sharpening and fringe removal on: one stem 12 output pixels wide and nearly black, the other 16 wide and grey.
- ZoomText's xFont keeps an off-screen model of where the text is and draws it with a bigger font ([a ZoomText developer, November 2026](https://vispero.com/resources/vispero-connect-november-2026-jaws-power-tips-exploring-zoomtext-and-a-quick-trip-to-argentina/)). How it gets the text today is not published. Its distributor says browsers were hardened "against injection attacks", which stops it there ([SAST](https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-loss-of-font-smoothing-moving-from-internet-explorer)).
- Trial on 2026-12-27: Brave 159 on a hidden desktop at 100% scaling, a throwaway C# client, text drawn with WPF. You said of the picture "this is exactly what I want".

| Page | Words | Fonts named and installed | Visible ranges, then every line with attributes | Every word |
|---|---|---|---|---|
| Wikipedia | 387 | 387 | 269 ms, then about 220 ms | 1082 ms |
| GitHub | 269 | 267 | 721 ms, then about 445 ms | 874 ms |
| BBC News (two other pages loading) | 188 | 0 (the name is ".") | 1558 ms, then about 325 ms | 580 ms |

- Font sizes are rounded to half a point and rectangles to whole pixels. Covered text is reported as visible (BBC stories under the cookie banner).
- While a page scrolled at 600 px/s, the reported position was a median 242 ms old, at worst 510 ms.
- `IUIAutomationTextRange3::GetAttributeValues` gets several attributes in [one cross-process call](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange3-getattributevalues). The trial used one call each.
- Not tried: 125% and 150% scaling, Chrome, Edge, any program that is not a browser, typing.

## Options

1. **Only improve the filters.** Reading ClearType's colours as thirds of a pixel gave even black stems in a trial where the two colours were given, but curves stay wobbly and grey text gains nothing.
2. **UI Automation.** Works in browsers without touching them. Slow (above), and only for programs that report their text.
3. **Load our code into other programs.** Exact and early, but it can crash them, browsers block it, and security software may object. Breaks PRODUCT principle 2.
4. **Read the letters off the picture (OCR).** Works anywhere, but it guesses words and does not know the font.

## Decision

Recommendation: **option 2**, as its own milestone M7, started now and not part of the v1 gate.

**Thread.** cv-platform-win `text/`: `spawn_text_source`, built like the hover thread (ADR 0022): MTA, its own `CUIAutomation8`, 500 ms timeouts, no window, no UIA event handlers, a root marked hung after a timeout. Not behind the `tts` feature. app shuts it down after the caret thread. It sleeps unless `AppState::redraw_wanted()`: magnifier on, `redraw_text` on, zoom at least 2.

**What it reads.** The Document or Edit with a Text pattern that holds the tracked point, found with `ElementFromPoint` and at most 32 control-view parents. Never our own window. Never `RangeFromPoint` (ADR 0054). From `GetVisibleRanges`, line by line: the lines in the magnified view with half a view around it first, published; then the rest of the window.

**Per line.** Rectangle first; a line outside the wanted area costs no more. Then the range guard (ADR 0031), and only if it allows the line `GetText` and `GetAttributeValues` (font, size, weight, italic, colour, underline). Mixed attributes: split by Format, then Word. Password fields and "can't tell" are not read, so the picture stays.

**Data**, cv-core `screen_text`, no Windows types: `TextRun { text, rect, font, size_px: f32, weight: u16, italic, underline, colour: [u8; 3] }`. Its `Debug` prints the length, never the text. Text is never logged or saved.

**Size.** Points times 96/72; a whole pixel size is taken when it rounds to the same half point. If the drawn width is off by the display scale, the size is multiplied by it.

**First, measure (14.1).** A dev-only `text_probe`, run on a hidden desktop, repeats the table with batched calls and the range guard, at 100% and 150%, in Brave, Notepad and File Explorer. **Stop and report** if the lines in a 10x view take over 300 ms in Brave.

**Tests.** cv-core: size rounding (13, 14, 15, 16 px), scaling, `Debug` without text, `redraw_wanted`. text/: which lines come first, the split of mixed runs, the password rule.

## Consequences

- Easier: the reader and the magnifier can later share "what text is where".
- Harder: one more thread that asks other programs questions, and pages with many small texts are slow.
- Programs that report no text look as they do today.
