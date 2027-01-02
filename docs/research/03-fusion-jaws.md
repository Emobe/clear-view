# Fusion and JAWS, judged for a person with low vision

Written 2027-01-02. How it was made: web searches and page reads only, by one researcher; nothing was installed or run.

**How sure each claim is**

| Mark | Meaning |
|---|---|
| Read | I opened the page and it says so (the reading tool summarised it) |
| Reported | A search-result summary, or one person's or one reseller's word |
| UNVERIFIED | From memory, or I could not open a source |
| Our reading | Worked out by us |

**Important limit.** `support.freedomscientific.com`, `www.freedomscientific.com`, `blog.freedomscientific.com` and `store.freedomscientific.com` refused automated reading (error 403). So the official JAWS and Fusion manuals, What's New pages and keystroke lists were **not** read. Where they appear below it is only through search summaries (Reported). The vendor's other sites (`vispero.com`, `training.vispero.com`) could be read.

**Words used**

| Word | Meaning |
|---|---|
| Screen reader | A program that says what is on the screen and moves around it from the keyboard |
| JAWS | The paid Windows screen reader from Vispero (formerly Freedom Scientific) |
| ZoomText | Vispero's screen magnifier |
| Fusion | ZoomText and JAWS sold and run as one product |
| JAWS key | Insert, or Caps Lock on a laptop layout |
| Cursor (JAWS sense) | A "place" that reading and keys act on. It need not be visible |
| Layered key | Press one shortcut, then a plain letter |
| OCR | Reading the letters out of a picture |

## The short version

1. **Fusion is ZoomText's magnifier with JAWS doing the speech and braille.** One install, one licence, and since the 2026 version one user interface. You can use either half or both [V-FUS] [T1126]. (Read)
2. **Its value over ZoomText alone is the screen reader**: keys that move by heading, link, table and field, lists of elements, reading commands, braille, scripts and AI help. The magnifier is the same ZoomText. (Read for the parts, Our reading for the summary)
3. **Its costs are price, load and noise.** It is about twice ZoomText's yearly price, it can strain a weak PC, and it talks a lot unless turned down [WCB]. (Read, one charity's view)
4. **A low-vision person who mostly looks needs little of JAWS.** The useful part: short clear announcements, a highlight on the words being read, reading the window or the dialog on demand, say again and spell, capitals, and a fast way to be quiet. (Our reading)
5. **The highlight while reading is built into JAWS too** ("Visual Tracking"), on by default in browsers and some other programs [WA46792]. (Read, undated mailing-list post)
6. **New in 2027 (3 November 2026):** an AI helper called Vispero Companion that answers, describes and can carry out steps; better reading of AI chat pages and Terminal; for the magnifier side, a "Best performance" choice, a way to show capture-protected windows, and Photo Tracking [DL27] [INVA]. (Read)
7. **Planned for January 2027:** a ZoomText lens that resizes itself to the focused control, and returns to normal when the mouse moves [T1126]. (Read: said by a developer, not seen released)
8. **2026 made accounts compulsory in the US** for all three products, and tied AI features to the age in the account [R26] [AGE]. A charity reports that you sign in at each start [2S]. (Read)
9. **JAWS gets its information from several routes**: Windows' accessibility interfaces, the web page's own structure, program-specific scripts, and for some things a picture sent to an AI [AL] [WIKI]. (Read, third parties)
10. **The tracking rules inside Fusion (which of mouse, caret, focus and JAWS cursor the view follows, and who wins) are not in any page I could read.** This needs a trial on a real copy. (Not found)

## 1. Versions and what changed

