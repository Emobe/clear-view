# ZoomText magnifier features, 2025 to 2027

Date: 2027-01-02. How it was made: one researcher read the ZoomText user guide (text and many of its dialog pictures), the German distributor's release notes, Vispero's posts and a UK distributor's help pages. ZoomText was not run.

Row numbers M01 to M76, T01 to T09 and P01 to P28 are the same as in [zoomtext-features.md](../prototypes/zoomtext-features.md). Rows M77 upwards and P29 upwards are new.

**How sure:** **Read** = opened the source and it says so. **Reported** = a search snippet or one person's word. **UNVERIFIED** = not checked. **Our reading** = worked out here. In the tables, a claim with only a page number such as "p.69" is Read from the user guide [G] (printed page number).

**Words used.** *Tracking*: the view moves by itself to where you work. *Alignment*: where in the view it puts that thing. *Edge margin*: a border inside the view; the view moves only when the thing goes into it. *Locator*: a drawn mark that helps you find something. *Text cursor* (or caret): the blinking line where you type. *Focus*: the control the keyboard is on. *xFont*: ZoomText draws text again from the font, larger, so it stays sharp. *Pictured*: the value shown in the guide's picture of a dialog. It is a good hint of the default, not proof.

## The short version

1. **The view holds still until something nears its edge.** Mouse and text cursor each have their own choice, "within edge margins" or "centred", with their own margin. Both are pictured as edge, 15%. Controls and menus have a third setting, pictured as "smart alignment" (p.146-147). Read.
2. **The mouse pointer is brought into the view.** "Route pointer into view when it is moved" is pictured as on. Touch the mouse after typing and the pointer jumps to where you are looking (p.150). Read.
3. **The mouse is not smoothed unless Shift is held.** Smooth panning is on, but for the mouse there is a separate "Hold Shift key for smooth mouse panning" box, pictured ticked (p.151-152). Our reading of the two.
4. **All ZoomText keys start with Caps Lock.** Zoom: Caps Lock + Up and Down. Normal size and back: Caps Lock + Enter. Colour: Caps Lock + C. A long-time user will have these in her hands.
5. **Some of our keys mean something else in ZoomText.** Ctrl+Alt+Shift+Up says the current word there, and we zoom with it. Ctrl+Alt+Shift+Z *starts* ZoomText (p.47, p.317). Read; the clash is our reading.
6. **Restarting at login has two separate boxes** (after sign-in, and on the sign-in screen), and since 2026 ZoomText does not save settings by itself: you must "Save as default" [SS-START] [DE26]. Read.
7. **xFont works in Microsoft 365 and some of Windows, not in browsers.** Not below 2x. In 2027 a "Best performance" choice turns it off [SS-EXPECT] [SS-ROAD] [DE27]. Read.
8. **Colour is rich:** brightness, contrast, invert brightness, invert colours, one-colour dye, two colours, replace one colour, and one key to switch it all on and off (p.117-120). Read.
9. **2025 to 2027 went mostly into staying alive on new Windows** (new capture methods, black-screen fixes), plus Live Text View, Photo Tracking and three monitors [DE25] [DE26] [DE27]. Read.
10. **Announced, not out:** a "dynamic lens" that takes the size of the focused control, said for January 2027 [VC]. Reported (one developer in a talk).

## 1. The parts that matter most at 10x on one monitor

At 10x on a 1920x1080 monitor the view shows only 192x108 screen pixels; on 2560x1440, 256x144. Our reading. So how the view moves is felt all day.

### 1.1 Tracking: what the view follows (M56 to M61)

Menu: Navigation > Tracking (p.144-145). Seven tick boxes. Read.

| Item | Pictured | What it means |
|---|---|---|
| Mouse pointer | on | view follows the mouse |
| Text cursor | on | view follows typing |
| Menus | on | menu items that get keyboard focus |
| Controls | on | buttons, boxes and so on that get keyboard focus |
| Tool tips | **off** | small pop-up hints |
| Windows | on | a window that becomes active |
| Alerts | **off** | alert pop-ups |

- A key suspends and resumes all tracking: Ctrl+Alt+Shift+T, per the UK distributor [SS-KEYS] (new row M77). Read there; not in the guide's command lists.
- "Detect Cursor", Ctrl+Alt+Shift+D, searches for a text cursor ZoomText has not found (p.315) (new row M78).
- The guide's text says tracking can be limited to an area of the screen (M61), but no setting for it appears in the tab. Doubtful.
- What wins when mouse, text cursor and focus move close together: **not found** anywhere.

