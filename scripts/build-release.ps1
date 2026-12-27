<#
.SYNOPSIS
  Builds the public release exe, with UIAccess in its manifest (ADR 0055, roadmap 6.4).

.DESCRIPTION
  Runs `cargo build --release --features uiaccess`, copies the exe to target\dist\clear-view.exe
  and reads its manifest back with mt.exe from the newest Windows SDK. It stops at the first step
  that fails, and then leaves no exe in target\dist.

  The exe does not start from target\dist (error 740, "requires elevation"): Windows starts a
  UIAccess exe only when it is signed, and normally only from a folder such as Program Files.

  The tester build does not use this script. It stays plain `cargo build --release`.

.EXAMPLE
  .\scripts\build-release.ps1
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Stop-OnExitCode([string]$what) {
    if ($LASTEXITCODE -ne 0) { throw "$what failed with exit code $LASTEXITCODE" }
}

# The newest SDK that has the tool. Folder names are versions, so they are compared as versions.
function Find-SdkTool([string]$name) {
    $bin = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $tool = Get-ChildItem -Path $bin -Directory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^\d+(\.\d+){3}$' } |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "x64\$name" } |
        Where-Object { Test-Path -LiteralPath $_ } |
        Select-Object -First 1
    if (-not $tool) { throw "$name not found under $bin. Install the Windows SDK." }
    $tool
}

# Stops unless the exe's own manifest asks for UIAccess, as the user who starts it.
function Assert-UiAccessManifest([string]$exe) {
    $mt = Find-SdkTool 'mt.exe'
    $out = "$exe.manifest"
    try {
        & $mt -nologo "-inputresource:$exe;#1" "-out:$out" | Out-Host
        Stop-OnExitCode 'Reading the manifest with mt.exe'
        $xml = [xml](Get-Content -LiteralPath $out -Raw)
        $levels = @($xml.GetElementsByTagName('requestedExecutionLevel', '*'))
        if ($levels.Count -ne 1) { throw "$($levels.Count) requestedExecutionLevel elements in the manifest, expected 1" }
        $level = $levels[0].GetAttribute('level')
        $uiAccess = $levels[0].GetAttribute('uiAccess')
        if ($level -ne 'asInvoker' -or $uiAccess -ne 'true') {
            throw "The manifest has level=`"$level`" uiAccess=`"$uiAccess`", expected asInvoker and true"
        }
    }
    finally {
        if (Test-Path -LiteralPath $out) { Remove-Item -LiteralPath $out }
    }
}

$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'target\dist'
$exe = Join-Path $dist 'clear-view.exe'

Push-Location $root
try {
    New-Item -ItemType Directory -Force $dist | Out-Null
    # So that a failed run cannot leave an older exe that looks like this one.
    if (Test-Path -LiteralPath $exe) { Remove-Item -LiteralPath $exe }

    # Either variable replaces the static C runtime flag in .cargo\config.toml.
    foreach ($name in 'RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS') {
        if (Test-Path "Env:$name") { throw "$name is set. Remove it first: Remove-Item Env:$name" }
    }

    # --target-dir, so that a CARGO_TARGET_DIR variable cannot send the build somewhere else.
    cargo build --release --features uiaccess --package app --target-dir target
    Stop-OnExitCode 'cargo build'

    Copy-Item -LiteralPath 'target\release\clear-view.exe' -Destination $exe
    try { Assert-UiAccessManifest $exe }
    catch { Remove-Item -LiteralPath $exe; throw }
}
finally { Pop-Location }

Write-Host "Built $exe (uiAccess=true, not signed)"
