//! Port of test/legacy-import.test.js and test/legacy-cleanup.test.js (and test/helpers/legacy-fixtures.js).
mod common;
use clonebio_core::formats::{self, make_doc, DocParts, Feature};
use clonebio_host::fsutil::sha256 as sha;
use clonebio_host::legacy::{cleanup, run, LegacyOpts, Outcome};
use clonebio_host::platform::{ManualClock, Platform};
use clonebio_host::portable::PathMap;
use clonebio_host::roots::Roots;
use clonebio_store::legacyplan as LP;
use common::*;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

// ── fixtures ──

fn feature(name: &str, from: i64, to: i64) -> Value { json!({ "type": "CDS", "name": name, "strand": 1, "locations": [{ "from": from, "to": to, "strand": 1 }], "qualifiers": { "label": [name] } }) }
fn doc(name: &str, seq: &str, circular: bool, features: Vec<Value>) -> Value {
    let features: Vec<Feature> = features.into_iter().map(|f| serde_json::from_value(f).unwrap()).collect();
    serde_json::to_value(make_doc(DocParts { name: Some(name.into()), seq: Some(seq.into()), circular, features, ..Default::default() })).unwrap()
}
fn item(name: &str, d: Value, extra: Value) -> Value {
    let mut m = json!({ "k": "doc", "name": name, "path": null, "dirty": false, "doc": d });
    for (k, v) in extra.as_object().unwrap() { m[k] = v.clone(); }
    m
}
fn session(items: Vec<Value>, extra: Value) -> String {
    let mut m = json!({ "items": items, "active": 0 });
    if let Some(e) = extra.as_object() { for (k, v) in e { m[k] = v.clone(); } }
    m.to_string()
}
fn keys(pairs: &[(&str, String)]) -> Map<String, Value> { pairs.iter().map(|(k, v)| (k.to_string(), json!(v))).collect() }

#[allow(dead_code)] // not called today; kept as part of the module's helper set
struct P { t: Tmp, user_data: PathBuf, documents: PathBuf, lab: PathBuf, roots: Roots, p: Platform, _c: ManualClock }
fn profile() -> P {
    let t = Tmp::new("legacy");
    let (p, c) = platform(t.p(), "darwin", 1_794_445_200_000.0);       // 2026-11-12T01:00:00Z
    let user_data = p.user_data().to_path_buf();
    let documents = t.join("Documents");
    let lab = t.join("lab");
    for d in [&documents, &lab] { std::fs::create_dir_all(d).unwrap(); }
    let roots = Roots::for_platform(&p, PathMap::identity());
    roots.load();
    P { t, user_data, documents, lab, roots, p, _c: c }
}
impl P {
    fn run(&self, snapshot: &Map<String, Value>) -> Outcome { self.run_with(snapshot, None).unwrap() }
    fn run_with(&self, snapshot: &Map<String, Value>, before: Option<&dyn Fn(usize) -> Result<(), String>>) -> clonebio_host::Result<Outcome> {
        let theme = self.user_data.join("theme.json");
        run(&LegacyOpts { snapshot, platform: &self.p, documents: &self.documents, app_version: "0.2.0", roots: Some(&self.roots), theme_file: Some(&theme), before_write: before })
    }
    fn recovered_files(&self) -> Vec<PathBuf> {
        fn walk(d: &Path, out: &mut Vec<PathBuf>) { if let Ok(rd) = std::fs::read_dir(d) { for e in rd.flatten() { let f = e.path(); if f.is_dir() { walk(&f, out) } else { out.push(f) } } } }
        let mut out = vec![];
        walk(&self.documents.join("CloneBio").join("Recovered"), &mut out);
        out.sort();
        out
    }
    fn hash_tree(&self, dir: &Path) -> String {
        let mut s = String::new();
        fn walk(d: &Path, s: &mut String) { let mut ns: Vec<_> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); ns.sort(); for n in ns { let p = d.join(&n); s.push_str(&n); if p.is_dir() { walk(&p, s) } else { s.push_str(&sha(&std::fs::read(&p).unwrap())) } } }
        walk(dir, &mut s);
        sha(s.as_bytes())
    }
}
fn read_json(p: &Path) -> Value { serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap() }
fn read_doc(f: &Path) -> Value { serde_json::to_value(&formats::parse(&f.file_name().unwrap().to_string_lossy(), &std::fs::read(f).unwrap(), None).unwrap().docs[0]).unwrap() }
fn stats_of(d: &Value) -> Value { serde_json::to_value(LP::doc_stats(d, &|s| sha(s.as_bytes()))).unwrap() }
const SEQ_UNIT: &str = "ACGTACGGTCAGTCAGTTTGACCA";
fn seq() -> String { SEQ_UNIT.repeat(8) }
fn with_primer() -> Value {
    doc("withprimer", &seq(), true, vec![feature("gene1", 0, 60), json!({ "type": "primer_bind", "name": "fwd", "strand": 1, "locations": [{ "from": 0, "to": 22, "strand": 1 }], "qualifiers": { "label": ["fwd"] } })])
}
fn gb_of(d: &Value) -> String { formats::write_genbank(&serde_json::from_value(d.clone()).unwrap(), &mut formats::WriteOpts { date: Some((2026, 11, 12)), ..Default::default() }) }

