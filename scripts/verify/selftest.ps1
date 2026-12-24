# Checks that the test setup itself works, in about a minute. Run it before any Verify list:
#   pwsh -File scripts\verify\selftest.ps1
# Every line is PASS or FAIL. A FAIL here is a broken setup, not a bug in clear-view: fix the
# setup (README.md "Known failures") before testing anything.
param([string[]]$Browsers = @('brave', 'msedge'), [string]$CvExe)
. "$PSScriptRoot\lib.ps1"
if (-not $CvExe) { $CvExe = "$Repo\target\debug\clear-view.exe" }
$script:failed = 0
function Check([string]$what, [scriptblock]$test) {
  try { $detail = & $test; "PASS  $what$(if ($detail) { ": $detail" })" }
  catch { $script:failed++; "FAIL  ${what}: $($_.Exception.Message)" }
}
function Need($value, [string]$message) { if (-not $value) { throw $message }; $value }

try {
  Check 'app is built' { [void](Need (Test-Path $CvExe) "$CvExe missing: run cargo build"); (Get-Item $CvExe).LastWriteTime.ToString('yyyy-MM-dd HH:mm') }
  Check 'no clear-view running' { [void](Need (-not (Get-Process clear-view -ErrorAction SilentlyContinue)) 'close the running clear-view first') }
  Check 'stage' { "monitor $($Stage.Monitor) of $($Stage.Monitors), $($Stage.W)x$($Stage.H) at $($Stage.X),$($Stage.Y)" }
  Check 'settings backed up' { Backup-Settings }
  Check 'Notepad on the stage, in front' { $h = Open-Notepad; $r = Get-Rect $h; "at $($r.L),$($r.T)" }
  Check 'app starts, panel found' { Start-CvRun 'selftest' @{} $false $CvExe; (Get-CvPanel).Class }
  Check 'Z shows the overlay' { Set-Magnifier $true }

  # Before any reading: see README "Seen, not explained" (a focus timeout after the read key).
  Check 'caret key gives a caret read' {
    Focus-Notepad; Wait 500; $n = Log-Count; Seg 'notepad-caret'
    $hit = $null
    for ($press = 1; $press -le 3 -and -not $hit; $press++) { Send-Keys @('Right'); $hit = Wait-Log '^\[focus\] caret' $n 1500 }
    [void](Need $hit 'no "[focus] caret" line after 3 presses of Right'); Ctrl-Tap; "after $($press - 1) press(es)"
  }
  Check 'Notepad: read key starts a session' {
    Focus-Notepad; $n = Log-Count; Seg 'notepad-read'; RKey
    [void](Need (Wait-Log '^\[read\] session \d+ starts' $n 4000) 'no "[read] session N starts" line within 4 s')
    [void](Need (Wait-Log '^\[read\] session \d+ sentence \d+:' $n 4000) 'no sentence line within 4 s')
    Need (Wait-Log 'word at' $n 6000) 'no "word at" event within 6 s (magnifier off, or no word lookups)' | ForEach-Object { 'sentences and words logged' }
  }
  Check 'lone Ctrl pauses reading' {
    $n = Log-Count; Ctrl-Tap
    [void](Need (Wait-Log '^\[read\] .*paus' $n 3000) 'no pause line within 3 s'); $null
  }
  Check 'step key speaks a unit' {
    Focus-Notepad; $n = Log-Count; Seg 'notepad-step'; Step-Next
    [void](Need (Wait-Log '^\[read\] .*step' $n 4000) 'no step line within 4 s'); Ctrl-Tap; $null
  }
  foreach ($b in $Browsers) {
    Check "${b}: page opens in front, read key starts a session" {
      Focus-Notepad
      $ms = Start-Browser $b (Page-Url 'long.html') 'cv-long'
      Wait 1500; $n = Log-Count; Seg "$b-read"; RKey
      [void](Need (Wait-Log '^\[read\] session \d+ starts' $n 6000) 'no "[read] session N starts" line within 6 s')
      [void](Need (Wait-Log '^\[read\] session \d+ sentence \d+:' $n 4000) 'no sentence line within 4 s')
      Ctrl-Tap; "window in front after $ms ms"
    }
    Check "${b}: closed" { Stop-Browser; [void](Need ((Get-Fg).Hwnd -ne (Get-Browser)) 'browser still in front'); $null }
  }
  $timeouts = @(Read-CvLog | Where-Object { $_ -match 'timed out' }).Count
  "NOTE  'timed out' lines in the app's log: $timeouts$(if ($timeouts) { ' (the app, not the setup: say so in the report)' })"
  Check 'Z hides the overlay' { Set-Magnifier $false }
  Check 'app exits cleanly' { $r = Stop-Cv; [void](Need ($r -match 'exit 0 .*cursor shown True') $r); $r }
}
finally {
  '--- cleanup'
  Stop-Verify
  "--- $(if ($script:failed) { "$script:failed FAILED: fix the setup before testing" } else { 'setup works' })"
}
