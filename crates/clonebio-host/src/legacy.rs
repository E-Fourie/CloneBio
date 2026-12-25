//! The one-time rescue of what the old versions kept only in the browser's own storage (localStorage), before anything else happens.
//! Port of `main:electron/legacy-import.js` (and, in [`cleanup`], `main:electron/legacy-cleanup.js`).
//!
//! The page reads its old keys and hands them over in one snapshot; this writes everything. Every unsaved or path-less document
//! becomes a GenBank file in `Documents/CloneBio/Recovered/<bench name>/`, verified by reading it back. The person's own files are
//! never touched and nothing is ever deleted. The steps are journalled in `migrations.json`, so a crash at any point is picked up
//! cleanly next start:
//! gate -> raw snapshot (`legacy/localstorage-<time>.json`) -> plan -> journal -> write the Recovered files -> verify -> device state -> commit.
//! A run that stops part-way is repeated from a fresh snapshot: a file that is already there with the expected content is skipped,
//! one with different content gets the next free name, a missing one is written.

use crate::atomic::write_file_atomic;
use crate::drafts::{DiskState, DraftHost, WriteRecovery};
use crate::error::{HostError, Result};
use crate::fsutil::{basename, sha256};
use crate::platform::Platform;
use crate::roots::Roots;
use crate::savefile::{stamp_file, style_of};
use clonebio_core::formats::{self, Doc, WriteOpts};
use clonebio_core::pathrules::sanitise_name;
use clonebio_store::devicestate as DS;
use clonebio_store::drafts::stamp_new;
use clonebio_store::js::{to_s, truthy_opt};
use clonebio_store::legacykeys as LK;
use clonebio_store::legacyplan as LP;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    /// `done`, `aborted` or `failed`.
    pub state: String,
    pub already: bool,
    pub empty: bool,
    pub error: Option<String>,
    pub report: Option<Value>,
    pub recovered_dir: Option<PathBuf>,
}

pub struct LegacyOpts<'a> {
    /// The page's snapshot of its old localStorage keys.
    pub snapshot: &'a Map<String, Value>,
    pub platform: &'a Platform,
    pub documents: &'a Path,
    pub app_version: &'a str,
    pub roots: Option<&'a Roots>,
    pub theme_file: Option<&'a Path>,
    /// Called with the index of each recovered document before it is written (a test hook that stands for the process being killed).
    pub before_write: Option<&'a dyn Fn(usize) -> std::result::Result<(), String>>,
}

fn read_json(f: &Path) -> Option<Value> { serde_json::from_slice(&std::fs::read(f).ok()?).ok() }
fn sha_s(s: &str) -> String { sha256(s.as_bytes()) }
fn pretty(v: &Value) -> String { serde_json::to_string_pretty(v).unwrap_or_default() + "\n" }

fn stats_of_value(doc: &Value) -> LP::Stats { LP::doc_stats(doc, &sha_s) }
fn same_stats(a: &Option<LP::Stats>, b: &LP::Stats) -> bool { a.as_ref().is_some_and(|a| a.seq_hash == b.seq_hash && a.features == b.features && a.primers == b.primers) }
fn stats_of_file(file: &Path) -> Option<LP::Stats> {
    let b = std::fs::read(file).ok()?;
    let r = formats::parse(&basename(file), &b, None).ok()?;
    let d = r.docs.first()?;
    Some(stats_of_value(&serde_json::to_value(d).ok()?))
}
fn gb_text(doc: &Doc, now_iso: &str) -> String {
    let date = (|| { let y: i32 = now_iso.get(0..4)?.parse().ok()?; let m: u32 = now_iso.get(5..7)?.parse().ok()?; let d: u32 = now_iso.get(8..10)?.parse().ok()?; Some((y, m, d)) })();
    formats::write_genbank(doc, &mut WriteOpts { date, ..Default::default() })
}
fn doc_of(v: &Value) -> std::result::Result<Doc, String> { serde_json::from_value(v.clone()).map_err(|e| e.to_string()) }

