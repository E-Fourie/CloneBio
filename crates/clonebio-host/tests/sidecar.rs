//! Port of the host cases of test/sidecar.test.js (the canonical-record and hostile-JSON cases belong to clonebio-store) and the named
//! versions cases of test/versions.test.js (R-36, R-37), plus a differential test against the JS module.
mod common;
use clonebio_host::fsutil::sha256 as sha;
use clonebio_host::portable::PathMap;
use clonebio_host::roots::Roots;
use clonebio_host::sidecar::*;
use clonebio_store::sidecar as SC;
use common::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const A: &str = "0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73";
const B: &str = "0192f4a9-1111-7a52-b8d4-5e0c1f2a9b74";

fn gbtext(name: &str, id: Option<&str>) -> String { format!("LOCUS {name}\nACGT\n{}", id.unwrap_or("")) }

struct S { t: Tmp, root: PathBuf, host: SidecarHost, clock: clonebio_host::platform::ManualClock, seen: Arc<Mutex<Vec<PathBuf>>>, hidden: Arc<Mutex<Vec<PathBuf>>> }

fn setup(os: &str) -> S {
    let t = Tmp::new("side");
    let root = t.join("lab");
    std::fs::create_dir_all(&root).unwrap();
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    let (p, clock) = platform(t.p(), os, 1_700_000_000_000.0);
    let p = p.with_ids(move || { let k = n2.fetch_add(1, Ordering::SeqCst) + 1; format!("0192f4a8-{:04}-7a52-b8d4-5e0c1f2a9b{:02}", 1000 + k, k) });
    let roots = Roots::new(&t.join("userData/roots.json"), || "r1".into(), PathMap::identity());
    roots.load();
    roots.add_folder(&root);
    let seen = Arc::new(Mutex::new(vec![]));
    let hidden = Arc::new(Mutex::new(vec![]));
    let (s2, h2) = (seen.clone(), hidden.clone());
    let host = SidecarHost::new(&roots, &p).with_hide(move |d| h2.lock().unwrap().push(d.to_path_buf())).with_on_records(move |d| s2.lock().unwrap().push(d.to_path_buf()));
    S { t, root, host, clock, seen, hidden }
}
impl S { fn tick(&self) { self.clock.advance(1000.0) } }

fn names(p: &Path) -> Vec<String> { let mut v: Vec<String> = std::fs::read_dir(p).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }

#[test]
fn nothing_is_made_by_looking() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let before = tree(&s.root);
    let loc = s.host.locate(&s.root.join("a.gb")).unwrap();
    assert!(!loc.exists);
    assert!(s.host.list(&loc.dir).records.is_empty());
    assert!(s.host.for_owner(&loc.dir, &who(Some(A), None)).0.is_empty());
    assert_eq!(s.host.touch_anchor(&loc.dir, &who(Some(A), None), &json!({ "lastRelPath": "a.gb", "lastSha256": sha(b"x") })).unwrap(), None);
    assert_eq!(tree(&s.root), before);
    assert!(!s.root.join(".clonebio").exists());
    let outside = s.t.join("elsewhere.gb");
    std::fs::write(&outside, "x").unwrap();
    assert!(s.host.locate(&outside).is_none());
}

#[test]
fn the_first_attachment_makes_the_folder_and_asks_for_it_to_be_hidden_on_windows() {
    let s = setup("win32");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    let dir = s.root.join(".clonebio");
    assert_eq!(*s.hidden.lock().unwrap(), vec![clonebio_host::fsutil::real(&s.root).join(".clonebio")]);
    assert_eq!(names(&dir), vec![".gitignore", "README.txt", "objects", "records", "sidecar.json", "tmp"]);
    assert_eq!(names(&dir.join("records")), vec!["anchor", "attachment", "history", "note", "run", "version"]);
    assert_eq!(std::fs::read_to_string(dir.join(".gitignore")).unwrap(), "cache/\ntmp/\n");
    assert!(std::fs::read_to_string(dir.join("README.txt")).unwrap().contains("What is safe to delete"));
    let info = SC::parse_strict(&std::fs::read_to_string(dir.join("sidecar.json")).unwrap()).unwrap();
    assert_eq!((info["kind"].as_str(), info["schema"].as_i64(), info["minReaderSchema"].as_i64()), (Some("sidecar"), Some(1), Some(1)));
    let id = info["sidecarId"].as_str().unwrap();
    assert!(id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'));
    assert!(s.host.ensure(loc, None).unwrap().exists, "a second call leaves it as it is");
    assert_eq!(s.hidden.lock().unwrap().len(), 1);
}

#[test]
fn a_folder_that_cannot_be_made_refuses_cleanly_and_leaves_nothing_behind() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let in_the_way = s.root.join(".clonebio");
    std::fs::write(&in_the_way, "a file, so no folder of that name can be made here").unwrap();
    let loc = s.host.locate(&s.root.join("a.gb")).unwrap();
    assert_eq!(s.host.ensure(loc, None).unwrap_err().reason.as_deref(), Some("failed"));
    assert!(in_the_way.is_file(), "what stood in the way is untouched");
}

