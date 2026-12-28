//! The application glue: what `main:app/js/app.js` and the menus of `main:electron/main.js` did around the views. Commands ([`Cmd`]) come from the
//! menu, the keyboard, the buttons and the command box; [`run`] carries them out with the host ([`crate::native::Native`]): opening and
//! saving files, closing tabs, new tabs of every kind, the benches kept between runs. Views ask for things through the queues they already
//! have (`Request`, `Outgoing`); [`pump`] answers them. Nothing here draws a view.
//!
//! * `menu`    the menu table (labels, shortcuts), the in-window menu and the keyboard
//! * `dialogs` Settings, the user guide, the shortcuts list, About, the update bar and the folder pane
pub mod ctxmenus;
pub mod dialogs;
pub mod menu;
pub mod disk;
pub mod extras;
pub mod folderpane;
pub mod runs;
pub mod saveid;
pub mod settings_pages;
pub mod unsaved;
pub mod update;

use crate::{
    native::Native, state::{AppCtx, TabId}, theme::ThemeMode, view::ViewKind,
    views::{
        align::{alignment::AlignmentTab, sanger::SangerTab, trace::TraceView, Request as AlignRequest},
        cells::{cellcount::CellCounterView, model::Outgoing},
        gel::GelView,
        gelimage::GelImageView,
        workbench::{record_picker::{MoleculeAsk, Record, RecordPicker}, Request as WbRequest, Tab, WorkbenchView},
    },
};
use clonebio_core::formats::{self, make_doc, Doc, DocParts};
use clonebio_host::dialogs::{BoxKind, FileFilter, MessageBox, OpenDialog};
use serde_json::{json, Value};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{Arc, Mutex}};

/// Every command of the menus (`sendMenu` ids of `main:electron/main.js`).
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    New, NewProtein, Open, OpenFolder, OpenRecent(usize), ClearRecent, Save, SaveAs, ExportFasta, CloseTab, Settings, About, Quit,
    Undo, Redo, Cut, Copy, Paste, Minimize, Zoom, Fullscreen, InsertBases, CopyRc, CopyAa1, CopyAa3, SelectAll, Find,
    DetectFeatures, NewAnnotation, NewPrimer, ToggleTopology, DockTab(Tab), NewAlignment, NewBam, NewSanger,
    NewGel, NewGelImage, NewCells, Cloning(&'static str), Blast,
    /// Assay design: 0 qPCR, 1 LAMP, 2 RNA folding.
    Assay(usize),
    NextTab, PrevTab, GoTab(usize), Palette, ToggleSidebar, NewBench, SetLayout(usize),
    Help, Shortcuts, SelfTest, CheckUpdates, License, ExampleDigest, ExampleTransfer,
    /// A menu item handled in `extras` (notes, attachments, reports, figures, switches).
    Ext(&'static str),
    Export(ExportKind),
}

/// Files a sequence can be exported as, beyond Save As.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExportKind { Bed, Vcf, Sbol3, OrderIdt, OrderTwist, Ape, Sbol2, Xdna, Gtf, FeaturesCsv, Fastq, Gcg }
impl ExportKind {
    pub fn label(self) -> &'static str { match self { ExportKind::Bed => "Features as BED…", ExportKind::Vcf => "Differences from another sequence as VCF…", ExportKind::Sbol3 => "SBOL 3…", ExportKind::OrderIdt => "Primer order sheet (IDT)…", ExportKind::OrderTwist => "Primer order sheet (Twist)…", ExportKind::Ape => "ApE file…", ExportKind::Sbol2 => "SBOL 2…", ExportKind::Xdna => "DNA Strider / Serial Cloner (.xdna)…", ExportKind::Gtf => "Features as GTF…", ExportKind::FeaturesCsv => "Features as a CSV table…", ExportKind::Fastq => "FASTQ…", ExportKind::Gcg => "GCG sequence file…" } }
    /// The id in `clonebio_core::interchange::EXPORT_FORMATS` of the kinds that file belongs to.
    fn interchange_id(self) -> Option<&'static str> { Some(match self { ExportKind::Ape => "ape", ExportKind::Sbol2 => "sbol2", ExportKind::Xdna => "xdna", ExportKind::Gtf => "gtf", ExportKind::FeaturesCsv => "features-csv", ExportKind::Fastq => "fastq", ExportKind::Gcg => "gcg", _ => return None }) }
    pub const ALL: [ExportKind; 12] = [ExportKind::Bed, ExportKind::Vcf, ExportKind::Sbol3, ExportKind::Sbol2, ExportKind::Ape, ExportKind::Xdna, ExportKind::Gtf, ExportKind::FeaturesCsv, ExportKind::Fastq, ExportKind::Gcg, ExportKind::OrderIdt, ExportKind::OrderTwist];
}

/// The file a tab was opened from or saved to, and the format last saved in.
#[derive(Clone, Debug, Default)]
pub struct FileInfo { pub path: Option<PathBuf>, pub format: String }

pub enum Modal {
    Settings(dialogs::SettingsState),
    Help { topic: usize, query: String },
    Shortcuts,
    /// The self-test window (`views::design::hud`).
    SelfTest(crate::views::design::hud::SelfTestState),
    About,
    /// A file with many records: which to open.
    Picker { picker: RecordPicker, docs: Vec<Doc>, path: Option<PathBuf> },
    Rename { of: ctxmenus::RenameOf, text: String },
    /// One dialog for a bench: its name and its colour.
    Bench { id: u64, text: String, color: eframe::egui::Color32 },
    Molecule { ask: MoleculeAsk, name: String, bytes: Vec<u8>, path: Option<PathBuf> },
    /// "Add Note to Sequence": the text, and what is already kept.
    Note { tab: TabId, text: String, items: Vec<(String, String)> },
}

#[derive(Default)]
pub struct Update { pub shared: Arc<Mutex<Option<clonebio_net::updates::Check>>>, pub shown: Option<clonebio_net::updates::Check>, pub manual: bool, pub note: Option<String>, pub waiting: bool }

#[derive(Default)]
pub struct GlueState {
    pub native: Option<Arc<Native>>,
    pub files: HashMap<TabId, FileInfo>,
    pub queue: Vec<Cmd>,
    /// What the right-click menus asked for this frame.
    pub acts: Vec<ctxmenus::Act>,
    pub modal: Option<Modal>,
    pub menu_open: bool,
    /// The saved arrangement (`device-state.json`) and settings (`settings.json`), kept as JSON like the store does.
    pub device: Value,
    pub settings: Value,
    pub bench_keys: HashMap<u64, String>,
    pub bench_folders: HashMap<u64, Vec<(String, PathBuf)>>,
    pub update: Update,
    pub folder: dialogs::FolderPaneState,
    last_device: String,
    last_settings: String,
    last_save: f64,
    quitting: bool,
    /// A real quit is under way (the window has been told to close); the close request that follows must not be turned into a hide.
    exiting: bool,
    pub started: bool,
    /// What the shell keeps about each tab beyond its file: the identifier, the draft, the pins (see `unsaved`).
    pub x: unsaved::Extra,
}

// ───────────────────────────────────────────────────────────── small helpers

pub(crate) fn native(app: &AppCtx) -> Option<Arc<Native>> { app.glue.native.clone() }
pub fn stem(name: &str) -> String { match name.rfind('.') { Some(i) if i > 0 && name[i + 1..].bytes().all(|b| b.is_ascii_alphanumeric()) => name[..i].to_string(), _ => name.to_string() } }
pub(crate) fn ext_of(p: &str) -> String { Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
pub(crate) fn base_name(p: &Path) -> String { p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() }

/// The workbench of the active tab, if the active tab is one.
pub fn with_workbench<R>(app: &mut AppCtx, f: impl FnOnce(&mut WorkbenchView) -> R) -> Option<R> {
    let id = app.active?;
    let v = app.tabs.iter_mut().find(|t| t.id == id)?.view.as_mut()?;
    let wb = v.as_any_mut()?.downcast_mut::<WorkbenchView>()?;
    Some(f(wb))
}
pub fn with_view<T: 'static, R>(app: &mut AppCtx, id: TabId, f: impl FnOnce(&mut T) -> R) -> Option<R> {
    let v = app.tabs.iter_mut().find(|t| t.id == id)?.view.as_mut()?;
    Some(f(v.as_any_mut()?.downcast_mut::<T>()?))
}

// ───────────────────────────────────────────────────────────── opening

fn open_filters() -> Vec<FileFilter> {
    use clonebio_host::extensions as x;
    vec![
        FileFilter { name: "Sequences and pictures".into(), extensions: x::dialog().iter().map(|s| s.to_string()).collect() },
        FileFilter { name: "All files".into(), extensions: vec!["*".into()] },
    ]
}

/// File > Open…
pub fn open_dialog(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    if let Some(paths) = n.dialogs.open_dialog(&OpenDialog { title: Some("Open".into()), directory: false, multi: true, filters: open_filters() }) { open_paths(app, &paths); }
}

/// Open each file: a sequence in a workbench, a picture in the Gel Image Editor, a trace in the trace viewer, a BAM in the alignment tab.
pub fn open_paths(app: &mut AppCtx, paths: &[PathBuf]) {
    let Some(n) = native(app) else { return };
    let mut refused: Vec<String> = vec![];
    for p in paths {
        if let Some((&id, _)) = app.glue.files.iter().find(|(id, f)| f.path.as_deref() == Some(p.as_path()) && app.tabs.iter().any(|t| t.id == **id)) { app.active = Some(id); if let Some(t) = app.tabs.iter().find(|t| t.id == id) { app.active_bench = t.bench; } continue; }
        let ext = ext_of(&p.to_string_lossy());
        if ext == "bam" { open_bam(app, p.clone()); continue; }
        let o = n.host.read_path(p);
        let (Some(bytes), None) = (&o.bytes, &o.error) else { refused.push(o.name.clone()); continue };
        if !open_bytes(app, &o.name, bytes, Some(p.clone())) { refused.push(o.name.clone()); }
    }
    if refused.len() == 1 { app.toast(format!("\"{}\" is not a file CloneBio can open.", refused[0])); }
    else if refused.len() > 1 { app.toast(format!("{} files are not ones CloneBio can open: {}{}.", refused.len(), refused.iter().take(3).map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", "), if refused.len() > 3 { "…" } else { "" })); }
}

