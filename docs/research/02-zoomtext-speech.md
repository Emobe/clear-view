# ZoomText 2026 and 2027: speech and reading features

Date: 2027-01-02. Made by reading the ZoomText user guide, its dialog pictures, the German distributor's release notes and a few help pages. No program was run.

**Marks.** *Read*: I opened the source and it says so. *Reported*: a search result or one secondary source. *UNVERIFIED*: not confirmed. *Our reading*: worked out by me. "G p.173" means printed page 173 of the user guide [G] (the PDF page is 8 higher). "Row S13" means the row in docs/prototypes/zoomtext-features.md.

**Words used here.** *Echo*: ZoomText saying something by itself, as you type, point or move. *Verbosity*: how much detail it says. *AppReader*: its "read this document to me" tool. *Caret* or *text cursor*: the blinking line where you type. *Layered keys*: keys pressed one after another, not held together.

**Versions.** The guide is Rev H, May 2026 [G]. No 2027 guide was found. 2027 came out on 3 November 2026 [R27] (Read). "Default" below mostly means **what the guide's dialog picture shows**. That is not proof of the factory setting (see section 2).

## The short version

1. ZoomText speech has four automatic echoes (keyboard, mouse, program, verbosity settings) plus on-demand tools: AppReader, SpeakIt, reading zones, say commands, Finder, OCR (Read).
2. The guide's pictures show a quiet setup: typing echo by **words**, mouse echo **off**, verbosity **Low** in 2026 (Medium in 2018), all six program echo items **on**, new line reads the **whole line** (Read from pictures [G], [G18]).
3. Low verbosity in that picture ticks **control state and control value** only. Access key, control type and dialog group name are unticked (Read from picture, G p.182). So Low is roughly "name, state, value".
4. The guide **never mentions passwords**. A text search finds the word zero times (Read).
5. The guide does **not** say the order of words spoken for a control or a dialog. That can only be learned from a running copy (Not found).
6. AppReader is driven by **plain keys** while it reads (arrows, Enter, Esc). It starts at the caret, else the first visible word in the magnified view (Read, G p.190 to 192).
7. Say commands (title, focus, status bar and so on) have **no hotkey by default**. Each takes three steps: Caps Lock+Space, Y, letter (Read, G p.218).
8. Several ZoomText hotkeys use **Ctrl+Alt+Shift**, the same family Clearview uses. Ctrl+Alt+Shift+Up says the current word in ZoomText and zooms in Clearview (Read [G p.317]; Our reading of the clash).
9. 2025 to 2027 changed little in speech: browser fixes, Google Docs support, Live Text View, OCR for PDFs (2026), spoken zoom level while reading and links in PDFs (2027) (Read [N25], [N26], [N27]).
10. The speech rows in the old list are broadly right. Corrections are in section 12.

## 1. Reading the window: titles, dialogs, messages, alerts, tooltips, status

### Automatic (Program Echo, G p.179 to 180; rows S21, S25, S26, S27)

Each item has its own checkbox. All six are ticked in the pictures of 2018 and 2026 (Read [G], [G18]).

| Item | What is spoken | When | Row |
|---|---|---|---|
| Window titles | The text in the title bar | A window becomes active | S25 |
| Menus | The menu's title, then each item as it is highlighted | A menu is opened | S21 |
| Controls | Each item in dialogs, trees and lists | It is highlighted or selected | S21 |
| Tool tips | The tool tip (the small yellow help box) | It appears | S26 |
| Alerts | The pop-up alert | It appears | S27 |
| Text cursor | Text at the new place (section 3) | The caret moves | S22 |

Default hotkey: none. The amount of detail follows the verbosity level.

Not said by the guide: whether a dialog's message text is read automatically when the dialog opens; the order of title, message and focused button; what counts as an "alert" (for example a Windows notification). (Not found.)

### On demand (say commands, G p.218 to 219 and p.311; rows S50 to S56)

