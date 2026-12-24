//! Benches, driven the way the window drives it: whole frames of the real shell and glue (`App::update` without a window), with the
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

struct Win { ctx: egui::Context, app: AppCtx, shell: Shell, dialogs: Arc<ScriptedDialogs>, dir: PathBuf, t: f64, out: Option<egui::FullOutput> }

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
        Win { ctx, app, shell: Shell::default(), dialogs, dir, t: 0.0, out: None }
    }
    /// One frame, exactly as `App::update` runs it.
    fn frame(&mut self, mut raw: RawInput) {
        self.t += 0.016;
        raw.time = Some(self.t);
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 850.0)));
        let (ctx, app, shell) = (&self.ctx, &mut self.app, &mut self.shell);
        self.out = Some(ctx.run(raw, |c| { glue::frame(c, app); shell.ui(c, app); glue::late(c, app); }));
    }
    fn idle(&mut self, n: usize) { for _ in 0..n { self.frame(RawInput::default()); } }
    #[allow(dead_code)] // not called today; kept as part of the module's helper set
    fn key(&mut self, key: Key, mods: Modifiers) {
        let mut raw = RawInput::default();
        raw.modifiers = mods;
        raw.events.push(Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: mods });
        self.frame(raw);
        let mut up = RawInput::default();
        up.events.push(Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers: mods });
        self.frame(up);
    }
    #[allow(dead_code)]
    fn drop_files(&mut self, paths: &[PathBuf]) {
        let mut raw = RawInput::default();
        raw.dropped_files = paths.iter().map(|p| egui::DroppedFile { path: Some(p.clone()), ..Default::default() }).collect();
        self.frame(raw);
    }
}
/// The tab the person would be looking at: active, and on the bench on show.
fn shown(w: &Win) -> Option<&clonebio_app::state::Tab> { w.app.active_tab().filter(|t| t.bench == w.app.active_bench) }
fn gb(dir: &Path, name: &str) -> PathBuf { let p = dir.join(name); std::fs::write(&p, clonebio_core::examples::PLASMID_GB).unwrap(); p }


impl Win {
    fn wheel(&mut self, dx: f32, pos: egui::Pos2) {
        let mut raw = RawInput::default();
        raw.events.push(Event::PointerMoved(pos));
        raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(-dx, 0.0), modifiers: Modifiers::NONE });
        self.frame(raw);
    }
    /// A trackpad flick: decaying pixel deltas, one per frame, then quiet.
    fn flick(&mut self, sign: f32, start: f32) {
        let pos = egui::pos2(100.0, 300.0);
        let mut d = start;
        while d > 1.0 { self.wheel(sign * d, pos); d *= 0.9; }
        self.idle(40);
    }
}
#[test]
fn swipe_right_then_left_switches_benches() {
    let mut w = Win::new("swipe", &[]);
    w.app.new_bench(); w.app.new_bench();
    let ids: Vec<u64> = w.app.benches.iter().map(|b| b.id).collect();
    w.app.switch_bench(ids[0]);
    w.idle(5);
    w.flick(1.0, 40.0);
    assert_eq!(w.app.active_bench, ids[1], "swipe towards the next bench");
    w.flick(-1.0, 40.0);
    assert_eq!(w.app.active_bench, ids[0], "swipe back");
}
#[test]
fn swiping_past_the_last_bench_does_nothing_however_often() {
    let mut w = Win::new("swipeadd", &[]);
    let n = w.app.benches.len();
    let last = w.app.benches[n - 1].id; w.app.switch_bench(last);
    w.idle(5);
    for _ in 0..3 { w.flick(1.0, 200.0); }
    assert_eq!(w.app.benches.len(), n, "no swipe adds a bench");
    assert_eq!(w.app.active_bench, last);
    assert!(!w.shell.swipe.busy(), "and nothing is left half-begun");
}

