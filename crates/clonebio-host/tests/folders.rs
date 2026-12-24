//! Port of test/folders.test.js and test/folders-scale.test.js, plus the folder cases of test/sidecar.test.js, against
//! clonebio-host's folder service. The JS waited for the file watcher; here the test plays the watcher: it tells the service which
//! paths changed (`notify_changed`) or asks for a full look (`rescan`). A differential test runs electron/folders.js over the same folder.
mod common;
use clonebio_host::folders::*;
use clonebio_host::fsutil::sha256 as sha;
use clonebio_host::platform::{ManualClock, Platform};
use clonebio_host::portable::PathMap;
use clonebio_host::roots::Roots;
use common::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

type Events = Arc<Mutex<Vec<(String, Value)>>>;

struct S { t: Tmp, data: PathBuf, root: PathBuf, roots: Roots, root_id: String, p: Platform, clock: ManualClock, svc: FolderService, events: Events }

fn mk_svc(roots: &Roots, p: &Platform, device: &str, events: &Events) -> FolderService {
    let e = events.clone();
    let d = device.to_string();
    let mut svc = FolderService::new(roots, p, move || d.clone(), move |c, v| e.lock().unwrap().push((c.to_string(), v)));
    svc.save_every_ms = 0.0;
    svc
}

fn setup() -> S {
    let t = Tmp::new("folders");
    let data = t.join("userData");
    let root = t.join("lab");
    std::fs::create_dir_all(&root).unwrap();
    let (p, clock) = platform(t.p(), "darwin", real_now_ms());
    let n = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let roots = Roots::new(&data.join("roots.json"), move || format!("id{}", n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1), PathMap::identity());
    roots.load();
    let root_id = roots.add_folder(&root).root_id;
    let events: Events = Arc::new(Mutex::new(vec![]));
    let svc = mk_svc(&roots, &p, "abcd1234ffff", &events);
    S { t, data, root, roots, root_id, p, clock, svc, events }
}
fn gb(name: &str, seq: &str) -> String { gb_id(name, seq, None) }
fn changes(e: &Events) -> Vec<Value> { e.lock().unwrap().iter().filter(|x| x.0 == "folder:changed").map(|x| x.1.clone()).collect() }
fn listed(s: &S, dir: &str, cursor: Option<&str>) -> ListResult {
    let r = s.svc.list_dir(&s.root_id, dir, cursor);
    assert!(r.error.is_none(), "list_dir({dir:?}, {cursor:?}) gave no entries: {:?}", r.error);
    r
}
fn names(r: &ListResult) -> Vec<String> { r.entries.iter().map(|e| e["name"].as_str().unwrap().to_string()).collect() }
fn index_all(s: &S) { s.svc.list_dir(&s.root_id, "", None); s.svc.index_ready(&s.root_id); }
fn write(p: &Path, text: &str) { std::fs::write(p, text).unwrap() }
fn tree_hash(dir: &Path) -> String {
    fn walk(root: &Path, d: &Path, out: &mut String) {
        let mut ns: Vec<_> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        ns.sort();
        for n in ns {
            let p = d.join(&n);
            let m = std::fs::symlink_metadata(&p).unwrap();
            out.push_str(&p.strip_prefix(root).unwrap().to_string_lossy());
            if m.is_dir() { out.push('/'); walk(root, &p, out) } else { out.push(':'); out.push_str(&sha(&std::fs::read(&p).unwrap_or_default())) }
        }
    }
    let mut s = String::new();
    walk(dir, dir, &mut s);
    sha(s.as_bytes())
}

