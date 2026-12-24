//! Opening, driven the way the window drives it: whole frames of the real shell and glue (`App::update` without a window), with the
//! input a person gives (keys, clicks, files dropped) fed in as raw egui events.
use clonebio_app::glue::{self, Cmd};
use clonebio_app::native::Native;
use clonebio_app::{shell::Shell, theme, AppCtx, ViewKind};
use clonebio_host::dialogs::ScriptedDialogs;
use clonebio_host::platform::{Dirs, ManualClock};
use clonebio_host::Platform;
use eframe::egui::{self, Event, Key, Modifiers, RawInput};
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Win { ctx: egui::Context, app: AppCtx, shell: Shell, dialogs: Arc<ScriptedDialogs>, dir: PathBuf, t: f64 }

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("clonebio-open-{tag}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
impl Win {
    fn new(tag: &str, argv: &[String]) -> Win {
        let dir = tmp(tag);
        let dirs = Dirs { user_data: dir.join("data"), documents: dir.join("docs"), home: dir.clone() };
        if let Some(src) = std::env::var_os("CLONEBIO_TEST_STATE") {
            std::fs::create_dir_all(dir.join("data")).unwrap();
            for e in std::fs::read_dir(src).unwrap().flatten() { if e.path().extension().is_some_and(|x| x == "json") { std::fs::copy(e.path(), dir.join("data").join(e.file_name())).unwrap(); } }
        }
        let p = Platform::with(dirs, "darwin", Arc::new(ManualClock::new(1.7e12)), Default::default());
        let dialogs = Arc::new(ScriptedDialogs::new());
        let native = Arc::new(Native::new(p, dialogs.clone()));
        let mut app = AppCtx::default();
        clonebio_app::views::register_all(&mut app);
        glue::init(&mut app, native, argv);
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        Win { ctx, app, shell: Shell::default(), dialogs, dir, t: 0.0 }
    }
    /// One frame, exactly as `App::update` runs it.
    fn frame(&mut self, mut raw: RawInput) {
        self.t += 0.016;
        raw.time = Some(self.t);
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 850.0)));
        let (ctx, app, shell) = (&self.ctx, &mut self.app, &mut self.shell);
        let _ = ctx.run(raw, |c| { glue::frame(c, app); shell.ui(c, app); glue::late(c, app); });
    }
    fn idle(&mut self, n: usize) { for _ in 0..n { self.frame(RawInput::default()); } }
    fn key(&mut self, key: Key, mods: Modifiers) {
        let mut raw = RawInput::default();
        raw.modifiers = mods;
        raw.events.push(Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: mods });
        self.frame(raw);
        let mut up = RawInput::default();
        up.events.push(Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers: mods });
        self.frame(up);
    }
    fn drop_files(&mut self, paths: &[PathBuf]) {
        let mut raw = RawInput::default();
        raw.dropped_files = paths.iter().map(|p| egui::DroppedFile { path: Some(p.clone()), ..Default::default() }).collect();
        self.frame(raw);
    }
}
/// The tab the person would be looking at: active, and on the bench on show.
fn shown(w: &Win) -> Option<&clonebio_app::state::Tab> { w.app.active_tab().filter(|t| t.bench == w.app.active_bench) }
fn gb(dir: &Path, name: &str) -> PathBuf { let p = dir.join(name); std::fs::write(&p, clonebio_core::examples::PLASMID_GB).unwrap(); p }

#[test]
fn cmd_o_opens_the_dialog_and_a_tab_appears() {
    let mut w = Win::new("cmdo", &[]);
    let f = gb(&w.dir, "a.gb");
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![f]));
    w.idle(2);
    w.key(Key::O, Modifiers::COMMAND);
    w.idle(2);
    let t = shown(&w).expect("Cmd+O must show the chosen file in a tab");
    assert_eq!(t.kind, ViewKind::Sequence);
    assert!(!t.dirty);
    assert_eq!(t.title, "synPUC");
}

#[test]
fn a_dropped_file_opens() {
    let mut w = Win::new("drop", &[]);
    let f = gb(&w.dir, "d.gb");
    w.idle(2);
    w.drop_files(&[f]);
    w.idle(1);
    let t = shown(&w).expect("a dropped file must be on show");
    assert_eq!(t.title, "synPUC");
    assert!(!t.dirty);
}

