//! The file handling of main:electron/main.js. main.js cannot be loaded without Electron, so there is no differential run here: the
//! pieces it calls (savefile, drafts, idpatch, diskstamp) are differential-tested in their own files, and these tests pin the flow
//! (what is asked, in what order, what ends up on disk) from reading main.js.
mod common;
use clonebio_host::app::*;
use clonebio_host::dialogs::{Asked, ScriptedDialogs};
use clonebio_host::drafts::DraftHost;
use clonebio_host::platform::{ManualClock, Platform};
use clonebio_host::portable::PathMap;
use clonebio_host::roots::Roots;
use common::*;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Fx { t: Tmp, p: Platform, clock: ManualClock, app: App, d: Arc<ScriptedDialogs> }

fn fx() -> Fx {
    let t = Tmp::new("app");
    let (p, clock) = platform(t.p(), "linux", 1_700_000_000_000.0);
    let n = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let p = p.with_ids(move || format!("id{}", n.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let roots = Roots::for_platform(&p, PathMap::identity());
    roots.load();
    let drafts = Arc::new(DraftHost::new(&p));
    let d = Arc::new(ScriptedDialogs::new());
    let app = App::new(&p, roots, None, drafts, d.clone(), PathMap::identity());
    Fx { t, p, clock, app, d }
}

fn put(p: &Path, s: &[u8]) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, s).unwrap() }
fn sreq(path: &Path, text: &str) -> SaveReq { SaveReq { path: Some(path.to_path_buf()), text: Some(text.into()), ..Default::default() } }
fn boxes(d: &ScriptedDialogs) -> Vec<clonebio_host::dialogs::MessageBox> { d.asked().into_iter().filter_map(|a| if let Asked::MessageBox(b) = a { Some(b) } else { None }).collect() }

#[test]
fn read_path_reads_grants_and_remembers() {
    let f = fx();
    let p = f.t.join("in/a.gb");
    put(&p, b"LOCUS x\r\n");
    let o = f.app.read_path(&p);
    assert_eq!(o.name, "a.gb");
    assert_eq!(o.bytes.as_deref(), Some(&b"LOCUS x\r\n"[..]));
    assert!(o.error.is_none());
    assert!(f.app.granted(&p));
    // it stays allowed after a restart: roots.json holds it
    let again = Roots::for_platform(&f.p, PathMap::identity());
    again.load();
    assert!(again.allows(&p));
    let st = f.app.disk_state(&p).unwrap();
    assert_eq!(st.style.as_ref().unwrap().eol, "\r\n");
    assert_eq!(st.stamp.size, 9.0);
    assert_eq!(f.app.recent(), vec![p.to_string_lossy().to_string()]);
}

#[test]
fn read_path_errors() {
    let f = fx();
    let dir = f.t.join("d.gb");
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(f.app.read_path(&dir).error.as_deref(), Some("This is not a file."));
    assert_eq!(f.app.read_path(&f.t.join("none.gb")).error.as_deref(), Some("Could not read this file."));
    assert!(!f.app.granted(&dir));
    assert_eq!(MAX_FILE_BYTES, 200 * 1024 * 1024);
}

#[test]
fn reopen_only_granted_files() {
    let f = fx();
    let p = f.t.join("x/a.gb");
    put(&p, b"x");
    let o = f.app.reopen(&p);
    assert_eq!(o.error.as_deref(), Some("This file is not one you opened."));
    f.app.roots.add_file(&p);
    assert!(f.app.reopen(&p).bytes.is_some());
}

