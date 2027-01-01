# 0078: The toolbar at high zoom

Status: Accepted (by the owner's word in chat, 2027-01-01)
Date: 2027-01-01
Item: 19.1 (Phase 19, M11)
Supersedes: in 0076, "`rect`: the focused control"; in 0074, for the filters, the place and the sliders, "The arrow keys go to the next and choose it", and "A colour is therefore a row of named colours plus red, green and blue sliders"; in 0012, the voice's name in the list, "each labelled with its engine". The rest of the three stays

## Context

- At 14x, docked over 75% of a 2560x1440 screen, the view is 183 by 77 pixels. That is the owner's own setting. A big button is 132 by 98.
- `Tracker` centres a control that fits in the middle 60% of the view, and else puts its left and top edge at 20% of the view (0008). So on a big button the view shows the icon and the upper half of the name; on a slider a bar without its name, its number and mostly its handle; on a line of the hotkeys list the keys and not what they do. Worked out from real screenshots of milestone 18, not seen in a running magnifier.
- egui's slider moves by its step for an arrow key, has no Page Up or Page Down, and rounds the saved number to the step. The steps were therefore 1: 700 presses for a hover delay of 300 to 1000 ms.
- Pointer settings are 19 stops for Tab: every slider is two (bar and number), and each colour has three sliders.
- Going through the colour filters with the arrow keys shows each on the whole view: None to Greyscale comes past Inverted. The same for the docked edges.
- This PC has 16 voices. 11 names begin with "Microsoft", and all end in the engine's name.
- Windows' trackbar moves by a small step for the arrow keys and a large one for Page Up and Page Down ([About Trackbar Controls](https://learn.microsoft.com/en-us/windows/win32/controls/trackbar-controls)). In a toolbar, W3C's pattern for a group of choices is that the arrow keys only move and Space chooses ([Radio Group](https://www.w3.org/WAI/ARIA/apg/patterns/radio/)).

## Options

1. **The toolbar says which part of a control has to be seen, and is laid out so that this part is small.** `Tracker` and every other program stay as they are.
2. **Change `Tracker` to go to the middle or the end of a big control.** It changes focus following in every program, and still does not know where the words are.
3. **Make the buttons smaller.** Worse at low zoom, and still too big at 20x.

## Decision

Option 1.

- **The view goes to the words.** `ToolbarFocus` carries the part of the control that says what it is and how it is set: on a big button the name and the line under it, without the icon; on a slider the name and the number. A control that sets no such part is shown whole, as before. The focus ring stays around the whole control.
- **The hotkeys list** has two lines for each hotkey: what it does, and under it the keys.
- **A slider** has its name on top, and under it the number box and then the bar. The number box is its one stop for Tab and works as the zoom box does: type a number, or Up and Down for a step; Page Up and Page Down for a large one. A step adds to the number and never rounds it. The bar is for the mouse, and is left out of what a screen reader sees.
- **A colour** is the row of named colours plus "Custom colour", last. Only with that chosen, or with a colour that has no name, are the red, green and blue numbers there. Choosing it keeps the colour as it is.
- **Choices that change the whole screen**, the colour filter and the window's place: the arrow keys move, and Space, Enter or a click chooses. A line above says so. Leaving the group without choosing changes nothing, and Tab comes back to the chosen one. All other groups choose with the arrow keys, as in Windows.
- **Voices**: named without "Microsoft" and without the language; "Hazel", and "Hazel Desktop" for the other engine's. The engine is added only when two would be called the same. First those in the Windows display language, always with the one that is chosen or speaking; the rest after a press on "More voices", named with their language.
- **Menu** pressed while one of its pages is open goes back to the Menu's entries; pressed on the entries it closes. Esc stays as it is.

## Consequences

- A test goes through every control at the owner's 14x and fails when the words are not in view. New controls are held to it.
- Arrow keys behave in two ways in the toolbar. The line above the group says which, and the chosen dot stays where it was.
- A filter or edge that is only passed is no longer remembered as the last one.
- Settings with sliders get taller, so they scroll sooner at Largest.
- A screen reader finds a spin button and no slider; the name, number and range are the same.
- Above about 15x in a docked view this size, the longest names are cut at the end again.
