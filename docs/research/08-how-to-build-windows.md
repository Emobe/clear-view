# How to build the missing features in Rust on Windows

Date: 2027-01-02. Made by one researcher (an AI agent) from the code on branch `work/research-2027`, the ADRs, Microsoft's documents and crate sources. Nothing of Clearview was built or run. One five-line serde test was compiled in a temporary folder.

**How sure.** **Read** = I opened the source and it says so. **Reported** = a search summary, a third-party page or one person's word. **UNVERIFIED** = from memory, or the source did not open. **Our reading** = worked out by me from code or documents. Code places are `file:line` under `crates/`.

**Sizes.** S one small step, M one normal step, L several steps, XL a phase.

## The short version

1. **The safe way out is the most urgent work.** Capture errors never reach the user. The drawing side has no lost-device handling, and wgpu's default error handler panics ([gfx.rs](#where-the-code-stands) `present`; Read).
2. **`RegisterApplicationRestart` will not bring a magnifier back by itself.** After a crash the user is asked first, and it works only after 60 seconds of running ([restart]; Read). Rebuild the render thread inside the program instead.
3. **Make the settings file forgiving before adding any colour, mark or set.** `#[serde(other)]` does work on our kind of enum in serde 1.0.228, but only for plain names. A per-key fallback in `settings.rs` is safer (tested).
4. **"Never lose the pointer" is one clamp after the smoothing,** whatever the speed or margin. It unblocks edge following.
5. **Windows' `Run` key may start us late.** Microsoft says it may delay such programs ([run]; Read). Registering as an assistive technology is the better route, and also covers the sign-in screen ([atreg]; Read).
6. **A tooltip, toast or "notification" speech stage is limited by our "no UIA event handlers" rule.** WinEvents give alerts, live regions and shown windows. UIA's Notification event has no WinEvent we know of.
7. **Caps Lock needs a low-level hook, which Windows can remove without telling us** ([llkb]; Read). Our raw input can act as a watchdog for it.
8. **OCR means `Windows.Media.Ocr`.** The newer Windows App SDK recogniser runs only on PCs with an NPU ([winai]; Read).
9. **A second capture path (Windows.Graphics.Capture) may show a coloured border** that an unpackaged program cannot switch off ([border]; Read for the rule, Our reading for us).
10. **Signing:** Artifact Signing takes individuals only in the US or Canada ([asq]; Read). An EV certificate no longer avoids SmartScreen ([screen]; Read).

## Size table

| # | Feature | Size | Depends on | New ADR |
|---|---|---|---|---|
| 1a | Hide the overlay and say so when capture or drawing fails | M | nothing | yes |
| 1b | Rebuild wgpu device and surfaces | M | 1a | same |
| 1c | Rotated monitor | M | nothing | small |
| 1d | Second graphics card | M to L | nothing | yes |
| 1e | Windows.Graphics.Capture as a second path | L | 1a | yes |
| 1f | HDR: detect, check colours | S to look, L to do properly | a PC with HDR | if changed |
| 2a | Settings that survive unknown values | S | nothing | no (S) |
| 2b | Saved sets | M | 2a | yes |
| 2c | Settings per program | L | 2b | yes |
| 3a | Edge or centred, pointer never lost | M | nothing | yes |
| 3b | Move the pointer into view | M | 3a | yes |
| 3c | One key for 1x and back | S | nothing | no |
| 4 | Colour set, key, fade | L (about 3 steps) | 2a | yes |
| 5 | Marks: pointer, caret, focus | L (2 to 3 steps) | 2a | yes |
| 6a | Lens and line views | L | 1b helps | yes |
| 6b | Freeze view | M | 6a | same |
| 7a | Single instance, log file, no console | M | nothing | small |
| 7b | Start with Windows, start magnified | S to M | 1a, 7a | yes |
| 7c | Tray icon | M | nothing | yes |
| 7d | Come back after a crash | M | 1a, 7a | yes |
| 8a | Changeable hotkeys | L | 2a | yes |
| 8b | Caps Lock as a modifier | L | 8a | yes |
| 8c | Plain keys while reading | M | nothing | yes |
| 9a | Alerts, dialogs, live regions, tooltips | L | nothing | yes |
| 9b | Toasts and UIA notifications | L | 9a | yes (breaks Invariant 8 if done by UIA) |
| 9c | Selection speech | M | nothing | yes |
| 9d | Lock keys, say again, spell, phonetic, rate keys, capitals | S to M each | nothing | one shared |
| 9e | Pronunciation list | M | nothing | yes |
| 9f | Natural voices | not buildable with a supported API | Microsoft | no |
| 10 | Word, Outlook, PDF reading | XL | measurement first | per finding |
| 11 | Redrawn text outside browsers; private web fonts | XL; fonts M | 14.6 | yes |
| 12 | OCR (read what is in a box) | L | 9d | yes |
| 13a | Sign-in screen: name Windows Magnifier as stand-in | M | installer (0057) | yes |
| 13b | Run ourselves on the secure desktop | XL | signing, 13a | yes |
| 14 | Magnification API fallback | S to test, L to build | signing for full use | yes |

## Where the code stands

The facts that shape most of the designs (all Read).

