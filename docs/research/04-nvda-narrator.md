# NVDA and Windows Narrator

Written 2027-01-02. Made by one researcher from public web pages and NVDA's public repository (facts only, no code copied). Neither screen reader was run.

NVDA is the free, open-source screen reader from NV Access. Narrator is the screen reader built into Windows. A screen reader says aloud what is on the screen.

**How sure:** **Read** = I opened the source and it says so. **Reported** = a search snippet, one person's word, or a second-hand page. **UNVERIFIED** = from memory, or I could not confirm it. **Our reading** = worked out by me. The letters in brackets point to the sources at the end.

**Versions:** NVDA's current release is 2026.3.3 (December 2026). NVDA 2027.1 is on the beta branch and not released; 2027.2 is in development. No 2027 beta download was found ([GH-R], [CH-B], [CH-M]). Read.

## The short version

1. **NVDA now has its own free screen magnifier** (since 2026.2). It is full screen only, 1x to 50x, with three colour choices (normal, grey, inverted) ([UG]). Read.
2. **It is young.** No docked or lens view, no smoothing setting, no marks for the text cursor, jerky movement, and open reports of tracking misses and freezes ([GH]). Read.
3. **Docked and lens are planned, not built.** The docked file in the source is an empty shell ([SRC-D]). No date. Read.
4. **It needs an installed copy to click accurately.** Windows only lets a trusted ("UIAccess") program redirect the mouse into a magnified picture ([MS-IT], [UG]). Read.
5. **Narrator has no magnifier of its own.** Windows Magnifier does that job. Narrator's voices are the best part: "natural" and "HD" voices that run on the PC ([N-G]). Read.
6. **Other programs are not given Narrator's natural voices.** Microsoft publishes no way for us to use them. One free add-on gets at them by using keys taken from system files, which its author calls a hack ([ADP]). Read. Do not depend on it.
7. **Both say much more than we do:** typed command keys, lock keys, progress bars, notifications, tooltips, selected text, spelling, repeat last, speech history.
8. **NVDA has strong safety habits worth copying:** it notices its own freeze, stops waiting for a hung program, restarts after a crash, and stops restarting if it keeps crashing ([SRC-W], [CH]). Read.
9. **Passwords:** NVDA speaks asterisks instead of the letters ([SRC-O]). Read. Narrator's typing behaviour in password fields was not found in its guide.
10. **The case for our program is narrower but still real:** docked view, smooth and sharp text at 10x, following the text cursor well, marks, richer colour, and calm speech set up for someone who can see. Our reading.

## 1. NVDA's built-in Magnifier

### What it is