#[cfg(unix)]
#[test]
fn a_read_only_folder_is_refused_as_read_only() {
    use std::os::unix::fs::PermissionsExt;
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    std::fs::set_permissions(&s.root, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::create_dir(s.root.join("probe")).is_ok() {
        std::fs::remove_dir(s.root.join("probe")).unwrap();
        std::fs::set_permissions(&s.root, std::fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("running as the superuser: skipped");
        return;
    }
    let r = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None);
    std::fs::set_permissions(&s.root, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(r.unwrap_err().reason.as_deref(), Some("readonly"));
    assert!(!s.root.join(".clonebio").exists());
}

#[test]
fn notes_and_attachments_are_stored_by_hash_once_found_again_and_verified_when_read() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    let gel = s.t.join("gel-2026-11-09.tif");
    std::fs::write(&gel, format!("II*\0 pretend gel photo {}", "x".repeat(5000))).unwrap();
    let (owner, _, _) = s.host.owner_for(&loc, &s.root.join("a.gb"), Some(A), "ignored");
    assert_eq!(owner, json!({ "id": A }));
    s.tick();
    let a1 = s.host.add_attachment(&loc.dir, &owner, &gel, "Colony PCR gel").unwrap();
    let a2 = s.host.add_attachment(&loc.dir, &owner, &gel, "Same photo again").unwrap();
    let n1 = s.host.add_note(&loc.dir, &owner, "", "Clone 3 is correct.\nSequenced both ends.").unwrap();
    assert_eq!(a1["sha256"], a2["sha256"]);
    let sh = a1["sha256"].as_str().unwrap().to_string();
    assert_eq!(names(&loc.dir.join("objects").join(&sh[..2])).len(), 1, "the same bytes are stored once");
    assert_eq!(names(&loc.dir.join("records/attachment")).len(), 2);
    assert_eq!((a1["fileName"].as_str(), a1["mime"].as_str(), a1["size"].as_u64()), (Some("gel-2026-11-09.tif"), Some("image/tiff"), Some(std::fs::metadata(&gel).unwrap().len())));
    assert_eq!(n1["label"], "Clone 3 is correct.");
    assert!(names(&loc.dir.join("tmp")).is_empty(), "nothing left in the work folder");
    assert_eq!(s.host.for_owner(&loc.dir, &who(Some(A), None)).0.len(), 3);
    assert_eq!(s.host.for_owner(&loc.dir, &who(Some(B), None)).0.len(), 0, "another sequence sees none of it");
    let (_, bytes) = s.host.read_attachment(&loc.dir, a1["id"].as_str().unwrap()).unwrap();
    assert_eq!(sha(&bytes), sh);
    // a flipped byte is caught
    let obj = loc.dir.join("objects").join(&sh[..2]).join(&sh);
    let mut b = std::fs::read(&obj).unwrap();
    b[10] ^= 0xff;
    std::fs::write(&obj, b).unwrap();
    assert!(s.host.read_attachment(&loc.dir, a1["id"].as_str().unwrap()).unwrap_err().message.contains("does not match its hash"));
    let live = |_: &Value| true;
    let (rep, _) = s.host.report(&loc, Some(&live));
    assert!(rep.problems.iter().any(|p| p["text"].as_str().unwrap().contains("do not match their hash")));
    // a record written again is the same bytes, so nothing is touched
    let f = loc.dir.join("records/note").join(format!("{}.json", n1["id"].as_str().unwrap()));
    let m0 = std::fs::metadata(&f).unwrap().modified().unwrap();
    let h0 = sha(&std::fs::read(&f).unwrap());
    std::thread::sleep(std::time::Duration::from_millis(15));
    s.host.put_record(&loc.dir, &SC::parse_strict(&std::fs::read_to_string(&f).unwrap()).unwrap()).unwrap();
    assert_eq!((std::fs::metadata(&f).unwrap().modified().unwrap(), sha(&std::fs::read(&f).unwrap())), (m0, h0));
    assert!(s.host.add_note(&loc.dir, &owner, "", "   ").unwrap_err().message.contains("needs some text"));
    assert!(s.host.add_attachment(&loc.dir, &owner, &s.t.join("missing.tif"), "").is_err());
    assert!(names(&loc.dir.join("tmp")).is_empty());
}

#[test]
fn a_file_with_no_identifier_is_known_by_its_content() {
    let s = setup("darwin");
    let fa = s.root.join("plain.fa");
    std::fs::write(&fa, ">seq\nACGTACGTAC\n").unwrap();
    let loc = s.host.ensure(s.host.locate(&fa).unwrap(), None).unwrap();
    let h = sha(&std::fs::read(&fa).unwrap());
    let (owner, _, weak) = s.host.owner_for(&loc, &fa, None, &h);
    assert!(weak);
    assert_eq!(owner, json!({ "path": "plain.fa", "sha256": h }));
    s.host.add_note(&loc.dir, &owner, "N", "a note on a plain file").unwrap();
    std::fs::create_dir(s.root.join("sub")).unwrap();
    let moved = s.root.join("sub/moved.fa");
    std::fs::rename(&fa, &moved).unwrap();
    let (_, w, _) = s.host.owner_for(&loc, &moved, None, &h);
    assert_eq!(s.host.for_owner(&loc.dir, &w).0.len(), 1, "moved, not edited: found");
    std::fs::write(&moved, ">seq\nACGTACGTACGG\n").unwrap();
    assert_eq!(s.host.for_owner(&loc.dir, &who(None, Some(&sha(&std::fs::read(&moved).unwrap())))).0.len(), 0, "edited and moved: not followed");
    assert_eq!(s.host.locate(&moved).unwrap().dir, loc.dir, "a file in a sub-folder uses the folder at the top");
}

#[test]
fn strays_hostile_and_newer_records_are_listed_and_kept_and_a_newer_folder_is_never_written() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    let notes = loc.dir.join("records/note");
    let owner = json!({ "id": A });
    let good = s.host.add_note(&loc.dir, &owner, "ok", "fine").unwrap();
    std::fs::write(notes.join("x (conflicted copy).json"), SC::canonical(&good)).unwrap();
    std::fs::write(notes.join("0192f4a8-9999-7a52-b8d4-5e0c1f2a9b99.json"), "{\"kind\":\"note\",\"kind\":\"note\"}").unwrap();
    std::fs::write(notes.join("0192f4a8-9998-7a52-b8d4-5e0c1f2a9b98.json"), "{\"__proto__\":{\"polluted\":true}}").unwrap();
    std::fs::write(notes.join("0192f4a8-9997-7a52-b8d4-5e0c1f2a9b97.json"), json!({ "kind": "note", "schema": 7, "id": "0192f4a8-9997-7a52-b8d4-5e0c1f2a9b97", "future": "x" }).to_string()).unwrap();
    std::fs::write(notes.join("0192f4a8-9996-7a52-b8d4-5e0c1f2a9b96.json"), SC::canonical(&good)).unwrap();
    let before = tree(&loc.dir);
    let l = s.host.list(&loc.dir);
    assert_eq!(l.strays, vec!["note/x (conflicted copy).json"]);
    assert_eq!(l.records.iter().filter(|x| x.record.get("newer").is_none()).count(), 1, "only the good one is a record");
    let has = |re: &str| l.problems.iter().any(|p| p["text"].as_str().unwrap().contains(re));
    assert!(has("twice") && has("not allowed") && has("newer CloneBio") && has("name is not its identifier"), "{:?}", l.problems);
    assert_eq!(s.host.for_owner(&loc.dir, &who(Some(A), None)).0.iter().map(|x| x["id"].clone()).collect::<Vec<_>>(), vec![good["id"].clone()]);
    assert_eq!(tree(&loc.dir), before, "listing changed nothing");
    std::fs::write(loc.dir.join("sidecar.json"), json!({ "kind": "sidecar", "schema": 5, "sidecarId": "x" }).to_string()).unwrap();
    assert_eq!(s.host.add_note(&loc.dir, &owner, "", "more").unwrap_err().reason.as_deref(), Some("newer"));
    assert!(!tree(&loc.dir).values().any(|v| v.contains("more")));
}