### 1.2 Alignment: where the thing sits (M62 to M65)

Menu: Navigation > Alignment (p.146-148). Read; values pictured.

| For | Choices | Pictured |
|---|---|---|
| Mouse pointer | within edge margins, or centred | edge margins, 15% |
| Text cursor | within edge margins, or centred | edge margins, 15% |
| Controls and menu items | smart alignment with parent window, or centred | smart |
| True centre tracking (M65) | on/off, also at 1x, background colour | off, greyed out; colour black |

- The margin can be 0% to 50%. 50% is the same as centred. Read for the range; the second part is our reading.
- **Smart alignment (M64)** shows the focused item and as much of its menu or window as fits. At 10x this is why a user sees where in a dialog they are. Our reading of the use.
- **True centre (M65)** keeps the tracked thing in the middle of the *monitor*, even at the desktop's edge, showing plain background past the edge. Full screen and one monitor only. Turned off automatically when Live Text View is switched on (September 2025) [DE25]. A Vispero developer says it is mainly for people with tunnel vision [VC].
- Since 2027 the first-start wizard asks "edge" or "centred" [DE27].
- At 10x on 1920 wide, a 15% margin is about 29 screen pixels, or 288 pixels on the glass, from each side. Our reading.

### 1.3 Mouse help and smooth movement (M66 to M70)

Navigation > Mouse (p.149-150). Read; values pictured.

| Row | Option | Pictured | Detail |
|---|---|---|---|
| M66 | Route pointer into view when it is moved | **on** | pointer moved while outside the view jumps to the view's centre |
| M67 | Route pointer over the active control | off | pointer jumps to focused menu items and dialog controls |
| M68 | Hold Shift to move only across or up/down | off | direction set by your first movement |
| M68 | Hold Ctrl to stay in the active window | off | pointer cannot leave the window |

A UK help page says a pointer that jumps on its own to a dialog's default button is this routing, and tells the user to clear both boxes [SS-POINTER]. Read.

Navigation > Panning (p.151-152). Read; values pictured.

| Row | Option | Pictured |
|---|---|---|
| M69 | Enable smooth panning (key: Caps Lock + S) | on |
| M70 | Panning speed, slider slower to faster | middle |
| M70 | Sensitivity: low smooths only small moves, high smooths wide ones too | middle |
| M69 | Hold Shift key for smooth mouse panning | ticked |
| M69 | Use smooth panning in AppReader (between highlighted words) | off |

### 1.4 Zoom levels and keys (M01 to M07)

| Row | What | Key | Note |
|---|---|---|---|
| M01 | 1x to 60x in the guide (p.69). The product page now says "up to 36x" [VPAGE]. The two disagree | | 36x may be the xFont limit; UNVERIFIED |
| M02 | Steps: 1.2, 1.4, 1.6, 1.8, 2, 2.5, 3, 3.5, 4, 4.5, 5 to 8 by 1, 10 to 16 by 2, 20 to 36 by 4, 42 to 60 by 6 (p.69). The dialog and Freeze list also show 2.25 and 2.75 (p.73, p.99) | | From 10x one step up is 12x, down is 8x |
| M03 | Zoom in and out | Caps Lock + Up / Down | |
| M04 | Which steps to use: All (default), your Favourites only, whole numbers only (p.70) | | A favourite list of 2, 10, 16 would fit a 10x user. Our reading |
| M05 | Mouse wheel zoom, on by default; keys can be changed or it can be switched off (p.72) | Caps Lock + Shift + wheel | Pictured: Shift and Caps Lock ticked |
| M06 | Zoom to 1x and back. Colour, pointer and speech stay on (p.74) | Caps Lock + Enter | The way to "look at the whole screen" and return |
| M07 | Whole program off and on: no magnifying, no speech, still running (p.23) | Caps Lock + Ctrl + Enter | |
| M79 new | Since 2027 the new zoom level is spoken while reading with AppReader or using Photo Tracking [DE27] | | |

A new install starts at 2x, says the developer [VC]. Reported.

### 1.5 Text quality: xFont and smoothing (M30 to M36)

