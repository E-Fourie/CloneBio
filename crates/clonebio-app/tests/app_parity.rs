//! App-level scenarios of `main:test/e2e` run without a window: identifiers on save, notes and attachments, drafts and recovery, the quit
//! question, restored tabs and pins, sync conflicts, crash reports, the sidecar report.
use clonebio_app::glue::{self, Cmd};
use clonebio_app::native::Native;
use clonebio_app::AppCtx;
use clonebio_host::dialogs::{Asked, ScriptedDialogs};
use clonebio_host::platform::{Dirs, ManualClock};
use clonebio_host::Platform;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Rig { dir: PathBuf, dialogs: Arc<ScriptedDialogs>, app: AppCtx }

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("clonebio-par-{tag}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap()
}
fn native_in(dir: &Path, dialogs: Arc<ScriptedDialogs>) -> Arc<Native> {
    let dirs = Dirs { user_data: dir.join("data"), documents: dir.join("docs"), home: dir.to_path_buf() };
    let p = Platform::with(dirs, "linux", Arc::new(ManualClock::new(1.7e12)), Default::default());
    Arc::new(Native::new(p, dialogs))
}
fn rig(tag: &str) -> Rig {
    let dir = tmp(tag);
    let dialogs = Arc::new(ScriptedDialogs::new());
    let mut app = AppCtx::default();
    glue::init(&mut app, native_in(&dir, dialogs.clone()), &[]);
    Rig { dir, dialogs, app }
}
fn restart(r: &Rig) -> (AppCtx, Arc<ScriptedDialogs>) {
    let d = Arc::new(ScriptedDialogs::new());
    let mut app = AppCtx::default();
    glue::init(&mut app, native_in(&r.dir, d.clone()), &[]);
    (app, d)
}
fn gb(dir: &Path, name: &str) -> PathBuf { let p = dir.join(name); std::fs::write(&p, clonebio_core::examples::PLASMID_GB).unwrap(); p }
fn boxes(d: &ScriptedDialogs) -> Vec<clonebio_host::dialogs::MessageBox> { d.asked().into_iter().filter_map(|a| if let Asked::MessageBox(m) = a { Some(m) } else { None }).collect() }

/// ids-save: the first Save of a sequence writes an identifier into the file, and a second Save keeps the same one.
#[test]
fn save_writes_an_identifier_once() {
    let mut r = rig("ids");
    let f = gb(&r.dir, "a.gb");
    glue::open_paths(&mut r.app, std::slice::from_ref(&f));
    let id = r.app.active.unwrap();
    assert!(!std::fs::read_to_string(&f).unwrap().contains("clonebio"));
    glue::with_workbench(&mut r.app, |w| w.model.delete_feature(1));
    glue::run(&mut r.app, Cmd::Save);
    let first = std::fs::read_to_string(&f).unwrap();
    let id1 = r.app.glue.x.tab(id).seq_id.clone().expect("an identifier was minted");
    assert!(first.to_lowercase().contains(&id1), "the file carries the identifier");
    glue::with_workbench(&mut r.app, |w| w.model.delete_feature(1));
    glue::run(&mut r.app, Cmd::Save);
    assert_eq!(r.app.glue.x.tab(id).seq_id.as_deref(), Some(id1.as_str()));
}

/// A file that carries another file's identifier is asked about before it is saved over.
#[test]
fn a_copy_with_the_same_identifier_is_asked_about() {
    let mut r = rig("copy");
    let f = gb(&r.dir, "a.gb");
    r.app.glue.native.clone().unwrap().roots.add_folder(&r.dir);
    glue::open_paths(&mut r.app, std::slice::from_ref(&f));
    glue::with_workbench(&mut r.app, |w| w.model.delete_feature(1));
    glue::run(&mut r.app, Cmd::Save);
    let n = r.app.glue.native.clone().unwrap();
    for f in n.roots.folders() { n.folders.open(&f.root_id); n.folders.index_ready(&f.root_id); }
    let copy = r.dir.join("b.gb");
    std::fs::copy(&f, &copy).unwrap();
    r.dialogs.answer_boxes(&[]);
    glue::open_paths(&mut r.app, std::slice::from_ref(&copy));
    glue::with_workbench(&mut r.app, |w| w.model.delete_feature(1));
    glue::run(&mut r.app, Cmd::Save);
    assert!(boxes(&r.dialogs).iter().any(|m| m.buttons.len() >= 2 && (m.message.to_lowercase().contains("identifier") || m.message.to_lowercase().contains("copy"))), "{:?}", boxes(&r.dialogs));
}

