//! Save (`saveActive` of app.js): the identifier a sequence carries, copies of a file that carry the same one, the hidden `.clonebio` folder
//! brought up to date, the draft and the recovery copy let go. Everything the person can see is a toast; everything that decides is the host's.
use super::{base_name, ext_of, native, stem, unsaved, with_view, with_workbench_of, FileInfo};
use crate::{state::{AppCtx, TabId}, view::ViewKind, views::gelimage::GelImageView};
use clonebio_core::{docid, formats};
use clonebio_host::{app::{IdPatchReq, SaveReq, SAVE_TYPES}, dialogs::{BoxKind, MessageBox}, identity::IdentityHost};
use clonebio_store::identity as sid;
use serde_json::json;
use std::path::{Path, PathBuf};

const CARRIES: [&str; 8] = ["gb", "gbk", "gbff", "genbank", "gp", "embl", "ddbj", "gff3"];
fn carries(p: &Path) -> bool { let e = ext_of(&p.to_string_lossy()); e == "gff" || CARRIES.contains(&e.as_str()) }
fn writable(p: &Path) -> bool { let e = ext_of(&p.to_string_lossy()); SAVE_TYPES.iter().any(|t| t.exts.contains(&e.as_str())) }

/// `Host.identity.check`: a file about to be saved that carries the same identifier as another file is asked about first.
/// `Some("keep" | "new" | "cancel")` and whether the attachments are copied.
pub fn identity_check(app: &AppCtx, path: &Path, id: &str) -> (&'static str, bool) {
    let Some(n) = native(app) else { return ("keep", false) };
    let ask = |m: &str, d: &str, b: &[&str]| -> usize {
        n.dialogs.message_box(&MessageBox { kind: BoxKind::Question, message: m.into(), detail: d.into(), buttons: b.iter().map(|s| s.to_string()).collect(), default_id: 1.min(b.len().saturating_sub(1)), cancel_id: 0 })
    };
    let dirs: Vec<(String, PathBuf)> = n.roots.folders().into_iter().map(|f| (f.root_id, f.path.join(".clonebio"))).filter(|(_, d)| d.is_dir()).collect();
    let anchor = |id: &str| -> Option<(String, String)> {
        for (root, dir) in &dirs { if let Some(a) = n.sidecar.anchor_of(dir, id) { if let Some(rel) = a["lastRelPath"].as_str() { return Some((root.clone(), rel.to_string())); } } }
        None
    };
    let has = |id: &str| -> bool { dirs.iter().any(|(_, d)| n.sidecar.has_records(d, id)) };
    let host = IdentityHost { folders: &*n.folders, ask: &ask, anchor_of: Some(&anchor), has_records: Some(&has) };
    let c = host.check(Some(path), Some(id));
    (c.decision, c.copy_attachments)
}

/// `sidecar:saved`: where the sequence now is is noted for its notes and attachments (only if it has some), and a copy may take its
/// original's.
pub fn sidecar_saved(app: &AppCtx, path: &Path, id: &str, copy_from: Option<&str>) -> bool {
    let Some(n) = native(app) else { return false };
    if !n.host.granted(path) { return false }
    let Some(loc) = n.sidecar.locate(path) else { return false };
    if !loc.exists { return false }
    let id = id.to_lowercase();
    if let Some(from) = copy_from { let _ = n.sidecar.copy_records(&loc.dir, &from.to_lowercase(), &id); }
    let Ok(bytes) = std::fs::read(path) else { return false };
    let real = clonebio_host::fsutil::real(&clonebio_host::fsutil::resolve(path));
    let root = clonebio_host::fsutil::real(&loc.root_path);
    let rel = real.strip_prefix(&root).map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/")).unwrap_or_default();
    n.sidecar.touch_anchor(&loc.dir, &clonebio_host::sidecar::who(Some(&id), None), &json!({ "lastRelPath": rel, "lastSha256": n.sidecar.hash_bytes(&bytes) })).is_ok()
}