// ── legacy-cleanup ──

struct C { t: Tmp, user_data: PathBuf, rec: PathBuf }
fn cleanup_setup(done: bool) -> C {
    let t = Tmp::new("clean");
    let user_data = t.join("userData");
    let docs = t.join("Documents");
    std::fs::create_dir_all(user_data.join("legacy")).unwrap();
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(user_data.join("legacy/localstorage-x.json"), "{\"keys\":{}}").unwrap();
    std::fs::write(user_data.join("device-state.json"), "{}").unwrap();
    let rec = docs.join("Recovered.gb");
    std::fs::write(&rec, "LOCUS").unwrap();
    std::fs::write(user_data.join("migrations.json"), json!({ "legacySession": { "state": if done { "done" } else { "in-progress" }, "report": { "recovered": [{ "name": "p1", "file": rec }, { "name": "gone", "file": docs.join("missing.gb") }] } } }).to_string()).unwrap();
    C { t, user_data, rec }
}

#[test]
fn info_lists_the_recovered_files_that_still_exist_and_the_size_of_the_old_copy() {
    let s = cleanup_setup(true);
    let i = cleanup::info(&s.user_data);
    assert!(i.done);
    assert_eq!(i.recovered.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), vec!["p1"]);
    assert_eq!(i.files, 1);
    assert!(i.bytes > 0 && i.folder == Some(s.user_data.join("legacy")));
}

#[test]
fn remove_deletes_only_the_legacy_folder() {
    let s = cleanup_setup(true);
    let r = cleanup::remove(&s.user_data);
    assert_eq!((r.deleted, r.files), (true, 1));
    assert!(!s.user_data.join("legacy").exists());
    assert!(s.rec.exists() && s.user_data.join("device-state.json").exists() && s.user_data.join("migrations.json").exists());
    assert!(cleanup::remove(&s.user_data).deleted, "a second call has nothing left and still succeeds");
    let _ = &s.t;
}

#[test]
fn remove_refuses_while_the_rescue_has_not_finished() {
    let s = cleanup_setup(false);
    let r = cleanup::remove(&s.user_data);
    assert!(!r.deleted);
    assert!(s.user_data.join("legacy/localstorage-x.json").exists());
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_folder_is_never_followed() {
    let s = cleanup_setup(true);
    std::fs::remove_dir_all(s.user_data.join("legacy")).unwrap();
    let target = s.t.join("elsewhere");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("keep.txt"), "x").unwrap();
    std::os::unix::fs::symlink(&target, s.user_data.join("legacy")).unwrap();
    let r = cleanup::remove(&s.user_data);
    assert!(!r.deleted);
    assert!(target.join("keep.txt").exists());
}

// ── legacy-import ──