None has a normal hotkey. You can give one in the Command Keys dialog. The built-in way is layered: **Caps Lock+Space, then Y, then a letter** (Read).

| Command | Letter | Row |
|---|---|---|
| Say window title | W | S50 |
| Say focus (the focused control) | F | S51 |
| Say dialog message | M | S52 |
| Say dialog default button | B | S53 |
| Say dialog group name | G | S53 |
| Say dialog tab | A | S53 |
| Say status bar | U | S53 |
| Say date / time | D / T | S54 |
| Say clipboard / selected text | P / S | S55 |
| Say cell column title / row title / formula / comment | C / R / O / N | S56 |

In the layered mode, typing "?" reads out the keys available at that step (Read, G p.46). You can turn on a banner and sounds that show which mode you are in (G p.54).

At 10x: these let a person ask "where am I, what does this box say" without moving the view around. Three steps is a lot, and nobody can tell how many users learn them (Our reading).

## 2. Focused controls: name, type, state, value, shortcut, position

### Verbosity levels (G p.181 to 183; rows S28, S29, S30)

- Three levels: Low, Medium, High. Caps Lock+Alt+B cycles them (Read, G p.181).
- Each level is a list of checkboxes that you can change. There are Select All and Unselect All buttons (Read, G p.183).
- Versions 9.1 and 10 called them Beginner, Intermediate and Expert, with Beginner saying the most [QR91] (Read).
- It applies to windows, menus, dialogs, buttons, icons and more (Read).

### The checkboxes

The guide shows only the first five rows of the list. The list scrolls, and the rest is **not in any source I found**.

| Checkbox (first five) | 2026 picture, Low selected [G p.182] | 2018 picture, Medium selected [G18 p.158] |
|---|---|---|
| Control access key (the shortcut letter) | off | on |
| Control state (ticked, expanded and so on) | on | on |
| Control type (button, check box) | off | on |
| Control value (what the box holds) | on | on |
| Dialog group name | off | on |
| Further rows, which may include position in a list | not visible | not visible |

Both columns are Read from pictures. That the name is always spoken is Our reading: no checkbox for it is visible. **High** was not shown anywhere.

**Position** ("3 of 7"): UNVERIFIED. I found no source that says ZoomText has such a setting, or what it says.

**Order of speaking**: Not found. The dialog lists the boxes alphabetically, which says nothing about speech order.

### Why pictures are not proof of defaults

The Voice Assistant dialog picture shows the wake word "Hey Zoomy" chosen, but the text beside it says "Zoomy" is the default (Read, G p.260). So a picture can show a changed setting. Treat every "default in the picture" as a strong hint only. To be sure, look at a fresh install, or at the tester's own settings.

### Related

- Mouse echo also names icons, buttons and title bars (section 4).
- Live Text View shows a control's state with small marks (tick boxes, radio buttons, sliders, tree items) [N25] (Read). It is visual, not speech.
- A focus mark on screen is a magnifier feature (rows M51 to M53), not covered here.
- Custom labels for unnamed buttons: not found for ZoomText.

## 3. What is being typed

### Keyboard echo modes (G p.173 to 175; rows S13, S14)

| Mode | What you hear |
|---|---|
| No Echo | Nothing |
| Keys | Each key, for the groups ticked below |
| Words | The word, once it is complete: when you type a space or punctuation |
| Keys and Words | Both |

- Picture default: **Words** (2018 and 2026) (Read from pictures [G p.174], [G18 p.150]).
- Caps Lock+Alt+K cycles the mode (Read). The Keyboard button on the Reader tab does the same.
- The distributor's help page confirms the four modes and that words are spoken on the space bar [SAS-typing] (Read).

### Key groups (rows S15, S16)

Only usable in Keys or Keys and Words. Picture default: only **Printable** is ticked (greyed out, because Words is selected).