/// Save (`ask_where` false) or Save As (`ask_where` true) of a tab. `true` when something was written.
pub fn save(app: &mut AppCtx, id: TabId, ask_where: bool) -> bool {
    let Some(n) = native(app) else { return false };
    let kind = app.tabs.iter().find(|t| t.id == id).map(|t| t.kind);
    if kind == Some(ViewKind::GelImage) {
        let r = with_view::<GelImageView, _>(app, id, |v| if v.m.has_image() { Some(if ask_where { v.save_image_as() } else { v.save_image() }) } else { None }).flatten();
        return match r { Some(Ok(p)) => { app.toast(format!("Saved {}.", base_name(&p))); true } Some(Err(e)) if e.is_empty() => false, Some(Err(e)) => { app.toast(format!("Could not save: {e}")); false } None => false };
    }
    let Some(live) = with_workbench_of(app, id, |w| w.model.doc.clone()) else { return false };
    let dirty = with_workbench_of(app, id, |w| w.model.dirty()).unwrap_or(true);
    let fi = app.glue.files.get(&id).cloned().unwrap_or_default();
    let (x_seq, x_parent, x_checked, x_draft) = { let x = app.glue.x.tab(id); (x.seq_id.clone(), x.parent_id.clone(), x.id_checked.clone(), x.draft.clone()) };
    // a .prot file that was not a SnapGene file (a plain protein text file) is not overwritten with SnapGene's binary format
    let target = fi.path.clone().filter(|p| writable(p) && !(ext_of(&p.to_string_lossy()) == "prot" && fi.format != "dna"));
    // The identifier is written by a Save the person asked for, never by opening: a sequence that has none gets one now; a file that
    // carries the same one as another file (a copy) is asked about first, and a saved copy gets an identifier of its own.
    let known = docid::read(&live);
    let have = known.id.clone().or(x_seq.clone());
    let (mut decision, mut copy_from): (Option<&str>, Option<String>) = (None, None);
    if let (Some(h), Some(t)) = (&have, &target) {
        if !ask_where && x_checked.as_deref() != Some(h.as_str()) {
            let (d, copy) = identity_check(app, t, h);
            if d == "cancel" { return false }
            if d == "new" { decision = Some("new"); if copy { copy_from = Some(h.clone()); } } else { app.glue.x.tab(id).id_checked = Some(h.clone()); }
        }
    }
    // Save As writes a second file from a file that stays where it is, so the new file is a copy; a draft or a new document just moves on
    if decision.is_none() && ask_where && have.is_some() && fi.path.is_some() && x_draft.is_none() { decision = Some("new"); }
    let now_iso = n.platform.now_iso();
    let name_for_copy = target.as_ref().map(|t| base_name(t)).unwrap_or_else(|| app.tabs.iter().find(|t| t.id == id).map(|t| t.title.clone()).unwrap_or_default());
    let plan = sid::plan_id(sid::PlanIdIn {
        current: Some(sid::Current { id: known.id.clone(), unreadable: known.unreadable }), remembered: x_seq.as_deref(), remembered_parent: x_parent.as_deref(),
        decision, name: Some(&name_for_copy), mint: || n.platform.mint_id(), now_iso: &now_iso,
    });
    let history: Vec<formats::HistoryItem> = plan.history.iter().map(|h| formats::HistoryItem { at: h.at.clone(), label: h.label.clone() }).collect();
    let current = docid::stamp(&live, &docid::StampOpts { id: Some(plan.id.clone()), parent: plan.parent.clone(), history });
    // The text of every format that suits this sequence is made, and the file type picks the one written.
    let mut texts = std::collections::BTreeMap::new();
    let mut blobs = std::collections::BTreeMap::new();
    // what each format could not keep: only the format actually written counts in the notice after saving
    let mut warnings: std::collections::BTreeMap<String, Vec<formats::Warning>> = std::collections::BTreeMap::new();
    for f in formats::save_formats_for(&current) {
        let mut o = formats::WriteOpts { warnings: Some(vec![]), ..Default::default() };
        if f.is_binary() { if let Ok(b) = formats::write_bytes_as(f.id, &current, &mut o) { blobs.insert(f.id.to_string(), b); } }
        else if let Ok(t) = formats::write_as(f.id, &current, &mut o) { texts.insert(f.id.to_string(), t); }
        warnings.insert(f.id.to_string(), o.warnings.unwrap_or_default());
    }
    let first = if current.molecule == "protein" { "gp" } else { "gbk" };
    // when nothing but the identifier is new, only the identifier lines are added to the file (the host does it and falls back to the text above)
    let patch = sid::plan_patch_or_full(&sid::PatchIn { dirty, own_file: target.is_some() && !ask_where && target == fi.path, carries: target.as_deref().is_some_and(carries), same_format: true, multi_record: false }) == "patch";
    let id_patch = patch.then(|| IdPatchReq { id: plan.id.clone(), parent: plan.parent.clone(), history: plan.history.iter().map(|h| (h.at.clone(), h.label.clone())).collect() });
    let req = SaveReq {
        suggested_name: Some(current.name.clone()), texts: Some(texts.clone()), blobs: Some(blobs), path: target.clone(), ask_where,
        format: Some(if fi.format.is_empty() || !SAVE_TYPES.iter().any(|t| t.id == fi.format) { first.to_string() } else { fi.format.clone() }),
        loses: (current.features.len() + current.primers.len()) as f64, id_patch, ..Default::default()
    };
    let saved = match n.host.save(&req) {
        Err(e) => { app.toast(format!("Could not save: {}", e.message)); return false }
        Ok(None) => return false,
        Ok(Some(s)) => s,
    };
    // FASTA and plain text keep only the sequence. Writing back to the sequence's own FASTA / text file is a normal save; a FASTA copy of
    // something with annotations or primers is a copy, so the tab stays unsaved and keeps its own file and format.
    let flat = saved.format == "fa" || saved.format == "txt";
    let own = Some(&saved.path) == fi.path.as_ref();
    if flat && !own && (!current.features.is_empty() || !current.primers.is_empty()) {
        app.toast(format!("Saved {} as {} (sequence only; annotations and primers are not kept).", saved.name, if saved.format == "fa" { "FASTA" } else { "plain text" }));
        return true;
    }
    // the sequence now carries the identifier the file was given (FASTA and plain text carry none)
    if docid::carried_by(&saved.format) {
        { let x = app.glue.x.tab(id); x.seq_id = Some(plan.id.clone()); x.parent_id = plan.parent.clone().or(x.parent_id.clone()); x.id_checked = Some(plan.id.clone()); }
        let key = saved.path.to_string_lossy().to_string();
        if let std::collections::btree_map::Entry::Occupied(mut e) = app.glue.x.pins.list.entry(key) { e.insert(Some(plan.id.clone())); }
        sidecar_saved(app, &saved.path, &plan.id, copy_from.as_deref());
    }
    // the tab takes the name of the file it was saved as
    let name = stem(&saved.name);
    let before = unsaved::file_of(app, id);
    with_workbench_of(app, id, |w| { w.mark_saved(); w.model.doc.name = name; });
    app.glue.files.insert(id, FileInfo { path: Some(saved.path.clone()), format: saved.format.clone() });
    // the draft of a new document, or the recovery copy of another file, is no longer needed: the content is in the saved file
    let draft = app.glue.x.tab(id).draft.clone();
    if let Some(d) = draft { if d != saved.path { app.glue.x.tab(id).draft = None; n.drafts.discard_draft(&d); } }
    if let Some(b) = before { if b != saved.path { n.drafts.clear_recovery(&b); } }
    n.drafts.clear_recovery(&saved.path);
    app.glue.x.tab(id).dirty_since = None;
    let note = not_exact_note(warnings.get(saved.format.as_str()).map(|v| v.as_slice()).unwrap_or(&[]));
    app.toast(format!("Saved {}{}", saved.name, note));
    true
}

/// The sentence added to the "Saved" toast: how many things the written format could not keep, and the first of them.
pub fn not_exact_note(warnings: &[formats::Warning]) -> String {
    let kept: Vec<&str> = warnings.iter().map(|w| w.message.as_str()).filter(|m| !m.is_empty()).collect();
    if kept.is_empty() { String::new() } else { format!(". {} {} could not be written exactly: {}", kept.len(), if kept.len() == 1 { "thing" } else { "things" }, kept[0]) }
}

#[cfg(test)]
mod note_tests {
    use super::*;
    fn w(m: &str) -> formats::Warning { formats::Warning { code: "x".into(), line: None, message: m.into() } }
    #[test]
    fn the_notice_counts_only_what_is_shown_and_uses_the_right_number_word() {
        assert_eq!(not_exact_note(&[]), "");
        assert_eq!(not_exact_note(&[w("")]), "");
        assert_eq!(not_exact_note(&[w("A.")]), ". 1 thing could not be written exactly: A.");
        assert_eq!(not_exact_note(&[w("A."), w("B."), w("")]), ". 2 things could not be written exactly: A.");
    }
}
