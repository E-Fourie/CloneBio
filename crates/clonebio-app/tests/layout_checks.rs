//! Layout checks on the real shell, run headless at real window sizes. They read the rectangles egui registered for every widget in the
//! last pass (`Context::viewport(|v| v.prev_pass.widgets)`), which is the nearest thing to the browser's `getBoundingClientRect`.
//!
//! * `no_two_controls_partly_overlap`: in every main scene, light and dark, at three window sizes, no two interactive widgets of the same
//!   layer may overlap without one holding the other (a row holds its buttons; two buttons never straddle each other). This is the
//!   "toolbar drawn over the heading" class of bug.
//! * `nothing_interactive_leaves_the_window`: no clickable widget is wholly or partly outside the window (clipped controls).
//! * geometry checks against numbers measured in the real Electron app.
use clonebio_app::{demo, shell::Shell, theme, widgets, AppCtx};
use eframe::egui::{self, pos2, vec2, Context, LayerId, Rect, RawInput};

pub struct Rig { pub ctx: Context, pub shell: Shell, pub app: AppCtx, pub size: egui::Vec2, t: f64 }

impl Rig {
    pub fn new(mut app: AppCtx, dark: bool, w: f32, h: f32) -> Rig {
        clonebio_app::glue::menu::NO_BAR.store(true, std::sync::atomic::Ordering::Relaxed); // these positions are the Mac layout: no in-window menu bar
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx, dark);
        app.dark = dark;
        clonebio_app::views::register_all(&mut app);
        Rig { ctx, shell: Shell::default(), app, size: vec2(w, h), t: 0.0 }
    }
    pub fn pass(&mut self) { let _ = self.pass_out(); }
    /// One pass, returning every painted shape (with the clip rect it was painted under).
    pub fn pass_out(&mut self) -> Vec<egui::epaint::ClippedShape> {
        let mut raw = RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(pos2(0.0, 0.0), self.size));
        raw.time = Some(self.t); self.t += 0.05;
        widgets::begin_frame();
        let (ctx, shell, app) = (&self.ctx, &mut self.shell, &mut self.app);
        ctx.run(raw, |c| { shell.ui(c, app); }).shapes
    }
    pub fn settle(&mut self) { for _ in 0..6 { self.pass(); } }
    /// (layer, rect, clickable) of every widget of the last pass.
    pub fn widgets(&self) -> Vec<(LayerId, Rect, bool, egui::Id)> {
        let layers: Vec<LayerId> = self.ctx.memory(|m| m.layer_ids().collect());
        self.ctx.viewport(|v| {
            let mut out = vec![];
            for l in layers { for w in v.prev_pass.widgets.get_layer(l) { out.push((l, w.interact_rect, w.sense.interactive(), w.id)); } }
            out
        })
    }
}

fn contains(a: Rect, b: Rect) -> bool { a.expand(1.0).contains_rect(b) }

/// `shell`: only the sidebar column and the top bar; otherwise only the stage (everything right of the sidebar and below the top bar).
fn overlaps(r: &Rig, shell: bool) -> Vec<String> {
    let in_shell = |rc: Rect| rc.max.x <= 268.5 || rc.max.y <= 46.5;
    let ws: Vec<_> = r.widgets().into_iter().filter(|w| in_shell(w.1) == shell).filter(|w| w.2 && w.1.width() > 8.0 && w.1.height() > 8.0).collect(); // thin splitter handles and scroll bars straddle their panes on purpose
    let mut bad = vec![];
    for (i, a) in ws.iter().enumerate() {
        for b in &ws[i + 1..] {
            if a.0 != b.0 { continue }
            let i = a.1.intersect(b.1);
            if i.width() <= 1.5 || i.height() <= 1.5 { continue }
            if contains(a.1, b.1) || contains(b.1, a.1) { continue }
            // a row scrolled half out of a list reports its rect a few px (egui's clip margin) past the list's edge: where it sits straight above
            // or below another pane of exactly its width, that is not two controls straddling each other
            if i.height() <= 6.0 && (a.1.min.x - b.1.min.x).abs() < 1.0 && (a.1.max.x - b.1.max.x).abs() < 1.0 { continue }
            bad.push(format!("{:?} {:?} x {:?} {:?} overlap {:.0}x{:.0}", a.3, a.1, b.3, b.1, i.width(), i.height()));
        }
    }
    bad
}

