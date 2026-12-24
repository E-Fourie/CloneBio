<#
  Package the native (Rust) CloneBio for Windows x64:
    dist\CloneBio-<version>-windows-x64.exe     the app, portable (one file; add an empty CloneBio.portable beside it to keep all data beside it)
    dist\clonebio.exe                           the command line and local AI-agent (MCP) server; keep it beside the app
    dist\CloneBio-<version>-windows-x64.zip     both, with the licence files

  !! UNTESTED. This was written on a Mac that cannot run Windows or build for it: nothing in this script has been run. Read it and
  !! run it step by step the first time; the places most likely to need a fix are marked "UNTESTED:".

  Needs: Windows 10/11 x64, rustup with the default MSVC toolchain and the "Desktop development with C++" build tools (they bring
  the Windows SDK, and with it rc.exe, which puts the icon into the exe). Node.js is needed only if build\icon.png / build\doc.ico
  are missing (npm run icons). No code signing, no installer, nothing is uploaded, no binary is committed (dist\ and build\*.ico are ignored).

  Usage (PowerShell, from anywhere):   powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1
#>
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$Root = (Get-Location).Path

$cargoToml = Get-Content Cargo.toml -Raw
if ($cargoToml -notmatch '(?ms)\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') { throw 'no version in Cargo.toml' }
$Version = $Matches[1]
$Dist = Join-Path $Root 'dist'
New-Item -ItemType Directory -Force $Dist | Out-Null

# ---- icons: build\icon.ico (16/32/48/256, PNG inside) from build\icon.png; build\doc.ico comes from scripts\make-icons.js -------------
function New-Ico([string]$Png, [string]$Out) {
  Add-Type -AssemblyName System.Drawing
  $src = [System.Drawing.Image]::FromFile($Png)
  $entries = @()
  foreach ($s in 16, 32, 48, 256) {
    $bmp = New-Object System.Drawing.Bitmap $s, $s
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.SmoothingMode = 'HighQuality'; $g.PixelOffsetMode = 'HighQuality'
    $g.DrawImage($src, 0, 0, $s, $s); $g.Dispose()
    $ms = New-Object System.IO.MemoryStream; $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    $entries += , @($s, $ms.ToArray())
  }
  $src.Dispose()
  $fs = [System.IO.File]::Create($Out); $w = New-Object System.IO.BinaryWriter $fs
  $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$entries.Count)
  $offset = 6 + 16 * $entries.Count
  foreach ($e in $entries) {
    $s = $e[0]; $d = $e[1]
    $w.Write([byte]($s % 256)); $w.Write([byte]($s % 256)); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$d.Length); $w.Write([uint32]$offset)
    $offset += $d.Length
  }
  foreach ($e in $entries) { $w.Write($e[1]) }
  $w.Close(); $fs.Close()
}
if (-not (Test-Path build\icon.ico) -or -not (Test-Path build\doc.ico)) {
  if (-not (Test-Path build\icon.png) -or -not (Test-Path build\doc.ico)) {
    # UNTESTED: scripts\make-icons.js uses @resvg/resvg-js from node_modules
    if (-not (Test-Path node_modules\@resvg)) { npm ci --ignore-scripts; if ($LASTEXITCODE) { throw 'npm ci failed' } }
    node scripts\make-icons.js; if ($LASTEXITCODE) { throw 'make-icons failed' }
  }
  if (-not (Test-Path build\icon.ico)) { New-Ico (Join-Path $Root 'build\icon.png') (Join-Path $Root 'build\icon.ico') }
}
Write-Host "icons: build\icon.ico, build\doc.ico"

# ---- rc.exe (embeds build\icon.ico and the version into the exe; crates\clonebio-app\build.rs runs it) -------------------------
if (-not $env:CLONEBIO_RC) {
  $rc = Get-Command rc.exe -ErrorAction SilentlyContinue
  if ($rc) { $env:CLONEBIO_RC = $rc.Source }
  else {
    # UNTESTED: the usual Windows SDK place
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $found = if (Test-Path $kits) { Get-ChildItem $kits -Recurse -Filter rc.exe -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match '\\x64\\' } | Sort-Object FullName -Descending | Select-Object -First 1 }
    if ($found) { $env:CLONEBIO_RC = $found.FullName } else { Write-Warning 'rc.exe not found (install the Windows SDK): the exe will have no icon' }
  }
}
$env:CLONEBIO_ICON = Join-Path $Root 'build\icon.ico'

# ---- build ----------------------------------------------------------------------------------------------------------------------
cargo build --release --locked -p clonebio-app -p clonebio-cli
if ($LASTEXITCODE) { throw 'cargo build failed' }
$app = 'target\release\clonebio-app.exe'; $cli = 'target\release\clonebio.exe'
foreach ($f in $app, $cli) { if (-not (Test-Path $f)) { throw "missing $f" } }

# ---- dist -------------------------------------------------------------------------------------------------------------------------
$exe = Join-Path $Dist "CloneBio-$Version-windows-x64.exe"
Copy-Item $app $exe -Force
Copy-Item $cli (Join-Path $Dist 'clonebio.exe') -Force
$zipDir = Join-Path $Dist "zip-$Version"
Remove-Item $zipDir -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $zipDir | Out-Null
Copy-Item $app (Join-Path $zipDir 'CloneBio.exe'); Copy-Item $cli (Join-Path $zipDir 'clonebio.exe')
foreach ($f in 'LICENSE', 'NOTICE.md', 'THIRD-PARTY-NOTICES.txt', 'THIRD-PARTY-NOTICES-RUST.txt', 'RESPONSIBILITIES.md') { Copy-Item $f $zipDir }
Copy-Item crates\clonebio-core\data\LICENSE-ViennaRNA.txt $zipDir
$fl = Join-Path $zipDir 'font-licences'; New-Item -ItemType Directory -Force $fl | Out-Null
Copy-Item crates\clonebio-app\assets\fonts\LICENSES\* $fl; Copy-Item crates\clonebio-app\assets\fonts\NOTICE.txt $fl
$zip = Join-Path $Dist "CloneBio-$Version-windows-x64.zip"
Remove-Item $zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $zipDir '*') -DestinationPath $zip
Remove-Item $zipDir -Recurse -Force

Write-Host "built:"; Get-Item $exe, (Join-Path $Dist 'clonebio.exe'), $zip | ForEach-Object { "  {0}  {1:N1} MB" -f $_.FullName, ($_.Length / 1MB) }
Write-Host "Unsigned: Windows SmartScreen will warn on first run (More info, Run anyway)."
Write-Host "No installer is made: none is defined in this repo for the native app (package.json's NSIS settings are the Electron build's)."
