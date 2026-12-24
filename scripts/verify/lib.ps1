# Helpers for driving clear-view by hand from a script. Dot-source in every call:
#   . scripts\verify\lib.ps1
# Read scripts\verify\README.md first. State is kept in files under target\verify, because
# every tool call is a new PowerShell process.
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path "$PSScriptRoot\..\..").Path
$V = "$Repo\target\verify"
$Pages = "$PSScriptRoot\pages"
$SettingsDir = "$env:APPDATA\clear-view"
$SettingsPath = "$SettingsDir\settings.json"
$SettingsBackup = "$SettingsDir\settings.verify-backup.json"
$SettingsNone = "$SettingsDir\settings.verify-none"
New-Item -ItemType Directory -Force $V | Out-Null

if (-not ('CvT.N' -as [type])) {
Add-Type -Namespace CvT -Name N -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
[StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
[StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
[StructLayout(LayoutKind.Explicit)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KEYBDINPUT ki; [FieldOffset(8)] public MOUSEINPUT mi; }
[StructLayout(LayoutKind.Sequential)] public struct CURSORINFO { public int cbSize; public int flags; public IntPtr hCursor; public POINT pt; }
[StructLayout(LayoutKind.Sequential)] public struct MONITORINFO { public int cb; public RECT Mon; public RECT Work; public uint Flags; }
public delegate bool MonProc(IntPtr h, IntPtr dc, ref RECT r, IntPtr d);
[DllImport("user32.dll")] public static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonProc cb, IntPtr d);
[DllImport("user32.dll")] public static extern bool GetMonitorInfo(IntPtr h, ref MONITORINFO mi);
[DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
[DllImport("user32.dll")] public static extern bool SetPhysicalCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern bool GetPhysicalCursorPos(out POINT p);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPhysicalPoint(POINT p);
[DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint flags);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hgt, bool repaint);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
[DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool GetCursorInfo(ref CURSORINFO ci);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder sb, int n);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder sb, int n);
[DllImport("user32.dll")] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr v);
public static System.Collections.Generic.List<MONITORINFO> Monitors() {
  var l = new System.Collections.Generic.List<MONITORINFO>();
  EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr dc, ref RECT r, IntPtr d) {
    MONITORINFO mi = new MONITORINFO(); mi.cb = Marshal.SizeOf(typeof(MONITORINFO)); GetMonitorInfo(h, ref mi); l.Add(mi); return true; }, IntPtr.Zero);
  return l;
}
public static void Key(ushort vk, bool up) {
  INPUT[] a = new INPUT[1]; a[0].type = 1; a[0].ki.wVk = vk; a[0].ki.dwFlags = up ? 2u : 0u;
  if (vk==0x25||vk==0x26||vk==0x27||vk==0x28||vk==0x23||vk==0x24||vk==0x21||vk==0x22) a[0].ki.dwFlags |= 1u;
  SendInput(1, a, Marshal.SizeOf(typeof(INPUT)));
}
public static void Mouse(uint flags, int data) {
  INPUT[] a = new INPUT[1]; a[0].type = 0; a[0].mi.dwFlags = flags; a[0].mi.mouseData = (uint)data;
  SendInput(1, a, Marshal.SizeOf(typeof(INPUT)));
}
'@
}
# Physical pixels everywhere, like clear-view's own logs.
[void][CvT.N]::SetProcessDpiAwarenessContext([IntPtr](-4))
[void][CvT.N]::SetThreadDpiAwarenessContext([IntPtr](-4))

function Wait([int]$ms) { Start-Sleep -Milliseconds $ms }
function Save-State([string]$key, $value) { Set-Content "$V\$key.state" $value }
function Get-State([string]$key) { if (Test-Path "$V\$key.state") { Get-Content "$V\$key.state" -Raw | ForEach-Object Trim } }
function Clear-State([string]$key) { Remove-Item "$V\$key.state" -ErrorAction SilentlyContinue }

