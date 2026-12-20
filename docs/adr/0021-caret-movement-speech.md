# 0021: What moving the caret speaks

Status: Proposed
Date: 2026-12-20

## Context

Roadmap 10.4: "Decide with you what moving the caret speaks (arrows, Home, End, Ctrl+arrows: character, word or line). Implement it." It is the last build item of speech stage 2 (PRODUCT.md "Speech (v1.1)": "characters and words as you type, and what moving the caret speaks"). ADR 0020 left it here: "`Navigation`: arrows, Home, End, Page Up, Page Down (10.4 decides what they speak)". Two things need deciding: what each key speaks (yours to choose; the Decision's table is a recommendation), and how the text at the caret is read, because nothing in the app reads text today. The first is the part the roadmap leaves to you. The second is why this needs an ADR: it adds a new read of other apps' text, it changes where 0020's gate lets navigation keys through, and it adds a `CoreEvent` variant.

8.3 (how the tester uses ZoomText's speech) is on hold, so the defaults below are placeholders.

### Rules this must keep (ROADMAP "Rules for speech steps", PRODUCT.md)

- With speech switched off, the magnifier behaves exactly as before.
- Password fields are never spoken: no characters, no words, no length. "Can't tell" counts as a password field.
- No UI Automation or MSAA call runs on the render thread. A hung app must not freeze the magnifier or stop speech from being silenced.
- The text that gets spoken is pure logic in cv-core with unit tests.
- Only cv-platform-win and cv-tts depend on `windows`.

### What the code does today

- **Keys.** The hotkey thread's raw input classifies every key down (crates/cv-platform-win/src/keys.rs `classify`). The eight keys Left, Right, Up, Down, Home, End, Page Up and Page Down, alone or with Shift, are `StrokeKey::Navigation`, with no record of which key it was. With Ctrl (and no right Alt), with left Alt, or with the Windows key they are `Shortcut`, so Ctrl+Left today is a `Break`. Strokes leave the hotkey thread only while app's `typing_wanted` is true, which is `AppState::typing_echo_on()` = `tts_enabled && tts_typing_echo != Off` (crates/cv-core/src/lib.rs:209). Every forwarded key down is translated with `ToUnicodeEx`.
- **The gate** (cv-core `typing::TypingGate`, on the focus thread, ADR 0020). Every stroke other than `Char`, `Dead`, `Backspace` and `Delete` opens a barrier (`StrokeKey::is_barrier`). Each later stroke waits until a reading started after a focus WinEvent stamped at or after the barrier key, or until `BARRIER` (500 ms) has passed and a forced read has answered (typing.rs `poll`, rule 3). A Navigation stroke is published as `TypedKey::Navigation`. Today its only effect is to clear the current word (10.3). So with the gate as built, the second of two quick Down presses is held for at least 500 ms plus one read.
- **Speech.** ADR 0013's kind table already has `Kind::Caret` as a foreground kind (crates/cv-core/src/speech.rs:36, "Caret moves (10.4)"), so a new caret utterance cuts off the one before it. 10.2a's `wording` table names characters ("space", "full stop").
- **The caret thread** (ADR 0008) reads only the caret rectangle. In Notepad and Chromium msaa answers, so no UIA call is made at all. In UIA-only apps it reads `TextPattern2.GetCaretRange`, else `TextPattern.GetSelection()[0]` (crates/cv-platform-win/src/caret/read.rs:223), only for the rectangle. It publishes `CaretMoved` and `CaretLost` and runs whether or not speech is on.
- **The focus thread** (ADR 0015) makes one cached UIA read of the focused element per focus change (`GetFocusedElementBuildCache`, with `IsPassword` in the cache, focus/read.rs:208), plus MSAA, merged by `focus::merge`. It never reads values from the Text pattern (ADR 0015). It reads only while `tts_enabled` is true, with UIA timeouts at 500 ms and a hung window marked until the foreground changes.

### What has been measured

- **4.2** (docs/prototypes/caret-sources.md): the caret probe's uia source (`GetCaretRange` or `GetSelection` on the focused element) answered in Notepad, Brave, Edge and Windows Terminal. So those controls have a Text pattern. In the Explorer XAML boxes `GetCaretRange` returned an active range with no rectangle; whether `GetText` works there was not tried. Notepad's elevation in 4.2 was not recorded.
- **9.2** (docs/prototypes/focus-sources.md): in your elevated Notepad, the text area (class `RichEditD2DPT`) is UIA `Pane` with "no Value or Text pattern", and MSAA `client`. The elevated Save As dialog gave UIA `Pane` for every control. Both fit UIA reaching an elevated process only through its basic window proxy, not the app's own provider. That is an inference, not measured. The two runs disagree about Notepad, and elevation is the likely difference.
- **10.3 run** (STATUS Finding 43): in a non-elevated Notepad the text area announces "Text editor", so UIA gives more there than in the elevated one.
- **Finding 41**: raw input does not reach clear-view while an elevated window has the foreground. No keys means no typing echo there, and no navigation keys either. Your decision (2026-12-20): echo works in non-elevated apps only until 6.3 (UIAccess).
- Not measured anywhere: `GetText` at the caret by character, word and line in any app; Word; whether a web page's document (not an edit box) reports an active caret; how long a caret text read takes; whether the app has moved the caret by the time a stroke passes `HOLD` (100 ms).

### External facts

- **ExpandToEnclosingUnit.** "Calling IUIAutomationTextRange::ExpandToEnclosingUnit on a degenerate range at a text unit boundary with a text range of the same type, expands the degenerate range to the following text unit." Otherwise the start moves back to a unit boundary and the end forward. An unsupported unit falls back to the next larger supported one. Units from smallest: Character, Format, Word, Line, Paragraph, Page, Document. It "respects both visible and hidden text" ([IUIAutomationTextRange::ExpandToEnclosingUnit](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-expandtoenclosingunit); [UI Automation text units](https://msdn.microsoft.com/library/ff384860(v=vs.85).aspx)). So a degenerate caret range expanded by Character, Word or Line gives the unit that starts at or contains the caret, which is what screen readers speak after a move.
- **GetCaretRange** returns a degenerate range at the caret, and `isActive` says whether the control has keyboard focus ([GetCaretRange](https://learn.microsoft.com/en-us/windows/desktop/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextpattern2-getcaretrange); already cited in ADR 0008).
- **Text pattern cost.** The Text pattern "relies on cross-process calls for most of its functionality" and has no caching; one `GetText(-1)` is one cross-process call, while `GetText(1)` per character is one each ([UI Automation TextPattern overview](https://learn.microsoft.com/en-gb/dotnet/framework/ui-automation/ui-automation-textpattern-overview)). A read is then about five calls (focused element, pattern, caret range, expand, text), so a few milliseconds if the app answers. That is an estimate, not measured.
- **Elevation.** "An application that doesn't have UIAccess in the manifest starts with medium IL and cannot access elevated ('medium+' IL) process UI" ([UI Automation security overview](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-securityoverview); cited in ADR 0008). 9.2 found names and roles readable in your admin Notepad anyway, but no Text pattern.
- **IsPassword**: a Boolean, true when "the content is protected" ([AutomationElement.IsPasswordProperty](https://learn.microsoft.com/en-us/dotnet/api/system.windows.automation.automationelement.ispasswordproperty)). It can be put in the same cache request as the element, as focus/read.rs already does.
- **What other readers do** (from ADR 0020's sources, not checked again here): ZoomText's key echo has a "navigation keys" group, and its text reading table speaks the character, word or line by key. NVDA speaks the character after a Left or Right move, the word after Ctrl+Left or Ctrl+Right, and the line after Up or Down.

## Options

### A. Where the text at the caret comes from, and which thread reads it

1. **The focus thread reads the caret's unit through the UIA Text pattern when a navigation stroke passes the gate.** One cached read of the focused element (`IsPassword`, control type, read-only state and process id in the cache request), then `TextPattern2.GetCaretRange` (else `TextPattern.GetSelection()[0]`), `ExpandToEnclosingUnit` by the key's unit, and one `GetText` with a cap. Costs: the focus thread gains a second kind of read (about five cross-process calls per spoken move) and a short request path from the gate to the read. Reads follow keys only, so a caret moved by the mouse speaks nothing. No speech in elevated windows (no keys, Finding 41; probably no Text pattern either, 9.2). Notepad depends on its non-elevated text area having a Text pattern, which 4.2 suggests and 10.4a must confirm. Gains: the gate already knows the key, the password state, the no-echo list and our own foreground. The focus thread already owns a `CUIAutomation8` with 500 ms timeouts and the hung rule. Nothing runs with speech off. No new thread, no UIA event handler, no new dependency.
2. **The caret thread reads the text on each `CaretMoved` and guesses the unit** by comparing the new caret with the last one (same line, next line, word). Costs: the caret thread is the magnifier's and runs with speech off, so it would need its own "wanted" switch. It has no password state, so it would need the gate's answers, or its own copy of the rule. In Notepad and Chromium it would make new UIA calls on every caret move, typing included, so typing would need suppressing. Clicks and scrolling would speak. Guessing the unit from positions is new logic with edge cases (wrapped lines, Home on a line that starts with spaces). Gains: no keys needed, but elevated windows have no Text pattern anyway (9.2), so this gains nothing where keys are missing.
3. **A new text thread in cv-platform-win** for every text read (10.4 now, then 11 and 12). Costs: a third UIA client thread, a request channel from the focus thread's gate, and the password state copied across. It also decides 12.1's question (where continuous reading runs) before 12.1 has been asked. Gains: a long read (Phase 12) can never delay a focus announcement. Nothing in 10.4 is long.
4. **Win32 messages or MSAA instead of UIA** (`WM_GETTEXT` and the `EM_` messages for edit controls, or MSAA's name, which holds the start of Notepad's text). Costs: only classic edit controls. Chromium, XAML and Word don't answer, and `RichEditD2DPT` is not a classic edit. Messages to another process need their buffers marshalled. Behaviour across integrity levels is unmeasured. Gains: possibly elevated Notepad, but there are no keys there anyway (Finding 41). Kept as a fallback only if 10.4a finds a v1 app whose editable text UIA can't read.

### B. What each key speaks (yours to choose)

a. **By key, as NVDA and JAWS do:** a character for Left, Right, Home and End; a word for Ctrl+Left and Ctrl+Right; a line for Up, Down, Page Up, Page Down, Ctrl+Up, Ctrl+Down, Ctrl+Home and Ctrl+End. Costs: three units to read and test. Gains: what the tester will expect from any reader.
b. **Always the line.** One unit and the least code. Costs: Left and Right repeat the whole line on every press, which makes moving within a word useless by ear.
c. **As a, plus selection:** Shift and Ctrl+Shift variants speak what was selected or unselected. Costs: needs the selection before and after the key (a range kept between reads and compared), and wording for "selected" and "unselected". As a first version this is the most code and the most new behaviour. Without it, a Shift variant speaking the unit at the new caret would be wrong: after Shift+Right the selected character is before the caret, not after.

### C. Where navigation speech is switched on

i. **Its own saved setting**, `tts_caret_echo: bool`, with a panel checkbox. Navigation strokes are forwarded while `tts_enabled && tts_caret_echo`, and characters only while typing echo is on. Costs: one more setting and one more checkbox. Gains: caret speech with typing echo Off, which is a common screen-reader setup, and no character is translated when only caret speech is wanted.
ii. **Part of the typing echo mode** (every mode other than Off speaks moves). Costs: no caret speech without typing echo, and no way to turn caret speech off while keeping echo. Gains: no new setting.

### D. Navigation keys and 0020's barrier

x. **Keep the barrier.** Costs: every navigation key after the first waits at least `BARRIER` (500 ms) plus a forced read, so holding Down speaks at most about twice a second, each time the line where the caret is at read time. That is too slow to scan lines by ear.
y. **A navigation stroke is not held by a barrier that a navigation stroke opened**, because its caret read checks the password flag of the element it reads, in the same call. Barriers opened by Tab, Enter, Escape and shortcuts still hold everything after them. Characters after a navigation key still wait as now (unchanged from 10.3). Costs: one rule in the gate and a second password check on the read. Gains: each move speaks about `HOLD` after its key.

## Decision

Recommendation: **A1 (the focus thread reads through the UIA Text pattern on a passed navigation stroke), Ba (by key, without selection), Ci (its own setting, on by default), Dy (navigation after navigation skips the barrier)**, preceded by a probe (10.4a) with a stop condition.

It extends ADR 0020. It supersedes only these parts of 0020: `TypedKey::Navigation` now carries the key and its Ctrl and Shift state; Ctrl, Shift and Ctrl+Shift with the eight navigation keys are `Navigation`, not `Shortcut` (left Alt and the Windows key still make `Shortcut`); rule 3 (the barrier) no longer holds a navigation stroke behind a barrier that a navigation stroke opened; and "wanted" becomes two flags (characters, navigation). Everything else in 0020 stands: the hold, the drop rule, the forced read, `READING_MAX`, the no-echo list, our own foreground, the `Break` after a dropped run, and the 64 cap. It extends ADR 0015: the focus thread gains a caret text read. 0015's rule that focus values never come from the Text pattern still holds for `FocusChanged`. It extends ADR 0004 (one new `CoreEvent` variant) and uses ADR 0013's `Kind::Caret` unchanged. Changing 0020's Status line is yours.

Why: the keys already pass through the gate, which already holds the password state, so the read happens exactly where the rule is enforced. No new thread, handler or dependency is needed, and nothing runs with speech off. Elevated windows can't be helped by any option until 6.3 (no keys, and probably no Text pattern), which matches your typing echo decision.

### What each key speaks (recommendation; the table is yours to change at review)

| Key (no Alt, no Windows key) | Unit | Spoken |
|---|---|---|
| Left, Right, Home, End | character | The character after the caret, named as in typing echo ("space", "full stop"); a line break or the end of the text says "blank" |
| Ctrl+Left, Ctrl+Right | word | The word that starts at the caret, trailing spaces trimmed; if that leaves nothing, the character rule |
| Up, Down, Page Up, Page Down, Ctrl+Up, Ctrl+Down, Ctrl+Home, Ctrl+End | line | The line the caret is on; an empty or all-space line says "blank"; cut at `CARET_LINE_MAX` (300 characters) |
| Shift or Ctrl+Shift with any of the above | none | Nothing. Selection speech is not in 10.4; it gets its own item if the tester asks (option Bc) |

- The unit table is a pure cv-core function from the key to an optional unit, with a test per row. The wording (names, "blank", trimming, the cap) is pure cv-core with tests.
- Word, Line and Character are UIA's units through `ExpandToEnclosingUnit`, so "word" and "line" mean what the app says they mean (a wrapped line is a visual line). An app that doesn't support a unit falls back to the next larger one (UIA's rule), and that is accepted.
- Speech is `Kind::Caret`, foreground: each move cuts off the last, and a Ctrl tap silences as for any speech.
- Typing echo is unchanged. A navigation stroke still clears the current word (10.3).

### Keys (cv-platform-win hotkey thread)

- `classify` returns `Navigation(NavKey { key, ctrl, shift })` for the eight keys with any mix of Ctrl and Shift and no other modifier. `key` is one of `Left`, `Right`, `Up`, `Down`, `Home`, `End`, `PageUp`, `PageDown`. Left Alt, right Alt without Ctrl, the Windows key, and AltGr (left Ctrl plus right Alt) with a navigation key stay `Shortcut`. The numpad's navigation keys with Num Lock off arrive as the same virtual keys and count. With Num Lock on they type digits, as today.
- Two flags replace `typing_wanted`: `chars_wanted` (`AppState::typing_echo_on()`, as now) and `nav_wanted` (`tts_enabled && (tts_caret_echo || tts_typing_echo != Off)`; typing echo still needs navigation keys to clear words). A key down is forwarded only if its kind is wanted, and `ToUnicodeEx` runs only when `chars_wanted` is true. With only caret speech on, no character is ever translated.

### The gate and the read (focus thread, cv-core `TypingGate`)

- **Barrier (option y).** A barrier records whether a navigation stroke opened it. A navigation stroke is not held by such a barrier. It is held, as now, by a barrier from any other key, and strokes stay in order: a navigation stroke behind a held character waits for it. Every other rule applies unchanged (hold, drop on a later-stamped WinEvent, a fresh reading, password `No`, the no-echo list, our own foreground).
- **The read request.** When the gate releases a navigation stroke whose unit is not `None`, `GateStep` also carries a caret read request (the stroke's time, app and unit). If several are released in one poll, only the last is read: a read gives the caret where it is now, so earlier ones would speak the same place. The request is made only while `tts_caret_echo` is on, so with only typing echo on the stroke still clears the word and nothing is read.
- **The read** (cv-platform-win `focus/caret_text.rs`, new): `GetFocusedElementBuildCache` with `IsPassword`, `ControlType`, `ProcessId`, `ValueIsReadOnly` and the Text pattern's availability in the request. Then `TextPattern2.GetCaretRange` (else the first `TextPattern.GetSelection` range), a clone of the range collapsed to its start, `ExpandToEnclosingUnit`, and one `GetText` with a cap (`CARET_LINE_MAX` plus one, so a cut can be told). It speaks only if all of these hold:
  1. The element says `IsPassword` false in that same cached read. An unreadable flag counts as `CantTell` and speaks nothing.
  2. The element is editable text: control type `Edit`, or `Document` that is not read-only. A read-only document (a web page, a PDF) speaks nothing here, because reading documents is Phase 12. 10.4a measures which property tells a Chromium page apart from an edit box and from a `contenteditable`. If neither `ValueIsReadOnly` nor `isActive` does, the step uses what 10.4a found and says so in the PR.
  3. Its process is the app the gate released the stroke for. Otherwise focus moved, and focus echo speaks instead.
  4. Where `TextPattern2` answers, `isActive` is true.
- **What is published.** `CoreEvent::CaretText { at, app, unit, text }`, with `at` the stroke's time, `unit` one of `Character`, `Word` or `Line`, and `text` as read, capped. `describe` gives the unit, never the text. `Debug` leaves the text out, the `[focus]` log line gives the unit, the outcome and the ms (`CV_FOCUS_LOG=1`), and no line ever carries the text. The `Tracker` gets an arm that ignores it, with a test. Names may change in the step, the content may not.
- **Timeouts.** The read uses the focus thread's UIA object with its 500 ms timeouts. A timeout marks the window hung, as a focus read does, and speaks nothing. A read that fails any other way speaks nothing and logs the outcome.
- **Timing.** The read starts once the stroke has passed `HOLD` (100 ms), which is assumed long enough for the app to have moved its caret. 10.4a records whether it is. If it isn't, the step may wait for the caret thread's next `CaretMoved` or tune a delay, and says so in the PR.

### What gets spoken (cv-core, pure)

`speech::utterances_for` turns `CaretText` into one `Kind::Caret` utterance by the table above, only while `tts_caret_echo` is on. Nothing else in the speech thread changes.

### Settings

- `AppState::tts_caret_echo: bool`, saved, default **true** (a placeholder until 8.3). Speech itself is off by default, so this applies only once the user turns speech on. A panel checkbox "Speak caret moves" goes next to the Typing echo selector, with hover text that says it doesn't work in elevated windows. An old settings file without the field loads with the default.
- No hotkey. ADR 0014 reserved none for caret speech, and one can be added later from 0014's scheme.

### Speech off

- `--no-default-features`: no raw input, no focus thread, nothing changes.
- `tts` on and speech off: `nav_wanted` and `chars_wanted` are false, so nothing is forwarded or read. The magnifier and the caret thread are untouched in every case.

### Roadmap

10.4 is split (pending this ADR):

- **10.4a** Probe, dev only: `caret_probe` gains a text line per read, printed only when the element says `IsPassword` false. It shows the character, word and line at the caret (each capped), the control type, `ValueIsReadOnly`, `isActive`, the method that answered, and the ms for the text part. (you) Run it in a non-elevated Notepad, your admin Notepad, Brave's address bar, a Brave page's text box, a Brave page with no edit box focused, Explorer's address bar (XAML), Settings search, Word if installed, and a Brave password field (expected: no text line). Results go in STATUS and docs/prototypes/caret-sources.md. **Stop condition:** if the non-elevated Notepad gives no text by any unit, or no property tells a read-only page from an edit box, stop and raise this ADR again.
- **10.4b** cv-core: `NavKey` in `TypedKey::Navigation`; the unit table; the barrier rule (a navigation stroke is not held by a navigation barrier); `GateStep`'s caret read request (only the last per poll); `CoreEvent::CaretText`, `describe`, the `Tracker` arm; wording (names, "blank", word trimming, `CARET_LINE_MAX`); `tts_caret_echo` with its default and persistence; `utterances_for`. Unit tests for every row of the table, Down held (each release asks for a read, not held 500 ms), Tab then Down (still held), a navigation key behind a held character, and a password or `CantTell` reading (no request). No Windows code.
- **10.4c** cv-platform-win and app: `classify` with `NavKey` (Ctrl and Shift kept; Alt, the Windows key and AltGr still shortcuts), `chars_wanted` and `nav_wanted`, the caret text read with its four conditions, the `[focus]` line, the panel checkbox. Verify: in a non-elevated Notepad, Left and Right speak characters (space, a full stop, "blank" at a line end), Ctrl+Left and Ctrl+Right speak words, Up, Down, Page Up and Page Down speak lines (an empty line says "blank"), Home and End speak characters; holding Down speaks each line without half-second gaps; Shift+arrows say nothing; Brave's address bar and a page's text box behave the same; arrows on a Brave page with no edit box say nothing; arrows in Explorer's file list and in a list box say only the focus echo; a Brave password field says nothing; Terminal says nothing (the no-echo list); your admin Notepad says nothing (Finding 41); the checkbox off with typing echo on: no caret speech, and words still clear on arrows; typing echo Off with the checkbox on: caret speech works and no character is spoken; a Ctrl tap silences a long line; speech off and `--no-default-features` as before.

## Consequences

- Easier: caret moves speak in every non-elevated app where UIA gives editable text, through rules that are pure and tested in cv-core. The password check happens twice (the gate's merged reading and the read's own element), so a field must look non-password to both before anything is spoken. Holding an arrow key speaks at key speed. With only caret speech on, no character is ever translated.
- Harder: the focus thread does about five more cross-process calls per spoken move, so a slow app delays the next focus announcement by up to one read (500 ms at worst, then the window counts as hung). The gate gains one rule and a request, and 0020's `TypedKey` changes shape, so 10.3's tests that build `Navigation` change.
- Not covered: elevated windows (Finding 41; 6.3 or 13.2); caret moves by mouse click or by the app itself; selection speech (option Bc, an item if asked for); read-only documents and web pages (Phase 12); apps whose editable text has no Text pattern (option A4, only if 10.4a finds one in a v1 app).
- Unknown until 10.4a: whether non-elevated Notepad's `RichEditD2DPT` has a Text pattern that gives text by unit (4.2's caret answer suggests yes); what tells a Chromium page apart from an edit box; whether the caret has moved by `HOLD`; read times; Word.
- Revisit: when 8.3 is raised (the default, the table); after 10.5 feedback (the table, selection speech, "blank", the line cap); at 12.1, which decides whether text reads stay on the focus thread or move to a thread of their own (option A3), and whether reading by unit with the magnifier following reuses this read; at 6.3 for elevated windows.