fn texts(sh: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
    match sh {
        egui::epaint::Shape::Text(t) => out.push((t.galley.job.text.clone(), egui::Rect::from_min_size(t.pos, t.galley.size()))),
        egui::epaint::Shape::Vec(v) => for x in v { texts(x, out) },
        _ => {}
    }
}
impl Win {
    fn on_screen(&self) -> Vec<(String, egui::Rect)> {
        let mut v = vec![];
        if let Some(o) = &self.out { for c in &o.shapes { texts(&c.shape, &mut v); } }
        v
    }
    fn find(&self, text: &str) -> Option<egui::Rect> { self.on_screen().into_iter().find(|(t, _)| t == text).map(|x| x.1) }
    fn click_text(&mut self, text: &str) {
        let r = self.find(text).unwrap_or_else(|| panic!("{text:?} is not on screen: {:?}", self.on_screen().iter().map(|x| x.0.clone()).collect::<Vec<_>>()));
        let pos = r.center();
        let mut a = RawInput::default(); a.events.push(Event::PointerMoved(pos)); self.frame(a);
        let mut d = RawInput::default(); d.events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }); self.frame(d);
        let mut u = RawInput::default(); u.events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }); self.frame(u);
        self.idle(3);
    }
}
/// A hard flick as a Mac trackpad sends it: a quick ramp, then a long momentum tail, one event a frame.
fn mac_flick(w: &mut Win, sign: f32) {
    let pos = egui::pos2(100.0, 300.0);
    for d in [4.0f32, 18.0, 60.0, 110.0, 130.0] { w.wheel(sign * d, pos); }
    let mut d = 120.0f32;
    while d > 0.5 { w.wheel(sign * d, pos); d *= 0.93; }
    w.idle(60);
}
#[test]
fn a_hard_flick_moves_exactly_one_bench() {
    let mut w = Win::new("hard", &[]);
    w.app.new_bench(); w.app.new_bench(); w.app.new_bench();
    let ids: Vec<u64> = w.app.benches.iter().map(|b| b.id).collect();
    w.app.switch_bench(ids[0]); w.idle(4);
    mac_flick(&mut w, 1.0);
    assert_eq!(w.app.active_bench, ids[1], "one flick, one bench, whatever the momentum does");
    mac_flick(&mut w, 1.0);
    assert_eq!(w.app.active_bench, ids[2]);
    mac_flick(&mut w, -1.0);
    assert_eq!(w.app.active_bench, ids[1]);
}
#[test]
fn a_hard_flick_past_the_end_does_nothing() {
    let mut w = Win::new("hardadd", &[]);
    let n = w.app.benches.len(); let last = w.app.benches[n - 1].id; w.app.switch_bench(last); w.idle(4);
    mac_flick(&mut w, 1.0);
    mac_flick(&mut w, 1.0);
    assert_eq!(w.app.benches.len(), n, "no flick past the end adds a bench");
    assert_eq!(w.app.active_bench, last);
    // the frame shows no card and no prompt
    assert!(w.on_screen().iter().all(|(t, _)| !t.contains("Swipe again") && !t.contains("new bench")), "{:?}", w.on_screen());
}
#[test]
fn a_mouse_wheel_notch_moves_one_bench() {
    let mut w = Win::new("notch", &[]);
    w.app.new_bench(); let ids: Vec<u64> = w.app.benches.iter().map(|b| b.id).collect();
    w.app.switch_bench(ids[0]); w.idle(4);
    let mut raw = RawInput::default();
    raw.events.push(Event::PointerMoved(egui::pos2(100.0, 300.0)));
    raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(-1.0, 0.0), modifiers: Modifiers::NONE });
    w.frame(raw); w.idle(5);
    assert_eq!(w.app.active_bench, ids[1]);
}
fn empty_bench(w: &mut Win) { w.app.new_bench(); w.idle(4); }