# ---- keys -------------------------------------------------------------------------------
$VK = @{ Ctrl=0x11; Alt=0x12; Shift=0x10; Tab=0x09; Esc=0x1B; Enter=0x0D; Space=0x20; F6=0x75
         Left=0x25; Up=0x26; Right=0x27; Down=0x28; End=0x23; Home=0x24; PgUp=0x21; PgDn=0x22
         A=0x41; K=0x4B; L=0x4C; M=0x4D; R=0x52; S=0x53; U=0x55; W=0x57; Z=0x5A }
function Send-Keys([string[]]$names, [int]$hold = 40) {
  $names = @($names)
  foreach ($n in $names) { if (-not $VK.ContainsKey($n)) { throw "no key named '$n' in `$VK" } }
  foreach ($n in $names) { [CvT.N]::Key($VK[$n], $false); Start-Sleep -Milliseconds 15 }
  Start-Sleep -Milliseconds $hold
  [array]::Reverse($names)
  foreach ($n in $names) { [CvT.N]::Key($VK[$n], $true); Start-Sleep -Milliseconds 15 }
}
function Send-Chord([string]$key) { Send-Keys @('Ctrl','Alt','Shift',$key) }   # clear-view's hotkeys
function RKey { Send-Chord 'R' }          # never name a function R: that is Invoke-History
function Step-Next { Send-Chord 'Right' }
function Step-Prev { Send-Chord 'Left' }
function Unit-Key { Send-Chord 'U' }
function Ctrl-Tap { Send-Keys @('Ctrl') } # silences speech

# ---- windows and pointer ----------------------------------------------------------------
function Get-Title($hwnd) { $sb = New-Object System.Text.StringBuilder 300; [void][CvT.N]::GetWindowText($hwnd, $sb, 300); "$sb" }
function Get-Class($hwnd) { $sb = New-Object System.Text.StringBuilder 200; [void][CvT.N]::GetClassName($hwnd, $sb, 200); "$sb" }
function Get-Rect($hwnd) { $r = New-Object CvT.N+RECT; [void][CvT.N]::GetWindowRect($hwnd, [ref]$r); $r }
function Get-WinInfo($hwnd) {
  $procId = 0; [void][CvT.N]::GetWindowThreadProcessId($hwnd, [ref]$procId)
  [pscustomobject]@{ Hwnd = $hwnd; ProcId = [int]$procId; Name = (Get-Process -Id $procId -ErrorAction SilentlyContinue).Name; Title = (Get-Title $hwnd) }
}
function Get-Fg { Get-WinInfo ([CvT.N]::GetForegroundWindow()) }
function Get-RootAt([int]$x, [int]$y) {
  $p = New-Object CvT.N+POINT; $p.X = $x; $p.Y = $y
  Get-WinInfo ([CvT.N]::GetAncestor([CvT.N]::WindowFromPhysicalPoint($p), 2))
}
# Every top-level window, with process id, class, title and whether it is visible.
function Get-TopWindows {
  $h = [IntPtr]::Zero
  while ($true) {
    $h = [CvT.N]::FindWindowEx([IntPtr]::Zero, $h, [NullString]::Value, [NullString]::Value); if ($h -eq [IntPtr]::Zero) { break }
    $procId = 0; [void][CvT.N]::GetWindowThreadProcessId($h, [ref]$procId)
    [pscustomobject]@{ Hwnd = $h; ProcId = [int]$procId; Class = (Get-Class $h); Title = (Get-Title $h); Visible = [CvT.N]::IsWindowVisible($h) }
  }
}
function Set-Pointer([int]$x, [int]$y) { [void][CvT.N]::SetPhysicalCursorPos($x, $y) }
function Cursor-Shown { $ci = New-Object CvT.N+CURSORINFO; $ci.cbSize = [Runtime.InteropServices.Marshal]::SizeOf([type][CvT.N+CURSORINFO]); [void][CvT.N]::GetCursorInfo([ref]$ci); ($ci.flags -band 1) -eq 1 }
function Wheel([int]$notches) { [CvT.N]::Mouse(0x0800, 120 * $notches) }
# Clicks only when the window under the point is the expected one (a handle or a process name).
function Click-At([int]$x, [int]$y, $expect) {
  $r = Get-RootAt $x $y
  $ok = if ($expect -is [string]) { $r.Name -eq $expect } else { $r.Hwnd -eq [IntPtr]$expect }
  if (-not $ok) { throw "click refused at $x,${y}: the window there is $($r.Name) '$($r.Title)', not the expected one. Something covers the stage." }
  Set-Pointer $x $y; Wait 80
  [CvT.N]::Mouse(2, 0); Wait 30; [CvT.N]::Mouse(4, 0); Wait 120
}

