# Bugs

Recorded with /flow:bug, or by /flow:step when found outside the item being built. Fixed with /flow:step and the bug id, recorded as fixed by /flow:approve. Ids are never reused.

## Open

### B-025 Right after a crowded page opens, some text is not reached until you move, with redrawn text on

Found: 2026-12-31, by Claude, while measuring the fix for B-023. What ADR 0071 leaves over.
Severity: minor
Area: cv-core `read_again` (ADR 0067, 0071)
Repro: "Redraw text from its font" on, Brave, open https://en.wikipedia.org/wiki/Ice_core#References at 2x and stay there for 10 s: a few pieces such as "pp. 165-170" stay pixelated until you move. Seen on a hidden desktop, not in the app.
Notes: Brave gives no text for the first second or two, and those empty reads use up some of the three repeats that ADR 0071 counts together. 12.6% of the view's dark pixels were left after 6 s at the first stop, 6.2 to 6.8% at the next three, which is all that can't be redrawn there (6.9% with a trial limit of 6 s). The same limit can leave a page blurry that takes longer to open: on "United States" four empty reads once ended it for the 10 s it was watched. Counting the two apart would change ADR 0071.

Worse at one place since the fix for B-024 (2026-12-31): at https://en.wikipedia.org/wiki/United_States#History at 2x, just opened, the read after three empty ones now also has the info box to find, about 540 elements more, and met its 1 s limit with 0 and 2 texts shown (2 runs). Before that fix it showed 43 and 100, and once none. The whole view then stays blurry until you move; after that it fills in within 2 to 3 s.

## Closed, not reproducible

### B-006 The first mouse echo rest after turning the magnifier on gives nothing

Found: 2026-12-21, during 11.5
Severity: minor
Closed: 2026-12-27, not reproducible, your decision in chat. No code was changed. If it comes back, open a new bug and keep the `[hover]` line.
Repro: Notepad with text, speech on, mouse echo Word. Turn the magnifier on with Ctrl+Alt+Shift+Z, then rest on a word. The rest gives `[hover] none`; the next rests on other words are read and spoken. Seen 2 of 2: docked top ("bird" at (194,152)) and fullscreen ("horse" at (238,792)).
Notes: Cause unknown.

Not seen in the current build (2026-12-27, master at f4b7453, debug build, new Notepad window for each mode, speech on, mouse echo Word, delay 300 ms, simulated keys and pointer, `scripts/verify/t-b006.ps1`): magnifier on, three rests, off, on, two rests, once in fullscreen and once docked top. All 10 rests gave `[hover] text (word) in Notepad.exe`, 8 to 14 ms, the 4 first rests after switching on included; no `timed out` line. Speech was not heard. Not tried: a release build, a real mouse. Why it gave `none` on 2026-12-21 is still unknown: the log did not give the reason then, it does now (B-006a). From the code: the hover thread's read does not look at whether the magnifier is on.

### B-007 The focus thread times out on UIA in Notepad after the read key, and caret speech stops there

Found: 2026-12-21, during 11.5
Severity: normal
Closed: 2026-12-27, not reproducible, your decision in chat. No code was changed. If it comes back, open a new bug and keep the log.
Repro: not given (not reproduced). Seen once at the end of the fullscreen run: release build, mouse echo and speech on, magnifier toggled with Ctrl+Alt+Shift+Z.
Notes: The log line was `[focus] uia timed out in 14672; skipped until the foreground changes`.

Seen again (2026-12-24, with the test setup in scripts/verify on integration/reading): about a second after Ctrl+Alt+Shift+R with Windows 11 Notepad in front, when reading had started, the same line (`[focus] uia timed out in <pid>; skipped until the foreground changes`), then `[focus] typing gate: Notepad.exe class "Notepad": no echo: no control`. From then on arrow keys in Notepad gave no `[focus] caret` line and no speech until a browser window had been in front; a click in Notepad did not bring it back. In 4 of 4 runs where nothing else touched the mouse or keyboard (debug build, keys sent by a script, speech on, magnifier on, fullscreen 10x). Severity raised from minor for that. Not tried: a real keyboard, a release build, which UIA call timed out (the reader thread is reading the same window at that moment).

Not seen in the current build (2026-12-27, master at 9f9f21c, debug build, Notepad, fullscreen 10x, speech on, simulated keys, `scripts/verify/t-b007.ps1`): 6 of 6 fresh starts, 3 with the key order the bug was seen with (Ctrl, Alt, Shift, R) and 3 with the later one (Ctrl, Shift, Alt, R). Reading began each time, no `timed out` line within 2.5 s of the read key or in the whole log, and both Right presses afterwards gave a `[focus] caret` line, 4 ms each. Notepad's File menu did not take the focus in any of them, not even with the old order, so the state of 2026-12-24 may not have come back. Why the call timed out then is still unknown. From the code: one timed-out call marks the window hung until the foreground changes (ADR 0015 "Hung windows"), which is why a click in Notepad did not bring caret speech back; that part is as the ADR says and unchanged.

