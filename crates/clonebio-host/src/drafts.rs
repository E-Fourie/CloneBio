//! Unsaved work kept as real files, on the host side. Port of `main:electron/drafts-host.js`.
//!
//!   Drafts     a new document with content is an ordinary file in Documents/CloneBio/Drafts, visible to the person. It is the app's
//!              own file (the person never chose to put anything there), so it is rewritten after each burst of edits.
//!   Recovery   unsaved edits to an existing file are kept as a copy in the app-data folder (recovery/<key>.gb and .json) and offered
//!              back at the next start. The person's own file is never touched by this.
//!
//! Everything is confined: a draft is only written, read back or discarded inside the Drafts folder; recovery files only under recovery/.

use crate::atomic::write_file_atomic;
use crate::error::{HostError, Result};
use crate::fsutil::{self, basename, hex, mtime_ms, real, sha256};
use crate::platform::{random_bytes, Platform};
use crate::savefile::{apply_style, Style};
use clonebio_core::pathrules;
use clonebio_store::diskstamp::Stamp;
use clonebio_store::drafts::{self as rules, Facts, Local};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const SHELF_DAYS: f64 = 30.0;
pub const TEMP_MIN_AGE_MS: f64 = 10.0 * 60.0 * 1000.0;

/// What the app knows of a file it read or wrote: its stamp then, and its own style (BOM, line ends).
#[derive(Debug, Clone, PartialEq)]
pub struct DiskState { pub stamp: Stamp, pub style: Option<Style> }

pub type TrashFn = Arc<dyn Fn(&Path) -> std::result::Result<(), String> + Send + Sync>;
pub type StampOf = Arc<dyn Fn(&Path) -> Option<DiskState> + Send + Sync>;

#[derive(Debug, Clone, Default)]
pub struct WriteDraft { pub path: Option<PathBuf>, pub name: Option<String>, pub text: String }

#[derive(Debug, Clone, PartialEq)]
pub struct DraftInfo { pub path: PathBuf, pub dir: PathBuf, pub name: String }

#[derive(Debug, Clone, Default)]
pub struct WriteRecovery { pub path: PathBuf, pub text: String, pub dirty_since: Option<String> }

/// `restore`, `conflict` or `restore-missing`, with the text and what the file looked like when the edits began.
#[derive(Debug, Clone, PartialEq)]
pub struct Recovered { pub key: String, pub path: PathBuf, pub name: String, pub status: String, pub text: String, pub base: Option<Value>, pub style: Option<Value> }

pub struct DraftHost {
    p: Platform,
    documents: PathBuf,
    trash: Option<TrashFn>,
    stamp_of: StampOf,
    dir_cache: Mutex<Option<PathBuf>>,
}

impl DraftHost {
    pub fn new(p: &Platform) -> Self {
        DraftHost { p: p.clone(), documents: p.dirs.documents.clone(), trash: None, stamp_of: Arc::new(|_| None), dir_cache: Mutex::new(None) }
    }
    /// Where Documents is (default: the platform's).
    pub fn with_documents(mut self, d: &Path) -> Self { self.documents = d.to_path_buf(); self }
    /// Moves a file to the system trash (default: the file is deleted).
    pub fn with_trash(mut self, t: TrashFn) -> Self { self.trash = Some(t); self }
    pub fn with_stamp_of(mut self, f: StampOf) -> Self { self.stamp_of = f; self }

    fn rec_dir(&self) -> PathBuf { self.p.user_data().join("recovery") }

    /// The key stays the same when the file is later moved away or deleted: it is built from the folder's real path and the file's name.
    pub fn key(&self, p: &Path) -> String { key_of(p, &self.p.os) }

    // ── the visible Drafts folder ──
    pub fn drafts_dir(&self) -> PathBuf {
        let mut c = self.dir_cache.lock().unwrap();
        if let Some(d) = c.as_ref() { return d.clone() }
        let want = self.documents.join("CloneBio").join("Drafts");
        let ok = std::fs::create_dir_all(&want).is_ok() && crate::savefile::dir_writable(&want);
        let d = if ok { want } else {
            // Documents cannot be written: the app-data folder
            let d = self.p.user_data().join("Drafts");
            let _ = std::fs::create_dir_all(&d);
            d
        };
        *c = Some(d.clone());
        d
    }
    pub fn in_drafts(&self, p: &Path) -> bool { fsutil::inside_of(&real(&self.drafts_dir()), &real(&fsutil::resolve(p))) }