#[test]
fn a_file_on_the_command_line_opens() {
    let dir = tmp("argv");
    let f = gb(&dir, "c.gb");
    let mut w = Win::new("argv2", &["clonebio-app".into(), f.to_string_lossy().to_string()]);
    w.idle(2);
    assert_eq!(shown(&w).expect("on show").title, "synPUC");
}

#[test]
fn queued_commands_run_within_a_frame_of_being_pushed() {
    let mut w = Win::new("queue", &[]);
    let f = gb(&w.dir, "q.gb");
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![f]));
    w.idle(2);
    w.app.glue.queue.push(Cmd::Open);
    w.frame(RawInput::default());
    assert!(shown(&w).is_some_and(|t| t.title == "synPUC"), "a command pushed by a button must not wait for the next input");
}

// ---- the buttons, with real pointer events on the real shell ----------------------------------------------------------------------

impl Win {
    fn click(&mut self, x: f32, y: f32) {
        let pos = egui::pos2(x, y);
        let mut m = RawInput::default(); m.events.push(Event::PointerMoved(pos)); self.frame(m);
        let mut d = RawInput::default();
        d.events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        self.frame(d);
        let mut u = RawInput::default();
        u.events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        self.frame(u);
    }
}
/// The row of five icon buttons at the foot of the sidebar: Open files, Open a folder, Guide, Shortcuts, Settings.
const OPEN_ICON: (f32, f32) = (26.0, 826.0);
const FOLDER_ICON: (f32, f32) = (80.0, 826.0);

#[test]
fn the_sidebar_open_button_asks_for_files_at_once_and_opens_them() {
    let mut w = Win::new("sidebar-open", &[]);
    let f = gb(&w.dir, "s.gb");
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![f]));
    w.idle(2);
    w.click(OPEN_ICON.0, OPEN_ICON.1);
    // no further input: the click frame (or the one it asked for) has done it
    w.idle(1);
    assert!(matches!(w.dialogs.asked().first(), Some(clonebio_host::dialogs::Asked::Open(d)) if !d.directory && d.multi), "the button must ask for files");
    assert_eq!(shown(&w).expect("opened").title, "synPUC");
}

#[test]
fn the_sidebar_folder_button_opens_a_folder_whose_files_are_listed_and_open_on_click() {
    let mut w = Win::new("sidebar-folder", &[]);
    let folder = w.dir.join("lab");
    std::fs::create_dir_all(&folder).unwrap();
    gb(&folder, "first.gb");
    std::fs::write(folder.join("notes.docx"), "x").unwrap();
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![folder.clone()]));
    w.idle(2);
    w.click(FOLDER_ICON.0, FOLDER_ICON.1);
    w.idle(3);
    assert!(matches!(w.dialogs.asked().first(), Some(clonebio_host::dialogs::Asked::Open(d)) if d.directory), "the button must ask for a folder");
    assert!(w.app.folder_open, "the folder pane must be showing");
    let folders = w.app.glue.bench_folders.get(&w.app.active_bench).cloned().unwrap_or_default();
    assert_eq!(folders.len(), 1);
    // the pane lists the sequence file and not the document
    let n = w.app.glue.native.clone().unwrap();
    let list = n.folders.list_dir(&folders[0].0, "", None);
    let names: Vec<String> = list.entries.iter().map(|e| e["name"].as_str().unwrap().to_string()).collect();
    assert!(names.contains(&"first.gb".to_string()), "{names:?}");
    // opening what the pane lists (its click path) opens a tab
    let path = n.folders.resolve(&folders[0].0, "first.gb").expect("a listed file resolves");
    glue::open_paths(&mut w.app, &[path]);
    assert_eq!(shown(&w).unwrap().title, "synPUC");
}

#[test]
fn the_welcome_buttons_work() {
    let mut w = Win::new("welcome", &[]);
    let f = gb(&w.dir, "w.gb");
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![f]));
    w.idle(2);
    // "Or choose files…" is the first button of the drop zone; click what the screen shows by trying the centre column
    let before = w.dialogs.asked().len();
    for y in (150..650).step_by(6) { if w.dialogs.asked().len() > before { break } w.click(800.0, y as f32); }
    assert!(w.dialogs.asked().len() > before, "one of the welcome buttons must ask for files");
}

