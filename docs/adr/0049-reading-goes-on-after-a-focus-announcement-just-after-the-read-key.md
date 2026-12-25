# 0049: Reading goes on after a focus announcement that comes just after the read key

Status: Proposed
Date: 2026-12-25
Item: B-020 (docs/BUGS.md)
Supersedes: in part 0028 ("a focus announcement" pauses reading, for the first 2 s after the key) and 0035 (its consequence "that announcement pauses the reading that just started")

## Context

ADR 0035 named this in its Consequences and said it would have to be raised again. The full test of 2026-12-24 saw it (B-020):

- A new Brave process, Ctrl+Alt+Shift+R about 25 ms after its window comes to the front: reading starts, then the focus announcement for the new window (68 characters) cuts it off, and the session is paused with no key pressed. Brave 10 of 10, Edge 2 of 12. A press 0.3 s or 1 s later reads normally (Brave 6 of 6, Edge 2 of 2).
- Keys were sent by a script. **Whether a person can press the chord that early was not tried.** A page that is still loading when the user presses R would do the same; not measured.

**An earlier fix.** ADR 0046 (accepted 2026-12-24, deleted unmerged on 2026-12-25 with its code) made the queue say when focus speech did the cutting, and the reader then resumed once "as R would". Its test run of 2026-12-25 (docs/NEXT.md): Brave 10 of 10 went on reading by itself. One flaw: when the focus had moved to something that is not the document, the resume found nothing and said "Nothing to read here" over the announcement (Notepad 10 of 10, where the scripted chord leaves the File menu focused). Edge and the checks of what must still pause reading were not run.

**From the code** (nothing was run for this ADR)
- `SpeechQueue::push_batch` (cv-core `speech.rs`): a `Kind::Focus` batch calls `close_session`, which reports `ReadProgress::CutOff`. The report does not say what cut the session.
- `Session::progress` (cv-core `reading.rs`) pauses on `CutOff`. `Session::place` (private) is where R would resume.
- A new session's first sentence waits behind foreground speech (`make_way_for_reading`), so a resumed sentence is heard after the announcement.
- Reader thread (`reading/mod.rs`): commands are handled before hub events, and every command pauses a session that is reading (`Session::silence`, `press`, `step_key`). So a session that is still reading when a report arrives has had no key since the press that started it. Typed keys and caret moves are not commands; their speech cuts the session through the queue.
- `ReaderThread::resume` starts afresh, or says a note, or waits for a page, when the document is not as it was. That is right for a key press and is what made the flaw.
- A focus change cannot be told apart by cause (ADR 0042): a page that finishes loading and the user's Tab give the same `FocusChanged`.

No Microsoft or Chromium page was needed.

## Options

1. **Leave it.** No code. One more R resumes at the same sentence. Fair if nobody meets it by hand; nobody has checked.
2. **ADR 0046 again as it was.** Proved in Brave, but says "Nothing to read here" by itself when the focus has left the document. Rejected for that.
3. **ADR 0046 with a strict resume.** The queue says when focus speech cut the session; the reader resumes once, within 2 s of the key, and only when the focused element still leads to the same document with the caret where it was. Anything else stays paused and says nothing. Costs a value in a public cv-core enum, one public method on `Session` and a rule in the reader. Back out: revert the commit.
4. **Focus speech waits behind a young reading session.** The announcement would come after the whole document, or never. Rejected.

None breaks an Invariant or PRODUCT.md. No setting and no saved data in any of them. Text is fetched only through the existing guarded path (Invariant 9).

## Decision

Recommendation: **option 3.**

**cv-core `events`, `speech`.** `ReadProgress` gains `CutOffByFocus`. In `push_batch`, the `Kind::Focus` arm reports it in place of `CutOff` when it closes an open reading session (also when the batch then waits behind the launch line, ADR 0042). Every other way a session ends reports `CutOff` as today: other kinds, `push_reading_step`, `stop_reading`, `silence`, a new session. A step (`Part::Step`) cut by focus speech still reports `CutOff`.

**cv-core `reading`.** `Session::progress` treats `CutOffByFocus` as `CutOff`. New `pub fn paused_place(&self) -> Option<Place>`: `self.place()` when paused, else `None`. It changes nothing (`interrupted` stays).

