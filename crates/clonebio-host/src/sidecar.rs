//! The hidden `.clonebio` folder beside a person's files, on the host side. Port of `main:electron/sidecar-host.js` (the pure rules are in
//! `clonebio_store::sidecar`).
//!
//! ```text
//! <folder the person chose>/.clonebio/
//!   README.txt  sidecar.json  .gitignore
//!   records/attachment|note|run|anchor|version|history/<uuid>.json      one small file per item
//!   objects/<aa>/<sha256>                                the bytes of each attachment, stored once
//!   cache/  tmp/                                         can always be deleted
//! ```
//! It is made only when the person first attaches a file or writes a note for a sequence; looking at a folder never makes it. Everything
//! is confined to the folders the person granted, written atomically, and checked when read back. Nothing here deletes a record by itself.
//!
//! The JS watched `records/` with `fs.watch`. The standard library has no watcher, so [`SidecarHost::watch`] registers a callback and
//! [`SidecarHost::poll`] (called by the window crate on a timer, or after a sync tool reports a change) compares a signature of the
//! record folders and calls it when they changed.

use crate::atomic::write_file_atomic;
use crate::error::{HostError, Result};
use crate::fsutil::{self, basename, is_dir, real, sha256};
use crate::platform::Platform;
use crate::roots::Roots;
use clonebio_core::enzymes::locale_compare;
use clonebio_core::pathrules::SIDECAR;
use clonebio_store::js::{num_value, slice16, to_s, trim, truthy, truthy_opt};
use clonebio_store::sidecar as SC;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const NEWER: &str = "This folder was made by a newer CloneBio, so it is read but not changed.";

fn mime_of(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "tif" | "tiff" => "image/tiff", "gif" => "image/gif", "bmp" => "image/bmp",
        "webp" => "image/webp", "pdf" => "application/pdf", "txt" | "gb" | "gbk" | "fa" | "fasta" => "text/plain", "csv" => "text/csv",
        "ab1" => "application/octet-stream",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "application/octet-stream",
    }
}

/// `/\.([A-Za-z0-9]+)$/` -> the extension, as written.
fn ext_of(name: &str) -> Option<String> {
    let i = name.rfind('.')?;
    let e = &name[i + 1..];
    if !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric()) { Some(e.to_string()) } else { None }
}

/// Which `.clonebio` serves a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Loc {
    /// The folder that holds (or would hold) the `.clonebio`.
    pub root_path: PathBuf,
    pub dir: PathBuf,
    pub exists: bool,
    pub granted_root: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordFile { pub record: Value, pub file: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    pub records: Vec<RecordFile>,
    pub strays: Vec<String>,
    /// `{ file, text }`
    pub problems: Vec<Value>,
    pub object_count: i64,
    pub object_bytes: f64,
    pub missing_objects: Vec<String>,
}

impl Listing {
    /// The facts `build_report` wants.
    pub fn facts(&self) -> Value {
        json!({
            "records": self.records.iter().map(|r| json!({ "record": r.record, "file": r.file })).collect::<Vec<_>>(),
            "strays": self.strays, "problems": self.problems,
            "objects": { "count": self.object_count, "bytes": self.object_bytes },
            "missingObjects": self.missing_objects,
        })
    }
}

/// Who the sequence is: `{ id, sha256 }`.
pub fn who(id: Option<&str>, sha256: Option<&str>) -> Value { json!({ "id": id, "sha256": sha256 }) }

#[derive(Debug, Clone, Default)]
pub struct NamedVersion { pub name: String, pub text: String, pub note: Option<String>, pub length: f64, pub features: f64 }

#[derive(Debug, Clone, Default)]
pub struct HistoryIn { pub ops: Vec<Value>, pub at: f64, pub seq_sha256: Option<String> }

#[derive(Debug, Clone, PartialEq)]
pub struct Removed { pub removed: bool, pub bytes_removed: bool, pub file_name: String }

pub type Trash<'a> = &'a dyn Fn(&Path) -> std::io::Result<()>;
type Cb = Arc<dyn Fn(&Path) + Send + Sync>;