| Group | Keys |
|---|---|
| Printable | Letters, numbers, symbols |
| Navigation | Arrows, Home, End, Page Up, Page Down |
| Editing | Backspace, Insert, Delete, Escape, Enter |
| Function | F1 to F12 |
| Modifier | Alt, Ctrl, Shift, Windows |
| Locking | Caps Lock, Num Lock, Scroll Lock, **with their state** |
| Multimedia | In the 2026 picture only; the guide's table does not describe it (Read from picture) |
| Other | Pause, Print Screen, Application (menu) key |

- **Lock keys**: by default ZoomText does not say when Caps Lock goes on or off. Tick "Locking Keys" to hear it (Read, G p.24). Row S16 is right.
- ZoomText uses Caps Lock as its own modifier key. Pressing Caps Lock alone still toggles capitals (Read, G p.24).

### Backspace, Delete, Home, End (G p.215 to 217; row S22)

These come from text cursor reading, not from keyboard echo (Our reading: Editing Keys is unticked by default).

| Key | Spoken (Read) |
|---|---|
| Backspace | The character that was deleted |
| Delete | The new character now to the right of the caret |
| Home | The first word on the line, or nothing if the line starts with a space or tab |
| End | "End of line" |
| Page Up / Down, Ctrl+Home / End | The word or line at the caret, as the new-line setting says |

### Capitals (row S11; G p.167 to 169)

- Choices: no hint (picture default), a pitch change, or "Cap" before the letter.
- Pitch change is -50% to +50% in steps of 10%; the picture shows -10% (Read).
- The same three choices exist for links ("Link").
- Whether the capital hint applies to typed keys, not only to text being read, is not stated (Not found).

### Passwords

The guide has no text about passwords. What ZoomText says while a password is typed, in either echo mode, is **unknown** (Not found). Windows shows dots, so a "Words" mode that reads the screen may say nothing or the dots, but that is a guess (UNVERIFIED). This is worth one careful test on the tester's PC with a made-up password.

### Programs where typing echo fails

The distributor says some programs do not report the caret, so echo and tracking do not follow. The user can teach ZoomText the cursor with Ctrl+Alt+Shift+D; it may not work everywhere [SAS-cursor] (Read). 2025 notes list fixes for echo in Google Docs, for tracking in the Command Prompt and for browser text fields [N25] (Read).

## 4. Mouse echo (G p.176 to 178; rows S17 to S20)

| Option | Choices | Picture default |
|---|---|---|
| Mode | No Echo, Instant Echo, Hover Echo | **No Echo** (2018 and 2026) |
| Hover time | Seconds (range not stated) | 0.5 |
| What is said | The word only, or all words in the line or object | All words in the line or object |

- Objects include title bars, menu items, dialog controls, desktop icons and taskbar buttons (Read).
- **Hold Shift** to swap between word and line for a moment (row S19) (Read).
- Caps Lock+Alt+M cycles the mode (row S20).
- The distributor: Instant can be too much talk; Hover is the calmer one [SAS-mouse] (Read).
- Fixes 2025 to 2026: Chrome and Edge tabs, bullet lists in browsers, Quicken, Signal [N25], [N26] (Read).

At 10x: the pointer is how many low-vision users "point at and ask". Shift to get the whole line saves a settings trip (Our reading).

## 5. Text cursor echo and reading while editing (G p.179 to 180, p.215 to 217)

**Automatic** (row S22, S23): the amount spoken follows how far the caret moved: character, word, line, sentence or paragraph. On a new line: the word at the caret, or the whole line (picture default: **whole line**).

**Selecting** (row S24): the guide's feature list says you can read by these units "even while selecting text" (Read, G p.4). "Say Selected Text" speaks the selection on request. What is said automatically while selecting (the new part? "selected"?) is not stated.

**Keys** (rows S38 to S40) (Read, G p.215, p.317):

| Action | Keys |
|---|---|
| Previous / next character, word, line, paragraph | The normal Windows keys (arrows, Ctrl+arrows); ZoomText speaks what the caret lands on |
| Previous / next sentence (moves the caret) | Caps Lock+Alt+Left / Right |
| Say current character | Ctrl+Alt+Shift+Enter |
| Say current word | Ctrl+Alt+Shift+Up |
| Say current line | Ctrl+Alt+Shift+Right |
| Say current sentence | Ctrl+Alt+Shift+Down |
| Say current paragraph | Ctrl+Alt+Shift+Left |

