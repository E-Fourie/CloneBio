# Packaging the native build

Unsigned by owner decision (freeware, no certificates). Nothing here uploads anything except the release workflow, which makes a **draft** release that a person must publish.

## What a release contains, and why those names

Version 2.0.0 replaces the Electron app, and installed Electron 1.x copies must be able to update into it with their own updater. That updater (read from `main:electron/updates.js`, `main:electron/macupdate.js`, `main:electron/main.js` lines ~340-390 and `main:package.json` `build`) fixes the release layout:

| File | Why |
|---|---|
| `CloneBio-<ver>-mac-universal.dmg` | A Mac 1.x copy takes the **first asset whose name ends `.dmg`**, downloads it, finds its line in `SHA256SUMS.txt`, mounts it and copies **`CloneBio.app` from the disk image root** over the running bundle. So: exactly one `.dmg`, `CloneBio.app` at its root, Intel and Apple silicon in one binary (`lipo`). |
| `SHA256SUMS.txt` | `<sha256>  <exact file name>` lines (`shasum -a 256` format). |
| `CloneBio-<ver>-win-x64-setup.exe` | An installed Windows 1.x copy uses electron-updater (GitHub provider, `allowPrerelease`) and `quitAndInstall(false, true)`: it downloads the installer named in `latest.yml` and runs it as `setup.exe --updated --force-run`. Exactly one non-portable `.exe`. |
| `latest.yml` | electron-builder format: `version`, `files[{url, sha512 (base64), size}]`, `path`, `sha512`, `releaseDate`. Made by `scripts/release_files.py`. No `.blockmap`, so electron-updater downloads the whole file. |
| `CloneBio-<ver>-win-x64-portable.exe` | The old updater offers this name for portable copies. For the native app it is the exe on its own (see below). |
| `CloneBio-<ver>-win-x64.zip` | App, `bin\clonebio.exe` (command line) and the licence files, for people who do not want an installer. |

Asset URLs must start with `https://github.com/E-Fourie/CloneBio/releases/download/` (the old updater refuses others), so the tag is `v<ver>` on that repository. The bundle identifier stays `au.clonebio.app`, so file associations and settings carry over. `scripts/release_files.py` refuses to finish if there is not exactly one `.dmg` and one non-portable `.exe`, or if the names are not the ones above. `crates/clonebio-net/tests/release_assets.rs` checks that the Rust updater picks the same three files from the same names (the old JavaScript picker, run once over the same list, chose the same three).

## macOS

    bash scripts/package-native.sh                 # this Mac's chip: dist/CloneBio-<ver>-mac-arm64.dmg (or -x64)
    UNIVERSAL=1 bash scripts/package-native.sh     # dist/CloneBio-<ver>-mac-universal.dmg (what the release workflow runs)

Builds `clonebio-app` and `clonebio-cli` in release mode and writes to `dist/` (gitignored):

