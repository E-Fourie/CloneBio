# Packaging the native build

Unsigned by owner decision (freeware, no certificates). Nothing here uploads anything.

## macOS (done, verified)

    scripts/package-native.sh

Builds `clonebio-app` and `clonebio-cli` in release mode and writes to `dist/` (gitignored):

- `CloneBio.app`: `Contents/MacOS/CloneBio`, `Info.plist` (bundle id `au.clonebio.app`, version from the workspace `Cargo.toml`,
  `NSHighResolutionCapable`, document types and exported UTIs copied from the Electron config in `package.json`), `icon.icns` and `doc.icns`
  (made by `sips` + `iconutil` from `build/icon.svg` and `build/doc.svg`, so the gitignored `build/*.icns` are not needed), licence files.
- `CloneBio-<version>-native.dmg`: the app plus an `/Applications` symlink (plain `hdiutil` UDZO; no background image or icon layout).
- `CloneBio.app/Contents/Resources/clonebio`: the same CLI and the local AI-agent (MCP) server, inside the app (one install gives both; `docs/AGENT.md`).
- `clonebio`: the CLI again, beside the app.

The binary is the host architecture only (arm64 on an Apple Silicon Mac). For a universal app, build both
`--target aarch64-apple-darwin` and `--target x86_64-apple-darwin` and join them with `lipo -create` (not done yet).
Unsigned: first launch needs right-click, Open (same as the Electron build).

## Windows (not built from the Mac)

Cross-building from this Mac was tried and does not work without installing a toolchain:
`rustup target add x86_64-pc-windows-gnu` succeeds, but `cargo check --target x86_64-pc-windows-gnu -p clonebio-app` stops with
`failed to find tool "x86_64-w64-mingw32-gcc"` (`ring`, via `clonebio-net`, compiles C). The `msvc` target needs `cargo-xwin` plus clang.
Neither is installed, and no system-wide toolchain was installed. So the Windows exe must be built on Windows (or with mingw / cargo-xwin installed).

On Windows 10/11 with rustup (MSVC target is the default) and the "Desktop development with C++" build tools:

    cargo build --release -p clonebio-app -p clonebio-cli
    copy target\release\clonebio-app.exe dist\CloneBio.exe
    copy target\release\clonebio.exe dist\clonebio.exe

Keep `clonebio.exe` in the same folder as `CloneBio.exe` (the agent server is `clonebio.exe mcp`; `docs/AGENT.md` gives the config).

From the Mac, if you accept installing tools first: `brew install mingw-w64` then
`rustup target add x86_64-pc-windows-gnu` and `cargo build --release --target x86_64-pc-windows-gnu -p clonebio-app`;
or `cargo install cargo-xwin` (needs LLVM/clang) then `cargo xwin build --release --target x86_64-pc-windows-msvc -p clonebio-app`.

### Packaging script (UNTESTED: written on a Mac, never run on Windows)

`scripts/package-windows.ps1` (run on Windows in PowerShell: `powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1`):
makes `build\icon.ico` (16/32/48/256 from `build\icon.png`) and `build\doc.ico` (`npm run icons`, only if missing), finds `rc.exe`
from the Windows SDK, runs `cargo build --release --locked -p clonebio-app -p clonebio-cli`, and writes
`dist\CloneBio-<ver>-windows-x64.exe` (portable, one file), `dist\clonebio.exe` and `dist\CloneBio-<ver>-windows-x64.zip` (both
plus the licence files). No installer: the repo defines none for the native app (the NSIS settings in `package.json` belong to the
Electron build), so none was invented. Unsigned.

### Icon and version resource

`crates/clonebio-app/build.rs` (no new dependency) writes an `.rc` with the icon (`build\icon.ico`, or `CLONEBIO_ICON`) and the
version info, runs `rc.exe` (on PATH, or `CLONEBIO_RC`) and links the `.res` into the app exe only (`rustc-link-arg-bins`). It does
nothing off Windows/MSVC, and any failure is a `cargo:warning` and an exe without an icon, never a failed build. The window and
taskbar icon come from this resource (winit uses the exe's first icon), so there is no runtime `with_icon`. The `build\\doc.ico` for
file types is for the installer / registry step below (not done). Not run on Windows.

### Console window

`main.rs` has `#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]`, so a release exe opens
no console. Because of that, every helper program the app starts (PowerShell for the Recycle Bin and clipboard, `attrib`) is started
with `CREATE_NO_WINDOW` (`clonebio_host::fsutil::no_window`), or each would flash a console window.

### Installer and file associations

The Electron build used NSIS (per-user, no admin) and a portable exe. Neither exists for the native build. File associations
(`.gb .gbk .fasta .fa .ab1 ...`, list in `package.json` under `build.fileAssociations`) need registry keys under
`HKCU\Software\Classes` written by an installer (NSIS script or WiX), or by the app on first run. Portable mode is the
`CloneBio.portable` file beside the exe (`clonebio-host/src/portable.rs`).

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
