# 0082: One running copy, a log file, no console window, and starting with Windows

Status: Accepted (auto: /flow:yolo, 2027-01-02)
Date: 2027-01-02
Item: 21.5, 21.6 (Phase 21, M13)
Supersedes: in 0057, "not owned" for the mutex, "It does not stop a second copy from starting" and "The console window stays". Its installer does not change

## Context

- Started twice, Clearview runs twice: two overlays, two voices, and hotkeys that fail for the second.
- The console window is a black window that quits the program when it is closed. It was kept for the tester builds because the owner would be there (1.7).
- Without a console every `eprintln!` line is lost, and with it the only way to see what went wrong at the tester's. The owner's test scripts read those lines from a redirect.
- Nothing starts Clearview with Windows, and it always starts off. Someone who needs 10x has to find the program and then the hotkey, unmagnified.

**What was checked.**

- [`CreateMutexW`](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createmutexw): a name without a prefix belongs to the session, so two users signed in at once each get their own. The system closes the handle when the process ends, also after a crash.
- [`AllowSetForegroundWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-allowsetforegroundwindow): a process the user just started may pass its right to the front on to another.
- [`GetStdHandle`](https://learn.microsoft.com/en-us/windows/console/getstdhandle): a program without a console has no standard handles unless its parent gave it some. `SetStdHandle` changes them, and `GetFileType` tells a file or pipe from a console. Rust's `eprintln!` asks `GetStdHandle` at every write (std/src/sys/stdio/windows.rs, Rust 1.99).
- [`SetConsoleCtrlHandler`](https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler): it is never told about signing out in a program that loads user32.dll. [`WM_ENDSESSION`](https://learn.microsoft.com/en-us/windows/win32/shutdown/wm-endsession) is.
- [The `Run` key](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys): a command of at most 260 characters, not in Safe Mode, and Windows may start it late.

## Options

For a second start: (1) two copies, as today; (2) the second ends in silence; (3) the second brings up the first's toolbar and ends.

For finding the first: (1) look for its window by title, which a folder window named Clearview also has; (2) a named event the first waits for.

For the log: (1) a logging crate and a change to some hundred lines; (2) point the standard error handle at a file.

For starting with Windows: (1) the `Run` key; (2) the Startup folder, with the same delay; (3) Task Scheduler, which is reliable and needs COM code; (4) registering as an assistive technology, which also covers the sign-in screen and needs an elevated installer.

## Decision

Option 3, 2, 2 and 1.

**One copy.** The first thing main does after the DPI call. The mutex is `ClearviewRunning`, the name ADR 0057 gives the installer, and the main thread owns it until the process ends. A second start signals the event `ClearviewShowToolbar`, after passing on its right to the front, and waits up to 5 s for one of three things:

- the first answers: the second ends. The first did what Ctrl+Alt+Shift+C does (ADR 0074).
- the first ends, because it was just being closed: the second takes its place and starts normally.
- neither: the first is stuck. A message box says that Clearview is already running and does not answer, and how to end it in Task Manager. Then the second ends.

A first copy that was started as administrator can't be asked, so that is the third case too. A first copy whose window does not respond does not answer either. When the mutex can't be made at all, one line is logged and the program starts.

**The console.** Release builds have none (`windows_subsystem = "windows"`). Debug builds keep it, and with it Ctrl+C. The ways out of a release build are the toolbar, Task Manager and signing out. On `WM_ENDSESSION` the overlay's window shows the system cursor again and ends its loop.

**The log.** At the start, when the standard error handle is not a console, a file or a pipe, it is pointed at `%LOCALAPPDATA%\clear-view\clear-view.log`. So a redirect works as before in every build, and a debug build writes to its console. The file of the last run is kept as `clear-view.old.log`. The first line has the version, the build, the date and the time. At 5 MB the file is put aside in the same way and a new one begins, so the two never take more than about 10 MB. Menu > About names the folder.

**Nothing typed, spoken or read reaches it.** The lines already follow that rule (Invariant 10). A panic is the one exception: Rust prints the text a bad string index was for. In release builds a panic now logs its thread, its place in the code, and its text only when that is fixed in the code.

**Start with Windows.** A switch in the Menu, on a new page "Starting", off by default. On writes the value `Clearview` with the quoted path of this exe under `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`; off deletes it. Nothing is kept in settings.json: the switch shows what the registry says, read when the page opens, and is on only when the value names this exe. A path that would make the command longer than 260 characters is refused, and the page says so. When Windows' own list of startup apps has it switched off (Settings, Apps, Startup), the page says that too. That list is not documented, so it is only read, never written. ADR 0057's installer still does nothing about it.

**Start magnified.** A saved setting `start_magnified`, off by default, on the same page. At the start it sets `enabled`, which itself stays unsaved. The overlay comes up with the first good picture (ADR 0080), so a start that goes wrong leaves a usable desktop.

Reset settings puts "Start magnified" back to off. It leaves "Start with Windows", which is a setting of Windows.

## Consequences

- A second click on the icon is now a way to find the toolbar.
- A tester can send a file. It holds names of programs and folders and places on the screen. Only its first line has a time.
- A failed start before the log is open still leaves no trace.
- `cargo run --release` shows nothing in the terminal: read the log file, or redirect.
- Windows may start it some seconds after signing in. If that is too late for the tester, Task Scheduler or registering is the next step (docs/research/08 section 7).
- An exe that is moved no longer starts with Windows, and the switch shows off.
- Not known: whether a UIAccess build starts from the `Run` key. It needs a signed one (6.5a).
