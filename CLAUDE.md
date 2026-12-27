# CLAUDE.md

Guidance for Claude Code in this repository. This file is read at session start only; start a new session after editing it.

Read docs/PRODUCT.md first. It says what v1 is and what it isn't, and it wins if any other doc disagrees with it.

## What this project is

`clear-view` is a screen magnifier (ZoomText alternative) written in Rust, built on a core that a screen reader can use later. Windows is the working target. X11 and Wayland support is planned after Windows v1; keep platform-specific code from spreading (see docs/adr/0004).

It uses DXGI Desktop Duplication for capture, wgpu for rendering and egui for the settings panel. The reader (speech, v1.1, built in and on by default since 13.1a, ADR 0039; a saved choice to switch it off is kept) uses UI Automation plus SAPI; the 8.4 ADR may change the engine.

## Speech is v1.1

Speech is not part of v1 (docs/PRODUCT.md "Speech (v1.1)"). It is built by the speech track, ROADMAP Phases 8 to 13, and work on it started on 2026-10-12.

- Speech work happens only in steps that name it. Every other step does no speech work.
- Speech steps follow ROADMAP "Rules for speech steps": with speech off the magnifier behaves exactly as before (every speech step's Verify list includes a run with speech off); password fields are never spoken and "can't tell" counts as a password field; no UI Automation or MSAA call on the render thread; spoken text is pure logic in cv-core with unit tests; defaults follow the tester's real use (8.3).
- cv-tts is behind the `tts` cargo feature, which is a default feature since 2026-10-15 (your decision): a plain `cargo build` or `cargo run` includes speech and shows the speech controls. Since 13.1a (ADR 0039) speech is on by default (`tts_enabled` true in the default); a settings file with `"tts_enabled": false` keeps it off, and a launch that used defaults for everything says one line (`wording::first_launch_spoken`). A speech-off run now starts by switching speech off, or from a settings file with `"tts_enabled": false`. The feature-off build is `cargo build -p app --no-default-features`; every speech step's Verify list still includes a run with it. Do not touch cv-tts unless a step names it.
- The old reader plan is archived in docs/archive/tts-plan.md; what was kept from it is in docs/STATUS.md "Speech audit (8.1)".

## Working rules

- You are already in the project root. Do not cd anywhere.
- Never merge branches to master, except through `/flow:merge` when I run it. Create branches, commit to them, then stop and wait for explicit instruction.
- After finishing a `/flow:step` or `/flow:adr`, push the branch and open a PR with the `gh` CLI. The `origin` remote is SSH and does not work here, so push over HTTPS with the `gh` credential helper: `git -c credential.helper= -c credential.helper='!gh auth git-credential' push -u https://github.com/Emobe/clear-view.git <branch>`. Then `gh pr create`. Never merge a PR except through `/flow:merge` when I run it; stop once it is open and give me the URL.
- Plan before code on anything non-trivial and wait for approval.
- Do the task given. Do not start the next stage or item on your own.
- When debugging, find the root cause by reading the code. Do not paper over it.
- Before changing architecture, read the ADRs in docs/adr. A change that contradicts an Accepted ADR needs a new ADR first. Never mark an ADR Accepted.
- Completion is recorded only after I run `/flow:approve <number>` following my own testing. Then add the item number to the "Done" list in docs/STATUS.md, move what I verified into "Works", and update docs/NEXT.md for the next item. Do none of that before I run it.
- Context is cleared between commands. End every session with docs/NEXT.md accurate.

## Where things are written down

- docs/PRODUCT.md: what v1 is, who it's for, what is out of scope. Read first.
- docs/STATUS.md: what works, what is missing, findings
- docs/ROADMAP.md: phases and order of work
- docs/adr/: decisions and why
- docs/archive/tts-plan.md: the old reader plan (archived by 8.1); the speech track (v1.1) is ROADMAP Phases 8 to 13
- docs/NEXT.md: the baton between sessions
- Roadmap items are numbered (1.1, 3.1). Commands take the number: `/flow:step 1.1`, `/flow:adr 3.1`.
Commands come from the flow plugin: /flow:next, /flow:step <item>, /flow:adr <decision>, /flow:audit, /flow:approve <item>, /flow:bug

## Model guide

- Set by the command itself: /flow:adr (Opus, high), /flow:next, /flow:approve and /flow:bug (Sonnet, low).
- Opus 5.5, high effort: any /flow:step that touches threads, shutdown, the platform seam, capture, or anything else an Invariant guards.
- Sonnet 5.5: other /flow:step items and bug fixes that follow an Accepted ADR, and /flow:audit.
- If a /flow:step hits the same failure twice on Sonnet, stop and switch to Opus for the retry.

## Build and run

```bash
cargo build
cargo run
cargo build --release
```

When running cargo build, suppress warnings with `RUSTFLAGS="-Awarnings" cargo build` unless specifically debugging a warning. Only show errors.

The tester exe is built with plain `cargo build --release` and no `RUSTFLAGS`: the variable replaces the static C runtime flag in `.cargo/config.toml`. Output is `target\release\clear-view.exe`; TESTER.md goes with it.

The public release exe is built with `scripts/build-release.ps1` (ADR 0055): `cargo build --release --features uiaccess`, copied to `target\dist\clear-view.exe`, its manifest read back with `mt.exe`. It cannot be started from the build folder (error 740): Windows starts it only when it is signed, and normally only from a folder such as Program Files. The gate never uses the feature. `[system] uiaccess yes, integrity high` in the log says it worked.

Windows only for now. Will not compile on other platforms.

Performance: `CV_PERF=1` makes the app print a `[perf]` line a second; `scripts/perf-sample.ps1` samples CPU and GPU of the running app. Method in docs/prototypes/performance.md.

Tracking: `CV_TRACK_LOG=1` makes the caret thread log every event it publishes (`[caret] published …`) and the magnifier log every event it drains and every tracking decision (`[track] …`, roadmap 4.8a). The `[caret] <source> in <exe>` line always gives the rectangle.

Mouse echo: `CV_HOVER_LOG=1` makes the hover thread print one `[hover]` line per rest: the outcome (text, element, none, own, hung, timed out, error, stale), the unit, the program, the point, for `none` why (`blank (N rects)`, or `unnamed <Role> (no text pattern | text refused | blank text)`), `fg ours` when the foreground window is ours (B-006a), and the ms. Never text or names.

Reading a document: `CV_READ_LOG=1` makes the reader thread print `[read]` lines: what each press of the read key did, where reading started, how that was found on a web page (`page start: scrolled 43%, point 2 of 7 (30%), hit`, or `weak`, `none`, `top`, roadmap 12.6b), each chunk (how it was made, guard, UTF-16 units, ms), each sentence's character count, each step (unit, moves, character count, ms), each word looked up (its offset and length, how it was found, its rectangle, ms) and each scroll (roadmap 12.4b), waits for a browser page (`not ready`, then `ready after N tries`, `gave up` or `wait cancelled`, roadmap 12.6a), whether reading went on by itself after a focus announcement (`resumed after a focus announcement` or `not resumed after a focus announcement: <reason>`, ADR 0049), pauses and notes. Never text. `CV_TTS_LOG=1` adds `playing id N` when OneCore's audio starts, so the gap between sentences can be read off, and the `reading session …` states.

### Gate before every PR

All three must pass before a PR is opened. Steps that change only docs skip the gate.

```bash
cargo build
cargo clippy --workspace --all-targets   # 0 warnings
cargo test --workspace
```

### Testing a bug fix (your rules, 2026-12-26)

For the Verify list of a bug fix and for any run of it on the desktop. Where they differ from a rule for steps, such as the run with speech off, these win for bug fixes.

- Before any code, and before the plan: check that the bug shows in the current build, once, the reported case only. If it does not show, stop and say so. A failing unit test does not replace this when the cause rests on what another program does.
- After the fix: test the new build only. If the bug does not show there, it is fixed. Never build or run an old one to compare.
- One browser when the browsers share an engine: Brave stands for Edge and Chrome, which are all Chromium.
- Test the bug itself and what the fix touches, nothing else. Notepad, Wikipedia, speech off and the other step units only when the fix touches them; unit tests cover the other combinations.
- Something unexpected: one quick check that it is real, then stop and say so. It gets its own bug or plan.
- At most three points in the Verify list.

## Crate structure

- `cv-core`: shared types (Frame, AppState, SharedState, PointerShape and PointerLook behind `PointerSource::look`, ADR 0010, DisplayMode, ColorFilter, Interpolation, the hotkey `Action` and `AppState::apply`), pure view math in `geometry` (crop, zoom, lerp, cursor mapping), and core events in `events` (`CoreEvent` with `CaretMoved` and `CaretLost`, `CaretSource`, `AppId`, and the fan-out `EventHub`, ADR 0008), and the tracking policy in `tracking` (`Tracker`: pointer or caret, return threshold, caret margin; roadmap 4.5, run by the magnifier in fullscreen since 4.6 and docked since 4.7), and typing echo in `typing` (ADR 0020, roadmap 10.2a: `KeyStroke`, `TypedKey`, the `TypingGate` password gate, `NO_ECHO`, `TypingEchoMode`, `TypingEcho`; `CoreEvent::KeyTyped`; word echo and the caret rule, roadmap 10.3; caret move speech, ADR 0021, roadmap 10.4b: `NavKey` and its `CaretUnit` table, the gate's navigation barrier rule and `CaretRead` request, `CoreEvent::CaretText` with `HiddenText`, `wording::caret_text`, `tts_caret_echo`), and mouse echo (ADR 0022, roadmap 11.4a: `CoreEvent::PointerText` with `PointerTarget` and `PointerUnit` in `events`, `wording::pointer_text`, `speech::PointerEcho` and `SpeechQueue::pointer_blocked`, `MouseEchoMode`, `tts_mouse_echo`, `tts_mouse_echo_delay_ms`, `Action::CycleMouseEcho`), and reading documents (ADR 0028, roadmap 12.2b: `reading` with `clean`, `sentences`, `sentence_start` and `Session`, which joins sentences across chunks, hands out one at a time and holds the pause and resume rules; `CoreEvent::ReadingText`, `ReadingState` with `ReadProgress`, `ReadingNote` with `ReadNote`; `SpeechQueue::push_reading`, `push_reading_note`, `take_reading_states`; `wording::reading_note`; `Action::ReadToggle` on Ctrl+Alt+Shift+R; `CoreEvent::ReadingStop` with `SpeechQueue::stop_reading`, which ends one session without a silence, roadmap 12.2c), and stepping (ADR 0029, roadmap 12.3a: `ReadUnit` and `tts_read_unit`; `Action::ReadNext`, `ReadPrevious` and `CycleReadUnit` on Ctrl+Alt+Shift+Right, Left and U, answered by the reader thread and app since 12.3b; `reading::sentence_step` and `waiting_moves`; `Session::step_key` and `stepped`; `CoreEvent::ReadingStep`, `ReadNote::Top`, `StepEnd` and `StepSkipped`; `wording::step_text` and `read_unit_spoken`), and word progress (ADR 0030, roadmap 12.4a: `WordSpan`, `ReadProgress::Word`, `SpeechOp::Speak`'s `words`, `SpeechQueue::word`; used by the reader thread since 12.4b), and following the word being read (ADR 0030, 0033, roadmap 12.4b: `CoreEvent::ReadingWord`, `reading::first_word`, `tts_read_follow`, `Tracker::set_follow_reading`, which holds caret and focus events while words come), and following a step (ADR 0034, roadmap 12.4c: `SpeechQueue::push_reading_step`, which reports a step as sentence 0 of its session: started, words, then finished or cut off; `reading::step_lead`), and the mark on the word being read (ADR 0030, roadmap 12.5: `HighlightStyle`, `tts_read_highlight`, `tts_read_highlight_colour`, `tts_read_highlight_thickness`, `AppState::spoken_word_wanted`, `geometry::rect_in_output`), and what cut reading off (ADR 0049, B-020: `ReadProgress::CutOffByFocus`, which the queue reports in place of `CutOff` when focus speech ends a reading session, never for a step; `Session::paused_place`), all with unit tests. Platform-neutral; keep it that way.
- `cv-platform-win`: the Windows backend (ADR 0004). DXGI Desktop Duplication capture (staging texture, CPU readback), DPI awareness, the hotkey thread and its `RegisterHotKey` bindings (with `tts`, raw keyboard input for the silence key and typing echo; keys.rs: the key state, `classify` and the one `ToUnicodeEx` call with bit 2, roadmap 10.2b1, with unit tests), the overlay (overlay.rs: window, render thread and loop, fullscreen and docked placement, cursor hiding, clean exit), and the caret thread (caret/, ADR 0008: the source chain in read.rs, the pure publish and poll logic in tracker.rs with unit tests), and the focus thread (focus/, ADR 0015: the thread in mod.rs, the Windows calls in read.rs, the pure id mapping and read plan in map.rs with unit tests), and the hover thread (hover/, ADR 0022, 0023, roadmap 11.4b: the thread in mod.rs, the rest detector in rest.rs, the Windows calls in read.rs, the IAccessible2 read for LibreOffice in ia2.rs and the hand-written `IAccessibleText` in ia2_iface.rs (ADR 0025, 0027, B-004; shared with `hover_probe` by `#[path]`), the read plan, keys, stale check, IAccessible2 rules and log line in map.rs, with unit tests), and the reader thread (reading/, ADR 0028, roadmap 12.2c: the thread and its `ReaderWaker` in mod.rs, the Windows calls in read.rs, the limits, chunk and guard choices, waiting commands put in order (`orders`), the step loop (`walk`), the wait for a browser page (`not_ready`, `wait_step`, ADR 0035) and log lines in map.rs, and where reading starts on a scrolled page in page.rs (ADR 0036; shared with `read_probe` by `#[path]`), with unit tests), and the range guard those two threads and the focus thread's caret read run before any `GetText` (range_guard.rs: the Windows calls; range_guard/rules.rs: the pure rules with unit tests, shared with `hover_probe` and `read_probe` by `#[path]`; ADR 0031, 0037, 0038, B-013 to B-015), and the pointer shape (pointer.rs: `GetCursorInfo`, one cached `Arc` per cursor handle, one `[pointer]` stderr line per change; pointer_shape.rs: GDI bitmaps to a coverage mask, roadmap 6.2c1). Starts with `#![cfg(windows)]`. Dev-only examples, not shipped: `caret_probe` (roadmap 4.1) reads every caret source, and since 10.4a (ADR 0021) the character, word and line at the caret (shown only when the element says `IsPassword` false) with a `[key]` line per navigation key press (caret moved by 100 ms, settled by 300 ms); `caret_events` runs the caret thread and outlines each reported rect. Both share `examples/common/outline.rs`. `focus_probe` (roadmap 9.1) logs, on every foreground or focus WinEvent, what UI Automation and MSAA say about the focused control (name, role, value, state, window title, ms per source); it withholds any value unless the field is known not to be a password (`cargo run -p cv-platform-win --example focus_probe`). `pointer_probe` (roadmap 6.2a, ADR 0010) logs what `GetCursorInfo` and Desktop Duplication report about the pointer while `MagShowSystemCursor(false)` hides it. `hover_probe` (roadmap 11.1) prints, each time the pointer rests (`--rest`, default 300 ms; `GetPhysicalCursorPos`), the UIA element under it, the character, word and line from the nearest Text pattern's `RangeFromPoint` with whether each unit's rectangles contain the pointer, the value, MSAA's `AccessibleObjectFromPoint`, and whether element and word repeat; text and values only after `value_allowed` on both elements (`cargo run -p cv-platform-win --example hover_probe`). `read_probe` (roadmap 12.2a, ADR 0028), on each Ctrl+Alt+Shift+R (which it registers itself: close clear-view first), prints for the focused Edit or Document the five start points, how each point of a scrolled page was found (roadmap 12.6b; `-- --page` prints only this, twice 3 s apart, with an outline and no text), the paragraph and line there, whether moving by Characters covers the same text, `Move` to the end, and the chunk loop to the end, with the range guard's facts and ms; `GetText` only after the guard (`cargo run -p cv-platform-win --example read_probe`).
- `cv-magnifier`: the platform-neutral magnifier. `Magnifier::tick` (magnifier.rs: pointer follow, layout decisions, lerp, crop, upload and uniform caching, unit-tested with a fake host and renderer); the `OverlayHost`/`Layout` and `CaptureSource` seams and the capture loop; wgpu pipeline (gfx.rs, shader.wgsl, clean_edge.wgsl), which takes raw display and window handles for the panel and for the pan window (a second surface on the same device, sharing the frame and pointer mask textures, ADR 0011, roadmap 7.2c). No `windows` dependency.
- `cv-tts`: reader thread (SAPI, UIA). Built only with the `tts` feature.
- `app`: main.rs wiring, egui settings panel, settings persistence (`settings::load` returns `Loaded { state, fresh }`; when `fresh` and speech is on, main.rs says the first-launch line once, ADR 0039, roadmap 13.1a, as `Kind::Launch`, which focus speech waits behind, ADR 0042; at any other start with speech on it says "Clearview on." (`wording::launch_spoken`, ADR 0043, roadmap 13.1c)). Picks the backend with `#[cfg(windows)] use cv_platform_win as platform;` and has no `windows` dependency.

Only cv-platform-win and cv-tts may depend on `windows`. Check with `cargo tree -i windows@0.62.2 --workspace -e normal --depth 1`.

## Architecture

Threads sharing `Arc<RwLock<AppState>>`:

- **Main thread**: eframe (egui settings panel), always on top. No polling: the panel repaints on input, or when another thread calls `request_repaint()` through `app::RepaintSlot`. Any thread that changes state the panel shows must call it. Each frame the panel clones `AppState` under a read lock and writes back only the fields it changed (app.rs `apply_changes`).
- **Capture thread**: DXGI Desktop Duplication to D3D11 staging texture to CPU BGRA8, stored in `Arc<Mutex<Option<Arc<Frame>>>>`. Switches monitor when the render thread changes `desired_output`.
- **Render thread**: owned by cv-platform-win. Creates the overlay window; its message loop runs `Magnifier::tick` on each 16 ms timer, passing `WinHost` (the `OverlayHost`: window placement and cursor hiding). The loop runs the tick itself on `WM_TIMER`; `wnd_proc` borrows no state, and the magnifier must never be called from inside its own `apply_layout`. Each tick drains the render thread's `EventHub` receiver (enabled or not). In both modes the `Tracker` picks the target (pointer or caret), measuring the view as the window (monitor or panel) divided by the zoom, and the active monitor follows the target. Docked (roadmap 5.2): the panel stays on the primary monitor (the output at (0, 0)) while capture follows the target, unless `panel_follows_monitor` is on, which moves the panel to the target's monitor; the view is sized from the panel's own monitor. `WM_DPICHANGED` is ignored, so the window keeps the physical rect it was given. Docked system-cursor hiding stays on the real pointer. `WM_DISPLAYCHANGE` only sets a flag; the loop re-reads the monitors between ticks (and once more about 1 s later) and calls `Magnifier::outputs_changed` when the list differs (ADR 0009, roadmap 5.4). The tick reads `PointerSource::look` and the shader draws the real pointer shape (recoloured, outlined, ADR 0010, roadmap 6.2c2) at the real pointer, the circle when the shape is unknown, nothing when the pointer is hidden or out of view.
- **Hotkey thread**: spawned by cv-platform-win. `RegisterHotKey` (Ctrl+Alt+Shift+Z toggle, +Up and +Down zoom; no Win-key combos, the shell owns them) reports each press as an `Action`; app applies it with `AppState::apply` and wakes the panel. With `tts` it also reads raw keyboard input (ADR 0014): a lone Ctrl silences speech, and app's `KeyFlags` (two atomics: characters while `AppState::typing_echo_on`, navigation keys while `AppState::nav_keys_wanted`) decide which key downs become a cv-core `KeyStroke` that app passes to `FocusWaker::typed` (ADR 0020, roadmap 10.2b1; ADR 0021, roadmap 10.4c: navigation keys keep Ctrl and Shift, and `ToUnicodeEx` runs only while characters are wanted). No character is ever logged.
- **Caret thread**: spawned by cv-platform-win (`spawn_caret_source`, ADR 0008). MTA COM, no window, no UIA event handlers, UIA timeouts lowered to 500 ms. Wakes on out-of-context WinEvents (foreground, focus, caret show, hide and move) and reads msaa → uia → gui → focus rectangle; polls at 20 Hz only after uia or the focus rectangle answered, until focus or foreground changes. Publishes `CaretMoved` and `CaretLost` to the `EventHub` only on change and logs `[caret]` lines. app shuts it down after the overlay; it changes nothing system-wide.
- **Focus thread**: only with the `tts` feature; spawned by app through cv-platform-win (`spawn_focus_source`, ADR 0015). MTA COM, no window, no UIA event handlers, its own `CUIAutomation8` with the same 500 ms timeouts. Hooks foreground and focus WinEvents; a cv-core `FocusFilter` decides when to read. Reads only while `tts_enabled` is true and never when the foreground window is ours: one cached UIA call (no value), MSAA from the newest event, values only after `focus::value_allowed`, then `focus::merge`; publishes `FocusChanged`. A UIA timeout marks the window hung until the foreground changes. Since 9.6c3 (ADR 0018) the reading also carries the foreground window's key and the inner dialog that holds the focus (`focus/inner.rs`: the `GA_PARENT` chain, then one `NormalizeElementBuildCache` in XAML content); dialog text is cached per (window, dialog) pair and one dialog read is limited to `DIALOG_MS`. `[focus]` stderr lines (`CV_FOCUS_LOG=1` adds control names and per-read timings, never values). While `AppState::typing_echo_on`, it runs the strokes through cv-core's `TypingGate` (every WinEvent with its `dwmsEventTime`, every merged reading, forced reads when the gate asks, our own foreground checked directly) and publishes what passes as `KeyTyped` (roadmap 10.2b1; `CV_FOCUS_LOG=1` adds a `[keys] typed <kind>` line per key, never the character). The gate also runs while only caret echo is on (`AppState::nav_keys_wanted`); when it asks for a `CaretRead` (while `AppState::caret_echo_on`), focus/caret_text.rs reads the character, word or line at the caret (same-call `IsPassword`, Edit or writable Document, same app, `isActive`; then the range is cut to the element's `DocumentRange`, an empty one gives `""` with nothing read, so does a unit that starts after it and is the unit at its end, as at the end of a browser's text box (`at_end_unit`, ADR 0047, 0048), and the range guard runs with at most 32 steps, a refusal being silent, ADR 0038) and publishes `CaretText` (ADR 0021, roadmap 10.4c; `CV_FOCUS_LOG=1` gives a `[focus] caret` line per read, never the text). app wakes it where it wakes speech and shuts it down after the caret thread, before speech.
- **Hover thread**: only with the `tts` feature; spawned by app through cv-platform-win (`spawn_hover_source`, ADR 0022). MTA COM, no window, no hooks, no UIA event handlers, its own `CUIAutomation8` with the same 500 ms timeouts. Sleeps until `AppState::mouse_echo_on()`, then polls `GetPhysicalCursorPos` every 20 ms. When the pointer rests (within 3 px for `tts_mouse_echo_delay_ms`) it reads once: the root window under the point first (ours or none: no UIA call, ADR 0023; hung: skipped), one `ElementFromPointBuildCache`, a Text element within 8 control-view parents, the word or line whose rectangle contains the point when both elements say `IsPassword` false and the range guard allows it (range_guard.rs, ADR 0031, shared with the reader thread and the caret read: the range is split into its last character and the rest; the elements enclosing each part, up to the Text element, all say `IsPassword` false, and of the password fields found under the rest's enclosing element, or the last character's when there is no rest (ADR 0037), at most 16, none overlaps the range), which in a .NET `TextBox` (an Edit whose FrameworkId is `WinForm`, `map::point_crashes`) is looked for by the rectangles of the visible lines and their words, at most 150 ms (logged `via lines`), because `RangeFromPoint` crashes that program (ADR 0054, B-012), with no Text element under a root of class `SALFRAME` (LibreOffice, ADR 0025), the word or line through IAccessible2, in LibreOffice 25.2 or newer (ADR 0027: `IsHungAppWindow`, `AccessibleObjectFromPoint` with an empty child or `CHILDID_SELF`, `QueryService` for `IAccessibleText`, then `map::ia2_chain_check` before anything is asked of the text: no document in the MSAA chain is `ia2 not document` and the element is spoken, and `map::ia2_allowed` needs every state read and none `PROTECTED`; then the character under the point and `textAtOffset`; U+FFFC refused; no timeout, no retry); with no Text element, or a .NET `TextBox` where no word looked at had a rectangle (ADR 0054), and an Edit under the point whose cached `IsPassword` is false (`map::value_echo_allowed`, ADR 0026), its value (one `GetCurrentPropertyValue(UIA_ValueValuePropertyId)`, cut at `VALUE_MAX`, logged `via value`); else the element by name, role and password mark (after a refused range, the password field whose rectangle holds the point). Publishes `PointerText` unless the pointer moved or mouse echo was switched while it read. A timeout marks the root hung until the pointer rests over another root. app wakes it with speech and mouse echo changes (panel, Ctrl+Alt+Shift+S, Ctrl+Alt+Shift+M) and shuts it down after the focus thread, before speech.
- **Reader thread**: only with the `tts` feature; spawned by app through cv-platform-win (`spawn_reader`, ADR 0028, roadmap 12.2c). MTA COM, no window, no hooks, no UIA event handlers, its own `CUIAutomation8` with the same 500 ms timeouts. Sleeps in `thread::park` until a command or a hub event; makes UIA calls only after the read key (Ctrl+Alt+Shift+R: start, pause, resume). cv-core's `reading::Session` decides; this thread finds the focused Edit or Document (at most 32 control-view parents up; every element on the way must say `IsPassword` false, else "Password field"), starts at the sentence holding the caret, the pointer (never in a .NET `TextBox`, ADR 0054), the visible part of a scrolled web page, the first visible text or the document's start (ADR 0036, roadmap 12.6b: for a Document only, its scroll percentage, then up to 7 points in the part on the screen by `RangeFromPoint`, the first whose line has a rectangle there, at most 150 ms; at 0% the document's start; places and rectangles only, no text), and reads one chunk per pass (a paragraph; over 2000 UTF-16 units 8 lines; still over, cut), each behind the range guard (range_guard.rs, ADR 0031, at most 32 steps). A refused paragraph is read line by line; when the line at the position does not go on from it, as at the end of a password field in a browser, the next line is taken, else the rest of the paragraph (`map::next_line`, B-017). It publishes `ReadingText` a sentence at a time, the next when speech reports `Started`. app sends every silence (Ctrl and the panel's Stop) to it before speech, and commands go before hub events, so R can tell its own Ctrl. Another foreground window pauses it; a timeout says "Program not responding", any other failed call only logs, after a "Part not read" that was still waiting (`Session::fail`). It never moves the app's caret. When focus speech cuts reading off (`CutOffByFocus`) while the session was still reading, at most 2 s after the key that started or resumed it, with the document's window in front and speech on, reading goes on by itself, once for that key, at the sentence that was cut (ADR 0049, B-020: `map::resumes_after_focus`, `resume_after_focus`); only when the focused element still leads to the same document with the caret where it was, else it stays paused, says nothing, waits for no page and starts nothing afresh (`[read] resumed after a focus announcement, N ms after the key` or `[read] not resumed after a focus announcement: <reason>`). In a window of class `Chrome_WidgetWin_1` whose focus is a Pane with no document, or whose document is empty (its range's ends compare 0, or the compare fails with `UIA_E_ELEMENTNOTAVAILABLE`, as on a blank page: ADR 0050, B-021, `map::document_empty`), the page is not ready yet (ADR 0035, roadmap 12.6a): the thread looks again every 100 ms for at most 2 s after the key press (`Waiting`, `thread::park_timeout`, the session idle), saying nothing, each try from the focused element with the password rule first; Ctrl, a key, another window or speech off cancels it, and after 2 s it says "Nothing to read here". The step keys (ADR 0029, roadmap 12.3b: `ReaderCommand::Step`) pause reading, move from the paused sentence or the last step's unit by `tts_read_unit` (read at each step) and publish `ReadingStep`, or `ReadNote::Top`, `StepEnd` or `StepSkipped`; the unit is followed like a sentence while it is spoken, although the session is paused (ADR 0034, roadmap 12.4c: a Word unit as a whole, scrolling once for each sentence inside the unit, any failed lookup ends it for that step, `rect: None` when it was spoken or cut off and before the next key's UI Automation calls); steps waiting together are done as one, blank units are passed over (200 in a row: "Nothing to read here", and the place moves there), and by Word so is a unit inside a password field, in silence, so a filled field sounds like an empty one (ADR 0053, B-016: `RangeFacts::inside_password`, `map::passed_over`), and a sentence step in a paragraph over 20,000 UTF-16 units moves by a line. R after a step reads on from the start of the sentence there. While the magnifier and either `tts_read_follow` or the highlight are on (`AppState::spoken_word_wanted`) and the document's window is in front (ADR 0030, roadmap 12.4b), it finds the newest word the voice reached (by Characters behind the range guard, else `FindText` in the rest of the sentence) and publishes its rectangle as `ReadingWord`: after the next sentence went to speech, before the next chunk. A word with no rectangle scrolls the document, once a sentence (ADR 0032: the enclosing element's ScrollItem pattern, else the word range's `ScrollIntoView(true)`). A timeout ends that for the sentence only. `rect: None` follows the last rectangle on pause, stop and end, before any UI Automation call, and when following and the highlight are both off or another window is in front. app shuts it down after the hover thread, before speech.
- **TTS thread**: only with the `tts` feature. Owns all COM, UIA and SAPI state (MTA). Keeps `FocusMemory` and cv-core's `TypingEcho` (roadmap 10.2b2), which turns `KeyTyped` into `Kind::Typing` utterances by the saved `tts_typing_echo` mode (the panel's Typing echo selector, or Ctrl+Alt+Shift+K to cycle it, roadmap 10.3), and clears the word on a `CaretMoved` no typed key explains. It queues `ReadingText` as a reading session and `ReadingStep` as a step (ADR 0034), and publishes `ReadingState` (started, the newest word reached, finished, cut off) to the hub at the end of each pass (ADR 0028, 0030). Words come from `SpeechBackend::take_words`: SAPI's word events, or OneCore's cues timed by the audio played. `PointerText` goes through cv-core's `PointerEcho` with the queue's `pointer_blocked` while mouse echo is on (ADR 0022). See docs/STATUS.md "Speech audit (8.1)" and ADR 0003.

## Key design decisions

- **Self-capture prevention**: `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` keeps the overlay out of its own DXGI capture.
- **Overlay flags**: `WS_POPUP | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED`. Clicks pass through, window stays on top.
- **Overlay starts hidden**: created without `WS_VISIBLE`; shown and hidden with `ShowWindow` when the enabled state changes.
- **Smooth follow**: frame-rate-independent lerp in `cv-core::geometry`, `alpha = 1.0 - (1.0 - smooth_speed).powf(dt * 60.0)`.
- **Interpolation**: bilinear or bicubic (Catmull-Rom) in the shader. Colour filters (none, inverted, greyscale, greyscale+inverted) are shader-level.
- **Cursor**: system cursor hidden in fullscreen; the shader draws the real pointer shape at the cursor position in output pixel space (a mask in a second R8 texture, uploaded only for a new shape; size, colours and outline come from the saved `pointer_*` settings, and the `pointer_shape` checkbox switches the shape off for the circle; the circle is also the fallback for an unknown shape). Uniforms are 144 bytes. Cursor and frame coordinates must be in the same space before any layout math.
- **Mark on the word being read** (ADR 0030, roadmap 12.5): the magnifier keeps the last `ReadingWord` rectangle and maps it through the crop each tick; the shader draws a frame outside it, a line below it or its colour at 35% over it, after the colour filter and under the pointer. Style 0 draws nothing. It goes on `rect: None`, after `tracking::READING_FOR` without a word and when the magnifier is switched off. The pan window never draws it.
- **Docked panel** (ADR 0007): the same overlay window, placed with `SetWindowPos` to `geometry::docked_rect` on any of four edges, on top of the desktop. No AppBar and no `ClipCursor`: the work area is never changed and the mouse moves under the panel, which shows that area magnified. The system cursor is hidden while the pointer is inside the panel (`OverlayHost::set_system_cursor`). Panel size is 10–90% of the monitor dimension it spans. Exit (window close, Ctrl+C, console close, panic) shows the system cursor again and destroys the window; there is no work area or clip to restore.
- **Docked pan** (ADR 0011, roadmap 7.2c): while docked and the panel's monitor is the captured one, the pan window over the uncovered part of that monitor shows the captured frame at 1x shifted away from the panel by an offset (`geometry::pan_offset` toward the real pointer, eased at `PAN_EASE`, rounded to whole pixels; margin `PAN_MARGIN` of the uncovered dimension), with the pointer shape at size 1 drawn at the real pointer plus the offset. It shows while the drawn offset is at least 1 (surface drawn first, then `set_pan_visible(true)`); `apply_layout` hides it, so `View` clears its shown flag on every layout change. The system cursor is hidden inside the panel or while the pan shows. The pointer only, never the caret.
- **Display modes**: fullscreen or docked (top, bottom, left, right). Switching is immediate. Ctrl+Alt+Shift+Z toggles on and off in all modes and shows the system cursor when hidden.
- **windows crate**: version 0.62. `D3D11CreateDevice` software param is `HMODULE::default()`, not `None`.
- **Rust 2024 edition**: needs explicit `unsafe {}` blocks inside `unsafe fn` bodies.

## Dead ends: do not retry

- **D3D11 shared device context**: the immediate context is single-threaded and frames never rendered. Use CPU readback (ADR 0001).
- **Mixing screen-space and frame-space coordinates**: convert first, then do layout math.
- **GDI StretchBlt for rendering**: replaced by wgpu for shader support (ADR 0002).
- Reader dead ends are listed in docs/STATUS.md under "Speech audit (8.1)".

## DXGI error handling

| Error | Action |
|---|---|
| `DXGI_ERROR_WAIT_TIMEOUT` | Retry `AcquireNextFrame` |
| `DXGI_ERROR_ACCESS_LOST` | Re-create `IDXGIOutputDuplication` |
| `DXGI_ERROR_DEVICE_REMOVED` | Re-create D3D11 device and all resources |

## Windows crate

Use the `windows` crate (not `winapi` or `windows-sys`). Add new features to the `windows` dependency in the workspace `Cargo.toml`. `RegisterHotKey`, `MOD_CONTROL`, `MOD_ALT`, `MOD_SHIFT` and `VK_Z` are in `Win32::UI::Input::KeyboardAndMouse`, not `WindowsAndMessaging`.

## Workflow config

- Roadmap: docs/ROADMAP.md (also its "Rules for every step" and "Rules for speech steps")
- Scope doc: docs/PRODUCT.md (must not be contradicted; if a request conflicts with it, stop and ask)
- Done list: docs/STATUS.md, section Done
- Bug log: docs/BUGS.md (new with this setup; until now bugs were numbered Findings in docs/STATUS.md, and those keep their numbers)
- Feedback log: docs/FEEDBACK.md (named by ROADMAP 1.8, which creates it; does not exist yet)
- Extra docs to read when relevant: docs/NEXT.md; docs/STATUS.md "Findings" and "Speech audit (8.1)"; docs/prototypes/ (measured results: caret-sources.md, docked-overlay.md, focus-sources.md, performance.md); docs/archive/tts-plan.md (old reader plan, archived); docs/later/text-smoothing.md; TESTER.md (ships with the tester exe)
- Default branch: master
- Hosting: github. The `origin` remote is SSH and does not work here: push over HTTPS with `git -c credential.helper= -c credential.helper='!gh auth git-credential' push -u https://github.com/Emobe/clear-view.git <branch>`, then `gh pr create`. Never merge a PR except through `/flow:merge` when I run it.
- Merge: claude
- Item numbers look like: 1.3, 4.8a, 6.2c1 (letters and digits mark sub-items)
- Branches: step/<number>-<short-name> for items, fix/<bug id>-<short-name> for bugs, adr/<short-name> for phase ADRs, work/<short-name> for free text
- ADR policy: every item that makes a design decision needs an Accepted ADR before it is built. Only mechanical items (rename, copy change, config tweak) skip one. A change that contradicts an Accepted ADR needs a new ADR first.
- Out of scope unless the item names it:
  - Speech work of any kind (ROADMAP Phases 8 to 13, the speech track, v1.1): cv-tts, the focus thread, typing echo, spoken text.
  - Touching cv-tts.
  - docs/PRODUCT.md "Not in v1": keyboard focus tracking, lens, line and freeze windows, Linux, scripting.
  - docs/PRODUCT.md "Needed before public release": UIAccess manifest, signing, installer, clean-install test.
  - docs/PRODUCT.md "Later" and ROADMAP "Speech track: later, not planned here".
  - Starting the next item.
- Plan must also cover:
  - What was checked in the current Microsoft docs and the docs for the pinned crate version, with links (repeated in the PR description).
  - The files to create or change, and any public API change.
  - Thread, shutdown and platform-seam implications (ADR 0004).
  - Anything in the code or an Accepted ADR that conflicts with the item.
  - A short Verify list for the owner to run by hand on Windows.
  - Speech steps: a Verify run with speech off, and a run of the `cargo build -p app --no-default-features` build.
  - If the item is bigger than one branch, numbered sub-items (for example 4.8a, 4.8b) instead of a plan.

## Gate

Run before every commit that touches code, and before reporting an item as ready (same list as "Gate before every PR" above; docs-only items skip it):

```bash
cargo build
cargo clippy --workspace --all-targets   # 0 warnings
cargo test --workspace
```

Speech steps also run `cargo build -p app --no-default-features`.

## Invariants

1. Only cv-platform-win and cv-tts depend on `windows`: `cargo tree -i windows@0.62.2 --workspace -e normal --depth 1` lists no other workspace crate.
2. cv-core, cv-magnifier and app contain no `windows::` path: `grep -rn "windows::" crates/cv-core crates/cv-magnifier crates/app` finds nothing.
3. No `winapi` or `windows-sys` dependency in any Cargo.toml: `grep -n "winapi\|windows-sys" Cargo.toml crates/*/Cargo.toml` finds nothing.
4. crates/cv-platform-win/src/lib.rs keeps `#![cfg(windows)]`.
5. cv-tts is an optional dependency of app, pulled in only by the `tts` feature (crates/app/Cargo.toml `tts = ["dep:cv-tts"]`), and `cargo build -p app --no-default-features` builds.
6. Speech is on by default and a saved choice is kept: `tts_enabled: true` in `AppState`'s default, and a settings file with `"tts_enabled": false` loads with speech off (crates/app/src/settings.rs test `saved_speech_off_stays_off`).
7. No UI Automation or MSAA call on the render thread: `grep -n "IUIAutomation\|IAccessible\|AccessibleObjectFrom" crates/cv-magnifier/src/*.rs crates/cv-platform-win/src/overlay.rs` finds nothing.
8. No UIA event handlers: `grep -rn "Add[A-Za-z]*EventHandler" crates` finds nothing (caret and focus threads wake on WinEvents only; the reader thread on commands and hub events).
9. Password fields are never spoken, and "can't tell" counts as a password field: every control value read in crates/cv-platform-win/src/focus/ passes `value_allowed` first, typed keys pass cv-core's `TypingGate`, text at the caret is fetched only in `guarded_text` in crates/cv-platform-win/src/focus/caret_text.rs, after `element_verdict`, `fit_to_document` (which fetches no text, also where it gives "blank" at the end of a browser's text box, ADR 0047, 0048) and the range guard's `rules::range_allowed` (ADR 0021, 0038), and mouse echo text in crates/cv-platform-win/src/hover/ is fetched only after `map::text_allowed` and the range guard's `rules::range_allowed` (crates/cv-platform-win/src/range_guard.rs, ADR 0031), or, through IAccessible2 in LibreOffice, only after `map::ia2_chain_check`, which runs `map::ia2_allowed` (ADR 0025, 0027), and an Edit's value only after `map::value_echo_allowed` (ADR 0026), and a document's text in crates/cv-platform-win/src/reading/ is fetched only in `guarded_text_to`, after `map::path_allowed` and the same `rules::range_allowed` (ADR 0028, 0031). (check: only partly searchable; read the call sites)
10. No typed character is ever logged: no `eprintln!`, `println!` or log line in crates/cv-platform-win/src/keys.rs, crates/cv-platform-win/src/focus/ or crates/cv-platform-win/src/reading/ prints a character, value or text. (check: read the print sites)
11. Spoken text is built in cv-core with unit tests, not in cv-tts or cv-platform-win. (check)
12. The overlay window keeps `WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT` and `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)` in crates/cv-platform-win/src/overlay.rs, and is created without `WS_VISIBLE`.
13. No AppBar, no cursor clip, no work-area change (ADR 0007): `grep -rn "SHAppBarMessage\|ClipCursor\|SPI_SETWORKAREA" crates` finds nothing.
14. No Win-key hotkeys: `grep -rn "MOD_WIN" crates` finds nothing.
15. No GDI StretchBlt rendering (ADR 0002): `grep -rn "StretchBlt" crates` finds nothing.
16. Capture uses CPU readback through a staging texture, never a D3D11 immediate context shared across threads (ADR 0001). (check)
17. Every exit path (window close, Ctrl+C, console close, panic) shows the system cursor again and destroys the overlay window (PRODUCT principle 2). (check: needs a run)
18. `wnd_proc` borrows no state, and the magnifier is never called from inside its own `apply_layout`. (check)
19. Any thread that changes state the panel shows calls `request_repaint()` through `app::RepaintSlot`; the panel never polls. (check)
20. `uiaccess` is not a default feature (ADR 0055): the `default = [...]` line in crates/app/Cargo.toml does not name it, and neither does any other feature.
