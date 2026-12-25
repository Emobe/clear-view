# 0051: A caret at the same place from another source is not a move

Status: Proposed
Date: 2026-12-25
Item: B-018 (docs/BUGS.md), first sighting
Supersedes: none. Extends 0008, which doesn't say when the caret thread publishes; the rule changed here is the code's (roadmap 4.4). Adds to 0033, whose rules don't change.

## Context

B-018, first sighting (2026-12-22, once in 7 pauses): Notepad, reading had scrolled the window, then a pause. The view left the words for the caret, though the caret had not moved. The caret was published again at the same place because msaa answered where uia had answered before.

**From the code** (nothing was run for this ADR):
- crates/cv-platform-win/src/caret/tracker.rs `Tracker::update` publishes `CaretMoved` when `(rectangle, source, app)` differs from the last one published. So a new source alone is a new event. The test `a_new_source_at_the_same_place_is_published_and_logged` pins that.
- cv-core `tracking.rs` (ADR 0033) holds a caret event while reading is followed and gives it the view when reading ends, if it is at most `HELD_FRESH` (500 ms) old. Outside reading, any `CaretMoved` takes the view once the pointer is still. Neither asks whether the caret moved.
- The cv-core `Tracker` tells only `FocusRect` from the three caret sources (msaa, uia, gui): `caret_target` and the click rule differ for it. Among the three, the source changes nothing. The magnifier and the speech queue don't read the source.
- cv-core `typing.rs` clears the typed word on a `CaretMoved` no typed key explains (ADR 0020). So a caret published again at the same place could also cut a word echo short. Not seen.
- An earlier proposal for this bug (0045) was deleted unmerged on 2026-12-25 with its fix, which was never tested (docs/NEXT.md). Its number is not reused.

**Unverified:** whether the two rectangles in the sighting were equal in all four numbers (the bug record says "at the same place"; the log is not kept); how often a source change happens outside reading.

## Options

1. **The caret thread does not publish a source change alone.** A change among msaa, uia and gui with an equal rectangle in the same app is logged, not published. A change to or from the focus rectangle is still published, because the `Tracker` handles it differently. Fixes every consumer at once. About 10 lines and one changed test in pure logic; easy to back out.
2. **The cv-core `Tracker` ignores a `CaretMoved` equal to the last one it saw.** Platform-neutral, so a later Linux backend gets it free. But the speech thread's word rule needs the same check, and the `Tracker` must remember the last caret across holds, pointer mode, reading and a new `Tracker`. More state, in two places.
3. **Only when reading ends:** drop a held caret event whose rectangle equals the last caret before reading. Smallest change to behaviour. Doesn't help outside reading, and needs the same memory as option 2.
4. **Leave it.** Minor, seen once in 7. The view jumps away from the words on a pause now and then.

None breaks an Invariant or the scope doc.

## Decision

Recommendation: **option 1**, in `caret/tracker.rs` only.

**Rule.** `Tracker::update` compares the new answer with the last one published by three things: the rectangle (all four numbers equal), the app (`AppId` equal), and the kind, where kind is `FocusRect` or "caret" (msaa, uia and gui together). All three equal: no event, and `last` keeps the source it had. Anything else: `CaretMoved` as today, carrying the new source.

**Unchanged.** The `[caret] <source> in <exe> at <rect>` line is still logged when the source differs from the last one logged. Polling still starts when uia or the focus rectangle answers. `CaretLost`, and a caret that comes back after it, are as today (after `CaretLost` there is no last one, so the next answer is published). cv-core, ADR 0033's hold and `HELD_FRESH`, the chain's order and `mod.rs` are not touched. No public API change.

**Tests** (`caret/tracker.rs`)
- `a_new_caret_source_at_the_same_place_is_logged_and_not_published`: msaa then uia, and uia then gui (replaces `a_new_source_at_the_same_place_is_published_and_logged`)
- `a_new_caret_source_at_another_place_is_published_with_the_new_source`
- `a_focus_rect_where_a_caret_was_is_published`, and the other way round
- `the_same_place_from_another_source_in_another_app_is_published`
- `after_an_unpublished_source_change_the_same_caret_again_publishes_nothing`
- `polling_starts_on_an_unpublished_uia_answer`
- The other tests stay as they are.

**Verify** (magnifier on at 10x, `CV_TRACK_LOG=1`)
- B-018's repro in Notepad, 10 pauses: the view never leaves the words for a caret that did not move, and no `[caret] published` line repeats the rectangle before it.
- Typing and arrow keys in Notepad, Brave and Explorer's address bar: the view follows the caret as before.
- Speech off: typing in Notepad gives the same `[track]` lines as on master.

**Stop condition:** the repro still shows the jump with two `published` lines whose rectangles differ by a pixel or in size. Then the sources disagree about the caret's shape, "equal" is the wrong test, and this ADR is raised again with those numbers.

## Consequences
- The view, and the typed word, no longer react to a caret that stayed where it was, in reading and outside it.
- `CaretMoved`'s `source` can be out of date after an unpublished change. Nothing reads it beyond caret or focus rectangle, and that part is always right.
- The rule is in the Windows backend, so a later Linux backend must repeat it.
- A caret that scrolling really moved, held for under 500 ms when reading ends, still takes the view (ADR 0033's known consequence). The second sighting of B-018 is ADR 0052.
- Roadmap: no new item; the fix is B-018.
