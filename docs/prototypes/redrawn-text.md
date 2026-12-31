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

## Fourth trial: links, whole views, and what the check misses (2026-12-28, for ADR 0066 to 0068)

Throwaway changes to `text_probe`, not kept. Brave, hidden desktop, 2560x1440, six views a place with half a view around each, one read a view and way. "Missed" are the runs that a read of the whole window with 81 points found in the view and the read of the view did not.

### Finding the text

"Nine" is ADR 0064. "Boxes" is ADR 0066's rule with the nearest holder: also walks boxes about as big as the document and tall boxes beside the area; asks the points only if nothing was found. Still and at 15, 45 and 80%, 24 views; median ms (highest), runs missed.

| Page | Scale | Nine | Boxes |
|---|---|---|---|
| Wikipedia | 100% | 151 (290), 9 of 457 | 122 (270), 3 |
| GitHub | 100% | 158 (271), 0 of 264 | 127 (221), 0 |
| BBC News | 100% | 72 (179), 60 of 190 | 74 (160), 7 |
| United States | 100% | 219 (564), 18 of 811 | 199 (547), 0 |
| Wikipedia | 150% | 104 (229), 2 of 291 | 81 (182), 8 |
| GitHub | 150% | 132 (160), 0 of 171 | 103 (222), 0 |
| BBC News | 150% | 76 (149), 6 of 104 | 71 (139), 2 |
| United States | 150% | 167 (496), 0 of 488 | 151 (453), 9 |

Lower zoom, 100%, still and at 45%, 12 views. "View only" is when the text inside the view was done, the margin not yet.

| Page | Zoom | Nine | Boxes | Boxes, view only |
|---|---|---|---|---|
| Wikipedia | 4x | 266, 75 of 668 | 248, 6 | 178 |
| GitHub | 4x | 272, 0 of 633 | 241, 0 | 193 |
| BBC News | 4x | 250, 54 of 482 | 216, 21 | 149 |
| United States | 4x | 470, 97 of 1392 | 420, 6 | 289 |
| Wikipedia | 2x | 524, 13 of 1376 | 499, 13 | 362 |
| GitHub | 2x | 463, 0 of 1313 | 422, 0 | 334 |
| BBC News | 2x | 398, 103 of 977 | 376, 37 | 291 |
| United States | 2x | 966, 1167 of 3627 | 1000, 593 | 777 |

- "United States" at 2x met the 1 s limit in most views.
- A smaller margin at 2x (256x144 px each side) took 17 to 28% less time and lost a quarter to a third of the runs, all in the margin. Not taken.
- Other ways tried on scrolled pages at 100% (18 views; Wikipedia, GitHub, BBC News; 131 ms, 145 ms and 77 ms with the nine points): four more points around each one that hit only the page, 173 ms and 163 ms on Wikipedia and BBC News, with 3 and 4 runs missed; every box walked down to six levels, 210, 285 and 387 ms, 0, 0 and 4 missed.
- **Links:** in every read of a whole window, on all pages, scales and places, a leaf with another enclosing element was the only child of that element, and the element was the leaf's parent. No leaf had one that was not.
- **Frames:** on a local page with a frame in it, the nearest holder missed 7 of the 24 runs in the views, all in the one view with its middle in the frame. With the outermost Document none was missed. It cost 6 to 9 ms more (100%, still and at 45%), and gave no password text on the password page.

### What the check lets through

A local page with one special thing in each line, 100% and 150%. "Ink" and "ground" are ADR 0068's two numbers, the worst square of the run; its limits are 0.20 and 0.50.

| Line | Score | Ink | Ground |
|---|---|---|---|
| Plain | 0.94, 0.99 | 0.04, 0.02 | 0, 0 |
| One word selected | 0.81, 0.86 | 0.27, 0.28 | 1, 1 |
| One word marked by a search, two colours | 0.90 to 0.96 | 0.27 to 0.35 | 1 |
| Words marked in a pale colour | 0.96, 0.97 | 0.06, 0.05 | 1, 1 |
| Right end covered | 0.87, 0.90 | 0.27, 0.29 | 0, 0 |
| Lower part covered | 0.76, 0.81 | 0.27, 0.26 | 0, 0 |
| First letters covered | 0.90, 0.94 | 0.28, 0.28 | 0, 0 |
| Struck through | 0.79 to 0.85 | 0.10 to 0.14 | 0.14 to 0.23 |
| Soft shadow | 0.92, 0.96 | 0.13, 0.11 | 0.31, 0.72 |
| Half see-through | fails on its ink | | |
| Slow gradient | fails on its background | | |

