# 0069: Judge the text layer's speed at the monitor's own size

Status: Accepted (auto: /flow:yolo, 2026-12-28)
Date: 2026-12-28
Item: 14.3 (Phase 14, M7)
Supersedes: in part 0062 (the size at which "over 3 ms in all, stop and report" is judged). Everything else in 0062 stays, also the 3 ms.

## Context

- 0062 stops 14.3 when 100 runs cost over 3 ms in all at 3840x2160. 14.3 met that in one mode: Smooth edges with fringe removal, 2x, the view moving, the slowest test picture, RTX 3070.
- 4K, that mode: with text over 92.6% of the view 3.10 to 3.15 ms at first, 0.58 to 0.68 ms once the filter was left out under the text. With text over 3.9% of the view 2.91 to 3.45 ms, median 2.93, over 3 ms in 4 of 12 runs.
- The filter costs that, not the text: without any text the same mode took 2.89 to 3.42 ms, over 3 ms in 3 of the same 12 runs.
- Your decision in chat on 2026-12-28: 4K is for another time. A proper performance test is 5.5c, on hold.
- The monitors it runs on are 2560x1440 (the main one) and 1920x1200. Neither is 4K.
- Measured at 2560x1440 on 2026-12-28, the same bench and picture, five runs, all eight combinations of filter, sharpening and fringe removal, still and moving, 10x and 2x, much text and little:

| | Median | Highest run |
|---|---|---|
| Slowest row: Smooth edges, no fringes, 2x, text over 8.7%, moving | 1.33 ms | 1.34 ms |
| The same without text | 1.31 ms | 1.31 ms |
| The seven other combinations, with text | up to 1.13 ms | 1.14 ms |

- With `redraw_text` off a frame costs a little more than before 14.3, because the shader asks whether there is a layer. The pixels are the same (576 renders). At 4K up to 0.04 ms. At 2560x1440, five runs in turn with the build before, the mode that lost most: 0.016 ms (Bicubic, no fringes); the others from nothing to 0.013 ms.

## Options

1. **Judge at 2560x1440.** The limit guards what is used. 4K gets no guard until 5.5c.
2. **Keep 4K and make the filter faster first.** A new item for a monitor that is not in use.
3. **Count only what the text adds.** Would pass at 4K, but the limit would no longer say whether a frame is late.

## Decision

Recommendation: **option 1.**

- **The limit:** over 3 ms in all at **2560x1440**, 100 runs, any mode, still or moving, much text or little: stop and report.
- **The 3840x2160 rows** stay in the bench and are written down. They stop nothing. 4K speed belongs to 5.5c.
- The bench takes its size from `CV_BENCH_SIZE`, such as `2560x1440`.
- **Off:** up to 0.02 ms more a frame is accepted. "Exactly as before" in 0063 and PRODUCT.md means the same pixels, no reads, no layer and no thread at work; this cost is 0.1% of a 60 Hz frame. Avoiding it needs a second magnify pipeline, about 2 s more to compile. This reading is the agent's, not yours: say so if you want it otherwise.

**Tests.** None new. The numbers are in docs/prototypes/redrawn-text.md.

## Consequences

- Easier: 14.3 and 14.4 can go on.
- Harder: on a 4K monitor Smooth edges with fringe removal is at the limit, with or without redrawn text. 5.5c looks at it.
- Other graphics cards were not measured.