const PICK_AT: usize = 8;

/// Open what a file holds. `false` when it is not something CloneBio can open (nothing is opened).
pub fn open_bytes(app: &mut AppCtx, name: &str, bytes: &[u8], path: Option<PathBuf>) -> bool {
    let ext = ext_of(name);
    if ["tif", "tiff", "png", "jpg", "jpeg", "bmp", "webp"].contains(&ext.as_str()) {
        let id = app.open(ViewKind::GelImage, None);
        let dir = path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let r = with_view::<GelImageView, _>(app, id, |v| { v.save_dir = dir; v.load_bytes(name, bytes) });
        return match r { Some(Ok(())) => { app.glue.files.insert(id, FileInfo { path, format: "image".into() }); true } _ => { app.close(id); false } };
    }
    if clonebio_core::structure::is_structure_name(name) {
        let id = app.open(ViewKind::Structure, None);
        let r = with_view::<crate::views::structure::StructureView, _>(app, id, |v| v.load_bytes(name, bytes));
        return match r { Some(Ok(_)) => true, _ => { app.close(id); false } };
    }
    let parsed = formats::parse(name, bytes, None).or_else(|e| companion_gff(name, bytes, path.as_deref()).ok_or(e));
    match parsed {
        Err(_) => false,
        Ok(parsed) if parsed.format == "trace" => {
            let Ok(trace) = clonebio_core::tracefiles::parse_any(bytes) else { return false };
            let tname = if trace.name.is_empty() { stem(name) } else { trace.name.clone() };
            let id = app.open_with_view(ViewKind::Trace, Box::new(TraceView::new(&trace, &tname)));
            app.glue.files.insert(id, FileInfo { path, format: clonebio_core::tracefiles::kind(bytes).map_or("ab1", |k| if k == "abif" { "ab1" } else { k }).into() });
            true
        }
        Ok(parsed) => {
            let single = parsed.docs.len() == 1;
            let mut docs = parsed.docs;
            if docs.is_empty() { return false; }
            for d in docs.iter_mut() { if single && generic_name(&d.name) { d.name = stem(name); } }
            if docs.len() > PICK_AT {
                let records = docs.iter().map(|d| Record { name: d.name.clone(), length: d.seq.len() }).collect();
                app.glue.modal = Some(Modal::Picker { picker: RecordPicker::new(name, records, false), docs, path });
                return true;
            }
            if single && formats::needs_molecule_answer(&docs[0]) {
                let letters: String = docs[0].seq.chars().take(60).collect();
                app.glue.modal = Some(Modal::Molecule { ask: MoleculeAsk::new(&docs[0].name, &letters, name), name: name.to_string(), bytes: bytes.to_vec(), path });
                return true;
            }
            let fmt = parsed.format.clone();
            // what the reader could not keep exactly, and a short input that was only guessed at, are said once
            for d in &docs {
                let w = d.meta.warnings.as_ref().filter(|w| !w.is_empty());
                if let Some(w) = w {
                    let c = d.meta.warning_count.unwrap_or(w.len() as i64);
                    app.toast(format!("\"{name}\": {c} {} in this file could not be kept exactly. {}", if c == 1 { "thing" } else { "things" }, w[0].message.trim_end()));
                } else if d.meta.guess.as_deref() == Some("low") {
                    app.toast(format!("\"{name}\" was read as {}, which is a guess because it is very short.", if d.molecule == "protein" { "a protein" } else { "DNA" }));
                }
            }
            for d in docs { open_doc_from(app, d, path.clone().filter(|_| single), &fmt); }
            true
        }
    }
}