pub struct SidecarHost {
    roots: Roots,
    p: Platform,
    hide: Option<Box<dyn Fn(&Path) + Send + Sync>>,
    on_records: Option<Cb>,
    watchers: Mutex<HashMap<PathBuf, (u64, Cb)>>,
}

impl SidecarHost {
    pub fn new(roots: &Roots, p: &Platform) -> Self { SidecarHost { roots: roots.clone(), p: p.clone(), hide: None, on_records: None, watchers: Mutex::new(HashMap::new()) } }
    /// Replace the "hide the folder" step (Windows: `attrib +h`). Called with the folder's path when it is made.
    pub fn with_hide(mut self, f: impl Fn(&Path) + Send + Sync + 'static) -> Self { self.hide = Some(Box::new(f)); self }
    /// Called (by [`poll`](Self::poll)) with the folder's path when its records changed.
    pub fn with_on_records(mut self, f: impl Fn(&Path) + Send + Sync + 'static) -> Self { self.on_records = Some(Arc::new(f)); self }

    fn l(&self, p: &Path) -> PathBuf { fsutil::long(p, &self.p.os) }
    fn now_iso(&self) -> String { self.p.now_iso() }

    /// On Windows a leading dot does not hide a folder, so the hidden attribute is set too (a failure here changes nothing else).
    fn hide_folder(&self, dir: &Path) {
        if let Some(h) = &self.hide { return h(dir) }
        if self.p.is_win() { let _ = fsutil::no_window(std::process::Command::new("attrib").arg("+h").arg(dir)).spawn(); }
    }

    /// Which `.clonebio` serves this file: the nearest one at or above the file's folder, up to the folder the person chose; if there
    /// is none yet, the one that would be made in that folder. `None` when the file is not inside any granted folder.
    pub fn locate(&self, file: &Path) -> Option<Loc> {
        let root = self.roots.root_of(file)?;
        let root_real = real(&root.path);
        let mut d = fsutil::dirname(&real(&fsutil::resolve(file)));
        loop {
            if is_dir(&d.join(SIDECAR)) { return Some(Loc { root_path: d.clone(), dir: d.join(SIDECAR), exists: true, granted_root: root_real }) }
            if d == root_real { break }
            let up = fsutil::dirname(&d);
            if up == d || (!fsutil::inside_of(&root_real, &up) && up != root_real) { break }
            d = up;
        }
        Some(Loc { root_path: root_real.clone(), dir: root_real.join(SIDECAR), exists: false, granted_root: root_real })
    }

    /// Makes the folder if it is not there. Fails with `reason` when it cannot (a read-only folder): nothing is left half made.
    /// Whether a folder can be written is only learned by writing in it (`access` is no guide on Windows), so making it is the test.
    pub fn ensure(&self, mut loc: Loc, space: Option<Value>) -> Result<Loc> {
        if is_dir(&self.l(&loc.dir)) { loc.exists = true; return Ok(loc) }
        let dir = loc.dir.clone();
        if let Err(e) = std::fs::create_dir_all(self.l(&dir)) {
            let ro = matches!(crate::error::io_code(&e), Some("EACCES" | "EPERM" | "EROFS"));
            return Err(if ro { HostError::with_reason("CloneBio cannot write in the folder that holds this file.", "readonly") }
                else { HostError::with_reason(format!("The folder for notes and attachments could not be made: {e}"), "failed") });
        }
        let made = (|| -> std::io::Result<()> {
            self.hide_folder(&dir);
            write_file_atomic(&self.l(&dir.join("README.txt")), SC::README_TEXT.as_bytes())?;
            write_file_atomic(&self.l(&dir.join(".gitignore")), SC::GITIGNORE_TEXT.as_bytes())?;
            for k in SC::KINDS { std::fs::create_dir_all(self.l(&dir.join("records").join(k)))?; }
            std::fs::create_dir_all(self.l(&dir.join("objects")))?;
            std::fs::create_dir_all(self.l(&dir.join("tmp")))?;
            let info = SC::sidecar_info(&json!({ "sidecarId": self.p.mint_id(), "created": self.now_iso(), "space": space.unwrap_or_else(|| json!({})) }));
            write_file_atomic(&self.l(&dir.join("sidecar.json")), SC::canonical(&info).as_bytes())
        })();
        if let Err(e) = made { return Err(HostError::with_reason(format!("The folder for notes and attachments could not be made: {e}"), "failed")) }
        loc.exists = true;
        if let Some(cb) = self.on_records.clone() { self.watch(&loc.root_path, Some(cb)); }
        Ok(loc)
    }

    /// `sidecar.json`, or `None` when missing or not a record.
    pub fn read_info(&self, dir: &Path) -> Option<Value> {
        let text = std::fs::read(self.l(&dir.join("sidecar.json"))).ok()?;
        SC::parse_strict(&String::from_utf8_lossy(&text)).ok()
    }
    /// A newer schema is read, never written.
    fn writable(&self, dir: &Path) -> bool {
        match self.read_info(dir) {
            Some(j) => !(clonebio_store::js::is_integer_opt(j.get("schema")) && j["schema"].as_f64().is_some_and(|s| s > SC::SCHEMA as f64)),
            None => true,
        }
    }
    fn need_writable(&self, dir: &Path) -> Result<()> { if self.writable(dir) { Ok(()) } else { Err(HostError::with_reason(NEWER, "newer")) } }

    pub fn hash_file(&self, file: &Path) -> Result<(String, u64)> {
        let b = std::fs::read(self.l(file))?;
        Ok((sha256(&b), b.len() as u64))
    }
    pub fn hash_bytes(&self, b: &[u8]) -> String { sha256(b) }

    /// Who a record can belong to: a file with an identifier by that; any other file by its content hash and its place under the
    /// folder. Returns `(owner, who, weak)`.
    pub fn owner_for(&self, loc: &Loc, file: &Path, id: Option<&str>, sha: &str) -> (Value, Value, bool) {
        if let Some(id) = id.filter(|i| !i.is_empty()) {
            let id = id.to_lowercase();
            return (json!({ "id": id }), json!({ "id": id, "sha256": sha }), false);
        }
        let rel = fsutil::to_slash(&fsutil::relative(&loc.root_path, &real(&fsutil::resolve(file)), cfg!(windows)));
        (json!({ "path": rel, "sha256": sha }), json!({ "id": null, "sha256": sha }), true)
    }

    // ── reading ──

    pub fn list(&self, dir: &Path) -> Listing { self.list_with(dir, false) }

    pub fn list_with(&self, dir: &Path, verify: bool) -> Listing {
        let mut out = Listing::default();
        for kind in SC::KINDS {
            let kdir = dir.join("records").join(kind);
            let Ok(rd) = std::fs::read_dir(self.l(&kdir)) else { continue };
            let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            for name in names {
                let rel = format!("{kind}/{name}");
                if name.len() >= 5 && name.starts_with('.') && name.ends_with(".tmp") { continue }   // an interrupted write: not a record, not a surprise
                if !SC::is_record_name(&name) { out.strays.push(rel); continue }
                let f = kdir.join(&name);
                let text = match std::fs::metadata(self.l(&f)) {
                    Ok(m) => {
                        if !m.is_file() { out.strays.push(rel); continue }
                        if m.len() as usize > SC::LIMIT_RECORD { out.problems.push(json!({ "file": rel, "text": "it is too big to be a record" })); continue }
                        match std::fs::read(self.l(&f)) { Ok(b) => String::from_utf8_lossy(&b).into_owned(), Err(_) => { out.problems.push(json!({ "file": rel, "text": "it could not be read" })); continue } }
                    }
                    Err(_) => { out.problems.push(json!({ "file": rel, "text": "it could not be read" })); continue }
                };
                match SC::read_record(&text, Some(kind)) {
                    SC::Read::Problem(p) => { out.problems.push(json!({ "file": rel, "text": p.strip_prefix("Not a valid record: ").unwrap_or(&p) })); }
                    SC::Read::Newer(r) => {
                        out.records.push(RecordFile { record: json!({ "kind": r.get("kind"), "id": r.get("id"), "newer": true }), file: rel.clone() });
                        out.problems.push(json!({ "file": rel, "text": "made by a newer CloneBio, left as it is" }));
                    }
                    SC::Read::Record(r) => {
                        if Some(name.as_str()) != r.get("id").and_then(Value::as_str).map(|i| format!("{i}.json")).as_deref() { out.problems.push(json!({ "file": rel, "text": "its name is not its identifier" })); continue }
                        out.records.push(RecordFile { record: r, file: rel });
                    }
                }
            }
        }
        let odir = dir.join("objects");
        if let Ok(subs) = std::fs::read_dir(self.l(&odir)) {
            for a in subs.flatten() {
                let Ok(names) = std::fs::read_dir(self.l(&a.path())) else { continue };
                for n in names.flatten() {
                    out.object_count += 1;
                    if let Ok(m) = std::fs::metadata(self.l(&n.path())) { out.object_bytes += m.len() as f64; }
                }
            }
        }
        for rf in &out.records {
            let r = &rf.record;
            let k = r.get("kind").and_then(Value::as_str).unwrap_or("");
            if (k != "attachment" && k != "version") || truthy_opt(r.get("newer")) { continue }
            let sha = to_s(&r["sha256"]);
            let f = dir.join(SC::object_rel(&sha));
            if !self.l(&f).exists() { out.missing_objects.push(sha); continue }
            if verify {
                let ok = std::fs::read(self.l(&f)).map(|b| sha256(&b) == sha).unwrap_or(false);
                if !ok { out.problems.push(json!({ "file": format!("{}…", slice16(&SC::object_rel(&sha), 0, 20)), "text": "the stored bytes do not match their hash, so they are not used" })); }
            }
        }
        out
    }

    /// The items of one sequence, newest first.
    pub fn for_owner(&self, dir: &Path, who: &Value) -> (Vec<Value>, Vec<String>, Vec<Value>) {
        let l = self.list(dir);
        let live = |x: &&RecordFile| !truthy_opt(x.record.get("newer"));
        let kind = |x: &RecordFile| x.record.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
        let mut items: Vec<Value> = l.records.iter().filter(live).filter(|x| { let k = kind(x); k != "anchor" && k != "run" && SC::owner_matches(&x.record["owner"], who) }).map(|x| x.record.clone()).collect();
        if truthy_opt(who.get("id")) {
            let wid = to_s(&who["id"]);
            items.extend(l.records.iter().filter(live).filter(|x| kind(x) == "run" && x.record.get("inputs").and_then(Value::as_array).is_some_and(|a| a.iter().any(|i| to_s(&i["id"]).to_lowercase() == wid))).map(|x| x.record.clone()));
        }
        items.sort_by(|a, b| locale_compare(&to_s(&b["created"]), &to_s(&a["created"])));
        (items, l.strays, l.problems)
    }

    // ── writing ──

    pub fn put_record(&self, dir: &Path, record: &Value) -> Result<Value> {
        self.need_writable(dir)?;
        let text = SC::canonical(record);
        if clonebio_store::js::utf16_len(&text) > SC::LIMIT_RECORD { return Err("That is too big to keep as a record.".into()) }
        let f = dir.join(SC::record_rel(&to_s(&record["kind"]), &to_s(&record["id"])));
        std::fs::create_dir_all(self.l(&fsutil::dirname(&f)))?;
        let same = std::fs::read(self.l(&f)).map(|b| b == text.as_bytes()).unwrap_or(false);
        if !same { write_file_atomic(&self.l(&f), text.as_bytes())?; }     // the same record is the same bytes: nothing is touched
        Ok(record.clone())
    }

    pub fn add_note(&self, dir: &Path, owner: &Value, label: &str, text: &str) -> Result<Value> {
        if trim(text).is_empty() { return Err("A note needs some text.".into()) }
        let now = self.now_iso();
        let first = text.split('\n').next().unwrap_or("");
        let raw = if label.is_empty() { first } else { label };
        let cleaned: String = raw.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }).collect();
        let l = trim(&slice16(&cleaned, 0, SC::LIMIT_LABEL)).to_string();
        let l = if l.is_empty() { "Note".to_string() } else { l };
        self.put_record(dir, &SC::new_note(&json!({ "id": self.p.mint_id(), "owner": owner, "label": l, "text": slice16(text, 0, SC::LIMIT_NOTE), "created": now, "modified": now })))
    }

