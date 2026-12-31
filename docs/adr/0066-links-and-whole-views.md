# 0066: Read links, find whole views by the page's boxes, no similar font

Status: Accepted (auto: /flow:yolo, 2026-12-28); superseded in part by 0072 (which boxes outside the area are looked into)
Date: 2026-12-28
Item: 14.2b and 14.4 (Phase 14, M7)
Supersedes: in part 0064 (the holder in step 1, the nine points first in step 2, which boxes outside are walked in step 3, the order of step 4, "a leaf whose range has another enclosing element is dropped"); in part 0063 ("Similar font (14.5)") and 0065 (its similar font limits, their blur, and "Before 14.5"); in part 0061 (the nearest Document or Edit as the holder). The limits, the password rule and all else stay.

## Context

- 14.2a met no stop rule, but ADR 0064 loses links (up to half the text elements on GitHub) and now and then whole views. You decided on 2026-12-28 to go on with the page's own font, fix both, and drop the similar font (14.5).
- Why links were dropped: `GetEnclosingElement` gives [the innermost element that encloses the range](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-getenclosingelement). For a link's text Brave gives the link, not the text element. In every whole-window read of 2026-12-28 that was the text element's own parent, and the text element was its **only child**. No other case came up.
- Why views were missed: Brave's outer boxes are as big as the document, scroll away with the page, and are dropped as "outside" although their content is in view. The nine points get past them only if one lands on text.
- With the tracked point in a frame inside the page, or in a text box, the nearest holder is that frame or box, and the page around it is not read.
- Measured on 2026-12-28 (docs/prototypes/redrawn-text.md), Brave, 10x view, still and at 15, 45 and 80%, one read per view. Median ms, and runs missed that a read of the whole window found:

| Way | Wikipedia | GitHub | BBC News | United States |
|---|---|---|---|---|
| Nine points first (0064), 100% | 151 ms, 9 of 457 | 158, 0 of 264 | 72, 60 of 190 | 219, 18 of 811 |
| **By the boxes, 100%** | 122 ms, 3 | 127, 0 | 74, 7 | 199, 0 |
| Nine points first, 150% | 104 ms, 2 of 291 | 132, 0 of 171 | 76, 6 of 104 | 167, 0 of 488 |
| **By the boxes, 150%** | 81 ms, 8 | 103, 0 | 71, 2 | 151, 9 |

- What is still missed lies in small boxes: a banner fixed to the screen inside a box that scrolled away, and text that sticks out of its box.
- Lower zoom, by the boxes, still and at 45%: at 4x 216 to 420 ms; at 2x 376 to 499 ms, and on "United States" the read ends at the 1 s limit. The text inside the view alone took 70 to 80% of that.

## Options

1. **Accept the only child's parent; walk boxes as big as the document; points only when nothing is found.** Fewer calls than today. Misses a few runs (above).
2. **Keep the points and add more where they miss.** Four more around each point that hit only the page: 42 to 86 ms more a view on scrolled pages, and BBC News still missed 4 of 129.
3. **Walk every box down to a fixed depth.** Six levels missed nothing on two pages, but BBC News took 376 to 387 ms.
4. For links, **compare the two ranges** instead. One more call each, and a parent with a password field beside the text would need its own rule.

## Decision

Recommendation: **option 1.** Every rule below is a pure function in cv-core.

**Holder.** From the tracked point up, at most 32 control-view parents: the **outermost** Document with a Text pattern; with no Document, the nearest Edit with one. Everything from the point up to it must say `IsPassword` false. If that fails below the first Document or Edit, the read ends ("password"); if it fails above one that was allowed, that one is the holder. So a password field under the tracked point still ends the read.
- No holder at the tracked point (a toolbar): the middle of the view, then the middles of its four quarters; the first holder counts. A password field at a point tried ends the read. Each point's window must pass the program rule (ADR 0067).

**Which boxes are walked.** As in 0064, a child whose `IsPassword` is not known to be false is dropped with everything in it. Then a child is walked if any of these holds:
1. It has no rectangle or an empty one, or its rectangle meets the area.
2. Its id is *kept*: it lies on the way from the tracked point up to the holder. Those ids are known already.
3. Its rectangle is at least 80% of the holder's width and 80 to 130% of its height, wherever it lies.
4. It is at least as tall as the area and overlaps the area's rows, wherever it lies sideways.

**Points only when needed.** If the walk ends with no leaf and no timeout, 0064's nine points are asked, their ids are kept, and the walk runs once more. The 1 s limit covers both.

**Links.** A leaf is accepted when its range's enclosing element is the leaf itself, or the element it was found under **and the leaf is that element's only child**. Anything else, or an unknown id: dropped. The walk has checked both elements, so nothing with a password in it can be let in, and it costs no call.

**Order.** Leaves that meet the view first, the nearest to the tracked point first; then those in the margin, the same way. When the view's leaves are done, their runs are checked and shown; then the margin's.

**Low zoom.** The same rules from 2x up. The margin stays half a view. The 1 s limit ends a long read, and because of the order what is missing is what lies farthest away. A read cut by the limit is not repeated while nothing changes.

**No similar font.** A font that is not in the system's collection, an empty name or a name that starts with "." gives no run: the picture stays. The check has one set of limits, those for the page's own font. 14.5 is not built.

**Tests.** cv-core, over a made-up tree: each of the four rules just in and just out; an unknown `IsPassword` drops a box as big as the holder; the points are asked only with no leaf; an only child is accepted, one of two is not, an unknown id is not; the outermost Document, an Edit inside it, a password below and above; the order; a font not known.

## Consequences

- Easier: links and button text turn sharp, reads are shorter on most pages, and a frame or a text box in the page no longer hides the page around it.
- Harder: at 2x text turns sharp after half a second to a second, and on very long pages only near the tracked point.
- Fixed banners inside scrolled pages can stay enlarged pixels. At 150% the new way missed 19 of 1054 runs where the points missed 8; at 100% it is 10 against 87 of 1722.
- Text typed in a web text box stays pixels: Brave gives no Text element for it.
- The outermost Document was measured at 100% only, still and at 45% (6 to 9 ms more). Not tried: Chrome, Edge, frames from another site, the five other points for the holder.
