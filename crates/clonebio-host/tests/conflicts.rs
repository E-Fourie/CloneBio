//! Port of main:test/conflicts-host.test.js.
mod common;
use clonebio_host::conflicts::*;
use clonebio_host::drafts::TrashFn;
use clonebio_host::savefile::{save_file_safely, SaveOpts, Session};
use common::*;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

struct Fx { dir: Tmp, lab: PathBuf, host: ConflictsHost, trashed: Arc<Mutex<Vec<PathBuf>>>, backups: PathBuf, trash: TrashFn }

fn setup() -> Fx {
    let dir = Tmp::new("conf");
    let (trash_dir, backups, lab) = (dir.join(".trash"), dir.join("backups"), dir.join("lab"));
    std::fs::create_dir(&trash_dir).unwrap();
    std::fs::create_dir(&lab).unwrap();
    let trashed: Arc<Mutex<Vec<PathBuf>>> = Default::default();
    let (tr, td) = (trashed.clone(), trash_dir.clone());
    let trash: TrashFn = Arc::new(move |p| { tr.lock().unwrap().push(p.to_path_buf()); std::fs::rename(p, td.join(p.file_name().unwrap())).map_err(|e| e.to_string()) });
    let lab2 = lab.clone();
    let host = ConflictsHost::new(Some(Arc::new(move |p: &Path| p.starts_with(&lab2))), trash.clone(), Some(backups.clone()), Arc::new(Session::new()));
    Fx { dir, lab, host, trashed, backups, trash }
}
fn g(name: &str, seq: &str, features: Vec<serde_json::Value>) -> String { gb(name, seq, true, features) }

#[test]
fn w1_02_l10_the_original_and_its_copies_are_found_from_either_file_in_the_same_folder_only() {
    let t = setup();
    let (x, c1, c2) = (t.lab.join("pUC19.gb"), t.lab.join("pUC19 (conflicted copy).gb"), t.lab.join("pUC19-DESKTOP-ABC123.gb"));
    for f in [&x, &c1, &c2, &t.lab.join("other.gb")] { std::fs::write(f, g("a", "ACGT", vec![])).unwrap() }
    std::fs::create_dir(t.lab.join("sub")).unwrap();
    std::fs::write(t.lab.join("sub").join("pUC19 (conflicted copy).gb"), g("a", "ACGT", vec![])).unwrap();
    let from_original = t.host.siblings(&x);
    assert_eq!(from_original.original, None);
    assert_eq!(from_original.copies.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["pUC19 (conflicted copy).gb", "pUC19-DESKTOP-ABC123.gb"]);
    let from_copy = t.host.siblings(&c1);
    assert_eq!(from_copy.original.unwrap().path, x);
    assert_eq!(t.host.siblings(&t.lab.join("other.gb")), Siblings::default());
    assert_eq!(t.host.siblings(Path::new("/not/granted/pUC19.gb")), Siblings::default(), "a path outside the granted folders is not looked at");
}

#[test]
fn w1_02_l11_the_comparison_says_what_differs_and_changes_nothing() {
    let t = setup();
    let (x, c) = (t.lab.join("p.gb"), t.lab.join("p (conflicted copy).gb"));
    std::fs::write(&x, g("p", "ACGTACGTACGT", vec![feat("CDS", 1, 6, "one")])).unwrap();
    std::fs::write(&c, g("p", "ACGTACGAACGT", vec![feat("CDS", 1, 6, "one"), feat("gene", 7, 12, "two")])).unwrap();
    let before = (std::fs::read(&x).unwrap(), std::fs::read(&c).unwrap());
    let d = t.host.describe(&x, &c);
    assert!(d.comparable);
    let text = d.lines.join(" ");
    assert!(text.contains("first differ at position 8"), "{text}");
    assert!(text.contains("Only in the copy: two"), "{text}");
    assert_eq!((std::fs::read(&x).unwrap(), std::fs::read(&c).unwrap()), before);
    // identical bytes
    std::fs::copy(&x, &c).unwrap();
    assert_eq!(t.host.describe(&x, &c).lines, vec!["The two files are exactly the same, byte for byte."]);
    // not a sequence
    std::fs::write(&c, "just some words\n").unwrap();
    let words = t.host.describe(&x, &c).lines.join(" ");
    assert!(words.contains("could not be read as a sequence") || words.contains("sequence"), "{words}");
    assert!(t.host.describe(&x, &t.lab.join("gone.gb")).lines[0].contains("no longer there"));
}

