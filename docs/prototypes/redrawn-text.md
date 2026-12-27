# Reading text with its fonts, and checking it against the picture (roadmap 14.1, ADR 0061, 0063)

**Not finished: paused by you on 2026-12-27.** The tables below are empty until a full run. What there is so far, Brave at 100% on a hidden desktop, 3 reads per view:

- Wikipedia: a view took 340 ms (median of 6 views' medians; the views 309 to 545). `GetVisibleRanges` alone took about 200 ms of it. That is over the 300 ms limit.
- GitHub and BBC News: all 6 views hit UI Automation's 500 ms limit, the app's own, so there is no time for them yet.
- All three pages were loaded at the same time while each was read.
- The picture check has not run on any page yet.
- At some places Brave gives the same line again and again as the next one, so a walk line by line needs a stop for that.

## Method

- `text_probe` (dev-only example of cv-platform-win) on one window, started with it on a hidden desktop by `scripts/verify/t-14.1.ps1` (local, not in git). Release build.
- Pages: https://en.wikipedia.org/wiki/Screen_magnifier, https://github.com/microsoft/terminal and https://www.bbc.co.uk/news with its cookie banner, in Brave with new temporary profiles. 150% is Brave's own scale switch. All pages load first; the reads run one after another.
- Six places in the window. At each: the text element, its visible ranges, every line's rectangle, then the range guard, attributes and text of the lines in a 10x view with half a view around it (512x288 pixels on the 2560x1440 monitor). One first read, listed apart, then five.
- A view's time is from `GetVisibleRanges` to the last attribute, guard included. Finding the text element is listed apart.
- The check: every run in the window, drawn at 1x with DirectWrite and compared with a `PrintWindow` picture. Whether something covers a run is asked with `ElementFromPoint` at its middle, apart from the times.

## The stop rule

ADR 0061 stops the phase when the lines in a 10x view take over 300 ms in Brave. As approved in chat on 2026-12-27: the median of the repeated reads, on any of the three pages.

## What the ADRs leave open, and what the probe does

- Baseline: the font's ascent and descent in whole pixels, in the middle of the rectangle.
- The similar font (14.5) is stretched or squeezed as a picture to the rectangle's width. The check's blur is the mean of the pixels up to 3 away on each side.
- A run's width is compared with and without the spaces at its end, whichever is nearer.
- A line whose rectangles do not lie side by side is split like one with mixed attributes.
- Lines are taken end to end, not with `Move`, which skipped text on web pages (reading.md, point 5).

## Speed

| Window | Scale | First read | A view, median (worst) | Ranges | Rectangles | Guard | Text | Attributes | One by one | Whole window |
|---|---|---|---|---|---|---|---|---|---|---|
| Brave, Wikipedia | 100% | | | | | | | | | |
| Brave, Wikipedia | 150% | | | | | | | | | |
| Brave, GitHub | 100% | | | | | | | | | |
| Brave, GitHub | 150% | | | | | | | | | |
| Brave, BBC News | 100% | | | | | | | | | |
| Brave, BBC News | 150% | | | | | | | | | |
| Notepad | 100% | | | | | | | | | |
| File Explorer | 100% | | | | | | | | | |

Notepad and File Explorer at 150% are not measured: both monitors are at 100% and Windows' scaling would have to be changed (your decision, 2026-12-27).

## The check

| Page | Scale | Clear runs passed | Clear runs failed | Middle score | Covered runs that passed | Not checked, and why |
|---|---|---|---|---|---|---|
| Wikipedia | 100% | | | | | |
| GitHub | 100% | | | | | |
| BBC News (similar font) | 100% | | | | | |
