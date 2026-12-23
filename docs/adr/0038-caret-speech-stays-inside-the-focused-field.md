# 0038: Caret speech stays inside the focused field and runs the range guard

Status: Proposed
Date: 2026-12-23
Item: B-015 (docs/BUGS.md)
Supersedes: none (adds two steps to 0021's read; gives 0031's guard a third caller)

## Context

When the caret moves, the focus thread speaks the character, word or line at it (ADR 0021). `focus/caret_text.rs` checks `IsPassword` of the **focused element**, expands the caret's range and calls `GetText`. Nothing checks what else the range covers. Reading, stepping and mouse echo run ADR 0031's range guard first; caret speech does not.

**Two ways password text gets in** (Chromium `main`, read 2026-12-23; nothing was run):
1. **A field inside the editable text** (B-015): the line or word at the caret holds `<input type=password>`. Per the source this needs a page whose editable area is an Edit or a writable Document: `role="textbox"` on it, or a wholly editable page. A plain `<div contenteditable>`, as in B-015's repro, is a [Group](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_win.cc), which caret speech already skips.
2. **A field next to the focused one** (found while writing this). The units do not stop at the focused element: [`ExpandToEnclosingUnit`](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_textrangeprovider_win.cc) crosses into the next node for a Character, and runs to the end of the visual line for a Line.
   - End in a user name box with a password box straight after it (no space or line break between them) gives the password's first bullet, which says the field is filled.
   - An inline editable area with a password field on the same line gives that field with the Line.

   An ordinary login page is enough for the first, so this is wider than B-015.

The same crossing makes End at the end of a box speak a character from outside it, where ADR 0021 says "blank".

**The guard as it is would refuse too much.** It refuses a range whose enclosing element is not inside the Text element. At the end of a Brave text box the Character range reaches into the next element, so End there would go from "blank" to silence.

**Microsoft docs** (read 2026-12-23)
- [`DocumentRange`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextpattern-get_documentrange): "a text range that encloses the main text of a document". In Chromium it is the range of the element [whose pattern was asked](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_textprovider_win.cc).
- [`MoveEndpointByRange`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-moveendpointbyrange): an endpoint moved past the other one takes it along, which leaves an empty range.
- [`CompareEndpoints`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-compareendpoints): negative when the caller's endpoint is earlier.
- windows 0.62.2 has all three.

