# 0031: The range guard searches the enclosing element for password fields

Status: Proposed
Date: 2026-12-22
Item: B-013 (docs/BUGS.md)
Supersedes: in part 0024 (Decision step 3, the range's children; step 4's `children` and `too_many` facts and its rule on them; the children in step 5's pick order) and 0028's `READ_CHILDREN_MAX` = 64

## Context

B-013 (blocks): in Brave, `<p>Before the field.</p><p><input type=password></p>` read or stepped by paragraph gives the field's bullets, one per character. The length gets out, which breaks Invariant 9 and PRODUCT's "no length".

**Seen in the 12.3b run:** for the field's text plus the line break after it, the enclosing element is the page Document and the range has no children, so ADR 0024's guard has nothing to refuse. Without the line break the enclosing element is the password Edit, and the range is refused.

**Why** (Chromium `main`, read 2026-12-22; Brave 159 and Edge 159 are installed, their exact source was not read):
- The end of such a range lies at the start of the *next* paragraph, and the enclosing element is the [lowest common ancestor](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_textrangeprovider_win.cc) of both ends.
- `GetChildren` gives [only direct children](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/browser_accessibility_win.cc) whose role is in [`IsUIAEmbeddedObject`](https://github.com/chromium/chromium/blob/main/ui/accessibility/ax_role_properties.cc): links, images, lists, tables, text fields. Paragraphs, labels and plain containers are not in that list.

So the hole is wider than B-013. **Any password field inside an unlisted container is invisible to the guard**, also when it isn't first in the range: `<p>PIN <input type=password></p>` by paragraph, or `<label>PIN <input></label>` with more text on the line (expected from the source, not tried). Checking only the range's first character, B-013's suggested fix, would miss both.

**Code.** Two copies of the guard: `hover/read.rs` `guard` (walk 8, 16 children) and `reading/read.rs` `Reader::guard` (32, 64). Both end in `hover::map::range_allowed`. Reading guards every chunk, and the short ranges it uses to find its place.

**Microsoft docs** (read 2026-12-22)
- [`FindAllBuildCache`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationelement-findallbuildcache): NULL when nothing matches.
- [`RangeFromChild`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextpattern-rangefromchild): the range enclosing a child, empty when it has no text. Deeper descendants are not mentioned; Chromium's source accepts any descendant.
- [`CompareEndpoints`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-compareendpoints): negative when the caller's endpoint is earlier.
- windows 0.62.2 has all of them.

**Unverified:** the cost of a search under a big element in Brave; whether `MoveEndpointByUnit(End, Character, -1)` always steps back over exactly the line break (12.2a found Characters and text length equal, going forward).

## Options

1. **Check the range's first character** (also each line's, or the end). 2 or 3 more calls. Fixes B-013's page only: a field after other text is still read. **Breaks Invariant 9.**
2. **Search the enclosing element, then compare places.** Find every password field under the enclosing element and refuse if one overlaps the range. Exact, and doesn't depend on what `GetChildren` lists. 2 to 4 more calls for an ordinary paragraph. A range directly in a big container (bare text and `<br>` in the page body) searches that whole container.
3. **Walk the siblings between the range's two ends** and search under each. Cost follows the range, not the page. About 10 calls a chunk, and it depends on tree order matching text order and on text having elements of its own, which Notepad's doesn't. More rules, more ways to refuse ordinary text.
4. **Refuse text that is only bullets**, after `GetText`. One line of code, but the text is fetched first, other mask characters pass, and "PIN ••••" passes. **Breaks Invariant 9.**

All four are easy to back out: no saved data, setting or public API changes.

## Decision

Recommendation: **option 2**, for reading, stepping and mouse echo alike. Steps 1 and 2 of ADR 0024 stay (cast to `IUIAutomationTextRange3`, enclosing element, chain up to the Text element), with each thread's own walk limit. Its step 3 is replaced.

For a range `R`:

1. **Split.** `body` = clone of `R` with its end moved by one Character back. `last` = clone of `R` with its start put at `body`'s end. If the move gives 0, or `body` is empty or inverted (its end is not after its start), there is no `body` and `last` = `R`. This keeps the line break from widening the search to the whole page. An empty `R` is handled as `last` = `R`.
2. **`last`**: enclosing element and chain, as in ADR 0024 step 2. No search: one character lies either inside a field, whose Edit is then in the chain, or outside every field.
3. **`body`**: enclosing element `E` and chain, the same way. If that chain has already refused, stop: the search is skipped.
4. **Search**: `E.FindAllBuildCache(TreeScope_Descendants, password_condition, request)`. NULL or empty: no fields. More than `RANGE_FIELDS_MAX` = 16: refused.
5. **Compare**: for each field, `RangeFromChild(field)` on the holder's Text pattern, then three `CompareEndpoints` against the **whole** `R`: `a` = field start to `R` end, `b` = field end to `R` start, `c` = field start to `R` start. It overlaps when `a < 0 && (b > 0 || c >= 0)`. Stop at the first overlap. A field that only touches `R` at either end does not overlap; an empty field at the start of `R` or inside it does.
6. **Can't tell is a password.** A failed `RangeFromChild` or compare counts as an overlap. A failed split, search or walk refuses. A timeout is still `Failed { hung: true }`, handled as today by both threads.

`GetChildren` is no longer called, and `RANGE_CHILDREN_MAX` and `READ_CHILDREN_MAX` go. A range next to a field in the same container is now allowed when it doesn't touch it, so ordinary text beside a login box is read.

**Shape.** One guard for both threads, in a new `crates/cv-platform-win/src/range_guard.rs`, only with what the two need: `guard(uia parts, pattern, range, holder id, walk limit, path)`, returning the facts plus the elements for the hover pick. Reading passes an empty path. Pure parts, with tests, beside it:
- `RangeFacts { last: Chain, body: Option<Chain>, fields: Vec<bool>, too_many: bool, searched: bool }`; `Chain { passwords: Vec<Option<bool>>, reached: bool }`; `fields` holds one overlap answer per field compared.
- `range_allowed(&RangeFacts)`: `last` reached with every value `Some(false)`; and, when there is a `body`, the same for it, `searched`, not `too_many`, no `true` in `fields`. The default refuses.
- `overlaps(a, b, c) -> bool`.

**Hover's pick** (ADR 0024 step 5): chain elements not saying false, outermost first, `body`'s before `last`'s; then overlapping fields whose rectangle holds the point. Otherwise unchanged.

**Logs and probes.** `[read]` chunk lines print `N steps, N fields` in place of children: counts only, and `REFUSED` still gives no length. `read_probe` and `hover_probe` get the same rule and print the search's ms.

**Tests** (pure): `range_allowed`: default refuses; `last` alone, clean, allows; a password or unknown in either chain refuses; not reached refuses; a `body` not searched, `too_many`, or one overlap refuses; fields that don't overlap allow; Notepad's shape (empty chains, reached, searched, no fields) allows. `overlaps`: field before, after, touching at each end, inside, around, crossing each end, empty at the start, inside and at the end. The existing chain-join and pick tests are kept and adapted.

**Verify** for the fix, in Brave and Edge, with R, steps by all four units, and mouse echo Word and Line:
- B-013's page; `<p>PIN <input></p>`; a label with text after it; a field inside `<b>`, a table cell and a form; a one-character password; an empty field; a field last on the page.
- None may log a length or speak bullets. The text before and after is still read.
- Notepad and Wikipedia are read as before, with nothing newly refused. Speech off, and `--no-default-features`.

**Stop condition:** ordinary Notepad or Brave paragraphs are refused; or the guard's median on Wikipedia passes 30 ms, or any chunk times out. Then raise this ADR again, with option 3 as the next candidate.

## Consequences
- Easier: one guard, one rule, and it no longer rests on which children an app chooses to list.
- Harder: about 2 more calls for each range in Notepad and more on web pages, 5 for each field found. Reading guards several ranges per sentence step, so steps slow down the most.
- A page of bare text in one huge container is searched whole for every chunk. If that passes 500 ms, reading says "Program not responding": safe, but it stops.
- A field that hides its text by styling and doesn't say `IsPassword` is still read. No guard on `IsPassword` can see it.
- Not covered: caret speech (`focus/caret_text.rs`) checks only the focused element. A password field inside an editable web document, on the caret's line, was not looked at. It needs its own bug entry if a test shows it.
- The fix updates CLAUDE.md (hover and reader thread lines, Invariant 9's function names).
