# 0072: Look into a tall box above the view for what hangs out of it

Status: Accepted (approved with the fix for B-024, 2026-12-31)
Date: 2026-12-31
Item: B-024 (Phase 14, M7, found while measuring B-023)
Supersedes: in part 0066 ("Which boxes are walked": a fifth rule is added; and its "text that sticks out of its box" as still missed, for text one level down). Its other four rules, the password rule and all else stay.

## Context

- With redrawn text on, the box on the right of Wikipedia's [United States](https://en.wikipedia.org/wiki/United_States#History) stays pixelated while the article beside it turns sharp.
- Reproduced on 2026-12-31 in Brave at 100% on a hidden desktop, with the app's own text thread, 2x, the page opened at "History". With the page scrolled to 2 to 2.5% the same box is sharp, so its text can be read and passes the check. At "History" it is never found.
- **Cause:** the info box is a direct child of the article's first section and hangs out below it. That section is 949x1269 and had scrolled away; its last row is 283 px above the area. ADR 0066 drops a box outside the area with everything in it, and 291 texts in the area went with it. It was the only box on the way that mattered.
- What asking such boxes for their children costs, throwaway code, four pages (United States, Ice core, GitHub microsoft/terminal, BBC News), three places each, one view at 2x and two at 10x:

| Boxes above the area that are asked | More time per read | Finds the info box |
|---|---|---|
| all | up to 1.27 s (614 boxes) | yes |
| at least 1/4 as tall as the area | up to 346 ms | yes |
| **at least 1/2 as tall as the area** | **0 to 56 ms** | **yes** |

- No other page gained text by it. Where the info box is found, walking it takes about 240 ms more at 2x and 75 ms at 10x.

## Options

1. **Ask tall boxes above the area for their children, and walk only the children that meet it.** Few calls. Misses what hangs out of a short box or lies more than one level down.
2. **Ask every box above the area.** Finds more, but a read has 1 s in all (table).
3. **Ask the nine points in every read, not only when nothing was found.** ADR 0066 measured that as slower on most pages, and a point must land on the box.

## Decision

**Option 1.** In cv-core's `text_walk`, a pure rule beside `is_walked`. A box that none of ADR 0066's rules walks into is asked for its children when all of these hold:
- it is no Text element, and its `IsPassword` is known to be false;
- it lies outside the area and ends above it;
- it is at least half as tall as the area.

Of its children only those with a rectangle that meets the area are walked, by the usual rules. The rest are dropped, also those with no rectangle and those as big as the page.
- Each child must say `IsPassword` false like any other, and counts for the limit on elements. The 1 s limit covers the calls.
- Whether a leaf is an only child is told from all the children, not from those that are left.

**Only above, not below or beside.** Text that is too long for its box runs out at the bottom. No case of the others was seen.

**Tests.** cv-core, over a made-up tree: the reported case; the height and "ends above" just in and just out; a Text element, an unknown `IsPassword` on the box and on its child; a child outside the area; an only child told from all children.

**Before it counts as fixed**, on a hidden desktop in Brave: the reported place is sharp, at 2x and at 10x, and reads on Ice core take no longer than the table says.

## Consequences

- Easier: a box beside the text, longer than its section, turns sharp wherever you are along it.
- Harder: a read takes up to 56 ms longer on long pages, and where such a box is found also the time to read it.
- After a read that was cut short, the area is the view alone (ADR 0071), so "half as tall" is half the view there and more boxes are asked. Not measured apart.
- Stays pixels: what hangs out of a short box or more than one level down, banners fixed to the screen inside a box that scrolled away, and what the check refuses (ADR 0071: brackets, single full stops).
- Built code: only the walk changes. The check, the order, the text thread and the render thread stay.