| Fact | Where |
|---|---|
| Capture errors only print; the loop retries every 250 ms | `cv-magnifier/src/capture.rs` `run_capture` |
| Capture uses the default adapter only; it ignores rotation | `cv-platform-win/src/capture.rs` `create_device`, `create_duplication` |
| `WgpuState::init` panics (`expect`) when surface, adapter or device fail | `cv-magnifier/src/gfx.rs:91-112` |
| A failed `present` leads to `resize` on every tick, with a log line each time | `gfx.rs:550`, `magnifier.rs:758-765` |
| No device-lost callback and no uncaptured-error handler | `gfx.rs` |
| Settings: `#[serde(default)]` on `AppState`; any unknown enum name rejects the whole file | `cv-core/src/lib.rs:274`, test at `lib.rs:1013`; `app/src/settings.rs` `load_from` |
| `enabled` is never saved; `last_zoom`, `last_filter`, `last_edge` already exist | `lib.rs:279-381` |
| Zoom is 1.0 to 20.0 | `lib.rs:139-140` |
| Uniforms are 160 bytes, 12 of them free | `shader.wgsl` header, `gfx.rs:14` |
| 14 fixed Ctrl+Alt+Shift bindings as data | `cv-core/src/hotkeys.rs` |
| Fonts come from the system collection only | `cv-platform-win/src/text/draw.rs:111` |
| The installer ADR names a mutex `ClearviewRunning`; no code makes it yet | ADR 0057; no `CreateMutex` in `crates` |

## 1. Safe way out, second capture path, second card, rotation, HDR

### 1a. Give up cleanly

**Design.**
- `cv-core`: a small shared `CaptureHealth` (failing since, last error kind). The capture loop writes it. Pure rule: "give up" after about 2 s of errors, or no first frame after 3 s; "recovered" after one good frame.
- `DXGI_ERROR_WAIT_TIMEOUT` is not an error. A still screen gives nothing but timeouts.
- `cv-magnifier`, render thread: on "give up", apply `Layout::Hidden` (this already shows the system cursor) and send an event. On recovery, show again.
- `app`: say it with `speech.say` as `Kind::Command`, show a line on the toolbar, bring the toolbar forward. With speech off, also a system sound.
- **ADR:** new. Extends 0004 (event) and 0009 (loop behaviour).
- **Goes wrong:** the lock screen and UAC prompts lose duplication too (STATUS Finding 16), so stay quiet when our desktop is not the input desktop (`OpenInputDesktop`). A black frame from a protected program cannot be told from a black window; do not guess.
- **Test without a person:** fake `CaptureSource` that fails (the loop already has such tests), fake host and renderer in `magnifier.rs`, unit test of the rule.
- **With a person:** an environment switch that makes capture fail after N seconds; check the desktop comes back and speech says why. Also Ctrl+Alt+Shift+Z during the failure.

### 1b. Rebuild the drawing side

- wgpu 30 has `Device::set_device_lost_callback` and `on_uncaptured_error` ([wgpudev]; Read). Device-lost errors are not sent to the error handler; only the callback sees them. Other unhandled errors go to a handler that panics (`wgpu-30.0.1/src/backend/wgpu_core.rs:692`; Read).
- `CurrentSurfaceTexture` has `Timeout`, `Occluded`, `Outdated`, `Lost` and `Validation` (`wgpu-30.0.1/src/api/surface_texture.rs:48`; Read). wgpu says: on `Lost` recreate the surface; if the whole device is lost, recreate everything. Today all of them mean "resize".
- **Design:** `WgpuState::new` returns `Result`. Set both callbacks; they only set a flag. `Magnifier` keeps a factory and an `Option` renderer. On the flag: hide, drop, rebuild after a pause, upload frame, mask and text again. Treat `Timeout` and `Occluded` as "skip this tick".
- Microsoft: after device removal, recreate the device and every resource ([d3dlost]; Read).
- **Test:** fake renderer that reports lost. Real: `device.destroy()` behind a debug switch, or `dxcap -forcetdr` from Windows' Graphics Tools, which forces a driver reset ([d3dlost]; Read). Win+Ctrl+Shift+B restarts the graphics driver (UNVERIFIED that it loses our device).

### 1c. Rotated monitor

- Duplication gives the picture unrotated, and the program must rotate it ([dda]; Read).
- Our code sizes the staging texture from the duplication's mode. **Our reading:** on a portrait monitor the sizes probably do not match the surface, so the copy fails and the view is black. Check `DXGI_OUTDUPL_DESC.Rotation`.
- **Design:** size from the acquired texture; pass a rotation to the shader and rotate the sample coordinates (cheaper than rotating bytes on the CPU). Crop maths stays in desktop coordinates. The redrawn-text check and the pointer compare against frame pixels, so they need the same rotation: do it in one place.
- **Test:** unit tests of the coordinate mapping; by hand, turn a monitor in Settings.

### 1d. Second graphics card

- The duplicating device must be on the adapter that drives the monitor ([dup1]; Read).
- **Design:** enumerate `IDXGIFactory1::EnumAdapters1`, then each adapter's outputs. `OutputInfo.idx` becomes a flat index that maps to (adapter, output). `Capturer` remakes the D3D11 device when the adapter changes (`D3D_DRIVER_TYPE_UNKNOWN` with an explicit adapter; UNVERIFIED detail).
- Frames are already CPU bytes (ADR 0001), so wgpu can draw on another card. **Our reading.**
- **Goes wrong:** USB display adapters and hybrid laptops may list outputs oddly (UNVERIFIED). The docked and pan code assumes output indices, so change only `capture.rs`.
- **Test:** unit test of the index map; real test needs a two-card PC.

### 1e. Windows.Graphics.Capture (WGC)

