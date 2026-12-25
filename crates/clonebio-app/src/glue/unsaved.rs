//! Unsaved work is never only in memory (`app.js`: `writeUnsaved`, `restoreTabs`, `flushUnsavedNow`, the quit question of
//! `main:electron/main.js`). A new document with content is a real file in the Drafts folder; edits to an existing file are kept as a
//! recovery copy; both come back at the next start. The list of open tabs is kept in `device-state.json` (which file each one is, not
//! what is in it).
use super::{base_name, native, open_paths, with_view, with_workbench_of, FileInfo};
use crate::{state::{AppCtx, TabId}, view::ViewKind, views::{gelimage::GelImageView, workbench::WorkbenchView}};
use clonebio_core::{docid, formats::{self, make_doc, Doc, DocParts}};
use clonebio_host::{dialogs::{BoxKind, MessageBox}, drafts::{WriteDraft, WriteRecovery}};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashMap}, path::{Path, PathBuf}};

/// What the shell knows about a tab beyond what `FileInfo` holds (the identifier the file carries, its draft, when its edits began).
#[derive(Clone, Debug, Default)]
pub struct TabX {
    pub seq_id: Option<String>,
    pub parent_id: Option<String>,
    /// The identifier already asked about at a Save (a copy is asked about once).
    pub id_checked: Option<String>,
    pub draft: Option<PathBuf>,
    pub draft_id: Option<String>,
    pub dirty_since: Option<String>,
    /// The `rev` of the document at the last look, and when the next write of the unsaved copy is due (seconds).
    pub seen_rev: u64,
    pub due: Option<f64>,
    pub last_write: f64,
    pub was_pinned: bool,
    /// What a check of the file on disk last said, so a change is asked about once.
    pub disk_mark: Option<String>,
    pub restored_edits: bool,
}

/// The pinned files (by path), with the identifier a pin follows a moved file by.
#[derive(Clone, Debug, Default)]
pub struct Pins { pub list: BTreeMap<String, Option<String>> }

#[derive(Default)]
pub struct Extra {
    pub tabs: HashMap<TabId, TabX>,
    pub pins: Pins,
    pub draft_warned: bool,
    pub drafts_offered: bool,
    pub last_disk_check: f64,
    pub focused: bool,
    /// A file changed on disk while the tab has unsaved edits: asked about in the bar under the title.
    pub disk_ask: Option<(TabId, String)>,
    pub reload_due: HashMap<TabId, f64>,
    pub notes_after_start: Vec<String>,
    /// Tabs that have taken the default choices of Settings already (a tool reads them once, when it opens).
    pub defaulted: std::collections::HashSet<TabId>,
    pub install: super::update::Install,
    pub fp: super::folderpane::Fp,
}

impl Extra {
    pub fn tab(&mut self, id: TabId) -> &mut TabX { self.tabs.entry(id).or_default() }
}

pub const WRITE_DELAY: f64 = 2.0;
pub const WRITE_GAP: f64 = 10.0;
pub const BIG_AFTER: f64 = 20e6;
pub const BIG_GAP: f64 = 60.0;

fn doc_of(app: &mut AppCtx, id: TabId) -> Option<Doc> { with_workbench_of(app, id, |w| w.model.doc.clone()) }

/// `docOf` for a tab that may be a protein or DNA document; `None` for tools.
fn is_seq_tab(app: &AppCtx, id: TabId) -> bool { app.tabs.iter().any(|t| t.id == id && t.kind == ViewKind::Sequence) }

pub fn file_of(app: &AppCtx, id: TabId) -> Option<PathBuf> { app.glue.files.get(&id).and_then(|f| f.path.clone()) }

fn empty_doc(d: &Doc) -> bool { d.seq.is_empty() && d.features.is_empty() && d.primers.is_empty() }

