//! The parts of `main:electron/main.js` that are not windows, menus or the network: what is read and written, and what the person is asked
//! first. Port of the file handling in main.js: the recent list, `readPath`, the open queue, `pathsFromArgv`, the save flows with their
//! ask loop, the id patch, image and binary export, `files:check`, the disk-state carry for renamed files, and the recovery scan.
//! Native dialogs are the [`Dialogs`] trait; the window code calls these methods where the JS called `ipcMain.handle`.

use crate::atomic::write_file_atomic;
use crate::dialogs::{BoxKind, Dialogs, FileFilter, MessageBox, SaveDialog};
use crate::drafts::{DiskState, DraftHost};
use crate::error::{HostError, Result};
use crate::folders::FolderService;
use crate::fsutil::{self, basename, ext_of, real, sha256};
use crate::platform::Platform;
use crate::portable::PathMap;
use crate::roots::Roots;
use crate::savefile::{self, SaveOpts, Session, Style};
use clonebio_core::idpatch::{self, HistoryLine, Want};
use clonebio_store::diskstamp::{self, Stamp};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;
pub const MAX_RECENT: usize = 10;

pub struct SaveType { pub id: &'static str, pub name: &'static str, pub exts: &'static [&'static str] }
pub const SAVE_TYPES: [SaveType; 10] = [
    SaveType { id: "gbk", name: "GenBank (keeps annotations)", exts: &["gb", "gbk", "gbff", "genbank"] },
    SaveType { id: "gp", name: "GenPept (protein, keeps annotations)", exts: &["gp"] },
    SaveType { id: "embl", name: "EMBL flat file", exts: &["embl"] },
    SaveType { id: "ddbj", name: "DDBJ flat file", exts: &["ddbj"] },
    SaveType { id: "gff3", name: "GFF3 (annotations and sequence)", exts: &["gff3", "gff"] },
    SaveType { id: "fa", name: "FASTA (sequence only)", exts: &["fa", "fasta", "fas", "fna", "faa"] },
    SaveType { id: "txt", name: "Plain text (sequence only)", exts: &["txt", "seq"] },
    SaveType { id: "dna", name: "SnapGene DNA (keeps annotations and primers)", exts: &["dna"] },
    SaveType { id: "rna", name: "SnapGene RNA (keeps annotations)", exts: &["rna"] },
    SaveType { id: "prot", name: "SnapGene protein (keeps annotations)", exts: &["prot"] },
];
pub const IMAGE_TYPES: [SaveType; 3] = [
    SaveType { id: "tiff", name: "TIFF image", exts: &["tif", "tiff"] },
    SaveType { id: "png", name: "PNG image", exts: &["png"] },
    SaveType { id: "jpeg", name: "JPEG image", exts: &["jpg", "jpeg"] },
];
pub const EXPORT_TYPES: [(&str, &str); 8] = [("png", "PNG image"), ("tif", "TIFF image"), ("jpg", "JPEG image"), ("webp", "WebP image"), ("csv", "CSV file"), ("fa", "FASTA file"), ("svg", "SVG image"), ("pdf", "PDF document")];

/// `{ name, path, bytes }` or `{ name, path, error }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened { pub name: String, pub path: PathBuf, pub bytes: Option<Vec<u8>>, pub error: Option<String> }

/// What the page sends with `file:save`.
#[derive(Debug, Clone, Default)]
pub struct SaveReq {
    pub suggested_name: Option<String>,
    pub text: Option<String>,
    pub fasta: Option<String>,
    /// Present when the page sends one text per format (then `text` and `fasta` are ignored).
    pub texts: Option<BTreeMap<String, String>>,
    /// The binary formats (SnapGene's dna, rna, prot): the bytes of each, by format id, alongside `texts`.
    pub blobs: Option<BTreeMap<String, Vec<u8>>>,
    pub format: Option<String>,
    pub path: Option<PathBuf>,
    pub ask_where: bool,
    pub loses: f64,
    pub id_patch: Option<IdPatchReq>,
}
#[derive(Debug, Clone, Default)]
pub struct IdPatchReq { pub id: String, pub parent: Option<String>, pub history: Vec<(String, String)> }

