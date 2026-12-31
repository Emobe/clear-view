# 0071: Read on where a read was cut short, and undo the rounding of letter sizes

Status: Accepted
Date: 2026-12-30
Item: B-023 (Phase 14, M7, found in the test of 14.4)
Supersedes: in part 0066 ("A read cut by the limit is not repeated while nothing changes"); in part 0067 (the area last read, and when a read is repeated while nothing changes); in part 0062 and 0070 (the reported size times the page's scale as the only size a run is drawn at). The limits of the check, the password rule and all else stay.

## Context

- You ran milestone 14 on 2026-12-28 on [Ice core](https://en.wikipedia.org/wiki/Ice_core): after moving, some paragraphs and sentences stayed pixelated.
- Reproduced the same day in Brave on a hidden desktop, with the app's own text thread. Two causes:
  1. **A read that was cut short counts as whole.** On a crowded view a read meets its 1 s limit. The view with its margin still counts as the area last read, so moving inside it asks for no new read, and 0066 forbids repeating it. Dark text not redrawn 2.5 s after each small move, at 2x to 2.5x: 4 to 38% in one section, 17 to 100% in another. Not seen at 10x.
  2. **The browser rounds the letter size.** It reports half points. Picture captions of about 14.14 px are reported as 14 px; over a line the letters drift away from the picture's, and the check refuses them. This happens at every zoom: 7 of 11 caption lines passed. The refused lines of Wikipedia's donation banner (docs/prototypes/redrawn-text.md) probably have the same cause; not proven.
- A trial of both changes, throwaway code, on the same page:

| | Now | Trial |
|---|---|---|
| Not redrawn after small moves, two sections | 4 to 100% after 2.5 s | 1 to 3% after 6 s, most stops within 2.5 s |
| Caption lines that pass | 7 of 11 | 18 of 18 |
| Wrong text let through, 4 pages at 100% (limit 1%, ADR 0065) | 134 of 18,745 (0.71%) | 119 of 17,890 (0.67%) |

- Letting widths be 2 px off as well, for the "[1]" marks, let 1.35% of the wrong text through. Dropped.

## Options

1. **Remember that a read was cut, and read on; try the sizes the width asks for when the first check fails.** More reads on crowded views, none on the others.
2. **A longer limit than 1 s.** Simple, but the picture stays blurry for longer and the program is asked for longer at a time; a longer page meets the new limit too.
3. **No margin at low zoom.** Shorter reads, but every small move needs one, and a crowded view alone can meet the limit.
4. For the sizes: **a looser check.** It lets wrong text through, which ADR 0065 rules out.

## Decision

Recommendation: **option 1.**

**After a read that was cut short** (`ReadAgain`, cv-core, pure)
- When the limit or a timeout ended a read, or it found nothing, the area last read is the view alone, without its margin. So any move out of that view is due as a new place, with the waits of ADR 0067.
- When the limit ended it before the view's own text was done, it is also repeated while nothing changes: 500 ms after it began at the earliest, at most 3 times in a row, counted together with the reads that found nothing. These repeats read the view alone. A timeout is not repeated this way; ADR 0064's rule for windows that do not answer stands.
- Runs already shown stay (ADR 0067, "Keeping runs").
- `CV_TEXT_LOG=1` names the reason: `cut short before`.

**Rounded sizes** (draw.rs, work.rs)
- Only when the check has compared a run and refused it, and the run has 8 characters or more.
- The sizes tried are those at which the run is as wide as its rectangle, or 1 px less, with and without the spaces at its end. Only sizes within a quarter of a point of the reported one, times the page's scale: that is all that rounding to half a point can hide.
- Each goes through the same check with the same limits, with nothing spread between the letters. The best that passes is used, and the run is drawn large at that size.

**Tests.** cv-core: a cut read and a move inside the old margin; a repeat, its wait and its end after 3; none when only the margin was cut; none after a timeout; a whole read behaves as before. The text thread's loop: a repeat reads the view alone; a run that passes only at another size gets that size in its `Fit`; 7 characters are not tried; a size more than a quarter point off is not.

**Before it counts as fixed**, on a hidden desktop in Brave: the Ice core page as above; "United States" followed for 6 s a stop; the wrong-text run at 100%, and once at 150% page zoom, which ADR 0070 left out. **Over 1% wrong text: stop and report.**

## Consequences

- Easier: a crowded page turns sharp wherever you move, and captions do too.
- Harder: a crowded view can take 2 to 3 s to turn fully sharp, one took up to 6 s. The text nearest the tracked point comes first. The browser is asked more often there: up to 3 more reads of at most 1 s after a stop.
- Stays pixels: formulas that are pictures, the small "[1]" brackets, and some single full stops.
- Not known: whether very long pages settle ("United States" still had 8 to 30% after 2.5 s in the trial), and what a real pointer over links does.