#[test]
fn w1_02_l12_keep_the_original_moves_only_the_copy_to_the_trash() {
    let t = setup();
    let (x, c) = (t.lab.join("p.gb"), t.lab.join("p (1).gb"));
    std::fs::write(&x, g("p", "AAAA", vec![])).unwrap();
    std::fs::write(&c, g("p", "CCCC", vec![])).unwrap();
    let orig = std::fs::read(&x).unwrap();
    t.host.keep_original(&c).unwrap();
    assert_eq!(*t.trashed.lock().unwrap(), vec![c.clone()]);
    assert!(!c.exists() && std::fs::read(&x).unwrap() == orig);
    assert!(t.host.keep_original(&c).is_err(), "a file that is gone");
    assert!(t.host.keep_original(Path::new("/elsewhere/x (1).gb")).is_err(), "a file outside the granted folders");
}

#[test]
fn w1_02_l13_use_the_copy_backs_the_original_up_first_replaces_it_with_the_copys_exact_bytes_then_trashes_the_copy() {
    let t = setup();
    let (x, c) = (t.lab.join("p.gb"), t.lab.join("p (conflicted copy).gb"));
    std::fs::write(&x, g("p", "AAAA", vec![])).unwrap();
    std::fs::write(&c, g("p", "CCCC", vec![])).unwrap();
    let (orig_bytes, copy_bytes) = (std::fs::read(&x).unwrap(), std::fs::read(&c).unwrap());
    let r = t.host.use_copy(&x, &c).unwrap();
    assert_eq!(std::fs::read(&x).unwrap(), copy_bytes, "the original now holds the copy, byte for byte");
    let backup = r.backup.unwrap();
    assert_eq!(std::fs::read(&backup).unwrap(), orig_bytes, "the old version is kept as a backup");
    assert!(backup.starts_with(&t.backups));
    assert_eq!(*t.trashed.lock().unwrap(), vec![c.clone()]);
    assert!(!c.exists());
    assert_eq!(r.stamp.size, copy_bytes.len() as f64);
}

#[test]
fn w1_02_l14_if_the_original_changes_while_the_person_is_choosing_nothing_is_replaced_or_trashed() {
    let t = setup();
    let (x, c) = (t.lab.join("p.gb"), t.lab.join("p (conflicted copy).gb"));
    std::fs::write(&x, g("p", "AAAA", vec![])).unwrap();
    std::fs::write(&c, g("p", "CCCC", vec![])).unwrap();
    let c_bytes = std::fs::read(&c).unwrap();
    let (xx, lab) = (x.clone(), t.lab.clone());
    let trashed: Arc<Mutex<Vec<PathBuf>>> = Default::default();
    let tr = trashed.clone();
    let host = ConflictsHost {
        allows: Some(Arc::new(move |p: &Path| p.starts_with(&lab))),
        trash: Arc::new(move |p| { tr.lock().unwrap().push(p.to_path_buf()); Ok(()) }),
        save: Arc::new(move |target, bytes, o: SaveOpts| {
            let xx = xx.clone();
            let hook = move |_: &Path| std::fs::write(&xx, g("p", "GGGGGG", vec![])).unwrap();
            save_file_safely(target, bytes, SaveOpts { after_check: Some(&hook), ..o })
        }),
        backup_dir: Some(t.backups.clone()),
        session: Arc::new(Session::new()),
    };
    let e = host.use_copy(&x, &c).unwrap_err();
    assert!(e.message.contains("changed") || e.message.contains("replaced"), "{}", e.message);
    assert_eq!(e.status.as_deref(), Some("conflict"));
    assert!(trashed.lock().unwrap().is_empty(), "the copy is not trashed");
    assert_eq!(std::fs::read(&c).unwrap(), c_bytes);
    assert!(std::fs::read_to_string(&x).unwrap().contains("gggggg"), "the other program's newer version is still there");
    let _ = (&t.dir, &t.trash);
}