- Right text with its own font that passed 0065's check: 974 runs at 100% (Wikipedia, GitHub, "United States", still and at 45%) and 344 at 150% (Wikipedia, GitHub, still and at 80%). Highest ink 0.15, highest ground 0.36. None is refused.
- Wrong text that passed 0065's check: 78 pieces, 77 still pass.
- An emoji and Chinese letters in a line passed (0.94 to 0.97): DirectWrite falls back to a font of its own, as Brave does.
- Brave reports strikethrough as 1, a wavy underline as 8, a plain one as 1.
- **Underlines:** as DirectWrite places them, 2 of 4 links on the local page and 1 of 14 underlined runs on GitHub passed; with the line where the picture has it, all of them, and the links scored 0.90 to 0.94.

### Glyph masks and comparing frames

- `CreateGlyphRunAnalysis`, natural symmetric rendering, no grid fit, grey antialiasing, then `CreateAlphaTexture` with the 1x1 type: 17 levels of grey at every size from 16 to 640 px, no failure. Microsoft's page calls that type bi-level. 41 masks took 4 to 9 ms up to 160 px, 17 ms at 320 px and 43 ms at 640 px (4.9 MB).
- `TranslateColorGlyphRun` told an emoji from letters: `DWRITE_E_NOCOLOR` (0x8898500C) for all others.
- Comparing the pixels of two frames, nothing changed: 0.01 ms for 256x144, 0.02 ms for 384x216, 0.2 ms for 1280x720, 0.5 ms for 1920x1080, 2.2 ms for 3840x2160.

Not tried: Chrome, Edge, frames from another site, a film in the view, any of this inside the magnifier.

## Fifth run: the rules in cv-core (14.2b, 2026-12-28, ADR 0066, 0068)

`text_probe` now uses cv-core's `text_walk`, `text_check` and `screen_text`, the code the app will use, without the similar font. Run once to see that nothing got worse and that the numbers of ADR 0066 and 0068 hold: Brave, hidden desktop, release build, 2560x1440, 10x view with half a view around it, six views a place, three reads each after a first one, pages of a scale open at once.

"A view" is the median of the views' medians. "Missed" are runs that a read of the whole window with 81 points found in the views and the view's own read did not.

| Page | Scale | Places | A view, ms | Missed | Own words kept | Wrong words let through |
|---|---|---|---|---|---|---|
| Wikipedia | 100% | still, 45% | 102, 124 | 4 of 186 | 199 of 206 | 7 of 1637 |
| GitHub | 100% | still, 45% | 147, 116 | 0 of 171 | 188 of 217 | 5 of 2815 |
| BBC News | 100% | still, still | 100, 72 | 4 of 105 | none checked | none checked |
| United States | 100% | still, 45% | 201, 208 | 0 of 373 | 372 of 405 | 63 of 8053 |
| Wikipedia | 150% | still, 80% | 65, 141 | 3 of 179 | 204 of 255 | 1 of 4479 |
| GitHub | 150% | still, 80% | 109, 105 | 0 of 87 | 120 of 140 | 2 of 2340 |
| BBC News | 150% | still, still | 91, 76 | 2 of 60 | none checked | none checked |
| United States | 150% | still, 80% | 64, **422** | 3 of 217 | 271 of 314 | 6 of 6783 |

- No view was cut by a limit or timed out. 80% of "United States" is over 300 ms again, as in 14.2a; it is reported, not a stop.
- BBC News did not scroll this time; the page was read twice as it was. All its runs were left out, as it does not name its font.
- Wrong words, all pages: 75 of 12505 at 100% (0.6%) and 9 of 13602 at 150% (0.1%).
- ADR 0068's parts refused one of the clear runs that had passed the tests before: on "United States" at 80% and 150%, a place that was not in its own measurements (ground 0.53, limit 0.50).
- All 13 clear underlined runs of GitHub passed, and all four links of the local page.
- The local page with one special thing in each line: every selected, marked and covered line was refused, with the squares' numbers ADR 0068 gives (ink 0.26 to 0.35, or all of the ground). The text with a soft shadow was refused at 150%, as there. The three struck through or wavy underlined texts gave no run.
- The page with password fields, 100% and 150%: no run may hold a password, in the 12 views, the two reads of the window and at every text box, and the text around the fields was read. At the middle of a password field the read stopped at once, but at 3 of the 6 at 150%, where `ElementFromPoint` gives another element, as in 14.2a (4 of 6); there too nothing of the field was read.
- The local page with a frame: no run missed.
- An underline is taken only when the picture goes better with the line than without any. Without that rule, a run that is said to be underlined but shows no line could pass with a thin line at the feet of its letters.