/// A tab was opened from a document: the identifier it carries is remembered (opening never writes one), and a pinned file stays pinned.
pub fn on_open(app: &mut AppCtx, id: TabId, doc: &Doc) {
    let known = docid::read(doc);
    let path = file_of(app, id).map(|p| p.to_string_lossy().to_string());
    let pinned = path.as_ref().is_some_and(|p| app.glue.x.pins.list.contains_key(p));
    let x = app.glue.x.tab(id);
    x.seq_id = known.id; x.parent_id = known.parent; x.seen_rev = u64::MAX; x.was_pinned = pinned;
    if pinned { if let Some(t) = app.tabs.iter_mut().find(|t| t.id == id) { t.pinned = true; } }
}

/// Keep `pins` in step with the sidebar: a tab's Pin / Unpin changes the remembered set, and closing the tab does not.
pub fn sync_pins(app: &mut AppCtx) {
    let ids: Vec<(TabId, bool)> = app.tabs.iter().map(|t| (t.id, t.pinned)).collect();
    for (id, pinned) in ids {
        let Some(path) = file_of(app, id).map(|p| p.to_string_lossy().to_string()) else { continue };
        let was = app.glue.x.tab(id).was_pinned;
        if pinned == was { continue }
        app.glue.x.tab(id).was_pinned = pinned;
        let seq = app.glue.x.tab(id).seq_id.clone();
        if pinned { app.glue.x.pins.list.insert(path, seq); } else { app.glue.x.pins.list.remove(&path); }
    }
}

// ───────────────────────────────────────────────────────────── writing what is unsaved

/// `writeUnsaved`: a dirty existing file gets a recovery copy; a dirty new document gets a draft file.
pub fn write_unsaved(app: &mut AppCtx, id: TabId) {
    let Some(n) = native(app) else { return };
    if !is_seq_tab(app, id) { return }
    let Some((doc, dirty)) = with_workbench_of(app, id, |w| (w.model.doc.clone(), w.model.dirty())) else { return };
    if !dirty { return }
    let file = file_of(app, id);
    let result: Result<bool, String> = (|| {
        let mut o = formats::WriteOpts::default();
        if let Some(f) = &file {
            if !n.host.granted(f) { return Ok(false) }
            let text = formats::write_genbank(&doc, &mut o);
            let since = app.glue.x.tabs.get(&id).and_then(|x| x.dirty_since.clone());
            n.drafts.write_recovery(&WriteRecovery { path: f.clone(), text, dirty_since: since }).map_err(|e| e.message)?;
            Ok(false)
        } else if !empty_doc(&doc) {
            let (draft_id, prev) = { let x = app.glue.x.tab(id); if x.draft_id.is_none() { x.draft_id = Some(x.seq_id.clone().unwrap_or_else(|| n.platform.mint_id())); } if x.seq_id.is_none() { x.seq_id = x.draft_id.clone(); } (x.draft_id.clone().unwrap(), x.draft.clone()) };
            let stamped = clonebio_store::drafts::stamp_new(&doc, &draft_id, &n.platform.now_iso(), None);
            let text = formats::write_genbank(&stamped, &mut o);
            let r = n.drafts.write_draft(&WriteDraft { path: prev.clone(), name: Some(doc.name.clone()), text }).map_err(|e| e.message)?;
            n.roots.add_file(&r.path);
            app.glue.x.tab(id).draft = Some(r.path);
            Ok(prev.is_none())
        } else { Ok(false) }
    })();
    match result {
        Ok(first) => { app.glue.x.draft_warned = false; if first { offer_drafts_folder(app); } }
        Err(_) => {
            if !app.glue.x.draft_warned {
                app.glue.x.draft_warned = true;
                let name = app.tabs.iter().find(|t| t.id == id).map(|t| t.title.clone()).unwrap_or_default();
                app.toast(format!("CloneBio could not keep a copy of \"{name}\" for the next start. Save it to a file so nothing is lost."));
            }
        }
    }
}

/// The first time a draft exists, its folder is shown beside the bench so the person sees it.
fn offer_drafts_folder(app: &mut AppCtx) {
    if app.glue.x.drafts_offered { return }
    app.glue.x.drafts_offered = true;
    if let Some(n) = native(app) {
        let dir = n.drafts.drafts_dir();
        let b = app.active_bench;
        let f = n.roots.add_folder(&dir);
        n.folders.open(&f.root_id);
        let list = app.glue.bench_folders.entry(b).or_default();
        if !list.iter().any(|(r, _)| *r == f.root_id) { list.push((f.root_id.clone(), f.path.clone())); }
        app.folder_open = true;
    }
}

