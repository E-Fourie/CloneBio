//! Automatic snapshots, on the host side. Port of `main:electron/versions-host.js`. Before an edit that removes a lot (see
//! `clonebio_store::versions`), the page sends the sequence as it is, and a copy is kept in the app-data folder:
//!
//! ```text
//! <userData>/versions/<key>/<id>.gb       the sequence as GenBank text
//! <userData>/versions/<key>/<id>.json     { reason, label, length, features, created }
//! ```
//! They live in app data and never in the person's folders: nothing is created beside a file, and nothing is synced. A named version
//! is a separate thing the person asks for; it goes in the hidden .clonebio folder (see `sidecar`). The key comes from the file's real
//! path (as a recovery copy's does) or, for a sequence with no file yet, from a name the page makes up for that tab. The same text is
//! kept once, the newest few are always kept, and the rest are thinned by age and count.

use crate::atomic::write_file_atomic;
use crate::drafts::key_of;
use crate::error::{HostError, Result};
use crate::fsutil::{mtime_ms, sha256};
use crate::platform::Platform;
use clonebio_core::enzymes::locale_compare;
use clonebio_store::js::{num_value, slice16};
use clonebio_store::versions as V;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const MAX_TEXT: usize = 200 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct Key { pub path: Option<PathBuf>, pub tab_key: Option<String> }
impl Key {
    pub fn path(p: &Path) -> Key { Key { path: Some(p.to_path_buf()), tab_key: None } }
    pub fn tab(k: &str) -> Key { Key { path: None, tab_key: Some(k.to_string()) } }
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot { pub key: Key, pub text: String, pub reason: Option<String>, pub label: Option<String>, pub length: f64, pub features: f64 }

#[derive(Debug, Clone, PartialEq)]
pub struct Item { pub id: String, pub reason: String, pub label: String, pub length: f64, pub features: f64, pub created: String }

#[derive(Debug, Clone, PartialEq)]
pub struct Taken { pub id: String, pub kept: bool }

pub struct VersionsHost { p: Platform }

fn tab_key_ok(k: &str) -> bool { (8..=48).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') }

/// `Number(x) || 0` for a number that arrived as a value.
fn num_or_zero(v: Option<&Value>) -> f64 { v.and_then(|v| match v { Value::Number(n) => n.as_f64(), Value::String(s) => clonebio_store::js::number_of(s), _ => None }).filter(|n| !n.is_nan()).unwrap_or(0.0) }

impl VersionsHost {
    pub fn new(p: &Platform) -> Self { VersionsHost { p: p.clone() } }
    fn base(&self) -> PathBuf { self.p.user_data().join("versions") }
    fn dir_of(&self, key: &str) -> PathBuf { self.base().join(key) }

    pub fn key_of(&self, q: &Key) -> Option<String> {
        if let Some(p) = q.path.as_ref().filter(|p| !p.as_os_str().is_empty()) { return Some(key_of(p, &self.p.os)) }
        match &q.tab_key { Some(t) if tab_key_ok(t) => Some(format!("tab-{t}")), _ => None }
    }

    /// Newest first.
    pub fn list(&self, q: &Key) -> Vec<Item> {
        let Some(key) = self.key_of(q) else { return vec![] };
        let dir = self.dir_of(&key);
        let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
        let mut out = vec![];
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let Some(id) = n.strip_suffix(".json") else { continue };
            let Some(parsed) = V::parse_snapshot_id(id) else { continue };
            if !dir.join(format!("{id}.gb")).exists() { continue }
            let Ok(meta) = std::fs::read(e.path()).map_err(|_| ()).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|_| ())) else { continue };
            let s = |k: &str| match meta.get(k) { Some(v) if clonebio_store::js::truthy(v) => clonebio_store::js::to_s(v), _ => String::new() };
            out.push(Item { id: id.to_string(), reason: s("reason"), label: s("label"), length: num_or_zero(meta.get("length")), features: num_or_zero(meta.get("features")), created: { let c = s("created"); if c.is_empty() { parsed.iso } else { c } } });
        }
        out.sort_by(|a, b| locale_compare(&b.id, &a.id));
        out
    }

    fn prune(&self, key: &str) -> usize {
        let dir = self.dir_of(key);
        let Ok(rd) = std::fs::read_dir(&dir) else { return 0 };
        let entries: Vec<Value> = rd.flatten().filter_map(|e| { let n = e.file_name().to_string_lossy().into_owned(); let id = n.strip_suffix(".json")?.to_string(); V::parse_snapshot_id(&id)?; Some(json!({ "id": id })) }).collect();
        let mut n = 0;
        for id in V::plan_prune(&entries, self.p.now_ms(), &V::Opts::default()) {
            for ext in [".gb", ".json"] { let _ = std::fs::remove_file(dir.join(format!("{id}{ext}"))); }
            n += 1;
        }
        n
    }

    /// Returns `kept: false` when the newest snapshot already holds this text.
    pub fn snapshot(&self, q: &Snapshot) -> Result<Taken> {
        let Some(key) = self.key_of(&q.key) else { return Err(HostError::new("There is nowhere to keep that snapshot.")) };
        if q.text.is_empty() { return Err(HostError::new("Nothing to keep.")) }
        if q.text.len() > MAX_TEXT { return Err(HostError::new("That sequence is too big to snapshot.")) }
        let hash = sha256(q.text.as_bytes());
        let existing = self.list(&q.key);
        if let Some(first) = existing.first() {
            if let Some(newest) = V::parse_snapshot_id(&first.id) { if newest.sha12 == hash[..12] { return Ok(Taken { id: first.id.clone(), kept: false }) } }
        }
        let iso = self.p.now_iso();
        let id = V::snapshot_id(Some(&json!(iso)), &hash).map_err(HostError::new)?;
        let dir = self.dir_of(&key);
        std::fs::create_dir_all(&dir)?;
        if dir.join(format!("{id}.gb")).exists() { return Ok(Taken { id, kept: false }) }
        write_file_atomic(&dir.join(format!("{id}.gb")), q.text.as_bytes())?;
        let meta = json!({ "reason": slice16(q.reason.as_deref().unwrap_or(""), 0, 200), "label": slice16(q.label.as_deref().unwrap_or(""), 0, 200), "length": num_value(q.length), "features": num_value(q.features), "created": iso });
        write_file_atomic(&dir.join(format!("{id}.json")), meta.to_string().as_bytes())?;
        self.prune(&key);
        Ok(Taken { id, kept: true })
    }

    /// The text of one snapshot, checked against the hash its name carries.
    pub fn read(&self, q: &Key, id: &str) -> Result<String> {
        let key = self.key_of(q);
        let parsed = V::parse_snapshot_id(id);
        let (Some(key), Some(parsed)) = (key, parsed) else { return Err(HostError::new("That snapshot is not available.")) };
        let text = String::from_utf8_lossy(&std::fs::read(self.dir_of(&key).join(format!("{id}.gb")))?).into_owned();
        if sha256(text.as_bytes())[..12] != parsed.sha12 { return Err(HostError::new("That snapshot does not match its hash, so it was not used.")) }
        Ok(text)
    }

    /// At start: folders of snapshots for sequences that were never saved, and untouched for a long time, are removed.
    pub fn sweep(&self, days: Option<f64>) -> usize {
        let limit = self.p.now_ms() - days.unwrap_or(60.0) * 86_400_000.0;
        let Ok(rd) = std::fs::read_dir(self.base()) else { return 0 };
        let mut n = 0;
        for e in rd.flatten() {
            let key = e.file_name().to_string_lossy().into_owned();
            if !key.starts_with("tab-") { continue }
            let dir = self.dir_of(&key);
            let _ = (|| -> std::io::Result<()> {
                let files: Vec<PathBuf> = std::fs::read_dir(&dir)?.flatten().map(|e| e.path()).collect();
                let mut newest = 0.0f64;
                for f in &files { newest = newest.max(mtime_ms(&std::fs::metadata(f)?)) }
                if newest < limit {
                    for f in &files { std::fs::remove_file(f)? }
                    std::fs::remove_dir(&dir)?;
                    n += 1;
                }
                Ok(())
            })();
        }
        n
    }
}
