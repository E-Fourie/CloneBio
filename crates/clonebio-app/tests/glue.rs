//! The application glue without a window: files opened and saved through the host's scripted dialogs, closing with unsaved work,
//! the benches kept between runs, and the requests the views make being answered.
use clonebio_app::glue::{self, Cmd, Modal};
use clonebio_app::native::Native;
use clonebio_app::views::cells::cellcount::CellCounterView;
use clonebio_app::views::cells::model::Outgoing;
use clonebio_app::views::gel::GelView;
use clonebio_app::views::workbench::{Request, WorkbenchView};
use clonebio_app::{AppCtx, ViewKind};
use clonebio_host::dialogs::{Asked, ScriptedDialogs};
use clonebio_host::platform::{Dirs, ManualClock};
use clonebio_host::Platform;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Rig { dir: PathBuf, dialogs: Arc<ScriptedDialogs>, app: AppCtx }

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("clonebio-glue-{tag}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&d).unwrap();
    d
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
fn example_file(dir: &Path, name: &str) -> PathBuf { let p = dir.join(name); std::fs::write(&p, clonebio_core::examples::PLASMID_GB).unwrap(); p }
fn drain(app: &mut AppCtx) { let q = std::mem::take(&mut app.glue.queue); for c in q { glue::run(app, c); } glue::pump(app); }

#[test]
fn open_dialog_opens_a_file_once_and_remembers_it() {
    let mut r = rig("open");
    let f = example_file(&r.dir, "synpuc.gb");
    r.dialogs.opens.lock().unwrap().extend([Some(vec![f.clone()]), Some(vec![f.clone()])]);
    glue::run(&mut r.app, Cmd::Open);
    assert_eq!(r.app.tabs.len(), 1);
    assert_eq!(r.app.tabs[0].kind, ViewKind::Sequence);
    assert_eq!(r.app.tabs[0].title, "synPUC");
    assert!(matches!(r.dialogs.asked()[0], Asked::Open(_)));
    // the same file again focuses the tab instead of opening another
    glue::run(&mut r.app, Cmd::Open);
    assert_eq!(r.app.tabs.len(), 1);
    let recent = r.app.glue.native.as_ref().unwrap().host.recent();
    assert_eq!(recent, vec![f.to_string_lossy().to_string()]);
}

#[test]
fn a_cancelled_dialog_opens_nothing() {
    let mut r = rig("cancel");
    r.dialogs.opens.lock().unwrap().push_back(None);
    glue::run(&mut r.app, Cmd::Open);
    assert!(r.app.tabs.is_empty());
}

#[test]
fn save_writes_back_to_the_file_and_clears_the_dirty_mark() {
    let mut r = rig("save");
    let f = example_file(&r.dir, "synpuc.gb");
    glue::open_paths(&mut r.app, std::slice::from_ref(&f));
    let id = r.app.active.unwrap();
    // an edit: one more annotation
    glue::with_workbench(&mut r.app, |w| w.model.delete_feature(1));
    r.app.tabs[0].dirty = glue::with_workbench(&mut r.app, |w| w.model.dirty()).unwrap();
    assert!(r.app.tabs[0].dirty);
    let before = std::fs::read_to_string(&f).unwrap();
    glue::run(&mut r.app, Cmd::Save);
    let after = std::fs::read_to_string(&f).unwrap();
    assert_ne!(before, after);
    assert!(!glue::with_workbench(&mut r.app, |w| w.model.dirty()).unwrap());
    // no Save window was needed: the file is its own target
    assert!(!r.dialogs.asked().iter().any(|a| matches!(a, Asked::Save(_))));
    assert_eq!(r.app.glue.files[&id].path.as_deref(), Some(f.as_path()));
    // the old version was kept as a backup before it was replaced
    assert!(r.dir.join("data/backups").exists());
}

#[test]
fn save_as_and_a_new_sequence_ask_where() {
    let mut r = rig("saveas");
    glue::run(&mut r.app, Cmd::New);
    let target = r.dir.join("mine.gbk");
    r.dialogs.saves.lock().unwrap().push_back(Some(target.clone()));
    glue::with_workbench(&mut r.app, |w| w.model.doc.seq = "ATGCATGCATGC".into());
    glue::run(&mut r.app, Cmd::Save);
    assert!(matches!(r.dialogs.asked().last(), Some(Asked::Save(_))));
    let text = std::fs::read_to_string(&target).unwrap();
    assert!(text.starts_with("LOCUS"));
    assert_eq!(r.app.tabs[0].title, "Untitled".to_string()); // the tab takes the file's name on the next frame
    // Save As to another file
    let copy = r.dir.join("copy.fa");
    r.dialogs.saves.lock().unwrap().push_back(Some(copy.clone()));
    glue::run(&mut r.app, Cmd::SaveAs);
    assert!(std::fs::read_to_string(&copy).unwrap().starts_with(">"));
}

#[test]
fn closing_a_tab_with_unsaved_changes_asks() {
    let mut r = rig("close");
    glue::run(&mut r.app, Cmd::New);
    let id = r.app.active.unwrap();
    glue::with_workbench(&mut r.app, |w| w.model.doc.seq = "ACGT".into());
    r.app.tabs[0].dirty = true;
    // Cancel (0): the tab stays
    r.dialogs.answer_boxes(&[0]);
    assert!(!glue::close_tab(&mut r.app, id));
    assert_eq!(r.app.tabs.len(), 1);
    // Close anyway (1): it closes
    r.dialogs.answer_boxes(&[1]);
    assert!(glue::close_tab(&mut r.app, id));
    assert!(r.app.tabs.is_empty());
    let asked: Vec<_> = r.dialogs.asked().into_iter().filter_map(|a| if let Asked::MessageBox(m) = a { Some(m.buttons) } else { None }).collect();
    assert_eq!(asked[0], vec!["Cancel", "Close anyway"]);
}

#[test]
fn benches_and_open_files_come_back_after_a_restart() {
    let mut r = rig("restart");
    let f = example_file(&r.dir, "synpuc.gb");
    glue::open_paths(&mut r.app, std::slice::from_ref(&f));
    r.app.new_bench();
    r.app.benches.last_mut().unwrap().name = "Cloning day".into();
    glue::run(&mut r.app, Cmd::NewGel);
    glue::persist(&mut r.app, 100.0, true);
    // a new run on the same data folder
    let mut again = AppCtx::default();
    glue::init(&mut again, native_in(&r.dir, Arc::new(ScriptedDialogs::new())), &[]);
    assert_eq!(again.benches.len(), 2);
    assert_eq!(again.benches[1].name, "Cloning day");
    assert_eq!(again.active_bench, 2);
    assert!(again.tabs.iter().any(|t| t.kind == ViewKind::Gel && t.bench == 2));
    let seq = again.tabs.iter().find(|t| t.kind == ViewKind::Sequence).expect("the sequence tab is restored");
    assert_eq!(seq.title, "synPUC");
    assert_eq!(seq.bench, 1);
}

#[test]
fn show_on_gel_opens_the_gel_with_the_digest() {
    let mut r = rig("gel");
    glue::open_paths(&mut r.app, &[example_file(&r.dir, "synpuc.gb")]);
    glue::with_workbench(&mut r.app, |w| w.requests.push(Request::SendToGel { doc_name: "synPUC".into(), enzymes: vec!["EcoRI".into(), "HindIII".into()], partial: false, singles: false }));
    drain(&mut r.app);
    let gel = r.app.tabs.iter().find(|t| t.kind == ViewKind::Gel).expect("gel tab");
    let id = gel.id;
    let lanes = r.app.tabs.iter_mut().find(|t| t.id == id).unwrap().view.as_mut().unwrap().as_any_mut().unwrap().downcast_mut::<GelView>().unwrap().model.lanes.len();
    assert!(lanes >= 2, "a ladder and the digest");
}

#[test]
fn the_cell_counter_saves_its_table_through_the_host() {
    let mut r = rig("cells");
    r.app.open(ViewKind::Cells, None);
    let id = r.app.active.unwrap();
    let t = r.app.tabs.iter_mut().find(|t| t.id == id).unwrap();
    t.view.as_mut().unwrap().as_any_mut().unwrap().downcast_mut::<CellCounterView>().unwrap().m.outbox.push(Outgoing::SaveCsv { name: "cell-counts".into(), bytes: b"a,b\n1,2\n".to_vec() });
    let out = r.dir.join("counts.csv");
    r.dialogs.saves.lock().unwrap().push_back(Some(out.clone()));
    glue::pump(&mut r.app);
    assert_eq!(std::fs::read(&out).unwrap(), b"a,b\n1,2\n");
}

#[test]
fn pictures_traces_and_many_records_go_to_the_right_place() {
    let mut r = rig("kinds");
    // a picture opens in the Gel Image Editor
    let png = clonebio_app::views::gel::png::encode_rgba(4, 4, &[200u8; 64]);
    let p = r.dir.join("gel.png");
    std::fs::write(&p, &png).unwrap();
    glue::open_paths(&mut r.app, &[p]);
    assert!(r.app.tabs.iter().any(|t| t.kind == ViewKind::GelImage));
    // a text that is not a sequence file is refused with a note and no tab
    let junk = r.dir.join("notes.txt");
    std::fs::write(&junk, "hello there, not a sequence at all 12345").unwrap();
    let n = r.app.tabs.len();
    glue::open_paths(&mut r.app, &[junk]);
    assert_eq!(r.app.tabs.len(), n);
    // a FASTA with more than eight records asks which to open
    let mut fa = String::new();
    for i in 0..12 { fa += &format!(">seq{i}\nATGCATGCATGCATGCATGC\n"); }
    let f = r.dir.join("many.fa");
    std::fs::write(&f, fa).unwrap();
    glue::open_paths(&mut r.app, &[f]);
    assert!(matches!(r.app.glue.modal, Some(Modal::Picker { .. })));
}

#[test]
fn sanger_and_bam_have_tab_kinds() {
    let mut r = rig("kindsb");
    glue::run(&mut r.app, Cmd::NewSanger);
    assert!(r.app.tabs.iter().any(|t| t.kind == ViewKind::Sanger && t.title == "Sanger reads"));
    let id = r.app.open(ViewKind::Bam, None);
    assert_eq!(r.app.tabs.iter().find(|t| t.id == id).unwrap().kind, ViewKind::Bam);
}

#[test]
fn every_menu_shortcut_is_unique_and_every_command_runs() {
    use clonebio_app::glue::menu::{menus, Entry};
    fn walk(es: &[Entry], out: &mut Vec<(String, glue::Cmd)>) { for e in es { match e { Entry::Item(_, c, Some(a), true) => out.push((format!("{:?}{:?}", a.key, a.modifiers()), c.clone())), Entry::Sub(_, s) => walk(s, out), _ => {} } } }
    let mut all = vec![];
    for (_, es) in menus() { walk(&es, &mut all); }
    let mut seen = std::collections::HashMap::new();
    for (k, c) in &all { if let Some(prev) = seen.insert(k.clone(), c.clone()) { assert_eq!(&prev, c, "{k} is used by two commands"); } }
    assert!(all.len() > 30);
    // the commands that need no dialog run on an empty application without trouble
    let mut r = rig("cmds");
    for c in [Cmd::New, Cmd::NewProtein, Cmd::NextTab, Cmd::PrevTab, Cmd::GoTab(0), Cmd::NewBench, Cmd::NewGel, Cmd::NewGelImage, Cmd::NewCells, Cmd::NewAlignment, Cmd::Cloning("golden"), Cmd::Undo, Cmd::Find, Cmd::SelectAll, Cmd::ToggleTopology, Cmd::DockTab(clonebio_app::views::workbench::Tab::Primers), Cmd::Help, Cmd::Shortcuts, Cmd::Settings, Cmd::ToggleSidebar] { glue::run(&mut r.app, c); }
    assert!(r.app.tabs.len() >= 7);
    let _ = WorkbenchView::new(None);
}

#[test]
fn notes_and_named_versions_are_kept_beside_the_file_and_come_back() {
    use clonebio_app::views::workbench::side::{Side, SideCtx};
    let r = rig("side");
    let n = r.app.glue.native.clone().unwrap();
    let folder = r.dir.join("lab");
    std::fs::create_dir_all(&folder).unwrap();
    let f = example_file(&folder, "synpuc.gb");
    n.roots.add_folder(&folder);
    let c = SideCtx { native: n.clone(), path: f.clone(), seq_id: Some("018bcfe5-6800-77da-af7a-9c4d73a57351".into()) };
    let mut side = Side::default();
    side.refresh(Some(&c));
    assert!(side.items.is_empty());
    assert!(side.add_note(&c, "ordered the primers on Monday"));
    let doc = clonebio_core::formats::parse_genbank(clonebio_core::examples::PLASMID_GB).remove(0);
    assert!(side.save_version(&c, "before the edit", &doc));
    side.refresh(Some(&c));
    let kinds: Vec<&str> = side.items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"note") && kinds.contains(&"version"), "{kinds:?}");
    assert!(folder.join(".clonebio").is_dir());
    let id = side.items.iter().find(|i| i["kind"] == "version").unwrap()["id"].as_str().unwrap().to_string();
    let back = side.read_version(&c, &id).expect("the version reads back");
    assert_eq!(back.seq, doc.seq);
    assert_eq!(back.features.len(), doc.features.len());
    // a file outside any opened folder keeps nothing and says why
    let other = example_file(&r.dir, "elsewhere.gb");
    let c2 = SideCtx { native: n, path: other, seq_id: None };
    assert!(!side.add_note(&c2, "x"));
    assert!(side.message.is_some());
}

