//! The sequence view, driven the way the window drives it: whole frames of the real shell and glue (`App::update` without a window), with the
//! input a person gives (keys, clicks, files dropped) fed in as raw egui events.
use clonebio_app::glue::{self, Cmd};
use clonebio_app::native::Native;
use clonebio_app::{shell::Shell, theme, AppCtx};
use clonebio_host::dialogs::ScriptedDialogs;
use clonebio_host::platform::{Dirs, ManualClock};
use clonebio_host::Platform;
use eframe::egui::{self, Event, Key, Modifiers, RawInput};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[allow(dead_code)] // not called today; kept as part of the module's helper set
struct Win { ctx: egui::Context, app: AppCtx, shell: Shell, dialogs: Arc<ScriptedDialogs>, dir: PathBuf, t: f64, out: Option<egui::FullOutput>, copied: Vec<String> }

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
        Win { ctx, app, shell: Shell::default(), dialogs, dir, t: 0.0, out: None, copied: vec![] }
    }
    /// One frame, exactly as `App::update` runs it.
    fn frame(&mut self, mut raw: RawInput) {
        self.t += 0.016;
        raw.time = Some(self.t);
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 850.0)));
        let (ctx, app, shell) = (&self.ctx, &mut self.app, &mut self.shell);
        self.out = Some(ctx.run(raw, |c| { glue::frame(c, app); shell.ui(c, app); glue::late(c, app); }));
        if let Some(o) = &self.out { for c in &o.platform_output.commands { if let egui::OutputCommand::CopyText(t) = c { self.copied.push(t.clone()) } } }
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
    #[allow(dead_code)] // not called today; kept as part of the module's helper set
    fn drop_files(&mut self, paths: &[PathBuf]) {
        let mut raw = RawInput::default();
        raw.dropped_files = paths.iter().map(|p| egui::DroppedFile { path: Some(p.clone()), ..Default::default() }).collect();
        self.frame(raw);
    }
}

fn gb(dir: &Path, name: &str) -> PathBuf { let p = dir.join(name); std::fs::write(&p, clonebio_core::examples::PLASMID_GB).unwrap(); p }
fn texts(sh: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
    match sh {
        egui::epaint::Shape::Text(t) => out.push((t.galley.job.text.clone(), egui::Rect::from_min_size(t.pos, t.galley.size()))),
        egui::epaint::Shape::Vec(v) => for x in v { texts(x, out) },
        _ => {}
    }
}
fn bounds(sh: &egui::epaint::Shape, out: &mut Vec<egui::Rect>) {
    use egui::epaint::Shape::*;
    match sh {
        Vec(v) => for x in v { bounds(x, out) },
        Circle(c) => out.push(egui::Rect::from_center_size(c.center, egui::vec2(c.radius * 2.0, c.radius * 2.0))),
        Path(p) if p.points.len() > 24 => { out.push(egui::Rect::from_points(&p.points)) },
        _ => {}
    }
}
impl Win {
    /// The ring's centre and radius as drawn: the largest round outline in the map's half of the window.
    fn ring(&self) -> (egui::Pos2, f32) {
        let mut v = vec![]; if let Some(o) = &self.out { for c in &o.shapes { bounds(&c.shape, &mut v); } }
        let r = v.into_iter().filter(|r| r.min.x > 250.0 && r.max.x < 640.0 && (r.width() - r.height()).abs() < 3.0 && r.width() > 100.0).max_by(|a, b| a.width().total_cmp(&b.width())).expect("the ring");
        (r.center(), r.width() / 2.0)
    }
    fn on_screen(&self) -> Vec<(String, egui::Rect)> { let mut v = vec![]; if let Some(o) = &self.out { for c in &o.shapes { texts(&c.shape, &mut v); } } v }
    fn ptr(&mut self, pos: egui::Pos2, pressed: Option<bool>) {
        let mut raw = RawInput::default();
        raw.events.push(Event::PointerMoved(pos));
        if let Some(p) = pressed { raw.events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: p, modifiers: Modifiers::NONE }); }
        self.frame(raw);
    }
    /// A real mouse drag: press, move in steps of about 4 px (a mouse reports often), release.
    fn drag(&mut self, from: egui::Pos2, to: egui::Pos2) {
        self.ptr(from, None); self.ptr(from, Some(true));
        let steps = ((to - from).length() / 4.0).ceil().max(1.0) as usize;
        for i in 1..=steps { self.ptr(from + (to - from) * (i as f32 / steps as f32), None); }
        self.ptr(to, Some(false)); self.idle(2);
    }
    /// A drag along an arc about `c`, from angle `a0` to `a1` (radians clockwise from twelve o'clock), at radius `r`.
    fn arc(&mut self, c: egui::Pos2, r: f32, a0: f32, a1: f32) {
        let at = |a: f32| c + egui::vec2(r * a.sin(), -r * a.cos());
        self.ptr(at(a0), None); self.ptr(at(a0), Some(true));
        let steps = (((a1 - a0).abs() * r) / 4.0).ceil().max(1.0) as usize;
        for i in 1..=steps { self.ptr(at(a0 + (a1 - a0) * i as f32 / steps as f32), None); if std::env::var_os("DBG").is_some() { let sel = self.selection(); println!("step {i} at {:?} sel {sel:?}", at(a0 + (a1 - a0) * i as f32 / steps as f32)); } }
        self.ptr(at(a1), Some(false)); self.idle(2);
    }
    fn selection(&mut self) -> Option<(i64, i64)> { glue::with_workbench(&mut self.app, |x| x.model.selection).flatten() }
}