const SCENES: &[&str] = &["workspace", "welcome", "busy", "gel", "cells", "gelimage", "digest"];
const SIZES: &[(f32, f32)] = &[(900.0, 600.0), (880.0, 600.0), (890.0, 600.0), (910.0, 600.0), (920.0, 600.0), (930.0, 600.0), (940.0, 600.0), (950.0, 600.0), (960.0, 600.0), (1280.0, 850.0), (1900.0, 1100.0)];

/// Known problems in the tool views (owned by the views audit, not the shell): the cell counter's toolbar at the 900px minimum width.
const KNOWN_STAGE: &[(&str, f32)] = &[];

#[test]
fn no_two_shell_controls_partly_overlap() { overlap_report(true) }
#[test]
fn no_two_stage_controls_partly_overlap() { overlap_report(false) }

fn overlap_report(shell: bool) {
    let mut report = vec![];
    for scene in SCENES {
        for dark in [false, true] {
            for &(w, h) in SIZES {
                if !shell && KNOWN_STAGE.contains(&(*scene, w)) { continue }
                let Some(app) = demo::by_name(scene) else { continue };
                let mut r = Rig::new(app, dark, w, h);
                r.settle();
                for b in overlaps(&r, shell) { report.push(format!("[{scene} dark={dark} {w}x{h}] {b}")); }
            }
        }
    }
    report.dedup();
    assert!(report.is_empty(), "interactive widgets straddle each other:\n{}", report.join("\n"));
}

#[test]
fn nothing_interactive_leaves_the_window() {
    let mut report = vec![];
    for scene in SCENES {
        for &(w, h) in SIZES {
            let Some(app) = demo::by_name(scene) else { continue };
            let mut r = Rig::new(app, false, w, h);
            r.settle();
            let win = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h)).expand(1.0);
            for (_, rect, click, id) in r.widgets() {
                if click && rect.width() > 1.0 && rect.height() > 1.0 && !win.contains_rect(rect) && rect.intersects(win) { report.push(format!("[{scene} {w}x{h}] {id:?} {rect:?}")); }
            }
        }
    }
    report.dedup();
    assert!(report.is_empty(), "controls cut off by the window edge:\n{}", report.join("\n"));
}

#[test]
fn the_command_box_is_as_tall_as_its_list_up_to_420() {
    let mut r = Rig::new(demo::by_name("workspace").unwrap(), false, 1280.0, 850.0);
    r.app.palette_open = true;
    r.settle();
    let rect = r.ctx.memory(|m| m.area_rect(egui::Id::new("cmd-box"))).expect("the command box is on screen");
    // `.cmd-box` is 12+32+12+1 = 57px tall, the list min(52vh, 420px) = 420 plus 6px padding each side: 489 when the list is long enough
    assert!((rect.height() - 489.0).abs() < 4.0, "command box is {:?} tall", rect.height());
    assert!((rect.width() - 620.0).abs() < 3.0 && (rect.min.y - 102.0).abs() < 1.5, "{rect:?}");
}

/// Is there an interactive widget at this rect (CSS px, measured with `getBoundingClientRect` in the real app at 1280x850)?
fn has(ws: &[(LayerId, Rect, bool, egui::Id)], what: &str, x: f32, y: f32, w: f32, h: f32, tol: f32) -> Result<(), String> {
    if ws.iter().any(|(_, r, c, _)| *c && (r.min.x - x).abs() <= tol && (r.min.y - y).abs() <= tol && (r.width() - w).abs() <= tol && (r.height() - h).abs() <= tol) { return Ok(()) }
    let near: Vec<String> = ws.iter().filter(|(_, r, c, _)| *c && (r.min.x - x).abs() < 40.0 && (r.min.y - y).abs() < 20.0).map(|(_, r, _, _)| format!("{r:?}")).take(4).collect();
    Err(format!("{what}: expected {x},{y} {w}x{h}; nearest: {}", near.join(" | ")))
}

