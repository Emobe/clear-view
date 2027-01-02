# Dolphin SuperNova and Windows Magnifier

Written 2027-01-02. Made by one researcher from web pages and manuals. Nothing was installed or run.

**How sure each claim is**

- **Read**: I opened the source and it says so.
- **Reported**: a search result, or one person's word.
- **UNVERIFIED**: from memory, or the source could not be opened.
- **Our reading**: worked out by me.

A warning about SuperNova detail: the newest manual I could open is for version 16 (magnifier) and version 14 (speech), both years old. The newest help file (v25) gave "not found". Anything marked "v16 manual" or "v14 manual" may have changed. Current release notes and Dolphin's online course are newer.

## The short version

1. **SuperNova redraws text from its font ("True Fonts") only in File Explorer, Notepad, WordPad and recent Microsoft Office.** In Chrome, Edge and Firefox it uses ordinary smoothing. (Read [D-course])
2. **SuperNova follows the mouse "just enough"**: the picture stays still until the pointer passes a frame near the edge. Windows Magnifier offers both "edges" and "centred". We only have "centred". (Read [D-man16], [M-ch2])
3. **SuperNova's speech keys repeat**: press once to hear a word, twice to spell it, three times for "Alpha, Bravo". (Read [D-keys])
4. **SuperNova has three editions**: £570, £710 and £1,400 on its home-user page, each with one year of updates. (Read [D-home])
5. **Windows Magnifier gained three big things in late 2026**: a zoom level per monitor, locking one monitor's view, and a dark theme that leaves photos alone. (Read [M-kb])
6. **The new per-monitor zoom may hurt smoothness even on one monitor.** One user reports jumpy panning after the October 2026 update; switching "Zoom each display independently" off fixed it. (Reported [M-qa])
7. **Windows Magnifier reads text on request only**: start, pause, sentence back and forward, read from a click. It is not a screen reader. (Read [M-read]; limits Reported [V])
8. **Windows Magnifier can start on the sign-in screen.** Third-party programs need special registration to run there. (Read [M-ch1], [M-atreg])
9. **Windows Magnifier has no redrawn text and no marks for pointer, cursor or focus.** Windows settings give a bigger pointer and a marker on the text cursor instead. (Read [M-comfort]; "no marks" is Our reading)
10. **A public project, AGL Access Works "Magnifier", already redraws text at 1x to 16x on Windows.** It has no licence, so its code must not be used. (Read [AGL])

---

# Part 1: Dolphin SuperNova

## Version, editions, price

- Newest version: **25.07, released 10 December 2026** (Read [D-2507]). 25.01 was 23 February 2026; 25.02 23 April; 25.03 1 June; 25.04 20 July; 25.05 25 September; 25.06 21 October (Read [D-vers]).
- Version 24 arrived about 28 February 2025 (24.01); version 23.01 is dated 19 March 2024 on the site (Read [D-vers]). These site dates may be page dates, not first release (Our reading).

| Edition | Home price on Dolphin's page | What it adds (Read [D-home]) |
|---|---|---|
| Magnifier | £570 | Zoom, colours, smoothing, touch, multiple screens, cameras |
| Magnifier & Speech | £710 | Voices; reads web, email, documents; scan and read |
| Magnifier & Screen Reader | £1,400 | Full screen reader, keyboard exploring, braille |

- Each includes a one-year Software Maintenance Agreement (SMA, paid updates) (Read [D-home]). The page did not say whether VAT is included.
- Updates need an active SMA. Without one, a Microsoft Office change in September 2026 could leave Office freezing for some users until they renewed (Read [D-2505]).
- Also sold: Education, Business, Professional and Enterprise licences; a free 30-day trial (Read [D-prod]).

## Zoom

- **1.2x to 64x** (Read [D-course]). Dolphin's feature page says 28 levels (Read [D-feat]). 25.02 added 4.5x (Read [D-2502]). "Allow Fractional Magnification" exists as an option (Read [D-2504]).
- v16 manual: width and height can be zoomed by different amounts ("Lock Aspect" off). True Fonts then stops working (Read [D-man16]).
- Change zoom with keys, Caps Lock + mouse wheel, or two-finger pinch (Read [D-course]).

