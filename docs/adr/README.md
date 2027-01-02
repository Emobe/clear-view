# Architecture decision records

One file per decision: `NNNN-short-title.md`, numbered in order, never renumbered. A decision is changed by a new ADR that supersedes the old one, not by editing history.

Status values: Proposed, Accepted, Superseded by NNNN, Rejected.

Rules for agents:
- Read the ADRs touching the area before changing it.
- Never mark an ADR Accepted. Only the owner does.
- A change that contradicts an Accepted ADR needs a new ADR first.

## Template

```
# NNNN: Title

Status: Proposed
Date: YYYY-MM-DD
Item: <roadmap item number, or none>
Supersedes: none

## Context
What forces this decision. Facts only.

## Options
1. Option, with what it costs.
2. Option, with what it costs.

## Decision
What we do and why this option.

## Consequences
What gets easier, what gets harder, what to revisit and when.
```

## Index

- 0001 CPU readback for capture (Accepted)
- 0002 wgpu renderer and AppBar docking (Accepted; AppBar part superseded by 0007)
- 0003 Single TTS thread with UIA and SAPI (Accepted; superseded in parts by 0008, 0012 and 0013, nothing left standing alone)
- 0004 Platform seams and core boundaries (Accepted; rewritten in place for v1 by roadmap 2.1)
- 0005 Hotkey scheme (Accepted; partly superseded by 0014)
- 0006 Upscaling filter for readable text at 10x to 20x (Accepted)
- 0007 Docked overlay (Accepted; supersedes the AppBar docking part of 0002; partly superseded by 0011)
- 0008 Caret sources (Accepted; supersedes the "only the TTS thread adds or removes UIA handlers" part of 0003)
- 0009 Monitors connected or disconnected while running (Accepted; extends 0004, supersedes nothing)
- 0010 Cursor enhancement (Accepted)
- 0011 Docked pan (Accepted; supersedes the "Under the panel" and system cursor parts of 0007)
- 0012 Voice engine (Accepted; supersedes the engine choice and the SAPI-only speak rule of 0003)
- 0013 Speech pipeline (Accepted; supersedes the threading rule of 0003, extends the `EventHub` of 0004)
- 0014 Speech hotkeys (Accepted; extends 0005, supersedes only its "bindings are constants in hotkey.rs"; partly superseded by 0020)
- 0015 Focus events (Accepted; extends 0004 and 0013, supersedes only 0008's "the caret thread holds every core UIA and MSAA object")
- 0016 Dialog text (Accepted; extends 0015's read, supersedes nothing)
- 0017 Dialogs outside the foreground window (Accepted; supersedes in part 0015's "foreground window" and `window_changed` rule and hung key, and 0016's per-foreground-window dialog check, its "D3, later" section and the walk entering nested dialogs)
- 0018 Dialogs inside the foreground window (Accepted; supersedes 0017's read window (W2) and what rests on it, and 0015's "`window_changed` is a foreground WinEvent"; keeps 0017's inner dialog, property pages, cost rules and cv-core fields)
- 0019 Read the whole active window or dialog (Accepted; extends 0004, 0015 and 0016, supersedes nothing)
- 0020 Typing echo (Accepted; extends 0004, 0014 and 0015, supersedes only 0014's "reads the virtual key and the up/down flag ..., throws the rest away")
- 0021 What moving the caret speaks (Accepted; extends 0004, 0015 and 0020, supersedes only 0020's content of `TypedKey::Navigation`, Ctrl+navigation as `Shortcut`, rule 3 for navigation after navigation, and the single "wanted" flag)
- 0022 Mouse echo (Accepted; extends 0004, 0013 and 0014, supersedes nothing)
- 0023 What mouse echo says over a password field (Accepted; supersedes in part 0022: "role only" for a password field, and the order of its read steps 1 and 2)
- 0024 Mouse echo checks the range for password fields (Accepted; supersedes in part 0022 read step 4 and 0023's "0022 step 4 is unchanged"; partly superseded by 0031)
- 0025 Mouse echo reads LibreOffice text through IAccessible2 (Accepted; supersedes in part 0022: UI Automation as the only text source in its read order)
- 0026 Mouse echo speaks the value of an Edit with no Text pattern (Accepted; supersedes in part 0022 read step 5 "Element mode never reads a value" and the same sentence in 0023)
- 0027 Mouse echo reads LibreOffice words from version 25.2 on (Accepted; supersedes in part 0025: which child counts as the object itself, the order of its steps 5 and 6, and `NoChar` outside a document)
- 0028 Reading documents (Accepted; supersedes in part 0013: the `Kind::Reading` row's "no resume", and batch queueing for reading; partly superseded by 0031)
- 0029 Stepping keys for reading (Accepted; fills in the row 0014 left to 12.1, supersedes nothing; superseded in part by 0053)
- 0030 Following and highlighting the spoken word (Accepted; extends 0004, 0010 and 0013, supersedes nothing)
- 0031 The range guard searches the enclosing element for password fields (Accepted; supersedes in part 0024: the range's children in steps 3 to 5; and 0028's `READ_CHILDREN_MAX`)
- 0032 Scrolling to the word being read (Accepted; supersedes in part 0030: `ScrollIntoView(false)` on the word)
- 0033 Caret events while reading is followed (Accepted; supersedes in part 0030: "`None` changes nothing" and the caret rules deciding between a word and a caret; extends 0008)
- 0034 The view and the mark follow a step (Accepted; supersedes in part 0029: how `ReadingStep` reaches the queue; and 0030: OneCore's words for `Kind::Reading` only)
- 0035 The first read press in a new browser window (Accepted; supersedes in part 0028: "Anything else is `Nothing`", for a browser page that is not ready)
- 0036 Where reading starts on a scrolled web page (Accepted; supersedes in part 0028: the list of start points)
- 0037 The range guard also searches around a single character (Accepted; supersedes in part 0031: step 2's "No search" for one character)
- 0038 Caret speech stays inside the focused field and runs the range guard (Accepted; extends 0021 and 0031, supersedes nothing)
- 0039 Speech is on by default (Accepted; changes Invariant 6, supersedes nothing)
- 0040 The `tts` cargo feature stays (Accepted; supersedes nothing)
- 0041 A voice that cannot be used (Accepted; supersedes in part 0012: a voice the engine will not take, and the no-voices note)
- 0042 The launch line is not cut off by focus speech (Accepted; supersedes in part 0039: the line's kind, and 0013: the `Focus` row of the kind table)
- 0043 A spoken line at every start (Accepted; supersedes in part 0039: only a first launch says a line)
- 0047 "Blank" at the end of a web text box (Accepted; supersedes in part 0038: a unit that starts after the field's text ends is always `Outside`). 0044 to 0046 were deleted unmerged and are not reused.
- 0048 "Blank" at the end of a web text box, from the measured numbers (Accepted; supersedes in part 0047: the test for "blank")
- 0049 Reading goes on after a focus announcement that comes just after the read key (Accepted; supersedes in part 0028: a focus announcement pauses reading, for the first 2 s after the key; and 0035's consequence about that announcement)
- 0050 A blank web page is a document that cannot be compared (Accepted with the fix for B-021; supersedes in part 0035: the test for an empty document)
- 0051 A caret at the same place from another source is not a move (Accepted; extends 0008, adds to 0033, supersedes nothing)
- 0052 A caret off every monitor counts as no caret (Accepted; supersedes in part 0008: the first source with a non-empty rectangle wins)
- 0053 A step by word passes over a password field without a word (Accepted with the fix for B-016; supersedes in part 0029: a refused word inside a password field says "Part not read")
- 0054 Mouse echo never asks a .NET text box for the text at a point (Accepted with the fix for B-012; supersedes in part 0022: `RangeFromPoint` on every Text element; and 0026: the value only with no Text element)
- 0055 UIAccess in a separate release build (Accepted; extends 0004, supersedes nothing)
- 0056 Signing with a certificate in the owner's name (Accepted; supersedes nothing)
- 0057 An Inno Setup installer (Accepted; supersedes nothing)
- 0058 Sharpen text edges from their grey pixels (Accepted; supersedes in part 0006: a multi-pass pipeline as the next step if cleanEdge fails)
- 0059 Remove ClearType colour fringes (Accepted; supersedes nothing)
- 0061 Redraw text from its font, read through UI Automation (Accepted; supersedes in part 0006: text re-rendering is not an option)
- 0062 Draw the text with DirectWrite into a layer under the pointer (Accepted; extends 0002, needs 0061, supersedes nothing)
- 0063 Show redrawn text only where it matches the picture (Accepted; needs 0061 and 0062, supersedes nothing)
- 0064 Find the text in the view by walking the element tree (Accepted; supersedes in part 0061: reading by `GetVisibleRanges`, the rest of the window, the range guard for each line)
- 0065 A stricter check against the picture, and a second read after scrolling (Accepted; supersedes in part 0063: the limits, the blur, and when text is read again)
- 0066 Read links, find whole views by the page's boxes, no similar font (Accepted, auto: /flow:yolo, 2026-12-28; supersedes in part 0064: the holder, the nine points first, which boxes outside are walked, the order, links dropped; in part 0063 and 0065: the similar font; in part 0061: the nearest Document or Edit)
- 0067 How the text thread and the render thread work together (Accepted, auto: /flow:yolo, 2026-12-28; supersedes in part 0063 and 0065: when text is read again, the pixels kept; in part 0061: hung after one timeout; extends 0062)
- 0068 Check every part of a run, and put underlines where the page has them (Accepted, auto: /flow:yolo, 2026-12-28; supersedes in part 0063 and 0065: adds two tests to the check; in part 0061: the attributes; in part 0062: where the underline is drawn)
- 0069 Judge the text layer's speed at the monitor's own size (Accepted, auto: /flow:yolo, 2026-12-28; supersedes in part 0062: the size its 3 ms limit is judged at)
- 0070 Tell the browser's own zoom from the width of the longer texts (Accepted, auto: /flow:yolo, 2026-12-28; supersedes in part 0061 and 0062: the display's scale as the only one)
- 0071 Read on where a read was cut short, and undo the rounding of letter sizes (Accepted; supersedes in part 0066 and 0067: a cut read is not repeated, the area last read; in part 0062 and 0070: the reported size as the only one)
- 0072 Look into a tall box above the view for what hangs out of it (Accepted, approved with the fix for B-024, 2026-12-31; supersedes in part 0066: which boxes are walked)
- 0073 The toolbar stays on egui, with AccessKit on (Accepted, auto: /flow:yolo, 2026-12-31; extends 0004, supersedes nothing)
- 0074 How the toolbar behaves (Accepted, auto: /flow:yolo, 2026-12-31; extends 0005 and 0014 with Ctrl+Alt+Shift+C, supersedes nothing)
- 0075 How the toolbar looks (Accepted, auto: /flow:yolo, 2026-12-31; supersedes nothing)
- 0076 The view goes to the toolbar (Accepted, auto: /flow:yolo, 2026-12-31; extends 0004's event list, supersedes nothing)
- 0077 Clearview speaks its own toolbar (Accepted, auto: /flow:yolo, 2027-01-01; supersedes only "Panel events are dropped, not spoken" in 0015)
- 0078 The toolbar at high zoom (Accepted by your word in chat, 2027-01-01; supersedes in parts 0012, 0074 and 0076)
- 0079 The toolbar before the tester: names, Picture, Speech off, reset and About (Accepted by your word in chat, 2027-01-02; supersedes in part 0074)
- 0080 When there is no picture, the magnifier steps aside, says why and comes back (Accepted, auto: /flow:yolo, 2027-01-02; extends 0004 and 0009, supersedes nothing)
- 0081 The pointer stays in the view, and how the view follows (Accepted, auto: /flow:yolo, 2027-01-02; adds to 0007 and 0008, supersedes nothing)
- 0082 One running copy, a log file, no console window, and starting with Windows (Accepted, auto: /flow:yolo, 2027-01-02; supersedes in part 0057: the mutex that is not owned, a second copy may start, the console window stays)
