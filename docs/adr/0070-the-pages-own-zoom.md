# 0070: Tell the browser's own zoom from the width of the longer texts

Status: Accepted (auto: /flow:yolo, 2026-12-28)
Date: 2026-12-28
Item: 14.4 (Phase 14, M7)
Supersedes: in part 0061 and 0062 (the only scale a run's size may be off by is the display's). The width limit of 15%, the check and everything else stay.

## Context

- 14.4 ran the text thread on real pages for the first time. With the browser's own zoom (Ctrl and +) at 125% or 150%, **no text was redrawn at all**: 0 of 6 and 0 of 12 texts on Wikipedia, 0 of 6 on GitHub.
- Brave reports the letter size before its zoom, as it does before the display scale. The app knows the display scale (`GetDpiForWindow`) and tries that; it knows nothing of the page's zoom. So every text was wider than drawn by more than the 15% that ADR 0062 allows.
- People with low vision use that zoom a lot, and set it per site or for all sites.

## Options

1. **One scale for the page, from its longer texts.** No call more. It relies on the browsers' fixed zoom levels.
2. **A scale for each text by itself.** Then any wrong word could be stretched to fit its place, and the width would no longer keep it out.
3. **Ask the browser.** No property for it was found in UI Automation.
4. **Leave it, and say that it works at 100% only.**

## Decision

Recommendation: **option 1.**

- **What is asked:** of the texts just read, at most the 9 longest with 8 characters or more. In the trials (ADR 0065) no wrong text of that length passed; nearly all that did had 1 or 3 characters.
- **The rule** (`screen_text::page_scale`, pure): how much wider each is than drawn at the reported size. The middle value counts when more than half lie within 4% of it, and when it lies within 4% of one of the browsers' levels (25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500%) times the display scale. Then that level times the display scale is the page's scale.
- **When they do not say:** the page's last scale, until the view goes or the monitor changes; with none, the display scale, as before.
- Every text is then drawn, fitted and checked as before, with that one scale.

**Tests.** cv-core: each level at 100% and 150% display scale; one text that is off; half of them off; between two levels; nothing to go by. The thread's loop: short texts say nothing, long ones do, and the scale is kept.

## Consequences

- Easier: on the pages above, 6 of 6 texts at 125% and 2 of 6 at 150% (Wikipedia), 3 of 6 at 150% (GitHub). A local page of light text on black in four fonts: 8 of 8 at 100%, 150% and 200%.
- The texts still refused at 150% on Wikipedia are long lines of its donation banner, whose letter size is not a whole or half point. That is not new: see docs/prototypes/redrawn-text.md "The text thread".
- Harder: on a page that zooms by itself to a size between two levels (pinching, or a page's own scaling), nothing is redrawn, as before.
- The wrong-text test of ADR 0065 was not run again with a zoomed page. The width limit and the check are the same ones, so I expect the same result; that is a guess, not a measurement.
