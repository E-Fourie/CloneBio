//! The File and Help menu items that were missing: notes and attachments (`sidecarAct`, `sidecar:*` of `main.js`), the sidecar report, sync
//! conflicts, crash reports, saving the open sequences as one GFF3, the Show or Hide switches. Each is a `Cmd::Ext(name)`.
use super::{base_name, ext_of, native, unsaved, with_workbench, with_workbench_of, Cmd, Modal};
use crate::{state::{AppCtx, TabId}, theme::pal, widgets::{self, Btn, Dialog, TextInput}};
use clonebio_core::formats;
use clonebio_host::{dialogs::{BoxKind, MessageBox, OpenDialog}, fsutil, sidecar::Loc};
use eframe::egui::{self, Context};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const CARRIES: [&str; 9] = ["gb", "gbk", "gbff", "genbank", "gp", "embl", "ddbj", "gff3", "gff"];
const WEAK_NOTE: &str = "This file has no identifier, so what you attach is tied to its contents: it follows the file if it is moved, but not if it is edited. Save as GenBank to keep it for good.";

fn boxed(app: &AppCtx, kind: BoxKind, message: &str, detail: &str, buttons: &[&str]) -> usize {
    let Some(n) = native(app) else { return 0 };
    n.dialogs.message_box(&MessageBox { kind, message: message.into(), detail: detail.into(), buttons: buttons.iter().map(|s| s.to_string()).collect(), default_id: 0, cancel_id: 0 })
}
fn ask(app: &AppCtx, message: &str, detail: &str, buttons: &[&str]) -> usize {
    let Some(n) = native(app) else { return 0 };
    n.dialogs.message_box(&MessageBox::ask(BoxKind::Question, message, detail, buttons))
}

/// What `sidecarFor` hands back: where the hidden folder is, who the records belong to, and the file's facts.
pub struct Target { pub loc: Loc, pub owner: Value, pub who: Value, pub sha: String, pub weak: bool, pub name: String, pub rel: String }

/// `sidecarFor` plus the id step of `sidecarAct`: `None` when it was cancelled or could not be done (the person was told).
pub fn target(app: &mut AppCtx, tab: TabId) -> Option<Target> {
    let n = native(app)?;
    let Some(file) = app.glue.files.get(&tab).and_then(|f| f.path.clone()) else { app.toast("Save this sequence to a file first, then you can add notes and files to it."); return None };
    if !n.host.granted(&file) { app.toast("Save this sequence to a file first."); return None }
    let name = base_name(&file);
    let mut loc = n.sidecar.locate(&file);
    if loc.is_none() {
        if ask(app, &format!("\"{name}\" is not in a folder CloneBio shows."), "Notes and attachments are kept in a hidden folder beside your files. Add the folder that holds this file?", &["Cancel", "Add the folder"]) != 1 { return None }
        n.roots.add_folder(&fsutil::dirname(&fsutil::resolve(&file)));
        loc = n.sidecar.locate(&file);
        if loc.is_none() { app.toast("That folder could not be added."); return None }
    }
    let weak = !CARRIES.contains(&ext_of(&file.to_string_lossy()).as_str());
    let mut id = app.glue.x.tab(tab).seq_id.clone().map(|s| s.to_lowercase());
    if !weak && id.is_none() {
        if ask(app, "To attach this, CloneBio needs to add an identifier to the file.", &format!("A small line is added to \"{name}\" so notes and attachments stay with this sequence, even if the file is moved or renamed. Save now?"), &["Cancel", "Save now"]) != 1 { return None }
        app.active = Some(tab);
        super::saveid::save(app, tab, false);
        id = app.glue.x.tab(tab).seq_id.clone().map(|s| s.to_lowercase());
        id.as_ref()?;
    }
    let file = app.glue.files.get(&tab).and_then(|f| f.path.clone()).unwrap_or(file);
    let loc = n.sidecar.locate(&file)?;
    let Ok(bytes) = std::fs::read(&file) else { app.toast("The file could not be read."); return None };
    let sha = n.sidecar.hash_bytes(&bytes);
    if weak { id = None; }
    let loc = match n.sidecar.ensure(loc, None) {
        Ok(l) => l,
        Err(e) => { boxed(app, BoxKind::Warning, "Notes and attachments cannot be kept here.", &format!("{e} The file has not been changed. You can save a copy somewhere else."), &["OK"]); return None }
    };
    let (owner, who, _) = n.sidecar.owner_for(&loc, &file, id.as_deref(), &sha);
    let real = fsutil::real(&fsutil::resolve(&file));
    let root = fsutil::real(&loc.root_path);
    let rel = real.strip_prefix(&root).map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/")).unwrap_or_default();
    Some(Target { loc, owner, who, sha, weak, name, rel })
}