const N: f64 = 2657.0;
fn base_at(a: f64) -> i64 { ((a.rem_euclid(std::f64::consts::TAU)) / std::f64::consts::TAU * N).round() as i64 % 2657 }
fn open() -> (Win, egui::Pos2) {
    let dir = tmp("mapsel"); let f = gb(&dir, "a.gb");
    let mut w = Win::new("mapsel", &["clonebio-app".into(), f.to_string_lossy().to_string()]);
    w.idle(6);
    let t = w.on_screen().into_iter().find(|(t, r)| t == "2,657 bp" && r.min.x > 400.0 && r.min.y > 300.0).expect("the map's centre text");
    let _ = t;
    let (c, r) = w.ring();
    println!("ring {c:?} r={r}");
    (w, c)
}

#[test]
fn dragging_clockwise_selects_start_to_end() {
    let (mut w, c) = open();
    w.arc(c, 62.0, 0.3, 1.0);
    assert_eq!(w.selection(), Some((base_at(0.3), base_at(1.0))), "clockwise");
}
#[test]
fn dragging_anticlockwise_selects_end_to_start() {
    let (mut w, c) = open();
    w.arc(c, 62.0, 1.0, 0.3);
    assert_eq!(w.selection(), Some((base_at(0.3), base_at(1.0))), "anticlockwise");
}
/// Waypoints of one drag on the ring, in radians clockwise from twelve o'clock (they may go past a full turn or below zero).
impl Win {
    fn arcs(&mut self, c: egui::Pos2, r: f32, angles: &[f32]) {
        let at = |a: f32| c + egui::vec2(r * a.sin(), -r * a.cos());
        self.ptr(at(angles[0]), None); self.ptr(at(angles[0]), Some(true));
        for w in angles.windows(2) {
            let steps = (((w[1] - w[0]).abs() * r) / 4.0).ceil().max(1.0) as usize;
            for i in 1..=steps { self.ptr(at(w[0] + (w[1] - w[0]) * i as f32 / steps as f32), None); }
        }
        let last = *angles.last().unwrap();
        self.ptr(at(last), Some(false)); self.idle(2);
    }
    fn hud(&self) -> Option<String> { self.on_screen().into_iter().map(|x| x.0).find(|t| t.starts_with("Selected ")) }
}
fn wrapped(from: f64, to: f64) -> (i64, i64) { (base_at(from), base_at(to)) }