Pressing again within two seconds: character, second press says it phonetically ("Alpha"); word, second press spells it, third spells it phonetically (Read).

## 6. AppReader (G p.184 to 203; rows S32 to S47)

### Two views and one tool

- **App View**: reads inside the program itself and highlights each word. The page looks the same (row S32).
- **Text View**: a full-screen page of its own with the text laid out again, in your font and colours, zoom 1x to 36x. Toolbar: play/pause, zoom, rate, Ticker, Prompter, App View, settings (row S47).
  - *Ticker*: one line scrolling sideways. *Prompter*: wrapped lines scrolling up.
- **SpeakIt**: see section 7.
- The product page calls the reformatted view "DocReader" [P] (Read); the guide calls it Text View (Read).

### Starting, and where reading begins (rows S34)

| Way | Keys | Starts at |
|---|---|---|
| Read from Pointer | Caps Lock+Alt+left click | The clicked word |
| App View | Caps Lock+Alt+A | The caret. No caret: first visible word inside the magnified view; else first visible word in the program |
| Text View | Caps Lock+Alt+T | Same |
| Last chosen view | Caps Lock+Alt+R, the button, or Caps Lock+Space, A | Same (Our reading) |

All Read, G p.190 to 191. In 2025 it was fixed so reading in a web browser starts at the text cursor [N25] (Read).

### Keys while reading (all plain keys; rows S35 to S38)

| Action | Key |
|---|---|
| Play / pause | Enter, or double-click a word to go on from there |
| Next / previous word | Ctrl+Right / Left |
| Next / previous sentence | Right / Left |
| Next / previous paragraph | Down / Up |
| Next / previous page | Page Down / Up |
| First / last word on the line | Home / End |
| Start / end of document | Ctrl+Home / End |
| Next / previous link, follow link | L, Shift+L, Ctrl+Enter |
| Say current word (again: spell, phonetic) | Ctrl+Alt+Shift+Up |
| Say current line / sentence / paragraph | Ctrl+Alt+Shift+Right / Down / Left |
| Switch App View and Text View | Tab |
| Leave | Esc or right click |

- A single click also stops reading (Read, G p.9).
- Ctrl stops speech (row S02). A 2025 note says that after stopping with Ctrl or Enter in Word or Notepad, double-click resumes [N25] (Read).
- On leaving, the program's caret is put at the last highlighted word, if the program has a caret (row S41) (Read).
- Touch has its own gestures (G p.63 to 65).

### Settings (pictures: G p.195, p.198, p.202)

| Setting | Choices | Picture default | Row |
|---|---|---|---|
| Track and highlight words | on/off | on | S32 |
| Exit App View at end of document | on/off | off | |
| App View highlight shape | Block, Underline, Frame, Wedge | **Frame** | S42 |
| Colour / thickness / see-through | | Red, middle, solid | S42 |
| How the view follows | Edge, Center, Jump Ahead | **Edge** | S43 |
| Text View font | any, with style | Calibri Regular | S47 |
| Text View colours | text and background | White on black | |
| Paragraph marks, underline links | on/off | off | |
| Text View highlight | as above | Magenta Block, Center | |
| Special reading rate | on/off, value | off (100) | S44 |
| Say "Beginning of document" / "End of document" | on/off | on | S45 |
| Silent mode (highlight moves, no speech), with speed | on/off | off (100) | S46 |

*Edge*: scroll only when needed. *Center*: keep the word in the middle. *Jump Ahead*: when the word leaves the view, jump so it is at the top left. Jump Ahead gives the most still picture per jump, which matters at 10x where only a few words fit (Our reading).

AppReader speaks even when the ZoomText voice is switched off (Read, G p.157; row S01).