fn touch(app: &AppCtx, t: &Target) {
    if let (Some(n), Some(_)) = (native(app), t.who["id"].as_str()) { let _ = n.sidecar.touch_anchor(&t.loc.dir, &t.who, &json!({ "lastRelPath": t.rel, "lastSha256": t.sha })); }
}

/// "Attach File to Sequence…"
pub fn attach(app: &mut AppCtx) {
    let Some(tab) = app.active else { app.toast("Open a sequence first."); return };
    let Some(n) = native(app) else { return };
    let Some(t) = target(app, tab) else { return };
    let Some(picked) = n.dialogs.open_dialog(&OpenDialog { title: Some(format!("Attach a file to {}", t.name)), ..Default::default() }).and_then(|v| v.into_iter().next()) else { return };
    match n.sidecar.add_attachment(&t.loc.dir, &t.owner, &picked, "") {
        Ok(rec) => { touch(app, &t); let name = rec["fileName"].as_str().unwrap_or("the file").to_string(); app.toast(format!("Attached {name}.{}", if t.weak { format!(" {WEAK_NOTE}") } else { String::new() })); }
        Err(e) => app.toast(e.to_string()),
    }
}

/// The text a note was typed into, then kept.
pub fn add_note(app: &mut AppCtx, tab: TabId, text: &str) -> bool {
    if text.trim().is_empty() { app.toast("A note needs some text."); return false }
    let Some(n) = native(app) else { return false };
    let Some(t) = target(app, tab) else { return false };
    match n.sidecar.add_note(&t.loc.dir, &t.owner, "", text) {
        Ok(_) => { touch(app, &t); app.toast(format!("Note added.{}", if t.weak { format!(" {WEAK_NOTE}") } else { String::new() })); true }
        Err(e) => { app.toast(e.to_string()); false }
    }
}

/// The notes and attachments of the sequence, newest first, as `(kind, label)`.
pub fn items_of(app: &mut AppCtx, tab: TabId) -> Vec<(String, String)> {
    let Some(n) = native(app) else { return vec![] };
    let Some(file) = app.glue.files.get(&tab).and_then(|f| f.path.clone()) else { return vec![] };
    let Some(loc) = n.sidecar.locate(&file) else { return vec![] };
    if !loc.exists { return vec![] }
    let id = app.glue.x.tab(tab).seq_id.clone().map(|s| s.to_lowercase());
    let who = match (id, std::fs::read(&file)) { (Some(i), _) => json!({ "id": i, "sha256": null }), (None, Ok(b)) => json!({ "id": null, "sha256": n.sidecar.hash_bytes(&b) }), _ => return vec![] };
    let (items, _, _) = n.sidecar.for_owner(&loc.dir, &who);
    items.iter().map(|r| (r["kind"].as_str().unwrap_or("").to_string(), r["label"].as_str().or(r["fileName"].as_str()).unwrap_or("").to_string())).collect()
}

/// "Add Note to Sequence…"
pub fn open_note(app: &mut AppCtx) {
    let Some(tab) = app.active.filter(|id| with_workbench_of(app, *id, |_| ()).is_some()) else { app.toast("Open a sequence first."); return };
    if app.glue.files.get(&tab).and_then(|f| f.path.as_ref()).is_none() { app.toast("Save this sequence to a file first, then you can add notes and files to it."); return }
    let items = items_of(app, tab);
    app.glue.modal = Some(Modal::Note { tab, text: String::new(), items });
}