/// A GFF3 file with no sequence of its own is read onto the FASTA (or GenBank) file of the same name beside it, when there is one.
fn companion_gff(name: &str, bytes: &[u8], path: Option<&Path>) -> Option<formats::Parsed> {
    let text = std::str::from_utf8(bytes).ok()?;
    if !matches!(ext_of(name).as_str(), "gff" | "gff3") || !clonebio_core::interchange::gff3_lacks_sequence(text) { return None }
    let dir = path?.parent()?;
    for cand in clonebio_core::interchange::companion_names(name) {
        let p = dir.join(&cand);
        if !p.is_file() || std::fs::metadata(&p).map_or(true, |m| m.len() > 200_000_000) { continue }
        let Ok(b) = std::fs::read(&p) else { continue };
        if let Ok(r) = clonebio_core::interchange::parse_gff3_onto(text, &cand, &b) { return Some(r) }
    }
    None
}

pub(crate) fn generic_name(n: &str) -> bool {
    let t = n.trim().to_lowercase();
    t.is_empty() || ["plasmid", "unknown", "unnamed", "untitled", "exported", "dna", "sequence", "seq", "new", "none", "na", ".", "-"].contains(&t.as_str())
}

/// A document in a new workbench tab, remembering its file.
pub fn open_doc_from(app: &mut AppCtx, doc: Doc, path: Option<PathBuf>, format: &str) -> TabId {
    let id = app.open_doc(doc);
    let f = match format { "genbank" => "gbk", "fasta" => "fa", "text" => "txt", o => o };
    app.glue.files.insert(id, FileInfo { path, format: f.into() });
    if let Some(d) = with_workbench_of(app, id, |w| w.model.doc.clone()) { unsaved::on_open(app, id, &d); }
    id
}

fn open_bam(app: &mut AppCtx, path: PathBuf) {
    let id = app.open(ViewKind::Align, None);
    with_view::<AlignmentTab, _>(app, id, |v| v.open_bam_path(path));
}

pub fn open_folder_dialog(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let Some(dirs) = n.dialogs.open_dialog(&OpenDialog { title: Some("Open a folder".into()), directory: true, multi: false, filters: vec![] }) else { return };
    for d in dirs { add_folder(app, &d); }
}
/// Open Folder: the folder becomes a bench of its own, named after it, with its files in the folder pane. A folder that already is a
/// bench is switched to instead of being added twice.
pub fn add_folder(app: &mut AppCtx, dir: &Path) {
    let Some(n) = native(app) else { return };
    let f = n.roots.add_folder(dir);
    n.folders.open(&f.root_id);
    let name = base_name(&f.path);
    let existing = app.glue.bench_folders.iter().find(|(_, l)| l.iter().any(|(r, p)| *r == f.root_id || *p == f.path)).map(|(b, _)| *b);
    match existing.filter(|b| app.benches.iter().any(|x| x.id == *b)) {
        Some(b) => app.switch_bench(b),
        None => {
            app.new_bench();
            let b = app.active_bench;
            if let Some(x) = app.benches.iter_mut().find(|x| x.id == b) { x.name = name.clone(); }
            app.glue.bench_folders.entry(b).or_default().push((f.root_id.clone(), f.path.clone()));
        }
    }
    app.folder_open = true;
    app.sidebar_open = true;
    app.toast(format!("Opened the folder {name}."));
}

// ───────────────────────────────────────────────────────────── saving

/// Everything a Save needs from a tab: its document, its file, whether it has unsaved changes.
fn save_tab(app: &mut AppCtx, id: TabId, ask_where: bool) -> bool { saveid::save(app, id, ask_where) }
pub fn with_workbench_of<R>(app: &mut AppCtx, id: TabId, f: impl FnOnce(&mut WorkbenchView) -> R) -> Option<R> { with_view::<WorkbenchView, _>(app, id, f) }

fn export_fasta(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let Some(doc) = with_workbench(app, |w| w.model.doc.clone()) else { return };
    let mut o = formats::WriteOpts::default();
    let text = formats::write_fasta(&doc, &mut o);
    let req = clonebio_host::app::SaveReq { suggested_name: Some(doc.name.clone()), fasta: Some(text), format: Some("fa".into()), ask_where: true, ..Default::default() };
    match n.host.save(&req) { Ok(Some(s)) => app.toast(format!("Saved {} as FASTA.", s.name)), Ok(None) => {} Err(e) => app.toast(format!("Could not save: {}", e.message)) }
}

