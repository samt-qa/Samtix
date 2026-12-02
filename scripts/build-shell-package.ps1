<#
.SYNOPSIS
  Build the Windows 11 File Explorer menu package (packaging/shell).

.DESCRIPTION
  Writes, next to the executables in -OutDir:
    shell\AppxManifest.xml, shell\assets\logo.png   loose package (Developer Mode)
    samtix-shell.msix                               the same, packed (to be signed)
  The runner registers one of them for the current user; samtix_shell.dll
  (cargo build -p samtix-shell) must be in -OutDir too.

  The version comes from Cargo.toml. -Publisher must equal the subject of the
  certificate that signs the msix (docs/signing.md); unsigned local builds
  only use the loose manifest, where any publisher works.

.EXAMPLE
  pwsh scripts/build-shell-package.ps1 -OutDir target/release
#>
param(
  [string]$OutDir = "target/release",
  [string]$Publisher = "CN=Samtix"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

$cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
$v = [regex]::Match($cargo, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $v) { throw 'version not found in Cargo.toml' }
$v = ($v -split '[-+]')[0] + '.0'

$makeappx = Get-Command makeappx.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $makeappx) {
  $makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $makeappx) { throw 'makeappx.exe not found (install the Windows SDK)' }

$out = Resolve-Path (Join-Path $root $OutDir)
$loose = Join-Path $out 'shell'
if (Test-Path $loose) { Remove-Item -Recurse -Force $loose }
New-Item -ItemType Directory -Force (Join-Path $loose 'assets') | Out-Null

$manifest = (Get-Content (Join-Path $root 'packaging/shell/AppxManifest.xml') -Raw).
  Replace('$VERSION$', $v).Replace('$PUBLISHER$', [Security.SecurityElement]::Escape($Publisher))
[IO.File]::WriteAllText((Join-Path $loose 'AppxManifest.xml'), $manifest, (New-Object Text.UTF8Encoding $false))
Copy-Item (Join-Path $root 'packaging/shell/assets/logo.png') (Join-Path $loose 'assets/logo.png')

$msix = Join-Path $out 'samtix-shell.msix'
$log = & $makeappx pack /o /nv /d $loose /p $msix 2>&1
if ($LASTEXITCODE -ne 0) { $log | Write-Host; throw "makeappx failed ($LASTEXITCODE)" }
Write-Host "built $loose and $msix ($v, $Publisher)"