#[derive(Debug, Clone, PartialEq)]
pub struct Saved { pub name: String, pub path: PathBuf, pub format: String }

/// One entry of `files:check`'s answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked { pub path: PathBuf, pub state: String, pub sha256: Option<String> }

#[derive(Debug, Clone, PartialEq)]
pub enum Wrote { Yes, Copy, No }

/// What `patchFromDisk` found.
enum Patched { Bytes(Vec<u8>), Same, None }

pub struct App {
    pub p: Platform,
    pub roots: Roots,
    pub folders: Option<Arc<FolderService>>,
    pub drafts: Arc<DraftHost>,
    pub dialogs: Arc<dyn Dialogs + Send + Sync>,
    pub map: PathMap,
    pub session: Arc<Session>,
    /// `process.defaultApp`: the first two argv entries are the runtime and the script.
    pub default_app: bool,
    disk: Mutex<HashMap<PathBuf, DiskState>>,
    recent: Mutex<Vec<String>>,
    outbox: Mutex<Vec<Opened>>,
    pending: Mutex<Vec<PathBuf>>,
    approved_images: Mutex<HashSet<PathBuf>>,
}

fn clean_base(name: Option<&str>, default: &str) -> String {
    let s: String = name.unwrap_or(default).chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let s = if s.is_empty() { default.to_string() } else { s };
    // strip one trailing .ext (letters and digits), as /\.[A-Za-z0-9]+$/
    if let Some(i) = s.rfind('.') {
        let tail = &s[i + 1..];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_alphanumeric()) { return s[..i].to_string() }
    }
    s
}

fn ext_lower(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }

fn filters(types: &[&SaveType]) -> Vec<FileFilter> { types.iter().map(|t| FileFilter { name: t.name.into(), extensions: t.exts.iter().map(|s| s.to_string()).collect() }).collect() }

impl App {
    pub fn new(p: &Platform, roots: Roots, folders: Option<Arc<FolderService>>, drafts: Arc<DraftHost>, dialogs: Arc<dyn Dialogs + Send + Sync>, map: PathMap) -> Self {
        App { p: p.clone(), roots, folders, drafts, dialogs, map, session: Arc::new(Session::new()), default_app: false, disk: Mutex::new(HashMap::new()), recent: Mutex::new(Vec::new()), outbox: Mutex::new(vec![]), pending: Mutex::new(vec![]), approved_images: Mutex::new(HashSet::new()) }
    }

    pub fn backup_dir(&self) -> PathBuf { self.p.user_data().join("backups") }
    fn recent_file(&self) -> PathBuf { self.p.user_data().join("recent.json") }
    /// May the page read or write this file?
    pub fn granted(&self, p: &Path) -> bool { self.roots.allows(p) }

    // ── recent files ──
    pub fn load_recent(&self) {
        let r: Vec<String> = fs::read_to_string(self.recent_file()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_array().cloned()).map(|a| {
            a.iter().filter_map(|x| x.as_str()).map(|s| self.map.map_in(s)).filter(|x| crate::extensions::is_allowed(&ext_of(x))).take(MAX_RECENT).collect()
        }).unwrap_or_default();
        *self.recent.lock().unwrap() = r;
    }
    fn save_recent(&self) {
        let r: Vec<String> = self.recent.lock().unwrap().iter().map(|s| self.map.map_out(s)).collect();
        // the list is a convenience: carry on without it
        let _ = write_file_atomic(&self.recent_file(), serde_json::to_string(&r).unwrap().as_bytes());
    }
    pub fn recent(&self) -> Vec<String> { self.recent.lock().unwrap().clone() }
    pub fn add_recent(&self, p: &Path) {
        let s = p.to_string_lossy().into_owned();
        if !crate::extensions::is_allowed(&ext_of(&s)) { return }
        {
            let mut r = self.recent.lock().unwrap();
            r.retain(|x| *x != s);
            r.insert(0, s);
            r.truncate(MAX_RECENT);
        }
        self.save_recent();
    }
    pub fn clear_recent(&self) { self.recent.lock().unwrap().clear(); self.save_recent(); }