#[test]
fn a_folder_lists_in_pages_with_no_cap_folders_first_names_in_natural_order() {
    let s = setup();
    for i in 1..=2500 { write(&s.root.join(format!("seq{i}.gb")), &gb(&format!("s{i}"), "ACGTACGTAC")); }
    std::fs::create_dir(s.root.join("sub")).unwrap();
    write(&s.root.join("sub/in.gb"), &gb("in", "ACGTACGTAC"));
    write(&s.root.join("notes.txt"), "x");
    write(&s.root.join(".hidden.gb"), &gb("h", "ACGTACGTAC"));
    std::fs::create_dir(s.root.join("node_modules")).unwrap();
    let (mut all, mut cursor, mut pages) = (vec![], None::<String>, 0);
    loop {
        let r = listed(&s, "", cursor.as_deref());
        all.extend(r.entries.clone());
        cursor = r.next;
        pages += 1;
        if cursor.is_none() { break }
    }
    assert_eq!(pages, 3);
    assert_eq!(all.len(), 2501);
    let nm: Vec<&str> = all.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(&nm[..3], &["sub", "seq1.gb", "seq2.gb"]);
    assert_eq!(nm[10], "seq10.gb", "numeric order, not seq10 before seq2");
    assert!(!nm.iter().any(|n| n.contains("hidden") || n.contains("node_modules") || n.contains("notes")));
    let sub = s.svc.list_dir(&s.root_id, "sub", None);
    assert_eq!(sub.entries.iter().map(|e| e["rel"].clone()).collect::<Vec<_>>(), vec![json!("sub/in.gb")]);
    assert!(s.svc.list_dir(&s.root_id, "../x", None).error.is_some());
}