/// Once a frame: note which tabs have unsaved edits and write their copies a little after the last change (2 s after, at most every 10 s;
/// 60 s for very large documents).
pub fn tick(app: &mut AppCtx, now: f64) {
    super::settings_pages::apply_new_tabs(app);
    sync_pins(app);
    let ids: Vec<TabId> = app.tabs.iter().filter(|t| t.kind == ViewKind::Sequence).map(|t| t.id).collect();
    let iso = native(app).map(|n| n.platform.now_iso()).unwrap_or_default();
    let mut write: Vec<TabId> = vec![];
    for id in ids {
        let Some((rev, dirty, size)) = with_workbench_of(app, id, |w| (w.model.rev, w.model.dirty(), w.model.doc.seq.len() as f64)) else { continue };
        let x = app.glue.x.tab(id);
        if !dirty { x.dirty_since = None; x.due = None; x.seen_rev = rev; continue }
        if x.dirty_since.is_none() { x.dirty_since = Some(iso.clone()); x.seen_rev = u64::MAX; }
        if x.seen_rev != rev {
            x.seen_rev = rev;
            let gap = if size > BIG_AFTER { BIG_GAP } else { WRITE_GAP };
            x.due = Some((now + WRITE_DELAY).max(x.last_write + gap));
        } else if x.due.is_none() && x.last_write == 0.0 { x.due = Some(now + WRITE_DELAY); }
        if let Some(d) = x.due { if now >= d { x.due = None; x.last_write = now; write.push(id); } }
    }
    for id in write { write_unsaved(app, id); }
}

/// `flushUnsavedNow`: everything dirty is written now (the window is closing).
pub fn flush_all(app: &mut AppCtx) {
    let ids: Vec<TabId> = app.tabs.iter().filter(|t| t.kind == ViewKind::Sequence).map(|t| t.id).collect();
    let iso = native(app).map(|n| n.platform.now_iso()).unwrap_or_default();
    for id in ids {
        if with_workbench_of(app, id, |w| w.model.dirty()).unwrap_or(false) {
            let x = app.glue.x.tab(id);
            if x.dirty_since.is_none() { x.dirty_since = Some(iso.clone()); }
            write_unsaved(app, id);
        }
    }
}

/// Tabs that are open on an existing file and have edits that are not saved (what the quit question is about).
pub fn dirty_files(app: &mut AppCtx) -> Vec<(TabId, String)> {
    let ids: Vec<TabId> = app.tabs.iter().filter(|t| t.kind == ViewKind::Sequence).map(|t| t.id).collect();
    let mut out = vec![];
    for id in ids {
        if file_of(app, id).is_some() && with_workbench_of(app, id, |w| w.model.dirty()).unwrap_or(false) { out.push((id, app.tabs.iter().find(|t| t.id == id).map(|t| t.title.clone()).unwrap_or_default())); }
    }
    out
}

/// `saveAll`: every dirty existing file is saved; returns how many are still unsaved.
pub fn save_all(app: &mut AppCtx) -> usize {
    for (id, _) in dirty_files(app) { app.active = Some(id); super::saveid::save(app, id, false); }
    dirty_files(app).len()
}

/// The question at quit (`onWindowClose`): `true` when the window may close.
pub fn quit_question(app: &mut AppCtx) -> bool {
    let list = dirty_files(app);
    if !list.is_empty() {
        let Some(n) = native(app) else { return true };
        let c = list.len();
        let shown = list.iter().take(3).map(|(_, t)| format!("\"{t}\"")).collect::<Vec<_>>().join(", ") + &if c > 3 { format!(" and {} more", c - 3) } else { String::new() };
        let b = MessageBox { kind: BoxKind::Warning, message: if c == 1 { "You have changes that are not saved.".into() } else { format!("You have {c} documents with changes that are not saved.") },
            detail: format!("{shown}\nQuit and keep your unsaved changes, and they will be here again next time. Or save them now."),
            buttons: vec!["Quit and keep my unsaved changes for next time".into(), "Save all".into(), "Cancel".into()], default_id: 0, cancel_id: 2 };
        match n.dialogs.message_box(&b) {
            2 => return false,
            1 => { if save_all(app) > 0 { return false } }
            _ => flush_all(app),
        }
    } else { flush_all(app); }
    true
}

