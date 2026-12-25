# Caret sources per app

Roadmap 4.2, run by you on 2026-10-09 with the 4.1 caret probe (`cargo run -p cv-platform-win --example caret_probe`, PR #37). Input to the 4.3 ADR (caret sources).

The probe reads three sources for the foreground window 10 times a second and outlines each one on screen:

- **gui** (red): `GetGUIThreadInfo` `rcCaret`, mapped with `ClientToScreen`.
- **msaa** (green): `AccessibleObjectFromWindow(focus window, OBJID_CARET)`, then `accLocation`.
- **uia** (blue): the focused element's `TextPattern2.GetCaretRange`, else the first `TextPattern.GetSelection` range. An empty range is expanded to one character.

An outline on the caret means that source is right. No outline means the source gave nothing.

## Results

| App | gui | msaa | uia | Notes |
|---|---|---|---|---|
| Notepad | yes | yes | yes | Also seen while testing 4.1. |
| File Explorer, rename (F2) | yes | yes | yes | |
| File Explorer, address bar and search box | no | no | no | XAML text boxes. See below. |
| Brave | no | yes | yes | Chromium. |
| Edge | no | yes | yes | Same as Brave. |
| Windows Terminal | no | no | yes | Draws its own caret. Seen while testing 4.1. |
| LibreOffice | no | no | no | Not on the v1 app list; your stand-in for Word. |

Which UIA method Brave, Edge and Terminal used (`GetCaretRange` or `GetSelection`), the costs in those apps and line-end behaviour were not recorded.

Not measured:

- **Word**: not installed on your machine, no copy available (2026-10-11). It is a v1 Must app (PRODUCT.md), so it stays unmeasured and is an open gap. Measure it later, on a machine that has it (the tester's, when tester work resumes), with `caret_probe`: body text, a table cell, a header, a long document scrolled down. If it needs a source outside ADR 0008's chain, that is a new ADR first.
- **Chrome**: not installed. Brave and Edge are Chromium and gave the same result, so Chrome is expected to match. You agreed on 2026-10-11 that Brave covers it; not run.
- **The tester's email app**: on hold with the other tester items.
- **Elevated windows**: admin Notepad, tried in 4.8 (2026-10-11) with a non-elevated clear-view started by `cargo run`. The console showed `[caret] msaa in notepad.exe` and tracking worked in fullscreen and docked (STATUS Finding 20). Not measured with `caret_probe`, so uia, gui and the costs are unknown. Task Manager: not tried.

## File Explorer address bar and search box

From the log you pasted (fg `explorer.exe`, focused element `fw "XAML" class "TextBox"`):

- gui: `none (no caret window)`. These are XAML controls with no Win32 caret.
- msaa: `none (empty location 0,0)` for the focus window.
- uia: `TextPattern2.GetCaretRange` returns an **active** caret range, but `GetBoundingRectangles` gives no rectangle. Expanding the range to one character gives none either: `none (no rectangle: off-screen or hidden)`.

You typed in both boxes and moved the caret around, and no outline appeared at any point, so this is not only the caret-at-end-of-text case. With the probe's methods, no source gives a caret position in these boxes. 4.3 needs a fallback for them, for example the focused element's bounding rectangle.

Costs in that log: gui 0.0 ms; msaa 0.1–0.7 ms (74.9 ms on the very first call); uia 2.6–12 ms (36 ms on the first call), 6–9 ms on the XAML text box.

### Re-measured in 4.8b (2026-10-11, search box, `caret_probe` with the neighbour-text tries)

This differs from the 4.2 result above, where no blue outline ever showed in these boxes. The probe's one-character expansion is the same code as in 4.2, so the probe did not change; Explorer or Windows behaves differently now, or the box was in another state then (cause not known). Now, mid-text, expanding the caret range to one character does give that character's rectangle (for example `3331,313 8x19`). It still fails at the end of the text, which is where typing happens. Because Explorer's behaviour here has varied, the fallback below is worth keeping even if the mid-text case now works. There, two tries both work and agree:

- A, the character before the caret (clone the caret range, `MoveEndpointByUnit(Start, Character, -1)`): one rectangle, for example `3550,313 6x19`; the caret is its right edge, `3556,313 1x19`.
- B, the text from the start to the caret (`DocumentRange` with its end moved to the caret): one rectangle, `3157,313 399x19`; the same caret.
- Control, the bounding rectangles of the whole text: not empty (`3157,313 399x19`), so the provider gives rectangles for non-degenerate ranges.
- An empty box: no rectangle from the caret, the character or any try (nothing before it, and the whole text is empty). It stays on the focus rectangle.
- Cost: 5–7 ms for a uia read with the tries, as before (spikes of 16 and 22 ms seen twice).

4.8b uses A: it measures one character, not the whole text.

## For 4.3

- No single source covers the list. gui is missing in Chromium and Terminal, msaa is missing in Terminal, and uia covers everything measured except the Explorer XAML boxes and LibreOffice.
- Every app that had a caret position had it from uia.
- The Explorer XAML boxes need a non-caret fallback.
- Word is unmeasured and stays so for now (no copy available). 4.8 runs without it.

## Text at the caret (roadmap 10.4a, ADR 0021)

Run by you on 2026-12-21 with `caret_probe`'s `text` and `[key]` lines (PR #126), from a non-elevated terminal: a first run of about 75 seconds, and a second of 25 seconds for Explorer's address bar and Settings search. The raw log (`probe-10.4a.txt`, UTF-16 from the PowerShell redirect; the second run overwrote the first) stays out of git. The read is the one 10.4c will make: one `GetFocusedElementBuildCache` (`IsPassword`, control type, pid, `ValueIsReadOnly`, both Text patterns), the caret range, and each unit from a copy collapsed to its start.

| Where | Control type | `ValueIsReadOnly` | Caret method | Text | Read cost |
|---|---|---|---|---|---|
| Notepad, text area (non-elevated) | Document | no | `GetCaretRange`, active | yes, all three units | 3–6 ms typical, 22–54 ms spikes (almost all in the element+caret part); each unit 0.4–1.5 ms |
| Brave address bar (`BraveOmniboxViewViews`) | Edit | no | `GetSelection[0]` (no TextPattern2, so no `isActive`) | yes, all three units | 7 ms, 25–52 ms spikes |
| Brave page text box (a login form's user name) | Edit | no | `GetSelection[0]` | `"\u{fffc}"` (U+FFFC, the object replacement character) for every unit, in what looked like an empty box | 9 ms |
| Brave password field | Edit | no | `GetSelection[0]` | withheld: password, every block | 2–43 ms |
| Brave page, no edit box focused | Document (page body) or Hyperlink / Button (a focused link) | yes | none: "TextPattern, no selection range" on the document; no Text pattern on links and buttons | none | 1.5–28 ms |
| Discord (Electron), chat area | Document | yes | `GetSelection[0]` | U+FFFC | 4–36 ms |
| Windows Terminal (`TermControl`) | Text | yes | `GetSelection[0]` | yes (the buffer); on the no-echo list anyway | 4–13 ms |
| Explorer (XAML `InputSite` pane, one block) | Pane | yes | none (no Text pattern) | none | 3.5 ms |
| Explorer address bar (XAML `TextBox`, second run) | Edit | no | `GetCaretRange`, active | yes, all three units | 4–6 ms, one 27 ms |
| Windows Search box (`SearchHost.exe`, XAML `RichEditBox`, second run) | Edit | no | `GetCaretRange`, active | yes | 16 ms |
| Settings search (XAML `TextBox`, second run) | Edit | no | `GetCaretRange`, active | yes; empty box gives `""` for every unit | 3–12 ms, one 61 ms (first read) |

What the units give in Notepad (test text `test test test`, an empty line, `dfds`):
- Character: the character after the caret (`"t"`, `"e"`, `" "`); `"\r"` at a line end and on an empty line; `""` at the end of the text.
- Word: the word that starts at or contains the caret, with its trailing space (`"test "`); the last word of a line without one (`"test"`); `"\r"` on an empty line.
- Line: the line with its `"\r"` (`"test test test\r"`); `"\r"` for an empty line; the last line without one (`"dfds"`).

Key timing (`[key]` lines, 29 presses, all in Notepad, plus 6 on a Brave link):
- At 100 ms the caret had moved and the text read was the new position's, every time: the char readings follow the moves exactly (for example Right, Right, Left, Left, Right gave `t`, `e`, `t`, `" "`, `t` along `test test`).
- From 100 ms to 300 ms the caret stayed put in 28 of 29 presses. The one "no" was a Right pressed less than 300 ms before the next Right.
- The `moved` column said "no" every time. It isn't usable: the probe polls keys every 10 ms, so its "at the press" read came after Notepad had already moved the caret. So the caret moves within about 10 ms of the key in Notepad, well before `HOLD` (100 ms).
- The table's units, read at 100 ms: Left, Right, Home and End gave characters; Ctrl+Left and Ctrl+Right gave words; Up, Down, Page Up and Page Down gave lines; Shift+Left and Shift+Right gave nothing, as designed.
- On a focused Brave link, arrows gave "no text pattern" (nothing to speak).

ADR 0021's stop condition: **passes**.
- Non-elevated Notepad gives text by every unit.
- The control type plus `ValueIsReadOnly` tells a page from an edit box: a Brave page body is Document with read-only yes, while the address bar and a page text box are Edit with read-only no. Notepad's text area is Document with read-only no, so ADR 0021's condition 2 ("Edit, or Document that is not read-only") holds for every app measured.

For 10.4b and 10.4c:
- Brave's Edit fields answer only through `GetSelection[0]`, with no TextPattern2, so condition 4 (`isActive`) can't apply to them. ADR 0021 already says "where TextPattern2 answers".
- U+FFFC came back where there was no visible text (Brave's text box, Discord). The wording should treat a unit that is only U+FFFC (and whitespace) as "blank", or say nothing.
- Notepad's line and word carry `"\r"` and trailing spaces; the wording trims them, as ADR 0021 says. A character of `"\r"` or `""` is "blank".
- At the end of the text (where typing happens), XAML boxes give `""` for the character and the last word and line for Word and Line (`"Bin"`, `"Recycle Bin"`): a degenerate range at the end expands back to the unit before it.
- Most reads take under 6 ms, with spikes up to about 54 ms. All well under the 500 ms UIA timeout.

Not measured: your admin Notepad (Finding 41 says no keys reach clear-view there anyway); Word (not installed); `[key]` lines in a Brave field, Explorer's address bar and Settings search (no navigation key was pressed there, so only the once-a-second reads).

## The unit at the end of a web text box (B-019, ADR 0047)

Measured 2026-12-25 by Claude with `scripts/verify` (simulated keys), `caret_probe` debug build, Brave and Edge with a new profile each, Windows 11 Notepad. The `[key]` line's numbers, read 100 ms after the key: -1 earlier, 0 same place, 1 later. `R` is the key's unit at the caret, `D` the focused element's `DocumentRange`, `E` the same unit expanded from `D`'s end. `unit-doc` is `R` to `D` (start-end, end-start, start-start, end-end), `caret-doc` the caret's start to `D`'s start and end, `unit-at-doc-end` is `R` to `E` (start-start, end-end).

Page: `<input type="text" value="some text">`, `<textarea>area text</textarea>`, `<input value="abc">` with `<input type="password" value="secret">` straight after it, and the same with an empty password field. Brave and Edge gave the same numbers on every line.

| Where | Key (unit) | unit-doc | caret-doc | unit-at-doc-end |
|---|---|---|---|---|
| Text input, textarea, `abc` before a filled or an empty password field: caret at the end | End, Right (Character) | 1 1 1 1 | 1 1 | **1 0** |
| Text input, textarea: caret at the end | Down (Line) | -1 1 0 1 | 1 1 | 0 1 |
| `abc` before a filled or an empty password field: caret at the end | Down (Line) | -1 1 0 1 | 1 1 | 0 0 |
| Text input, one before the end | Left (Character) | -1 1 1 1 | 1 -1 | -1 -1 |
| Text input, at the start | Home (Character) | -1 1 0 -1 | 0 -1 | -1 -1 |
| The password field itself, caret at the end (no text shown) | End (Character) | 1 1 1 1 | 1 1 | 1 0 |
| Notepad, end of the text | End, Right (Character) | 0 1 1 0 | 1 0 | 0 0 |
| Notepad, end of the text | Ctrl+End, Down (Line) | -1 1 1 0 | 1 0 | 0 0 |

What it shows:

- ADR 0047 expected `unit-doc` 1 and `unit-at-doc-end` 0 0 in the browsers. The first holds, the second does not: it is 1 0 in all 16 End and Right keys at the end of a box. That is the ADR's stop condition, so the fix was not written.
- At the end of a web box the caret itself starts after `D`'s end (`caret-doc` 1 1), not at it. The Character unit there also starts after `D`'s end, and it ends where `E` ends: `E` starts earlier (at `D`'s end, or before it) and the two share their end.
- The Line unit at the end of a box overlaps `D` (`unit-doc` -1 1 0 1), so Down goes down ADR 0038's cut path and was never part of this bug. Before a password field the line reaches into that field; the cut and the range guard deal with it.
- Notepad's Character unit at the end of the text starts exactly at `D`'s end (`unit-doc` 0), which `fit` keeps: "blank", as before.
- The probe (not the app) printed the Character unit's text at the end of each box as a line break.