## Views

A "view" is how the enlarged picture is laid out.

| View | What it does | Source |
|---|---|---|
| Full screen | Default, fills the screen | Read [D-course] |
| Split screen | Enlarged strip top, bottom, left or right; size adjustable; black line between | Read [D-man16] |
| Fixed window | A still window you place and size; contents follow you | Read [D-man16] |
| Magnifying glass | A small window that moves with pointer and focus | Read [D-man16] |
| **Resizing glass** | Like the glass, but **sizes itself to the focused control**. This is the "focus-sized lens" | Read [D-man16] |
| Overview | Not really a view: shows, on the unzoomed screen, which part is enlarged | Read [D-course] |
| Hooked areas | Extra still windows that keep showing one spot (clock, page number, formula bar), each with its own zoom; stay even when magnification is off; can follow focus | Read [D-man16], [D-hook] |
| Line View | The screen's text scrolls past as one large line; speed, colours and font adjustable | Read [D-man16] |

- Dolphin says "8 views" (four of them are the split positions) (Read [D-feat]).
- **"Auto lens"**: I found no SuperNova feature by this name. "Resizing glass" is the nearest. (Not found)
- **Correction:** the earlier [comparison](../prototypes/zoomtext-comparison.md) lists "focus-sized lens" as SuperNova 25 news. Resizing glass is already in the version 16 manual, and I found no 25.x release note adding a lens. (Our reading)
- Layout is edited in a "modification mode": flashing border, arrows move, Ctrl+arrows resize, Esc saves (Read [D-man16]).

## Text smoothing (True Fonts)

- Three choices: None, Standard (filtering the pixels), True Fonts (text drawn again from its font). True Fonts is used where it can be; elsewhere it falls back to Standard (Read [D-course]).
- **Works in:** File Explorer, Notepad, WordPad, recent Microsoft Office (Read [D-course]). 25.03 added 32-bit Office and preview builds (Read [D-2503]).
- **Does not work in:** Chrome, Edge, Firefox and other hardware-drawn programs (Read [D-course]). Version 23.01 improved the *smoothing* of web text, not True Fonts (Read [D-2301]).
- **Fragile:** Office updates have broken it or made menu text overlap (Reported [D-kbtf]).
- **Extras:** bold in three strengths; "Sharpen" with contrast and size sliders for text True Fonts does not draw (Read [D-mag]).
- v16 manual: True Fonts has a plain mode (default, fastest, best from 4x) and an anti-aliased mode for 3x and lower (Read [D-man16]).

## Colour, highlights, pointer

- **Colour schemes:** "over twenty-five" presets including high contrast and three kinds of colour blindness (Read [D-enh]); the feature page says 24 (Read [D-feat]). "Colour Replace" shows only chosen shades; custom schemes with brightness, contrast, tint (Read [D-feat]). Schemes work even with magnification off (Read [D-man16]). One key toggles them; so does a touch bar button (Read [D-enh]).
- **Highlights:** coloured marks for mouse, text cursor, the cursor's line, and focus. Preset or custom. Shown always, by hotkey, or depending on whether you are using keyboard or mouse (Read [D-man16], [D-enh]).
- **Pointers:** over 200 images; size either fixed or growing with zoom (Read [D-feat], [D-enh]). Presets Large Red, White, Yellow (Read [D-man16]).

## Following and moving the view (mostly v16 manual)

