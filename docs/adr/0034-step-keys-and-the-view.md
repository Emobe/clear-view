# 0034: The view and the mark follow a step

Status: Proposed
Date: 2026-12-22
Item: 12.4b (built as 12.4c; the mark in 12.5)
Supersedes: in part 0029 (how `ReadingStep` reaches the queue: "turned by `utterances_for`") and 0030 (OneCore's word option "for `Kind::Reading` utterances only"). Extends 0030's mapping to steps. What a step says and does is unchanged.

## Context

PRODUCT.md stage 4 asks for "continuous reading and stepping by word, line, sentence and paragraph, with the magnifier following and highlighting the spoken word". ADR 0030 covers reading sessions only, so today a step can speak text that is outside the view.

**Code**
- `Reader::step` ends with a `Unit`: its UI Automation range and its guarded text. The reader publishes `ReadingStep { at, app, session, unit, text }`, where `session` is the new number from `Session::stepped`. The session is then paused.
- `utterances_for` makes that one `Kind::Command` utterance with `Part::None`. So `SpeechQueue` asks for no words, drops SAPI's, and reports nothing about the step (12.4a, reading 3 in NEXT.md).
- `wording::step_text` cleans the text, trims it, cuts it at `READ_CHUNK_MAX` and names a one-character Word ("full stop"). Offsets in the spoken text are therefore shifted by the leading space, and mean nothing for a named character.
- `Session::progress` on a stepped session changes nothing: it is paused, has no text of its own and `ended` is not set (by reading).
- A line is about 5 views wide at 10x, and a Paragraph step can be 2000 units long.

## Options

1. **Go to the start of the unit, once per step.** The reader asks for one rectangle after publishing the step. No cv-tts or queue change. But the voice leaves the view after a few words of a Line, Sentence or Paragraph, which is not what PRODUCT asks for. The reader also never learns that the step finished, so the mark would need a timer or stay on text that has scrolled away.
2. **Word by word, as in reading.** The queue treats a step as a tracked utterance and reports `Started`, `Word`, `Finished` and `CutOff`; the reader maps them with 12.4b's code. Costs one queue variant, one push function and an offset. About the same UIA calls per word as reading. The mark's end comes free.
3. **Leave steps out.** No cost now. Contradicts PRODUCT stage 4, and at 10x the user hears text they can't see.

All three are easy to back out: nothing is saved. None breaks an Invariant.

## Decision

Recommendation: **option 2.**

### Queue and speech (cv-core, cv-tts)
- `Part::Step { session: u32, words: bool }`, and `SpeechQueue::push_reading_step(now, session, text, words) -> Vec<SpeechOp>`: `Kind::Command` by its present rule (cuts off everything). Blank text pushes nothing.
- Reports through `take_reading_states`, always with index 0: `Started(0)`, `Word(0, span)` by `word`'s present checks, then exactly one of `Finished(0)` or `CutOff`. `CutOff` comes when anything removes the step, speaking or waiting: silence, a newer step, other foreground speech. A step does not set the queue's open `session`.
- `SpeechOp::Speak`'s `words` is true for a `Sentence`, and for a `Step` whose `words` is true.
- cv-tts `reading_ops` handles `ReadingStep` (after `accepts_event`) with `wording::step_text` and `words = unit != ReadUnit::Word`. `utterances_for` returns nothing for it.

### Reader thread
- After publishing `ReadingStep`, it keeps the unit's range, its text, `lead` and the session number as the thing being spoken, in the same record 12.4b uses for a sentence, with index 0. `reading::step_lead(text) -> usize` is the UTF-16 length of the white space `step_text` trims from the front.
- `Started(0)`: look up the unit's first word. Unit Word: the whole unit's range instead, with no `GetText` and no `FindText`.
- `Word(0, span)`: ADR 0030's lookup in the unit's range at `lead + span.start`. The expected word is that part of the clean unit text.
- The answer is published as **`CoreEvent::ReadingWord`** with the step's session. No new event, so the `Tracker` and 12.5's mark need nothing for steps. A unit of several lines needs no rule of its own: each word gives its own rectangle (the first one, ADR 0030).
- Reports for any other session number are ignored. Lookups run although the session is paused, only while the step's window is in front.
- **Mark:** `rect: None` on the step's `Finished` or `CutOff`, and when a new step or R is handled, if the last one published had a rectangle. The view stays where it is.

### Edge cases
| Case | View and mark |
|---|---|
| Top, StepEnd, 200 blank units, own window, password | No `ReadingStep`, so the view stays. The chord's own Ctrl has already cleared the mark. |
| Refused unit ("Part not read") | The same. No rectangle is asked for and nothing is scrolled. |
| Several waiting steps | One `ReadingStep`, so only the last unit is gone to. If they meet the edge: as Top or StepEnd. |
| No rectangle | ADR 0032's scroll rule. Its limit per sentence counts for each sentence *inside* the unit (`reading::sentences`), so a long paragraph can scroll more than once. |
| Mouse moving | ADR 0030's rule: the mouse wins, and a later word takes the view once it is still. |
| `tts_read_follow` off (and, from 12.5, the highlight off), or the magnifier off | No lookup and no scrolling. The step is still spoken. |
| A lookup times out or fails | No more lookups for this step. Nothing is said and the place stays. |
| R after a step | As ADR 0029: reads from the start of the sentence, and that session's words take over. |

**Guard (Invariant 9):** the word check's `GetText` goes through `guarded_text_to`. A refused word publishes nothing. `[read]` lines give numbers only.

### Tests
- cv-core: `step_reports_started_words_and_finished`, `step_cut_off_is_reported_once` (silence, newer step, focus speech), `step_still_cuts_off_everything`, `a_word_step_asks_for_no_words`, `step_lead_matches_step_text` (leading space, tab, "é", emoji), `step_reports_do_not_change_a_stepped_session` (then `press` still gives `Resume` with the same place), `reading_step_gives_no_utterance`.
- cv-tts: `reading_step_is_pushed_with_words`, `late_reading_step_is_refused`.
- cv-platform-win: `step_scroll_limit_is_per_sentence`, `reports_for_another_session_are_ignored`.

### Roadmap
- **12.4b** stays one branch and is reading only.
- **12.4c** (new, after 12.4b): The view follows a step word by word: `Part::Step` and `push_reading_step`, cv-tts, the reader's mapping. Verify: all four units both ways in Notepad and on a Brave page at 10x, fullscreen and docked; a paragraph longer than the window; quick presses; top and end; a password field; step then R; mouse moved during a step; follow off; speech off; `--no-default-features`.
- **12.5** draws steps with no extra code. Its Verify gains: the mark goes when the step has been spoken, and on Ctrl.

## Consequences
- Easier: one path for sentences and steps, one setting, and the mark can't outlive the voice.
- Harder: the queue tracks a second kind of reading utterance.
- Stepping can now scroll the app's window.
- After a step has been spoken there is no mark, only the view. Revisit after 12.7 if the tester wants it to stay.
- With an engine that gives no words, only the unit's first word is gone to.