    /// The file is copied into `objects/` by its hash (the same bytes attached twice are stored once) and a record names it.
    pub fn add_attachment(&self, dir: &Path, owner: &Value, src: &Path, label: &str) -> Result<Value> {
        self.need_writable(dir)?;
        let m = std::fs::metadata(self.l(src))?;
        if !m.is_file() { return Err("That is not a file.".into()) }
        if m.len() as f64 > SC::LIMIT_ATTACHMENT { return Err("That file is bigger than the 256 MB limit for attachments.".into()) }
        let tmp = dir.join("tmp").join(format!(".attach-{}.tmp", fsutil::hex(&crate::platform::random_bytes(6))));
        std::fs::create_dir_all(self.l(&fsutil::dirname(&tmp)))?;
        let go = || -> Result<Value> {
            let bytes = std::fs::read(self.l(src))?;
            let sha = sha256(&bytes);
            let dest = dir.join(SC::object_rel(&sha));
            std::fs::create_dir_all(self.l(&fsutil::dirname(&dest)))?;
            if !self.l(&dest).exists() {
                {
                    use std::io::Write;
                    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(self.l(&tmp))?;
                    f.write_all(&bytes)?;
                }
                std::fs::rename(self.l(&tmp), self.l(&dest))?;
            }
            let file_name = slice16(&basename(src).chars().map(|c| if c == '\\' || c == '/' || (c as u32) < 0x20 { '_' } else { c }).collect::<String>(), 0, 255);
            let mime = mime_of(&ext_of(&file_name).unwrap_or_default().to_lowercase());
            let label = slice16(if label.is_empty() { &file_name } else { label }, 0, SC::LIMIT_LABEL);
            self.put_record(dir, &SC::new_attachment(&json!({ "id": self.p.mint_id(), "owner": owner, "label": label, "fileName": file_name, "mime": mime, "size": bytes.len(), "sha256": sha, "created": self.now_iso() })))
        };
        let r = go();
        let _ = std::fs::remove_file(self.l(&tmp));       // gone already when it was renamed
        r
    }

