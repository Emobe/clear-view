# Linux (X11 and Wayland): what it would need, and what exists

Date: 2027-01-02. Made by one research agent from web pages, published source files and specs, and a reading of this repository. Nothing was run on Linux or Windows.

How sure each claim is: **Read** (the source was opened and says so), **Reported** (a search summary or one person's word), **UNVERIFIED** (from memory, or the source could not be opened), **Our reading** (worked out here).

Words used:

- **X11**: the old Linux display system. Any program can look at the screen, the mouse and the keys.
- **Wayland**: the new one. A program sees only its own windows. Anything more needs the permission or help of the compositor.
- **Compositor**: the part of the desktop that puts all windows together on screen. Examples: Mutter (GNOME), KWin (KDE), cosmic-comp (COSMIC), Sway and Hyprland (wlroots-type, small desktops).
- **Portal**: a standard doorway through which a program asks the desktop for something, often with a question to the user.
- **AT-SPI**: the Linux accessibility interface, the counterpart of UI Automation.
- **Layer shell**: a Wayland add-on that lets a program place a panel or an overlay on top of everything.

## The short version

1. **X11 is going away.** GNOME 50 and Plasma 6.8 have no X11 login session. "X11 first, then Wayland" (docs/PRODUCT.md) should be looked at again.
2. **On Wayland, a full-screen magnifier like ours cannot be built well as an ordinary program.** It cannot hide the system pointer under a click-through overlay, and it cannot keep itself out of its own screen capture on most desktops.
3. **A docked magnifier (a panel along one edge) is possible** on KDE, COSMIC and wlroots-type desktops, because it never needs to capture the area under itself. Not on GNOME.
4. **KDE already has much of it**: zoom, five kinds of following, caret following (added 2025 to 2026), a sharp upscaler (6.7), zoom on one screen (6.9).
5. **GNOME has a magnifier with focus and caret following**, colour options and crosshairs. It has gaps and little of it is in the settings window.
6. **COSMIC has no caret or focus following.** People have asked. This is a real gap.
7. **Following the caret or focus from outside is hard on Wayland**: AT-SPI gives places inside the window, not on the screen.
8. **Orca is a strong, active screen reader** that now works much better on Wayland. Writing a second Linux screen reader has little value. Working with Orca has more.
9. Our core logic (`cv-core`) would carry over well. The Windows backend (about 17,700 lines) would not: Linux needs its own, and some shared code needs changes (DirectX only, no X11/Wayland window support switched on, speech interface inside a Windows crate).
10. **Nothing needs doing now** except a few cheap habits. Before any Linux code, spend an afternoon trying the built-in magnifiers at 10x.

## Which desktops still have X11

| Desktop or system | State at 2027-01-02 | Sure? |
|---|---|---|
| GNOME 50 (18 March 2026) | No X11 session. X11 programs run through XWayland | Reported ([search results citing Wikipedia](https://en.wikipedia.org/wiki/Mutter_(software)); [GNOME 50 notes](https://release.gnome.org/50/) do not mention it) |
| Ubuntu 26.04 LTS | Ships GNOME 50, so no X11 desktop session | Reported ([linuxconfig](https://linuxconfig.org/how-to-install-x11-on-ubuntu-26-04)) |
| KDE Plasma 6.7 (June 2026) | Last release with an X11 session | Read ([KDE developer post](https://planet.kde.org/david-edmundson-2026-06-02-ex-11-prepping-for-plasmas-last-x11-supported-release/)) |
| KDE Plasma 6.8 (14 October 2026) | X11 session removed | Read ([announcement](https://kde.org/announcements/plasma/6/6.8.0/)) |
| RHEL 10 and later | X.org server removed | Reported ([Red Hat blog](https://www.redhat.com/en/blog/rhel-10-plans-wayland-and-xorg-server)) |
| RHEL 9 | X.org still there, deprecated | Reported (same) |
| Linux Mint 27 (December 2026), Cinnamon 6.8 | Both sessions supported; X11 still the default | Reported ([Linuxiac](https://linuxiac.com/linux-mint-27-officially-released-with-full-wayland-support/)) |
| Mint Xfce and MATE editions | X11 only | Reported (same search) |
| XLibre (a community fork of the X server) | Used by some small distributions | Reported ([Linuxiac](https://linuxiac.com/xlibre-marks-its-first-anniversary-with-stable-25-1-xserver-release/)) |
| Debian 13, Fedora spins with Xfce or MATE, Xubuntu | Probably X11 still | UNVERIFIED |

Our reading: X11 will live on for years in Mint, Xfce, MATE and older long-support systems. But it is no longer where new users of GNOME or KDE are.

## Existing magnifiers

| Tool | Modes and zoom | Colour | Follows | Quality | State |
|---|---|---|---|---|---|
| GNOME Shell | Full screen, half screen, lens | Invert lightness, saturation, brightness and contrast per colour | Pointer, focus, caret | Smooth scaling | In GNOME; little changed |
| KDE KWin Zoom | Full screen, per screen; up to 100x | Separate invert and colour-blind effects | Pointer, caret | Sharp upscaler; pixel grid from 15x | Very active |
| KDE KWin Magnifier | A box around the pointer | none found | Pointer | plain | In KWin |
| COSMIC | Full screen | Filters exist apart from zoom (UNVERIFIED) | Pointer only | not checked | Young, active |
| Cinnamon, MATE | Built-in magnifier (Cinnamon); mate-magnus or similar (MATE) | not checked | not checked | not checked | UNVERIFIED |
| Compiz Enhanced Zoom | Full screen zoom | with other plugins | Pointer, focus (UNVERIFIED) | smooth | Old, X11 only |
| Hyprland | Full screen, 1x to 10x (wiki) | none in zoom | Pointer | Smooth or blocky | Active |
| Sway | no zoom found | - | - | - | Long-standing [request](https://github.com/swaywm/sway/issues/2781) |
| niri | built-in zoom not confirmed | - | - | - | UNVERIFIED |
| xzoom | A window showing part of the screen | none | Pointer | blocky | Very old, X11 (UNVERIFIED) |
| KMag | A window | invert (UNVERIFIED) | Pointer, focus (UNVERIFIED) | plain | No picture on Wayland ([bug 438912](https://bugs.kde.org/show_bug.cgi?id=438912), Reported) |
| Magnus | A small window | not checked | Pointer | plain | Last push October 2024 ([repository](https://github.com/stuartlangridge/magnus), Read) |
| hyprmag, wooz, wayloupe | Small tools for wlroots or niri | none or little | Pointer | plain | [hyprmag](https://github.com/SIMULATAN/hyprmag); [wooz](https://github.com/negrel/wooz) archived July 2026 (Reported); [wayloupe](https://github.com/jmylchreest/wayloupe) |

### GNOME Shell magnifier

- Settings (Read, [schema](https://github.com/GNOME/gsettings-desktop-schemas/blob/master/schemas/org.gnome.desktop.a11y.magnifier.gschema.xml.in)): mouse tracking and focus tracking default to "proportional", caret tracking to "centered", zoom default 2x, lens mode, crosshairs (colour, thickness, length, opacity), invert lightness, saturation, brightness and contrast per colour.
- [Help page](https://help.gnome.org/gnome-help/a11y-mag.html) (Read) offers zoom, screen position, crosshairs and colour. A user [comment](https://www.mail-archive.com/desktop-bugs@lists.ubuntu.com/msg823264.html) says focus and caret tracking cannot be changed in the settings window (Reported).
- How it follows (Read, [magnifier.js](https://github.com/GNOME/gnome-shell/blob/main/js/ui/magnifier.js)): it listens to AT-SPI, asks for positions **inside the window**, and adds the focused window's position, which only the compositor knows. It accepts only events from the focused control of the active window. This is the key lesson for us.
- What users report: caret following broke in GNOME 47 ([issue 7984](https://gitlab.gnome.org/GNOME/gnome-shell/-/work_items/7984), Reported; the site refused automated reading, so its present state is unknown). Old wrong-place bugs on Wayland were [fixed in 43](https://www.mail-archive.com/desktop-packages@lists.launchpad.net/msg712759.html) (Reported). A third-party [extension](https://github.com/errestan/enhanced-zoom) exists because some GTK 3 dialogs and text boxes at their end are not followed in GNOME 51 (Reported).
- [GNOME 51 notes](https://release.gnome.org/51/) do not mention the magnifier (Read).

### KDE Plasma (KWin)

- Settings in today's source (Read, [zoom.kcfg](https://github.com/KDE/kwin/blob/master/src/plugins/zoom/zoom.kcfg)): mouse tracking mode, caret tracking (off by default), focus delay 350 ms, pixel grid from 15x, sharp upscaler (on by default), zoom all screens (off by default).
- Caret following comes from the **input method** channel: the program tells the compositor where its text cursor is (Read, [textcarettracker.cpp](https://github.com/KDE/kwin/blob/master/src/plugins/zoom/textcarettracker.cpp); [merge request](https://invent.kde.org/plasma/kwin/-/merge_requests/8094), September 2025). Our reading: programs that do not report it are not followed.
- The same source file has no setting for following keyboard focus. [KDE's documentation](https://docs.kde.org/trunk_kf6/en/plasma-desktop/kcontrol/kcmaccess/index.html) is reported to list one. Check on a real 6.8 machine.
- Changes in 2025 and 2026:
  - Sharp "pixel-perfect" zoom, 6.3 ([report](https://www.webpronews.com/kde-releases-pixel-perfect-kde-plasma-6-3/), Reported).
  - Caret tracking on Wayland, 6.5 (Reported).
  - A mode that keeps the pointer in the middle of the screen, 6.6 ([KDE blog](https://blogs.kde.org/2026/01/03/this-week-in-plasma-new-year-new-accessibility-features/), Reported).
  - Caret tracking obeys the chosen tracking mode, 6.6.2 ([KDE blog](https://blogs.kde.org/2026/02/28/this-week-in-plasma-vietnamese-lunar-calendar-and-rounder-highlights/), Read).
  - Upscaling filter that sharpens at high zoom, 6.7 ([KDE blog](https://blogs.kde.org/2026/05/02/this-week-in-plasma-background-apps-and-zoom-up-scaling/), Read).
  - Faster upscaler ([Phoronix](https://www.phoronix.com/news/KDE-Plasma-6.9-More-Performance), Reported) and zoom on one screen by default, 6.9 ([KDE blog](https://blogs.kde.org/2026/12/19/this-week-in-plasma-end-of-year-goodies/), Read).
- What users say: the built-in zoom is liked more than KMag; some want only a part of the screen magnified ([bug 438912](https://bugs.kde.org/show_bug.cgi?id=438912), Reported).

### COSMIC

- A magnifier with view movement "on edge", "centred" or "continuously", a small overlay and shortcuts (Read, [config source](https://github.com/pop-os/cosmic-comp/blob/master/cosmic-comp-config/src/lib.rs)). Super plus scroll ([System76, February 2025](https://system76.com/blog/post/cosmic-alpha-6-big-leaps-forward/), Read).
- Asked for and open: [following the caret](https://github.com/pop-os/cosmic-settings/issues/2106) (July 2026, no maintainer reply, Read), and [keeping zoom per screen](https://github.com/pop-os/cosmic-comp/issues/2900) (Read).

### Hyprland, Sway, niri

- Hyprland: zoom factor, a rigid or loose follow, and blocky or smooth ([wiki](https://wiki.hypr.land/configuring/core/config-options/), Reported). One reported quirk: moving to another monitor resets zoom.
- Sway has no built-in zoom that we found. niri: not confirmed.

### What users say, overall

Little first-hand material from 2026 was found. Reported themes: following the caret or focus is unreliable or hidden in settings (GNOME), missing (COSMIC); small tools do not work on Wayland; the pointer is hard to find on a large screen ([forum post](https://discourse.ubuntu.com/t/no-key-combo-for-visually-locating-cursor-in-wayland/71188)).

## Orca, the Linux screen reader

- Versions: 49.0 (September 2025), 50.0 (14 March 2026), 51.0 (14 September 2026), 51.2 (21 November 2026) (Read, [NEWS](https://github.com/GNOME/orca/blob/main/NEWS)). Written in Python. Needs AT-SPI 2.60 or newer and GTK 3 ([README](https://github.com/GNOME/orca/blob/main/README.md), Read).
- Typing echo (Read, [settings list](https://github.com/GNOME/orca/blob/main/docs/gsettings-schemas.md)): key echo, character, word and sentence echo, with switches for letters, numbers, punctuation, space, modifier, function, action and navigation keys.
- Windows and controls (Read, [command names](https://github.com/GNOME/orca/blob/main/src/orca/cmdnames.py)): says focus changes; commands for the title bar, status bar, "Where am I" (basic and detailed), "flat review" (reading the window by lines and words), say all.
- Also: braille, mouse review, sleep mode per program, a D-Bus remote control, user extensions (51), profiles.
- 2025 to 2026: redesigned settings window, global settings, language switching, **mouse review on Wayland** ([GNOME 50 notes](https://release.gnome.org/50/), Read).
- Speech: speech-dispatcher by default; experimental [Spiel](https://github.com/project-spiel) with eSpeak and Piper voices (Read, README).
- Wayland keys: a D-Bus interface, `org.freedesktop.a11y.KeyboardMonitor`, lets Orca hear and grab keys. It is in Mutter 48 and KWin 6.4 and later, and only the owner of the name `org.gnome.Orca.KeyboardMonitor` may use it ([security write-up](https://linnemanlabs.com/posts/hello-my-name-is-orca/), May 2026, Read). Sway has an [open proposal](https://github.com/swaywm/sway/pull/9331) (Reported). AT-SPI gained support for it in 2.55.90 and a pointer-moved signal in 2.59.90 ([NEWS](https://github.com/GNOME/at-spi2-core/blob/main/NEWS), Read).
- Our reading: our program must not take Orca's name to get keys. That would be a trick, and it would break Orca.

## What our program would need

### Screen capture

| Where | How | Permission question | Can it leave our own window out? |
|---|---|---|---|
| X11 | Read the root window with shared memory (XShm), told of changes by XDamage | None | **No** such switch known (UNVERIFIED). See below |
| GNOME Wayland | ScreenCast portal, pictures through PipeWire (the Linux media pipe) | Yes; can be remembered with a restore token | No way found |
| KDE Wayland | Same portal, or KDE's private protocol | Yes | 6.6 added "hide from screen recording" per window |
| COSMIC | `ext-image-copy-capture`, or portal | Portal asks; direct protocol may not | No |
| Sway, Hyprland, niri | `ext-image-copy-capture` or the older `wlr-screencopy` (not niri for the new one) | Usually none | No, or a black box |

- Portal details (Read, [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html)): the pointer can be hidden from the picture, drawn into it, or sent separately as data (position and shape). Restore tokens work once and are renewed each time.
- Support tables (Read): [ext-image-copy-capture](https://wayland.app/protocols/ext-image-copy-capture-v1) works in COSMIC, Hyprland, Sway, labwc and others, **not** KWin, Mutter or niri. [wlr-screencopy](https://wayland.app/protocols/wlr-screencopy-unstable-v1) is deprecated, works in Sway, Hyprland, niri, **not** KWin, Mutter or COSMIC.
- KDE exclusion: [merge request 8442](https://invent.kde.org/plasma/kwin/-/merge_requests/8442) (Read) hides marked windows from screencasts, not clearly from screenshots. Whether the area behind shows through, and whether it works on a layer-shell overlay, is **not confirmed**. One project [reports](https://github.com/malik05051/DLSS5-NeuralScreen-Linux/pull/10) that it does.
- niri and Hyprland can block a window from capture, but draw a **black box** there ([niri docs](https://github.com/YaLTeR/niri/blob/main/docs/wiki/Configuration%3A-Window-Rules.md), Read; Hyprland [pull request 16638](https://github.com/hyprwm/Hyprland/pull/16638) to leave it out instead was closed, not merged, Read). A black box is useless to a full-screen magnifier.

### Overlay window: on top, click-through, not captured

| Where | On top | Click-through | Not captured |
|---|---|---|---|
| X11 | Override-redirect window (the window manager leaves it alone) or the composite overlay window | Yes, empty input shape (XShape / XFixes) | Hard |
| KDE, COSMIC, Sway, Hyprland, niri | Layer shell, "overlay" layer | Yes, empty input region | Only KDE, unconfirmed |
| GNOME Wayland | **Not possible** for an ordinary program | Input region exists, but the window cannot be kept on top | Not possible |

- Layer shell support (Read, [table](https://wayland.app/protocols/wlr-layer-shell-unstable-v1)): KWin 6.7, COSMIC, Sway, Hyprland, niri yes; **Mutter no**. Why GNOME leaves it out: our reading is that GNOME wants panels and overlays to be part of its shell, as extensions. No maintainer statement was opened (UNVERIFIED).
- X11 self-capture is the main X11 problem. Reading the root window includes our own overlay, so we would magnify our own picture. The composite extension can give each window's picture separately ([spec](http://www.x.org/archive/current/doc/compositeproto/compositeproto.txt), Read: only one program may take over drawing manually, normally the compositor already has). Ways out, all our reading, none tested:
  - a. Take each window's picture and put them together ourselves, leaving ours out. Large work.
  - b. Ask the X server to scale a part of the screen to the monitor (RandR transform, as `xrandr --scale` does). No overlay and no capture, but only simple filtering. UNVERIFIED how the pointer behaves.
  - c. Live inside the compositor (Compiz and KWin did this).

### The system pointer

- X11: hide it with XFixes `HideCursor`, read its picture with `GetCursorImage` ([spec](http://www.x.org/archive/current/doc/fixesproto/fixesproto.txt), Read), read its position directly. All easy.
- Wayland: a program can hide the pointer **only while the pointer is over its own window** ([`wl_pointer.set_cursor`](https://gitlab.freedesktop.org/wayland/wayland/-/blob/main/protocol/wayland.xml), Read). A click-through overlay is never "under the pointer" for input. So the real pointer stays visible, drawn at its real place, on top of the magnified picture. Our reading: **two pointers, one of them wrong**. No ordinary program can fix this.
- Position on Wayland: through portal cursor data, or the cursor session of `ext-image-copy-capture` (position relative to the captured picture; [spec](https://wayland.app/protocols/ext-image-copy-capture-v1), Read). Enough to follow, but only as fast as those messages come (UNVERIFIED).

### Global hotkeys

| Where | Way | Notes |
|---|---|---|
| X11 | `XGrabKey`, XInput2 raw events | Simple. Raw events also give the lone-Ctrl silence key |
| KDE, GNOME 48+, Hyprland | [GlobalShortcuts portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html) (Read) | We suggest keys; the user confirms and may change them. Support is Reported ([ArchWiki](https://wiki.archlinux.org/title/XDG_Desktop_Portal)) |
| COSMIC, Sway, niri | No portal support found | The user binds keys in the compositor to run a command of ours. So we would need a way to send commands to a running copy |
| Lone Ctrl, typing echo | Not in the portal | Only the screen reader key interface above, which is meant for Orca |

### Caret, focus and text

- AT-SPI2 over D-Bus (the Linux message bus) gives focus, names, roles, states, caret moves, text and character boxes. GTK, Qt, Firefox and Chromium support it in varying degrees; some need a setting switched on (the Orca README says Chromium looks for Orca by name, Read).
- Rust: [atspi](https://docs.rs/crate/atspi/latest) 0.30.0 (May 2026) on [zbus](https://crates.io/crates/zbus) 6.12.0 (December 2026). [Odilia](https://github.com/odilia-app/odilia) is a screen reader written in Rust with these, still marked beta (Reported).
- **Positions**: on Wayland a program does not know where its own window is, so AT-SPI answers are relative to the window ([example report](https://github.com/isac322/kwin-mcp/issues/51), Reported). An outside magnifier cannot turn that into a screen place, except by asking each compositor in its own private way (KWin scripts, Sway or Hyprland commands). GNOME does it inside the shell.
- Password rule: AT-SPI has a "password text" role (UNVERIFIED). Our rule "can't tell counts as password" must be carried over and re-proved per toolkit.
- Newton is a new Wayland accessibility design by Matt Campbell, built around [AccessKit](https://github.com/AccessKit/accesskit) ([June 2024 update](https://blogs.gnome.org/a11y/2024/06/18/update-on-newton-the-wayland-native-accessibility-project/); [2025 report](https://blogs.gnome.org/tbernard/2025/04/11/gnome-stf-2024/) says the protocol is not yet strictly defined; Reported). No sign it is usable in 2027.

### Speech

| Part | What | Licence | Source |
|---|---|---|---|
| speech-dispatcher | The standard speech service; we talk to it over a local socket | Server mostly GPLv2, C client LGPL-2.1+ (Reported) | [project](https://github.com/brailcom/speechd) |
| Rust client | [ssip-client-async](https://crates.io/crates/ssip-client-async) 0.19.0 (June 2025) | check before use | crates.io (Read) |
| espeak-ng | Small, robotic, many languages | GPL-3.0 (Reported) | [project](https://github.com/espeak-ng/espeak-ng) |
| Piper | Natural offline voices | Now GPL-3.0 at [piper1-gpl](https://github.com/OHF-Voice/piper1-gpl); old MIT repository archived October 2025 (Reported). Voice files have their own licences (UNVERIFIED) | |
| Spiel | Newer speech interface, experimental in Orca | not checked | [project](https://github.com/project-spiel/libspiel) |

Our reading: talking to speech-dispatcher as a separate service keeps GPL code out of our program. Bundling Piper or espeak-ng would not. Have a lawyer or the licence texts decide before shipping. Word-by-word progress (for the reading mark) needs checking per voice (UNVERIFIED).

### Redrawn text

- Our method: ask UI Automation for text, font and place; draw the letters large with DirectWrite; check them against the captured picture.
- Linux: AT-SPI can give text and text attributes (font name and size) where the toolkit fills them in (UNVERIFIED per toolkit). Drawing would use FreeType or a Rust text library. The exact match against the picture depends on each toolkit's font settings.
- Needs screen positions, so the Wayland problem above applies. Our reading: **XL**, X11 only at first, or not at all. The KDE sharp upscaler is a different answer to the same wish.

### Settings window (egui)

- egui and eframe run on X11 and Wayland. Our workspace turns default features off and does not switch on the `x11` or `wayland` ones, so Linux would need them added in our Cargo.toml ([eframe features](https://github.com/emilk/egui/blob/main/crates/eframe/Cargo.toml), Read, current main branch; our reading for the effect).
- AccessKit has a Unix adapter that speaks AT-SPI ([README](https://github.com/AccessKit/accesskit), Read), so Orca should read our toolbar. We already ask eframe for its `accesskit` feature; that it works on Linux was not tried.
- "Always on top" and "bring to front" are not allowed to ordinary Wayland programs (UNVERIFIED in detail). The hotkey that brings the toolbar back would need rework.

### Packaging

- Flatpak runs a program in a closed box. It gives Wayland or X11 access by permission ([docs](https://docs.flatpak.org/en/latest/sandbox-permissions.html), Read) and passes a filtered accessibility bus through ([source](https://github.com/flatpak/flatpak/blob/main/common/flatpak-run-dbus.c), Read).
- Our reading: portals work well in Flatpak. Reading **other** programs through AT-SPI, reaching speech-dispatcher and private compositor protocols need extra permissions or may fail. Start with a plain package (deb, rpm, AppImage), Flatpak later.
- A compositor plugin or GNOME extension cannot be a Flatpak.

## Possible from outside, or only inside the compositor?

"Outside" means an ordinary program. All rows are our reading of the facts above.

| Need | X11 | GNOME Wayland | KDE Wayland | COSMIC | wlroots-type |
|---|---|---|---|---|---|
| Capture the screen | Yes | Yes, with question | Yes, with question | Yes | Yes |
| Full-screen zoom without seeing itself | Hard | No | Maybe | No | No |
| Hide the system pointer | Yes | No | No | No | No |
| Docked panel | Yes | No | Yes | Yes | Yes |
| Follow the pointer | Yes | Yes (cursor data) | Yes | Yes | Yes |
| Follow caret and focus | Yes (AT-SPI) | Inside only | Private KDE way | No known way | Private way per desktop |
| Global hotkeys | Yes | Portal | Portal | Compositor binding | Portal on Hyprland, else binding |
| Speech of windows, controls | Yes | Yes | Yes | Yes, where AT-SPI works | Yes |
| Typing echo, lone Ctrl | Yes | Reserved for Orca | Reserved for Orca | Not checked | Mostly no |

### Write a plugin, or help an existing project?

| Desktop | Best way | Why |
|---|---|---|
| GNOME | Send fixes to GNOME Shell's magnifier, or a shell extension | Only code inside the shell can do it. Extensions use private parts that change between versions |
| KDE | Send fixes to KWin | Already close to what we want, very active. A separate C++ effect must be rebuilt for each KWin release ([effect version number](https://github.com/KDE/kwin/blob/master/src/effect/effect.h) is 0.237, Read) |
| COSMIC | Add caret and focus following to cosmic-comp | Open request, written in Rust, our `Tracker` idea fits (check licences before sharing code) |
| wlroots-type | A docked or windowed tool of our own, or nothing | Each compositor differs; few low-vision users are likely there (UNVERIFIED) |
| X11 | Our own program | Everything is allowed, but the user base is shrinking |
| Speech | Help Orca, or configure it from our settings | Orca already does windows, controls and typing |

## Our code: what fits, what would change

Line counts: cv-platform-win about 17,700; cv-core 18,900; cv-magnifier 6,600; app 8,900; cv-tts 2,600 (counted today, including tests).

### Fits as it is

- `cv-core`: view maths (`geometry`), following rules (`Tracker`), typing gate, reading session, speech queue, wording, hotkey table as data, `CoreEvent`. No Windows types.
- `CaptureSource` (cv-magnifier/src/capture.rs): `next_frame`, `switch_output`, `reconnect`. A PipeWire or X11 source fits behind it.
- `OverlayHost` handing out raw window and display handles: wgpu (our drawing library) accepts Wayland and X11 handles.
- The capture loop, the shaders (WGSL is portable) and most of `Magnifier::tick`.

### Would need changing

| Where | Problem | Size |
|---|---|---|
| cv-magnifier/src/gfx.rs `dx12_instance` | Only DirectX 12. Needs Vulkan or OpenGL on Linux | S |
| Root Cargo.toml | eframe without `x11` or `wayland` features | S |
| `PointerSource::position` | Assumes a program can always ask. On Wayland it comes with capture data | M |
| `OverlayHost::apply_layout`, `set_system_cursor` | Promise that the system cursor is hidden in full screen. Wayland cannot keep it. Needs "what can this host do" | M |
| `Layout::Docked` | On Linux the panel would reserve space (layer-shell exclusive zone), unlike [ADR 0007](../adr/0007-docked-overlay.md). Pan window needs rethinking | M |
| `ScreenPoint`, `OutputInfo.idx` | Physical pixels of one virtual screen; index means a DXGI output. Wayland has scale factors per screen and names | M |
| `cv-tts` | The portable `SpeechBackend` trait and speech thread live in a Windows crate; the thread waits on Windows handles | M |
| `AppId.exe` | Program names and no-echo lists are Windows ones ("notepad.exe") | S |
| `CoreEvent` sources | `CaretSource` and event shapes were designed around UI Automation and MSAA (`#[non_exhaustive]` helps) | S to M |
| app | `compile_error!` off Windows; calls `platform::` functions directly that a Linux crate must copy one by one | M |

**A correction to [ADR 0004](../adr/0004-platform-abstraction.md):** it expects a Linux backend to be "a new crate implementing three traits plus hotkeys". Since then the backend has grown caret, focus, hover, reader and redrawn-text threads, typing input and window helpers, none behind a trait. A Linux backend is several times that sentence. The ADR did say the Wayland questions were left open.

### Do not do this on Windows now (it would block Linux later)

1. Put rules or wording into cv-platform-win. Keep them in cv-core (already an invariant).
2. Let Windows ideas into cv-core or cv-magnifier: window handles, process ids as the only identity, DXGI numbers, ".exe" names in new logic.
3. Add features that only work if the system pointer can be hidden, or if the pointer position can be asked at any instant, without naming them as host abilities.
4. Add new uses of cv-tts types from app or cv-core that assume SAPI or OneCore.
5. Depend on DirectX-only shader tricks.
6. Assume that focus and caret always give screen coordinates. Let "inside window X" be possible later.

## Sizes and order

S = days, M = 1 to 2 weeks, L = 3 to 8 weeks, XL = months. Rough, our reading, for part-time work with the same way of working; treat as ranking, not as dates.

| Piece | Size |
|---|---|
| Keep the habits above | none |
| Try built-in magnifiers (no code) | S |
| Renderer and build changes so cv-core and cv-magnifier compile on Linux | S to M |
| X11 full-screen backend (capture without self, overlay, pointer, hotkeys) | XL |
| X11 or Wayland docked magnifier | L |
| AT-SPI caret and focus events for the tracker | L |
| Speech through speech-dispatcher | M |
| Window, control and typing speech on Linux | L to XL |
| Global shortcuts portal | M |
| GNOME Shell extension adding what is missing | M to L |
| Caret and focus following in cosmic-comp | M to L |
| Redrawn text on Linux | XL |

Suggested order, if Linux happens:

1. **Find out whether it is needed** (test A below).
2. Decide the shape with a new ADR: (a) improve the built-in magnifiers, (b) our own docked magnifier on KDE, COSMIC and wlroots, (c) our own full screen on X11 only. Our recommendation today: (a) first.
3. Make the shared crates build on Linux in the gate (cheap, stops drift).
4. Speech-dispatcher backend, only if Orca is not enough.
5. Then whatever the ADR chose.

## Cheap first tests

**Test A (about an afternoon, no code). Is there a gap worth filling?** In virtual machines or live USB sticks: KDE Plasma 6.8 and GNOME 51 (and COSMIC if wanted). Set zoom to 10x. Switch on caret following. Type in a browser, a text editor and an office program; Tab through a settings window; open a menu; switch on Orca with typing echo. Write down what is not followed and what is hard to see. Virtual machines may draw slowly, so judge following, not smoothness.

**Test B (1 to 3 days, small throwaway program). The biggest technical unknown:** on KDE, can a click-through layer-shell overlay that is marked "hide from screen recording" capture what is **behind** itself? Draw a half-transparent overlay, capture the screen, save one frame. Move the pointer and see how many pointers appear.

- Picture shows what is behind, and one can live with or solve the pointer: a KDE full-screen magnifier is possible.
- Otherwise: full screen on Wayland means working inside the compositor. Stop planning a separate program.

## What this means for our program

- **Keep now**: the six habits above. No other Windows work changes. No Linux code before Windows is done (PRODUCT already says so).
- **Rethink before Linux starts**: the "X11, then Wayland" order in docs/PRODUCT.md. X11 gives the easiest backend for the fewest future users.
- **Be honest with users**: the Windows design (a full-screen overlay magnifier with its own pointer) does not carry over to Wayland.
- **Where we could add something real**: caret and focus following in COSMIC; gaps in GNOME's following; settings that are easy to reach for low-vision users; one place to set magnifier and Orca together. Our tested "tracker" rules and wording are the part worth carrying over.

## Not found or not checked

- Cinnamon, MATE, Compiz, xzoom, KMag and Magnus features in detail; niri built-in zoom; Wayfire zoom.
- Whether KDE's "hide from screen recording" works on layer-shell overlays and shows what is behind.
- Whether KDE 6.8 follows keyboard focus when zoomed.
- The present state of GNOME Shell issues (gitlab.gnome.org refused automated reading; not worked around).
- Any statement by GNOME on why layer shell is not supported.
- A first-hand account from a low-vision Linux user of daily work at high zoom.
- X11 ways to keep the overlay out of the capture (not tested).
- AT-SPI quality per program (browsers, LibreOffice), password role, text attributes.
- Licences of Piper voices and of the Rust speech crates.
- Debian, Fedora spins and Ubuntu flavours: which still ship X11.
- Several "Reported" version numbers come from search summaries of mixed quality.

## Sources

All opened or searched on 2027-01-02. Links are next to the claims above. Main primary sources:

- GNOME: [50 notes](https://release.gnome.org/50/), [51 notes](https://release.gnome.org/51/), [magnifier.js](https://github.com/GNOME/gnome-shell/blob/main/js/ui/magnifier.js), [magnifier settings schema](https://github.com/GNOME/gsettings-desktop-schemas/blob/master/schemas/org.gnome.desktop.a11y.magnifier.gschema.xml.in), [help](https://help.gnome.org/gnome-help/a11y-mag.html), [at-spi2-core NEWS](https://github.com/GNOME/at-spi2-core/blob/main/NEWS)
- Orca: [NEWS](https://github.com/GNOME/orca/blob/main/NEWS), [README](https://github.com/GNOME/orca/blob/main/README.md), [settings](https://github.com/GNOME/orca/blob/main/docs/gsettings-schemas.md), [command names](https://github.com/GNOME/orca/blob/main/src/orca/cmdnames.py)
- KDE: [zoom.cpp](https://github.com/KDE/kwin/blob/master/src/plugins/zoom/zoom.cpp), [zoom.kcfg](https://github.com/KDE/kwin/blob/master/src/plugins/zoom/zoom.kcfg), [textcarettracker.cpp](https://github.com/KDE/kwin/blob/master/src/plugins/zoom/textcarettracker.cpp), [6.8](https://kde.org/announcements/plasma/6/6.8.0/), KDE blog posts linked above
- COSMIC: [zoom config](https://github.com/pop-os/cosmic-comp/blob/master/cosmic-comp-config/src/lib.rs), issues [2106](https://github.com/pop-os/cosmic-settings/issues/2106) and [2900](https://github.com/pop-os/cosmic-comp/issues/2900)
- Specs: [wayland.xml](https://gitlab.freedesktop.org/wayland/wayland/-/blob/main/protocol/wayland.xml), [layer shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1), [image copy capture](https://wayland.app/protocols/ext-image-copy-capture-v1), [screencopy](https://wayland.app/protocols/wlr-screencopy-unstable-v1), [ScreenCast](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html) and [GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html) portals, [XFixes](http://www.x.org/archive/current/doc/fixesproto/fixesproto.txt), [Composite](http://www.x.org/archive/current/doc/compositeproto/compositeproto.txt)
- Crate versions from crates.io: [atspi](https://crates.io/crates/atspi), [zbus](https://crates.io/crates/zbus), [ashpd](https://crates.io/crates/ashpd) 0.14.3 (portals), [pipewire](https://crates.io/crates/pipewire) 0.10.1, [x11rb](https://crates.io/crates/x11rb) 0.14.0 (X11), [smithay-client-toolkit](https://crates.io/crates/smithay-client-toolkit) 0.21.1 (Wayland, layer shell), [ssip-client-async](https://crates.io/crates/ssip-client-async)
