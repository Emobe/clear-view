# 0047: "Blank" at the end of a web text box

Status: Accepted
Date: 2026-12-25
Item: B-019 (docs/BUGS.md)
Supersedes: in part 0038 (step 3: a unit that starts after the field's text ends is always `Outside` and silent)

## Context

ADR 0038 cuts the unit at the caret to the focused element's `DocumentRange` (`D`) before anything is read. In Brave and Edge, End or Right at the end of an `<input type="text">` or a `<textarea>` logs `not spoken: outside the field`, where the build before B-015 said "blank" (B-019; 18 of 18 keys on 2026-12-25). That is 0038's stop condition.

**From the code** (crates/cv-platform-win/src/focus/caret_text.rs): `unit_range` copies the caret, collapses it and expands it to the key's unit, `R`. `fit` gives `None` (`Outside`) when `R` starts after `D` ends or ends before `D` starts. 0038 expected `R` at the end of the text to start exactly at `D`'s end. `GetText` is not reached on this path.

**From Chromium `main`** (read 2026-12-25: [the text range](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_textrangeprovider_win.cc), [the text pattern](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_textprovider_win.cc); nothing was run):
- `ExpandToEnclosingUnit` for a Character sets the end to the next character across node boundaries, then normalises the range: the start becomes the next leaf position that has a character after it. At the end of a text box that leaf is in the next element, so `R` starts after `D` ends.
- `DocumentRange` runs from the first leaf position of the element to the end of its deepest last child.
- `GetSelection` gives the caret as the page's raw selection position, not normalised.
- `CompareEndpoints` compares the stored positions as they are, with no normalising.
- When nothing follows on the whole page, the Character unit is the last character instead. That is inside `D` and is not this bug.

**Tried and failed** (2026-12-24, a first ADR for this bug, deleted unmerged with its fix): say "blank" when `R` is outside `D` but the caret itself compares inside `D` or at its ends. The repro stayed silent 18 of 18, so the raw caret does not compare that way. Why is not known.

**Microsoft docs:** `DocumentRange`, `MoveEndpointByRange` and `CompareEndpoints` as ADR 0038 read them on 2026-12-23; not read again. windows 0.62.2 has all the calls used below; the file already makes each of them.

**Unverified:** which of `fit`'s two compares gives `None` in the browsers; that expanding from `D`'s end gives the same unit as expanding from the caret there; the XAML boxes, classic Edits and Word.

## Options

1. **Any unit that starts after `D`'s end says "blank".** No new calls. But a caret that really is outside the element's text (a Word header, if Word answers so) would say "blank" on every key.
2. **Compare with the unit at the field's end.** When `R` starts after `D`'s end, expand a copy of `D`'s end by the same unit and compare the two. Equal means the caret is at the end of the field: "blank". 5 more calls, on this path only. Does not depend on how the raw caret compares.
3. **Check that no text lies between `D`'s end and `R`.** Needs the guard and a `GetText` whose text is never spoken, so about 20 calls and a second place that fetches text. **Changes Invariant 9.**
4. **Leave it silent.** No code. ADR 0021 says "blank" there.

All are easy to back out: no setting, saved data or public API.

## Decision

Recommendation: **option 2**, measured before it is built.

**First, the probe** (dev only, its own commit). `caret_probe`'s `[key]` line gains, for the key's unit, numbers only (-1, 0, 1), no text:
`fit unit-doc <s-e> <e-s> <s-s> <e-e>  caret-doc <s-s> <s-e>  unit-at-doc-end <s-s> <e-e>`
The last pair compares `R` with `E` as built below. Run it for End and Right at the end of a text input, a textarea and a text input with a password field straight after it, in Brave and Edge, and at the end of the text in Notepad. **Stop** unless the browsers give `unit-doc <s-e>` 1 and `unit-at-doc-end` 0 0 in every case: then raise this ADR again with those numbers.

**Then the fix.** `fit_to_document` also takes the unit. When `fit` gives `None`:
- `start_to_doc_end <= 0` (the unit ends before `D` starts): `Outside`, as now.
- Else build `E`: `D.Clone()`, `MoveEndpointByRange(START, E, END)`, `ExpandToEnclosingUnit(unit)`. Two compares, `R` to `E`: start to start, end to end. A pure `same_unit(start_to_start, end_to_end) -> bool` is true when both are 0.
- True: return "nothing left", as for a unit that came out empty. `read` returns `""`, cv-core says "blank", the log says `spoken`. No guard, no `GetText`.
- False: `Outside`, as now.
- A timeout is `TimedOut` and marks the window hung; any other failure is `Failed`. As now.

Nothing else in 0038 changes: a unit that overlaps `D` is still cut, guarded, then read.

**Passwords (Invariant 9).** No text is fetched and no element is asked anything on the new path. "Blank" is said for the focused field, which already said `IsPassword` false, and is the same whether the next field is a filled password field, an empty one or anything else.

**Tests** (pure): `same_unit`: both 0; start differs; end differs; both differ. The existing `fit` tests stay.

**Verify**, speech and "Speak caret moves" on, `CV_FOCUS_LOG=1`, Brave and Edge:
- End, then Right, in a text input and in a textarea: "blank", log `spoken`.
- `<input value="abc"><input type=password value="secret">` with nothing between: End, Right and Down in the first box say "blank" or its own text, never a bullet; the same with an empty password field; the password field's own keys give no caret read.
- As before: Notepad (the end of the text says "blank"), the browser's address bar, Explorer's address bar, Settings search.
- Speech off, and `--no-default-features`.

**Stop condition after the build:** the repro still logs `outside the field`. Raise this ADR again; option 1 is next.

## Consequences
- The end of a web text box says "blank" again; a caret truly outside the field's text stays silent.
- 5 more calls, only when the unit starts after the field's end.
- The probe's numbers are kept in docs/prototypes/caret-sources.md.
- CLAUDE.md's focus thread line and Invariant 9 name ADR 0047 once it is built.
- If accepted, 0038 needs "partly superseded by 0047" on its Status line, which is yours to change or ask for.
- Roadmap: no new item; the fix is B-019.
- Numbers 0044 to 0046 were used by three ADRs deleted unmerged on 2026-12-25 and are not reused.
