//! Windows only: puts the app icon and the version information into the exe (the icon Explorer, the taskbar and the title bar show).
//! Nothing here can fail the build: when the icon, `rc.exe` or the target is not there, a `cargo:warning` says so and the exe is built
//! without them. UNTESTED ON WINDOWS (written on a Mac, which cannot run `rc.exe`).
//!
//! Needs `rc.exe` from the Windows SDK (found on PATH in a "Developer Command Prompt", or named by `CLONEBIO_RC`), and the icon from
//! `build/icon.ico` of the repository (or `CLONEBIO_ICON`); `scripts/package-windows.ps1` makes the icon and sets both up.
use std::path::{Path, PathBuf};

fn main() {
    for v in ["CLONEBIO_RC", "CLONEBIO_ICON"] { println!("cargo:rerun-if-env-changed={v}"); }
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") { return }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let icon = std::env::var_os("CLONEBIO_ICON").map(PathBuf::from).unwrap_or_else(|| manifest.join("../../build/icon.ico"));
    println!("cargo:rerun-if-changed={}", icon.display());
    if !icon.is_file() { println!("cargo:warning=no icon at {}: the exe is built without one (run scripts/package-windows.ps1)", icon.display()); return }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let ver = |k: &str| std::env::var(k).unwrap_or_else(|_| "0".into());
    let (maj, min, pat) = (ver("CARGO_PKG_VERSION_MAJOR"), ver("CARGO_PKG_VERSION_MINOR"), ver("CARGO_PKG_VERSION_PATCH"));
    let full = format!("{maj}.{min}.{pat}");
    let icon_s = icon.canonicalize().unwrap_or(icon).to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "\\\\");
    let rc = format!(
        "1 ICON \"{icon_s}\"\n\
         1 VERSIONINFO\nFILEVERSION {maj},{min},{pat},0\nPRODUCTVERSION {maj},{min},{pat},0\nFILEOS 0x4\nFILETYPE 0x1\n{{\n\
         BLOCK \"StringFileInfo\"\n{{\nBLOCK \"040904B0\"\n{{\n\
         VALUE \"ProductName\", \"CloneBio\\0\"\nVALUE \"FileDescription\", \"CloneBio\\0\"\nVALUE \"FileVersion\", \"{full}\\0\"\nVALUE \"ProductVersion\", \"{full}\\0\"\n\
         VALUE \"OriginalFilename\", \"CloneBio.exe\\0\"\nVALUE \"LegalCopyright\", \"Apache-2.0 licence\\0\"\n}}\n}}\n\
         BLOCK \"VarFileInfo\"\n{{\nVALUE \"Translation\", 0x409, 0x4B0\n}}\n}}\n");
    let rc_file = out.join("clonebio.rc");
    let res_file = out.join("clonebio.res");
    if std::fs::write(&rc_file, rc).is_err() { println!("cargo:warning=could not write the resource script"); return }
    let rc_exe = std::env::var("CLONEBIO_RC").unwrap_or_else(|_| "rc.exe".into());
    match std::process::Command::new(&rc_exe).arg("/nologo").arg("/fo").arg(&res_file).arg(&rc_file).output() {
        Ok(o) if o.status.success() && Path::new(&res_file).is_file() => println!("cargo:rustc-link-arg-bins={}", res_file.display()),
        Ok(o) => println!("cargo:warning=rc.exe failed, the exe has no icon: {}", String::from_utf8_lossy(&o.stdout).lines().chain(String::from_utf8_lossy(&o.stderr).lines()).take(3).collect::<Vec<_>>().join(" | ")),
        Err(e) => println!("cargo:warning=could not run {rc_exe} ({e}): the exe is built without an icon; use a Developer Command Prompt or set CLONEBIO_RC"),
    }
}