#[test]
fn recent_list_rules() {
    let f = fx();
    for i in 0..12 { let p = f.t.join(&format!("r/f{i}.gb")); put(&p, b"x"); f.app.add_recent(&p); }
    let r = f.app.recent();
    assert_eq!(r.len(), MAX_RECENT);
    assert!(r[0].ends_with("f11.gb") && r[9].ends_with("f2.gb"));
    // a repeat moves to the front without a duplicate
    f.app.add_recent(&f.t.join("r/f5.gb"));
    let r = f.app.recent();
    assert!(r[0].ends_with("f5.gb") && r.len() == 10 && r.iter().filter(|x| x.ends_with("f5.gb")).count() == 1);
    // a file type the app does not open is not listed
    f.app.add_recent(&f.t.join("r/notes.pdf"));
    assert_eq!(f.app.recent().len(), 10);
    // kept in recent.json, JSON array of strings, and read back with the same filter
    let text = std::fs::read_to_string(f.p.user_data().join("recent.json")).unwrap();
    let v: Vec<String> = serde_json::from_str(&text).unwrap();
    assert_eq!(v, f.app.recent());
    let mut v2 = v.clone();
    v2.push("/x/bad.pdf".into());
    std::fs::write(f.p.user_data().join("recent.json"), serde_json::to_string(&v2).unwrap()).unwrap();
    f.app.load_recent();
    assert_eq!(f.app.recent(), v);
    std::fs::write(f.p.user_data().join("recent.json"), "not json").unwrap();
    f.app.load_recent();
    assert!(f.app.recent().is_empty());
    f.app.add_recent(&f.t.join("r/f1.gb"));
    f.app.clear_recent();
    assert!(f.app.recent().is_empty());
    assert_eq!(std::fs::read_to_string(f.p.user_data().join("recent.json")).unwrap(), "[]");
}

#[test]
fn argv_paths() {
    let mut f = fx();
    let a = f.t.join("a.gb");
    put(&a, b"x");
    put(&f.t.join("b.pdf"), b"x");
    let argv: Vec<String> = ["/app/clonebio", "", "-psn_0", &a.to_string_lossy(), &f.t.join("b.pdf").to_string_lossy(), &f.t.join("missing.gb").to_string_lossy()].iter().map(|s| s.to_string()).collect();
    assert_eq!(f.app.paths_from_argv(&argv), vec![a.clone()]);
    // a dev run has the runtime and the script first
    f.app.default_app = true;
    let argv2: Vec<String> = vec!["rt".into(), a.to_string_lossy().into(), a.to_string_lossy().into()];
    assert_eq!(f.app.paths_from_argv(&argv2).len(), 1);
}

#[test]
fn outbox_takes_pending_and_argv() {
    let f = fx();
    let a = f.t.join("a.gb");
    let b = f.t.join("b.fa");
    put(&a, b"x");
    put(&b, b"y");
    f.app.queue_pending(std::slice::from_ref(&a));
    let out = f.app.take_outbox(&["app".to_string(), b.to_string_lossy().into()]);
    assert_eq!(out.iter().map(|o| o.name.clone()).collect::<Vec<_>>(), vec!["a.gb", "b.fa"]);
    assert!(f.app.take_outbox(&[]).is_empty());
}

#[test]
fn save_keeps_the_files_line_ends_and_mark() {
    let f = fx();
    let p = f.t.join("s/a.gb");
    put(&p, b"\xEF\xBB\xBFLOCUS a\r\nORIGIN\r\n");
    f.app.read_path(&p);
    let r = f.app.save(&sreq(&p, "LOCUS b\nORIGIN\n")).unwrap().unwrap();
    assert_eq!((r.name.as_str(), r.format.as_str()), ("a.gb", "gbk"));
    assert_eq!(std::fs::read(&p).unwrap(), b"\xEF\xBB\xBFLOCUS b\r\nORIGIN\r\n");
    assert!(boxes(&f.d).is_empty());
    // and the next save is judged against what was just written: no conflict
    assert!(f.app.save(&sreq(&p, "LOCUS c\n")).unwrap().is_some());
    assert_eq!(std::fs::read(&p).unwrap(), b"\xEF\xBB\xBFLOCUS c\r\n");
}

#[test]
fn save_conflict_cancel_keeps_the_other_version() {
    let f = fx();
    let p = f.t.join("s/a.gb");
    put(&p, b"one\n");
    f.app.read_path(&p);
    std::fs::write(&p, b"theirs!\n").unwrap();
    f.d.answer_boxes(&[0]);
    assert!(f.app.save(&sreq(&p, "mine\n")).unwrap().is_none());
    assert_eq!(std::fs::read(&p).unwrap(), b"theirs!\n");
    let b = boxes(&f.d);
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].message, "\"a.gb\" was changed by another program since you opened it.");
    assert_eq!(b[0].buttons, vec!["Cancel", "Save a copy…", "Replace the file with my version"]);
    assert_eq!((b[0].default_id, b[0].cancel_id), (0, 2));
}