#[test]
fn the_place_marker_exists_only_for_a_sequence_with_records_and_is_rewritten_only_when_it_changed() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    let facts = json!({ "lastRelPath": "a.gb", "lastSha256": sha(b"one"), "label": "a" });
    let w = who(Some(A), None);
    assert_eq!(s.host.touch_anchor(&loc.dir, &w, &facts).unwrap(), None, "no records yet, no marker");
    assert!(names(&loc.dir.join("records/anchor")).is_empty());
    s.host.add_note(&loc.dir, &json!({ "id": A }), "", "x").unwrap();
    s.tick();
    let first = s.host.touch_anchor(&loc.dir, &w, &facts).unwrap().unwrap();
    assert_eq!(first["id"], A);
    let f = loc.dir.join("records/anchor").join(format!("{A}.json"));
    let m0 = std::fs::metadata(&f).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(15));
    s.tick();
    s.host.touch_anchor(&loc.dir, &w, &facts).unwrap();
    assert_eq!(std::fs::metadata(&f).unwrap().modified().unwrap(), m0, "nothing changed: the file is left alone");
    s.host.touch_anchor(&loc.dir, &w, &json!({ "lastRelPath": "moved/a.gb", "lastSha256": sha(b"two") })).unwrap();
    let a = s.host.anchor_of(&loc.dir, A).unwrap();
    assert_eq!((a["lastRelPath"].clone(), a["firstSeen"].clone()), (json!("moved/a.gb"), first["firstSeen"].clone()), "the first sighting is kept");
}