- A WinRT capture API. `IGraphicsCaptureItemInterop::CreateForMonitor` needs Windows 10 1903 ([wgcmon]; Read). In the `windows` crate it needs the `Graphics_Capture`, `Graphics_DirectX_Direct3D11` and WinRT interop features (UNVERIFIED names).
- **Border:** `IsBorderRequired` exists from build 20348. Switching the border off needs user consent and the `graphicsCaptureWithoutBorder` capability in a package manifest ([border]; Read). We have no package. **Our reading:** a coloured border round the monitor is likely. Test before building.
- **Our own overlay:** `WDA_EXCLUDEFROMCAPTURE` means the window appears on the monitor and nowhere else, from Windows 10 2004; older Windows treats it as `WDA_MONITOR`, which is black ([affinity]; Read). So it should be left out of WGC too. **Our reading.** Microsoft says this is not a security guarantee.
- 24H2 added newer session settings such as `MinUpdateInterval` and secondary windows (Reported, [wgcsearch]). Version rules for these did not open.
- Set `IsCursorCaptureEnabled` to false, since we draw the pointer (exists from 2004; Reported).
- **Design:** a second `CaptureSource` in `cv-platform-win`. The loop gets a list of sources and moves to the next after "give up". No render changes.
- **ADR:** new (second source, order, whether to change back). Keeps 0001: still a CPU copy.
- **Goes wrong:** frame size changes need the frame pool recreated; WinRT objects need their own thread setup; two paths to keep working.
- **Test:** a switch that forces WGC; compare one frame of each path on a still desktop.

### 1f. HDR

- `DuplicateOutput` always converts to 32-bit BGRA. `DuplicateOutput1` can return high-colour formats such as R10G10B10A2 ([dup1]; Read).
- How the converted picture looks on an HDR screen is not known (UNVERIFIED). Look first on a real HDR monitor.
- A full fix means a float texture, an HDR surface, and changes to every filter, the redrawn-text check and colour maths. Do not start without a user who needs it.

## 2. Settings that last, saved sets, per program

### 2a. Unknown values

Tested with serde 1.0.228 and serde_json (a temporary crate, not in the repo):

| Input for an enum with `#[serde(other)] Unknown` last | Result |
|---|---|
| `"Sepia"` | `Unknown` |
| `{"Two": null}` | `Unknown` |
| `{"Two": [1, 2]}` | error |
| `3` | error |

serde's page says `other` is only for internally or adjacently tagged enums ([serdeother]; Read). The derive code allows it here too (`serde_derive-1.0.228/src/internals/check.rs:150-190`; Read and tested). Do not rely on undocumented behaviour.

**Recommended design** (in `app/src/settings.rs`, which already parses to `serde_json::Value` first):
1. Start from the default `AppState` as a JSON object.
2. Lay each key of the file over it, one at a time, and try to deserialize. If it fails, put the default back and log the key's name.
3. Keep keys we do not know and write them back, so an older version does not erase a newer one's choices.
4. Keep `.bad` only for a file that is not JSON at all.

No new dependency. No ADR needed beyond a note. Unit tests cover all of it. Note that a version already shipped cannot be fixed afterwards, so this must come before the first new value.

### 2b. Saved sets

- File shape: today's top-level keys stay as "current", plus `"sets": {"name": {...}}`. Old versions still read the top level.
- A set should hold only picture, pointer, colour, following and speech choices, not window size or launch flags. Define the list in `cv-core` next to `take_settings_of`, which reset already uses.
- **Goes wrong:** the saver thread compares and writes the whole state every 250 ms; it must not write a temporary set over "current".
- UI: one area on the toolbar (ADR 0074, each setting in one place).

### 2c. Per program

- The foreground program: `GetForegroundWindow`, `GetWindowThreadProcessId`, `QueryFullProcessImageNameW` in `cv-platform-win`; a `CoreEvent` with the file name. The caret and focus threads already carry an `AppId`.
- Design: effective state = base, plus the program's differences. Never save the merged result. Hotkey changes while in a program must say where they go (to the program or to the base).
- **Goes wrong:** UWP-style apps sit inside `ApplicationFrameHost.exe` (UNVERIFIED); admin programs may refuse the query; zoom jumping on every Alt+Tab is disorienting, so ease it.
- **ADR:** new. Test: pure merge rules in `cv-core`.

## 3. Following

### 3a. Edge or centred, and never losing the pointer

- One rule per axis, with view centre `c`, view size `s`, margin `m`, target `p`: if `p < c - s(0.5 - m)` then `c = p + s(0.5 - m)`; if `p > c + s(0.5 - m)` then `c = p - s(0.5 - m)`. At `m = 0.5` it centres. (The formula in `zoomtext-comparison.md` section 2 is right.)
- **Why easing loses the pointer:** `smooth_alpha` with the default 0.15 leaves a steady lag of about 5.7 ticks of movement (`lag = v * (1 - a) / a`). At 10x on 2560 wide, half a view is 128 pixels, so about 1,350 pixels a second leaves the view. With a 15% margin, about 405. I recalculated both; the earlier figures are right (`geometry.rs:8`, `lib.rs:393`).
- **Fix:** after the lerp in `magnifier.rs` `draw`, clamp: `smooth = smooth.clamp(p - (s/2 - k), p + (s/2 - k))`, where `k` is a small keep-in distance and `p` is this tick's pointer. Easing stays for small moves; a fast move drags the view with it.
- In edge mode, keep the stored centre clamped to `[s/2, frame - s/2]`, or margins misbehave at screen edges.
- Per source: pointer, caret (today `CARET_MARGIN` 0.2), focus and reading each get a margin; the policy stays in `cv-core/src/tracking.rs`.
- "True centre" at screen edges needs `compute_crop` to stop clamping and the shader to paint black outside the frame (today the sampler would smear the edge).
- **ADR:** new; changes 0007's "follow" and 0008's caret rules where they say centre. **Test:** all pure, plus the fake host. By hand: fast circles at 10x.

### 3b. Move the pointer into view

- `SetCursorPos` moves the pointer. It needs the input desktop to be current and `WINSTA_WRITEATTRIBUTES`, and is held inside any `ClipCursor` rectangle ([setcursor]; Read).
- Our code uses `GetCursorPos` in physical pixels because the process is per-monitor aware (`pointer.rs:28`); keep the same space.
- **Design:** the `Tracker` returns "warp to (x, y)" when the mouse moves while the view is on caret or focus; `OverlayHost::move_pointer` does it. Behind a switch, off by default.
- **Goes wrong:** our own warp looks like user movement (to the tracker and to mouse echo), so mark it and ignore it once. Never warp while a button is down. Windows may block moving the pointer when an admin window is in front and we are not UIAccess (UNVERIFIED). Games that clip the cursor.
- **ADR:** new; first code that moves the mouse. **Test:** fake host records warps. By hand: drag a window, type, touch the mouse.

