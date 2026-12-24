# 0041: A voice that cannot be used

Status: Proposed
Date: 2026-12-24
Item: 13.1
Supersedes: 0012 in part: a voice the engine will not take ("using the default"), and the wording of the no-voices note

## Context

Roadmap 13.1: "On first run, pick a working voice, and say so in the panel if there is none." With ADR 0039 a new install starts with speech on, so this is the first thing a new user meets.

What ADR 0012 decided is built:

- `voice::choose_voice` (cv-core): the saved voice, else OneCore's default, else the first SAPI voice in the Windows display language, else the first SAPI voice, else the first voice listed.
- No voices: `SpeechState::NoVoices`, the engines are dropped and not tried again until speech is switched off and on, and the panel says "No voices are installed. Add one in Settings > Time & language > Speech."
- Neither engine starts: `SpeechState::Failed`, "Speech could not start. The console has the reason." The exe has a console (no `windows_subsystem` attribute in crates/app).

What is not covered:

- `Engines::set_voice` can return false for the chosen voice. Then `apply_voice` (crates/cv-tts/src/speech.rs) logs "could not set voice ...; using the default", publishes `speaking_with: None`, and the panel shows "Default voice" with no note. Which voice speaks, or whether any does, is not known to the app.
- A refused `speak` only writes a `CV_TTS_LOG` line.
- After `NoVoices` the note does not say that speech has to be switched off and on (or the app restarted) once a voice is installed.

Not measured: no machine without voices has been tried, and no listed voice has been seen to fail (nothing in docs/NEXT.md or docs/BUGS.md). Microsoft's [list of Narrator languages and voices](https://support.microsoft.com/en-us/accessibility/windows/narrator/appendix-a-supported-languages-and-voices) is shorter than its [list of language packs](https://support.microsoft.com/en-us/windows/hardware/input-devices/language-packs-for-windows), so a Windows display language can have no voice of its own. Whether such an install still has an English voice is unverified.

## Options

1. **Nothing new.** ADR 0012's rules as built; 13.3 (clean install) shows whether they are enough. No cost. A voice that will not set leaves the panel saying "Default voice" over what may be silence.
2. **Try the next voice when one will not set, and say so in the panel.** A pure ordering function in cv-core, a short loop in cv-tts, two note texts. No new engine call. Back out: revert one step.
3. **Prove the voice by synthesising at start.** OneCore can synthesise to a stream without playing it; SAPI has no silent way without changing its output. Adds work at every start, differs by engine, and nothing measured says it is needed.

## Decision

Recommendation: **option 2**, and only for a voice that will not set.

- **Order.** New in cv-core: `voice::voice_order(saved, voices, onecore_default, display_language) -> VoiceOrder { candidates: Vec<VoiceInfo>, saved_missing: bool }`. `candidates` is `choose_voice`'s five steps in order, each voice once, followed by every other voice in list order. `choose_voice` stays and returns the first candidate, so its tests stand.
- **Tries.** `apply_voice` calls `set_voice` on each candidate in turn and stops at the first that returns true, after at most `VOICE_TRIES = 8` candidates. One `[tts]` line names each voice that failed.
- **A later candidate was taken.** `SpeechState::On`, `speaking_with` that voice, and a new field `SpeechStatus::refused: Option<String>` holding the first candidate's name. The note: "`<refused label>` could not be used. Speaking with `<label>`." When the saved voice is missing as well, the missing-voice note is shown instead.
- **None was taken.** New `SpeechState::NoUsableVoice`: the engines are dropped and not tried again until speech is switched off and on, as for `NoVoices`. The note: "None of the installed voices could be used. Check Settings > Time & language > Speech, then switch speech off and on." `speaking_with: None` with state `On` no longer happens.
- **No voices.** As today, with the note extended: "No voices are installed. Add one in Settings > Time & language > Speech, then switch speech off and on."
- **Settings.** `tts_voice` is never written by this: a refused saved voice stays saved (ADR 0012's rule for a missing one). `tts_enabled` is not changed either.
- **Not changed.** A refused `speak`, `Failed`, the voice picker (usable only in state `On`), and when the list is read.
- **Threads.** Only the speech thread, in the code that runs when speech goes on, the voice changes or the picker opens. No new wait, nothing at shutdown, no Windows type in cv-core.

Tests (cv-core): `voice_order` gives the five steps in order without repeats, then the rest; an empty list gives no candidates; `saved_missing` as in `choose_voice`; `choose_voice` equals the first candidate; `voice_note` for `NoUsableVoice`, for `refused`, for `refused` with `saved_missing`, and the new `NoVoices` text. cv-tts: with a fake backend whose first two voices refuse, the third is set and `refused` names the first; with all refusing, the state is `NoUsableVoice`.

## Consequences

- The panel never says "Default voice" over an unknown voice again.
- This may be code for a case that never happens: no failing voice has been seen. It is small, and 13.3 is the first real check of the no-voice and odd-voice cases either way.
- A machine whose voices list but cannot speak (a refused `speak`) is still silent with the panel saying On. If 13.3 or the tester meets that, it needs its own ADR.
- Roadmap: this ADR is 13.1b.