/// Cmd +/- are the map's, not the window's: `zoom-in` moves the Zoom slider under Display, between 1 and 3, and `zoom-reset` puts it back.
/// (egui's own keyboard zoom, which scaled the whole application, is switched off in `App::new`.)
#[test]
fn the_zoom_commands_zoom_the_map_only() {
    let mut r = rig("zoom");
    let f = example_file(&r.dir, "synpuc.gb");
    r.dialogs.opens.lock().unwrap().push_back(Some(vec![f]));
    glue::run(&mut r.app, Cmd::Open);
    let zoom = |app: &mut AppCtx| glue::with_workbench(app, |w| w.display.zoom).unwrap();
    assert_eq!(zoom(&mut r.app), 1.0);
    for _ in 0..3 { glue::extras::run(&mut r.app, "zoom-in"); }
    assert_eq!(zoom(&mut r.app), 1.75);
    glue::extras::run(&mut r.app, "zoom-out");
    assert_eq!(zoom(&mut r.app), 1.5);
    for _ in 0..20 { glue::extras::run(&mut r.app, "zoom-in"); }
    assert_eq!(zoom(&mut r.app), 3.0, "the slider stops at 3");
    glue::extras::run(&mut r.app, "zoom-reset");
    assert_eq!(zoom(&mut r.app), 1.0);
    for _ in 0..8 { glue::extras::run(&mut r.app, "zoom-out"); }
    assert_eq!(zoom(&mut r.app), 1.0, "and at 1, which fits the window");
    // with the sequence alone on the stage there is no map to zoom
    glue::with_workbench(&mut r.app, |w| w.layout = 2);
    glue::extras::run(&mut r.app, "zoom-in");
    assert_eq!(zoom(&mut r.app), 1.0);
}
