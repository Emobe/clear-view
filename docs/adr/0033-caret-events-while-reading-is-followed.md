# 0033: Caret events while reading is followed

Status: Accepted
Date: 2026-12-22
Item: 12.4b
Supersedes: in part 0030 ("Following": "`None` changes nothing", and the caret rules deciding on their own between a word and a caret). Extends 0008: what the caret thread reads and publishes doesn't change.

## Context

ADR 0030 lets each `ReadingWord` move the view by the caret's rules, and scrolls the app when a word is off screen (how: ADR 0032). It doesn't say what happens to caret events meanwhile. Today `Tracker::handle` lets the newest caret event win, so one caused by our own scroll takes the view until the next word.

**When that happens** (from the code, nothing was run):
- `caret/mod.rs` reads on `EVENT_OBJECT_LOCATIONCHANGE`, `SHOW` and `HIDE` for `OBJID_CARET`, and publishes whenever the rectangle, source or app differs from the last. Windows sends the first when a caret changes location ([event constants](https://learn.microsoft.com/en-us/windows/win32/winauto/event-constants)).
- **Notepad** answers through msaa, so it isn't polled. A scroll that moves its caret gives `CaretMoved`.
- **A caret scrolled out of view is worse.** If msaa and gui then give no rectangle, `read_chain` falls through to the focused element's own: a `FocusRect` as big as the text area. `show_span` sends the view to the area's top left, and the 20 Hz poll starts. Whether Notepad's msaa goes empty there is **unverified**.
- **A web page** with no text box focused has no caret (12.2a). A page body answers as an unchanging `FocusRect`, polled but not published again. With a text box or editable text focused, msaa answers as in Notepad. Whether Chromium sends the event on a scroll is **unverified**.
- The caret event can arrive before or after the `ReadingWord` that follows the scroll.

**What the user causes**
- With typing echo or caret echo on, a key that speaks cuts reading off, so the reader pauses and publishes `rect: None`. A focus announcement and Ctrl do the same. But the key's own `CaretMoved` comes *first*: the typing gate alone holds a key for up to 100 ms (`HOLD`). The caret thread doesn't repeat it.
- With both echoes off, typing and arrows don't stop reading, and no event tells the Tracker a key was pressed.

## Options

1. **Newest wins** (ADR 0030 as it stands). No code. The view lurches at each scroll in an editable document, and stays wrong until the next word if the scrolled word gives no rectangle.
2. **Announce each scroll.** A new event before `ScrollIntoView`; caret events are ignored for a fixed time after it. Typing with the echoes off is still followed. Costs an event and a guessed time: a slow caret read (up to 500 ms) or a smooth scroll outlasts it.
3. **Hold caret events while reading is followed, and use a fresh one when it ends.** No new event, no guess about scrolling. Costs one held event in the Tracker; with both echoes off, the view stays on the words while you type.
4. **Tell a scroll from a key by the movement** (same x, only y changed). No new state, but Up and Down look the same, and the `FocusRect` case fails. Rejected.

None breaks an Invariant. All are pure cv-core and easy to back out.

## Decision

Recommendation: **option 3**, in cv-core `tracking.rs`.

**State.** `Tracker` gains `reading: Option<Reading>`, with `Reading { word: ScreenRect, last: Instant, held: Option<(CoreEvent, Instant)> }`. Times are `update`'s `now`. Two constants: `READING_FOR` = 10 s, `HELD_FRESH` = 500 ms.

**Begins.** `ReadingWord` with a rectangle, while `set_follow_reading(true)`: set `word` and `last`, keep `held`, clear `pending`, then move the view by ADR 0030's rule. This also happens when the pointer has the view, because the app is scrolled then too.

**While `reading` is set**
- `CaretMoved`, any source: not handled. It replaces `held`.
- `FocusChanged` with `follow_focus` on and a control rectangle: the same. With it off, ignored as today.
- `CaretLost`: drops `held` and `pending`. The view holds, as today.
- The pointer rules don't change: more than `POINTER_RETURN_PX` gives the view to the mouse, and the next word takes it back after `POINTER_QUIET`. `reading` stays set.

**Ends**
- `ReadingWord` with `rect: None`, any session: clear `reading` first. Then, if `held` is at most `HELD_FRESH` old, pass it to `handle` as if it had just arrived, so `POINTER_QUIET`, the click rule and `pending` apply. So an arrow key that stops reading still takes the view to the caret.
- **Exception:** a held `FocusRect` containing the centre of `word` is the document being read, not somewhere the user went. Drop it. The same goes for a held `FocusChanged` rectangle.
- More than `READING_FOR` since `last`, checked at the start of `update`: clear `reading` and `held`, release nothing. A reader that hangs can't stop caret tracking for good.
- `set_follow_reading(false)`: the same.
- A new `Tracker` (magnifier off, or the target's monitor removed) starts with `None`. The next word begins it again.

**What the reader must do** (12.4b): publish `rect: None` on pause, stop and end *before* any UI Automation call, such as the one that remembers the caret, or `held` may be too old. It publishes one `None` after the last rectangle, also when following is switched off midway.

With speech off no `ReadingWord` exists, so `reading` is always `None` and every path is today's.

**Tests** (`tracking.rs`)
- `caret_move_while_reading_does_not_take_the_view`
- `focus_rect_of_the_document_while_reading_does_not_take_the_view`
- `focus_change_while_reading_is_held_only_with_follow_focus`
- `fresh_held_caret_takes_the_view_when_reading_ends`
- `old_held_caret_is_dropped_when_reading_ends`
- `held_document_rect_is_dropped_when_reading_ends`
- `held_caret_still_waits_for_the_pointer`
- `caret_lost_while_reading_drops_the_held_caret`
- `caret_is_held_while_the_mouse_has_the_view`
- `caret_works_again_after_reading_for_without_a_word`
- `turning_follow_reading_off_gives_the_caret_back`
- `without_reading_words_the_tracker_is_unchanged`: the existing caret tests' events give the same targets with the setting on and off

**Roadmap.** Part of 12.4b, no new item. Verify: in Notepad, read past the bottom of the window with the caret at the top; with `CV_TRACK_LOG=1` the `caret` events appear and the view stays on the words. Then press Down while it reads: the view goes to the caret. Repeat with both echoes off.

## Consequences
- Easier: our own scrolling can't move the view, whatever the app reports and however late.
- Harder: ending following now depends on the reader's `None`, with 10 s as the fallback.
- With both echoes off, typing while reading isn't followed until reading is paused (Ctrl or R).
- A Ctrl within 500 ms of a scroll that moved the caret can still send the view to the caret.
- A caret event from a scroll before the session's first rectangle isn't held; the word that follows corrects it.
- A step's rectangles (ADR 0034) begin following too, and hold caret events in the same way. ADR 0034 publishes `None` when the step finishes or is cut off, so the hold ends with the step.
- Revisit after 12.7 if someone reads and types with the echoes off: option 2 can be added on top.