pub fn run(o: &LegacyOpts) -> Result<Outcome> {
    let p = o.platform;
    let user_data = p.user_data().to_path_buf();
    let journal_file = user_data.join("migrations.json");
    let now_iso = p.now_iso();
    let write_journal = |state: Value| -> Result<()> {
        std::fs::create_dir_all(&user_data)?;
        let mut j = match read_json(&journal_file) { Some(Value::Object(m)) => m, _ => Map::new() };
        j.insert("legacySession".into(), state);
        write_file_atomic(&journal_file, pretty(&Value::Object(j)).as_bytes())?;
        Ok(())
    };
    let done = |report: Option<Value>| Outcome { state: "done".into(), report, ..Default::default() };

    // 1. gate
    if let Some(prior) = read_json(&journal_file) {
        if prior["legacySession"]["state"] == "done" { return Ok(Outcome { state: "done".into(), already: true, report: prior["legacySession"].get("report").filter(|v| !v.is_null()).cloned(), ..Default::default() }) }
    }
    let mut keys = Map::new();
    for (k, v) in o.snapshot { if k.starts_with("clonebio.") && v.is_string() { keys.insert(k.clone(), v.clone()); } }
    let parsed = LK::parse(&keys);
    if parsed.present == 0 {
        write_journal(json!({ "state": "done", "at": now_iso, "empty": true, "counts": { "recovered": 0 } }))?;
        return Ok(Outcome { state: "done".into(), empty: true, ..Default::default() });
    }

    // 2. the raw snapshot, read back and compared; if this fails nothing has changed anywhere
    let backup = user_data.join("legacy").join(format!("localstorage-{}.json", now_iso.replace(':', "-")));
    let copied = (|| -> std::io::Result<()> {
        let text = pretty(&json!({ "appVersion": o.app_version, "exportedAt": now_iso, "keys": keys }));
        std::fs::create_dir_all(backup.parent().unwrap())?;
        write_file_atomic(&backup, text.as_bytes())?;
        if std::fs::read(&backup)? != text.as_bytes() { return Err(std::io::Error::other("The copy did not match.")) }
        Ok(())
    })();
    if let Err(e) = copied { return Ok(Outcome { state: "aborted".into(), error: Some(format!("The old settings and documents could not be copied first: {e}")), ..Default::default() }) }

    // 3. plan
    let mut inspections: HashMap<String, Option<LP::Inspection>> = HashMap::new();
    for path in LP::needs_inspection(&parsed) {
        let st = if std::fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false) { stats_of_file(Path::new(&path)) } else { None };
        inspections.insert(path, st.map(|s| LP::Inspection { seq_hash: s.seq_hash, features: s.features, primers: s.primers }));
    }
    let os = p.os.clone();
    let san = move |n: &str| sanitise_name(Some(n), &os, 100);
    let planned = LP::plan(&parsed, &inspections, &LP::PlanCtx { hash: &sha_s, sanitise: &san });
    let to_recover: Vec<&LP::PlanItem> = planned.items.iter().filter(|i| i.action == "recover").collect();

    // 4. journal
    write_journal(json!({
        "state": "in-progress", "startedAt": now_iso, "backup": backup,
        "planned": to_recover.iter().map(|i| json!({ "index": i.index, "space": i.item.get("space").filter(|v| truthy_opt(Some(v))).cloned().unwrap_or(Value::Null), "target": i.target, "sha256": sha_s(i.item["doc"].get("seq").and_then(Value::as_str).unwrap_or("")), "reason": i.reason })).collect::<Vec<_>>(),
        "unmatchedPins": [],
    }))?;

    // 5. the Recovered files, first of all
    let recovered_dir = o.documents.join("CloneBio").join("Recovered");
    let mut files: HashMap<i64, String> = HashMap::new();
    let date_text = &now_iso[..10];
    for (n, it) in to_recover.iter().enumerate() {
        if let Some(b) = o.before_write { b(n).map_err(HostError::new)? }
        let mut doc = it.item["doc"].clone();
        let mut hist: Vec<Value> = doc["meta"].get("history").and_then(Value::as_array).cloned().unwrap_or_default();
        hist.push(json!({ "at": now_iso, "label": LP::history_text(&it.item, it.reason.unwrap_or(""), date_text) }));
        if !doc["meta"].is_object() { doc["meta"] = json!({}) }
        doc["meta"]["history"] = Value::Array(hist);
        let stamped = stamp_new(&doc_of(&doc).map_err(HostError::new)?, &p.mint_id(), &now_iso, None);
        let text = gb_text(&stamped, &now_iso);
        let expected = stats_of_value(&it.item["doc"]);
        let target = it.target.clone().unwrap_or_default();
        let (dir_rel, rest) = target.split_once('/').unwrap_or((target.as_str(), ""));
        let stem = rest.strip_suffix(".gb").unwrap_or(rest);
        std::fs::create_dir_all(recovered_dir.join(dir_rel))?;
        let mut k = 1;
        loop {
            let candidate = recovered_dir.join(dir_rel).join(format!("{stem}{}.gb", if k > 1 { format!(" ({k})") } else { String::new() }));
            if candidate.exists() {
                if same_stats(&stats_of_file(&candidate), &expected) { files.insert(it.index.as_i64().unwrap_or(-1), candidate.to_string_lossy().into_owned()); break }   // already written by an earlier, interrupted run
                k += 1;                                                                                                              // someone else's content: never touched, the next name is tried
                continue;
            }
            write_file_atomic(&candidate, text.as_bytes())?;
            files.insert(it.index.as_i64().unwrap_or(-1), candidate.to_string_lossy().into_owned());
            break;
        }
    }

    // 6. verify by reading every file back
    for it in &to_recover {
        let f = files.get(&it.index.as_i64().unwrap_or(-1));
        if !f.is_some_and(|f| same_stats(&stats_of_file(Path::new(f)), &stats_of_value(&it.item["doc"]))) {
            return Ok(Outcome { state: "failed".into(), error: Some(format!("A rescued document could not be checked after it was written. The files that were written have been left in {} and your old data is untouched.", recovered_dir.display())), recovered_dir: Some(recovered_dir), ..Default::default() })
        }
    }

    // 7. device state, settings, recovery copies of edits to files that are still there
    let mut recovered_root = None;
    if !to_recover.is_empty() { if let Some(r) = o.roots { let f = r.add_folder(&recovered_dir); recovered_root = Some((f.root_id, f.path.to_string_lossy().into_owned())); } }
    let mut mint = || p.mint_id();
    let mut built = LP::build_state(&parsed, &planned, &files, &mut LP::BuildCtx { mint_id: &mut mint, recovered_root });
    let stamp_of: crate::drafts::StampOf = Arc::new(|f: &Path| { let b = std::fs::read(f).ok()?; Some(DiskState { stamp: stamp_file(f, &b).ok()?, style: Some(style_of(&b)) }) });
    let host = DraftHost::new(p).with_documents(o.documents).with_stamp_of(stamp_of);
    for r in &built.recoveries {
        let attempt = (|| -> std::result::Result<(), String> {
            let path = PathBuf::from(to_s(&r["path"]));
            let text = gb_text(&doc_of(&r["doc"])?, &now_iso);
            host.write_recovery(&WriteRecovery { path: path.clone(), text, dirty_since: None }).map_err(|e| e.message)?;
            if let Some(ro) = o.roots { ro.add_file(&path) }
            Ok(())
        })();
        let _ = attempt;       // the Recovered file holds these edits too
    }
    if let Some(ro) = o.roots {
        for tab in built.device["tabs"].as_array().cloned().unwrap_or_default() {
            if let Some(path) = tab.get("path").filter(|v| truthy_opt(Some(v))).map(to_s) { if !ro.allows(Path::new(&path)) { ro.add_file(Path::new(&path)) } }
        }
    }
    let device_file = user_data.join("device-state.json");
    let settings_file = user_data.join("settings.json");
    if let Some(existing) = read_json(&device_file) {
        std::fs::create_dir_all(user_data.join("legacy"))?;
        let _ = std::fs::copy(&device_file, user_data.join("legacy").join(format!("device-state-before-{}.json", now_iso.replace(':', "-"))));   // best effort
        if let Some(id) = existing.get("deviceId").filter(|v| truthy_opt(Some(v))) { built.device["deviceId"] = id.clone(); }
    }
    write_file_atomic(&settings_file, DS::stringify(&built.settings).as_bytes())?;
    write_file_atomic(&device_file, DS::stringify(&built.device).as_bytes())?;
    if let (Some(theme), Some(tf)) = (parsed.theme.as_deref().filter(|t| !t.is_empty()), o.theme_file) {
        if !tf.exists() { write_file_atomic(tf, json!({ "mode": theme }).to_string().as_bytes())?; }
    }

    // 8. commit
    let mut report = match built.report { Value::Object(m) => m, _ => Map::new() };
    report.insert("recovered".into(), Value::Array(to_recover.iter().map(|i| json!({
        "name": i.item.get("name").filter(|v| truthy_opt(Some(v))).cloned().unwrap_or_else(|| i.item["doc"]["name"].clone()),
        "file": files.get(&i.index.as_i64().unwrap_or(-1)), "reason": i.reason, "from": i.item.get("path").filter(|v| truthy_opt(Some(v))).cloned().unwrap_or(Value::Null),
    })).collect()));
    report.insert("backup".into(), json!(backup));
    report.insert("recoveredDir".into(), if to_recover.is_empty() { Value::Null } else { json!(recovered_dir) });
    report.insert("keptPaths".into(), json!(planned.items.iter().filter(|i| i.action == "keep-path").count()));
    let report = Value::Object(report);
    write_journal(json!({ "state": "done", "at": now_iso, "backup": backup, "counts": { "recovered": to_recover.len(), "emptyTools": planned.empty_tools.len(), "problems": planned.problems.len() }, "report": report }))?;
    Ok(done(Some(report)))
}

