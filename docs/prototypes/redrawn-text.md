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

## Third run: the element tree and the stricter check (14.2a, 2026-12-27, ADR 0064, 0065)

Run by Claude on a hidden desktop as approved in chat: Brave only, release build, UI Automation's timeout at the app's 500 ms. `text_probe` now reads as ADR 0064 says. Pages: the three of 14.1, Wikipedia's "United States", and a local page with six password fields; still and scrolled to 15, 45 and 80%, at 100% and 150%. Six views at each place, five reads each after a first one. All pages of a scale were open at once, read one after another. Script: `scripts/verify/t-14.2a.ps1` (local).

### Result

1. **Speed passes.** No place on Wikipedia, GitHub or BBC News is over 300 ms, and no single view's median either.
2. **No password text was read**, and the text around the fields was.
3. **The check with the page's own font passes**: 0.6% of the wrong texts got through at 100% and 0.4% at 150%, limit 1%.
4. **ADR 0065's stop rule is met for the similar font**: on BBC News 2 of 3497 wrong texts passed at 100% (0 of 2285 at 150%), and it allows none. Another word of 4 letters passed in the place of "News", and another of 2 letters in the place of "or". Phase 14 stops here until you decide.
5. **The similar font keeps much less of BBC News than ADR 0065 expected**: 64 of 225 clear runs at 100% (28%, not about half) and 15 of 139 at 150% (11%, not about a quarter).
6. **ADR 0064 loses links**, and its nine points sometimes miss a whole view. Both below.

### Speed

Milliseconds for a view, finding the text element included: the median of the views' medians, and the lowest and highest of them.

| Page | Scale | Still | 15% | 45% | 80% |
|---|---|---|---|---|---|
| Wikipedia | 100% | 181 (90 to 238) | 112 (102 to 145) | 125 (70 to 147) | 206 (161 to 240) |
| Wikipedia | 150% | 96 (83 to 119) | 80 (59 to 95) | 102 (78 to 113) | 130 (103 to 195) |
| GitHub | 100% | 164 (112 to 205) | 102 (100 to 175) | 131 (102 to 135) | 122 (108 to 126) |
| GitHub | 150% | 148 (109 to 252) | 90 (one view) | 117 (99 to 129) | 101 (95 to 124) |
| BBC News | 100% | 124 (80 to 151) | 58 (57 to 64) | 76 (59 to 98) | 101 (65 to 110) |
| BBC News | 150% | 102 (56 to 106) | 66 (62 to 66) | 65 (28 to 93) | 89 (77 to 107) |
| United States | 100% | 198 (106 to 268) | 170 (105 to 244) | 189 (118 to 199) | **368** (63 to 444) |
| United States | 150% | 77 (66 to 148) | 159 (124 to 166) | 115 (99 to 128) | **327** (291 to 345) |

- "United States" is reported, not a stop. At 80% it is a list of references.
- Single reads took up to 419 ms on Wikipedia, 297 on GitHub and 159 on BBC News.
- Views with no text in them are left out: 1 of 48 on Wikipedia, 12 on GitHub, 13 on BBC News. Some of them had text that was missed or dropped (below).
- The same Wikipedia place, alone on the PC, took 91 and 109 ms in two earlier runs, not 181: the other pages open beside it cost time.

### Passwords

- Six fields: empty with a hint, filled, inside bold text in a line, in an editable area with and without a role, and in a label. No run lies over a field, holds bullets or holds the test password, in the 12 views, the two reads of the whole window, or a view at the middle of every text box.
- 16 of the 18 runs of the window at 100% and 17 of 20 at 150% hold the word that stands around the fields.
- At the middle of a password field the read normally stops at once. At 5 of 12 such places (4 of them at 150%) `ElementFromPoint` gave an element that is not the field, and the text around it was read, without the field's.
- The two text boxes and the address bar gave nothing at all: their text is not a Text element under them. Text in web text boxes stays enlarged pixels.

### The check

Wrong text is the words of the page's other runs, drawn in a clear run's place; only those that pass the width limits count. Sums over the four places of a page, so what stays on the screen while scrolling counts more than once.

| Page | Scale | Right text kept | Wrong text let through |
|---|---|---|---|
| Wikipedia, own font | 100% | 343 of 359 | 12 of 2388 |
| GitHub, own font | 100% | 141 of 172 | 1 of 606 |
| United States, own font | 100% | 638 of 698 | 70 of 10321 |
| **All, own font** | 100% | 1140 of 1248 (91%) | **83 of 13333 (0.6%)** |
| Wikipedia, own font | 150% | 269 of 297 | 3 of 2578 |
| GitHub, own font | 150% | 93 of 109 | 0 of 489 |
| United States, own font | 150% | 443 of 490 | 41 of 8173 |
| **All, own font** | 150% | 822 of 914 (90%) | **44 of 11291 (0.4%)** |
| **BBC News, similar font** | 100% | 64 of 225 (28%) | **2 of 3497** |
| BBC News, similar font | 150% | 15 of 139 (11%) | 0 of 2285 |

- "All" has the password page (35 of 35, 0 of 63) and one run of BBC News in it.
- The wrong texts that passed with the own font have 1 to 5 characters, nearly all 1 or 3.
- **The cookie banner:** no run under it passed. Three runs marked as covered did at 100%; a picture showed that they are the banner's own words, as in 14.1. The picture was deleted.
- The hidden text of 14.1, where the page shows "4h", now fails on its ink (about a quarter).
- After a scroll the read 150 ms later gave the same runs and matches as those up to 1.5 s later, on every page but BBC News at 80%, where the text came and went. GitHub's late text from ADR 0065 was not seen again.

### What ADR 0064 loses

- **Links.** It drops a leaf whose range has another enclosing element. That was 157 of 634 leaves on Wikipedia, 207 of 433 on GitHub, 75 of 325 on BBC News and 336 of 1388 on "United States" at 100%, whole window, and about the same share at 150%. In every one the enclosing element was the leaf's own parent, with exactly the same text in it. The walk has already checked that parent's `IsPassword`.
- **What allowing those would cost** (`--accept-parent`, the same run again): still under 300 ms everywhere but at 80% of "United States" (392 and 468 ms); no password text; wrong text with the own font 78 of 28242 at 100% and 53 of 25512 at 150%; BBC News 124 of 300 kept and 2 of 5670 wrong at 100%, 23 of 182 and 0 of 3887 at 150%. There a fourth run marked as covered passed on BBC News at 100%. BBC News was run again for it (100%, `--accept-parent`, four places down the page): the same count, four, and a picture showed that all four are the banner's own words. The extra one is most likely its link "We use cookies", as links are what `--accept-parent` adds; the first run's log was gone, so the two were not compared. Nothing under the banner passed. The picture was deleted.
- **Whole views.** The nine points can all fall beside the text, and then the walk stops at the page's outer box. Of the runs that a read of the whole window with 81 points found in the views, the views missed 9 of 339 on Wikipedia, 23 of 149 on BBC News, 10 of 702 on "United States" and none on GitHub at 100%; 2 of 212, 5 of 73, none and none at 150%. The same view can be found in one run and missed in the next.
- With nine points for the whole window, one read of Wikipedia at 80% found nothing at all. At low zoom the area is most of the window, so this matters more there; low zoom was not measured.
- `FindAll` for an element's children gave the same children as the raw view walker, for 300 elements a page.

Not tried: Chrome, Edge, Notepad, File Explorer, zoom under 10x, scrolling by hand.
