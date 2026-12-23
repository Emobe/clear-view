# 0037: The range guard also searches around a single character

Status: Accepted
Date: 2026-12-23
Item: B-014 (docs/BUGS.md), built together with B-015
Supersedes: in part 0031 (Decision step 2, "No search: one character lies either inside a field ... or outside every field"; and `range_allowed` asking for a search only when there is a `body`)

## Context

ADR 0031's guard splits a range `R` into its last character (`last`) and the rest (`body`). It searches for password fields only under `body`'s enclosing element. When `R` is one character there is no `body`, so nothing is searched and only the elements around `last` are asked.

**The hole.** A range from the start of a one-character password field to the start of the text after it is one character long, but its two ends lie in different elements. Its enclosing element is their common parent, which is not a password field, so the range is allowed and `GetText` gives the bullet. That breaks Invariant 9.

**Where it is** (Chromium `main`, read 2026-12-23; not run, and Brave's exact source not read):
- The enclosing element is the [lowest common ancestor](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_textrangeprovider_win.cc) of the two ends.
- With a `body` the hole is closed. [`CreatePreviousCharacterPosition`](https://github.com/chromium/chromium/blob/main/ui/accessibility/ax_position.cc) steps back over the bullet to the start of the *field*, so `body` ends inside the field, its enclosing element holds the field, and the search finds it.
- So it is only ranges without a `body`. Known case: reading measures from a paragraph's start to the start point (`reading/read.rs` `offset_in`). The bullet is counted, not spoken.
- Two one-line text boxes side by side with nothing between them give such a range too, from the end of the first to one character into the second. ADR 0038 deals with it for caret speech.

**Who runs the guard:** the hover and reader threads, and caret speech if ADR 0038 is accepted. `hover_probe` and `read_probe` have their own copies of the Windows calls and share `range_guard/rules.rs`.

**Unverified:** what a search under a big element costs in Brave. ADR 0031 asked for the guard's ms on Wikipedia and none was recorded.

## Options

1. **Search under `last`'s enclosing element when there is no `body`.** One more call for a one-character range, 5 more for each field found. Exact: every field under the common parent is compared with `R`. For a letter the enclosing element is small. For a lone line break between two blocks it is their common parent, which can be most of the page.
2. **Search under `last`'s enclosing element always.** The same rule for every range, but a paragraph's line break makes that element the page, for every chunk. That is the cost ADR 0031 split the range to avoid.
3. **Ask the element at each end of `R`** (two empty ranges), and compare when one says password. 2 to 6 calls, never a search. It misses a range whose ends both lie outside the field, one at the end of the text before and one at the start of the text after. Nothing in Chromium's source rules that out for every caller, so it can't be shown to keep Invariant 9.
4. **Leave it.** Free. No case is known where the bullet is spoken, but one is fetched, and the next caller inherits the hole. **Breaks Invariant 9.**

All are easy to back out: no setting, saved data or public API changes.

## Decision

Recommendation: **option 1**.

In `range_guard.rs` `guard`:
1. Split as today. Walk up from `last` as today.
2. **No `body`:** if `last`'s chain is clean and it has an enclosing element, run `search` under that element, against `R`. A failed search leaves `searched` false, which refuses. A timeout is `Failed { hung: true }`, as today.
3. **With a `body`:** unchanged. The search is under `body`'s enclosing element only.
4. An empty `R` is handled like one character, as today: `last` = `R`, now with the search.

In `rules.rs`, `RangeFacts` keeps its fields. The rule becomes the same for both shapes:

`range_allowed` = `last.clean()` && (`body` is none or clean) && `searched` && !`too_many` && no `true` in `fields`.

The doc comments on `RangeFacts::searched` and `guard` say so. `RANGE_FIELDS_MAX` (16), `overlaps`, `chain_join` and the hover pick do not change: a field found this way goes into `Guard::fields` like any other. Both probes' own `guard` get the same branch.

**Tests** (pure, `rules.rs`):
- `clean_last_alone_allows` becomes: `last` clean, no `body`, searched, no fields: allowed.
- New: `last` clean, no `body`, not searched: refused. The same searched with one overlap: refused; with a field that does not overlap: allowed; with `too_many`: refused.
- All other tests stay as they are.

**Verify,** in Brave, speech on:
- `<p><input type=password maxlength=1 value="x">more</p>`: read, and step by sentence, with the pointer on "more". `CV_READ_LOG=1` shows a refusal and no length.
- A row of four one-character password boxes, by R, by all four step units and by mouse echo Word and Line: no bullet is spoken.
- Wikipedia and Notepad: read, stepped and hovered as before, nothing newly refused, blank lines and one-letter words included.

**Stop condition:** a one-character range takes over 30 ms (median) on Wikipedia, or any search times out. Then raise this ADR again with option 3.

## Consequences
- Easier: one rule for every range, and a caller no longer has to know that short ranges were guarded less.
- Harder: one more call for each one-character range. A lone line break on a big page searches a big element.
- Not covered: B-016 (whether a filled field can be told from an empty one).
- The fix updates CLAUDE.md where the hover thread's line describes the guard.
