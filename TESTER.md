# clear-view: tester build 0.1.0

A screen magnifier. This is an early test version. It magnifies the screen around the mouse, and it can read aloud.

## Starting it

Double-click `clear-view.exe`. The **toolbar** ("Clearview") opens and stays on top.

Start it again while it runs, and it only brings the toolbar back to the front.

The magnifier starts **off**. Turn it on with the hotkey below or the Magnifier button. To have it on from the start, see **Starting** in the Menu.

## Hotkeys

Hold **Ctrl + Alt + Shift** and press:

| Key | Does |
|---|---|
| **Z** | Magnifier on / off |
| **Up arrow** | Zoom in |
| **Down arrow** | Zoom out |
| **C** | Bring the toolbar back to the front, also when it is minimised |

The other hotkeys, for speech and reading, are on the toolbar: **Menu**, then **Hotkeys**.

Zoom goes from 1x to 20x. Below 4x each press changes it by 0.5, from 4x up by 1.

## Speech

clear-view speaks: the window and control you move to, also on its own toolbar, what you type, the word under the mouse.

Speech is **on** the first time you start clear-view. It says: "Clearview speech is on. Control, Alt, Shift, S switches speech off." You hear that once, on the first start only. At every later start with speech on it says "Clearview on.", so you know it is running.

- **Ctrl + Alt + Shift + S** switches speech off, and on again. The choice is remembered.
- Pressing **Ctrl** on its own stops what is being spoken.
- If you used an earlier test version, speech stays as you left it. If it was never switched on, press Ctrl + Alt + Shift + S once.

## Toolbar

Tab and Shift+Tab move between the controls. Space or Enter presses one. In a group of choices the arrow keys choose, except for the colour filter and the window's place: there they only move, and Space chooses. A number goes up and down with the Up and Down keys, in bigger steps with Page Up and Page Down, or you type it. Ctrl+Tab goes to the other tab. Esc closes what is open, and then minimises the window. Ctrl + Alt + Shift + C brings it back.

Every button switches one thing with a click, except Picture, which opens its settings. Some have an arrow beside them, which opens theirs.

Tab **Magnifier**:

- **Magnifier**: on and off.
- **Zoom**: type a number, use Up and Down, or press − and +. **1x** goes to normal size, and back to your last zoom when you press it again.
- **Window**: full screen, or a magnified panel on one edge of the screen. Settings: which edge, how big the panel is, and whether it moves to the monitor being magnified.
- **Colour**: no filter, or your last one. Settings: inverted, greyscale, greyscale inverted.
- **Picture** and text: how sharp the zoomed picture and its text are.
  - **Sharpness**: Medium is the default. Soft is smoother, Sharp has crisper edges, and Smooth edges rounds the diagonals. With Smooth edges, Edge smoothing sets how alike two colours must be to count as one shape.
  - **Sharpen text edges**: crisper letters at high zoom, with Soft or Medium. **Strength** sets how much; turn it down if thin strokes look broken. If letters look coloured with it on, switch on **Remove colour fringes from text** as well.
  - **Remove colour fringes from text**: takes the purple, blue and orange edges off letters. It works with every Sharpness. Small coloured details, such as icons, can look a little duller.
  - **Redraw text from its font**: from 2x zoom, text in Brave, Chrome and Edge is drawn again at the zoomed size, so it stays sharp.
  - **Follow speed**: how fast the view goes after the mouse.
- **Pointer**: the real pointer shape or a circle. Settings: size, outline and colours. Custom colour lets you set any colour by its red, green and blue.
- **Focus**: when it is on, the view goes to the control you move to with the keyboard.

Tab **Reader**:

- **Speech**: on and off. Settings: voice, volume, speed, how much it says, and a test. With speech off, the buttons beside it do nothing and say so.
- **Typing echo**: says what you type. Settings: characters, words or both.
- **Mouse echo**: says the word or line under the mouse pointer when it rests, or the button or icon when there is no text. Settings: which, and how long it has to rest.
- **Text cursor**: the arrow keys, Home, End, Page Up and Page Down say the character, word or line you come to in a text box. Not in windows run as administrator.
- **Follow word**: when it is on, the view follows the word while a document is read aloud. Ctrl + Alt + Shift + R reads aloud either way. Settings: what a reading step is, and how the word is marked.

**Menu**:

- **Toolbar size and contrast**: Large and Largest make everything on the toolbar bigger. High contrast makes it black with yellow.
- **Hotkeys**: all of them, and whether one does not work because another program uses it.
- **Starting**: two switches, both off at first. **Start with Windows** starts clear-view some seconds after you sign in. If you move `clear-view.exe`, switch it on again. **Start magnified** puts the magnifier on as soon as clear-view starts, at the zoom you used last.
- **Reset settings**: puts the settings back to how they were at first. The view goes to full screen and speech comes on. Your zoom, colour filter, and toolbar size and contrast stay; your own pointer and word colours go back too. **Undo reset** brings yours back, until you exit Clearview.
- **About**: the version and the build. Please send both when you report something. It also names the folder with the log files.
- **Minimise** and **Exit**.

Settings are saved automatically and come back next time.

## Quitting

Close the toolbar, or choose **Menu**, then **Exit**. The mouse pointer and taskbar go back to normal.

If it ever stops responding: Ctrl + Shift + Esc opens Task Manager; end **clear-view.exe**.

## Mouse echo in LibreOffice

Mouse echo reads words in LibreOffice from version 25.2 on. Older versions only say the window's name.

## When something goes wrong

If Windows gives clear-view no picture of the screen, or the graphics card stops, the magnifier steps aside so that you can use the screen. It says why, and comes back by itself. The toolbar shows the reason too.

Please send us the two log files from the folder `%LOCALAPPDATA%\clear-view`: `clear-view.log` is from this run and `clear-view.old.log` from the one before. They hold no text you typed or that was read to you. They do hold names of programs and folders.

## Things to tell us

Anything that's hard to read, hard to find, slow, jumpy, or missing compared with ZoomText. Which ZoomText hotkeys you miss.

---

## For whoever installs it

- Build with plain `cargo build --release`, with no `RUSTFLAGS` set (it would drop the static C runtime from `.cargo/config.toml`).
- Copy `target\release\clear-view.exe` and this file to any folder on the tester's machine. Nothing else is needed.
- Settings live in `%APPDATA%\clear-view\settings.json`. Delete it to go back to defaults.
- Not signed. Copied from a USB stick it normally runs straight away; if Windows SmartScreen appears, choose "More info", then "Run anyway".
