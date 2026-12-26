//! Saving over a person's own file without ever losing it. Port of `main:electron/savefile.js`.
//!
//! The rules, in order (this is what the storage specification calls the atomic write):
//!   1. the real file is found (a link is followed, so a link is never replaced by a plain file);
//!   2. a read-only file, or a folder that cannot be written, stops the save and says why;
//!   3. if the file on disk changed since the app read or last wrote it, nothing is written and the caller is told;
//!   4. the version on disk is copied to a backup folder the first time it would be replaced;
//!   5. the new text is written to a hidden temporary file in the same folder and flushed to disk;
//!   6. the file is checked once more, then the temporary file replaces it in one step (tried again for a moment
//!      if a virus scanner or sync tool is holding the file);
//!   7. the result is read back and compared with what was meant to be written.
//! Every outcome is a [`SaveResult`] with a `status`, so the caller can ask the person what to do.

use crate::atomic::is_retryable;
use crate::fsutil::{self, hex, mtime_ms, real_strict, sha256};
use crate::platform::random_bytes;
use clonebio_core::pathrules;
use clonebio_store::diskstamp::Stamp;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MIB: u64 = 1024 * 1024;
/// Above this the size and time are trusted before reading the whole file.
pub const LARGE: u64 = 32 * MIB;
/// Bigger files are not backed up.
pub const BACKUP_MAX_FILE: u64 = 64 * MIB;
pub const BACKUP_KEEP: usize = 10;
pub const BACKUP_DAYS: f64 = 90.0;
pub const BACKUP_TOTAL: u64 = 1024 * MIB;
pub const RETRY_DELAYS: [u64; 8] = [10, 20, 40, 80, 160, 320, 500, 500];

/// Versions already safe in this run (backed up or written by us): real path -> hashes.
#[derive(Default)]
pub struct Session { pub known: Mutex<HashMap<PathBuf, HashSet<String>>> }
impl Session {
    pub fn new() -> Self { Self::default() }
    fn has(&self, real: &Path, hash: &str) -> bool { self.known.lock().unwrap().get(real).is_some_and(|s| s.contains(hash)) }
    fn add(&self, real: &Path, hash: &str) { self.known.lock().unwrap().entry(real.to_path_buf()).or_default().insert(hash.to_string()); }
}

pub fn stamp_of(m: &fs::Metadata, hash: Option<String>) -> Stamp { Stamp { size: m.len() as f64, mtime_ms: mtime_ms(m), sha256: hash } }

/// The stamp of a file's bytes as just read from disk.
pub fn stamp_file(file: &Path, bytes: &[u8]) -> std::io::Result<Stamp> { Ok(stamp_of(&fs::metadata(file)?, Some(sha256(bytes)))) }

// ── the file's own style: a byte-order mark and the kind of line ends, kept when it is saved again ──
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Style { pub bom: bool, pub eol: String }

pub fn style_of(b: &[u8]) -> Style {
    let bom = b.len() >= 3 && b[0] == 0xEF && b[1] == 0xBB && b[2] == 0xBF;
    let (mut crlf, mut lf, mut cr) = (0usize, 0usize, 0usize);
    let end = b.len().min(1 << 20);
    let mut i = 0;
    while i < end {
        if b[i] == 0x0D {
            if b.get(i + 1) == Some(&0x0A) { crlf += 1; i += 1 } else { cr += 1 }
        } else if b[i] == 0x0A { lf += 1 }
        i += 1;
    }
    let eol = if crlf > lf && crlf >= cr { "\r\n" } else if cr > lf && cr > crlf { "\r" } else { "\n" };
    Style { bom, eol: eol.into() }
}

/// text -> bytes, with the file's own line ends and byte-order mark (the page always produces `\n`).
pub fn apply_style(text: &str, style: Option<&Style>) -> Vec<u8> {
    let mut t = text.to_string();
    if let Some(s) = style {
        if !s.eol.is_empty() && s.eol != "\n" {
            let mut out = String::with_capacity(t.len());
            let mut it = t.chars().peekable();
            while let Some(c) = it.next() {
                match c {
                    '\r' => { if it.peek() == Some(&'\n') { it.next(); } out.push_str(&s.eol) }
                    '\n' => out.push_str(&s.eol),
                    _ => out.push(c),
                }
            }
            t = out;
        }
    }
    let mut out = Vec::with_capacity(t.len() + 3);
    if style.is_some_and(|s| s.bom) { out.extend_from_slice(&[0xEF, 0xBB, 0xBF]) }
    out.extend_from_slice(t.as_bytes());
    out
}