#[test]
fn save_conflict_replace_keeps_a_backup() {
    let f = fx();
    let p = f.t.join("s/a.gb");
    put(&p, b"one\n");
    f.app.read_path(&p);
    std::fs::write(&p, b"theirs!\n").unwrap();
    f.d.answer_boxes(&[2]);
    assert!(f.app.save(&sreq(&p, "mine\n")).unwrap().is_some());
    assert_eq!(std::fs::read(&p).unwrap(), b"mine\n");
    // the version that was there is in the backups folder
    let t = tree(&f.app.backup_dir());
    assert!(t.values().any(|v| v == "theirs!\n"), "{t:?}");
}

#[test]
fn save_conflict_copy_goes_to_the_save_dialog() {
    let f = fx();
    let p = f.t.join("s/a.gb");
    put(&p, b"one\n");
    f.app.read_path(&p);
    std::fs::write(&p, b"theirs!\n").unwrap();
    f.d.answer_boxes(&[1]);
    let copy = f.t.join("s/copy.gbk");
    f.d.saves.lock().unwrap().push_back(Some(copy.clone()));
    let r = f.app.save(&sreq(&p, "mine\n")).unwrap().unwrap();
    assert_eq!(r.path, copy);
    assert_eq!(std::fs::read(&copy).unwrap(), b"mine\n");
    assert_eq!(std::fs::read(&p).unwrap(), b"theirs!\n");
    assert!(f.app.granted(&copy), "a GenBank copy stays allowed");
    let saves: Vec<_> = f.d.asked().into_iter().filter_map(|a| if let Asked::Save(s) = a { Some(s) } else { None }).collect();
    assert_eq!(saves[0].default_path, "sequence.gb");
}

#[cfg(unix)]
#[test]
fn save_to_a_read_only_file_offers_a_copy() {
    use std::os::unix::fs::PermissionsExt;
    let f = fx();
    let p = f.t.join("s/a.gb");
    put(&p, b"one\n");
    f.app.read_path(&p);
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o444)).unwrap();
    f.d.answer_boxes(&[0]);
    assert!(f.app.save(&sreq(&p, "mine\n")).unwrap().is_none());
    let b = boxes(&f.d);
    assert_eq!(b[0].message, "\"a.gb\" is read-only.");
    assert_eq!(b[0].buttons, vec!["Cancel", "Save a copy…"]);
    assert_eq!(std::fs::read(&p).unwrap(), b"one\n");
}

#[test]
fn save_sequence_only_asks_first() {
    let f = fx();
    let p = f.t.join("s/a.fa");
    put(&p, b">a\nACGT\n");
    f.app.read_path(&p);
    let mut texts = std::collections::BTreeMap::new();
    texts.insert("fa".to_string(), ">a\nACGTT\n".to_string());
    texts.insert("gbk".to_string(), "LOCUS a\n".to_string());
    let q = SaveReq { path: Some(p.clone()), texts: Some(texts), loses: 2.0, ..Default::default() };
    f.d.answer_boxes(&[0]);
    assert!(f.app.save(&q).unwrap().is_none());
    assert_eq!(std::fs::read(&p).unwrap(), b">a\nACGT\n");
    let b = boxes(&f.d);
    assert_eq!(b[0].message, "Saving \"a.fa\" keeps only the sequence.");
    assert_eq!(b[0].detail, "2 annotations and primers would be lost. You can save as GenBank instead, which keeps them.");
    assert_eq!((b[0].default_id, b[0].cancel_id), (1, 0));
    // "Save the sequence only" writes it
    f.d.answer_boxes(&[2]);
    assert!(f.app.save(&q).unwrap().is_some());
    assert_eq!(std::fs::read(&p).unwrap(), b">a\nACGTT\n");
    // "Save as GenBank instead" goes to the dialog with GenBank first
    f.d.answer_boxes(&[1]);
    let g = f.t.join("s/a2.gb");
    f.d.saves.lock().unwrap().push_back(Some(g.clone()));
    let r = f.app.save(&q).unwrap().unwrap();
    assert_eq!((r.format.as_str(), r.path), ("gbk", g.clone()));
    assert_eq!(std::fs::read(&g).unwrap(), b"LOCUS a\n");
    let last = f.d.asked().into_iter().filter_map(|a| if let Asked::Save(s) = a { Some(s) } else { None }).next_back().unwrap();
    assert_eq!(last.filters[0].name, "GenBank (keeps annotations)");
    assert_eq!(last.default_path, "sequence.gb");
}