#[test]
fn a_copy_with_its_own_identifier_can_take_copies_of_the_notes_and_attachments() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    s.host.add_note(&loc.dir, &json!({ "id": A }), "", "note on the original").unwrap();
    let f = s.t.join("p.png");
    std::fs::write(&f, "png bytes").unwrap();
    s.host.add_attachment(&loc.dir, &json!({ "id": A }), &f, "").unwrap();
    assert!(s.host.has_records(&loc.dir, A));
    assert!(!s.host.has_records(&loc.dir, B));
    assert_eq!(s.host.copy_records(&loc.dir, A, B).unwrap(), 2);
    assert_eq!(s.host.for_owner(&loc.dir, &who(Some(B), None)).0.len(), 2);
    assert_eq!(s.host.for_owner(&loc.dir, &who(Some(A), None)).0.len(), 2, "the original keeps its own");
    assert_eq!(names(&loc.dir.join("objects").join(&sha(b"png bytes")[..2])).len(), 1, "the bytes are still stored once");
}

#[test]
fn the_report_counts_lists_orphans_and_removing_them_goes_to_the_trash() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    s.host.add_note(&loc.dir, &json!({ "id": A }), "kept", "alive").unwrap();
    let gone = s.host.add_note(&loc.dir, &json!({ "id": B }), "lonely", "its sequence was deleted").unwrap();
    std::fs::write(loc.dir.join("records/note/stray.json"), "{}").unwrap();
    let live = |o: &Value| o["id"] == A;
    let (rep, _) = s.host.report(&loc, Some(&live));
    assert_eq!(Value::Object(rep.counts.clone()), json!({ "attachment": 0, "note": 2, "run": 0, "anchor": 0, "version": 0, "history": 0 }));
    let gone_file = format!("note/{}.json", gone["id"].as_str().unwrap());
    assert_eq!(rep.orphans.iter().map(|o| o["file"].clone()).collect::<Vec<_>>(), vec![json!(gone_file)]);
    assert!(rep.lines.iter().any(|l| l.starts_with("2 notes")) && rep.lines.iter().any(|l| l.contains("1 item whose sequence is gone")) && rep.lines.iter().any(|l| l.contains("1 file that is not a record")));
    let trashed = Mutex::new(vec![]);
    let tr = |p: &Path| -> std::io::Result<()> { trashed.lock().unwrap().push(p.to_path_buf()); std::fs::remove_file(p) };
    assert_eq!(s.host.remove_orphans(&loc.dir, &rep.orphans, Some(&tr)), 1);
    assert_eq!(*trashed.lock().unwrap(), vec![loc.dir.join("records/note").join(format!("{}.json", gone["id"].as_str().unwrap()))]);
    assert!(loc.dir.join("records/note/stray.json").exists(), "a stray is never removed");
    let no = |_: &Path| -> std::io::Result<()> { Err(std::io::Error::other("no")) };
    assert_eq!(s.host.remove_orphans(&loc.dir, &[json!({ "file": "../../../etc/passwd" }), json!({ "file": "note/stray.json" })], Some(&no)), 0, "only record names can be removed");
}

