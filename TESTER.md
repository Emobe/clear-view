# clear-view: tester build 0.1.0

A screen magnifier. This is an early test version: fullscreen magnification, following the mouse.

## Starting it

Double-click `clear-view.exe`. Two windows open:

- the **toolbar** ("Clearview"), which stays on top
- a black **console window** with text in it. Leave it open. Closing it quits clear-view.

The magnifier always starts **off**. Turn it on with the hotkey below or the Magnifier button.

## Hotkeys

Hold **Ctrl + Alt + Shift** and press:

| Key | Does |
|---|---|
| **Z** | Magnifier on / off |
| **Up arrow** | Zoom in |
| **Down arrow** | Zoom out |
| **C** | Bring the toolbar back to the front, also when it is minimised |

Zoom goes from 1x to 20x. Below 4x each press changes it by 0.5, from 4x up by 1.

## Speech

clear-view speaks: the window and control you move to, what you type, the word under the mouse.

Speech is **on** the first time you start clear-view. It says: "Clearview speech is on. Control, Alt, Shift, S switches speech off." You hear that once, on the first start only. At every later start with speech on it says "Clearview on.", so you know it is running.

- **Ctrl + Alt + Shift + S** switches speech off, and on again. The choice is remembered.
- Pressing **Ctrl** on its own stops what is being spoken.
- If you used an earlier test version, speech stays as you left it. If it was never switched on, press Ctrl + Alt + Shift + S once.

## Toolbar

The Magnifier button and the zoom are on it. **1x** goes to normal size, and back to your last zoom when you press it again. All other settings are in **Menu**, then **All settings**. Tab and Shift+Tab move between the controls, Space or Enter presses one, and Esc closes what is open and then minimises the window. Ctrl + Alt + Shift + C brings it back.

**Window**, **Colour**, **Pointer** and **Focus** each switch one thing: full screen or a panel on one edge, the colour filter, the real pointer shape or a circle, and whether the view follows the keyboard. The arrow beside Window, Colour and Pointer opens their settings.

Is the toolbar too small? **Menu**, then **Toolbar size and contrast**: Large and Largest make everything on it bigger, and **High contrast** makes it black with yellow.

Under All settings:

- **Zoom** and **Follow speed** sliders
- **Window**: full screen, or a magnified panel on one edge of the screen, and how big that panel is
- **Colour filter**: none, inverted, greyscale, greyscale + inverted
- **Interpolation**: how the zoomed picture is smoothed. Bicubic is the default; try Sharp for crisper edges, or Smooth edges for rounded diagonals. With Smooth edges, the Edge threshold slider sets how alike two colours must be to count as one shape.
- **Sharpen text edges**: crisper letters at high zoom, with Bilinear or Bicubic. **Strength** sets how much; turn it down if thin strokes look broken. If letters look coloured with it on, switch on **Remove colour fringes from text** as well.
- **Remove colour fringes from text**: takes the purple, blue and orange edges off letters. It works with every Interpolation choice. Small coloured details, such as icons, can look a little duller.

Settings are saved automatically and come back next time.

## Quitting

Close the toolbar, or choose **Menu**, then **Exit**. The console window closes with it, and the mouse pointer and taskbar go back to normal.

If it ever stops responding: Ctrl + Shift + Esc opens Task Manager; end **clear-view.exe**.

## Mouse echo in LibreOffice

Mouse echo reads words in LibreOffice from version 25.2 on. Older versions only say the window's name.

## Things to tell us

Anything that's hard to read, hard to find, slow, jumpy, or missing compared with ZoomText. Which ZoomText hotkeys you miss.

---

## For whoever installs it

- Build with plain `cargo build --release`, with no `RUSTFLAGS` set (it would drop the static C runtime from `.cargo/config.toml`).
- Copy `target\release\clear-view.exe` and this file to any folder on the tester's machine. Nothing else is needed.
- Settings live in `%APPDATA%\clear-view\settings.json`. Delete it to go back to defaults.
- Not signed. Copied from a USB stick it normally runs straight away; if Windows SmartScreen appears, choose "More info", then "Run anyway".
