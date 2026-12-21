# 0030: Following and highlighting the spoken word

Status: Accepted
Date: 2026-12-21
Item: 12.1 (builds 12.4 and 12.5)
Supersedes: none (extends 0004, 0010 and 0013)

## Context

12.4 moves the view with the word being spoken, fullscreen and docked. 12.5 marks that word, with colour and shape settings. ADR 0028's reader thread holds the text ranges; the speech thread knows the engine's progress; the render thread draws and may make no UIA call.

**Code.** Neither engine reports words today. SAPI asks only for `SPEI_END_INPUT_STREAM`. OneCore is read as WAV bytes and its metadata is dropped; `wasapi::Player` knows frames written and `GetCurrentPadding`. The speech thread wakes at least every 50 ms while speaking. `Tracker` already keeps a caret inside the middle of the view and gives way to the mouse. The shader draws the pointer after the colour filter from a 96-byte uniform block, with a test that compares the block with the WGSL struct.

**External facts**
- SAPI's `SPEI_WORD_BOUNDARY` gives the word's position (`lParam`) and length (`wParam`) in characters ([SPEVENTENUM](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/ee431845(v=vs.85))).
- OneCore's `IncludeWordBoundaryMetadata` adds `SpeechCue`s with a start time and `StartPositionInInput`/`EndPositionInInput`, the offsets of the word's first and *last* character ([option](https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizeroptions.includewordboundarymetadata), [end position](https://learn.microsoft.com/en-us/uwp/api/windows.media.core.speechcue.endpositionininput)). The docs don't give the unit. Bindings are in `windows` 0.62.2 under `Media_Core`, already enabled.
- `GetBoundingRectangles` is empty for text that is off-screen "or obscured by an overlapping window" ([docs](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-getboundingrectangles)). Whether our click-through overlay counts as obscuring is **unverified**; UIA carets do track under it today.
- `ScrollIntoView` scrolls a range into the viewport ([docs](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-scrollintoview)).
- ZoomText's highlight shapes are Block, Underline, Frame and Wedge, with colour, thickness and transparency.

## Options

**A. How the word is found**
1. *Engine word events, mapped to a UIA range per word.* Exact timing. About 5 cross-process calls a word, on the reader thread only.
2. *All word rectangles read when the sentence starts.* No calls while speaking, but wrong as soon as the page scrolls, and dozens of calls at once.
3. *Follow by sentence only.* Cheap and no engine work, but at 10x a sentence is several screens wide: the word being spoken is mostly out of view.

**B. How the highlight is drawn**
1. *In our shader*, from the uniform block. Same path as the pointer, never captured, no new window. Only visible in the magnified view.
2. *A separate window over the app.* Shows on the desktop too. Needs a second click-through, capture-excluded window; excluded from capture, it would not show in the magnified view at all.
3. *Selecting the text in the app.* Free drawing, but destroys the user's selection (ADR 0028 option C2).

## Decision

Recommendation: **A1 with A3 as the fallback, and B1.**

### Word progress (cv-tts)
- `SpeechBackend::take_words(&mut self) -> Vec<(u32, WordSpan)>`; `WordSpan { start, len }` in UTF-16 units of the utterance's text.
- SAPI: add `SPEI_WORD_BOUNDARY` to the interest mask. `take_finished` and `take_words` share one event drain.
- OneCore: turn the option on for `Kind::Reading` utterances only, read the cues in the completion callback into plain `(time, start, len)` values (`len = end - start + 1`), and report a cue when `frames written - padding` passes its time.
- The speech thread publishes `ReadingState::Word(index, span)`, the newest only. Spans outside the text are dropped.

### From word to rectangle (reader thread)
1. Clone the sentence's range, collapse it to its start, move it `start` Characters, then the end `len` Characters. If `GetText` equals the expected word, use it.
2. Otherwise `FindText(word)` in the rest of the sentence after the last word found. Otherwise the sentence's first rectangle is kept.
3. `GetBoundingRectangles`: publish the first as `CoreEvent::ReadingWord { at, session, rect: Option<ScreenRect> }`.
4. No rectangle: one `ScrollIntoView(false)` per sentence, then read again. Still none: publish nothing.
- With no word events from an engine, step 3 runs once per sentence with its first word.
- `rect: None` is published on pause, stop and end, so the mark never stays on text that has moved.
- If words arrive faster than they are read, only the newest is read. All of this is skipped, scrolling included, while the magnifier is off or both settings below are off.

### Following (cv-core `Tracker`)
- `ReadingWord` with a rectangle is handled as a caret by the existing rules: the mouse wins while it moves, and the next word takes the view back once it has been still for `POINTER_QUIET`. A word wider than the middle area shows its start (`show_span`). `None` changes nothing.
- It is its own event, not a `CaretMoved`, because `CaretMoved` clears the typing-echo word.
- `AppState::tts_read_follow: bool`, saved, default true. Fullscreen and docked need no separate code.

### Highlight (cv-magnifier)
- `View` keeps the last `ReadingWord` rectangle. Each tick maps it through the crop to output pixels.
- `Uniforms` grows from 96 to 144 bytes: `mark_rect: vec4` (output pixels), `mark_colour: vec4`, `mark_style: u32`, `mark_thickness: f32`, two padding words. Style 0 draws nothing. Drawn after the colour filter and under the pointer. The pan window always gets style 0.
- `AppState::tts_read_highlight: HighlightStyle` (`Off`, `Frame`, `Underline`, `Block`), default `Frame`; `tts_read_highlight_colour: [u8; 3]`, default `[255, 200, 0]`; `tts_read_highlight_thickness: u32`, output pixels, default 4, 1 to 12. Block is the colour at 35% over the text. Frame sits outside the rectangle, so it never covers letters. All saved, with panel controls.

### Tests
cv-core: `Tracker` with `ReadingWord` (still, moving pointer, wide word, `None`), settings defaults and clamps. cv-tts: cue to span, cue timing against played frames, SAPI event to span. cv-magnifier: rectangle through the crop, uniform size against WGSL, output pixels unchanged with style 0, each style drawn, cleared on `None`.

### Roadmap
- **12.4a** cv-tts word progress for both engines, checked with `speech_probe` (prints spans and times for its own test text). **Stop condition:** OneCore gives no cues for the default voice, or its offsets don't match UTF-16 positions in a text with "é" and an emoji: raise this ADR again.
- **12.4b** reader mapping, `ReadingWord`, `Tracker`, `ScrollIntoView`, the follow setting. First check: a word under the fullscreen overlay gives a rectangle. If it doesn't, stop. Verify: Notepad and a Brave page, 10x and 20x, fullscreen and docked, a second monitor, the mouse moved while reading, text past the bottom of the window.
- **12.5** shader, uniforms, settings, panel. Verify: each style with each colour filter, a pause clears it, speech off looks exactly as before.

## Consequences
- Easier: following reuses the caret policy, and the mark reuses the pointer's drawing path. Nothing new is on the screen for capture to see.
- Harder: both engines gain a second report, and the uniform block changes size.
- The mark lags the voice by one UIA read plus a tick (about 20 to 30 ms, plus up to 50 ms of polling; not measured).
- Reading scrolls the app's window while following is on. That is the only change reading makes to another program.
- A word split over two lines marks only its first part.
- Revisit after 12.7: default shape and colour, a wedge shape, transparency, and whether the view should lead the word at 20x.
