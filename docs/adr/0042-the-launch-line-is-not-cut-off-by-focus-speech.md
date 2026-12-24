# 0042: The launch line is not cut off by focus speech

Status: Proposed
Date: 2026-12-24
Item: 13.1a
Supersedes: in part 0039 (the first-launch line is `Kind::Command`) and 0013 (the kind table: `Focus` "cuts off everything")

## Context

13.1a is built from ADR 0039 (PR #161). Its Verify run on 2026-12-24 (docs/NEXT.md "Resume") found that the first-launch line can be cut off before it plays.

- With no settings.json: `speak id 1: 67 characters` at 423 ms, `speak id 2: 42 characters` 29 ms later, and only `playing id 2`. Utterance 2 was the focus thread's reading of the window in front at launch: `focus Text (uia) in WindowsTerminal.exe, new window name "...clear-view.exe"`, the app's own console window. The focus thread skips only windows of our own process id (crates/cv-platform-win/src/focus/mod.rs), and Windows Terminal hosts the console in its own process.
- With an invalid settings.json the order was the other way: the focus utterance was id 1, the line id 2, and the line played. One start each way; how often each happens is not measured.
- Why: `Kind::Command` and `Kind::Focus` are both foreground, and in `SpeechQueue::push_batch` foreground speech cuts off everything (ADR 0013, crates/cv-core/src/speech.rs). `Speaker::pass` handles commands (the line) before the events of the same pass (the focus reading), so when both are waiting on the first pass the focus utterance cuts the line.
- Every start with speech on makes this focus reading. The same happens with any window that takes focus while the line speaks. The owner expects most users to start Clearview with the PC, when other programs open windows for many seconds.
- ADR 0039 says "The line must be heard", but only handles engines that have not started; it says "No sleep and no retry in app"; and it lists "cut off by the first thing the user does" as a consequence. A window opening by itself is not something the user did.
- A focus change cannot be told apart by cause: Alt+Tab and a program opening a window give the same `FocusChanged`.
- No external fact is needed: every statement above is from the code and the run's log.

## Options

1. **Wait before saying the line** (a fixed delay in app or the speech thread). Small. It fixes the console window at launch, which is gone in about half a second. It does not fix a window that takes focus after the delay, which is the normal case at PC start, and a long delay leaves the user in silence. Against 0039's "no sleep". Back out: delete the delay.
2. **A kind of its own that focus speech does not cut.** New `Kind::Launch`, foreground. A `Focus` batch that arrives while it speaks or waits queues behind it; a newer `Focus` batch replaces the older waiting one. Everything the user plainly did (typing, caret moves, commands, step keys, Test voice, silence, speech off) cuts it as now. cv-core only, plus one word in app; unit-tested without Windows. Cost: at launch a focus change is spoken up to the length of the line late (about 4 s). Back out: use `Kind::Command` again.
3. **Hold core events in the speech thread until the line has finished.** The same effect as 2, but in cv-tts, outside the tested queue, with its own timer for a line that never finishes. More code in the crate that should stay thin.
4. **Do not read the app's own console window.** Removes the announcement seen in the test and that noise from every start. Does not protect the line from any other window. Needs a Windows call in the focus thread to find the console. Can be added later on its own; it is not a fix for this.

## Decision

Recommendation: **option 2.**

- `speech::Kind` gains `Launch`: "what Clearview says about itself when it starts". `Kind::Launch.level()` is `Level::Foreground`.
- Pushing a batch whose first item is `Launch` does what `Command` does today: it closes the reading session and cuts off everything, then speaks.
- In `SpeechQueue::push_batch`, a batch whose first item is `Kind::Focus` closes the reading session and cuts off everything **except `Kind::Launch`** (speaking or waiting): `cut_off(|kind, _| kind != Kind::Launch)`. Then it is queued and `start_next` runs. With no `Launch` in the queue this is exactly today's behaviour. With one, the batch waits behind it, and an older waiting `Focus` batch is removed by the same cut, so only the newest focus is spoken after the line.
- Nothing else changes. `Typing`, `Caret`, `Command`, `Test`, `push_reading_step`, the `Command` reading notes, `silence` and speech going off cut `Launch` like anything else. `Pointer` is dropped while it speaks (`pointer_blocked` is already true for foreground speech). A reading session's first sentence waits behind it, as it does behind any foreground speech. The late-event rule and `QUEUE_MAX` are unchanged.
- app sends the first-launch line as `Utterance::new(Kind::Launch, wording::first_launch_spoken())`. No delay, no retry, sent once, as in 0039. No change in cv-tts or cv-platform-win.
- The focus reading that came before the line (the second order seen) is cut off by the line and not said again. `FocusMemory` still holds it, so Ctrl+Alt+Shift+F repeats it.

Tests (cv-core `speech`): `launch_cuts_off_everything`; `focus_waits_behind_the_launch_line` (ops are empty, then `finished` speaks the focus batch in order); `a_newer_focus_replaces_the_one_waiting_behind_the_launch_line`; `typing_caret_command_test_and_silence_cut_the_launch_line`; `pointer_is_dropped_while_the_launch_line_speaks`; `focus_cuts_everything_when_no_launch_line_is_there` (reading session reported `CutOff` once); `a_focus_batch_behind_the_launch_line_closes_the_reading_session`. Existing tests that list every foreground kind add `Launch` where the rule is the same.

Verify, added to 13.1a's list: 10 starts with no settings.json and `CV_TTS_LOG=1`; in each, no `engine stop` between the line's `speak id` and the next `speak id`, and the focus utterance follows the line. If any start cuts the line with no key pressed, stop and raise this ADR again.

## Consequences

- The first-launch line plays to its end unless the user types, moves the caret, presses a command key or Ctrl.
- During the line, a focus change is heard late, and only the newest one. A user who Alt+Tabs during the line hears the line finish first. Ctrl stops it at once.
- The announcement of the app's own console window is still made, now after the line. Removing it is option 4, not decided here.
- ADR 0013's table has one more row, and its `Focus` row an exception. If accepted, 0013 and 0039 need "partly superseded by 0042" on their Status lines, which is yours to change or ask for.
- Roadmap: no new item; 13.1a is built from 0039 and this ADR.