Smooth panning between words is a separate magnifier setting, "Use smooth panning in AppReader" (Read, G p.152).

### Which programs (row S33)

- **Full support** (both views and SpeakIt): "most applications that display long passages of text, as you would find in Microsoft Word, Microsoft Outlook, Adobe Reader and Internet Explorer" (Read, G p.186). The Internet Explorer example is out of date.
- **Basic support**: SpeakIt only. Starting AppReader there opens SpeakIt instead (Read).
- Browsers: Chrome, Edge and Firefox are named in the 2025 fixes [N25]; Google Docs got much better support in July 2025, though App View while scrolling may be inconsistent [N25] (Read).
- PDF: Acrobat Reader launch fixed March 2026; scanned PDFs get an offer to run OCR [N26]; links in PDFs read correctly in 2027 [N27] (Read).
- Published (remote) apps: AppReader hotkeys work since September 2026 [N26] (Read).
- A distributor article exists for "AppReader is not available" in Word; the fix was to re-add a ZoomText Word module [SAS-word] (Reported, search result only).
- Whether AppReader works in the "new" Outlook or in Windows Mail-style apps: not found.

## 7. SpeakIt, reading zones, Finder, OCR

### SpeakIt (row S48; G p.185, p.190)

Caps Lock+Alt+S. Drag a box (or click a word) and hear the text in it. Works on any visible text, even outside the active program (Read). In 2027 the pointer can cross monitors while the tool is on [N27] (Read). It is the fallback when automatic speech is silent.

### Reading zones (row S49; G p.204 to 214, p.308)

- Up to 10 saved rectangles per program. They load when that program is in front.
- A zone is placed relative to a window corner or the centre, so it survives resizing.
- Actions: speak, show, or show and speak. Options: return to where you were; dim everything outside.
- Picture defaults: top-left, display and speak, highlight 1 second, return on, dim on (Read from picture G p.212).
- Keys: Caps Lock+Alt+1 to 0 (trigger), +L list, +N next, +P previous, +C create, +E edit, +G walk through all.

At 10x: one key shows and says "the clock", "the total" or "the new mail count" and brings you back (Our reading).

### Finder (row T01; G p.222 to 230)

Caps Lock+Ctrl+F. *Page Search*: type a word; Next/Previous highlight each hit and speak the sentence. *List Search*: a list of headings, links, controls and so on; filter, sort, go there, click it, or start AppReader there. Keys while open include Ctrl+H (heading), Ctrl+1 to 6 (heading level), Ctrl+L (link), Ctrl+F (form), Ctrl+T (table). Speaking found items is on by default in the picture; highlight is a red medium frame. Works in browsers, Word and Outlook (Read).

### OCR (row T03; G p.242 to 246)

- OCR means turning a picture of text into real text. Caps Lock+Ctrl+O.
- Drag a box, or take the active window; or a scanner, PDF file, image file or camera.
- The result opens in AppReader Ticker and is read. It can be saved as a text file.
- Languages come from the Windows language packs.
- Added March 2026 [N26] (Read). Magnifier/Reader edition only.

## 8. Background Reader, Recorder, Voice Assistant, and other tools

| Tool | What it does | Keys | Row |
|---|---|---|---|
| Background Reader (G p.247) | Reads the clipboard while you work elsewhere. Enter play/pause, arrows by sentence and word, Shift+Enter restart, C capture, X exit | Caps Lock+Ctrl+B | T04 |
| Recorder (G p.251) | Saves clipboard text as WAV, WMA, or into iTunes or Media Player | Caps Lock+Ctrl+D | T05 |
| Voice Assistant (G p.256 to 260) | Spoken commands such as "Zoomy, zoom in". Speech is processed on Microsoft's internet service. Needs anonymous usage data on (G p.327) | Caps Lock+Alt+Space, or the wake word | T06 |
| Vispero Companion (G p.339) | An online AI help assistant about ZoomText | toolbar | T07 |
| Braille (T08) | Not a ZoomText feature; Fusion and JAWS | | T08 |
| Scripting (G p.350) | Own scripts | | T09 |

