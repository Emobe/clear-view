# What users hate about magnifiers and screen readers

Date: 2027-01-02. Made from web searches and page reads on that day by one researcher. No software was run.

## How to read this

| Mark | Meaning |
|---|---|
| Read | I opened the source and it says so |
| Reported | A search result's summary, or one person's word, or a page that would not open |
| UNVERIFIED | From memory, or I could not check it |
| Our reading | I worked it out from the sources or from our own notes |

- **Voice** = one person who says they had the problem. **Supplier** = the maker or a seller. A seller's help page proves that a problem exists, not how common it is.
- These are **voices found, not a share of users**. People write when something breaks. Never read a count here as "x% of users".
- Pages were read through a tool that summarises them. Quotes are as that tool (or the GitHub data) gave them.
- ZoomText, JAWS and Fusion are made by one company, Vispero (brand Freedom Scientific). SuperNova is made by Dolphin. NVDA is free, by NV Access.

## The short version

1. **A black or frozen screen is the worst failure, and it keeps coming back.** ZoomText (spring 2026, after Windows updates on older Intel graphics), Windows Magnifier (2026, several threads) and SuperNova (help articles) all have it. Causes are outside the magnifier's control, so it must notice and get out of the way.
2. **Windows and driver updates break magnifiers that worked yesterday.** It happened in 2024 (Windows 11 24H2) and again in 2026.
3. **Putting code inside other programs causes crashes.** Sellers of ZoomText and SuperNova trace freezes in Office, PowerShell and business software to it. We do not do this. Keep it that way.
4. **Heavy programs are slow programs.** ZoomText's own seller advises lowering a 4K screen to 1080p and switching smoothing off.
5. **The view jumping or freezing is what makes a magnifier unusable day to day.** NVDA's new magnifier has open reports of both.
6. **Speech that stops, or freezes the computer, is hated as much as a bad picture.** NVDA has reports of about 5 second freezes while typing.
7. **Accounts, licences and price cause real anger.** Since 2026 US users of ZoomText and JAWS must sign in to an account. Vispero itself wrote that the rollout felt abrupt and too personal.
8. **Updates that remove or break things are resented.** NVDA's 2026 move to 64-bit broke add-ons and some voices.
9. **Training is thin.** In one survey, about a third of people using a bought magnifier had no training at all.
10. **Found almost nothing first-hand from older home users at high zoom.** That is a gap in the evidence, not a sign that all is well.

## 1. Crashes, freezes and black screens