    // ── what is known of files on disk ──
    pub fn disk_state(&self, p: &Path) -> Option<DiskState> { self.disk.lock().unwrap().get(&real(p)).cloned() }
    pub fn set_disk_state(&self, p: &Path, s: DiskState) { self.disk.lock().unwrap().insert(real(p), s); }

    /// `readPath`.
    pub fn read_path(&self, p: &Path) -> Opened {
        let name = basename(p);
        let fail = |m: &str| Opened { name: name.clone(), path: p.to_path_buf(), bytes: None, error: Some(m.into()) };
        let st = match fs::metadata(p) { Ok(s) => s, Err(_) => return fail("Could not read this file.") };
        if !st.is_file() { return fail("This is not a file.") }
        if st.len() > MAX_FILE_BYTES { return fail("File is too large to open.") }
        let buf = match fs::read(p) { Ok(b) => b, Err(_) => return fail("Could not read this file.") };
        // the person chose it (dialog, double-click, recent list): it stays allowed after a restart
        if !self.roots.allows(p) { self.roots.add_file(p) }
        // no baseline when the stamp fails: the save then skips the change check
        if let Ok(stamp) = savefile::stamp_file(p, &buf) { self.set_disk_state(p, DiskState { stamp, style: Some(savefile::style_of(&buf)) }); }
        self.add_recent(p);
        Opened { name, path: p.to_path_buf(), bytes: Some(buf), error: None }
    }

    /// `file:reopen`: only a file the person granted.
    pub fn reopen(&self, p: &Path) -> Opened {
        if self.granted(p) { self.read_path(&fsutil::resolve(p)) } else { Opened { name: basename(p), path: p.to_path_buf(), bytes: None, error: Some("This file is not one you opened.".into()) } }
    }

    /// `pathsFromArgv`.
    pub fn paths_from_argv(&self, argv: &[String]) -> Vec<PathBuf> {
        argv.iter().skip(if self.default_app { 2 } else { 1 })
            .filter(|a| !a.is_empty() && !a.starts_with('-') && crate::extensions::is_allowed(&ext_of(a)) && Path::new(a).exists())
            .map(|a| fsutil::resolve(Path::new(a))).collect()
    }
    /// `deliver`: reads each path into the outbox.
    pub fn deliver(&self, paths: &[PathBuf]) { for p in paths { let o = self.read_path(p); self.outbox.lock().unwrap().push(o); } }
    /// Paths received before the app was ready.
    pub fn queue_pending(&self, paths: &[PathBuf]) { self.pending.lock().unwrap().extend_from_slice(paths) }
    /// The window is ready: pending paths and the command line are read, and everything waiting is handed over.
    pub fn take_outbox(&self, argv: &[String]) -> Vec<Opened> {
        let mut paths: Vec<PathBuf> = std::mem::take(&mut *self.pending.lock().unwrap());
        paths.extend(self.paths_from_argv(argv));
        self.deliver(&paths);
        std::mem::take(&mut *self.outbox.lock().unwrap())
    }

    fn ask(&self, message: &str, detail: &str, buttons: &[&str]) -> usize {
        let mut b = MessageBox::ask(BoxKind::Warning, message, detail, buttons);
        b.default_id = 0;
        b.cancel_id = buttons.len() - 1;
        self.dialogs.message_box(&b)
    }