| Row | What | Key / where |
|---|---|---|
| M30 | **xFont in browsers: no.** Browsers "lack xFont smoothing" (guide p.134). The UK distributor, dated as of August 2026: browsers get only geometric smoothing; work on browsers continues, no date [SS-ROAD] | |
| M31 | xFont in Microsoft 365 (build 2307 or later) and Notepad; not over remote access; **neither xFont nor geometric smoothing below 2x** [SS-EXPECT] | Preferences > Smoothing |
| M31 | Switched off by default in 2022 (speed, fewer programs supported), back from the 2024 version [SS-EXPECT] | |
| M32 | Bold xFont text, off as pictured (p.287-288) | Caps Lock + B |
| M33 | Exclude programs where xFont gives missing or broken text; some are excluded from the start; needs a restart (p.288) | Exclude Applications |
| M34 | Geometric smoothing: ClearSharp (newer, pictured), Legacy, or None (p.286-288) | |
| M35 | Cycle through the smoothing modes while working (p.286) | Caps Lock + X |
| M36 | 2027: "Best text quality" (default: xFont plus geometric, and "legacy reading") or "Best performance" (geometric only). Needs a ZoomText restart; also in the start wizard [DE27] [R27]. The developer says the off-screen model and its modules are switched off, and restarting the PC is best [VC] | Smoothing and Performance tab |
| M80 new | "Seamless updates for xFont support": xFont parts update by themselves; needs administrator rights (p.281) | Program preferences |

- Text goes rough while scrolling (for example a long email) and sharpens after. UK distributor, page latest dated November 2025 [SS-SCROLL].
- How it works: an "off-screen model" (a record of which words are where, in which font), built by loading modules into other programs [VC].
- At 10x this is the difference between clean letters and soft or stepped ones. It only helps where the program is supported. Our reading.

### 1.6 Colour (M37 to M46)

One button and key switch all colour changes on and off: **Caps Lock + C** (M44). Choose Normal, a ready-made Scheme, or Custom; a scheme can be copied into Custom and changed (p.117-120).

| Row | Option | Detail |
|---|---|---|
| M37 | Invert Colors | all colours reversed |
| M38 | Invert Brightness | light and dark swap, colours keep their character. The developer calls it the one many users use [VC] |
| M39 | Preset schemes | the pictured list box shows "Invert Brightness". **The list of scheme names is not in the guide** |
| M40 | Brightness and Contrast | each 0% to 100%, 50% is normal, with "Restore Normal Settings". In Custom |
| M41 | Dyed | everything in shades of one chosen colour |
| M42 | Two-Color | your text colour and background colour |
| M43 | Replace Color | pick a colour, its replacement, and a "bandwidth" slider for near colours |
| M45 | Smart Invert | photos stay natural while inverted. Chrome only, needs a Chrome extension. Key Caps Lock + I, only while an invert effect is on (p.133) |
| M46 | Transition effects | smooth change between schemes; a tick box in User Interface preferences (p.284-285) |
| M29 | With several monitors, choose which get colour, pointer, cursor and focus changes (p.107; a saving fault fixed June 2026 [DE26]) | |

At 10x: a white page fills the monitor with glare, so users invert. Our reading. The guide calls inversion popular (p.133). Read.

### 1.7 Pointer, text cursor and focus marks (M47 to M53)

| Row | Options | Pictured | Key |
|---|---|---|---|
| M47 | Pointer size, 15 steps | custom, about middle | |
| M48 | Pointer colour | yellow | |
| M49 | "Lock pointer size": same size at every zoom. Unlocked, it grows with zoom | locked | |
| M50 | Pointer on/off; schemes (the list box shows "Large Yellow") | | Caps Lock + P |
| M51 | Pointer locator: Circle, Sonar (rings closing in), Full Cross (lines across the window), Crosshairs (short). Colour; Thin/Medium/Thick; see-through. Show: always, when still, when moving, or while keys are held (Shift, Alt, Ctrl, Win) | type **None**; if on: Medium, Always | |
| M52 | Text cursor locator: Wedges (above and below), Single wedge, Circle, Frame. Colour, three sizes, see-through. Same four "show" choices. Preview box | **Wedges, blue, Medium, always** | Caps Lock + R |
| M53 | Focus locator: Block, Underline, Frame. Colour (including "Invert"), three thicknesses, see-through, margin (gap). Show: continuously, briefly (1.5 s), or while Shift or Ctrl is held | **Frame, red, Medium, narrow margin, continuously** | Caps Lock + F |

Sources: p.121-132. The dialog pictures all have "Custom" selected, so treat the pictured values with care. Outlook accuracy of the focus and cursor marks was improved in July 2025 [DE25].

At 10x a thin text cursor is easy to lose among letters, and wedges mark it without covering text. The guide says locators are placed so as not to hide text (p.125). 