- `CloneBio.app`: `Contents/MacOS/CloneBio`, `Info.plist` (bundle id `au.clonebio.app`, version from the workspace `Cargo.toml`, `NSHighResolutionCapable`, the Electron build's document types and exported UTIs), `icon.icns` and `doc.icns` (made by `sips` + `iconutil` from `build/icon.svg` and `build/doc.svg`), licence files.
- the `.dmg`: the app **at the root** plus an `/Applications` symlink (plain `hdiutil` UDZO; no background image or icon layout).
- `CloneBio.app/Contents/Resources/clonebio`: the CLI and the local AI-agent (MCP) server inside the app (`docs/AGENT.md`); `dist/clonebio` is the same file.
- `dist/SHA256SUMS.txt` for the `.dmg`.

Verified on a Mac: the default (single-architecture) path, which builds the app, the dmg and the checksum file. **Not verified:** `UNIVERSAL=1` (needs both Rust targets installed; run on a real Mac or the `macos-latest` runner), and an actual update from a 1.x Mac install into the result (the old updater's script was read, not run against it). Unsigned: first launch needs the Privacy & Security step described in the README.

## Windows

**Everything in this section has never been run.** It was written on a Mac that has neither Windows nor `makensis`, and neither the workflow nor the Windows script has been executed anywhere.

    powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1

Needs Windows 10/11, rustup (MSVC), the C++ build tools (they bring `rc.exe`), and NSIS 3 (`makensis`; preinstalled on GitHub's `windows-latest`). It builds the two executables, assembles one folder (`CloneBio.exe`, `bin\clonebio.exe`, licences: the app and the CLI cannot both be called `clonebio.exe` in one folder, Windows file names being case-insensitive), compiles `scripts/installer.nsi` into the setup, copies the app exe as the portable file and zips the folder. `build\icon.ico` and `build\doc.ico` are committed (made on a Mac by `scripts/make_ico.py` from the SVGs).

### The installer (`scripts/installer.nsi`)

Per user (`$LOCALAPPDATA\Programs\CloneBio` by default, changeable; no admin rights), Start Menu and desktop shortcuts named CloneBio, file types registered under `HKCU\Software\Classes` (through `OpenWithProgids`, so another program's default is not taken over; same extension list as the Mac bundle), an uninstaller `Uninstall CloneBio.exe` registered in `HKCU\...\Uninstall`. User data in `%APPDATA%\CloneBio` is never removed by it.

Upgrading an Electron 1.x install: electron-builder registered it under `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\2edd3ba1-7f9b-5f29-b363-d9bc11acf852` (`UninstallString`, e.g. `"<dir>\Uninstall CloneBio.exe" /currentuser`) and `HKCU\Software\2edd3ba1-...` (`InstallLocation`). That GUID is `uuid5(50e065bc-3134-11e6-9bab-38c9862bdaf3, "au.clonebio.app")`, checked against `app-builder-lib/out/targets/nsis/NsisTarget.js` and the NSIS templates in `main`'s `node_modules`, and recomputed with Python and with `builder-util-runtime`'s own `UUID.v5` (both give the same value). The installer reads those keys, and if the install is not its own (it marks its own with `NativeApp=1`) copies the old uninstaller to a temporary place and runs it as electron-builder itself does when updating (`/S /KEEP_APP_DATA /currentuser --updated _?=<dir>`), then installs into the same folder. It writes the same two keys, so Windows shows one CloneBio. It honours `--force-run` (and any silent install) by starting the app at the end. A machine-wide (HKLM, "all users") Electron install is **not** handled: that needs administrator rights; such a user must uninstall it by hand.

I tried to compile it on the Mac with Homebrew's `makensis` 3.13: that build aborts with `std::bad_alloc` on even a three-line script (`Name`, `OutFile`, an empty `Section`) on this macOS, so no check was possible and the script was only read through by eye. What cannot be known without running it: whether `makensis` accepts the script (syntax, the `WordFind` quote parsing, `GetOptions` on a bare switch), whether the old uninstaller exits cleanly when run this way, and whether electron-updater is happy with the file. electron-updater also normally verifies a publisher signature only when the installed app carries `publisherName`; the 1.x app is unsigned, so none is expected.

### Portable exe

The portable file is the app exe renamed. Without a marker it stores data in `%APPDATA%\CloneBio` like an installed copy. With an empty `CloneBio.portable` beside it, everything is kept in `CloneBioData` beside it (`clonebio-host/src/portable.rs`; the app sets `PORTABLE_EXECUTABLE_DIR` to the exe's folder itself, because the Electron launcher that used to set it is gone). A Windows exe with no `Uninstall CloneBio.exe` beside it counts as portable for updates: "Update now" opens the release page instead of running the setup file.

### In-app update on Windows

An installed native copy does what the Mac copy does: downloads the setup named by the release check, checks it against `SHA256SUMS.txt`, then runs it (`clonebio-app/src/glue/update.rs`) and quits. The installer finds the existing install through the registry keys above. Never run on Windows.

### Icon and version resource

`crates/clonebio-app/build.rs` (no new dependency) writes an `.rc` with the icon (`build\icon.ico`, or `CLONEBIO_ICON`) and the
version info, runs `rc.exe` (on PATH, or `CLONEBIO_RC`) and links the `.res` into the app exe only (`rustc-link-arg-bins`). It does
nothing off Windows/MSVC, and any failure is a `cargo:warning` and an exe without an icon, never a failed build. The window and
taskbar icon come from this resource (winit uses the exe's first icon), so there is no runtime `with_icon`. The `build\\doc.ico` is committed for file types (the installer registers `CloneBio.exe`'s own icon for them at the moment, not `doc.ico`). Not run on Windows.

### Console window

`main.rs` has `#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]`, so a release exe opens
no console. Because of that, every helper program the app starts (PowerShell for the Recycle Bin and clipboard, `attrib`) is started
with `CREATE_NO_WINDOW` (`clonebio_host::fsutil::no_window`), or each would flash a console window.

### Installer and file associations

See "The installer" above: file types are registered by the installer (`scripts/installer.nsi`). The portable exe and the zip register nothing.

### Compile checks that were done from the Mac

`rustup target add x86_64-pc-windows-msvc` works (no admin). `cargo check --target x86_64-pc-windows-msvc --all-targets` passes for
core, host, store and cli as they are. `ring` (through `clonebio-net`, so also the app) compiles C and the Mac has no Windows headers;
it was checked with Apple clang, empty stub headers and a fake archiver (`CC_x86_64_pc_windows_msvc=clang`, `CFLAGS_...=--target=x86_64-pc-windows-msvc -ffreestanding -isystem <stubs>`,
`AR_...=<script that creates the .a>`), which is enough for `cargo check` (it type-checks all Rust, never links). With that, net and the
app (lib, bin and tests) check clean for Windows. A real build and any run still need Windows.

### Untested on Windows (nothing here has run on Windows)

- the custom title bar: `lib.rs` uses `with_decorations(false)` on some path; window drag, resize, min/max/close buttons, snap layouts
- launching the downloaded installer for "Update now" (`clonebio-net`) and the app quitting cleanly for it
- the system open/save dialogs (`rfd`), move-to-recycle-bin via PowerShell, hidden sidecar folder via `attrib +h`
- DPI scaling on mixed-DPI displays, file-association launch with a path argument, long paths
- the portable-mode folder choice