// ── backups: a copy of what was on disk before it was replaced ──
pub fn file_key(real: &Path) -> String { sha256(real.to_string_lossy().as_bytes())[..16].to_string() }

/// `20261112T093200Z`.
fn stamp14(ms: f64) -> String {
    let f = clonebio_store::time::fields(ms.trunc());
    format!("{:04}{:02}{:02}T{:02}{:02}{:02}Z", f.year, f.month, f.day, f.hour, f.min, f.sec)
}

/// `path.extname`: the last dot of the name, unless it is the first character; the dot is included.
pub fn extname(p: &Path) -> String {
    let n = fsutil::basename(p);
    match n.rfind('.') { Some(i) if i > 0 => n[i..].to_string(), _ => String::new() }
}

fn make_backup(real: &Path, bytes: &[u8], hash: &str, backup_dir: &Path, now_ms: f64, os: &str) -> std::io::Result<PathBuf> {
    let l = |p: &Path| fsutil::long(p, os);
    let dir = backup_dir.join(file_key(real));
    fs::create_dir_all(l(&dir))?;
    let name = format!("{}-{}{}", stamp14(now_ms), &hash[..8], extname(real));
    let target = dir.join(&name);
    match OpenOptions::new().write(true).create_new(true).open(l(&target)) {
        Ok(mut f) => f.write_all(bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    prune_backups(backup_dir, &dir, now_ms);
    Ok(target)
}

struct Entry { p: PathBuf, mtime: f64, size: u64 }
fn list_files(d: &Path) -> std::io::Result<Vec<Entry>> {
    let mut out = vec![];
    for e in fs::read_dir(d)? {
        let p = e?.path();
        let st = fs::metadata(&p)?;
        if st.is_file() { out.push(Entry { mtime: mtime_ms(&st), size: st.len(), p }) }
    }
    out.sort_by(|a, b| b.mtime.partial_cmp(&a.mtime).unwrap_or(std::cmp::Ordering::Equal));
    Ok(out)
}

/// Keep the newest 10 of each file, nothing older than 90 days, and no more than 1 GiB in all (oldest go first).
pub fn prune_backups(backup_dir: &Path, dir: &Path, now_ms: f64) {
    let _ = (|| -> std::io::Result<()> {
        for (i, f) in list_files(dir)?.iter().enumerate() {
            if i >= BACKUP_KEEP || now_ms - f.mtime > BACKUP_DAYS * 86_400_000.0 { let _ = fs::remove_file(&f.p); }
        }
        let mut all = vec![];
        for d in fs::read_dir(backup_dir)? {
            if let Ok(v) = list_files(&d?.path()) { all.extend(v) }
        }
        all.sort_by(|a, b| a.mtime.partial_cmp(&b.mtime).unwrap_or(std::cmp::Ordering::Equal));
        let mut total: u64 = all.iter().map(|f| f.size).sum();
        for f in &all {
            if total <= BACKUP_TOTAL { break }
            let _ = fs::remove_file(&f.p);
            total -= f.size;
        }
        Ok(())
    })();      // pruning is housekeeping: a failure here never blocks a save
}

// ── the temporary file: a copy of the original's attributes where the system can do it, so tags and permissions survive ──
fn copy_attributes(os: &str, from: &Path, to: &Path) -> bool {
    match os {
        "darwin" => std::process::Command::new("/bin/cp").arg("-p").arg(from).arg(to).output().map(|o| o.status.success()).unwrap_or(false),
        "win32" => fs::copy(from, to).is_ok(),
        _ => false,
    }
}

/// Options for [`save_file_safely`]. All optional.
pub struct SaveOpts<'a> {
    /// The stamp the app last saw on disk, or `None` when there is none to compare with.
    pub baseline: Option<Stamp>,
    /// Write even though the file changed (the person chose to replace it).
    pub force: bool,
    pub skip_backup: bool,
    pub backup_dir: Option<PathBuf>,
    pub session: Option<&'a Session>,
    /// Platform name for the path rules (default: this machine's).
    pub platform: Option<String>,
    pub retry_delays: Vec<u64>,
    /// ms since the epoch, for the backup's name and its pruning (default: the system clock).
    pub now: Option<&'a dyn Fn() -> f64>,
    /// Test hook, called once the file has been checked and before it is replaced.
    pub after_check: Option<&'a dyn Fn(&Path)>,
    /// Test hook standing for the platform's attribute copy; `true` when it copied.
    pub platform_copy: Option<&'a dyn Fn(&Path, &Path) -> bool>,
}
impl Default for SaveOpts<'_> {
    fn default() -> Self {
        SaveOpts { baseline: None, force: false, skip_backup: false, backup_dir: None, session: None, platform: None, retry_delays: RETRY_DELAYS.to_vec(), now: None, after_check: None, platform_copy: None }
    }
}

