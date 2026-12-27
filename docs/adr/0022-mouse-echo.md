# 0022: Mouse echo

Status: Accepted; superseded in part by 0054
Date: 2026-12-21
Item: 11.3
Supersedes: none

## Context

Roadmap 11.3, speech stage 3 (PRODUCT.md "Speech (v1.1)": "the word, line or element under the pointer"). 11.4 builds it ("off, word and line modes, with a hotkey to cycle them"). The rules for speech steps apply: with speech off nothing changes; password fields are never spoken and "can't tell" counts as one; no UIA or MSAA call on the render thread; spoken text is built in cv-core with unit tests.

What exists:
- **Queue** (ADR 0013, crates/cv-core/src/speech.rs): `Kind::Pointer` is background. It cuts off only other pointer speech, is dropped while foreground speech is speaking or queued (or reading is active), and expires 1 s after it was queued (`POINTER_EXPIRY`). A pushed pointer utterance is never told whether it was dropped.
- **Hotkey**: ADR 0014 reserves Ctrl+Alt+Shift+M for "cycle mouse echo (off, word, line)" (ZoomText's M).
- **Probe** (11.1, `hover_probe`): polls `GetPhysicalCursorPos` every 20 ms, calls a rest after 300 ms within 3 px, then makes one `ElementFromPointBuildCache` call, walks up at most 8 control-view parents to find a Text pattern, and reads `RangeFromPoint`, `ExpandToEnclosingUnit` and capped `GetText`, with a hit test on the unit's rectangles. Text is shown only after `value_allowed` passes on both elements. A smoke run here gave `ElementFromPointBuildCache` 45 to 90 ms over an SDL window and no Text pattern there. **11.2 recorded no results** (docs/prototypes/pointer-text.md was never written). So nothing is measured for Notepad, Brave, Explorer, the taskbar, password fields, or clear-view's own overlay.
- **Threads**: the focus thread (ADR 0015) reads only on WinEvents. The caret thread (ADR 0008) serves the magnifier and runs with speech off. The render thread knows the pointer, but invariant 7 bars UIA calls there.
- **Our windows**: the overlay (fullscreen, docked panel, pan window) is `WS_EX_LAYERED | WS_EX_TRANSPARENT`, so clicks go to what lies under the real pointer (PRODUCT principle 2). In all three views the content drawn under the drawn pointer is the content at the real pointer: fullscreen maps the real pointer into the view, the docked panel magnifies around it, and the pan draws the frame and the pointer shifted by the same offset (ADR 0011). The settings panel is an ordinary eframe window.

External facts:
- `RangeFromPoint` returns a degenerate range "from the visible text closest to" the point, and a range wrapping a child object (image, hyperlink) when the point is inside one ([docs](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextpattern-rangefrompoint)). Over blank space it still gives text, so a hit test is needed.
- `ElementFromPoint` gives "the element at the specified point on the desktop" and may fail with `UIA_E_ELEMENTNOTAVAILABLE` ([docs](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomation-elementfrompoint)). **Unverified**: whether it skips a `WS_EX_TRANSPARENT` layered window such as our overlay. No document says.
- ZoomText offers No Echo, Instant (speaks at once under the pointer, "may cause excessive speech feedback") and Hover (speaks after the pointer rests for an adjustable delay), cycled with Caps Lock+Alt+M ([SAST KB](https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-change-default-mouser-echo-settings), [IDRC guide](https://legacy.idrc.ocadu.ca/resources/idrc-online/52-tutorials/quick-guides/140-zoom-text.html), [Freedom Scientific](https://www.freedomscientific.com/training/zoomtext/getting-started/)). ZoomText's default delay is unverified. 8.3 (the tester's real use) is on hold.

## Options

**A. Which thread reads.**
1. **A new hover thread** in cv-platform-win (MTA, its own `CUIAutomation8` with 500 ms timeouts, no window, no handlers), spawned by app only with `tts`. Costs: one more thread and one more shutdown. Gains: a hung app under the pointer delays only mouse echo, never focus, typing or caret speech.
2. **The focus thread gains a 20 ms timer.** No new thread. Cost: one 500 ms UIA timeout under the pointer holds up focus and caret reads, and the wait loop becomes a poll.
3. **The caret thread.** Cost: it serves the magnifier and runs with speech off, so a hung app under the pointer would stall caret tracking. This goes against the speech rule that speech must not affect the magnifier. Rejected.

**B. When to read.**
1. **Hover**: read once when the pointer rests for the delay, and not again until it moves away and rests again. Moving fast reads nothing. Cost: the delay before each word.
2. **Instant**: read on every move, throttled to about 100 ms. Costs: a cross-process read about ten times a second while moving, constant cut-offs, and ZoomText's own warning about chatter.
3. **Both, as a setting.** Doubles the cases to test, so it is left for later if the tester asks.

**C. Where repeats are suppressed.**
1. **In the speech thread, counting only what was spoken.** The event carries an opaque `key`, and a cv-core `PointerEcho` remembers the last key that the queue accepted. A word dropped behind foreground speech is spoken on the next rest over it.
2. **In the hover thread.** Simpler, but a word dropped behind focus speech then never speaks while the pointer stays near it, because the reader cannot see the queue.

Docked panel, pan and the queue need no option: see Decision.

## Decision

Recommendation: **A1, B1, C1**. This ADR extends ADR 0004 (one `CoreEvent` variant and one spawn function), ADR 0013 (one read-only queue method, `Kind::Pointer` used unchanged) and ADR 0014 (registers M). It supersedes nothing.

### What is read (hover thread, cv-platform-win `hover/`)
- **Active** only while `AppState::mouse_echo_on()`, which is `tts_enabled && tts_mouse_echo != Off`. While inactive the thread waits on its wake event with no timeout. While active it waits with a 20 ms timeout (`HOVER_POLL`) and reads `GetPhysicalCursorPos`.
- **Rest**: the pointer stays within `HOVER_RADIUS` = 3 physical px of the point where it stopped for `tts_mouse_echo_delay_ms`. One read per rest. The next read needs the pointer to leave the radius and rest again.
- **Read**, in this order. A step that says "nothing" publishes nothing.
  1. The root window under the point (`WindowFromPhysicalPoint`, `GA_ROOT`) is marked hung: nothing.
  2. One `ElementFromPointBuildCache` (Name, ControlType, ProcessId, IsPassword, RuntimeId, IsTextPatternAvailable, Text pattern). An element in our own process (overlay or settings panel): nothing.
  3. Find a Text element: the element itself, else at most `HOVER_WALK` = 8 control-view parents with the same cache.
  4. If there is a Text element and `value_allowed` passes on both it and the element under the point: call `RangeFromPoint`, clone the range, `ExpandToEnclosingUnit` by the mode's unit (`Word`, or `Line`), then `GetBoundingRectangles`.
     - No rectangle contains the point (blank space): nothing.
     - A hit: one `GetText` capped at 64 characters (Word) or `CARET_LINE_MAX + 1` (Line). Text that is blank after trimming (whitespace, U+FFFC, `\r`) falls to step 5, so an image in a page says its name.
  5. **Element**: the element under the point, by name and role. An empty name: nothing. A password field, or one that can't be told, always comes here (role only), and its text is never read. Element mode never reads a value.
- **Stale**: if, when the read ends, the pointer is outside the radius, or speech or the mode changed, the result is dropped.
- **Errors**: `UIA_E_TIMEOUT` on any call marks that root window hung until the pointer rests over a different root window. Any other error: nothing, no retry.
- **Event**: `CoreEvent::PointerText { at: Instant /* when the rest was reached */, app: AppId, target: PointerTarget, key: u64 }`. `PointerTarget` is `Text { unit: PointerUnit /* Word | Line */, text: HiddenText }` or `Element { name: String, role: Role }`. `key` is a hash of the Text or element's RuntimeId, the unit's first rectangle and the text. Equal keys mean the same thing under the pointer. `Debug` and `describe` show the target kind and unit only, never text or name. The `Tracker` ignores the event.
- **Log**: `CV_HOVER_LOG=1` gives one `[hover]` line per rest: the outcome (text, element, none, own, hung, stale, error), unit, exe and ms. Never text or names.

### Docked panel and pan
No special case: the real pointer is read in fullscreen, the docked panel and during docked pan. As Context shows, that is what the user sees under the drawn pointer and where a click lands. **Stop condition for 11.4b's first step**: run `hover_probe` with clear-view on, fullscreen and docked, over the panel and the pan area. If the element is our overlay rather than what lies under it, stop and raise this ADR again.

### Spoken text and the queue (cv-core)
- `wording::pointer_text(&PointerTarget, Verbosity) -> String`:
  - Word: trimmed, as `caret_text` trims a word.
  - Line: cut at a word near `CARET_LINE_MAX`.
  - Element: `describe_control` on a `Control::new(name, role, FocusSource::Uia)` with no states, no value and no position.
  - Blank gives `""`, never "blank".
- `speech::PointerEcho { last: Option<u64> }` with `utterance(&mut self, event, verbosity, blocked: bool) -> Option<Utterance>`. It returns `None` for any of: another event, `blocked`, empty wording, or `key == last`. Otherwise it sets `last = key` and returns a `Kind::Pointer` utterance. `reset()` runs when the mode changes or speech is turned on.
- `SpeechQueue::pointer_blocked(&self) -> bool` is foreground active or reading active, the same test `push_batch` uses. The speech thread passes it as `blocked`. ADR 0013's table is unchanged: pointer speech never interrupts program echo, any foreground speech or silence cuts it off, a new rest cuts off the last one, and moving without resting cuts nothing.
- `utterances_for` returns nothing for `PointerText`, as it does for `KeyTyped`.

### Settings and keys
- `AppState`:
  - `tts_mouse_echo: MouseEchoMode` (`Off`, `Word`, `Line`), default **`Word`**, a placeholder until 8.3.
  - `tts_mouse_echo_delay_ms: u32`, default 300, clamped 100 to 2000 in `sanitize`.
  - Both saved. Old files load with the defaults.
  - `MouseEchoMode::next` cycles Off → Word → Line → Off.
- Panel: a "Mouse echo" selector and a "Hover delay" slider next to Typing echo.
- `Action::CycleMouseEcho` on Ctrl+Alt+Shift+M, registered only with the speech keys, as K is. It speaks `wording::mouse_echo_mode_spoken` as `Kind::Command`.
- app spawns the hover thread with `tts` only, wakes it where it wakes speech, and shuts it down after the focus thread and before speech. With `--no-default-features` none of this is built.

### Tests
- cv-core:
  - `PointerEcho`: a repeat is silent; a new key speaks; a blocked event isn't recorded, so the same key speaks next time; `reset`; empty wording isn't recorded.
  - `pointer_text`: word trim, blank, line cut, element per verbosity, empty name.
  - The `pointer_blocked` truth table.
  - Mode cycle and serde default; delay clamp.
  - `Debug` and `describe` without text; the `Tracker` arm.
- cv-platform-win, pure:
  - The rest detector with an injected clock: rest after the delay, jitter inside the radius, one rest per stay, re-arm after leaving.
  - The hung-root rule; the hit test; key stability.

### Roadmap
11.4 is split into 11.4a (cv-core) and 11.4b (cv-platform-win, cv-tts, app), in docs/ROADMAP.md.

## Consequences
- Easier: pointer speech can never cut off or delay program echo, and a hung app under the pointer stalls nothing else. Elsewhere the stack is unchanged.
- Harder: one more thread. Every rest costs a cross-process read of about 5 to 12 calls (the walk is bounded). The first measured numbers will come from 11.4b's run, because 11.2 recorded none.
- Not covered:
  - Instant mode (B2/B3, add an item if asked).
  - Speaking a link's role along with its word.
  - Stopping speech when the pointer moves away.
  - Elevated windows (13.2).
  - Pointer echo dropped behind foreground speech and not spoken once it ends (ADR 0013 C).
- Revisit the `Word` default, the 300 ms delay and the 3 px radius at high zoom, where one real pixel is many drawn ones, after the tester's run (11.5).