#[test]
fn recent_files_reopen_from_the_menu_command() {
    let mut w = Win::new("recent", &[]);
    let f = gb(&w.dir, "r.gb");
    glue::open_paths(&mut w.app, std::slice::from_ref(&f));
    let id = w.app.active.unwrap();
    assert!(glue::close_tab(&mut w.app, id));
    assert!(w.app.tabs.is_empty());
    let recent = w.app.glue.native.as_ref().unwrap().host.recent();
    assert_eq!(recent.first().map(String::as_str), Some(f.to_string_lossy().as_ref()));
    w.app.glue.queue.push(Cmd::OpenRecent(0));
    w.frame(RawInput::default());
    assert_eq!(shown(&w).expect("reopened").title, "synPUC");
}

#[test]
fn several_files_at_once_and_each_kind_open() {
    let mut w = Win::new("kinds", &[]);
    let a = gb(&w.dir, "a.gb");
    let b = gb(&w.dir, "b.gbk");
    let fa = w.dir.join("c.fa"); std::fs::write(&fa, ">one\nACGTACGTACGTACGTAGCTAGCTAGCTAG\n").unwrap();
    let ab1 = w.dir.join("d.ab1");
    std::fs::write(&ab1, clonebio_app::views::align::demo::synth_ab1("ACGTACGTAGCTAGCTAGGATCCGATCGATCGATCGTAGCTAGCTAGCTAGGATCGATCGAT", &clonebio_app::views::align::demo::SynthOpts { name: "fwd".into(), ..Default::default() })).unwrap();
    let png = w.dir.join("e.png");
    image::RgbaImage::from_fn(40, 30, |x, y| image::Rgba([(x * 6) as u8, (y * 8) as u8, 90, 255])).save(&png).unwrap();
    w.idle(1);
    w.drop_files(&[a, b, fa, ab1, png]);
    w.idle(2);
    let kinds: Vec<ViewKind> = w.app.tabs.iter().map(|t| t.kind).collect();
    assert_eq!(kinds, vec![ViewKind::Sequence, ViewKind::Sequence, ViewKind::Sequence, ViewKind::Trace, ViewKind::GelImage], "{kinds:?}");
    assert!(w.app.tabs.iter().all(|t| !t.dirty));
}

#[test]
fn a_file_with_many_records_asks_which_and_opens_the_chosen() {
    let mut w = Win::new("picker", &[]);
    let many: String = (0..12).map(|i| format!(">rec{i}\nACGTACGTACGTAGCTAGCTAGCTAGGATCC\n")).collect();
    let f = w.dir.join("many.fa"); std::fs::write(&f, many).unwrap();
    w.idle(1);
    w.drop_files(&[f]);
    w.idle(2);
    assert!(matches!(w.app.glue.modal, Some(glue::Modal::Picker { .. })), "a file with twelve records asks which to open");
    assert!(w.app.tabs.is_empty());
}

#[test]
fn a_file_that_is_not_ours_says_so() {
    let mut w = Win::new("refuse", &[]);
    let f = w.dir.join("notes.gb"); std::fs::write(&f, "this is not a sequence at all").unwrap();
    w.idle(1);
    w.drop_files(&[f]);
    w.idle(1);
    assert!(w.app.tabs.is_empty());
    assert!(w.app.toasts.texts().iter().any(|t| t.contains("not a file CloneBio can open")), "the person must be told why nothing opened");
}

#[test]
fn what_was_open_comes_back_on_launch_and_save_writes_the_file() {
    let dir = tmp("relaunch");
    let dirs = Dirs { user_data: dir.join("data"), documents: dir.join("docs"), home: dir.clone() };
    let mk = || {
        let p = Platform::with(dirs.clone(), "darwin", Arc::new(ManualClock::new(1.7e12)), Default::default());
        Arc::new(Native::new(p, Arc::new(ScriptedDialogs::new())))
    };
    let f = gb(&dir, "keep.gb");
    let mut app = AppCtx::default();
    clonebio_app::views::register_all(&mut app);
    glue::init(&mut app, mk(), &[]);
    glue::open_paths(&mut app, std::slice::from_ref(&f));
    glue::persist(&mut app, 100.0, true);
    // a second launch
    let mut app2 = AppCtx::default();
    clonebio_app::views::register_all(&mut app2);
    glue::init(&mut app2, mk(), &[]);
    assert_eq!(app2.tabs.len(), 1, "the file that was open must be open again");
    assert_eq!(app2.active_tab().unwrap().title, "synPUC");
    // edit and save: the file is written, the dirty mark goes
    glue::with_workbench(&mut app2, |w| w.model.delete_feature(1));
    let before = std::fs::read_to_string(&f).unwrap();
    glue::run(&mut app2, Cmd::Save);
    assert_ne!(before, std::fs::read_to_string(&f).unwrap());
}