/// The cleanup step of the move from browser storage: after the one-time rescue is done, the person may delete the old copy. Only
/// the folder `legacy/` inside the app-data folder is ever removed here, and only when the journal says the rescue finished; the
/// recovered files in Documents and every file of the person's own are never touched. Port of `main:electron/legacy-cleanup.js`.
pub mod cleanup {
    use super::read_json;
    use serde_json::Value;
    use std::path::{Path, PathBuf};

    pub fn legacy_dir(user_data: &Path) -> PathBuf { user_data.join("legacy") }

    #[derive(Debug, Clone, PartialEq)]
    pub struct Info { pub done: bool, pub link: bool, pub folder: Option<PathBuf>, pub bytes: u64, pub files: usize, pub recovered: Vec<(String, PathBuf)> }

    fn size_of(dir: &Path) -> (u64, usize) {
        let (mut total, mut files) = (0, 0);
        fn walk(d: &Path, total: &mut u64, files: &mut usize) {
            let Ok(rd) = std::fs::read_dir(d) else { return };       // a folder that cannot be read counts as what was read
            for e in rd.flatten() {
                let p = e.path();
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() { walk(&p, total, files) } else if ft.is_file() { *total += std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0); *files += 1; }
            }
        }
        walk(dir, &mut total, &mut files);
        (total, files)
    }

    pub fn info(user_data: &Path) -> Info {
        let j = read_json(&user_data.join("migrations.json"));
        let sess = j.as_ref().and_then(|j| j.get("legacySession"));
        let done = sess.is_some_and(|s| s["state"] == "done");
        let report = if done { sess.and_then(|s| s.get("report")).filter(|r| r.is_object()) } else { None };
        let dir = legacy_dir(user_data);
        let (exists, link) = match std::fs::symlink_metadata(&dir) { Ok(m) => (m.is_dir(), m.file_type().is_symlink()), Err(_) => (false, false) };
        let (bytes, files) = if exists { size_of(&dir) } else { (0, 0) };
        let recovered = report.and_then(|r| r.get("recovered")).and_then(Value::as_array).map(|a| a.iter().filter_map(|r| {
            let file = r.get("file").and_then(Value::as_str).filter(|f| !f.is_empty())?;
            if !Path::new(file).exists() { return None }
            let name = r.get("name").filter(|n| clonebio_store::js::truthy(n)).map(clonebio_store::js::to_s).unwrap_or_else(|| crate::fsutil::basename(Path::new(file)));
            Some((name, PathBuf::from(file)))
        }).collect()).unwrap_or_default();
        Info { done, link, folder: if exists { Some(dir) } else { None }, bytes, files, recovered }
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct Removed { pub deleted: bool, pub files: usize, pub reason: Option<String> }

    /// Removes the folder. Refuses unless the rescue is done, and refuses a link (never followed).
    pub fn remove(user_data: &Path) -> Removed {
        let i = info(user_data);
        let no = |r: &str| Removed { deleted: false, files: 0, reason: Some(r.into()) };
        if !i.done { return no("The rescue of the old data has not finished, so nothing was removed.") }
        if i.link { return no("The old-data folder is a link, so it was left alone.") }
        let Some(folder) = i.folder else { return Removed { deleted: true, files: 0, reason: None } };
        match std::fs::symlink_metadata(&folder) {
            Ok(m) if !m.file_type().is_symlink() && m.is_dir() => {}
            _ => return no("The old-data folder is not an ordinary folder, so it was left alone."),
        }
        let _ = std::fs::remove_dir_all(&folder);
        Removed { deleted: true, files: i.files, reason: None }
    }
}
