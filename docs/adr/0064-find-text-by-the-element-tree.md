# 0064: Find the text in the view by walking the element tree

Status: Proposed
Date: 2026-12-27
Item: 14.2a, 14.2b and 14.4 (Phase 14, M7)
Supersedes: in part 0061 ("What it reads": `GetVisibleRanges`, then the rest of the window; the range guard for each line; which page the stop rule is about). Its thread, `TextRun`, size rule and setting stay.

## Context

- 14.1 met 0061's stop rule: `GetVisibleRanges` alone takes 0.2 to 3.2 s, because it answers for the whole page (docs/prototypes/redrawn-text.md).
- A second trial on 2026-12-27 (throwaway code, Brave, hidden desktop, 10x view with half a view around it, 2560x1440) compared other ways. Same places as 14.1, plus Wikipedia's "United States" as a very long page. Medians of the six views, lowest to highest:

| Way | Wikipedia | GitHub | BBC News | United States |
|---|---|---|---|---|
| As in 14.1 | 309 to 909 ms | 2.0 to 2.5 s | 1.1 to 1.4 s | not run |
| One `FindAll` for Text elements on the screen | 64 to 112 ms | 99 to 160 ms | 55 to 221 ms | about 0.72 s for the search alone |
| Walk the tree, skipping what lies outside | 37 to 101 ms | 75 to 135 ms | 24 to 108 ms | 25 to 195 ms |
| The same with nine points first | 124 to 200 ms | 191 to 312 ms | 70 to 189 ms | 53 to 254 ms |

- The last row was measured while the PC was about 1.5 times slower (the old way took 2.3 s instead of 1.4 s on Wikipedia's whole window). The points themselves took 24 to 72 ms.
- Without the points the walk finds **nothing** on a scrolled page: the page's outer box is one screen high and scrolls away, although its content does not.
- The walk misses 2 to 5% of the characters that the old way finds: button labels, list markers and a few pieces of text.
- Brave gives headings and links as Text elements that hold other Text elements. A later line of a paragraph starts with a rectangle 1 pixel wide on the line before it.
- Far down "United States" (80%, a list of references) a view took 0.5 to 1.1 s. Its first views after loading had Text elements but no rectangles; later ones had them. Single reads now and then took 0.8 to 1.1 s.
- 150% was tried only without the points: 23 to 103 ms on the three pages.
- Not tried: password fields, Chrome, Edge, zoom under 10x.

## Options

1. **Walk the tree from the top, skipping boxes outside the view, with nine points first.** Cost follows what is in the view. Each element's `IsPassword` comes with the walk. Misses text that sticks out of its box where no point hits it.
2. **One `FindAll` with a condition.** Simplest, one call, misses less. Its time grows with the page, and long pages pass the 500 ms timeout.
3. **`RangeFromPoint` on a grid of points.** 0.3 to 1 ms each, but about 400 points for a view, then the same work for each line. Its total was not measured.
4. **End Phase 14.** No cost; text stays enlarged pixels.

## Decision

Recommendation: **option 1.**

**Area:** the view with half a view around it, cut to the holder's rectangle. The rest of the window is not read any more; 0063's "the view moved to text not read yet" covers it.

**Steps**, on the text thread. One cache request with the raw tree filter: control type, `IsPassword`, runtime id, bounding rectangle.
1. The holder (Document or Edit) is found as 0061 says, every element on the way `IsPassword` false.
2. **Points:** `ElementFromPoint` at 1/6, 1/2 and 5/6 of the area both ways. From each, raw parents up to the holder or an id already kept, at most 64. If the holder is reached, the ids on the way are *kept*; otherwise the point is dropped.
3. **Walk** from the holder: `FindAllBuildCache(TreeScope_Children, true condition)`.
   - A child whose `IsPassword` is not known to be false is dropped with everything in it.
   - A child with a non-empty rectangle outside the area is dropped, unless it is kept.
   - All others are walked into, Text elements too. A Text element with no children is a **leaf** if its rectangle meets the area.
4. **Each leaf:** `RangeFromChild`, its rectangles, then `GetAttributeValues`. Rectangles on one row: one run. On several rows: line by line with `MoveEndpointByUnit(Line)` as in `text_probe`, dropping rectangles 1 pixel wide; if the first was dropped, the spaces at the start of the text go too. Lines outside the area are skipped. Mixed attributes: split by Format, then Word.
5. `GetText` last, only for runs in the area. `Name` is never asked for.

**Passwords.** The walk replaces the range guard here: a leaf's range is only that element's text, and everything from the holder down to it said `IsPassword` false. A leaf whose range has another enclosing element is dropped (`GetEnclosingElement`, one call, compared by runtime id).

**Limits.** 1 s for a read, 4000 elements, 300 lines for a leaf; then what is there is used. A failed call drops its element. One timeout ends the read; two reads in a row that time out leave that window alone for 5 s.

**Not ready.** Leaves but no rectangles, or no leaves: read again as 0065 says.

**First, 14.2a.** `text_probe` reads this way and is run again on the four pages, still and scrolled to 15, 45 and 80%, at 100% and 150%, and on a local page with password fields (empty, filled, inside a line, in an editable area). **Stop and report** if the median of the views is over 300 ms on Wikipedia, GitHub or BBC News, or if any text from a password field is read. "United States" is reported, not a stop.

**Tests.** The walk's rules as pure functions over a made-up tree: outside is skipped, a kept box is not, unknown `IsPassword` drops the branch, a Text with children is no leaf, the limits; the 1 pixel rectangle and its space.

## Consequences

- Easier: a view is read in a fraction of the time, and the parts of a page outside the view cost little.
- Harder: a hundred or more small calls for each read, answered by the browser itself. Whether that is felt while browsing is for 14.6.
- Button labels, and text sticking out of its box, stay enlarged pixels.
- Far down very long pages text sharpens about a second late, or only in part.
- At low zoom the area is most of the window: 0.4 to 1 s in the trial.
- Invariant 9 gets a line for the text thread when 14.4 is built.
