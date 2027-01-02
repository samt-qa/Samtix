<#
.SYNOPSIS
  Build the Microsoft Store package (packaging/store).

.DESCRIPTION
  Writes to target\store\:
    layout\                         the package contents, loose
    Samtix-<version>-x64.msix       upload this to Partner Center (unsigned:
                                    the Store signs it)

  Uses the executables in -BinDir; build them first (scripts/package.ps1
  shows how), including `cargo build --release -p samtix-shell`.

  The Store does not accept a version that starts with 0, and every upload
  needs a higher one than the last. The version comes from Cargo.toml; pass
  -Version while that is still 0.x.

  To try it here with Developer Mode on (installs Samtix for you only):
    Add-AppxPackage -Register target\store\layout\AppxManifest.xml

.EXAMPLE
  pwsh scripts/build-store-package.ps1
#>
[CmdletBinding()]
param(
  [string]$BinDir = 'target/release',
  [string]$Version
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

if (-not $Version) {
  $cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
  $Version = [regex]::Match($cargo, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"').Groups[1].Value
}
if ($Version -notmatch '^[1-9]\d*\.\d+\.\d+$') {
  throw "the Store needs a version like 1.0.0, not '$Version' (pass -Version)"
}

function Find-SdkTool([string]$name) {
  $cmd = Get-Command $name -ErrorAction SilentlyContinue
  if ($cmd) { return $cmd.Source }
  $found = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\$name" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
  if (-not $found) { throw "$name not found (install the Windows SDK)" }
  $found
}
function Invoke-SdkTool([string]$tool, [string[]]$arguments) {
  $log = & $tool @arguments
  if ($LASTEXITCODE -ne 0) { $log | Write-Host; throw "$(Split-Path $tool -Leaf) failed ($LASTEXITCODE)" }
}
$makeappx = Find-SdkTool 'makeappx.exe'
$makepri = Find-SdkTool 'makepri.exe'

$bin = Resolve-Path (Join-Path $root $BinDir)
$out = Join-Path $root 'target\store'
$layout = Join-Path $out 'layout'
if (Test-Path $layout) { Remove-Item -Recurse -Force $layout }
New-Item -ItemType Directory -Force $layout | Out-Null

foreach ($f in 'samtix.exe', 'samtix-settings.exe', 'samtix-rename.exe', 'samtix-utilities.exe', 'samtix_shell.dll') {
  Copy-Item (Join-Path $bin $f) $layout
}
Copy-Item (Join-Path $root 'packaging/store/assets') $layout -Recurse
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $layout 'LICENSE.txt')
Copy-Item (Join-Path $root 'NOTICE') (Join-Path $layout 'NOTICE.txt')

$manifest = (Get-Content (Join-Path $root 'packaging/store/AppxManifest.xml') -Raw).Replace('$VERSION$', "$Version.0")
[IO.File]::WriteAllText((Join-Path $layout 'AppxManifest.xml'), $manifest, (New-Object Text.UTF8Encoding $false))

# resources.pri picks the logo that fits the display scale.
$config = Join-Path $out 'priconfig.xml'
Invoke-SdkTool $makepri @('createconfig', '/cf', $config, '/dq', 'en-US', '/o')
# One package for everything: no split resource packages.
$xml = [xml](Get-Content $config -Raw)
$packaging = $xml.SelectSingleNode('//packaging')
if ($packaging) { [void]$packaging.ParentNode.RemoveChild($packaging); $xml.Save($config) }
Invoke-SdkTool $makepri @('new', '/pr', $layout, '/cf', $config, '/mn', (Join-Path $layout 'AppxManifest.xml'), '/of', (Join-Path $layout 'resources.pri'), '/o')

$msix = Join-Path $out "Samtix-$Version-x64.msix"
Invoke-SdkTool $makeappx @('pack', '/o', '/d', $layout, '/p', $msix)
Write-Host "built $msix ($([math]::Round((Get-Item $msix).Length / 1MB, 1)) MB)"