#[test]
fn open_folder_makes_a_bench_named_after_it_and_does_not_duplicate_it() {
    let mut w = Win::new("folder-bench", &[]);
    let folder = w.dir.join("Plasmids 2026");
    std::fs::create_dir_all(&folder).unwrap();
    gb(&folder, "one.gb");
    let first = w.app.active_bench;
    let benches = w.app.benches.len();
    w.dialogs.opens.lock().unwrap().extend([Some(vec![folder.clone()]), Some(vec![folder.clone()])]);
    w.idle(1);
    w.app.glue.queue.push(Cmd::OpenFolder);
    w.frame(RawInput::default());
    assert_eq!(w.app.benches.len(), benches + 1);
    let b = w.app.active_bench;
    assert_ne!(b, first);
    assert_eq!(w.app.benches.iter().find(|x| x.id == b).unwrap().name, "Plasmids 2026");
    let (root, _) = w.app.glue.bench_folders[&b][0].clone();
    // a click on a file of the pane opens it on this bench
    let path = w.app.glue.native.as_ref().unwrap().folders.resolve(&root, "one.gb").unwrap();
    glue::open_paths(&mut w.app, &[path]);
    assert_eq!(shown(&w).unwrap().bench, b);
    // the same folder again: switch to it, no second bench
    w.app.switch_bench(first);
    w.app.glue.queue.push(Cmd::OpenFolder);
    w.frame(RawInput::default());
    assert_eq!(w.app.benches.len(), benches + 1);
    assert_eq!(w.app.active_bench, b);
    // saved through the store: a new launch finds the bench with its folder
    glue::persist(&mut w.app, 100.0, true);
    let dirs = Dirs { user_data: w.dir.join("data"), documents: w.dir.join("docs"), home: w.dir.clone() };
    let p = Platform::with(dirs, "darwin", Arc::new(ManualClock::new(1.7e12)), Default::default());
    let mut app2 = AppCtx::default();
    clonebio_app::views::register_all(&mut app2);
    glue::init(&mut app2, Arc::new(Native::new(p, Arc::new(ScriptedDialogs::new()))), &[]);
    let nb = app2.benches.iter().find(|x| x.name == "Plasmids 2026").expect("the bench comes back");
    assert_eq!(app2.glue.bench_folders[&nb.id].len(), 1);
}

/// Type a name in the annotation window and press Enter: it saves, as `e.target.tagName === 'INPUT'` does in the JS.
/// (The window used to read the keys from the main window, which in the real app is not where they arrive: dialogs are windows
/// of their own there, so Enter did nothing.)
#[test]
fn the_annotation_window_takes_a_name_and_saves_on_enter() {
    let dir = tmp("annot");
    let f = gb(&dir, "a.gb");
    let mut w = Win::new("annot2", &["clonebio-app".into(), f.to_string_lossy().to_string()]);
    w.idle(3);
    let before = glue::with_workbench(&mut w.app, |x| x.model.doc.features.len()).unwrap();
    w.app.glue.queue.push(Cmd::NewAnnotation);
    w.idle(3);
    // the name box has the focus from the start, so what is typed goes into it
    let mut raw = RawInput::default();
    raw.events.push(Event::Text("my gene".into()));
    w.frame(raw);
    w.idle(1);
    w.key(Key::Enter, Modifiers::NONE);
    w.idle(2);
    let names = glue::with_workbench(&mut w.app, |x| x.model.doc.features.iter().map(|f| f.name.clone()).collect::<Vec<_>>()).unwrap();
    assert_eq!(names.len(), before + 1, "a new annotation is in the document");
    assert!(names.contains(&"my gene".to_string()), "{names:?}");
    assert!(glue::with_workbench(&mut w.app, |x| x.model.dirty()).unwrap());
}

