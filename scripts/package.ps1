<#
.SYNOPSIS
  Build the Samtix release files: installer, portable zip, checksums and
  winget manifests.

.DESCRIPTION
  Output goes to target\package\:
    Samtix-<version>-x64-setup.exe       Inno Setup installer (per user)
    Samtix-<version>-x64-portable.zip    unzip anywhere; settings stay in .\data
    SHA256SUMS.txt
    winget\<version>\*.yaml              manifests for microsoft/winget-pkgs

  The version comes from [workspace.package] in Cargo.toml (the single source
  of truth). Requires Rust (MSVC), Node.js 22+ and Inno Setup 6.

.PARAMETER SkipBuild
  Package the binaries already in target\release (no npm/cargo build).

.EXAMPLE
  pwsh scripts/package.ps1
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Resolve-Path (Join-Path $PSScriptRoot '..')
Set-Location $root

# --- version ---------------------------------------------------------------
$cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
$m = [regex]::Match($cargo, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"')
if (-not $m.Success) { throw 'version not found in [workspace.package] of Cargo.toml' }
$version = $m.Groups[1].Value
Write-Host "Samtix $version" -ForegroundColor Cyan

# --- tools -----------------------------------------------------------------
function Find-Iscc {
    $cmd = Get-Command iscc.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($base in @(${env:ProgramFiles(x86)}, $env:ProgramFiles, "$env:LOCALAPPDATA\Programs")) {
        if (-not $base) { continue }
        $p = Join-Path $base 'Inno Setup 6\ISCC.exe'
        if (Test-Path $p) { return $p }
    }
    throw 'Inno Setup 6 (ISCC.exe) not found. Install it: winget install JRSoftware.InnoSetup'
}
$iscc = Find-Iscc

function Invoke-Checked([string]$what, [scriptblock]$block) {
    Write-Host "==> $what" -ForegroundColor Cyan
    & $block
    if ($LASTEXITCODE -ne 0) { throw "$what failed (exit code $LASTEXITCODE)" }
}

# --- build -----------------------------------------------------------------
if (-not $SkipBuild) {
    if (-not (Test-Path 'apps/settings/node_modules')) {
        Invoke-Checked 'npm ci' { npm --prefix apps/settings ci }
    }
    # The Tauri apps embed apps/settings/dist, so the UI is built first.
    Invoke-Checked 'settings UI' { npm --prefix apps/settings run build }
    Invoke-Checked 'cargo build --release' { cargo build --release --locked }
}

$bin = Join-Path $root 'target\release'
$exes = 'samtix.exe', 'samtix-settings.exe', 'samtix-rename.exe', 'samtix-utilities.exe'
foreach ($e in $exes) {
    if (-not (Test-Path (Join-Path $bin $e))) { throw "missing $bin\$e (build first)" }
}

# --- stage -----------------------------------------------------------------
$out = Join-Path $root 'target\package'
$stage = Join-Path $out "stage\Samtix-$version"
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null

foreach ($e in $exes) { Copy-Item (Join-Path $bin $e) $stage }
Copy-Item LICENSE (Join-Path $stage 'LICENSE.txt')
Copy-Item NOTICE (Join-Path $stage 'NOTICE.txt')

# --- installer -------------------------------------------------------------
Invoke-Checked 'installer (Inno Setup)' {
    & $iscc /Qp "/DAppVersion=$version" "/DSourceDir=$stage" "/DOutputDir=$out" packaging\windows\samtix.iss
}
$setup = Join-Path $out "Samtix-$version-x64-setup.exe"

# --- portable zip ----------------------------------------------------------
# portable.txt switches Samtix to portable mode: settings and logs go to
# .\data next to the exes instead of %APPDATA%.
@"
Samtix $version - portable

This file turns on portable mode: Samtix keeps its settings, color history
and logs in the "data" folder next to samtix.exe, not in %APPDATA%.
Delete this file to use the per-user settings folder instead.

Run samtix.exe to start. https://github.com/samt-qa/Samtix
"@ | Set-Content (Join-Path $stage 'portable.txt') -Encoding utf8
$zip = Join-Path $out "Samtix-$version-x64-portable.zip"
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal

# --- checksums -------------------------------------------------------------
$sums = foreach ($f in @($setup, $zip)) {
    $h = (Get-FileHash $f -Algorithm SHA256).Hash.ToLowerInvariant()
    "$h  $(Split-Path $f -Leaf)"
}
$sums | Set-Content (Join-Path $out 'SHA256SUMS.txt') -Encoding ascii

# --- winget manifests ------------------------------------------------------
$setupHash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToUpperInvariant()
$wingetOut = Join-Path $out "winget\$version"
New-Item -ItemType Directory -Force $wingetOut | Out-Null
foreach ($t in Get-ChildItem 'packaging\winget\*.yaml') {
    $text = (Get-Content $t.FullName -Raw -Encoding utf8).
        Replace('{{VERSION}}', $version).
        Replace('{{SHA256}}', $setupHash).
        Replace('{{RELEASE_DATE}}', (Get-Date -Format 'yyyy-MM-dd'))
    [IO.File]::WriteAllText((Join-Path $wingetOut $t.Name), $text, [Text.UTF8Encoding]::new($false))
}

Remove-Item (Join-Path $out 'stage') -Recurse -Force

Write-Host ''
Write-Host 'Done:' -ForegroundColor Green
Get-ChildItem $out -Recurse -File | ForEach-Object {
    '  {0,-60} {1,8:N0} KB' -f $_.FullName.Substring($out.Length + 1), ($_.Length / 1KB)
}
