//! Port of test/statefiles.test.js (roots and the fixed-name state files).
mod common;
use clonebio_host::portable::PathMap;
use clonebio_host::roots::Roots;
use clonebio_host::statefiles::StateFiles;
use common::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn make_roots(data: &std::path::Path, n: &Arc<AtomicUsize>) -> Roots {
    let n = n.clone();
    let r = Roots::new(&data.join("roots.json"), move || format!("id{}", n.fetch_add(1, Ordering::SeqCst) + 1), PathMap::identity());
    r.load();
    r
}

#[test]
fn only_the_fixed_names_can_be_read_or_written_and_each_write_is_whole() {
    let t = Tmp::new("state");
    let f = StateFiles::new(t.p(), PathMap::identity());
    assert_eq!(f.read("settings.json").unwrap(), None);
    f.write("settings.json", "{\"a\":1}").unwrap();
    assert_eq!(f.read("settings.json").unwrap().as_deref(), Some("{\"a\":1}"));
    for bad in ["../x.json", "roots.json", "migrations.json", "device-state.json/../../x", ""] {
        assert!(f.write(bad, "x").unwrap_err().message.contains("not one the app keeps"), "{bad}");
        assert!(f.read(bad).unwrap_err().message.contains("not one the app keeps"), "{bad}");
    }
    let names: Vec<_> = std::fs::read_dir(t.p()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["settings.json"]);
}

#[test]
fn a_write_that_is_too_big_is_refused_and_nothing_is_made() {
    let t = Tmp::new("state");
    let f = StateFiles::new(&t.join("data"), PathMap::identity());
    let big = "x".repeat(8 * 1024 * 1024 + 1);
    assert!(f.write("settings.json", &big).unwrap_err().message.contains("too big"));
    assert!(!t.join("data").exists());
}

#[test]
fn the_state_store_can_use_it_as_its_file_interface() {
    use clonebio_store::statestore::StateStore;
    let t = Tmp::new("state");
    let mut n = 0;
    let mut store = StateStore::new(StateFiles::new(t.p(), PathMap::identity()), move || { n += 1; format!("id-{n}") }, || 1_700_000_000_000.0);
    let loaded = store.load().unwrap();
    assert!(loaded.fresh_device && loaded.fresh_settings);
    store.save_device(None).unwrap();
    store.save_settings(None).unwrap();
    assert!(t.join("device-state.json").exists() && t.join("settings.json").exists());
    let text = std::fs::read_to_string(t.join("device-state.json")).unwrap();
    assert!(text.ends_with("}\n"));
}

#[cfg(unix)]
#[test]
fn granted_folders_and_files_last_after_a_restart_other_paths_are_refused_links_out_of_a_folder_do_not_count() {
    let dir = Tmp::new("roots");
    let data = Tmp::new("rootsdata");
    let folder = dir.join("lab");
    let outside = dir.join("secret.gb");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a.gb"), "x").unwrap();
    std::fs::write(&outside, "x").unwrap();
    std::os::unix::fs::symlink(&outside, folder.join("link.gb")).unwrap();
    let picked = dir.join("single.gb");
    std::fs::write(&picked, "x").unwrap();
    let n = Arc::new(AtomicUsize::new(0));
    let a = make_roots(data.p(), &n);
    assert!(!a.allows(&folder.join("a.gb")));
    let r = a.add_folder(&folder);
    a.add_file(&picked);
    let b = make_roots(data.p(), &n); // a restart
    assert_eq!(b.folders().len(), 1);
    assert_eq!(b.folders()[0].root_id, r.root_id);
    assert!(b.allows(&folder.join("a.gb")));
    assert!(b.allows(&picked));
    assert!(!b.allows(&outside), "a file nobody granted");
    assert!(!b.allows(&folder.join("link.gb")), "a link that leaves the folder");
    assert!(!b.allows(&folder.join("..").join("secret.gb")));
    assert!(!b.allows(&dir.join("lab-extra").join("a.gb")), "a folder with a similar name");
    assert_eq!(b.add_folder(&folder).root_id, r.root_id, "the same folder is not added twice");
    b.remove_folder(&r.root_id);
    assert!(!make_roots(data.p(), &n).allows(&folder.join("a.gb")));
}