/// Writes the active sequence as BED, VCF, SBOL 3 or a primer order sheet, in the host's Save window.
fn export_as(app: &mut AppCtx, kind: ExportKind) {
    use clonebio_core::{exports, orders, sbol3};
    let Some(active) = app.active else { return };
    let Some(doc) = with_workbench(app, |w| w.model.doc.clone()) else { return };
    if let Some(id) = kind.interchange_id() {
        let ext = clonebio_core::interchange::export_format(id).and_then(|f| f.exts.first().copied()).unwrap_or("txt");
        match clonebio_core::interchange::export(id, std::slice::from_ref(&doc), None) {
            Err(e) => app.toast(e),
            Ok(x) => match save_bytes(&doc.name, &x.bytes(), ext) {
                Ok(Some(name)) => app.toast(format!("Saved {name}. {}", x.notes.join(" "))),
                Ok(None) => {}
                Err(e) => app.toast(format!("Could not save: {e}")),
            },
        }
        return;
    }
    let result: Result<(String, &str, Vec<String>), String> = match kind {
        ExportKind::Bed => exports::bed(&doc).map(|t| (t, "bed", vec![])),
        ExportKind::Sbol3 => sbol3::write(std::slice::from_ref(&doc), "https://example.org/clonebio").map(|t| (t, "xml", vec!["The address https://example.org/clonebio stands in for your own; change it before sharing the file.".to_string()])),
        ExportKind::OrderIdt => orders::idt_bulk(&orders::from_doc(&doc), &orders::IdtOpts::default()).map(|s| (s.text, "txt", s.notes)),
        ExportKind::OrderTwist => orders::twist_csv(&orders::from_doc(&doc)).map(|s| (s.text, "csv", s.notes)),
        ExportKind::Ape | ExportKind::Sbol2 | ExportKind::Xdna | ExportKind::Gtf | ExportKind::FeaturesCsv | ExportKind::Fastq | ExportKind::Gcg => unreachable!("written through interchange above"),
        ExportKind::Vcf => {
            // the reference is the nearest other open sequence
            let others: Vec<TabId> = app.tabs.iter().filter(|t| t.kind == ViewKind::Sequence && t.id != active).map(|t| t.id).collect();
            match others.first().and_then(|id| with_workbench_of(app, *id, |w| w.model.doc.clone())) {
                None => Err("Open a second sequence to compare with: it becomes the reference.".into()),
                Some(reference) => exports::vcf(&reference, &doc).map(|t| (t, "vcf", vec![format!("Reference: {}.", reference.name)])),
            }
        }
    };
    match result {
        Err(e) => app.toast(e),
        Ok((text, ext, notes)) => match save_bytes(&doc.name, text.as_bytes(), ext) {
            Ok(Some(name)) => app.toast(format!("Saved {name}. {}", notes.join(" "))),
            Ok(None) => {}
            Err(e) => app.toast(format!("Could not save: {e}")),
        },
    }
}

/// Save bytes the person names a place for (a figure, a table, a picture): the host's Save window. Returns the file name.
pub fn save_bytes(name: &str, bytes: &[u8], ext: &str) -> Result<Option<String>, String> {
    let n = crate::native::current().ok_or("Saving needs the desktop app.")?;
    n.host.save_binary(Some(name), bytes, ext).map(|r| r.map(|(n, _)| n)).map_err(|e| e.message)
}

// ───────────────────────────────────────────────────────────── closing

pub fn close_tab(app: &mut AppCtx, id: TabId) -> bool {
    let Some(t) = app.tabs.iter().find(|t| t.id == id) else { return true };
    let (dirty, title, kind) = (t.dirty, t.title.clone(), t.kind);
    let file = unsaved::file_of(app, id);
    let draft = app.glue.x.tabs.get(&id).and_then(|x| x.draft.clone());
    let empty = kind == ViewKind::Sequence && file.is_none() && with_workbench_of(app, id, |w| w.model.doc.seq.is_empty() && w.model.doc.features.is_empty() && w.model.doc.primers.is_empty()).unwrap_or(false);
    // Unsaved edits are asked about once ("Close it anyway?"); saying yes lets them go, draft and recovery copy included.
    if dirty && !empty {
        if let Some(n) = native(app) {
            let b = MessageBox { kind: BoxKind::Warning, message: format!("\"{title}\" has changes that are not saved. Close it anyway?"), detail: "The changes will be discarded.".into(), buttons: vec!["Cancel".into(), "Close anyway".into()], default_id: 0, cancel_id: 0 };
            if n.dialogs.message_box(&b) != 1 { return false }
        }
    }
    if let Some(n) = native(app) {
        if dirty { if let Some(f) = &file { n.drafts.clear_recovery(f); } }       // closed on purpose: the edits are let go
        // a draft the person has just agreed to throw away goes too (an empty one had nothing in it)
        if let Some(d) = &draft { if empty || dirty { n.drafts.discard_draft(d); } }
    }
    app.glue.files.remove(&id);
    app.glue.x.tabs.remove(&id);
    app.close(id);
    true
}

// ───────────────────────────────────────────────────────────── commands

fn blank_doc(protein: bool) -> Doc {
    make_doc(DocParts { name: Some(if protein { "Untitled protein".into() } else { "Untitled".into() }), molecule: Some(if protein { "protein".into() } else { "DNA".into() }), seq: Some(String::new()), ..Default::default() })
}
/// `newSequence`: "Untitled", then "Untitled 2", "Untitled 3" ...; the name is the sequence's own, with underscores for spaces.
fn new_sequence(app: &mut AppCtx, protein: bool) {
    let stem = if protein { "Untitled protein" } else { "Untitled" };
    let used = app.tabs.iter().filter(|t| t.title == stem || t.title.starts_with(&format!("{stem} "))).count();
    let name = if used > 0 { format!("{stem} {}", used + 1) } else { stem.to_string() };
    let mut d = blank_doc(protein);
    d.name = name.replace(char::is_whitespace, "_");
    let id = app.open_doc(d);
    if let Some(t) = app.tabs.iter_mut().find(|t| t.id == id) { t.title = name; }
}

fn go_tab(app: &mut AppCtx, delta: i64) {
    let ids: Vec<TabId> = app.tabs_here().map(|t| t.id).collect();
    if ids.is_empty() { return }
    let at = app.active.and_then(|a| ids.iter().position(|&x| x == a)).unwrap_or(0) as i64;
    app.active = Some(ids[(at + delta).rem_euclid(ids.len() as i64) as usize]);
}

/// The sequences open on this bench, for the gel and the digest.
fn open_sequences(app: &AppCtx) -> Vec<(TabId, String, Doc)> {
    app.tabs.iter().filter_map(|t| t.view.as_ref().and_then(|v| v.doc()).map(|d| (t.id, t.title.clone(), d.clone()))).collect()
}

