# Reading a document through UI Automation (roadmap 12.2a, ADR 0028)

Run by Claude at your request on 2026-12-21 with `read_probe` (PR #141), driven by a script: own test files in Notepad, own pages and https://en.wikipedia.org/wiki/Screen_magnifier in Brave and Edge (new temporary profiles, `--app` windows), Explorer, Windows Terminal. The raw log (`probe-12.2a.txt`) stays out of git.

| Where | Element | Start points found | Paragraph and line | Guard | To the end, chunk by chunk |
|---|---|---|---|---|---|
| Notepad, short text | Document, writable | caret, visible, document | both right | allowed, 0 steps | 5 chunks, median 2.0 ms |
| Notepad, one paragraph of about 8,200 characters | the same | the same | both right | allowed | 8 chunks (8 lines each), median 3.8 ms |
| Notepad, 3,000 lines | the same | the same | both right | allowed | 3,000 chunks in 6.8 s, median 2.2 ms, max 12.3 ms |
| Brave and Edge, small page | Document, read-only | pointer, document; visible sometimes | both right | allowed, at most 2 steps | 7 chunks, median under 3 ms |
| Brave and Edge, a link focused | the Document, 1 up from the Hyperlink | the same | both right | allowed | the same |
| Brave and Edge, Wikipedia | Document, read-only | pointer, document; **no visible range** | both right | allowed, up to **11 steps** | Brave, from the top: 193 chunks in 1.2 s, median 5.8 ms, max 11.2 ms |
| Brave and Edge, password field | Edit, `IsPassword` yes | not asked | withheld, no length | not asked | not asked |
| Explorer address bar | Edit, writable | caret, visible, document | both the whole text (one line) | allowed | the caret was at the end: nothing left |
| Explorer file list, Windows Terminal | no Edit or Document: Nothing | | | | |

- Nothing was stuck, timed out or refused, and every walk reached the document's end.
- `MoveEndpointByUnit` by Character covered the same text as its UTF-16 length every time (parts and whole paragraphs, up to 657 units). No text outside the basic plane was tried.
- `Move` by one Paragraph or Line costs 0.1 to 0.3 ms.

ADR 0028's stop condition: **passes**. Notepad's Paragraph is a paragraph, Line works, and no ordinary Notepad or Brave paragraph was refused.

## For 12.2b and 12.2c

1. **The guard needs more than 8 steps.** With ADR 0024's limit of 8, 65 of the 193 Wikipedia chunks would have been refused; the most was 11. 32 was enough. ADR 0028 gives no number.
2. **The first press in a new browser window usually finds nothing**: 11 of 12 first presses gave a focused Pane and no Document; the next press, 0.6 to 3 s later, worked every time. ADR 0028 would say "Nothing to read here" there and has no retry.
3. **`GetVisibleRanges` can't be relied on in Brave and Edge**: none on Wikipedia (and 137 to 193 ms to say so), and sometimes none on a small page that was fully visible. A web page gives no caret either, so with the pointer outside the page reading starts at the top, also when the page is scrolled.
4. **8 lines end in the middle of a sentence** ("... says " / "Dr. Smith! ..."). A chunk's last sentence has to be joined with the next chunk, or it is spoken in two parts. ADR 0028 cuts at a sentence end only when 8 lines are still over the cap.
5. **Lines may skip text on web pages**: from the same place on Wikipedia, `Move` by Line took 66 steps to the end and by Paragraph 111. This matters for the Line by Line retry after a refusal. Not looked into.
6. The text before the start point is readable the same way (paragraph start to the point, guarded): 1.3 to 4.4 ms.

Not measured: a chunk still over the cap after 8 lines (never happened; unit tests only), a refused range, Word (not installed), an article in a normal browser window with tabs.

## A blank web page (B-021, 2026-12-25)

Run by Claude at the owner's request with `scripts/verify` (self-test all PASS, 0 `timed out` lines) and `read_probe`'s new `document` line; clear-view was not running. Debug build, Brave and Edge, a new process and profile for each page. Pages: `about:blank`, `scripts/verify/pages/b021-empty.html` (an empty `<body>`), `b021-late.html` (empty, then one paragraph added by script after 7 s). The read key was pressed 1.8 s or more after the window showed.

| Page state, focus on the Document | Presses | `CompareEndpoints` of the document range's own start and end | After it |
|---|---|---|---|
| Blank (`about:blank`, empty body, the late page before its text) | 20 (Brave 10, Edge 10) | fails with `0x80040201` (`UIA_E_ELEMENTNOTAVAILABLE`), 0.3 to 0.9 ms, every time | no caret, no visible range, scroll -1%; `Clone` of the range fails with the same code, which ends the block |
| The late page after its text came | 2 (one each) | -1 (not empty) | read normally: 42 units, guard allowed |

So ADR 0035's test for an empty document (the compare gives 0) never holds on a blank page in these browsers: the compare fails instead, without a timeout. The app's `is_empty` counts a failed compare as "not empty", `find` gives the document, and the next failing call (`Clone` at the document's start) is said as "Nothing to read here" at once. That is B-021's cause.

Also seen:
- With `about:blank` as the start page the focus is in the address bar (an Edit holding `about:blank`), not the page; the page takes a click.
- The focused element was still the Pane, with no Document, 2 to 3 s after the window showed and after a click in the page: Brave's late page (1 of 1) and Edge's `about:blank` (the first of 5 presses). The app waits for that case already (ADR 0035, `not ready (pane)`), but only for 2 s after the key.
- Not measured: the app itself on these pages (its log would not name the failing call), a page that is blank for under a second, Chrome, a blank frame inside a page, whether the failed compare also shows on a document that is gone for another reason (a tab being closed).