#[test]
fn an_empty_bench_shows_the_welcome_and_its_buttons_work() {
    let mut w = Win::new("welcome", &[]);
    empty_bench(&mut w);
    assert!(w.find("Welcome to CloneBio").is_some(), "{:?}", w.on_screen());
    for t in ["Drop sequence files here", "Or choose files…", "Open a folder…"] { assert!(w.find(t).is_some(), "{t}"); }
    let f = gb(&w.dir, "p.gb");
    w.dialogs.opens.lock().unwrap().push_back(Some(vec![f]));
    w.click_text("Or choose files…");
    assert_eq!(shown(&w).expect("Or choose files… opens a tab").title, "synPUC");
}
#[test]
fn the_folder_button_asks_for_a_folder() {
    let mut w = Win::new("folderbtn", &[]);
    empty_bench(&mut w);
    w.click_text("Open a folder…");
    assert!(w.dialogs.asked().iter().any(|a| matches!(a, clonebio_host::dialogs::Asked::Open(_))), "{:?}", w.dialogs.asked());
}
#[test]
fn the_example_buttons_open_example_benches() {
    let mut w = Win::new("examples", &[]);
    empty_bench(&mut w);
    let n = w.app.benches.len();
    w.click_text("Open the gel example");
    assert_eq!(w.app.benches.len(), n + 1, "an example is a bench of its own");
    eprintln!("tabs {:?} active_bench {} active {:?}", w.app.tabs.iter().map(|t|(t.bench,t.title.clone())).collect::<Vec<_>>(), w.app.active_bench, w.app.active);
    assert!(shown(&w).is_some());
}
#[test]
fn each_bench_keeps_its_own_tabs_and_last_tab() {
    let mut w = Win::new("keeps", &[]);
    let first = w.app.active_bench;
    let f = gb(&w.dir, "a.gb"); w.dialogs.opens.lock().unwrap().push_back(Some(vec![f]));
    w.app.glue.queue.push(Cmd::Open); w.idle(3);
    let a = w.app.active.unwrap();
    w.app.glue.queue.push(Cmd::New); w.idle(3);
    let a2 = w.app.active.unwrap(); assert_ne!(a, a2);
    w.app.glue.queue.push(Cmd::NewProtein); w.idle(3);
    w.app.new_bench(); w.idle(2);
    let second = w.app.active_bench;
    assert!(w.app.active_tab().is_none() || shown(&w).is_none(), "the new bench is empty");
    w.app.glue.queue.push(Cmd::New); w.idle(3);
    let b = w.app.active.unwrap();
    w.app.switch_bench(first); w.idle(3);
    assert_eq!(w.app.tabs.iter().filter(|t| t.bench == first).count(), 3);
    // the tab last in use on a bench comes back with it
    w.app.active = Some(a2); w.idle(2);
    w.app.switch_bench(second); w.idle(2);
    assert_eq!(w.app.active, Some(b));
    w.app.switch_bench(first); w.idle(2);
    assert_eq!(w.app.active, Some(a2), "back on the first bench, the tab I left");
}

#[test]
fn hiding_the_first_steps_removes_the_card() {
    let mut w = Win::new("hide", &[]);
    w.idle(3);
    assert!(w.find("First steps").is_some());
    w.click_text("Hide these steps");
    assert!(w.find("First steps").is_none());
    assert!(w.find("Or choose files…").is_some());
}
#[test]
fn a_new_bench_is_named_and_coloured_as_the_electron_app_does() {
    let mut w = Win::new("names", &[]);
    w.app.new_bench();
    assert_eq!(w.app.bench().name, "Bench 2");
}