#[test]
fn dragging_clockwise_across_the_origin_selects_the_arc_swept_through_it() {
    let (mut w, c) = open();
    w.arc(c, 62.0, 5.8, 6.2832 + 0.4);
    let (f, t) = wrapped(5.8, 0.4);
    assert!(f > t, "a wrapping range");
    assert_eq!(w.selection(), Some((f, t)));
    let len = 2657 - f + t;
    assert!(w.hud().is_some_and(|h| h.contains(&format!("{len} bp")) || h.contains(&format!("{},{:03} bp", len / 1000, len % 1000))), "HUD {:?} for {len} bp", w.hud());
}
#[test]
fn dragging_anticlockwise_across_the_origin_selects_the_same_arc() {
    let (mut w, c) = open();
    w.arc(c, 62.0, 0.4, -0.4832);          // 5.8 the other way round
    assert_eq!(w.selection(), Some(wrapped(5.8, 0.4)));
}
#[test]
fn going_across_the_origin_and_back_returns_to_a_plain_range() {
    let (mut w, c) = open();
    w.arcs(c, 62.0, &[5.8, 6.2832 + 0.4, 6.0]);
    assert_eq!(w.selection(), Some(wrapped(5.8, 6.0)), "no wrap once it is back before the origin");
    assert!(w.selection().is_some_and(|(f, t)| f < t));
}
#[test]
fn a_full_turn_selects_the_whole_molecule_and_no_more() {
    let (mut w, c) = open();
    w.arcs(c, 62.0, &[1.0, 1.0 + 3.1, 1.0 + 6.2, 1.0 + 7.5]);
    assert_eq!(w.selection(), Some((0, 2657)));
}
#[test]
fn a_wrapped_selection_reads_across_the_origin() {
    let (mut w, c) = open();
    let seq = doc_seq(&mut w);
    w.arc(c, 62.0, 6.0, 6.2832 + 0.2);
    let (f, t) = w.selection().unwrap();
    assert!(f > t);
    let want = format!("{}{}", &seq[f as usize..], &seq[..t as usize]);
    assert_eq!(glue::with_workbench(&mut w.app, |x| x.model.selected_text()).unwrap().as_deref(), Some(want.as_str()), "the model's copy text");
}
#[test]
fn the_linear_map_selects_the_same_range_either_way() {
    let (mut w, _) = open();
    w.app.glue.queue.push(Cmd::ToggleTopology);
    w.idle(6);
    // somewhere on the linear map's empty canvas, below the drawing's first lines; the title row is at the top
    let y = 520.0;
    w.drag(egui::pos2(330.0, y), egui::pos2(520.0, y));
    let fwd = w.selection().expect("a forward drag selects");
    w.drag(egui::pos2(300.0, y - 80.0), egui::pos2(300.0, y - 80.0));       // a click clears it
    w.drag(egui::pos2(520.0, y), egui::pos2(330.0, y));
    let back = w.selection().expect("a backward drag selects");
    assert!(fwd.0 < fwd.1 && fwd.1 - fwd.0 > 100, "{fwd:?}");
    assert_eq!(fwd, back, "forward and backward drags over the same two points give one range");
}

#[test]
fn the_ring_selects_the_same_range_either_way_to_the_base() {
    let (mut w, c) = open();
    w.arc(c, 62.0, 2.0, 3.5);
    let fwd = w.selection().unwrap();
    w.arc(c, 62.0, 3.5, 2.0);
    assert_eq!(w.selection().unwrap(), fwd);
    assert_eq!(fwd, (base_at(2.0), base_at(3.5)));
}

