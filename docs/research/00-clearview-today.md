# What Clearview does today

Written 2027-01-02 from CLAUDE.md, the ADRs, docs/PRODUCT.md, docs/ROADMAP.md, docs/STATUS.md and the code on master (e102b1c). Nothing was run. This is the baseline the other files in this folder compare against.

"Seen" means you or a recorded run saw it work. "Built" means it is in the code and has tests, but docs/STATUS.md has no run by hand.

## Magnifier

| What | Detail | State |
|---|---|---|
| Full screen | Whole monitor, 1x to 20x, 0.5 steps below 4x, 1 above | Seen |
| Docked | Top, bottom, left or right, 10 to 90% of the monitor, on top of the desktop. The uncovered part slides to show what the panel hides | Seen |
| Following | Mouse (always centred), text caret while typing, keyboard focus (a switch, off by default), word being read, our own toolbar | Seen; Word not tested |
| Monitors | The view goes to the monitor the pointer is on. First graphics card only | Seen on two |
| Picture | Bilinear, Bicubic (default), Sharp, Smooth edges; sharpen text edges; remove ClearType fringes | Seen |
| Redrawn text | Text in Brave, Chrome and Edge drawn again from its font from 2x, checked against the picture. Off by default | Seen |
| Colour | None, inverted, greyscale, greyscale inverted | Seen |
| Pointer | Real shape or circle, 1 to 6 times, fill and outline colour | Seen |

## Speech

| What | Detail | State |
|---|---|---|
| Voices | Windows OneCore and SAPI 5; voice, rate, volume | Seen |
| Window and focus | Window title, dialog text, control name, role, state, value, position; three detail levels | Seen in part; menus, tabs, position and in-window dialogs only built |
| Say commands | Title, focused item, whole window or dialog | Built |
| Typing echo | Characters, words, both, off. Never in password fields, terminals or remote desktops | Seen |
| Caret | Character, word or line the arrow keys land on | Seen |
| Mouse echo | Word, line or off, after a rest of 0.1 to 2 s | Seen |
| Reading | Start, pause and go on; step by word, line, sentence or paragraph; the view follows; the word is marked | Seen in Notepad and browsers; not in Word, email or PDF |
| Silence | Ctrl on its own | Seen |

## Program

| What | Detail |
|---|---|
| Toolbar | Magnifier tab and Reader tab, fully by keyboard, speaks itself, tested in code at 14x, high contrast choice, three sizes |
| Settings | Saved by themselves; reset with undo; one set |
| Hotkeys | 14, fixed, all Ctrl+Alt+Shift plus a key |
| Exit | Cursor shown again and windows gone on close, Ctrl+C, console close and crash |
| Elevated windows | A UIAccess build exists; signing and the installer are on hold |

## Not there

Lens, line, freeze or floating windows. Marks round the pointer, caret or focus. Other colour schemes. Edge-style following. Start with Windows, tray icon, saved sets, settings per program, changing hotkeys. Spelling, say again, speaking a selection, rate keys. Finder or element lists. OCR. Redrawn text outside browsers. Linux.

## Weak spots read from the code

None has been seen happening. I checked the first four again in the code today.

1. **Capture fails:** the capture thread retries every 250 ms and only writes to the console (crates/cv-magnifier/src/capture.rs). The view keeps its last picture. Nothing tells the user.
2. **The graphics device is lost on the drawing side:** no handler for it in crates/cv-magnifier/src/gfx.rs.
3. **A monitor on a second graphics card, or turned to portrait:** capture looks at one adapter and has no rotation code (crates/cv-platform-win/src/capture.rs).
4. **Settings file:** a value this version does not know makes the whole file invalid. It is set aside and the defaults are used (crates/app/src/settings.rs). This matters before any new colour or mark is added.
5. **The magnifier always starts off,** and nothing starts Clearview with Windows.

## What is already planned, held or waiting for you

- 6.8 with 18.3: the tester's week. 15.10 and 19.7: your own use of the toolbar. 14.6: redrawn text for a few days.
- 16.2: want, later or no for 121 ZoomText rows in docs/prototypes/zoomtext-features.md.
- 14.7 to 14.10 (redrawn text in Windows, Notepad, LibreOffice, and while scrolling) wait for 14.6.
- On hold: signing, installer, clean-install test (6.5a to 6.7, 13.2).
- 8.3, what the tester really uses in ZoomText's speech, is not known.

## Research that already exists

docs/prototypes/zoomtext-features.md (169 ZoomText features, row by row) and docs/prototypes/zoomtext-comparison.md (what matters, what users say, what it costs), both of 2026-12-28. The new files should add to these and correct them, not repeat them.