**Costs measured so far:** a caret read mostly under 6 ms (10.4a); the older guard 7.5 to 8.2 ms on one Brave line (B-003's run).

**Unverified:** that the XAML boxes (Explorer, Settings, Search) and classic Edits give a `DocumentRange` and an enclosing element that work here; the time of the two together; Word, which is not installed.

## Options

1. **The guard only.** Keeps passwords out, but End at the end of a box, and lines that reach past an editable area, go silent.
2. **Keep the range inside the focused field, then the guard.** About 15 to 20 more short calls per spoken move. "Blank" is right again, text outside the field is never spoken, and there is one guard for all of the app's `GetText` calls.
3. **Keep the range inside, then search the whole focused element for password fields** instead of the guard. Fewer calls in a small box. But it is a second password rule to maintain, it does not ask the elements around the text ("can't tell" would pass), and in a big web editor it searches everything on each key.
4. **Keep the range inside, no guard.** 5 to 7 calls. Fixes the neighbour only: a field inside the text is still read. **Breaks Invariant 9.**

All are easy to back out: no setting, saved data or public API changes.

## Decision

Recommendation: **option 2**, on top of ADR 0037.

`caret_text::read` does, in this order. Steps 1, 2 and 6 are today's.
1. The cached focused element, `element_verdict`, the caret range, `active_verdict`.
2. The unit's range `R`: copy, collapse to the start, expand.
3. **Fit.** `D` = `DocumentRange` of the pattern the caret came from (`IUIAutomationTextPattern2` derives from `IUIAutomationTextPattern`). Four compares go to a pure `fit(start_to_doc_end, end_to_doc_start, start_to_doc_start, end_to_doc_end) -> Option<Fit { move_start, move_end }>`:
   - `R` starts after `D` ends, or ends before `D` starts: `None`, outcome `Outside`, nothing spoken.
   - `R` starts before `D`: `move_start`. `R` ends after `D`: `move_end`. Each is one `MoveEndpointByRange` to the same end of `D`.
4. **Empty after the fit** (`R`'s end is not after its start): return `""` with no guard and no `GetText`. cv-core already says "blank" for `""`, for all three units.
5. **Guard.** `range_guard::guard` with the focused element as the Text element, an empty path, and `CARET_WALK` = 32 (as reading; editors nest deeply). `range_allowed` false: outcome `Refused`, nothing spoken.
6. `GetText` with the cap, as today. It is called nowhere else in the file.

**Errors.** A timeout anywhere is `TimedOut` and marks the window hung, as today (the guard's `Failed { hung: true }` too). Any other failure in steps 3 and 4 is `Failed`. An unreadable runtime id of the focused element makes the guard refuse.

**A refusal is silent,** like a focused password field, and the same for a filled and an empty field, so it tells nothing about the value. "Part not read", as reading says, is possible, but it would be spoken on every arrow key along that line. Yours to change at review.

**Shape.** `caret_text::request` also caches `UIA_RuntimeIdPropertyId`. `Requests::caret` becomes `Option<CaretTools>`: that request; a second one with `IsPassword` and the runtime id for the guard; the control view walker; the `IsPassword == true` condition. If any can't be made, caret speech is off, as today. It uses the focus thread's own `CUIAutomation8`. No new thread, event or setting, and cv-core does not change.

**Log.** `Outcome::Outside` is "not spoken: outside the field", `Outcome::Refused` "not spoken: may hold a password". No length, field count or text.

**Tests** (pure): `fit`: inside, equal to `D`, over the start, over the end, over both, starting exactly at `D`'s end (kept, `move_end`), after `D`, before `D`, an empty `D` with an empty `R`. `log_line` for the two new outcomes. The existing tests stay.

**Verify,** speech and "Speak caret moves" on, `CV_FOCUS_LOG=1`, in Brave and Edge:
- `<input value="abc"><input type=password value="secret">` with nothing between them: End, Right and Down in the first box say "blank" or its own text, never a bullet. The same with the boxes swapped, and Home and Left.
- `<div contenteditable role="textbox">Before <input type=password value="secret"> after</div>`: Down, Home, Ctrl+Right and Right across the field give no bullet; "Before" by word is still spoken. The same with an empty field: no difference.
- An inline editable `<span role="textbox">` with a password field on the same line: only the span's text.
- ADR 0021's cases as before: Notepad (characters, words, lines, an empty line, the end of the text), Brave's address bar and a multi-line text box, Explorer's address bar, Settings search.
- Speech off, and `--no-default-features`.

**Stop condition:** a place where ADR 0021's cases spoke before is now silent; or the median read passes 20 ms in Notepad or 30 ms in Brave. Then raise this ADR again, with option 3 next.

## Consequences
- Easier: every `GetText` in the app that ships now runs behind one guard. Caret speech says only what is in the field.
- Harder: each spoken move costs more calls on the focus thread, so a slow app delays focus echo a little more.
- A word that starts before an editable area and goes on into it is spoken from the area's edge.
- In Word, a header or footnote may not be part of `DocumentRange`, so caret moves there may be silent. Check when Word is available.
- `caret_probe` prints text after the old check only. It is a developer tool and speaks nothing, so it stays as it is, with a line in its header saying so.
- If 0037 is rejected this still works, with B-014's hole left for one-character ranges inside an editable area.
- The fix updates CLAUDE.md: the focus thread's line, `range_guard.rs`'s callers, and Invariant 9.