#[test]
fn granted_folders_work_without_links_too() {
    let dir = Tmp::new("roots");
    let data = Tmp::new("rootsdata");
    let folder = dir.join("lab");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a.gb"), "x").unwrap();
    let n = Arc::new(AtomicUsize::new(0));
    let a = make_roots(data.p(), &n);
    let r = a.add_folder(&folder);
    assert!(r.root_id.starts_with("r-id"));
    let b = make_roots(data.p(), &n);
    assert!(b.allows(&folder.join("a.gb")));
    assert!(!b.allows(&folder), "the folder itself is not a file inside it");
    assert_eq!(b.root_of(&folder.join("a.gb")).unwrap().root_id, r.root_id);
    assert!(b.root_of(&dir.join("x.gb")).is_none());
    let info = b.relocate(&r.root_id, &dir.join("elsewhere")).unwrap();
    assert!(info.exists && info.name == "elsewhere");
    assert!(b.relocate("nope", &dir.join("x")).is_none());
}

#[test]
fn a_damaged_roots_json_grants_nothing() {
    let data = Tmp::new("rootsdata");
    std::fs::write(data.join("roots.json"), "{ oops").unwrap();
    let n = Arc::new(AtomicUsize::new(0));
    let r = make_roots(data.p(), &n);
    assert!(r.folders().is_empty());
    assert!(!r.allows(&data.join("roots.json")));
}

#[test]
fn the_list_of_granted_files_is_capped_at_500_newest_kept() {
    let data = Tmp::new("rootsdata");
    let n = Arc::new(AtomicUsize::new(0));
    let r = make_roots(data.p(), &n);
    for i in 0..505 { r.add_file(&data.join(&format!("f{i}.gb"))) }
    let f = r.files();
    assert_eq!(f.len(), 500);
    assert!(f[0].ends_with("f5.gb") && f[499].ends_with("f504.gb"));
    assert_eq!(make_roots(data.p(), &n).files().len(), 500);
}

#[test]
fn differential_roots_json_is_the_same_text_as_the_js_writes() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let (tj, tr) = (Tmp::new("roots-js"), Tmp::new("roots-rs"));
    for t in [&tj, &tr] { std::fs::create_dir_all(t.join("lab")).unwrap(); std::fs::write(t.join("one.gb"), "x").unwrap(); }
    let script = r#"
      const R=require(ROOT+'/electron/roots.js'); const path=require('path'); let n=0;
      const r=R.create({file:path.join(process.cwd(),'data','roots.json'),mintId:()=>'id'+(++n)}).load();
      r.addFolder(path.join(process.cwd(),'lab')); r.addFile(path.join(process.cwd(),'one.gb')); r.addFile(path.join(process.cwd(),'one.gb'));
      console.log(JSON.stringify(r.folders().map(f=>[f.rootId,path.relative(process.cwd(),f.path),f.name,f.exists])));"#;
    let js = node(script, tj.p()).unwrap();
    let n = Arc::new(AtomicUsize::new(0));
    let r = make_roots(&tr.join("data"), &n);
    r.add_folder(&tr.join("lab"));
    r.add_file(&tr.join("one.gb"));
    r.add_file(&tr.join("one.gb"));
    let fl: Vec<_> = r.folders().into_iter().map(|f| serde_json::json!([f.root_id, "lab", f.name, f.exists])).collect();
    assert_eq!(js.trim(), serde_json::Value::Array(fl).to_string());
    // the files on disk differ only in the (different) temp folder prefix
    let norm = |t: &Tmp| std::fs::read_to_string(t.join("data/roots.json")).unwrap().replace(&t.p().to_string_lossy().to_string(), "<T>");
    assert_eq!(norm(&tj), norm(&tr));
}
