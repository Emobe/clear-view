# ROADMAP

Windows v1 only. Read docs/PRODUCT.md first: it says what v1 is and what it isn't, and it wins if this file disagrees with it. Speech (v1.1) is planned in "Speech track (v1.1)" below, and redrawn text (M7) in Phase 14. The toolbar that replaces the settings panel is planned in Phases 15, 17 and 18 (M8 to M10), and Phase 16 compares Clearview with ZoomText. The plan for 2027 is Phases 21 to 26 (M13 to M18). Other work after v1 is listed under "Later" in PRODUCT.md and is not planned here.

Numbered items. Commands take the number: `/flow:step 1.3`, `/flow:adr 2.1`. Status lives in docs/STATUS.md, decisions in docs/adr/. Each phase ends in a state that builds, runs and does not regress the one before. Items marked (ADR first) need an Accepted ADR before any code. Items marked (you) are done by you, not the agent: `/flow:next` tells you what to do, and you run `/flow:approve` with that number once it's done.

## How work proceeds

`/clear`, `/flow:next`, then the command it names (`/flow:adr` or `/flow:step`). A step that needs an ADR stops itself and records why in docs/NEXT.md. You accept ADRs and merge branches; the agent does neither.

## Rules for every step

- No speech work unless the step names it. Steps in the speech track (Phases 8 to 13), in Phases 22 and 26, and 23.3c follow "Rules for speech steps" below. cv-tts stays behind its feature flag and is not touched unless a step names it.
- Any step that uses a Windows API or a crate API checks the current Microsoft docs and the docs for the pinned crate version before writing code. Don't rely on memory. Record what was checked, with links, in the PR description.
- One step, one branch, one PR. If a step turns out bigger than expected, stop and propose sub-items in docs/NEXT.md instead of carrying on.
- Every step ends with a short "Verify" list for you to run by hand on Windows. Nothing goes in STATUS "Works" until you've run it.
- `cargo build`, `cargo clippy --workspace` and `cargo test --workspace` pass before a PR is opened.

## Done before this roadmap

Approved items from the previous roadmap, kept under their old numbers in STATUS.md:

