# 0048: "Blank" at the end of a web text box, from the measured numbers

Status: Accepted
Date: 2026-12-25
Item: B-019 (docs/BUGS.md)
Supersedes: in part 0047 (the test for "blank": both compares 0, `same_unit`); through it still in part 0038 (step 3)

## Context

ADR 0047 chose: when the unit at the caret (`R`) starts after the focused element's `DocumentRange` (`D`) ends, take the same unit at `D`'s end (`E`) and say "blank" when `R` and `E` are equal. It put a `caret_probe` measurement first and said to stop unless the browsers gave `unit-at-doc-end 0 0`. The probe was built and run; the fix was not written.

**Measured** (2026-12-25, Brave and Edge alike, simulated keys; table in docs/prototypes/caret-sources.md "The unit at the end of a web text box"). Numbers are -1 earlier, 0 same place, 1 later:
- End and Right at the end of a text input, a textarea, `abc` straight before a filled password field and `abc` straight before an empty one, 16 of 16 keys: `unit-doc 1 1 1 1`, `caret-doc 1 1`, `unit-at-doc-end 1 0`. So `R` starts after `D` ends (as 0047 expected), **`R` ends exactly where `E` ends, and `R` starts after `E` starts**. The caret itself is also after `D`'s end.
- The numbers do not differ between a filled and an empty password field after the box.
- Left from the end (inside the text): `unit-doc -1 1 1 1`. Not this path.
- Down at the end (Line): `unit-doc -1 1 0 1`. The line overlaps `D`: 0038's cut path, not this one.
- Notepad at the end of its text: `unit-doc 0 1 1 0`, `unit-at-doc-end 0 0`. `fit` keeps it: "blank", as before.

**From the code** (crates/cv-platform-win/src/focus/caret_text.rs, unchanged since 0047): `fit` gives `None` when `start_to_doc_end > 0` or `end_to_doc_start < 0`; `fit_to_document` turns `None` into `Outside`. `GetText` is not reached.

**Microsoft docs** (read 2026-12-25): [CompareEndpoints](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-compareendpoints) (negative: the caller's endpoint is earlier), [ExpandToEnclosingUnit](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-expandtoenclosingunit) (an unsupported unit becomes the next larger one, for `R` and `E` alike), [MoveEndpointByRange](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-moveendpointbyrange) (a start moved past the end takes the end along). windows 0.62.2 has every call; the file already makes each.

**Unverified:** why `R` starts later than `E` (0047 read Chromium's source and expected them equal; not read again); Ctrl+Right (Word) at the end of a web box, which was not pressed; XAML boxes, classic Edits, Word, the address bars, Settings search (none measured with these numbers).

## Options

1. **Same end as the unit at the field's end.** As 0047, but "blank" when `R` does not start before `E` and ends where `E` ends (start-start >= 0, end-end == 0). Fits the 16 keys measured and 0047's expected 0 0. 5 calls on this path only, no text fetched. A caret further away than the one unit after the field's end stays silent.
2. **`R` anywhere inside `E`** (start-start >= 0, end-end <= 0). Same calls. Wider than anything measured; nothing seen needs it.
3. **Any unit that starts after `D`'s end says "blank"** (0047's option 1). No new calls. A caret truly outside the element's text would say "blank" on every key.
4. **Check that no text lies between `D`'s end and `R`.** Fetches text that is never spoken, about 20 calls. **Changes Invariant 9.**
5. **Leave it silent.** ADR 0021 says "blank" there.

All are easy to back out: no setting, saved data or public API.

## Decision

Recommendation: **option 1**. It is 0047's design with the one compare the measurement corrected, and the narrowest rule that fits what was seen.

`fit_to_document` also takes the unit. When `fit` gives `None`:
- `start_to_doc_end <= 0` (so the unit ends before `D` starts): `Outside`, as now.
- Else build `E`: `D.Clone()`, `MoveEndpointByRange(START, E, END)`, `ExpandToEnclosingUnit(unit)`. Two compares, `R` to `E`: `CompareEndpoints(START, E, START)` and `CompareEndpoints(END, E, END)`.
- A pure `at_end_unit(start_to_start: i32, end_to_end: i32) -> bool` is `start_to_start >= 0 && end_to_end == 0`. It replaces 0047's `same_unit`, which is not written.
- True: return "nothing left" (`Ok(false)`), as for a unit that came out empty. `read` returns `""`, cv-core says "blank", the log says `spoken`. No guard, no `GetText`.
- False: `Outside`, as now.
- A timeout is `TimedOut` and marks the window hung; any other failure is `Failed`. As now.

Nothing else changes: a unit that overlaps `D` is still cut, guarded, then read. The probe needs no change.

**Passwords (Invariant 9).** No text is fetched and no element is asked anything on the new path. "Blank" is said for the focused field, which already said `IsPassword` false; the numbers were the same before a filled and before an empty password field, so "blank" tells nothing about the next field. The password field's own keys stop at `element_verdict`, before any of this.

**Tests** (pure, in caret_text.rs): `at_end_unit_same_unit` (0, 0: true); `at_end_unit_later_start_same_end` (1, 0: true); `at_end_unit_earlier_start` (-1, 0: false); `at_end_unit_other_end` ((1, 1), (0, 1), (1, -1), (0, -1): false). The existing `fit` tests stay.

**Verify**, speech and "Speak caret moves" on, `CV_FOCUS_LOG=1`, Brave and Edge:
- End, then Right, in a text input and in a textarea: "blank", log `spoken`.
- `abc` straight before a filled password field: End and Right say "blank", Down says the box's own text or nothing, never a bullet; the same with an empty password field; the password field's own keys give no caret read.
- Ctrl+Right at the end of a text input: note what the log says (not measured; `outside the field` there is not this ADR's failure).
- As before: Notepad (the end of the text says "blank"), the browser's address bar, Explorer's address bar, Settings search.
- Speech off, and `--no-default-features`.

**Stop condition after the build:** End or Right in the repro still logs `outside the field`. Raise this again; option 3 is next.

## Consequences
- The end of a web text box says "blank" again for End and Right; a caret more than one unit past the field stays silent.
- 5 more calls, only when the unit starts after the field's end.
- Rests on how Chromium answers today; if a browser update changes the numbers the bug comes back as silence, never as speech from another field.
- CLAUDE.md's focus thread line and Invariant 9 name ADR 0047 and 0048 once built.
- If accepted, 0047 needs "superseded in part by 0048" and 0038 "partly superseded by 0047 and 0048" on their Status lines, which are yours to change or ask for.
- Roadmap: no new item; the fix is B-019.
