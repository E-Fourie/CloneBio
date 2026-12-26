//! Port of the host cases of main:test/identity.test.js (the pure rules, `resolveDuplicates`, `planId` and `planPatchOrFull`, are tested in
//! clonebio-store). The watcher-driven cases use `notify_changed` as the watcher.
mod common;
use clonebio_host::folders::FolderService;
use clonebio_host::fsutil::sha256 as sha;
use clonebio_host::identity::*;
use clonebio_host::platform::Platform;
use clonebio_host::portable::PathMap;
use clonebio_host::roots::Roots;
use common::*;
use serde_json::Value;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const A: &str = "0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73";
const B: &str = "0192f4a9-1111-7a52-b8d4-5e0c1f2a9b74";

struct S { t: Tmp, dirs: Vec<PathBuf>, ids: Vec<String>, svc: FolderService, events: Arc<Mutex<Vec<Value>>>, _p: Platform }

fn setup(n_roots: usize) -> S {
    let t = Tmp::new("ident");
    let data = t.join("userData");
    let (p, _c) = platform(t.p(), "darwin", real_now_ms());
    let n = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let roots = Roots::new(&data.join("roots.json"), move || format!("id{}", n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1), PathMap::identity());
    roots.load();
    let (mut dirs, mut ids) = (vec![], vec![]);
    for i in 0..n_roots {
        let d = t.join(&format!("lab{i}"));
        std::fs::create_dir_all(&d).unwrap();
        ids.push(roots.add_folder(&d).root_id);
        dirs.push(d);
    }
    let events = Arc::new(Mutex::new(vec![]));
    let e2 = events.clone();
    let mut svc = FolderService::new(&roots, &p, || "abcd1234ffff".into(), move |c, v| if c == "folder:changed" { e2.lock().unwrap().push(v) });
    svc.save_every_ms = 0.0;
    S { t, dirs, ids, svc, events, _p: p }
}
fn gb(name: &str, seq: &str, id: Option<&str>) -> String { gb_id(name, seq, id) }
fn w(p: &Path, s: &str) { std::fs::write(p, s).unwrap() }
fn shaf(p: &Path) -> String { sha(&std::fs::read(p).unwrap()) }
fn index(s: &S) { for id in &s.ids { s.svc.list_dir(id, "", None); s.svc.index_ready(id); } }

#[test]
fn a_file_renamed_in_its_folder_is_one_rename_by_identifier_and_its_bytes_are_untouched() {
    let s = setup(1);
    w(&s.dirs[0].join("a.gb"), &gb("a", "ACGTACGTAC", Some(A)));
    index(&s);
    let before = shaf(&s.dirs[0].join("a.gb"));
    std::fs::rename(s.dirs[0].join("a.gb"), s.dirs[0].join("moved.gb")).unwrap();
    s.svc.notify_changed(&s.ids[0], &["a.gb".into(), "moved.gb".into()]);
    let ev = s.events.lock().unwrap().clone();
    let c = ev.iter().find(|x| !x["renamed"].as_array().unwrap().is_empty()).unwrap();
    assert_eq!(c["renamed"], serde_json::json!([{ "from": "a.gb", "to": "moved.gb" }]));
    assert_eq!(shaf(&s.dirs[0].join("moved.gb")), before);
    assert_eq!(s.svc.entries_with_id(A)[0].ft, 0.0, "still the first one the folder saw");
}

#[test]
fn a_file_with_no_identifier_is_followed_by_its_fingerprint_and_two_identical_ones_are_not_guessed_at() {
    let s = setup(1);
    w(&s.dirs[0].join("plain.gb"), &gb("plain", "ACGTTTGACA", None));
    w(&s.dirs[0].join("twin1.gb"), &gb("twin", "GGGGCCCCAA", None));
    w(&s.dirs[0].join("twin2.gb"), &gb("twin", "GGGGCCCCAA", None));
    index(&s);
    std::fs::rename(s.dirs[0].join("plain.gb"), s.dirs[0].join("plain-renamed.gb")).unwrap();
    s.svc.notify_changed(&s.ids[0], &["plain.gb".into(), "plain-renamed.gb".into()]);
    let c = s.events.lock().unwrap().iter().find(|x| !x["renamed"].as_array().unwrap().is_empty()).cloned().unwrap();
    assert_eq!(c["renamed"], serde_json::json!([{ "from": "plain.gb", "to": "plain-renamed.gb" }]));
    s.events.lock().unwrap().clear();
    std::fs::rename(s.dirs[0].join("twin1.gb"), s.dirs[0].join("twin1-new.gb")).unwrap();
    std::fs::rename(s.dirs[0].join("twin2.gb"), s.dirs[0].join("twin2-new.gb")).unwrap();
    s.svc.notify_changed(&s.ids[0], &["twin1.gb".into(), "twin1-new.gb".into(), "twin2.gb".into(), "twin2-new.gb".into()]);
    let ev = s.events.lock().unwrap().clone();
    let c = ev.iter().find(|x| !x["removed"].as_array().unwrap().is_empty() && !x["added"].as_array().unwrap().is_empty()).unwrap();
    assert_eq!(c["renamed"], serde_json::json!([]), "identical copies are removed plus added");
    let rels = |k: &str| { let mut v: Vec<String> = c[k].as_array().unwrap().iter().map(|x| x["rel"].as_str().unwrap().to_string()).collect(); v.sort(); v };
    assert_eq!((rels("removed"), rels("added")), (vec!["twin1.gb".to_string(), "twin2.gb".into()], vec!["twin1-new.gb".to_string(), "twin2-new.gb".into()]));
}