// ───────────────────────────────────────────────────────────── the tab list kept between runs

/// The records of `device.tabs` (`tabRecords` in app.js) and the tabs they are about, in order.
pub fn tab_records(app: &mut AppCtx) -> (Vec<Value>, Vec<TabId>) {
    let (mut records, mut kept) = (vec![], vec![]);
    let tabs: Vec<(TabId, ViewKind, u64, bool, String, bool)> = app.tabs.iter().map(|t| (t.id, t.kind, t.bench, t.pinned, t.title.clone(), t.dirty)).collect();
    for (id, kind, bench, pinned, title, dirty) in tabs {
        let space = app.glue.bench_keys.get(&bench).cloned().unwrap_or_default();
        let rec = match kind {
            ViewKind::Sequence => {
                let file = file_of(app, id);
                let (seq_id, draft) = { let x = app.glue.x.tab(id); (x.seq_id.clone(), x.draft.clone()) };
                if let Some(p) = file { let mut r = json!({ "kind": "doc", "path": p.to_string_lossy() }); if let Some(s) = seq_id { r["seqId"] = json!(s); } Some(r) }
                else if let Some(d) = draft { Some(json!({ "kind": "doc", "draft": d.to_string_lossy() })) }
                else {
                    let d = doc_of(app, id);
                    match d { Some(d) if !dirty && empty_doc(&d) => Some(json!({ "kind": "doc", "blank": true, "molecule": d.molecule, "name": title })), _ => None }
                }
            }
            ViewKind::Gel => Some(json!({ "kind": "gel", "name": title })),
            ViewKind::GelImage => if with_view::<GelImageView, _>(app, id, |v| v.m.has_image()).unwrap_or(false) { None } else { Some(json!({ "kind": "gelimage", "name": title })) },
            ViewKind::Align => Some(json!({ "kind": "alignment", "name": title })),
            ViewKind::Cloning => Some(json!({ "kind": "cloning", "name": title })),
            ViewKind::Cells => Some(json!({ "kind": "cellcount", "name": title })),
            ViewKind::Sanger => Some(json!({ "kind": "sanger", "name": title })),
            _ => None,
        };
        if let Some(mut r) = rec {
            r["space"] = json!(space);
            let has_path = r.get("path").is_some();
            if pinned && !has_path { r["pinned"] = json!(true); }
            records.push(r); kept.push(id);
        }
    }
    (records, kept)
}

/// `docFromDisk`: a file read again from where it is (it must be one the person granted), or `None`.
pub(crate) fn doc_from_disk(app: &AppCtx, path: &Path) -> Option<Doc> {
    let n = native(app)?;
    let o = n.host.reopen(path);
    let bytes = o.bytes.filter(|_| o.error.is_none())?;
    let r = formats::parse(&o.name, &bytes, None).ok()?;
    if r.format == "trace" || r.docs.len() != 1 { return None }
    let mut d = r.docs.into_iter().next()?;
    if super::generic_name(&d.name) { d.name = super::stem(&o.name); }
    Some(d)
}

/// A workbench opened on a document that is not saved yet (a draft, or recovered edits).
fn open_dirty(app: &mut AppCtx, doc: Doc, path: Option<PathBuf>) -> TabId {
    let id = app.open_view(ViewKind::Sequence, Box::new(WorkbenchView::with_dirty(doc.clone(), true)));
    let format = path.as_ref().map(|_| "gbk".to_string()).unwrap_or_default();
    app.glue.files.insert(id, FileInfo { path, format });
    if let Some(t) = app.tabs.iter_mut().find(|t| t.id == id) { t.dirty = true; }
    on_open(app, id, &doc);
    id
}