### 1.8 Restarting at login, saving and recovering (P07, P10, P13, P14, M73)

| What | Detail | Sure |
|---|---|---|
| Start with Windows (P13) | "Start ZoomText automatically when Windows starts". Guide p.14 says setup turns it on unless you untick it. The guide's picture of the Program tab (p.279) shows it **unticked**. Which is true on a new PC: not settled | Read, both |
| Sign-in screen (M73) | A separate box, "Enable ZoomText in the Windows logon prompt" (p.28-30, p.279). Needs administrator rights. There you get a small toolbar: on/off, zoom, invert, voice. It also covers other secure prompts. Its settings are saved on their own | Read |
| Both boxes | The UK distributor shows both, then "Save as default" [SS-START] | Read |
| Start with toolbar hidden, Welcome window, start in "disabled" state, wait for a remote client (P14) | Program preferences (p.279-280); all unticked in the picture | Read |
| Save settings (P10) | "Save ZoomText settings automatically" is **off by default** since version 2026 [DE26]. Without it, changes are gone at the next start unless saved as default | Read |
| Saving can hurt too | If it is on and magnification was off at shutdown, that state comes back [SS-LOST] | Read |
| Start by hand (P07) | Desktop icon, Start menu, Run box "ZT" plus version, or Ctrl+Alt+Shift+Z (p.14, p.22, p.47) | Read |
| Restart (P29 new) | A Restart button in the exit dialog keeps current settings; also Caps Lock + Space, F4 (February and March 2026). Before that you had to find the icon with no magnification [DE26] | Read |
| Emergency quit (P30 new) | Hold Ctrl+Alt+Shift+Windows and type ZTOUT: ZoomText quits when the screen is black [SS-BLACK] | Read |
| Sleep | A hang after sleep or hibernate was fixed in September 2026 [DE26] | Read |
| First automatic start | Stability improved after install, June 2026 [DE26] | Read |

At 10x this is the most serious area: if the magnifier is not there after a restart, the user may be unable to find and start it. Our reading; the February 2026 note says the same about restarting.

## 2. Window types (M08 to M16)

Caps Lock + Z cycles the window types; Caps Lock + A is the Adjust tool (p.79, p.88). With one monitor or a duplicated pair: Full, Overlay, Lens, Line, Docked (p.78-82).

| Row | Type | What it does | At 10x, one monitor |
|---|---|---|---|
| M08 | Full (default) | whole screen magnified | what most users use [VC] |
| M09 | Docked top/bottom/left/right | part magnified, the rest normal. The guide says "in half"; it can be resized | gives an overview |
| M10 | Overlay | a magnified window of any size, anywhere | |
| M11 | Lens | a magnified box that moves over the normal screen, following mouse, typing and navigation | at 10x it shows very little. Our reading |
| M12 | Line | a magnified strip that moves up and down; option "set height to text cursor height" (pictured ticked) | reading rows |
| M13 | Adjust tool | drag handles to size, drag inside to move, Ctrl+drag to scroll inside; Esc or right-click ends | |
| M14 | Dynamic lens | lens takes the size of the focused control; moving the mouse gives a normal lens again. "In January" 2027 [VC]. No release found | Reported |
| M15 | Tethered view | a small window inside the magnified view brings far-away results next to you: Start menu search, Excel formula bar, Word comments (links list is Fusion only). On by default; border colour; each case can be unticked (p.89-93). Caps Lock + T expand/collapse, Caps Lock + Shift + T go to it | high value: answers appear off screen at 10x |
| M16 | Freeze views | up to four fixed boxes showing other places, such as the clock. Drag to choose; each has a name, zoom level, pointer in front or behind, hotkey. New: Caps Lock + N. On/off: Caps Lock + Ctrl + 1 to 4. Needs Full window on one monitor. Must "Save as default" to keep (p.94-100) | clock and alerts stay visible |

## 3. Getting around a view (M17 to M21)

| Row | What | Key |
|---|---|---|
| M17 | Overview: screen goes to 1x and a marker shows where you were; move it and click to zoom in there. The developer recommends it for getting your bearings [VC] | Caps Lock + O |
| M18 | View locator: Block, Inverted Block, Frame or Cross; colour; see-through; blink 0.5 to 5 s. Pictured: Block, black, no blink. Can also show in the 1x part of Overlay, Docked and "Zoom with 1x" (p.101-103) | |
| M19 | Scroll without the mouse; press the arrow again to go faster, opposite to slow; release to stop (p.75) | Caps Lock + Shift + arrows; Enter stops |
| M20 | Jump to an edge or the centre | Caps Lock + Ctrl + arrows, or Home |
| M21 | Save a view and go back to it | Caps Lock + Ctrl + Page Down / Page Up |