#[test]
fn a_file_moved_from_one_folder_to_another_folder_of_the_bench_is_followed_across_the_two() {
    let s = setup(2);
    w(&s.dirs[0].join("seq.gb"), &gb("seq", "ACGTACGTAC", Some(A)));
    w(&s.dirs[0].join("plain.gb"), &gb("plain", "TTTTGGGGAC", None));
    index(&s);
    std::fs::rename(s.dirs[0].join("seq.gb"), s.dirs[1].join("seq.gb")).unwrap();
    std::fs::rename(s.dirs[0].join("plain.gb"), s.dirs[1].join("plain-here.gb")).unwrap();
    s.svc.notify_changed(&s.ids[0], &["seq.gb".into(), "plain.gb".into()]);
    s.svc.notify_changed(&s.ids[1], &["seq.gb".into(), "plain-here.gb".into()]);
    let ev = s.events.lock().unwrap().clone();
    let moves: Vec<Value> = ev.iter().filter(|c| !c["renamed"].as_array().unwrap().is_empty()).flat_map(|c| c["renamed"].as_array().unwrap().iter().map(|r| { let mut r = r.clone(); r["rootId"] = c["rootId"].clone(); r }).collect::<Vec<_>>()).collect();
    assert!(moves.iter().any(|m| m["rootId"] == s.ids[1] && m["fromRootId"] == s.ids[0] && m["from"] == "seq.gb" && m["to"] == "seq.gb"), "by identifier: {moves:?}");
    assert!(moves.iter().any(|m| m["rootId"] == s.ids[1] && m["fromRootId"] == s.ids[0] && m["from"] == "plain.gb" && m["to"] == "plain-here.gb"), "by fingerprint");
    assert_eq!(s.svc.entries_with_id(A).len(), 1);
}