### 3c. 1x

Zoom 1.0 is already allowed, and the overlay at 1x keeps colours and following (**Our reading** of `lib.rs:139`, `geometry.rs` `compute_crop`). What is missing is one key that swaps `zoom` with `last_zoom`. S. Costs to state: capture and drawing keep running and add a little delay. Also: raising `ZOOM_MAX` from 20 is a one-line change plus slider and step tests.

## 4. Colours

Keep one fragment shader. Order: sample, sharpen, redrawn text, replace colour, colour mode, brightness and contrast, mark, pointer (the text layer is already before the filter, `shader.wgsl` `fs`).

| Feature | Shader (gamma-space values `c`, brightness `Y`) | Uniforms |
|---|---|---|
| Invert, greyscale | as today | mode |
| Invert brightness | `c + 1 - max(c) - min(c)`, or `clamp(c + 1 - 2Y)` | mode |
| Brightness, contrast | `clamp((c - 0.5) * k + 0.5 + b)` | 2 floats (fit the 12 free bytes) |
| Two colours | `mix(text, background, Y)` | 2 vec4 |
| Dye | 3-stop ramp black, dye, white | 1 vec4 |
| Replace a colour | `mix(c, to, 1 - smoothstep(r - e, r + e, distance(c, from)))` | 2 vec4, 2 floats |
| Fade | `mix(old, new, t)` over 0.2 s; compute both only while fading | 1 float |

- Two colours and replace do not fit: grow `UNIFORM_SIZE` (160) to about 224. A test already checks the size against the WGSL struct (`gfx.rs:739`).
- I checked the earlier contrast table for a blue link: the first formula gives about 2.5 on black, the second about 13.3 with the older (0.299, 0.587, 0.114) weights and about 15.8 with the newer (0.2126 ...) weights. So the shader must say which weights it uses.
- Dye formula guard: `Yd` of 0 or 1 divides by zero.
- The pan window must get the same colour values. Colour does not change the frame, so redrawn text checks are unaffected.
- Key: an `Action` that swaps `color_filter` and `last_filter`, and one that steps through presets.
- **ADR:** one, for the set, the uniform layout and the stored names. Test: CPU copies of the formulas in `cv-core`, plus the existing off-screen GPU tests in `gfx.rs`. By hand: a white page, a photo, blue links.
- **Patent caution** from earlier research for smart photo inversion still applies; not rechecked.

## 5. Marks for pointer, caret and focus

- `shader.wgsl` already draws one mark (`draw_mark`, from `geometry::rect_in_output`). Add separate uniform blocks: pointer mark (kind, colour, thickness, radius), caret rect, focus rect.
- Pointer: crosshair is `abs(pos.x - cur.x) < t || abs(pos.y - cur.y) < t`; ring is `abs(length(pos - cur) - r) < t`. Draw a dark and a light edge so it shows on any colour.
- Caret: wedges above and below the caret rectangle (a triangle test). The rectangle comes from `CaretMoved`; keep it in the magnifier and drop it on `CaretLost` or another foreground window.
- Focus: show for 1.5 s after it changes, so a scrolled page does not leave a wrong frame. The focus rectangle today arrives only from the focus thread, which needs the speech build and reads only while speech is on (CLAUDE.md "Focus thread"). A mark with speech off needs that rule widened, with the password rule untouched (name only is not needed at all for a rectangle).
- "While a key is held": Ctrl silences speech, so use another key; `keys.rs` raw input can report it.
- **ADR:** one. Extends 0030 (mark) and 0015 (when the focus thread reads). Test: off-screen GPU tests; fake renderer checks the uniforms.

## 6. Lens, line and freeze

PRODUCT.md lists these as not in v1, so a scope change comes first.

- **Lens:** the same overlay window, sized to the lens and moved each tick so its centre is under the pointer; the crop is `lens / zoom` round the pointer. It is click-through already, so clicks reach what is under the centre. Keep the swapchain size fixed and only move the window (`SetWindowPos`, `SWP_NOSIZE`). `WDA_EXCLUDEFROMCAPTURE` keeps it out of its own capture.
- **Line view:** the same with full monitor width and a chosen height, following only up and down.
- **Seam:** new `Layout` variants in `cv-magnifier/src/host.rs`; `geometry.rs` rectangles; the system cursor hidden while inside, as docked does.
- **Freeze:** copy the chosen rectangle of the frame into a second texture once, and draw it in a fixed panel (docked-like) while the live view goes on. Choosing the rectangle needs input that click-through windows cannot take: use two hotkey presses at the pointer.
- **Goes wrong:** window movement and drawing are not in step, so the lens may tear or trail by a frame (UNVERIFIED how visible). Multi-monitor edges with different scaling.
- **ADR:** new, extends 0007. Test: pure geometry, fake host. By hand: move fast at 10x, click a small button through the lens.

## 7. Starting, staying, coming back

### Single instance, no console, log

