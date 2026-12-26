# 0029: Stepping keys for reading

Status: Accepted; superseded in part by 0053 (a refused word inside a password field)
Date: 2026-12-21
Item: 12.1 (builds 12.3)
Supersedes: none (fills in the row ADR 0014 left to 12.1)

## Context

12.3 steps by word, line, sentence and paragraph. ADR 0014 lets 12.1 "pick keys inside this scheme" (Ctrl+Alt+Shift plus one key, through `RegisterHotKey`), and asks for a new ADR if plain keys should step in a mode. It rejected a low-level hook for now.

- `hotkeys::Key` has letters, Up, Down, PageUp and PageDown. Up and Down zoom. Taken letters: Z S T F W K M, and R (ADR 0028). V, PageUp and PageDown are reserved.
- The chord's own Ctrl silences first, which pauses reading (ADR 0028). For a step that is what we want.
- In editable text the plain arrow keys already speak characters, words and lines (ADR 0021). Sentences, paragraphs and web pages have nothing.
- ZoomText uses modal keys while AppReader is open: Right and Left for sentences, Ctrl+Right and Ctrl+Left for words, Down and Up for paragraphs ([user guide](https://support.freedomscientific.com/content/documents/manuals/ZoomText/ZoomText_User_Guide_English_US.pdf), "AppReader Navigation Commands"). It can do that because it takes over the keyboard.

## Options

1. **One unit setting, three chords.** Next, previous, and "change unit". Costs an extra press to change unit, and the user must know which unit is on. Takes three chords from other apps. Simple to extend.
2. **A chord pair per unit.** Eight chords. No hidden state, but eight more three-modifier chords to learn and to take from every other app, and few arrow-like keys are left.
3. **Plain keys while reading**, registered as hotkeys with no modifiers during a session. Closest to ZoomText. If unregistering fails, or a session lingers while paused, the arrow keys stop working in every app: against PRODUCT principle 2. ADR 0014 rejected the same idea as its layer option.

## Decision

Recommendation: **option 1.**

| Chord | Action |
|---|---|
| Ctrl+Alt+Shift+Right | `Action::ReadNext` |
| Ctrl+Alt+Shift+Left | `Action::ReadPrevious` |
| Ctrl+Alt+Shift+U | `Action::CycleReadUnit`: Word, Line, Sentence, Paragraph, Word |

- `hotkeys::Key` gains `Left` and `Right`. All three bindings are `speech: true`, with `MOD_NOREPEAT` like the rest, so holding a key steps once. 12.3b checks the chords against Word, Chrome, Edge and Explorer (ADR 0014's rule).
- `AppState::tts_read_unit: ReadUnit`, saved, default **Sentence** (a placeholder until 8.3), with a panel selector "Reading step". U says "Step by sentence" as `Kind::Command` (`wording::read_unit_spoken`), and wakes the panel.

### What a step does (reader thread)
- **Position** is the start of the last unit spoken: the paused sentence, or the last step's unit.
- **No session**, or one that can't be resumed (ADR 0028): open one at ADR 0028's start point. Either key then speaks the unit there and doesn't move.
- **Next** speaks the unit after the one holding the position; **Previous** the one before it. Reading stays paused, and the step clears ADR 0028's silence record, so R then reads on from the sentence holding the position.
- Word, Line and Paragraph are UIA units: a clone, `Move(unit, ±1)`, `ExpandToEnclosingUnit`. Sentence uses `reading::sentences` on the enclosing paragraph; past its first or last sentence it goes to the neighbouring paragraph.
- Blank units are passed over (at most 200). `Move` returning 0 says "Top of text" or "End of text", and the position stays.
- The guard of ADR 0028 runs on every unit before `GetText`. A refused unit says "Part not read" and becomes the position, so the next step goes past it.
- The app's caret is never moved.

### What is spoken
`CoreEvent::ReadingStep { at, app, session, unit, text: HiddenText }`, turned by `utterances_for` into one `Kind::Command` utterance: it cuts off everything, and the next step cuts it off. Text goes through ADR 0028's clean text. A Word that is one character is named as in typing echo ("full stop"). Cut at `READ_CHUNK_MAX`.

If several steps are waiting when the thread wakes, it moves by all of them and speaks only the last.

### Tests
cv-core: the unit cycle, serde default for an old settings file, wording per unit, sentence next and previous inside a paragraph and at both edges, waiting steps added up, bindings (no shared chord, labels, `speech`). cv-platform-win: the key map for Left and Right.

### Roadmap
- **12.3a** cv-core: `ReadUnit`, the setting, actions, bindings data, sentence stepping, wording.
- **12.3b** cv-platform-win and app: the steps, the three chords, the panel selector. Verify: each unit forward and back in Notepad and on a Brave page, top and end, blank lines, step then R, a password field in a page, U with the panel open, speech off, `--no-default-features`.

## Consequences
- Easier: three chords cover four units, and a fifth (page, heading) costs no key.
- Harder: changing unit takes a press, and the current unit is only known by hearing it or from the panel.
- The chords are awkward for skimming quickly. If 12.7's feedback says so, a Caps Lock layer (ADR 0014's own revisit list) is the next thing to consider, not option 3.