pub fn note_dialog(ctx: &Context, app: &mut AppCtx, tab: TabId, text: &mut String, items: &mut Vec<(String, String)>) -> bool {
    let p = pal(ctx);
    let mut open = true;
    let (mut ok, mut cancel) = (false, false);
    Dialog::new("dlg-note", "Add a note").width(420.0).show(ctx, &mut open, |ui| {
        ui.label(egui::RichText::new("Notes and attachments are kept in a hidden .clonebio folder beside the file. They never change the sequence file.").color(p.muted));
        ui.add_space(6.0);
        TextInput::new(text).width(ui.available_width()).hint("A note about this sequence").show(ui);
        if !items.is_empty() {
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Already kept for this sequence").strong());
            for (k, l) in items.iter().take(12) { ui.label(egui::RichText::new(format!("{}  {l}", if k == "attachment" { "File" } else if k == "run" { "Run" } else { "Note" })).color(p.muted)); }
        }
        widgets::dialog_buttons(ui, |ui| { if Btn::new("Add note").primary().show(ui).clicked() { ok = true; } if Btn::new("Cancel").show(ui).clicked() { cancel = true; } });
    });
    if ok { return !add_note(app, tab, &text.clone()) }
    !(cancel || !open)
}

/// "Sidecar Report…"
pub fn report(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let file = app.active.and_then(|id| app.glue.files.get(&id).and_then(|f| f.path.clone())).filter(|p| n.host.granted(p));
    let dirs = || -> Vec<PathBuf> { n.roots.folders().into_iter().map(|f| f.path.join(".clonebio")).filter(|d| d.is_dir()).collect() };
    let mut loc = file.as_ref().and_then(|f| n.sidecar.locate(f)).filter(|l| l.exists);
    if loc.is_none() { loc = dirs().into_iter().next().map(|d| { let root = fsutil::dirname(&d); Loc { root_path: root.clone(), dir: d, exists: true, granted_root: root } }); }
    let Some(loc) = loc else { boxed(app, BoxKind::Info, "There is no hidden folder yet.", "CloneBio makes a hidden .clonebio folder beside your sequences the first time you attach a file or add a note. Looking at a folder never makes one.", &["OK"]); return };
    for r in n.roots.folders() { n.folders.open(&r.root_id); n.folders.index_ready(&r.root_id); }
    let root_path = loc.root_path.clone();
    let sc = &n.sidecar;
    let live = |owner: &Value| -> bool {
        if let Some(id) = owner["id"].as_str().filter(|s| !s.is_empty()) { return !n.folders.entries_with_id(id).is_empty() }
        let rel = owner["path"].as_str().unwrap_or("");
        let mut p = root_path.clone(); for part in rel.split('/') { p.push(part); }
        std::fs::read(&p).map(|b| Some(sc.hash_bytes(&b)) == owner["sha256"].as_str().map(str::to_string)).unwrap_or(false)
    };
    let (rep, dir) = n.sidecar.report(&loc, Some(&live));
    let mut buttons = vec!["OK", "Show the folder"];
    if !rep.orphans.is_empty() { buttons.push("Remove items whose sequence is gone…"); }
    let title = fsutil::basename(&loc.root_path);
    let i = boxed(app, BoxKind::Info, &format!("What is in the hidden folder for \"{}\"", if title.is_empty() { loc.root_path.to_string_lossy().to_string() } else { title }), &format!("{}\n\nNothing here is changed by looking. Your sequence files are never part of it.", rep.lines.join("\n")), &buttons);
    if i == 1 { n.dialogs.show_item_in_folder(&dir); }
    if i == 2 {
        let k = rep.orphans.len();
        let list: Vec<String> = rep.orphans.iter().take(8).map(|o| format!("{}: {}", o["file"].as_str().unwrap_or(""), o["why"].as_str().unwrap_or(""))).collect();
        let more = if k > 8 { format!("\n… and {} more", k - 8) } else { String::new() };
        let ok = boxed(app, BoxKind::Warning, &format!("Remove {k} {} whose sequence is gone?", if k == 1 { "item" } else { "items" }), &format!("{}{more}\n\nThey are moved to the trash first.", list.join("\n")), &["Cancel", "Move to the trash"]);
        if ok == 1 {
            let d = n.dialogs.clone();
            let trash = move |p: &Path| d.trash_item(p).map_err(std::io::Error::other);
            let removed = n.sidecar.remove_orphans(&dir, &rep.orphans, Some(&trash));
            app.toast(format!("Moved {removed} {} to the trash.", if removed == 1 { "item" } else { "items" }));
        }
    }
}