/// What `theirs` carries in a conflict.
#[derive(Debug, Clone, PartialEq)]
pub struct Theirs { pub size: f64, pub mtime_ms: f64, pub sha256: Option<String> }

/// `{ status, ... }` of the JS: `ok`, `conflict`, `readonly`, `nodirwrite`, `backup-failed`, `locked`, `verify-failed` or `error`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SaveResult {
    pub status: String,
    pub path: Option<PathBuf>,
    pub stamp: Option<Stamp>,
    pub backup: Option<PathBuf>,
    pub message: Option<String>,
    pub code: Option<String>,
    pub theirs: Option<Theirs>,
}
impl SaveResult {
    fn s(status: &str) -> Self { SaveResult { status: status.into(), ..Default::default() } }
    fn err(path: Option<&Path>, e: &std::io::Error) -> Self { SaveResult { path: path.map(Path::to_path_buf), message: Some(e.to_string()), code: crate::error::io_code(e).map(str::to_string), ..Self::s("error") } }
    pub fn ok(&self) -> bool { self.status == "ok" }
}

/// Is the folder one a file can be made in? Learned by making one (a temporary file the app's own watchers ignore).
pub fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!("{}{}.tmp", pathrules::TEMP_PREFIX, hex(&random_bytes(4))));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => { let _ = fs::remove_file(&probe); true }
        Err(_) => false,
    }
}

fn file_read_only(real: &Path, st: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if st.permissions().mode() & 0o200 == 0 { return true }
        OpenOptions::new().write(true).open(real).is_err()
    }
    #[cfg(not(unix))]
    { let _ = real; st.permissions().readonly() }
}

fn set_mode_like(tmp: &Path, st: &fs::Metadata) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(tmp, fs::Permissions::from_mode(st.permissions().mode() & 0o7777));
    }
    #[cfg(not(unix))]
    { let _ = (tmp, st); }
}

