# ZoomText and Clearview: what the research says

Written 2026-12-28 for roadmap 16.2, after 16.1. [zoomtext-features.md](zoomtext-features.md) lists every feature, row by row. This file says what matters: where Clearview can win, where it is behind, what people complain about, what each gap costs, and enough detail to build from. Numbers such as M62 are the rows of that list.

It is research, not a decision. The order in "Suggested order" is a suggestion. You choose in 16.2.

**How it was made.** Nine separate searches (versions, text quality, views, colour and pointer, speech, users, rivals, practical matters, Clearview's own code), then three checks that tried to prove the main claims wrong. What failed a check was corrected here. **Neither ZoomText nor Clearview was run.**

**How sure each claim is:**

- **Checked**: opened again by a second reader, who agreed or whose correction is used.
- **Read**: read once in the source given.
- **Reported**: one secondary source, one person's word, or a search result for a page that refused to open.
- **Our reading**: worked out from the code or the sources, not stated by them.

## The short version

1. **Clearview's best opening is redrawn text in browsers.** ZoomText does not do it: its own guide of May 2026 names browsers among programs that "lack xFont smoothing". SuperNova does not do it either. No released Windows product was found that is confirmed to do it today. ZoomText's maker is working on it, so this is a head start, not a lasting lead. (Checked)
2. **The biggest unknown in that plan is web fonts.** Clearview redraws only fonts installed on the PC (ADR 0066). How much web text that leaves out has not been measured. Measure 20 to 30 ordinary sites before 14.6.
3. **The biggest difference in daily use is how the view follows the mouse.** ZoomText appears to hold the picture still until the pointer nears the edge. Clearview moves the picture with every mouse movement.
4. **What people complain about most is speed, then freezes and black screens.** Clearview has one way to capture the screen. If it fails, the user is left with a frozen or black picture and no message.
5. **Colour gives the most for the least work**: eight rows in about three steps, all in the shader and settings.
6. **Reading is good but hard to drive.** ZoomText starts at a clicked word and then uses plain keys. Clearview needs a four-key chord for each step.
7. **Office and email are ZoomText's strong ground.** Clearview has no roadmap item for redrawn text there.
8. **Being free is no longer enough.** Windows Magnifier and NVDA are free, and both gained a lot in 2026. The opening is one free program that joins sharp high zoom with calm speech.

## Where Clearview is ahead

| What | Clearview | ZoomText | How sure |
|---|---|---|---|
| Redrawn text in browsers | Being built (14.4). Not usable yet | No. Enlarged pixels with smoothing only | Checked for 2026. For 2027, one UK distributor in November 2026: still being worked on ([guide p.134][G], [distributor][S3]) |
| Never shows a wrong word | Every run is checked against the picture (ADR 0065, 0068). A few short wrong words still pass in tests: 0.6% at 100% scaling | The guide warns of "missing or corrupted text" in some programs, and offers an exclusion list ([guide p.288][G]) | Read |
| No code inside other programs | Reads through Windows' accessibility interfaces | Loads modules into Office and others. Its UK distributor traces freezes and crashes to them ([distributor][FREEZE]) | Checked that the modules exist ([talk][VC]) |
| Passwords | A written, tested rule: never spoken, and "can't tell" counts as a password | Four guides never mention it. What ZoomText does is **not known** | Read |
| Says why it is silent | "Password field", "Program not responding", "Nothing to read here" | Not found in the guide | Read |
| Title, focus and window on one key press each | Yes (built, not hand-tested) | A three-press sequence by default ([guide p.218][G]) | Read |
| Docked mode | The uncovered part slides to show what the panel hides | Not found | Our reading |
| Cost and account | Free, open, no account, nothing sent | Paid. A US account is required since version 2026 | Read ([June post][R2606]) |

## Where Clearview is behind

The gaps that seem to matter most, in the order of this file. Each has its own section below.

| Gap | Rows | Why it matters |
|---|---|---|
| Mouse following: no "edge" choice, and the pointer can leave the view | M62, M63, M66, M69 | Felt every second of use at 10x |
| No safe way out when capture fails | M72, M76, new | The failure that locks people out |
| Colour choices, and a key for them | M38 to M44, M46 | Among the most used and praised features |
| Marks for pointer, text cursor and focus | M51 to M53 | Not in Clearview at all |
| Driving the reading | S34, S36, S01, S46 | Four keys per sentence |
| Say again, spell, speak the selection | S24, S38, S39 | Editing and checking words |
| Text in Office, email and PDF | M31, S33 | Not measured, and no item for redrawn text |
| Settings panel unreadable to screen readers | S31 | A speech user cannot set up speech by ear |
| Start with Windows, tray icon, saved sets | P11 to P13, P17 | Someone who needs 10x must find the program first |

## 1. Text quality

### What ZoomText does

- xFont draws text again from its font. An off-screen model says where text is, and the letters are drawn larger ([talk, November 2026][VC]). Checked.
- It works in Microsoft 365 (Word, Excel, Outlook, PowerPoint, OneNote), ZoomText's own windows and some parts of Windows. Not in browsers. Checked.
- It was off by default from some time in 2022, by one distributor's account, and came back in steps: Office as a trial in December 2023, on by default in March 2024 ([notes, 2024][AD24]). Checked.
- Since 2027 a "Best performance" choice switches it off, with the text gathering behind it, after a restart. The developer calls the gain very noticeable. Checked. So this work is heavy even for its maker.
- Everywhere else it has "geometric smoothing", a filter over the pixels. That is Clearview's Bilinear, Bicubic and Smooth edges.
- Smoothing while scrolling: in 2024 the UK distributor wrote that it goes away for a moment while text scrolls, as in a long email, and comes back ([article][SCROLL]). Whether 2026 and 2027 still do this is not known. Checked.

### Rivals

- **SuperNova** redraws in Office, Explorer and Notepad. In Chrome, Edge and Firefox it uses ordinary smoothing ([Dolphin's course][DC], last changed October 2025). Checked.
- **AGL Access Works**, a public C++ project of 25 October 2026, does nearly what Phase 14 does, with labels, icons and text in pictures as well. One commit, no release, and **no licence: its code may not be used** ([repository][AGL]). Checked.

### Web fonts: the open risk

- In July 2026 about 88% of front pages loaded at least one web font ([count][GF]). Checked. This counts icon and heading fonts too, so it does **not** mean that 88% of sites would stay blurry. GitHub loads one, and yet 267 of 269 words on the GitHub page in the first trial were in an installed font (ADR 0061).
- Clearview's good results come from a few pages only. BBC News, the one with its own font, gave nothing.
- **A possible fix.** Chromium's source suggests that it reports the name stored in the font file, so a site using Roboto should say "Roboto". Our reading; a probe must confirm it. If so, Clearview could load a few free fonts privately and still draw the page's *own* font, with the same strict check. The most declared families on desktop pages are Roboto (21.6%), Open Sans (15.5%), Montserrat (11.8%), Poppins (10.5%) and Inter (8.7%) ([count][GF]). This needs an ADR: licences, size, and ADR 0066 says "the system's collection".

### What to take from it

- Run `text_probe` over 20 to 30 common sites and count the runs left out for their font.
- Keep an off switch that stops the work, not only the drawing. 14.4 already requires this.
- Probe Word and Outlook as well (new item). Someone who changes from ZoomText may gain in the browser and lose in email.
- Test on a weak laptop. All numbers so far come from an RTX 3070.
- Ai Squared's own patents on redrawing magnified text are listed as expired, the last on 3 August 2026 ([Google Patents][P1]). Checked there only. It does not show that the whole idea is free of patents.

## 2. Following the mouse, the text cursor and focus

This is where the two feel most different. ZoomText's side comes from its guide and the pictures in it (2018 and 2026 agree), so its real defaults should be confirmed on a running copy.

| Situation | ZoomText | Clearview |
|---|---|---|
| Mouse moves inside the view | Picture stays still until the pointer is within 15% of the edge, then scrolls just enough | View is always centred on the pointer, so the picture moves each time, except at the screen's edges. Checked |
| Fast mouse | Not smoothed unless Shift is held (our reading) | Eased. At 10x on 2560x1440 with the default speed, steady movement above about 1,350 pixels a second across takes the pointer out of the view, and in full screen it is then not drawn anywhere. Checked by calculation, not run |
| Mouse touched while the view is on your typing | The pointer jumps to where you are reading. On by default | After 24 pixels the view leaves for the pointer. Checked |
| Text cursor near the edge | Scrolls just enough, 15% margin | Holds in the middle 60%, then centres |
| Menus, buttons, new windows | Followed, shown as on | "Follow keyboard focus" exists, off by default. New windows are not followed as such. Checked |
| Back to normal size and back | 1x is a zoom level; following goes on | The hotkey switches the magnifier off. It comes back at the mouse, not where you were typing |

**What to know before building**

- One rule covers both choices. With view centre `c`, view size `s`, margin `m` and target `p`, on each axis: if `p < c - s(0.5 - m)` then `c = p + s(0.5 - m)`; if `p > c + s(0.5 - m)` then `c = p - s(0.5 - m)`. At `m = 0.5` it centres.
- **The margin alone would make things worse.** With today's easing and a 15% margin the pointer would leave the view above about 405 pixels a second. Smoothing for the mouse has to change in the same step. Checked. That makes M62 a normal step with an ADR, not a small one.
- "Pointer into view" (M66) would be the first Clearview code that moves the real mouse. It must be a switch: some ZoomText users complain about pointers that move by themselves ([article][UNWANTED]).
- True centre (M65) lets the view go past the screen's edge. It matters a lot to some people: one daily user in 2026 said they cannot do without it ([discussion][NV]). ZoomText now asks about centring in its first-start wizard.
- Some people prefer the edge way, some the centre way. No study settles it. Offer both.

## 3. Never leaving someone without a screen

Between October 2024 and May 2026 eight ZoomText releases dealt with black screens or lost magnification. Six were plain repairs, with about four causes, mostly big Windows updates ([2024][DE24], [2025][DE25], [2026][DE26]). Checked. ZoomText now has several capture methods and changes between them by itself, and an emergency exit: hold Ctrl+Alt+Shift+Windows and type ZTOUT.

**Clearview's weak spots, read from the code. None has been seen happening.** Checked by a second reader.

| What happens | What the user would see |
|---|---|
| Capture fails | The last picture, frozen, or black, with a pointer that still moves. It retries four times a second and never says so. Never the plain desktop |
| The graphics driver resets | Capture recovers. The drawing side does not: nothing recreates the wgpu device. The overlay stays until Clearview is restarted |
| A monitor on a second graphics card | In full screen the view stays on the old monitor, and on the other one the pointer is probably invisible |
| A monitor turned to portrait | Most likely black (our reading) |
| An HDR monitor | A picture, always in 8-bit colour. Whether it looks wrong is not known |
| A program that blocks capture | Black, or the window is missing, with no explanation |

Ctrl+Alt+Shift+Z should get out of all of these. The first two are worth fixing whatever comes out of 16.2: **if no good picture arrives, hide the overlay and say so.**

**Programs that block capture (M72).** In ZoomText 2027, Caps Lock + D changes to a simpler way of magnifying that can show them, with some features off ([release][R27]). Checked. Which programs it works in is not published. For Clearview the likely way is Windows' own full-screen magnifier. The mouse then needs a call that works only in the signed UIAccess build ([Microsoft][MAGIN]), and signing is on hold. A short test should come first.

**The sign-in screen (M73).** ADR 0055 says UIAccess does not reach it, which is right. Registering with Windows as an assistive program is a separate route, and no ADR has decided it ([Microsoft][ATREG]). The small version names Windows Magnifier as the stand-in there. Three settings need care: name a stand-in, stop Windows ending the program at each switch, and stop it switching on "start after sign-in". Checked.

## 4. Colour

Clearview has inverted, greyscale and both. ZoomText adds the rows below. Colour is among the features its users praise most, and Clearview has no key for it (M44).

| Row | What it does | Formula to try (`c` is the pixel, 0 to 1; `Y` its brightness) |
|---|---|---|
| M38 Invert brightness | Light and dark swap, colours stay | Two ways: `c + 1 - max(c) - min(c)`, or `clamp(c + 1 - 2Y)` |
| M40 Brightness, contrast | Two sliders | `clamp((c - 0.5) * k + 0.5 + b)` |
| M41 Dye | Shades of one colour `d` with brightness `Yd` | `Y <= Yd`: `d * Y / Yd`, else `mix(d, white, (Y - Yd) / (1 - Yd))` |
| M42 Two colours | Your text and background colours | `mix(text, background, Y)` |
| M43 Replace a colour | One colour becomes another, with a range | A soft-edged distance test. Also needs a way to pick the colour from the screen |
| M39, M44, M46 | Presets, a key, a fade | Settings; an action that remembers the last filter; a mix over about 0.2 s |

ZoomText's own formulas are not published. These are ours.

**The trap in "invert brightness".** Contrast on black after inverting a white page, calculated:

| Colour on white | Before | Invert colours | First way | Second way |
|---|---|---|---|---|
| Blue link #0000EE | 9.4 | 19.6 | **2.5** | 13.3 |
| Red | 4.0 | 16.7 | 5.3 | 7.4 |
| Grey #767676 | 4.5 | 6.0 | 6.0 | 6.0 |
| Yellow | 1.1 | 2.4 | 19.6 | 1.8 |

The first way makes links almost unreadable. The second washes out strong colours. Compare both on real pages.

**Before building**

- Settle the settings file first. An older Clearview that meets a colour name it does not know sets the whole file aside and starts with defaults. Checked.
- Brightness and contrast fit in the 12 spare bytes of the uniforms. Two colours do not.
- About three steps for the group. Checked: the first estimate of two was a little low.

**What the evidence says**

- People differ. In a 2020 survey of 133 people with low vision, 46% said they preferred white on black and 39% black on white. The first group had worse sight. This is preference, not reading speed ([study][WU]). Checked. So make it one key press and never assume dark is better.
- No good evidence that tints make reading faster. The one trial had 10 people. Comfort was not tested ([Cochrane][COCH]). Checked. Offer them for comfort, and claim nothing.
- **Photos.** ZoomText's Smart Invert works in Chrome only, through an extension rated 2.57 out of 5 (7 votes). A patent on putting photos right when a screen is inverted is listed as active to 2037 ([patent][P2]). Get advice before building M45. Windows' own dark contrast theme now keeps photo colours.

## 5. Marks for the pointer, text cursor and focus

| Mark | ZoomText's choices ([guide p.121 to 132][G]) | What Clearview has to build on |
|---|---|---|
| Pointer (M51) | Circle, closing rings, full crosshairs, short crosshairs. Colour, three thicknesses, see-through. Always, when still, when moving, or while a key is held | Pointer position every tick |
| Text cursor (M52) | Wedges above and below, one wedge, circle, frame. Default: blue wedges | The rectangle arrives when it changes. It must be kept for drawing |
| Focus (M53) | Block, underline, frame, with a margin. Always, for 1.5 seconds, or while a key is held | The rectangle, only with speech or "Follow keyboard focus" on. It goes stale when the page scrolls |

- Build the focus mark that shows for 1.5 seconds first. It avoids the stale rectangle.
- The shader draws one mark at a time today. It needs several.
- Draw each mark with a thin dark and a thin light edge, or it vanishes on its own colour.
- A lone Ctrl silences speech, so offer Shift or Alt for "while a key is held".
- **Evidence.** In a small study of six people with severe tunnel vision, reaching and clicking a target took 2.5 seconds on average with lines that point at the pointer, and 17 with a small plain cross ([study][SUNNY]). Checked. No study was found on marks for the text cursor or focus.
- In a 2022 survey of 70 people who use magnification software at work, 82.9% used some change to the pointer: size, colour or marks. It does not say which ([report][NRTC]). Checked. Clearview has size and colour already, so this does **not** show that marks are what people miss.

## 6. Speech and reading

### How reading is driven

| | ZoomText ([guide p.190 to 203][G]) | Clearview |
|---|---|---|
| Start at a word | Caps Lock + Alt + click, or double-click while reading | Starts at the caret, or at a selection, before the pointer. The document is found from the focused control. Checked |
| While reading | Plain keys: Enter pauses, arrows move by sentence and paragraph, Esc ends | Ctrl+Alt+Shift with an arrow, each time |
| Voice switched off | AppReader still reads when asked | Reading stops, and the keys do nothing. Checked |
| Without sound | The highlight can move at its own speed | No |
| How the view follows | Just enough, centred, or "jump ahead", which puts the word at the top left | Centres when the word leaves the middle |

Plain keys while reading are not free to add: ADR 0014 and ADR 0029 turned down designs that take ordinary keys from the program, because a failure would leave keys stolen. It needs a new ADR.

### Other gaps worth knowing

- **Selected text** is silent (S24). ZoomText's guide says it reads while you select.
- **Say again, spell, phonetic** (S38, S39). Pressing ZoomText's "current word" key again spells it, and a third time gives "Alpha, Bravo". Clearview already reads the character, word and line at the caret, so much of the work exists.
- **SpeakIt** (S48): drag a box, hear what is in it. The UK distributor tells people to use it when a control does not speak. Clearview has no fallback of this kind, and no text recognition (T03).
- **One reading rate, and no rate keys** (S03, S44). The keys are already reserved in ADR 0014.
- **Capitals sound like small letters** (S11).
- **Word, email and PDF** have not been measured (S33). That comes before new keys.
- **The settings panel cannot be read by any screen reader** (S31). eframe's `accesskit` feature is on by default and is left out of our build. Checked. Turning it on is about one step, with names for some controls and a new measurement of the exit.

### Not gaps

- **AI picture descriptions and page summaries** belong to JAWS and Fusion, not to ZoomText alone.
- **Natural voices.** No source shows ZoomText offering Windows' natural voices. Its bundled voices are licensed for the maker's own products.

## 7. What users say

About 20 threads, letters and reviews, plus trainers, charities and distributors. **These are voices we could find, not a share of users.** People write when something breaks. Reddit, AppleVis and several mailing lists could not be read. The counts below are after the check, which lowered them.

| Complaint, 2022 to 2026 | Firm voices | Notes |
|---|---|---|
| Slow and heavy | 5 users and the UK distributor | Several speak of versions from 2020 or before. One daily user says the last two versions are "really quick" ([discussion][NV]) |
| Freezes, crashes, black screen | 2 users and 3 suppliers | In 3 more cases another program may be the cause |
| Price | 1 user, 2 others | 4 or 5 more object to licence rules, the account and data collection |
| Rough text in browsers | A few | The distributor explains why |
| Losing your place when zoomed in | 4 studies | True of every magnifier |

**Praised most:** colour and inversion (about 6 sources), speech together with magnification (7), a large pointer and crosshairs (5), quick zoom changes and a look at 1x (4).

**Never mentioned in what we read:** Voice Assistant, Recorder, Background Reader, reading zones, Tethered View, touch. That is weak evidence that few use them.

**Zoom.** In a 2018 survey 3.8% used more than 800% ([WebAIM][WA18]). But in a study of 15 people who prefer ZoomText, zoom ran from 8x to 45x and four needed more than 30x ([paper][CHI]). Clearview stops at 20x (M01). Raising the limit is small.

## 8. Rivals and price

| | Price | Zoom | Sharp text in browsers | Speech | News |
|---|---|---|---|---|---|
| ZoomText 2027 with speech | US: $1,259 or $545 a year. UK: £1,070 or £410 a year, plus VAT | 36x or 60x; the maker's pages disagree | No | Yes | Photo Tracking, "Best performance" |
| SuperNova 25 | £570 to £1,400; its pages disagree | 64x | No | In two of three editions | Focus-sized lens |
| Windows Magnifier | Free | 16x (reported) | No | Reads on request | Zoom per monitor, a lock on one monitor's view, a dark theme that keeps photos. Being switched on in stages since 28 October 2026 ([Microsoft][KB28]) |
| NVDA 2026.2 | Free | 50x, no smoothing mentioned | No | Full screen reader | Full-screen magnifier since 31 August 2026. Docked modes planned ([changes][NVC]) |
| Clearview | Free | 20x | Being built | Yes | |

- UK prices are search results for shops that refused automated reading, so check them before quoting. People who are blind or partially sighted may not have to pay the VAT. Checked, as reported.
- A home licence at $93.50 a year is sold in the US to people who qualify. The maker says Canada too; its UK distributor says US only. Not sold in the UK.
- By our count Windows Magnifier or NVDA fully does **29 of the 73** magnifier features ZoomText has today, and part of 11 more. About five are judgement calls. Checked.
- What the free pair still lacks: redrawn text, marks for pointer and caret, saved views, brightness, contrast and two-colour modes in the magnifier, a reading view, and one set of keys for everything.

**Ideas from rivals that ZoomText may not have:** typing an exact zoom figure (Windows); large clean text for the word under the pointer, in its own box (Mac's Hover Text; ZoomText's Live Text View is close); a flash when a notification falls outside the view (Mac); sharp icons from Windows' own large copies (AGL).

## 9. What each gap costs

S is one small step, M one normal step, L several, XL a phase. These are estimates from the code, corrected by the check.

| Group | Rows | Size | Depends on |
|---|---|---|---|
| Safe way out when capture fails | New | S to M | Nothing |
| Colour | M38 to M44, M46 | About 3 steps, one ADR | Nothing |
| Following choices | M60, M63, M70, S43 small; M62 with the smoothing M | 2 to 3 steps, one ADR | Nothing |
| Pointer into view | M66, then M67 | M, then S | An ADR; first code that moves the mouse |
| Small keys | M04, M06, M07, M35, M50, S03, S30, S54 | S each | A tested key table |
| Marks | M51 to M53, S42 | 2 to 3 steps, one ADR | The focus mark needs the speech build |
| Reading from the pointer | S34 | S inside the focused document, more for any window | |
| Reading with speech off | S01, S46 | Not sized | An ADR |
| Say again, spell, selection | S24, S38, S39 | M each, S for spelling | Keys |
| Settings panel for screen readers | First half of S31 | M | Fits Phase 15 |
| Text strip | M54, M55 | L | 14.3 and 14.4 |
| Saved sets, then per program | P11, P12 | M, then L | Settle the file format early |
| Changing keys, Caps Lock as the key, layers | P02 to P04 | L, L, M | Reopens ADR 0005 and 0014. Around twenty rows want a key |
| Programs that block capture | M72 | XL; a test first is S | Signing, on hold |
| Tray icon, start with Windows | P17, P13 | M, S | ADR 0057 keeps the installer from doing it; a switch in the panel is not decided |

**Rows that go against an accepted ADR as written:** P21 (automatic updates, 0057) and S41 (leave the caret at the last word, 0028). P13 and S40 do in part.

## 10. Suggested order

Our reading, for you to change:

1. **Hide the overlay and say so when no picture arrives.** Small, and the failure that hurts most.
2. **Finish 14.4, then measure 20 to 30 sites.** It decides how big the main opening is.
3. **Mouse following:** edge or centre, with smoothing that never loses the pointer. Then pointer into view, with a switch.
4. **Colour, with its key.** Best value for the work.
5. **Small keys:** a real 1x that keeps following and colours, speech rate up and down.
6. **Marks:** text cursor and pointer first, focus for 1.5 seconds after that.
7. **Reading:** from the pointer, with speech off, and "say it again" with spelling.
8. **The settings panel for screen readers,** at the latest as part of Phase 15.
9. **Measure Word and Outlook,** for reading and for redrawn text.

**Probably not worth it now:** Recorder, Background Reader, SAPI 4 voices, Voice Assistant, AI help, reading zones, Span and Clone, server and Citrix versions, scripting.

**Get advice first:** Smart Invert for photos (patent to 2037), a second view tied to an input box, like Tethered View (to 2036, [patent][P3]), and clicking through a magnified view (to 2042, [patent][P4]). All are listed as active by Google Patents. The match with ZoomText's features is our reading. This is not legal advice.

## 11. Questions only a ZoomText user can answer

Each takes a minute on a PC with ZoomText and would settle something this research could not:

1. In Chrome or Edge at 10x, is body text as sharp as in Word? (M30)
2. Is mouse tracking on edge or centred? Was it changed? (M62)
3. Is "Route pointer into view" on? Is it liked? (M66)
4. Does text turn rough while scrolling? (14.10)
5. Which colour scheme is used, and how often is it switched? (M38 to M44)
6. Which pointer, cursor or focus marks are on? (M51 to M53)
7. Is AppReader used, and is it started by clicking a word? (S34)
8. Which programs matter besides the browser: Word, Outlook, PDF? (M31, S33)
9. What does ZoomText say in a password field? Use a made-up password.

## 12. Corrections made to the first list

| Row | Change |
|---|---|
| S01 | "have" becomes "partly": with the voice off, Clearview cannot read on request |
| M69 | "have" becomes "partly": ZoomText smooths typing and focus, and the mouse apparently only while Shift is held |
| S11 | "missing" becomes "partly": links are named when focused or pointed at |
| M30 | xFont is not in browsers. 14.3 is built and on the milestone branch; 14.4 is unfinished |
| M22 | ZoomText's notes say three monitors since May 2026; its guide still says two. Clearview sees only monitors on the first graphics card |
| M27 | Delay and sounds at the monitor edge are off by default since October 2024 |
| M36 | It switches xFont and its text gathering off, and needs a restart |
| M61 | Doubtful: one sentence in the guide, no such setting in its tables or pictures |
| M71 | Started with Caps Lock + Ctrl + T |
| M73 | Not against ADR 0055. Undecided |
| M75 | Others see the normal screen by default since December 2025, as in Clearview |

New totals: have 32, partly 28, planned 5, later 11, missing 93.

## 13. Not found

- ZoomText's real defaults, seen in the program, and its rule when mouse, caret and focus disagree.
- Any measurement of its CPU, graphics or memory use, by anyone.
- Any count of which features ZoomText users use.
- The maker's own release-note pages. They refuse automated reading, so the notes were read as repeated by its German distributor and a patch catalogue.
- What changed in the build of 18 November 2026 (2027.2610.334).
- SuperNova's current manual.

[G]: https://support.freedomscientific.com/content/documents/manuals/ZoomText/ZoomText_User_Guide_English_US.pdf
[S3]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-fusion-enable-the-new-xfont-smoothing-in-version-2024
[FREEZE]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-freezing-in-third-party-applications
[SCROLL]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-font-smoothing-enhancements-disappear-during-scrolling
[UNWANTED]: https://sastltd.zohodesk.eu/portal/en/kb/articles/unwanted-pointer-movement-when-using-zoomtext
[VC]: https://training.vispero.com/wp-content/uploads/2026/11/VisperoConnect-november2026Transcript.htm
[R27]: https://training.vispero.com/download-jaws-zoomtext-and-fusion-2027/
[R2606]: https://training.vispero.com/download-the-june-update-of-jaws-zoomtext-and-fusion-2026/
[AD24]: https://adaptiva.com/patch-library/1000001387_patch_for_zoomtext_2024_x64
[DE24]: https://www.freedomsci.de/news/new_zt2024.htm
[DE25]: https://www.freedomsci.de/news/new_zt2025.htm
[DE26]: https://www.freedomsci.de/news/new_zt2026.htm
[DC]: https://learn.yourdolphin.com/supernova-for-assessors-course?lesson=2.-magnification
[AGL]: https://github.com/AGLAccess-Works/magnifier
[GF]: https://googlefonts.github.io/2026-web-fonts
[NV]: https://github.com/nvaccess/nvda/discussions/19462
[NVC]: https://download.nvaccess.org/documentation/changes.html
[KB28]: https://support.microsoft.com/en-us/servicing/os/windows-11/2026/10/kb5127936-windows-11-25h2-26h2-update
[MAGIN]: https://learn.microsoft.com/en-us/windows/win32/api/magnification/nf-magnification-magsetinputtransform
[ATREG]: https://learn.microsoft.com/en-us/windows/win32/winauto/ease-of-access---assistive-technology-registration
[WU]: https://pmc.ncbi.nlm.nih.gov/articles/PMC7172011/
[COCH]: https://www.cochrane.org/evidence/CD003303_reading-aids-adults-low-vision
[SUNNY]: https://arxiv.org/abs/2005.03504
[NRTC]: https://www.blind.msstate.edu/sites/www.blind.msstate.edu/files/2026-08/NRTC%20AT%20Study%20Final%20Report%202026.pdf
[WA18]: https://webaim.org/projects/lowvisionsurvey2/
[CHI]: https://oscarlab.github.io/papers/chi18-billah.pdf
[P1]: https://patents.google.com/patent/US7483592B2/en
[P2]: https://patents.google.com/patent/US10223777B2/en
[P3]: https://patents.google.com/patent/US10078417B1/en
[P4]: https://patents.google.com/patent/US12039139B1/en
