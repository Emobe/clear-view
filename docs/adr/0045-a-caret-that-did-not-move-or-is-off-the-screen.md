# 0045: A caret that did not move, or is off the screen, does not take the view

Status: Accepted
Date: 2026-12-24
Item: B-018 (docs/BUGS.md)
Supersedes: in part 0008 (the caret thread publishes on "a new rectangle, source or app"). Adds to 0033, whose rules do not change.

## Context

B-018 has two sightings, both in Notepad at the moment reading or a step ends:

1. **The same place, another source.** After reading scrolled the window, a pause sent the view from the words to the caret, though the caret had not moved. The caret was published again at the same rectangle because msaa answered where uia had answered before. Seen once in 7 pauses.
2. **A caret that is not on the screen.** Ctrl within 0.1 s of a step that scrolled: the caret was then out of view, Notepad gave it through gui as 1x1 at (106, -31225), and the view went there, off the screen, until the next word or mouse movement.

**From the code** (nothing was run for this ADR):
- crates/cv-platform-win/src/caret/tracker.rs `Tracker::update` publishes `CaretMoved` when `(rectangle, source, app)` differs from the last one published. So a new source alone is a new event. The test `a_new_source_at_the_same_place_is_published_and_logged` pins that.
- cv-core `tracking.rs` holds a caret event while reading is followed and gives it the view when reading ends, if it is at most `HELD_FRESH` (500 ms) old (ADR 0033). Outside reading, any `CaretMoved` takes the view once the pointer is still. Neither asks whether the caret moved.
- The `Tracker` in cv-core tells only a `FocusRect` from the three caret sources (msaa, uia, gui): the target and the click rule differ for it. Among the three, the source changes nothing.
- cv-tts clears the typed word "on a `CaretMoved` no typed key explains" (ADR 0020), so a caret published again at the same place can also cut a word echo short. Not seen; from the code.
- Nothing checks a caret rectangle against the monitors. `caret/read.rs` turns gui's `rcCaret` into screen coordinates and passes on whatever comes out.

**Microsoft docs** (read 2026-12-24): [`GetSystemMetrics`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getsystemmetrics): `SM_XVIRTUALSCREEN` and the three with it give "the bounding rectangle of all display monitors". The same page says: "This API is not DPI aware, and should not be used if the calling thread is per-monitor DPI aware." The app is per-monitor aware, so the step must check which call gives the monitors' bounds in physical pixels before it uses one.

**Unverified:** what msaa and uia give in Notepad for a caret scrolled out of view (only gui's answer was seen); whether other apps give an off-screen rectangle or none; how often sighting 1 happens outside reading.

## Options

For sighting 1:

1. **The caret thread does not publish a source change alone.** A change among msaa, uia and gui at the same rectangle in the same app is logged and not published. A change to or from the focus rectangle is still published, because the `Tracker` treats it differently. Fixes every consumer at once. Changes ADR 0008's rule and one test.
2. **cv-core's `Tracker` ignores a `CaretMoved` equal to the last one it saw.** Platform-neutral, so a later Linux backend gets it too. But the speech thread's word rule would need the same check, and the `Tracker` has to remember the last caret across holds, pointer mode and reading.
3. **Only at the end of reading:** drop a held caret event whose rectangle is the one from before reading. Smallest. Does not help outside reading.

For sighting 2:

A. **A caret rectangle that touches no monitor counts as no caret.** The caret thread publishes `CaretLost`, and the `Tracker` already holds the view on `CaretLost`. The chain does not fall through to the focus rectangle: the app has a caret, it is just not visible.
B. **The `Tracker` clamps the target to the screen.** It does not know the monitors today; the magnifier would have to pass them in. The view would go to the screen's edge nearest the caret, which is still not where the user is reading.
C. **Leave it.** The view goes off the screen until the next word or mouse movement.

None breaks an Invariant. All are pure logic with unit tests and easy to back out.

## Decision

Recommendation: **option 1 and option A**, both in the caret thread's pure logic (caret/tracker.rs). They can be accepted apart: each fixes one sighting.

**1. Same place, new source.** `Tracker::update` compares the new answer with the last one published by rectangle, app and kind, where kind is "focus rectangle" or "caret" (msaa, uia and gui together). Equal: no event. The `[caret] <source> in <exe>` line is still logged when the source changes, and polling starts or stops by the source as today.

**A. Off the screen.** `update` takes the bounding rectangle of all monitors. An answer from msaa, uia or gui whose rectangle does not intersect it is handled as `None`: `CaretLost` if a caret was published before, and one log line `[caret] off screen in <exe>` per foreground change. A focus rectangle is not checked (it is a control, and a control partly off the screen is still a place). A rectangle that touches the screen at all is published as today. When the caret comes back on the screen it differs from "none" and is published.

The caret thread reads the bounds with each read; it keeps no copy, so a monitor change needs no message. Which call to use is the step's first check (see Microsoft docs above).

**What does not change.** cv-core, the `Tracker`'s rules, ADR 0033's hold and `HELD_FRESH`, the source chain's order, the 20 Hz poll, and what is logged for a moved caret.

**Tests** (caret/tracker.rs):
- `a_new_caret_source_at_the_same_place_is_logged_and_not_published` (replaces `a_new_source_at_the_same_place_is_published_and_logged`)
- `a_focus_rect_where_a_caret_was_is_published`, and the other way round
- `the_same_place_in_another_app_is_published`
- `a_caret_off_every_monitor_is_lost`, logged once
- `a_caret_partly_on_a_monitor_is_published`
- `a_caret_back_on_the_screen_is_published`
- `an_off_screen_focus_rect_is_published`
- a pure `touches(rect, bounds)` with its edge cases

**Verify**, magnifier on at 10x, `CV_TRACK_LOG=1`:
- B-018's repro in Notepad, 10 pauses: the view never leaves the words for a caret that did not move; no `[caret] published` line with an unchanged rectangle.
- A step that scrolls Notepad, then Ctrl within 0.1 s, 5 times: the view stays on the screen; the log has `off screen` or no new caret.
- Typing and arrow keys in Notepad, Brave and Explorer's address bar: the view follows the caret as before.
- Scroll Notepad with the wheel until the caret is out of view, then type: the view goes to the caret when it comes back.
- Speech off, and `--no-default-features`: the same `[track]` lines as before for typing.

**Stop condition:** an app where typing is no longer followed because its caret is reported off the screen while visible, or because it is reported at one unchanged rectangle. Then raise this ADR again.

## Consequences
- The view no longer moves for a caret that stayed where it was, in reading and outside it.
- A caret scrolled out of view holds the view where it is, as a lost caret does.
- A later Linux backend has to follow the same two rules; they are not in cv-core.
- If an app's caret source is wrong about the screen (a rectangle off every monitor for a visible caret), typing there stops being followed. The stop condition covers it.
- If accepted, 0008 needs "partly superseded by 0045" on its Status line, which is yours to change or ask for.
- Roadmap: no new item; the fix is B-018.