/// Bring the tabs of the last run back (`restoreTabs`): saved files are read again from where they are, unsaved work comes back unsaved,
/// a moved file is found by its identifier. Returns the tab that was active.
pub fn restore(app: &mut AppCtx, device: &Value) -> Option<TabId> {
    let Some(n) = native(app) else { return None };
    let recs: Vec<(clonebio_host::drafts::Recovered, Option<String>)> = n.host.recovery_scan();
    let mut by_path: HashMap<PathBuf, usize> = HashMap::new();
    for (i, (r, _)) in recs.iter().enumerate() { by_path.insert(r.path.clone(), i); }
    let mut used: Vec<usize> = vec![];
    let mut lost: Vec<String> = vec![];
    let mut revived = 0usize;
    let want = device["activeTab"].as_i64().unwrap_or(-1);
    let mut active: Option<TabId> = None;
    let bench_of = |app: &AppCtx, r: &Value| r["space"].as_str().and_then(|k| app.glue.bench_keys.iter().find(|(_, v)| v.as_str() == k).map(|(i, _)| *i)).unwrap_or(app.active_bench);
    let parse_text = |text: &str, name: &str| -> Option<Doc> {
        let r = formats::parse("x.gb", text.as_bytes(), None).ok()?;
        let mut d = r.docs.into_iter().next()?;
        if super::generic_name(&d.name) { d.name = super::stem(name); }
        Some(d)
    };
    for (i, r) in device["tabs"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let keep = app.active_bench; app.active_bench = bench_of(app, r);
        let before = app.tabs.len();
        let kind = r["kind"].as_str().unwrap_or("");
        let mut opened: Option<TabId> = None;
        if kind == "doc" && r["path"].is_string() {
            let p = PathBuf::from(r["path"].as_str().unwrap());
            if let Some(&k) = by_path.get(&p) {
                used.push(k);
                if let Some(doc) = parse_text(&recs[k].0.text, &base_name(&p)) {
                    opened = Some(open_dirty(app, doc, Some(p.clone()))); revived += 1;
                    app.glue.x.tab(opened.unwrap()).restored_edits = true;
                    if recs[k].1.as_deref() == Some("both") {
                        if let Some(mut disk) = doc_from_disk(app, &p) { disk.name = format!("{} (on disk)", disk.name); let t = app.open_doc(disk); app.glue.files.insert(t, FileInfo::default()); }
                    }
                }
            } else {
                let mut at = p.clone();
                let mut doc = doc_from_disk(app, &at);
                // the file is not where it was: if it carries an identifier, it may have been moved or renamed while the app was closed
                if doc.is_none() {
                    if let Some(sid) = r["seqId"].as_str() {
                        if let Some((found, _how)) = n.folders.resolve_id(Some(sid), Some(&p)) {
                            if found != p { if let Some(d2) = doc_from_disk(app, &found) { doc = Some(d2); at = found.clone(); move_pin(app, &p, &found); } }
                        }
                    }
                }
                match doc { Some(_) => { open_paths(app, &[at]); opened = app.active.filter(|_| app.tabs.len() > before); } None => lost.push(base_name(&p)) }
            }
        } else if kind == "doc" && r["draft"].is_string() {
            let p = PathBuf::from(r["draft"].as_str().unwrap());
            match doc_from_disk(app, &p) {
                Some(doc) => { let id = open_dirty(app, doc, None); app.glue.x.tab(id).draft = Some(p); opened = Some(id); revived += 1; }
                None => lost.push(base_name(&p)),
            }
        } else if kind == "doc" && r["blank"] == true {
            let protein = r["molecule"] == "protein";
            let nm = r["name"].as_str().map(str::to_string).unwrap_or_else(|| if protein { "Untitled protein".into() } else { "Untitled".into() });
            let d = make_doc(DocParts { name: Some(nm.replace(char::is_whitespace, "_")), molecule: Some(if protein { "protein".into() } else { "DNA".into() }), seq: Some(String::new()), ..Default::default() });
            let id = app.open_doc(d);
            if let Some(t) = app.tabs.iter_mut().find(|t| t.id == id) { t.title = nm; }
            opened = Some(id);
        } else {
            let k = match kind { "gel" => Some(ViewKind::Gel), "gelimage" => Some(ViewKind::GelImage), "alignment" => Some(ViewKind::Align), "cloning" => Some(ViewKind::Cloning), "cellcount" => Some(ViewKind::Cells), "sanger" => Some(ViewKind::Sanger), _ => None };
            if let Some(k) = k { opened = Some(app.open(k, None)); }
        }
        if let Some(id) = opened {
            if r["pinned"] == true { if let Some(t) = app.tabs.iter_mut().find(|t| t.id == id) { t.pinned = true; } }
            if i as i64 == want { active = Some(id); }
        }
        app.active_bench = keep;
    }
    // edits that were kept for files no tab was open on (a crash before the tab list was written)
    for (k, (r, _)) in recs.iter().enumerate() {
        if used.contains(&k) { continue }
        if let Some(doc) = parse_text(&r.text, &base_name(&r.path)) { let id = open_dirty(app, doc, Some(r.path.clone())); app.glue.x.tab(id).restored_edits = true; revived += 1; }
    }
    if revived > 0 { app.glue.x.notes_after_start.push(if revived == 1 { "Your unsaved work from last time is back.".into() } else { format!("{revived} documents with unsaved work from last time are back.") }); }
    if !lost.is_empty() { app.glue.x.notes_after_start.push(if lost.len() == 1 { format!("\"{}\" was not found where you left it, so it is open as an unsaved copy.", lost[0]) } else { format!("{} files were not found where you left them, so it is open as an unsaved copy.", lost.len()) }); }
    active
}

