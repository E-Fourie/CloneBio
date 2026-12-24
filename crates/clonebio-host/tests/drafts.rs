//! Port of the host half of test/drafts.test.js (the pure rules are tested in clonebio-store).
mod common;
use clonebio_host::drafts::*;
use clonebio_host::fsutil::sha256;
use clonebio_host::platform::Platform;
use clonebio_host::savefile::{apply_style, save_file_safely, stamp_file, SaveOpts, Session, Style};
use clonebio_store::diskstamp::Stamp;
use common::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

type Stamps = Arc<Mutex<HashMap<PathBuf, DiskState>>>;
struct Fx { t: Tmp, p: Platform, clock: clonebio_host::platform::ManualClock, h: DraftHost, trashed: Arc<Mutex<Vec<PathBuf>>>, stamps: Stamps }

fn host(os: &str, t0: f64, documents: Option<PathBuf>) -> Fx {
    let t = Tmp::new("drafts");
    std::fs::create_dir_all(t.join("docs")).unwrap();
    let (mut p, clock) = platform(t.p(), os, t0);
    p.dirs.user_data = t.join("user");
    std::fs::create_dir_all(&p.dirs.user_data).unwrap();
    let trashed: Arc<Mutex<Vec<PathBuf>>> = Default::default();
    let stamps: Stamps = Default::default();
    let (tr, st) = (trashed.clone(), stamps.clone());
    let h = DraftHost::new(&p)
        .with_documents(&documents.unwrap_or_else(|| t.join("docs")))
        .with_trash(Arc::new(move |f| { tr.lock().unwrap().push(f.to_path_buf()); std::fs::remove_file(f).map_err(|e| e.to_string()) }))
        .with_stamp_of(Arc::new(move |f| st.lock().unwrap().get(f).cloned()));
    Fx { t, p, clock, h, trashed, stamps }
}
fn plain() -> Fx { host("darwin", 1_794_000_000_000.0, None) }

#[test]
fn a_draft_is_a_visible_file_in_documents_clonebio_drafts_rewritten_in_place_and_only_drafts_can_be_touched() {
    let f = plain();
    assert!(!f.t.join("docs/CloneBio").exists(), "nothing is created before there is a draft");
    let a = f.h.write_draft(&WriteDraft { name: Some("My plasmid".into()), text: gb("My_plasmid", "ACGT", false, vec![]), ..Default::default() }).unwrap();
    assert_eq!(a.path.parent().unwrap(), f.t.join("docs").join("CloneBio").join("Drafts"));
    let n = a.name.clone();
    // My plasmid-YYYYMMDD-HHMM-xxxx.gb
    let rest = n.strip_prefix("My plasmid-").unwrap().strip_suffix(".gb").unwrap();
    let parts: Vec<&str> = rest.split('-').collect();
    assert!(parts.len() == 3 && parts[0].len() == 8 && parts[1].len() == 4 && parts[2].len() == 4 && parts[2].bytes().all(|b| b.is_ascii_hexdigit()), "{n}");
    let b = f.h.write_draft(&WriteDraft { path: Some(a.path.clone()), name: Some("x".into()), text: gb("My_plasmid", "ACGTACGT", false, vec![]) }).unwrap();
    assert_eq!(b.path, a.path);
    assert!(std::fs::read_to_string(&a.path).unwrap().contains("acgtacgt"));
    let names: Vec<_> = std::fs::read_dir(a.path.parent().unwrap()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec![a.name.clone()], "no temporary file is left");
    let other = WriteDraft { path: Some(f.t.join("docs/other.gb")), text: "x".into(), ..Default::default() };
    assert!(f.h.write_draft(&other).unwrap_err().message.contains("not a draft"));
    let up = WriteDraft { path: Some(a.path.parent().unwrap().join("..").join("x.gb")), text: "x".into(), ..Default::default() };
    assert!(f.h.write_draft(&up).unwrap_err().message.contains("not a draft"));
    assert!(f.h.write_draft(&WriteDraft { text: String::new(), ..Default::default() }).unwrap_err().message.contains("Nothing to keep"));
    assert!(!f.h.discard_draft(&f.t.join("docs/other.gb")));
    assert!(f.h.discard_draft(&a.path));
    assert_eq!(*f.trashed.lock().unwrap(), vec![a.path.clone()]);
}

