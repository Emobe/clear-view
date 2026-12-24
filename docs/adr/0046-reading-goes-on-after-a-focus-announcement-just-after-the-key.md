# 0046: Reading goes on after a focus announcement that comes just after the read key

Status: Accepted
Date: 2026-12-24
Item: B-020 (docs/BUGS.md)
Supersedes: in part 0028 (focus speech pauses reading, for the first 2 s after the key) and 0035 (its consequence "that announcement pauses the reading that just started")

## Context

ADR 0035 named this in its Consequences: "When the page's tree appears, the browser may also send a focus event. If the focus thread then announces the page, that announcement pauses the reading that just started. ... If it happens, this ADR has to be raised again." The full test of 2026-12-24 saw it (B-020):

- A new Brave process, Ctrl+Alt+Shift+R about 25 ms after its window comes to the front: reading starts, then the focus announcement for the new window (68 characters: the document's name and its URL) cuts it off, and the session is paused with no key pressed. Brave 10 of 10, Edge 2 of 12.
- A press 0.3 s or 1 s after the window shows reads normally (Brave 6 of 6, Edge 2 of 2).
- Keys were sent by a script. **Whether a person can press the chord that early was not tried.**

**From the code** (nothing was run for this ADR):
- `SpeechQueue::push_batch` (cv-core `speech.rs`): a `Focus` batch closes the reading session and cuts it off. The queue reports `ReadProgress::CutOff`, which does not say what cut it.
- `Session::progress` (cv-core `reading.rs`) pauses on `CutOff`. R again resumes at the sentence it was in.
- A new reading session waits behind foreground speech that is already speaking (`make_way_for_reading`). So had the announcement come first, reading would have followed it by itself, which is what Edge's other 10 presses did.
- The reader thread gets its own keys and every silence as commands. Typed keys and caret moves are not sent to it as commands, and it does not act on their hub events.
- A focus change cannot be told apart by cause (ADR 0042, Context): a page that finishes loading, a script that moves the focus, and the user's Tab all give the same `FocusChanged`.

**The same thing without a script.** Any focus event the browser sends by itself shortly after the key does this: a page that is still loading when the user presses R is the likely case by hand. Not measured.

No Microsoft or Chromium page was needed: every statement is from the code, ADR 0035 and B-020's run.

## Options

1. **Leave it.** No code. One more press of R resumes at the same sentence. Fair if no person ever meets it; nobody has checked.
2. **The reader resumes by itself after any cut-off within 2 s of the key.** Small, in the reader thread only. But the reader cannot tell what cut it: a typed character or an arrow key within 2 s would also be followed by reading starting again, which is wrong.
3. **The queue says when focus speech did the cutting, and the reader resumes once for that alone.** A new `ReadProgress` value; the reader resumes only for it, within 2 s of the key, in the same window. Typing, caret moves, commands and Ctrl pause as today. Costs a value in a public enum of cv-core and a rule in the reader.
4. **Focus speech does not cut a young reading session; it waits behind it.** The announcement would come after the whole document, or never. Rejected.

None breaks an Invariant. No setting and no saved data in any of them.

## Decision

Recommendation: **option 3.**

**cv-core `speech`.** `ReadProgress` gains `CutOffByFocus`. `push_batch` reports it, in place of `CutOff`, when a batch whose first item is `Kind::Focus` closes the open reading session. Every other way a session ends reports `CutOff` as today: other kinds, `push_reading_step`, `silence`, a new session, `QUEUE_MAX`. A step (ADR 0034) cut by focus speech still reports `CutOff`: steps are not part of this ADR.

**cv-core `reading`.** `Session::progress` treats `CutOffByFocus` as `CutOff`: the session pauses at the same place. Nothing else in `Session` changes.

**The reader thread.** When `CutOffByFocus` arrives for the open session, it resumes as R would (`Press::Resume`'s path, at the sentence it was in, with the key's own `at`) when all of these hold, decided by a pure function in reading/map.rs:
- at most `READ_RETRY_FOR` (2 s) since the key press that started or resumed the session;
- no command has arrived since that press (a key, Ctrl, the panel's Stop);
- the foreground window is the one the document is in;
- speech is on;
- it has not already resumed this way since that press.

Otherwise it stays paused, as today. The resumed sentence queues behind the announcement, because reading never interrupts foreground speech, so the user hears the window's name and then the text.

**What the user hears.** Press R as a page appears: the page's announcement, then reading from the start of the sentence that was cut. Press Tab within 2 s of R: the new control's announcement, then reading goes on; Ctrl stops it. After 2 s a focus change pauses reading as today.

**ADR 0042.** A `Focus` batch that waits behind the launch line closes the session too, and reports `CutOffByFocus` the same way.

**Log.** `CV_READ_LOG=1`: `[read] resumed after a focus announcement, N ms after the key`. No name, no text. `CV_TTS_LOG=1` prints the new state by its name.

**Tests**
- cv-core `speech`: `a_focus_batch_reports_cut_off_by_focus`; `other_kinds_report_cut_off`; `a_step_cut_by_focus_reports_cut_off`; `a_focus_batch_behind_the_launch_line_reports_cut_off_by_focus`.
- cv-core `reading`: `cut_off_by_focus_pauses_at_the_same_place`.
- reading/map.rs, a pure `resumes_after_focus(since_key, command_since, same_window, speech_on, already)`: within 2 s; after 2 s; a command since; another window; speech off; a second time.

**Verify**, speech on, `CV_READ_LOG=1 CV_TTS_LOG=1`:
- B-020's repro, 10 new Brave processes and 10 in Edge, R 25 ms after the window: in each, the announcement is spoken and reading goes on by itself; the log has the `resumed` line or reading was never cut.
- R, then Tab 3 s later: reading pauses and stays paused.
- R, then a typed letter within 1 s (typing echo on): reading pauses and stays paused.
- R, then Ctrl within 1 s: silent, paused.
- R, then Alt+Tab within 1 s: paused, nothing read in the other window.
- Notepad: R reads as before.
- Speech off, and `--no-default-features`.

**Stop condition:** reading starts again after something the user did to stop it (a key, Ctrl, another window). Then raise this ADR again, with option 1 next.

## Consequences
- A read key pressed as a page appears reads the page, after its announcement.
- For 2 s after the key, a Tab or a click that moves the focus no longer stops reading; Ctrl does.
- The first step key in a new Brave window is still cut off by the announcement (B-020's last line). Not decided here: a step speaks one unit, and saying it again needs its own rule.
- `ReadProgress` has a new value, so cv-tts's log and the reader's matches gain an arm.
- If accepted, 0028 and 0035 need "partly superseded by 0046" on their Status lines, which is yours to change or ask for.
- Roadmap: no new item; the fix is B-020.
