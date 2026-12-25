//! Replaces the installed CloneBio with the one in a newer release, without a signed app. Port of `main:electron/macupdate.js`.
//!
//! The new file is downloaded from CloneBio's own GitHub release, checked against the release's SHA256SUMS.txt, and (on a Mac) a small helper script
//! then waits for CloneBio to quit, copies the new app over the old one (keeping the old one until the copy is in place) and opens it. Nothing is
//! installed unless the checksum matches. [`stage`] (download and verify) is the same for every platform; everything that launches a process or quits
//! the app goes through [`Host`], so the decision logic is testable without touching a real app bundle.

use crate::transport::{Request, Transport};
use clonebio_core::hash::sha256_hex;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const PREFIX: &str = "https://github.com/E-Fourie/CloneBio/releases/download/";

/// "<sha256>  <file>" lines as written by `shasum -a 256`; returns the hash for `name`, or None.
pub fn hash_for(sums_text: &str, name: &str) -> Option<String> {
    for line in sums_text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let b = line.as_bytes();
        if b.len() < 65 || !b[..64].iter().all(u8::is_ascii_hexdigit) { continue }
        let rest = &line[64..];
        // \s+ then an optional *, then the name, then trailing space
        let trimmed = rest.trim_start();
        if trimmed.len() == rest.len() { continue }
        let file = trimmed.strip_prefix('*').unwrap_or(trimmed).trim_end();
        if file.is_empty() { continue }
        if file.rsplit('/').next() == Some(name) { return Some(line[..64].to_lowercase()) }
    }
    None
}

pub fn sha256_file(path: &Path) -> io::Result<String> { Ok(sha256_hex(&fs::read(path)?)) }

/// Where the new app goes: the copy that is running now, unless it is running from the disk image or a temporary (translocated) place, in which
/// case /Applications. `exe` is the path of the running program (.../CloneBio.app/Contents/MacOS/CloneBio), always read as a Mac path.
pub fn target_bundle(exe: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for p in exe.split('/') {
        match p { "" | "." => {} ".." => { parts.pop(); } x => parts.push(x) }
    }
    for _ in 0..3 { parts.pop(); }
    let bundle = format!("/{}", parts.join("/"));
    let odd = !bundle.to_lowercase().ends_with(".app") || bundle.starts_with("/Volumes/") || bundle.contains("/AppTranslocation/") || bundle.starts_with("/private/var/");
    if odd { "/Applications/CloneBio.app".into() } else { bundle }
}

/// The helper: $1 = process id of CloneBio, $2 = the .dmg, $3 = the app to replace, $4 = "noopen" (tests only).
pub const SCRIPT: &str = r#"#!/bin/sh
PID="$1"; DMG="$2"; TARGET="$3"; OPEN="$4"
# wait for CloneBio to quit; if it is still open after a minute, leave everything as it is
i=0
while kill -0 "$PID" 2>/dev/null; do
  i=$((i+1)); [ "$i" -gt 120 ] && { rm -rf "$(dirname "$DMG")"; exit 1; }
  sleep 0.5
done
MNT=$(mktemp -d /tmp/clonebio-mnt.XXXXXX) || exit 1
if hdiutil attach -nobrowse -readonly -noverify -mountpoint "$MNT" "$DMG" >/dev/null 2>&1; then
  SRC="$MNT/CloneBio.app"
  STAGE="$(dirname "$TARGET")/.CloneBio-update.app"
  if [ -d "$SRC" ]; then
    rm -rf "$STAGE"
    # copy the new app next to the old one first; the old one only moves aside once the copy is whole
    if ditto "$SRC" "$STAGE"; then
      if [ -d "$TARGET" ]; then mv "$TARGET" "$TARGET.old" || { rm -rf "$STAGE"; hdiutil detach "$MNT" -quiet -force; [ "$OPEN" = noopen ] || open "$TARGET"; exit 1; }; fi
      if mv "$STAGE" "$TARGET"; then
        rm -rf "$TARGET.old"
        xattr -dr com.apple.quarantine "$TARGET" 2>/dev/null
      else
        [ -d "$TARGET.old" ] && mv "$TARGET.old" "$TARGET"
      fi
    fi
    rm -rf "$STAGE"
  fi
  hdiutil detach "$MNT" -quiet -force
fi
rmdir "$MNT" 2>/dev/null
rm -rf "$(dirname "$DMG")"
[ "$OPEN" = noopen ] || open "$TARGET"
"#;

/// Everything that touches the running system. The real one is [`StdHost`]; tests record the calls instead.
pub trait Host {
    /// Whether files can be created in `dir` (the folder the new app has to be copied into).
    fn is_writable(&self, dir: &Path) -> bool;
    /// Starts the helper script detached, so it outlives the app.
    fn spawn_helper(&self, script: &Path, args: &[String]) -> io::Result<()>;
    /// Asks the app to quit, once the helper is waiting.
    fn quit(&self);
}

pub struct StdHost { pub on_quit: Box<dyn Fn()> }