#[test]
fn the_sidecar_is_safe_to_delete() {
    let s = setup("darwin");
    let f = s.root.join("a.gb");
    std::fs::write(&f, gbtext("a", Some(A))).unwrap();
    let h = sha(&std::fs::read(&f).unwrap());
    let mut loc = s.host.ensure(s.host.locate(&f).unwrap(), None).unwrap();
    s.host.add_note(&loc.dir, &json!({ "id": A }), "", "x").unwrap();
    std::fs::remove_dir_all(&loc.dir).unwrap();
    assert_eq!(sha(&std::fs::read(&f).unwrap()), h, "the sequence file is unaffected");
    loc = s.host.locate(&f).unwrap();
    assert!(!loc.exists);
    assert!(s.host.for_owner(&loc.dir, &who(Some(A), None)).0.is_empty(), "nothing to list, nothing fails");
    loc = s.host.ensure(loc, None).unwrap();
    assert_eq!(names(&loc.dir), vec![".gitignore", "README.txt", "objects", "records", "sidecar.json", "tmp"], "made again");
}

#[test]
fn the_records_have_their_own_watcher() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    // ensure registered the watcher; nothing changed since, so a poll says nothing
    assert!(s.host.poll().is_empty());
    assert!(s.host.watch(&loc.root_path, None), "already watching");
    s.host.add_note(&loc.dir, &json!({ "id": A }), "", "from another machine").unwrap();
    assert_eq!(s.host.poll(), vec![loc.root_path.clone()]);
    assert_eq!(s.seen.lock().unwrap().len(), 1);
    assert!(s.host.poll().is_empty(), "heard once");
    s.host.unwatch_all();
    assert!(!s.host.watch(&loc.root_path, None));
}

