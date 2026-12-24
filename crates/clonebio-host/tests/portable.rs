//! Port of test/portable.test.js (the host parts: marker, mapping, device-state paths, stick copied to another drive).
//! The file-name and long-path rules in that JS file belong to core/pathrules and are tested there.
mod common;
use clonebio_host::portable::*;
use clonebio_host::roots::Roots;
use clonebio_host::statefiles::StateFiles;
use clonebio_host::winpath;
use common::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Default)]
struct FakeApp(BTreeMap<String, PathBuf>);
impl PathSetter for FakeApp { fn set_path(&mut self, k: &str, v: &Path) { self.0.insert(k.into(), v.into()); } }

fn env(exe: &Path) -> BTreeMap<String, String> { BTreeMap::from([("PORTABLE_EXECUTABLE_DIR".to_string(), exe.to_string_lossy().into_owned())]) }

fn tree_hash(dir: &Path) -> String { format!("{:?}", tree(dir)) }

#[test]
fn the_marker_file_beside_the_exe_opts_in_without_it_nothing_is_written_next_to_the_exe() {
    let exe = Tmp::new("portable");
    let p = plan(&BTreeMap::new());
    assert!(!p.portable);
    assert_eq!(p.reason.as_deref(), Some("not a portable build"));
    let before = tree_hash(exe.p());
    let mut app = FakeApp::default();
    assert_eq!(apply(&mut app, &env(exe.p())), State::default());
    assert!(app.0.is_empty(), "no paths were changed");
    assert_eq!(tree_hash(exe.p()), before, "nothing was written beside the exe");
    std::fs::write(exe.join("CloneBio.portable"), "").unwrap();
    let st = apply(&mut app, &env(exe.p()));
    assert!(st.portable);
    assert_eq!(st.dir.unwrap(), exe.join("CloneBioData"));
    assert_eq!(app.0["userData"], exe.join("CloneBioData"));
    assert_eq!(app.0["sessionData"], exe.join("CloneBioData").join("Chromium"), "the data folder and the browser profile both move");
    assert!(exe.join("CloneBioData").join("Chromium").is_dir());
    let names: Vec<_> = std::fs::read_dir(exe.join("CloneBioData")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["Chromium"], "the write test left nothing behind");
}

#[test]
fn the_marker_names_the_folder_on_its_first_line_comments_a_bom_and_windows_line_ends_are_fine() {
    let exe = Tmp::new("portable");
    let planned = |text: &str| { std::fs::write(exe.join("CloneBio.portable"), text).unwrap(); plan(&env(exe.p())).dir.unwrap() };
    assert_eq!(planned("\u{feff}lab data\r\nignored second line\r\n"), exe.join("lab data"));
    assert_eq!(planned("# where the data goes\n\nsub/Data\n"), exe.join("sub").join("Data"));
    assert_eq!(planned("   \n"), exe.join("CloneBioData"));
    assert_eq!(planned("bad\u{0}name"), exe.join("CloneBioData"), "a control character falls back to the default");
}

#[test]
fn a_data_folder_that_cannot_be_written_is_said_plainly_and_the_usual_place_is_used_for_that_run() {
    let exe = Tmp::new("portable");
    std::fs::write(exe.join("CloneBio.portable"), "").unwrap();
    std::fs::write(exe.join("CloneBioData"), "a file, so no folder of that name can be made here").unwrap();
    let mut app = FakeApp::default();
    let st = apply(&mut app, &env(exe.p()));
    assert!(!st.portable);
    assert!(st.problem.unwrap().contains("cannot be written"));
    assert!(app.0.is_empty());
}

#[test]
fn a_path_on_the_exes_drive_is_kept_relative_and_made_whole_again_another_drive_is_kept_as_it_is() {
    let state = State { portable: true, exe_dir: Some("E:\\tools\\CloneBio".into()), ..Default::default() };
    let m = PathMap::new(&state, "win32", None);
    assert_eq!(m.map_out("E:\\seqs\\cloning"), "rel:../../seqs/cloning");
    assert_eq!(m.map_out("e:\\tools\\CloneBio\\CloneBioData\\x.gb"), "rel:CloneBioData/x.gb");
    assert_eq!(m.map_out("D:\\elsewhere\\x.gb"), "D:\\elsewhere\\x.gb", "another drive is stored as it is");
    assert_eq!(m.map_out("relative.gb"), "relative.gb");
    assert_eq!(m.map_in("D:\\elsewhere\\x.gb"), "D:\\elsewhere\\x.gb");
    // the stick comes back as drive F:
    let m2 = PathMap::new(&State { portable: true, exe_dir: Some("F:\\tools\\CloneBio".into()), ..Default::default() }, "win32", None);
    assert_eq!(m2.map_in(&m.map_out("E:\\seqs\\cloning")), "F:\\seqs\\cloning");
    assert_eq!(m2.map_in("rel:CloneBioData/x.gb"), "F:\\tools\\CloneBio\\CloneBioData\\x.gb");
    let plain = PathMap::new(&State::default(), "win32", None);
    assert_eq!(plain.map_out("C:\\a"), "C:\\a");
    assert_eq!(plain.map_in("rel:a"), "rel:a", "without the marker nothing is mapped");
}