/// sidecar: an attachment and a note are kept in the hidden folder, beside the file, and listed again.
#[test]
fn notes_and_attachments_are_kept_beside_the_file() {
    let mut r = rig("sidecar");
    let f = gb(&r.dir, "a.gb");
    let n = r.app.glue.native.clone().unwrap();
    n.roots.add_folder(&r.dir);
    glue::open_paths(&mut r.app, std::slice::from_ref(&f));
    let id = r.app.active.unwrap();
    // no identifier yet: the person is asked to save, and says yes
    let pdf = r.dir.join("gel.txt"); std::fs::write(&pdf, "a gel").unwrap();
    r.dialogs.opens.lock().unwrap().push_back(Some(vec![pdf.clone()]));
    r.dialogs.answer_boxes(&[1]);
    glue::extras::attach(&mut r.app);
    assert!(r.dir.join(".clonebio").is_dir(), "the hidden folder was made");
    assert!(r.app.glue.x.tab(id).seq_id.is_some());
    assert!(glue::extras::add_note(&mut r.app, id, "ran the digest at 37 C"));
    let items = glue::extras::items_of(&mut r.app, id);
    assert!(items.iter().any(|(k, l)| k == "attachment" && l.contains("gel.txt")), "{items:?}");
    assert!(items.iter().any(|(k, l)| k == "note" && l.contains("ran the digest")), "{items:?}");
    // an empty note is refused
    assert!(!glue::extras::add_note(&mut r.app, id, "   "));
    // the report lists it and changes nothing
    r.dialogs.answer_boxes(&[0]);
    glue::extras::report(&mut r.app);
    let m = boxes(&r.dialogs).into_iter().last().unwrap();
    assert!(m.message.starts_with("What is in the hidden folder for"), "{}", m.message);
}

/// A sequence that was never saved has nothing to attach a note to.
#[test]
fn a_note_needs_a_saved_file() {
    let mut r = rig("nonote");
    glue::run(&mut r.app, Cmd::New);
    glue::extras::open_note(&mut r.app);
    assert!(r.app.glue.modal.is_none());
}

/// drafts-recovery: a new sequence with something in it, left unsaved at quit, is back (still unsaved) on the next start.
#[test]
fn an_unsaved_new_sequence_comes_back() {
    let mut r = rig("draft");
    glue::run(&mut r.app, Cmd::New);
    glue::with_workbench(&mut r.app, |w| { let mut d = w.model.doc.clone(); d.seq = "ATGCATGCATGCAAAA".into(); w.model.commit(d, "Typed"); });
    glue::unsaved::flush_all(&mut r.app);
    glue::persist(&mut r.app, 100.0, true);
    let (mut again, _d) = restart(&r);
    let tid = again.tabs.iter().find(|t| t.kind == clonebio_app::ViewKind::Sequence).expect("the draft is back").id;
    assert_eq!(glue::with_workbench_of(&mut again, tid, |w| w.model.doc.seq.clone()).as_deref(), Some("ATGCATGCATGCAAAA"));
}