    /// A new draft gets its file name here; an existing one is rewritten in place.
    pub fn write_draft(&self, q: &WriteDraft) -> Result<DraftInfo> {
        if q.text.is_empty() { return Err(HostError::new("Nothing to keep.")) }
        let target = if let Some(t) = &q.path {
            if !self.in_drafts(t) { return Err(HostError::new("That is not a draft.")) }
            t.clone()
        } else {
            let dir = self.drafts_dir();
            let mut i = 0;
            loop {
                let t = dir.join(rules::draft_name(q.name.as_deref().unwrap_or(""), self.local_now(), &hex(&random_bytes(2)), &self.p.os));
                if !t.exists() { break t }
                i += 1;
                if i > 50 { return Err(HostError::new("Could not find a free name for the draft.")) }
            }
        };
        write_file_atomic(&target, q.text.as_bytes())?;
        Ok(DraftInfo { name: basename(&target), dir: self.drafts_dir(), path: target })
    }

    fn local_now(&self) -> Local {
        let f = clonebio_store::time::fields(self.p.now_ms().trunc() + self.p.local_offset_min as f64 * 60_000.0);
        Local { year: f.year, month: f.month, day: f.day, hour: f.hour, min: f.min }
    }

    /// The draft's content now lives in a saved file: the draft goes to the trash (or is deleted when the system has none).
    pub fn discard_draft(&self, p: &Path) -> bool {
        if p.as_os_str().is_empty() || !self.in_drafts(p) || !p.exists() { return false }
        let r = match &self.trash { Some(t) => t(p).map_err(|_| ()), None => std::fs::remove_file(p).map_err(|_| ()) };
        !(r.is_err() && std::fs::remove_file(p).is_err())
    }

    // ── recovery copies of unsaved edits to an existing file ──
    pub fn write_recovery(&self, q: &WriteRecovery) -> Result<String> {
        let k = self.key(&q.path);
        let st = (self.stamp_of)(&q.path);
        std::fs::create_dir_all(self.rec_dir())?;
        let now_iso = self.p.now_iso();
        let base = st.as_ref().map(|s| stamp_json(&s.stamp));
        let style = st.as_ref().and_then(|s| s.style.as_ref()).map(|s| serde_json::to_value(s).unwrap());
        let mut meta = Map::new();
        meta.insert("schema".into(), json!(1));
        meta.insert("path".into(), json!(fsutil::resolve(&q.path).to_string_lossy()));
        meta.insert("base".into(), base.clone().unwrap_or(Value::Null));
        meta.insert("style".into(), style.unwrap_or(Value::Null));
        meta.insert("savedAt".into(), json!(now_iso));
        let given = q.dirty_since.as_deref().filter(|s| !s.is_empty());
        meta.insert("dirtySince".into(), json!(given.unwrap_or(&now_iso)));
        if let Some(old) = read_json(&self.rec_dir().join(format!("{k}.json"))) {
            if let (Some(d), None) = (old.get("dirtySince").filter(|v| clonebio_store::js::truthy(v)), given) { meta.insert("dirtySince".into(), d.clone()); }
            if let (Some(b), true) = (old.get("base").filter(|v| clonebio_store::js::truthy(v)), base.is_none()) { meta.insert("base".into(), b.clone()); }
        }
        // the text first: a meta file never describes text that is not there
        write_file_atomic(&self.rec_dir().join(format!("{k}.gb")), q.text.as_bytes())?;
        write_file_atomic(&self.rec_dir().join(format!("{k}.json")), (serde_json::to_string_pretty(&Value::Object(meta)).unwrap() + "\n").as_bytes())?;
        Ok(k)
    }

    pub fn clear_recovery(&self, file: &Path) {
        let k = self.key(file);
        for ext in [".json", ".gb"] { let _ = std::fs::remove_file(self.rec_dir().join(format!("{k}{ext}"))); }
    }

    /// "Take theirs": the edits stay for 30 days in a shelf instead of being kept as live recovery.
    pub fn shelve(&self, file: &Path) -> bool {
        let k = self.key(file);
        let dir = self.rec_dir().join("shelved");
        (|| -> std::io::Result<()> {
            std::fs::create_dir_all(&dir)?;
            let stamp = self.p.now_iso().replace([':', '.'], "-");
            for ext in [".gb", ".json"] { std::fs::rename(self.rec_dir().join(format!("{k}{ext}")), dir.join(format!("{k}-{stamp}{ext}")))?; }
            Ok(())
        })().is_ok()
    }

