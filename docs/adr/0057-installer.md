# 0057: An Inno Setup installer

Status: Accepted
Date: 2026-12-27
Item: 6.3 (built by 6.6)
Supersedes: none

## Context

UIAccess needs the exe in a folder only administrators can write (ADR 0055), so copying it by hand (roadmap 1.7) is not enough.

- What ships is one exe with a static C runtime. Settings are in `%APPDATA%\clear-view`.
- Windows cannot replace a running exe. Killing Clearview runs no clean-up code (STATUS Finding 9), so an installer must not kill it (PRODUCT principle 2).
- A UIAccess exe cannot be started with a plain process start: error 740 (measured, ADR 0055). It has to go through the shell.
- The app's packages carry MIT, Apache-2.0, MPL-2.0, OFL and other licences (`cargo metadata`); several require their notices to be shipped.
- The overlay's capture exclusion needs Windows 10 2004, build 19041 ([SetWindowDisplayAffinity](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)).

## Options

1. **Inno Setup 7.1.1** (2026-10-28). One script, one setup exe, uninstaller included, signs both through signtool. The [licence](https://jrsoftware.org/files/is/license.txt) allows any use for free; commercial users are asked to buy one. Lock-in low.
2. **WiX 7** (MSI). Better for company roll-outs, which nobody asked for. More to write, and its [fee terms](https://docs.firegiant.com/wix/osmf/) must be accepted before a build, even when no fee is due.
3. **MSIX.** Clean install and removal, but UIAccess support was not found in the docs, and settings and the console would need checking again.
4. **A PowerShell install script.** Nothing to install, but no uninstall entry, and script blocking and SmartScreen make it hard for the people this is for.

NSIS is like option 1 with more hand-written code. No option breaks an Invariant.

## Decision

Recommendation: **option 1.** New file `installer/clearview.iss`:

- `AppId={{B7FF1A4B-2EFB-45BC-BE8F-B79080D05866}`, never changed. `AppName=Clearview`; `AppVersion` passed in by the script from crates/app/Cargo.toml.
- `DefaultDirName={autopf}\Clearview`, `DisableDirPage=yes` (another folder would lose UIAccess), `PrivilegesRequired=admin`.
- `ArchitecturesAllowed=x64compatible and not arm64` (Arm is untested), `ArchitecturesInstallIn64BitMode=x64compatible`, `MinVersion=10.0.19041`.
- Files: `clear-view.exe` (already signed), `LICENSE`, `THIRD-PARTY.txt`. One Start menu shortcut. No desktop icon, no start with Windows, no file types, no PATH.
- `AppMutex=ClearviewRunning`, `CloseApplications=no`: setup and uninstall ask the user to close Clearview and go on when it is closed. They never close or kill it.
- Last page: "Start Clearview", ticked; flags `postinstall nowait skipifsilent shellexec runasoriginaluser`.
- Uninstall leaves the settings folder. The uninstaller may run as another administrator, whose settings folder is a different one.
- `SignTool` signs setup and uninstaller with 0056's command. Without a thumbprint the directive is left out.

**In the app.** cv-platform-win gets `pub fn mark_running()`, called once in main.rs after `set_dpi_awareness`. It makes the named mutex `ClearviewRunning` (`CreateMutexW`, not owned, default security) and keeps the handle until the process ends. On failure: one `[system]` line, and the app goes on. It does not stop a second copy from starting; that is not decided here. Every build does this, tester builds too.

**In `scripts/build-release.ps1`.** After signing the exe: make `THIRD-PARTY.txt` with `cargo-about` (0.9.3, a tool you install once, not a dependency); a licence outside the accepted list stops the script. Run Inno's `ISCC.exe`, then `signtool verify` on `target\dist\Clearview-<version>-setup.exe`. A missing tool stops the script with its download address. The script installs nothing itself.

**Tests.** Gate, plus: with `mark_running` called, `OpenMutexW` finds the name (cv-platform-win test).

**Verify (you), 6.6:**
1. Install, start from the last page and from the Start menu: `uiaccess yes` both times.
2. Install again while it runs: setup asks, waits, and goes on after you close it. Settings are kept.
3. Uninstall: folder and shortcut gone, settings still there.

**6.7 (you), clean Windows 11, online:** `EnableSecureUIAPaths` is 1 or absent; the points above; ADR 0055's Verify list; once as administrator and once as a standard user. The standard user gets `medium+` and no admin apps; that is Windows' rule, not a bug. 13.3 can be done in the same sitting.

## Consequences

- Easier: one file to hand out; update by running the new one.
- Harder: someone who needs 10x has no magnifier while an update runs. It is short, and Windows Magnifier (Win and Plus) can cover it. The page that offers the download has to say so.
- The console window stays: that was your decision for tester builds (1.7), because you would be there. For the public it is a black window that quits the app when closed. Changing it needs its own decision, since closing it is one of the clean exits.
- No updates from inside the app and no winget entry.
- Revisit: if the console goes; for Arm; if someone needs an MSI.
