# Driving clear-view from a script

This is the setup Claude uses to run a Verify list by hand: start the app with its log switches, press keys, move the pointer, open Notepad and browsers, and read what the app logged. It was written on 2026-12-24 after a run that lost a lot of time to window placement and other setup trouble.

It only ever runs when the owner asks for a test and says to start. It takes over the keyboard and pointer while it runs, so keep your hands off both until it prints its last line.

## How to use it

1. `cargo build` (and whatever other exe the list needs).
2. `pwsh -NoProfile -File scripts\verify\selftest.ps1`. About a minute. Every line must say PASS. A FAIL is a broken setup, not a bug in clear-view: look it up under "Known failures" and fix the setup before testing anything.
3. Write the test for the item as a script that dot-sources `lib.ps1`, in this shape:

```powershell
. "$PSScriptRoot\lib.ps1"
try {
  Start-Verify                         # settings backup, Notepad on the stage
  Start-CvRun 'b015' @{ tts_mouse_echo = 'Word' }   # settings for the run, app, magnifier on
  Focus-Notepad; Seg 'caret-right'; Send-Keys @('Right'); Wait 700
  Focus-Notepad; $ms = Start-Browser 'brave' (Page-Url 'password.html') 'cv-password'
  $n = Log-Count; Seg 'brave-read'; RKey
  if (-not (Wait-Log '^\[read\] session \d+ starts' $n 6000)) { 'no session' }
  Get-Seg 'brave-read' -match '^\[read\]'
}
finally { Stop-Verify }                # app, browser, Notepad closed, settings.json restored
```

4. Afterwards: `cargo clean` (the logs, browser profiles and builds are all under `target\`).

## What the pieces are

- **Stage**: one rectangle (1500 x 1000) on the primary monitor. Notepad and every browser window are placed exactly there, so a test never needs screen coordinates of its own: use `Stage-Point dx dy`, `Get-Rect`, `Park-Pointer`. `CV_VERIFY_MONITOR=<index>` moves the stage to another monitor.
- **Notepad**: `Open-Notepad` opens a copy of `pages\notepad.txt`. `Focus-Notepad` brings it back in front with the caret at the start.
- **Browsers**: `Start-Browser brave|msedge <url> <title>` starts a new process with a new empty profile under `target\verify\prof` and waits until its window is in front. The owner's own browser is never touched. `Stop-Browser` ends it and deletes the profile.
- **The app**: `Start-CvRun <name> @{ settings }` writes settings.json (the owner's, with the fields given changed), starts the exe with all five log switches, waits for the settings panel and switches the magnifier on. Its stderr goes to `target\verify\<name>.log`. `Stop-Cv` closes it through the panel and reports the exit code and whether the cursor is shown.
- **Log**: `Seg 'name'` marks a place in the log; `Get-Seg 'name'` gives the lines from there to the next mark. `Wait-Log <pattern> <from line>` waits for a line in place of a fixed sleep.
- **Settings**: the owner's file is copied to `settings.verify-backup.json` beside it and put back, with a hash check, by `Stop-Verify`. A backup still there at the next start is the original and is kept.
- **Pages**: `pages\long.html` (60 paragraphs, title `cv-long`), `pages\password.html` (text, a filled password field, text, a text box; title `cv-password`). Add a page here when an item needs one, with a title starting `cv-`.

## What this cannot judge

- Speech is not heard: only that it was sent (`[tts] speak id N: M characters`), started and finished.
- The overlay is excluded from capture, so the magnified picture and the mark on the word cannot be seen. `Overlay-Visible` only says the window is shown. How the mark looks is for the owner's eyes.
- Simulated keys are not a keyboard. A result that depends on key timing (below) needs a check by hand before it is called a bug.

## Known failures

Each of these cost time once. The fix is in `lib.ps1`; the entry is here so it is not found again.

| What went wrong | Why | What the setup does now |
|---|---|---|
| Click refused: another window under the point | The owner's terminal or browser covered the test window | Test windows are brought to the front first (`Focus-Window`); a click still refuses and names the window in the way |
| Keys went to the wrong window | Nothing checked the foreground after a launch or Alt+Tab | `Focus-Window` checks, clicks if needed, and throws if the window is still not in front |
| No word lookups, no `word at` events | The magnifier is off at every start, whatever `enabled` says | `Start-CvRun` presses Z and checks the overlay window is shown |
| "clear-view did not exit", then killed | `CloseMainWindow` posts to the overlay, which ignores it | `Stop-Cv` posts WM_CLOSE to the settings panel (class `Window Class`); exit takes about 0.5 s |
| Settings ignored, `settings.json.bad` appears | The file did not parse: `display_mode` is `'Fullscreen'` or `@{ Docked = 'Top' }`, never `'DockedTop'` | `Start-Cv` throws when a `.bad` file appears; `Restore-Settings` deletes one it caused |
| New browser window opened behind another | No test window was in front when it launched | Call `Focus-Notepad` before `Start-Browser`; after 5 s `Start-Browser` brings the window forward itself (not with `-NoForce`) |
| A fresh browser gave no Document on the first query | The page's accessibility tree is not built yet in the first moments | Wait 1.5 s after `Start-Browser` unless the first moments are what is tested (12.6a) |
| Caret keys in Notepad gave no `[focus] caret` line | The app, not the setup: after the read key the focus thread logged `uia timed out`, and it skips that window until another is in front (see below) | Test caret speech before reading in the same window, or after a browser window has been in front. The self-test counts `timed out` lines |
| Z pressed twice, overlay hidden again | The second press came before the overlay window showed | `Set-Magnifier` presses once and waits up to 3 s |
| `PgDn` on a short page landed at 85 to 100% | Page too short for a scroll test | Use `pages\long.html` or a long article |
| `$exe` parameter overwrote the `$Exe` table | PowerShell names ignore case | The table is `$BrowserExe`, the parameter `$cvexe` |
| `"$name: text"` is a parse error | `:` after a variable reads as a scope | Write `"${name}: text"` |
| A function named `R` ran Invoke-History | `r` is a built-in alias | The read key is `RKey` |
| `Remove-Item target\*` blocked | Protected path | `cargo clean` |
| A check failed while the owner used the mouse | Alt+Tab and clicks change the foreground mid-test | Hands off until the last line; a failed check is rerun before it is believed |

## Seen, not explained

These are things the app did under simulated keys. None is confirmed with a real keyboard, and none is in docs/BUGS.md.

- 2026-12-24: about a second after a simulated Ctrl+Alt+Shift+R with Notepad in front (reading had started), `[focus] uia timed out in <pid>; skipped until the foreground changes`, then `[focus] typing gate: Notepad.exe class "Notepad": no echo: no control`. Every caret key after it gave no caret read until a browser window had been in front; a click in Notepad did not help. Seen in 4 of 4 self-test runs where no one else touched the mouse (debug build, Windows 11 Notepad).
- 2026-12-24: a simulated Ctrl+Alt+Shift+R left Notepad's File menu focused and reading paused, 2 of about 30 presses.
