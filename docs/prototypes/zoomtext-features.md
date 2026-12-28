# ZoomText and Clearview, feature by feature (roadmap 16.1)

Written 2026-12-28, from the maker's own pages and from Clearview's docs and code. No app was run. It is input for 16.2, where you choose want, later or no. No choice is made here.

SUMMARY

## How to read it

ZoomText version: 2027, released 3 November 2026 (build 2027.2610.327.400, [R27]; the date is also on [P]). The fullest description is the user guide, dated May 2026 (Rev H, a 2026 version, [G]). So most rows describe the 2026 guide, plus what later posts add. "G p.69" is the guide's printed page 69.

Marks:

- **have**: Clearview does it. The item or ADR that built it is named. "Not hand-tested" means it is recorded as done, or built, without your test.
- **partly**: Clearview does some of it, or does it in a narrower way.
- **planned**: not built (or not approved), and a roadmap item covers it.
- **later**: on PRODUCT.md's later lists ("Later", or "Later, not planned here" under Speech).
- **missing**: none of the above.

Clearview's speech rows need the `tts` build, which is the default.

What the tester uses (8.3): not known. 8.3 is on hold and docs/prototypes/zoomtext-speech-usage.md does not exist. PRODUCT.md says only that the tester is a long-time ZoomText user, on Windows 11, one monitor, usually at 10x.

Some ZoomText features are only in the Magnifier/Reader edition (all of the Reader part, Background Reader and Recorder) ([G p.1, p.221][G]).

## Magnifier

### Zoom and views

| ZoomText feature | What it does | Clearview | Mark | Source |
|---|---|---|---|---|
| M01 Zoom range | 1x to 60x. The 2027 product page says up to 36x with xFont; the guide says 60x | 1x to 20x (1.4) | partly | [G p.69][G], [P] |
| M02 Zoom steps | Fixed levels, finer at low zoom (1.2x to 4.5x) | Hotkeys step 0.5 below 4x and 1 from 4x; the slider steps 0.1 (1.3, 1.4) | have | [G p.69][G] |
| M03 Zoom in and out by hotkey | Caps Lock + Up and Down | Ctrl+Alt+Shift+Up and Down (1.3, ADR 0005) | have | [G p.69][G] |
| M04 Choice of zoom levels | All levels, your favourites only, or whole steps only | No | missing | [G p.70][G] |
| M05 Mouse wheel zoom | Modifier + wheel | No | missing | [G p.69, p.72][G] |
| M06 Zoom to 1x and back | One key shows the normal screen; speech and other features stay on | Ctrl+Alt+Shift+Z turns the magnifier off and on; speech is not touched (1.3) | have | [G p.74][G] |
| M07 One key to switch the whole program off and on | Magnifier and speech together, without quitting | Two keys: Z for the magnifier, S for speech (8.6b) | partly | [G p.23][G] |
| M08 Full screen view | The whole screen magnified | Fullscreen mode (PRODUCT v1 1) | have | [G p.81][G] |
| M09 Docked view | Half the screen magnified, at any of four edges | Four edges, 10 to 90% of the screen, over the desktop (3.4, ADR 0007) | have | [G p.82][G] |
| M10 Overlay window | A magnified window of any size, placed anywhere | No. PRODUCT "Later" 2, other window types | later | [G p.82, p.88][G] |
| M11 Lens view | A magnified box that moves with the pointer and caret | No (PRODUCT "Not in v1"; "Later" 2) | later | [G p.82][G] |
| M12 Line view | A magnified strip, which can match the height of the text line | No (as M11) | later | [G p.82][G] |
| M13 Adjust tool | Drag handles to size and move a partial view and scroll inside it | Docked panel size by a slider only (3.4) | partly | [G p.88][G] |
| M14 Lens that fits the focused control ("dynamic lens") | Announced as coming in January 2027, not in the product yet | No | missing | [VC] |
| M15 Tethered view | A small window brings Start menu search results, the Excel formula bar or Word comments next to where you are | No | missing | [G p.89][G] |
| M16 Freeze views | Up to four fixed windows that keep showing a part of the screen, such as the clock | No (PRODUCT "Not in v1") | later | [G p.94][G] |
| M17 Overview mode | Zooms out and shows a marker where the view is; click to jump there | No. Z shows the normal screen but no marker | missing | [G p.101][G] |
| M18 View locator options | Shape, colour, see-through and blinking of that marker | No | missing | [G p.101][G] |
| M19 Scroll commands | Scroll the view by keys, at changing speed, without the mouse | No | missing | [G p.75][G] |
| M20 Jump commands | Jump to an edge or the centre | No | missing | [G p.75][G] |
| M21 Save and restore a view | Come back to a saved spot | No | missing | [G p.75][G] |

