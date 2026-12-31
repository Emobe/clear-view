# 0076: The view goes to the toolbar

Status: Accepted (auto: /flow:yolo, 2026-12-31)
Date: 2026-12-31
Item: 15.2, built in 15.6 (Phase 15, M8)
Supersedes: none; extends 0004's event list. "Skip our own process" in 0008 and 0015 stays

## Context

- At 10x the view shows a tenth of the screen in each direction. A toolbar that the hotkey brings back is usually outside it.
- The caret and focus threads skip our own process, because a call into our window is answered by the main thread, which at exit waits for them (0015). So no `CaretMoved` or `FocusChanged` ever comes from the toolbar.
- `Tracker` follows `FocusChanged` only while `follow_focus` is on, which it is not by default.
- When our window comes to the front, the caret thread sends `CaretLost`, which holds the view where it is.

## Options

1. **The toolbar publishes an event of its own to the `EventHub`.** It knows its focused control and where it is.
2. **It publishes `FocusChanged`.** 0015 promises that never comes from our process, speech would say it at once (18.1 decides that), and `follow_focus` off would drop it.
3. **Let the focus thread read our window.** The hang at exit that 0015 rules out.

## Decision

Option 1.

- `CoreEvent::ToolbarFocus { at, rect: Option<ScreenRect> }`. `rect`: the focused control in physical virtual-screen pixels. `None`: the toolbar is no longer in front.
- Published on the main thread, only while the toolbar is in front:
  - when the hotkey brought it there or was pressed with it in front;
  - when a key moved the focus to another control, or opened or closed a settings area.
  - `None` once, when it was minimised or another window came in front, if a rectangle was sent before.
- Not published for the mouse: the view is already where the pointer is.
- **`Tracker`**, whatever `follow_focus` says: a rectangle is shown as a focus rectangle is (0008), with the same rules for a pointer that is moving or inside it. The first one also remembers what was followed before.
- `None` gives that back: the pointer, or the place the caret view had, unless the pointer took the view meanwhile. A later caret or focus event moves it on as always. Without this the view would stay on the empty place where the toolbar was.
- A rectangle ends following a word being read: reading stops anyway when another window comes in front (0028).
- Only the magnifier uses the event. Speech ignores it until 0077.

## Consequences

- The main thread publishes for the first time. `publish` only sends to channels and wakes threads, so it does not wait.
- The rectangle is exact when the window has not moved since its last frame.
- Alt+Tab to the toolbar does not move the view; the first Tab does.