#[test]
fn save_nothing_and_unknown_path() {
    let f = fx();
    let e = f.app.save(&SaveReq::default()).unwrap_err();
    assert_eq!(e.message, "Nothing to save.");
    // a path that was never granted is not written to: the dialog is used instead
    let p = f.t.join("s/other.gb");
    put(&p, b"keep\n");
    let chosen = f.t.join("s/picked.gb");
    f.d.saves.lock().unwrap().push_back(Some(chosen.clone()));
    let r = f.app.save(&sreq(&p, "new\n")).unwrap().unwrap();
    assert_eq!(r.path, chosen);
    assert_eq!(std::fs::read(&p).unwrap(), b"keep\n");
    // cancelling the dialog is null
    assert!(f.app.save(&SaveReq { suggested_name: Some("a/b:c.gb".into()), text: Some("x".into()), ..Default::default() }).unwrap().is_none());
    let last = f.d.asked().into_iter().filter_map(|a| if let Asked::Save(s) = a { Some(s) } else { None }).next_back().unwrap();
    assert_eq!(last.default_path, "a_b_c.gb");
}

#[test]
fn save_with_id_patch_changes_only_the_id_lines() {
    let f = fx();
    let p = f.t.join("s/a.gb");
    let original = gb_id("pA", "ACGTACGTAC", None);
    put(&p, original.as_bytes());
    f.app.read_path(&p);
    let mut q = sreq(&p, "SHOULD NOT BE WRITTEN\n");
    q.id_patch = Some(IdPatchReq { id: "0123456789abcdef".into(), parent: None, history: vec![] });
    assert!(f.app.save(&q).unwrap().is_some());
    let after = String::from_utf8(std::fs::read(&p).unwrap()).unwrap();
    assert!(after.contains("0123456789abcdef"), "{after}");
    assert!(!after.contains("SHOULD NOT"));
    assert!(after.contains("ORIGIN"));
    // asking again with the same id finds nothing to change and writes nothing
    let m1 = std::fs::metadata(&p).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(f.app.save(&q).unwrap().is_some());
    assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), m1);
    assert_eq!(std::fs::read(&p).unwrap(), after.as_bytes());
}

#[test]
fn id_patch_is_skipped_when_the_file_changed() {
    let f = fx();
    let p = f.t.join("s/a.gb");
    put(&p, gb_id("pA", "ACGTACGTAC", None).as_bytes());
    f.app.read_path(&p);
    std::fs::write(&p, gb_id("pA", "ACGTACGTAA", None)).unwrap();
    let mut q = sreq(&p, "x\n");
    q.id_patch = Some(IdPatchReq { id: "0123456789abcdef".into(), ..Default::default() });
    f.d.answer_boxes(&[0]);
    // the normal save reports the change instead
    assert!(f.app.save(&q).unwrap().is_none());
    assert_eq!(boxes(&f.d).len(), 1);
}

