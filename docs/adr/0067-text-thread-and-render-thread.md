# 0067: How the text thread and the render thread work together

Status: Accepted (auto: /flow:yolo, 2026-12-28)
Date: 2026-12-28
Item: 14.2b, 14.3 and 14.4 (Phase 14, M7)
Supersedes: in part 0063 ("Reading again", and which pixels the render thread keeps); in part 0065 ("Reading again"; its counts of further reads stay and are repeated here); in part 0061 ("a root marked hung after a timeout"; 0064's rule stands). Extends 0062.

## Context

- 0061 to 0065 say what is read and drawn, but not how the text thread learns the view, how it learns that the picture changed, or which frame a run is checked against.
- They disagree. 0063 reads again when runs were *dropped*, and says a blinking caret causes no reading. 0065 says when *the picture changed*. With a film or a moving advert in the view the picture is never still for 150 ms, so nothing would be read.
- 0061 marks a window hung after one timeout, 0064 after two reads in a row.
- `Frame` holds a size and pixels, not which monitor it shows. Every frame is a new `Arc<Frame>`, also when only the pointer moved.
- The magnification really drawn is not always `AppState.zoom`: a docked panel on a bigger monitor than the one it shows zooms more.
- Measured on 2026-12-28: comparing two frames takes 0.01 ms for a 10x view of 2560x1440, 0.2 ms for a 2x view, 0.5 ms for a 2x view of 4K, 2.2 ms for all of 4K.
- The pinned wgpu is 30. Its default limit for a texture's side is [8192](https://docs.rs/wgpu/30.0.1/wgpu/struct.Limits.html), exactly 0062's atlas.
- 0062's open question is answered: `CreateGlyphRunAnalysis` with grey antialiasing gives masks with 17 levels of grey from 16 to 640 px, 41 masks in 4 to 43 ms.

## Options

1. **A shared slot each way; the text thread compares frames itself.** The render thread writes down what it shows and takes scenes; it does nothing slow.
2. **Messages through the `EventHub`.** A view every 16 ms to every subscriber, and the picture is not in it.
3. **The render thread finds the changes and tells the text thread.** One comparison instead of two, but it would cover the whole area on every tick of the thread that must not be late.

## Decision

Recommendation: **option 1.**

**Shared**, cv-core `screen_text::TextShare`, made by app, one `Arc` for each thread. Locks are held only to copy.
- `view: Option<TextView { epoch, output, view: ScreenRect, scale: f32, target: ScreenPoint, caret: Option<ScreenRect> }>`, written by the render thread. `view` is the crop in screen pixels, rounded outwards; `scale` is the window's width divided by the crop's.
- `scene: Option<Arc<TextScene>>`, written by the text thread. `TextScene` gets `epoch` and `frame: Arc<Frame>`, the frame its runs were checked against.
- `Frame` gets `output: u32`, set by the capture thread.

**On and off.** Each tick with `AppState::redraw_wanted()` the render thread writes the view. Otherwise it writes `None` once, drops its scene and sends `text_layer` 0 **in that same tick**. `epoch` goes up each time the view comes back; a scene with another epoch is ignored, so a late read shows nothing. The atlas and the layer are made for the first scene and freed when the view is `None`. The checkbox, the hotkeys and the zoom need no wake of their own.

**Waking.** The text thread parks while the view is `None`; the render thread unparks it when a view comes back, and app at shutdown. With a view it wakes every 30 ms (`park_timeout`, which [may wake early](https://doc.rust-lang.org/std/thread/fn.park_timeout.html), so it looks at the clock).

**Changed and still.** On each wake, if the slot holds a new `Arc<Frame>` of the view's output, the thread compares it with the last one inside the view. The caret's rectangle is left out, if it is where it was. A difference is a *change*.

**When to read** (`ReadAgain`, cv-core, pure: times and facts in, yes or no out). This is the whole rule. A read is *due* when there is none yet, when the view is no longer inside the area last read, or when the picture changed since the last read began. It starts when
- the view was still for **150 ms**, or it has been changing for **1 s** without a pause (a film), and
- the *wait* since the last read began is over. It is **500 ms**; it doubles, up to **4 s**, each time a read that only a change asked for gives the runs that were there already; anything else sets it back to 500 ms.

While nothing changes: no run found, or no rectangles: again after 500 ms, at most 3 times. A run that failed the check: once more after 500 ms.

**Frames and the race.** The thread takes the newest frame before the read (A) and after it (B). A run whose pixels differ between A and B is left out, and that counts as a change. The others are checked against B, which goes into the scene. The render thread, in the tick:
1. A new scene of its epoch, output and frame size: compares every run with the frame it is about to draw.
2. A new frame, with a scene: the same.
3. A run that differs is dropped for good, in this tick. Another monitor's scene is not drawn.

**Keeping runs.** A new scene holds the new runs that passed, and the earlier ones that lie in the new area, have the same pixels in B, and overlap nothing the read gave, passed or not. So text does not blink when a read is cut short or shown in two parts.

**The caret.** Only a real caret counts (`Msaa`, `Uia`, `Gui`), never `FocusRect`, which is a whole control. A run that meets the caret's rectangle is not made by the text thread, and not drawn by the render thread while the caret is there.

**Zoom.** When `scale` differs from the scene's and has stood for 150 ms, the thread makes new masks from the runs it holds, with no read.

**Which programs.** The root window at the point has the class `Chrome_WidgetWin_1` **and** its program is `brave.exe`, `chrome.exe` or `msedge.exe`, in any case. Not our own process. Anything else is not asked at all; that class is also used by editors and chat programs, which 14.7 and 14.8 add. It need not be in front. The name is asked for once per window.

**Hung.** `IsHungAppWindow` first; then 0064's rule.

**Glyphs.** Needs `windows-core` 0.62 as a direct dependency of cv-platform-win, because `#[implement(IDWriteTextRenderer)]` names that crate; it is in Cargo.lock already. If [`TranslateColorGlyphRun`](https://learn.microsoft.com/en-us/windows/win32/api/dwrite_2/nf-dwrite_2-idwritefactory2-translatecolorglyphrun) gives anything but `DWRITE_E_NOCOLOR`, the text has colour letters: the run is left out. 0062's Direct2D fallback is not needed. The atlas is no larger than the device allows.

**Sizes.** The layer has the size of the window it is drawn in: the monitor, or the docked panel.

**End.** 0061's place in the shutdown order: after the caret thread. A flag and an unpark, then at most 1 s, like the hover thread. If UI Automation can't be had, the thread says so once and ends; the picture stays.

**Log.** `CV_TEXT_LOG=1` prints one `[text]` line per read: why it ran, counts, ms by step. Never text, never a font name.

**Tests.** cv-core: `ReadAgain` for each rule (still, film, doubling and its reset, 3 more, once more, view inside and outside the area, a blink), keeping runs, the program rule, `redraw_wanted`. cv-magnifier with the fake renderer: off writes `None` once and sends 0 in the same tick; a late scene of an old epoch; another output; a scene older than the frame loses only its changed runs; the caret's run hides and comes back; `scale` for a docked panel on a bigger monitor.

## Consequences

- Easier: the text thread needs neither `AppState` nor the `EventHub`; with the setting off it sleeps and the render thread does one test a tick.
- Harder: one more frame is held in memory (33 MB at 4K), and new frames cost up to 0.5 ms a tick at 2x on 4K.
- Text beside a film turns sharp after a second or so. The film's reads settle at one every 4 s.
- The 1 s, the doubling, 4 s and 30 ms are starting values; none was tried in a running magnifier. 14.4 records reads per minute on a page with a film.