#[test]
fn a_draft_name_uses_the_local_time_and_the_platform_rules() {
    // 2026-11-11 09:32 local time, which is 07:32 UTC at +120 minutes
    let utc = clonebio_store::time::parse_iso("2026-11-11T07:32:00.000Z").unwrap();
    let mut f = host("win32", utc, None);
    f.p.local_offset_min = 120;
    let h = DraftHost::new(&f.p).with_documents(&f.t.join("docs"));
    let d = h.write_draft(&WriteDraft { name: Some("con".into()), text: "x".into(), ..Default::default() }).unwrap();
    assert!(d.name.starts_with("_con-20261111-0932-") && d.name.ends_with(".gb"), "{}", d.name);
}

#[test]
fn if_documents_cannot_be_written_drafts_go_to_the_app_data_folder() {
    // Documents points inside an ordinary file, so making CloneBio/Drafts under it fails on every system
    let blocker = Tmp::new("blocker");
    let file = blocker.join("not-a-folder");
    std::fs::write(&file, "this is a file, so no folder can be made inside it").unwrap();
    let f = host("darwin", 1_794_000_000_000.0, Some(file));
    let a = f.h.write_draft(&WriteDraft { name: Some("x".into()), text: gb("x", "ACGT", false, vec![]), ..Default::default() }).unwrap();
    assert_eq!(a.path.parent().unwrap(), f.p.user_data().join("Drafts"));
    assert_eq!(std::fs::read_to_string(&a.path).unwrap(), gb("x", "ACGT", false, vec![]), "the draft is written where it fell back to");
}

fn set_stamp(f: &Fx, file: &Path, orig: &[u8], style: Style) {
    f.stamps.lock().unwrap().insert(file.to_path_buf(), DiskState { stamp: Stamp { size: orig.len() as f64, mtime_ms: 1.0, sha256: Some(sha256(orig)) }, style: Some(style) });
}
fn statuses(v: &[Recovered]) -> Vec<String> { v.iter().map(|x| x.status.clone()).collect() }
fn rec_names(f: &Fx, ext: &str) -> Vec<String> { std::fs::read_dir(f.p.user_data().join("recovery")).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(ext)).collect()).unwrap_or_default() }

#[test]
fn recovery_copies_kept_per_file_restored_cleaned_when_a_save_finished_conflict_when_another_program_changed_it() {
    let f = plain();
    let dir = f.t.join("lab");
    std::fs::create_dir(&dir).unwrap();
    let orig = gb("p", "ACGT", false, vec![]);
    let file = dir.join("p.gb");
    std::fs::write(&file, &orig).unwrap();
    set_stamp(&f, &file, orig.as_bytes(), Style { eol: "\n".into(), bom: false });
    let edited = gb("p", "ACGTACGTAA", false, vec![]);
    f.h.write_recovery(&WriteRecovery { path: file.clone(), text: edited.clone(), dirty_since: None }).unwrap();
    let scan = f.h.scan();
    assert_eq!(statuses(&scan), vec!["restore"]);
    assert_eq!(scan[0].text, edited);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), orig, "the person's file is untouched");
    // the same edits written twice are one copy
    f.h.write_recovery(&WriteRecovery { path: file.clone(), text: edited.clone(), dirty_since: None }).unwrap();
    assert_eq!(rec_names(&f, ".json").len(), 1);
    // another program changed the file
    std::fs::write(&file, gb("p", "GGGGGGGG", false, vec![])).unwrap();
    assert_eq!(statuses(&f.h.scan()), vec!["conflict"]);
    // the save finished (killed after the rename, before the cleanup): the file now equals the edits
    std::fs::write(&file, &edited).unwrap();
    assert!(f.h.scan().is_empty());
    assert!(std::fs::read_dir(f.p.user_data().join("recovery")).unwrap().next().is_none(), "completed copies are removed");
    // the file is gone
    f.h.write_recovery(&WriteRecovery { path: file.clone(), text: edited.clone(), dirty_since: None }).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(statuses(&f.h.scan()), vec!["restore-missing"]);
    f.h.clear_recovery(&file);
    assert!(f.h.scan().is_empty());
}

#[test]
fn the_meta_keeps_the_first_dirty_since_and_the_base_when_written_again() {
    let f = plain();
    let file = f.t.join("p.gb");
    let orig = gb("p", "ACGT", false, vec![]);
    std::fs::write(&file, &orig).unwrap();
    set_stamp(&f, &file, orig.as_bytes(), Style { eol: "\n".into(), bom: false });
    let k = f.h.write_recovery(&WriteRecovery { path: file.clone(), text: "a".into(), dirty_since: Some("2026-01-01T00:00:00.000Z".into()) }).unwrap();
    f.clock.advance(60_000.0);
    f.stamps.lock().unwrap().clear();
    f.h.write_recovery(&WriteRecovery { path: file.clone(), text: "b".into(), dirty_since: None }).unwrap();
    let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(f.p.user_data().join("recovery").join(format!("{k}.json"))).unwrap()).unwrap();
    assert_eq!(meta["dirtySince"], "2026-01-01T00:00:00.000Z");
    assert_eq!(meta["base"]["sha256"], sha256(orig.as_bytes()).as_str());
    assert_eq!(meta["schema"], 1);
    assert_eq!(f.h.key(&file), k);
}