# ---- the stage: one monitor, one rectangle, every test window goes there ----------------
# The primary monitor (the owner's wish, 2026-12-24), where the owner's own windows are too:
# test windows are brought in front of them, and a click is refused when anything covers the
# point. CV_VERIFY_MONITOR=<index> picks another monitor. All test coordinates are offsets
# from the stage window.
function Get-Stage {
  $mons = @([CvT.N]::Monitors())
  $i = if ($env:CV_VERIFY_MONITOR) { [int]$env:CV_VERIFY_MONITOR } else {
    $primary = @(0..($mons.Count - 1) | Where-Object { ($mons[$_].Flags -band 1) -eq 1 })
    if ($primary.Count) { $primary[0] } else { 0 } }
  $w = $mons[$i].Work
  $width = [Math]::Min(1500, $w.R - $w.L - 80); $height = [Math]::Min(1000, $w.B - $w.T - 80)
  [pscustomobject]@{ Monitor = $i; Monitors = $mons.Count; X = $w.L + 40; Y = $w.T + 40; W = $width; H = $height
                     ParkX = $w.R - 20; ParkY = $w.B - 20 }
}
$Stage = Get-Stage
function Park-Pointer { Set-Pointer $Stage.ParkX $Stage.ParkY }            # out of every test window
function Stage-Point([int]$dx, [int]$dy) { @(($Stage.X + $dx), ($Stage.Y + $dy)) }
function Place-OnStage($hwnd) {
  [void][CvT.N]::ShowWindow($hwnd, 1)
  [void][CvT.N]::MoveWindow($hwnd, $Stage.X, $Stage.Y, $Stage.W, $Stage.H, $true); Wait 300
  $r = Get-Rect $hwnd
  if ([Math]::Abs($r.L - $Stage.X) -gt 16 -or [Math]::Abs($r.T - $Stage.Y) -gt 16) { throw "window '$(Get-Title $hwnd)' is at $($r.L),$($r.T), not on the stage at $($Stage.X),$($Stage.Y)" }
}
# Brings a window to the front and checks that it is. Asks first; if Windows refuses, clicks the
# middle of the window (guarded). The click moves a caret: send Ctrl+Home or the like afterwards.
function Focus-Window($hwnd) {
  $hwnd = [IntPtr]$hwnd
  if (-not [CvT.N]::IsWindow($hwnd)) { throw "the window to focus no longer exists" }
  for ($try = 0; $try -lt 3; $try++) {
    if ((Get-Fg).Hwnd -eq $hwnd) { return }
    if ($try -eq 0) { [void][CvT.N]::SetForegroundWindow($hwnd); Wait 200; continue }
    $r = Get-Rect $hwnd
    Click-At ([int](($r.L + $r.R) / 2)) ([int](($r.T + $r.B) / 2)) $hwnd; Wait 250
  }
  if ((Get-Fg).Hwnd -ne $hwnd) { $f = Get-Fg; throw "could not bring '$(Get-Title $hwnd)' to the front; in front: $($f.Name) '$($f.Title)'" }
}

