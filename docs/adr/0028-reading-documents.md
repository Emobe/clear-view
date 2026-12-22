# 0028: Reading documents

Status: Accepted; partly superseded by 0031 (`READ_CHILDREN_MAX` = 64 in the Guard rule: the range's children are no longer read). Everything else here stands.
Date: 2026-12-21
Item: 12.1 (builds 12.2; 12.6 for the app order)
Supersedes: in part 0013 (the `Kind::Reading` row "no resume until 12.1 decides", and "a batch queues behind its first item" for reading only)

## Context

12.1 decides where reading starts, how it runs, pauses and resumes, and which apps come first. Stepping keys are ADR 0029; following and highlighting the word are ADR 0030.

**Code.** `Kind::Reading` exists (background: any foreground speech or silence cuts it off) and nothing uses it. `SpeechQueue` starts one utterance at a time, holds 32 and drops the oldest. A new `Kind::Reading` push cuts off the old one, so sentences can't be appended today. The speech thread makes no UIA call (ADR 0013). Text is read by the focus thread at the caret (ADR 0021, `focus/caret_text.rs`) and by the hover thread at the pointer, behind the range guard (ADR 0024, `map::range_allowed`). ADR 0014 reserves Ctrl+Alt+Shift+R for "start or pause reading". A Ctrl press silences on key down, **so the Ctrl of our own R chord silences before R arrives**: a plain toggle would pause and at once resume.

**Measured** (docs/prototypes/caret-sources.md): Notepad's text area is a writable Document with an active caret, 3 to 6 ms a read. A Brave page is a read-only Document with a Text pattern and *no* selection range; a focused link has no Text pattern. Word is not installed. LibreOffice has no UIA text (ADR 0025 reads it through IAccessible2). Not measured: the Paragraph unit anywhere, `Move`, reading a long text, the gap between two OneCore utterances.

**External facts**
- UIA units are Character, Format, Word, Line, Paragraph, Page, Document. There is no sentence unit ([text units](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationtextunits)). An unsupported unit becomes the next larger one ([Move](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-move)).
- `RangeFromPoint` gives the visible text nearest to the point ([docs](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextpattern-rangefrompoint)).
- SAPI parses text as XML if its first character is `<`, unless `SPF_IS_NOT_XML` is given ([SPEAKFLAGS](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/ee431843(v=vs.85))).
- ZoomText's AppReader starts at the text cursor, else at the first visible word; "Read from Pointer" is a separate command ([user guide](https://support.freedomscientific.com/content/documents/manuals/ZoomText/ZoomText_User_Guide_English_US.pdf), "Reading with AppReader").
- NVDA reads by chunk, fetches the next one when the last starts speaking, and moves the caret along ([sayAll.py](https://github.com/nvaccess/nvda/blob/master/source/speech/sayAll.py)).

## Options

**A. Which thread reads the text**
1. *A new reader thread* in cv-platform-win, like the hover thread. Costs one more thread, UIA client and shutdown step. A hung document delays nothing else. Easy to remove.
2. *The focus thread.* No new thread, but every chunk and (ADR 0030) every spoken word delays focus announcements and the typing gate, by up to 500 ms in a slow app.
3. *The speech thread.* Contradicts ADR 0013: a hung app could hold up silence. Rejected.

**B. What is handed to speech**
1. *The whole text at once.* Overflows the 32-item queue, and OneCore synthesises a whole string before it plays.
2. *One sentence per utterance, one ahead.* Short synthesis, exact pause points. Costs a report back from speech ("started", "finished") and our own sentence rule. The gap between sentences is unmeasured.
3. *One line per utterance* (a UIA unit, no sentence rule). Breaks sentences at every wrap, so it sounds wrong.

**C. Moving the app's caret while reading**
1. *Never.* The document is untouched. The app's caret stays where it was.
2. *Move it along* (NVDA), or at the end (ZoomText). Destroys the user's selection, fires caret and focus events that our own echo would speak, and does nothing on a web page.

## Decision

Recommendation: **A1, B2, C1.**

### Thread and events
- `platform::spawn_reader(hub, state) -> ReaderHandle` in cv-platform-win `reading/`, only with `tts`. MTA, own `CUIAutomation8`, 500 ms timeouts, no window, no hooks, no UIA handlers. It sleeps until a command or a hub event wakes it. app shuts it down after the hover thread and before speech. `ReaderWaker::command(ReaderCommand, Instant)` never blocks.
- `CoreEvent::ReadingText { at, app: AppId, session: u32, index: u32, text: HiddenText, last: bool }`: one sentence. `at` is the key press, so a later silence drops it.
- `CoreEvent::ReadingState { at, session, state }`, published by the **speech thread**, with `state` one of `Started(index)`, `Finished(index)`, `CutOff`.
- `CoreEvent::ReadingNote { at, note }` with `ReadNote::{Nothing, OwnWindow, Password, Hung, Skipped, End}`; cv-core `wording::reading_note` gives the words: "Nothing to read here", the same, "Password field", "Program not responding", "Part not read", "End of text". `End` and `Skipped` are `Kind::Reading`, the rest `Kind::Command`.
- `Debug` and `describe` never show text. `Tracker`, `FocusMemory` and `TypingEcho` ignore all three.

### Queue (cv-core)
- `push_reading(now, session, index, text, last)`. `index` 0 opens the session by today's `Kind::Reading` rule. A later index is appended only if that session is open, else dropped. The session stays open between sentences (so `pointer_blocked` holds) until its `last` sentence finishes or it is cut off by foreground speech, silence or a new session.
- `take_reading_states()` returns what the speech thread publishes. `CutOff` comes exactly once per cut session.
- SAPI's `speak` adds `SPF_IS_NOT_XML` for all text.

### The session (reader thread; rules pure in cv-core `reading::Session`)
- **Element**: the focused element, else its control-view parents up to `READ_WALK` = 32, until one is an Edit or Document with a Text pattern. Anything else (Terminal included) is `Nothing`. Our own foreground is `OwnWindow`, checked before any UIA call.
- **Start**, first that applies:
  1. the caret (`GetCaretRange`, else the start of `GetSelection()[0]`);
  2. `RangeFromPoint` when the pointer is inside the element's rectangle;
  3. the first of `GetVisibleRanges`;
  4. the start of `DocumentRange`.

  Reading starts at the beginning of the sentence holding that point.
- **Chunk**: from the position to the end of its Paragraph, `GetText(READ_CHUNK_MAX + 1)` with `READ_CHUNK_MAX` = 2000 UTF-16 units. Longer: the end becomes position + 8 Lines. Still longer: cut at the last sentence end inside the cap, else the last space.
- **Guard**: ADR 0024's `range_allowed` on every chunk before `GetText`, with `READ_CHILDREN_MAX` = 64. Refused: try the paragraph Line by Line; a refused Line is not read and gives one `Skipped` per run of such lines. The element itself must say `IsPassword` false, else `Password`.
- **Clean text**: control characters and U+FFFC become spaces **one for one**, so offsets still match the app's text (ADR 0030 needs this). A blank chunk is passed over; after 200 blank chunks in a row the session ends with `Nothing`.
- **Sentences**: `reading::sentences(&str) -> Vec<Range<usize>>` (UTF-16 offsets). A sentence ends at `.`, `!`, `?` or `…` plus any closing quotes or brackets, followed by white space or the end; also at `。！？` with nothing after. Not after a single capital letter, or after Mr, Mrs, Ms, Dr, Prof, St, vs, etc, e.g, i.e, No. Longer than `READ_SENTENCE_MAX` = 400: cut at the last space.
- **Pace**: publish sentence 0, and sentence n+1 on `Started(n)`. Never on a timer.
- **End**: a chunk whose end equals the document's end sets `last`, then `End`.
- **Next chunk**: starts at the last chunk's end. When the cap cut it mid-paragraph, the start is moved by Characters and checked with `GetText`; if it doesn't match, reading goes on from the next Line.
- **Stop for good**: speech off, the element gone (any UIA error), or a timeout (`Hung`). The foreground window is compared before every chunk; if it differs, the session pauses.

### R, pause and resume
- `CutOff` pauses: the reader keeps the start of the sentence that was speaking. So Ctrl, typing, a caret move or a focus announcement all pause.
- R while reading pauses; R while paused resumes at that sentence, as a new session id; R with no session starts one.
- To see through the chord's own Ctrl, app sends each `Silence` to the reader *before* speech, and the reader handles commands before hub events. `Session` records at each `Silence` whether it was reading. R after a silence that interrupted reading means **pause** (stay paused) and clears the record. No timer is involved.
- Resuming needs the same foreground window and element, and the caret where it was when paused; otherwise R starts afresh at the caret.

### Apps
Notepad (12.2), then Brave and Edge (Chrome is expected to match), then Explorer's text boxes. Word when a machine has it. LibreOffice needs its own ADR (IAccessible2). The email app waits for the tester.

### Tests
cv-core: sentence rule (abbreviations, "3.5", quotes, no end mark, CJK, over-long), clean text keeps its UTF-16 length, `push_reading` (append, late index after a cut, gap between sentences, `last`), one `CutOff`, the R table including Ctrl-then-R, resume conditions. cv-platform-win: chunk and guard choices as pure functions, like `map.rs`.

### Roadmap
- **12.2a** `read_probe` (dev only): per app, paragraph and line chunks with ms, guard result, `Move` to the end, visible ranges, start point. Text only after the guard. (you) run it. **Stop condition:** Notepad's Paragraph is the whole document *and* Line fails, or the guard refuses ordinary Notepad or Brave paragraphs: raise this ADR again.
- **12.2b** cv-core: events, `reading`, queue, wording, `Action::ReadToggle`.
- **12.2c** reader thread, cv-tts, app, the R binding. Verify includes Ctrl then R, R twice, typing while reading, a long file, a password field, speech off, `--no-default-features`, and the sentence gap from `CV_TTS_LOG`.

Each building step also updates CLAUDE.md: the reader thread, and Invariant 9's list of places text passes the password check.

`CV_READ_LOG=1` prints session, index, character count, guard and ms, never text.

## Consequences
- Easier: reading can't delay focus, typing or silence. Pausing needs no engine support, so both engines behave the same.
- Harder: a fourth UIA thread, and speech now publishes to the hub as well as listening.
- Resuming repeats the start of a sentence. Any focus announcement, also one the user didn't cause, pauses reading.
- If the gap between sentences is over about 200 ms, synthesising one ahead needs a change to ADR 0013's one-at-a-time rule: a new ADR.
- The caret isn't left at the last word read, as ZoomText does. Revisit after 12.7.