/// Numbers from `scripts`'s Electron measurement: where the real app puts each shell control.
#[test]
fn shell_controls_sit_where_they_do_in_the_real_app() {
    let mut r = Rig::new(demo::by_name("workspace").unwrap(), false, 1280.0, 850.0);
    r.settle();
    let ws = r.widgets();
    let mut bad = vec![];
    // Windows and Linux put their own window controls at the right edge, so the save button sits further left there: its place is only
    // known from the real app on a Mac
    let save: &[(&str, f32, f32, f32, f32)] = if cfg!(target_os = "macos") { &[("save", 1236.0, 8.0, 30.0, 30.0)] } else { &[] };
    for &(what, x, y, w, h) in save.iter().chain([
        ("hide-sidebar button", 229.0, 8.0, 30.0, 30.0),
        ("search box", 10.0, 46.0, 247.0, 35.5),
        ("new-sequence +", 223.0, 109.5, 30.0, 30.0),
        ("tool: Simulate Gel (after one 31px row)", 8.0, 207.0, 251.0, 31.0),
        ("first bench dot", 10.0, 786.0, 16.0, 16.0),
        ("open files", 10.0, 810.0, 30.0, 30.0),
        ("settings", 227.0, 810.0, 30.0, 30.0),
    ].iter()) {
        if let Err(e) = has(&ws, what, x, y, w, h, 0.9) { bad.push(e) }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The owner's complaint: a lone tab was taller than one of several. In the real app `#tabbar { min-height: 40px }` stretched a single
/// row to 40 while two or more stayed 31; the native rows are 31 whatever the count.
#[test]
fn a_tab_row_is_the_same_height_alone_or_among_others() {
    let rows = |scene: &str| -> Vec<f32> {
        let mut r = Rig::new(demo::by_name(scene).unwrap(), false, 1280.0, 850.0);
        r.settle();
        let mut v: Vec<(f32, f32)> = r.widgets().into_iter().filter(|(_, rc, c, _)| *c && rc.min.x > 7.0 && rc.min.x < 10.0 && rc.width() > 240.0 && rc.width() < 252.0 && rc.min.y > 130.0 && rc.min.y < 360.0).map(|(_, rc, _, _)| (rc.min.y, rc.height())).collect();
        v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        v.into_iter().map(|x| x.1).collect()
    };
    let one = rows("workspace");
    let many = rows("busy");
    assert!(!one.is_empty() && many.len() >= 2, "rows: {one:?} / {many:?}");
    assert!((one[0] - many[0]).abs() < 0.6, "a lone tab row is {} tall, one of several {}", one[0], many[0]);
    assert!((one[0] - 31.0).abs() < 0.6, "and both are `.sb-item`'s 31px: {}", one[0]);
}

/// Equivalent controls must come out the same size: every icon button of the shell is 30x30, every sidebar tool row 31 tall.
#[test]
fn equivalent_shell_controls_have_equal_sizes() {
    let mut r = Rig::new(demo::by_name("busy").unwrap(), false, 1280.0, 850.0);
    r.settle();
    let ws = r.widgets();
    let icon_btns: Vec<_> = ws.iter().filter(|(_, rc, c, _)| *c && (rc.width() - 30.0).abs() < 0.6 && rc.min.x < 268.0 && (rc.min.y < 50.0 || rc.min.y > 800.0)).collect();
    assert!(icon_btns.len() >= 6, "icon buttons found: {}", icon_btns.len());
    for (_, rc, _, _) in &icon_btns { assert!((rc.height() - 30.0).abs() < 0.6, "{rc:?}"); }
}

/// A long bench name wraps in the header (Electron: 2 lines, header 43px tall) instead of running under the "+" button.
#[test]
fn a_long_bench_name_wraps_instead_of_running_under_the_plus() {
    let mut app = demo::by_name("workspace").unwrap();
    let id = app.active_bench;
    for b in app.benches.iter_mut().filter(|b| b.id == id) { b.name = "Example: carry annotations across".into(); }
    let mut r = Rig::new(app, false, 1280.0, 850.0);
    r.settle();
    let bad = overlaps(&r, true);
    assert!(bad.is_empty(), "{bad:?}");
    let ws = r.widgets();
    let label = ws.iter().find(|(_, rc, c, _)| *c && rc.min.x > 13.0 && rc.min.x < 15.0 && rc.min.y > 100.0 && rc.min.y < 125.0 && rc.width() > 100.0).expect("the bench name");
    assert!((label.1.height() - 33.0).abs() < 1.5, "two lines of 16.5px: {:?}", label.1);
    let plus = ws.iter().find(|(_, rc, c, _)| *c && (rc.width() - 30.0).abs() < 0.6 && rc.min.x > 215.0 && rc.min.x < 235.0 && rc.min.y > 100.0 && rc.min.y < 125.0).expect("the + button");
    assert!(label.1.max.x <= plus.1.min.x + 0.5, "label {:?} runs under the + {:?}", label.1, plus.1);
}


// ---------------------------------------------------------------- the CRISPR dock, the Assay tool and the Gateway card

/// Scenes of the panes added with the genome-editing and assay work, each with a finished design on screen (see `demo.rs`).
const NEW_SCENES: &[&str] = &["crispr", "crispr-cas13", "crispr-prime", "crispr-ice", "crispr-amplicon", "assay-qpcr", "assay-taqman", "assay-lamp", "assay-rna", "cloning-gateway-form", "cloning-gateway-result-b"];
const NEW_SIZES: &[(f32, f32)] = &[(900.0, 850.0), (1000.0, 850.0), (1280.0, 850.0)];

fn each_new_scene(mut f: impl FnMut(&str, bool, f32, f32, &mut Rig)) {
    for scene in NEW_SCENES {
        for dark in [false, true] {
            for &(w, h) in NEW_SIZES {
                let Some(app) = demo::by_name(scene) else { panic!("no scene {scene}") };
                let mut r = Rig::new(app, dark, w, h);
                r.settle();
                f(scene, dark, w, h, &mut r);
            }
        }
    }
}

#[test]
fn new_panes_have_no_overlapping_or_cut_off_controls() {
    let mut report = vec![];
    each_new_scene(|scene, dark, w, h, r| {
        for b in overlaps(r, false) { report.push(format!("[{scene} dark={dark} {w}x{h}] {b}")); }
        let win = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h)).expand(1.0);
        for (_, rect, click, id) in r.widgets() {
            if click && rect.width() > 1.0 && rect.height() > 1.0 && !win.contains_rect(rect) && rect.intersects(win) { report.push(format!("[{scene} dark={dark} {w}x{h}] leaves the window {id:?} {rect:?}")); }
        }
    });
    report.dedup();
    assert!(report.is_empty(), "{}", report.join("\n"));
}

