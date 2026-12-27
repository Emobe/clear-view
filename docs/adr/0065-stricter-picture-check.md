# 0065: A stricter check against the picture, and a second read after scrolling

Status: Accepted
Date: 2026-12-27
Item: 14.2a, 14.2b, 14.4 and 14.5 (Phase 14, M7)
Supersedes: in part 0063 (the limits 0.6 and 0.4, the 3 pixel blur, and when text is read again). The rest of 0063 stays.

## Context

- 14.1: with the similar font, two pieces of wrong text passed on BBC News (0.41, and 0.46 to 0.48). 0063 allows none.
- To see what the check is worth, the trial for 0064 drew the words of other runs on the page into each run's place, at 100%: text that must fail. Four pages; texts more than 60% alike were left out. For the similar font, all pages were also treated as if their font were unknown.

| Check | Right text kept | Wrong text let through |
|---|---|---|
| Own font, 0.60 (today) | 384 of 405 | 80 of 4457 |
| **Own font, 0.70** | 384 of 405 | 27 of 4457 |
| Own font, 0.75 | 379 of 405 | 11 of 4457 |
| Similar font, blur 3, 0.40 (today) | 510 of 536 | 6319 of 6719 (94%) |
| Similar font, blur 1, 0.80 | 422 of 536 | 160 of 6719 |
| **Similar font, blur 1, 0.85** | 375 of 536 | 69 of 6719 |

- On BBC News alone, the page the similar font is for, blur 1 with 0.85 kept 53 of 96 and let 0 of 1188 through at 100%; at 150%, 15 of 53 and 0 of 895 (measured before a fault in the trial was fixed that failed some right text, so the 15 may be too low).
- The 11 characters that passed in 14.1 are hidden text ("4h" is what shows). The picture had a quarter of the ink the drawn text has.
- Asking UI Automation what lies on top of a run is no help: it called 20 of 119 runs on Wikipedia covered, many of which match the picture at 0.9 or better. It also took as long as the rest of the read.
- After a scroll on GitHub the first read, 150 ms later, matched 0 of 11 runs, and the next one 11 of 11. On BBC News text appeared only at the third read. The picture was not compared between those reads, so it may have stood still; 0063 reads again only when it changes.
- In Wikipedia's list of references (small text at a size between whole pixels) 21 of 35 runs reached 0.75.

## Options

1. **Stricter limits, an ink test and a second read.** No calls added to a read. Less text on pages with an unknown font is redrawn.
2. **Keep the limits and ask what is on top.** Slower, and refuses right text (above).
3. **Drop the similar font.** Nothing wrong can come from it, but BBC News stays as today, against PRODUCT.md "Where a site doesn't name its font, a similar one is used".

## Decision

Recommendation: **option 1.**

**The check**, in `text_check`:
- **Own font:** no blur, at least **0.70**.
- **Similar font:** both sides blurred by **1 pixel**, at least **0.85**.
- **Ink**, both: the sum of the picture's coverage divided by the drawn run's, before any blur, must be **0.6 to 1.6**. A drawn run with no ink fails.
- Background share, shifts and the width limits stay as in 0063.

**Reading again.** 0063's rule stays (the picture changed or the view moved, then still for 150 ms, at most every 500 ms). Added, while picture and view stay the same:
- A read in which **no run** was found, or no run had a rectangle: again after 500 ms, at most 3 times.
- A read in which **some run failed on its score or ink**: once more after 500 ms. Runs that passed stay on the screen meanwhile.
- A change of the picture or the view ends these and starts afresh. The rule is a pure function in cv-core (`ReadAgain`): what the last read gave, how many tries, the time, whether anything changed.

**In 14.2a** `text_probe` uses these limits and draws other runs' words into each place, as the trial did. **Stop and report** if a run under BBC News' cookie banner passes, or over 1% of the wrong texts pass with the own font, or any does with the similar font on BBC News.

**Before 14.5** you decide with 14.2a's numbers whether a page that is about half redrawn is worth it. If not, 14.5 is dropped and PRODUCT.md changes.

**Tests.** cv-core: each limit just under and just over; a quarter of the ink fails with a good score; no ink; `ReadAgain`: nothing found reads 3 times more and stops, a failed run reads once more, all passed reads no more, a change starts afresh.

## Consequences

- Easier: hidden and covered text is refused by two tests instead of one.
- Harder: on pages with an unknown font about half the text turns sharp at 100%, and about a quarter at 150%, next to text that does not.
- Some small text at odd sizes stays as today.
- The check can't be perfect: words of nearly the same shape can pass. The made-up wrong texts are a harder test than a page normally gives, but no proof.
- A still page with a run that never matches costs one more read, not one every 500 ms.