#[test]
fn a_recovery_copy_of_a_file_with_windows_line_ends_and_a_bom_is_recognised_as_a_finished_save() {
    let f = plain();
    let file = f.t.join("w.gb");
    let orig = gb("w", "ACGT", false, vec![]);
    std::fs::write(&file, &orig).unwrap();
    let style = Style { eol: "\r\n".into(), bom: true };
    set_stamp(&f, &file, orig.as_bytes(), style.clone());
    let edited = gb("w", "ACGTACGT", false, vec![]);
    f.h.write_recovery(&WriteRecovery { path: file.clone(), text: edited.clone(), dirty_since: None }).unwrap();
    std::fs::write(&file, apply_style(&edited, Some(&style))).unwrap();
    assert!(f.h.scan().is_empty());
}

#[test]
fn taking_theirs_shelves_the_edits_shelved_edits_older_than_30_days_are_removed_newer_ones_kept() {
    let f = host("darwin", clonebio_store::time::parse_iso("2026-11-11T00:00:00Z").unwrap(), None);
    let file = f.t.join("p.gb");
    std::fs::write(&file, gb("p", "ACGT", false, vec![])).unwrap();
    f.h.write_recovery(&WriteRecovery { path: file.clone(), text: gb("p", "ACGTA", false, vec![]), dirty_since: None }).unwrap();
    assert!(f.h.shelve(&file));
    assert!(f.h.scan().is_empty());
    let shelf = f.p.user_data().join("recovery").join("shelved");
    assert_eq!(std::fs::read_dir(&shelf).unwrap().count(), 2);
    f.clock.advance(29.0 * 86_400_000.0);
    f.h.prune_shelf();
    // the files' own modification time is what counts: they were just made, so they are newer than the clock says
    assert_eq!(std::fs::read_dir(&shelf).unwrap().count(), 2);
    let now = f.p.now_ms();
    for e in std::fs::read_dir(&shelf).unwrap().flatten() { set_mtime(&e.path(), now - 31.0 * 86_400_000.0) }
    f.h.prune_shelf();
    assert_eq!(std::fs::read_dir(&shelf).unwrap().count(), 0);
}

#[test]
fn leftover_temporary_files_from_an_interrupted_save_are_removed_after_ten_minutes_and_nothing_else_is() {
    let f = host("darwin", real_now_ms(), None);
    let dir = f.t.join("lab");
    std::fs::create_dir(&dir).unwrap();
    let (old, fresh, mine, lookalike) = (dir.join(".~clonebio-ab12cd34.tmp"), dir.join(".~clonebio-00ff00ff.tmp"), dir.join("keep.gb"), dir.join(".~clonebio-notmine.tmp"));
    for p in [&old, &fresh, &mine, &lookalike] { std::fs::write(p, "x").unwrap() }
    let past = real_now_ms() - 11.0 * 60_000.0;
    set_mtime(&old, past);
    set_mtime(&lookalike, past);
    assert_eq!(f.h.clean_temps(&[dir.clone(), f.t.join("missing"), dir.clone()]), 1);
    assert!(!old.exists() && fresh.exists() && mine.exists() && lookalike.exists());
}

/// The child half of the kill test: writes a recovery copy, then dies at the chosen instant of a save.
#[test]
fn draft_kill_child() {
    let (Ok(at), Ok(base)) = (std::env::var("CB_DRAFT_AT"), std::env::var("CB_DRAFT_BASE")) else { return };
    let base = PathBuf::from(base);
    let (p, _) = platform(&base, "darwin", real_now_ms());
    let mut p = p;
    p.dirs.user_data = base.join("user");
    let file = base.join("p.gb");
    let edited = std::fs::read_to_string(base.join("edited.txt")).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let stamp = stamp_file(&file, &bytes).unwrap();
    let st = DiskState { stamp: stamp.clone(), style: Some(Style { eol: "\n".into(), bom: false }) };
    let h = DraftHost::new(&p).with_stamp_of(Arc::new(move |_| Some(st.clone())));
    h.write_recovery(&WriteRecovery { path: file.clone(), text: edited.clone(), dirty_since: None }).unwrap();
    let session = Session::new();
    if at == "before-rename" {
        let die = |_: &Path| std::process::abort();
        save_file_safely(&file, edited.as_bytes(), SaveOpts { baseline: Some(stamp), after_check: Some(&die), session: Some(&session), ..Default::default() });
    } else {
        save_file_safely(&file, edited.as_bytes(), SaveOpts { baseline: Some(stamp), session: Some(&session), ..Default::default() });
        std::process::abort(); // killed after the rename, before the recovery copy is cleaned up
    }
}

