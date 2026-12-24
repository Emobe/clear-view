# 0044: "Blank" at the end of a web text box

Status: Proposed
Date: 2026-12-24
Item: B-019 (docs/BUGS.md)
Supersedes: in part 0038 (step 3: a unit that lies outside the field's text is always `Outside` and silent)

## Context

ADR 0038 cuts the text at the caret to the focused element's `DocumentRange` before anything is read. Its stop condition is "a place where ADR 0021's cases spoke before is now silent". B-019 is that: in Brave and Edge, End then Right in `<input type="text" value="some text">` or a `<textarea>` says nothing where the build before B-015 said "blank". The log line is `[focus] caret ... : not spoken: outside the field`. Seen every time in both browsers (2026-12-24, simulated keys, judged from the log).

**From the code** (crates/cv-platform-win/src/focus/caret_text.rs; nothing was run for this ADR):
- `unit_range` copies the caret, collapses it and expands it to the key's unit. `fit_to_document` compares that unit with the document `D`, and `fit` gives `None` (`Outcome::Outside`) when the unit starts after `D` ends or ends before `D` starts.
- ADR 0038 expected the caret at the end of the text to give a unit that starts **exactly at** `D`'s end, which `fit` keeps and which then comes out empty, so "blank". Its own Context says why that does not hold in Chromium: `ExpandToEnclosingUnit` "crosses into the next node for a Character". The unit then starts in the next node, after `D`'s end, and `fit` calls it outside.
- Notepad, Explorer's address bar, the browser's address bar and `contenteditable` text still say "blank" (B-019's notes), so their unit starts at `D`'s end or inside it.
- Nothing of the unit is read on this path: `GetText` is only in `guarded_text`, which is not reached.

**Unverified:** which of `fit`'s two compares gave `None` in the browsers (the log does not say), and where the caret itself compares against `D` at the end of a web text box. This ADR assumes the caret is at or before `D`'s end there. Not run: Word, where a header or footnote may be outside `DocumentRange` (ADR 0038, Consequences).

No Microsoft or Chromium page was read for this ADR; it rests on the ones ADR 0038 read on 2026-12-23 (`DocumentRange`, `MoveEndpointByRange`, `CompareEndpoints`, and Chromium's `ExpandToEnclosingUnit`).

## Options

1. **Every `Outside` says "blank".** One line. But a caret that really is outside the element's text (a Word header, if that is how Word answers) would say "blank" on every arrow key, which is wrong and noisy.
2. **Ask where the caret is.** When the unit lies outside `D`, compare the caret itself with `D`: two more `CompareEndpoints`, on this path only. Caret inside `D` or at either end of it: the result is `""`, which cv-core speaks as "blank". Caret outside `D`: `Outside`, silent, as now.
3. **Leave it silent.** No code. End at the end of a web text box stays silent, which ADR 0021 and 0038 both call wrong.

All are easy to back out: no setting, saved data or public API.

## Decision

Recommendation: **option 2.**

- `fit_to_document` also takes the caret range. When `fit` gives `None`, it compares the caret's start with `D`'s start and with `D`'s end, and passes both to a new pure function `caret_in_field(caret_to_doc_start, caret_to_doc_end) -> bool`: true when the first is not negative and the second is not positive.
- True: `fit_to_document` returns "nothing left", as it does for a unit that came out empty. `read` returns `""` with no guard and no `GetText`. Logged as `spoken`, as "blank" is today.
- False: `Outcome::Outside`, nothing spoken, as today.
- A compare that times out is `TimedOut` and marks the window hung; any other failure is `Failed`. As today.
- Nothing else in ADR 0038 changes: a unit that overlaps `D` is still cut to it, then guarded, then read.

**Passwords (Invariant 9).** No text is fetched on the new path, and no element is asked anything. "Blank" is said for the focused field, which already said `IsPassword` false, and it is the same whether the field next to it is a filled password field, an empty one, or nothing. So it tells nothing about a value.

**Tests** (pure): `caret_in_field`: inside, at the start, at the end, before the start, after the end. The existing `fit` tests stay.

**Verify**, speech and "Speak caret moves" on, `CV_FOCUS_LOG=1`, in Brave and Edge:
- B-019's repro: End, then Right, in a text input and in a textarea: "blank", log `spoken`.
- ADR 0038's password cases again: `<input value="abc"><input type=password value="secret">` with nothing between them, End, Right and Down in the first box: "blank" or its own text, never a bullet; the same with an empty password field.
- ADR 0021's cases as before: Notepad, the browser's address bar, Explorer's address bar, Settings search.
- Speech off, and `--no-default-features`.

**Stop condition:** B-019's repro is still silent with `outside the field` in the log. Then the caret itself compares outside `D` there: raise this ADR again, with a `caret_probe` line that prints the compares first.

## Consequences
- The end of a web text box says "blank" again.
- A caret that is truly outside the element's text stays silent.
- Two more calls, only when the unit lies outside the field.
- If accepted, 0038 needs "partly superseded by 0044" on its Status line, which is yours to change or ask for.
- Roadmap: no new item; the fix is B-019.