/// No text is cut short: egui reports `elided` when a label was truncated to fit, and a galley that sticks out sideways past the clip
/// rect it is painted under was cut by the edge of its pane (a label squeezed against its box, a column too narrow for its header).
/// Vertical clipping is scrolling and is fine. The Assay tables slide sideways on purpose when they are wider than the page.
#[test]
fn new_panes_do_not_truncate_or_clip_text() {
    use egui::epaint::Shape;
    fn walk(s: &Shape, clip: Rect, out: &mut Vec<(egui::epaint::TextShape, Rect)>) {
        match s { Shape::Text(t) => out.push((t.clone(), clip)), Shape::Vec(v) => v.iter().for_each(|x| walk(x, clip, out)), _ => {} }
    }
    let mut report = vec![];
    each_new_scene(|scene, dark, w, h, r| {
        let shapes = r.pass_out();
        let mut texts = vec![];
        for cs in &shapes { walk(&cs.shape, cs.clip_rect, &mut texts); }
        let sideways_ok = scene.starts_with("assay");
        for (t, clip) in texts {
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            if rect.max.x < 268.0 || rect.max.y < 46.0 || rect.width() < 2.0 || rect.min.y > h || clip.height() <= 0.0 { continue } // the sidebar and top bar belong to the shell tests; off-screen text is scrolled away
            let text = t.galley.job.text.clone();
            // `elided` alone also fires for one-row labels that fit; truncation is when fewer characters were laid out than the text has
            let shown: usize = t.galley.rows.iter().map(|row| row.glyphs.iter().filter(|g| !g.chr.is_whitespace()).count()).sum();
            let want = text.chars().filter(|c| !c.is_whitespace()).count();
            if t.galley.elided && shown < want { report.push(format!("[{scene} dark={dark} {w}x{h}] truncated {text:?} ({shown} of {want})")); continue }
            if !sideways_ok && (rect.min.x < clip.min.x - 1.0 || rect.max.x > clip.max.x + 1.5) && rect.max.y > clip.min.y && rect.min.y < clip.max.y { report.push(format!("[{scene} dark={dark} {w}x{h}] cut by its pane {text:?} {rect:?} clip {clip:?}")); }
        }
    });
    report.dedup();
    assert!(report.is_empty(), "{}", report.join("\n"));
}