pub fn run(app: &mut AppCtx, cmd: Cmd) {
    use Cmd::*;
    match cmd {
        New => new_sequence(app, false),
        NewProtein => new_sequence(app, true),
        Open => open_dialog(app),
        OpenFolder => open_folder_dialog(app),
        OpenRecent(i) => { if let Some(n) = native(app) { if let Some(p) = n.host.recent().get(i).cloned() { open_paths(app, &[PathBuf::from(p)]); } } }
        ClearRecent => { if let Some(n) = native(app) { n.host.clear_recent(); } }
        Save => { if let Some(id) = app.active { save_tab(app, id, false); } }
        SaveAs => { if let Some(id) = app.active { save_tab(app, id, true); } }
        ExportFasta => export_fasta(app),
        Export(k) => export_as(app, k),
        CloseTab => { if crate::sidebar_sel::close_picked(app) {} else if let Some(id) = app.active { close_tab(app, id); } }
        Settings => app.glue.modal = Some(Modal::Settings(dialogs::SettingsState::new(app))),
        About => { let mut s = dialogs::SettingsState::new(app); s.fields.insert("goto_about", String::new()); app.glue.modal = Some(Modal::Settings(s)); }
        Quit => { app.glue.quitting = true; }
        // Cut, Copy and Paste go to whoever has the keyboard as events (see menu::inject); with no window context here they do nothing
        Cut | Copy | Paste | Minimize | Zoom | Fullscreen => {}
        Undo => { with_workbench(app, |w| w.undo()); }
        Redo => { with_workbench(app, |w| w.redo()); }
        InsertBases => { with_workbench(app, |w| w.requests.push(WbRequest::InsertBases)); }
        NewAnnotation => { with_workbench(app, |w| w.requests.push(WbRequest::NewAnnotation)); }
        NewPrimer => { with_workbench(app, |w| w.new_primer()); }
        CopyRc | CopyAa1 | CopyAa3 => { with_workbench(app, |w| w.copy_command(match cmd { CopyRc => 0, CopyAa1 => 1, _ => 2 })); }
        SelectAll => { with_workbench(app, |w| w.select_all()); }
        Find => { with_workbench(app, |w| w.find()); }
        DetectFeatures => { with_workbench(app, |w| w.detect_features()); }
        ToggleTopology => { with_workbench(app, |w| w.toggle_topology()); }
        DockTab(t) => { with_workbench(app, |w| w.show_tab(t)); }
        SetLayout(l) => { with_workbench(app, |w| w.set_layout(l)); }
        Blast => { with_workbench(app, |w| w.show_tab(Tab::Blast)); }
        Assay(mode) => {
            app.open_tool(ViewKind::Assay);
            let id = app.tabs.iter().find(|t| t.kind == ViewKind::Assay).map(|t| t.id);
            if let Some(id) = id { with_view::<crate::views::tools::assay::AssayView, _>(app, id, |v| v.set_mode(mode)); }
        }
        NewAlignment => app.open_tool(ViewKind::Align),
        NewBam => {
            let Some(n) = native(app) else { return };
            if let Some(p) = n.dialogs.open_dialog(&OpenDialog { title: Some("Open a BAM file".into()), directory: false, multi: false, filters: vec![FileFilter { name: "BAM files".into(), extensions: vec!["bam".into()] }] }) { if let Some(p) = p.into_iter().next() { open_bam(app, p); } }
        }
        NewSanger => app.open_tool(ViewKind::Sanger),
        NewGel => app.open_tool(ViewKind::Gel),
        NewGelImage => app.open_tool(ViewKind::GelImage),
        NewCells => app.open_tool(ViewKind::Cells),
        Cloning(preset) => {
            app.open_tool(ViewKind::Cloning);
            let id = app.tabs.iter().find(|t| t.kind == ViewKind::Cloning).map(|t| t.id);
            if let Some(id) = id { with_view::<crate::views::tools::cloning::CloningView, _>(app, id, |v| v.set_method(preset)); }
        }
        NextTab => go_tab(app, 1),
        PrevTab => go_tab(app, -1),
        GoTab(i) => { let ids: Vec<TabId> = app.tabs_here().map(|t| t.id).collect(); let k = if i == 8 { ids.len().saturating_sub(1) } else { i }; if let Some(&id) = ids.get(k) { app.active = Some(id); } }
        Palette => app.palette_open = !app.palette_open,
        ToggleSidebar => app.toggle_sidebar(),
        NewBench => app.new_bench(),
        Help => app.glue.modal = Some(Modal::Help { topic: 0, query: String::new() }),
        Shortcuts => app.glue.modal = Some(Modal::Shortcuts),
        SelfTest => app.glue.modal = Some(Modal::SelfTest(Default::default())),
        License => { if let Some(n) = native(app) { n.dialogs.open_external("https://github.com/E-Fourie/CloneBio/blob/main/LICENSE"); } }
        CheckUpdates => dialogs::check_updates(app, true),
        ExampleDigest => extras::open_example(app, "digest"),
        ExampleTransfer => extras::open_example(app, "transfer"),
        Ext(name) => extras::run(app, name),
    }
}

// ───────────────────────────────────────────────────────────── what the views ask for

enum Ask { CloneSites((Doc, Vec<String>), (Doc, Vec<String>)), Gel { doc_name: String, enzymes: Vec<String>, partial: bool, singles: bool, from: TabId }, Sizes(String, Vec<f64>), Doc(Doc), Structure(Doc), Cells(Outgoing), CloneFiles(TabId), Align(TabId, AlignRequest), Record(TabId, Value, bool) }

/// Answer what the open tabs queued: digests for the gel, products as tabs, file pickers and saves of the tools.
pub fn pump(app: &mut AppCtx) {
    let ids: Vec<TabId> = app.tabs.iter().map(|t| t.id).collect();
    let mut asks: Vec<Ask> = vec![];
    for id in ids {
        let Some(t) = app.tabs.iter_mut().find(|t| t.id == id) else { continue };
        let Some(v) = t.view.as_mut() else { continue };
        let Some(any) = v.as_any_mut() else { continue };
        if let Some(w) = any.downcast_mut::<WorkbenchView>() {
            let mut keep = vec![];
            for r in w.take_requests() {
                match r {
                    WbRequest::SendToGel { doc_name, enzymes, partial, singles } => asks.push(Ask::Gel { doc_name, enzymes, partial, singles, from: id }),
                    WbRequest::CloneFromSites { vector, insert } => asks.push(Ask::CloneSites(vector, insert)),
                    WbRequest::SendSizes { label, sizes } => asks.push(Ask::Sizes(label, sizes)),
                    WbRequest::OpenDoc(d) => asks.push(Ask::Doc(d)),
                    WbRequest::ShowStructure(d) => asks.push(Ask::Structure(d)),
                    WbRequest::RecordRun { run, quiet } => asks.push(Ask::Record(id, run, quiet)),
                    WbRequest::SaveFile { name, bytes, ext } => asks.push(Ask::Align(id, AlignRequest::Save { name, bytes, ext })),
                    other => keep.push(other),
                }
            }
            w.requests.extend(keep);
        } else if let Some(c) = any.downcast_mut::<CellCounterView>() {
            for o in c.take_outgoing() { asks.push(Ask::Cells(o)); }
        } else if let Some(c) = any.downcast_mut::<crate::views::tools::cloning::CloningView>() {
            if std::mem::take(&mut c.add_files_req) { asks.push(Ask::CloneFiles(id)); }
        } else if let Some(a) = any.downcast_mut::<AlignmentTab>() {
            for r in a.take_requests() { asks.push(Ask::Align(id, r)); }
        } else if let Some(a) = any.downcast_mut::<SangerTab>() {
            for r in a.take_requests() { asks.push(Ask::Align(id, r)); }
        } else if let Some(a) = any.downcast_mut::<TraceView>() {
            for r in std::mem::take(&mut a.requests) { asks.push(Ask::Align(id, r)); }
        }
    }
    for a in asks { answer(app, a); }
}

