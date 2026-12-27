# Reading text with its fonts, and checking it against the picture (roadmap 14.1, ADR 0061, 0063)

Run by Claude at your request on 2026-12-27, Brave only. Notepad and File Explorer were not run: they may open on your own desktop, and that has not been agreed.

## Result

**ADR 0061's stop rule is met: every page is over 300 ms, at 100% and at 150%.** Phase 14 stops here until you decide.

1. **`GetVisibleRanges` is what takes the time**: 200 to 300 ms on Wikipedia, 1.2 to 1.4 s on BBC News, 2.0 to 3.2 s on GitHub, the same for every view, because it always answers for the whole page. On GitHub and BBC News it goes over the 500 ms timeout the app's threads use, so there the app would get nothing at all.
2. **Everything else in a view took 50 to 350 ms** (rectangles, guard, text, attributes), under 300 ms in all but three of GitHub's views at 100%. Reading six attributes in one call instead of six halves their time, but that saves only 2 to 25 ms.
3. **With the page's own font the check works**: 98% of the clear runs passed on Wikipedia and 96% on GitHub at 100%, and no covered run passed wrongly in the last runs (one doubt below).
4. **With a similar font the check lets wrong text through** (BBC News). A four-letter word under the cookie banner passed with 0.41, and text of 11 characters where the page shows "4h" and an icon passed with 0.46 to 0.48. ADR 0063 allows none. Both are just over its limit of 0.40; the middle score of clear runs was 0.96.

## Method

- `text_probe` (dev-only example of cv-platform-win) on one window, started with it on a hidden desktop by `scripts/verify/t-14.1.ps1` (local, not in git). Release build.
- Pages: https://en.wikipedia.org/wiki/Screen_magnifier, https://github.com/microsoft/terminal and https://www.bbc.co.uk/news with its cookie banner, in Brave with new temporary profiles. 150% is Brave's own scale switch. The pages of one run load first; the reads run one after another, with the other pages idle beside them. BBC News alone took as long as with the others (1.4 s).
- Six places in the window. At each: the text element, its visible ranges, every line's rectangle, then the range guard, attributes and text of the lines in a 10x view with half a view around it (512x288 pixels on the 2560x1440 monitor). One first read, listed apart, then three (five were planned). UI Automation's timeout was raised to 5 s to see the real times; with the app's 500 ms every view of GitHub and BBC News timed out.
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

Milliseconds. A view: the median of the six views' medians, and the lowest and highest of them.

| Page | Scale | A view | Of it `GetVisibleRanges` | Rectangles | Guard | Text | Attributes | Whole window |
|---|---|---|---|---|---|---|---|---|
| Wikipedia, 1st run | 100% | **407** (332 to 478) | 224 to 277 | 41 to 108 | 22 to 131 | 2 to 5 | 4 to 32 | 1351 |
| Wikipedia, 2nd run | 100% | **418** (352 to 508) | 251 to 289 | 40 to 101 | 17 to 132 | 2 to 5 | 4 to 32 | 1954 |
| Wikipedia | 150% | **359** (316 to 466) | 237 to 300 | 34 to 138 | 11 to 34 | 1 to 4 | 2 to 30 | 960 |
| GitHub | 100% | **2523** (2334 to 3512) | 2069 to 3171 | 76 to 185 | 36 to 112 | 1 to 6 | 4 to 32 | 3726 |
| GitHub | 150% | **2397** (2206 to 2676) | 2097 to 2451 | 54 to 126 | 23 to 62 | 1 to 4 | 4 to 19 | 3725 |
| BBC News | 100% | **1350** (1245 to 1441) | 1165 to 1252 | 30 to 61 | 16 to 142 | 1 to 4 | 2 to 15 | 2287 |
| BBC News | 150% | **1465** (1306 to 1499) | 1286 to 1387 | 19 to 59 | 0 to 85 | 0 to 3 | 0 to 15 | 2625 |

