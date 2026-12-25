<#
  Package the native (Rust) CloneBio for Windows x64 into dist\ :
    CloneBio-<version>-win-x64-setup.exe      per-user NSIS installer (scripts\installer.nsi). This is the file installed Electron 1.x copies
                                              download and run when they self-update; it removes the old Electron install first.
    CloneBio-<version>-win-x64-portable.exe   the app exe alone, under the name the updaters tell "portable" by (add an empty
                                              CloneBio.portable beside it to keep all data beside it; without it, it uses %APPDATA%\CloneBio)
    CloneBio-<version>-win-x64.zip            app, the command line (bin\clonebio.exe) and the licence files, for people who do not want an installer
  scripts\release_files.py (run by the release workflow once the Mac file is there too) then writes SHA256SUMS.txt and latest.yml.

  !! NEVER RUN. Written on a Mac that cannot run Windows: nothing in this script has been executed, and scripts\installer.nsi has
  !! never been compiled. The first run on Windows (or the windows-latest job of .github/workflows/release.yml) is the first test.
  !! docs/rust-rewrite/PACKAGING.md lists what is unverified.

  Needs: Windows 10/11 x64, rustup with the MSVC toolchain and the "Desktop development with C++" build tools (they bring the Windows
  SDK, and with it rc.exe, which puts the icon into the exe), NSIS 3 (makensis; preinstalled on GitHub's windows-latest runners,
  else `choco install nsis`). build\icon.ico and build\doc.ico are committed (made on a Mac by scripts\make_ico.py).
  No code signing, nothing is uploaded, no build output is committed (dist\ is ignored).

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

foreach ($f in 'build\icon.ico', 'build\doc.ico', 'scripts\installer.nsi') { if (-not (Test-Path $f)) { throw "missing $f" } }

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

# ---- the folder that is installed (and zipped) ---------------------------------------------------------------------------------
# The app is CloneBio.exe and the command line bin\clonebio.exe: Windows file names are case-insensitive, so the two cannot share a folder.
python3 -I scripts\gen-rust-notices.py --check
if ($LASTEXITCODE) { throw 'THIRD-PARTY-NOTICES-RUST.txt is stale' }
$stage = Join-Path $Dist "stage-$Version"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $stage, (Join-Path $stage 'bin'), (Join-Path $stage 'font-licences') | Out-Null
Copy-Item $app (Join-Path $stage 'CloneBio.exe'); Copy-Item $cli (Join-Path $stage 'bin\clonebio.exe')
foreach ($f in 'LICENSE', 'NOTICE.md', 'THIRD-PARTY-NOTICES-RUST.txt', 'RESPONSIBILITIES.md') { Copy-Item $f $stage }
Copy-Item crates\clonebio-core\data\LICENSE-ViennaRNA.txt $stage
Copy-Item crates\clonebio-app\assets\fonts\LICENSES\* (Join-Path $stage 'font-licences'); Copy-Item crates\clonebio-app\assets\fonts\NOTICE.txt (Join-Path $stage 'font-licences')

# ---- the file types: the same list as the Mac bundle, read from scripts/package-native.sh (SEQ_EXT and TRACE_EXT) -----------------
$mac = Get-Content scripts\package-native.sh -Raw
$exts = @()
foreach ($name in 'SEQ_EXT', 'TRACE_EXT') {
  if ($mac -notmatch "(?m)^$name=`"([^`"]+)`"") { throw "no $name in scripts\package-native.sh" }
  $exts += $Matches[1].Trim() -split '\s+'
}
$extsNsh = Join-Path $Dist "exts-$Version.nsh"
$nsh = @('!macro ForEachExt MACRO') + ($exts | ForEach-Object { "  !insertmacro `${MACRO} $_" }) + @('!macroend')
Set-Content -Path $extsNsh -Value $nsh -Encoding ASCII

# ---- installer ------------------------------------------------------------------------------------------------------------------
$makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
if (-not $makensis) { $p = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'; if (Test-Path $p) { $makensis = $p } }
if (-not $makensis) { throw 'makensis not found: install NSIS 3 (choco install nsis)' }
$setup = Join-Path $Dist "CloneBio-$Version-win-x64-setup.exe"
Remove-Item $setup -Force -ErrorAction SilentlyContinue
& $makensis /V2 "/DVERSION=$Version" "/DOUTFILE=$setup" "/DSTAGE=$stage" "/DICON=$Root\build\icon.ico" "/DSIDEBAR=$Root\build\installer-sidebar.bmp" "/DEXTS_NSH=$extsNsh" scripts\installer.nsi
if ($LASTEXITCODE -or -not (Test-Path $setup)) { throw 'makensis failed' }

# ---- portable exe and zip ---------------------------------------------------------------------------------------------------------
$portable = Join-Path $Dist "CloneBio-$Version-win-x64-portable.exe"
Copy-Item $app $portable -Force
$zip = Join-Path $Dist "CloneBio-$Version-win-x64.zip"
Remove-Item $zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
Remove-Item $stage -Recurse -Force
Remove-Item $extsNsh -Force

Write-Host "built:"; Get-Item $setup, $portable, $zip | ForEach-Object { "  {0}  {1:N1} MB" -f $_.FullName, ($_.Length / 1MB) }
Write-Host "Unsigned: Windows SmartScreen will warn on first run (More info, Run anyway)."
Write-Host "Next (the release workflow does this): python3 scripts\release_files.py dist   writes SHA256SUMS.txt and latest.yml"