/// "Resolve Sync Conflict…"
pub fn resolve_conflict(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let file = app.active.and_then(|id| app.glue.files.get(&id).and_then(|f| f.path.clone())).filter(|p| n.host.granted(p));
    let mut pair: Option<(PathBuf, PathBuf)> = None;
    let mut more = 0usize;
    if let Some(f) = &file {
        let s = n.conflicts.siblings(f);
        if let Some(o) = s.original { pair = Some((o.path, f.clone())); }
        else if let Some(c) = s.copies.first() { pair = Some((f.clone(), c.path.clone())); more = s.copies.len() - 1; }
    }
    if pair.is_none() {
        let mut all = vec![];
        for r in n.roots.folders() {
            n.folders.open(&r.root_id); n.folders.index_ready(&r.root_id);
            for c in n.folders.conflicts(&r.root_id) {
                let (Some(rel), orig) = (c["rel"].as_str(), c["original"].as_str()) else { continue };
                if let (Some(abs), Some(o)) = (n.folders.resolve(&r.root_id, rel), orig.and_then(|o| n.folders.resolve(&r.root_id, o))) { all.push((o, abs)); }
            }
        }
        more = all.len().saturating_sub(1);
        pair = all.into_iter().next();
    }
    let Some((orig, copy)) = pair else {
        boxed(app, BoxKind::Info, "No sync conflict copies were found.", &match &file { Some(f) => format!("There is no file beside \"{}\" that looks like a copy left by a sync tool.", base_name(f)), None => "None of your folders holds a file that looks like a copy left by a sync tool.".into() }, &["OK"]);
        return;
    };
    let d = n.conflicts.describe(&orig, &copy);
    let (Some(a), Some(b)) = (&d.a, &d.b) else { boxed(app, BoxKind::Warning, "One of the two files is no longer there.", "", &["OK"]); return };
    let size = |s: f64| if s < 1024.0 { format!("{s} bytes") } else if s < 1048576.0 { format!("{} KB", (s / 1024.0).round()) } else { format!("{:.1} MB", s / 1048576.0) };
    let when = |ms: f64| chrono_like(ms);
    let mut lines = vec![format!("Original: {} ({}, changed {})", a.name, size(a.size), when(a.mtime_ms)), format!("Copy: {} ({}, changed {})", b.name, size(b.size), when(b.mtime_ms)), String::new()];
    lines.extend(d.lines.iter().cloned());
    lines.push(String::new());
    lines.push("Nothing is changed until you choose. Whatever is replaced or removed goes to a backup or the trash first.".into());
    if more > 0 { lines.push(format!("({more} more {} to look at after this one.)", if more == 1 { "copy" } else { "copies" })); }
    let i = ask(app, &format!("\"{}\" has a sync conflict copy.", base_name(&orig)), lines.join("\n").trim(), &["Cancel", "Open both", "Keep the original, trash the copy", "Use the copy, back up the original"]);
    let r: Result<(), String> = match i {
        1 => { super::open_paths(app, &[orig.clone(), copy.clone()]); Ok(()) }
        2 => n.conflicts.keep_original(&copy).map(|_| ()).map_err(|e| e.to_string()),
        3 => n.conflicts.use_copy(&orig, &copy).map(|_| ()).map_err(|e| e.to_string()),
        _ => Ok(()),
    };
    if let Err(e) = r { boxed(app, BoxKind::Warning, "Nothing was changed.", &e, &["OK"]); }
}

/// A moment as `YYYY-MM-DD HH:MM` (UTC), for the conflict question; no calendar library is carried for it.
fn chrono_like(ms: f64) -> String {
    let secs = (ms / 1000.0).floor() as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, rem % 3600 / 60)
}

/// "Crash Reports…"
pub fn crash_reports(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let list = n.crash.list();
    if list.is_empty() {
        boxed(app, BoxKind::Info, "There are no crash reports.", &format!("If CloneBio ever runs into a problem, it writes a short readable report in its own folder on this computer. Nothing is ever sent anywhere. Reports would be kept in:\n{}", n.crash.folder().display()), &["OK"]);
        return;
    }
    let m = if list.len() == 1 { "There is 1 crash report.".to_string() } else { format!("There are {} crash reports.", list.len()) };
    let r = boxed(app, BoxKind::Info, &m, "They are plain text files written on this computer. They hold no sequences and have not been sent anywhere. If you want help, you can attach one to a message yourself; read it first.", &["OK", "Show the newest in its folder"]);
    if r == 1 { n.dialogs.show_item_in_folder(&list[0].file); }
    n.crash.mark_seen(&list[0].name);
}