    /// `writeSequenceFile`: writes one file safely and asks what to do when it cannot be done the usual way.
    pub fn write_sequence_file(&self, target: &Path, text: &str, raw: Option<Vec<u8>>) -> Wrote {
        let state = self.disk_state(target);
        let bytes = raw.unwrap_or_else(|| savefile::apply_style(text, state.as_ref().and_then(|s| s.style.as_ref())));
        let name = basename(target);
        let (mut force, mut skip_backup) = (false, false);
        loop {
            let r = savefile::save_file_safely(target, &bytes, SaveOpts { baseline: state.as_ref().map(|s| s.stamp.clone()), force, skip_backup, backup_dir: Some(self.backup_dir()), session: Some(&self.session), ..Default::default() });
            match r.status.as_str() {
                "ok" => {
                    let path = r.path.clone().unwrap_or_else(|| target.to_path_buf());
                    let stamp = r.stamp.clone().unwrap_or_default();
                    let style = state.as_ref().and_then(|s| s.style.clone()).unwrap_or_else(|| savefile::style_of(&bytes));
                    self.set_disk_state(&path, DiskState { stamp: stamp.clone(), style: Some(style) });
                    if let (Some(f), Some(h)) = (&self.folders, &stamp.sha256) { f.note_own_write(&path, h) }
                    self.drafts.clear_recovery(&path);
                    return Wrote::Yes;
                }
                "conflict" => {
                    match self.ask(&format!("\"{name}\" was changed by another program since you opened it."), "Your version has not been saved. If you replace the file, the version now on disk is first kept as a backup.", &["Cancel", "Save a copy…", "Replace the file with my version"]) {
                        1 => return Wrote::Copy,
                        2 => { force = true; continue }
                        _ => return Wrote::No,
                    }
                }
                "readonly" => return if self.ask(&format!("\"{name}\" is read-only."), "It has not been changed. You can save a copy somewhere else.", &["Cancel", "Save a copy…"]) == 1 { Wrote::Copy } else { Wrote::No },
                "nodirwrite" => return if self.ask(&format!("CloneBio cannot write in the folder that holds \"{name}\"."), "It has not been changed. You can save a copy somewhere else.", &["Cancel", "Save a copy…"]) == 1 { Wrote::Copy } else { Wrote::No },
                "locked" => {
                    let i = self.ask(&format!("Could not save \"{name}\": another program is using it."), "Close it there and try again, or save a copy. Your changes are still open here.", &["Try again", "Save a copy…", "Cancel"]);
                    if i == 0 { continue }
                    return if i == 1 { Wrote::Copy } else { Wrote::No };
                }
                "backup-failed" => {
                    let i = self.ask(&format!("A backup copy of \"{name}\" could not be made first."), &format!("{}\nIf you go on, the old version will not be kept.", r.message.clone().unwrap_or_default()), &["Cancel", "Save without a backup"]);
                    if i == 1 { skip_backup = true; continue }
                    return Wrote::No;
                }
                _ => {
                    let mut detail = r.message.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| "An unknown problem came up.".into());
                    if let Some(b) = &r.backup { detail.push_str(&format!("\nThe version that was there before is kept at {}.", b.display())) }
                    self.ask(&format!("Could not save \"{name}\"."), &detail, &["OK"]);
                    return Wrote::No;
                }
            }
        }
    }

    /// `patchFromDisk`: the file on disk with an identifier put in, when the file is exactly as it was read.
    fn patch_from_disk(&self, target: &Path, want: &IdPatchReq) -> Patched {
        let state = match self.disk_state(target) { Some(s) => s, None => return Patched::None };
        let buf = match fs::read(target) { Ok(b) => b, Err(_) => return Patched::None };
        if state.stamp.sha256.as_deref() != Some(sha256(&buf).as_str()) { return Patched::None }
        let cut = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
        let w = Want { id: want.id.clone(), parent: want.parent.clone(), history: want.history.iter().take(5).map(|(a, l)| HistoryLine { at: cut(a, 40), label: cut(l, 300) }).collect() };
        match idpatch::patch_record_text(&buf, &w) {
            None => Patched::None,
            Some(out) => if out == buf { Patched::Same } else { Patched::Bytes(out) },
        }
    }

    /// `file:save`. `Ok(None)` is the JS `null` (cancelled or not written).
    pub fn save(&self, q: &SaveReq) -> Result<Option<Saved>> {
        let mut by: BTreeMap<&str, String> = BTreeMap::new();
        if let Some(t) = &q.texts { for ty in &SAVE_TYPES { if let Some(s) = t.get(ty.id) { by.insert(ty.id, s.clone()); } } }
        let blobs: BTreeMap<&str, &Vec<u8>> = q.blobs.iter().flatten().filter_map(|(k, v)| SAVE_TYPES.iter().find(|t| t.id == k).map(|t| (t.id, v))).collect();
        for id in blobs.keys() { by.entry(id).or_default(); }
        if let (Some(t), None) = (&q.text, &q.texts) { if !by.contains_key("gbk") { by.insert("gbk", t.clone()); } }
        if let (Some(t), None) = (&q.fasta, &q.texts) { if !by.contains_key("fa") { by.insert("fa", t.clone()); } }
        let types: Vec<&SaveType> = SAVE_TYPES.iter().filter(|t| by.contains_key(t.id)).collect();
        if types.is_empty() { return Err(HostError::new("Nothing to save.")) }
        let mut preferred: &SaveType = types.iter().find(|t| Some(t.id) == q.format.as_deref()).copied().unwrap_or(types[0]);
        if let Some(target) = &q.path {
            if !q.ask_where && self.granted(target) {
                let ext = ext_lower(target);
                if let Some(own) = types.iter().find(|t| t.exts.contains(&ext.as_str())).copied() {
                    let mut again = false;
                    if (own.id == "fa" || own.id == "txt") && q.loses > 0.0 {
                        let n = q.loses;
                        let detail = format!("{}{} would be lost. You can save as GenBank instead, which keeps them.", n, if n == 1.0 { " annotation or primer" } else { " annotations and primers" });
                        let mb = MessageBox { kind: BoxKind::Warning, message: format!("Saving \"{}\" keeps only the sequence.", basename(target)), detail, buttons: vec!["Cancel".into(), "Save as GenBank instead…".into(), "Save the sequence only".into()], default_id: 1, cancel_id: 0 };
                        match self.dialogs.message_box(&mb) {
                            0 => return Ok(None),
                            1 => { again = true; preferred = types.iter().find(|t| t.id == "gbk").or_else(|| types.iter().find(|t| t.id == "gp")).copied().unwrap_or(preferred); }
                            _ => {}
                        }
                    }
                    if !again && blobs.contains_key(own.id) {
                        // a binary file is written as made; there is no identifier line to patch in
                        let saved = Saved { name: basename(target), path: target.clone(), format: own.id.into() };
                        match self.write_sequence_file(target, "", Some(blobs[own.id].clone())) {
                            Wrote::Yes => return Ok(Some(saved)),
                            Wrote::Copy => {}
                            Wrote::No => return Ok(None),
                        }
                    } else if !again {
                        let patched = q.id_patch.as_ref().map(|w| self.patch_from_disk(target, w)).unwrap_or(Patched::None);
                        let saved = Saved { name: basename(target), path: target.clone(), format: own.id.into() };
                        if let Patched::Same = patched { return Ok(Some(saved)) }
                        let raw = if let Patched::Bytes(b) = patched { Some(b) } else { None };
                        match self.write_sequence_file(target, &by[own.id], raw) {
                            Wrote::Yes => return Ok(Some(saved)),
                            Wrote::Copy => {}
                            Wrote::No => return Ok(None),
                        }
                    }
                }
            }
        }
        let base = clean_base(q.suggested_name.as_deref(), "sequence");
        let mut ordered: Vec<&SaveType> = vec![preferred];
        ordered.extend(types.iter().copied().filter(|t| t.id != preferred.id));
        let chosen_path = match self.dialogs.save_dialog(&SaveDialog { default_path: format!("{}.{}", base, preferred.exts[0]), filters: filters(&ordered) }) { Some(p) => p, None => return Ok(None) };
        let ext = ext_lower(&chosen_path);
        let chosen = types.iter().find(|t| t.exts.contains(&ext.as_str())).copied().unwrap_or(preferred);
        let wrote = match blobs.get(chosen.id) { Some(b) => self.write_sequence_file(&chosen_path, "", Some((*b).clone())), None => self.write_sequence_file(&chosen_path, &by[chosen.id], None) };
        if wrote != Wrote::Yes { return Ok(None) }
        if chosen.id != "fa" && chosen.id != "txt" { self.roots.add_file(&chosen_path) }
        Ok(Some(Saved { name: basename(&chosen_path), path: chosen_path, format: chosen.id.into() }))
    }

    /// `image:choose`: the path is approved for `image_write`.
    pub fn image_choose(&self, suggested_name: Option<&str>, format: Option<&str>) -> Option<(PathBuf, String)> {
        let preferred = IMAGE_TYPES.iter().find(|t| Some(t.id) == format).unwrap_or(&IMAGE_TYPES[0]);
        let base = clean_base(suggested_name, "gel");
        let mut ordered: Vec<&SaveType> = vec![preferred];
        ordered.extend(IMAGE_TYPES.iter().filter(|t| t.id != preferred.id));
        let chosen_path = self.dialogs.save_dialog(&SaveDialog { default_path: format!("{}.{}", base, preferred.exts[0]), filters: filters(&ordered) })?;
        let ext = ext_lower(&chosen_path);
        let chosen = IMAGE_TYPES.iter().find(|t| t.exts.contains(&ext.as_str())).unwrap_or(preferred);
        let known = IMAGE_TYPES.iter().any(|t| t.exts.contains(&ext.as_str()));
        let fin = if known { chosen_path } else { PathBuf::from(format!("{}.{}", chosen_path.display(), chosen.exts[0])) };
        self.approved_images.lock().unwrap().insert(fin.clone());
        Some((fin, chosen.id.into()))
    }

    /// `image:write`: a path chosen in the Save As window, or a picture file this session opened.
    pub fn image_write(&self, target: &Path, bytes: &[u8]) -> Result<(String, PathBuf)> {
        let ext = ext_lower(target);
        let image_ext = IMAGE_TYPES.iter().any(|t| t.exts.contains(&ext.as_str()));
        if !(self.approved_images.lock().unwrap().contains(target) || (self.granted(target) && image_ext)) { return Err(HostError::new("Choose where to save first.")) }
        fs::write(target, bytes).map_err(|e| HostError { message: e.to_string(), code: crate::error::io_code(&e).map(str::to_string), ..Default::default() })?;
        Ok((basename(target), target.to_path_buf()))
    }

    /// `file:save-binary`.
    pub fn save_binary(&self, suggested_name: Option<&str>, bytes: &[u8], ext: &str) -> Result<Option<(String, PathBuf)>> {
        let label = EXPORT_TYPES.iter().find(|(e, _)| *e == ext).map(|(_, l)| *l).ok_or_else(|| HostError::new("Nothing to save."))?;
        let base = clean_base(suggested_name, "file");
        let p = match self.dialogs.save_dialog(&SaveDialog { default_path: format!("{base}.{ext}"), filters: vec![FileFilter { name: label.into(), extensions: vec![ext.into()] }] }) { Some(p) => p, None => return Ok(None) };
        fs::write(&p, bytes).map_err(|e| HostError { message: e.to_string(), code: crate::error::io_code(&e).map(str::to_string), ..Default::default() })?;
        Ok(Some((basename(&p), p)))
    }

    /// `files:check`: files read or saved by this run that another program changed or removed.
    pub fn check_files(&self, paths: &[PathBuf]) -> Vec<Checked> {
        let mut out = vec![];
        for p in paths.iter().take(200) {
            if !self.granted(p) { continue }
            let r = fsutil::real_or_parent(p);
            let have = match self.disk.lock().unwrap().get(&r).cloned() { Some(h) => h, None => continue };
            let mut now: Option<Stamp> = fs::metadata(&r).ok().filter(|m| m.is_file()).map(|m| Stamp { size: m.len() as f64, mtime_ms: fsutil::mtime_ms(&m), sha256: None });
            if let Some(n) = now.clone() {
                if diskstamp::needs_hash(Some(&have.stamp), Some(&n)) && n.size <= MAX_FILE_BYTES as f64 {
                    now = match fs::read(&r) { Ok(b) => Some(Stamp { sha256: Some(sha256(&b)), ..n }), Err(_) => None };
                }
            }
            let v = diskstamp::verdict(Some(&have.stamp), now.as_ref());
            if v == "touched" {
                if let Some(n) = &now {
                    let mut h = have.clone();
                    h.stamp.size = n.size;
                    h.stamp.mtime_ms = n.mtime_ms;
                    self.disk.lock().unwrap().insert(r.clone(), h);
                }
            }
            if v == "changed" || v == "missing" { out.push(Checked { path: p.clone(), state: v.into(), sha256: now.and_then(|n| n.sha256) }) }
        }
        out
    }

    /// `carryDiskState`: what is known of a moved or renamed file follows it. `msg` is the `folder:changed` payload.
    pub fn carry_disk_state(&self, msg: &Value) {
        let key_for = |root_id: &str, rel: &str| -> Option<PathBuf> {
            let r = self.roots.folder(root_id)?;
            let mut p = real(&r.path);
            for seg in rel.split('/') { p.push(seg) }
            Some(p)
        };
        let root_id = msg.get("rootId").and_then(Value::as_str).unwrap_or("");
        for m in msg.get("renamed").and_then(Value::as_array).cloned().unwrap_or_default() {
            let from_root = m.get("fromRootId").and_then(Value::as_str).unwrap_or(root_id);
            let (from, to) = (key_for(from_root, m.get("from").and_then(Value::as_str).unwrap_or("")), key_for(root_id, m.get("to").and_then(Value::as_str).unwrap_or("")));
            if let (Some(from), Some(to)) = (from, to) {
                let mut d = self.disk.lock().unwrap();
                if d.contains_key(&from) && !d.contains_key(&to) { let v = d.remove(&from).unwrap(); d.insert(to, v); }
            }
        }
    }

    /// `recovery:scan`: every recovery copy is looked at; where another program changed the file since the edits began, the person
    /// chooses. Returns each kept item with its choice (`mine`, `theirs` is shelved and left out, `both`).
    pub fn recovery_scan(&self) -> Vec<(crate::drafts::Recovered, Option<String>)> {
        let mut out = vec![];
        for item in self.drafts.scan() {
            let mut choice = None;
            if item.status == "conflict" {
                let mb = MessageBox { kind: BoxKind::Warning, message: format!("\"{}\" was changed by another program after you made edits that were never saved.", item.name), detail: "You can keep your edits (saving will then ask before replacing the other version), open the file as it is now, or open both.".into(), buttons: vec!["Keep my edits".into(), "Open the file as it is now".into(), "Open both".into()], default_id: 0, cancel_id: 0 };
                let c = ["mine", "theirs", "both"].get(self.dialogs.message_box(&mb)).copied().unwrap_or("mine");
                if c == "theirs" { self.drafts.shelve(&item.path); continue }
                choice = Some(c.to_string());
            }
            if let Some(b) = &item.base {
                if let Ok(stamp) = serde_json::from_value::<Stamp>(b.clone()) {
                    let style = item.style.as_ref().map(|s| Style { bom: s.get("bom").and_then(Value::as_bool).unwrap_or(false), eol: s.get("eol").and_then(Value::as_str).unwrap_or("\n").to_string() });
                    self.set_disk_state(&item.path, DiskState { stamp, style });
                }
            }
            out.push((item, choice));
        }
        out
    }
}
