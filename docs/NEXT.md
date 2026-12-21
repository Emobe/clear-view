# Next

State: awaiting-approval
Item: 11.1 Pointer probe: log what UIA returns for the word, line and element under the pointer. Reuse the 9.1 probe.
Branch: step/11.1-hover-probe
ADR: none (dev-only probe; plan approved 2026-12-21)
Last approved: 10.4c, step/10.4c-caret-echo-platform, 2026-12-21
Stacking: off
Integration branch: none

## Verify

Run `cargo run -p cv-platform-win --example hover_probe > probe-11.1.txt` (use test text; keep the log out of git), then rest the pointer on each and read the block:

1. A word in Notepad: `word` and `line` are the ones under the pointer, `hit yes`, the word outlined blue, the line yellow, the element green.
2. Empty space to the right of a short line in Notepad: the word says `hit no` (RangeFromPoint gives the nearest text).
3. A paragraph and a link on a Brave page: `text via ancestor N up: Document …`; on the link the range is `in Hyperlink …`.
4. An Explorer file item, a taskbar button, Start: element name only, `text none (no Text pattern …)`.
5. A Brave login form's password field with test text typed: `<withheld: password>` or `<withheld: can't tell>`, no text or value.
6. Your admin Notepad: record what comes back; no call takes more than about 500 ms.
7. clear-view running docked: pointer over the panel, then over the pan area: record the element (and whether it says `own window`; it should not, that is the probe's own outline).
8. On a monitor at 125% or more, if you have one: the right word, and no `dpi GetCursorPos differs` line.
9. Move the pointer quickly across text: no block until it rests; resting twice on the same word says `same element yes  word yes`.
10. Ctrl+C: the probe exits and the outlines go.
11. Speech off: `cargo run`, the magnifier behaves as before (the app is unchanged). `cargo build -p app --no-default-features` builds.

Hand tests still owed for 9.6c2, 9.6c3, 9.7, 9.8a and 9.8b2 are in docs/STATUS.md "Needs your run".

## Notes

- 11.1 built (2026-12-21): new dev-only example `crates/cv-platform-win/examples/hover_probe.rs` (`test = true`, 10 unit tests: rest detection, the two-element password rule, hit, caps, control type names, empty rects). No app, crate or dependency change. Smoke-run here over a full-screen SDL window: element and MSAA lines print, `text none (no Text pattern up to the root)`, `ElementFromPointBuildCache` 45 to 90 ms there. Text over Notepad and Brave needs your run. Results go in docs/prototypes/pointer-text.md at 11.2 (not created yet).

- 10.5 (you) recorded done on 2026-12-21 by your /flow:approve 10.5, with no notes: no feedback written down, and no tag after v0.1.0 found locally or on GitHub. 11.1 is a dev-only probe (Phase 11, mouse echo); 11.3 is the ADR for mouse echo.
- Holding an arrow key (your test of 10.4c, 2026-12-21): only the line where you let go is spoken. Key repeat sends a stroke about every 33 ms, each passes the gate and is read, and each `Kind::Caret` utterance cuts off the last (ADR 0013, 0021) before the voice has started. Your decision: keep it. Possible later feature, as a setting: a caret utterance is not cut by another caret move until it has played a short time (about 300 ms), so holding a key gives the start of each line (option 2), or a speaking caret line is never cut and only the newest move waits (option 3). Either changes ADR 0021's "each move cuts off the last" and needs a new ADR; not planned.
- 10.4c built (2026-12-21, ADR 0021): keys.rs `classify` takes `WantedKeys { chars, nav }` and builds `NavKey { key, ctrl, shift }` (`Mods` gains `shift`); Alt, the Windows key and AltGr with a navigation key stay `Shortcut`. With characters not wanted, every stroke that needs no translation (navigation, Tab, Enter, Escape, Backspace, Delete, shortcuts) is still forwarded so the gate keeps its barriers, and nothing is translated (your approval of reading 1). app's `KeyFlags` replaces `typing_wanted`. The focus thread runs the gate while `nav_keys_wanted()`, resets it when (chars, nav) changes, calls `set_caret_reads(caret_echo_on())`, and on `GateStep::caret` runs focus/caret_text.rs (one cached read; `IsPassword` false in the same call, Edit or a Document with `ValueIsReadOnly` false, unknown read-only counts as read-only (reading 2), same pid, `isActive` where TextPattern2 answers; `GetText` capped at `CARET_LINE_MAX` + 1). A timeout marks the window hung. cv-tts's event path passes `tts_caret_echo` (approved). Panel checkbox "Speak caret moves" under Typing echo.
- 10.4b built (2026-12-21), cv-core only (ADR 0021): `NavKey { key: NavKeyName, ctrl, shift }` in `StrokeKey::Navigation` and `TypedKey::Navigation`; `NavKey::unit()` gives `CaretUnit` by ADR 0021's table (Shift and Ctrl+Shift nothing; Ctrl+Page Up and Ctrl+Page Down nothing, your decision at plan review). The gate keeps a second barrier, `hard` (the newest opened by a non-navigation key), which alone holds navigation strokes; `TypingGate::set_caret_reads` (off by default, kept across `reset`) makes a passed navigation stroke with a unit set `GateStep::caret` to a `CaretRead { at, app, unit }`, the last per poll. `CoreEvent::CaretText { at, app, unit, text: HiddenText }` (no text in `Debug` or `describe`); the `Tracker` ignores it. `wording::caret_text`, `CARET_LINE_MAX` 300, `BLANK`. `AppState::tts_caret_echo` (default true, saved), `caret_echo_on()`, `nav_keys_wanted()`. `SpeechSettings::caret_echo`; `utterances_for` speaks `CaretText` as `Kind::Caret`.
- Left for 10.4c, by your approval of the plan: keys.rs builds `NavKey::new(key)` with Ctrl and Shift false (`Mods` has no Shift; Ctrl still makes a `Shortcut`), and cv-tts passes `caret_echo: false` in its three `SpeechSettings` literals. 10.4c: `classify` keeps Ctrl and Shift, `chars_wanted`/`nav_wanted` from `typing_echo_on()`/`nav_keys_wanted()`, the focus thread calls `set_caret_reads(caret_echo_on())` and makes the read on `GateStep::caret`, cv-tts passes `tts_caret_echo` (the event path at crates/cv-tts/src/speech.rs about line 343), the panel checkbox.
- B-001 recorded (docs/BUGS.md, major): a later barrier key replaces the open barrier, so strokes between the two are not held (Enter, "a", Down quickly lets "a" through before Enter's focus event is read). Pre-existing since 10.2b1; not fixed in 10.4b.
- 10.4a built (2026-12-21): `caret_probe` gains the `text` line (the same cached read 10.4c will make: `IsPassword`, control type, pid, `ValueIsReadOnly` and the Text patterns in one `GetFocusedElementBuildCache`; caret range; each unit from a copy collapsed to its start, capped at 8, 64 and 300 characters) and the `[key]` line (the eight navigation keys polled with `GetAsyncKeyState` every 10 ms; caret compared at the press, 100 ms and 300 ms with `CompareEndpoints`), which answers ADR 0021's "Timing" question. With an elevated window in front, `GetAsyncKeyState` is blocked by UIPI, so no `[key]` lines there is expected. 7 unit tests in the example (`test = true` in crates/cv-platform-win/Cargo.toml). Smoke-run here: the text line prints; text and keys need your run.

- ADR 0021 "What moving the caret speaks" was accepted on 2026-12-21 and merged as PR #125. It splits 10.4 into 10.4a (probe), 10.4b (cv-core) and 10.4c (cv-platform-win and app), and supersedes parts of ADR 0020 (`TypedKey::Navigation` content, Ctrl+navigation as `Shortcut`, rule 3 for navigation after navigation, the single "wanted" flag). Marking 0020's Status is yours. 10.4a's stop condition: if the non-elevated Notepad gives no text by any unit, or no property tells a read-only page from an edit box, stop and raise ADR 0021 again.
- 10.3 was merged into master as PR #124 on 2026-12-21 (STATUS Done, Works and Finding 43).
- What 10.3 leaves for 10.4 (from step/10.3-word-echo's NEXT.md): navigation keys arrive as `TypedKey::Navigation` (no direction or unit) and only clear the word; the caret thread publishes `CaretMoved` rectangles, not text, and nothing reads the text at the caret today (Notepad's text area has no Value or Text pattern, 9.2). Open, yours to raise: in Both, the next letter can cut the word off (`Kind::Typing` cuts everything, ADR 0013). Known open: elevated windows (Finding 41), AltGr silences (Finding 42), numpad with Num Lock on unreported.
- Items on hold by your decisions (skipped by /flow:next): 1.8, 3.6, 4.9, 5.5c, 5.6, 6.3 to 6.8, 7.3, 8.3, 9.10, 9.11; 4.2a skipped. The old NEXT.md is in docs/HISTORY.md.
- 10.4a passed ADR 0021's stop condition (docs/prototypes/caret-sources.md "Text at the caret"). For 10.4b: a unit that is only U+FFFC, `"\r"` or `""` is "blank"; Brave Edit fields have no `isActive`; at the end of the text the character is `""` while word and line give the last ones.