// R-36 / R-37 of test/versions.test.js: named versions live in the sidecar, by hash.
#[test]
fn named_versions_are_stored_once_by_hash_verified_and_listed_with_the_sequence() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    let owner = json!({ "id": A });
    let text = gb("a", "ACGTACGT", false, vec![feat("CDS", 1, 6, "x")]);
    let v1 = s.host.add_version(&loc.dir, &owner, &NamedVersion { name: "  Before the digest ".into(), text: text.clone(), note: Some("n".into()), length: 8.0, features: 1.0 }).unwrap();
    let v2 = s.host.add_version(&loc.dir, &owner, &NamedVersion { name: "Same text, second name".into(), text: text.clone(), ..Default::default() }).unwrap();
    assert_eq!(v1["name"], "Before the digest");
    assert_eq!(v1["sha256"], v2["sha256"]);
    assert_eq!(v1["format"], "genbank");
    assert_eq!((v1["length"].clone(), v1["features"].clone(), v1["note"].clone()), (json!(8), json!(1), json!("n")));
    assert!(v2.get("note").is_none());
    let sh = v1["sha256"].as_str().unwrap();
    assert_eq!(names(&loc.dir.join("objects").join(&sh[..2])).len(), 1, "stored once");
    let (rec, back) = s.host.read_version(&loc.dir, v1["id"].as_str().unwrap()).unwrap();
    assert_eq!((rec["name"].clone(), back.clone()), (json!("Before the digest"), text));
    assert_eq!(s.host.for_owner(&loc.dir, &who(Some(A), None)).0.iter().filter(|r| r["kind"] == "version").count(), 2);
    assert!(s.host.add_version(&loc.dir, &owner, &NamedVersion { name: "  ".into(), text: "x".into(), ..Default::default() }).unwrap_err().message.contains("needs a name"));
    assert!(s.host.add_version(&loc.dir, &owner, &NamedVersion { name: "n".into(), text: "".into(), ..Default::default() }).unwrap_err().message.contains("nothing to keep"));
    // a flipped byte is caught
    let obj = loc.dir.join("objects").join(&sh[..2]).join(sh);
    let mut b = std::fs::read(&obj).unwrap();
    b[3] ^= 0xff;
    std::fs::write(&obj, b).unwrap();
    assert!(s.host.read_version(&loc.dir, v1["id"].as_str().unwrap()).unwrap_err().message.contains("does not match its hash"));
    // history: one record per sequence, replaced in place
    let step = |id: i64| json!({ "id": id, "label": "x", "kind": "edit", "at": 1, "patch": { "seq": null, "set": {} } });
    let bad = s.host.save_history(&loc.dir, &owner, &HistoryIn { ops: vec![json!({ "op": "a" })], at: 1.0, seq_sha256: None }).unwrap_err();
    assert!(bad.message.contains("history could not be kept") && bad.message.contains("a step that is not one"), "{}", bad.message);
    let h1 = s.host.save_history(&loc.dir, &owner, &HistoryIn { ops: vec![step(1)], at: 1.0, seq_sha256: None }).unwrap();
    s.tick();
    let h2 = s.host.save_history(&loc.dir, &owner, &HistoryIn { ops: vec![step(1), step(2)], at: 2.0, seq_sha256: None }).unwrap();
    assert_eq!(h1["id"], h2["id"], "saving again replaces the steps in the same record");
    assert_eq!(h1["created"], h2["created"]);
    assert_eq!(names(&loc.dir.join("records/history")).len(), 1);
    assert_eq!(s.host.load_history(&loc.dir, &who(Some(A), None)).unwrap()["ops"].as_array().unwrap().len(), 2);
    assert!(s.host.load_history(&loc.dir, &who(Some(B), None)).is_none());
    assert!(s.host.save_history(&loc.dir, &owner, &HistoryIn::default()).unwrap_err().message.contains("no steps"));
}

#[test]
fn remove_attachment_keeps_shared_bytes_until_the_last_record_goes() {
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), gbtext("a", Some(A))).unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    let f = s.t.join("p.png");
    std::fs::write(&f, "png bytes").unwrap();
    let a1 = s.host.add_attachment(&loc.dir, &json!({ "id": A }), &f, "").unwrap();
    let a2 = s.host.add_attachment(&loc.dir, &json!({ "id": A }), &f, "").unwrap();
    let r1 = s.host.remove_attachment(&loc.dir, a1["id"].as_str().unwrap(), None).unwrap();
    assert!(r1.removed && !r1.bytes_removed);
    let r2 = s.host.remove_attachment(&loc.dir, a2["id"].as_str().unwrap(), None).unwrap();
    assert!(r2.bytes_removed);
    assert_eq!(r2.file_name, "p.png");
    assert!(SidecarHost::is_viewable("x.PNG") && !SidecarHost::is_viewable("x.ab1") && !SidecarHost::is_viewable("noext"));
}

