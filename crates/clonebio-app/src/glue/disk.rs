//! Files changed by other programs (`checkOpenFiles`, `askAboutChange`, `reloadClean`, `followMove` of app.js): every couple of seconds, and when the
//! window comes back to the front, each open file is checked against what was read. A clean tab is reloaded; a tab with unsaved edits is asked
//! about; a file that is gone is looked for by its identifier, and the tab, pin and draft follow it.
use super::{native, unsaved, with_workbench_of, FileInfo};
use crate::{state::{AppCtx, TabId}, views::workbench::WorkbenchView};
use clonebio_host::dialogs::{BoxKind, MessageBox};
use std::path::PathBuf;

pub const EVERY: f64 = 2.0;

/// `replaceDoc`: the tab shows what is on disk now.
fn replace_doc(app: &mut AppCtx, id: TabId, doc: clonebio_core::formats::Doc) {
    if let Some(t) = app.tabs.iter_mut().find(|t| t.id == id) {
        t.title = doc.name.clone();
        t.view = Some(Box::new(WorkbenchView::new(Some(doc.clone()))));
        t.dirty = false;
    }
    unsaved::on_open(app, id, &doc);
}

/// `reloadClean`: a tab with nothing unsaved takes the file's new content when it really differs.
pub fn reload_clean(app: &mut AppCtx, id: TabId) {
    let Some(path) = unsaved::file_of(app, id) else { return };
    let Some(disk) = unsaved::doc_from_disk(app, &path) else { return };
    if with_workbench_of(app, id, |w| w.model.dirty()).unwrap_or(true) { return }
    let same = with_workbench_of(app, id, |w| { let m = &w.model.doc; m.seq == disk.seq && m.circular == disk.circular && serde_json::to_value(&m.features).ok() == serde_json::to_value(&disk.features).ok() }).unwrap_or(true);
    if same { return }
    let name = app.tabs.iter().find(|t| t.id == id).map(|t| t.title.clone()).unwrap_or_default();
    replace_doc(app, id, disk);
    app.toast(format!("Updated \"{name}\": it was changed by another program."));
}

/// `askAboutChange`: the person's unsaved edits against the file's new content.
pub fn ask_about_change(app: &mut AppCtx, id: TabId) {
    let Some(n) = native(app) else { return };
    let Some(path) = unsaved::file_of(app, id) else { return };
    let name = app.tabs.iter().find(|t| t.id == id).map(|t| t.title.clone()).unwrap_or_default();
    let b = MessageBox { kind: BoxKind::Question, message: format!("\"{name}\" changed on disk, and you have unsaved edits."), detail: "Take theirs to read the file again (your edits are kept aside). Keep mine to carry on; Save will ask before replacing their version.".into(), buttons: vec!["Keep mine".into(), "Take theirs".into()], default_id: 0, cancel_id: 0 };
    if n.dialogs.message_box(&b) == 1 {
        n.drafts.shelve(&path);
        if let Some(d) = unsaved::doc_from_disk(app, &path) { replace_doc(app, id, d); }
    }
}

/// `followMove`: the tabs, pins and drafts that hold `from` hold `to`.
pub fn follow_move(app: &mut AppCtx, from: &std::path::Path, to: &std::path::Path) -> bool {
    let mut moved = false;
    let ids: Vec<TabId> = app.glue.files.iter().filter(|(_, f)| f.path.as_deref() == Some(from)).map(|(i, _)| *i).collect();
    for id in ids {
        let format = app.glue.files.get(&id).map(|f| f.format.clone()).unwrap_or_default();
        app.glue.files.insert(id, FileInfo { path: Some(to.to_path_buf()), format });
        moved = true;
    }
    if unsaved::move_pin(app, from, to) { moved = true; }
    moved
}

/// Once a frame: the open files are checked every `EVERY` seconds, and at once when the window gets the focus back.
pub fn tick(app: &mut AppCtx, now: f64, focused: bool) {
    let back = focused && !app.glue.x.focused;
    app.glue.x.focused = focused;
    if !back && now - app.glue.x.last_disk_check < EVERY { return }
    app.glue.x.last_disk_check = now;
    check_open_files(app);
}

pub fn check_open_files(app: &mut AppCtx) {
    let Some(n) = native(app) else { return };
    let tabs: Vec<(TabId, PathBuf)> = app.tabs.iter().filter_map(|t| unsaved::file_of(app, t.id).map(|p| (t.id, p))).collect();
    if tabs.is_empty() { return }
    let paths: Vec<PathBuf> = tabs.iter().map(|(_, p)| p.clone()).collect();
    for r in n.host.check_files(&paths) {
        for (id, _) in tabs.iter().filter(|(_, p)| *p == r.path) {
            let mark = format!("{}:{}", r.state, r.sha256.clone().unwrap_or_default());
            if app.glue.x.tab(*id).disk_mark.as_deref() == Some(mark.as_str()) { continue }
            app.glue.x.tab(*id).disk_mark = Some(mark);
            let name = app.tabs.iter().find(|t| t.id == *id).map(|t| t.title.clone()).unwrap_or_default();
            if r.state == "missing" {
                let seq = app.glue.x.tab(*id).seq_id.clone();
                if let Some((found, _)) = n.folders.resolve_id(seq.as_deref(), Some(&r.path)).filter(|(p, _)| *p != r.path) {
                    if follow_move(app, &r.path, &found) { app.toast(format!("\"{name}\" moved to {}.", found.display())); continue }
                }
                app.toast(format!("\"{name}\" is no longer where it was on disk. Save it to keep your copy."));
            } else if with_workbench_of(app, *id, |w| w.model.dirty()).unwrap_or(false) { ask_about_change(app, *id); }
            else { reload_clean(app, *id); }
        }
    }
}