/// A report from a run that ended badly is mentioned once, and only mentioned.
pub fn crash_notice(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let Some(u) = n.crash.unseen() else { return };
    n.crash.mark_seen(&u.name);
    if boxed(app, BoxKind::Info, "CloneBio ran into a problem last time.", "A short report was written on this computer. It holds no sequences and has not been sent anywhere. You can read it, or attach it to a message if you want help.", &["OK", "Show the report"]) == 1 { n.dialogs.show_item_in_folder(&u.file); }
}

/// A panic is written as a report (the message and the place, never a sequence), then the usual hook runs.
pub fn install_panic_hook(app: &AppCtx) {
    let Some(n) = native(app) else { return };
    let crash = n.crash.clone();
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let msg = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into());
        crash.on_uncaught(&msg, &place);
        prev(info);
    }));
}

/// "Save Open Sequences as One GFF3 File…"
pub fn save_all_gff3(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let ids: Vec<TabId> = app.tabs_here().map(|t| t.id).collect();
    let mut docs = vec![]; let mut skipped = 0usize;
    for id in ids {
        if let Some(d) = with_workbench_of(app, id, |w| w.model.doc.clone()) { if d.molecule == "protein" { skipped += 1 } else { docs.push(d) } }
    }
    if docs.is_empty() { app.toast(if skipped > 0 { "GFF3 describes nucleotide sequences, so the open proteins cannot be saved in it." } else { "Open a sequence first." }); return }
    let mut opts = formats::WriteOpts::default();
    let text = match formats::write_gff3_records(&docs, &mut opts) { Ok(t) => t, Err(e) => { app.toast(format!("Could not write GFF3: {e}")); return } };
    let name = if docs.len() == 1 { docs[0].name.clone() } else { "sequences".into() };
    let mut texts = std::collections::BTreeMap::new();
    texts.insert("gff3".to_string(), text.clone());
    let req = clonebio_host::app::SaveReq { suggested_name: Some(name), text: Some(text), texts: Some(texts), format: Some("gff3".into()), ask_where: true, ..Default::default() };
    match n.host.save(&req) {
        Ok(Some(saved)) => {
            let kept: Vec<String> = opts.warnings.iter().flatten().map(|w| w.message.clone()).filter(|m| !m.is_empty()).collect();
            let c = docs.len();
            app.toast(format!("Saved {} with {c} {}{}{}", saved.name, if c == 1 { "sequence" } else { "sequences" }, if skipped > 0 { format!(" ({skipped} {} left out)", if skipped == 1 { "protein" } else { "proteins" }) } else { String::new() },
                if kept.is_empty() { String::new() } else { format!(". {} {} could not be written exactly: {}", kept.len(), if kept.len() == 1 { "thing" } else { "things" }, kept[0]) }));
        }
        Ok(None) => {}
        Err(e) => app.toast(format!("Could not save: {e}")),
    }
}

/// The Show or Hide switches of the View menu.
pub fn toggle(app: &mut AppCtx, what: &str) {
    with_workbench(app, |w| match what {
        "enzymes" => w.model.show_enzymes = !w.model.show_enzymes,
        "alts" => w.model.show_alts = !w.model.show_alts,
        "annotations" => w.display.annotations = !w.display.annotations,
        "primers" => w.display.primers = !w.display.primers,
        "aa" => w.display.translations = !w.display.translations,
        _ => {}
    });
}

/// Zoom the plasmid map, as the Zoom slider under Display does (1 fits the window, up to 3, in quarters); `None` puts it back to 1.
/// Nothing else zooms: the window itself keeps its size (`Options::zoom_with_keyboard` is off, in `App::new`).
pub fn zoom_map(app: &mut AppCtx, by: Option<f32>) {
    with_workbench(app, |w| {
        if !w.model.is_dna() || w.layout == 2 { return }            // the slider is only offered while a map is shown
        let z = match by { Some(d) => (w.display.zoom + d).clamp(1.0, 3.0), None => 1.0 };
        w.display.zoom = (z * 4.0).round() / 4.0;
    });
}

/// Cmd/Ctrl with `+`, `-` or `0`. egui would otherwise scale the whole window with these.
pub fn zoom_keys(ctx: &Context, app: &mut AppCtx) {
    use egui::{Key, Modifiers};
    let m = Modifiers::COMMAND;
    if ctx.input_mut(|i| i.consume_key(m, Key::Num0)) { zoom_map(app, None); return }
    if ctx.input_mut(|i| i.consume_key(m, Key::Plus) || i.consume_key(m, Key::Equals)) { zoom_map(app, Some(0.25)); }
    if ctx.input_mut(|i| i.consume_key(m, Key::Minus)) { zoom_map(app, Some(-0.25)); }
}