fn answer(app: &mut AppCtx, ask: Ask) {
    let Some(n) = native(app) else { return };
    match ask {
        Ask::Record(tab, run, quiet) => { runs::record(app, tab, run, quiet); }
        Ask::CloneSites(vector, insert) => {
            app.open_tool(ViewKind::Cloning);
            let id = app.tabs.iter().find(|t| t.kind == ViewKind::Cloning).map(|t| t.id);
            let all = crate::views::tools::cloning::tab_sources(app);
            if let Some(id) = id { with_view::<crate::views::tools::cloning::CloningView, _>(app, id, |v| { v.use_preset(&all, Some(vector), Some(insert)); v.run(&all, "assemble"); }); }
        }
        Ask::Doc(d) => { app.open_doc(d); }
        Ask::Structure(d) => { app.open(ViewKind::Structure, Some(d)); }
        Ask::Gel { doc_name, enzymes, partial, singles, from } => {
            app.open_tool(ViewKind::Gel);
            let gel = app.tabs.iter().find(|t| t.kind == ViewKind::Gel).map(|t| t.id);
            let seqs = open_sequences(app);
            let setup = crate::views::gel::model::DigestSetup { tab_id: from, enzymes, partial, src: None, label: doc_name };
            if let Some(g) = gel {
                let refs: Vec<_> = seqs.iter().filter(|s| s.2.molecule == "DNA").map(|s| crate::views::gel::model::SeqRef { tab_id: s.0, name: &s.1, doc: &s.2 }).collect();
                with_view::<GelView, _>(app, g, |v| v.add_digest(&setup, singles, &refs));
            }
        }
        Ask::Sizes(label, sizes) => {
            app.open_tool(ViewKind::Gel);
            let gel = app.tabs.iter().find(|t| t.kind == ViewKind::Gel).map(|t| t.id);
            let seqs = open_sequences(app);
            let ints: Vec<i64> = sizes.iter().map(|s| s.round() as i64).collect();
            if let Some(g) = gel {
                let refs: Vec<_> = seqs.iter().filter(|s| s.2.molecule == "DNA").map(|s| crate::views::gel::model::SeqRef { tab_id: s.0, name: &s.1, doc: &s.2 }).collect();
                with_view::<GelView, _>(app, g, |v| v.add_sizes(&ints, &label, &refs));
            }
        }
        Ask::Cells(o) => match o {
            Outgoing::OpenDialog => {
                let filt = vec![FileFilter { name: "Pictures".into(), extensions: ["tif", "tiff", "png", "jpg", "jpeg", "bmp", "webp", "gif"].iter().map(|s| s.to_string()).collect() }];
                if let Some(p) = n.dialogs.open_dialog(&OpenDialog { title: Some("Open pictures".into()), directory: false, multi: true, filters: filt }) {
                    if let Some(id) = app.active { with_view::<CellCounterView, _>(app, id, |v| v.m.load_paths(p)); }
                }
            }
            Outgoing::SaveImage { name, rgba } => {
                let png = crate::views::gel::png::encode_rgba(rgba.width as u32, rgba.height as u32, &rgba.data);
                match n.host.save_binary(Some(&name), &png, "png") { Ok(Some((f, _))) => app.toast(format!("Saved {f}.")), Ok(None) => {} Err(e) => app.toast(format!("Could not save: {}", e.message)) }
            }
            Outgoing::SaveCsv { name, bytes } => match n.host.save_binary(Some(&name), &bytes, "csv") { Ok(Some((f, _))) => app.toast(format!("Saved {f}.")), Ok(None) => {} Err(e) => app.toast(format!("Could not save: {}", e.message)) },
        },
        Ask::CloneFiles(tab) => {
            let Some(ps) = n.dialogs.open_dialog(&OpenDialog { title: Some("Add files".into()), directory: false, multi: true, filters: open_filters() }) else { return };
            let files: Vec<(String, Vec<u8>)> = ps.iter().filter_map(|p| { let o = n.host.read_path(p); o.bytes.map(|b| (o.name, b)) }).collect();
            let k = with_view::<crate::views::tools::cloning::CloningView, _>(app, tab, |v| v.add_files(&files)).unwrap_or(0);
            if k == 0 { app.toast("None of those files held a sequence."); }
        }
        Ask::Align(tab, r) => match r {
            AlignRequest::ImportFiles => {
                let Some(ps) = n.dialogs.open_dialog(&OpenDialog { title: Some("Add files".into()), directory: false, multi: true, filters: open_filters() }) else { return };
                let files: Vec<(String, Vec<u8>)> = ps.iter().filter_map(|p| { let o = n.host.read_path(p); o.bytes.map(|b| (o.name, b)) }).collect();
                let is_sanger = app.tabs.iter().find(|t| t.id == tab).is_some_and(|t| t.kind == ViewKind::Sanger);
                let is_trace = |f: &(String, Vec<u8>)| f.1.starts_with(b"ABIF");
                if is_sanger {
                    let (tr, other): (Vec<_>, Vec<_>) = files.into_iter().partition(is_trace);
                    with_view::<SangerTab, _>(app, tab, |v| v.m.add_trace_files(&tr));
                    let _ = other;
                } else {
                    let k = with_view::<AlignmentTab, _>(app, tab, |v| v.m.add_sequence_files(&files)).unwrap_or(0);
                    if k == 0 { app.toast("None of those files held a sequence."); }
                }
            }
            AlignRequest::ChooseBam => {
                if let Some(p) = n.dialogs.open_dialog(&OpenDialog { title: Some("Open a BAM file".into()), directory: false, multi: false, filters: vec![FileFilter { name: "BAM files".into(), extensions: vec!["bam".into()] }] }) { if let Some(p) = p.into_iter().next() { with_view::<AlignmentTab, _>(app, tab, |v| v.open_bam_path(p)); } }
            }
            AlignRequest::ChooseFastq => {
                if let Some(p) = n.dialogs.open_dialog(&OpenDialog { title: Some("Open a FASTQ file".into()), directory: false, multi: false, filters: vec![FileFilter { name: "FASTQ files".into(), extensions: vec!["fastq".into(), "fq".into(), "gz".into()] }] }) { if let Some(p) = p.into_iter().next() { with_view::<SangerTab, _>(app, tab, |v| v.fq.open_path(p)); } }
            }
            AlignRequest::Save { name, bytes, ext } => match n.host.save_binary(Some(&name), &bytes, &ext) { Ok(Some((f, _))) => app.toast(format!("Saved {f}.")), Ok(None) => {} Err(e) => app.toast(format!("Could not save: {}", e.message)) },
            AlignRequest::OpenDoc(d) => { app.open_doc(d); }
            AlignRequest::CompareWith { name, seq } => {
                // the Alignment tool opens (or comes forward) with the read in it, as the JS `openAlignment` does with the tab that was showing
                app.open_tool(ViewKind::Align);
                if let Some(id) = app.active { let f = format!(">{name}\n{seq}\n").into_bytes(); with_view::<AlignmentTab, _>(app, id, |v| { v.m.add_sequence_files(&[(format!("{name}.fa"), f)]); v.m.set_how(crate::views::align::alignment::Mode::Reads); }); }
            }
            AlignRequest::ShowOnReference { tab: t, reads } => { match with_workbench_of(app, t, |w| w.show_reads(&reads)) { Some(k) if k > 0 => { app.active = Some(t); if let Some(tb) = app.tabs.iter().find(|x| x.id == t) { app.active_bench = tb.bench; } } Some(_) => app.toast("None of those reads could be lined up with the sequence."), None => app.toast("That sequence is no longer open.") } }
        },
    }
}