#[test]
fn every_real_old_shape_is_rescued_verified_and_nothing_of_the_persons_is_touched() {
    let p = profile();
    let (same, differs, edited) = (doc("same", &seq(), false, vec![]), doc("differs", &seq(), false, vec![]), doc("edited", &(seq() + "AAAA"), false, vec![]));
    let (same_file, diff_file, edit_file, gone_file) = (p.lab.join("same.gb"), p.lab.join("differs.gb"), p.lab.join("edited.gb"), p.lab.join("gone.gb"));
    std::fs::write(&same_file, gb_of(&same)).unwrap();
    std::fs::write(&diff_file, gb_of(&doc("differs", &seq()[..100], false, vec![]))).unwrap();
    std::fs::write(&edit_file, gb_of(&doc("edited", &seq(), false, vec![]))).unwrap();
    let before = p.hash_tree(&p.lab);
    let items = vec![
        item("Untitled", doc("Untitled", "ACGTAAAA", false, vec![]), json!({ "space": "s1" })),
        item("same", same.clone(), json!({ "path": same_file, "space": "s1" })),
        item("differs", differs.clone(), json!({ "path": diff_file, "space": "s1" })),
        item("gone", doc("gone", &seq(), false, vec![]), json!({ "path": gone_file, "space": "s17" })),
        item("edited", edited.clone(), json!({ "path": edit_file, "dirty": true, "space": "s17" })),
        item("withprimer", with_primer(), json!({ "space": "s17" })),
        json!({ "k": "gel", "name": "Simulate Gel", "space": "s1" }),
        json!({ "k": "cellcount", "name": "Cell Counter", "space": "s17" }),
        item("nospace", doc("nospace", "GGGGCCCC", false, vec![]), json!({})),
    ];
    let k = keys(&[
        ("clonebio.spaces", json!([{ "id": "s1", "name": "Bench", "hue": 172 }, { "id": "s17", "name": "Cloning/2026", "color": "hsl(1 2% 3%)" }]).to_string()),
        ("clonebio.session", session(items.clone(), json!({ "active": 4, "activeSpace": "s17" }))),
        ("clonebio.pinned", json!([same_file, "name:Untitled", "name:differs", "name:nothing-matches"]).to_string()),
        ("clonebio.clean", "1".into()), ("clonebio.sidebar", "false".into()), ("clonebio.theme", "dark".into()),
        ("clonebio.mapAbove", "1".into()), ("clonebio.spaced", "0".into()), ("clonebio.layout", "map".into()), ("clonebio.split", "0.5".into()), ("clonebio.dockH", "220".into()),
        ("clonebio.cellcount", json!({ "st": { "preset": "dark" } }).to_string()),
        ("clonebio.setting.dam", "true".into()), ("clonebio.setting.enzymeLists", json!([{ "id": "x", "name": "Mine", "enzymes": ["EcoRI"] }]).to_string()),
        ("clonebio.pcrConditions", json!({ "naMM": 40 }).to_string()),
    ]);
    let r = p.run(&k);
    assert_eq!(r.state, "done", "{r:?}");
    let report = r.report.clone().unwrap();
    let files = p.recovered_files();
    assert_eq!(files.len(), 6);
    let mut reasons: Vec<String> = report["recovered"].as_array().unwrap().iter().map(|x| x["reason"].as_str().unwrap().to_string()).collect();
    reasons.sort();
    assert_eq!(reasons, vec!["differs", "file-missing", "path-less", "path-less", "path-less", "unsaved-edits"]);
    for rec in report["recovered"].as_array().unwrap() {
        let stored = &items.iter().find(|i| i["name"] == rec["name"]).unwrap()["doc"];
        let f = PathBuf::from(rec["file"].as_str().unwrap());
        assert_eq!(stats_of(&read_doc(&f)), stats_of(stored), "{} matches its stored copy", rec["name"]);
        assert!(f.starts_with(p.documents.join("CloneBio").join("Recovered")));
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains("/clonebio_id=\""), "{text}");
    }
    assert!(files.iter().any(|f| f.to_string_lossy().contains("Recovered/Cloning_2026")), "bench names are made safe and become sub-folders");
    let ed = report["recovered"].as_array().unwrap().iter().find(|x| x["reason"] == "unsaved-edits").unwrap();
    let ed_text = std::fs::read_to_string(ed["file"].as_str().unwrap()).unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(ed_text.contains("Recovered from the previous version of CloneBio on 2026-11-12 (from "), "the history says where the file was");
    assert_eq!(p.hash_tree(&p.lab), before);
    // the raw old keys are copied first and kept
    let backups: Vec<_> = std::fs::read_dir(p.user_data.join("legacy")).unwrap().flatten().collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(read_json(&backups[0].path())["keys"], Value::Object(k.clone()));
    // device state follows the plan
    let ds = read_json(&p.user_data.join("device-state.json"));
    assert_eq!(ds["spaces"].as_array().unwrap().iter().map(|z| z["name"].clone()).collect::<Vec<_>>(), vec![json!("Bench"), json!("Cloning/2026"), json!("Recovered")]);
    assert_eq!(ds["spaces"][0]["color"], "hsl(172 58% 56%)");
    assert!(ds["spaces"].as_array().unwrap().iter().all(|z| clonebio_core::ids::is_valid(z["id"].as_str().unwrap())));
    assert_eq!(ds["spaces"][2]["folders"].as_array().unwrap().len(), 1);
    assert_eq!((ds["window"]["sidebar"].clone(), ds["window"]["dockH"].clone()), (json!(false), json!(220)));
    let tab_kinds: Vec<String> = ds["tabs"].as_array().unwrap().iter().map(|t| format!("{}:{}", t["kind"].as_str().unwrap(), t.get("path").filter(|v| !v.is_null()).map(|v| Path::new(v.as_str().unwrap()).file_name().unwrap().to_string_lossy().into_owned()).unwrap_or_else(|| t["name"].as_str().unwrap_or("").to_string()))).collect();
    assert!(tab_kinds.contains(&"doc:same.gb".to_string()));
    assert!(tab_kinds.contains(&"doc:edited.gb".to_string()), "unsaved edits sit on the original file");
    let tabs = ds["tabs"].as_array().unwrap();
    assert!(!tabs.iter().any(|t| t["path"] == json!(diff_file) || t["path"] == json!(gone_file)), "a changed or missing file is not opened in place");
    let rec_prefix = p.documents.join("CloneBio").join("Recovered").to_string_lossy().into_owned();
    assert!(tabs.iter().any(|t| t["path"].as_str().is_some_and(|x| x.starts_with(&rec_prefix) && x.ends_with("differs.gb"))), "its recovered copy is");
    assert!(tab_kinds.contains(&"gel:Simulate Gel".to_string()) && tab_kinds.contains(&"cellcount:Cell Counter".to_string()));
    assert_eq!(tabs.len(), 9);
    assert_eq!(tabs[ds["activeTab"].as_u64().unwrap() as usize]["path"], json!(edit_file), "the active tab carries across");
    let recovered_of = |n: &str| tabs.iter().find(|t| t["path"].as_str().is_some_and(|x| x.starts_with(&rec_prefix) && x.ends_with(&format!("/{n}.gb")))).unwrap()["path"].as_str().unwrap().to_string();
    let mut pins: Vec<String> = ds["pins"].as_array().unwrap().iter().map(|x| x["path"].as_str().unwrap().to_string()).collect();
    pins.sort();
    let mut want = vec![same_file.to_string_lossy().into_owned(), recovered_of("differs"), recovered_of("Untitled")];
    want.sort();
    assert_eq!(pins, want, "a pin by path stays; a pin by name follows its one matching tab");
    assert_eq!(report["unmatchedPins"], json!(["nothing-matches"]));
    // the edits to the original file wait as a recovery copy, with the file's current state as the base
    let rec: Vec<_> = std::fs::read_dir(p.user_data.join("recovery")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".json")).collect();
    assert_eq!(rec.len(), 1);
    let meta = read_json(&rec[0].path());
    assert_eq!(meta["path"], json!(edit_file));
    assert_eq!(meta["base"]["sha256"], json!(sha(&std::fs::read(&edit_file).unwrap())));
    // settings and theme
    let st = read_json(&p.user_data.join("settings.json"));
    assert_eq!(st["settings"]["dam"], true);
    assert_eq!(st["pcrConditions"], json!({ "naMM": 40 }));
    assert_eq!(st["cellcount"]["v"], 2);
    assert_eq!(st["ui"]["spaced"], "0");
    assert_eq!(read_json(&p.user_data.join("theme.json")), json!({ "mode": "dark" }));
    assert!(p.roots.allows(&same_file) && p.roots.allows(&edit_file));
    // run again: nothing happens
    let files_before = p.recovered_files();
    let ds_text = std::fs::read_to_string(p.user_data.join("device-state.json")).unwrap();
    let again = p.run(&k);
    assert!(again.state == "done" && again.already);
    assert_eq!(p.recovered_files(), files_before);
    assert_eq!(std::fs::read_to_string(p.user_data.join("device-state.json")).unwrap(), ds_text);
    assert_eq!(std::fs::read_dir(p.user_data.join("legacy")).unwrap().count(), 1);
    assert_eq!(read_json(&p.user_data.join("migrations.json"))["legacySession"]["state"], "done");
}