| Behaviour | Detail |
|---|---|
| Mouse | View scrolls only when the pointer goes past an adjustable "mouse frame", and then just enough (Read [D-man16]) |
| Pointer into view | If the pointer is off the view, moving the mouse brings the pointer to the view's centre; or the view jumps to the pointer (a choice) (Read [D-man16]) |
| Stay in window | Soft walls keep the pointer in the current window; push through to leave (Read [D-man16]) |
| Text cursor | Has its own adjustable frame (margin) (Read [D-man16]) |
| Focus, menus, windows | Each can be tracked; "keep focus in centre" or move the least needed (Read [D-man16]) |
| Shift lock | Hold Shift to pan only sideways or only up and down, for tables (Read [D-2301]) |
| Keyboard panning | Right Ctrl + arrows pans; tap again to speed up; jumps in steps; go to corners and centre (Read [D-man16]) |
| Saved position | Save the view's spot and return with one key (Read [D-man16]) |
| 25.06 | "Smoother and more accurate" tracking of mouse and focus (Read [D-2506]) |

## Multiple monitors

- Own zoom and own colours per monitor (optional); highlights and colours on current or all monitors (Read [D-multi], [D-enh]).
- Span one window across screens; clone (magnified or normal); presentation mode shows the audience a normal screen (Read [D-multi], [D-feat]).
- "Mouse buffer": resistance at the screen edge so the pointer does not slip to the other monitor (Read [D-multi]).

## Speech (Speech and Screen Reader editions)

**On demand ("speak keys", Read [D-keys], [D-man14]):** character, word, line, line up to or from the cursor, selected text, focus, control, whole window, status bar, shortcut key of a control, time, battery, tray, and "Where am I?" (window title, document and line; in a dialog: title, page, group, control). Repeating a key gives more: 1 say, 2 spell (with capitals and spaces), 3 spell as "Alpha, Bravo".

**Automatic:**

| Area | Detail | Source |
|---|---|---|
| Typing echo | Characters, words, both, none; one key cycles | Read [D-man14] |
| Key echo | Optionally says chosen groups of keys | Read [D-man14] |
| Verbosity | Schemes set what is said per control type; custom schemes; one key cycles. Dolphin says four built in | Read [D-man14], [D-feat] |
| Capitals | Word, beep, or higher pitch; separate per area (edit field, menu, dialog) | Read [D-man14] |
| Text styles | Font, size, colour, bold announced (Screen Reader edition) | Read [D-feat] |
| Under the mouse | Optional, after a delay; character, line, paragraph or object. 25.04 added a short wait to cut unwanted speech | Read [D-enh], [D-2504] |
| Monitor markers | Watches a screen area and speaks when it changes | Read [D-feat] |
| Web | A "Dolphin Cursor" (reading cursor) turns on in browsers; quick keys H, K, and so on; Item Finder lists links and headings (Caps Lock + Tab) | Read [D-dc] |

- I did not find a description of the default words spoken when a window opens or focus moves.
- **Passwords:** 25.02 says the lock screen password field is now "tracked and announced" (Read [D-2502]). What is said while typing there is not stated.

**Reading aloud ("Read from here", Read [D-keys]):**

- Starts at the focus, or at a click of the **middle mouse button** (optional).
- Space pauses, Esc or Ctrl stops, Up and Down move by line, P and Shift+P by paragraph, plus speed keys.
- **Plain keys, only while reading.**
- The cursor is left at the last word spoken.
- "Enhanced" version: top strip shows the spoken text as one moving line, large; the rest of the screen stays normal so you keep your bearings.

**Voices:** Vocalizer Expressive and Orpheus; Microsoft OneCore voices (made faster in 25.04) (Read [D-feat], [D-2504]). A different voice can be given to edit fields, dialogs, menus, spreadsheets, reading, and mouse reading. A pronunciation dictionary. Ctrl mutes until the next key or focus change (Read [D-speech]). "Keep audio alive" stops Bluetooth headsets cutting off the start (Read [D-2503]).

## Doc Reader, OCR, AI, braille, dictation