The guide contradicts itself on M21: p.76 says Page Down saves and Page Up restores; the command list (p.313) says the reverse. Read, both.

## 4. More than one monitor (M22 to M29)

Less important for the one-monitor tester.

| Row | What |
|---|---|
| M22 | View follows pointer and focus across monitors. The guide (May 2026) says two monitors; the May 2026 release notes say three, found automatically [DE26] |
| M23 | Span: one big view across monitors |
| M24 | Clone: the same view on two; needs equal resolution and orientation |
| M25 | Zoom with 1x: magnified main monitor, normal copy on the second, both following |
| M26 | MultiView Local (each monitor shows only itself) and Global (each can go anywhere); own zoom levels, or locked together; Caps Lock + V switches the active one, held it locks the views for dragging. **Local is the default** the first time two monitors appear |
| M27 | Keep pointer from crossing for a set time (double tap crosses), border marker, four sets of sounds. **Delay and sounds off by default since version 2025**; longer delays 2.5, 5, 10 s added May 2025 [DE25] |
| M28 | Plugging, resolution and layout changes are noticed and the settings last used for that layout come back (p.112). Several plug/unplug hangs and crashes fixed in 2027 [DE27] |
| M29 | See section 1.6 |

Also "Single desktop" mode: all icons and the taskbar moved to the magnified monitor (p.82-83).

## 5. Live Text View (M54, M55)

A strip at the top or bottom showing the current line, from the text cursor, pointer or focus, in your own font, size and colours (p.134-142). Made for programs without xFont.

| What | Detail |
|---|---|
| Keys | Caps Lock + E on/off; Caps Lock + Page Up/Down bigger/smaller; Caps Lock + Right/Left scroll a long line. Laptop layout for on/off: the guide says Caps Lock + Alt + E on one page and Caps Lock + Ctrl + E on another |
| Options | position, size, font, scheme or own text/background/accent colours, invert; show all content, only typing and navigating, only under the mouse, or only during AppReader |
| Marks | small signs for check boxes, radio buttons, lists, sliders, spin boxes, trees; links underlined, image descriptions and Excel cells in the accent colour (May 2025 [DE25]) |
| History | preview March 2025 (one monitor), full May 2025 (all window types, multiple monitors, remote desktop, touch) [DE25]; OCR of scanned PDFs March 2026; hold the key to keep scrolling (M55), September 2026 [DE26] |

## 6. Other screens and capture (M72 to M76)

| Row | What |
|---|---|
| M72 | Programs that block screen capture show as black. 2027: **Caps Lock + D** switches to a simpler magnifying mode that shows them, with fewer features; press again to go back. Named: protected PDFs, secure messengers, password managers, some browsers (Brave when Windows Recall is detected), meetings with capture protection [DE27] [R27] [VC] |
| M73 | Sign-in screen and secure prompts: section 1.8 |
| M74 | Administrator programs: installing needs administrator rights; a 2027 fix stops a crash when opening an administrator command prompt [DE27]. Nothing more found |
| M75 | Screen sharing: others see the normal screen by default (December 2025). To share the magnified view pick "Magnification API, with magnified capture"; restart ZoomText (p.332-334) [DE26] [VC]. Screenshots (Snipping Tool) are saved unmagnified since December 2025 [DE26] |
| M76 | Display adapter: Capture API (default on Windows 11 24H2 and later), DWM (older Windows only), Magnification API (also for HDR monitors [DE25]); which graphics card. Dialog simplified in 2027 (p.332-335) [DE27] |
| M81 new | "Capture Screen", Ctrl+Alt+Shift+C: picture of the magnified view to the clipboard (p.315) |
| M82 new | "Refresh Screen Model", Ctrl+Alt+Shift+U, when ZoomText has wrong information [SS-KEYS] |

## 7. Photos and camera (M71, T02)