#[test]
fn the_sequence_text_selects_the_same_range_either_way() {
    let (mut w, _) = open();
    for _ in 0..12 { let mut raw = RawInput::default(); raw.events.push(Event::PointerMoved(egui::pos2(900.0, 400.0))); raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -120.0), modifiers: Modifiers::NONE }); w.frame(raw); }
    w.idle(4);
    let rows: Vec<(String, egui::Rect)> = w.on_screen().into_iter().filter(|(t, r)| t.len() > 30 && t.chars().filter(|c| "ACGT ".contains(*c)).count() == t.len() && r.min.x > 700.0).collect();
    let (_, r) = rows.iter().find(|x| x.1.min.y > 600.0 && x.1.max.y < 800.0).unwrap().clone();           // past the last annotation: a press on an annotation selects it instead
    println!("row {r:?} of {:?}", rows.iter().map(|x| x.1.min.y).collect::<Vec<_>>());
    let (a, b) = (egui::pos2(r.min.x + r.width() * 0.2, r.center().y), egui::pos2(r.min.x + r.width() * 0.7, r.center().y));
    w.drag(a, b);
    let fwd = w.selection().expect("forward");
    w.drag(egui::pos2(r.min.x + 5.0, r.center().y - 60.0), egui::pos2(r.min.x + 5.0, r.center().y - 60.0));
    w.drag(b, a);
    let back = w.selection().expect("backward");
    assert!(fwd.0 < fwd.1, "{fwd:?}");
    assert_eq!(fwd, back);
}

fn doc_seq(w: &mut Win) -> String { glue::with_workbench(&mut w.app, |x| x.model.doc.seq.clone()).unwrap() }
/// Every annotation as `(name, [(from, to)])`.
fn feats(w: &mut Win) -> Vec<(String, Vec<(i64, i64)>)> {
    glue::with_workbench(&mut w.app, |x| x.model.doc.features.iter().map(|f| (f.name.clone(), f.locations.iter().map(|l| (l.from, l.to)).collect())).collect()).unwrap()
}
impl Win {
    fn click_text(&mut self, text: &str) {
        let r = self.on_screen().into_iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text:?} is not on screen: {:?}", self.on_screen().iter().map(|x| x.0.clone()).collect::<Vec<_>>())).1;
        let pos = r.center();
        self.ptr(pos, None); self.ptr(pos, Some(true)); self.ptr(pos, Some(false)); self.idle(3);
    }
    fn type_text(&mut self, t: &str) { let mut raw = RawInput::default(); raw.events.push(Event::Text(t.into())); self.frame(raw); self.idle(2); }
    fn has_text(&self, t: &str) -> bool { self.on_screen().iter().any(|x| x.0.contains(t)) }
    fn select(&mut self, from: i64, to: i64) {
        glue::with_workbench(&mut self.app, |x| x.model.select(Some((from, to)), Default::default())).unwrap();
        self.idle(3);
    }
    fn insert_dialog(&mut self) { self.app.glue.queue.push(Cmd::InsertBases); self.idle(4); assert!(self.has_text("Nothing to insert yet"), "the Insert window is up"); }
}
fn revcomp(s: &str) -> String { s.chars().rev().map(|c| match c { 'A' => 'T', 'T' => 'A', 'C' => 'G', 'G' => 'C', x => x }).collect() }

#[test]
fn insert_at_the_cursor_enter_applies_features_shift_and_undo_restores() {
    let (mut w, _) = open();
    let (seq0, f0) = (doc_seq(&mut w), feats(&mut w));
    w.select(100, 100);
    w.insert_dialog();
    assert!(w.has_text("Between base 100 and 101"), "{:?}", w.on_screen().iter().map(|x| x.0.clone()).collect::<Vec<_>>());
    w.type_text("gaa ttc\n12 gg");
    assert!(w.has_text("8 bp will be inserted"), "spaces, numbers and the line break are ignored");
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    assert!(!w.has_text("Nothing to insert yet") && !w.has_text("will be inserted"), "the window closed");
    let seq1 = doc_seq(&mut w);
    assert_eq!(seq1.len(), seq0.len() + 8);
    assert_eq!(&seq1[100..108], "GAATTCGG");
    assert_eq!(&seq1[..100], &seq0[..100]); assert_eq!(&seq1[108..], &seq0[100..]);
    // annotations after the cursor moved along by 8; those before did not; one that spans it grew
    let f1 = feats(&mut w);
    assert_eq!(f0.len(), f1.len());
    for (a, b) in f0.iter().zip(&f1) {
        for (la, lb) in a.1.iter().zip(&b.1) {
            let shift = |p: i64, end: bool| if p > 100 || (p == 100 && !end) { p + 8 } else { p };
            assert_eq!(*lb, (shift(la.0, false), shift(la.1, true)), "{} {:?} -> {:?}", a.0, la, lb);
        }
    }
    assert_eq!(w.selection(), Some((108, 108)), "the cursor is after what went in");
    w.app.glue.queue.push(Cmd::Undo); w.idle(4);
    assert_eq!(doc_seq(&mut w), seq0, "undo puts the sequence back");
    assert_eq!(feats(&mut w), f0, "and the annotations");
}