| Product, version | What happens | Cause | Date | Voices | Fixed now? |
|---|---|---|---|---|---|
| ZoomText and Fusion 2025 and 2026 (build 2603) | Black screen at start, or no response | Windows 11 25H2 or later on Intel graphics 11th generation or older. One seller names updates KB5079391, KB5079473, KB5086672 | Spring 2026 | Supplier: [maker][VPUB], [UK seller][BLK]. Read | Yes. April 2026 build switches method by itself; 2025 version fixed in May |
| ZoomText 2024 and older | Magnification stops after Windows 11 24H2 | Windows update | Late 2024 | Supplier: [seller][24H2], [maker, German][DE24]. Read | Yes, by updates |
| ZoomText 2026 | No response after sleep or hibernation; restart needed | Not given | Fixed Sept 2026 | Supplier [notes][DE26]. Read | Yes |
| ZoomText 2025 | Black screens after unlocking with several monitors; freeze when a camera was on the second screen | Not given | 2024 to 2025 | Supplier [notes][DE25]. Read | Yes |
| ZoomText, new Teams | Teams window is blank while ZoomText runs | Graphics acceleration in Teams | Page undated | Supplier [seller][TEAMS]. Read | Seller page says no fix for new Teams. The maker's 2024 notes list a fix for a black Teams window ([DE24]). Present state unknown |
| Windows Magnifier, Windows 11 | PC nearly freezes; pointer moves only every 3 to 4 seconds | Disputed: NVIDIA driver or Windows update | May to Dec 2026 | 4 users report it ([thread][TC]). Read | No confirmed cause or Microsoft reply. Rolling back the driver helped one |
| Windows Magnifier, lens view | Lens turns black overnight | Unknown | Jan 2026 | 1 user ([Q&A][BLACKL]). Read | Unknown |
| NVDA 2026.2 magnifier | Turns itself off and on three times, flashing the screen | Errors reading web content | Sept to Nov 2026 | 3 people on [#20860]. Read | Open. A developer names a seizure risk from the flashing |
| NVDA 2026.2 magnifier | View stops moving and zooming until switched off and on | An unhandled error stops its update timer (a contributor's analysis) | July to Nov 2026 | 2 on [#20488]. Read | Open |
| NVDA 2026.2 magnifier | Stops at the Windows permission box (UAC) and at lock and unlock | The box is a separate secure desktop | Aug to Nov 2026 | 5 on [#20636], 2 on [#20829]. Read | Closed Nov 2026. Which release has the fix was not checked |
| SuperNova | Black screen, lag or crash, error at start | Antivirus behaviour monitoring; graphics drivers; Windows 11 24H2 | Undated | Supplier help articles ([list][DKB]). Reported: the pages now redirect | Workarounds and updates |
| SuperNova 25.07 | Speech and magnification problems after UAC; crashes | Not given | Notes dated 10 Dec 2026 | Supplier [notes][DNOTES]. Read | Notes say fixed or "additional work" |

**What helps people get out.** ZoomText has an emergency exit key (Ctrl+Alt+Shift+Windows, then type ZTOUT). Its seller also tells users to start Narrator and change ZoomText's graphics setting with it ([BLK], Read). So a person with a black screen may need a second screen reader to fix the first program.

## 2. Slowness and heavy use of the computer

| Product | Complaint or evidence | Date | Voices | Fixed? |
|---|---|---|---|---|
| ZoomText | Seller advice for slowness: lower 4K to 1920x1080, change smoothing to "Legacy" because the default strains the graphics chip, avoid a second monitor on a USB dock, turn off Windows effects ([article][PERF]). Read | Undated | Supplier | These are workarounds |
| ZoomText | "ZoomText is a nightmare since version 8, slow, bad pointer size" ([discussion][NV19462]). Read | June 2026 | 1 user (says nothing about which recent version) | Unknown |
| ZoomText and Fusion | Up to 10 seconds of no contact after switching program, linked by the user to new Teams ([forum][AV1]). Reported: the forum refused to open | July 2024 | 1 user | Unknown |
| ZoomText 2024 and 2025 | Vendor fixed slowness in Outlook, Word, Teams, Edge, reading while "Live Text View" ran, and start-up ([2025][DE25], [2024][DE24]). Read | 2024 to 2025 | Supplier | Those items, yes |
| Windows Magnifier, 24H2 | Lens and docked views drop to about 2 to 5 pictures a second; full screen fine ([Q&A][LAG24]). Read | Jan 2025 | 1 author; page shows "Same question (10+)" | Unknown |
| NVDA (speech) | Freezes about 5 seconds when a typed key reaches a slow program ([#20654]). Read | Aug to Sept 2026 | 6 people in the thread | Open |
| NVDA (speech) | Hangs when a terminal gets much text ([#20902]). Read | Oct 2026 | 7 people in the thread | Open |
| NVDA with Windows Terminal | High memory and processor use that stays ([#20253]). Read | May 2026 | 4 people | Partly Windows Terminal's fault, per the thread |

No independent measurement of ZoomText's processor, graphics or memory use was found.

## 3. Blurry or rough text

| Product | Evidence | Voices |
|---|---|---|
| Windows Magnifier | A Q&A answer says text gets slightly blurry above 100% ([thread][BLUR]). Reported, old thread | Users in older threads |
| ZoomText | Its sharp-text feature (xFont) does not cover browsers; smoothing can drop while text scrolls. See section 1 of [the earlier comparison](../prototypes/zoomtext-comparison.md) | Supplier |

I found few fresh complaints about blur. Our earlier file counted "a few" for rough text in browsers. Nothing new changes that.

## 4. Following the place: jumps, losses, fighting the mouse

| Product | What happens | Date | Voices | State |
|---|---|---|---|---|
| NVDA magnifier, Firefox | While typing, the view jumps between the text cursor and the whole box. "It's impossible to visually follow the text being typed in Firefox edit fields" ([#20415]). Read | June to Aug 2026 | 3 in thread | Open, planned for 2027.1 |
| NVDA magnifier | End key: view goes to the wrong line ([#20427]). Read | July 2026 | 3 | Open |
| NVDA magnifier | Does not follow well in PowerPoint slideshow ([#20290]), VS Code ([#20821]) | 2026 | 1 each (title and list only) | Open |
| Windows Magnifier, Win 11 preview KB5127936 | Movement "jumps or teleports"; zoom snaps. Turning off "Zoom each display independently" helped ([Q&A][KB]). Read | Oct to Dec 2026 | 2 users | No Microsoft reply in the thread |
| Windows Magnifier, taskbar | Highlight appears before the pointer is there ([Q&A][ALIGN]). Read | May 2026, seen "for a couple of years" | 2 users, plus earlier ones | Unknown |
| ZoomText | The pointer moves by itself, because a setting sends it to a dialog's button or into view ([seller][MOVE]). Read | Undated | Supplier | Switch it off |
| All magnifiers | Losing your place at high zoom. In a study of 15 ZoomText users, those at 15x to 25x spent a long time searching; some did not recognise a target in front of them ([study, CHI 2018, ZoomText 11][CHI]). Read | 2018 | 15 participants | A limit of zoom itself |

## 5. Speech that talks too much, lags or goes silent

| Product | What happens | Date | Voices | State |
|---|---|---|---|---|
| NVDA 2026.1 | 32-bit SAPI5 voices would not load ([#20088]). Read | May 2026 | 8 in thread | Fixed in 2026.3 |
| NVDA 2026.1 | Older SAPI4 voices and some other voices failed ([#20302], [#20451]). Reported | 2026 | 1 or more each | #20451 closed; others not checked |
| NVDA 2026.1 to 2026.3 | Error box at start, works badly after ([#21089]). Read | Oct 2026 | 5 in thread | Open |
| JAWS 2026 | Table headers and counts no longer spoken with Tab ([#946]). The maker says the change was intended. Read | June 2026 | 1 user | Not changed back |
| JAWS 2026 | Reading position jumps to the top of a page after Esc ([#963]). Reported | 2026 | 1 user | Not checked |
| JAWS 2026 | Silent in some table commands ([notes][DEJ]). Read | Fixed Sept 2026 | Supplier | Yes |
| Office "Read Aloud" (not Narrator) | Stops after a minute or mid-sentence ([Q&A][RA1], [Q&A][RA2]). Reported | 2026 | Several | Not checked |
| Narrator | Enter and Space act as "activate", so mail was sent early ([Q&A][NARR]). Reported | 2026 | 1 user | Not checked |
| Narrator | Older complaint: weak in browsers, sometimes silent in deeper Windows screens ([article][BOIA], 2022). Read | 2022 | 1 trainer and unnamed users | Old. Do not treat as current |

"Too chatty" complaints: I did not find a fresh, countable set. UNVERIFIED as a 2026 problem.

## 6. Hotkeys that clash

| Evidence | Mark |
|---|---|
| A user complains that some Windows Magnifier shortcuts cannot be switched off ([NV19462]) | Read, 1 voice |
| NVDA magnifier zoom did not work with a Swiss German keyboard ([#20294], closed) | Read (title) |
| NVDA magnifier: keys with Alt close the open menu ([#20951], open) | Read (title) |
| NVDA magnifier: the zoom-in key also switched the magnifier on, which some did not want ([#20677], 6 voices, closed Nov 2026) | Read |
| On many European keyboards Ctrl+Alt is the AltGr key, used to type letters and signs. All our hotkeys start with Ctrl+Alt+Shift | Our reading; test on such layouts |

## 7. Trouble with particular programs

| Program | Problem | Source and mark |
|---|---|---|
| Office (ZoomText 2021 with Office 2016) | Word and Excel restart or crash | [seller][SASTTAG], Reported |
| Outlook | Seller advises switching off add-ins, including ZoomText's own, to stop freezes | [seller][OUTL], Reported |
| PowerShell, Command Prompt (ZoomText 2020, 2021) | Window closes by itself. Fix: stop ZoomText using an old accessibility interface for that program | [seller][PS], Read |
| Business software, for example Sage | Freezes or crashes because ZoomText patches the program's memory. Fix: hand-edit an XML file to exclude it | [seller][FREEZE], Read |
| Office 2021 32-bit, Office update 2609 (SuperNova 25) | Word, Outlook, Excel hang or crash at start. SuperNova's own module is named as the conflict for the 32-bit case | Dolphin help ([list][DKB]), Reported. 2609 case fixed in 25.05 |
| Browsers, video | Poor video playback; protected video shows as a black box (SuperNova) | Dolphin help, Reported. The black box comes from copy protection |
| Firefox (ZoomText 2023) | Crash in some web forms. Fixed Dec 2023 | [notes][DE24], Read |
| Teams | See section 1 | |
| Signal (ZoomText 2025) | Text cursor not followed, controls not spoken. Fixed Dec 2025 | [notes][DE26], Read |
| Outlook (ZoomText 2025) | Cursor mark jumps to line start. Fixed July 2025 | [notes][DE25], Read |
| Remote desktop, virtual machines | Slow panning (SuperNova). No picture or pointer in a Hyper-V machine. ZoomText and JAWS need a licence with remote access; not in the home edition | Dolphin help, Reported; [maker][REMOTE], Reported |
| PDF | 85.6% of screen reader users in a 2026 survey say PDFs are likely to be a problem. This is about files, not one product | [WebAIM 11][WA11], Read |
| Games, banking apps | Nothing found | |

## 8. Several monitors

- ZoomText fixed, in 2024: lost magnification, a frozen screen and a memory leak when a monitor was added or removed ([notes][DE24], Read).
- ZoomText fixed, in 2025 and 2026: black screens after unlock, and a failed exit when the pointer crossed screens ([DE25], [DE26], Read).
- Windows Magnifier's new per-screen zoom is the setting linked to the jerky movement above ([KB], Read).
- NVDA's magnifier kept the old screen size after a resolution change or rotation ([#21146], fixed Nov 2026, Read).
- Our main user has one monitor. A resolution change still matters there.

## 9. Updates that break things, and features removed

| What | Evidence |
|---|---|
| Windows 11 24H2 stopped magnification (ZoomText, SuperNova) and slowed Windows Magnifier's lens | [24H2], [DKB], [LAG24] |
| Windows updates in spring 2026 caused ZoomText black screens | [VPUB], [BLK] |
| A preview update in Oct 2026 made Windows Magnifier jerky | [KB] |
| NVDA 2026.1 went 64-bit: old add-ons stopped working until updated | [search summary][AVNV], Reported; NV Access had warned |
| JAWS 2026 removed table announcements on purpose | [#946], Read |
| Removed features in ZoomText 2027 | None found. Not the same as none |

## 10. Sign-in screen and permission boxes

- NVDA's magnifier broke at the permission box and lock screen (section 1). See the linked reports there.
- SuperNova 25.07 notes fix several things on the sign-in screen and after permission boxes ([DNOTES], Read).
- ZoomText needs a setting, "start at the logon prompt", to magnify there ([seller][SASTTAG], Reported).
- Our program cannot reach the permission box or sign-in screen today. UIAccess and signing are on hold.

## 11. Price

Prices as listed, seen 2027-01-02. Sellers differ and change. "VAT" is UK sales tax, 20%; blind or partially sighted buyers may not have to pay it (UNVERIFIED here).

| Product | UK | US | Mark |
|---|---|---|---|
| ZoomText Magnifier, home, kept licence with 2 years of updates | £870 incl. VAT | not found | Reported ([seller][SS], page refused) |
| ZoomText Magnifier/Reader, home, kept licence | £950 to £1,140 (sellers differ, VAT basis unclear) | $1,259 (from our earlier file) | Reported |
| ZoomText Magnifier, one year | £315 before VAT (£378 with) | not found | Reported ([RNIB shop][RNIB], [Vision Aid][VA]) |
| ZoomText Magnifier/Reader, one year | £410 | $545 (earlier file) | Reported |
| Fusion home | £1,680 | not found | Reported |
| JAWS home, one year, US residents | not sold | $104.50 | Reported (maker's store refused to open) |
| ZoomText home, one year, US | not sold | $93.50 (earlier file) | Reported |
| SuperNova Magnifier only, one user | £355 before tax, £420 on USB stick | $475 | Read ([Dolphin][DPRICE]); page is undated and another Dolphin page showed $545 |
| Windows Magnifier, Narrator, NVDA | free | free | Our reading |

- In WebAIM's July to Aug 2026 survey, cost was the main reason for 24.3% of NVDA users and 1.4% of JAWS users to use their screen reader ([WA11], Read). Mostly blind users; 18% reported low vision. It is not a magnifier survey.
- One UK price fact that surprises: a one-year ZoomText licence in the UK costs several times the US home price. Our reading of the table.

## 12. Licences, accounts and privacy

| Issue | Evidence | Mark |
|---|---|---|
| Since version 2026, US users of ZoomText, JAWS and Fusion must sign in to a Vispero account | [Second Sense, Nov 2025][SECSENSE] | Read |
| At first it asked for birth month and year. The writer objects: "Creating an account is NOT optional", and says the privacy policy allows sharing and selling data | [SECSENSE] | Read. The selling claim is that writer's reading of the policy |
| Vispero answered: less data asked, and it quotes feedback that the rollout felt "abrupt, confusing, or too personal" | [Vispero, Nov 2025][VACC] | Read. Best evidence that users complained |
| AI features in JAWS and Fusion now need an account with age 13 or over | [Vispero, May 2026][VAI] | Read |
| A kept licence has a limited number of installs (3 at one Australian seller); after that you must ask for a reset | [seller][QRLV] | Reported |
| Activation can be lost: "40 minute mode" (the program stops after 40 minutes), or "not authorized" after standby | [maker's help][ACT] | Reported |
| A lapsed update contract normally means buying again or subscribing. A 2026 year-end offer waived the fees | [Top Tech Tidbits][TTT] | Read |
| A user on the ZoomText licence rules, account and data: 4 or 5 objectors | [earlier file](../prototypes/zoomtext-comparison.md) section 7 | Not re-checked |
| AI picture description sends the picture to outside services. The maker says nothing is kept or used for training | [maker][PICS] | Reported. No fresh user complaint found |

I found **no** first-hand 2026 forum thread complaining about the account rule. The Vispero mailing lists would have it; groups.io refused automated reading.

## 13. Support

- Fixes often sit in seller help pages as hand edits: edit `DwmDll.ini` ([BLK]) or `ZoomTextConfig.xml` ([FREEZE]). These are hard or impossible for a person who needs 10x zoom and has a broken screen. (Our reading.)
- Several Microsoft Q&A threads have no Microsoft reply, only volunteers or an AI answer that the users say did not help ([KB], [ALIGN]). Read.
- Dolphin's old help links now redirect to its support front page. Seen 2027-01-02.
- No measured or reviewed data on phone support quality was found.

## 14. Learning, settings and older users

| Finding | Source | Mark |
|---|---|---|
| Of 315 employed people with low vision or blindness (2022), those using a bought magnifier: about 60% had formal training, about 35% none; 88.5% also taught themselves | [McDonnall and others, 2024][MCD] | Read |
| For built-in magnifiers, about 66% had no training | [MCD] | Read |
| People who lost sight later in life more often prefer hands-on training | [MCD] | Read |
| In ZoomText 11, changing a setting means a separate window and nested menus, which breaks the task. This is the paper authors' account; their own tool was being compared | [CHI] | Read |
| Their 15 participants (age 26 to 70) said they preferred the new tool because ZoomText "was very cumbersome" for multi-step web tasks | [CHI] | Read; lab study, 2018 |
| People did not know magnifiers on their own devices existed (11 people, 2016) | [search summary][SZP] | Reported |
| Windows Magnifier switching itself on, because Windows key and plus was pressed by accident, and people not knowing how to leave | [Q&A threads][ON] | Reported, mostly old Windows versions |

No study or forum thread was found about **older home users** and magnifier settings in 2024 to 2026.

## Mistakes our program must not make

"Weak spot n" means item n under "Weak spots read from the code" in [00-clearview-today.md](00-clearview-today.md).

| # | Do not | Evidence | Our weak spot it touches |
|---|---|---|---|
| 1 | Leave a black or frozen picture on screen. If no good picture arrives, take the overlay away, show the pointer, and say why in speech | Section 1 | **1 (capture fails)**, **2 (graphics device lost on the drawing side)**, 3 |
| 2 | Need a second program or a config file to recover. Keep one emergency key that always works and say it at first start | [BLK], [FREEZE] | 1, 2. We have Ctrl+Alt+Shift+Z; whether it works in every failure is not tested |
| 3 | Rely on one way of capturing or drawing. Notice failure and change by itself | ZoomText added automatic switching after 2026 ([VPUB]) | 1, 3 |
| 4 | Break after sleep, unlock, a permission box, a resolution change or a driver restart | [DE26], [#20636], [#21146] | 1, 2, 3; no run on record for sleep and wake (Our reading) |
| 5 | Flash the screen while recovering. Never retry in a fast loop that redraws | [#20860] seizure risk | 2, when recovery is built |
| 6 | Put code inside other programs | [FREEZE], [PS], [DKB] | None. We read through Windows' accessibility interfaces |
| 7 | Need a strong PC, or silently get slow on a 4K or old laptop | [PERF], [LAG24] | Redrawn text has only been measured on a strong graphics card (earlier file) |
| 8 | Let the view bounce between the text cursor and a whole box, or stop updating after one error | [#20415], [#20488] | Not in the list. Our focus following and caret following need the same test in Firefox and rich editors |
| 9 | Move the user's mouse without a clear switch | [MOVE] | None today |
| 10 | Freeze or go silent because another program is slow | [#20654], [#20902] | We have 500 ms limits and separate threads. Keep reads off the keyboard path |
| 11 | Change what is spoken in an update without an option to go back | [#946], NVDA 64-bit break | Keep spoken wording under tests; note changes in release notes |
| 12 | Make a saved setting fail after an update | Our reading, from the update complaints | **4 (settings file)** |
| 13 | Be hard to get running: not started, or off | Older users and training, section 14 | **5 (starts off, nothing starts it with Windows)** |
| 14 | Require an account, activation or network to magnify | [SECSENSE], [VACC], [ACT] | None. Keep it so |
| 15 | Take over keys people type with, or offer no way to change a clashing key | Section 6 | Hotkeys are fixed, not changeable |
| 16 | Keep magnification off at the sign-in screen and permission box without saying what to do | [#20636], [DNOTES] | UIAccess and signing on hold |

## What this means for our program

**Copy**

- An emergency exit key (ZoomText). Ours should stop the whole program and restore the cursor.
- Automatic change of capture method when the usual one fails (ZoomText since 2026).
- A "best performance" choice that really switches the heavy work off.
- Naming a stand-in for the sign-in screen (Windows Magnifier), until we can reach it.

**Do better**

- Say what went wrong, in speech and large text. The others mostly leave a black screen.
- Survive sleep, unlock, permission boxes, resolution changes and driver resets, and test each by hand before a release.
- Never need the user to edit a file.
- Free, no account, nothing sent anywhere. Say this plainly; it answers a real complaint.
- Short guided first start for someone who has never had training: how to zoom, how to leave, how to get help.

**Skip**

- Hooking or patching other programs, even for sharper Office text.
- Accounts, activation, subscriptions.
- AI picture descriptions for now: they bring account, age and privacy rules with them.

**For the main tester (10x, Windows 11, one monitor, ZoomText):** the most useful checks are sleep and wake, unlock, a permission box, Outlook or mail, and a week without a black screen. Ask whether ZoomText has ever gone black for them since spring 2026, and whether their PC has Intel graphics of 11th generation or older (our reading: that is the group hit).

## Corrections to earlier documents

- Added to section 7 of the comparison file (not a correction): the newest and best evidenced ZoomText failure is the **spring 2026 black screen**, confirmed by the maker. I did not re-rank that file's complaint counts.
- Section 8 gives SuperNova as £570 to £1,400. Dolphin's price page also lists a **magnifier-only licence at £355** before tax (Read).
- Section 8 gives ZoomText UK as "£1,070 or £410 a year, plus VAT". Magnifier without speech is cheaper (£870 incl. VAT, or £315 a year before VAT), and whether £1,070 includes VAT is unclear (Reported).
- The account rule: Vispero reduced what it asks (November 2025). A search summary of the June 2026 notes says new users get 30 days before signing in (Reported).

## Not found or not checked

- **Refused, so not used or used only as search summaries:** applevis.com (403), freedomscientific.com training and download pages (403), store.freedomscientific.com (403), sightandsound.co.uk and visionaid.co.uk (403), groups.io (402). lists.bcab.org.uk did not resolve.
- Reddit: not read.
- SuperNova user voices: none found; only Dolphin's own pages.
- Fusion: nothing separate beyond notes shared with ZoomText and JAWS.
- Narrator 2026 user complaints about lag or silence: none solid.
- JAWS crash or freeze complaints from users in 2026: none found.
- Games, banking apps, DRM with ZoomText: nothing.
- Any measurement of processor or memory use.
- Older home users at high zoom: no study or thread.
- Whether closed NVDA issues are in a released version.
- UK VAT relief rules; current US price list.

## Sources

[VPUB]: https://training.vispero.com/important-zoomtext-and-fusion-update-for-windows-11-users/
[BLK]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-black-screen-fix-for-zoomtext-2603-march-update
[24H2]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-loss-of-magnification-after-updating-to-windows-11-24h2
[TEAMS]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-causes-microsoft-teams-window-to-blank-or-turn-black
[FREEZE]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-freezing-in-third-party-applications
[PS]: https://sastltd.zohodesk.eu/portal/en/kb/articles/powershell-commands-crashes-windows-closes-with-zoomtext-running
[PERF]: https://sastltd.zohodesk.eu/portal/en/kb/articles/zoomtext-fusion-performance-considerations
[MOVE]: https://sastltd.zohodesk.eu/portal/en/kb/articles/unwanted-pointer-movement-when-using-zoomtext
[OUTL]: https://sastltd.zohodesk.eu/portal/en/kb/articles/microsoft-outlook-add-ins-purpose
[SASTTAG]: https://sastltd.zohodesk.eu/portal/en/kb/sight-and-sound-technology-limited/freedom-scientific-blv/zoomtext
[DE24]: https://www.freedomsci.de/news/new_zt2024.htm
[DE25]: https://www.freedomsci.de/news/new_zt2025.htm
[DE26]: https://www.freedomsci.de/news/new_zt2026.htm
[DEJ]: https://www.freedomsci.de/news/new_2026.htm
[VACC]: https://vispero.com/resources/account-registration-update/
[VAI]: https://training.vispero.com/upcoming-changes-to-ai-features-in-jaws-and-fusion-age-verification-and-account-requirements/
[SECSENSE]: https://www.second-sense.org/2025/11/important-news-for-jaws-fusion-zoomtext-users/
[TTT]: https://toptechtidbits.com/jaws-zoomtext-fusion-2027-whats-new-and-how-to-get-current/
[REMOTE]: https://www.freedomscientific.com/training/enterprise/using-jaws-zoomtext-and-fusion-with-remote-access-software/
[PICS]: https://www.freedomscientific.com/training/jaws/picture-smart-ai/
[ACT]: https://fsactivate.freedomscientific.com/activation/ilmtroubleshootingguide
[QRLV]: https://www.quantumrlv.com.au/pages/software-support-faqs
[SS]: https://www.sightandsound.co.uk/product/zoomtext-magnifier/
[RNIB]: https://shop.rnib.org.uk/products/jaws-pro-1-year-subscription-download
[VA]: https://www.visionaid.co.uk/zoomtext-magnifierreader-subscription
[DPRICE]: https://yourdolphin.com/product/pricing?pid=1
[DNOTES]: https://yourdolphin.com/product/version/major?id=4
[DKB]: https://support.yourdolphin.com/support/home
[TC]: https://techcommunity.microsoft.com/discussions/windows11/windows-11-magnifier-broken/4523473
[BLACKL]: https://learn.microsoft.com/en-us/answers/questions/5749778/how-to-fix-magnifier-screen-that-is-blacked-out
[KB]: https://learn.microsoft.com/en-us/answers/questions/6056764/kb5127936-build-26300-9818-breaks-smooth-magnifier
[ALIGN]: https://learn.microsoft.com/en-us/answers/questions/5904684/win-11-magnifier-mouse-cursor-alignment-issues
[LAG24]: https://learn.microsoft.com/en-us/answers/questions/0e9fe63d-c63e-4c97-ab77-db2859ccc0ad/laggy-magnifier-after-installng-24h2-update
[BLUR]: https://answers.microsoft.com/en-us/windows/forum/all/magnifier-problem-text-is-blurry-using-magnifier/b95a58c8-df83-4dec-9d94-ddc11f88b77d
[RA1]: https://learn.microsoft.com/en-us/answers/questions/6003877/read-aloud-function-not-working-properly-using-out
[RA2]: https://learn.microsoft.com/en-us/answers/questions/5690973/my-read-aloud-works-for-a-minute-then-stops
[NARR]: https://learn.microsoft.com/en-us/answers/questions/5867612/how-to-get-narrator-to-stop-closing-apps-and-scann
[ON]: https://learn.microsoft.com/en-us/answers/questions/2428405/magnify-keeps-turning-itself-on
[BOIA]: https://www.boia.org/blog/why-do-screen-reader-users-avoid-microsoft-narrator
[AV1]: https://www.applevis.com/forum/assistive-technology/windows-fusionzoomtext-delays-when-switching-between-apps
[AVNV]: https://www.applevis.com/forum/windows/caution-be-careful-latest-nvda-update-ver-20261
[NV19462]: https://github.com/nvaccess/nvda/discussions/19462
[#20088]: https://github.com/nvaccess/nvda/issues/20088
[#20253]: https://github.com/nvaccess/nvda/issues/20253
[#20290]: https://github.com/nvaccess/nvda/issues/20290
[#20294]: https://github.com/nvaccess/nvda/issues/20294
[#20302]: https://github.com/nvaccess/nvda/issues/20302
[#20415]: https://github.com/nvaccess/nvda/issues/20415
[#20427]: https://github.com/nvaccess/nvda/issues/20427
[#20451]: https://github.com/nvaccess/nvda/issues/20451
[#20488]: https://github.com/nvaccess/nvda/issues/20488
[#20636]: https://github.com/nvaccess/nvda/issues/20636
[#20654]: https://github.com/nvaccess/nvda/issues/20654
[#20677]: https://github.com/nvaccess/nvda/issues/20677
[#20821]: https://github.com/nvaccess/nvda/issues/20821
[#20829]: https://github.com/nvaccess/nvda/issues/20829
[#20860]: https://github.com/nvaccess/nvda/issues/20860
[#20902]: https://github.com/nvaccess/nvda/issues/20902
[#20951]: https://github.com/nvaccess/nvda/issues/20951
[#21089]: https://github.com/nvaccess/nvda/issues/21089
[#21146]: https://github.com/nvaccess/nvda/issues/21146
[#946]: https://github.com/FreedomScientific/standards-support/issues/946
[#963]: https://github.com/FreedomScientific/standards-support/issues/963
[CHI]: https://oscarlab.github.io/papers/chi18-billah.pdf
[MCD]: https://pmc.ncbi.nlm.nih.gov/articles/PMC11404533/
[SZP]: https://cris.iucc.ac.il/en/publications/how-people-with-low-vision-access-computing-devices-understanding/
[WA11]: https://webaim.org/projects/screenreadersurvey11/