- **M71 Photo Tracking (new 2027).** Finds people, animals, food and other things in a picture and jumps the view from one to the next. Works offline. Caps Lock + Ctrl + T (laptop: plus Alt), then click or drag over the picture, or set it to use the active window. Left/Right: objects. Up/Down: categories. A letter jumps to a category. Ten categories; People and Animals are the starting favourites. Ctrl+A all objects, Ctrl+R refresh, Esc ends. Describing an object needs Fusion and the internet [DE27] [R27].
- **T02 Camera.** A webcam on a stand as a magnifier for paper: full or docked, two-colour schemes, brightness, contrast, focus, rotate. Caps Lock + Ctrl + C; Esc leaves (p.231-241). OCR of the camera picture since March 2026 [DE26].

## 8. Tools (T01, T03 to T09)

Speech tools belong to another research file; short here.

| Row | What | Key |
|---|---|---|
| T01 | **Finder**: search a page or document for words, or list its headings, links, controls, images and so on; next/previous, go there, activate, or read from there. Works in browsers, Word, Outlook. Found item highlighted (block, underline or frame). Without speech in the Magnifier edition (p.222-230) | Caps Lock + Ctrl + F |
| T03 | OCR of a screen area, the active window, image PDFs (p.242) | Caps Lock + Ctrl + O |
| T04, T05 | Background Reader and Recorder (speech edition) | |
| T06 | Voice Assistant; needs anonymous usage data to be on (p.327) | |
| T07 | Vispero Companion, an AI help chat (p.339) | |
| T08 | Braille is a Fusion/JAWS feature, not ZoomText | |
| T09 | Scripting (p.350) | |

## 9. The program: toolbar, keys, settings (P01 to P28)

| Row | What |
|---|---|
| P01 | Toolbar with tabs Magnifier, Reader, Tools and a ZoomText menu; full keyboard use; arrows and Enter are enough. Esc minimises; Caps Lock + Ctrl + U brings it back (p.32-33) |
| P02 | The "ZoomText key": Caps Lock (default), Scroll Lock or Insert. Caps Lock alone still toggles capitals (p.24, p.51) |
| P03 | Searchable key list; change, disable, reset, import; warns about conflicts (p.49-53) |
| P04 | Layered keys: Caps Lock + Space, a group letter, the command. Banner (size, colour, top or bottom) and sounds (p.45, p.54). Easier for one hand |
| P05 | Pass the next key to the program: Ctrl+Alt+Shift+P (p.56) |
| P06 | Quick Access Bar: up to eight own shortcuts plus search, at the pointer: Caps Lock + right-click, or Caps Lock + Space, Q (p.34-42) |
| P07 | See section 1.8 |
| P08 | Touch icon and gestures (p.57-65) |
| P09 | Large-print ZoomText keyboard, sold separately |
| P10 | See section 1.8. Settings from the two previous versions are imported on upgrade (p.13) |
| P11 | Any number of configuration files; load with Caps Lock + 1 to 0 (p.274); "Restore Factory Defaults" (p.272). The command list says Caps Lock + **Ctrl** + 1 to 0, which also clashes with the Freeze keys: the guide is inconsistent |
| P12 | Settings per program, loaded when it comes to the front, for example another zoom for browser and Word. Save: Caps Lock + Ctrl + S; manage: Caps Lock + Ctrl + M (p.275-277) |
| P13, P14 | See section 1.8 |
| P15 | Startup wizard after activation and on demand: zoom, colour, alignment (2027), performance (2027), voice (p.19) [DE25] [DE27] |
| P16 | "Prompt to confirm intent to exit", pictured ticked |
| P17 | Taskbar button and tray icon, or only one of them (p.284) |
| P18 | Interface language; 2027 adds each language's own name [DE27] |
| P19 | F1 help, tooltips with hotkeys (p.26-27) |
| P20, P21 | Installer needs administrator rights and a restart; checks for updates at every start (pictured on) (p.13, p.17) |
| P22 | 64-bit Windows 11 and 10, Server 2016 to 2025, ARM64 on Windows 11. Suggested: 2 GHz i7, 16 GB (p.12) |
| P23 | Remote Desktop, Citrix, VMware (Omnissa), published apps, with a suitable licence; a test and repair dialog (p.323). Published apps use the local settings; start switches /RemoteDesktop and /PublishedApp (August and September 2026) [DE26] |
| P24 | Activation with a 20-digit number, dongle, network licence (p.14-16). US users need a Vispero account since version 2026 [W26] |
| P25 to P27 | Support tool, error reports, anonymous data, Fix-It commands, legacy reading per program, early adopter features, message and training centre (p.321-347) |
| P28 | The speech edition can be run as magnifier only (p.290) |

## 10. What changed