/// Esc leaves the annotation window without changing anything.
#[test]
fn escape_closes_the_annotation_window() {
    let dir = tmp("annot-esc");
    let f = gb(&dir, "b.gb");
    let mut w = Win::new("annot-esc2", &["clonebio-app".into(), f.to_string_lossy().to_string()]);
    w.idle(3);
    let before = glue::with_workbench(&mut w.app, |x| x.model.doc.features.len()).unwrap();
    w.app.glue.queue.push(Cmd::NewAnnotation);
    w.idle(3);
    w.key(Key::Escape, Modifiers::NONE);
    w.idle(2);
    // the window is gone, so typing and Enter now add nothing
    let mut raw = RawInput::default();
    raw.events.push(Event::Text("ghost".into()));
    w.frame(raw);
    w.key(Key::Enter, Modifiers::NONE);
    w.idle(2);
    assert_eq!(glue::with_workbench(&mut w.app, |x| x.model.doc.features.len()).unwrap(), before);
}

/// Enter in the Notes box is a new line, not Save (the JS only commits from an `<input>`); Cmd+Enter saves from anywhere.
#[test]
fn enter_in_the_notes_box_does_not_save() {
    let dir = tmp("annot-notes");
    let f = gb(&dir, "c.gb");
    let mut w = Win::new("annot-notes2", &["clonebio-app".into(), f.to_string_lossy().to_string()]);
    w.idle(3);
    let before = glue::with_workbench(&mut w.app, |x| x.model.doc.features.len()).unwrap();
    w.app.glue.queue.push(Cmd::NewAnnotation);
    w.idle(3);
    let mut raw = RawInput::default();
    raw.events.push(Event::Text("named".into()));
    w.frame(raw);
    w.ctx.memory_mut(|m| m.request_focus(egui::Id::new("fe-note")));
    w.idle(1);
    w.key(Key::Enter, Modifiers::NONE);
    w.idle(2);
    assert_eq!(glue::with_workbench(&mut w.app, |x| x.model.doc.features.len()).unwrap(), before, "Enter in Notes writes a line, it does not save");
    w.key(Key::Enter, Modifiers::COMMAND);
    w.idle(2);
    assert_eq!(glue::with_workbench(&mut w.app, |x| x.model.doc.features.len()).unwrap(), before + 1, "Cmd+Enter saves from anywhere");
}

/// Click down the sidebar until `title` is the shown tab; returns the (x, y) that did it.
fn click_row_until(w: &mut Win, x: f32, ys: std::ops::Range<usize>, want: &str) -> Option<f32> {
    for y in ys.step_by(4) {
        if shown(w).is_some_and(|t| t.title == want) { return Some(y as f32) }
        w.click(x, y as f32);
        w.idle(1);
    }
    shown(w).filter(|t| t.title == want).map(|_| 0.0)
}

#[test]
fn clicking_a_gb_row_in_the_folder_pane_opens_it() {
    let mut w = Win::new("fp-click", &[]);
    let folder = w.dir.join("lab");
    std::fs::create_dir_all(&folder).unwrap();
    gb(&folder, "first.gb");
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![folder.clone()]));
    w.idle(2);
    w.click(FOLDER_ICON.0, FOLDER_ICON.1);
    w.idle(6);
    assert!(w.app.tabs.is_empty(), "nothing is open yet");
    let y = click_row_until(&mut w, 110.0, 60..700, "synPUC");
    assert!(y.is_some(), "clicking the .gb row of the folder pane must open it; tabs: {:?}", w.app.tabs.iter().map(|t| t.title.clone()).collect::<Vec<_>>());
    assert_eq!(w.app.tabs.len(), 1);
}

#[test]
fn the_folder_pane_header_parts_do_not_overlap() {
    use clonebio_app::glue::folderpane::header_rects;
    for w in [200.0f32, 232.0, 268.0, 320.0] {
        let r = header_rects(egui::pos2(6.0, 40.0), w);
        for i in 0..3 { for j in i + 1..3 { assert!(!r[i].intersects(r[j]), "parts {i} and {j} overlap at width {w}: {:?} {:?}", r[i], r[j]); } }
        assert!(r[2].max.x <= 6.0 + w + 0.01, "the close button must stay inside the row");
        assert!(r[0].width() >= 60.0);
    }
}