#[test]
fn windows_path_arithmetic_matches_node_on_awkward_inputs() {
    let cases = [("E:\\tools\\CloneBio", "E:\\seqs\\x"), ("C:\\a\\b", "C:\\a\\b"), ("C:\\a\\b", "c:\\A\\B\\c.gb"), ("\\\\srv\\share\\x", "\\\\srv\\share\\x\\y\\z"), ("C:\\a", "D:\\a"), ("C:/a/b", "C:/a/c/../d")];
    for (f, t) in cases {
        let rel = winpath::relative(f, t);
        // known answers from node: path.win32.relative
        let want = match (f, t) {
            ("E:\\tools\\CloneBio", _) => "..\\..\\seqs\\x",
            ("C:\\a\\b", "C:\\a\\b") => "",
            ("C:\\a\\b", _) if t.starts_with("c:") => "c.gb",
            (_, "\\\\srv\\share\\x\\y\\z") => "y\\z",
            ("C:\\a", "D:\\a") => "D:\\a",
            _ => "..\\d",
        };
        assert_eq!(rel, want, "{f} -> {t}");
    }
}

#[test]
fn differential_windows_path_arithmetic_against_node() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let cases: Vec<(&str, &str)> = vec![("E:\\tools\\CloneBio", "E:\\seqs\\x"), ("C:\\a\\b", "C:\\a\\b"), ("C:\\a\\b", "c:\\A\\B\\c.gb"), ("\\\\srv\\share\\x", "\\\\srv\\share\\x\\y\\z"), ("C:\\a", "D:\\a"), ("C:/a/b", "C:/a/c/../d"), ("C:\\", "C:\\x"), ("C:\\a\\b\\c", "C:\\")];
    let list = serde_json::to_string(&cases).unwrap();
    let script = format!("const p=require('path').win32; console.log(JSON.stringify({list}.map(([a,b])=>[p.relative(a,b), p.resolve(a,'..','x','y'), p.isAbsolute(a)])));");
    let t = Tmp::new("win");
    let v: Value = serde_json::from_str(node(&script, t.p()).unwrap().trim()).unwrap();
    for (i, (f, to)) in cases.iter().enumerate() {
        assert_eq!(v[i][0].as_str().unwrap(), winpath::relative(f, to), "relative {f} {to}");
        assert_eq!(v[i][1].as_str().unwrap(), winpath::resolve(f, &["..", "x", "y"]), "resolve {f}");
        assert_eq!(v[i][2].as_bool().unwrap(), winpath::is_absolute(f), "isAbsolute {f}");
    }
}

#[test]
fn every_path_in_the_saved_arrangement_is_mapped_and_the_input_is_not_changed() {
    let ds = json!({ "schema": 1, "spaces": [{ "id": "s", "name": "x", "folders": [{ "rootId": "r", "path": "/a/b" }] }], "tabs": [{ "kind": "doc", "path": "/a/b/c.gb" }, { "kind": "doc", "draft": "/a/d.gb" }, { "kind": "gel" }], "pins": [{ "path": "/a/b/c.gb", "seqId": "x" }], "window": { "sidebar": true } });
    let copy = ds.to_string();
    let out = map_device_state(&ds, &|p| format!("M{p}"));
    assert_eq!(ds.to_string(), copy);
    assert_eq!(out["spaces"][0]["folders"][0]["path"], "M/a/b");
    assert_eq!(out["tabs"][0]["path"], "M/a/b/c.gb");
    assert_eq!(out["tabs"][1]["draft"], "M/a/d.gb");
    assert_eq!(out["pins"][0]["path"], "M/a/b/c.gb");
    assert_eq!(out["pins"][0]["seqId"], "x");
    assert_eq!(out["window"]["sidebar"], true);
}