| When | Magnifier changes | Source |
|---|---|---|
| Version 2025 (from October 2024) | Faster, more reliable xFont; xFont in Windows Settings; monitor-edge delay and sound off by default; minimum size for freeze views | [DE25] |
| December 2024 | Lost magnification or pointer on Windows 11 24H2 fixed | [DE25] |
| March 2025 | Live Text View preview; switches to a compatibility mode when 24H2 magnification fails | [DE25] |
| May 2025 | Live Text View released; new start wizard; "compatibility mode" renamed "Magnification API" (shared screens, HDR); longer edge delays; Server 2025 | [DE25] |
| July 2025 | New magnifying engine (DirectX 11) as a preview | [DE25] |
| September 2025 | True centre switches off with Live Text View; cursor marks and focus following fixed in command windows | [DE25] |
| Version 2026 (29 October 2025) | DirectX 12; settings auto-save renamed and off by default; new Fusion toolbar; US account | [DE26] [W26] |
| December 2025 | Shared screens unmagnified by default | [DE26] |
| February, March 2026 | Restart button; new screen-share option; OCR; Vispero name | [DE26] |
| April 2026 | Fix for black screen on Windows 11 25H2 with Intel graphics 11th generation or older | [W11] [DE26] |
| May 2026 | "Capture API" for Windows 11 24H2+; three monitors; smoother following with the mouse; new look | [DE26] |
| June, August, September 2026 | Exit and first-autostart stability; published apps; hold to scroll Live Text View; wake-from-sleep hang fixed | [DE26] |
| Version 2027 (3 November 2026) | Photo Tracking; Best performance; Caps Lock + D for protected content; Tools tab regrouped; edge/centre in wizard; simpler display adapter dialog; monitor plug fixes | [DE27] [R27] |
| 2027 builds | 2027.2610.327 at release; .334 (18 November 2026) per a search snippet, contents not found | Reported |
| Announced | Dynamic lens, "in January" 2027; more two-monitor support | [VC], Reported |

## 11. Corrections and additions to the earlier lists

| Row | Change |
|---|---|
| M62, M64 | There are **three** alignment settings, not one. Controls and menus have their own, pictured as "smart alignment". Mouse and cursor have separate margins, 15% each |
| M60 | Seven items; Tool tips and Alerts are pictured **off** |
| M66, M69 | Pictured values now read directly from the dialog pictures: routing into view on, smooth panning on, Shift-for-mouse ticked |
| M70 | On/off key is Caps Lock + S; there is a sensitivity slider |
| P10 | Settings are not saved automatically by default since version 2026 |
| P13 | "On by default" rests on guide p.14; the dialog picture shows it unticked. Confirm on a real install |
| M04 | Levels 2.25 and 2.75 also exist in the dialogs |
| M31 | Neither xFont nor geometric smoothing works below 2x; xFont not over remote access |
| M21, P11, M54 | The guide gives two different keys for each (save/restore view; load configuration; laptop Live Text View) |
| New rows | M77 tracking on/off key; M78 detect cursor; M79 zoom level spoken; M80 xFont updates; M81 capture screen; M82 refresh screen model; P29 restart; P30 emergency quit |

## What this means for our program

Ideas only; none of ZoomText's words, icons or art should be copied.

### Copy the behaviour

| Idea | Rows | Why |
|---|---|---|
| Edge or centred, chosen separately for mouse and text cursor, with a margin; start a ZoomText user on edge 15% | M62, M63 | Felt every second at 10x |
| Bring the pointer into view when the mouse is touched (with a switch) | M66 | On by default there, so its loss will be noticed |
| Colour on one key, then invert brightness, brightness/contrast, two colours | M38, M40, M42, M44 | Daily comfort, small work |
| Normal size and back on one key, keeping colour and following | M06 | Ours also drops colour and pointer size |
| Marks for the text cursor and focus | M52, M53 | Both pictured as on |
| Start after sign-in, and remember it | P13 | Without it a 10x user must find the program unmagnified |
| A blind-usable way out, and a restart that keeps settings | P29, P30 | Safety |

### Do better

