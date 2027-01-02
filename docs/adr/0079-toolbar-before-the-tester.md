# 0079: The toolbar before the tester: names, Picture, Speech off, reset and About

Status: Accepted (by the owner's word in chat, 2027-01-02)
Date: 2027-01-01
Item: 20.1 (Phase 20, M12)
Supersedes: in 0074, the rows Caret and Reading of the table, "Reading shows "Follow on" and is called "Reading, follow the word"", and Picture and text as an entry of the Menu. The rest stays

Built before it was Accepted, on the owner's word in chat on 2027-01-01 ("Keep going. Everything is before the tester").

## Context

- The review of the whole toolbar left five findings. The owner wants them fixed before the tester's week.
- "Reading" is on or off for following the word, not for reading aloud. Interpolation, Bilinear, Bicubic, Edge threshold, Caret, Rate and Detail are our words, not a user's.
- Picture and text, which a magnifier's user changes often, is two presses away in the Menu.
- With speech off the other Reader buttons are greyed, and still have the colour and the "On" of a button that works.
- There is no way back to the first settings, and nothing says which version runs. All tester builds so far are 0.1.0.

## Options

For the reset:

1. **Put back every setting.** At 14x with an inverted picture, the person who resets is left at 2x in bright colours and can't read how to undo it.
2. **Ask first, then put back every setting.** One more question, and the same result.
3. **Keep what the screen is seen with, reset the rest, and offer to undo it.**

## Decision

- **Names.** Reading is "Follow word", On or Off. Caret is "Text cursor", Windows' own word; its full name is "Speak text cursor moves". Interpolation is "Sharpness": Soft (Bilinear), Medium (Bicubic), Sharp, Smooth edges. Edge threshold is "Edge smoothing", Rate is "Speed", Detail is "How much it says". The names in the settings file and the code stay.
- **Picture**, with "and text" under it, is a button of the Magnifier tab beside Colour. It switches nothing, so it has no arrow and no on and off: a click on any part opens and closes its settings, and its name says "open" or "closed", as Menu's does. The window starts 142 points wider, so that the tab is still one row.
- **Speech off.** A button that can't be used has the colour of one that is off, and says "Speech off" under its name and to a screen reader. What it is set to is kept, and shows again with speech on.
- **Reset** is option 3, as Menu > Reset settings. Kept: the magnifier on or off, the zoom, the colour filter, and the toolbar's size and contrast. The page says so before the press. "Undo reset" stands beside it afterwards and has the focus; it is there until Clearview ends, and brings back all but those. A second reset that changes nothing does not take its place.
- **About**, in the Menu: the version, and the day and id of the commit, which build.rs asks git for. Without git there is only the version. It is a list, so the keyboard and the magnified view come to it.

## Consequences

- Two builds of the same version can be told apart in a tester's report.
- At Largest the Magnifier tab needs 2464 pixels for one row, and wraps on a smaller screen.
- After a reset a docked view is in full screen, and speech is on, as at the first start.
- "Undo reset" also takes back what was changed after the reset, except what is kept.
- A new setting is reset without anything to do, unless it is added to what is kept.