- **Doc Reader:** shows any document or page in your own font, size and colours, word-wrapped or as a single line, highlighting word, sentence, line or paragraph; Space starts and stops (Read [D-man16]). Adds annotations and export to PDF, Word or text (Read [D-2504]).
- **OCR** (reading text from pictures): built in; scanner or camera; inaccessible PDFs (Read [D-feat]).
- **AI:** "Ask AI" image description since 24.05 (pictures, screen, window, with follow-up questions); needs an active SMA; a monthly limit (release note says 100, the course says 200); the course says it uses OpenAI; organisations can switch it off (Read [D-2405], [D-ai]). AI help inside the product since 24 (Read [D-2401]). "Face Position" camera check for video calls in 25.04 (Read [D-2504]).
- **Dictation:** I found no built-in dictation. (Not found)
- **Braille:** over 60 displays (Read [D-feat]); USB HID braille standard added in 25.06 (Read [D-2506]).
- **Other:** Notification Finder (missed pop-ups, 25.01), Quick Action Recorder (key macros, 25.06), privacy screen (blank the display while speech goes on), books, radio, podcasts, camera magnifier (Read [D-2501], [D-2506], [D-2301], [D-feat]).

## Settings, USB, sign-in, touch, keys, control panel

- **Settings files:** create, edit, import, export; settings per application exist, as do ready-made "maps and scripts" for popular programs (Read [D-man16], [D-2302]). 25.02 export now includes custom hotkeys and dictionaries (Read [D-2502]). Settings save themselves unless switched off (Read [D-man16]).
- **USB / portable:** "Guest Mode" runs with no installation and no admin rights. Limits: less smooth, no sign-in screen, no admin prompts, no programs run as administrator, touch gestures and OCR may not work (Read [D-man16], [D-feat]). The pages name Windows 7 to 10; whether this is still sold for Windows 11 was **not verified**.
- **Sign-in screen:** option "Magnifier at user logon", run by a Windows service, with a small toolbar and F7 / F8 for zoom (Read [D-man16]). 25.06 and 25.07 fixed toolbar, zoom announcements, secure desktop and admin prompts (Read [D-2506], [D-2507]).
- **Tablets and touch:** three-finger double-tap on/off, pinch zoom, one finger pans, three-finger tap opens a touch bar (colours, control panel), large on-screen keyboard (Read [D-course], [D-feat]).
- **Keys:** a numpad set for desktops, a laptop set, and sets imitating ZoomText, JAWS and Fusion (Read [D-2301]). All reassignable (Read [D-man16]). **Layered keys** since 23: Caps Lock + Space, then a letter for a group (M magnify, S speech, and so on); F1 says what is in the group (Read [D-2301], [D-2401]). "Key describe" mode says what a key does without doing it (Read [D-feat]).

| Common keys | Desktop (numpad) | Laptop |
|---|---|---|
| Magnification on/off | Left Ctrl + Numpad Enter | Alt + 0 |
| Zoom in / out | Left Ctrl + Numpad +/- | Alt + = / Alt + - |
| Change view | Left Ctrl + Numpad 7 | Left Shift + Alt + M |
| Colour scheme | Left Ctrl + Numpad 0 | Alt + Shift + C |
| Voice on/off | Left Ctrl + 0 | Left Ctrl + Alt + 0 |
| Read from here | Numpad + | Caps Lock + Down |

(Read [D-mag], [D-enh], [D-speech], [D-keys])

- **Control panel (v16):** Left Ctrl + Space opens it. Menus File, Visual, Media, General, Help, plus a row of large buttons and a status bar. Also a plain menu version (Caps Lock + Space or right-click the tray icon). Esc or minimise leaves it running; closing it asks before quitting. Its colours follow Windows or a chosen theme (Read [D-man16]).

---

# Part 2: Windows Magnifier (Windows 11)

## Views

| View | Keys | Detail (Read [M-ch2]) |
|---|---|---|
| Full screen | Ctrl+Alt+F | Whole display |
| Lens | Ctrl+Alt+L | Rectangle under the pointer; width and height sliders |
| Docked | Ctrl+Alt+D | Strip on an edge; drag to resize or move; Ctrl+Alt+arrow snaps to a side; can be left floating |

Ctrl+Alt+M cycles. A small toolbar offers zoom, view, read and settings.

## Zoom