#[test]
fn roots_and_device_state_keep_paths_on_the_stick_relative_and_a_copied_stick_still_finds_its_folders() {
    let base = Tmp::new("stick");
    let (stick_a, stick_b) = (base.join("driveE"), base.join("driveF"));
    let exe = stick_a.join("tools");
    let data = exe.join("CloneBioData");
    let seqs = stick_a.join("seqs");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&seqs).unwrap();
    std::fs::write(seqs.join("a.gb"), "x").unwrap();
    let on = |stick: PathBuf| -> Arc<dyn Fn(&str, &str) -> bool + Send + Sync> { Arc::new(move |a: &str, b: &str| a.starts_with(&*stick.to_string_lossy()) && b.starts_with(&*stick.to_string_lossy())) };
    let map_a = PathMap::new(&State { portable: true, exe_dir: Some(exe.clone()), ..Default::default() }, clonebio_host::platform::system_os(), Some(on(stick_a.clone())));
    let n = std::sync::atomic::AtomicUsize::new(0);
    let n = Arc::new(n);
    let n2 = n.clone();
    let roots = Roots::new(&data.join("roots.json"), move || format!("r{}", n2.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1), map_a.clone());
    roots.load();
    roots.add_folder(&seqs);
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(data.join("roots.json")).unwrap()).unwrap();
    assert_eq!(raw["folders"][0]["path"], "rel:../seqs");
    // the arrangement: written by the page with whole paths, stored relative, read back whole
    let sf = StateFiles::new(&data, map_a.clone());
    let sp = seqs.to_string_lossy();
    let ds = json!({ "kind": "device-state", "schema": 1, "deviceId": "x", "spaces": [{ "id": "s", "name": "Bench", "color": "c", "folders": [{ "rootId": "r1", "path": sp }] }], "tabs": [{ "kind": "doc", "path": seqs.join("a.gb").to_string_lossy() }], "pins": [{ "path": seqs.join("a.gb").to_string_lossy() }], "window": {} });
    sf.write("device-state.json", &(serde_json::to_string_pretty(&ds).unwrap() + "\n")).unwrap();
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(data.join("device-state.json")).unwrap()).unwrap();
    assert_eq!(on_disk["spaces"][0]["folders"][0]["path"], "rel:../seqs");
    assert_eq!(on_disk["tabs"][0]["path"], "rel:../seqs/a.gb");
    assert_eq!(on_disk["pins"][0]["path"], "rel:../seqs/a.gb");
    let back: Value = serde_json::from_str(&sf.read("device-state.json").unwrap().unwrap()).unwrap();
    assert_eq!(back, ds, "the page sees whole paths");
    sf.write("settings.json", &json!({ "kind": "settings", "schema": 1, "settings": { "x": sp } }).to_string()).unwrap();
    let s: Value = serde_json::from_str(&std::fs::read_to_string(data.join("settings.json")).unwrap()).unwrap();
    assert_eq!(s["settings"]["x"], sp.as_ref(), "settings are not touched");
    // the whole stick is copied to another drive: the same relative paths lead to the new place
    copy_dir(&stick_a, &stick_b);
    let exe_b = stick_b.join("tools");
    let data_b = exe_b.join("CloneBioData");
    let map_b = PathMap::new(&State { portable: true, exe_dir: Some(exe_b.clone()), ..Default::default() }, clonebio_host::platform::system_os(), Some(on(stick_b.clone())));
    let roots_b = Roots::new(&data_b.join("roots.json"), || "x".into(), map_b.clone());
    roots_b.load();
    let fs = roots_b.folders();
    assert_eq!(fs.len(), 1);
    assert_eq!((fs[0].path.clone(), fs[0].exists), (stick_b.join("seqs"), true));
    let sf_b = StateFiles::new(&data_b, map_b);
    let back: Value = serde_json::from_str(&sf_b.read("device-state.json").unwrap().unwrap()).unwrap();
    assert_eq!(back["tabs"][0]["path"], stick_b.join("seqs").join("a.gb").to_string_lossy().as_ref());
    assert!(roots_b.allows(&stick_b.join("seqs").join("a.gb")));
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() { copy_dir(&p, &q) } else { std::fs::copy(&p, &q).unwrap(); }
    }
}

#[test]
fn differential_portable_plan_and_mapping_match_the_js() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let exe = Tmp::new("portable-diff");
    let marker = "\u{feff}# c\r\n\r\nlab data\r\nsecond\r\n";
    std::fs::write(exe.join("CloneBio.portable"), marker).unwrap();
    let script = format!(r#"
      const P=require(ROOT+'/electron/portable.js');
      const plan=P.plan({{PORTABLE_EXECUTABLE_DIR:{exe:?}}});
      const m=P.mapper({{portable:true,exeDir:{exe:?}}},{{sameVolume:()=>true}});
      const inp=[{a:?},{b:?},'relative.gb'];
      console.log(JSON.stringify({{plan,out:inp.map(m.mapOut),back:inp.map(x=>m.mapIn(m.mapOut(x)))}}));"#,
        exe = exe.p().to_string_lossy(), a = exe.join("seqs").join("a.gb").to_string_lossy(), b = exe.p().parent().unwrap().join("other").to_string_lossy());
    let v: Value = serde_json::from_str(node(&script, exe.p()).unwrap().trim()).unwrap();
    let p = plan(&env(exe.p()));
    assert_eq!(v["plan"]["dir"].as_str().unwrap(), p.dir.unwrap().to_string_lossy());
    assert_eq!(v["plan"]["sessionDir"].as_str().unwrap(), p.session_dir.unwrap().to_string_lossy());
    let m = PathMap::new(&State { portable: true, exe_dir: Some(exe.p().to_path_buf()), ..Default::default() }, clonebio_host::platform::system_os(), Some(Arc::new(|_, _| true)));
    let inp = [exe.join("seqs").join("a.gb").to_string_lossy().into_owned(), exe.p().parent().unwrap().join("other").to_string_lossy().into_owned(), "relative.gb".to_string()];
    for (i, x) in inp.iter().enumerate() {
        assert_eq!(v["out"][i].as_str().unwrap(), m.map_out(x), "{x}");
        assert_eq!(v["back"][i].as_str().unwrap(), m.map_in(&m.map_out(x)), "{x}");
    }
}