| Point | Fact | Sure | Source |
|---|---|---|---|
| First release | 2026.2, about 31 August 2026 | Read (date from our earlier doc) | [CH], [IP-0908] |
| Views | Full screen only. "Docked modes planned" | Read | [CH] |
| Zoom | 1x to 50x (100% to 5000%), default 200%, fixed steps. A community review says half steps | Read / Reported | [UG], [D20896] |
| Colour | Normal, greyscale, inverted. No brightness, contrast, tint or two-colour | Read | [UG] |
| Follows | Mouse, system focus, review cursor, navigator object (NVDA's own "reading pointer"). All on by default | Read | [UG] |
| Text cursor | Not a separate target: the "system focus" target uses the caret when there is one | Read | [SRC-F], [#20360] |
| Where the target sits | "Center" (default) or "Relative" (the point keeps the same relative place on screen). No "move only at the edge" choice | Read | [UG] |
| Removed in testing | "True centre" and "Border" modes, and "keep mouse centred". They blocked the taskbar and clicks | Reported | [D20896], [#20073] |
| Docked / lens / fixed | Names exist in the source; no working code for docked. A fixed-window pull request was not merged | Read / Reported | [SRC-D], [D20896] |
| Smoothing of pixels | No setting. Asked for in [#20774] (open) | Read | [UG], [#20774] |
| Smooth movement | Not done for tracking: the view jumps. Asked for in [#20060] (open). The screen overview does zoom smoothly | Read | [#20060], [UG] |
| Windows interface used | The Magnification API: full-screen transform, colour effect and input transform. An update timer of 12 ms | Read | [SRC-M] |
| Requirements | 64-bit Windows 10 or 11. Installed copy for correct mouse and touch | Read | [UG] |
| Remembers state | Yes, including on/off. Since 2027.1 (beta) profiles no longer interfere with its settings | Read | [UG], [CH-B] |

### Keys

NVDA key = Insert, or Caps Lock if chosen.

| Action | Key |
|---|---|
| On / off | NVDA+Shift+W |
| Zoom in (also starts it) / out | NVDA+Shift+= / NVDA+Shift+- |
| Cycle colour | NVDA+Shift+I |
| Whole-screen overview | NVDA+Shift+L |
| Pan | NVDA+Alt+arrows |
| Jump to a screen edge | NVDA+Shift+Alt+arrows |
| Cycle tracking mode; move mouse to view | No key given |

Source: [UG]. Read.

**Screen overview:** zooms out to 1x smoothly, waits until the mouse has been still for about 2 seconds, then zooms back in at the new mouse place ([UG]). Read. A nice idea for "where am I?".

### Known problems (public issue tracker, as read 2027-01-02)

All Read from the issue text. "Open" was the state on that day. One report is one person's experience.

| Problem | Issue |
|---|---|
| View and zoom freeze now and then until the magnifier is turned off and on | [#20488] open |
| An error can make it flicker and switch itself off | [#20860] open |
| Text cursor lost in Visual Studio Code at line ends and empty lines | [#20821] open |
| In Firefox edit fields it sometimes shows the field's top left instead of the cursor | [#20415] open |
| Not following in PowerPoint slideshow, OCR results, browse-mode cursor, message windows | [#20290], [#20331], [#20358], [#20410] open |
| Mouse wheel scrolling can throw the view to the top left | [#20685] open |
| Movement is jerky | [#20060] open |
| Nothing tells the user when tracking has stopped working | [#21111] open |
| Starts even if Windows Magnifier runs at 100%, and they conflict | [#21152] open |
| Lock screen and UAC (the "allow this app" prompt) stopped or crashed it; UAC fixed for 2027.1 | [#20636], [#21062], [CH-B] |
| Screen size or rotation change ignored; fixed for 2027.2 | [#21146], [CH-M] |
| Portable copy: clicks land in the wrong place | [UG], [#21156] |

Safety fixes already shipped: a limit on fast colour changes, because flashing can cause seizures ([CH] 2026.3), and no screen flash when hiding the screen after a colour change (2026.3.2). Read.

### Planned

- Phase 1 (full screen) done. Phase 2: bug fixes, docked (top, bottom, left, right, size as % of screen) and a "lens" window that follows the pointer. Phase 3 later; multi-monitor design after that ([D19462]). Read. It is a plan, not a promise.
- NV Access says docked and windowed modes are a high priority once full screen is polished, and that people who use docked or lens in Windows Magnifier may want to stay there for now ([IP-0908]). Read.
- A user in that discussion says they cannot do without "true centre" ([D19462]). One person. Read.

### How this changes the case for a separate free magnifier

Our reading, built on the facts above.

- **Gone:** "there is no free magnifier with a proper screen reader." There is now. Zoom range and basic inversion are not selling points.
- **Still ours:** docked view (all four edges, with sliding of the hidden part), choice of smoothing, sharpening, fringe removal, redrawn browser text, real pointer shape at up to 6x size, no need to learn screen reader keys, speech that does not take over the keyboard.
- **A warning:** NVDA's magnifier knows what is focused and what is being read, so its following can get very good. It has a large community and fast releases (three feature releases in 2026). Expect docked view in 2027. Do not build our plan on NVDA staying weak.
- **Running both:** NVDA's advice is not to run two magnifiers ([IP-0908]). A user of our magnifier can still use NVDA for speech only. Test that our overlay and NVDA get on (not checked).

## 2. What is spoken

### NVDA

| Situation | What NVDA does | Sure |
|---|---|---|
| New window or dialog | Title (NVDA+T repeats it). A dialog's text is read when it opens, if "object descriptions" is on. NVDA+B reads the whole window | Read [UG] |
| Focused control | Name, type, value, state, description, shortcut key, position ("1 of 4"). Each extra can be switched off; there is no "detail level" number | Read [UG] |
| Typed characters | Off / only in edit fields / always (NVDA+2) | Read [UG] |
| Typed words | Same three choices (NVDA+3) | Read [UG] |
| Command keys | A switch (NVDA+4): speaks non-character keys and shortcuts | Read [UG] |
| Passwords | Each typed character is replaced by "*"; word echo is skipped. Passwords in some terminals can be switched to spoken | Read [SRC-O], [UG] |
| Capitals | Higher pitch (a percentage), "cap" before single letters, or a beep | Read [UG] |
| Lock keys | A beep when typing shifted letters with Caps Lock on. Speaking "caps lock on" itself | Read [UG] / UNVERIFIED |
| Progress bars | Off / speak / beep (pitch rises) / both (NVDA+U); background windows optional | Read [UG] |
| Notifications, balloons, tooltips | Each a switch | Read [UG] |
| New text in terminals and chats | "Dynamic content changes" (NVDA+5) | Read [UG] |
| Suggestion list appears | A sound | Read [UG] |
| While typing | A new key stops speech (switch); separate switch for Enter | Read [UG] |
| Selected text | Spoken as you select. 2027.2 adds a length limit, after which only the count is said | Read [UG], [CH-M] |

**Speech modes** (NVDA+S): talk, on-demand (speaks only when asked), off, beeps ([UG]). Read. "On-demand" is close to what a sighted magnifier user may want.

### Narrator

| Situation | What Narrator does | Sure |
|---|---|---|
| Window | Narrator+T title, Narrator+W title and contents | Read [N-2] |
| Detail | Five "verbosity" levels: 1 text only, 2 some control detail, 3 all control detail (default), 4 some text detail, 5 all text detail. A separate "context" level for what surrounds a control, said before or after it | Read [N-4], [N-7] |
| Order of parts | Since January 2026 you choose which parts are said and in what order, per control type and per app (Narrator+Alt+P) | Read [N-G] |
| Typing | Separate switches: letters and punctuation (Narrator+2), words, function keys, navigation keys, lock keys, modifier keys | Read [N-7] |
| Capitals | Nothing by default; "cap" or higher pitch (pitch not with natural voices) | Read [N-4] |
| Lock keys | A sound when Shift is pressed with Caps Lock on; lock keys can be announced | Read [N-D], [N-7] |
| Sounds instead of words | For common things (link, scan mode, spelling error) | Read [N-D] |
| Passwords | Typing behaviour not described in the chapters read. A fix list shows a card security field read as "hidden" | UNVERIFIED / Read [N-H] |
| Progress bars, notifications, tooltips | Not described in the chapters read | Not found |

## 3. Reading and moving about

| Feature | NVDA | Narrator |
|---|---|---|
| Stop / pause | Ctrl stops, Shift pauses and resumes [UG] | Ctrl stops [N-2] |
| Say all (read on from here) | NVDA+Down. Reads by sentence by default since 2026.3, or paragraph or line [UG], [CH] | Narrator+R from cursor; Narrator+Down document [N-B] |
| Skim (jump while it keeps reading) | Optional "skim reading in say all" [UG] | Not found |
| Character, word, line, sentence, paragraph | Arrows, plus review keys; twice spells, three times "Alpha, Bravo" [UG] | Own key sets for each, also page; twice spells [N-4] |
| Explore without moving focus | Object navigation and three "review" modes: object, document, screen [UG] | A "Narrator cursor" with views; an advanced mode walks the tree [N-7] |
| Web and documents | Browse mode: arrows read, single letters jump (H heading, K link, F field, T table). NVDA+Space swaps to focus mode [UG] | Scan mode (Narrator+Space), same idea and similar letters; on by itself in browsers and Outlook [N-3] |
| Element lists | NVDA+F7: links, headings, fields, buttons, landmarks, with a filter box [UG] | Narrator+F5 landmarks, F6 headings, F7 links [N-B] |
| Find | NVDA+Ctrl+F [UG] | Narrator+Ctrl+F [N-B] |
| Word | Row and column headers, comments, optional browse mode and element list [UG] | Comments, headings, lists and tables improved 2025 to 2026 [N-G], [W26H2] |
| Excel | Headers, elements list of charts, notes, formulas, sheets [UG] | An extension; order of value, cell name and context can be changed [N-F] |
| Outlook | HTML mail in browse mode [UG] | An extension that gives status, sender, subject and skips noise; mail reads by itself [N-E] |
| PDF | Adobe Reader and Foxit in browse mode [UG] | Through Edge; not checked |
| Repeat / history | NVDA+X repeats, twice shows it in a window; NVDA+Ctrl+X copies (2026.3) [UG], [CH] | Narrator+X repeat, Narrator+Ctrl+X copy, Narrator+Alt+X window with the last 500 phrases, live [N-2], [N-7] |
| Input help | NVDA+1: keys say what they do [UG] | Narrator+1 [N-2] |

## 4. Mouse, highlight, OCR, AI, sounds

- **NVDA mouse tracking** (NVDA+M): reads the text under the pointer, by paragraph where it can; optional control type; optional beeps whose pitch and left/right show where the pointer is. The extra two are off by default ([UG]). Read.
- **NVDA Visual Highlight** (off by default, turned on in settings): solid blue = focus and navigator together, dashed blue = focus, pink = navigator object, yellow = browse-mode cursor ([UG]). Read. This corrects [D20896], which says NVDA has no focus marking. It is not a pointer or text-cursor enhancement.
- **Narrator highlight:** a blue box round the Narrator cursor, a switch ([N-7]). Read. Mouse reading is a Narrator setting too.
- **NVDA OCR** (text recognition in a picture): NVDA+R on the current object, using Windows OCR; result is a page you can arrow through and click; can refresh itself. Since 2026.3 it works while NVDA's magnifier is on ([UG], [CH]). Read.
- **NVDA AI image descriptions:** none found in the 2026.3.3 guide or change list. Add-ons were not checked.
- **Narrator image descriptions:** Narrator+Ctrl+D. Copilot+ PCs describe on the PC; since March 2026 others can send the image to Copilot, only when asked ([N-G], [N-2]). Read. Also web page summary (Narrator+S).
- **Narrator OCR:** not found.
- **Audio ducking** (lower other sounds while speaking): NVDA installed copy only, three choices; Narrator has a switch ([UG], [N-7]). Read.

## 5. Voices and speech settings

| | NVDA | Narrator |
|---|---|---|
| Default voice | Windows OneCore. Also bundled eSpeak NG (free, robotic, many languages), SAPI 4, SAPI 5 (32 and 64 bit) [UG] | Windows voices, natural, HD, and SAPI 5 add-ins [N-7] |
| Settings | Voice, variant, rate, rate boost, pitch, volume, inflection, pause after punctuation; a key "ring" to change them anywhere [UG] | Speed, pitch, volume, output device; keys for speed, volume, voice [N-2], [N-7] |
| Top speed | Rate boost; figure not checked | About 400 words a minute; David, Zira, Mark about 800 [N-7] |
| Punctuation | A level (NVDA+P) and a table you can edit [UG] | Default, math, some, most, all [N-4] |
| Dictionaries (your own pronunciations) | Yes, including per voice; add-ons can ship them [UG], [CH] | Not found |
| Language switching | Yes, optional [UG] | Yes, if the voice is installed [N-4] |
| Speech viewer (text of what is said) | A floating window; stops updating while the mouse is over it [UG] | Speech recap window [N-2] |

### Narrator's natural voices: can we use them?

- They are downloaded from Settings (Narrator > Add natural voices) and then work offline. US English: Jenny, Aria, Guy; HD US English: Ava, Andrew (November 2025); more languages exist ([N-7], [N-G], [N-J]). Read.
- The documented Windows speech interface we use (`SpeechSynthesizer`) offers "Microsoft-signed voices installed on the system" and does not mention natural voices ([MS-AV]). Read. That natural voices do not appear there: Reported ([ADP], [WP-V]).
- A 2024 project note says Microsoft gates on-device neural voice models behind an application form ([TTT]). Reported.
- [ADP] (MIT licence) is a SAPI 5 wrapper that makes them usable by any SAPI 5 program. Its own README: it uses keys extracted from system files, is "more like a hack", and can stop at any Windows update. Read. Last push 2026-10-27.
- **Conclusion (our reading):** do not build on them. We already support SAPI 5, so a user who installs such a wrapper would see the voices anyway. We should neither ship nor advertise it. Check its licence terms against Microsoft's before even mentioning it.

## 6. Running, installing, safety

| Feature | NVDA | Narrator |
|---|---|---|
| Start with Windows | "Start after I sign in" and "use during sign-in" (on for fresh installs) [UG] | Switches for before and after sign-in; Win+Ctrl+Enter toggles [N-7] |
| Secure screens (sign-in, UAC) | Runs there in "secure mode": no saving, no add-ons, no log, no speech viewer [UG] | Built in [N-7] |
| Install / portable | Installer, portable copy, temporary copy, winget. Portable cannot auto-start, work with admin windows, duck audio, or click accurately with the magnifier [UG] | Part of Windows |
| Updates | Checks by itself (switch); sends version, OS and processor type [UG] | With Windows |
| Profiles | Named sets of changed settings; switched by hand, by a key, per program, or during say all [UG] | Settings sync; announcement changes per app [N-7], [N-G] |
| Add-ons | Add-on Store with channels and virus scan; NVDA says add-ons are not vetted and can do anything [UG] | "Extensions" from Microsoft only (Outlook, Excel) [N-7] |
| Remote help | Built-in Remote Access (control another NVDA through a relay with a key) [UG] | Not found |
| Screen curtain (black screen for privacy) | NVDA+Ctrl+Esc; not together with its magnifier [UG], [CH] | Narrator+Ctrl+C [N-2] |
| Reset | Factory reset with Undo (2026.2) [CH] | "Restore all default" for keys [N-7] |
| Sleep mode for one program | NVDA+Shift+S [UG] | Not found |
| Speech off but still running | Speech modes | Narrator+Shift+S (April 2026) [N-G] |

### Crash and hang handling in NVDA

Read from [SRC-W], [DES] and [CH]; facts only.

- A separate watcher expects the main loop to report it is alive. After 0.5 s of silence it can cancel a stuck message sent to another program; it allows up to 10 s in normal cases and logs a warning every 15 s while frozen.
- After a crash NVDA starts a new copy of itself. If it crashes repeatedly in a short time, automatic recovery is switched off to break the loop. Not in secure mode.
- 2026.3: when a program stops responding, NVDA drops that program's events until it recovers, and switching away brings NVDA back at once.
- 2026.3 also fetches and caches more control information in one go to cut lag, and stopped crashing File Explorer on NVDA exit.
- Lesson from the magnifier: one uncaught error stopped the update timer for good and froze the view ([#20860] comment by a contributor, 2026-11-15). Read.

## 7. Where the information comes from

| | NVDA | Narrator |
|---|---|---|
| Accessibility interfaces | MSAA (old), IAccessible2 (Firefox, Chrome and others), Java Access Bridge, UI Automation (new) [DES] | UI Automation (Microsoft's tools describe what Narrator hears from it) [MS-AS]. Reported |
| Events | Listens for changes from these interfaces [DES] | Not checked |
| Code inside other programs | Yes: C++ is injected to copy whole web pages into a "virtual buffer", because asking piece by piece is too slow [DES] | Not checked |
| Program-specific sources | Native program interfaces where accessibility is not enough [DES] | Extensions for Outlook and Excel [N-7] |
| Keyboard | Own keyboard hook with a modifier key (Insert/Caps Lock) | Insert/Caps Lock |
| Screen text without interfaces | Screen review (a model of what programs draw); misses newer drawing methods [UG] | Not checked |

The keyboard hook row is Our reading from the key behaviour in the guides.

## What this means for our program

All Our reading.

### Copy (the idea, in our own words and keys)

| Idea | From | Why |
|---|---|---|
| "Say again", with a window or list of recent speech, and copy | both | Cheap; helps someone who missed a phrase. We already build all text in one place |
| Speech-only-when-asked mode | NVDA on-demand | Suits a person who reads with the magnifier most of the time |
| Lock key announcements and "Caps Lock is on" warning | both | Small, and passwords depend on it. We never read the password, but may safely say "Caps Lock on" |
| Progress bars as beeps that rise in pitch | NVDA | No words, useful at 10x where the bar is out of view |
| Notifications spoken, and shown if outside the view | NVDA | At 10x a notification is almost never on screen |
| Screen overview: zoom out, wait for the mouse to rest, zoom back | NVDA | Easier than toggling twice |
| Pan keys and jump-to-edge keys | NVDA | We have no keyboard panning |
| Keyboard "what does this key do" mode | both | With 14 fixed hotkeys this is cheap and helpful |
| Watcher, restart after crash with a loop limit, drop a hung program's events | NVDA | A magnifier must not leave the screen stuck |
| Rate-limit colour changes | NVDA | Seizure safety when we add colour keys |
| Settings per program (later) | NVDA profiles | Already a known gap |
| Order of spoken parts fixed but detail levels few | Narrator | We have three levels; full reordering is not worth it |

### Do better

| Where they are weak | What we can do |
|---|---|
| NVDA magnifier jumps | Smooth movement with "never lose the pointer" |
| No separate text cursor tracking in NVDA | We already follow the caret by its own thread |
| No docked view yet | Ours works on four edges |
| No smoothing | Bicubic, Sharp, Smooth edges, redrawn text |
| No pointer or caret marks | Build them (already planned) |
| Silent when tracking fails | Say so, on screen and aloud |
| Keys take the keyboard over and need a modifier key | Keep the magnifier usable with no screen reader knowledge; do not take Caps Lock by default (Narrator and NVDA both want it, so a clash is likely) |
| Setup is built for blind users | Toolbar usable at 14x |

### Skip

| Feature | Why |
|---|---|
| Browse mode, quick letter keys, virtual buffers | For people who cannot see the page. Large, and needs code inside browsers |
| Object navigation, braille, touch | Not our users |
| Add-on store, Python plugins | Security and upkeep cost |
| Remote access | Windows Quick Assist and others exist (not checked) |
| Cloud image descriptions | Privacy and cost; Narrator already offers it |
| Bundling natural voices through unofficial keys | Legal and breakage risk |

### Questions this raises

- Should our program work well *beside* NVDA (magnifier only) as a supported setup? It seems wise to test it.
- NVDA is GPL. We may copy behaviour, never code. Nothing here needs code.

### Corrections and additions to our earlier docs

- [zoomtext-comparison.md](../prototypes/zoomtext-comparison.md) says the free pair lacks "marks for pointer and caret". For **focus**, NVDA has Visual Highlight and Narrator a blue box. Pointer and caret marks: not provided by either screen reader (Windows' own pointer and text cursor settings were not my topic).
- It says "NVDA 2026.2 ... 50x, no smoothing mentioned ... docked planned": confirmed. Add: since 2026.3 OCR works with the magnifier; current release is 2026.3.3.
- It says nothing about NVDA needing an installed copy for accurate clicking; add that.
- [00-clearview-today.md](00-clearview-today.md): nothing found to correct (it describes our program).

## Not found or not checked

- No screen reader was run. Announcement order in practice was not heard.
- NVDA 2027.1 beta: no download or announcement found; only the branch.
- Release day of NVDA 2026.2 not confirmed from a primary page (GitHub's rate limit).
- Whether NVDA announces "Caps Lock on" when the key is pressed: UNVERIFIED.
- Narrator: typing in password fields, progress bars, notifications, tooltips, OCR, dictionaries, crash recovery, remote use, and what interfaces it uses beyond UI Automation.
- Narrator differences between Windows 24H2, 25H2 and 26H2 beyond the dated notes. Microsoft's guide has no per-version table. 26H2 adds a braille viewer (the guide dates it September 2025), Word reading improvements, and control over which details are announced and in what order ([W26H2]).
- The guide pages mix old and new text (some keys are listed differently in two places).
- Issue states are those of the day; comments were read for only a few.
- The NVDA docs on Edge/Chrome reading paths and on multiple monitors in its magnifier were not studied.

## Sources

NVDA

- [UG]: NVDA 2026.3.3 User Guide, https://download.nvaccess.org/documentation/userGuide.html
- [CH]: What's New in NVDA, https://download.nvaccess.org/documentation/changes.html
- [CH-B]: 2027.1 changes, beta branch, https://github.com/nvaccess/nvda/blob/beta/user_docs/en/changes.md
- [CH-M]: 2027.2 changes, master, https://github.com/nvaccess/nvda/blob/master/user_docs/en/changes.md
- [GH-R]: releases, https://github.com/nvaccess/nvda/releases
- [IP-0908]: NV Access, In-Process, 8 September 2026, https://www.nvaccess.org/post/in-process-8th-september-2026/
- [D19462]: magnifier early testing discussion, https://github.com/nvaccess/nvda/discussions/19462
- [D20896]: community review of the magnifier, 28 September 2026 (author is blind; based on code and documents), https://github.com/nvaccess/nvda/discussions/20896
- [GH]: issue tracker, https://github.com/nvaccess/nvda/issues
- [DES]: technical design overview, https://github.com/nvaccess/nvda/blob/master/projectDocs/design/technicalDesignOverview.md
- [SRC-M]: https://github.com/nvaccess/nvda/blob/master/source/_magnifier/fullscreenMagnifier.py
- [SRC-D]: https://github.com/nvaccess/nvda/blob/master/source/_magnifier/dockedMagnifier.py
- [SRC-F]: https://github.com/nvaccess/nvda/blob/master/source/_magnifier/utils/focusManager.py
- [SRC-O]: https://github.com/nvaccess/nvda/blob/master/source/NVDAObjects/__init__.py
- [SRC-W]: https://github.com/nvaccess/nvda/blob/master/source/watchdog.py

[#20060]: https://github.com/nvaccess/nvda/issues/20060
[#20073]: https://github.com/nvaccess/nvda/issues/20073
[#20290]: https://github.com/nvaccess/nvda/issues/20290
[#20331]: https://github.com/nvaccess/nvda/issues/20331
[#20358]: https://github.com/nvaccess/nvda/issues/20358
[#20360]: https://github.com/nvaccess/nvda/issues/20360
[#20410]: https://github.com/nvaccess/nvda/issues/20410
[#20415]: https://github.com/nvaccess/nvda/issues/20415
[#20488]: https://github.com/nvaccess/nvda/issues/20488
[#20636]: https://github.com/nvaccess/nvda/issues/20636
[#20685]: https://github.com/nvaccess/nvda/issues/20685
[#20774]: https://github.com/nvaccess/nvda/issues/20774
[#20821]: https://github.com/nvaccess/nvda/issues/20821
[#20860]: https://github.com/nvaccess/nvda/issues/20860
[#21062]: https://github.com/nvaccess/nvda/issues/21062
[#21111]: https://github.com/nvaccess/nvda/issues/21111
[#21146]: https://github.com/nvaccess/nvda/issues/21146
[#21152]: https://github.com/nvaccess/nvda/issues/21152
[#21156]: https://github.com/nvaccess/nvda/issues/21156

Narrator and Windows

- [N-G]: Complete guide to Narrator, with "What's new", https://support.microsoft.com/en-us/accessibility/windows/narrator/complete-guide-to-narrator
- [N-2]: Chapter 2, https://support.microsoft.com/en-us/accessibility/windows/narrator/chapter-2-narrator-basics
- [N-3]: Chapter 3, https://support.microsoft.com/en-us/accessibility/windows/narrator/chapter-3-using-scan-mode
- [N-4]: Chapter 4, https://support.microsoft.com/en-us/accessibility/windows/narrator/chapter-4-reading-text
- [N-7]: Chapter 7, https://support.microsoft.com/en-us/accessibility/windows/narrator/chapter-7-customizing-narrator
- [N-B]: Appendix B, keys, https://support.microsoft.com/en-us/accessibility/windows/narrator/appendix-b-narrator-keyboard-commands-and-touch-gestures
- [N-D]: Appendix D, sounds, https://support.microsoft.com/en-us/accessibility/windows/narrator/appendix-d-narrator-sounds
- [N-E]: Appendix E, Outlook, https://support.microsoft.com/en-us/accessibility/windows/narrator/appendix-e-narrator-with-outlook
- [N-F]: Appendix F, Excel, https://support.microsoft.com/en-us/accessibility/windows/narrator/appendix-f-narrator-with-excel
- [N-H]: Appendix H, fixes, https://support.microsoft.com/en-us/accessibility/windows/narrator/appendix-h-list-of-issues-and-bugs-fixed
- [N-J]: Appendix J, history, https://support.microsoft.com/en-us/accessibility/windows/narrator/appendix-j-history-of-narrator-updates
- [W26H2]: What's new in Windows 11 26H2 (page dated 29 September 2026), https://learn.microsoft.com/en-us/windows/whats-new/whats-new-windows-11-version-26h2
- [MS-IT]: MagSetInputTransform, https://learn.microsoft.com/en-us/windows/win32/api/magnification/nf-magnification-magsetinputtransform
- [MS-AV]: SpeechSynthesizer.AllVoices, https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizer.allvoices
- [MS-AS]: accessibility testing, https://learn.microsoft.com/en-us/windows/uwp/accessibility/accessibility-testing

Others

- [ADP]: NaturalVoiceSAPIAdapter README, https://github.com/gexgd0419/NaturalVoiceSAPIAdapter
- [TTT]: TextToTalk issue 121, https://github.com/karashiiro/TextToTalk/issues/121
- [WP-V]: https://en.wikipedia.org/wiki/Microsoft_text-to-speech_voices
