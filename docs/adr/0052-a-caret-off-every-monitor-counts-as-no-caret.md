# 0052: A caret off every monitor counts as no caret

Status: Accepted
Date: 2026-12-25
Item: B-018 (docs/BUGS.md), second sighting
Supersedes: in part 0008 ("The first source that gives a non-empty rectangle wins": a caret rectangle that touches no monitor now counts as no caret). Adds to 0033, whose rules don't change.

## Context

B-018, second sighting (2026-12-22, with a step, 12.4c): Ctrl within 0.1 s of a step that scrolled Notepad. The caret was then out of view, Notepad gave it through gui as 1x1 at (106, -31225), and the view went there, off the screen, until the next word or mouse movement.

**From the code** (nothing was run for this ADR):
- `caret/read.rs` `read_chain` takes the first source with a rectangle that has any area: msaa, uia, gui, then the focus rectangle. Nothing checks a rectangle against the monitors. `gui_rect` turns `rcCaret` into physical screen pixels and passes on whatever comes out.
- `caret/tracker.rs` `Tracker::update` publishes it as `CaretMoved`. With `found: None` it publishes `CaretLost` once and logs `[caret] no source in <exe>` once per foreground change.
- The cv-core `Tracker` centres the view on a caret outside the middle area, wherever it is. On `CaretLost` it holds the view, and while reading is followed it also drops the held caret event (ADR 0033).
- cv-magnifier `follow_target`: "A target off every monitor keeps the current one", so the picture shows the edge of the current monitor, not the words.
- The process is Per-Monitor v2 aware, and every `ScreenRect` is in physical virtual-screen pixels (ADR 0008).

**Microsoft docs** (read 2026-12-25):
- [`MonitorFromRect`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-monitorfromrect): takes "the rectangle of interest in virtual-screen coordinates"; "If the rectangle does not intersect a display monitor, the return value depends on the value of dwFlags", and `MONITOR_DEFAULTTONULL` "Returns NULL". The page says nothing about DPI.
- [`GetGUIThreadInfo`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getguithreadinfo): `rcCaret` holds "logical coordinates in terms of the window associated with the caret", and for an edit control "may not give the correct position of the cursor".

**Unverified:** what msaa and uia give in Notepad for a caret scrolled out of view (only gui's answer was seen); whether other apps give an off-screen rectangle or none; whether `MonitorFromRect` in a Per-Monitor v2 thread takes physical pixels (expected, not stated on its page).

## Options

1. **In the caret thread, a caret rectangle that touches no monitor counts as no caret.** `CaretLost` goes out, and the `Tracker` already holds the view on it. One Windows call per read, the rule itself pure and tested. Fixes every consumer. Easy to back out.
2. **The cv-core `Tracker` drops a `CaretMoved` that is on no monitor.** Platform-neutral. But the `Tracker` doesn't know the monitors; the magnifier would pass its output list in each tick, and the list can be up to 1 s old after a display change (ADR 0009). The speech thread's word rule would still see the event.
3. **The magnifier clamps the target to the nearest monitor.** The view goes to the screen edge nearest the caret, which is still not where the user is reading.
4. **Leave it.** The view shows the wrong place until the next word or mouse movement.

None breaks an Invariant or the scope doc.

## Decision

Recommendation: **option 1**.

**Rule.** `Tracker::update` gains a fourth argument, `on_a_monitor: impl Fn(ScreenRect) -> bool`. An answer from msaa, uia or gui for which it returns false is handled as `found: None`: `CaretLost` if a caret was published before, else nothing. Its log line is `[caret] off screen in <exe>`, once per foreground change (its own flag, cleared in `foreground_changed`); the `no source` line is not printed for it. Polling still starts by the answer's source, before the check, so a uia caret that comes back is seen. A `FocusRect` answer is never checked: it is a control, and it is published as today.

**The chain stops there.** `read_chain` is not changed and doesn't go on to the focus rectangle: the app has a caret, it is only out of view.

**The Windows call** (`caret/read.rs`, `pub(super) fn on_a_monitor(rect: ScreenRect) -> bool`): `MonitorFromRect` with `MONITOR_DEFAULTTONULL` on the rectangle as a `RECT`, a width or height of 0 asked as 1, right and bottom by `saturating_add`; true when the handle is not null. `mod.rs` passes it to `update`. No copy of the monitors is kept, so a display change needs no message. `Graphics::Gdi` is already a `windows` feature of the crate; if `MonitorFromRect` needs another, it is added in the workspace `Cargo.toml`.

**Unchanged.** A rectangle that touches a monitor at all is published as today. A caret that comes back differs from "none" and is published. cv-core, cv-magnifier and ADR 0033's rules are not touched; the caret thread still changes nothing system-wide. No public API change.

**Tests** (`caret/tracker.rs`, with closures for `on_a_monitor`)
- `a_caret_off_every_monitor_is_lost`: published caret, then one off screen: `CaretLost` once, then nothing
- `an_off_screen_caret_from_the_start_publishes_nothing`
- `off_screen_is_logged_once_per_foreground_change`, and never as `no source`
- `a_caret_back_on_the_screen_is_published`
- `an_off_screen_focus_rect_is_published`
- `polling_starts_on_an_off_screen_uia_caret`
- The existing tests pass `|_| true`.

**Verify** (magnifier on at 10x, `CV_TRACK_LOG=1`)
- A step that scrolls Notepad, then Ctrl within 0.1 s, 5 times: the view stays on the last word; the log has `off screen` or no new caret.
- Scroll Notepad with the wheel until the caret is out of view: the view stays. Type a letter: the view goes to the caret when it is back.
- Typing and arrow keys in Notepad, Brave, Explorer's address bar and Windows Terminal, on a second monitor too if one is connected: followed as before, no `off screen` line.
- Speech off: the wheel and typing checks give the same result.

**Stop condition:** an `off screen` line for a caret that can be seen, in any app. Then the call or the coordinates are wrong, and this ADR is raised again.

## Consequences
- A caret scrolled out of view holds the view where it is, as a lost caret does, in reading and outside it.
- If an app reports a visible caret off every monitor, typing there stops being followed. The stop condition covers it.
- The rule is in the Windows backend, so a later Linux backend must repeat it.
- If accepted, 0008 needs "partly superseded by 0052" on its Status line, which is yours to change or ask for.
- Roadmap: no new item; the fix is B-018. 0051 and 0052 can be accepted apart: each fixes one sighting.
