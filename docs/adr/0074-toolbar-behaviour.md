# 0074: How the toolbar behaves

Status: Accepted (auto: /flow:yolo, 2026-12-31)
Date: 2026-12-31
Item: 15.2 (Phases 15 and 17, M8 and M9)
Supersedes: none; extends 0005 and 0014 with one hotkey

## Context

- PRODUCT.md "Toolbar (M8 to M10)": Menu, then tabs; a split button toggles on click and opens its settings from the arrow; Esc minimises, a hotkey brings it back; no dead buttons, empty tabs hidden, no setting lost.
- Your decisions (2026-12-31): Ctrl+Alt+Shift+C brings it back; a second press of 1x goes back to the last zoom.
- The panel writes back only the fields it changed (`apply_changes`), so a hotkey pressed meanwhile is not undone. That stays.
- winit's `focus_window` fakes an Alt key press and does nothing while the window is minimised. egui drops the focus on Esc.

![The layout, a mock-up](../prototypes/toolbar-layout-mockup.png)

## Options

1. **Settings in popups under their button**, as ZoomText does. egui draws popups inside the window, so they are cut off at its edge, and the picture of the window at 10x jumps.
2. **Settings in one area inside the window, under the buttons.** The window grows and shrinks with it.
3. **Settings in a second window.** Two windows to find at 10x.

## Decision

Option 2.

### Layout

- Top row: Menu, then the tabs that have something in them. Second row: the tab's buttons. They wrap when the window is narrow. Under them at most one settings area. If the window can't be tall enough, everything under the tabs scrolls; Menu and the tabs stay in place.
- Menu opens the same way, as an area with its entries. A Menu entry that has settings shows them in the area's place.
- The tabs come from one list in cv-core, in PRODUCT.md's order: Magnifier, Reader, and later Tools. The chosen tab is marked by its shape too: it is joined to the line under the tabs and has a bar.
- The window keeps its title bar and stays on top. Its title is "Clearview". Closing it ends Clearview, as closing the panel does; so does Menu > Exit. It starts shown, as the panel does.

### What a click does

| Button | Click | Under its name | Settings (arrow) |
|---|---|---|---|
| Magnifier | on or off | On, Off | none |
| Zoom | type, Up and Down, − and + | the number | none |
| 1x | to 1x; at 1x, back to the last zoom | none | none |
| Window | full screen, or docked at the last edge | Full screen, Docked top | full screen and the four edges, panel size, which monitor |
| Colour | none, or the last filter | None, Inverted | none and the three filters |
| Pointer | real shape, or circle | Real shape, Circle | shape, size, outline, two colours |
| Focus | `follow_focus` | On, Off | none |
| Speech | on or off | On, Off | voice, volume, rate, detail, Test voice, Stop |
| Typing echo | off, or the last mode | the mode | the modes |
| Mouse echo | off, or the last mode | the mode | the modes, hover delay |
| Caret | `tts_caret_echo` | On, Off | none |
| Reading | `tts_read_follow` | Follow on, Follow off | step unit, highlight, its colour and thickness |

- A click never opens or closes settings, and the arrow never changes one.
- **Remembered, and saved**: the last filter that is not None (first: Inverted), the last docked edge (first: Top), the last typing echo mode (first: Characters), the last mouse echo mode (first: Word). They follow the setting wherever it is changed: click, settings area, hotkey, or an older settings file.
- **1x** remembers the zoom it left, and only then: stepping down to 1x with the hotkey remembers nothing, because the last zoom would be 1.5x. At 1x with nothing remembered it goes to 2x. The button shows as on at 1x.
- Up, Down, − and + use the zoom hotkeys' steps. A typed number counts on Enter or when the focus leaves, not digit by digit; Esc drops it.
- With speech off, Typing echo, Mouse echo, Caret and Reading are greyed, as in the panel.
- Which tabs and buttons there are, and what a click does, come from cv-core's rules, where they are tested. Buttons, tabs and entries appear in the step that builds them.

### For screen readers

- On and off is the button's toggle state, and its name does not change. Window and Pointer switch between two things, so they have no on and off, and the name says which: "Window, docked top". What stands under the name is also the button's description, unless it only repeats the name or the state. Reading shows "Follow on" and is called "Reading, follow the word", because reading aloud works with its hotkey either way.
- The tabs are tabs in a tab list, the buttons are in a tool bar with the tab's name, a settings area is a group with its heading as name.

### Keyboard

- Tab and Shift+Tab go through everything in the order it is drawn; the arrow keys move too, except in a slider or the zoom box; Space and Enter press.
- Ctrl+Tab and Ctrl+Shift+Tab go to the next and previous tab from anywhere in the toolbar. On the tab row Left and Right do the same, with the focus going along. After the last tab comes the first.
- A group of choices is one stop for Tab, as in Windows: the chosen one. The arrow keys go to the next and choose it.
- The list of hotkeys is one stop too, and the arrow keys go through its lines, so it can be read at any zoom without the mouse.
- Opening settings with the keyboard puts the focus on their first control, which in a group of choices is the chosen one. A click with the mouse puts the focus on what was clicked.
- **Esc**: first drops a number that is being typed, then closes the settings area, with the focus back on its arrow (Menu: on Menu), then minimises. One press, one step: Enter, Space and Esc held down count once, so that nothing flashes on and off.
- No control needs a mouse. A colour is therefore a row of named colours plus red, green and blue sliders, in place of egui's colour picker.

### The hotkey

- `Action::ShowToolbar` on Ctrl+Alt+Shift+C, not a speech key, after the zoom keys in `DEFAULT_BINDINGS`. A failed registration is reported like the others (0005).
- app gives cv-platform-win the raw window handle. On the hotkey thread, which has just had the key and so may take the foreground: `ShowWindowAsync(SW_RESTORE)` if minimised, then `SetForegroundWindow`. Never winit's `focus_window`. Neither waits for the main thread.
- The focus goes to the control that had it last, at first the Magnifier button. If the toolbar is already in front, the hotkey only moves the view there (0076).
- Esc and Menu > Minimise minimise; Windows then puts the program before it in front. Whatever changes a setting outside the toolbar wakes it with `request_repaint`, minimised or not.

## Consequences

- Ctrl+Alt+Shift+C is taken from other programs while Clearview runs.
- A split button is two stops for Tab.
- Going to None or Full screen with the arrow keys comes past other filters or edges, and the last one passed is then the remembered one. A click on the button goes there directly and remembers the right one.
- An area that is open moves nothing but the window's lower edge, so a button stays where it was at 10x.
- The old panel's controls stay under Menu > All settings until 17.4, when each has its own place.