| Date | What | Sure |
|---|---|---|
| 30 Oct 2024 | 2025 versions: FSCompanion (AI help that answers with keystrokes), automatic language detection, better EPUB [NEL] | Reported (date and features); Read (features) |
| 15 May 2025 | AI Labeler starts as a trial (names unlabelled controls); Fusion setup wizard asks about magnification, visuals and speech [M25] | Read |
| 29 Oct 2025 | 2026 versions: Vispero account required in the US; Page Explorer (AI page summary); new combined Fusion toolbar [R26] [N26] | Read |
| 17 Dec 2025 | JAWS no longer reads web pages by itself on load; AI Labeler gives longer descriptions; ZoomText speed and stability [DEC25] | Read |
| 26 Mar 2026 | Column and row titles on a key in Google Docs and Sheets; Fusion reads image-only PDFs with OCR; "Freedom Scientific" renamed to Vispero in the product [MAR26] | Read |
| 14 May 2026 | Page Explorer opened to cheap home licences; AI limits by age; new Windows 11 display adapter in Fusion against black screens [MAY26] [AGE] | Read |
| 25 Jun 2026 | Cloud settings sync (trial); OCR and picture description of what is at the mouse can open in a results window [JUN26] | Read |
| 2 Oct 2026 | Better heading movement on Facebook and Reddit; Fusion startup hang fixed [SEP26] | Read |
| 3 Nov 2026 | 2027 versions (JAWS 2027.2610.428, Fusion 2027.2610.63) [DL27] | Read |
| Jan 2027 | Companion's action features start outside the trial group, US first [TTT] [T1026] | Read (a plan) |

The maker said releases come about every eight weeks [NELU]. (Reported)