- Finding the text element took 3 to 14 ms.
- The very first read of a new window gave no visible ranges on any page; the next one was right. The text element was there 80 to 180 ms after the first question.
- No line was refused by the guard. No page had a password field.
- At some places Brave gives the same line again and again as the next one (up to 10 places on GitHub). A walk needs a stop for that; the probe leaves such a range after 10 lines with no new place.

Notepad and File Explorer at 150% are not measured: both monitors are at 100% and Windows' scaling would have to be changed (your decision, 2026-12-27).

## The check

A run is a line, or a part of one with one look. "Clear" means nothing was on top of it.

| Page | Scale | Clear runs passed | Clear runs failed | Score: lowest tenth, middle | Not checked |
|---|---|---|---|---|---|
| Wikipedia | 100% | 104 | 2 | 0.78, 0.91 | 11 icons or pictures, 3 width |
| Wikipedia | 150% | 66 | 6 | 0.83, 0.92 | 5 icons or pictures, 4 width |
| GitHub, own font | 100% | 144 | 6 | 0.82, 0.90 | 3 icons or pictures, 25 width |
| GitHub, own font | 150% | 99 | 9 | 0.84, 0.93 | 2 icons or pictures, 6 width, 1 outside |
| BBC News, similar font | 100% | 80 | 12 | 0.29, 0.96 | 3 icons or pictures, 3 width |
| BBC News, similar font | 150% | 45 | 9 | 0.18, 0.90 | 3 icons or pictures, 3 width |

- **Under the cookie banner** (window 1100 pixels high, so that it lies over headlines): 16 covered runs failed, as they should; one passed, the word above.
- The probe also marks nine runs of the banner itself as covered. The picture shows that they are the banner's own words, so passing is right. Three runs on Wikipedia at 100% are marked the same way (score 0.83 to 0.88); they were not looked at.
- Long lines (about 140 characters) can fail with 0.41 to 0.46: spreading the width difference evenly does not follow the real line closely enough.
- BBC News reports its font as "." and one more character (U+007F), not as "." alone. A rule that asks for exactly "." still ends at the similar font, as no such font is installed.
- "Segoe UI Semibold" is not found as a family, so it got the similar font (3 runs, all passed).
- Drawing and checking took 2 to 4 ms a run.
- To judge the covered runs, pictures of the BBC page and Wikipedia were saved for a few minutes and deleted. The probe itself saves none.

## Second trial: other ways to find the text (2026-12-27, for ADR 0064 and 0065)

Throwaway code beside `text_probe`, deleted afterwards; Brave on a hidden desktop, the same places, 100% unless said. The numbers are in ADR 0064 and 0065. What else came out:

- One `FindAll` for all Text elements of a page: 0.11 to 0.25 s for the search alone. Only those on the screen: 0.04 to 0.12 s, but 0.72 s on Wikipedia's "United States".
- `RangeFromPoint` takes 0.3 to 1.0 ms, `ElementFromPoint` 2.0 to 5.5 ms.
- The walk at 150%, without the nine points: 30 to 52 ms on Wikipedia, 49 to 103 ms on GitHub, 23 to 65 ms on BBC News.
- The whole window by the walk, with the nine points: 0.7 s on Wikipedia, 0.8 s on GitHub, 0.7 s on BBC News, 1.0 s on "United States". Without them, on a quieter PC: 0.4, 0.6, 0.4 and 0.7 s.
- After scrolling to 15, 45, 46 and 80% (with UI Automation's own scroll call): all own-font runs matched on Wikipedia down to 46%, 21 of 35 in its references. GitHub: all 11, 3 of 4, 6 of 8 and 5 of 9. BBC News, similar font at 0.85: 0 of 2, 1 of 5, no text there, and 5 of 14.
- Not tried: password fields, Chrome, Edge, Notepad, File Explorer, scrolling by hand.