#[test]
fn insert_over_a_selection_replaces_it() {
    let (mut w, _) = open();
    let (seq0, f0) = (doc_seq(&mut w), feats(&mut w));
    w.select(200, 210);
    w.insert_dialog();
    assert!(w.has_text("In place of the selected 10 bp"));
    w.type_text("tt");
    w.click_text("Insert");                                   // the button, not the key
    let seq1 = doc_seq(&mut w);
    assert_eq!(seq1.len(), seq0.len() - 8);
    assert_eq!(&seq1[200..202], "TT");
    assert_eq!(&seq1[202..], &seq0[210..]);
    for (a, b) in f0.iter().zip(&feats(&mut w)) { if a.1[0].0 >= 210 { assert_eq!(b.1[0].0, a.1[0].0 - 8, "{}", a.0) } }
    println!("DBG before undo len {} can_undo {:?}", doc_seq(&mut w).len(), glue::with_workbench(&mut w.app, |x| x.model.can_undo()));
    w.app.glue.queue.push(Cmd::Undo); w.idle(4);
    println!("DBG after undo len {} (orig {})", doc_seq(&mut w).len(), seq0.len());
    assert_eq!(doc_seq(&mut w), seq0);
    assert_eq!(feats(&mut w), f0);
}

#[test]
fn insert_the_reverse_complement_and_a_run_of_n() {
    let (mut w, _) = open();
    let seq0 = doc_seq(&mut w);
    w.select(50, 50);
    w.insert_dialog();
    w.type_text("GGATCCAAAT");
    w.click_text("Insert the reverse complement");
    assert!(w.has_text("10 bp will be inserted"));
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    let seq1 = doc_seq(&mut w);
    assert_eq!(&seq1[50..60], revcomp("GGATCCAAAT"));
    // a run of N: the default of 100
    w.select(10, 10);
    w.insert_dialog();
    w.click_text("Insert unknown bases (N)");
    assert!(w.has_text("100 bp will be inserted"), "{:?}", w.on_screen().iter().map(|x| x.0.clone()).filter(|t| t.contains("bp")).collect::<Vec<_>>());
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    let seq2 = doc_seq(&mut w);
    assert_eq!(seq2.len(), seq0.len() + 110);
    assert_eq!(&seq2[10..110], "N".repeat(100));
}

#[test]
fn insert_with_nothing_selected_goes_at_the_end_and_escape_changes_nothing() {
    let (mut w, _) = open();
    let seq0 = doc_seq(&mut w);
    w.select(0, 0);
    glue::with_workbench(&mut w.app, |x| x.model.select(None, Default::default()));
    w.idle(3);
    w.insert_dialog();
    assert!(w.has_text("At the very end"));
    w.type_text("acgt");
    w.key(Key::Escape, Modifiers::NONE); w.idle(3);
    assert_eq!(doc_seq(&mut w), seq0, "Esc inserts nothing");
    assert!(!w.has_text("will be inserted"), "and closes the window");
    w.insert_dialog();
    w.type_text("acgt"); w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    let s = doc_seq(&mut w);
    assert!(s.ends_with("ACGT") && s.len() == seq0.len() + 4);
}

