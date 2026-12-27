# 0054: Mouse echo never asks a .NET text box for the text at a point

Status: Accepted (approved with the fix for B-012, 2026-12-27)
Date: 2026-12-27
Item: B-012 (docs/BUGS.md)
Supersedes: in part 0022 (read step 4: `RangeFromPoint` on every Text element) and 0026 (the value only when there is no Text element); adds to 0028 (the pointer as a start point)

## Context

B-012: over a text box in a .NET window the first rest times out, and the window is then skipped as hung (ADR 0022).

**Cause.** `RangeFromPoint` on a WinForms `TextBox` (.NET, not .NET Framework) crashes in the other program's UIAutomationCore.dll (0xc0000005): WinForms answers `get_FragmentRoot` with success and no root ([dotnet/winforms#15043](https://github.com/dotnet/winforms/issues/15043), open on 2026-12-27; reported there for JAWS's mouse echo, with freezes of 15 to 30 s). COM catches the crash, but the program's window stands still while Windows writes a crash report, once for each start of that program. Later calls fail at once with 0x80010105. So clear-view makes another program freeze.

**Measured** (2026-12-27, .NET 10.0.16, UIAutomationCore 7.2.26100.10248, a probe on a hidden desktop):

| Control | FrameworkId, type | `RangeFromPoint` |
|---|---|---|
| .NET `TextBox`, several lines or one | `WinForm`, Edit, Text pattern | crashes |
| .NET `RichTextBox` | `WinForm`, Document | works |
| .NET Framework `TextBox` | `WinForm`, Edit, no Text pattern | never asked: its value is spoken (ADR 0026) |
| .NET Framework `RichTextBox` | `WinForm`, Document | works |

In the .NET `TextBox` the other text calls work, with three oddities: `Move` by Line passes over every other line; a range is empty after `Move` until it is expanded again; and a word that is scrolled out of sight has no rectangle, so in a box of one line scrolled to its end the first words have none (31 of 50 in the probe).

## Options

1. **Speak the value** (ADR 0026) in every such box. Smallest. A box of several lines says its first 256 characters wherever the pointer is.
2. **Look for the line, then the word, by their rectangles**, and speak the value when no word looked at has any. About 12 to 46 ms in the probe. More code.
3. **Ask the window** (`EM_CHARFROMPOS`). One call, but a new kind of call with 16-bit limits, and the other program's own DPI to convert.
4. **Speak only the name and role.** Safe, but the text is not read.

## Decision

**Option 2.**

1. `RangeFromPoint` is never called on an element that is an Edit with FrameworkId `WinForm` (`map::point_crashes`), by the hover thread or by the reader thread.
2. **Hover**, on such a Text element, after `text_allowed` as before: take the first visible range; go line by line from its start, each line from the end of the one before, until a line has a rectangle that contains the point. No such line: blank space.
   - Line: that line.
   - Word: go word by word through the line until a word has a rectangle that contains the point. None has: blank space. No word looked at has any rectangle (a long line scrolled so far that the time runs out first): the value of the element under the point, by ADR 0026's rule (`value_echo_allowed`), else the element.
3. The search stops after `SEARCH_MAX` = 150 ms, which counts as the end of the text.
4. What is found goes the same way as a range from `RangeFromPoint`: the hit test, the range guard, then `GetText`. The search itself fetches no text.
5. **Reader**: the pointer is not a start point in such a box; the next one in the list is used.
6. The log says `via lines` for text found by the search.

The rule does not look at the .NET version: when Microsoft fixes the bug, the search still works.

## Consequences
- Easier: .NET programs no longer freeze under the pointer, and their text boxes are read.
- Harder: about 5 calls for each line and word passed, instead of one.
- A line further than 150 ms into the search is not spoken, and in a very long line scrolled far along, Word says the start of the field.
- Another framework with the same mistake would still crash. None is known.
- The probes `hover_probe` and `read_probe` still call `RangeFromPoint`: do not rest over a .NET text box with them.