#[test]
fn copies_of_a_file_with_the_same_identifier_are_marked_never_modified_and_resolved_by_what_was_seen_first() {
    let s = setup(1);
    w(&s.dirs[0].join("orig.gb"), &gb("orig", "ACGTACGTAC", Some(A)));
    index(&s);
    assert!(s.svc.duplicates(&s.ids[0]).is_empty());
    let before = shaf(&s.dirs[0].join("orig.gb"));
    std::fs::copy(s.dirs[0].join("orig.gb"), s.dirs[0].join("orig copy.gb")).unwrap();
    s.svc.notify_changed(&s.ids[0], &["orig copy.gb".into()]);
    let ev = s.events.lock().unwrap().clone();
    let mut dups: Vec<String> = ev.iter().find(|c| !c["dups"].as_array().unwrap().is_empty()).unwrap()["dups"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    dups.sort();
    assert_eq!(dups, vec!["orig copy.gb", "orig.gb"]);
    assert_eq!(shaf(&s.dirs[0].join("orig.gb")), before, "neither file was touched");
    assert_eq!(shaf(&s.dirs[0].join("orig copy.gb")), before);
    let d = s.svc.details(&s.ids[0], &["orig copy.gb".into()]);
    assert_eq!(d[0]["dup"], true);
    let mut ls: Vec<String> = std::fs::read_dir(&s.dirs[0]).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    ls.sort();
    assert_eq!(ls, vec!["orig copy.gb", "orig.gb"], "no file was added, removed or renamed");
    let asked: RefCell<Vec<(String, Vec<String>)>> = RefCell::new(vec![]);
    let ask = |m: &str, _d: &str, b: &[&str]| { asked.borrow_mut().push((m.to_string(), b.iter().map(|s| s.to_string()).collect())); 1 };
    let host = IdentityHost { folders: &s.svc, ask: &ask, anchor_of: None, has_records: None };
    // saving the original: no question; saving the copy: it is a copy, and says so before it is given an identifier of its own
    assert_eq!(host.check(Some(&s.dirs[0].join("orig.gb")), Some(A)).decision, "keep");
    assert_eq!(asked.borrow().len(), 0);
    let r = host.check(Some(&s.dirs[0].join("orig copy.gb")), Some(A));
    assert_eq!((r.decision, asked.borrow().len()), ("new", 1));
    assert!(asked.borrow()[0].0.contains("same identifier as \"orig.gb\""));
    assert_eq!(asked.borrow()[0].1, vec!["Cancel", "Save with a new identifier"]);
    let no = |_: &str, _: &str, _: &[&str]| 0;
    let c = IdentityHost { folders: &s.svc, ask: &no, anchor_of: None, has_records: None }.check(Some(&s.dirs[0].join("orig copy.gb")), Some(A));
    assert_eq!(c.decision, "cancel");
}

#[test]
fn two_copies_seen_at_the_first_look_are_unresolved_and_either_answer_changes_no_file() {
    let s = setup(1);
    w(&s.dirs[0].join("one.gb"), &gb("one", "ACGTACGTAC", Some(A)));
    w(&s.dirs[0].join("two.gb"), &gb("two", "ACGTACGTAC", Some(A)));
    index(&s);
    let (h1, h2) = (shaf(&s.dirs[0].join("one.gb")), shaf(&s.dirs[0].join("two.gb")));
    let answers: RefCell<Vec<Vec<String>>> = RefCell::new(vec![]);
    let check = |ans: usize| {
        let ask = |_: &str, _: &str, b: &[&str]| { answers.borrow_mut().push(b.iter().map(|s| s.to_string()).collect()); ans };
        IdentityHost { folders: &s.svc, ask: &ask, anchor_of: None, has_records: None }.check(Some(&s.dirs[0].join("one.gb")), Some(A)).decision
    };
    assert_eq!(check(1), "keep", "this one is the original");
    assert_eq!(check(2), "new", "this one is a copy");
    assert_eq!(check(0), "cancel");
    assert_eq!(answers.borrow()[0], vec!["Cancel", "This one is the original", "This one is a copy"]);
    assert_eq!((shaf(&s.dirs[0].join("one.gb")), shaf(&s.dirs[0].join("two.gb"))), (h1, h2));
}

#[test]
fn an_attached_note_makes_the_anchor_the_tie_break_and_a_sequence_is_found_by_identifier_then_by_path() {
    let s = setup(2);
    w(&s.dirs[0].join("one.gb"), &gb("one", "ACGTACGTAC", Some(A)));
    w(&s.dirs[1].join("two.gb"), &gb("two", "ACGTACGTAC", Some(A)));
    w(&s.dirs[1].join("solo.gb"), &gb("solo", "TTTTAAAACC", Some(B)));
    index(&s);
    let ask = |_: &str, _: &str, _: &[&str]| -> usize { panic!("should not ask") };
    let ids1 = s.ids[1].clone();
    let anchor = move |id: &str| if id == A { Some((ids1.clone(), "two.gb".to_string())) } else { None };
    let host = IdentityHost { folders: &s.svc, ask: &ask, anchor_of: Some(&anchor), has_records: None };
    assert_eq!(host.check(Some(&s.dirs[1].join("two.gb")), Some(A)).decision, "keep", "the anchor says two.gb is the original");
    // a moved file: the old path does not exist, the identifier leads to the new place
    std::fs::rename(s.dirs[1].join("solo.gb"), s.dirs[0].join("solo-moved.gb")).unwrap();
    s.svc.notify_changed(&s.ids[1], &["solo.gb".into()]);
    s.svc.notify_changed(&s.ids[0], &["solo-moved.gb".into()]);
    let gone = s.dirs[1].join("solo.gb");
    let m = s.svc.resolve_id(Some(B), Some(&gone)).unwrap();
    assert_eq!((m.0.file_name().unwrap().to_string_lossy().into_owned(), m.1), ("solo-moved.gb".to_string(), "id"));
    let m = s.svc.resolve_id(Some("ffffffff-ffff-7fff-bfff-ffffffffffff"), Some(&s.dirs[0].join("one.gb"))).unwrap();
    assert_eq!(m.1, "path");
    assert!(s.svc.resolve_id(Some("ffffffff-ffff-7fff-bfff-ffffffffffff"), Some(&s.dirs[0].join("nothing.gb"))).is_none());
}

#[test]
fn opening_a_folder_listing_it_and_reading_every_header_changes_no_file_and_creates_no_folder() {
    let s = setup(1);
    std::fs::create_dir(s.dirs[0].join("sub")).unwrap();
    w(&s.dirs[0].join("a.gb"), &gb("a", "ACGTACGTAC", Some(A)));
    w(&s.dirs[0].join("sub/b.gb"), &gb("b", "ACGTACGTAC", None));
    let tree = || common::tree(&s.dirs[0]).into_iter().map(|(k, v)| format!("{k}:{}", sha(v.as_bytes()))).collect::<Vec<_>>();
    let before = tree();
    s.svc.list_dir(&s.ids[0], "", None);
    s.svc.details(&s.ids[0], &["a.gb".into(), "sub/b.gb".into()]);
    s.svc.index_ready(&s.ids[0]);
    s.svc.flush();
    s.svc.duplicates(&s.ids[0]);
    s.svc.entries_with_id(A);
    assert_eq!(tree(), before);
    assert!(!s.dirs[0].join(".clonebio").exists());
    let _ = &s.t;
}