/// The onboarding documents carry whole numbers as floats (`1.0`); the file formats' documents want integers.
fn whole_numbers(v: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::Number(n) => match n.as_f64() { Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 9e15 => Value::from(f as i64), _ => Value::Number(n) },
        Value::Array(a) => Value::Array(a.into_iter().map(whole_numbers).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, x)| (k, whole_numbers(x))).collect()),
        o => o,
    }
}

/// `openExample`: a bench of its own with the example's sequences, and the guide at "examples".
pub fn open_example(app: &mut AppCtx, which: &str) {
    let Some(b) = clonebio_core::onboarding::benches().into_iter().find(|b| b.id == which) else { return };
    app.new_bench();
    if let Some(bench) = app.benches.last_mut() { bench.name = b.name.chars().take(28).collect(); }
    for (k, it) in b.items.iter().enumerate() {
        if k != 0 && which != "transfer" { continue }
        let Ok(mut d) = serde_json::from_value::<formats::Doc>(whole_numbers(it.doc.clone())) else { continue };
        if d.name.is_empty() { d.name = it.name.clone(); }
        app.open_doc(d);
    }
    app.glue.modal = Some(Modal::Help { topic: crate::help_data::TOPICS.iter().position(|t| t.0 == "examples").unwrap_or(0), query: String::new() });
}

/// File > Record Digest as a Run (`recordDigest`): the enzymes chosen in the Digest tab and the fragments they make, kept with the sequence.
pub fn record_digest(app: &mut AppCtx) {
    let Some(id) = app.active else { return app.toast("Open a DNA sequence and choose enzymes in its Digest tab first.") };
    let got = with_workbench(app, |w| if w.model.is_dna() { Some((w.digest_setup(), w.model.digest_result())) } else { None }).flatten();
    let Some(((enzymes, partial), r)) = got else { return app.toast("Open a DNA sequence and choose enzymes in its Digest tab first.") };
    if enzymes.is_empty() { return app.toast("Choose some enzymes in the Digest tab first.") }
    let run = json!({ "tool": "digest", "params": { "enzymes": enzymes, "partial": partial }, "result": { "fragments": r.fragments.iter().map(|f| f.length).collect::<Vec<_>>(), "cuts": r.cuts.len() } });
    super::runs::record(app, id, run, false);
}

/// One name of a `Cmd::Ext`.
pub fn run(app: &mut AppCtx, name: &str) {
    match name {
        "attach-file" => attach(app),
        "add-note" => open_note(app),
        "sidecar-report" => report(app),
        "resolve-conflict" => resolve_conflict(app),
        "crash-reports" => crash_reports(app),
        "save-all-gff3" => save_all_gff3(app),
        "record-run" => record_digest(app),
        "save-map-png" => { with_workbench(app, |w| w.export_figure(true, "png")); }
        "export-map-svg" => { with_workbench(app, |w| w.export_figure(true, "svg")); }
        "export-map-pdf" => { with_workbench(app, |w| w.export_figure(true, "pdf")); }
        "export-rows-svg" => { with_workbench(app, |w| w.export_figure(false, "svg")); }
        "export-rows-pdf" => { with_workbench(app, |w| w.export_figure(false, "pdf")); }
        "print-rows" => { with_workbench(app, |w| w.export_figure(false, "print")); }
        s if s.starts_with("crispr-") => {
            use crate::views::crispr::Mode;
            let m = match s { "crispr-cas13" => Mode::Cas13, "crispr-prime" => Mode::Prime, "crispr-ice" => Mode::Ice, "crispr-amplicon" => Mode::Amplicon, _ => Mode::Guides };
            with_workbench(app, |w| { w.crispr.mode = m; w.show_tab(crate::views::workbench::Tab::Crispr); w.dock_want = Some(0.9); });
        }
        s if s.starts_with("toggle-") => toggle(app, &s["toggle-".len()..]),
        "zoom-in" => zoom_map(app, Some(0.25)),
        "zoom-out" => zoom_map(app, Some(-0.25)),
        "zoom-reset" => zoom_map(app, None),
        _ => {}
    }
    let _ = unsaved::WRITE_DELAY;
}

#[allow(dead_code)]
fn _cmd(_: Cmd) {}
