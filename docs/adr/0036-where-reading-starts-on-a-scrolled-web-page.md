# 0036: Where reading starts on a scrolled web page

Status: Accepted
Date: 2026-12-22
Item: 12.6
Supersedes: in part 0028 (the "Start, first that applies" list: one start point is added between 2, the pointer, and 3, `GetVisibleRanges`)

## Context

A web page has no caret. With the pointer outside it, R and the step keys (ADR 0029, same start) fall through to `GetVisibleRanges`, then to the document's start. On Wikipedia in Brave and Edge `GetVisibleRanges` gave nothing, after 137 to 193 ms (docs/prototypes/reading.md, point 3), so a page scrolled halfway is read from the top.

**Measured in the same runs:** `RangeFromPoint` on the same Wikipedia page gave a place in 1.7 to 2.1 ms. No run had a scrolled page.

**Chromium `main`, read 2026-12-22** (not checked against the installed Brave and Edge)
- [`GetVisibleRanges`](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_textprovider_win.cc) walks every line of the document and compares its bounds with the document's, which explains the time. Bounds come [only from inline text boxes](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/browser_accessibility.cc); without them every line is empty and nothing matches. Those boxes are loaded [when a Text pattern is first asked for](https://github.com/chromium/chromium/blob/main/ui/accessibility/platform/ax_platform_node_win.cc). That fits the small page, which gave none on some presses and 7 ranges on others. **Why Wikipedia never gave any is unverified.**
- `RangeFromPoint` hit-tests from the *root* frame, then takes the nearest leaf and nearest character. Without inline boxes it gives the leaf's start. The first answer is approximate and can be wrong where things overlap (`CachingAsyncHitTest`).
- The Document's rectangle is [the frame's viewport](https://github.com/chromium/chromium/blob/main/third_party/blink/renderer/modules/accessibility/ax_object.cc) (`view->Size()`), not the whole page. It is not clipped, so an iframe's can reach past the window.
- A Document that can scroll reports `VerticalScrollPercent`; -1 when it can't.

**Microsoft docs:** [`RangeFromPoint`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextpattern-rangefrompoint) gives the empty range nearest the point. The scroll percentage is [`VT_R8`, default 0](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-control-pattern-propids), so a plain read can't tell "at the top" from "not supported".

## Options

1. **Leave it.** No cost. Reading a scrolled page means pointing at it first, or hearing it from the top.
2. **`RangeFromPoint` at fixed points in the visible part of the page.** About 10 calls a point, usually one point. A guess on pages with large fixed headers. Easy to remove.
3. **Go through the paragraphs to the first with a rectangle on screen.** Exact, but at least 3 calls each. Wikipedia had 111 to 193 paragraphs or chunks, so several hundred calls near the end of an article, growing with the page. An off-screen paragraph gives no rectangle and so no direction, which rules out bisecting. A fixed header at the document's start is on screen and would win every time.

None changes saved data or a public API. None breaks an Invariant.

## Decision

Recommendation: **option 2**, as a new `StartAt::Page` in `START_ORDER`: Caret, Pointer, **Page**, Visible, Document. It goes before `GetVisibleRanges` because that is slow exactly where it fails; it stays as the fallback.

**When it applies.** Only if the holder's cached control type is Document. Then one `GetCurrentPropertyValueEx(UIA_ScrollVerticalScrollPercentPropertyId, ignoreDefaultValue = true)`:
- `VT_R8` above 0: scrolled, try the points.
- `VT_R8` equal to 0: at the top. The answer is the document's start, and `GetVisibleRanges` is not asked.
- Anything else (-1, not supported, a failure): no answer; Visible is next, as today.

**The visible box** (physical pixels): the holder's cached rectangle, clipped to `GetWindowRect` of the foreground window and to `rcMonitor` of `MonitorFromWindow(MONITOR_DEFAULTTONEAREST)`. Under 50 px either way: no answer. The magnifier's own view plays no part: with the pointer outside the page it shows something else.

**The points.** x is the middle of the box, away from side menus. y is, in this order, 15, 30, 45, 60, 75, 90 and then 5 percent down. 5 comes last because a fixed header is most likely there. No new point after `PAGE_START_MAX` = 150 ms.

**For each point**
1. `RangeFromPoint`, collapsed to its start.
2. It must lie inside `DocumentRange` (two `CompareEndpoints`). Outside it, or not comparable (another frame): next point.
3. A clone expanded to Line, then `GetBoundingRectangles`:
   - a rectangle whose vertical middle is inside the box, and that overlaps it sideways: **hit**, stop;
   - rectangles, but none like that: next point;
   - no rectangles: remember the first such place as a **weak** answer, next point.
4. After the last point: the weak answer if there is one, else none. A weak place is the leaf nearest the point, still closer than the top of the page.

A blank area needs no rule: the nearest text is taken, and step 3 checks it. A failed call ends that point; a timeout is `Failed { hung: true }`, as for the other start points.

**After that nothing changes.** `sentence_at` finds the sentence's start, which can be a line or two above the screen; whether the page then scrolls is ADR 0032. The first press in a new browser window is ADR 0035. Step keys use the same start; whether they move the view is ADR 0034.

**Notepad and Edit controls:** no change. Notepad always gave a caret, which comes first, and an Edit never reaches this.

**Password guard (Invariant 9):** the search reads places and rectangles, never text or names. `GetText` stays in `guarded_text_to`, and `Reader::find` has already refused a holder with a password field on the way.

**Shape.** Calls in `reading/read.rs` (`Reader::page_start`); pure parts in `reading/map.rs`: `visible_box(document, window, monitor) -> Option<ScreenRect>`, `page_points(box) -> [ScreenPoint; 7]`, `scrolled(Option<f64>) -> Scrolled { Yes, Top, Unknown }`, `on_screen(rects, box) -> OnScreen { Hit, Miss, NoRects }`.

**Log** (`CV_READ_LOG=1`): `[read] page start: scrolled 43%, point 2 of 7 (30%), hit, 6.1 ms`, or `weak`, `none`, `top`. Numbers only.

**Tests** (map.rs): `page_comes_after_the_pointer_and_before_visible`, `visible_box_is_clipped_to_window_and_monitor`, `small_or_empty_box_gives_none`, `points_are_in_order_with_the_top_one_last`, `points_lie_inside_the_box` (also with negative coordinates), `scroll_zero_is_top_and_minus_one_is_unknown`, `line_half_above_the_box_is_a_miss`, `no_rectangles_is_weak_not_a_hit`, `page_line_has_only_numbers`.

### Roadmap
One 12.6 sub-item:

> Reading starts at the visible part of a scrolled web page when there is no caret and the pointer is outside it: `StartAt::Page` (pending ADR 0036). First `read_probe` prints the scroll percentage, the box and every point's place, rectangles and ms (no text), for a Wikipedia article scrolled halfway, a page with a fixed header, one with a side menu, one that scrolls inside a panel, and an unscrolled page, in Brave and Edge, on the first press that finds the Document and again 3 s later.

**Stop condition**, raise this ADR again: on the scrolled Wikipedia article 3 s later, in either browser, the percentage isn't above 0, or no point is a hit, or the first hit isn't on the screen at that point; or the search takes over 150 ms.

Verify also covers: R and each step key on a scrolled page, the pointer inside the page (as before), Notepad, speech off, and `--no-default-features`.

## Consequences
- Easier: reading starts where the user has scrolled to, usually in about 10 ms instead of 140 to 190.
- Harder: a fifth start point, and a rule based on where headers usually are.
- Text in the top 15 percent is passed over on a scrolled page. Previous step goes back to it.
- A fixed header or banner taller than 15 percent is read first, and reading then goes on from the header's place in the document.
- A page that scrolls inside a panel (some web mail) reports no document scroll, so nothing improves there.
- Revisit after 12.7: the 15 percent, and pages that scroll inside a panel.