#[test]
fn looking_at_a_folder_changes_nothing_inside_it_and_creates_no_hidden_folder() {
    let s = setup();
    std::fs::create_dir(s.root.join("a")).unwrap();
    write(&s.root.join("a/one.gb"), &gb("one", "ACGTACGTAC"));
    write(&s.root.join("two.gb"), &gb("two", "ACGTACGTAC"));
    let before = tree_hash(&s.root);
    s.svc.list_dir(&s.root_id, "", None);
    s.svc.details(&s.root_id, &["two.gb".into(), "a/one.gb".into()]);
    s.svc.index_ready(&s.root_id);
    s.svc.flush();
    assert_eq!(tree_hash(&s.root), before);
    assert!(!s.root.join(".clonebio").exists());
    let cache: Vec<String> = std::fs::read_dir(s.data.join("cache")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(cache.iter().any(|n| n.starts_with("index-") && n.ends_with(".jsonl")), "the index went to the app-data folder");
}

#[test]
fn the_index_is_used_on_the_second_run_rebuilt_when_corrupt_and_ignored_when_made_by_another_device() {
    let s = setup();
    for i in 0..40 { write(&s.root.join(format!("f{i}.gb")), &gb(&format!("n{i}"), &"ACGT".repeat(i + 1))); }
    index_all(&s);
    s.svc.flush();
    assert_eq!(s.svc.stats().scans, 40);
    s.svc.close_all();
    let again = mk_svc(&s.roots, &s.p, "abcd1234ffff", &s.events);
    again.list_dir(&s.root_id, "", None);
    again.index_ready(&s.root_id);
    assert_eq!(again.stats().scans, 0, "every file came from the cache");
    let det = again.details(&s.root_id, &["f3.gb".into()]);
    assert_eq!((det[0]["len"].clone(), det[0]["name"].clone()), (json!(16), json!("n3")));
    again.close_all();
    let cache_dir = s.data.join("cache");
    let file = std::fs::read_dir(&cache_dir).unwrap().flatten().next().unwrap().path();
    write(&file, "garbage");
    let rebuilt = mk_svc(&s.roots, &s.p, "abcd1234ffff", &s.events);
    rebuilt.list_dir(&s.root_id, "", None);
    rebuilt.index_ready(&s.root_id);
    assert_eq!(rebuilt.stats().scans, 40);
    rebuilt.close_all();
    let other = mk_svc(&s.roots, &s.p, "11112222aaaa", &s.events);
    other.list_dir(&s.root_id, "", None);
    other.index_ready(&s.root_id);
    assert_eq!(other.stats().scans, 40, "a cache from another machine is not used");
    other.close_all();
}

#[test]
fn the_index_goes_inside_the_folder_only_when_the_hidden_folder_is_already_there() {
    let s = setup();
    write(&s.root.join("a.gb"), &gb("a", "ACGTACGTAC"));
    std::fs::create_dir(s.root.join(".clonebio")).unwrap();
    index_all(&s);
    s.svc.flush();
    assert!(s.root.join(".clonebio/cache/index-abcd1234.jsonl").exists());
    assert!(!s.data.join("cache").exists());
    assert!(!s.svc.list_dir(&s.root_id, "", None).entries.iter().any(|e| e["name"] == ".clonebio"));
}

#[test]
fn find_searches_the_index_by_file_name_sequence_name_and_definition() {
    let s = setup();
    write(&s.root.join("x1.gb"), &gb("GFP_cassette", "ACGTACGTAC"));
    write(&s.root.join("y2.gb"), &gb("other", "ACGTACGTAC"));
    index_all(&s);
    let (m, indexing) = s.svc.find(&s.root_id, "gfp", None);
    assert_eq!(m.iter().map(|x| x["rel"].clone()).collect::<Vec<_>>(), vec![json!("x1.gb")]);
    assert!(!indexing);
    assert_eq!(s.svc.find(&s.root_id, "Y2", None).0.iter().map(|x| x["rel"].clone()).collect::<Vec<_>>(), vec![json!("y2.gb")]);
}

#[cfg(unix)]
#[test]
fn a_placeholder_file_is_listed_by_name_and_never_read() {
    use std::os::unix::fs::MetadataExt;
    let s = setup();
    let f = s.root.join("cloud.gb");
    write(&f, "");
    std::fs::OpenOptions::new().write(true).open(&f).unwrap().set_len(200000).unwrap();        // sparse: the size is there, the blocks are not
    if std::fs::metadata(&f).unwrap().blocks() != 0 { return }                                 // a file system that allocates anyway
    write(&s.root.join("real.gb"), &gb("real", "ACGTACGTAC"));
    let r = s.svc.list_dir(&s.root_id, "", None);
    assert_eq!(r.entries.iter().find(|e| e["name"] == "cloud.gb").unwrap()["cloudOnly"], true);
    assert_eq!(r.entries.iter().find(|e| e["name"] == "real.gb").unwrap()["cloudOnly"], false);
    s.svc.index_ready(&s.root_id);
    let d = &s.svc.details(&s.root_id, &["cloud.gb".into()])[0];
    assert_eq!((d["cloudOnly"].clone(), d["format"].clone()), (json!(true), json!("unknown")));
    assert_eq!(s.svc.stats().scans, 2, "the placeholder was recorded, not opened");
}

#[test]
fn a_burst_of_500_new_files_is_one_report_after_the_quiet_time() {
    let s = setup();
    index_all(&s);
    std::fs::create_dir(s.root.join("burst")).unwrap();
    let mut rels = vec!["burst".to_string()];
    for i in 0..500 { write(&s.root.join(format!("burst/n{i}.gb")), &gb(&format!("n{i}"), "ACGTACGTAC")); rels.push(format!("burst/n{i}.gb")); }
    s.svc.notify_changed(&s.root_id, &rels);
    let c = changes(&s.events);
    let total: usize = c.iter().map(|x| x["added"].as_array().unwrap().iter().filter(|a| a["kind"] == "file").count()).sum();
    assert_eq!(total, 500);
    assert!(c.len() <= 2, "reported in {} messages", c.len());
}

#[test]
fn files_moved_or_renamed_are_reported_as_renames_by_identifier_then_by_fingerprint_copies_are_not_guessed() {
    let s = setup();
    std::fs::create_dir(s.root.join("a")).unwrap();
    std::fs::create_dir(s.root.join("b")).unwrap();
    write(&s.root.join("a/withid.gb"), &gb_id("withid", "ACGTAC", Some("0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73")));
    write(&s.root.join("a/plain.gb"), &gb("plain", "GGGTTTAAA"));
    write(&s.root.join("twin1.gb"), &gb("twin", "CCCCCC"));
    write(&s.root.join("twin2.gb"), &gb("twin", "CCCCCC"));
    s.svc.list_dir(&s.root_id, "", None);
    s.svc.list_dir(&s.root_id, "a", None);
    s.svc.index_ready(&s.root_id);
    std::fs::rename(s.root.join("a/withid.gb"), s.root.join("b/moved.gb")).unwrap();
    std::fs::rename(s.root.join("a/plain.gb"), s.root.join("a/renamed.gb")).unwrap();
    std::fs::rename(s.root.join("twin1.gb"), s.root.join("twin3.gb")).unwrap();
    std::fs::copy(s.root.join("twin2.gb"), s.root.join("twin4.gb")).unwrap();
    s.svc.notify_changed(&s.root_id, &["a/withid.gb".into(), "b/moved.gb".into(), "a/plain.gb".into(), "a/renamed.gb".into(), "twin1.gb".into(), "twin3.gb".into(), "twin4.gb".into()]);
    let all = changes(&s.events);
    let renamed: Vec<Value> = all.iter().flat_map(|c| c["renamed"].as_array().unwrap().clone()).collect();
    let added: Vec<Value> = all.iter().flat_map(|c| c["added"].as_array().unwrap().iter().map(|x| x["rel"].clone()).collect::<Vec<_>>()).collect();
    let removed: Vec<Value> = all.iter().flat_map(|c| c["removed"].as_array().unwrap().iter().map(|x| x["rel"].clone()).collect::<Vec<_>>()).collect();
    assert!(renamed.iter().any(|r| r["from"] == "a/withid.gb" && r["to"] == "b/moved.gb"), "{all:?}");
    assert!(renamed.iter().any(|r| r["from"] == "a/plain.gb" && r["to"] == "a/renamed.gb"));
    assert!(!renamed.iter().any(|r| r["from"].as_str().unwrap().contains("twin")), "identical files are not paired");
    assert!(removed.contains(&json!("twin1.gb")) && added.contains(&json!("twin3.gb")) && added.contains(&json!("twin4.gb")));
}

#[test]
fn the_apps_own_writes_are_not_echoed_but_another_programs_change_is_and_the_hidden_folder_is_ignored() {
    let s = setup();
    let f = s.root.join("mine.gb");
    write(&f, &gb("mine", "ACGTACGTAC"));
    write(&s.root.join("theirs.gb"), &gb("theirs", "ACGTACGTAC"));
    index_all(&s);
    let text = gb("mine", "ACGTACGTACGTACGT");
    s.svc.note_own_write(&f, &sha(text.as_bytes()));
    write(&f, &text);
    s.svc.notify_changed(&s.root_id, &["mine.gb".into()]);
    assert_eq!(changes(&s.events).iter().map(|c| c["changed"].as_array().unwrap().len()).sum::<usize>(), 0, "our own save is not reported");
    std::fs::create_dir_all(s.root.join(".clonebio/records")).unwrap();
    write(&s.root.join(".clonebio/records/x.json"), "{}");
    write(&s.root.join(".~clonebio-ab12.tmp"), "x");
    s.svc.notify_changed(&s.root_id, &[".clonebio".into(), ".clonebio/records".into(), ".clonebio/records/x.json".into(), ".~clonebio-ab12.tmp".into()]);
    assert_eq!(changes(&s.events).len(), 0, "the hidden folder and temporary files do not reach the list");
    write(&s.root.join("theirs.gb"), &gb("theirs", "TTTTTTTTTTTT"));
    s.clock.advance(1.0);
    s.svc.notify_changed(&s.root_id, &["theirs.gb".into()]);
    assert!(changes(&s.events).iter().flat_map(|c| c["changed"].as_array().unwrap().clone()).any(|c| c["rel"] == "theirs.gb"));
}

#[test]
fn too_many_events_a_dropped_event_or_a_failed_watcher_lead_to_a_full_rescan_and_polling_finds_changes() {
    let mut s = setup();
    s.svc.overflow = 50;
    write(&s.root.join("a.gb"), &gb("a", "ACGTACGTAC"));
    index_all(&s);
    let base = s.svc.stats().full_rescans;
    write(&s.root.join("b.gb"), &gb("b", "ACGTACGTAC"));
    let many: Vec<String> = (0..300).map(|i| format!("x{i}.gb")).collect();      // far more events than the limit
    s.svc.notify_changed(&s.root_id, &many);
    assert!(s.svc.stats().full_rescans > base, "a full rescan ran");
    assert!(changes(&s.events)[0]["added"].as_array().unwrap().iter().any(|a| a["rel"] == "b.gb"));
    // an event with no name (the system gave none): look at everything
    let n = s.svc.stats().full_rescans;
    write(&s.root.join("c.gb"), &gb("c", "ACGTACGTAC"));
    s.svc.notify_changed(&s.root_id, &[]);
    assert!(s.svc.stats().full_rescans > n);
    assert!(changes(&s.events).iter().flat_map(|c| c["added"].as_array().unwrap().clone()).any(|a| a["rel"] == "c.gb"));
    // polling where watching is not possible: a full rescan on a timer
    write(&s.root.join("late.gb"), &gb("late", "ACGTACGTAC"));
    s.clock.advance(60_000.0);
    s.svc.rescan_all(Some(30_000.0));
    assert!(changes(&s.events).iter().flat_map(|c| c["added"].as_array().unwrap().clone()).any(|a| a["rel"] == "late.gb"));
}

#[cfg(unix)]
#[test]
fn only_files_inside_the_folder_can_be_resolved_a_link_that_leaves_it_cannot() {
    use std::os::unix::fs::symlink;
    let s = setup();
    let outside = s.t.join("secret.gb");
    write(&outside, &gb("s", "ACGTACGTAC"));
    symlink(&outside, s.root.join("link.gb")).unwrap();
    write(&s.root.join("ok.gb"), &gb("ok", "ACGTACGTAC"));
    symlink(s.root.join("ok.gb"), s.root.join("inlink.gb")).unwrap();
    symlink(s.t.p(), s.root.join("dirlink")).unwrap();
    s.svc.list_dir(&s.root_id, "", None);
    assert_eq!(s.svc.resolve(&s.root_id, "ok.gb"), Some(s.root.join("ok.gb")));
    assert_eq!(s.svc.resolve(&s.root_id, "link.gb"), None);
    assert!(s.svc.resolve(&s.root_id, "inlink.gb").is_some());
    assert_eq!(s.svc.resolve(&s.root_id, "../secret.gb"), None);
    assert_eq!(s.svc.resolve(&s.root_id, "dirlink/secret.gb"), None);
    let r = s.svc.list_dir(&s.root_id, "", None);
    assert!(!r.entries.iter().any(|e| e["name"] == "dirlink"), "a linked folder is not followed");
    assert_eq!(r.entries.iter().find(|e| e["name"] == "link.gb").unwrap()["linkOutside"], true);
    assert!(s.svc.list_dir(&s.root_id, "dirlink", None).error.is_some());
}

#[test]
fn a_large_folder_lists_in_pages_without_a_cap() {
    let s = setup();
    let (count, dirs) = (10000usize, 50usize);
    let body = gb("x", "ACGTACGTAC");
    for d in 0..dirs { std::fs::create_dir(s.root.join(format!("d{d}"))).unwrap(); }
    for i in 0..count { write(&s.root.join(format!("d{}/f{i}.gb", i % dirs)), &body); }
    write(&s.root.join("flat0.gb"), &body);
    let top = s.svc.list_dir(&s.root_id, "", None);
    assert_eq!(top.entries.len(), 1000.min(dirs + 1), "one page");
    let mut seen = 0;
    for d in 0..5 {
        let mut cursor: Option<String> = None;
        loop { let r = listed(&s, &format!("d{d}"), cursor.as_deref()); seen += r.entries.len(); cursor = r.next; if cursor.is_none() { break } }
    }
    assert_eq!(seen, 5 * (count / dirs));
    s.svc.index_ready(&s.root_id);
    assert!(!s.svc.find(&s.root_id, "f1", None).0.is_empty());
    assert!(s.svc.stats().scans >= count as u64, "every file got a header read");
    // a single huge folder pages too
    for i in 0..3500 { write(&s.root.join(format!("flat{}.gb", i + 1)), &body); }
    let (mut n, mut pages, mut cursor) = (0, 0, None::<String>);
    loop { let r = listed(&s, "", cursor.as_deref()); n += r.entries.len(); cursor = r.next; pages += 1; if cursor.is_none() { break } }
    assert_eq!(n, dirs + 3501);
    assert!(pages >= 4);
}

// ── test/folders-scale.test.js ──

fn scale_body(i: &str, extra: &str) -> String {
    format!("LOCUS       s{i}                 120 bp    DNA     linear   UNK 01-JAN-1980\nDEFINITION  synthetic {i}\nFEATURES             Location/Qualifiers\n     source          1..120\n{extra}ORIGIN\n        1 {}\n//\n", "acgtacgtac ".repeat(12))
}
fn scale_build() -> S {
    let s = setup();
    for i in 0..5000 { write(&s.root.join(format!("seq{i}.gb")), &scale_body(&i.to_string(), "")); }
    let filler = format!("{}\n", " ".repeat(2000));
    for k in 0..3 { write(&s.root.join(format!("big{k}.gb")), &(scale_body(&format!("big{k}"), "") + &filler.repeat(1500))); }
    write(&s.root.join("seq10 (conflicted copy).gb"), &scale_body("10", ""));
    write(&s.root.join("seq11-DESKTOP-QX7P1.gb"), &scale_body("11", ""));
    s
}

#[test]
fn w1_02_p1_to_p5_5000_files_list_in_pages_and_looking_changes_nothing() {
    let s = scale_build();
    let before = tree_hash(&s.root);
    let n_names = std::fs::read_dir(&s.root).unwrap().count();
    let (mut all, mut cursor, mut pages) = (vec![], None::<String>, 0);
    loop { let r = listed(&s, "", cursor.as_deref()); all.extend(r.entries); cursor = r.next; pages += 1; if cursor.is_none() { break } }
    assert_eq!(all.len(), 5005);
    assert_eq!(pages, 6);
    let pos = |n: &str| all.iter().position(|e| e["name"] == n).unwrap();
    assert!(pos("seq2.gb") < pos("seq10.gb"), "numeric order");
    let mut flagged: Vec<String> = all.iter().filter(|e| e.get("conflict").is_some()).map(|e| e["name"].as_str().unwrap().to_string()).collect();
    flagged.sort();
    assert_eq!(flagged, vec!["seq10 (conflicted copy).gb", "seq11-DESKTOP-QX7P1.gb"]);
    assert_eq!(all[pos("seq10 (conflicted copy).gb")]["conflict"], json!({ "kind": "conflicted-copy", "original": "seq10.gb" }));
    let rels: Vec<String> = all.iter().filter(|e| e["kind"] == "file").map(|e| e["rel"].as_str().unwrap().to_string()).collect();
    let mut rows = vec![];
    for c in rels.chunks(200) { rows.extend(s.svc.details(&s.root_id, c)); }
    assert_eq!(rows.len(), 5005);
    let s5 = rows.iter().find(|r| r["rel"] == "seq5.gb").unwrap();
    assert_eq!((s5["format"].clone(), s5["name"].clone(), s5["len"].clone(), s5["circ"].clone()), (json!("genbank"), json!("s5"), json!(120), json!(false)));
    s.svc.index_ready(&s.root_id);
    assert!(s.svc.find(&s.root_id, "seq4999", None).0.iter().any(|m| m["rel"] == "seq4999.gb"));
    let mut c: Vec<String> = s.svc.conflicts(&s.root_id).iter().map(|x| x["rel"].as_str().unwrap().to_string()).collect();
    c.sort();
    assert_eq!(c, vec!["seq10 (conflicted copy).gb", "seq11-DESKTOP-QX7P1.gb"]);
    s.svc.flush();
    assert_eq!(tree_hash(&s.root), before);
    assert_eq!(std::fs::read_dir(&s.root).unwrap().count(), n_names);
    assert!(!s.root.join(".clonebio").exists());
}

#[test]
fn w1_02_p6_to_p9_the_index_is_cache_only() {
    let s = scale_build();
    let app_cache = s.data.join("cache");
    // 1) first run: the index goes to app data and the folder is untouched
    s.svc.open(&s.root_id);
    s.svc.index_ready(&s.root_id);
    s.svc.flush();
    s.svc.close_all();
    let files: Vec<_> = std::fs::read_dir(&app_cache).map(|r| r.flatten().map(|e| e.file_name()).collect()).unwrap_or_default();
    assert_eq!(files.len(), 1, "one index file in app data");
    assert!(!s.root.join(".clonebio").exists());
    // 2) second run: every file comes from the cache
    let mut svc = mk_svc(&s.roots, &s.p, "abcd1234ffff", &s.events);
    svc.open(&s.root_id);
    svc.index_ready(&s.root_id);
    assert_eq!(svc.stats().scans, 0, "nothing was read again");
    svc.close_all();
    // 3) a damaged cache is rebuilt, not trusted
    write(&app_cache.join(&files[0]), "{\"kind\":\"index\",\"schema\":1,\"device\":\"abcd1234\"}\nnot json\n{\"rel\":\"seq1.gb\"}\n");
    svc = mk_svc(&s.roots, &s.p, "abcd1234ffff", &s.events);
    svc.open(&s.root_id);
    svc.index_ready(&s.root_id);
    assert!(svc.stats().scans >= 5000, "a damaged index meant everything was read again: {}", svc.stats().scans);
    svc.close_all();
    // 4) with a sidecar already there, the cache goes inside it, per device, and app data is not used for this folder again
    std::fs::create_dir(s.root.join(".clonebio")).unwrap();
    std::fs::remove_dir_all(&app_cache).unwrap();
    svc = mk_svc(&s.roots, &s.p, "abcd1234ffff", &s.events);
    svc.open(&s.root_id);
    svc.index_ready(&s.root_id);
    svc.flush();
    svc.close_all();
    assert!(s.root.join(".clonebio/cache/index-abcd1234.jsonl").exists());
    assert!(!app_cache.exists());
    // 5) another device's cache is never read
    let other = mk_svc(&s.roots, &s.p, "ffff0000aaaa", &s.events);
    other.open(&s.root_id);
    other.index_ready(&s.root_id);
    assert!(other.stats().scans >= 5000, "another computer's index is not used");
}

// ── the folder cases of test/sidecar.test.js ──

#[test]
fn the_folder_service_works_with_and_without_the_sidecar_and_never_brings_it_back() {
    let s = setup();
    write(&s.root.join("a.gb"), &gb("a", "ACGTACGTAC"));
    std::fs::create_dir_all(s.root.join(".clonebio")).unwrap();
    s.svc.list_dir(&s.root_id, "", None);
    s.svc.index_ready(&s.root_id);
    s.svc.flush();
    s.svc.close_all();
    assert!(s.root.join(".clonebio/cache").exists(), "the index cache is kept inside the sidecar when it is there");
    std::fs::remove_dir_all(s.root.join(".clonebio")).unwrap();
    let again = mk_svc(&s.roots, &s.p, "abcd1234ffff", &s.events);
    let r = again.list_dir(&s.root_id, "", None);
    again.index_ready(&s.root_id);
    again.close_all();
    assert_eq!(names(&r), vec!["a.gb"]);
    assert!(!s.root.join(".clonebio").exists(), "viewing did not bring it back");
}

#[test]
fn the_sidecar_never_appears_in_a_listing_or_in_the_file_list_events() {
    assert!(clonebio_core::pathrules::is_app_name(".clonebio"));
    assert!(!clonebio_core::pathrules::listable(".clonebio", true));
    assert!(!clonebio_core::pathrules::listable(".~clonebio-ab12cd34.tmp", false));
    let s = setup();
    write(&s.root.join("a.gb"), &gb("a", "ACGTACGTAC"));
    let b = "0192f4a9-1111-7a52-b8d4-5e0c1f2a9b74";
    std::fs::create_dir_all(s.root.join(".clonebio/sub")).unwrap();
    write(&s.root.join(".clonebio/sub/inside.gb"), &gb_id("in", "ACGTACGTAC", Some(b)));
    let r = s.svc.list_dir(&s.root_id, "", None);
    s.svc.index_ready(&s.root_id);
    assert_eq!(names(&r), vec!["a.gb"]);
    assert!(s.svc.entries_with_id(b).is_empty(), "a sequence file inside the sidecar is not indexed");
    // a note written into the sidecar reaches the folder service as nothing
    s.svc.notify_changed(&s.root_id, &[".clonebio/records/note/x.json".into()]);
    assert!(changes(&s.events).is_empty(), "the file list heard nothing about the records");
}

// ── differential: electron/folders.js over the same folder ──

#[test]
fn differential_against_the_js_module() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let s = setup();
    let a = "0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73";
    std::fs::create_dir_all(s.root.join("sub/deep")).unwrap();
    for i in 1..=15 { write(&s.root.join(format!("seq{i}.gb")), &gb(&format!("s{i}"), &"ACGT".repeat(i))); }
    write(&s.root.join("seq3 (conflicted copy).gb"), &gb("s3", "ACGTACGTACGT"));
    write(&s.root.join("withid.gb"), &gb_id("withid", "ACGTAC", Some(a)));
    write(&s.root.join("sub/copy of withid.gb"), &gb_id("withid", "ACGTAC", Some(a)));
    write(&s.root.join("sub/deep/z.fa"), ">z\nACGTACGT\n");
    write(&s.root.join("notes.txt"), "x");
    write(&s.root.join("Upper.GB"), &gb("up", "ACGT"));
    write(&s.root.join("seq5-DESKTOP-QX7P1.gb"), &gb("s5", "ACGTACGTACGTACGTACGT"));
    let jsdata = s.t.join("jsdata");
    std::fs::create_dir_all(&jsdata).unwrap();
    let script = format!(r#"
const fs=require('fs'),path=require('path');
const rootsLib=require(ROOT+'/electron/roots.js'), folders=require(ROOT+'/electron/folders.js');
const data={data:?}, root={root:?}; let n=0;
const roots=rootsLib.create({{file:path.join(data,'roots.json'),mintId:()=>'id'+(++n)}}).load(); const r=roots.addFolder(root);
const svc=folders.create({{roots,userData:()=>data,deviceId:()=>'abcd1234ffff',emit(){{}},saveEvery:0,isNetwork:async()=>false}});
(async()=>{{
 const out={{}};
 const top=await svc.listDir(r.rootId,'',null); out.top=top.entries.map(e=>[e.name,e.rel,e.kind,e.size,e.conflict||null]); out.total=top.total;
 const sub=await svc.listDir(r.rootId,'sub',null); out.sub=sub.entries.map(e=>e.rel);
 await svc.indexReady(r.rootId);
 out.details=await svc.details(r.rootId,['seq1.gb','withid.gb','sub/copy of withid.gb','sub/deep/z.fa','Upper.GB']);
 out.find=svc.find(r.rootId,'withid').matches; out.conflicts=svc.conflicts(r.rootId); out.dups=svc.duplicates(r.rootId).sort();
 out.ids=svc.entriesWithId({a:?}).map(x=>[x.rel,x.ft]).sort();
 svc.flush(); svc.closeAll();
 const cache=fs.readdirSync(path.join(data,'cache')); out.cache=fs.readFileSync(path.join(data,'cache',cache[0]),'utf8').split('\n').slice(1).filter(Boolean).sort();
 console.log(JSON.stringify(out));
}})();
"#, data = jsdata.to_string_lossy(), root = s.root.to_string_lossy(), a = a);
    let js: Value = serde_json::from_str(node(&script, s.t.p()).unwrap().trim()).unwrap();
    let top = s.svc.list_dir(&s.root_id, "", None);
    let top_rows: Vec<Value> = top.entries.iter().map(|e| json!([e["name"], e["rel"], e["kind"], e["size"], e.get("conflict").cloned().unwrap_or(Value::Null)])).collect();
    assert_eq!(js["top"], json!(top_rows));
    assert_eq!(js["total"], json!(top.total));
    assert_eq!(js["sub"], json!(s.svc.list_dir(&s.root_id, "sub", None).entries.iter().map(|e| e["rel"].clone()).collect::<Vec<_>>()));
    s.svc.index_ready(&s.root_id);
    let det = s.svc.details(&s.root_id, &["seq1.gb".into(), "withid.gb".into(), "sub/copy of withid.gb".into(), "sub/deep/z.fa".into(), "Upper.GB".into()]);
    let mut jd: Vec<Value> = js["details"].as_array().unwrap().clone();
    let mut rd = det;
    jd.sort_by_key(|v| v["rel"].to_string());
    rd.sort_by_key(|v| v["rel"].to_string());
    assert_eq!(Value::Array(jd), Value::Array(rd));
    assert_eq!(js["find"], json!(s.svc.find(&s.root_id, "withid", None).0));
    assert_eq!(js["conflicts"], json!(s.svc.conflicts(&s.root_id)));
    let mut dups = s.svc.duplicates(&s.root_id);
    dups.sort();
    assert_eq!(js["dups"], json!(dups));
    let mut ids: Vec<Value> = s.svc.entries_with_id(a).iter().map(|x| json!([x.rel, x.ft as i64])).collect();
    ids.sort_by_key(|v| v.to_string());
    assert_eq!(js["ids"], Value::Array(ids));
    s.svc.flush();
    let cache = std::fs::read_dir(s.data.join("cache")).unwrap().flatten().next().unwrap().path();
    let mut lines: Vec<String> = std::fs::read_to_string(cache).unwrap().lines().skip(1).filter(|l| !l.is_empty()).map(String::from).collect();
    lines.sort();
    // the JS wrote the same files with the same stamps (the same folder); compare as values so key order does not matter
    let to_vals = |v: Vec<String>| -> Vec<Value> { v.iter().map(|l| serde_json::from_str(l).unwrap()).collect() };
    let jl: Vec<String> = js["cache"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    let (mut a_, mut b_) = (to_vals(jl), to_vals(lines));
    a_.sort_by_key(|v| v["rel"].to_string());
    b_.sort_by_key(|v| v["rel"].to_string());
    assert_eq!(a_, b_);
}
