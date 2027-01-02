# PRODUCT

Draft 1, 2026-10-08. What Clearview is, who it's for, what v1 contains and what it doesn't. docs/ROADMAP.md is built from this file and docs/STATUS.md. If the roadmap and this file disagree, this file wins until it is changed.

## What it is

A free screen magnifier for Windows in the style of ZoomText, for people with low vision. It is built as a core that watches the system, with the magnifier on top. A screen reader can be added later on the same core without changing the magnifier.

## Who it's for

- Primary tester: a long-time ZoomText user on Windows 11, single monitor, usually at 10x.
- Target users: anyone with low vision doing everyday computing: web browsing, email, files, Word documents.
- Free and open. Selling only if it becomes necessary.

## Principles

1. High zoom is the normal case. 10x must be smooth and readable, not an edge case.
2. Never leave the machine broken. Work area, system cursor and cursor clip are restored on exit, on crash and on kill.
3. Real use decides. Get a usable build to the tester early, then ask what's missing, rather than guessing features.
4. Small steps. Each step is small enough to understand and review. Work runs through /flow:next, /flow:step and /flow:adr.
5. No speech in v1. Speech is v1.1, built after the magnifier is solid (see "Speech (v1.1)").

## Architecture

Three layers:

- **Core**: watches the system and reports positions. v1: pointer position and caret position. Later: keyboard focus, element under the pointer, text.
- **Magnifier**: capture, rendering, tracking policy (what to follow and when), fullscreen and docked modes, hotkeys, settings UI.
- **Reader** (v1.1): consumes the same core events plus text, and speaks. See "Speech (v1.1)".

Per-app differences (Chrome vs Word vs File Explorer) are handled in the core, once, for both the magnifier and the reader.

Platform code stays behind a seam so Linux can be added later, but no Linux work happens before Windows v1. Crate names and trait boundaries are decided in an ADR.

## v1 (Windows)

### Must

1. **Fullscreen mode.**
2. **Docked mode, overlay style.** The panel sits on one screen edge on top of the desktop. The desktop is not resized and windows do not shrink. The mouse can move under the panel, and the panel shows that area magnified. As the pointer nears the panel, the unmagnified area pans smoothly to show the strip the panel covers, without moving real windows; clicks land where the pointer is drawn. The panel and the pan view are excluded from capture so they never magnify themselves. This replaces the current AppBar docking.
3. **Zoom 1x to 20x**, smooth at 10x and above.
4. **Hotkeys**: on/off, zoom in, zoom out. Ctrl+Alt+Shift+Z stays for on/off until the hotkey ADR decides the scheme.
5. **Tracking**: follow the mouse by default; follow the text caret while typing; go back to the mouse when it moves. Must work in Chrome, Edge, File Explorer, Word, Notepad and the tester's email app.
6. **Multiple monitors**: fullscreen and docked both work on any monitor, and the view follows the mouse between monitors.
7. **Colour filters** (done).
8. **Settings persistence** (done, 2.2).
9. **Clean exit** in every case (STATUS Finding 9).
10. **Performance** acceptable at the tester's resolution and at 4K. Thresholds set when first measured.

### Should (in v1 if cheap)

- Cursor enhancement: large pointer, colour (blue), thicker outline.

### Not in v1