| Idea | Why |
|---|---|
| Save settings by itself, but never bring back "switched off" as a surprise | ZoomText has trouble both ways [SS-LOST]. We already save by ourselves; start-up state needs a rule |
| Sharp text in browsers | ZoomText has none there. Keep an off switch that stops the work, not only the drawing |
| When the picture cannot be captured, notice it and fall back or say so, without a key to remember | ZoomText needs Caps Lock + D or ZTOUT |
| Optionally take over ZoomText's keys (Caps Lock + Up, Down, Enter, C) as a ready-made set | Her habits keep working. Needs a new decision (our ADR 0005 and 0014) |
| Check our chords against ZoomText's | Ctrl+Alt+Shift with Z, Up, Down, Left, Right, T, R, C, U all mean something else in ZoomText. With both installed the result is not known; test before her week |
| Use a zoom step that suits 10x (favourites) | M04 |

### Skip, or leave for much later

- Lens, Line, Overlay: at 10x on one monitor they show very little. Ask her first.
- Span, Clone, MultiView, Zoom with 1x: one monitor.
- Smart Invert through a browser extension; touch; camera; Photo Tracking; scripting; remote editions; accounts and licensing.
- Tethered view and freeze views are useful but large; decide after following and colour are right.

### Ask the tester (a look at her ZoomText settles most of this)

1. Navigation > Alignment: edge or centred, and what margin?
2. Is "Route pointer into view" ticked? Does she hold Shift to move smoothly?
3. Which colour scheme, and does she press Caps Lock + C?
4. Which pointer, cursor and focus marks does she see? What size pointer?
5. Which keys does she actually press? Any freeze view or favourite zoom levels?
6. Does ZoomText start by itself after a restart, also on the sign-in screen?

## Not found or not checked

- ZoomText was not run. "Pictured" values are not proven factory defaults.
- How ZoomText chooses between mouse, text cursor and focus when they compete: not found.
- The names of the preset colour schemes: not found.
- The maker's own release-note page (support.freedomscientific.com "What's New") refused the automated read (403). Release notes come from the German distributor.
- Changes in build 2027.2610.334, and whether the dynamic lens or any January 2027 update is out: not found.
- The 2027 user guide: the one read is dated May 2026, so it lacks Photo Tracking, Caps Lock + D and the performance choice.
- The UK distributor pages carry no dates, except as noted.
- Laptop-layout keys were not collected.
- Behaviour in administrator programs: not found.
- What "reading guides" on the product page are: not found.

## Sources

All opened 2027-01-02 unless marked Reported.

- [G] ZoomText User Guide, English (US), Rev H, May 2026.
- [DE25], [DE26], [DE27] German distributor, release notes for 2025, 2026, 2027.
- [R27] Vispero Training, "Download JAWS, ZoomText, and Fusion 2027".
- [W26] Vispero Training, "What's New in JAWS, ZoomText, and Fusion 2026".
- [W11] Vispero Training, Windows 11 notice (1 May, updated 24 September 2026).
- [VC] Transcript, Vispero Connect, November 2026 (developer Jost Eckhardt; a talk, not a reference page).
- [VPAGE] Vispero ZoomText product page.
- [SS-...] UK distributor Sight and Sound's help pages.
- Reported only: build 2027.2610.334 date, from search results listing Vispero and Freedom Scientific download pages.

[G]: https://support.freedomscientific.com/content/documents/manuals/ZoomText/ZoomText_User_Guide_English_US.pdf
[DE25]: https://www.freedomsci.de/news/new_zt2025.htm
[DE26]: https://www.freedomsci.de/news/new_zt2026.htm
[DE27]: https://www.freedomsci.de/news/new_zt2027.htm
[R27]: https://training.vispero.com/download-jaws-zoomtext-and-fusion-2027/
[W26]: https://training.vispero.com/whats-new-in-jaws-zoomtext-and-fusion-2026/
[W11]: https://training.vispero.com/important-zoomtext-and-fusion-update-for-windows-11-users/
[VC]: https://training.vispero.com/wp-content/uploads/2026/11/VisperoConnect-november2026Transcript.htm
[VPAGE]: https://vispero.com/zoomtext-screen-magnifier-software/
[SS-START]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-setting-zoomtext-startup-options
[SS-LOST]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-or-fusion-settings-are-being-lost-or-appear-to-change-after-computer-restart
[SS-KEYS]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-fusion-utility-support-commands
[SS-POINTER]: https://sastltd.zohodesk.eu/portal/en/kb/articles/unwanted-pointer-movement-when-using-zoomtext
[SS-EXPECT]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-font-smoothing-expectations
[SS-ROAD]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-font-smoothing-problems-and-development-roadmap
[SS-SCROLL]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-font-smoothing-enhancements-disappear-during-scrolling
[SS-BLACK]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-black-screen-fix-for-zoomtext-2603-march-update
