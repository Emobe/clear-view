# Toolbar prototype (roadmap 15.1)

2026-12-31, by Claude. Throwaway code on branch `proto/15.1-toolbar` (`crates/cv-platform-win/examples/toolbar_proto.rs`), never merged. egui and eframe 0.36.2 with the `accesskit` feature on, which brings accesskit_winit 0.32.2 and accesskit_windows 0.32.1.

**Not seen on your desktop.** Two ways were used: `egui_kittest`, which runs the real egui code without a window, and the window on a hidden desktop of its own with a second program asking UI Automation about it (`toolbar_proto -- check`). No key was sent to your desktop, no hotkey was registered, and no screen reader was started.

## What works

| Question | Answer | How |
|---|---|---|
| Can every control be reached by keyboard? | Yes: Tab goes through them in the order they are drawn, and round again. Space and Enter press a button, Up and Down change the spin box | kittest |
| Does Windows see name, role and state? | Yes, see below | hidden desktop |
| Can UI Automation use the controls? | Yes: Toggle on Colour, Invoke on the arrow, and SetValue 5 on the zoom box all worked | hidden desktop |
| Does the settings area open inside the window? | Yes, and it shows as a group with its controls inside, if the group is named before its children are drawn | both |
| Esc | Closes the area and puts the focus back on its arrow; the second Esc minimises the window | both |
| Back from minimised | `ShowWindowAsync(SW_RESTORE)` from another thread restores it, three times out of three, and it answers UI Automation again | hidden desktop |

What UI Automation said, title bar left out:

```
'Menu' button, invoke
'Tabs' tab
  'Magnifier' tab item, selected
  'Reader' tab item
'Magnifier' tool bar
  'Zoom' spin button, 2 in 1 to 20, value '2.0x', focus
  'Zoom 1x' button, toggle off
  'Colour' button, toggle on
  'Colour settings, open' button, invoke
'Colour settings' group
  'Inverted' radio button, selected
  'Greyscale' radio button
```

## Found, to handle in the product

- egui takes the focus off every control on Esc. The toolbar has to put it back itself.
- Clicking with the mouse gives a button no focus in egui, so after a mouse click the focus stays where the keyboard left it.
- The spin box uses a number while it is typed: "10" sets 1x first. egui's `update_while_editing(false)` waits for Enter or for the focus to leave.
- egui's colour picker opens in a popup with a square to drag in. That can't be used by keyboard.
- egui's own fonts have thin letters. Segoe UI Semibold, read from Windows, is much easier to read.
- The arrow has no expanded or collapsed state (no such pattern in accesskit_windows 0.32.1), so its name says it.
- A label beside a control is one more thing in the tree with the same name ("Zoom" text and "Zoom" spin button).

## Not known

- **Whether Windows always lets the hotkey bring the window to the front.** `SetForegroundWindow` returned false on the hidden desktop, as it must there: that desktop is never the one in front. Microsoft allows it for [the process that received the last input event](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow), and a [registered hotkey counts](https://devblogs.microsoft.com/oldnewthing/20090226-00/?p=19013). Yours to try, in 15.5's Verify list, with a program run as administrator in front too.
- How it feels at 1x and 10x, and what Narrator says.

To try the prototype yourself: `git switch proto/15.1-toolbar`, then `cargo run -p cv-platform-win --example toolbar_proto`. Close clear-view first.

# What Windows says about the finished toolbar (roadmap 18.2)

2027-01-01, by Claude. The real toolbar in an eframe window on a hidden desktop of its own, and a second program that asked UI Automation about it: both tabs, every settings area and every page of the Menu. Throwaway code, not committed. Keys were posted to that window only. Saved settings, hotkeys and a voice were not used. **Narrator was not run**, so how it all sounds is yours to hear: the checklist is in the PR of milestone 18.

Found right: every button, tab, choice, slider, number box and check box has a name, a kind and a state; the order is the order on the screen; greyed controls say so; Toggle, Invoke and Select work.

Found wrong, and fixed:

| What | Now |
|---|---|
| "Hotkeys" gave "1" without "of 15": AccessKit tells Windows the size only for some kinds of list | 1 of 15 |
| Edge threshold was 0.10000000149011612 | 0.1, and the slider has the text beside it ("300 ms") as its value |
| The name of a slider or a group was in the tree a second time, as text | once |
| "On" and "Off" were a button's description beside its pressed state, and "Full screen" beside the name "Window, full screen" | once |
| The scroll bar had no name | "Scroll bar" |
| A page of the Menu did not say its own name in Clearview's speech: it has the same id as the Menu it replaces | says it |
| The sentence about Automatic contrast stood after its choices | before them |

Left as it is: the arrows beside the buttons say "open" or "closed" in their names, because accesskit_windows 0.32.1 has no expanded state; each number has a slider and a box, so two stops for Tab.

Clearview's own speech was checked there too, as text: what it would say for each key, in a real window with real frame times.