- `CreateMutexW` named `ClearviewRunning`, the name ADR 0057 gives the installer. If it exists, ask the running one to show its toolbar and exit.
- `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` removes the console window. The Ctrl+C and console-close path (`overlay.rs` `console_ctrl_handler`) then no longer applies; handle `WM_QUERYENDSESSION` for sign-out (UNVERIFIED what happens today).
- Without a console, `eprintln!` lines are lost. Cheapest fix: at start, point the standard error handle at a file with `SetStdHandle` (UNVERIFIED that Rust's std picks it up; test it). Keep the last two files. Invariant 10 (no typed characters) already protects the content; exe names and positions are logged, so say so to testers.
- Keep output to a redirect working, because the verify scripts read it.

### Start with Windows

| Way | Facts | Verdict |
|---|---|---|
| `HKCU\...\Run` | command at most 260 characters; skipped in Safe Mode; Windows may delay it ([run]; Read) | simplest; may leave the user waiting |
| Startup folder | Microsoft says the delay applies to it too ([run]; Read) | same |
| Task Scheduler, logon trigger | delay is a setting you choose ([taskdelay]; Reported) | more code (COM), reliable start |
| Assistive technology registration | Windows starts the program at sign-in, and on the sign-in screen if configured ([atreg]; Read) | best; needs an elevated installer |
| `StartupTask` | only for packaged apps ([startup]; Read) | not for us |

- Suggest: `Run` key first, from a switch in the toolbar (`Win32_System_Registry` is already enabled); ADR 0057 keeps this out of the installer. Move to registration with 13a.
- UIAccess builds started from `Run`: CLAUDE.md records error 740 for an unsigned one; a signed, installed one should start, UNVERIFIED.
- **Start magnified:** a new saved `start_magnified` field; `enabled` stays unsaved. Only switch on after the first good frame (1a), so a broken start leaves a usable desktop. The hotkey must work from the first second.

### Tray icon

- `tray-icon` 0.27.0 (MIT or Apache-2.0) needs an event loop on its thread ([trayicon]; Read). It depends on `windows-sys` itself (its `Cargo.toml`; Read). Invariant 3 forbids it only as a direct entry, and eframe already brings it in. Its default Linux feature pulls GTK-era libraries, so turn defaults off.
- **Recommended instead:** `Shell_NotifyIconW` in `cv-platform-win` (feature `Win32_UI_Shell`), on a thread with a hidden window. Keeps the platform seam and adds no crate.
- Use `NOTIFYICON_VERSION_4` so Enter, Space and the menu key work from the keyboard ([notify]; Read). Add the icon again on `TaskbarCreated` (UNVERIFIED on the page read). Identify it with `uID`, not a GUID, until the path is fixed: a GUID is tied to the exe's path unless signed ([nid]; Read).
- The menu must be readable at 10x: a short native menu, or just "show the toolbar".

### Restart after a crash

- `RegisterApplicationRestart`: after a crash or hang the user is offered a restart, it is not automatic; and only after 60 s of running ([restart]; Read). Register it anyway for updates.
- Better: (1) catch a dead render thread and start a new one, at most 3 times, then give up and say so; (2) for a whole-process crash, a tiny second process of the same exe that waits on the first one's handle and restarts it a limited number of times (**Our reading**). A watchdog looks unusual to antivirus software (UNVERIFIED).
- Risk: a restart loop that hides the desktop. Start unmagnified after two quick crashes.
- **Test:** a debug switch that panics a chosen thread.

## 8. Hotkeys

### Changeable hotkeys

- `RegisterHotKey` fails if another program has the keys; F12 is reserved ([rhk]; Read). Hotkeys belong to the registering thread, so re-register by posting a message to the hotkey thread.
- **Design:** `Chord` gains modifiers; settings store `{"ZoomIn": "Ctrl+Alt+Shift+Up"}`; unknown names are skipped (2a). The toolbar needs a "press the new keys" control, fully by keyboard and spoken. Refuse Win-key sets (Invariant 14), single unmodified letters, and a chord with no way back (keep one fixed reset).
- **ADR:** new; 0005 and 0014 say bindings are not editable.

### Caps Lock as a modifier

- Needs `SetWindowsHookExW(WH_KEYBOARD_LL)`, because only a hook can stop Caps Lock reaching the program; raw input cannot (ADR 0014; Read).
- If the hook takes longer than the timeout (at most 1000 ms since Windows 10 1709), Windows removes it silently, and the program is not told. Microsoft says to run it on its own thread and return at once, and prefers raw input for watching ([llkb]; Read).
- **Design:** a thread that does nothing but the hook and posts to the hotkey thread. **Watchdog (Our idea):** raw input stays registered; if it sees Caps Lock go down and the hook did not, install the hook again.
- Double tap passes a real Caps Lock through (ADR 0014 records that NVDA and Narrator do this).
- **Goes wrong:** stuck modifiers if a key-up is lost (reset on desktop switch); two assistive programs wanting Caps Lock; keys in admin windows without UIAccess (UNVERIFIED); security software.
- **ADR:** new, reverses 0014. **Test:** pure state machine in `cv-core`; by hand with a password box, UAC, and NVDA running.

### Plain keys while reading

- Two ways: register Enter, arrows and Esc with `RegisterHotKey` only while reading, or take them in the hook.
- The first is smaller. Unregister on pause, stop, focus change, speech off, and a time limit. **Risk:** a hung hotkey thread keeps the keys, which is why 0014 and 0029 refused this. A dead process releases them (UNVERIFIED).
- **ADR:** new.

## 9. Speech, first stage

Every new read of text must go through the existing password rules (Invariant 9), and spoken text is built in `cv-core` (Invariant 11).

### Events without UIA handlers

| Wanted | WinEvent to hook | Notes (event texts from [events]; Read) |
|---|---|---|
| New window | `EVENT_SYSTEM_FOREGROUND` (have) and `EVENT_OBJECT_SHOW` | SHOW is very frequent: filter to top-level windows (`idObject == OBJID_WINDOW`) |
| Dialog | `EVENT_SYSTEM_DIALOGSTART` | "not sent consistently"; keep today's focus walk |
| Alert | `EVENT_SYSTEM_ALERT` | documented as not for server programs, yet Chromium sends it (Reported, [chromium]) |
| Live region | `EVENT_OBJECT_LIVEREGIONCHANGED` | Chromium maps its live regions to it (Reported, [chromium]) |
| Menu opened | `EVENT_SYSTEM_MENUPOPUPSTART` | "not sent consistently" |
| Tooltip | `EVENT_OBJECT_SHOW`, then check the class `tooltips_class32` or UIA type ToolTip | class name UNVERIFIED; custom tooltips vary |
| Selection in text | `EVENT_OBJECT_TEXTSELECTIONCHANGED` | "supported by common controls and used by UI Automation" |
| Selection in a list | `EVENT_OBJECT_SELECTION` | |

(The task brief's `EVENT_OBJECT_ALERT` is not in Microsoft's list; the name is `EVENT_SYSTEM_ALERT`.)

- **Where:** the focus thread already hooks WinEvents out of context. Add the hooks there or on one new "events" thread; read the object with `AccessibleObjectFromEvent` or UIA, with the 500 ms limits and hung-window rule.
- **Goes wrong:** event floods (rate-limit per window, drop repeats), chatty chat pages, a dialog said twice (focus and alert).
- **Test:** a hidden-desktop program that makes a message box, a tooltip and a live region; pure dedupe rules. By hand: a browser page with `role="alert"`, a "Save changes?" box, a download bar.

### Toasts and UIA notifications

- Programs send short messages with `UiaRaiseNotificationEvent` (Windows 10 1709) ([uiaraise]; Read). Receiving them needs `IUIAutomation5::AddNotificationEventHandler` (Reported, [notifsearch]). That breaks Invariant 8. No WinEvent equivalent was found (UNVERIFIED that none exists).
- Choices: (a) live without them; (b) an ADR allowing exactly this one handler, on its own thread, with a shutdown test. (b) is what lets us hear "Copied", volume changes and many app messages.
- Toasts: `UserNotificationListener` needs the user's permission ([unl]; Read) and probably package identity (UNVERIFIED). Try the shown-window event first.

### Selection speech

- On the selection event, read `GetSelection` from the focused Text element through the same guard as caret text (`focus/caret_text.rs`, range guard). Say only what was added or removed, capped in length. Never in password fields.
- **ADR:** new; adds a text read site to Invariant 9.

### Small commands

| Feature | How | Where |
|---|---|---|
| Lock keys | raw input sees Caps and Num Lock, and `keys.rs` already tracks the Caps toggle | `cv-core` wording; hotkey thread |
| Say again | keep the last spoken utterance in the queue | `cv-core/src/speech.rs` |
| Spell, then phonetic | second and third press of "current word" spells, then "Alpha, Bravo" | `cv-core/src/wording.rs`; caret read exists |
| Rate up and down | Ctrl+Alt+Shift+PageUp and PageDown, reserved in 0014 | `hotkeys.rs`, `tts_rate_neutral` |
| Capitals | raise pitch for a capital letter: OneCore `SpeechSynthesizerOptions.AudioPitch`, from Windows 10 1709 ([onecore]; Read); SAPI pitch markup (UNVERIFIED) | utterance gets a pitch field; `cv-tts` |

Synthesizer options are shared state, so set pitch before each request and put it back.

### Pronunciation list

- Pure replace rules in `cv-core`, applied just before the engine; a user file.
- **Goes wrong:** word highlighting uses offsets into the spoken text (ADR 0030). Replacing text breaks them unless an offset map is kept. This is the main cost.

### Natural voices

- No supported API was found for other programs to use Narrator's natural voices. The community adapter says Microsoft "hasn't yet allowed" it, that it uses keys taken from system files, and that updates can break it ([adapter]; Read; MIT licence). Do not build on that or ship it. A user who installs it would see its voices through SAPI 5, which Clearview already lists (**Our reading**).

## 10. Word, Outlook and PDF

- Word has a UIA Text pattern, so the reader's design applies: find the Document, range guard, read paragraphs.
- NVDA's Word code records problems we would meet ([nvdaword]; Read, ideas only, no code taken):
  - Word will not expand to a blank last line;
  - at the document end, especially in Outlook, expanding can jump to the first line;
  - list bullets are in the text but skipped by character moves, which would shift our word offsets;
  - table cell marks appear as junk text;
  - some attribute reads crash some Word builds.
- NVDA users have also reported crashes in Word and Outlook when NVDA used UIA there (Reported, [nvdaissues]). **Our reading:** test every new call on a spare document first.
- **Classic Outlook** now has support to at least 2035, and the forced move to new Outlook in 2027 was dropped (Reported, [outlook]). So both matter.
- **New Outlook** is web-based (UNVERIFIED: WebView2). Expect browser-like behaviour, but its window class may differ from the `Chrome_WidgetWin_1` rule in ADR 0035, and redrawn text asks only Brave, Chrome and Edge (`screen_text::is_asked`).
- **PDF:** Edge says screen readers can read PDFs in it ([edgepdf]; Reported). Whether it and Acrobat Reader give a Text pattern that our code accepts was not found. Untagged and scanned PDFs need OCR.
- **Excel** cells are a grid, not running text; announcing cell, formula and headings is its own work (UNVERIFIED).
- **First step (S):** run `read_probe` on a Word document, an email in each Outlook and a PDF in Edge and Acrobat. Decide from the numbers.

## 11. Redrawn text elsewhere, and private web fonts

- **Elsewhere:** the walk and the picture check are general; `is_asked` is the gate. Word and Notepad give font name and size through text attributes (UNVERIFIED that they are complete). Each program needs its own rounding and scale rules, as the browser did (ADR 0070, 0071). Roadmap 14.7 to 14.10 already wait for 14.6.
- **Private fonts:** `IDWriteFontSetBuilder1::AddFontFile` (Windows 10 build 14393) adds a font file to a custom set ([dwfont]; Read). Make a collection from it and let `draw.rs` search it after the system collection. Nothing is installed on the PC.
- **Licences:** Roboto, Open Sans, Montserrat, Poppins and Inter each have an `OFL.txt` in Google's repository today (checked, [gfonts]). The SIL Open Font License allows bundling with software; ship the copyright and licence text; do not modify a font that reserves its name ([ofl]; Read).
- **Goes wrong:** the site may serve another version or a cut-down variable font; then the picture check fails and the text stays as pixels, which is safe. The exe grows.
- **ADR:** new; 0066 says system fonts and no similar font. This is the same font, not a similar one. **Test:** `text_probe` on 20 to 30 sites before and after.

## 12. OCR

- `Windows.Media.Ocr.OcrEngine` is in Windows 10 and later, returns lines and words with rectangles, has a maximum image size and uses installed languages ([ocr]; Read). Use through the `windows` crate (`Media_Ocr`, `Graphics_Imaging`; UNVERIFIED names). That it works without a package is UNVERIFIED but likely.
- The newer `TextRecognizer` runs only on devices with an NPU ([winai]; Read). Not for a general tool.
- **Use:** "read what is in this box" and reading under the pointer where accessibility gives nothing. Take the crop from the frame we already hold; enlarge 2x first (**Our reading**: small UI text reads badly).
- **Where:** its own thread in `cv-platform-win`; ordering and clean-up of words in `cv-core`.
- **Goes wrong:** wrong words spoken as if certain; say it is recognised text. **A password shown in clear on screen would be read.** Before OCR, refuse an area that overlaps any element not known to be non-password, and decide what "can't tell" means for a picture. This needs an explicit rule in the ADR.
- **Test:** feed saved test pictures; fake engine for the logic.

## 13. Sign-in screen, UIAccess, signing

### Registration and secure desktop

- Register under `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Accessibility\ATs\<Company_Product_v#>` with name, description, profile, `ATExe`, `StartExe` and more; needs elevation ([atreg]; Read).
- `SecureDesktopAccommodation` can name `magnifierpane` (Windows Magnifier), `Narrator`, `osk` or `none`. `TerminateOnDesktopSwitch` 0 stops Windows ending us at each switch; without it we run in a job and restart each time. A separate per-user "Configuration" value starts it after install and on the logon desktop (Read).
- **Small version (13a):** installer writes the registration with `magnifierpane` as the stand-in. Removed at uninstall.
- **Full version (13b):** our own program on the secure desktop runs with high rights. Microsoft says UIAccess does not reach system-level UI ([uiasec]; Read) and that only a LOCAL_SYSTEM program can duplicate the secure desktop ([dup1]; Read). It would need a stripped, safe mode: no file dialogs, no links, settings copied through `ATConfig`.

### UIAccess and signing

- UIAccess needs a signature, an install under a protected folder such as Program Files, and the manifest flag ([uiasec]; Read). ADR 0055 to 0057 already cover this; signing is on hold.

| Choice | Price and rule, seen 2027-01-02 |
|---|---|
| Azure Artifact Signing | public trust for organisations in US, Canada, EU, UK, Australia, New Zealand, Japan, South Korea, Singapore, Switzerland, Norway, Israel; **individuals only US and Canada** ([asq], page updated 2026-11-20; Read). From $9.99 a month ([screen]; Read); the price page showed no numbers |
| Certum Open Source (cloud) | €49 shown ([certum]; Read, undated). ADR 0056: the certificate shows "Open Source Developer" and the legal name |
| SignPath Foundation | free; OSI licence, released and documented project, "verifiable reputation", build-from-source, manual approval; publisher shows as SignPath Foundation ([signpath]; Read) |
| Ordinary OV | roughly $130 to $400 a year on resellers; certificates now last at most about 15 months (Reported, [ov]; ADR 0056 cites the rule) |

- The repository still has no licence file (no `LICENSE` in the root, checked). SignPath and Certum's offer need one (ADR 0056).
- **SmartScreen:** any new signed file can still warn until it has history; EV no longer skips this; Store apps do not warn ([screen]; Read).
- **Smart App Control:** blocks unsigned files without good reputation ([screen]; Read). A registration-free toggle in Windows Security and an October 2026 greyed-out bug with a later fix are reported ([sac]; Reported).

## 14. Magnification API as a fallback

Clearview already calls it to hide the cursor (`MagShowSystemCursor`).

- `MagSetFullscreenTransform(level, xOffset, yOffset)`: level 1 to 4096, whole-pixel offsets relative to the primary monitor ([magfs]; Read). `MagSetFullscreenColorEffect` applies a 5x5 matrix ([magintro]; Read).
- It is done by Windows' compositor, so there is no capture to fail. **Our reading:** it should also show windows that refuse capture; ZoomText 2027 is reported to offer such a mode (earlier research). Test it.
- `MagSetInputTransform` needs UIAccess ([magin]; Read). Microsoft says mouse input needs it since Windows 10 1703 ([magfs]).
- **A way round, Our reading, must be tested:** with "proportional" following, `offset = p * (1 - 1/z)`, the screen shows at point `p` what really is at `p`. So the pointer is drawn where it really is, and clicks should land correctly with no input transform.
- Limits: no bicubic, no sharpening, no redrawn text, no marks, only matrix colours (no invert brightness, no replace colour). Whole-pixel offsets move in 10-pixel jumps at 10x. Primary-monitor coordinates. Not for 32-bit programs on 64-bit Windows ([magintro]).
- **Where:** a second kind of host behind the same tracking; runs on the render thread with our overlay hidden. Teardown must set level 1 and zero colour effect on every exit (Invariant 17). What Windows does if the process dies is UNVERIFIED; that is the first thing to test.
- **ADR:** new. Step one (S): a probe program that sets 2x for ten seconds, on the user's go.

## ADRs this would need

In a sensible order:

1. Giving up: capture health, hiding, telling the user, rebuilding wgpu (1a, 1b).
2. Settings that survive, and saved sets (2a, 2b); per program later.
3. Following choices and the keep-in clamp (3a); moving the pointer (3b).
4. Colour set and uniform layout (4).
5. Marks, and focus rectangles with speech off (5).
6. Start, single instance, log file, tray, restart (7). May be two.
7. User hotkeys (8a); Caps Lock hook (8b, reverses 0014); plain reading keys (8c, reverses parts of 0014 and 0029).
8. Announcing events (9a); the one UIA notification handler, or not (9b, against Invariant 8); selection (9c, extends Invariant 9).
9. Second capture path and multiple adapters (1d, 1e).
10. Lens, line, freeze (6, after PRODUCT.md changes).
11. Private fonts (11, changes 0066). OCR and its password rule (12).
12. Assistive technology registration (13). Magnification fallback (14).

## Corrections to earlier documents

- `zoomtext-comparison.md`, "Behind" table and section 6: the toolbar now exposes AccessKit (ADR 0073); that gap is closed.
- Section 3 "driver resets ... The overlay stays": more exactly, nothing handles it; depending on the error wgpu ignores it or panics the render thread (**Our reading** of wgpu 30).
- Section 4 "invert brightness, second way 13.3": true only with the older brightness weights.
- Section 9 "Safe way out, S to M": hiding and telling is M; with device rebuild it is M to L.
- Section 9 "Tray icon, start with Windows, M, S": add single instance and a log file, and the `Run` delay.
- Formulas in sections 2 and 4 otherwise check out.

## Not found or not checked

- Whether Windows removes a full-screen magnification transform when the process dies.
- Whether WGC shows a border for an unpackaged program in practice; version rules for its 24H2 settings.
- How duplication looks on an HDR screen.
- What UIA gives in new Outlook, Acrobat Reader, Edge's PDF view and Excel.
- Whether any WinEvent carries UIA notifications.
- `Windows.Media.Ocr` and `UserNotificationListener` without package identity.
- UIPI effects on `SetCursorPos`, hooks and hotkeys over admin windows.
- Artifact Signing's current price table (page showed placeholders).
- The UIA event overview page and one docs.rs page returned "not found".
- Reported items above come from search summaries and were not opened.

## Sources

[asq]: https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart
[screen]: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation
[signpath]: https://signpath.org/terms.html
[certum]: https://shop.certum.eu/open-source-code-signing-on-simplysign.html
[ov]: https://costgoat.com/compare/code-signing
[sac]: https://www.ghacks.net/2026/10/17/microsoft-confirms-windows-11-kb5127648-update-can-block-users-from-turning-on-smart-app-control/
[atreg]: https://learn.microsoft.com/en-us/windows/win32/winauto/ease-of-access---assistive-technology-registration
[uiasec]: https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-securityoverview
[magfs]: https://learn.microsoft.com/en-us/windows/win32/api/magnification/nf-magnification-magsetfullscreentransform
[magin]: https://learn.microsoft.com/en-us/windows/win32/api/magnification/nf-magnification-magsetinputtransform
[magintro]: https://learn.microsoft.com/en-us/windows/win32/winauto/magapi/magapi-intro
[events]: https://learn.microsoft.com/en-us/windows/win32/winauto/event-constants
[uiaraise]: https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcoreapi/nf-uiautomationcoreapi-uiaraisenotificationevent
[notifsearch]: https://xa11y.dev/reference/platform-details/
[chromium]: https://chromium.googlesource.com/chromium/src/+/71.0.3569.1/content/browser/accessibility/browser_accessibility_manager_win.cc
[unl]: https://learn.microsoft.com/en-us/uwp/api/windows.ui.notifications.management.usernotificationlistener
[affinity]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity
[setcursor]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setcursorpos
[restart]: https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-registerapplicationrestart
[run]: https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys
[taskdelay]: https://learn.microsoft.com/lb-lu/windows/win32/TaskSchd/logontrigger-delay
[startup]: https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.startuptask
[notify]: https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shell_notifyiconw
[nid]: https://learn.microsoft.com/en-us/windows/win32/api/shellapi/ns-shellapi-notifyicondataw
[trayicon]: https://docs.rs/tray-icon/latest/tray_icon/
[rhk]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey
[llkb]: https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc
[dda]: https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api
[dup1]: https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_5/nf-dxgi1_5-idxgioutput5-duplicateoutput1
[d3dlost]: https://learn.microsoft.com/en-us/windows/uwp/gaming/handling-device-lost-scenarios
[wgpudev]: https://docs.rs/wgpu/30.0.1/wgpu/struct.Device.html
[border]: https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession.isborderrequired
[wgcmon]: https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createformonitor
[wgcsearch]: https://github.com/robmikh/Win32CaptureSample/issues/82
[serdeother]: https://serde.rs/variant-attrs.html
[onecore]: https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizeroptions
[adapter]: https://github.com/gexgd0419/NaturalVoiceSAPIAdapter
[nvdaword]: https://github.com/nvaccess/nvda/blob/master/source/NVDAObjects/UIA/wordDocument.py
[nvdaissues]: https://github.com/nvaccess/nvda/issues/18261
[outlook]: https://betanews.com/article/microsoft-extends-classic-outlook-for-windows-support-until-at-least-2035/
[edgepdf]: https://learn.microsoft.com/en-au/deployedge/microsoft-edge-pdf
[dwfont]: https://learn.microsoft.com/en-us/windows/win32/api/dwrite_3/nn-dwrite_3-idwritefontsetbuilder1
[gfonts]: https://github.com/google/fonts/tree/main/ofl
[ofl]: https://openfontlicense.org/ofl-faq/
[ocr]: https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine
[winai]: https://learn.microsoft.com/en-us/windows/ai/apis/text-recognition
