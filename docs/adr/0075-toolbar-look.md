# 0075: How the toolbar looks

Status: Accepted (auto: /flow:yolo, 2026-12-31)
Date: 2026-12-31
Item: 15.2 (Phase 15, M8)
Supersedes: none

## Context

- PRODUCT.md: big icons with text labels, readable with low vision, and a high contrast option. Nothing of ZoomText's icons, branding or artwork is copied.
- egui's own fonts have thin letters. Windows 10 and 11 have [Segoe UI Semibold](https://learn.microsoft.com/en-us/typography/font-list/segoe-ui).
- WCAG 2.2 asks 7 to 1 for text at level AAA and 3 to 1 for the parts and states of a control ([1.4.6](https://www.w3.org/WAI/WCAG22/Understanding/contrast-enhanced.html), [1.4.11](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html)).
- Windows says whether a contrast theme is on through [`HIGHCONTRASTW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-highcontrastw), `SPI_GETHIGHCONTRAST`.

## Options

For contrast themes:

1. **Our own high contrast colours, switched on by hand or while a Windows contrast theme is on.**
2. **The Windows theme's own colours.** Fits the desktop, but any of its pairs may be unreadable on our buttons, and can't be tested.
3. **By hand only.** Someone with a contrast theme on has to find it first.

For sizes: a size for each part, or one scale for the whole window.

## Decision

Option 1, and one scale for the whole window.

- **Colours**: three palettes, each a constant: dark and light, chosen by the Windows app theme as today, and high contrast (black, white, yellow for on, cyan for the focus). Text has at least 7 to 1 and lines, the focus ring and on against off at least 3 to 1; a unit test holds all of them.
- **Never colour alone**: a button's state also stands under its name in words.
- **`toolbar_contrast`**, saved: Automatic (first), On, Off. Automatic is on while a Windows contrast theme is on. cv-platform-win reads that; app asks at the start and when the toolbar comes to the front, and never polls.
- **`toolbar_size`**, saved: Normal (first), Large (1.5 times), Largest (2 times), as egui's zoom factor, so text, icons, settings and gaps grow together and stay sharp. Buttons that no longer fit wrap to the next line. Normal: buttons 132 by 98 points, wide enough for "Docked bottom", labels 18, the line under them 17, the zoom number 28, and nothing smaller.
- Both are under Menu > Toolbar size and contrast. Old settings files load the first choices.
- **Font**: Segoe UI Semibold, read from the Windows fonts folder at the start by cv-platform-win. It is not shipped. Without it egui's font stays.
- **Icons**: our own, drawn in code as lines and shapes in the button's text colour. No picture files.
- **Focus**: one ring, 3 points wide, around whatever has the keyboard focus, drawn on the window and not on the button. All controls get it from one place, egui's own ones too.
- The colours of the magnified picture are not touched: the colour filter goes over the toolbar as over everything.

## Consequences

- With the Inverted filter on, the high contrast colours are inverted too.
- A Windows contrast theme switched on while the toolbar is in front shows the next time it comes to the front.
- Largest on a small screen gives two or three rows of buttons, and scrolls when that is not enough.
