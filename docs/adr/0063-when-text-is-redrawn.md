# 0063: Show redrawn text only where it matches the picture

Status: Accepted
Date: 2026-12-27
Item: 14.2, 14.4 and 14.5 (Phase 14, M7)
Supersedes: none (needs 0061 and 0062)

## Context

- ZoomText's xFont "kept breaking" for you, with no fallback (docs/later/text-smoothing.md).
- Reported positions are 242 ms old while scrolling (median), and covered text is reported as visible (0061). Drawn without a check, text would trail behind the page and appear on top of banners.
- In the trial, the most common colour in a word's rectangle covered at least 30% of it for 841 of 844 words, and was the right background where the reported one was wrong (46 of those 841, 39 of them on the BBC page).
- Your answers on 2026-12-27: sharpen when scrolling stops is fine, because nobody scrolls all the time; where a site hides its font, use a similar one.
- After browsers: File Explorer and Windows, Notepad and code editors, then LibreOffice if it works.

## Options

1. **Trust what is reported.** Simplest and fastest. Wrong text on top of covered areas, and trailing while scrolling.
2. **Check each run against the picture, and drop it when the picture changes.** Costs work per run and per frame. The worst case is today's look.
3. **Hide redrawn text only during scrolling events.** Misses pages that move by themselves, menus and video.

## Decision

Recommendation: **option 2.**

**The check**, once per run, on the text thread, pure logic in cv-core `text_check`:
1. The background is the most common colour in the rectangle in the captured frame. Under 30%: keep the picture.
2. The picture's coverage is how far each pixel lies from the background towards the run's colour, 0 to 1.
3. The run is drawn at 1x and compared by correlation, moved by -1, 0 and 1 pixel both ways. The best one also corrects the position. Under 0.6: keep the picture.

**While it shows.** The render thread keeps the pixels each run was checked against. When a new frame differs inside a run's rectangle, that run is dropped in the same tick and the picture shows. Runs whose pixels are unchanged stay, so following and panning keep the text sharp.

**Reading again.** When runs were dropped, or the view moved to text not read yet, and the frame has been still inside the view for 150 ms. At most every 500 ms. A scene is thrown away if the frame changed in its rectangles while it was made.

**The caret.** The run holding the caret is never redrawn, so the caret is never painted over and a blink causes no reading. The line you type on keeps the enlarged picture.

**Similar font (14.5).** When the font is not installed or its name is empty or ".": Segoe UI with the same weight and slant, fitted to the rectangle's width between 70% and 140%, otherwise the picture. The check blurs both sides by 3 pixels and needs 0.4. Private-use characters (icons) are never replaced.

**Setting.** `redraw_text: bool`, saved, default off, a checkbox "Redraw text from its font", in fullscreen and docked. You decide the default at 14.11. Off: no reads, no layer, the same output as before.

0.6, 0.4, 150 ms and 500 ms are starting values. 14.1 records what the check gives on Wikipedia, GitHub and the BBC page; no word under the BBC's cookie banner may pass.

**Tests.** cv-core: a matching run passes, a covered one, one 3 px off and one over a photo fail, 1 px off passes with its correction, white on dark and selected text; icons; the width limits. cv-magnifier: a changed pixel drops only its run, in the same tick; an unchanged frame keeps all; the caret's run is left out; off sends nothing.

## Consequences

- Easier: a wrong answer from a program costs a missing improvement, not wrong text.
- Harder: after scrolling, text turns sharp about 150 ms plus the reading time later. You will see it change.
- Moving content and the line you are typing on stay as they are today. Keeping text sharp while scrolling is 14.10, with its own ADR.
- Similar fonts do not look like the site's own.