    pub fn prune_shelf(&self) {
        let dir = self.rec_dir().join("shelved");
        let Ok(rd) = std::fs::read_dir(&dir) else { return };
        for e in rd.flatten() {
            let f = e.path();
            if let Ok(m) = std::fs::metadata(&f) { if self.p.now_ms() - mtime_ms(&m) > SHELF_DAYS * 86_400_000.0 { let _ = std::fs::remove_file(&f); } }
        }
    }

    /// At start: what each recovery copy means now. Completed saves are cleaned up; the rest are returned for the page to open.
    pub fn scan(&self) -> Vec<Recovered> {
        let mut out = vec![];
        let Ok(rd) = std::fs::read_dir(self.rec_dir()) else { return out };
        let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".json")).collect();
        names.sort();
        for n in names {
            let Some(meta) = read_json(&self.rec_dir().join(&n)) else { continue };
            let gb = self.rec_dir().join(format!("{}.gb", &n[..n.len() - 5]));
            let (Some(path), true) = (meta.get("path").and_then(Value::as_str), meta.get("schema").and_then(Value::as_i64) == Some(1)) else { continue };
            if !gb.exists() { continue }
            let Ok(text) = std::fs::read(&gb).map(|b| String::from_utf8_lossy(&b).into_owned()) else { continue };
            let disk_hash = std::fs::read(path).ok().map(|b| sha256(&b));
            let style = meta.get("style").filter(|v| v.is_object());
            let styled = {
                let s = style.map(|v| Style { bom: v.get("bom").is_some_and(clonebio_store::js::truthy), eol: v.get("eol").and_then(Value::as_str).unwrap_or("").to_string() });
                sha256(&apply_style(&text, s.as_ref()))
            };
            let status = rules::plan_recovery(&Facts {
                disk_hash,
                base_hash: meta.get("base").and_then(|b| b.get("sha256")).and_then(Value::as_str).map(str::to_string),
                draft_hash: Some(sha256(text.as_bytes())),
                draft_styled_hash: Some(styled),
            });
            if status == "complete" { self.clear_recovery(Path::new(path)); continue }
            out.push(Recovered { key: n[..n.len() - 5].to_string(), path: PathBuf::from(path), name: basename(Path::new(path)), status: status.into(), text, base: meta.get("base").filter(|v| !v.is_null()).cloned(), style: meta.get("style").filter(|v| !v.is_null()).cloned() });
        }
        out
    }

    /// Temporary files left by a save that was interrupted, older than ten minutes, in the folders given.
    pub fn clean_temps(&self, dirs: &[PathBuf]) -> usize {
        let mut n = 0;
        let mut seen: Vec<&PathBuf> = vec![];
        for d in dirs {
            if seen.contains(&d) { continue }
            seen.push(d);
            let Ok(rd) = std::fs::read_dir(d) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !is_temp_name(&name) { continue }
                let f = e.path();
                if let Ok(m) = std::fs::metadata(&f) { if self.p.now_ms() - mtime_ms(&m) > TEMP_MIN_AGE_MS && std::fs::remove_file(&f).is_ok() { n += 1 } }
            }
        }
        n
    }
}

/// `^\.~clonebio-[0-9a-f]{8}\.tmp$`
pub fn is_temp_name(n: &str) -> bool {
    n.strip_prefix(pathrules::TEMP_PREFIX).and_then(|r| r.strip_suffix(".tmp")).is_some_and(|h| h.len() == 8 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// The key of a file for recovery copies and snapshots: 32 hex digits from the real folder and the name.
pub fn key_of(p: &Path, os: &str) -> String {
    let full = fsutil::resolve(p);
    let k = real(&fsutil::dirname(&full)).join(basename(&full));
    sha256(pathrules::path_key(&k.to_string_lossy(), os).as_bytes())[..32].to_string()
}

pub fn read_json(f: &Path) -> Option<Value> { serde_json::from_slice(&std::fs::read(f).ok()?).ok() }

/// A stamp as JSON the way the JS writes it: whole numbers without a decimal point.
pub fn stamp_json(s: &Stamp) -> Value {
    let mut m = Map::new();
    m.insert("size".into(), clonebio_store::js::num_value(s.size));
    m.insert("mtimeMs".into(), clonebio_store::js::num_value(s.mtime_ms));
    if let Some(h) = &s.sha256 { m.insert("sha256".into(), json!(h)); }
    Value::Object(m)
}