#[test]
fn bad_letters_are_ignored_and_nothing_to_insert_blocks_enter() {
    let (mut w, _) = open();
    let seq0 = doc_seq(&mut w);
    w.select(5, 5);
    w.insert_dialog();
    w.key(Key::Enter, Modifiers::NONE); w.idle(2);
    assert!(w.has_text("Nothing to insert yet"), "Enter with nothing typed keeps the window");
    assert_eq!(doc_seq(&mut w), seq0);
    w.type_text("xz 123 jol");
    assert!(w.has_text("Nothing to insert yet"));
}

// ── usability audit: clicking, shift-clicking, typing, deleting and pasting, as a person does it ──
impl Win {
    fn click_at(&mut self, pos: egui::Pos2, mods: Modifiers) {
        let mut mv = RawInput::default(); mv.modifiers = mods; mv.events.push(Event::PointerMoved(pos)); self.frame(mv);
        let mut dn = RawInput::default(); dn.modifiers = mods; dn.events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: mods }); self.frame(dn);
        let mut up = RawInput::default(); up.modifiers = mods; up.events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: mods }); self.frame(up);
        self.idle(3);
    }
    fn paste(&mut self, t: &str) { let mut raw = RawInput::default(); raw.events.push(Event::Paste(t.into())); self.frame(raw); self.idle(3); }
}
fn row_pos(w: &Win, row: usize, base_in_row: usize) -> egui::Pos2 {
    // the lines of bases (forward strand, then its complement underneath), top to bottom; the fonts differ from machine to machine
    let mut rows: Vec<_> = w.on_screen().into_iter().filter(|(t, r)| t.len() > 30 && t.chars().all(|c| "ACGTN ".contains(c)) && r.min.x > 250.0).collect();
    rows.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    assert!(rows.len() >= (row + 1) * 2, "{} lines of bases on screen", rows.len());
    let (t, r) = &rows[row * 2];
    let per = t.chars().filter(|c| *c != ' ').count();
    let base_in_row = base_in_row.min(per.saturating_sub(2));
    let cw = r.width() / t.chars().count() as f32;
    let col = base_in_row + base_in_row / 10;
    egui::pos2(r.min.x + cw * (col as f32 + 0.5), r.center().y)
}
#[test]
fn click_puts_the_cursor_shift_click_extends_typing_deleting_and_pasting_edit() {
    let (mut w, _) = open();
    let seq0 = doc_seq(&mut w);
    w.click_text("Sequence"); w.idle(4);
    w.click_at(row_pos(&w, 1, 15), Modifiers::NONE);
    let a = w.selection().expect("a click puts the cursor on the sequence");
    assert_eq!(a.0, a.1, "a cursor, not a range");
    w.click_at(row_pos(&w, 3, 25), Modifiers::SHIFT);
    let b = w.selection().unwrap();
    assert!(b.0 == a.0 && b.1 > a.0 + 40, "shift-click selects from the cursor to the click: {a:?} -> {b:?}");
    // back to a cursor, then type, delete, paste: each opens the check window, Enter applies it
    w.click_at(row_pos(&w, 1, 15), Modifiers::NONE);
    let c = w.selection().unwrap().0;
    w.type_text("g");
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    let s1 = doc_seq(&mut w);
    assert_eq!(s1.len(), seq0.len() + 1, "one typed base goes in");
    assert_eq!(&s1[c as usize..c as usize + 1], "G");
    let focused = w.ctx.memory(|m| m.focused());
    w.key(Key::Backspace, Modifiers::NONE); w.idle(2);
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    assert_eq!(doc_seq(&mut w), seq0, "backspace takes the typed base out again (focus was {:?})", focused);
    w.key(Key::Delete, Modifiers::NONE); w.idle(2);
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    assert_eq!(doc_seq(&mut w).len(), seq0.len() - 1, "delete takes the base after the cursor");
    w.paste("TTTTAAAA"); w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    let s3 = doc_seq(&mut w);
    assert_eq!(s3.len(), seq0.len() + 7, "paste puts 8 bases in");
    assert!(s3.contains("TTTTAAAA"));
}