#[test]
fn killed_during_a_save_before_the_rename_the_edits_come_back_after_it_the_copy_is_cleaned_up() {
    for at in ["before-rename", "after-rename"] {
        let f = plain();
        let (file, orig, edited) = (f.t.join("p.gb"), gb("p", "ACGT", false, vec![]), gb("p", "ACGTACGTAA", false, vec![]));
        std::fs::write(&file, &orig).unwrap();
        std::fs::write(f.t.join("edited.txt"), &edited).unwrap();
        let me = std::env::current_exe().unwrap();
        let out = std::process::Command::new(&me).args(["draft_kill_child", "--exact", "--test-threads=1"]).env("CB_DRAFT_AT", at).env("CB_DRAFT_BASE", f.t.p()).output().unwrap();
        assert!(!out.status.success(), "{at}: the child was stopped there");
        let now = std::fs::read_to_string(&file).unwrap();
        let scan = f.h.scan();
        if at == "before-rename" {
            assert_eq!(now, orig, "the old file is whole");
            assert_eq!(statuses(&scan), vec!["restore"]);
            assert_eq!(scan[0].text, edited);
            let tmps = std::fs::read_dir(f.t.p()).unwrap().flatten().filter(|e| is_temp_name(&e.file_name().to_string_lossy())).count();
            assert!(tmps >= 1, "a temporary file is left for the start-up cleanup");
        } else {
            assert_eq!(now, edited, "the new file is whole");
            assert!(scan.is_empty(), "the finished save needs no recovery");
        }
    }
}

#[test]
fn differential_recovery_key_meta_and_scan_match_the_js() {
    if !have_node() { eprintln!("node is not installed: skipped"); return }
    let f = plain();
    let file = f.t.join("lab").join("p.gb");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let orig = "LOCUS orig\n";
    std::fs::write(&file, orig).unwrap();
    let user_js = f.t.join("user-js");
    let script = format!(r#"
      const H=require(ROOT+'/electron/drafts-host.js'); const crypto=require('crypto');
      const h=H.create({{userData:()=>{user:?},documents:()=>{docs:?},now:()=>1794000000000,platform:'darwin',
        stampOf:()=>({{stamp:{{size:11,mtimeMs:1,sha256:crypto.createHash('sha256').update({orig:?}).digest('hex')}},style:{{eol:'\n',bom:false}}}})}});
      const r=h.writeRecovery({{path:{file:?},text:'LOCUS edited\n'}});
      console.log(JSON.stringify({{r, scan:h.scan().map(x=>[x.key,x.status,x.text,x.name])}}));"#,
        user = user_js.to_string_lossy(), docs = f.t.join("docs").to_string_lossy(), orig = orig, file = file.to_string_lossy());
    let js: serde_json::Value = serde_json::from_str(node(&script, f.t.p()).unwrap().trim()).unwrap();
    // the Rust side with the same facts
    f.stamps.lock().unwrap().insert(file.clone(), DiskState { stamp: Stamp { size: 11.0, mtime_ms: 1.0, sha256: Some(sha256(orig.as_bytes())) }, style: Some(Style { eol: "\n".into(), bom: false }) });
    let k = f.h.write_recovery(&WriteRecovery { path: file.clone(), text: "LOCUS edited\n".into(), dirty_since: None }).unwrap();
    assert_eq!(js["r"]["key"], k.as_str());
    let scan = f.h.scan();
    assert_eq!(js["scan"][0][0], scan[0].key.as_str());
    assert_eq!(js["scan"][0][1], scan[0].status.as_str());
    assert_eq!(js["scan"][0][2], scan[0].text.as_str());
    // the meta files are the same text
    let (a, b) = (std::fs::read_to_string(user_js.join("recovery").join(format!("{k}.json"))).unwrap(), std::fs::read_to_string(f.p.user_data().join("recovery").join(format!("{k}.json"))).unwrap());
    let (a, b): (serde_json::Value, serde_json::Value) = (serde_json::from_str(&a).unwrap(), serde_json::from_str(&b).unwrap());
    assert_eq!(a, b);
    assert_eq!(std::fs::read_to_string(user_js.join("recovery").join(format!("{k}.json"))).unwrap().lines().count(), std::fs::read_to_string(f.p.user_data().join("recovery").join(format!("{k}.json"))).unwrap().lines().count());
}