### More than one monitor

| ZoomText feature | What it does | Clearview | Mark | Source |
|---|---|---|---|---|
| M22 View follows the pointer and focus between monitors | The magnified view goes where the activity is | Fullscreen and docked follow across monitors (PRODUCT v1 6, 5.2, 5.3) | have | [G p.83][G] |
| M23 Span | One large magnified view across all monitors | No | missing | [G p.83][G] |
| M24 Clone | The same magnified view on two monitors | No | missing | [G p.84][G] |
| M25 Zoom with 1x | Magnified on one monitor, a normal copy of the work on the other | Only that the other monitor stays unmagnified; nothing is copied or followed on it | missing | [G p.84][G] |
| M26 MultiView | A separate magnified view on each monitor, each with its own zoom | No | missing | [G p.85][G] |
| M27 Border help | Holds the pointer at the monitor edge, shows a marker, plays a sound | No | missing | [G p.105][G] |
| M28 Adjusts when monitors change | Plug, unplug, resolution; settings remembered for each layout | Adjusts (5.4, ADR 0009, not hand-tested). One set of settings for every layout | partly | [G p.112][G] |
| M29 More than two monitors | The guide says two; more "in a future release" | Any number is handled by the code; only two-monitor cases are recorded as seen | have | [G p.104][G] |

### Text and picture quality

| ZoomText feature | What it does | Clearview | Mark | Source |
|---|---|---|---|---|
| M30 xFont: text redrawn from its font, in browsers | Letters are drawn anew at the zoomed size, so they stay sharp | Being built: 14.3 and 14.4, Brave, Chrome and Edge, off by default. 14.2b (the rules) is built. Nobody has approved them; on 28 December 14.3 was stopped on its speed limit | planned | [G p.286][G], [VC] |
| M31 xFont in Windows and other programs | The same outside browsers | 14.7 (Explorer and Windows), 14.8 (Notepad, code editors), 14.9 (LibreOffice). Office and email programs have no item | planned | [G p.286][G] |
| M32 Bold xFont text | Makes redrawn text heavier | No | missing | [G p.288][G] |
| M33 Turn xFont off for one program | For programs where it goes wrong | No list. Clearview shows the enlarged picture where text does not match (ADR 0063) | missing | [G p.288][G] |
| M34 Smoothing of the enlarged picture | ClearSharp or the older Legacy, or none | Bilinear, Bicubic, Sharp, Smooth edges (1.5, 1.9; Smooth edges "needs more work", Finding 14); Sharpen text edges and Remove colour fringes (6.9, 6.10, both off) | have | [G p.286][G] |
| M35 Key to change the smoothing | Caps Lock + X | Panel only | missing | [G p.287][G] |
| M36 "Best performance" or "Best text quality" | One switch for slow computers (new in 2027) | No single switch. Interpolation can be changed; redrawn text will be a separate setting | missing | [R27] |

### Colour

| ZoomText feature | What it does | Clearview | Mark | Source |
|---|---|---|---|---|
| M37 Invert colours | All colours reversed | Inverted filter (PRODUCT v1 7) | have | [G p.119][G] |
| M38 Invert brightness only | Light and dark swap, colours keep their hue | No | missing | [G p.119][G] |
| M39 Preset colour schemes | Ready-made choices | Four: none, inverted, greyscale, greyscale inverted | partly | [G p.117][G] |
| M40 Brightness and contrast | Sliders | No | missing | [G p.119][G] |
| M41 Dye | The whole screen in shades of one colour | No | missing | [G p.120][G] |
| M42 Two colours | Your own text and background colours | No | missing | [G p.120][G] |
| M43 Replace one colour | Swaps a problem colour, with a range | No | missing | [G p.120][G] |
| M44 Key to switch colours on and off | Caps Lock + C | Panel only | missing | [G p.117][G] |
| M45 Smart Invert | With invert on, photos keep their real colours; Chrome only, with an extension | No | missing | [G p.133][G] |
| M46 Smooth change between colour schemes | A short fade | No | missing | [G p.285][G] |

### Pointer, caret and focus marks