#[test]
fn clicking_a_feature_selects_it_and_shift_click_stretches_to_the_next() {
    let (mut w, _) = open();
    let list = feats(&mut w);
    let on = w.on_screen();
    let mut shown: Vec<_> = list.iter().filter(|(n, _)| on.iter().any(|(t, _)| t == n)).collect();
    shown.sort_by_key(|(_, l)| l[0].0);
    assert!(shown.len() >= 2, "labels on the map: {:?}", on.iter().map(|x| x.0.clone()).filter(|t| t.len() < 14).collect::<Vec<_>>());
    let (first, second) = (shown[0], shown[1]);
    let at = |w: &Win, n: &str| w.on_screen().into_iter().find(|(t, _)| t == n).unwrap().1.center();
    w.click_at(at(&w, &first.0), Modifiers::NONE);
    assert_eq!(w.selection(), Some(first.1[0]), "a click on {} selects it", first.0);
    w.click_at(at(&w, &second.0), Modifiers::SHIFT);
    let s = w.selection().unwrap();
    assert!(s.0 <= first.1[0].0 && s.1 >= second.1[0].1, "shift-click stretches over both: {s:?} vs {:?} {:?}", first.1[0], second.1[0]);
}

#[test]
fn on_the_map_delete_and_paste_edit_too() {
    let (mut w, _) = open();
    let seq0 = doc_seq(&mut w);
    let list = feats(&mut w);
    let on = w.on_screen();
    let f = list.iter().find(|(n, _)| on.iter().any(|(t, _)| t == n)).expect("a labelled feature");
    let at = w.on_screen().into_iter().find(|(t, _)| *t == f.0).unwrap().1.center();
    w.click_at(at, Modifiers::NONE);
    w.selection().expect("the click selected it");
    let n0 = list.len();
    w.key(Key::Delete, Modifiers::NONE); w.idle(3);
    assert_eq!(feats(&mut w).len(), n0 - 1, "Delete on the map removes the selected annotation");
    assert_eq!(doc_seq(&mut w), seq0, "and leaves the bases alone");
    w.select(300, 300); w.idle(2);
    w.paste("GGGGCCCC"); w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    assert!(doc_seq(&mut w).contains("GGGGCCCC"), "Paste on the map puts bases in");
}

#[test]
fn a_protein_document_edits_too() {
    let dir = tmp("protein"); let f = dir.join("p.fasta");
    std::fs::write(&f, ">tiny protein\nMKVLAAGIVGLLLAQPSEFHKRWYTNDMKVLAAGIVGLLLAQPSEFHKRWYTNDMKVLAAGIVGLLLAQPSEFHKRWYTND\n").unwrap();
    let mut w = Win::new("protein", &["clonebio-app".into(), f.to_string_lossy().to_string()]);
    w.idle(8);
    let seq0 = doc_seq(&mut w);
    assert!(seq0.starts_with("MKVL"), "the protein opened: {seq0}");
    // focus the sequence by a click on its first row, then edit there
    let (t, r) = w.on_screen().into_iter().find(|(t, _)| t.starts_with("MKVLAAGIVG")).expect("the residues are on screen");
    let cw = r.width() / t.chars().count() as f32;
    w.click_at(egui::pos2(r.min.x + cw * 11.5, r.center().y), Modifiers::NONE);
    let c = w.selection().expect("a cursor").0;
    w.type_text("w");
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    let s1 = doc_seq(&mut w);
    assert_eq!(s1.len(), seq0.len() + 1, "one typed residue goes in");
    assert_eq!(&s1[c as usize..c as usize + 1], "W");
    w.key(Key::Backspace, Modifiers::NONE); w.idle(2);
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    assert_eq!(doc_seq(&mut w), seq0, "backspace takes it out");
    w.key(Key::Delete, Modifiers::NONE); w.idle(2);
    w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    assert_eq!(doc_seq(&mut w).len(), seq0.len() - 1, "delete takes the residue after the cursor");
    w.paste("MKV"); w.key(Key::Enter, Modifiers::NONE); w.idle(3);
    assert_eq!(doc_seq(&mut w).len(), seq0.len() + 2, "paste puts three residues in");
}
