# 0050: A blank web page is a document that cannot be compared

Status: Accepted (approved with the fix for B-021, 2026-12-25)
Date: 2026-12-25
Item: B-021 (docs/BUGS.md)
Supersedes: in part 0035 (under "When it waits", the test for an empty document: "`CompareEndpoints` of its start and end is 0"). Everything else there stands.

## Context

ADR 0035 waits up to 2 s for a browser page that is not ready. One of its two cases is a Document whose `DocumentRange` is empty, told by `CompareEndpoints` of the range's start and end giving 0. 12.6a was built before that was measured.

B-021: on `about:blank` with the focus in the page, the read key says "Nothing to read here" at once, and no wait starts.

Measured on 2026-12-25 with `read_probe`'s `document` line (docs/prototypes/reading.md "A blank web page"; Brave and Edge, a new process each, clear-view not running):
- A blank page (`about:blank`, an empty `<body>`, a page before a script adds its text), focus on the Document: the compare fails with `0x80040201` (`UIA_E_ELEMENTNOTAVAILABLE`) in 0.3 to 0.9 ms, 20 of 20 presses. It never gives 0.
- `Clone` of that range fails with the same code.
- After the script added a paragraph, the compare gave -1 and the page was read, 2 of 2.

**Code.** `is_empty` (reading/read.rs) gives "not empty" for a compare that fails without timing out. So `find` gives the document as a `Holder`, `Reader::start` fails at the first `Clone`, and `start_in` says `ReadNote::Nothing`.

**Not measured:** the app itself on these pages, a page blank for under a second, Chrome, a blank frame inside a page, and whether a document that is gone for another reason (a tab being closed) gives the same error.

## Options

1. **A compare that fails with `UIA_E_ELEMENTNOTAVAILABLE` also counts as empty.** The one code that was measured. One more case in one rule; no new call, no text.
2. **Any failure of the compare that is not a timeout counts as empty.** Needs no error code. Waits 2 s in cases nobody has measured.
3. **Leave it and close B-021.** A page that stays blank gets the right answer at once. A page that is blank for a moment is not waited for, which is what ADR 0035 set out to do.

None breaks an Invariant or PRODUCT.md. No saved data in any of them.

## Decision

**Option 1.**

In a window of class `Chrome_WidgetWin_1`, the Document found is empty when `CompareEndpoints` of its `DocumentRange`'s start and end
- gives 0, or
- fails with `UIA_E_ELEMENTNOTAVAILABLE` without timing out.

Any other failure of that compare that is not a timeout is "not empty", as before. A timeout is "Program not responding", as before. An empty Edit is never "not ready", as before.

The rule is a pure function in reading/map.rs, `document_empty(Compared)`, with `Compared` one of `Order(i32)`, `NotAvailable`, `Failed`. `is_empty` in reading/read.rs makes the call and keeps the error's code only long enough to pick one of the three.

**The owner's reading 1 of ADR 0035** (a call that fails without timing out during the wait ends it with "Nothing to read here") stands for every call but this one: this compare failing with this code keeps the wait going.

**Unchanged from ADR 0035:** `READ_RETRY_EVERY`, `READ_RETRY_FOR`, what ends the wait, that nothing is said while it waits, and the log lines (`[read] not ready (empty document)` covers both ways of being empty). Steps use the same `find`, so a step key on a blank page waits too.

**Password rule (Invariant 9).** Unchanged: every try starts from the focused element and runs `path_allowed` before the pattern is asked for anything, this compare included. No text is fetched to tell a blank page.

### Tests
In reading/map.rs:
- `a_document_that_compares_0_is_empty`
- `a_document_that_is_not_available_is_empty`
- `a_document_whose_compare_fails_otherwise_is_not_empty`
- `a_document_with_text_is_not_empty`

## Consequences

- A page that is blank for a moment is waited for, and read when its text comes, with one key press.
- A page that stays blank takes 2 s to say "Nothing to read here", as ADR 0035 already accepted. Ctrl, a key or another window ends the wait.
- A Document that is not available for another reason may also be waited for, silently, for up to 2 s, then "Nothing to read here". Not measured.
- If a browser changes what a blank page answers, the wait stops starting again and the answer comes at once, as in B-021: `read_probe`'s `document` line shows it.
- Revisit with ADR 0035's 2 s once the log gives real times.