## 9. Voices and how text is spoken (rows S01 to S12)

| Feature | Detail (Read unless marked) | Picture default | Row |
|---|---|---|---|
| Voice on/off | Caps Lock+Alt+Enter | on | S01 |
| Stop talking | Press and release Ctrl | | S02 |
| Rate | Caps Lock+Alt+Up / Down; spin box | 100 (the box says words per minute) | S03 |
| Volume | 5% to 100% in steps of 5 | 65% | S04 |
| Pitch | 5% to 100% in steps of 5 | 30% | S05 |
| Voice choice | Language, synthesiser, voice. Select Voice hotkey Caps Lock+Alt+V | Vocalizer Expressive, "Tom Compact" | S06 |
| Included voices | A library of Vocalizer Expressive voices, add/remove tool | | S07 |
| Older voices | SAPI 4 and SAPI 5 supported | | S08 |
| Pronunciation | Through the chosen synthesiser's own "Options" and pronunciation manager, where it has one (G p.161) | | S09 |
| Mixed case ("ZoomText" said as two words) | on/off | on | S10 |
| Limit repeated characters | count 2 to 10 | on, 3 | S10 |
| Numbers | synthesiser's way, full words, single digits, digit pairs | synthesiser's way | S10 |
| Punctuation | synthesiser's way, all, only inside words | synthesiser's way | S10 |
| Capital and link hints | none, pitch, word | none | S11 |
| Avoid speech cutoff | plays silence so Bluetooth headphones stay awake | picture not checked | S12 |

Pictures: G p.160, p.164, p.168. A separate AppReader rate is row S44.

## 10. All speech hotkeys in one place (defaults; all Read from G p.292 to 317)

| Keys | Command |
|---|---|
| Ctrl (tap) | Stop speech |
| Caps Lock+Alt+Enter | Voice on/off |
| Caps Lock+Alt+Up / Down | Faster / slower |
| Caps Lock+Alt+V | Select voice |
| Caps Lock+Alt+B | Cycle verbosity |
| Caps Lock+Alt+K | Cycle keyboard echo |
| Caps Lock+Alt+M | Cycle mouse echo |
| Caps Lock+Alt+R / A / T | AppReader (chosen view) / App View / Text View |
| Caps Lock+Alt+left click | Read from pointer |
| Caps Lock+Alt+S | SpeakIt |
| Caps Lock+Alt+Z, C, E, L, G, N, P, 1 to 0 | Reading zones |
| Caps Lock+Alt+Left / Right | Previous / next sentence (caret) |
| Ctrl+Alt+Shift+Enter, Up, Right, Down, Left | Say current character, word, line, sentence, paragraph |
| Caps Lock+Ctrl+F / O / B / D | Finder / OCR / Background Reader / Recorder |
| Caps Lock+Alt+Space | Voice Assistant |
| Caps Lock+Space, then a group letter | Layered keys (R reader, A AppReader, Z zones, Y say, F Finder, B background reader, D recorder) |

All keys except the fixed ones inside tools can be changed, turned off, and listed in the Command Keys dialog (G p.49). Program keys that matter for a clash: Ctrl+Alt+Shift+Z starts ZoomText (G p.47); Caps Lock+Ctrl+Enter turns ZoomText off and on; Caps Lock+Enter goes to 1x and back; Ctrl+Alt+Shift+R, C, D, P, I are support commands (report, screenshot, detect cursor, pass next key, version) (Read, G p.315).

## 11. What changed: 2025, 2026, 2027 (speech and reading only)

From the German distributor's copy of the release notes (Read). The maker's own release-note pages were refused in earlier research and I did not retry them.