#[test]
fn differential_against_the_js_module() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let script = r#"
const fs=require('fs'),path=require('path');
const rootsLib=require(ROOT+'/electron/roots.js'), side=require(ROOT+'/electron/sidecar-host.js');
const base=process.cwd(), root=path.join(base,'lab'); fs.mkdirSync(root); fs.mkdirSync(path.join(base,'data'));
let n=0,t=1700000000000;
const mintId=()=>{n++;return '0192f4a8-'+String(1000+n).padStart(4,'0')+'-7a52-b8d4-5e0c1f2a9b'+String(n).padStart(2,'0');};
const roots=rootsLib.create({file:path.join(base,'data','roots.json'),mintId:()=>'r1'}).load(); roots.addFolder(root);
const host=side.create({roots,now:()=>t,mintId,platform:'darwin'});
const A='0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73',B='0192f4a9-1111-7a52-b8d4-5e0c1f2a9b74';
fs.writeFileSync(path.join(root,'a.gb'),'LOCUS a\nACGT\n');
(async()=>{
const loc=host.ensure(host.locate(path.join(root,'a.gb')));
const gel=path.join(base,'gel.tif'); fs.writeFileSync(gel,'II* gel '+'x'.repeat(3000));
const o={id:A};
const out={};
out.a1=await host.addAttachment(loc.dir,o,gel,'Gel'); t+=1000;
out.n1=host.addNote(loc.dir,o,'','First line\nsecond'); t+=1000;
out.v1=host.addVersion(loc.dir,o,{name:' Named ',text:'LOCUS v\n',note:'why',length:8,features:2}); t+=1000;
out.h=host.saveHistory(loc.dir,o,{ops:[{id:1,label:'x',kind:'edit',at:1,patch:{seq:null,set:{}}}],at:1,seqSha256:'a'.repeat(64)}); t+=1000;
out.anchor=host.touchAnchor(loc.dir,{id:A},{lastRelPath:'a.gb',lastSha256:'b'.repeat(64),label:'a'}); t+=1000;
out.copied=host.copyRecords(loc.dir,A,B);
out.items=host.forOwner(loc.dir,{id:A}).items.length;
const rep=host.report(loc,ow=>ow.id===A);
out.rep={lines:rep.lines,counts:rep.counts};
console.log(JSON.stringify(out));
})();
"#;
    let t_js = Tmp::new("side-js");
    let js: Value = serde_json::from_str(node(script, t_js.p()).unwrap().trim()).unwrap();
    // the same steps in Rust
    let s = setup("darwin");
    std::fs::write(s.root.join("a.gb"), "LOCUS a\nACGT\n").unwrap();
    let loc = s.host.ensure(s.host.locate(&s.root.join("a.gb")).unwrap(), None).unwrap();
    let gel = s.t.join("gel.tif");
    std::fs::write(&gel, format!("II* gel {}", "x".repeat(3000))).unwrap();
    let o = json!({ "id": A });
    let a1 = s.host.add_attachment(&loc.dir, &o, &gel, "Gel").unwrap();
    s.tick();
    let n1 = s.host.add_note(&loc.dir, &o, "", "First line\nsecond").unwrap();
    s.tick();
    let v1 = s.host.add_version(&loc.dir, &o, &NamedVersion { name: " Named ".into(), text: "LOCUS v\n".into(), note: Some("why".into()), length: 8.0, features: 2.0 }).unwrap();
    s.tick();
    let h = s.host.save_history(&loc.dir, &o, &HistoryIn { ops: vec![json!({ "id": 1, "label": "x", "kind": "edit", "at": 1, "patch": { "seq": null, "set": {} } })], at: 1.0, seq_sha256: Some("a".repeat(64)) }).unwrap();
    s.tick();
    let anchor = s.host.touch_anchor(&loc.dir, &who(Some(A), None), &json!({ "lastRelPath": "a.gb", "lastSha256": "b".repeat(64), "label": "a" })).unwrap().unwrap();
    s.tick();
    let copied = s.host.copy_records(&loc.dir, A, B).unwrap();
    let live = |ow: &Value| ow["id"] == A;
    let (rep, _) = s.host.report(&loc, Some(&live));
    assert_eq!(js["copied"].as_u64().unwrap() as usize, copied);
    assert_eq!(js["items"].as_u64().unwrap() as usize, s.host.for_owner(&loc.dir, &who(Some(A), None)).0.len());
    assert_eq!(js["rep"]["lines"], json!(rep.lines));
    assert_eq!(js["rep"]["counts"], Value::Object(rep.counts));
    // the JS and the Rust mint the same identifiers in the same order, and the clock steps are the same, so the records match whole
    for (k, r) in [("a1", &a1), ("n1", &n1), ("v1", &v1), ("h", &h), ("anchor", &anchor)] {
        assert_eq!(&js[k], r, "{k}");
    }
    // the stored files are byte for byte the same
    let jd = t_js.p().join("lab/.clonebio");
    let (a, b) = (tree(&loc.dir), tree(&jd));
    let keep = |m: std::collections::BTreeMap<String, String>| m.into_iter().filter(|(k, _)| k != "sidecar.json").collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(keep(a), keep(b));
}
