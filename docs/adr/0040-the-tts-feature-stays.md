# 0040: The `tts` cargo feature stays

Status: Proposed
Date: 2026-12-24
Item: 13.1
Supersedes: none

## Context

Roadmap 13.1 says it "may remove the feature, per 8.4 and 8.5". Neither ADR asks for that: 0012 (8.4) says "the `tts` feature (off by default until 13.1) ... stay", and 0013 (8.5) only describes the feature-off build.

- crates/app/Cargo.toml: `default = ["tts"]`, `tts = ["dep:cv-tts"]`, cv-tts optional. A default feature is built unless `--no-default-features` is passed ([Cargo Book, Features](https://doc.rust-lang.org/cargo/reference/features.html)).
- Only app is conditional: 60 `#[cfg(feature = "tts")]` lines, 23 in app.rs and 37 in main.rs. cv-platform-win has no such feature: the focus, hover and reader threads are compiled in both builds and app does not spawn them without `tts`; the speech keys are a run-time flag (`speech_keys`).
- "Follow keyboard focus" (9.9) needs the `tts` build, because the focus thread is spawned only there.
- Invariant 5 requires the feature and that `cargo build -p app --no-default-features` builds. Every speech step builds and runs that build in its Verify list.
- The tester exe is the default build. Nobody is known to use the feature-off build.
- cv-tts holds only Windows engines (SAPI, OneCore, WASAPI). A Linux build of app (PRODUCT "Later") cannot link it as it is. What Linux speech needs is not known.

## Options

1. **Keep it as it is.** Costs: the 60 lines stay, and each remaining speech step builds twice. Keeps a build that proves speech code is absent, and a build of app without cv-tts. Nothing to back out.
2. **Remove it in 13.1.** cv-tts becomes a plain dependency of app under `cfg(windows)`; the 60 lines and `speech_keys` go; Invariant 5, the gate's second build and the rule in ROADMAP "Rules for speech steps" are rewritten. One build to test. Costs: a change across app in the same phase as the tester's week, with nothing the user can see; backing out means putting 60 lines back; app no longer builds without the Windows speech crate.
3. **Keep it now, remove it after 13.4 passes** (a new item 13.5). The same end as option 2 with less risk to the week. Costs: an item planned now on a guess about what Linux and later speech work need.

## Decision

Recommendation: **option 1.** Removing the feature gives the user nothing, and Phase 13 has four items left, so the second build costs little from here. Invariant 5, the gate and the Verify rule stay as written. The feature is looked at again when the tester's week (13.4) has passed or when Linux work starts, whichever comes first, with a new ADR if it is to go.

No code, no tests and no roadmap item come from this ADR. The existing check stays: `cargo build -p app --no-default-features` builds.

## Consequences

- 13.1 changes no Cargo.toml.
- With ADR 0039 the two builds differ more for a new user: the default build speaks at first launch, the feature-off build has no speech controls. A settings file with `tts_enabled` true is ignored by the feature-off build, as today.
- The `cfg` lines keep growing with any later speech work in app.