// ───────────────────────────────────────────────────────────── start, each frame, and the arrangement kept between runs

fn hsl_text(c: eframe::egui::Color32) -> String {
    let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    let (h, s) = if d == 0.0 { (0.0, 0.0) } else {
        let s = d / (1.0 - (2.0 * l - 1.0).abs());
        let h = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        (h * 60.0, s)
    };
    format!("hsl({} {}% {}%)", h.round(), (s * 100.0).round(), (l * 100.0).round())
}
fn parse_hsl(s: &str) -> Option<eframe::egui::Color32> {
    let inner = s.trim().strip_prefix("hsl(")?.strip_suffix(')')?;
    let n: Vec<f32> = inner.split([' ', ',', '%']).filter(|x| !x.is_empty()).filter_map(|x| x.parse().ok()).collect();
    if n.len() < 3 { return None }
    Some(crate::state::hsl(n[0], n[1], n[2]))
}

/// Start up: load the saved arrangement and settings, bring back the benches and tabs, open what the command line names.
pub fn init(app: &mut AppCtx, native: Arc<Native>, argv: &[String]) {
    app.glue.native = Some(native.clone());
    crate::native::set_current(Some(native.clone()));
    let (device, settings, problems) = native.load_state();
    // benches
    let spaces = device["spaces"].as_array().cloned().unwrap_or_default();
    if !spaces.is_empty() {
        app.benches.clear();
        for (i, z) in spaces.iter().enumerate() {
            let id = i as u64 + 1;
            let key = z["id"].as_str().unwrap_or("").to_string();
            let color = z["color"].as_str().and_then(parse_hsl).unwrap_or_else(crate::state::default_bench_color);
            app.benches.push(crate::state::Bench { id, name: z["name"].as_str().unwrap_or("Bench").to_string(), color });
            app.glue.bench_keys.insert(id, key);
            let folders: Vec<(String, PathBuf)> = z["folders"].as_array().map(|a| a.iter().filter_map(|f| Some((f["rootId"].as_str()?.to_string(), PathBuf::from(f["path"].as_str()?)))).collect()).unwrap_or_default();
            for (rid, p) in &folders { if native.roots.folder(rid).is_none() && p.is_dir() { native.roots.add_folder(p); } }
            app.glue.bench_folders.insert(id, folders);
        }
        let active = device["activeSpace"].as_str().and_then(|k| app.glue.bench_keys.iter().find(|(_, v)| v.as_str() == k).map(|(i, _)| *i));
        app.active_bench = active.unwrap_or(1);
    }
    app.glue.device = device.clone();
    app.glue.settings = settings;
    apply_settings(app);
    for p in problems { app.toast(p); }
    // tabs: saved files are read again from where they are; unsaved work comes back unsaved
    unsaved::load_pins(app, &device);
    let active_idx = unsaved::restore(app, &device);
    let first = app.tabs_here().next().map(|t| t.id);
    app.active = active_idx.filter(|id| app.tabs.iter().any(|t| t.id == *id && t.bench == app.active_bench)).or(first);
    // the command line
    let paths = native.host.paths_from_argv(argv);
    if !paths.is_empty() { open_paths(app, &paths); }
    app.glue.last_device = serde_json::to_string(&device_value(app)).unwrap_or_default();
    app.glue.last_settings = serde_json::to_string(&app.glue.settings).unwrap_or_default();
    unsaved::resolve_pins(app);
    unsaved::say_start_notes(app);
    extras::install_panic_hook(app);
    extras::crash_notice(app);
    app.glue.started = true;
    // the daily look for a newer version
    let on = app.glue.settings["settings"]["checkUpdates"].as_bool().unwrap_or(true);
    let last = app.glue.settings["settings"]["lastUpdateCheck"].as_i64();
    if on && clonebio_net::updates::check_due(last, native.platform.now_ms() as i64) { dialogs::check_updates(app, false); }
}

/// What the settings say, applied: the theme, the Tm conditions, the NCBI e-mail.
pub fn apply_settings(app: &mut AppCtx) {
    let s = &app.glue.settings;
    app.theme_mode = match s["ui"]["theme"].as_str() { Some("light") => ThemeMode::Light, Some("dark") => ThemeMode::Dark, _ => ThemeMode::System };
    let stored = s["pcrConditions"].clone();
    let c = clonebio_core::thermo::load_conditions(if stored.as_object().is_none_or(|o| o.is_empty()) { None } else { Some(&stored) });
    app.tm_conditions = serde_json::to_value(c).unwrap_or_default();
    app.ncbi_email = s["settings"]["blastEmail"].as_str().or(s["settings"]["ncbiEmail"].as_str()).unwrap_or("").to_string();
}

