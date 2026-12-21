# Next

State: in-progress
Item: 10.4b cv-core: `NavKey` in `TypedKey::Navigation`, the key-to-unit table, the gate's navigation barrier rule and caret read request (last per poll), `CoreEvent::CaretText` (no text in `Debug` or `describe`), the `Tracker` arm, wording (character names, "blank", word trimming, `CARET_LINE_MAX`), `tts_caret_echo` (default on, saved), `utterances_for` as `Kind::Caret`. Unit tests. No Windows code (ADR 0021).
Branch: step/10.4b-caret-echo-core
ADR: 0021
Last approved: 10.4a, step/10.4a-caret-text-probe, 2026-12-21
Stacking: off
Integration branch: none

## Verify

Nothing waiting. Hand tests still owed for 9.6c2, 9.6c3, 9.7, 9.8a and 9.8b2 are in docs/STATUS.md "Needs your run".

## Notes

- 10.4a built (2026-12-21): `caret_probe` gains the `text` line (the same cached read 10.4c will make: `IsPassword`, control type, pid, `ValueIsReadOnly` and the Text patterns in one `GetFocusedElementBuildCache`; caret range; each unit from a copy collapsed to its start, capped at 8, 64 and 300 characters) and the `[key]` line (the eight navigation keys polled with `GetAsyncKeyState` every 10 ms; caret compared at the press, 100 ms and 300 ms with `CompareEndpoints`), which answers ADR 0021's "Timing" question. With an elevated window in front, `GetAsyncKeyState` is blocked by UIPI, so no `[key]` lines there is expected. 7 unit tests in the example (`test = true` in crates/cv-platform-win/Cargo.toml). Smoke-run here: the text line prints; text and keys need your run.

- ADR 0021 "What moving the caret speaks" was accepted on 2026-12-21 and merged as PR #125. It splits 10.4 into 10.4a (probe), 10.4b (cv-core) and 10.4c (cv-platform-win and app), and supersedes parts of ADR 0020 (`TypedKey::Navigation` content, Ctrl+navigation as `Shortcut`, rule 3 for navigation after navigation, the single "wanted" flag). Marking 0020's Status is yours. 10.4a's stop condition: if the non-elevated Notepad gives no text by any unit, or no property tells a read-only page from an edit box, stop and raise ADR 0021 again.
- 10.3 was merged into master as PR #124 on 2026-12-21 (STATUS Done, Works and Finding 43).
- What 10.3 leaves for 10.4 (from step/10.3-word-echo's NEXT.md): navigation keys arrive as `TypedKey::Navigation` (no direction or unit) and only clear the word; the caret thread publishes `CaretMoved` rectangles, not text, and nothing reads the text at the caret today (Notepad's text area has no Value or Text pattern, 9.2). Open, yours to raise: in Both, the next letter can cut the word off (`Kind::Typing` cuts everything, ADR 0013). Known open: elevated windows (Finding 41), AltGr silences (Finding 42), numpad with Num Lock on unreported.
- Items on hold by your decisions (skipped by /flow:next): 1.8, 3.6, 4.9, 5.5c, 5.6, 6.3 to 6.8, 7.3, 8.3, 9.10, 9.11; 4.2a skipped. The old NEXT.md is in docs/HISTORY.md.
- 10.4a passed ADR 0021's stop condition (docs/prototypes/caret-sources.md "Text at the caret"). For 10.4b: a unit that is only U+FFFC, `"\r"` or `""` is "blank"; Brave Edit fields have no `isActive`; at the end of the text the character is `""` while word and line give the last ones.