**2027 in detail** [INVA] [TTT] [DL27] (Read; INVA is a reseller retelling the maker's notes)

- JAWS: Companion (JAWS key + Space, then F1). It acts only when asked, asks before sensitive steps, and Esc stops it. The action part is a US trial that needs an account.
- JAWS: new messages in AI chats no longer move your place; H moves between replies. Terminal repeats less. MuseScore (sheet music) support. Research It removed.
- ZoomText and Fusion: "Best performance" or "Best text quality"; Caps Lock + D for protected windows, with fewer features while on; Photo Tracking, offline, with arrow keys between people and things (Fusion on laptop layout needs Caps Lock + Ctrl + Alt + T instead of Caps Lock + Ctrl + T, a sign that the two key sets collide); zoom level is now spoken when it changes.

## 2. Fusion

### What it adds over ZoomText alone

| Fusion adds | Detail | Sure |
|---|---|---|
| Full JAWS speech | Replaces ZoomText's small speech set [WCB] [WA-ZT] | Reported |
| Braille output | Through JAWS, incl. multi-line displays [V-FUS] [N26] | Read |
| Web keys and element lists | Headings, links, form fields, tables (section 3) [WPW] | Read |
| Say All, skim reading | On top of ZoomText's AppReader, which Fusion keeps [WORD] | Read |
| AI | Picture Smart, Page Explorer, AI Labeler, Companion [V-FUS] | Read |
| OCR | Image PDFs, windows, screen, control, camera or scanner [OCR] [MAR26] | Read |
| Scripts | Per-program behaviour [WIKI] [NCOMP] | Read / Reported |
| Extras seen only in Fusion | Screen Shade, links list in Tethered View, per-program quick keys, Navigation Quick Keys (see [zoomtext-features.md](../prototypes/zoomtext-features.md)); Face-in-View, a webcam check before calls [WORD] | Read |

The maximum zoom is given as 36x on the maker's page [V-FUS] and 60x by a US supplier and a reseller [APH] [NCOMP]. Not settled.

### How speech and magnification work together

| Question | What is known | Sure |
|---|---|---|
| Who magnifies and follows | ZoomText: the view follows mouse, text cursor and focus [G] (from earlier research) | Read earlier, not today |
| Who speaks | JAWS [WCB] [WA-ZT] | Reported |
| Does the view follow speech | Sellers say on-screen tracking is kept in step with speech and braille [CEC] [APH]. No rules given | Read (a one-line claim) |
| How many cursors | JAWS's several (below) plus ZoomText's drawn pointer and text cursor marks | Our reading |
| Highlight | Two separate things: ZoomText's focus, pointer and cursor marks (Caps Lock + F toggles focus marks [WORD]) and JAWS's highlight of the text it is reading [WA46792]. AppReader has its own | Read |
| Reading with the voice | In Fusion, AppReader's own reading rate setting is greyed out, so the rate comes from JAWS (seen in a search summary; I could not tell which page it came from) | UNVERIFIED |
| Conflicts | Both use Caps Lock as a key, so some commands differ in Fusion [INVA]. Running both costs more performance [T1126] [WCB]. Protected windows: JAWS can still speak them through accessibility data while the magnifier shows black and picture features fail [T1126] | Read |
| Who wins when focus speech, mouse and reading disagree | **Not found** | |

Settings of both are now under one menu, with magnification, speech and braille parts; mouse users have a toolbar and keyboard users menus [T1126] [DEC25]. A user writing in June 2026 says Fusion's screens cover the common settings only, and the rest is in the separate programs' settings [HONK]. (Read, one person)

## 3. JAWS, for someone who looks first and listens second

"Fit" is our view for a magnifier user. Size uses the comparison file's scale: S one small step, M one normal step, L several, XL a phase. Sizes are for us, and Our reading.

### 3.1 Announcements and typing

| Item | What JAWS does | Sure | Fit | Size |
|---|---|---|---|---|
| Verbosity levels | Beginner (default, most speech), Intermediate, Advanced; each level's message types and long or short wording can be edited [VERB] | Read | Yes: we have three levels already | S |
| Tutor messages | Spoken hints on how to use the focused control; can be switched off [WIZ] | Read | Off by default for us; an optional hint is enough | S |
| Access keys | A setting for whether shortcut letters are spoken [WIZ] | Read | Little | S |
| Form control order | Label, then type. A group's title once on entering [WPW] | Read | Same shape as ours | have |
| Web page load | Says title and counts of regions, headings, links; no longer reads the page unasked [DEC25] | Read | Good lesson: do not start reading unasked | S |
| Dialogs and window order | Usually title, dialog text, focused control. No JAWS source opened | UNVERIFIED | Yes | have |
| Typing echo | Cycled with JAWS key + 2 [K-ED]; Fusion offers characters, words, both, nothing on Caps Lock + Alt + K [WORD] | Reported / Read | have | have |
| Passwords | Users report JAWS says "star" for each typed character in a proper password field [MOZ] [WA13610]; old reports, and one of a badly built field being read aloud | Reported | No. Our silence rule is safer | skip |
| Capitals | Higher pitch by default; can instead be a word or a sound, separately for one capital and all capitals [CAP] | Read | Yes, clearly | S |
| Punctuation | None, Some, Most, All; temporary change in Quick Settings, permanent in Settings Center [PUNC] | Reported | Two levels would do | M |
| Keyboard help | A mode where keys are described instead of acting (JAWS key + 1) [K-ED] | Reported | Yes, good for learning | S |
| Pass a key through | JAWS key + 3 [K-ED] | Reported | Not needed while we take few keys | skip |

### 3.2 On-demand commands

From [WAK] unless said. (Read; key lists differ a little between sources)

| Item | Key | Fit | Size |
|---|---|---|---|
| Character; twice phonetic ("Alpha") | Numpad 5 | High: checking a letter | M with spelling |
| Word; twice spells it | JAWS + Numpad 5 | High | M |
| Line; twice spells it | JAWS + Up | High | S to M |
| Sentence | Alt + Numpad 5 | have | |
| From top to cursor, cursor to end | JAWS + Home, JAWS + Page Up | Medium | M |
| Say All; forward, back and speed while reading | JAWS + Down; arrows; Page Up and Down | High: we lack rate keys | S |
| Window title | JAWS + T [CDE] | have | |
| Colour, font of the text | JAWS + 5; JAWS + F | Low: the eyes can check size, colour helps a few | S |
| Skim reading (first line or sentence of each paragraph, or only matching text, then a summary) | Ctrl + JAWS + Down and variants | Low to medium | M |
| Text Analyzer: flags missing spaces, unmatched brackets, capital slips and font changes | [TA] | Low for us | L |
| Speech history: window with the last things said; clear, copy | layered H [BITS]; 50 or 500 entries, sources disagree [K-HIST] | **High**: what was it just saying, shown as large text | S to M |
| Speech off but read on request ("on demand") | layered S [BITS] | High: speech only when asked | S |

### 3.3 Cursors

| Cursor | What it is | Sure | Fit |
|---|---|---|---|
| PC cursor | Where the keyboard is: focus or text cursor [CUR] | Reported | have |
| JAWS cursor | Reviews anything on screen and moves the mouse pointer with it [CUR] | Reported | Our pointer echo covers the need |
| Virtual cursor | An invisible reading place in web pages, mail and PDF. Letters move instead of typing [CUR] [WPW] | Read | Low for a sighted-enough user; confusing |
| Touch, scan cursor | Review from the keyboard in modern apps [CUR] | Reported | Skip |

Users reported in 2025 and 2026 that the scan cursor stopped working in some programs, possibly linked to the move to newer Windows interfaces [AV]. (Reported; that page refused a full read)

Our reading: JAWS's hardest idea is that several places exist at once. A magnifier user can *see* one place. Keep one visible place and mark it.

### 3.4 Web

| Item | Detail | Sure | Fit | Size |
|---|---|---|---|---|
| Quick keys | H heading, 1 to 6 levels, T table, L list, I item, G graphic, R region, Q main text, F field, B button, E edit box, X check box, U and V links, N skip past links; Shift goes back [DEQ] [PSU] | Read | H and main text are useful; the set needs a virtual cursor | L to XL |
| Element lists | Dialog listing headings (JAWS + F6), links (F7), fields (F5); more for tables, buttons [PSU] [WAK] | Read | **Yes**: a big, filterable list is easy to magnify | L |
| Forms mode | Letters type in a field; JAWS switches by itself with a high and a low beep; Num Pad + leaves [WPW] [DEQ] | Read | Not needed without a virtual cursor | skip |
| Tables | Ctrl + Alt + arrows cell by cell, headers spoken; row or column from a key [WPW] [WAK] | Read | Medium: helps keep your place at high zoom | L |
| Smart Glance | Finds text styled to stand out and jumps to it [SG] | Reported | Low, eyes do this | skip |
| AI chats | Place stays while the reply grows [TTT] | Read | Watch | |

### 3.5 Office and mail

| Item | Detail | Sure |
|---|---|---|
| Word | Quick keys (H, P) that must be switched off again before typing [WORD] [WQK] | Read |
| Excel | Up to ten "monitor cells" read on a key; list with Ctrl + Shift + M [XL] | Reported |
| Outlook | Reads messages; suppliers advise turning the reading pane off in the new Outlook [OL] | Reported |
| Depth | Scripts per program for Microsoft 365, Teams, browsers, business programs, incl. remote desktops [V-JAWS] | Read |

Fit: high in the sense that mail and documents are daily work; size XL to match it. For us the cheap part is: read the focused mail or document from where the user points, and say row and column titles in a spreadsheet. (Our reading)

### 3.6 OCR and AI

| Item | Detail | Sure | Fit | Size |
|---|---|---|---|---|
| Convenient OCR | Layered O, then: window, screen, focused control, image file, PDF, camera or scanner; cancel [OCR] | Read | **Yes**: a way out when nothing speaks. Windows has a local OCR we could use (UNVERIFIED) | M to L |
| OCR or description at the mouse | Results in a window you can copy from [JUN26] | Read | Yes | M |
| Picture Smart | Sends a picture to an AI service and describes it; follow-up questions [PS] [T1126] | Reported / Read | Nice; costs money per use and sends screen contents away | skip for now |
| Page Explorer | AI summary of a page's layout and links, with keys to get there (JAWS + Shift + E) [R26] [K-PE] | Read / Reported | Little for a sighted-enough user | skip |
| AI Labeler | Takes a picture of an unlabelled control, asks an AI for a name [AIL]; maker claims over 90% [N26] | Reported / Read | Little: the user can see the button | skip |
| FSCompanion / Companion | Ask how to do something; Companion can change settings and act [T1026] | Read | A plain settings search gives most of it | skip |

A search summary says the maker's page [V-FUS] claims work is "25%" faster with the AI features. That is a sales claim, not a measurement. (Reported)

### 3.7 Sounds, keys and settings

| Item | Detail | Sure | Fit | Size |
|---|---|---|---|---|
| Speech and sound schemes | Replace words with sounds or another voice (headings, links, capitals, fonts); switch with JAWS + Alt + S [SCH] | Reported | A few short sounds (capital, busy, edge) would help; schemes are too much | S |
| Layered keys | JAWS + Space, then V volume, O OCR, P picture, S speech on demand, H history, J find a command, ? help, Z run with factory settings [BITS] [LAY] | Read | **Yes**: one chord, then plain letters, with spoken help. Our ADR 0014 and 0029 avoid taking plain keys, so it needs an ADR | M |
| Command search | Type what you want, run it [BITS] | Read | Yes, later | M |
| Keyboard Manager | Change any key, also per program and per keyboard layout [KM] | Reported | Changing keys: yes. Per program: no | L |
| Settings Center and Quick Settings | A full tree of everything, and a short searchable panel for the program in front; default and per-program files [QS] | Reported | A search box in settings is a good idea | M |
| Per-program settings, profiles | Loaded when the program comes to the front [QS] [SETUP] | Reported / Read | Later | L |
| Scripting | Own compiled language [WIKI] | Read | No (PRODUCT keeps it for later) | skip |
| Voices | Eloquence (fast, robotic) and Vocalizer [CEC] | Read | Fast clear voice choice matters; we use Windows voices | have in part |
| Setup wizard | Speed, punctuation, typing echo, sign-in, layout, verbosity [WIZ] | Read | A three-question first start | M |

### 3.8 System matters

| Item | Detail | Sure | Fit | Size |
|---|---|---|---|---|
| Braille | Core feature of JAWS and Fusion [V-JAWS] | Read | No | skip |
| Remote access | Citrix, VMware, Remote Desktop; licence-dependent [HOW] [V-JAWS] | Read | Not for a home user | skip |
| Sign-in screen | An option to start at the sign-in screen, set in the setup wizard [WIZ] | Read | **Yes**, but needs Windows registration as assistive technology; see comparison file, M73 | XL |
| Secure prompts (UAC) | An old user report of trouble with the prompt [UAC] | Reported, 2020 | Unknown | |
| Default mode | Start with factory settings, without losing yours, to find whether a setting is the problem [T-NOV] [DEF] | Read / Reported | **Yes**: cheap and very useful for a helper on the phone | S |
| Restart when stuck | Insert + F4 quits; users restart when it goes silent [F4] | Reported | A "restart Clearview" key | S |
| Keep speech alive when a program hangs | Not found | | Already our design (timeouts) | have |
| 40-minute mode | Free full use, 40 minutes per session [V-FUS] | Read | n/a | |

## 4. How it gets information from programs

| Route | What is public | Sure |
|---|---|---|
| UI Automation, MSAA, IAccessible2 | All three supported [AL] | Read (third party) |
| The web page's own structure | JAWS can read the page directly to get round browser or Windows faults, so a site can work in JAWS and not in NVDA [AL] | Read (third party) |
| Office object models | Used through scripts since long ago [WIKI] [AFB-O] | Read / Reported |
| Scripts | Proprietary compiled language; can combine the above [WIKI] | Read |
| Screen capture plus AI or OCR | AI Labeler, Picture Smart, OCR [AIL] [OCR] | Reported / Read |
| Code loaded into programs, video intercept, display drivers | Nothing opened states what JAWS does today. Fusion does install a "display adapter" for magnification [MAY26] | Display adapter Read; the rest UNVERIFIED |
| A classic and an enhanced MSAA mode | A setting users change when a program will not read [AV] | Reported |

We chose Windows interfaces only and no code inside other programs. That stays right: less reach, fewer crashes. (Our reading)

## 5. Price and licences

Editions: **Professional** (work, school), **Home** (personal use), **Home Annual** (cheap subscription for qualifying home users, US and Canada). Paid as a subscription of 1 to 3 years, or once ("perpetual") with a 2-year maintenance agreement; updates stop when that ends. Up to three computers per user [V-FUS] [HOW]. (Read)

| US price, late 2026 | JAWS | Fusion | Sure |
|---|---|---|---|
| Home Annual | $104.50 a year [P-J] | $187 a year [P-F] | Reported |
| Home subscription | $674 a year | from $919 | Reported |
| Home perpetual with maintenance | $1,572 | $2,309 | Reported |
| Professional perpetual with maintenance | $2,316.50 | not found | Reported |

The store itself refused reading (errors 429 and 403), so check these before quoting them. The maker's own pages show no prices [V-JAWS].

**What users and groups object to**

- Accounts: compulsory in the US from the 2026 version [R26]. The maker published an apology and explanation (title seen only) [APOL]. The US National Federation of the Blind wrote to Vispero about data, sign-in depending on a cloud service, and AI features kept from cheap licences [NFB]. (Reported)
- Web pages reading by themselves: changed after complaints [DEC25]. (Read)
- Fusion: price, constant speech, load on the PC [WCB]. (Read, one source)
- In a screen reader survey of July to August 2026 (1,780 answers, self-selected, mostly blind), JAWS was the main reader for 55%, and ZoomText or Fusion for 2.1% [WA11]. 18% of answers came from people with low vision. (Read) This says little about magnifier users.

## What this means for our program

### Copy (the idea only)

| Idea | Why | Size |
|---|---|---|
| Say the current word or line; press again to spell; again for "Alpha, Bravo" | A 10x user often doubts one letter (0 or O, rn or m) | M |
| Capitals by pitch or a short sound | Same reason | S |
| Speech history you can read in large text, and "say that again" | Speech is gone once said; eyes can check it | S to M |
| Speech on request only | For "mostly looks, sometimes listens" this may be the best default mode. Ask the tester | S |
| Rate up, down; back and forward while reading | Daily control | S |
| One chord then plain letters, with "?" for help | Fewer four-finger chords. Needs an ADR | M |
| Start with factory settings for one run | A helper can rule settings out | S |
| Element list of headings and links, big and filterable | The one web feature that helps eyes as much as ears | L |
| OCR of the window or a dragged box when nothing else can be read | A fallback we do not have | M to L |
| Never start reading unasked | Vispero had to change this | have |
| Speak the zoom level on change (2027) | Cheap and clear | S |

### Do better

| Where | How |
|---|---|
| One place, not four cursors | Keep one visible, marked place for keys, speech and view. State a written rule for who wins: mouse, caret, focus or reading (ADR 0049 already does part) |
| One product, not two joined | Fusion carries two key sets and two highlights. Ours can have one of each from the start |
| Quiet | Short announcements by default, no tutor text, no account prompts |
| Passwords | Keep total silence. "star star" still tells a room how long the password is |
| Privacy | Everything local. No account, no screen pictures sent away |
| Protected or failed capture | Say it ("This window cannot be shown") instead of a black box |
| Price | Free |

### Skip

| Skip | Why |
|---|---|
| Virtual cursor, forms mode, full quick keys | For people who cannot see the page. Large work, confusing with eyes on the screen. NVDA does it free |
| Braille, remote access, scripting | Not our users |
| AI summaries, labeler, agent | Need servers, money and screen data; the user can see the page |
| Sound schemes and voice profiles | Too much setting for little gain |
| Deep Office support | Too large now; measure what Windows interfaces already give first |

### Questions for the tester (she uses ZoomText, not Fusion)

1. Do you want speech all the time, or only when you ask?
2. Do you ever need a word spelled?
3. Do capital letters matter when you listen?
4. When something goes by too fast, would you like to see it written large?

## Corrections and additions to earlier research

- [zoomtext-features.md](../prototypes/zoomtext-features.md) says the AI Labeler is not tied to ZoomText in the 2026 announcement. The maker's Fusion page now lists AI Labeler and Page Explorer as Fusion features [V-FUS]. It is still a JAWS feature, not a ZoomText one.
- The same comparison does not mention the focus-sized "dynamic lens" announced for ZoomText for January 2027 [T1126]. SuperNova 25 is no longer the only one with that idea.
- The guide link in earlier files (`support.freedomscientific.com`) refused automated reading today. Claims resting on it were not re-checked here.

## Not found or not checked

- The official JAWS and Fusion What's New pages, manuals and keystroke list (refused).
- Fusion's tracking rules, what happens to the JAWS cursor in a magnified view, and any Fusion-only settings for keeping view and speech together.
- The exact words and order JAWS uses for windows, dialogs, controls and passwords.
- The default typing echo and punctuation levels.
- Whether JAWS today loads code into other programs or intercepts drawing.
- JAWS on the sign-in screen and UAC prompt in 2026 or 2027.
- Independent reviews of Fusion: no AccessWorld review found; Reddit not searched; AppleVis pages refused.
- Any measurement of CPU or memory use.
- Released status of the dynamic lens.
- Prices outside the US; prices are from search summaries only.
- Nothing was run, so nothing here is confirmed by use.

## Sources

The links sit behind the tags in the text. The mark next to each claim says how sure it is. In the raw file, "(search)" after a link means only a search summary of that page was seen.

[2S]: https://www.second-sense.org/?p=11182
[AFB-O]: https://afb.org/aw/1/4/16162 (search)
[AGE]: https://training.vispero.com/upcoming-changes-to-ai-features-in-jaws-and-fusion-age-verification-and-account-requirements/
[AIL]: https://lists.w3.org/Archives/Public/public-a11yedge/2025Dec/0000.html (search)
[AL]: https://assistivlabs.com/assistive-tech/screen-readers/jaws
[APH]: https://www.aph.org/product/fusion-suite/
[APOL]: https://blog.freedomscientific.com/vispero-accounts-an-explanation-an-apology-and-a-path-forward/ (search; page refused)
[AV]: https://applevis.com/comment/200301 (search)
[BITS]: https://bits-acb.org/bits-member-content/basics-with-bits-fs-companion-and-layered-keystrokes-for-april-11-2026/
[CAP]: https://sastltd.zohodesk.eu/portal/en/kb/articles/configure-jaws-to-play-sound-or-speak-a-word-to-indicate-uppercase-characters
[CDE]: https://srt.csb-cde.ca.gov/jaws/jaws-keyboard.html (search; page refused)
[CEC]: https://en.ceciaa.com/fusion.html
[CUR]: https://support.freedomscientific.com/teachers/lessons/4.2.1_PCCursor.htm (search)
[DEC25]: https://training.vispero.com/download-the-december-update-of-jaws-zoomtext-and-fusion-2026/
[DEF]: https://sastltd.zohodesk.eu/portal/en/kb/articles/run-jaws-default-mode-as-troubleshooting-step (search)
[DEQ]: https://dequeuniversity.com/screenreaders/jaws-keyboard-shortcuts
[DL27]: https://training.vispero.com/download-jaws-zoomtext-and-fusion-2027/
[F4]: https://mail-archive.com/jaws-users-list@jaws-users.com/msg107851.html (search)
[G]: https://support.freedomscientific.com/content/documents/manuals/ZoomText/ZoomText_User_Guide_English_US.pdf (earlier research; not opened today)
[HONK]: https://honkinggoose.blog/2026/06/06/so-i-figured-out-jaws-fusion/
[HOW]: https://vispero.com/assistive-technology-software/how-to-choose-the-right-jaws-fusion-or-zoomtext-software-edition-and-license/
[INVA]: https://inva.store/en/jaws-zoomtext-fusion-2027-whats-new
[JUN26]: https://training.vispero.com/download-the-june-update-of-jaws-zoomtext-and-fusion-2026/
[K-ED]: https://www.ssc.education.ed.ac.uk/courses/vi&multi/JAWS%20and%20Windows%20Summary%20Ho.doc (search)
[K-HIST]: https://support.freedomscientific.com/teachers/lessons/5.5.1_SpeechHistory.htm (search)
[K-PE]: https://www.sightandsound.co.uk/shop/products.php/?product=JAWS-Professional (search)
[KM]: https://support.freedomscientific.com/Content/Documents/Other/ScriptManual/02-0_TheKeyboardManager.htm (search)
[LAY]: https://sastltd.zohodesk.eu/portal/en/kb/articles/jaws-using-layered-keystrokes-to-access-features
[M25]: https://training.vispero.com/download-the-may-2025-update-of-fusion-suite-2025/
[MAR26]: https://training.vispero.com/download-the-march-update-of-jaws-zoomtext-and-fusion-2026/
[MAY26]: https://training.vispero.com/download-the-may-update-of-jaws-zoomtext-and-fusion-2026/
[MOZ]: https://bugzilla.mozilla.org/show_bug.cgi?id=1353554 (search)
[N26]: https://vispero.com/news/vispero-announces-version-2026-of-its-leading-accessibility-software/
[NCOMP]: https://nelowvision.com/comparing-fusion-vs-jaws-which-screen-access-tool-is-right-for-you/
[NEL]: https://blog.freedomscientific.com/fusion-suite-2025-is-here/ (search; page refused)
[NELU]: https://nelowvision.com/low-vision-software-updates-for-2025/
[NFB]: https://nfb.org/node/16387 (search; page refused)
[OCR]: https://sastltd.zohodesk.eu/portal/en/kb/articles/jaws-convenient-ocr-layered-hotkeys
[OL]: https://www.freedomscientific.com/?p=11726 (search)
[P-F]: https://store.freedomscientific.com/collections/fusion-suite (search; page refused)
[P-J]: https://store.vispero.com/collections/jaws (search; page refused)
[PS]: https://www.freedomscientific.com/training/jaws/new-and-improved-features/ (search)
[PSU]: https://accessibility.psu.edu/screenreaders/jawscommands
[PUNC]: https://sastltd.zohodesk.eu/portal/en/kb/articles/changing-jaws-punctuation-announcement (search)
[QS]: https://www.freedomscientific.com/SurfsUp/Temporary_Versus_Permanent.htm (search)
[R26]: https://training.vispero.com/whats-new-in-jaws-zoomtext-and-fusion-2026/
[SCH]: https://support.freedomscientific.com/SurfsUp/18-SpeechSoundsSchemes.htm (search)
[SEP26]: https://training.vispero.com/download-the-september-update-of-jaws-zoomtext-and-fusion-2026/
[SETUP]: https://training.vispero.com/set-up-zoomtext-and-fusion-to-work-the-way-you-do/
[SG]: https://nelowvision.com/software-updates-for-jaws-zoomtext-and-fusion-2023/ (search)
[T-NOV]: https://vispero.com/resources/vispero-connect-november-2026-jaws-power-tips-exploring-zoomtext-and-a-quick-trip-to-argentina/
[T1026]: https://training.vispero.com/wp-content/uploads/2026/10/VisperoConnect-october2026Transcript.htm
[T1126]: https://training.vispero.com/wp-content/uploads/2026/11/VisperoConnect-november2026Transcript.htm
[TA]: https://aph.org/access-academy-handouts/jaws-text-analyzer-resource (search; page not found)
[TTT]: https://toptechtidbits.com/jaws-zoomtext-fusion-2027-whats-new-and-how-to-get-current/
[UAC]: https://jfw.groups.io/g/main/topic/window_coming_up_alongside/72920458 (search)
[V-FUS]: https://vispero.com/fusion-accessibility-software
[V-JAWS]: https://vispero.com/jaws-screen-reader-software/
[VERB]: https://sastltd.zohodesk.eu/portal/en/kb/articles/jaws-reducing-speech-verbosity
[WA-ZT]: https://webaim.org/discussion/mail_message?id=38346 (search)
[WA11]: https://webaim.org/projects/screenreadersurvey11/
[WA13610]: https://www.webaim.org/discussion/mail_message?id=13610 (search)
[WA46792]: https://webaim.org/discussion/mail_message?id=46792
[WAK]: https://webaim.org/resources/shortcuts/jaws
[WCB]: https://wcblind.org/2024/08/built-in-versus-third-party-magnifiers-finding-the-program-that-works-best-for-you/
[WIKI]: https://en.wikipedia.org/wiki/JAWS_(screen_reader)
[WIZ]: https://sastltd.zohodesk.eu/portal/en/kb/articles/jaws-startup-wizard-screens
[WORD]: https://training.vispero.com/from-word-to-teams-using-zoomtext-and-fusion-across-your-workday/
[WPW]: https://www.webaim.org/articles/jaws
[WQK]: https://www.freelists.org/post/vicsireland/JAWS-navigation-Quick-Keys-in-word-JAWS-help (search)
[XL]: https://sastltd.zohodesk.eu/portal/en/kb/articles/jaws-hotkeys-for-microsoft-excel (search)