/// The arrangement as `device-state.json` holds it.
pub fn device_value(app: &mut AppCtx) -> Value {
    let mut d = app.glue.device.clone();
    let native = app.glue.native.clone();
    let key_of = |app: &mut AppCtx, id: u64| -> String {
        if let Some(k) = app.glue.bench_keys.get(&id) { return k.clone(); }
        let k = native.as_ref().map(|n| n.platform.mint_id()).unwrap_or_else(|| format!("b{id}"));
        app.glue.bench_keys.insert(id, k.clone());
        k
    };
    let benches = app.benches.clone();
    let mut spaces = vec![];
    for b in &benches {
        let key = key_of(app, b.id);
        let folders: Vec<Value> = app.glue.bench_folders.get(&b.id).map(|f| f.iter().map(|(r, p)| json!({ "rootId": r, "path": p.to_string_lossy() })).collect()).unwrap_or_default();
        spaces.push(json!({ "id": key, "name": b.name, "color": hsl_text(b.color), "folders": folders }));
    }
    let active = key_of(app, app.active_bench);
    let (tabs, kept) = unsaved::tab_records(app);
    let pins = unsaved::pins_value(app);
    d["spaces"] = Value::Array(spaces);
    d["activeSpace"] = json!(active);
    d["tabs"] = Value::Array(tabs);
    d["activeTab"] = json!(app.active.and_then(|a| kept.iter().position(|&k| k == a)).map(|i| i as i64).unwrap_or(-1));
    d["pins"] = pins;
    d
}

/// Write the arrangement and the settings when they changed (at most twice a second).
pub fn persist(app: &mut AppCtx, now: f64, force: bool) {
    if !app.glue.started || (!force && now - app.glue.last_save < 0.5) { return }
    app.glue.last_save = now;
    let Some(n) = native(app) else { return };
    let d = device_value(app);
    let ds = serde_json::to_string(&d).unwrap_or_default();
    if ds != app.glue.last_device && n.save_device(d.clone()).is_ok() { app.glue.last_device = ds; app.glue.device = d; }
    let ss = serde_json::to_string(&app.glue.settings).unwrap_or_default();
    if ss != app.glue.last_settings && n.save_settings(app.glue.settings.clone()).is_ok() { app.glue.last_settings = ss; }
}

/// Carry out the commands the keyboard, the menus and the buttons queued, and answer the views' requests.
fn drain(ctx: &eframe::egui::Context, app: &mut AppCtx) {
    let acts = std::mem::take(&mut app.glue.acts);
    if !acts.is_empty() { ctxmenus::run(app, acts); }
    let cmds = std::mem::take(&mut app.glue.queue);
    let any = !cmds.is_empty();
    for c in cmds {
        if matches!(c, Cmd::CloseTab) && app.active.is_none() { ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close); continue; }
        if !menu::inject(ctx, &c, menu::system_clipboard) { run(app, c); }
    }
    pump(app);
    if any { ctx.request_repaint(); }
}

/// After the shell has drawn: a button clicked in this frame queued its command during the drawing, so run it now instead of waiting
/// for whatever next makes the window draw (nothing does when the mouse rests, apart from the half-second timer).
pub fn late(ctx: &eframe::egui::Context, app: &mut AppCtx) { drain(ctx, app); }

/// `CLONEBIO_OPEN=open|open-folder|save-as` raises that system panel a moment after the window is up, so the panels can be looked at
/// without typing. The wait is the point: the first frames still run inside `applicationDidFinishLaunching`, and a modal panel asked for
/// there is answered at once with "abort" instead of being shown.
fn startup_cmd(app: &mut AppCtx, now: f64) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Ordering::Relaxed) || now < 1.0 { return }
    DONE.store(true, Ordering::Relaxed);
    match std::env::var("CLONEBIO_OPEN").as_deref() {
        Ok("open") => app.glue.queue.push(Cmd::Open),
        Ok("open-folder") => app.glue.queue.push(Cmd::OpenFolder),
        Ok("save-as") => app.glue.queue.push(Cmd::SaveAs),
        _ => {}
    }
}

/// Everything that happens once a frame outside the views: dropped files, shortcuts, queued commands, the modal windows, saving the state.
pub fn frame(ctx: &eframe::egui::Context, app: &mut AppCtx) {
    let now = ctx.input(|i| i.time);
    startup_cmd(app, now);
    // files dropped on the window
    let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
    // the alignment, cell counter, gel image and cloning tabs take a drop on them for themselves; anywhere else it opens as a new tab
    let claimed = app.active.and_then(|id| app.tabs.iter().find(|t| t.id == id)).is_some_and(|t| matches!(t.kind, ViewKind::Align | ViewKind::Cells | ViewKind::GelImage | ViewKind::Cloning));
    if !dropped.is_empty() && !claimed { open_paths(app, &dropped); }
    menu::keys(ctx, app);
    #[cfg(target_os = "macos")]
    {
        app.glue.queue.extend(crate::macmenu::take());
        let opened = crate::macmenu::take_opened();
        if !opened.is_empty() { open_paths(app, &opened); }
        let f = menu::facts(app);
        let recent: Vec<String> = app.glue.native.as_ref().map(|n| n.host.recent().into_iter().filter(|p| Path::new(p).exists()).collect()).unwrap_or_default();
        crate::macmenu::sync(f, crate::views::workbench::typing_in_a_box(ctx), &recent);
    }
    drain(ctx, app);
    // unsaved work is kept as files a moment after each change
    unsaved::tick(app, now);
    disk::tick(app, now, ctx.input(|i| i.focused));
    update::tick(app);
    // closing the window (or Quit) asks once about existing files with unsaved edits; the rest is kept as drafts for the next start
    let close_asked = ctx.input(|i| i.viewport().close_requested());
    // on a Mac the red close button only hides the app (as the Electron app did): the app stays in the Dock and Cmd+Q quits
    #[cfg(target_os = "macos")]
    let hide_only = close_asked && !app.glue.quitting && !app.glue.exiting;
    #[cfg(not(target_os = "macos"))]
    let hide_only = false;
    if hide_only {
        persist(app, now, true);
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::CancelClose);
        #[cfg(target_os = "macos")]
        crate::macmenu::hide_app();
    } else if close_asked && app.glue.exiting {
        // the Close sent by Quit comes back as a close request; let it through
    } else if close_asked || app.glue.quitting {
        let quit = app.glue.quitting;
        app.glue.quitting = false;
        if unsaved::quit_question(app) { persist(app, now, true); if quit { app.glue.exiting = true; ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close); } }
        else if close_asked { ctx.send_viewport_cmd(eframe::egui::ViewportCommand::CancelClose); }
    }
    dialogs::show(ctx, app);
    persist(app, now, false);
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
}