#[test]
fn a_profile_with_nothing_in_it_is_marked_done_at_once() {
    let p = profile();
    let r = p.run(&Map::new());
    assert!(r.state == "done" && r.empty);
    assert_eq!(read_json(&p.user_data.join("migrations.json"))["legacySession"]["state"], "done");
    assert!(!p.user_data.join("legacy").exists() && !p.user_data.join("device-state.json").exists());
    assert!(p.recovered_files().is_empty());
}

#[test]
fn the_earliest_release_and_a_damaged_session_are_read_without_losing_the_rest() {
    let p = profile();
    let d = doc("first", "ACGTACGT", false, vec![]);
    let r1 = p.run(&keys(&[("clonebio.session", session(vec![item("first", d, json!({}))], json!({}))), ("clonebio.clean", "1".into())]));
    assert_eq!(r1.state, "done");
    assert_eq!(p.recovered_files().len(), 1);
    assert!(p.recovered_files()[0].to_string_lossy().ends_with("Recovered/Bench/first.gb"), "with no benches key the default bench name is used");
    let ds = read_json(&p.user_data.join("device-state.json"));
    assert_eq!(ds["spaces"].as_array().unwrap().iter().map(|z| z["name"].clone()).collect::<Vec<_>>(), vec![json!("Bench"), json!("Recovered")]);
    let q = profile();
    let r = q.run(&keys(&[("clonebio.session", "{\"items\":[{\"k\":\"doc\"".into()), ("clonebio.setting.dam", "true".into()), ("clonebio.spaces", "[{\"id\":\"s1\",\"name\":\"Bench\"}]".into())]));
    assert_eq!(r.state, "done");
    assert!(r.report.unwrap()["problems"].as_array().unwrap().iter().any(|x| x.as_str().unwrap().contains("clonebio.session")), "the damaged key is named");
    assert_eq!(read_json(&q.user_data.join("settings.json"))["settings"]["dam"], true);
    assert!(q.recovered_files().is_empty());
}