- Old 1.1: old plans and the unused shader moved to docs/archive/ (PR #1)
- Old 2.1: pure view math moved to cv-core::geometry with unit tests (PR #4)
- Old 2.2: settings persistence, JSON in the user config dir (PR #5)

## Existing ADRs

Reviewed against docs/PRODUCT.md on 2026-10-08. Their files are not edited; changes happen through the roadmap items named here.

- 0001 CPU readback for capture: stands. Revisited with numbers at 5.5 and 5.6.
- 0002 wgpu renderer and AppBar docking: the wgpu part stands. The AppBar docking part is replaced by overlay docking; the ADR from 3.2 supersedes it. 0002 notes the overlay already uses WS_EX_TRANSPARENT, WS_EX_NOACTIVATE and WDA_EXCLUDEFROMCAPTURE.
- 0003 Single TTS thread with UIA and SAPI: parked with the reader. Its rule that only the TTS thread owns UIA conflicts with caret tracking in the core; the ADR from 4.3 (0008, Accepted) supersedes that part. The rest (MTA first, plain data over channels, no COM pointers across threads) carries over to the core thread.
- 0004 Platform seams and core boundaries: rewritten in place for v1 scope by 2.1 and Accepted 2026-10-09. Questions 4 to 6 of the old brief (Wayland, Wayland cursor, reader interfaces) are deferred, not answered.

## Phase 0: Clean starting point

0.1 Update docs/STATUS.md for this roadmap: relabel the Done list as "old 1.1, old 2.1, old 2.2", remove "Needs your run" items that only concern speech, and clear any docs/NEXT.md entries that refer to the old roadmap. Move tts-plan.md to docs/later/tts-plan.md (the commands already expect it there) with a one-line note at the top saying it is parked until after v1.
0.2 Put cv-tts behind a cargo feature `tts`, off by default. Without the feature the TTS thread is not started and the TTS controls are hidden in the panel. The tts_* settings fields stay in the settings file so nothing is lost. Verify: no "clear-view ready" on launch; magnifier unchanged.
0.3 Remove the 100 ms repaint thread and the redundant `request_repaint_after` in app.rs, and the comment that gives the wrong cause (STATUS Finding 2). With speech off, the thread has no job. Verify: the panel still updates and hotkeys still work with the panel unfocused.
0.4 Stop taking the AppState write lock every frame in the egui panel: snapshot, edit a local copy, write back on change (Finding 3).
0.5 Fix the build and clippy warnings listed in STATUS.
0.6 Stop tracking clear-view.zip in git and add it to .gitignore.
0.7 Update CLAUDE.md: read docs/PRODUCT.md first; remove the claims that don't match the code (Finding 8: ABM_ACTIVATE, AppBar released on exit); record build, clippy and test as the gate; state that speech is off and out of scope until after v1.
0.8 (you) Delete the merged branches listed in STATUS.

## Phase 1: Tester build 1 (M1)

Goal: something your mum can use for real in fullscreen mode, so feedback starts early.

1.1 Clean exit (Finding 9): closing the settings window stops the render thread, destroys the overlay window, shows the system cursor, removes any cursor clip and releases the work area. Same on panic. Find out and record what happens when the process is killed, and whether anything can be done about it.
1.2 (ADR first) Hotkey scheme: RegisterHotKey combinations vs a low-level keyboard hook (needed for a Caps Lock modifier like ZoomText's); default bindings for on/off, zoom in, zoom out; what happens when a binding is already taken.
1.3 Hotkeys from the ADR: on/off, zoom in, zoom out. A failed registration is shown in the settings window, not only on stdout.
1.4 Zoom range 1x to 20x. `sanitize` currently clamps to 10. Zoom steps for the hotkeys decided in this step and recorded in the PR.
1.5 Readability at 10x and above: add sharp bilinear as a third interpolation mode and a naga test that validates shader.wgsl (ADR 0006); compare bilinear, bicubic and sharp at 10x and 20x, check for shimmer or jitter while smooth-following at high zoom, pick the default. You judge; the agent fixes what you find.
1.6 Display scaling: cursor circle and view line up at 100%, 125% and 150%. Fix if not.
1.7 Tester build: a release build you can copy to the tester's machine by hand, a one-page TESTER.md with the hotkeys and how to quit, and a git tag v0.1.0.
1.8 (you) Tester uses it. Record what's missing or wrong in docs/FEEDBACK.md. Feedback items get added to later phases by you.
1.9 Edge-smoothing mode (ADR 0006): port cleanEdge (MIT, single pass, any scale) as a fourth interpolation mode and measure its cost at 4K. If it fails on anti-aliased text, record why; a multi-pass Super-xBR pipeline then needs its own ADR after ADR 0004. Runs before 1.7 instead if you judge sharp bilinear not good enough for the tester.

## Phase 2: Platform seams

2.1 (ADR first) ADR 0004 with Opus, rewritten in place (see Existing ADRs): boundaries between core (pointer and caret sources, later focus and text), magnifier (capture, render, tracking policy, modes) and the Windows backend (window host, hotkeys, capture). The core's event API must not rule out a reader or per-app scripting later. Also decides when to upgrade wgpu 22 and eframe 0.29. Linux stays possible through the seam, but the ADR does not design the Linux backends or the reader. Its output replaces 2.2 with numbered sub-items.
2.2 to 2.7 replace the single refactor item (Finding 5). None of them may change behaviour; each Verify list uses the regression list in ADR 0004.

2.2 cv-platform-win: new crate absorbing cv-capture unchanged; DPI awareness and `RegisterHotKey` move in from app; the hotkey `Action` and its effect on `AppState` move to cv-core with tests; app drops its `windows` dependency.
2.3 Portable renderer: gfx.rs takes raw display and window handles instead of `HWND`; the Win32 overlay (window, loop, AppBar, cursor clip, cursor hiding, clean exit) and appbar.rs move to cv-platform-win; cv-render drops `windows` and is renamed cv-magnifier.
2.4 Seam traits `PointerSource`, `OverlayHost`, `CaptureSource`; the capture loop moves from main.rs to cv-magnifier behind `CaptureSource`.
2.5 `Magnifier::tick`: the per-tick logic moves out of `on_timer` behind `OverlayHost` and `Layout`, with fake-host unit tests. Stop and propose sub-items if it is bigger than one step.
2.5a Capture survives a lock (STATUS Finding 16): a failed reconnect no longer ends the capture thread; it retries with a short sleep until capture is available again (lock screen, UAC prompt, remote session). Verify: unlock with fullscreen on shows the live desktop, and the view does not slide to the top-left while locked (Finding 15).
2.6 wgpu 22 to 30, naga with it; `bench_modes_4k` before and after.
2.7 eframe and egui 0.29 to 0.36 (needs Rust 1.95 or newer), or 0.35 if 0.36 is too much churn.

## Phase 3: Docked overlay (M2)

3.1 Prototype on a throwaway branch, not merged: a topmost, click-through window excluded from capture (WDA_EXCLUDEFROMCAPTURE) over a live DXGI capture, without AppBar or ClipCursor. The current overlay already sets these styles (ADR 0002), so start from it. Measure whether the overlay's own updates cause extra frames (a known issue on Windows 11 24H2), whether the mouse passes through, and the cost. Write results to docs/prototypes/docked-overlay.md.
3.2 (ADR first) Docked overlay design from the prototype, superseding the AppBar docking part of ADR 0002: window styles, capture exclusion, handling extra frames, what the panel shows when the mouse is under it, panel size limits.
3.3 Overlay docked mode on the primary monitor, top edge only (pending ADR 0007): `SetWindowPos` to `geometry::docked_rect`, no AppBar or ClipCursor for that edge; system cursor hidden while the pointer is inside the panel (`OverlayHost::set_system_cursor`); startup log of the Windows build and MPO support per output. Verify includes whether clicking the taskbar covers the panel.
3.4 All four edges and the panel size setting, limited to 10–90% (pending ADR 0007).
3.5 Remove AppBar docking and ClipCursor (appbar.rs, `update_clip_cursor`, `reposition_appbar`, the `ABN_POSCHANGED` path) (pending ADR 0007). `display_mode` and `panel_size` stay.
3.6 Tester build 2 with docked mode, tag v0.2.0. (you) Before handing it over, read the Windows build and MPO lines on the tester's machine (ADR 0007). Feedback into docs/FEEDBACK.md.

## Phase 4: Caret tracking (M3)

The riskiest part of v1. Every app reports the caret differently, so this phase starts with measurement.

4.1 Caret probe: a small dev binary that logs the caret rectangle from each available source (GetGUIThreadInfo, MSAA caret object, UIA text patterns) once a second. Not shipped.
4.2 (you) Run the probe in Notepad, Word, Chrome, Edge, File Explorer (rename and address bar) and the tester's email app. Record which sources give correct positions in docs/prototypes/caret-sources.md.
4.2a (you) Run the caret probe in desktop Word (body text, a table cell, a header, a long document scrolled down), and in Chrome where it is installed. Record the answering source, the UIA method the probe prints and the costs in docs/prototypes/caret-sources.md. Before 4.8. If Word needs a source outside ADR 0008's chain, that is a new ADR first (pending ADR 0008).
4.3 (ADR first) Caret sources, superseding ADR 0003's rule that only the TTS thread owns UIA (UIA moves to a core thread): which source per app type, fallback order, how the core reports a caret position, and what happens in elevated windows without UIAccess.
4.4 Core: caret source for Windows per the ADR, emitting caret-moved events with a screen rectangle. No magnifier change yet (pending ADR 0008): `CoreEvent` (`CaretMoved`, `CaretLost`), `CaretSource`, `AppId` and a fan-out hub in cv-core with unit tests; the caret thread in cv-platform-win (MTA, no window, lowered UIA timeouts) with the chain msaa → uia → gui → focus rectangle, woken by out-of-context WinEvents and polling at 20 Hz only while the answer came from uia or the focus rectangle; gui converted to physical pixels; `[caret]` log lines. Verify includes Notepad and Explorer rename at 150% scaling.
4.5 Tracking policy as pure logic in cv-core with unit tests: follow the caret while typing, return to the mouse when it moves past a threshold, smoothing between targets. Input is `CaretMoved` and `CaretLost`; the policy decides what part of a `FocusRect` to show (pending ADR 0008).
4.6 Wire the policy into fullscreen mode. The render thread drains its event receiver at the start of each tick (pending ADR 0008).
4.7 Wire the policy into docked mode.
4.8 (you) Run the app list from 4.2 with tracking on, plus Word (4.2a) and an admin Notepad (elevated, ADR 0008 option a). Failures become sub-items of 4.8 (pending ADR 0008).
4.8a Explorer address bar and search box do not move the view (STATUS Finding 21, found in 4.8 on 2026-10-11): find the root cause by reading the code and the `[caret]` log, then fix. ADR 0008 chain i already ends in the focus rectangle for these boxes, so no new ADR is expected.
4.8b Follow the text while typing in the Explorer address bar and search box (STATUS Finding 22, found approving 4.8a on 2026-10-11). Try the uia ranges Finding 22 lists first, with the `caret_probe` or `CV_TRACK_LOG=1`; they stay inside ADR 0008's uia source. If none gives a rectangle, stop: another source is a new ADR (pending ADR 0008).
4.9 Tester build 3, tag v0.3.0. (you) Feedback into docs/FEEDBACK.md.

## Phase 5: Multiple monitors and performance (M4)

5.1 Decide with you how docked mode behaves on multiple monitors: which monitor the panel sits on, and what happens when the mouse moves to another one. Record the decision in the PR or an ADR if it gets complicated.
5.2 Implement 5.1 (Findings 10 and 18). Decided in 5.1: by default the panel stays on the primary monitor and shows whichever monitor the target (pointer or caret) is on; a saved setting, off by default, moves the panel to the target's monitor instead (same edge, same percentage of that monitor). No ADR: no monitor identity is saved, and `Layout::Docked` already names the monitor.
5.3 Mixed display scaling across monitors.
5.4 Monitors connected or disconnected while running (pending ADR 0009): the overlay's `WM_DISPLAYCHANGE` sets a flag, the backend's loop re-enumerates and calls `Magnifier::outputs_changed` when the list differs (once more about 1 s after the last message); the magnifier re-picks the active and primary monitors, rewrites `desired_output`, recreates the frame texture and re-applies the layout; `switch_output` never uses a stale factory. Fake-host tests for removal, primary change, addition and resolution change. Verify includes whether `WM_DISPLAYCHANGE` arrives for a plain plug and unplug.
5.5 Measure CPU and GPU use, idle and while moving, at native resolution and at 4K. Set thresholds with you. Split on 2026-10-10 because the owner cannot run the app for now:
5.5a Measuring tools: an opt-in `[perf]` line (`CV_PERF=1`), `scripts/perf-sample.ps1` for CPU and GPU, and two ignored headless 4K benches (capture copy, GPU upload). Method and matrix in docs/prototypes/performance.md.
5.5b (you) Run the matrix from docs/prototypes/performance.md and send the numbers (4K needs the desktop at 3840x2160, for example NVIDIA DSR). Thresholds are set with you then.
5.5c (you) On hold: proper performance test, later (your decision 2026-10-11, when you approved 5.5b as done for basic purposes without the matrix; you also held off any more performance work, so 5.6 is on hold too): fill in the matrix in docs/prototypes/performance.md on a quiet desktop, fullscreen and docked, still and moving, with the 4K rows if possible, then set the thresholds with you. It settles Finding 4 (24% in the partial run against 100–170% from the 3.1 prototype).
5.6 Fix what 5.5b finds. Likely the per-frame allocation in capture (Finding 4).

## Phase 6: v1 (M5)

6.1 (ADR first) Cursor enhancement: drawing our own enlarged pointer in the magnified view vs changing the system cursor; size, colour (blue default) and outline options.
6.2 Cursor enhancement per the ADR. Split by ADR 0010 into 6.2a to 6.2c, measurement first:
6.2a Pointer probe: a dev-only `pointer_probe` example (not shipped) that hides the cursor with `MagShowSystemCursor(false)` for a few seconds and shows it again, logging what `GetCursorInfo` (flags, handle, shape via `GetIconInfo`) and the duplication's `PointerPosition` and pointer shape report in both states: arrow, over text, over a link, at a resize edge, busy cursor (pending ADR 0010).
6.2b (you) Run the probe and send the output. It decides whether the real cursor shape can be read while hidden (pending ADR 0010).
6.2c Enhanced pointer in the magnified view: the real cursor shape as a coverage mask from the backend (`GetCursorInfo` + `GetIconInfo` on the render thread), drawn by the shader at the pointer with size, fill colour and outline settings, replacing the circle (the circle stays as the fallback when the shape is unknown). 6.2b showed the shape is readable while the cursor is hidden, so ADR 0010's own-arrow fallback is not needed. Split on 2026-10-11 (you approved) into 6.2c1 to 6.2c3 (pending ADR 0010):
6.2c1 Read the pointer shape, no drawing change: cv-core `PointerShape`, `PointerLook { Hidden, Unknown, Shape(Arc<PointerShape>) }` and `PointerSource::look`; cv-platform-win reads `GetCursorInfo`, `GetIconInfo` and `GetDIBits` and converts to a coverage mask (monochrome: drawn unless AND = 1 and XOR = 0; colour: alpha > 0, or AND = 0 if every alpha is 0), deleting the GDI bitmaps every time; `WinHost::look` returns the same `Arc` while `hCursor` is unchanged. The conversion is a pure function with unit tests, and the fake host in the magnifier tests implements `look`. One `[pointer]` stderr line per shape change. Verify (you): move over text, a link, a resize edge and a busy cursor and read the lines; whether an animated cursor changes handle every frame.
6.2c2 Draw it: a second (R8) texture and binding, recreated only when the mask size changes and uploaded only for a new `Arc`; uniforms grow past 48 bytes; the shader draws the mask at the pointer minus hotspot times size, filled, with an outline made by dilating the mask, after the colour filter; `Hidden` draws nothing, `Unknown` keeps the circle, out of view draws nothing. Size, fill and outline are fixed defaults here (blue fill, contrasting outline). Fake-renderer tests for upload only on change and for the three looks. Verify (you), at 100% and 150%: fullscreen and docked, arrow, I-beam, hand, resize and busy, and colour filters leave the pointer alone.
6.2c3 Settings: saved `AppState` fields for pointer size, fill colour, outline width and outline colour (`#[serde(default)]`, clamped in `sanitize`), panel controls, and the `apply_changes` list. Also a checkbox (`pointer_shape`, default on) that switches the magnified pointer between the real shape and the circle (a hidden pointer still draws nothing). Tests for round-trip, clamping, an old file loading and `apply_changes`. Verify (you): each setting changes the pointer live and is kept after a relaunch.
6.3 (ADR first) UIAccess, signing and installer.
6.4 UIAccess manifest and build script: the `uiaccess` feature and build.rs in app, the `[system] uiaccess` line, `scripts/build-release.ps1`, the Invariant (pending ADR 0055).
6.5 Signing. Split by ADR 0056 into 6.5a and 6.5b:
6.5a (you) Choose an OSI-approved licence and add `LICENSE`; buy the signing certificate (pending ADR 0056). (on hold until much later, your decision 2026-12-27; 6.5b, 6.6, 6.7 and 13.2 wait with it, because an unsigned UIAccess exe does not start)
6.5b Signing and checking the signature in `scripts/build-release.ps1` (pending ADR 0056).
6.6 Installer: `installer/clearview.iss`, `mark_running`, `THIRD-PARTY.txt`, the installer step in `scripts/build-release.ps1` (pending ADR 0057).
6.7 (you) Test on a clean Windows 11 install, online, as administrator and as a standard user (list in ADR 0057, pending).
6.9 Sharpen text edges: `sharpen_text` and `sharpen_strength`, the shader, the panel, a bench row. You compare it with Bicubic at 10x and 20x, still and while following, and pick the defaults. Before 6.8 (pending ADR 0058).
6.10 Remove ClearType colour fringes: `remove_fringes`, `load_texel` in the shader, the panel, bench rows. After 6.9, before 6.8 (pending ADR 0059).
6.8 (you) One week of normal use by the tester instead of ZoomText. v1 is done when this passes. It waits for the toolbar (Phases 15, 17 and 18; your decision, 2026-12-31: "Before testers").

## Phase 7: Docked pan (found 2026-10-11)

A gap in docked mode, found by you after 6.2c3: the overlay panel hides its share of the real desktop (25% at a 25% panel) and the unmagnified area does not pan to show it. The mouse can reach under the panel (ADR 0007) and the panel shows that spot magnified, but the normal view of the covered strip is gone. This is the "fake pan underneath it" from STATUS Finding 11, which the overlay design did not deliver. It is a gap in PRODUCT.md v1 Must 2, so it belongs before v1 closes (6.7 and 6.8). The numbering is only an id; run it when you choose.

Wanted: the unmagnified area pans visually, smoothly and continuously as the pointer nears the edge beside the panel, up to the width of the covered strip. It does not jump to show everything at once. Real windows are not moved or resized (the AppBar approach stays rejected, ADR 0007). A second overlay is expected, excluded from capture like the panel, showing a shifted copy of the captured desktop.

7.1 (ADR first, Opus high) Docked pan design, superseding the part of ADR 0007 that leaves the unmagnified area as the plain desktop, and changing PRODUCT.md v1 Must 2 (the ADR step records that change). Questions for it:
- The shifted image and the real desktop disagree by the pan offset. One candidate: leave the real pointer alone and draw our own pointer displaced by the offset (6.2c already draws the shape), so no clicks are forwarded. Does that work, or does it break something?
- What triggers the pan: how near the edge, how fast, and whether it returns when the pointer leaves.
- The range (the covered strip) on all four edges, on several monitors and with `panel_follows_monitor`.
- The magnified panel must keep showing the real desktop, not the shifted overlay: the new overlay must be excluded from capture.
- A constantly presenting overlay and the 24H2 extra-frames issue (ADR 0007); the cost.
- The taskbar, the system cursor hiding rules, and how the tracking policy (pointer or caret target) interacts with the shifted view.
7.2 Build 7.1. Split into sub-items in docs/NEXT.md if the ADR makes it bigger than one step (pending ADR from 7.1). ADR 0011 (Accepted) splits it:
7.2a PRODUCT.md v1 Must 2 wording from ADR 0011; `geometry::uncovered_rect` and `geometry::pan_offset` (pinned push, all four edges) in cv-core with unit tests. No behaviour change (ADR 0011, Accepted).
7.2b The pan window in cv-platform-win: created hidden with the panel's styles and capture exclusion, placed over the uncovered area by `apply_layout`, destroyed in teardown; `OverlayHost::set_pan_visible` and `pan_handles`, recorded by the fake host. Never shown yet (ADR 0011, Accepted).
7.2c The second surface on the same device, the eased whole-pixel offset, show and hide (only while docked and the panel's monitor is captured), the system cursor hidden while panning, and our pointer at 1x at the real pointer plus the offset, in `Magnifier::tick`, with fake-host and fake-renderer tests (ADR 0011, Accepted).
7.3 (you) Verify by hand on all four edges: the covered strip is reachable by panning, the pan is smooth, clicks land where the pointer is drawn, and exit leaves nothing behind.

## Speech track (v1.1)

Speech is the next release after v1 (v1.1). It does not change the v1 gate. It is built in stages, each ending in a tester build, so the tester can use one stage while the next is built. Order: what's on the window and what has focus, then typing, then the pointer, then reading whole documents.

### Rules for speech steps

Since 8.2, these apply to speech steps in place of the blanket "No speech work" in "Rules for every step". All other rules stay.

- Speech work happens only in steps that name it. With speech switched off, the magnifier behaves exactly as before. Every speech step's Verify list includes a run with speech off.
- Password fields are never spoken: no characters, no words, no length. Use the field's password property, and treat "can't tell" as a password field.
- No UI Automation or MSAA call runs on the render thread. A hung or slow app must not freeze the magnifier or stop speech from being silenced.
- The text that gets spoken (built from a control's name, role, state and value) is pure logic in cv-core with unit tests, so wording can change without touching Windows code.
- Defaults follow what the tester actually uses (8.3), not what ZoomText ships with.

## Phase 8: Speech groundwork

8.1 Audit what exists: docs/later/tts-plan.md, ADR 0003, the cv-tts crate and the tts_* settings fields. Record in docs/STATUS.md what is reusable, what conflicts with later decisions (UIA now lives on the core caret thread; ADR 0004's core event API), and what should be deleted. No code changes. Move tts-plan.md to docs/archive/ once its useful parts are recorded.
8.2 Update docs/PRODUCT.md: move speech out of "Later" into a "Speech (v1.1)" section listing the stages in this track and what stays later ("Later, not planned here" at the end of this track). Update CLAUDE.md and the rules list as above.
8.3 (you) Write down how the tester uses ZoomText's speech today, in docs/prototypes/zoomtext-speech-usage.md: which echo modes are on (typing, mouse, program), voice and rate, which hotkeys she uses (for example Ctrl to stop speech), and what annoys her.
8.4 (ADR first) Voice engine: SAPI 5, OneCore voices through Windows.Media.SpeechSynthesis, or both; how voices are listed and chosen; rate, volume and pitch ranges; what happens with no voices or a voice that's been removed; audio output device. Check whether Windows natural (Narrator) voices can be used by third-party apps. As of October 2026 the NaturalVoiceSAPIAdapter project says Microsoft hasn't allowed this and that its adapter can stop working after updates: https://github.com/gexgd0419/NaturalVoiceSAPIAdapter. Decide whether cv-tts is kept, rewritten or replaced.
8.5 (ADR first) Speech pipeline: queue, priorities and interruption (what cuts off what), which thread talks to the engine, how speech receives events from the core, and timeouts for hung apps. Supersedes ADR 0003 where they disagree.
8.6 (ADR first) Speech hotkeys: revisit the scheme from 1.2 now that many more bindings are coming; whether to add a Caps Lock modifier like ZoomText's; how a single Ctrl press is detected to silence speech without breaking Ctrl shortcuts in other apps; default bindings for every command in this track. ADR 0014 (Accepted) splits it into 8.6a and 8.6b, which run after 8.8a and before 8.8b:
8.6a cv-core `hotkeys`: `Key`, `Chord`, `Binding`, `DEFAULT_BINDINGS` (the three magnifier bindings and speech on/off) and the lone-Ctrl `SilenceKey` rule, with unit tests; cv-platform-win registers from the table instead of its own `BINDINGS`, and the magnifier hotkeys behave as before. No raw input yet (ADR 0014, Accepted).
8.6b Raw input silence and the speech on/off chord in cv-platform-win, behind a `speech_keys` flag that app sets only with `tts`: a message-only window registered for raw keyboard input with `RIDEV_INPUTSINK`, `WM_INPUT` fed to `SilenceKey`, Ctrl+Alt+Shift+S registered, the `Win32_UI_Input` feature; app logs both actions and applies speech on/off. Verify: a Ctrl tap or hold logs silence once; Ctrl+C, Ctrl+V and Ctrl+click still work; AltGr on the UK layout; an admin Notepad in the foreground (recorded); a build without `tts` registers no raw input and behaves as before (ADR 0014, Accepted).
8.7 Engine per 8.4: speak a string, stop, list voices, set voice, rate and volume. The panel's speech controls come back when the `tts` feature is on: speech on/off, voice, rate, volume and a "Test voice" button. Verify: test voice speaks and can be stopped; with the feature off, nothing changes. ADR 0012 (Accepted) splits it:
8.7a cv-core: the neutral rate (0 to 100, 50 normal) and volume mapping for SAPI and OneCore, and the voice-choice rules (no saved voice, saved voice missing, no voices), with unit tests. No Windows code (ADR 0012, Accepted).
8.7b cv-tts rewrite with the SAPI backend: speak, stop, list voices, set voice, rate and volume; the UIA parts and the startup phrase deleted. Checked through a dev example, not wired to the panel (ADR 0012, Accepted).
8.7c cv-tts OneCore backend (`Windows.Media.SpeechSynthesis`) with WASAPI playback on the default device, and one voice list across both engines. Same dev check (ADR 0012, Accepted).
8.7d Panel speech controls with the `tts` feature on: speech on/off, voice (with the missing-voice and no-voices states), rate, volume, "Test voice". Verify: test voice speaks and can be stopped; with the feature off, nothing changes (ADR 0012, Accepted).
8.8 Pipeline per 8.5 and hotkeys per 8.6: speech on/off and silence. Verify: a long sentence stops at once on silence; the magnifier stays smooth while speaking. ADR 0013 splits it, and 8.8a and 8.8b come before 8.7d, because "Test voice" speaks through the speech thread (ADR 0013, Accepted):
8.8a cv-core `speech`: `Utterance`, `Kind`, `SpeechQueue` (foreground and background levels, batches, silence, pointer expiry, the late-event rule, utterance ids and stale "finished" reports), `utterances_for` (returns nothing yet), `EventHub::subscribe_with_wake`, and `Action` variants for silence and speech on/off. Unit tests. No Windows code (ADR 0013, Accepted).
8.8b cv-tts speech thread and `SpeechHandle` on the 8.7b and 8.7c backends: one Win32 wait over commands, core events, SAPI and WASAPI; engines created when speech is first turned on; the stop path; engine timeouts; shutdown. app wiring behind `tts`, with silence and on/off on the 8.6 bindings. Verify: a long sentence stops within about 100 ms of silence (`[tts]` log timestamps); the magnifier stays smooth while speaking; speech off and the feature off change nothing (ADR 0013, Accepted).
8.9 Speech settings persist. Reconcile the old tts_* fields with the ADRs; an old settings file still loads.

## Phase 9: Focus and program echo (speech stage 1)

Goal: hear what has focus and which window you're in. Everything after this builds on it.

9.1 Focus probe: extend the caret probe from 4.1, or add a dev binary, that logs on every focus change the control's name, role, value, state and window title from UIA and MSAA. Not shipped.
9.2 (you) Run the probe in the 4.2 app list plus Settings, a Save As dialog, the Start menu, the taskbar and desktop icons. Record what each source gets right in docs/prototypes/focus-sources.md.
9.3 (ADR first) Focus events in the core: sources and fallback order per app type, what an event carries, filtering duplicate and noisy events, and how it shares UIA with the caret thread.
9.4 Core focus events per 9.3. No speech yet. Unit tests for the filtering logic. ADR 0015 splits it:
9.4a cv-core `focus`: the `FocusChanged` event and its plain-data types, `value_allowed` (the password rule, moved from the probe), `merge` of the UIA and MSAA readings, and `FocusFilter` (settle, newest only, stale readings, duplicates, unreadable windows); the tracking policy ignores focus events. Unit tests. No Windows code (ADR 0015, Accepted).
9.4b cv-platform-win focus thread: MTA, its own `CUIAutomation8` with 500 ms timeouts, foreground and focus WinEvents, reads only while speech is on and never in our own process, one cached UIA read, MSAA from the newest event, values only after the password rule, role mapping with tests, hung windows, `[focus]` lines and `CV_FOCUS_LOG`; app spawns it with `tts`. Verify includes a Save As from a non-elevated Notepad, Task Manager, a password field, the settings panel, a run with speech off and one with `--no-default-features` (ADR 0015, Accepted).
9.5 What gets spoken for a focused control, as pure logic in cv-core with unit tests: name, role, state and value, at two or three verbosity levels decided with you. Wire it to speech.
9.6 Window and dialog changes: speak the title when the foreground window changes, and the dialog's text when a dialog opens. Split on 2026-10-25 (your decision): the title is pure cv-core logic, the dialog text needs a new read that nothing has measured. Order spoken: title, then the dialog's text, then the focused control (ADR 0013's batch). The title is spoken at every verbosity level.
9.6a Speak the window title (cv-core only, no Windows code): `utterances_for` returns a batch when `window_changed` is true, the title first and then the control; `control: None` speaks the title alone; the title is flattened and cut at a word; a title equal to the control's name is said once; a nameless window says nothing. Unit tests. Verify: Alt+Tab between Notepad, Explorer and Brave, Save As, Task Manager, a run with speech off and one with `--no-default-features`.
9.6b Speak a dialog's text (cv-platform-win focus thread and cv-core): `WindowInfo` gets a plain-data dialog-text field (ADR 0015 allows this without a new ADR); the focus thread treats the foreground window as a dialog from UIA `IsDialog`, class `#32770` or MSAA role `dialogue`, reads only its static text (never an Edit's value), only when the window changes, capped, with timeouts marking the window hung as today; wording speaks title, text, then control; `CV_FOCUS_LOG` shows what was read. Stop and raise `/adr 9.6b` if the Verify run shows neither source gives usable text in common dialogs, or the read needs more than ADR 0015's "one cached read". Not measured before this step: a message box, a UAC prompt, a Settings `ContentDialog` (no foreground change, so `window_changed` is not its trigger). The read does need more than one cached read (a walk of the dialog's tree), so `/adr 9.6b` was raised before the step: ADR 0016 (Accepted) splits it:
9.6b1 cv-core: `DialogNode`, `focus::dialog_text` (only non-focusable `Text` nodes; the label, group and duplicate rules; an incomplete walk gives nothing; a focusable node's name never comes out), `WindowInfo::dialog_text`, the constants, and wording that speaks title, dialog text, then control in one batch at every verbosity level. Unit tests. No Windows code (ADR 0016, Accepted).
9.6b2 cv-platform-win focus thread: the dialog check (class list, else UIA `IsDialog`, once per foreground window), the bounded UIA walk (children only, containers entered, lists, trees, documents and toolbars never; `DIALOG_CALLS`, `DIALOG_DEPTH`, `DIALOG_NODES`), the MSAA fallback for `#32770`, password nodes' names emptied, the per-window cache, the hung rule, the `CV_FOCUS_LOG` line. Verify: a message box, a task dialog, Save As, a property sheet, a dialog from an elevated Notepad, Notepad's "save changes" prompt and a Settings dialog (record whether the foreground changed), ms per dialog, a run with speech off and one with `--no-default-features` (ADR 0016, Accepted).
9.6c (ADR first) Title and dialog text for a dialog that takes focus without becoming the foreground window, and for a prompt inside a window (STATUS Findings 31 to 34): which window the title and the dialog check key on (the top-level window of the focused control, not only the foreground window; ADR 0015 ties `window_changed` to a foreground WinEvent), how an in-window dialog is found (ADR 0016 D3), what a property sheet's pages give, and whether the MSAA walk's 0.3 to 0.4 s is cut. Supersedes ADR 0015 and 0016 where they disagree. Split into sub-items by the ADR. Verify, once built: Explorer's "Replace or Skip Files", Notepad's "save changes" prompt, a file's Properties, Save As (should not get slower), a run with speech off and one with `--no-default-features`. ADR 0017 (Accepted) splits it:
9.6c1 Probe, dev only (`focus_probe`, no app change): per event a `gui` line (`GetGUIThreadInfo(0)` `hwndFocus` and `hwndActive`, and `hwndFocus`'s root with class, title and program when it is not the foreground window), the dialog-class windows between the focus window and its root, and the focused element's `FrameworkId` and nearest `IsDialog` ancestor by `NormalizeElementBuildCache` (name, type, framework, ms). (you) Run it on Explorer's "Replace or Skip Files", Notepad's "save changes" prompt, a file's Properties (open, Tab into the page, Ctrl+Tab), Save As, a Settings dialog and Alt+Tab; results in STATUS and docs/prototypes/focus-sources.md. Stop and raise ADR 0017 again if "Replace or Skip"'s `hwndFocus` root is the foreground window, or neither the Win32 chain nor Normalize finds Notepad's prompt (ADR 0017, Accepted).
The 9.6c1 run fired the first stop condition (STATUS Findings 35 to 38), so ADR 0018 (Accepted) replaces 0017's read window with the foreground window plus a window key and rewrites 9.6c2 and 9.6c3. 0017's versions of them are not built.
9.6c2 cv-core: `Reading::window_key` (the foreground window) and `dialog_key` (the inner dialog; both opaque, not in the event), `WindowInfo::dialog_name`, `FocusChanged::dialog_changed`, the filter rules (`window_changed` on a foreground WinEvent or a new window key; `dialog_changed` when the dialog key changes inside the same window; the duplicate rule compares both keys), wording (title, dialog name, text, control; a dialog name the title contains is dropped; a piece ending in `:` joined by a space), `DIALOG_MS`. Unit tests. No Windows code (ADR 0018, Accepted).
9.6c3 cv-platform-win focus thread: the window key, `CV_FOCUS_LOG` lines for each foreground WinEvent and for a focus event whose root is not the foreground, the inner dialog (the `GA_PARENT` chain from `GetGUIThreadInfo(0).hwndFocus` only when its root is the foreground window, then `NormalizeElementBuildCache` on `IsDialog` only when the focused element's framework is XAML or WinUI; a failure that is not a timeout is no inner dialog), nested dialogs not entered by the walk, the per-(window, dialog) cache, `OperationStatusWindow` as a dialog class, the dialog line's timing split, `DIALOG_MS`, the `#32770` early switch to MSAA, STATUS Finding 29 (a UIA `Pane` of class `#32769` is no reading). Verify: "Replace or Skip Files" (and whether its foreground event came), Notepad's "save changes" prompt, a file's Properties (title, page name and text, control; Ctrl+Tab speaks the new page; OK says only the button), Save As (not slower; ms from the log), Alt+Tab and a combo box drop-down (no extra titles), no "Desktop 1", a Settings dialog if one comes up, a run with speech off and one with `--no-default-features` (ADR 0018, Accepted).
9.7 Menus, list and tree items, tabs, checkboxes and radio buttons: position ("3 of 7"), checked state, expanded state. Split into sub-items if large.
9.8 Reading commands on hotkeys: read window title, repeat focused item, read the whole active window or dialog in order. Split on 2026-11-02, because the third command needs a read that no Accepted ADR bounds (ADR 0016 limits only a dialog's text walk, and ADR 0015 leaves reading text to Phases 10 and 12). The chords are already decided by ADR 0014: Ctrl+Alt+Shift+T (title), +F (repeat focused item), +W (read the active window or dialog), each registered from the step that adds its `Action`:
9.8a Read the window title and repeat the focused item (cv-core, cv-tts, app; no cv-platform-win change): `Action::ReadTitle` and `Action::RepeatFocus` as speech bindings on T and F (ADR 0014); `ReadCommand` and a pure `FocusMemory` in cv-core `speech` that keeps the window and control of the last `FocusChanged` the speech thread saw, with wording for each command as `Kind::Command` utterances at the current detail level (the title is the 9.6a title; the item is the 9.5 and 9.7 phrase); `SpeechHandle::read` and a `Command::Read` in cv-tts; app sends the action to the speech thread. Nothing new is read from UI Automation or MSAA: a command speaks what the last focus event carried, so it can be a little stale (a text box whose value changed since it was announced), and a fresh read would need a request to the focus thread, which is not built here. Unit tests. Verify: T says the title of Notepad, Explorer, Brave, Save As; F repeats the control just announced (and a radio button, list item and tab as in 9.7); a Ctrl tap silences it; with nothing focused, T and F say so; password field: F says only the role; a run with speech off (in a `tts` build the chords are still registered, so other apps lose them, but they log `[keys]` and speak nothing; turn speech on again and T names the current window) and one with `--no-default-features` (no speech chords are registered).
9.8b (ADR first) Read the whole active window or dialog in order (Ctrl+Alt+Shift+W): what the walk visits and in what order (a dialog's text and controls; a window's panes, lists, documents and toolbars, which ADR 0016 never enters), its bounds (nodes, depth, time, characters spoken), how a command asks the focus thread for the read (a request channel into a thread that today only wakes on WinEvents and `wake()`), whether a second press or the silence key stops it, the password rule for every node, and what it speaks for a document or a Terminal buffer (Phases 10 and 12 own text reading). The cached dialog text of 9.6b can answer "read the dialog" with no new read; the ADR decides whether that is enough for dialogs and what is new for windows. ADR 0019 (Accepted) splits it:
9.8b1 cv-core: `CoreEvent::WindowRead` (the press time, app, window, nodes in tree order, `ReadOutcome` Complete, Cut or Unreadable) and `DialogNode::states`; the `Tracker` arm that ignores it; `describe`; the `WINDOW_*` constants; `wording::window_read_utterances` in `utterances_for` (title, inner dialog name, then each node: text by the label and duplicate rules, controls by their phrase with no value, panes and unnamed nodes silent, a password node by its role only, a document, text box or Terminal by name and role only; "More not read" when cut; cached dialog text when unreadable; at most `WINDOW_UTTERANCES`, all `Kind::Command`). Unit tests. No Windows code (ADR 0019, Accepted).
9.8b2 cv-platform-win and app: `Action::ReadWindow` on Ctrl+Alt+Shift+W (ADR 0014), `FocusWaker::read_window` with a press-time slot, a `WM_APP` request taken in the focus thread's `pump` (only while speech is on), the window walk from the inner dialog or the foreground window (a second enter rule in walk.rs: toolbars, menu bars, status bars, tab lists and focusable containers entered; lists, trees, tables, documents, text boxes, combo boxes, menus and nested dialogs never), state properties in the node request and no value anywhere, `WINDOW_CALLS`, `WINDOW_DEPTH`, `WINDOW_NODES`, `WINDOW_MS`, MSAA for `#32770`, the stale and hung rules, the `CV_FOCUS_LOG` line. Verify: Notepad, Explorer, a Brave page, Windows Terminal, Settings, Save As (ms, whether cut), a message box, a Properties page, a password field, Ctrl and Tab during a read, W twice, a run with speech off and one with `--no-default-features` (ADR 0019, Accepted).
9.9 Magnifier follows keyboard focus using the same events, with a setting to turn it off. Skip this and move it to "Later" if you'd rather keep this track to speech only.
9.10 (you) Run the app list with program echo on. Failures become sub-items of 9.10. (on hold)
9.11 Tester build with speech stage 1, next minor tag. TESTER.md gets the speech hotkeys. (you) Feedback into docs/FEEDBACK.md. (on hold)

## Phase 10: Typing echo (speech stage 2)

10.1 (ADR first) Typing echo: where typed input comes from (keyboard hook, UIA text events, or both); characters, words or both; shortcut keys; dead keys and the UK layout; Backspace and Delete; how the password rule is enforced.
10.2 Character echo. Verify includes a browser login form and an app's password field: nothing about the password is spoken. Split by ADR 0020:
10.2a cv-core `typing`: `KeyStroke`, `TypedKey` (character-free `Debug`), the `TypingGate` password gate with an injected clock (`HOLD`, the message-time drop rule, the barrier and its forced read, `READING_MAX`, only `Password::No` passes, the no-echo list for terminals and remote sessions, foreground-is-ours, one `Break` per dropped run, 64 cap); `CoreEvent::KeyTyped`, `describe`, the `Tracker` arm that ignores it; the saved `tts_typing_echo: TypingEchoMode` (Off, Characters, Words, Both; default Characters); `TypingEcho` for Characters (character names, dead-key composition, Backspace, Delete, Enter). Unit tests. No Windows code.
10.2b1 cv-platform-win: first check that raw input sees keys with an elevated Notepad in front (stop and record if not); then the hotkey thread's key state and `ToUnicodeEx` translation (bit 2 only, the foreground layout), `wanted()` and `on_key`, `FocusWaker::typed` with a bounded queue, the gate on the focus thread with the forced read and the foreground check, publishing `KeyTyped`; a `[keys] typed <kind>` dev log in app, nothing spoken yet.
10.2b2 app and the speech thread: the wanted `AtomicBool`, the speech thread's `TypingEcho`, the panel selector. Verify per ADR 0020: Notepad, Brave, Settings search echo; a login form's and an app's password field speak nothing, including Tab then typing at once; Terminal, an `ssh` or `runas` prompt and a remote desktop window speak nothing; AltGr on the UK layout; a dead key; Caps Lock; Ctrl shortcuts and the settings panel silent; Task Manager silent; speech off and `--no-default-features` as before.
10.3 Word echo. Word boundary logic in cv-core with unit tests. Per ADR 0020: Words and Both, the word cleared by navigation keys, breaks, focus changes and a caret move with no stroke shortly before it (on stroke times), and the Ctrl+Alt+Shift+K cycle binding.
10.4 Decide with you what moving the caret speaks (arrows, Home, End, Ctrl+arrows: character, word or line). Implement it. Needs a read of the text at the caret, which nothing does today, so ADR 0021 (Accepted) splits it:
10.4a Probe, dev only: `caret_probe` prints, only when the element says `IsPassword` false, the character, word and line at the caret (capped), the control type, `ValueIsReadOnly`, `isActive`, the method and the ms. (you) Run it in a non-elevated Notepad, your admin Notepad, Brave's address bar, a Brave page's text box, a Brave page with no edit box focused, Explorer's address bar, Settings search, Word if installed and a Brave password field; results in STATUS and docs/prototypes/caret-sources.md. Stop and raise ADR 0021 again if the non-elevated Notepad gives no text, or nothing tells a read-only page from an edit box.
10.4b cv-core: `NavKey` in `TypedKey::Navigation`, the key-to-unit table, the gate's navigation barrier rule and caret read request (last per poll), `CoreEvent::CaretText` (no text in `Debug` or `describe`), the `Tracker` arm, wording (character names, "blank", word trimming, `CARET_LINE_MAX`), `tts_caret_echo` (default on, saved), `utterances_for` as `Kind::Caret`. Unit tests. No Windows code.
10.4c cv-platform-win and app: `classify` keeps Ctrl and Shift on navigation keys, `chars_wanted` and `nav_wanted`, the caret text read on the focus thread (same-call `IsPassword`, editable text only, same app, `isActive`), the `[focus]` line without text, the panel checkbox. Verify per ADR 0021: Notepad, Brave and its address bar by character, word and line; holding Down; Shift+arrows silent; a page with no edit box, lists, a password field, Terminal and your admin Notepad silent; the checkbox against typing echo both ways; a Ctrl tap; speech off and `--no-default-features` as before.
10.5 (you) App list run. Tester build, next minor tag. Feedback into docs/FEEDBACK.md.

## Phase 11: Mouse echo (speech stage 3)

11.1 Pointer probe: log what UIA returns for the word, line and element under the pointer. Reuse the 9.1 probe.
11.2 (you) Run it in the app list. Record results in docs/prototypes/pointer-text.md.
11.3 (ADR first) Mouse echo: hover delay; word, line or element; not repeating the same text; fast pointer movement; what happens over our own docked panel and during docked pan; how it shares the queue with program echo.
11.4 Mouse echo per 11.3: off, word and line modes, with a hotkey to cycle them.
11.4a cv-core: `CoreEvent::PointerText` (`PointerTarget` Text or Element, `PointerUnit`, opaque `key`; no text or name in `Debug` or `describe`), the `Tracker` arm, `wording::pointer_text` and `mouse_echo_mode_spoken`, `speech::PointerEcho` (repeats suppressed by spoken key only), `SpeechQueue::pointer_blocked`, `MouseEchoMode` (Off, Word, Line; default Word) and `tts_mouse_echo_delay_ms` (300, 100 to 2000) saved, `mouse_echo_on()`, `Action::CycleMouseEcho`. Unit tests. No Windows code. (ADR 0022, Accepted)
11.4b cv-platform-win, cv-tts and app: first run `hover_probe` with clear-view on, fullscreen and docked, over the panel and the pan area; stop and raise ADR 0022 again if the element is our overlay. Then the hover thread (`hover/`: rest detector, one read per rest, own-process (before any UIA call, ADR 0023) and hung-root rules, Text element walk, hit test, Element fallback, password rule, stale drop, `CV_HOVER_LOG`), app spawn, wake and shutdown order, Ctrl+Alt+Shift+M, the panel selector and delay slider, cv-tts feeding `PointerEcho` with `pointer_blocked`. Verify: Notepad and a Brave page by word and line, blank space silent, a link and an image, taskbar and desktop icons by name, a password field says its name and "password edit", never what is typed, focus speech not cut by a rest, a rest during focus speech then a nudge speaks, fast movement silent, docked over the panel and during pan, an admin Notepad, M cycles, speech off and `--no-default-features` as before. (ADR 0022, Accepted; ADR 0023, Accepted)
11.5 (you) App list run. Tester build. Feedback into docs/FEEDBACK.md.

## Phase 12: Reading documents (speech stage 4, AppReader-style)

12.1 (ADR first) Reading: where reading starts (caret, pointer, top of document); continuous reading and pausing; stepping by word, line, sentence and paragraph; which apps come first; how the magnifier follows and highlights the spoken word.
12.2 Continuous reading from the caret in Notepad, stopped by the silence key. Split (pending ADR 0028):
12.2a `read_probe`, dev only: paragraph and line chunks, the password guard, `Move` to the end, visible ranges and the start point, with ms, per app. (you) run it. Stop condition in ADR 0028 (ADR 0028, Accepted).
12.2b cv-core: the reading events, `reading` (sentences, clean text, `Session`), the queue's reading session, wording, `Action::ReadToggle`. Unit tests, no Windows code (pending ADR 0028).
12.2c The reader thread in cv-platform-win, cv-tts reporting started, finished and cut off, app wiring, Ctrl+Alt+Shift+R to start, pause and resume (pending ADR 0028).
12.3 Step by word, line, sentence and paragraph. Split (pending ADR 0029):
12.3a cv-core: `ReadUnit` and its setting, the actions and bindings, sentence stepping, wording (pending ADR 0029).
12.3b cv-platform-win and app: the steps, Ctrl+Alt+Shift+Left, Right and U, the panel selector (pending ADR 0029).
12.4 The magnifier follows the word being spoken, in fullscreen and docked. Split (pending ADR 0030):
12.4a cv-tts word progress from SAPI and OneCore, checked with `speech_probe`. Stop condition in ADR 0030 (pending ADR 0030).
12.4b The reader maps words to rectangles, `ReadingWord`, the `Tracker` rule, scrolling text into view, the follow setting (ADR 0030; scrolling ADR 0032; caret events while following ADR 0033; all Accepted).
12.4c The view follows a step word by word: `Part::Step` and `push_reading_step` in cv-core, cv-tts, the reader's mapping (ADR 0034, Accepted).
12.5 Highlight the spoken word in the magnified view, with colour and shape settings (pending ADR 0030).
12.6 Word, Edge, Chrome and the tester's email app. Failures become sub-items.
12.6a Reading and stepping wait up to 2 s for a browser page that is not ready. First check: 10 new browser processes each in Brave and Edge with clear-view running and speech on; if no press says "Nothing to read here", don't build it (pending ADR 0035).
12.6b Reading starts at the visible part of a scrolled web page when there is no caret and the pointer is outside it: `StartAt::Page`. First `read_probe` measures it; stop condition in ADR 0036 (ADR 0036, Accepted).
12.7 (you) Tester build. Feedback into docs/FEEDBACK.md.

## Phase 13: Speech release (v1.1)

13.1 Speech on by default: the `tts` feature already became a default feature on 2026-10-15 (speech stays off until switched on); this item turns speech itself on by default and may remove the feature, per 8.4 and 8.5. On first run, pick a working voice, and say so in the panel if there is none.
13.1a Speech on by default: `tts_enabled` true in the default, a saved choice kept, `settings::load` says when defaults were used, one spoken line on a first launch, Invariant 6, the PRODUCT.md sentence, TESTER.md (ADR 0039, Accepted). The line is `Kind::Launch`, which focus speech does not cut off (ADR 0042, Accepted).
13.1c "Clearview on." at every later start with speech on: `wording::launch_spoken`, TESTER.md (ADR 0043, Accepted).
13.1b A voice that cannot be used: `voice::voice_order`, the next voice is tried, `SpeechState::NoUsableVoice`, the panel notes (ADR 0041, Accepted).
13.2 Check speech in elevated windows with the UIAccess build from Phase 6. Record what doesn't work.
13.3 (you) Clean Windows 11 install test with speech.
13.4 (you) One week of normal use by the tester with Clearview's speech instead of ZoomText's. v1.1 is done when this passes.

## Phase 14: Redrawn text (M7)

Text drawn again from its own font at the zoomed size, like ZoomText's xFont (PRODUCT.md "Redrawn text (M7)"). Built while the release steps of Phase 6 are on hold; v1 does not wait for it. ADR 0061 to 0068.

Acceptance: at 10x in Brave, ordinary text on a still page has even stems in one solid colour; no wrong, doubled or covered text ever shows; with the setting off the output and the speed are as before.

14.1 Measure: a dev-only `text_probe` example, run by Claude on a hidden desktop: reading speed with batched calls and the range guard, at 100% and 150%, in Brave, Notepad and File Explorer, and what the picture check gives. Results in docs/prototypes/redrawn-text.md. Stops the phase if a 10x view takes over 300 ms in Brave (pending ADR 0061, 0063).
14.2 Split by ADR 0064 into 14.2a and 14.2b, because 14.1 met the stop rule:
14.2a Measure again: `text_probe` finds the text by walking the element tree, with the stricter check, on still and scrolled pages and on a local page with password fields; run by Claude on a hidden desktop. Results in docs/prototypes/redrawn-text.md. Stops the phase if a 10x view takes over 300 ms on Wikipedia, GitHub or BBC News, if password text is read, or if the check lets too much wrong text through (pending ADR 0064, 0065).
14.2b Core: `TextRun`, `TextScene`, sizes and fitting, `text_check`, the walk's rules, when to read again; unit tests, nothing visible (ADR 0061 to 0068). Links are read and whole views are not missed; no similar font.
14.3 Text layer: DirectWrite glyph masks, the atlas, the layer and the shader, with a fixed test scene; bench row (ADR 0062, 0067, 0068).
14.4 The text thread and the setting `redraw_text`, off by default, for Brave, Chrome and Edge, in fullscreen and docked. The first build you can use (ADR 0061, 0063 to 0070).
14.5 Dropped (your decision, 2026-12-28, after 14.2a): a similar font where the page's font is unknown, such as BBC News. It let wrong text through and kept only 28% of that page at 100% and 11% at 150%. Such pages stay as they are today. The number is not reused.
14.6 (you) Use it in the browser for a few days: what looks wrong, whether the change after scrolling bothers you, and whether the next steps are worth it.
14.7 File Explorer and Windows: file names, menus, Settings and dialogs. Measured first; may need sub-items.
14.8 Notepad and code editors. The line you type on is looked at again here.
14.9 (ADR first) LibreOffice, if it works: it gives no text through UI Automation (ADR 0025), so through IAccessible2. A probe first.
14.10 (ADR first) Keep text sharp while scrolling, by moving it with the picture.
14.11 (you) One week of normal use with it on. Decide the default. M7 is done when this passes.

## Phase 15: UI remake, the toolbar and the Magnifier tab (M8)

Added 2026-12-27 at your request, planned 2026-12-31 (plan approved in chat). A toolbar laid out like ZoomText's replaces the settings panel, without copying its icons, branding or artwork (PRODUCT.md "Toolbar (M8 to M10)"). It goes on in Phases 17 and 18, because 16 was taken. It is built before the tester's week (6.8), on milestone branches.

What it holds, for all three phases:

- Always visible: Menu (settings, the hotkey list, Minimise, Exit), then the tabs.
- Magnifier tab: On/Off, zoom spin box with "1x" under it, Window, Colour, Pointer, Focus.
- Reader tab: Speech, Typing echo, Mouse echo, Caret, Reading settings.
- A split button toggles on click and opens its settings from the arrow. Window: full and docked; edge, panel size, which monitor. Colour: none and the last filter; the four filters. Pointer: real shape and circle; size, outline, colours. Focus is a plain on/off for "Follow keyboard focus", because it has no settings.
- Only what works is shown. No Cursor button until text cursor marks exist (row M52 in docs/prototypes/zoomtext-features.md). No Tools tab until there is a tool. No Read button: with the toolbar in front the reader answers `ReadNote::OwnWindow`.
- Picture and text settings (interpolation, sharpening, fringes, redrawn text, follow speed) go under Menu. Nothing that works today is lost.

Toolkit, proposed for ADR 0073: stay on egui 0.36 and switch on its AccessKit support. Runner-up windows-reactor 0.101 (WinUI 3 from Rust: a preview, needs the Windows App Runtime, Windows only). Slint needs a full rewrite and a licence choice. For iced 0.14 no screen reader support was found in a release. Known gap: `accesskit_windows` 0.32.0, which egui 0.36.2 uses, does not report expanded or collapsed, so the arrow's name says it ("Colour settings, open").

15.1 Prototype on a throwaway branch, not merged: one split button, tabs, spin box, a settings area that opens inside the window, Esc and the return hotkey, with egui's `accesskit` feature on. Results in docs/prototypes/toolbar.md, including whether Windows always lets the hotkey bring the window to the front. Checks that every control can be used by keyboard and that Windows sees its name, role and state (UI Automation). A screen reader problem does not stop the phase (your decision, 2026-12-31): it is written down and fixed in 18.2. Verify (you): use it with the keyboard, at 1x and 10x.
15.2 (ADR first) Four ADRs from the prototype, with a picture of the layout: 0073 the toolkit; 0074 behaviour (what each click toggles, a second press of 1x going back to the last zoom, Esc order, settings opening inside the window, the return hotkey Ctrl+Alt+Shift+C, extending 0005 and 0014); 0075 look (sizes, font, high contrast colours, whether it follows Windows contrast themes, our own icons drawn in code); 0076 the view follows our own toolbar (0008 and 0015 skip our window).
15.3 Core rules in cv-core with unit tests: what each click does, the remembered filter and docked edge (new saved fields; old files load), which buttons and tabs show. Nothing visible (pending ADR 0074). Verify (you): the old panel and saved settings work as before.
15.4 The toolbar window: Menu, the Magnifier tab, On/Off, zoom and 1x, AccessKit on, `egui_kittest` tests of every control's name and role. The old panel's controls stay under Menu > All settings until 17.4 (pending ADR 0073 to 0075). Verify (you): zoom by typing, arrows and mouse; every old setting is still reachable.
15.5 Esc and the return hotkey: Esc closes an open settings area first, then minimises; Ctrl+Alt+Shift+C brings the toolbar back through a call in cv-platform-win, not winit's `focus_window`, which fakes an Alt key press. TESTER.md (pending ADR 0074). Verify (you): minimise, land in the program you were in, bring it back, also while magnified.
15.6 The view goes to the toolbar when the hotkey opens it, and follows Tab inside it. The toolbar publishes its own events; no thread queries our window (pending ADR 0076). Verify (you): at 10x, reach every button without the mouse.
15.7 The Window split button (pending ADR 0074). Verify (you): click, arrow, all four edges; a restart keeps the edge.
15.8 The Colour and Pointer split buttons and the Focus button (pending ADR 0074). Verify (you): each click and each setting, by mouse and by keyboard.
15.9 Button sizes and the high contrast theme, saved (pending ADR 0075). Verify (you): read every label at 1x from your normal distance.
15.10 (you) Use it for a few days. M8 is done when this passes.

## Phase 16: What ZoomText has that Clearview doesn't

Added 2026-12-27 at your request. Docs only, no code. Best done before Phase 15 is planned, because the new panel has to hold whatever comes out of it.

16.1 Compare: every feature of the current ZoomText, magnifier and speech, from its own user guide and release notes with links, next to what Clearview has. Each is marked have, partly, planned (with the item), on the later list, or missing. Results in docs/prototypes/zoomtext-features.md. Include what the tester uses (8.3) if it is known by then.
16.2 (you) Go through what is partly there or missing: want, later or no. What you want becomes steps here or in Phase 15, "later" goes in PRODUCT.md "Later", and "no" is recorded with the reason.

## Phase 17: The Reader tab, and the old panel goes (M9)

Planned 2026-12-31 with Phase 15, which comes first; it does not wait for 15.10. These are speech steps: "Rules for speech steps" applies. They change controls, not what is spoken.

17.1 The Reader tab with the Speech split button: on/off; the arrow has voice, rate, volume, detail, Test voice and Stop (pending ADR 0074). Verify (you): change voice and rate by keyboard.
17.2 Typing echo, Mouse echo and Caret: a click switches off and back to the last mode (saved); the arrow has the modes and the hover delay (pending ADR 0074). Verify (you): each one, and that Ctrl+Alt+Shift+K and M update the buttons.
17.3 Reading: a click switches following the word; the arrow has the step unit and the highlight (pending ADR 0074). Verify (you): read a page after changing each.
17.4 Menu pages for picture and text and for the hotkeys (from `DEFAULT_BINDINGS`, with any that failed to register); then the old panel is deleted, and TESTER.md updated (pending ADR 0074). Verify (you): tick off every old setting against a list in the PR. M9 is done when this passes.

## Phase 18: The toolbar spoken and checked (M10)

Planned 2026-12-31 with Phase 15. After Phase 17.

18.1 (ADR first) Clearview speaks its own toolbar: the toolbar's own focus events carry name, role and state, and no thread queries our window. ADR 0077 replaces "panel events are dropped, not spoken" in 0015. Verify (you): Tab through with speech on, then off.
18.2 Screen reader pass: every button, tab and setting in one screen reader, Narrator; names, order and states fixed. NVDA is nice to have and holds nothing up (your decision, 2026-12-31). Verify (you): the checklist in the PR.
18.3 (you) The tester's week with the toolbar, together with 6.8. M10 is done when this passes.

## Phase 19: The toolbar at high zoom (M11)

Planned 2027-01-01 from the review of the whole toolbar, at your request. After Phase 18, before the tester's week (18.3, 6.8).

19.1 (ADR) The toolbar at high zoom: ADR 0078.
19.2 The view goes to the words of a button, and the hotkeys list has two lines for each hotkey. A test at 14x, docked, for every control.
19.3 Sliders: name on top, number and bar under it; one stop for Tab, steps for Up and Down, large ones for Page Up and Page Down.
19.4 Red, green and blue only under "Custom colour"; in Colour and Window settings the arrow keys move and Space chooses.
19.5 Voices: short names, those in the Windows language first, the rest under "More voices". One field from cv-tts.
19.6 Menu goes back from a page to its entries.
19.7 (you) Use it at 14x. M11 is done when this passes.

## Phase 20: The toolbar before the tester (M12)

Planned 2027-01-01 from what the review of the whole toolbar left, at your request. Before the tester's week (18.3, 6.8).

20.1 (ADR) Names, Picture, Speech off, reset and About: ADR 0079.
20.2 Plain words: Follow word, Text cursor, Sharpness, Edge smoothing, Speed, How much it says.
20.3 Picture and text is a button of the Magnifier tab.
20.4 With speech off, the buttons that need it say so and don't look switched on.
20.5 Menu > Reset settings, with Undo reset. M12 is done when 20.2 to 20.6 are approved.
20.6 Menu > About: version and build.

## Phase 21: Never leave a stuck screen (M13)

Phases 21 to 26 were planned 2027-01-02 from the research in docs/research/ (summary: docs/research/PLAN_2027.md), at your request. They don't wait for the tester. How to build each, with sources: docs/research/08-how-to-build-windows.md.

21.1 (ADR first) Giving up and coming back. When capture gives errors and no good picture for about 2 s, or no first picture for 3 s: hide the overlay, show the system cursor, say why in speech and on the toolbar, and come back at the next good picture. A still screen is not a failure. Quiet on the lock screen and admin prompts. A dev switch makes capture fail, so it can be tried. The ADR also covers 21.2.
21.2 Recover when the graphics device is lost: rebuild the drawing side, at most three times with a pause between, never flashing, then give up as in 21.1. Today every failed draw counts as a resize, and wgpu's default error handler panics.
21.3 A value this version doesn't know resets that one setting, not the whole settings file. Unknown settings are kept when the file is saved. Comes before any step that adds a new saved value (24.1, 24.2).
21.4 (ADR first) The pointer never leaves the view, whatever the follow speed. At 10x on 1920x1080 with the default speed it can leave at about 570 pixels a second up or down (worked out from the code, not seen). The ADR also decides edge or centred following for 23.1.
21.5 (ADR first) One running copy (starting it again brings up the toolbar of the first), a log file, no console window. The ADR also covers 21.6.
21.6 Switches for "Start with Windows" and "Start magnified", both off by default. It magnifies only after the first good picture.
21.7 (you) A forced picture failure, fast circles at 10x, sleep and wake, lock and unlock, an admin prompt, a resolution change, a screen turned to portrait. M13 is done when this passes.

## Phase 22: Speech for the window, controls and typing (M14)

Speech steps: "Rules for speech steps" applies.

22.1 (you) The hand tests still owed for 9.6c2, 9.6c3, 9.7, 9.8a and 9.8b2 (docs/STATUS.md "Needs your run"). What fails becomes a bug.
22.2 (ADR first, after 22.2a) The window: alerts, pop-ups and tooltips.
22.2a Probe, dev only, on a hidden desktop: which alerts, pop-ups, live regions and tooltips raise a WinEvent, and what can be read from each. No UIA event handler.
22.2b Speak alerts and pop-ups that don't take the focus, each once.
22.2c Speak tooltips, with a switch.
22.3 (ADR first) Controls: hearing it again, and hearing it only when asked.
22.3a Say again: a key repeats the last thing spoken.
22.3b Speak only when asked: nothing is said by itself, and the say and read keys still work.
22.4 (ADR first) Typing: in Words mode Backspace says the character it removed from the word, Caps Lock says "on" and "off", and capitals sound different. Changes ADR 0020 in part. Password fields stay silent.
22.5 (ADR first) Words and selections.
22.5a Say the word at the caret; press again to spell it, and again for "Alpha, Bravo".
22.5b Say what is selected and unselected, and a key for the whole selection. Behind the same password guard as caret text (ADR 0021, 0038).
22.6 Speech rate on Ctrl+Alt+Shift+PageUp and PageDown, and how much it says on V. ADR 0014 keeps these keys.
22.7 (you) A web alert, a form, typing in Notepad, and silence in a password box. M14 is done when this passes.

## Phase 23: Following at 10x (M15)

23.1 Edge or centred, with a margin (the ADR of 21.4).
23.1a For the mouse and the text cursor, each with its own choice.
23.1b For the focused control, and whether following it is on by default.
23.2 (ADR first) Touching the mouse brings the pointer into the view. Has a switch, never acts while a button is down. The first code that moves the pointer.
23.3 Finding your way.
23.3a A key for 1x and back. Colours and following stay on.
23.3b A quick look: zoom out to the whole screen, then back in where the mouse comes to rest.
23.3c Say the zoom level when a key changes it, with a switch (speech step).
23.4 (you) Reading, typing and tabbing at 10x, also in Firefox, where the view must not jump between the text cursor and the whole box. M15 is done when this passes.

## Phase 24: Colours and marks (M16)

Needs 21.3.

24.1 (ADR first) Colours.
24.1a A key between normal and your chosen colours, with a shortest time between changes so it can't flash.
24.1b Invert brightness (the hues stay), and brightness and contrast.
24.1c Two colours: pick the text and the background.
24.2 (ADR first) Marks drawn in the magnified view.
24.2a On the text cursor.
24.2b On the pointer: a ring or a crosshair.
24.2c On the focused control, for 1.5 s after it changes. Needs the focus position with speech off, which changes ADR 0015.
24.3 (you) A white page, a photo, blue links, and finding the text cursor in a full page. M16 is done when this passes.

## Phase 25: Keys (M17)

25.1 (ADR first) Change any hotkey from the toolbar. Changes ADR 0005 and 0014.
25.1a Hotkeys saved in the settings and changed from the toolbar, by keyboard and spoken. A clash is refused and said. One reset always works.
25.1b "What does this key do": press a hotkey and hear its name.
25.2 (ADR first) A ready-made set like ZoomText's, with Caps Lock as the key. Off by default. Needs a keyboard hook with a watchdog, so it reverses part of ADR 0014.
25.3a (ADR first) Plain keys while reading: Enter pauses, arrows move, Esc stops. At any other time they are untouched. Reverses part of ADR 0014 and 0029.
25.3b (ADR first) Zoom with a key and the mouse wheel. Not researched in depth; it probably needs a mouse hook.
25.4 (you) Change a key, restart, read a page and stop it with Esc, then type at once. M17 is done when this passes.

## Phase 26: Reading in more places (M18)

Speech steps: "Rules for speech steps" applies.

26.1 Measure what Word, both versions of Outlook, and PDFs in Edge and Acrobat give. This is what 12.6 left open for Word and email. Each program that is close gets its own step here.
26.2 Start reading at the word under the mouse, in any window.
26.3 (ADR first) Reading with speech off: only the mark and the view move.
26.4 (you) One document in each program. M18 is done when this passes.

## Speech track: later, not planned here

DocReader-style reformatted reading view, Background Reader, Recorder, OCR and camera, Braille, per-app scripting, Linux speech.

## Open decisions

- Hotkey scheme and defaults (1.2).
- Docked behaviour on multiple monitors (5.1).
- Performance thresholds (5.5).
- When to upgrade wgpu and eframe: decided in ADR 0004, after the refactor and before 3.1 (items 2.6 and 2.7).
- How the unmagnified area pans in docked mode (7.1).
- Speech: voice engine and natural voices (8.4): decided in ADR 0012 (Accepted).
- Speech: how speech is silenced, and the speech hotkey scheme (8.5, 8.6). 8.5 is decided in ADR 0013 (Accepted); 8.6 is decided in ADR 0014 (Accepted).
- Speech: verbosity levels (9.5).
- Speech: whether magnifier focus tracking joins the track (9.9).
- Speech: what caret movement speaks (10.4).
- Toolbar: toolkit, behaviour, look, and the view following it (15.2); speaking it (18.1).