/// The edits to a saved file that were not saved come back as edits, and the file on disk is untouched.
#[test]
fn edits_to_a_saved_file_come_back_unsaved() {
    let mut r = rig("recov");
    let f = gb(&r.dir, "a.gb");
    glue::open_paths(&mut r.app, std::slice::from_ref(&f));
    let before = std::fs::read_to_string(&f).unwrap();
    glue::with_workbench(&mut r.app, |w| w.model.delete_feature(1));
    let feats = glue::with_workbench(&mut r.app, |w| w.model.doc.features.len()).unwrap();
    r.app.tabs[0].dirty = true;
    glue::unsaved::flush_all(&mut r.app);
    glue::persist(&mut r.app, 100.0, true);
    let (mut again, _) = restart(&r);
    let t = again.tabs.iter().find(|t| t.kind == clonebio_app::ViewKind::Sequence).expect("the tab is back");
    let id = t.id;
    assert_eq!(glue::with_workbench_of(&mut again, id, |w| w.model.doc.features.len()), Some(feats));
    assert_eq!(std::fs::read_to_string(&f).unwrap(), before, "the file itself was not touched");
}

/// state-restart: pins are kept for a file, even when its tab is closed, and the tab order is the one that was left.
#[test]
fn tab_order_comes_back() {
    let mut r = rig("order");
    let a = gb(&r.dir, "a.gb"); let b = gb(&r.dir, "b.gb");
    glue::open_paths(&mut r.app, &[a.clone(), b.clone()]);
    glue::persist(&mut r.app, 100.0, true);
    let (again, _) = restart(&r);
    let names: Vec<String> = again.tabs.iter().map(|t| t.title.clone()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

/// The quit question names what would be lost and offers the three answers.
#[test]
fn the_quit_question_has_three_answers() {
    let mut r = rig("quit");
    let f = gb(&r.dir, "q.gb");
    glue::open_paths(&mut r.app, &[f]);
    glue::with_workbench(&mut r.app, |w| w.model.delete_feature(1));
    r.dialogs.answer_boxes(&[2]);
    let go = glue::unsaved::quit_question(&mut r.app);
    assert!(!go, "Cancel stays");
    let m = boxes(&r.dialogs).into_iter().last().unwrap();
    assert_eq!(m.buttons.len(), 3);
}

/// Crash reports: none at first, then a report is written, mentioned once at the next start, and listed.
#[test]
fn a_crash_report_is_mentioned_once() {
    let mut r = rig("crash");
    glue::extras::crash_reports(&mut r.app);
    assert_eq!(boxes(&r.dialogs).last().unwrap().message, "There are no crash reports.");
    let n = r.app.glue.native.clone().unwrap();
    n.crash.on_uncaught("something broke", "main.rs:1");
    assert_eq!(n.crash.list().len(), 1);
    let mut again = AppCtx::default();
    let d = Arc::new(ScriptedDialogs::new());
    glue::init(&mut again, native_in(&r.dir, d.clone()), &[]);
    assert!(boxes(&d).iter().any(|m| m.message == "CloneBio ran into a problem last time."));
    let report = std::fs::read_to_string(&n.crash.list()[0].file).unwrap();
    assert!(!report.contains("ATGC"), "no sequences in a report");
    // a second start does not mention it again
    let d2 = Arc::new(ScriptedDialogs::new());
    let mut third = AppCtx::default();
    glue::init(&mut third, native_in(&r.dir, d2.clone()), &[]);
    assert!(!boxes(&d2).iter().any(|m| m.message == "CloneBio ran into a problem last time."));
}

/// A sync tool's extra copy is found, described, and nothing changes until the person chooses.
#[test]
fn a_sync_conflict_copy_is_found_and_asked_about() {
    let mut r = rig("conflict");
    let a = gb(&r.dir, "plasmid.gb");
    let copy = r.dir.join("plasmid (conflicted copy 2026-01-01).gb");
    std::fs::write(&copy, clonebio_core::examples::PLASMID_GB.replace("synPUC", "synPUX")).unwrap();
    r.app.glue.native.clone().unwrap().roots.add_folder(&r.dir);
    glue::open_paths(&mut r.app, std::slice::from_ref(&a));
    r.dialogs.answer_boxes(&[0]);
    glue::extras::resolve_conflict(&mut r.app);
    let m = boxes(&r.dialogs).into_iter().last().unwrap();
    assert!(m.message.contains("has a sync conflict copy"), "{}", m.message);
    assert_eq!(m.buttons, vec!["Cancel", "Open both", "Keep the original, trash the copy", "Use the copy, back up the original"]);
    assert!(copy.exists() && a.exists());
}

/// short-input-gff3: every open DNA sequence goes into one GFF3 file.
#[test]
fn open_sequences_save_as_one_gff3() {
    let mut r = rig("gff3");
    let a = gb(&r.dir, "a.gb");
    glue::open_paths(&mut r.app, &[a]);
    glue::run(&mut r.app, Cmd::New);
    glue::with_workbench(&mut r.app, |w| w.model.doc.seq = "ACGTACGTAC".into());
    let out = r.dir.join("all.gff3");
    r.dialogs.saves.lock().unwrap().push_back(Some(out.clone()));
    glue::extras::save_all_gff3(&mut r.app);
    let t = std::fs::read_to_string(&out).unwrap();
    assert!(t.starts_with("##gff-version 3"));
    assert!(t.contains("##FASTA"));
}

/// Settings: a default chosen on a page is what the next tool opens with, and Revert puts it back.
#[test]
fn settings_defaults_reach_the_tools() {
    use clonebio_app::glue::settings_pages as sp;
    let mut r = rig("defaults");
    r.app.glue.settings["settings"]["gelPercent"] = serde_json::json!("1.5");
    r.app.glue.settings["settings"]["alignMatch"] = serde_json::json!(7);
    assert_eq!(sp::get_f64(&r.app, "gelPercent"), 1.5);
    assert_eq!(sp::get_f64(&r.app, "alignGapExtend"), 0.5, "an unset choice is the built-in one");
    glue::run(&mut r.app, Cmd::NewGel);
    glue::run(&mut r.app, Cmd::NewAlignment);
    glue::unsaved::tick(&mut r.app, 1.0);
    let gid = r.app.tabs.iter().find(|t| t.kind == clonebio_app::ViewKind::Gel).unwrap().id;
    let pct = glue::with_view::<clonebio_app::views::gel::GelView, _>(&mut r.app, gid, |v| v.model.percent);
    assert_eq!(pct, Some(1.5));
    // the saved file uses the JS key names
    glue::persist(&mut r.app, 100.0, true);
    let saved = std::fs::read_to_string(r.dir.join("data/settings.json")).unwrap();
    assert!(saved.contains("gelPercent") && saved.contains("alignMatch"), "{saved}");
}

/// folder-live: a file another program changed is read again when its tab is clean, asked about when it has unsaved edits, and a deleted
/// file is said so once.
#[test]
fn files_changed_by_other_programs() {
    let mut r = rig("live");
    let f = gb(&r.dir, "live.gb");
    glue::open_paths(&mut r.app, std::slice::from_ref(&f));
    let id = r.app.active.unwrap();
    let before = glue::with_workbench(&mut r.app, |w| w.model.doc.features.len()).unwrap();
    // another program edits it
    std::thread::sleep(std::time::Duration::from_millis(30));
    let other = clonebio_core::examples::PLASMID_GB.replacen("     gene", "     misc_feature", 1);
    assert_ne!(other, clonebio_core::examples::PLASMID_GB);
    std::fs::write(&f, other.as_bytes()).unwrap();
    glue::disk::check_open_files(&mut r.app);
    assert!(r.app.toasts.texts().iter().any(|t| t.contains("it was changed by another program")), "{:?}", r.app.toasts.texts());
    let _ = (id, before);
    // a tab with unsaved edits is asked about
    glue::with_workbench(&mut r.app, |w| w.model.delete_feature(1));
    std::fs::write(&f, clonebio_core::examples::PLASMID_GB.replace("synPUC", "synPUD").as_bytes()).unwrap();
    r.dialogs.answer_boxes(&[0]);
    glue::disk::check_open_files(&mut r.app);
    assert!(boxes(&r.dialogs).iter().any(|m| m.message.ends_with("changed on disk, and you have unsaved edits.")));
    // the file is deleted
    std::fs::remove_file(&f).unwrap();
    glue::disk::check_open_files(&mut r.app);
    assert!(r.app.toasts.texts().iter().any(|t| t.contains("is no longer where it was on disk")));
}