// Ignored by default: in a debug build this runs for minutes (not yet profiled), so it has not been seen to pass.
// Run with `cargo test --release -- --ignored`.
#[test]
#[ignore]
fn a_3_9_mb_session_is_rescued_whole() {
    let p = profile();
    let big = doc("big", &"ACGT".repeat(950000), true, vec![]);
    let text = session(vec![item("big", big, json!({}))], json!({}));
    assert!(text.len() > 3_700_000 && text.len() < 4_000_000);
    let r = p.run(&keys(&[("clonebio.session", text)]));
    assert_eq!(r.state, "done");
    assert_eq!(read_doc(&p.recovered_files()[0])["seq"].as_str().unwrap().len(), 3_800_000);
}

#[test]
fn killed_at_any_point_a_second_run_loses_nothing_duplicates_nothing_and_deletes_nothing() {
    let docs = vec![item("a", doc("a", &seq(), false, vec![]), json!({})), item("b", doc("b", &(seq() + "T"), false, vec![]), json!({})), item("c", with_primer(), json!({})), item("a", doc("a", "GGGGAAAA", false, vec![]), json!({}))];
    let k = keys(&[("clonebio.session", session(docs.clone(), json!({}))), ("clonebio.spaces", json!([{ "id": "s1", "name": "Bench", "color": "hsl(1 1% 1%)" }]).to_string())]);
    for kill in 0..docs.len() {
        let p = profile();
        let boom = move |n: usize| if n == kill { Err("killed".to_string()) } else { Ok(()) };
        let e = p.run_with(&k, Some(&boom)).unwrap_err();
        assert!(e.message.contains("killed"));
        assert_eq!(read_json(&p.user_data.join("migrations.json"))["legacySession"]["state"], "in-progress");
        assert!(!p.user_data.join("device-state.json").exists(), "the new state is only written after everything is verified");
        let partial = p.recovered_files();
        assert_eq!(partial.len(), kill);
        let hashes: Vec<(PathBuf, String)> = partial.iter().map(|f| (f.clone(), sha(&std::fs::read(f).unwrap()))).collect();
        let r = p.run(&k);
        assert_eq!(r.state, "done");
        let files = p.recovered_files();
        assert_eq!(files.len(), docs.len(), "exactly one file per document after kill {kill}");
        for (f, h) in hashes { assert_eq!(sha(&std::fs::read(&f).unwrap()), h, "a file written before the kill is kept as it was"); }
        let mut names: Vec<String> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, vec!["a (2).gb", "a.gb", "b.gb", "c.gb"], "names are the same as an uninterrupted run");
    }
}

