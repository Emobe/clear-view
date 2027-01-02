# 0081: The pointer stays in the view, and how the view follows

Status: Accepted (auto: /flow:yolo, 2027-01-02)
Date: 2027-01-02
Item: 21.4; decides the rules for 23.1, which builds them
Supersedes: none (adds to the "follow" of 0007 and the caret rules of 0008)

## Context

- The view eases toward the pointer. With the default follow speed (0.15 a tick) it lags by about 5.7 ticks of movement. At 10x on 1920x1080 half a view is 96 by 54 pixels, so the pointer leaves the view at about 1000 pixels a second sideways and 570 up or down. A normal flick of the mouse is faster. With a slower follow speed it leaves much sooner.
- Then the user sees neither the pointer nor what it is on. This is worked out from `geometry::smooth_alpha` and `View::draw`, not seen.
- While the view is on the text cursor or a focused control the pointer may be anywhere. That is meant.
- 23.1 will let the user choose between a view that centres and one that moves only at its edge. Both need the same formula, so it is decided here.

## Options

1. **No easing for the pointer.** It never leaves, but the view then jitters with every small move. The follow speed would do nothing.
2. **Ease faster the farther away it is.** Smoother, but no promise: any curve can be outrun.
3. **Ease, then pull the view along so that the pointer stays inside it.** One line of arithmetic after the easing. The promise holds at every speed.

## Decision

Option 3.

**The rule** (`geometry::keep_in_view`, per axis). With the view's centre `c`, its size `s`, the pointer `p` and a margin `m` as a part of the view: `c` is clamped to `p - s(0.5 - m) ..= p + s(0.5 - m)`. It runs after the easing, in the same tick, with the pointer that is drawn in that tick. `s` is the size of the crop that is really shown.

- The margin that is always kept is 0.1 of the view on each side. At 10x in full screen on 1920x1080 that is 19 by 11 pixels of the desktop, 192 by 108 on the screen, so that a pointer of the default size is seen whole.
- Small moves ease as before. Only a move that would outrun the view drags it along.
- It holds while the view follows the pointer. When the mouse takes the view back from the text cursor or a control, the pointer is in the view in that same tick. Until now the view travelled there, and the pointer was out of sight on the way.
- It does not hold while the view follows the text cursor, a control or the word being read.
- At the edge of the screen the crop stops, as before. The pointer stays inside it.

**For 23.1** (not built here):

- Two ways, chosen apart for the mouse and for the text cursor: **Centred** and **Edge**.
- Mouse, Centred: as today, eased, with the rule above. It is the default.
- Mouse, Edge: the view stands still until the pointer is within a margin of its edge, then moves just far enough. It is the same formula with the user's margin, run on the place the view eases to. The stored centre is kept between half a view from each side of the screen, or the margin would be wrong there. The user's margin is never under the 0.1 above.
- Text cursor, Edge: as today. The view stands still while the text cursor is in its middle 60% and centres on it when it leaves. Moving at every letter would be worse to read. It is the default.
- Text cursor, Centred: always in the middle.
- The focused control: 23.1b decides, with these two ways.
- The defaults are what the program does today, so nothing changes until the user chooses.

## Consequences

- The pointer can't be lost, at any zoom and follow speed.
- A fast move shows the picture moving as fast as the mouse. That is what it takes.
- Taking the mouse after typing moves the view in one step instead of gliding. If the tester finds that abrupt, 23.1 can ease it for the first moments.
- The pointer on a monitor that is not captured is still not seen.
