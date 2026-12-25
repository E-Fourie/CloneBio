//! "Record run": a PCR or a wizard's run is kept with the sequence in the hidden `.clonebio` folder beside the file
//! (`recordRunFor` of app.js and the `sidecar:run` handler of main:electron/main.js).
use super::native;
use crate::state::{AppCtx, TabId};
use clonebio_host::dialogs::{BoxKind, MessageBox};
use serde_json::{json, Value};

/// What came of the request, for tests: the toast said (if any) and whether a record was written.
pub struct Outcome { pub said: Option<String>, pub written: bool }

pub fn record(app: &mut AppCtx, tab: TabId, run: Value, quiet: bool) -> Outcome {
    let o = try_record(app, tab, &run, quiet);
    if let Some(m) = &o.said { app.toast(m.clone()); }
    o
}

fn say(m: &str) -> Outcome { Outcome { said: Some(m.into()), written: false } }
fn skip() -> Outcome { Outcome { said: None, written: false } }

fn try_record(app: &mut AppCtx, tab: TabId, run: &Value, quiet: bool) -> Outcome {
    let Some(n) = native(app) else { return skip() };
    let Some(tool) = run["tool"].as_str() else { return say("Nothing to record.") };
    let file = app.glue.files.get(&tab).and_then(|f| f.path.clone());
    let seq_id = app.glue.x.tabs.get(&tab).and_then(|x| x.seq_id.clone());
    let Some(file) = file.filter(|f| n.host.granted(f)) else { return if quiet { skip() } else { say("Save this sequence to a file first, then you can add notes and files to it.") } };
    // a record made without being asked for: only when the hidden folder is already there and the sequence already has an identifier
    if quiet {
        let there = n.sidecar.locate(&file).is_some_and(|l| l.exists);
        if !there || seq_id.is_none() { return skip(); }
    }
    let mut loc = n.sidecar.locate(&file);
    if loc.is_none() {
        let name = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let b = n.dialogs.message_box(&MessageBox { kind: BoxKind::Question, message: format!("\"{name}\" is not in a folder CloneBio shows."), detail: "Notes and attachments are kept in a hidden folder beside your files. Add the folder that holds this file?".into(), buttons: vec!["Cancel".into(), "Add the folder".into()], default_id: 1, cancel_id: 0 });
        if b != 1 { return skip(); }
        if let Some(dir) = file.parent() { let f = n.roots.add_folder(dir); n.folders.open(&f.root_id); }
        loc = n.sidecar.locate(&file);
    }
    let Some(loc) = loc else { return say("That folder could not be added.") };
    let Some(id) = seq_id else { return say("Runs are recorded for sequences that carry an identifier. Save this one as GenBank first.") };
    let Ok(bytes) = std::fs::read(&file) else { return say("The file could not be read.") };
    let sha = n.sidecar.hash_bytes(&bytes);
    let loc = match n.sidecar.ensure(loc, None) { Ok(l) => l, Err(e) => return say(&format!("Notes and attachments cannot be kept here. {e}")) };
    let (_owner, who, _weak) = n.sidecar.owner_for(&loc, &file, Some(&id), &sha);
    let rec = json!({ "tool": tool, "inputs": [{ "id": id.to_lowercase(), "sha256": sha }], "params": run["params"].clone(), "result": run["result"].clone(), "attachments": [] });
    match n.sidecar.add_run(&loc.dir, &rec) {
        Ok(_) => {
            let real = clonebio_host::fsutil::real(&clonebio_host::fsutil::resolve(&file));
            let root = clonebio_host::fsutil::real(&loc.root_path);
            let rel = real.strip_prefix(&root).map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/")).unwrap_or_default();
            let _ = n.sidecar.touch_anchor(&loc.dir, &who, &json!({ "lastRelPath": rel, "lastSha256": sha }));
            Outcome { said: if quiet { None } else { Some("The run was recorded.".into()) }, written: true }
        }
        Err(e) => say(&e.to_string()),
    }
}