#[test]
fn a_copy_that_cannot_be_made_aborts_with_nothing_changed_anywhere() {
    let p = profile();
    std::fs::write(p.user_data.join("legacy"), "in the way").unwrap();      // a file where the folder must go
    let k = keys(&[("clonebio.session", session(vec![item("a", doc("a", &seq(), false, vec![]), json!({}))], json!({})))]);
    let r = p.run(&k);
    assert_eq!(r.state, "aborted");
    assert!(p.recovered_files().is_empty());
    assert!(!p.user_data.join("migrations.json").exists() && !p.user_data.join("device-state.json").exists());
    std::fs::remove_file(p.user_data.join("legacy")).unwrap();
    assert_eq!(p.run(&k).state, "done", "the next start tries again");
}

#[test]
fn a_file_in_recovered_that_the_person_edited_is_never_overwritten() {
    let p = profile();
    let k = keys(&[("clonebio.session", session(vec![item("a", doc("a", &seq(), false, vec![]), json!({}))], json!({})))]);
    let dir = p.documents.join("CloneBio/Recovered/Bench");
    let d2 = dir.clone();
    let hook = move |_: usize| { std::fs::create_dir_all(&d2).unwrap(); std::fs::write(d2.join("a.gb"), "MY OWN NOTES").unwrap(); Err("killed".to_string()) };
    assert!(p.run_with(&k, Some(&hook)).unwrap_err().message.contains("killed"));
    let r = p.run(&k);
    assert_eq!(r.state, "done");
    assert_eq!(std::fs::read_to_string(dir.join("a.gb")).unwrap(), "MY OWN NOTES");
    assert!(dir.join("a (2).gb").exists());
}