#[test]
fn images_and_binary_exports() {
    let f = fx();
    let target = f.t.join("img/gel.png");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    let e = f.app.image_write(&target, b"PNG").unwrap_err();
    assert_eq!(e.message, "Choose where to save first.");
    // chosen without an extension: one is added
    f.d.saves.lock().unwrap().push_back(Some(f.t.join("img/gel")));
    let (p, fmt) = f.app.image_choose(Some("my gel.tif"), Some("jpeg")).unwrap();
    assert_eq!((p.clone(), fmt.as_str()), (f.t.join("img/gel.jpg"), "jpeg"));
    let last = f.d.asked().into_iter().filter_map(|a| if let Asked::Save(s) = a { Some(s) } else { None }).next_back().unwrap();
    assert_eq!(last.default_path, "my gel.jpg");
    assert_eq!(last.filters.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["JPEG image", "TIFF image", "PNG image"]);
    f.app.image_write(&p, b"JPG").unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), b"JPG");
    // a picture the session opened can be written back
    put(&target, b"old");
    f.app.read_path(&target);
    f.app.image_write(&target, b"new").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new");
    // binary export: only the listed types
    assert_eq!(f.app.save_binary(None, b"x", "exe").unwrap_err().message, "Nothing to save.");
    let out = f.t.join("img/t.csv");
    f.d.saves.lock().unwrap().push_back(Some(out.clone()));
    let r = f.app.save_binary(Some("t"), b"a,b", "csv").unwrap().unwrap();
    assert_eq!(r.1, out);
    assert_eq!(std::fs::read(&out).unwrap(), b"a,b");
    assert!(f.app.save_binary(None, b"x", "pdf").unwrap().is_none());
}

#[test]
fn files_check_reports_changed_missing_and_touched() {
    let f = fx();
    let a = f.t.join("c/a.gb");
    let b = f.t.join("c/b.gb");
    let c = f.t.join("c/c.gb");
    for p in [&a, &b, &c] { put(p, b"same\n"); f.app.read_path(p); }
    let outside = f.t.join("c/o.gb");
    put(&outside, b"x");
    // a: changed content, b: removed, c: only touched (same bytes, new time)
    std::fs::write(&a, b"other bytes\n").unwrap();
    std::fs::remove_file(&b).unwrap();
    let nt = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options().write(true).open(&c).unwrap().set_modified(nt).unwrap();
    let r = f.app.check_files(&[a.clone(), b.clone(), c.clone(), outside.clone()]);
    assert_eq!(r.len(), 2);
    assert_eq!((r[0].path.clone(), r[0].state.as_str()), (a.clone(), "changed"));
    assert_eq!(r[0].sha256.as_deref(), Some(clonebio_host::fsutil::sha256(b"other bytes\n").as_str()));
    assert_eq!((r[1].path.clone(), r[1].state.as_str(), r[1].sha256.clone()), (b.clone(), "missing", None));
    // the touch was absorbed: the next check is quiet for c, and a stays changed
    let r2 = f.app.check_files(std::slice::from_ref(&c));
    assert!(r2.is_empty());
    assert!(f.app.disk_state(&c).unwrap().stamp.mtime_ms > 0.0);
}

#[test]
fn disk_state_follows_a_rename() {
    let f = fx();
    let dir = f.t.join("fold");
    put(&dir.join("a.gb"), b"x\n");
    let folder = f.app.roots.add_folder(&dir);
    f.app.read_path(&dir.join("a.gb"));
    assert!(f.app.disk_state(&dir.join("a.gb")).is_some());
    std::fs::rename(dir.join("a.gb"), dir.join("sub-b.gb")).unwrap();
    f.app.carry_disk_state(&json!({"rootId": folder.root_id, "renamed": [{"from": "a.gb", "to": "sub-b.gb"}]}));
    assert!(f.app.disk_state(&dir.join("sub-b.gb")).is_some());
    assert!(f.app.disk_state(&dir.join("a.gb")).is_none());
    // a target that already has state is not overwritten
    put(&dir.join("c.gb"), b"y\n");
    f.app.read_path(&dir.join("c.gb"));
    let before = f.app.disk_state(&dir.join("c.gb")).unwrap();
    f.app.carry_disk_state(&json!({"rootId": folder.root_id, "renamed": [{"from": "sub-b.gb", "to": "c.gb"}]}));
    assert_eq!(f.app.disk_state(&dir.join("c.gb")).unwrap(), before);
    assert!(f.app.disk_state(&dir.join("sub-b.gb")).is_some());
    let _ = (&f.clock, PathBuf::new());
}