# ---- Notepad ----------------------------------------------------------------------------
# Opens a copy of pages\notepad.txt on the stage. Refuses when a Notepad window is already
# open: Windows 11 Notepad would add the file as a tab to the owner's window.
function Open-Notepad {
  $mine = Get-State 'notepad'
  if ($mine -and [CvT.N]::IsWindow([IntPtr][long]$mine)) { Focus-Window ([IntPtr][long]$mine); return [IntPtr][long]$mine }
  $notepadIds = @((Get-Process Notepad -ErrorAction SilentlyContinue).Id)
  $open = @(Get-TopWindows | Where-Object { $_.Visible -and $_.ProcId -in $notepadIds })
  if ($open.Count) { throw "a Notepad window is already open ('$($open[0].Title)'). Close it first: the test file would become a tab in it." }
  Copy-Item "$Pages\notepad.txt" "$V\cv-verify-notepad.txt" -Force
  Start-Process notepad.exe -ArgumentList "`"$V\cv-verify-notepad.txt`""
  $sw = [Diagnostics.Stopwatch]::StartNew(); $win = $null
  while (-not $win -and $sw.ElapsedMilliseconds -lt 15000) {
    Wait 200
    $win = Get-TopWindows | Where-Object { $_.Visible -and $_.Title -like 'cv-verify-notepad*' } | Select-Object -First 1
  }
  if (-not $win) { throw "Notepad did not show a window titled cv-verify-notepad within 15 s" }
  Save-State 'notepad' ([long]$win.Hwnd)
  Place-OnStage $win.Hwnd; Focus-Window $win.Hwnd
  Send-Keys @('Ctrl','Home'); Wait 200
  $win.Hwnd
}
function Get-Notepad { $h = Get-State 'notepad'; if (-not $h) { throw "no Notepad: call Open-Notepad first" }; [IntPtr][long]$h }
# Notepad in front with the caret at the start, speech silenced, the pointer parked.
# Always clicks in the text, also when Notepad is in front already, so a menu left open by a
# hotkey's Alt is closed. It does not undo a "[focus] uia timed out ... skipped until the
# foreground changes": after that line caret keys give nothing until another window has been in
# front (README "Seen, not explained"). Test caret speech before reading in the same window.
function Focus-Notepad {
  $h = Get-Notepad; Send-Keys @('Esc'); Focus-Window $h
  $r = Get-Rect $h; Click-At ([int](($r.L + $r.R) / 2)) ([int](($r.T + $r.B) / 2)) $h
  Send-Keys @('Ctrl','Home'); Wait 300; Ctrl-Tap; Wait 300; Park-Pointer
}
function Close-Notepad {
  $h = Get-State 'notepad'
  if ($h -and [CvT.N]::IsWindow([IntPtr][long]$h)) { [void][CvT.N]::PostMessage([IntPtr][long]$h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero); Wait 500 }
  Clear-State 'notepad'
}

# ---- browsers ---------------------------------------------------------------------------
$BrowserExe = @{ brave = 'C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe'
                 msedge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe' }
function Page-Url([string]$file) { 'file:///' + ("$Pages\$file" -replace '\\','/') }
# A new browser process with a new empty profile (the owner's own browser is never touched),
# on the stage. Returns the ms until its window was in front with the title. Have another test
# window (Notepad) in front before the call, or the new window may open behind.
# -NoForce: never bring it to the front ourselves (for tests of the first moments of a window).
function Start-Browser([string]$which, [string]$url, [string]$title, [int]$waitMs = 20000, [switch]$NoForce) {
  if (-not (Test-Path $BrowserExe[$which])) { throw "$which is not installed at $($BrowserExe[$which])" }
  if (Get-State 'browser') { Stop-Browser }
  $prof = "$V\prof\$which-$([guid]::NewGuid().ToString('N').Substring(0,8))"
  New-Item -ItemType Directory -Force $prof | Out-Null
  Save-State 'browser' $prof
  Start-Process $BrowserExe[$which] -ArgumentList "--user-data-dir=`"$prof`"", '--no-first-run', '--no-default-browser-check', "--window-position=$($Stage.X),$($Stage.Y)", "--window-size=$($Stage.W),$($Stage.H)", '--new-window', $url
  $sw = [Diagnostics.Stopwatch]::StartNew(); $forced = $false
  while ($sw.ElapsedMilliseconds -lt $waitMs) {
    $fg = Get-Fg
    if ($fg.Name -eq $which -and $fg.Title -like "*$title*") { Save-State 'browser-hwnd' ([long]$fg.Hwnd); return $sw.ElapsedMilliseconds }
    if (-not $NoForce -and -not $forced -and $sw.ElapsedMilliseconds -gt 5000) {
      $win = Get-TopWindows | Where-Object { $_.Visible -and $_.Class -eq 'Chrome_WidgetWin_1' -and $_.Title -like "*$title*" } | Select-Object -First 1
      if ($win) { $forced = $true; Focus-Window $win.Hwnd }
    }
    Wait 25
  }
  $f = Get-Fg; throw "$which window '$title' did not come to the front in $waitMs ms (in front: $($f.Name) '$($f.Title)')"
}
function Get-Browser { [IntPtr][long](Get-State 'browser-hwnd') }
function Stop-Browser {
  $prof = Get-State 'browser'; if (-not $prof) { return }
  $leaf = Split-Path $prof -Leaf
  Get-CimInstance Win32_Process -Filter "Name='brave.exe' OR Name='msedge.exe'" | Where-Object { $_.CommandLine -like "*$leaf*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  Wait 800
  Remove-Item $prof -Recurse -Force -ErrorAction SilentlyContinue
  Clear-State 'browser'; Clear-State 'browser-hwnd'
}

# ---- settings.json ----------------------------------------------------------------------
# The owner's file is copied once to settings.verify-backup.json beside it and stays there
# until Restore-Settings. A backup found at the start means an earlier run did not restore:
# it is the original, so it is kept and never overwritten.
function Backup-Settings {
  if ((Test-Path $SettingsBackup) -or (Test-Path $SettingsNone)) { return 'kept the backup of an earlier run (it was never restored)' }
  New-Item -ItemType Directory -Force $SettingsDir | Out-Null
  Save-State 'bad-before' (Test-Path "$SettingsPath.bad")
  if (Test-Path $SettingsPath) { Copy-Item $SettingsPath $SettingsBackup; 'backed up' } else { Set-Content $SettingsNone 'no settings.json before the test'; 'no settings.json to back up' }
}
function Restore-Settings {
  if (Test-Path $SettingsBackup) {
    Copy-Item $SettingsBackup $SettingsPath -Force
    $same = (Get-FileHash $SettingsPath).Hash -eq (Get-FileHash $SettingsBackup).Hash
    if (-not $same) { throw "settings.json does not match its backup $SettingsBackup; the backup is kept" }
    Remove-Item $SettingsBackup
    $r = 'restored, same hash'
  } elseif (Test-Path $SettingsNone) { Remove-Item $SettingsPath -ErrorAction SilentlyContinue; Remove-Item $SettingsNone; $r = 'removed (there was none before)' }
  else { return 'nothing to restore' }
  if ((Get-State 'bad-before') -eq 'False' -and (Test-Path "$SettingsPath.bad")) { Remove-Item "$SettingsPath.bad"; $r += '; removed our settings.json.bad' }
  Clear-State 'bad-before'; $r
}
# Writes the owner's settings with these fields changed. Values as serde writes them:
# display_mode 'Fullscreen' or @{ Docked = 'Top' }; tts_read_unit 'Word'; tts_read_highlight 'Frame'.
# A file the app cannot parse is renamed settings.json.bad and defaults are used: Start-Cv checks.
function Set-CvSettings([hashtable]$over) {
  if (-not ((Test-Path $SettingsBackup) -or (Test-Path $SettingsNone))) { throw "call Start-Verify (or Backup-Settings) before changing settings.json" }
  $s = if (Test-Path $SettingsBackup) { Get-Content $SettingsBackup -Raw | ConvertFrom-Json } else { [pscustomobject]@{} }
  foreach ($k in $over.Keys) { $s | Add-Member -NotePropertyName $k -NotePropertyValue $over[$k] -Force }
  [IO.File]::WriteAllText($SettingsPath, ($s | ConvertTo-Json -Depth 6))
}

# ---- clear-view -------------------------------------------------------------------------
$CvLogSwitches = 'CV_READ_LOG','CV_TTS_LOG','CV_FOCUS_LOG','CV_HOVER_LOG','CV_TRACK_LOG'
function Get-CvPid { $p = Get-State 'cv-pid'; if ($p) { [int]$p } }
function Get-CvWindows { $procId = Get-CvPid; Get-TopWindows | Where-Object { $_.ProcId -eq $procId } }
function Get-CvPanel { Get-CvWindows | Where-Object { $_.Visible -and $_.Class -notmatch 'overlay|pan|IME|MSCTF' } | Select-Object -First 1 }
function Overlay-Visible { [bool](Get-CvWindows | Where-Object { $_.Class -match 'overlay' -and $_.Visible }) }
function Get-CvLogPath { Get-State 'cv-log' }
function Read-CvLog { @(Get-Content (Get-CvLogPath)) }
function Log-Count { (Read-CvLog).Count }
# Starts the app with every log switch on, stderr to target\verify\<name>.log, and waits for
# its settings panel. Refuses when a clear-view is already running (it would share the hotkeys).
function Start-Cv([string]$name, [string]$cvexe = "$Repo\target\debug\clear-view.exe") {
  if (-not (Test-Path $cvexe)) { throw "$cvexe is not built: run cargo build first" }
  if (Get-Process clear-view -ErrorAction SilentlyContinue) { throw "clear-view is already running; close it first" }
  $badBefore = Test-Path "$SettingsPath.bad"
  foreach ($sw in $CvLogSwitches) { Set-Item "env:$sw" '1' }
  $log = "$V\$name.log"
  $p = Start-Process -FilePath $cvexe -WorkingDirectory $Repo -RedirectStandardError $log -RedirectStandardOutput "$V\$name.out" -PassThru
  Save-State 'cv-pid' $p.Id; Save-State 'cv-log' $log; Save-State 'cv-name' $name
  Remove-Item "$V\$name.segs" -ErrorAction SilentlyContinue
  $t = [Diagnostics.Stopwatch]::StartNew()
  while (-not (Get-CvPanel)) {
    if ($p.HasExited) { throw "clear-view exited at once with code $($p.ExitCode); see $log" }
    if ($t.ElapsedMilliseconds -gt 20000) { throw "clear-view showed no settings panel in 20 s; see $log" }
    Wait 200
  }
  Wait 1500   # threads and hotkeys
  if (-not $badBefore -and (Test-Path "$SettingsPath.bad")) { throw "clear-view could not parse the settings.json written for this run and used defaults (see settings.json.bad)" }
  $p.Id
}
# Settings for a run (on top of the owner's), start, and the magnifier switched on with Z:
# the magnifier is off at every start, whatever "enabled" says.
function Start-CvRun([string]$name, [hashtable]$over = @{}, [bool]$magnifier = $true, [string]$cvexe = "$Repo\target\debug\clear-view.exe") {
  $base = @{ enabled = $true; tts_enabled = $true; tts_volume = 10; display_mode = 'Fullscreen'; zoom = 10.0; tts_read_unit = 'Word'
             tts_read_highlight = 'Frame'; tts_read_follow = $true; tts_mouse_echo = 'Off'; tts_caret_echo = $true }
  foreach ($k in $over.Keys) { $base[$k] = $over[$k] }
  Set-CvSettings $base
  [void](Start-Cv $name $cvexe)
  if ($magnifier) { Set-Magnifier $true }
}
function Set-Magnifier([bool]$on) {
  # One press, then up to 3 s for the window: a second press too early would toggle it back.
  for ($try = 0; $try -lt 2 -and (Overlay-Visible) -ne $on; $try++) {
    Send-Chord 'Z'
    for ($i = 0; $i -lt 15 -and (Overlay-Visible) -ne $on; $i++) { Wait 200 }
  }
  Wait 500
  if ((Overlay-Visible) -ne $on) { throw "the overlay is $(if ($on) { 'still hidden' } else { 'still shown' }) after Ctrl+Alt+Shift+Z" }
}
# Closes the app through its settings panel (WM_CLOSE). CloseMainWindow hits the overlay,
# which ignores it. Kills only after 10 s, and says so.
function Stop-Cv {
  $procId = Get-CvPid; if (-not $procId) { return 'clear-view was not started' }
  $p = Get-Process -Id $procId -ErrorAction SilentlyContinue
  Clear-State 'cv-pid'
  if (-not $p -or $p.Name -ne 'clear-view') { return 'clear-view was not running' }
  Save-State 'cv-pid' $procId; $panel = Get-CvPanel; Clear-State 'cv-pid'; $null = $p.Handle
  if ($panel) { [void][CvT.N]::PostMessage($panel.Hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) }
  $t = Get-Date
  if (-not $p.WaitForExit(10000)) { $p.Kill(); return "clear-view KILLED: it did not exit in 10 s (panel $(if ($panel) { 'found' } else { 'not found' })); cursor shown $(Cursor-Shown)" }
  "clear-view exit $($p.ExitCode) after $([int]((Get-Date) - $t).TotalMilliseconds) ms, cursor shown $(Cursor-Shown)"
}

# ---- the log, cut into named parts ------------------------------------------------------
# Seg 'name' before each action; Get-Seg 'name' gives the log lines up to the next Seg.
function Seg([string]$n) { Add-Content "$V\$(Get-State 'cv-name').segs" "$n $(Log-Count)" }
function Get-Seg([string]$name, [string]$match = '.', [string]$not = '^$', [string]$run = (Get-State 'cv-name')) {
  $rows = @(Get-Content "$V\$run.segs" | ForEach-Object { $a = $_ -split ' '; [pscustomobject]@{ N = $a[0]; At = [int]$a[1] } })
  $i = @(0..($rows.Count - 1) | Where-Object { $rows[$_].N -eq $name }) | Select-Object -Last 1
  if ($null -eq $i) { throw "no part named '$name' in run '$run' (parts: $($rows.N -join ', '))" }
  $from = $rows[$i].At; $to = if ($i + 1 -lt $rows.Count) { $rows[$i + 1].At } else { [int]::MaxValue }
  @(Get-Content "$V\$run.log") | Select-Object -Skip $from -First ($to - $from) | Where-Object { $_ -match $match -and $_ -notmatch $not }
}
# Waits for a log line after line $from; gives the line, or nothing after the timeout.
# Use it in place of a fixed sleep wherever the log says when the app is done.
function Wait-Log([string]$pattern, [int]$from = 0, [int]$timeoutMs = 5000) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  do {
    $hit = Read-CvLog | Select-Object -Skip $from | Where-Object { $_ -match $pattern } | Select-Object -First 1
    if ($hit) { return $hit }
    Wait 100
  } while ($t.ElapsedMilliseconds -lt $timeoutMs)
}

# ---- one call to set up, one to put everything back -------------------------------------
function Start-Verify {
  "settings: $(Backup-Settings)"
  "stage: monitor $($Stage.Monitor) of $($Stage.Monitors), window $($Stage.W)x$($Stage.H) at $($Stage.X),$($Stage.Y)"
  [void](Open-Notepad); "notepad: on the stage, in front"
}
# Safe to call at any time and more than once. Always call it last, in a finally.
function Stop-Verify {
  foreach ($step in { "app: $(Stop-Cv)" }, { Stop-Browser; 'browser: closed' }, { Close-Notepad; 'notepad: closed' }, { "settings: $(Restore-Settings)" }) {
    try { & $step } catch { "CLEANUP FAILED: $($_.Exception.Message)" }
  }
  "cursor shown: $(Cursor-Shown)"
}