- Speech of any kind (it is v1.1, see "Speech (v1.1)"). The cv-tts code is behind the `tts` build flag, on by default since 2026-10-15, and since 13.1 speech is on by default; switched off, it can't affect the magnifier.
- Keyboard focus tracking (Tab, arrows through menus). First item after v1.
- Redrawing text from its font (ZoomText's xFont). It is its own milestone, M7, built while v1's release steps are on hold; v1 does not wait for it (see "Redrawn text (M7)").
- Lens, line and freeze windows.
- Linux.
- Scripting.

### Needed before public release, not before tester builds

- UIAccess manifest, signing and installer. Without UIAccess the magnifier can't follow into elevated windows; that's acceptable for testing.
- A test on a clean Windows install.

## Milestones

- **M1 Tester build 1**: fullscreen, mouse tracking, on/off and zoom hotkeys, settings, clean exit. Installed by hand on the tester's machine. Feedback collected before M2 is planned in detail.
- **M2 Docked overlay**: overlay docked mode with capture exclusion, all four edges.
- **M3 Caret tracking**: mouse and caret switching in the app list above.
- **M4 Multi-monitor and performance**: both modes on any monitor; measured at native and 4K.
- **M5 v1**: cursor enhancement, UIAccess, signing, installer, clean install test.

v1 is done when the tester uses Clearview instead of ZoomText for a full week of normal use.

- **M6 v1.1 (speech)**: the stages in "Speech (v1.1)", each ending in a tester build. Done when the tester uses Clearview's speech instead of ZoomText's for a full week.

- **M7 Redrawn text**: the steps in "Redrawn text (M7)". Done when the tester has used it for a week and decided whether it is on by default.

- **M8 Toolbar**: the toolbar with the Magnifier tab. Done when you have used it for a few days.
- **M9 Reader tab**: every setting is on the toolbar and the old panel is gone.
- **M10 Toolbar spoken and checked**: Clearview speaks its own toolbar, and it is checked in Narrator. Done when the tester has used it for a week.
- **M11 Toolbar at high zoom**: every control can be read and set at 14x. Done when you have used it there.
- **M12 Toolbar before the tester**: plain words, Picture and text on the Magnifier tab, a reset that can be undone, and a version number. Done when you have approved it.

The plan for 2027 (your decision, 2027-01-02), Phases 21 to 26 in docs/ROADMAP.md. Each is done when you have tried it.

- **M13 Never a stuck screen**: no frozen or black picture without a way out, the pointer always in view, settings that survive, and starting with Windows.
- **M14 Speech for the window, controls and typing**: alerts and tooltips, say again, spelling, selections, lock keys and capitals.
- **M15 Following at 10x**: edge or centred, the pointer brought into view, 1x and back, a look at the whole screen.
- **M16 Colours and marks**: a key for your colours, invert brightness, contrast, two colours, and marks on the text cursor, pointer and focus.
- **M17 Keys**: hotkeys you can change, a ZoomText-like set, plain keys while reading, and wheel zoom.
- **M18 Reading in more places**: Word, Outlook and PDFs, reading from the mouse, and reading with speech off.

## Toolbar (M8 to M12)

A toolbar replaces the settings panel. It is laid out like ZoomText's, without copying its icons, branding or artwork. It is built before the tester's week (your decision, 2026-12-31). The numbered plan is Phases 15 and 17 to 20 in docs/ROADMAP.md.

- A Menu button on the left, then tabs: Magnifier, Reader, Tools.
- Split buttons: a click toggles, the arrow opens the settings.
- Big icons with text labels, readable with low vision, and a high contrast option.
- Everything can be done by keyboard, and every control has a name, a role and a state for screen readers.
- Esc minimises it, and a hotkey brings it back.
- Only features that work have a control: no dead buttons, and an empty tab is hidden.
- No setting that works today is lost.

## Redrawn text (M7)

Text is drawn again from its own font at the zoomed size, instead of enlarging its pixels. The numbered plan is Phase 14 in docs/ROADMAP.md.

- Browsers first (Brave, Chrome, Edge), then File Explorer and Windows, then Notepad and code editors, then LibreOffice if it can be made to work.
- Where text can't be read or doesn't match the picture, the enlarged picture shows, as today. It must never show wrong text or break.
- While a page scrolls the enlarged picture may show; text turns sharp when it stops.
- Where a site doesn't name its font, such as BBC News, its text stays as it is today. A similar font was tried and dropped (your decision, 2026-12-28): it let wrong text through.
- No code is loaded into other programs. Text that is read is never logged or saved, and password fields are not read.
- Off by default until the tester decides. Switched off, the magnifier behaves exactly as before.

## Speech (v1.1)

Speech is the release after v1. It does not change the v1 gate or the v1 list above. It is built in stages, each ending in a tester build, so the tester can use one stage while the next is built. The numbered plan is the "Speech track (v1.1)" in docs/ROADMAP.md (Phases 8 to 13).

### Stages

0. **Groundwork** (Phase 8): audit of the old reader code, the voice engine, the speech pipeline and the speech hotkeys decided in ADRs, then the engine, speech on/off and silence.
1. **Focus and program echo** (Phase 9): hear what has focus and which window or dialog you're in. Reading commands on hotkeys. Optionally the magnifier follows keyboard focus.
2. **Typing echo** (Phase 10): characters and words as you type, and what moving the caret speaks.
3. **Mouse echo** (Phase 11): the word, line or element under the pointer.
4. **Reading documents** (Phase 12): continuous reading and stepping by word, line, sentence and paragraph, with the magnifier following and highlighting the spoken word.
5. **Release** (Phase 13): speech on by default, checks in elevated windows, a clean install test, and the tester's week.

### Rules

- With speech switched off, the magnifier behaves exactly as before.
- Password fields are never spoken: no characters, no words, no length. "Can't tell" is treated as a password field.
- No UI Automation or MSAA call runs on the render thread. A hung app must not freeze the magnifier or stop speech from being silenced.
- The text that gets spoken is pure logic in the core with unit tests.
- Defaults follow what the tester actually uses (ROADMAP 8.3), not what ZoomText ships with.

### ADRs this needs

Voice engine (8.4), speech pipeline (8.5), speech hotkeys (8.6), focus events (9.3), typing echo (10.1), mouse echo (11.3) and reading (12.1).

### Later, not planned here

DocReader-style reformatted reading view, Background Reader, Recorder, OCR and camera, Braille, per-app scripting, Linux speech.

## ADRs this needs

- Platform seams and core boundaries (the planned ADR 0004), including when to upgrade wgpu 22 and eframe 0.29.
- Docked overlay: click-through topmost window plus capture exclusion. Needs a prototype first, because of a known 24H2 issue where an excluded overlay still triggers new frames.
- Caret position sources per app type (classic Win32, Chromium, Office). The riskiest item in v1.
- Hotkey scheme: modifier combinations via RegisterHotKey, or a Caps Lock modifier like ZoomText via a low-level keyboard hook.

## Later

Speech is no longer here: it is "Speech (v1.1)" above.

1. Keyboard focus tracking (ROADMAP 9.9 may pull it into the speech track).
2. Lens and other window types if testers ask for them.
3. Linux: X11, then Wayland.
4. Scripting: per-app scripts in the spirit of JAWS. Likely a separate project; the core's event API should not rule it out.

## Open questions

- Which email app the tester uses.
- Which ZoomText hotkeys the tester relies on (ask once M1 is in their hands).
- How the tester uses ZoomText's speech today: echo modes, voice, rate, hotkeys (ROADMAP 8.3).
- Voice engine and natural voices (ROADMAP 8.4).
- Whether anyone needs the old AppBar split once overlay docking works. Default: no, it's removed.
- Performance thresholds.