/// A pinned file that was moved while the app was closed is found again by its identifier.
pub fn move_pin(app: &mut AppCtx, from: &Path, to: &Path) -> bool {
    let (f, t) = (from.to_string_lossy().to_string(), to.to_string_lossy().to_string());
    let Some(id) = app.glue.x.pins.list.remove(&f) else { return false };
    app.glue.x.pins.list.insert(t, id);
    true
}

/// `resolvePins`: each pin that carries an identifier is looked for by it, so a pin follows a moved file.
pub fn resolve_pins(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let list: Vec<(String, String)> = app.glue.x.pins.list.iter().filter_map(|(p, i)| i.clone().map(|i| (p.clone(), i))).take(30).collect();
    for (p, id) in list {
        if let Some((found, how)) = n.folders.resolve_id(Some(&id), Some(Path::new(&p))) {
            if how == "id" && found != Path::new(&p) && move_pin(app, Path::new(&p), &found) {
                let ids: Vec<TabId> = app.glue.files.iter().filter(|(_, f)| f.path.as_deref() == Some(Path::new(&p))).map(|(i, _)| *i).collect();
                for t in ids { if let Some(f) = app.glue.files.get_mut(&t) { f.path = Some(found.clone()); } if let Some(tab) = app.tabs.iter_mut().find(|x| x.id == t) { tab.pinned = true; } }
            }
        }
    }
}

/// The pins as `device.pins` holds them.
pub fn pins_value(app: &AppCtx) -> Value {
    Value::Array(app.glue.x.pins.list.iter().map(|(p, id)| match id { Some(i) => json!({ "path": p, "seqId": i }), None => json!({ "path": p }) }).collect())
}

/// Read `device.pins` into the set.
pub fn load_pins(app: &mut AppCtx, device: &Value) {
    app.glue.x.pins.list.clear();
    for p in device["pins"].as_array().cloned().unwrap_or_default() {
        if let Some(path) = p["path"].as_str() { app.glue.x.pins.list.insert(path.to_string(), p["seqId"].as_str().map(str::to_string)); }
    }
}

/// Said once, after the tabs are back.
pub fn say_start_notes(app: &mut AppCtx) {
    let notes = std::mem::take(&mut app.glue.x.notes_after_start);
    for n in notes { app.toast(n); }
}