    /// The bytes of an attachment, only if they still match their hash.
    pub fn read_attachment(&self, dir: &Path, id: &str) -> Result<(Value, Vec<u8>)> {
        let text = std::fs::read(self.l(&dir.join(SC::record_rel("attachment", id))))?;
        let SC::Read::Record(rec) = SC::read_record(&String::from_utf8_lossy(&text), Some("attachment")) else { return Err("That attachment record cannot be read.".into()) };
        let bytes = std::fs::read(self.l(&dir.join(SC::object_rel(&to_s(&rec["sha256"])))))?;
        if sha256(&bytes) != to_s(&rec["sha256"]) { return Err(format!("The stored copy of \"{}\" does not match its hash, so it was not used.", to_s(&rec["fileName"])).into()) }
        Ok((rec, bytes))
    }

    /// A named version: the whole document as text (GenBank, written by the page) stored by its hash in `objects/`, and a small
    /// record that names it. The same text saved twice under two names is stored once.
    pub fn add_version(&self, dir: &Path, owner: &Value, v: &NamedVersion) -> Result<Value> {
        self.need_writable(dir)?;
        let cleaned: String = v.name.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }).collect();
        let name = trim(&slice16(trim(&cleaned), 0, SC::LIMIT_LABEL)).to_string();
        if name.is_empty() { return Err("A version needs a name.".into()) }
        let bytes = v.text.as_bytes();
        if bytes.is_empty() { return Err("There is nothing to keep as a version.".into()) }
        if bytes.len() as f64 > SC::LIMIT_ATTACHMENT { return Err("That sequence is too big to keep as a version.".into()) }
        let sha = sha256(bytes);
        let dest = dir.join(SC::object_rel(&sha));
        std::fs::create_dir_all(self.l(&fsutil::dirname(&dest)))?;
        if !self.l(&dest).exists() { write_file_atomic(&self.l(&dest), bytes)?; }
        let mut f = json!({ "id": self.p.mint_id(), "owner": owner, "name": name, "format": "genbank", "size": bytes.len(), "sha256": sha,
            "length": num_value(if v.length.is_nan() { 0.0 } else { v.length }), "features": num_value(if v.features.is_nan() { 0.0 } else { v.features }), "created": self.now_iso() });
        if let Some(n) = v.note.as_deref().filter(|n| !n.is_empty()) { f["note"] = json!(slice16(n, 0, SC::LIMIT_NOTE)); }
        self.put_record(dir, &SC::new_version(&f))
    }

    /// The text of a named version, only if it still matches its hash.
    pub fn read_version(&self, dir: &Path, id: &str) -> Result<(Value, String)> {
        let text = std::fs::read(self.l(&dir.join(SC::record_rel("version", id))))?;
        let SC::Read::Record(rec) = SC::read_record(&String::from_utf8_lossy(&text), Some("version")) else { return Err("That version cannot be read.".into()) };
        let bytes = std::fs::read(self.l(&dir.join(SC::object_rel(&to_s(&rec["sha256"])))))?;
        if sha256(&bytes) != to_s(&rec["sha256"]) { return Err(format!("The stored copy of \"{}\" does not match its hash, so it was not used.", to_s(&rec["name"])).into()) }
        Ok((rec, String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// The operation log of a sequence, kept only when the person asks for it. One record per sequence: saving again replaces the
    /// steps in the same record (the same file name), so there is never a pile of old copies.
    pub fn save_history(&self, dir: &Path, owner: &Value, h: &HistoryIn) -> Result<Value> {
        self.need_writable(dir)?;
        if h.ops.is_empty() { return Err("There are no steps to keep yet.".into()) }
        if h.ops.len() > SC::LIMIT_HISTORY_OPS { return Err(format!("There are more than {} steps; the oldest are folded away as you keep editing.", SC::LIMIT_HISTORY_OPS).into()) }
        let w = if truthy_opt(owner.get("id")) { json!({ "id": owner["id"] }) } else { json!({ "id": null, "sha256": owner.get("sha256") }) };
        let l = self.list(dir);
        let have = l.records.iter().find(|x| !truthy_opt(x.record.get("newer")) && x.record["kind"] == "history" && SC::owner_matches(&x.record["owner"], &w));
        let now = self.now_iso();
        let mut f = json!({ "id": have.map(|x| x.record["id"].clone()).unwrap_or_else(|| json!(self.p.mint_id())), "owner": owner, "ops": h.ops, "at": num_value(h.at),
            "created": have.map(|x| x.record["created"].clone()).unwrap_or_else(|| json!(now)), "modified": now });
        if let Some(s) = h.seq_sha256.as_deref().filter(|s| !s.is_empty()) { f["seqSha256"] = json!(s); }
        let rec = SC::new_history(&f);
        let bad = SC::validate(&rec);
        if let Some(b) = bad.first() { return Err(format!("The history could not be kept: {b}.").into()) }
        self.put_record(dir, &rec)
    }

    /// The saved history of a sequence, or `None`.
    pub fn load_history(&self, dir: &Path, who: &Value) -> Option<Value> {
        let l = self.list(dir);
        let mut mine: Vec<Value> = l.records.into_iter().filter(|x| !truthy_opt(x.record.get("newer")) && x.record["kind"] == "history" && SC::owner_matches(&x.record["owner"], who)).map(|x| x.record).collect();
        mine.sort_by(|a, b| locale_compare(&to_s(&b["modified"]), &to_s(&a["modified"])));
        mine.into_iter().next()
    }

    /// Taking one attachment away is always the person's own act (the page asks first). The record goes to the trash, not into thin
    /// air, and the stored bytes go with it only when no other attachment record uses the same bytes. The sequence file is never touched.
    pub fn remove_attachment(&self, dir: &Path, id: &str, trash: Option<Trash>) -> Result<Removed> {
        self.need_writable(dir)?;
        let rec_file = dir.join(SC::record_rel("attachment", id));
        let text = std::fs::read(self.l(&rec_file))?;
        let SC::Read::Record(rec) = SC::read_record(&String::from_utf8_lossy(&text), Some("attachment")) else { return Err("That attachment record cannot be read.".into()) };
        let sha = to_s(&rec["sha256"]);
        let gone = |p: &Path| -> std::io::Result<()> { match trash { Some(t) => t(p), None => std::fs::remove_file(self.l(p)) } };
        gone(&rec_file)?;
        let still_used = self.list(dir).records.iter().any(|x| !truthy_opt(x.record.get("newer")) && x.record["kind"] == "attachment" && to_s(&x.record["sha256"]) == sha);
        let mut bytes_removed = false;
        if !still_used {
            let obj = dir.join(SC::object_rel(&sha));
            if self.l(&obj).exists() && gone(&obj).is_ok() { bytes_removed = true; }     // else the bytes stay; the report lists them
        }
        Ok(Removed { removed: true, bytes_removed, file_name: to_s(&rec["fileName"]) })
    }

    /// Kinds of file that are safe to hand to the system's own viewer: pictures, PDF and plain text. Anything else is only ever
    /// saved as a copy.
    pub fn is_viewable(file_name: &str) -> bool {
        matches!(ext_of(file_name).unwrap_or_default().to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "tif" | "tiff" | "gif" | "bmp" | "webp" | "pdf" | "txt" | "csv")
    }

    pub fn add_run(&self, dir: &Path, run: &Value) -> Result<Value> {
        let mut f = Map::new();
        f.insert("id".into(), json!(self.p.mint_id()));
        for k in ["tool", "inputs", "params", "result", "attachments"] { if let Some(v) = run.get(k) { f.insert(k.into(), v.clone()); } }
        f.insert("created".into(), json!(self.now_iso()));
        self.put_record(dir, &SC::new_run(&Value::Object(f)))
    }

    /// Where a sequence with notes was last seen and what it looked like: rewritten only when the file is saved or a move is
    /// confirmed, only for a sequence that already has other records, and not at all when nothing in it changed.
    /// `facts`: `{ lastRelPath, lastSha256, label }`.
    pub fn touch_anchor(&self, dir: &Path, who: &Value, facts: &Value) -> Result<Option<Value>> {
        if !truthy_opt(who.get("id")) || !is_dir(&self.l(dir)) { return Ok(None) }
        let l = self.list(dir);
        if !l.records.iter().any(|x| !truthy_opt(x.record.get("newer")) && x.record["kind"] != "anchor" && SC::owner_matches(&x.record["owner"], who)) { return Ok(None) }
        if !self.writable(dir) { return Ok(None) }
        let wid = to_s(&who["id"]);
        let have = l.records.iter().find(|x| x.record["kind"] == "anchor" && to_s(&x.record["id"]) == wid).map(|x| x.record.clone());
        if have.as_ref().is_some_and(|h| truthy_opt(h.get("newer"))) { return Ok(None) }
        let label = if truthy_opt(facts.get("label")) { facts["label"].clone() } else { have.as_ref().and_then(|h| h.get("label").filter(|v| truthy(v)).cloned()).unwrap_or_else(|| json!("sequence")) };
        let first_seen = have.as_ref().and_then(|h| h.get("firstSeen").filter(|v| truthy(v)).cloned()).unwrap_or_else(|| json!(self.now_iso()));
        let mut f = json!({ "id": who["id"], "label": label, "firstSeen": first_seen });
        for k in ["lastRelPath", "lastSha256"] { if let Some(v) = facts.get(k) { f[k] = v.clone(); } }
        let rec = SC::new_anchor(&f);
        let mut merged = match have { Some(Value::Object(m)) => m, _ => Map::new() };
        if let Value::Object(r) = rec { for (k, v) in r { merged.insert(k, v); } }
        self.put_record(dir, &Value::Object(merged)).map(Some)
    }

    pub fn anchor_of(&self, dir: &Path, id: &str) -> Option<Value> {
        let text = std::fs::read(self.l(&dir.join(SC::record_rel("anchor", id)))).ok()?;
        match SC::read_record(&String::from_utf8_lossy(&text), Some("anchor")) { SC::Read::Record(r) => Some(r), _ => None }
    }

    /// A copy of a file with its own identifier takes copies of the notes and attachments of the original, if the person chose that.
    pub fn copy_records(&self, dir: &Path, from_id: &str, to_id: &str) -> Result<usize> {
        let l = self.list(dir);
        let mut n = 0;
        for rf in l.records {
            let r = rf.record;
            if truthy_opt(r.get("newer")) || r.get("owner").and_then(|o| o.get("id")).and_then(Value::as_str) != Some(from_id) { continue }
            let k = r["kind"].as_str().unwrap_or("");
            if k != "note" && k != "attachment" { continue }
            let mut c = r.clone();
            c["id"] = json!(self.p.mint_id());
            c["owner"] = json!({ "id": to_id });
            c["created"] = json!(self.now_iso());
            if k == "note" { c["modified"] = json!(self.now_iso()); }
            self.put_record(dir, &c)?;
            n += 1;
        }
        Ok(n)
    }

    pub fn has_records(&self, dir: &Path, id: &str) -> bool {
        self.list(dir).records.iter().any(|x| !truthy_opt(x.record.get("newer")) && x.record.get("owner").and_then(|o| o.get("id")).and_then(Value::as_str) == Some(id))
    }

    // ── the report ──

    /// `is_live(owner)` says whether the sequence a record belongs to can still be found.
    pub fn report(&self, loc: &Loc, is_live: Option<&dyn Fn(&Value) -> bool>) -> (SC::Report, PathBuf) {
        let l = self.list_with(&loc.dir, true);
        (SC::build_report(&l.facts(), is_live), loc.dir.clone())
    }

    /// Removes the orphans the report listed, to the trash first (the folder is never emptied by anything else).
    pub fn remove_orphans(&self, dir: &Path, orphans: &[Value], trash: Option<Trash>) -> usize {
        let mut n = 0;
        for x in orphans {
            let file = to_s(&x["file"]);
            if !is_orphan_name(&file) { continue }
            let f = dir.join("records").join(&file);
            let r = match trash { Some(t) => t(&f), None => std::fs::remove_file(self.l(&f)) };
            if r.is_ok() { n += 1 }       // else it stays
        }
        n
    }

    // ── records watcher (explicit polling; see the module note) ──

    fn signature(&self, root_path: &Path) -> Option<u64> {
        let rec = root_path.join(SIDECAR).join("records");
        if !is_dir(&self.l(&rec)) { return None }
        let mut entries: Vec<(String, u64, i64)> = vec![];
        for k in SC::KINDS {
            let Ok(rd) = std::fs::read_dir(self.l(&rec.join(k))) else { continue };
            for e in rd.flatten() {
                let (size, mt) = e.metadata().map(|m| (m.len(), fsutil::mtime_ms(&m) as i64)).unwrap_or((0, 0));
                entries.push((format!("{k}/{}", e.file_name().to_string_lossy()), size, mt));
            }
        }
        entries.sort();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        entries.hash(&mut h);
        Some(h.finish())
    }

    /// Starts watching the records of the `.clonebio` in `root_path`; `false` when there is none yet or `cb` is missing and nothing
    /// is registered. Already watching: left as it is.
    pub fn watch(&self, root_path: &Path, cb: Option<Cb>) -> bool {
        let mut w = self.watchers.lock().unwrap();
        let Some(cb) = cb else { return w.contains_key(root_path) };
        if w.contains_key(root_path) { return true }
        let Some(sig) = self.signature(root_path) else { return false };
        w.insert(root_path.to_path_buf(), (sig, cb));
        true
    }

    /// Calls the callback of every watched folder whose records changed since the last poll; returns those folders.
    pub fn poll(&self) -> Vec<PathBuf> {
        let keys: Vec<PathBuf> = self.watchers.lock().unwrap().keys().cloned().collect();
        let mut fired = vec![];
        for k in keys {
            let now = self.signature(&k);
            let cb = {
                let mut w = self.watchers.lock().unwrap();
                match (w.get_mut(&k), now) {
                    (Some(e), Some(s)) if e.0 != s => { e.0 = s; Some(e.1.clone()) }
                    _ => None,
                }
            };
            if let Some(cb) = cb { cb(&k); fired.push(k); }
        }
        fired
    }

    pub fn unwatch_all(&self) { self.watchers.lock().unwrap().clear(); }
}

/// `^(attachment|note|run|anchor|history)/[0-9a-f-]{36}\.json$`
fn is_orphan_name(s: &str) -> bool {
    let Some((kind, name)) = s.split_once('/') else { return false };
    if !matches!(kind, "attachment" | "note" | "run" | "anchor" | "history") { return false }
    let Some(id) = name.strip_suffix(".json") else { return false };
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-')
}