**Reader thread.** `Voice::heard` treats `CutOffByFocus` as `CutOff`. `Open` gains `resumed_after_focus: bool` (false in `new` and `stepped`). When `CutOffByFocus` arrives for the current session, after `progress` has paused it, a pure function in reading/map.rs decides:

`resumes_after_focus(was_reading, since_key, same_window, speech_on, already) -> Result<(), NotResumed>`, checked in this order:
- `was_reading` false (a key or another window paused it first): `Paused`;
- `since_key` (now minus `Open.at`) over `READ_RETRY_FOR` (2 s): `Late`;
- `GetForegroundWindow` is not `Open.window`: `Window`;
- speech off: `SpeechOff`;
- `Open.resumed_after_focus` already true: `Second`.

On `Ok`, a new `resume_after_focus`: run `find()`; take `paused_place()`; compute `Open::unchanged` and the start with `resume_at` (and `sentence_holding` when `stepped`), as `resume` does. Only when `find` gave a holder, window, element and caret are all unchanged, and a start was found: `Session::resume`, a new `Open` with **the old `at`** and `resumed_after_focus: true`. In every other case (`find` gave `Nothing`, `Password`, `NotReady`, `OwnWindow` or a failure; something changed; no place; a timeout) the old `Open` is put back, the session stays paused, **nothing is said, no wait for a page starts and nothing starts afresh**: `NotResumed::NoDocument` or `Changed`.

**What the user hears.** R as a page appears: the page's announcement, then reading from the start of the sentence that was cut. Tab to a link of the same page within 2 s of R: the link's announcement, then reading goes on; Ctrl stops it. Focus moved to the address bar, a menu or another window: the announcement, and reading stays paused. After 2 s any focus change pauses reading as today.

**Log** (`CV_READ_LOG=1`, no name, no text): `[read] resumed after a focus announcement, N ms after the key`, or `[read] not resumed after a focus announcement: paused | late | window | speech off | second time | no document | changed`.

**cv-tts** is not changed: it passes the states on and prints them by `Debug`. If a `match` there needs an arm, add only the arm.

**Tests**
- cv-core `speech`: `a_focus_batch_reports_cut_off_by_focus`; `other_kinds_report_cut_off` (every other kind, a step, `stop_reading`, silence, a new session); `a_step_cut_by_focus_reports_cut_off`; `a_focus_batch_behind_the_launch_line_reports_cut_off_by_focus`; `cut_off_comes_once` still holds for focus.
- cv-core `reading`: `cut_off_by_focus_pauses_at_the_same_place`; `paused_place_is_what_a_press_would_resume_and_keeps_interrupted`.
- reading/map.rs: `resumes_after_focus` one test per row above and one for `Ok`; `Voice::heard` with the new value; the log lines hold only numbers and reasons.

**Verify**, speech on, `CV_READ_LOG=1 CV_TTS_LOG=1`:
1. B-020's repro, 10 new Brave processes and 10 in Edge, R 25 ms after the window: in each, reading goes on by itself after the announcement (the `resumed` line), or was never cut.
2. Brave, R, then F6 (address bar) within 1 s: paused, no "Nothing to read here", a `not resumed` line.
3. R, then Tab 3 s later: paused (`late`). R, then a typed letter within 1 s with typing echo on: paused, no `resumed` line.
4. R, then Ctrl within 1 s: silent, paused. R, then Alt+Tab within 1 s: paused, nothing read in the other window.
5. Notepad: R reads as before (a scripted chord must mask its Alt, or the File menu takes the focus).
6. Speech off, and `cargo build -p app --no-default-features`: the magnifier as before.

**Stop conditions.** Reading starts again after something the user did to stop it, or anything is said by a resume that did not happen: raise this ADR again, option 1 next. If Verify 1 logs `not resumed: changed` in Brave or Edge, the page is a new element after its announcement; raise this ADR again before loosening the rule.

## Consequences
- A read key pressed as a page appears reads the page, after its announcement.
- For 2 s after the key, a focus change inside the same document no longer stops reading; Ctrl does.
- The first step key in a new Brave window is still cut off by the announcement (B-020's last line). Not decided here.
- `ReadProgress` has a new value: any exhaustive `match` on it gains an arm.
- If accepted, 0028 and 0035 need "partly superseded by 0049" on their Status lines, which is yours to change or ask for.
- Roadmap: no new item; the fix is B-020.