| Version | Changes |
|---|---|
| 2025 (Dec 2024 to Sep 2025) [N25] | AppReader fixes for browsers and Word (paragraph keys, all text spoken); smoother reading in Chrome and Edge; AppReader starts at the caret in browsers; Google Docs much better (July 2025); Live Text View (a strip of clean text at top or bottom, shows control states, works with App View); start-up wizard got a speech page; Vocalizer voices on ARM64 PCs; moved to .NET 8; an online AI helper |
| 2026 (Dec 2025 to Sep 2026) [N26] | OCR for scanned PDFs and screen areas (March); Acrobat Reader App/Text View fixed; AppReader reads numbers on web pages correctly (May); JAWS running alongside now stops reading when you type or move the mouse (June); hold Caps Lock+arrows to scroll Live Text View (September); AppReader in published remote apps (September); settings auto-save is **off** by default in ZoomText |
| 2027 (3 Nov 2026) [N27], [R27] | Zoom level is spoken when you change zoom while AppReader or Photo Tracking is on; AppReader reads PDF links correctly; SpeakIt and OCR work across monitors; a "Best performance" smoothing choice (it drops xFont; the notes link "legacy reading" support to Best text quality) [R27] |

Nothing new in echo or say commands was found for 2027.

## 12. Row check against the old list

Rows not listed here (S02 to S08, S13, S14, S17 to S21, S25 to S28, S32, S35, S37 to S41, S45 to S52, S54, S55) match what I read. That means the **ZoomText** side only; I did not recheck Clearview's side.

| Row | Correction or addition |
|---|---|
| S01 | Right. Add: AppReader still speaks with the voice off |
| S09 | It is the synthesiser's own pronunciation screen, reached through "Options". The button is greyed for the voice in the picture. It is not a ZoomText-wide dictionary (Our reading) |
| S10 | Add: repeated-character count 2 to 10; four number styles; three punctuation styles |
| S11 | Capitals and links: none by default in the picture |
| S12 | Right |
| S15 | Add the **Multimedia Keys** group (in the 2026 picture, not in the 2018 one) |
| S16 | Right; part of the Locking Keys group |
| S22 | Add: Home says the first word, End says "End of line", Delete says the next character |
| S23 | Picture default is the whole line |
| S24 | Guide only says reading works "even while selecting text"; exact words unknown |
| S29, S30 | Add: Low in the 2026 picture = state and value only of the first five boxes; 2018 picture had Medium with all five |
| S31 | Not rechecked |
| S33 | Add Google Docs (July 2025), browsers, PDF links (2027), OCR for scanned PDFs |
| S34 | Also: start point rules for App View and Text View (caret, then magnified view, then first visible) |
| S36 | These keys work only inside AppReader |
| S42 to S44 | Picture defaults: red Frame, Edge in App View; magenta Block, Center in Text View; no separate rate |
| S53 | Also Say Dialog Group Name and Say Dialog Tab |
| S56 | Four commands: column title, row title, formula, comment |
| T01, T03 to T06 | Confirmed; OCR dates from March 2026 |
| Comparison doc, section 6 | "Enter pauses, arrows move, Esc ends" is right |

## What this means for our program

The tester uses ZoomText at 10x. We do **not** know which of these she uses (roadmap 8.3). Ask or watch before copying.

### Copy

| Idea | Why |
|---|---|
| Default to words, not letters, for typing echo; mouse echo off | It matches the quiet setup shown, and probably what she is used to. Check her settings first |
| Backspace says the deleted character | Core editing feedback |
| "Say current word", again to spell, again for "Alpha, Bravo" | Cheap: we already read character, word and line |
| A capital hint ("Cap" or pitch) | A capital and a small letter sound the same for us today |
| Lock key states (Caps Lock on/off), on by default for us | A 10x user rarely sees the light or the on-screen sign. Our choice, ZoomText's is off |
| Read from the word you point at | The easiest start there is |
| Speak selected text, and a "say selection" key | A clear gap |
| Announce zoom level changes while reading or when asked | 2027 added it for a reason |
| "Jump ahead" following while reading | Fewer picture moves at 10x |
| Reading with speech off (highlight only) | Helps eyes without talk |

### Do better