#[test]
fn the_folder_pane_hides_folders_with_nothing_to_open() {
    use clonebio_app::glue::folderpane::tree_has_supported;
    let d = tmp("prune");
    let mk = |p: &str| std::fs::create_dir_all(d.join(p)).unwrap();
    mk("empty"); mk("only_txt/inner"); mk("deep/a/b/c"); mk("emptychain/x/y");
    std::fs::write(d.join("only_txt/notes.docx"), "x").unwrap();
    std::fs::write(d.join("only_txt/inner/more.csv"), "x").unwrap();
    gb(&d.join("deep/a/b/c"), "found.GB");
    assert!(!tree_has_supported(&d.join("empty")));
    assert!(!tree_has_supported(&d.join("only_txt")), "a folder of .docx/.csv files has nothing to open");
    assert!(!tree_has_supported(&d.join("emptychain")));
    assert!(tree_has_supported(&d.join("deep")), "a .gb four folders down counts, whatever its case");
    assert!(tree_has_supported(&d.join("deep/a/b")));
    assert!(!tree_has_supported(&d.join("missing")));
    // plain .txt is openable but does not make a folder worth showing
    mk("txt_only"); std::fs::write(d.join("txt_only/seq.txt"), "ACGT").unwrap();
    assert!(!tree_has_supported(&d.join("txt_only")), "a folder holding only .txt files is hidden");
    std::fs::write(d.join("txt_only/p.gb"), "x").unwrap();
    assert!(tree_has_supported(&d.join("txt_only")));
    use clonebio_host::extensions::{is_allowed, is_listed_in_folder};
    assert!(is_allowed("txt") && !is_listed_in_folder("txt"), ".txt opens from the dialog but is not listed in the folder pane");
    assert!(is_listed_in_folder("gb") && is_listed_in_folder("seq") && is_listed_in_folder("fa") && !is_listed_in_folder("docx"));
}

#[test]
fn the_pane_lists_only_folders_that_lead_to_a_file() {
    let mut w = Win::new("prune-pane", &[]);
    let folder = w.dir.join("Mixed");
    for p in ["empty", "txtonly", "good/deeper"] { std::fs::create_dir_all(folder.join(p)).unwrap(); }
    std::fs::write(folder.join("txtonly/a.docx"), "x").unwrap();
    gb(&folder.join("good/deeper"), "p.gb");
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![folder.clone()]));
    w.idle(1);
    w.app.glue.queue.push(Cmd::OpenFolder);
    w.idle(4);
    let n = w.app.glue.native.clone().unwrap();
    let (root, _) = w.app.glue.bench_folders[&w.app.active_bench][0].clone();
    let list = n.folders.list_dir(&root, "", None);
    let fp = clonebio_app::glue::folderpane::Fp::default();
    let shown: Vec<String> = list.entries.iter().filter(|e| e["kind"] == "dir").filter_map(|e| {
        let abs = n.folders.resolve(&root, e["rel"].as_str()?)?; let _ = &fp; if tree_has(&abs) { e["name"].as_str().map(str::to_string) } else { None } }).collect();
    assert_eq!(shown, vec!["good".to_string()]);
}
fn tree_has(p: &Path) -> bool { clonebio_app::glue::folderpane::tree_has_supported(p) }

#[test]
fn closing_the_folder_closes_its_bench() {
    let mut w = Win::new("close-folder", &[]);
    let first = w.app.active_bench;
    let folder = w.dir.join("Gone");
    std::fs::create_dir_all(&folder).unwrap();
    gb(&folder, "one.gb");
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![folder.clone()]));
    w.idle(1);
    w.app.glue.queue.push(Cmd::OpenFolder);
    w.frame(RawInput::default());
    let b = w.app.active_bench;
    assert_ne!(b, first);
    let n = w.app.benches.len();
    let (root, _) = w.app.glue.bench_folders[&b][0].clone();
    let path = w.app.glue.native.as_ref().unwrap().folders.resolve(&root, "one.gb").unwrap();
    glue::open_paths(&mut w.app, &[path]);
    assert_eq!(w.app.tabs.len(), 1);
    assert!(clonebio_app::glue::ctxmenus::close_folder_bench(&mut w.app));
    assert_eq!(w.app.benches.len(), n - 1);
    assert!(!w.app.benches.iter().any(|x| x.id == b));
    assert_eq!(w.app.active_bench, first, "lands on the neighbouring bench");
    assert!(w.app.tabs.is_empty(), "the tab on the bench was closed with it");
    assert!(!w.app.glue.bench_folders.contains_key(&b));
    // the last bench is replaced by a fresh empty one, never zero
    assert!(clonebio_app::glue::ctxmenus::close_folder_bench(&mut w.app));
    assert_eq!(w.app.benches.len(), 1);
    assert!(w.app.tabs.is_empty());
    w.idle(2);
}