## Fixed

### B-024 The info box on Wikipedia's "United States" is never redrawn, with redrawn text on

Found: 2026-12-31, by Claude, while measuring B-023. Not part of it: nothing has to move, and it was so before that fix.
Fixed: 2026-12-31, on fix/B-024-info-box-never-sharp (ADR 0072, PR #191, into milestone/14-redrawn-text). Approved by your /flow:approve B-024 on 2026-12-31, with no notes.
Severity: normal
Area: cv-core `text_walk` (ADR 0066, 0072)
Repro: "Redraw text from its font" on, Brave at 100%, https://en.wikipedia.org/wiki/United_States, the box on the right ("Independence", "Area", "Population"). Its black text stays pixelated; the text beside it turns sharp. Seen with `text_events`' thread on a hidden desktop, not in the app.
Notes: The texts are read, but refused before the check: `text_probe` says "width off" for 55 and 60 texts at two places of the page (58 and 80 on 2026-12-28, before the fix for B-023), but only 12 and 13 with the page at 150%. The numbers of Wikipedia's reference lists ("65.") stay pixelated too, probably for the same reason. The cause was not looked for.

Cause (2026-12-31, measured in Brave on a hidden desktop): the notes above are wrong about it. The box's words pass the check wherever they are read; what "width off" counts there is single brackets, bullets and full stops. The box is a direct child of the article's first section and hangs out below it. Once that section has scrolled off the top, `is_walked` skipped it with everything in it, 291 texts at https://en.wikipedia.org/wiki/United_States#History, so the box was never found there. With the page scrolled 2% it was sharp.

The fix follows ADR 0072. Left over: brackets, bullets, single full stops and the "[f]" kind of mark stay pixelated (ADR 0071), and the numbers of the reference lists, which were not looked into (ADR 0064 says list markers are not found).

### B-023 Some paragraphs and picture captions stay pixelated after moving, with redrawn text on

Found: 2026-12-28, by you, in the test of milestone 14 (14.4). Written down on 2026-12-30: until then it was only in the chat.
Fixed: 2026-12-31, on fix/B-023-text-stays-blurry (ADR 0071, PR #190, into milestone/14-redrawn-text). Approved by your /flow:approve B-023 on 2026-12-31, with no notes.
Severity: normal
Area: cv-core `read_again`, cv-platform-win `text/` (ADR 0062, 0066, 0067, 0070)
Repro: "Redraw text from its font" on, Brave, https://en.wikipedia.org/wiki/Ice_core. Move to different parts of the page. Some sentences stay pixelated.
Notes: Your words: "It looks good, sometimes it does not re-render a paragraph though. I was moving to different parts and it would still have some sentences pixelated." Your zoom is not known. Reproduced on 2026-12-28 with `text_events` on a hidden desktop. Two causes: a read that meets its 1 s limit counts as whole, so small moves ask for no new one (seen at 2x to 3x, not at 10x); and the browser rounds letter sizes to half a point, so picture captions fail the check at every zoom. The fix follows ADR 0071. Found with it and fixed too: a read cut short between two neighbours that share a pixel took sharp text away. Left over: B-024 and B-025.

### B-012 Mouse echo times out over a text box in a .NET window

Found: 2026-12-22, during B-010
Fixed: 2026-12-27, on fix/B-012-dotnet-text-box-timeout (ADR 0054, PR #178). Approved by your /flow:approve B-012 on 2026-12-27, with no notes.
Severity: minor
Area: cv-platform-win `hover/read.rs` (not looked into)
Repro: a WinForms window (pwsh 7, `System.Windows.Forms.TextBox`, multiline) with text, speech on, mouse echo Word, hover delay 100 ms. Move the focus to a button in it, then rest on a word in the box. The log gives `[hover] timed out (word) in pwsh.exe at 370,1008, 533 ms`, and the next rest in the window gives `hung`. Seen 2 of 2.
Notes: Cause unknown. In the second run a separate UI Automation client had already read the word at that point three times, so a slow first read does not explain it. The reader thread read the same text box in about 4 ms per chunk. Seen only in Claude's test window; no real program has shown it. Not checked on master, but B-010 changes only cv-tts.

Still shows in the current build (2026-12-27, master at f4b7453, debug build, simulated keys and pointer, `scripts/verify/t-b012.ps1` with `pages/b012-form.ps1`): 2 of 2 fresh windows. With the focus on the button, the first rest on a word gave `[hover] timed out (word) in pwsh.exe at 340,240, 532 ms`; the next three rests, one of them on the button, gave `hung`, 0 ms. The `hung` part is ADR 0022's rule: a timed-out root is skipped until the pointer rests over another one. Which call times out is not known yet.

Cause (2026-12-27, measured with a temporary probe on a hidden desktop, and seen in the Windows event log): `RangeFromPoint` (hover/read.rs `text_at`) on a .NET `TextBox` crashes inside the other program, in its UIAutomationCore.dll (0xc0000005). COM catches it, but the program's window stands still while Windows writes a crash report, once for each start of the program; our call times out. Later calls fail at once (0x80010105). It is a WinForms bug, open: https://github.com/dotnet/winforms/issues/15043 (no fragment root for the text box). The event log has one such report for each of the two windows of the run above. `at_pointer` in reading/read.rs makes the same call. A .NET `RichTextBox` is not affected, and a .NET Framework `TextBox` has no Text pattern, so it is never asked.

### B-016 Reading may tell a filled password field from an empty one

Found: 2026-12-22, during B-013
Fixed: 2026-12-27, on fix/B-016-password-field-filled-or-empty (ADR 0053, PR #175). Approved by your /flow:approve B-016 on 2026-12-27, with no notes.
Severity: normal
Area: cv-platform-win `reading/` and `range_guard.rs` (ADR 0028, 0029, 0031)
Repro (not tried; it may not happen): B-013's test page in PR #148, speech on. Read with Ctrl+Alt+Shift+R and step by all four units over the "Empty" field and the filled ones, then over the rows of four empty, two filled and four full boxes. A filled field must not sound different from an empty one.
Notes: Text the guard refuses says "Part not read"; blank text is passed over with nothing said. A filled field is refused. What an empty one gives in Brave is not known: if it is blank text, the two sound different. The owner's rule (2026-12-22): name and role may be spoken, nothing of the value, its length included. Whether a field is filled was added to that in the B-013 plan.

Note (2026-12-27, the fix): it was real, in two ways, both at an empty field with an `aria-label`. By word: a filled field said "Part not read" and an empty one nothing; a step by word now passes over a word inside a password field in silence (ADR 0053). With R: reading stopped at an empty field that was a paragraph of its own or the last thing on the page, and went on past a filled one. An end that a browser gives there can move back when the range is copied, so `line_from` now compares the copy and the document's range is copied once when it is found (`reading/read.rs`).

### B-018 Pausing reading can send the view to the caret when the caret did not move

Found: 2026-12-22, during 12.4b
Fixed: 2026-12-26, on fix/B-018-caret-did-not-move (ADR 0051 and 0052, PR #174). Approved by your /flow:approve B-018 on 2026-12-26, with no notes.
Severity: minor
Area: cv-platform-win `caret/tracker.rs`, cv-core `tracking.rs` (ADR 0033)
Repro (seen once in 7 pauses): Notepad, reading past the bottom of the window, scroll away with the wheel, wait until it has scrolled back, pause with Ctrl+Alt+Shift+R. The view left the words for the caret.
Notes: The caret was published again at the same place, because msaa answered where uia had answered before, and a new source counts as a change. It came just after reading ended, so nothing held it. Seen again on 2026-12-22 with a step (12.4c): Ctrl within 0.1 s of a step that scrolled Notepad; the caret was then out of view, Notepad gave it through gui as 1x1 at (106, -31225), and the view went there, off the screen, until the next word or mouse movement. Likely fix: when only the source changes and the rectangle does not, the view stays; that adds to ADR 0033, so it needs an ADR first.

Note (2026-12-25, the fix): `Tracker::update` compared rectangle, source and app, so a new source at the same place was a new `CaretMoved`; it now compares rectangle, app and kind (focus rectangle or caret), by ADR 0051. A caret off every monitor now counts as no caret (`read::on_a_monitor`, `[caret] off screen in <exe>`), by ADR 0052. The Verify list was not run by Claude, so neither sighting is seen fixed in the app.

### B-022 Another window coming to the front while reading waits for a blank page can say "Nothing to read here"

Found: 2026-12-25, during B-021
Fixed: 2026-12-25, on fix/B-022-window-change-during-wait (PR #173; no ADR change, the code now follows ADR 0035). Approved by your /flow:approve B-022 on 2026-12-25, with no notes.
Severity: minor
Area: cv-platform-win `reading/mod.rs` (`try_again`, `wait`; ADR 0035 "What ends it")
Repro: Edge on about:blank, click in the page, speech on, Ctrl+Alt+Shift+R, then bring another window to the front about 0.7 s later. ADR 0035 says the wait is cancelled and nothing is said. Seen with `scripts/verify` (simulated keys, the window brought forward by `SetForegroundWindow`): Edge 2 of 6 logged `[read] not ready (empty document)` then `[read] note Nothing`, with no `wait cancelled: window`; the other 4 and Brave 6 of 6 were cancelled silently.
Notes: Probably a try that ran while the browser was still the foreground window but its focus had already left the document, so `find` answered `Nothing`, which ADR 0035 says ends the wait and is said. Not checked with a real Alt+Tab. Before B-021's fix a blank page never waited, so this could only show while a Pane was waited for.

Note (2026-12-25, the fix): `try_again` compared the foreground window only before the search for the page. The search starts from the system's focused element and takes 15 to 46 ms, so a window that came forward meanwhile could answer it, and that answer was said. The window is now read again after the search (`map::answer_stands`), and an answer found while it changed is dropped with `wait cancelled: window`. Which of the three ways to `Nothing` it was is not proven. Left alone: the first search at the key press has the same gap.

### B-021 A blank browser page says "Nothing to read here" at once, not after 2 s

Found: 2026-12-24, during the full test of integration/reading (12.6a)
Fixed: 2026-12-25, on fix/B-021-blank-page-wait (ADR 0050, PR #172). Approved by your /flow:approve B-021 on 2026-12-25, with no notes.
Severity: minor
Area: cv-platform-win `reading/read.rs` (`is_empty`, `page_start`), `reading/map.rs` (`not_ready`, ADR 0035)
Repro: Brave or Edge on about:blank, speech on, Ctrl+Alt+Shift+R. "Nothing to read here" is said at once; the log says `page start: scrolled -1%, none` and no `not ready` line. ADR 0035 and 12.6a's Verify point 4 expect an empty document to be waited for up to 2 s, with Ctrl or another window cancelling the wait.
Notes: The document is not counted as empty here, so the wait never starts and its cancelling could not be tested. The answer given is the right one for a page that stays blank; what is lost is the wait for a page that is blank only for a moment. Not tried: a page that fills in after a second.

Note (2026-12-25, the fix): on a blank page the compare of the document range's own ends fails with `0x80040201` (`UIA_E_ELEMENTNOTAVAILABLE`), 20 of 20 presses in Brave and Edge, and never gives 0, so `is_empty` took the document for one with text and the next failed call was said at once (docs/prototypes/reading.md "A blank web page"). By ADR 0050 that failure now counts as an empty document (`map::document_empty`), so the wait runs. B-022 was found in the test of it.

### B-020 A read key pressed the moment a new browser window shows is cut off by the browser's focus announcement

Found: 2026-12-24, during the full test of integration/reading (12.6a)
Fixed: 2026-12-25, on fix/B-020-read-key-cut-by-focus (ADR 0049, PR #171). Approved by your /flow:approve B-020 on 2026-12-25, with no notes.
Severity: normal
Area: cv-platform-win `reading/mod.rs` (the wait for a page, ADR 0035), cv-core `reading::Session` (what pauses a session)
Repro: clear-view running with speech on. Start a new Brave process on a page and press Ctrl+Alt+Shift+R about 25 ms after its window comes to the front. Reading starts, then the focus announcement for the new window (68 characters here: the document's name and its file URL) cuts it off and the session is paused with no key pressed. Brave 10 of 10, Edge 2 of 12 (in Edge's other presses reading waited for the page and was queued behind the announcement). A press 0.3 s or 1 s after the window reads normally (Brave 6 of 6, Edge 2 of 2). The first step key is cut off the same way in Brave. Debug build, keys sent by a script.
Notes: 12.6a's Verify list says this result means ADR 0035 has to be raised again. The wait itself works: Edge logged `not ready (pane)` then `ready after 2 tries` in 142 to 189 ms. Whether a person can press the key that early was not tried.

Note (2026-12-25, the fix): the speech queue reports `ReadProgress::CutOffByFocus` when focus speech ends a reading session, and the reader thread then goes on by itself, once, within 2 s of the key, only when the focus still leads to the same document with the caret where it was; otherwise it stays paused and says nothing (`map::resumes_after_focus`, `resume_after_focus` in `reading/mod.rs`). Still open, not decided by ADR 0049: the first step key in a new Brave window is cut off the same way.

### B-019 At the end of a web text box the caret says nothing where it used to say "blank"

Found: 2026-12-24, during the full test of integration/reading (B-015)
Fixed: 2026-12-25, on fix/B-019-blank-at-end-of-web-text-box (ADR 0048, PR #170). Approved by your /flow:approve B-019 on 2026-12-25, with no notes.
Severity: normal
Area: cv-platform-win `focus/caret_text.rs` (`fit_to_document`, ADR 0038)
Repro: Brave or Edge, a page with `<input type="text" value="some text">` or a `<textarea>`, speech on, speaking on caret moves on. Click in the box, press End, then Right. Nothing is spoken; the log says `[focus] caret ... : not spoken: outside the field`. A master build from before B-015, run the same day, says "blank" there. Seen every time in both browsers (debug build, simulated keys; speech judged from the log, not heard).
Notes: Brought in by the fix for B-015, which cuts the range at the caret to the element's `DocumentRange`. ADR 0038 names this as its stop condition, so the ADR has to be raised again before a fix. Notepad, Explorer's address bar, the browser's address bar and editable page text (`contenteditable`) still say "blank". Nothing is spoken that should not be.

Note (2026-12-25, the fix): a unit that starts after the field's text ends is compared with the same unit taken at the field's end; when it ends where that one ends and does not start before it (`at_end_unit` in `focus/caret_text.rs`), the read gives no text and the caret says "blank". No text is fetched on that path. Measured first with `caret_probe` (docs/prototypes/caret-sources.md "The unit at the end of a web text box"). Not measured: Ctrl+Right at the end of a web box, XAML boxes, classic Edits, Word.

### B-008 The MSAA dialog read never releases the child objects from AccessibleChildren

Found: 2026-12-21, during B-002
Fixed: 2026-12-24, on fix/B-008-accessible-children-release: not a bug, shown by a test; only comments changed. Approved by you in chat on 2026-12-25.
Severity: minor
Area: cv-platform-win `focus/dialog.rs` `MsaaSource::children` (ADR 0018)

`children` fills a `Vec<VARIANT>` with `AccessibleChildren` and lets it drop. Each `VT_DISPATCH` child holds an `IDispatch` reference that the caller must release (Microsoft: "Clients must call the IUnknown::Release method for any IDispatch interfaces retrieved by this function"). The comment says "Dropping the VARIANTs releases the IDispatch pointers", but the Win32 `VARIANT` in windows 0.62.2 has no `Drop` (its fields are `ManuallyDrop`), so nothing is released. One COM reference leaks per child object on every MSAA dialog read, which keeps those objects alive in the target process too.

Repro (by reading): crates/cv-platform-win/src/focus/dialog.rs, `MsaaSource::children`: no `VariantClear` on the `children` vector after the loop. By hand: with speech on, open and close a Win32 dialog (for example Notepad's Save changes prompt) many times and watch the handle and private byte counts of clear-view.exe grow.

Note (2026-12-21, during B-004, by reading; not fixed or closed here): this may not be a leak. windows 0.62.2 has `impl Drop for VARIANT` calling `VariantClear` in `src/extensions/Win32/System/Variant.rs`, compiled when `Win32_System_Variant`, `Win32_System_Com` and `Win32_System_Ole` are all on, and the workspace Cargo.toml turns all three on. If so, dropping the vector does release the children, as the code's comment says. Check by a run or a unit test before fixing. The same applies to what B-002's entry says about `Drop`; its extra `VariantClear` is harmless.

Note (2026-12-24, during B-009, by reading; not fixed or closed here): the `Drop` and its three-feature condition were read again in the windows 0.62.2 source, so this is very likely not a leak. The doc comment on `take_int_array` in crates/cv-platform-win/src/focus/inner.rs still says the `VARIANT` has no `Drop`, which is wrong; its `VariantClear` leaves `VT_EMPTY`, so the second clear on drop does nothing.

Note (2026-12-24, branch fix/B-008-accessible-children-release, on the stack integration/13-speech; not approved): **not a leak, shown by a test.** `dropping_a_variant_releases_the_object_it_holds` (crates/cv-platform-win/src/focus/inner.rs) puts an object that counts its references into a `VARIANT`, drops a vector holding it as `MsaaSource::children` does, and the count goes from 1 to 0. So the code was right and only comments change: the one in `children` names the `Drop` and the test, and the one on `take_int_array` no longer says there is no `Drop`. No behaviour changes; the handle count by hand in the Repro was not run.

### B-003 Mouse echo reads text inside a password field in Brave

Found: 2026-12-21, during 11.5
Fixed: 2026-12-21, on fix/B-003-hover-password-range
Severity: blocks
Repro: Brave (and likely Edge), a test page with `<label>PIN <input type="password" value="secret"></label>`, speech on, mouse echo Word. Three rests on the field: two gave `[hover] none`, one at (170,556) gave `[hover] text (word) in brave.exe` and spoke 6 characters.
Notes: `hover_probe` at the same points gives Edit "PIN" `IsPassword` yes, but at times `ElementFromPointBuildCache` in the hover thread evidently returns the page Document (`IsPassword` false, has a Text pattern), so `text_allowed` passes and `RangeFromPoint` returns the word inside the password Edit (`hover_probe` shows it as "••••••" in Edit "PIN"). Nothing checks the `IsPassword` of the element the range belongs to. Breaks Invariant 9. Likely fix: also check the range's enclosing element (`GetEnclosingElement`); that changes ADR 0022 step 4 and may need an ADR change first.

### B-001 A later barrier key frees strokes held by an earlier barrier

Found: 2026-12-21, during 10.4b
Fixed: 2026-12-21, on fix/B-001-barrier-per-stroke
Severity: major
Area: cv-core `typing::TypingGate` (ADR 0020 rule 3)

`TypingGate::stroke` replaces the open barrier with each new barrier key. Strokes between the two keys then wait only for the newer barrier, which they come before, so they are not held at all. Rule 3 says no stroke passes while a barrier opened by an earlier stroke is open. A character typed just after Enter or Tab can pass before that key's focus event has been read. Rule 2 (drop on a later-stamped WinEvent) still catches a focus event that arrives within `HOLD`, so only a late focus event leaks.

Repro (unit test): reading of a text field at 0 ms; strokes Enter at 10 ms, "a" at 20 ms, Down at 30 ms, no WinEvent; `poll` at 140 ms publishes Enter and "a". Expected: Enter only, "a" held until Enter's focus event is read or `BARRIER` has passed and a forced read answered. The same happens with Tab, "a", Tab. By hand: type Tab then a letter then an arrow quickly in a form whose next field is slow to report focus.

### B-002 The inner dialog read leaks each runtime id array

Found: 2026-12-21, during 11.4b
Fixed: 2026-12-21, on fix/B-002-inner-runtime-id-leak
Severity: minor
Area: cv-platform-win `focus/inner.rs` `runtime_id` (ADR 0018)

`runtime_id` takes the cached `UIA_RuntimeIdPropertyId` `VARIANT` from `GetCachedPropertyValue` and copies the integers out, but never calls `VariantClear`. In windows 0.62.2 the Win32 `VARIANT` has no `Drop`, so the `SAFEARRAY` it owns is never freed. It runs once per inner dialog read that has no window handle (XAML content), so the leak is a few bytes per focus change there, growing over a long session. The hover thread's copy of this read (11.4b, `hover/read.rs`) clears the variant.

Repro (by reading): crates/cv-platform-win/src/focus/inner.rs `runtime_id`: the `VARIANT` returned by `GetCachedPropertyValue` goes out of scope with no `VariantClear`; compare `hover/read.rs` `runtime_id`. By hand: with speech on, move focus repeatedly inside a XAML prompt (for example Settings) for several minutes and watch the private bytes of clear-view.exe grow slowly.

### B-004 Mouse echo says no words in LibreOffice Writer

Found: 2026-12-21, during 11.5
Fixed: 2026-12-21, on fix/B-004-libreoffice-mouse-echo
Severity: major
Repro: LibreOffice Writer with a document open, speech on, mouse echo Word, rest on the text. Every rest gives `[hover] element` and only the window name is spoken once (42 characters), then nothing (same element key).
Notes: UIA shows the document as a bare Window "SALFRAME" with no Text pattern. LibreOffice exposes text through IAccessible2/MSAA, not UIA. Major because Writer stands in for Word on the tester's machine.
Fix: ADR 0025 and 0027. Words and lines are read through IAccessible2 in LibreOffice 25.2 or newer; older versions still say only the window's name.

### B-005 Mouse echo over a file name in File Explorer says "Name, edit"

Found: 2026-12-21, during 11.5
Fixed: 2026-12-21, on fix/B-005-explorer-cell-value
Severity: minor
Repro: File Explorer in Details view, speech on, mouse echo Word, rest on a file's name. Every file says "Name, edit".
Notes: `hover_probe`: under the name text the element is Edit "Name", class "UIProperty" (DirectUI), whose value is the file name; elsewhere on the row the ListItem with the file name is read and spoken correctly.
Fix: ADR 0026. An Edit with no Text pattern whose `IsPassword` is false is spoken by its value.

### B-011 UI Automation setup fails in about half of all starts, so reading or mouse echo is dead until a restart

Found: 2026-12-22, during the test of 12.2c
Fixed: 2026-12-22, on fix/B-011-uia-setup-race
Severity: major
Area: cv-platform-win: the hover, reader and focus threads' set-up (`Reader::new` in `hover/read.rs` and `reading/read.rs`, `request` in `focus/read.rs`)
Repro: start the app and read stderr, 20 starts per build (debug, Windows build 26300.10251). `[hover] cache request failed: Unspecified error (0x80004005); mouse echo off`, `[read] cache request failed: ...; documents are not read`, or `[focus] position properties off: ...`. Speech off as well as on.
Seen: master: hover 9 of 20, focus 8 of 20, nothing failed in 3 of 20. step/12.2c-reader-thread: reader 9 of 20 and hover 8 of 20; a copy with extra log lines: reader 7, hover 11, focus 11 of 20.
Notes: Cause, proved on 2026-12-22 with a console program outside the repo (four threads, 100 runs each): the first call on a new `CUIAutomation8` object fails while another thread makes the first call on its own object. As now, every run had failures; warming up one object first, 100 of 100; a lock around the creation only, 7; one retry, 10; the speech threads locked but not the caret thread, 98; creation and first call under one lock on all four threads, 0. Calls that overlap after set-up never failed (0 of 100 runs of 4 x 300 rounds). Hover and reader never try again. Focus falls back to a second request, which worked every time, and loses only "3 of 7".
Effect: with the reader dead, Ctrl+Alt+Shift+R says "Nothing to read here" everywhere; with hover dead, mouse echo says nothing. Only stderr shows why. Not B-006: there the thread was working.
Fix: `create_uia` makes each UI Automation object and its first call under one lock, on every thread.

### B-010 An utterance that cuts off another is reported finished at once (SAPI)

Found: 2026-12-21, during 12.2b
Fixed: 2026-12-22, on fix/B-010-sapi-early-finish
Severity: major
Area: cv-tts `SapiBackend` (`stop`, `take_finished`)
Repro: SAPI voice, speech on, `CV_TTS_LOG=1`. Move the focus to another control while speech is still talking. The log gives `engine stop`, `speak id 2`, then `finished id 2` within 1 ms, though the engine has only just been given it. Seen every time an utterance directly followed a stop (3 of 3), on master (e00cba1) as well as on step/12.2b-reading-core.
Notes: Likely cause, not proved: SAPI reports the end of the stopped stream late, and stream numbers start again after `SPF_PURGEBEFORESPEAK`, so the late report matches the new utterance's number. `streams.clear()` only helps when the numbers differ.
Effect, by reading `SpeechQueue`: the queue thinks nothing is speaking. Mouse echo is then not held back by focus speech (seen: the hover utterance was given to the engine about 100 ms later), the next utterance does not stop this one, and a Ctrl press gives no `Stop` (not seen, not tried). For 12.2c it would make `ReadingState::Finished` come too early. Worth fixing before 12.2c.
Fix: `stop` drops the events SAPI has queued, and an end event counts only after its stream's start event. The likely cause was right: a stream after a stop gets the stopped one's number.

### B-013 Reading and stepping speak the bullets of a password field that is a paragraph of its own

Found: 2026-12-22, during 12.3b
Fixed: 2026-12-22, on fix/B-013-password-paragraph
Severity: blocks
Area: cv-platform-win, the range guard (`hover/map.rs` `range_allowed`, ADR 0024) as used by `reading/read.rs` `guard`
Repro: a page in Brave with `<p>Before the field.</p><p><input type=password value="(23 characters)"></p>`, speech on, `CV_READ_LOG=1`. Start reading (R) before the field: a chunk of 24 units is allowed and a sentence of 23 characters is spoken. Or step by paragraph onto it: 24 characters. It should say "Part not read". Seen every time, also in the reading that master already has (12.2c).
Notes: What gets through is one bullet for each character, so the password's length, never its characters; SAPI made no lasting sound of it (finished in about 15 ms), OneCore not tried. Cause, seen with temporary logging: for a range over the field's text and the line break after it, Brave gives the Document as the enclosing element and no children, so the guard has nothing to refuse. Without the line break the enclosing element is the password Edit and the range is refused, which is why steps by sentence and by line refuse it. The first character of the range alone does say `IsPassword` true, so a check there (and at each line, or at the end) could close the hole; that adds to ADR 0024's rule. Mouse echo uses the same guard on words and lines and was not checked for this. Edge not tried.
Fix: one range guard for mouse echo, reading and steps (`range_guard.rs`, ADR 0031). It checks the range's last character apart from the rest, so the line break no longer hides the field, and refuses a range that a password field under the enclosing element overlaps. What is left of it: B-014.

### B-017 Reading stops without a word at a password field in Brave

Found: 2026-12-22, during 12.4b
Fixed: 2026-12-24, on fix/B-017-reading-past-password
Severity: normal
Area: cv-platform-win `reading/read.rs` (`make_chunk`, `chunk`), `reading/mod.rs` (`read_chunk`)
Repro: a page in Brave with some paragraphs, then `<p><label>Pass <input type=password value="x"></label></p>`, then a list and more paragraphs. Speech on, pointer on the first paragraph, Ctrl+Alt+Shift+R. The text before the field is read, then reading ends: no "Part not read", and nothing after the field. Log: `chunk by line: REFUSED`, then `ended: a call failed or did not advance`. No password text is spoken or logged.
Notes: The same with the magnifier off, when none of 12.4b's code runs, so it is older. The refused line is followed by a chunk that does not advance (or a call that fails; the log does not tell which), and `Session::stop` then drops the note that was waiting. Likely fix: go on from the end of the refused paragraph when the next line does not advance, and say a waiting "Part not read" before ending. Cause, from Chromium's source (`main`, 2026-12-22; not seen in a run): the refused line ends inside the `<input>`. Elsewhere Chromium moves an empty range on to the next text before it finds the line around it, but not inside a text field (`NormalizeTextRange`), so it gives the refused line again and nothing advances.

Fix: a refused paragraph is read line by line, and when the line at the position does not go on from it, as at the end of a password field in a browser, the next line is taken, else the rest of the paragraph (`map::next_line`). A "Part not read" that was still waiting is said before reading ends (`Session::fail`).
### B-015 Moving the caret can read the text of a password field inside an editable document

Found: 2026-12-22, during B-013
Fixed: 2026-12-24, on fix/B-015-caret-range-guard
Severity: normal
Area: cv-platform-win `focus/caret_text.rs` (ADR 0021), Invariant 9
Repro (from the code; not tried): a page in Brave with `<div contenteditable>Before <input type=password value="secret"> after</div>`, speech on, speaking on caret moves on. Click in "Before", then move with Down, Home or Ctrl+Right so that the word or line spoken holds the field. It must not speak dots.
Notes: `element_verdict` checks `IsPassword` of the focused element only, and `unit_text` then calls `GetText` with no range guard. Reading, steps and mouse echo have one (ADR 0031), which says caret speech was not looked at. If a test shows it, the dots give away the length. Likely fix: run `range_guard::guard` before `GetText` here too; that adds to ADR 0021, so it needs an ADR first.

Fix (ADR 0038): the text at the caret is cut to the element's `DocumentRange` and passes the range guard, with at most 32 steps, before any `GetText`; a refusal is silent. Left open, no bug id yet: at the end of a web `<input>` or `<textarea>` the caret now says nothing (`not spoken: outside the field`) where master says "blank", which ADR 0038 names as its stop condition.

### B-014 The range guard allows a password of one character when the range ends at the start of the text after it

Found: 2026-12-22, during B-013
Fixed: 2026-12-24, on fix/B-015-caret-range-guard
Severity: minor
Area: cv-platform-win `range_guard.rs` (ADR 0031, Decision steps 1 and 2)
Repro (by reading Chromium's source; not tried): a page in Brave with `<p><input type=password maxlength=1 value="x">more</p>`, speech on, start reading or step by sentence with the pointer on "more". To find its place the reader measures the text from the paragraph's start to there. That range is one character, so it has no `body` and nothing is searched, and as it ends in "more" its enclosing element is the paragraph, not the field: it is allowed.
Notes: One bullet is fetched, and used only as a distance; it should not be spoken, because the whole paragraph is refused next. ADR 0031 step 2 says one character is always inside or outside a field, which isn't so for a range that ends at the start of the next text. The same could happen in a row of one-character PIN boxes, which B-013's Verify list covers: if a dot is spoken there, ADR 0031 has to be raised again. Likely fix: search on a range without a `body` too, which changes ADR 0031.

Fix (ADR 0037, on the same branch as B-015): when the range has no rest, the password fields under the last character's enclosing element are searched too.
### B-009 The unit test bstr_value_gives_bstr_only frees the same string twice

Found: 2026-12-21, during 11.5
Fixed: 2026-12-24, on fix/B-009-test-double-free
Severity: normal
Repro: not given (found by reading; the test passes today but could crash at random).
Notes: In crates/cv-platform-win/src/hover/map.rs the test looks like it frees the string by hand, then windows 0.62.2 frees it again when the `VARIANT` is dropped. The app's own code isn't affected, because it clears the value properly. The same automatic cleanup suggests B-008 isn't a real leak.
Fix (2026-12-24, on fix/B-009-test-double-free, approved 2026-12-24): confirmed by reading. The test dropped `bstrVal` by hand while the variant still said `VT_BSTR`; `impl Drop for VARIANT` (windows 0.62.2 `src/extensions/Win32/System/Variant.rs`, compiled in by `src/extensions/Win32/System.rs` when `Win32_System_Variant`, `Win32_System_Com` and `Win32_System_Ole` are on, as they are here) then ran `VariantClear`, which frees a `VT_BSTR` string. The manual free is gone, so the variant is the only owner. No failing run was seen before the fix: a double free does not crash reliably.