impl Host for StdHost {
    fn is_writable(&self, dir: &Path) -> bool {
        let probe = dir.join(format!(".clonebio-write-test-{}", std::process::id()));
        match fs::File::create(&probe) { Ok(_) => { let _ = fs::remove_file(&probe); true } Err(_) => false }
    }
    fn spawn_helper(&self, script: &Path, args: &[String]) -> io::Result<()> {
        use std::process::{Command, Stdio};
        let mut c = Command::new("/bin/sh");
        c.arg(script).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(unix)]
        { use std::os::unix::process::CommandExt; c.process_group(0); }
        c.spawn().map(|_| ())
    }
    fn quit(&self) { (self.on_quit)() }
}

/// From the update check: the release file and its checksum list.
#[derive(Debug, Clone)]
pub struct Info { pub download: String, pub sums: String }

pub struct Env<'a> {
    pub exe: String,
    pub pid: u32,
    pub tmp: PathBuf,
    /// Tests only: the helper does not open the app at the end.
    pub noopen: bool,
    pub transport: &'a dyn Transport,
    pub host: &'a dyn Host,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged { pub dir: PathBuf, pub file: PathBuf, pub name: String }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed { pub target: String, pub script: PathBuf, pub dmg: PathBuf }

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && s.is_char_boundary(i + 1) && s.is_char_boundary(i + 3) {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(v); i += 3; continue }
        }
        out.push(b[i]); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file name of a release download address.
pub fn file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let path = path.strip_prefix("https://").map(|r| r.find('/').map(|i| &r[i..]).unwrap_or("")).unwrap_or(path);
    percent_decode(path.rsplit('/').next().unwrap_or(""))
}

fn make_temp_dir(base: &Path, prefix: &str) -> io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    for i in 0..100u32 {
        let d = base.join(format!("{prefix}{:x}{:x}{i}", nanos, std::process::id()));
        match fs::create_dir(&d) { Ok(()) => return Ok(d), Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue, Err(e) => return Err(e) }
    }
    Err(io::Error::other("no free temporary folder"))
}

/// Downloads the release file into a fresh folder under `tmp` and checks it against the release's checksum list. Whatever goes wrong, the
/// downloaded files do not stay behind. Nothing is installed here.
pub fn stage(info: &Info, tmp: &Path, transport: &dyn Transport) -> Result<Staged, String> {
    if !info.download.starts_with(PREFIX) || !info.sums.starts_with(PREFIX) { return Err("The release does not have the files the update needs.".into()) }
    let dir = make_temp_dir(tmp, "clonebio-update-").map_err(|e| e.to_string())?;
    let name = file_name(&info.download);
    let file = dir.join(&name);
    let run = || -> Result<(), String> {
        {
            let mut f = fs::File::create(&file).map_err(|e| e.to_string())?;
            let req = Request::get(info.download.clone()).header("User-Agent", "CloneBio-updater").timeout(Duration::from_secs(600)).max_bytes(1 << 30);
            let status = transport.download(&req, &mut f).map_err(|e| e.to_string())?;
            if !(200..300).contains(&status) { return Err(format!("The download failed ({status}).")) }
        }
        let req = Request::get(info.sums.clone()).header("User-Agent", "CloneBio-updater").timeout(Duration::from_secs(60)).max_bytes(1 << 20);
        let res = transport.send(&req).map_err(|e| e.to_string())?;
        if !res.ok() { return Err(format!("The checksum file could not be fetched ({}).", res.status)) }
        let want = hash_for(&res.text(), &name).ok_or_else(|| format!("The release's checksum file does not list {name}, so the download was not installed."))?;
        if sha256_file(&file).map_err(|e| e.to_string())? != want { return Err("The downloaded file does not match its checksum, so it was not installed.".into()) }
        Ok(())
    };
    match run() {
        Ok(()) => Ok(Staged { dir, file, name }),
        Err(e) => { let _ = fs::remove_dir_all(&dir); Err(e) }
    }
}

/// Mac: verify the download, write the helper, start it, and ask the app to quit.
pub fn install(info: &Info, env: &Env) -> Result<Installed, String> {
    if !info.download.starts_with(PREFIX) || !info.sums.starts_with(PREFIX) { return Err("The release does not have the files the update needs.".into()) }
    let target = target_bundle(&env.exe);
    let parent = Path::new(&target).parent().unwrap_or(Path::new("/")).to_path_buf();
    if !env.host.is_writable(&parent) {
        return Err(format!("CloneBio cannot write to {}, so it cannot replace itself there. Open the downloaded .dmg and drag CloneBio over the old one.", parent.display()));
    }
    let staged = stage(info, &env.tmp, env.transport)?;
    let script = staged.dir.join("install.sh");
    let started = (|| -> io::Result<()> {
        fs::write(&script, SCRIPT)?;
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&script, fs::Permissions::from_mode(0o700))?; }
        env.host.spawn_helper(&script, &[env.pid.to_string(), staged.file.display().to_string(), target.clone(), if env.noopen { "noopen".into() } else { String::new() }])
    })();
    if let Err(e) = started { let _ = fs::remove_dir_all(&staged.dir); return Err(e.to_string()) }
    env.host.quit();
    Ok(Installed { target, script, dmg: staged.file })
}