| Idea | Why |
|---|---|
| Say commands on one key press each | ZoomText needs three steps |
| A written password rule, and say "Password field" | ZoomText documents nothing |
| Verbosity that states exactly what is said, in order | ZoomText's guide does not |
| Settings that read themselves out | We already do this in the toolbar |
| Text when a program cannot be read | ZoomText silently drops to SpeakIt |

### Think hard about

| Idea | Why |
|---|---|
| **Hotkey clash** | Her hands may know Ctrl+Alt+Shift+Up as "say this word". With Clearview it zooms; Left/Right/Down and Enter mean other things too. Ctrl+Alt+Shift+Z starts ZoomText. Decide whether to offer a "ZoomText keys" set (needs an ADR; Caps Lock as a modifier needs a key hook) |
| Plain keys while reading | Much easier than four-key chords, but our ADRs refuse to take plain keys from programs. A new ADR would be needed |
| Reading zones | Useful at 10x, but no evidence anyone uses them |
| OCR / SpeakIt | One fallback for silent programs. Windows has its own OCR; another researcher covers how |

### Skip (for now)

Recorder, Background Reader, SAPI 4 voices, Voice Assistant (needs the internet and sends usage data), AI help, scripting, bundled premium voices (licences).

### Questions to ask the tester (each takes a minute)

1. Typing echo: letters, words, both, or nothing?
2. Do you point the mouse at things to hear them? Do you hold Shift?
3. How do you start reading: click with Caps Lock+Alt, a button, or a key? Which view?
4. Which ZoomText keys do your fingers know?
5. Do you use reading zones, Finder, SpeakIt?
6. What does it say when you type a password? (Use a made-up one.)
7. Open Echo Settings and photograph the four tabs. This settles every default at once.

## Not found or not checked

- The full verbosity checkbox list, and what High ticks.
- The words and their order for a focused control, a dialog, an alert. Position in lists.
- Password behaviour.
- True factory defaults (only dialog pictures).
- What is spoken while selecting text.
- Any 2027 user guide. ZoomText was not run.
- The maker's release-note and hotkey web pages (refused in earlier research; not retried). The German copy was used.
- AppReader in the new Outlook or Windows' store apps.
- Range of the mouse hover time.
- User opinions on speech (another researcher's topic).

## Sources

All opened 2027-01-02 unless marked.

- [G] ZoomText User Guide, English (US), Rev H, May 2026: https://support.freedomscientific.com/content/documents/manuals/ZoomText/ZoomText_User_Guide_English_US.pdf
- [G18] ZoomText 2018 User Guide (copy hosted by a US county; old): https://workforce.sbcounty.gov/wp-content/uploads/sites/104/WorkforceDevelopmentStaff/HandbooksManualsGuides/AssistiveTechnology/ZoomText2018UserGuideCompressed.pdf
- [QR91] ZoomText 9.1 Quick Reference Guide (very old): https://www.edvisionservices.org/Manuals/ZoomTextQuickReferenceGuide.pdf
- [N27] German release notes, 2027 (updated 4 November 2026): https://www.freedomsci.de/news/new_zt2027.htm
- [N26] German release notes, 2026: https://www.freedomsci.de/news/new_zt2026.htm
- [N25] German release notes, 2025: https://www.freedomsci.de/news/new_zt2025.htm
- [R27] Vispero, "Download JAWS, ZoomText, and Fusion 2027", 3 November 2026: https://training.vispero.com/download-jaws-zoomtext-and-fusion-2027/
- [P] Product page: https://vispero.com/zoomtext-screen-magnifier-software/
- [SAS-typing] https://sastltd.zohodesk.eu/portal/en/kb/articles/fusion-adjust-change-typing-echo (no date)
- [SAS-mouse] https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-change-default-mouser-echo-settings (no date)
- [SAS-cursor] https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-typing-echo-or-tracking-does-not-follow-the-editing-cursor (no date)
- [SAS-word] https://sastltd.zohodesk.eu/portal/en/kb/articles/appreader-says-it-is-not-available-in-microsoft-word (search result only)
