# Next

State: awaiting-approval
Item: 10.4a Probe, dev only: `caret_probe` prints the character, word and line at the caret (only when `IsPassword` is false), then you run it (ADR 0021).
Branch: step/10.4a-caret-text-probe
ADR: 0021
Last approved: ADR 0021, step/10.4-caret-speech-adr, 2026-12-21
Stacking: off
Integration branch: none

## Verify

10.4a, on branch step/10.4a-caret-text-probe. The probe prints the text of the fields you visit: type test text, and keep the log out of git.

1. `cargo run -p cv-platform-win --example caret_probe > probe-10.4a.txt` (from an ordinary, non-elevated terminal). Each one-second block ends with a `text` line: control type, pid, `read-only yes/no/unsupported`, the caret method (`GetCaretRange active/inactive` or `GetSelection[0]`), then `char "…"  word "…"  line "…"` and the ms (element+caret, then per unit).
2. Non-elevated Notepad with a few lines of test text, including an empty line. Look for text in all three units. Press Left and Right, Ctrl+Left and Ctrl+Right, Up and Down, Home and End, Page Up and Page Down. Each press prints a `[key]` line with `moved @…→@…ms: yes/no` (did the caret move by about 100 ms), `same @…→@…ms: yes/no` (did it stay put from 100 to 300 ms), and the text ADR 0021 would speak for that key. Shift+arrows say `nothing (Shift…)`. Note what a line end and the empty line give (for example `"\r"`).
3. The same in: your admin Notepad; Brave's address bar; a text box on a Brave page; a Brave page with no edit box focused (click the page body, then use the arrows); Explorer's address bar; Settings search; Word if installed. For each, note the control type, `read-only` and `active`, whether text came back, and the ms.
4. A Brave password field (any login form): the `text` line says `withheld: password` with no char, word or line, and the `[key]` lines say `withheld: password`.
5. Stop gate (ADR 0021): non-elevated Notepad gives text by at least one unit, and something (control type, `read-only` or `active`) tells the Brave page with no edit box apart from the text box. If either fails, say so: ADR 0021 is raised again before 10.4b.
6. Speech step checks: `cargo run` with speech off behaves as before, and `cargo build -p app --no-default-features` builds (app code did not change in this step).

Then send me the log, or the lines that matter, with your notes. I write the results into docs/prototypes/caret-sources.md and docs/STATUS.md on this branch, before `/flow:approve 10.4a`.

Run done 2026-12-21: results written (caret-sources.md "Text at the caret", STATUS "Other work"). The stop condition passes. A second run covered Explorer's address bar and Settings search (both give text). Your admin Notepad was not run and is listed as not measured.

## Notes

- 10.4a built (2026-12-21): `caret_probe` gains the `text` line (the same cached read 10.4c will make: `IsPassword`, control type, pid, `ValueIsReadOnly` and the Text patterns in one `GetFocusedElementBuildCache`; caret range; each unit from a copy collapsed to its start, capped at 8, 64 and 300 characters) and the `[key]` line (the eight navigation keys polled with `GetAsyncKeyState` every 10 ms; caret compared at the press, 100 ms and 300 ms with `CompareEndpoints`), which answers ADR 0021's "Timing" question. With an elevated window in front, `GetAsyncKeyState` is blocked by UIPI, so no `[key]` lines there is expected. 7 unit tests in the example (`test = true` in crates/cv-platform-win/Cargo.toml). Smoke-run here: the text line prints; text and keys need your run.

- ADR 0021 "What moving the caret speaks" was accepted on 2026-12-21 and merged as PR #125. It splits 10.4 into 10.4a (probe), 10.4b (cv-core) and 10.4c (cv-platform-win and app), and supersedes parts of ADR 0020 (`TypedKey::Navigation` content, Ctrl+navigation as `Shortcut`, rule 3 for navigation after navigation, the single "wanted" flag). Marking 0020's Status is yours. 10.4a's stop condition: if the non-elevated Notepad gives no text by any unit, or no property tells a read-only page from an edit box, stop and raise ADR 0021 again.
- 10.3 was merged into master as PR #124 on 2026-12-21 (STATUS Done, Works and Finding 43).
- What 10.3 leaves for 10.4 (from step/10.3-word-echo's NEXT.md): navigation keys arrive as `TypedKey::Navigation` (no direction or unit) and only clear the word; the caret thread publishes `CaretMoved` rectangles, not text, and nothing reads the text at the caret today (Notepad's text area has no Value or Text pattern, 9.2). Open, yours to raise: in Both, the next letter can cut the word off (`Kind::Typing` cuts everything, ADR 0013). Known open: elevated windows (Finding 41), AltGr silences (Finding 42), numpad with Num Lock on unreported.
- Items on hold by your decisions (skipped by /flow:next): 1.8, 3.6, 4.9, 5.5c, 5.6, 6.3 to 6.8, 7.3, 8.3, 9.10, 9.11; 4.2a skipped. The old NEXT.md is in docs/HISTORY.md.