/// The pane's small print and empty states sit at the pane's content padding (x = 268 + 14), not flush against the sidebar.
#[test]
fn crispr_text_is_at_the_pane_padding() {
    use egui::epaint::Shape;
    fn walk(s: &Shape, out: &mut Vec<(Rect, String)>) {
        match s { Shape::Text(t) => out.push((t.galley.rect.translate(t.pos.to_vec2()), t.galley.job.text.clone())), Shape::Vec(v) => v.iter().for_each(|x| walk(x, out)), _ => {} }
    }
    let mut bad = vec![];
    for scene in ["crispr-cas13", "crispr-prime", "crispr-ice", "crispr-amplicon"] {
        for &(w, h) in NEW_SIZES {
            let mut r = Rig::new(demo::by_name(scene).unwrap(), false, w, h);
            r.settle();
            let mut t = vec![];
            for cs in r.pass_out() { walk(&cs.shape, &mut t); }
            for (rect, text) in t {
                if rect.min.x > 268.0 && rect.min.x < 281.0 && rect.min.y > 280.0 && rect.min.y < h - 30.0 && text.chars().any(|c| c.is_alphabetic()) && text.len() > 12 { bad.push(format!("[{scene} {w}] {text:?} starts at x={:.1}", rect.min.x)); }
            }
        }
    }
    assert!(bad.is_empty(), "text flush against the sidebar edge:\n{}", bad.join("\n"));
}

/// Rows of a results table are as tall as the other tools' (19.5px line + 5px padding twice + 1px rule = 30.5), whatever spacing the page uses.
#[test]
fn wizard_result_table_rows_touch() {
    let mut r = Rig::new(demo::by_name("cloning-gateway-result-c").unwrap(), false, 1280.0, 850.0);
    r.settle();
    let rows: Vec<Rect> = r.widgets().into_iter().filter(|(_, rc, c, _)| *c && rc.min.x > 290.0 && rc.width() > 800.0 && rc.height() > 25.0 && rc.height() < 60.0).map(|w| w.1).collect();
    assert!(rows.len() >= 4, "table rows found: {}", rows.len());
    let mut ys: Vec<f32> = rows.iter().map(|rc| rc.min.y).collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
    for pair in ys.windows(2) { let d = pair[1] - pair[0]; if d < 100.0 { assert!((d - 30.5).abs() < 1.0 || d < 1.0, "rows {d} apart: {ys:?}"); } }
}