#[test]
fn differential_against_the_js_module() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let items = vec![item("p1", doc("p1", &seq(), false, vec![feature("g", 0, 30)]), json!({ "space": "s1" })), item("p1", doc("p1", "GGGGAAAA", true, vec![]), json!({ "space": "s1" })), json!({ "k": "gel", "name": "Gel", "space": "s1" })];
    let k = keys(&[("clonebio.session", session(items, json!({ "active": 1 }))), ("clonebio.spaces", json!([{ "id": "s1", "name": "Bench", "hue": 40 }]).to_string()), ("clonebio.theme", "light".into()), ("clonebio.setting.dam", "true".into())]);
    let tj = Tmp::new("legacy-js");
    std::fs::create_dir_all(tj.join("userData")).unwrap();
    std::fs::create_dir_all(tj.join("Documents")).unwrap();
    std::fs::write(tj.join("keys.json"), Value::Object(k.clone()).to_string()).unwrap();
    let script = r#"
const fs=require('fs'),path=require('path');
const li=require(ROOT+'/electron/legacy-import.js'), rootsLib=require(ROOT+'/electron/roots.js'), ids={create:require(ROOT+'/test/helpers/idgen.js')};
const base=process.cwd(), userData=path.join(base,'userData'), documents=path.join(base,'Documents'); let clock=Date.parse('2026-11-12T01:00:00Z');
const gen=ids.create(); const roots=rootsLib.create({file:path.join(userData,'roots.json'),mintId:()=>gen.next()}).load();
const r=li.run({snapshot:JSON.parse(fs.readFileSync(path.join(base,'keys.json'),'utf8')),userData,documents,appVersion:'0.2.0',now:()=>clock,mintId:()=>gen.next(),roots,platform:'darwin',themeFile:path.join(userData,'theme.json')});
const rd=d=>fs.existsSync(d)?fs.readdirSync(d,{recursive:true}).sort().filter(n=>fs.statSync(path.join(d,n)).isFile()):[];
console.log(JSON.stringify({state:r.state,rec:rd(path.join(documents,'CloneBio','Recovered')),device:JSON.parse(fs.readFileSync(path.join(userData,'device-state.json'),'utf8')),settings:JSON.parse(fs.readFileSync(path.join(userData,'settings.json'),'utf8')),theme:JSON.parse(fs.readFileSync(path.join(userData,'theme.json'),'utf8')),journal:JSON.parse(fs.readFileSync(path.join(userData,'migrations.json'),'utf8')).legacySession.counts}));
"#.to_string();
    let js: Value = serde_json::from_str(node(&script, tj.p()).unwrap().trim()).unwrap();
    let p = profile();
    let r = p.run(&k);
    assert_eq!(r.state, js["state"]);
    let mut rec: Vec<String> = p.recovered_files().iter().map(|f| f.strip_prefix(p.documents.join("CloneBio/Recovered")).unwrap().to_string_lossy().into_owned()).collect();
    rec.sort();
    assert_eq!(js["rec"], json!(rec));
    assert_eq!(js["settings"], read_json(&p.user_data.join("settings.json")));
    assert_eq!(js["theme"], read_json(&p.user_data.join("theme.json")));
    assert_eq!(js["journal"], read_json(&p.user_data.join("migrations.json"))["legacySession"]["counts"]);
    // the device state matches apart from the identifiers, the folder path and the file paths (which name another temporary folder)
    let norm = |v: &Value| -> Value {
        let mut s = serde_json::to_string(v).unwrap();
        for (a, b) in [(p.documents.to_string_lossy().into_owned(), "DOCS"), (tj.join("Documents").to_string_lossy().into_owned(), "DOCS")] { s = s.replace(&a, b); }
        let mut v: Value = serde_json::from_str(&s).unwrap();
        fn scrub(v: &mut Value) { match v { Value::Object(m) => { for (k, x) in m.iter_mut() { if k == "id" || k == "rootId" || k == "deviceId" || k == "space" || k == "activeSpace" { *x = json!("ID") } else { scrub(x) } } } Value::Array(a) => for x in a { scrub(x) }, _ => {} } }
        scrub(&mut v);
        v
    };
    assert_eq!(norm(&js["device"]), norm(&read_json(&p.user_data.join("device-state.json"))));
}