- Range **100% to 1600%** (1x to 16x) (Reported [V]; Microsoft's guide pages I opened give no maximum).
- Default step 100%; other steps selectable; 25%, 50%, 100% are Microsoft's examples (Read [M-ch3]); smaller and larger ones exist (Reported).
- A "zoom level" setting for when it starts (Read [M-appB]).
- **New 2026: type an exact zoom** (Read [M-recap]).
- Keys: Win +/-; Ctrl+Alt+wheel; **Ctrl+Alt+Minus flips between your zoom and 1x**; **Ctrl+Alt+Space (hold) shows the whole desktop**; Win+Esc off (Read [M-keys]).

## Following

Full screen and docked can follow any mix of these, all on by default (Read [M-ch2]):

- mouse pointer
- keyboard focus
- text cursor (where you type)
- Narrator cursor (where the screen reader is reading)

Full screen only: "Keep the mouse pointer" and "Keep the text cursor", each **Within the edges of the screen** or **Centred on the screen** (Read [M-ch2]). Keys pan with Ctrl+Alt+arrows (Read [M-keys]). The lens has no follow choices on that page (Our reading).

## Picture and colour

- "Smooth edges of images and text": on or off. No sharpening, no redrawn text (Read [M-ch5]; "no redraw" is Our reading).
- Ctrl+Alt+I inverts (Read [M-ch5]). Inversion flips photos too.
- **New:** contrast theme button on the Magnifier toolbar. It switches Windows to a dark contrast theme and keeps photo, video and chart colours (Read [M-kb]). It is a Windows theme, not a filter on the picture, so programs that ignore themes will not change (Our reading).

## Reading aloud

(Read [M-read], [M-ch6])

| Action | Keys (modifier can be changed; default Ctrl+Alt) |
|---|---|
| Start, pause, resume | Ctrl+Alt+Enter, or the toolbar's Play |
| Start at a spot | Ctrl+Alt+click |
| Previous / next sentence | Ctrl+Alt+H / Ctrl+Alt+K |
| Stop | Any key |

- Speed and voice from the toolbar or Settings. Standard, **Natural and Natural HD** voices can be downloaded.
- One daily user says it reads text and image descriptions, not buttons or other controls, and no text inside pictures without a description (Reported [V]).
- It does not echo typing or announce focus; for that Windows has Narrator (Our reading: no such feature in the guide's settings list [M-appB]).

## Multiple monitors and the 2026 additions

Rolled out in stages from the **28 October 2026** preview update KB5127936 (Windows 11 25H2 and 26H2) (Read [M-kb]); also in 26H1 notes of November 2026 (Read [M-rp]).

- **Zoom each display independently**, on by default; displays must be "Extend". Off gives the old single stretched view (Read [M-ch4]).
- **Lock view:** Ctrl+Win+K (or Ctrl+Alt+P) freezes where one monitor's view looks; it stays live and clickable; Win+Esc releases locks first (Read [M-ch4]).
- **Exact zoom** and **contrast theme**, above (Read [M-recap]).
- **Touch and touchpad gestures** (three fingers) are still in Insider test builds, November and December 2026, for example 26340.10013 (Reported [WR]). Reports disagree on the details.

## Starting, sign-in, admin prompts, touch

- **Start after sign-in** and **Start before sign-in** are two check boxes. The second turns Magnifier on at the lock screen for everyone (Read [M-ch1]). Also on the sign-in screen's Accessibility button (Reported).
- **Secure desktop** (the dimmed admin prompt): third-party tools are restricted there unless registered with Windows (Read [M-atreg]). That Magnifier itself works there is **UNVERIFIED** (from memory).
- **Touch:** optional grey bars on the screen edges with plus and minus buttons; drag a bar to pan; pinch across bars to zoom (Read [M-ch7]).

## Pointer, text cursor and other Windows features

A magnifier user will probably have these set already. (Read [M-comfort] unless said.)

| Feature | What it does |
|---|---|
| Mouse pointer | Size slider (levels 1 to 15, Reported), white, black, inverted or any colour, trails, shadow, **Ctrl shows a circle round the pointer** |
| Text cursor indicator | Coloured flags above and below the typing point; size and colour; also thickness and blink rate |
| Text size | Enlarges text only, across Windows and most programs (maximum 225%, UNVERIFIED) |
| Scale | Enlarges everything |
| Contrast themes | Aquatic, Desert, Dusk, Night sky; editable; Left Alt+Left Shift+Print Screen toggles |
| Colour filters | Grey, inverted, grey inverted, colour blindness; Win+Ctrl+C once enabled |
| Screen Tint | One colour wash with a strength slider; cannot be on with colour filters |
| Night light | Warmer colours in the evening |
| Visual effects | Fewer animations, longer notifications, "Open apps maximized" (new 2026) |

- **Voice access** (control the PC by speaking) gained voice isolation in 2026 (Read [M-recap]). I found no Magnifier commands on its command list page [M-va] (Our reading of a text search).
- **What our capture may not see:** colour filters, Night light and Screen Tint are applied late by Windows, so they probably still affect our picture; a larger pointer and the text cursor indicator may or may not appear in capture. **Not tested.** (Our reading)

## Limits and complaints at 10x

- At 10x on a 1920x1080 screen you see about 192 by 108 of the original pixels (Our reading, arithmetic). Losing your place is the main cost.
- **Blur or jagged text:** it only enlarges pixels. Microsoft's own advice for blur is the smoothing switch and the right screen resolution (Read [M-appB]). A user says edges look blurry or jagged at high zoom by default (Reported [V]).
- **Jumping view:** Microsoft's own advice is to untick follow options and choose "within the edges" (Read [M-appB]).
- **Update breakage, 31 October 2026:** full-screen panning jumps and zoom snaps instead of gliding, on a single 1080p monitor. Switching independent zoom off fixed it; one later reply says panning stayed broken. No Microsoft acknowledgment found (Reported [M-qa]).
- **Pointer drift** from the view at 300% and above is mentioned in a Q&A answer, which suggests lens or docked mode (Reported [M-qa2]).
- **Docked and lens are weaker than full screen:** docked has no edge or centred choice; the lens has only size (Read [M-ch2]).
- I could not find broad user surveys of Magnifier complaints at 10x. Treat the above as examples, not a measure.

---

# Part 3: other magnifiers and ideas, briefly

| Program | Note | Sureness |
|---|---|---|
| MAGic (Freedom Scientific) | Older magnifier, up to 60x. Newest version seen: 15, 2020. I found **no official end-of-life notice** | Reported [MAG] |
| iZoom (Issist) | Small commercial magnifier with reader, also a USB version; one UK listing from £300, undated | Reported [IZ] |
| AGL Access Works "Magnifier" | C++, Windows 10 and 11, 1x to 16x, redraws text, icons and text in pictures, two-colour modes, follows mouse, cursor, focus. A watchdog restores pointers after a crash. One commit, no release, **no licence** | Read [AGL] |
| macOS Zoom | Full screen, split, or picture-in-picture box that follows the pointer; own zoom per display; can show one display's zoom on another | Read [A-zoom] |
| macOS Hover Text | Hold Command over text to see it large in its own box, with your font and colours; triple-press locks it. "Hover Color" names the colour under the pointer | Read [A-hover] |
| macOS Hover Typing | What you type shows large in a box at a chosen place; Esc hides it | Read [A-hover] |

NVDA's magnifier and ZoomText are covered in other files.

---

# What this means for our program

## Copy (behaviour only)

| Idea | From | Why |
|---|---|---|
| "Within the edges" and "centred" mouse following, plus the same for the text cursor | Both | Most felt difference in daily use. Already in the comparison |
| A key to flip to 1x and back, and **hold a key to see the whole screen** | Windows | Cheap; the best cure for being lost at 10x |
| Press a speak key twice to spell, three times for phonetic | SuperNova | We already read character, word and line |
| Plain keys only while reading (Space, arrows, Esc) | SuperNova | Much easier than four-key chords. Needs a new ADR (ADR 0014, 0029) |
| Pointer into view, as a switch | SuperNova | Finds a lost pointer |
| Save the view position and jump back | SuperNova | Small and useful for forms |
| Type an exact zoom | Windows | Small toolbar change |
| Large "what you are typing" box | macOS, SuperNova Line View | Later idea for very high zoom |

## Do better

| Area | Their weakness | Ours to aim at |
|---|---|---|
| Redrawn text | SuperNova: not in browsers. Windows: none | Browsers first (already being built), then Notepad and Office |
| Reading on demand | Magnifier stops at any key and (reported) skips controls | One calm reader that also speaks focus and typing, free |
| Marks for pointer, cursor, focus | Windows needs separate settings and none for focus | Marks drawn in our picture |
| Updates breaking things | Windows changed Magnifier under its users; SuperNova needs paid updates | Free updates the user chooses; a way back |
| Price | £570 to £1,400 | Free |
| Settings keys | Large key sets and layers to learn | Few keys, shown on the toolbar |

## Skip (for now)

- Per-monitor zoom and view lock: the tester has one monitor.
- Braille, OCR and scanning, books, radio, cameras, whiteboards: not magnifier basics.
- Cloud AI description: costs money and sends screen pictures away.
- Line View, hooked areas, lens family: later, if a real user asks.
- USB guest mode, enterprise tools, macros.

## Watch out

- The main case (10x, one monitor, Windows 11): if Windows Magnifier is ever used beside ours, or at sign-in, note the smoothness bug and its switch.
- Keys: Magnifier uses Ctrl+Alt+something; ours use Ctrl+Alt+Shift, so no clash found (Our reading).
- AGL code: take none of it; it has no licence.
- Sign-in screen: Windows Magnifier can stand in there; tell users how to switch "before sign-in" on.

## Corrections to earlier documents

1. "SuperNova 25: focus-sized lens" as news ([comparison](../prototypes/zoomtext-comparison.md), section 8): the Resizing Glass view is old (in the v16 manual). (Our reading)
2. SuperNova's price: its home page shows £570, £710, £1,400 with one year of updates. The comparison's "£570 to £1,400" stands.
3. "Windows Magnifier 16x (reported)": still only reported.
4. Everything the comparison says about True Fonts and about the 28 October 2026 rollout was confirmed.

# Not found or not checked

- SuperNova's current (v25) manual: the link returned "not found". Defaults, current menus and default spoken announcements are unconfirmed.
- Any SuperNova "auto lens" or dictation feature.
- Whether SuperNova's USB guest mode is supported on Windows 11; whether prices include VAT.
- What SuperNova says in password fields.
- Independent user complaints about SuperNova (another file covers likes and dislikes).
- Microsoft's own statement of Magnifier's zoom range; Magnifier on the admin prompt; maximum text size.
- The official notes for the gesture test builds (the forum copy refused reading; the Windows Insider blog post of 8 September 2026 refused too, so it was not used).
- A MAGic end-of-sale notice (the one distributor page found refused reading).
- Nothing was run, so no claim here about how smooth or sharp either product looks.

# Sources

All opened 2027-01-02 unless marked as a search result.

[D-2507]: https://yourdolphin.com/product/version/major?id=2
[D-vers]: https://yourdolphin.com/product/versions?id=2
[D-2506]: https://yourdolphin.com/product/version?id=686
[D-2505]: https://yourdolphin.com/product/version?id=679
[D-2504]: https://yourdolphin.com/product/version?id=668
[D-2503]: https://yourdolphin.com/product/version?id=658
[D-2502]: https://yourdolphin.com/product/version?id=651
[D-2501]: https://yourdolphin.com/product/version?id=643
[D-2405]: https://yourdolphin.com/product/version?id=627
[D-2401]: https://yourdolphin.com/product/version?id=598
[D-2302]: https://yourdolphin.com/product/version?id=574
[D-2301]: https://yourdolphin.com/product/version?id=561
[D-home]: https://yourdolphin.com/SuperNova/Home
[D-prod]: https://yourdolphin.com/products/individuals/supernova-magnifier-screen-reader
[D-feat]: https://yourdolphin.com/product/features?id=4&pid=4
[D-course]: https://learn.yourdolphin.com/supernova-for-assessors-course?lesson=2.-magnification
[D-mag]: https://learn.yourdolphin.com/supernova-magnifier-speech?lesson=magnification
[D-enh]: https://learn.yourdolphin.com/supernova-magnifier-speech?lesson=screen-enhancements
[D-speech]: https://learn.yourdolphin.com/supernova-magnifier-speech?lesson=speech
[D-keys]: https://learn.yourdolphin.com/supernova-magnifier-speech?lesson=speak-keys-and-read-from-here
[D-hook]: https://learn.yourdolphin.com/supernova-magnifier-speech?lesson=hooked-areas
[D-multi]: https://learn.yourdolphin.com/supernova-magnifier-speech?lesson=multiple-monitors
[D-ai]: https://learn.yourdolphin.com/supernova-magnifier-speech?lesson=ask-ai
[D-dc]: https://learn.yourdolphin.com/supernova-magnifier-speech?lesson=dolphin-cursor
[D-man16]: https://yourdolphin.com/assets/upload/manuals/SN_16/SuperNovaMagnifier_US.pdf
[D-man14]: https://yourdolphin.com/assets/upload/manuals/SN_14/US_English_SuperNovaAccessSuite_v14.pdf
[D-kbtf]: https://kb.yourdolphin.com/knowledge/fonts-appear-to-overlap-in-menus-when-running-microsoft-office-applications
[M-recap]: https://blogs.windows.com/windowsexperience/2026/12/03/2026-a-year-in-recap-windows-accessibility/
[M-kb]: https://support.microsoft.com/en-au/servicing/os/windows-11/2026/10/kb5127936-windows-11-25h2-26h2-update
[M-rp]: https://learn.microsoft.com/en-us/windows-insider/release-notes/release-preview-26h1/build-28000-3612
[M-ch1]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/chapter-1-introducing-magnifier
[M-ch2]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/chapter-2-choosing-view
[M-ch3]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/chapter-3-zooming-panning
[M-ch4]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/chapter-4-using-magnifier-with-multiple-monitors
[M-ch5]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/chapter-5-making-content-clearer
[M-ch6]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/chapter-6-reading-text-aloud
[M-ch7]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/chapter-7-using-magnifier-with-touch
[M-keys]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/keyboard-shortcuts-for-magnifier
[M-read]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/how-to-use-magnifier-reading
[M-appB]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/appendix-b-magnifier-settings-troubleshooting
[M-comfort]: https://support.microsoft.com/en-us/accessibility/windows/magnifier/appendix-d-set-up-your-device-for-screen-comfort
[M-va]: https://support.microsoft.com/en-us/accessibility/windows/voice-access/voice-access-command-list
[M-atreg]: https://learn.microsoft.com/en-us/windows/win32/winauto/ease-of-access---assistive-technology-registration
[M-qa]: https://learn.microsoft.com/en-us/answers/questions/6056764/kb5127936-build-26300-9818-breaks-smooth-magnifier
[M-qa2]: https://learn.microsoft.com/en-us/answers/questions/5904684/win-11-magnifier-mouse-cursor-alignment-issues
[V]: https://veroniiiica.com/windows-magnifier-and-low-vision/
[WR]: https://windowsreport.com/windows-11-26h1-experimental-build-28120-3722-adds-magnifier-gestures-bitlocker-and-xbox-mode-improvements/
[AGL]: https://github.com/AGLAccess-Works/magnifier
[A-zoom]: https://support.apple.com/guide/mac-help/mchl779716b8/mac
[A-hover]: https://support.apple.com/guide/mac-help/mchlb203bc78/mac
[MAG]: https://www.oit.va.gov/Services/TRM/ToolPage.aspx?tid=6269
[IZ]: https://livingmadeeasy.org.uk/product/izoom-screen-magnifier