| ZoomText feature | What it does | Clearview | Mark | Source |
|---|---|---|---|---|
| M47 Larger pointer | 15 sizes | 1 to 6 times the Windows size, real shape or a circle (6.2c, ADR 0010) | have | [G p.121][G] |
| M48 Pointer colour | Colour of the pointer | Fill colour, outline colour and width (6.2c) | have | [G p.122][G] |
| M49 Keep pointer size the same at every zoom | A "lock" setting | Always so: the size does not change with zoom (ADR 0010) | have | [G p.122][G] |
| M50 Ready-made pointer schemes and an on/off key | Caps Lock + P | A checkbox chooses shape or circle; no schemes, no key | partly | [G p.121][G] |
| M51 Pointer locator | A circle, moving rings or crosshairs round the pointer; colour, thickness; always, when still, when moving or while a key is held | No. The circle only replaces the pointer shape | missing | [G p.122][G] |
| M52 Text cursor locator | Wedges, circle or frame round the caret, with the same choices | No | missing | [G p.125][G] |
| M53 Focus locator | A block, line or frame on the control that has focus; margin; shown always, briefly or on a key | No. The view can follow focus but draws nothing | missing | [G p.129][G] |

### Live Text View

| ZoomText feature | What it does | Clearview | Mark | Source |
|---|---|---|---|---|
| M54 Live Text View | A strip at the top or bottom shows the line under the pointer or caret in a clean font and colours of your choice, with marks for the control's state | No. Redrawn text (M30) works in place, not in a strip. The "reading view" on the later list is for reading documents (S47) | missing | [G p.134][G], [R2505] |
| M55 Hold a key to scroll a long line in it | New in the September 2026 update | No (needs M54) | missing | [R2609] |

### Following and moving

| ZoomText feature | What it does | Clearview | Mark | Source |
|---|---|---|---|---|
| M56 Follow the mouse | | Default (PRODUCT v1 5) | have | [G p.144][G] |
| M57 Follow the text cursor | | While typing (4.5 to 4.8, ADR 0008). Word and LibreOffice were not tested | have | [G p.144][G] |
| M58 Follow menus and controls with keyboard focus | | "Follow keyboard focus", off by default (9.9, approved without its Verify list being run item by item) | have | [G p.144][G] |
| M59 Follow windows, tool tips and alerts | The view goes to a new window, a tool tip or an alert | A focused control in a new window is followed if M58 is on. Tool tips and alerts are not | partly | [G p.145][G] |
| M60 Choose what is followed | A checkbox for each of seven kinds | Only focus has a switch. Mouse and caret are always followed | partly | [G p.144][G] |
| M61 Limit following to one area | | No | missing | [G p.144][G] |
| M62 Centred or edge alignment | Keep the tracked thing in the middle, or only scroll when it nears an edge | Fixed: pointer centred; caret held while inside the middle of the view, then centred (ADR 0008) | partly | [G p.146][G] |
| M63 Set the edge margin | 0 to 50% | Fixed | missing | [G p.146][G] |
| M64 Smart alignment | Shows as much of the parent menu or window as it can | No. A control too big for the view shows its start | missing | [G p.146][G] |
| M65 True centre tracking | The tracked thing stays in the centre of the monitor even at the screen's edge, also at 1x | No: the view stops at the screen edge | missing | [G p.147][G], [VC] |
| M66 Bring the pointer into view | Moving the mouse jumps the pointer into the view | No. The view goes to the pointer | missing | [G p.149][G] |
| M67 Move the pointer to the focused control | The pointer jumps to menu items and dialog controls | No | missing | [G p.149][G] |
| M68 Hold a key to hold the pointer | Shift: straight across or up and down. Ctrl: stay in the window | No | missing | [G p.150][G] |
| M69 Smooth panning | The view glides instead of jumping | Follow speed slider | have | [G p.151][G] |
| M70 Panning choices | How far a move may be and still glide; glide only while a key is held; on/off key | Speed only | partly | [G p.151][G] |
| M71 Photo Tracking | Moves the view from object to object in a picture, offline (new in 2027) | No | missing | [R27], [VC] |

### Reaching what the screen capture cannot

| ZoomText feature | What it does | Clearview | Mark | Source |
|---|---|---|---|---|
| M72 Magnify programs that block screen capture | 2027: a simpler second way of magnifying, on Caps Lock + D | No. Such content shows black or not at all (not tested) | missing | [R27], [VC] |
| M73 Magnify the sign-in screen and secure prompts | Zoom, invert and voice there | No (ADR 0055: never the secure desktop or sign-in screen) | missing | [G p.28][G] |
| M74 Work in programs run as administrator | ZoomText installs system parts with administrator rights; the guide does not name this case | UIAccess build (6.4) is built; signing and installer (6.5 to 6.7) on hold; speech there is 13.2. Keys typed there are not seen today (Finding 41) | planned | [G p.11][G] |
| M75 Screen sharing shows the magnified view | A display setting lets others in a meeting see your magnification | No: others see the normal screen | missing | [G p.334][G] |
| M76 Choose the graphics adapter or capture method | For black screens and slow systems | No | missing | [G p.332][G], [R2605], [W11] |