pub fn save_file_safely(target: &Path, data: &[u8], opts: SaveOpts) -> SaveResult {
    let os = opts.platform.clone().unwrap_or_else(|| crate::platform::system_os().to_string());
    let sys_now = || crate::platform::Clock::now_ms(&crate::platform::SystemClock);
    let now = |o: &SaveOpts| o.now.map_or_else(sys_now, |f| f());
    // a path that Windows cannot write is said plainly, before anything is tried
    let len = pathrules::check_length(&target.to_string_lossy(), &os);
    if !len.ok { return SaveResult { message: len.message, code: Some("ENAMETOOLONG".into()), ..SaveResult::s("error") } }
    let (real, st) = match real_strict(target).and_then(|r| fs::metadata(&r).map(|m| (r, m))) {
        Ok((r, m)) => (r, Some(m)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (target.to_path_buf(), None),
        Err(e) => return SaveResult::err(None, &e),
    };
    if let Some(m) = &st { if !m.is_file() { return SaveResult { message: Some("This is not a file.".into()), ..SaveResult::s("error") } } }
    let dir = fsutil::dirname(&real);

    // 2. can it be written?
    if let Some(m) = &st {
        if file_read_only(&real, m) { return SaveResult { path: Some(real), ..SaveResult::s("readonly") } }
    }
    if !dir_writable(&dir) { return SaveResult { path: Some(real), ..SaveResult::s("nodirwrite") } }

    // 3. did it change since it was read?
    let (mut disk_bytes, mut disk_hash): (Option<Vec<u8>>, Option<String>) = (None, None);
    if let Some(m) = &st {
        if let (Some(b), false) = (&opts.baseline, opts.force) {
            let mut same = false;
            if m.len() as f64 == b.size {
                if m.len() >= LARGE && (mtime_ms(m) - b.mtime_ms).abs() < 1.0 { same = true }
                else if let Ok(bytes) = fs::read(&real) {
                    let h = sha256(&bytes);
                    same = Some(&h) == b.sha256.as_ref();
                    disk_hash = Some(h);
                    disk_bytes = Some(bytes);
                }
            }
            if !same {
                if disk_hash.is_none() && m.len() <= LARGE { if let Ok(bytes) = fs::read(&real) { disk_hash = Some(sha256(&bytes)) } }
                return SaveResult { path: Some(real), theirs: Some(Theirs { size: m.len() as f64, mtime_ms: mtime_ms(m), sha256: disk_hash }), ..SaveResult::s("conflict") };
            }
        }
    }

    // 4. keep what is there before replacing it (once per version)
    let mut backup = None;
    let default_session = Session::new();
    let session = opts.session.unwrap_or(&default_session);
    if let (Some(m), Some(bdir), false) = (&st, &opts.backup_dir, opts.skip_backup) {
        if m.len() <= BACKUP_MAX_FILE {
            let r = (|| -> std::io::Result<Option<PathBuf>> {
                if disk_bytes.is_none() { let b = fs::read(&real)?; disk_hash = Some(sha256(&b)); disk_bytes = Some(b); }
                let h = disk_hash.clone().unwrap();
                if !session.has(&real, &h) {
                    let p = make_backup(&real, disk_bytes.as_ref().unwrap(), &h, bdir, now(&opts), &os)?;
                    session.add(&real, &h);
                    return Ok(Some(p));
                }
                Ok(None)
            })();
            match r { Ok(p) => backup = p, Err(e) => return SaveResult { path: Some(real), message: Some(e.to_string()), ..SaveResult::s("backup-failed") } }
        }
    }

    // 5. write the temporary file next to it
    let tmp = dir.join(format!("{}{}.tmp", pathrules::TEMP_PREFIX, hex(&random_bytes(4))));
    let cleanup = || { let _ = fs::remove_file(&tmp); };
    let written = (|| -> Result<(), SaveResult> {
        let io = |e: std::io::Error| SaveResult::err(Some(&real), &e);
        let mut f = if let Some(m) = &st {
            let copied = match opts.platform_copy { Some(c) => c(&real, &tmp), None => copy_attributes(&os, &real, &tmp) };
            let f = if copied { OpenOptions::new().read(true).write(true).open(&tmp).map_err(io)? } else { OpenOptions::new().write(true).create(true).truncate(true).open(&tmp).map_err(io)? };
            if copied { f.set_len(0).map_err(io)?; }
            let _ = m;
            f
        } else { OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(io)? };
        f.write_all(data).map_err(io)?;
        f.sync_all().map_err(io)?;
        drop(f);
        if let Some(m) = &st { set_mode_like(&tmp, m) }

        // 6. check again, then replace in one step
        if let Some(m) = &st {
            if let Some(h) = opts.after_check { h(&real) }
            let st2 = fs::metadata(&real).ok();
            if st2.as_ref().is_none_or(|s2| s2.len() != m.len() || mtime_ms(s2) != mtime_ms(m)) {
                cleanup();
                return Err(SaveResult { path: Some(real.clone()), theirs: st2.map(|s2| Theirs { size: s2.len() as f64, mtime_ms: mtime_ms(&s2), sha256: None }), ..SaveResult::s("conflict") });
            }
        }
        let mut last: Option<std::io::Error> = None;
        let mut renamed = false;
        for attempt in 0..=opts.retry_delays.len() {
            match fs::rename(&tmp, &real) {
                Ok(()) => { renamed = true; break }
                Err(e) => {
                    let retry = is_retryable(&e) && attempt < opts.retry_delays.len();
                    last = Some(e);
                    if !retry { break }
                    let jitter = 1.0 + (random_bytes(1)[0] as f64 / 255.0) * 0.25;
                    std::thread::sleep(std::time::Duration::from_millis((opts.retry_delays[attempt] as f64 * jitter) as u64));
                }
            }
        }
        if !renamed {
            cleanup();
            let e = last.unwrap();
            if is_retryable(&e) { return Err(SaveResult { path: Some(real.clone()), code: crate::error::io_code(&e).map(str::to_string), ..SaveResult::s("locked") }) }
            return Err(SaveResult::err(Some(&real), &e));
        }
        Ok(())
    })();
    if let Err(r) = written { cleanup(); return r }

    // flush the folder entry where the system allows it
    #[cfg(unix)]
    if let Ok(d) = fs::File::open(&dir) { let _ = d.sync_all(); }

    // 7. read it back
    let wrote_hash = sha256(data);
    let mut back = vec![];
    if let Err(e) = fs::File::open(&real).and_then(|mut f| f.read_to_end(&mut back)) {
        return SaveResult { path: Some(real), message: Some(e.to_string()), backup, ..SaveResult::s("verify-failed") };
    }
    if sha256(&back) != wrote_hash {
        return SaveResult { path: Some(real), message: Some("The saved file does not match what was written.".into()), backup, ..SaveResult::s("verify-failed") };
    }
    session.add(&real, &wrote_hash);
    match fs::metadata(&real) {
        Ok(m3) => SaveResult { path: Some(real), stamp: Some(stamp_of(&m3, Some(wrote_hash))), backup, ..SaveResult::s("ok") },
        Err(e) => SaveResult::err(Some(&real), &e),
    }
}
