# 0043: A spoken line at every start

Status: Proposed
Date: 2026-12-24
Item: 13.1c
Supersedes: in part 0039 ("never on a later switch-on" stays; "It is sent once per process" stays; that only a first launch says anything is changed)

## Context

- ADR 0039: one line, "Clearview speech is on. Control, Alt, Shift, S switches speech off.", only when defaults were used for the whole state (`Loaded::fresh`) and speech is on. A later start says nothing of its own.
- The owner, 2026-12-24: "most people are going to be opening on the start of their PC ... and would want to know it's running."
- Today the only sound at a later start is the focus reading of whatever window is in front, which says nothing about Clearview. The magnifier always starts off, so nothing on the screen changes either, except the settings panel and the console window.
- Clearview has no "start with Windows" setting; the installer is in docs/PRODUCT.md "Needed before public release". A user sets that up in Windows. Nothing in the app knows whether it was started by hand or with the PC.
- With speech off nothing can be spoken (ADR 0013). With no usable voice nothing is spoken (ADR 0039, 0041).
- No tester input exists for this (8.3 on hold), as for every speech default. What other screen readers say at start was not looked up; it is unverified and not relied on.
- ADR 0042 (Proposed) gives `Kind::Launch`, which focus speech does not cut off.

## Options

1. **Nothing at later starts** (0039 as accepted). No work. A user who starts it with the PC has no sign that it is running until a focus change is spoken.
2. **A short line at every start with speech on.** "Clearview on." when a settings file was loaded; the long line stays for a first launch. One wording function and one changed condition in app. No setting, no stored data. Cost: about a second of speech at each start that cannot be switched off without switching speech off. Back out: one condition.
3. **Option 2 with a saved setting** `tts_start_line: bool` (default true) and a panel checkbox. A new stored field, a panel row and its tests, for a one-second line nobody has yet asked to switch off.
4. **The long line at every start.** No new wording. Four seconds at every start, repeating a key the user has long known.

## Decision

Recommendation: **option 2.**

- cv-core `wording::launch_spoken(fresh: bool) -> &'static str`: `true` gives `first_launch_spoken()` unchanged; `false` gives `"Clearview on."`.
- app, right after `spawn_speech`, when `state.tts_enabled` (at load) and the `tts` feature is on: one `speech.say(Utterance::new(Kind::Launch, wording::launch_spoken(loaded.fresh)))`. `Kind::Command` if ADR 0042 is not accepted. Once per process. Never when speech is switched on later (0039's open point stays open).
- Speech off at start: nothing. No usable voice or failed engines: nothing. The `--no-default-features` build: nothing.
- The console line becomes `[settings] first launch: speech is on` or nothing; no new log line is needed, the `[tts] speak` line shows it.
- TESTER.md "Speech" gains: at every later start it says "Clearview on."

Tests (cv-core `wording`): `launch_spoken_is_the_first_launch_line_when_fresh`; `launch_spoken_is_short_otherwise` (exact text). app: none beyond the build; the condition is one line in main.rs.

Verify: start with an existing settings file and speech on: "Clearview on." once, then the focus reading. With `"tts_enabled": false`: silent. First launch: the long line only, not both. Speech off and `--no-default-features` runs as in 13.1a.

## Consequences

- Every start with speech on is announced. With ADR 0042 the line is not cut off by windows opening at PC start.
- A user with speech off still gets no sign; that is not solved here.
- If the tester finds the line tiring, option 3's setting is a small step later.
- Roadmap: new item 13.1c. It depends on 13.1a (the `Loaded` result and the first-launch `say`) and, for the protection, on ADR 0042.
- If accepted, 0039 needs "partly superseded by 0043" on its Status line, which is yours to change or ask for.