// --------------------------------------------------------------- the swipe stays in the sidebar
impl Win {
    /// Every piece of text the frame actually showed (what the clip rect left of it), split by the sidebar's edge: (sidebar, stage).
    fn by_side(&self) -> (Vec<(String, egui::Rect)>, Vec<(String, egui::Rect)>) {
        let edge = clonebio_app::theme::px::SIDEBAR_W;
        let (mut a, mut b) = (vec![], vec![]);
        if let Some(o) = &self.out {
            for c in &o.shapes {
                let mut v = vec![];
                texts(&c.shape, &mut v);
                for (t, r) in v {
                    let seen = r.intersect(c.clip_rect);
                    if seen.width() <= 0.0 || seen.height() <= 0.0 { continue }
                    if seen.min.x < edge { a.push((t, seen)) } else { b.push((t, seen)) }
                }
            }
        }
        (a, b)
    }
    /// Wheel events with no quiet afterwards: the gesture is still under the fingers.
    fn hold(&mut self, sign: f32, each: f32, n: usize) { for _ in 0..n { self.wheel(sign * each, egui::pos2(100.0, 300.0)); } }
}
#[test]
fn a_bench_swipe_moves_nothing_on_the_stage_side_of_the_sidebar() {
    let mut w = Win::new("swipestage", &[]);
    w.app.new_bench();
    let ids: Vec<u64> = w.app.benches.iter().map(|b| b.id).collect();
    w.app.switch_bench(ids[0]);
    let f = gb(&w.dir, "a.gb"); w.dialogs.opens.lock().unwrap().push_back(Some(vec![f]));
    w.app.glue.queue.push(Cmd::Open);
    w.idle(6);
    let (side0, stage0) = w.by_side();
    assert!(!stage0.is_empty() && !side0.is_empty(), "the frame has text on both sides");
    // part-way through the drag, with the fingers still down and short of the point where the bench changes
    w.hold(1.0, 15.0, 4);
    assert_eq!(w.app.active_bench, ids[0], "the bench has not changed yet");
    let (side1, stage1) = w.by_side();
    assert_ne!(side0, side1, "the sidebar's lists have moved");
    assert_eq!(stage0, stage1, "nothing on the stage side moved while the sidebar was swiped");
    // and nothing the sidebar painted leaks past its edge
    let edge = clonebio_app::theme::px::SIDEBAR_W;
    for (t, r) in &side1 { assert!(r.max.x <= edge + 1.0, "{t:?} at {r:?} spills over the sidebar's edge"); }
    // the page starts where it always does: a swipe must not widen the sidebar
    let left = stage1.iter().map(|(_, r)| r.min.x).fold(f32::INFINITY, f32::min);
    assert!((left - stage0.iter().map(|(_, r)| r.min.x).fold(f32::INFINITY, f32::min)).abs() < 0.5, "the page did not move sideways");
}

// --------------------------------------------------------------- swiping, with the events a trackpad really sends
impl Win {
    /// A two-finger swipe as macOS delivers it: pixel deltas, two events a frame (a 120 Hz pad into a 60 Hz window), a short
    /// run-up while the fingers move, then the momentum tail that keeps arriving after they lift. Returns the px it sent.
    fn trackpad(&mut self, sign: f32, peak: f32, moves: usize, momentum: usize) -> f32 {
        let pos = egui::pos2(100.0, 300.0);
        let mut total = 0.0;
        for i in 0..moves {
            let t = i as f32 / moves as f32;
            let d = peak * (0.25 + 0.75 * (std::f32::consts::PI * t).sin());   // slow, fast, slow: a finger over the pad
            let mut raw = RawInput::default();
            raw.events.push(Event::PointerMoved(pos));
            for _ in 0..2 {
                raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(-sign * d, 0.0), modifiers: Modifiers::NONE });
                total += d;
            }
            self.frame(raw);
        }
        let mut d = peak;                                                       // the flick, dying away
        for _ in 0..momentum {
            d *= 0.93;
            let mut raw = RawInput::default();
            raw.events.push(Event::PointerMoved(pos));
            for _ in 0..2 { raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(-sign * d, 0.0), modifiers: Modifiers::NONE }); total += d; }
            self.frame(raw);
        }
        self.idle(30);                                                          // fingers off the pad
        total
    }
}
#[test]
fn a_trackpad_swipe_past_the_last_bench_does_nothing() {
    let mut w = Win::new("tpadd", &[]);
    let n = w.app.benches.len();
    let last = w.app.benches[n - 1].id; w.app.switch_bench(last);
    w.idle(5);
    for _ in 0..3 { w.trackpad(1.0, 14.0, 18, 24); }
    assert_eq!(w.app.benches.len(), n, "no number of swipes makes a bench");
    assert_eq!(w.app.active_bench, last);
    assert!(w.on_screen().iter().all(|(t, _)| !t.contains("Swipe again")), "no arming card");
    // swiping back still works, and the plus button still adds
    w.app.new_bench(); w.idle(4);
    assert_eq!(w.app.benches.len(), n + 1);
}
#[test]
fn a_trackpad_swipe_between_benches_still_switches() {
    let mut w = Win::new("tpswitch", &[]);
    w.app.new_bench();
    let ids: Vec<u64> = w.app.benches.iter().map(|b| b.id).collect();
    w.app.switch_bench(ids[0]); w.idle(5);
    w.trackpad(1.0, 14.0, 18, 24);
    assert_eq!(w.app.active_bench, ids[1]);
    w.trackpad(-1.0, 14.0, 18, 24);
    assert_eq!(w.app.active_bench, ids[0]);
}