Not tried: Chrome, Edge, zoom under 10x, a film in the view.

## The text layer (14.3, 2026-12-28, ADR 0062, 0067)

**At 4K the limit is not safely met**; at 2560x1440, where ADR 0069 now judges it, it is (last part). ADR 0062 says to stop over 3 ms in all, the filter included. Smooth edges with fringe removal at 2x, the view moving:

| Shader | 100 runs over 92.6% of the view | 100 runs over 3.9% of the view |
|---|---|---|
| First version | **3.10 to 3.15** (3 runs), then 3.07 to 3.62 (7 runs, 7 over 3) | 2.94 to 3.48 (7 runs, 3 over 3) |
| Filter left out where text covers the picture | 0.58 to 0.68 (12 runs) | 2.91 to **3.45** (12 runs, 4 over 3; median 2.93) |

- The shader now reads the layer first and leaves the filter out for the pixels that text covers altogether. That helps by as much as text covers, so little text costs what no text costs: 2.89 to 3.42 ms in the same 12 runs, median 2.92, 3 over 3. What is left is the filter.
- The 12 runs are two series. In the first (7 runs, in turn with the first version) the sparse scene gave 3.37, 2.93, 3.12, 3.45, 3.19, 2.98 and 2.93 ms, median 3.12. In the second (5 runs, the graphics card's clock logged, about 1900 MHz and hardly ever held back) 2.91 to 2.94 ms. The first series had slow stretches, about 15% slower, in both shaders, with and without text. Why was not found; the clock was not logged then.

RTX 3070, release build, offscreen, 3840x2160. ms per frame, CPU and GPU together, 300 frames each. The picture is the diagonal stripes of `bench_modes_4k`, its slowest. The scenes are made up, 60 masks each: 400 glyphs at 10x, 12000 at 2x, 500 in the sparse one. `cargo test --release -p cv-magnifier bench_text_4k -- --ignored --nocapture`. The table is the shader as it is now, medians of the 12 runs:

| Mode | Zoom | Covered | No text | Text, view still | Text, view moving |
|---|---|---|---|---|---|
| Bilinear | 10x | 91.6% | 0.29 | 0.23 | 0.33 |
| Bicubic | 10x | 91.6% | 0.41 | 0.23 | 0.33 |
| Bicubic, sharpened, no fringes | 10x | 91.6% | 1.86 | 0.39 | 0.49 |
| Smooth edges, no fringes | 10x | 91.6% | 2.66 | 0.51 | 0.62 |
| Bilinear | 2x | 92.6% | 0.31 | 0.24 | 0.37 |
| Bicubic | 2x | 92.6% | 0.45 | 0.25 | 0.38 |
| Bicubic, sharpened, no fringes | 2x | 92.6% | 1.92 | 0.36 | 0.49 |
| Smooth edges, no fringes | 2x | 92.6% | 2.91 | 0.45 | 0.58 |
| Bilinear | 2x | 3.9% | 0.31 | 0.34 | 0.36 |
| Bicubic | 2x | 3.9% | 0.44 | 0.45 | 0.47 |
| Bicubic, sharpened, no fringes | 2x | 3.9% | 1.92 | 1.89 | 1.92 |
| Smooth edges, no fringes | 2x | 3.9% | 2.92 | 2.90 | 2.93 |

- Once for a new scene, on the render thread: 0.5 ms at 10x, 0.8 ms at 2x. The first scene also compiles the layer's pipeline, 5 to 18 ms. Comparing 100 runs with a new frame: 0.03 ms at 10x, 0.4 ms at 2x, where they cover most of the monitor. These are not in the table.
- With text the pixels are those of the first version: 768 renders, 3 pictures, 4 crops, every mode, filter, sharpening and fringe setting.

Switched off, against the build before it (`bench_modes_4k`, builds run in turn, three times; the best of three for each row, averaged over its 3 pictures and 2 zooms):

| Mode | Before | First version | Now |
|---|---|---|---|
| Bilinear | 0.257 | 0.285 | 0.266 |
| Bicubic | 0.370 | 0.412 | 0.410 |
| Sharp | 0.250 | 0.292 | 0.271 |
| Smooth edges | 1.740 | 1.772 | 1.752 |
| Bicubic, sharpened | 1.031 | 1.058 | 1.043 |
| Bicubic, no fringes | 0.808 | 0.835 | 0.849 |
| Bicubic, sharpened, no fringes | 1.902 | 1.916 | 1.896 |
| Smooth edges, no fringes | 2.235 | 2.261 | 2.252 |

- The same pixels as before it: 576 renders, 3 pictures, 3 crops, every mode, filter, sharpening and fringe setting.
- Up to 0.04 ms more per frame. Less than the first version in every row but Bicubic without fringes, which is 0.01 ms slower.
- Creating the magnify pipeline, first time in a process, five each in turn: 1.81 to 2.63 s before (median 2.19), 1.87 to 2.34 s with the first version (2.10), 1.88 to 2.47 s now (2.09). No difference shows.

Looked at, at 10x: Segoe UI, underlined Arial, and bold light on dark with a Chinese letter, drawn from the font over a picture DirectWrite made at 1x. Stems are even and in one solid colour, the letters lie where the enlarged ones do, and Inverted inverts them. Right outside a run's rectangle a faint trace of the enlarged letters can show, up to about one screen pixel wide, where a letter reaches the rectangle's edge: the filter mixes neighbouring pixels there.

Not tried: another graphics card, text read from a real window, any of this in the running app.

### At the monitor's own size (2026-12-28, ADR 0069)

**Inside the limit.** ADR 0069 judges the 3 ms at 2560x1440, the main monitor's size; the 4K rows above stop nothing any more. The same bench and picture with `CV_BENCH_SIZE=2560x1440`, now in all eight combinations. Median of 5 runs, the highest in brackets, ms per frame. The slowest frame of all with text: 1.34 ms.

| Mode | Zoom | Covered | No text | Text, view still | Text, view moving |
|---|---|---|---|---|---|
| Bilinear | 10x | 92.2% | 0.65 (0.88) | 0.11 (0.40) | 0.27 (0.28) |
| Bicubic | 10x | 92.2% | 0.21 (0.21) | 0.11 (0.11) | 0.26 (0.29) |
| Sharp | 10x | 92.2% | 0.13 (0.13) | 0.10 (0.10) | 0.26 (0.27) |
| Smooth edges | 10x | 92.2% | 0.99 (0.99) | 0.21 (0.21) | 0.27 (0.29) |
| Bicubic, sharpened | 10x | 92.2% | 0.48 (0.48) | 0.14 (0.14) | 0.28 (0.29) |
| Bicubic, no fringes | 10x | 92.2% | 0.38 (0.38) | 0.13 (0.13) | 0.26 (0.30) |
| Bicubic, sharpened, no fringes | 10x | 92.2% | 0.84 (0.85) | 0.18 (0.18) | 0.24 (0.26) |
| Smooth edges, no fringes | 10x | 92.2% | 1.20 (1.20) | 0.23 (0.23) | 0.29 (0.30) |
| Bilinear | 2x | 92.4% | 0.14 (0.14) | 0.12 (0.12) | 0.24 (0.26) |
| Bicubic | 2x | 92.4% | 0.20 (0.20) | 0.12 (0.12) | 0.24 (0.27) |
| Sharp | 2x | 92.4% | 0.15 (0.15) | 0.12 (0.12) | 0.25 (0.28) |
| Smooth edges | 2x | 92.4% | 1.11 (1.12) | 0.23 (0.23) | 0.28 (0.28) |
| Bicubic, sharpened | 2x | 92.4% | 0.48 (0.49) | 0.15 (0.15) | 0.25 (0.26) |
| Bicubic, no fringes | 2x | 92.4% | 0.39 (0.39) | 0.14 (0.14) | 0.25 (0.26) |
| Bicubic, sharpened, no fringes | 2x | 92.4% | 0.86 (0.86) | 0.19 (0.19) | 0.26 (0.28) |
| Smooth edges, no fringes | 2x | 92.4% | 1.31 (1.32) | 0.25 (0.25) | 0.31 (0.32) |
| Bilinear | 2x | 8.7% | 0.14 (0.14) | 0.16 (0.16) | 0.26 (0.27) |
| Bicubic | 2x | 8.7% | 0.20 (0.21) | 0.20 (0.20) | 0.26 (0.28) |
| Sharp | 2x | 8.7% | 0.15 (0.15) | 0.17 (0.17) | 0.24 (0.26) |
| Smooth edges | 2x | 8.7% | 1.12 (1.12) | 1.11 (1.11) | 1.13 (1.14) |
| Bicubic, sharpened | 2x | 8.7% | 0.49 (0.49) | 0.47 (0.47) | 0.50 (0.50) |
| Bicubic, no fringes | 2x | 8.7% | 0.39 (0.39) | 0.38 (0.38) | 0.40 (0.40) |
| Bicubic, sharpened, no fringes | 2x | 8.7% | 0.86 (0.87) | 0.83 (0.83) | 0.85 (0.86) |
| Smooth edges, no fringes | 2x | 8.7% | 1.31 (1.31) | 1.30 (1.30) | 1.33 (1.34) |

- The first row of each run (Bilinear, 10x, no text) is high, probably because the graphics card is still waking up (not checked).
- A new scene: 0.4 to 0.6 ms for the render thread. Comparing 100 runs with a new frame: up to 0.25 ms.
- **Switched off**, five runs in turn with the build before 14.3, medians, averaged over 3 pictures and 2 zooms: Smooth edges 0.796 before and 0.803 now, with fringes removed 1.008 and 1.021, Bicubic with fringes removed 0.369 and 0.385 (the largest difference), Sharp 0.121 and 0.130, Bicubic sharpened 0.470 and 0.477, with both 0.856 and 0.856. Plain Bilinear and Bicubic jumped by more than the difference between the builds.

## The text thread (14.4, 2026-12-28)

`text_events` runs the app's own text thread on one window, with that window's picture instead of the captured screen and a view that stands still. Release build, hidden desktop, new browser profiles, 10x unless said. **The app itself was not run**, so the overlay, the shader and the thread have not been seen working together.

| Page | Texts in and around the view that match | First read | Later reads |
|---|---|---|---|
| Wikipedia, "Screen magnifier", Brave | 17 of 18, further down 13 of 13 | 333 ms | 119 to 240 ms |
| The same at 2x | 107 of 116 | 963 ms | 664 to 890 ms |
| GitHub, microsoft/terminal, Brave | 8 of 10 | 197 to 232 ms | 122 to 240 ms |
| Wikipedia, Edge | 15 of 15, further down 17 of 18 | 292 ms | 125 ms |
| GitHub, Edge | 9 of 10 | 325 ms | 123 ms |
| Light text on black, four fonts, page zoom 100, 150 and 200%, Brave | 8 of 8 each | | |
| The page with password fields, Brave and Edge | 13 of 13 and 9 of 9; the 4 password fields in reach were dropped | 158 and 83 ms | |

- The view's own text comes before the margin's: at 2x the first letters were there after 1.7 s, 65 texts, and the rest half a second later. Those times hold a page that was still loading.
- With the tracked point in a password field nothing is read at all, as ADR 0066 says.
- **Beside something that never stops moving** (a box that slides for ever): 7 reads in 20 s, 1.1, 1.0, 2.0, 4.1, 4.0 and 4.0 s apart, 48 to 133 ms each. So about 15 a minute once it has settled. The text beside it stayed all the time.
- When the view goes the scene goes with it, and the thread stops in 20 to 33 ms.
- **The browser's own zoom** gave nothing before ADR 0070.
- **Long lines in an odd letter size are refused.** Wikipedia's banner reports 12.5 points; its lines are 0.13 to 0.16 px wider per character than drawn, and over 90 to 148 characters the letters drift away from the picture's (score 0.43 to 0.45, limit 0.70). The rounding to half a point is the likely cause, not proven. Drawing at the size the width asks for, when it is within that rounding, might bring them back; it would need the wrong-text test again.

Not tried: Chrome (not installed), a monitor at another scale than 100% (Brave's own switch was used), a page being typed in, a slower computer.

## The fix for B-023 (2026-12-31, ADR 0071)

Brave, new profiles, hidden desktop, release build, 2560x1400 window. The app itself was not run. `scripts/verify/t-b023.ps1` (local, not in git); the small moves were measured with a throwaway copy of `text_events`.

**Small moves**: the view moves 60 px and stands for 5 or 6 s. The share of the view's dark pixels (blue links do not count) that lie under no redrawn text:

| Page | Zoom | After 2.5 s | After 5 or 6 s | What is left |
|---|---|---|---|---|
| Ice core, "Ice core data", 5 and 4 stops | 2.5x and 2x | 0 to 0.1% | 0 to 0.1% | |
| Ice core, "References", just opened | 2x | 54% | 12.6% | also text that was never reached (B-025) |
| Ice core, "References", the next 3 stops | 2x | 6.2 to 8.6% | 6.2 to 6.8% | list numbers, brackets, short pieces; 6.9% with a trial limit of 6 s |
| United States, "History", 4 stops, from the second on | 2x | 23 to 26% | 23 to 26% | the info box (B-024) |

- In "References" nearly every read met the limit and was repeated, as ADR 0071 says.
- **Shown text went away again in the first run** (144 runs, then 139): neighbours on a line can share one pixel, and a read cut short between them gave one and took the other away. `keep_runs` no longer counts one shared pixel as an overlap; after that the number never fell while the view stood. The two rows for "References" and the 2x one for "Ice core data" were measured after this change, the others before it.
- On "United States" the first text came only with the third read, up to 5 s after the page was opened; Brave gave no text element before. Once four such reads had found nothing, and nothing was redrawn for 10 s, until the picture or the view changes. That is ADR 0067's rule, not new.

**Wrong text**, four pages (Ice core, Screen magnifier, GitHub microsoft/terminal, United States) at 15 and 45%:

| Page zoom | Wrong text let through (limit 1%) | Longest let through | Right text kept |
|---|---|---|---|
| 100% | 121 of 18,276 (0.66%) | 7 characters | 1136 of 1219 |
| 150%, set in the browser | 178 of 21,546 (0.83%) | 7 characters | 998 of 1041 |

- Other sizes are tried from 8 characters on, so none of the wrong text came through them. On Ice core alone it is 1.1% and 1.3%, nearly all of 1 to 3 characters.
- Captions (Arial, reported as 14 px): none refused at 100%, 2 at 150%.

## The fix for B-024 (2026-12-31, ADR 0072)

Brave, new profiles, 100%, hidden desktop, release build, 2560x1400 window, `text_events` and `text_probe`. The app itself was not run. What asking tall boxes above the area costs is in ADR 0072.

**United States, opened at "History"**

| | Before | After |
|---|---|---|
| Info box, 2x | all pixels | sharp but for brackets, bullets and single marks |
| Info box, 10x | not measured | sharp but for brackets and single marks; 64 of 102 texts redrawn, none refused by the check |
| Elements looked at, 2x, view with margin | 624 | 1187 |
| Finding the text, 2x, view with margin | 334 to 371 ms | 683 to 881 ms |
| Finding the text, 2x, the view alone (repeats) | 437 ms | 511 to 762 ms |
| Whole view sharp, 2x, page settled | 2 reads (without the box) | 2 to 3 reads, about 3 to 4 s |

- That is what a read costs at the top of the same page too, where the box was found before (580 to 620 ms).
- Nearly every read there meets the 1 s limit now. In the first read after the page opens nothing or 2 texts were shown (43 and 100 before): B-025.
- **Ice core**, 10x, 15% down, six views: the same number of texts as in the B-023 run, 117 to 198 ms (109 to 324 ms then).
- **Wrong text** at "History", where the check now has the box's words too: 96 of 8125 let through (1.2%), 286 of 305 right ones kept. The check itself was not changed. 90 of the 96 have 2 characters, as on the reference marks of other pages; two have 3, and **four have 8 to 12**, where 7 was the longest before. Which texts those are was not looked into; numbers of the same width in the box are the likely kind. With the four pages of the B-023 run: 217 of 26,401 (0.82%, limit 1%).
