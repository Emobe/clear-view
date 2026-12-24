# 0039: Speech is on by default

Status: Accepted
Date: 2026-12-24
Item: 13.1
Supersedes: none (no ADR states the default; it changes Invariant 6 in CLAUDE.md and one sentence of docs/PRODUCT.md, see Decision)

## Context

Roadmap 13.1: "this item turns speech itself on by default". docs/PRODUCT.md stage 5 (Release) says "speech on by default".

- `AppState::default()` has `tts_enabled: false` (crates/cv-core/src/lib.rs). Invariant 6 guards that line.
- `AppState` is `#[serde(default)]` and the saver writes every field but `enabled`. So any settings file a build has written already holds `tts_enabled`, and a changed default reaches only a machine with no settings file, or one whose file was invalid (`settings::load_from` moves it to `settings.json.bad` and uses defaults).
- `settings::load()` returns only an `AppState`; nothing tells the app that defaults were used.
- Starting with speech on is not a new path: a saved `true` already starts the engines at launch (`sync_settings` in crates/cv-tts/src/speech.rs) and the focus, hover and reader threads read from then on.
- Switching speech on says nothing today (no wording for it in cv-core; app only logs `[keys] speech on/off`). Speech off cannot speak. The key is Ctrl+Alt+Shift+S (`hotkeys::DEFAULT_BINDINGS`).
- The magnifier always starts off (`enabled` is not saved), so a first launch would have speech on and the magnifier off.
- With speech on, the other speech defaults all apply at once: typing echo Characters, caret speech on, mouse echo Word after 300 ms, Detail at its default, volume 80, rate 50. The code calls several of them "a placeholder until 8.3".
- PRODUCT's rule: "Defaults follow what the tester actually uses (ROADMAP 8.3)". 8.3 is on hold and not written; 9.10 and 9.11 are on hold; 10.5, 11.5 and 12.7 were recorded with no feedback. So there is no tester input for any default.
- docs/PRODUCT.md "Not in v1" says of the speech code: "speech is switched off until the user turns it on, so it can't affect the magnifier". That sentence and stage 5 of the same file disagree once 13.1 is built.
- TESTER.md does not mention speech or its keys.

## Options

1. **Change the default only.** One line and its tests. A new user hears speech with no word on what it is or how to stop it. Back out: one line.
2. **Change the default, keep any saved choice, and say one line on a first launch.** Option 1 plus a "defaults were used" result from the loader, one wording function and one `say` in app. Back out: the same line; the rest is harmless.
3. **Also switch speech on once for existing settings files.** Needs a saved settings version. It overrides a choice a user already made (every file written so far holds `tts_enabled`), and the tester's and the owner's machines would start talking after an update.
4. **Ask on first launch, speech off until answered.** A question in the panel has to be read at 1x by someone with low vision, and it is not "on by default", so it goes against PRODUCT stage 5.

## Decision

Recommendation: **option 2.**

- **Default.** `tts_enabled: true` in `AppState::default()`. Nothing else in the default changes: the echo modes, Detail, volume, rate, hover delay, reading unit, follow and highlight keep their values.
- **Saved choice.** No migration and no settings version. A file with `"tts_enabled": false` stays off; a file without the key (hand-edited) loads `true`.
- **Loader.** `settings::load()` returns `Loaded { state: AppState, fresh: bool }`. `fresh` is true when defaults were used for the whole state: no config dir, no file, or an invalid file. It is false whenever a file was parsed.
- **First-launch line.** When `fresh` and `state.tts_enabled`, app sends one utterance after the speech thread is spawned: `Utterance::new(Kind::Command, wording::first_launch_spoken())`. The text is `"Clearview speech is on. Control, Alt, Shift, S switches speech off."`, built in cv-core. Only with the `tts` feature. It is sent once per process and never on a later switch-on.
- **The line must be heard.** `SpeechHandle::say` is "ignored while speech is off". The step reads the speech thread's loop first: if a request can be handled before `sync_settings` has started the engines, the thread syncs settings before it handles requests on its first pass. No sleep and no retry in app.
- **No voice, or engines failed.** Nothing is spoken; the panel's note is the only sign (ADR 0012, ADR 0041). `tts_enabled` is left as it is.
- **Speech off still means off.** With `tts_enabled` false nothing changes from today. Every speech Verify list keeps its run with speech off; it now starts by switching speech off, or from a settings file with `"tts_enabled": false`.
- **Docs the step changes, with exactly this meaning.** Invariant 6 becomes: "Speech is on by default and a saved choice is kept: `tts_enabled: true` in `AppState`'s default, and a settings file with `"tts_enabled": false` loads with speech off (crates/app/src/settings.rs test `saved_speech_off_stays_off`)." CLAUDE.md "Speech is v1.1" and the crate notes say the same. In docs/PRODUCT.md "Not in v1", "and speech is switched off until the user turns it on, so it can't affect the magnifier" becomes "and since 13.1 speech is on by default; switched off, it can't affect the magnifier". TESTER.md gets the first-launch line and Ctrl+Alt+Shift+S. PRODUCT.md is yours: accepting this ADR approves that one sentence.

Tests: `default_has_speech_on`; `{}` loads `tts_enabled` true; `saved_speech_off_stays_off`; `load` reports `fresh` for a missing file and an invalid file and not for a valid one; `first_launch_spoken` gives the text above; a test that the `Action::ToggleSpeech` binding's label is still "Ctrl+Alt+Shift+S", so the spoken line cannot go stale. Existing tests that assume the default is off are changed to set it.

## Consequences

- A new install speaks from the first focus change, with every echo at its placeholder default. PRODUCT's "defaults follow the tester" rule is not met by this ADR: it keeps the placeholders because nothing else is known. If 8.3 is written later, changing a default is a one-line step each.
- Existing users see no change. A tester who never switched speech on has to press Ctrl+Alt+Shift+S once; TESTER.md has to say so.
- On a first launch the engines start and the audio device opens before the user has done anything.
- The first-launch line is cut off by the first thing the user does (ADR 0013: foreground speech cuts everything). Not changed here.
- Not decided here: saying "Speech on" when it is switched on with the key. Raise it if the tester's week (13.4) asks for it.
- Roadmap: 13.1 is split; this ADR is 13.1a.
