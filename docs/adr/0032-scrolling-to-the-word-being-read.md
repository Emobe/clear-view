# 0032: Scrolling to the word being read

Status: Proposed
Date: 2026-12-22
Item: 12.4b
Supersedes: in part 0030 ("No rectangle: one `ScrollIntoView(false)` per sentence, then read again"). Its limit of one scroll per sentence stays; what is scrolled, and how, changes.

## Context

While reading, the view follows the rectangle of the spoken word. A word outside the app's viewport has none, so the reader thread scrolls the app. Nothing is built yet.

**Microsoft docs** (read 2026-12-22)
- [`IUIAutomationTextRange::ScrollIntoView`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-scrollintoview): TRUE puts the range flush with the top of the viewport, FALSE with the bottom. So ADR 0030's `false` leaves the next line hidden with the sentence's one scroll already used: **every wrapped line after it is not followed**.
- [`IUIAutomationScrollItemPattern::ScrollIntoView`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationscrollitempattern-scrollintoview): scrolls the container until the element is in its viewport. In `windows` 0.62.2, feature already on.

**Chromium source** (`main`, read 2026-12-22; not run, and Brave's own version not read)
- [Range `ScrollIntoView`](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/ui/accessibility/platform/ax_platform_node_textrangeprovider_win.cc) asks the renderer to move the *lowest common ancestor* of the range's two ends.
  - A word on one line: both ends are in one inline text box. That object has [no DOM node](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/third_party/blink/renderer/modules/accessibility/ax_object-inl.h), and [the scroll needs one](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/third_party/blink/renderer/modules/accessibility/ax_object.cc) (`GetLayoutObjectForNativeScrollAction`). So **nothing scrolls, and the call still returns `S_OK`**, with TRUE or FALSE.
  - The rest of the sentence over several lines: the ancestor is the whole paragraph text, placed by the range's height alone. TRUE is right only if the range ends the paragraph, FALSE only if it starts it. Otherwise the word can end up off screen.
- [Element `ScrollIntoView`](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/ui/accessibility/platform/ax_platform_node_win.cc): every element has the ScrollItem pattern. It centres the element, and does nothing if it is already fully visible.
- Both only send a request to the renderer. The rectangle changes later.

**Unverified:** what Notepad does with either call, whether its scroll is finished when the call returns, and Word.

## Options

1. **The word's range, `ScrollIntoView(true)`.** One changed word against ADR 0030. By the docs right for Notepad; by the source it does nothing in Brave, Edge and Chrome for most words.
2. **The element around the word where there is one, else the word's range.** Works by the source in browsers and by the docs in Notepad. One or two more calls, only when scrolling. A paragraph taller than the window is centred, so its first and last lines can stay hidden.
3. **Page down with the document's Scroll pattern.** Doesn't depend on paragraph size. Can't tell whether the word is above or below, takes several scrolls to a far word, misses text in an inner scroll area, and Notepad's support is unknown.
4. **Never scroll.** Nothing changes in the app, but following ends at the bottom of the first screen.

All are easy to back out: no saved data, setting or public API. None breaks an Invariant: every call is on the reader thread, and none reads text.

## Decision

Recommendation: **option 2.**

When the word's `GetBoundingRectangles` is empty and this sentence has not scrolled yet:

1. Set the sentence's `scrolled` flag, whatever happens next. Only a new sentence clears it (a resume makes one).
2. Get the word range's enclosing element (`IUIAutomationTextRange3::GetEnclosingElementBuildCache`, the reader's cache request) and its runtime id.
3. If the id was read and is **not** the document's, and the element gives `IUIAutomationScrollItemPattern`: call its `ScrollIntoView()`.
4. Otherwise, or if step 2 or 3 fails without a timeout: `range.ScrollIntoView(true)` on the **word's** range, never the rest of the sentence.
5. Read the word's rectangle once more. Found: publish it. Empty: publish nothing.

**No wait, sleep or retry.** In a browser the second read is expected to be empty still; the view holds, and the next word gives a rectangle. A one-word sentence is caught up by the next one.

**Cases**
- **Taller than the window** (sentence or paragraph): one scroll, and only the visible part is followed. The view holds for the rest. No second scroll.
- **Docked panel over the top of the window:** no special case. The probe run for 11.4b got word rectangles under the panel, and the panel shows that text magnified.
- **The user scrolls away:** the next hidden word scrolls back, at most once per sentence. To look elsewhere, pause, or turn following off.
- **The call does nothing:** seen only as no rectangle. Reading goes on, and the next sentence tries once more.
- **The call fails:** the same, with a log line.
- **Timeout, in any of these calls:** no more word lookups or scrolling for this sentence. Reading goes on; the next chunk read says "Program not responding" if the app still hangs.
- **No scrolling at all** when the magnifier is off, following (and later the highlight) is off, reading is paused (a step key's own unit excepted, ADR 0034), or another window is in front.

A scroll can move the app's caret on screen: ADR 0033. If step keys move the view (ADR 0034), they use this rule, and the limit counts for each sentence inside the step's unit, so a long paragraph can scroll more than once.

**Shape** (cv-platform-win `reading/`): in map.rs, `ScrollBy::{Element, Range}` and `scroll_by(encloses_only_part: bool, has_item: bool) -> ScrollBy`, which gives `Element` only when both are true, and `may_scroll(has_rect: bool, scrolled: bool) -> bool`. The calls are in read.rs.

**Log** (`CV_READ_LOG=1`): `[read] session 3 sentence 7 scroll by element: ok, no rectangle yet, 4.1 ms`. `range` instead of `element`, `failed` or `timed out` instead of `ok`. Never text.

**Tests** (map.rs): `element_is_scrolled_when_it_is_not_the_document`, `document_or_no_item_pattern_scrolls_the_range`, `one_scroll_per_sentence`, `no_scroll_with_a_rectangle`, `scroll_line_has_no_text`.

**First check in 12.4b, before the rest is built on it:** in Notepad and on a Brave page, read past the bottom of the window. If the page doesn't scroll in either, stop and raise this ADR again.

**Verify:** at 10x in Notepad and Brave, read past the bottom, with sentences that wrap over three lines, a heading, a list and a link. The page moves at most once per sentence, and the view is back on the voice by the next word or two, also on wrapped lines. Then scroll away with the wheel: it comes back once per sentence.

## Consequences
- Easier: one scroll shows the whole paragraph, so wrapped lines are followed and a page moves less often.
- Harder: two ways to scroll, chosen by what the app offers, so each new app (12.6) needs the check.
- In browsers the view lags by a word at each scroll, and a page with smooth scrolling can give one wrong rectangle on the way.
- Revisit if paragraphs taller than the window are common for the tester, for example with a large browser zoom: option 3 as a second step.
