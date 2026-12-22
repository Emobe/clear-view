# 0024: Mouse echo checks the range for password fields

Status: Accepted; partly superseded by 0031 (Decision step 3, the range's children; the `children` and `too_many` facts and the rule on them in step 4; the children in step 5's pick order: the guard now searches the enclosing element for password fields that overlap the range). Everything else here stands.
Date: 2026-12-21
Item: B-003 (docs/BUGS.md)
Supersedes: in part 0022 (read step 4: "`value_allowed` passes on both it and the element under the point" as the whole check) and 0023's "0022 step 4 is unchanged"

## Context

B-003 (blocks): in Brave, over `<label>PIN <input type="password" value="secret"></label>`, one rest gave `[hover] text (word)` and spoke 6 characters. `hover_probe` at the same point gives Edit "PIN", `IsPassword` yes, and shows the range's text as "••••••". In the hover thread `ElementFromPointBuildCache` returned the page Document (`IsPassword` false, Text pattern), so `map::text_allowed(point, holder)` passed and `RangeFromPoint` gave the word inside the password Edit. Nothing checks the elements the range covers. Invariant 9 is broken. Brave masked the text; another provider may not, and length alone is still a password read.

Code today (crates/cv-platform-win/src/hover/read.rs): `find_holder` walks up to `HOVER_WALK` = 8 control-view parents to the Text element; `text_at` does `RangeFromPoint`, `Clone`, collapse, `ExpandToEnclosingUnit`, `GetBoundingRectangles`, hit test, `GetText`. The cache request holds Name, ControlType, ProcessId, IsPassword, RuntimeId and the Text pattern.

Microsoft docs (read 2026-12-21):
- [`ITextRangeProvider::GetEnclosingElement`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nf-uiautomationcore-itextrangeprovider-getenclosingelement): "the innermost element that encloses the specified text range"; a word inside one table cell gives the cell, a range over two cells gives the table; with no enclosing element, the Text provider itself.
- [`ITextRangeProvider::GetChildren`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nf-uiautomationcore-itextrangeprovider-getchildren): elements "contained (either partially or completely) within the specified text range, and are child elements of the enclosing element". A word in one cell or a degenerate range: none. So children are one level deep only; a password Edit inside a child is not listed.
- [`IUIAutomationTextRange3::GetEnclosingElementBuildCache`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange3-getenclosingelementbuildcache) and [`GetChildrenBuildCache`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange3-getchildrenbuildcache): the same with a cache request, "in a single cross-process call"; Windows 10 1703+. The tester runs Windows 11 (PRODUCT.md). windows 0.62.2 has both, and `IUIAutomationTextRange::GetChildren`.
- **Unverified**: whether casting Notepad's and Brave's ranges to `IUIAutomationTextRange3` succeeds (no doc says it is implemented client-side for every provider); what Brave gives as the enclosing element of a word; the cost of `FindFirstBuildCache` over Descendants in Brave.

## Options

1. **E1, enclosing chain only.** One `GetEnclosingElementBuildCache`; it and its control-view parents up to the Text element must say `IsPassword` false. About 1 to 3 calls. Fixes the Word repro, but a Line "PIN ••••••" encloses in the label or Document, so Line mode still reads the field. **Breaks Invariant 9**; listed only as the base of 2.
2. **E2, chain plus the range's children, searched in depth.** E1, then `GetChildrenBuildCache`; each child must say false and hold no descendant with `IsPassword` true (`FindFirstBuildCache`, Descendants). Word in one text run: 2 calls; Line: 2 plus one per child (capped). Covers Line and words that cross an element edge. Over-blocks a line whose child also holds a password field elsewhere (counts as "can't tell").
3. **Search the whole Text element.** `FindFirstBuildCache(Descendants, IsPassword true)` on the Document every rest, then `RangeFromChild` and an endpoint compare. Exact, but a walk of the whole page per rest: on a big page it may pass the 500 ms timeout and mark Brave hung. Unbounded cost.
4. **Text only from flat controls.** Read text only when the enclosing element is the Text element and the range has no children. 2 calls, simplest, but every Brave page word falls to element mode (11.4b's Verify 2 regresses).

## Decision

Recommendation: **option 2**. New steps between the hit test and `GetText` in `text_at`; nothing is fetched from a range that fails them.

1. Cast the expanded range to `IUIAutomationTextRange3`. Fails: refused.
2. `GetEnclosingElementBuildCache(request)`. Then the **chain**: from the enclosing element, up to `HOVER_WALK` `GetParentElementBuildCache` steps, until an element's cached RuntimeId equals the holder's (reached; the holder is not in the chain) or equals one on `find_holder`'s path (reached; that element and the rest of the path up to the holder join the chain with their cached `IsPassword`, no more calls). `find_holder` records its path: element under the point first, holder excluded, `(runtime id, IsPassword, element)` each. Not reached, the root reached, or a RuntimeId unreadable: refused.
3. `GetChildrenBuildCache(request)`. More than `RANGE_CHILDREN_MAX` = 16: refused. For each child, then each `FindFirstBuildCache(TreeScope_Descendants, password_condition, request)` (condition `IsPassword == true`, made once in `Reader::new`). A found element is recorded.
4. **Allowed** only when every chain element and every child says `Some(false)`, nothing was found, and the walk reached. Pure: `map::range_allowed(&RangeFacts) -> bool` with `RangeFacts { chain: Vec<Option<bool>>, reached: bool, children: Vec<Option<bool>>, too_many: bool, found_inside: bool }`.
5. **Refused**: no text; go to step 5 of 0022 with the element chosen by `map::refusal_pick`: the first, in this order, whose cached BoundingRectangle contains the point: chain elements not saying false, outermost first; children not saying false; found elements. None: the element under the point, as today. Add `UIA_BoundingRectanglePropertyId` to the request. Outcome `element` or `none` as today. In the repro this says "PIN, password edit" though the element under the point was the Document.
6. **Errors**: a timeout marks the root hung; any other failure is outcome `error`, nothing published (0022, unchanged). `map::text_allowed` stays as the first check.

`hover_probe` makes the same checks and prints a `guard` line per rest: enclosing control type and `IsPassword`, chain values and reached, child count and values, found yes/no, allowed/refused, ms. It shows text only when allowed.

**Tests** (map.rs): `range_allowed`: all false and reached allows; any `Some(true)` or `None` in chain or children refuses; not reached, `too_many` or `found_inside` refuses; empty chain and no children with reached allows (Notepad). `refusal_pick`: outermost chain element containing the point wins; a child before a found element; none containing the point gives the element under the point. A chain-join test: path index found gives the path's tail.

**Stop condition** for the fix's Verify: if the cast in step 1 fails in Notepad or Brave, or ordinary Brave paragraph words are refused, stop and raise this ADR again.

## Consequences
- Easier: one rule covers Word, Line and words across element edges, at any nesting depth below a range child.
- Harder: 2 more calls per text rest (about 2 to 18 in Line mode); some lines near a password field fall to element mode.
- CLAUDE.md's hover thread line and Invariant 9's check note should name the range check when the fix lands.
- Revisit the cap and the cost after the B-003 Verify run measures `guard` ms in Brave.
