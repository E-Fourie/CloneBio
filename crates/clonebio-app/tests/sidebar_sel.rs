//! Picking several sidebar tabs and rearranging them: the state machines of `sidebar_sel`, and what the picked menu and the drop do to the app.
use clonebio_app::sidebar_sel::{insertion_point, move_before, open_items, place, slot_at, SidebarSel, Target};
use clonebio_app::glue::ctxmenus::{self, Act};
use clonebio_app::{AppCtx, ViewKind};
use eframe::egui::{pos2, vec2, Rect};

const L: [u64; 6] = [1, 2, 3, 4, 5, 6];

fn app_with_tabs(n: usize) -> AppCtx {
    let mut a = AppCtx::default();
    let kinds = [ViewKind::Gel, ViewKind::Cells, ViewKind::Align, ViewKind::Cloning, ViewKind::GelImage];
    for i in 0..n { a.open(kinds[i % kinds.len()], None); }
    a
}
fn ids(a: &AppCtx) -> Vec<u64> { a.tabs.iter().map(|t| t.id).collect() }

#[test]
fn shift_click_picks_the_stretch_from_the_anchor() {
    let mut s = SidebarSel::default();
    s.click(2);
    s.range(5, &L, Some(2));
    assert_eq!(s.list(&L), vec![2, 3, 4, 5]);
    // the anchor stays, so a second shift-click re-picks from the same place, either way
    s.range(1, &L, Some(2));
    assert_eq!(s.list(&L), vec![1, 2]);
    assert!(s.multi() && s.is_picked(1) && !s.is_picked(5));
}

#[test]
fn cmd_click_toggles_and_the_tab_you_are_on_joins_first() {
    let mut s = SidebarSel::default();
    s.click(1);
    s.toggle(4, Some(1));
    assert_eq!(s.list(&L), vec![1, 4], "the active tab joined, then 4");
    s.toggle(2, Some(1));
    assert_eq!(s.list(&L), vec![1, 2, 4]);
    s.toggle(4, Some(1));
    assert_eq!(s.list(&L), vec![1, 2]);
    s.toggle(2, Some(1));
    assert!(!s.multi(), "one picked tab is not a pick");
    assert!(!s.is_picked(1));
}

#[test]
fn shift_without_an_anchor_acts_like_cmd_click() {
    let mut s = SidebarSel::default();
    s.range(3, &L, Some(1));
    assert_eq!(s.list(&L), vec![1, 3]);
}

#[test]
fn a_plain_click_clears_and_moves_the_anchor() {
    let mut s = SidebarSel::default();
    s.click(1); s.range(4, &L, None);
    assert!(s.multi());
    s.click(3);
    assert!(s.is_empty() && s.anchor == Some(3));
    s.range(5, &L, None);
    assert_eq!(s.list(&L), vec![3, 4, 5]);
}

#[test]
fn closing_a_tab_drops_it_from_the_pick_and_forgets_the_anchor() {
    let mut s = SidebarSel::default();
    s.click(2); s.range(4, &L, None);
    s.prune(|id| id != 3);
    assert_eq!(s.list(&L), vec![2, 4]);
    s.prune(|id| id != 2);
    assert_eq!(s.anchor, None);
}

#[test]
fn a_pick_survives_a_reorder() {
    let mut a = app_with_tabs(5);
    let t = ids(&a);
    a.sel.click(t[0]); a.sel.range(t[2], &t, None);
    place(&mut a, &[t[4]], Some(t[0]), 1);
    assert_eq!(a.sel.list(&ids(&a)), vec![t[0], t[1], t[2]]);
    assert!(a.sel.multi());
}

#[test]
fn insertion_skips_over_the_tabs_being_moved() {
    // dropping a group on a slot inside itself changes nothing; otherwise the tab at the slot is the one to go before
    assert_eq!(insertion_point(&L, &[3, 4], 2), Some(5));
    assert_eq!(insertion_point(&L, &[3, 4], 3), Some(5));
    assert_eq!(insertion_point(&L, &[3, 4], 0), Some(1));
    assert_eq!(insertion_point(&L, &[5, 6], 4), None, "no tab left after the group: the end");
    assert_eq!(insertion_point(&L, &[1], 6), None);
}

#[test]
fn moving_one_tab_and_a_group() {
    let mut o = L.to_vec();
    move_before(&mut o, &[5], Some(2));
    assert_eq!(o, vec![1, 5, 2, 3, 4, 6]);
    let mut o = L.to_vec();
    move_before(&mut o, &[2, 4], None);
    assert_eq!(o, vec![1, 3, 5, 6, 2, 4]);
    // a group keeps its own order, whatever order it is named in
    let mut o = L.to_vec();
    move_before(&mut o, &[6, 3], Some(1));
    assert_eq!(o, vec![3, 6, 1, 2, 4, 5]);
    // dropped in its own place: nothing changes
    let mut o = L.to_vec();
    let before = insertion_point(&L, &[3, 4], 3);
    move_before(&mut o, &[3, 4], before);
    assert_eq!(o, vec![1, 2, 3, 4, 5, 6]);
}

#[test]
fn reordering_with_pinned_tiles_counts_only_the_open_list() {
    let mut a = app_with_tabs(5);
    let t = ids(&a);
    a.tabs[1].pinned = true; // tile, not in the list
    let items = open_items(&a, 1);
    assert_eq!(items, vec![t[0], t[2], t[3], t[4]]);
    // drop the last open tab above slot 1 (the second open row): it lands before t[3]'s predecessor in the list, the pinned tile stays put
    let before = insertion_point(&items, &[t[4]], 1);
    place(&mut a, &[t[4]], before, 1);
    assert_eq!(open_items(&a, a.active_bench), vec![t[0], t[4], t[2], t[3]]);
    assert!(a.tabs.iter().find(|x| x.id == t[1]).unwrap().pinned);
    // a group to the end
    place(&mut a, &[t[0], t[4]], None, 1);
    assert_eq!(open_items(&a, a.active_bench), vec![t[2], t[3], t[0], t[4]]);
}

#[test]
fn dropping_into_another_bench_moves_the_tabs_there() {
    let mut a = app_with_tabs(3);
    let t = ids(&a);
    a.new_bench(); // bench 2, active
    a.switch_bench(1);
    place(&mut a, &[t[0], t[1]], None, 2);
    assert_eq!(open_items(&a, 2), vec![t[0], t[1]]);
    assert_eq!(open_items(&a, 1), vec![t[2]]);
}

#[test]
fn the_slot_under_the_pointer_and_the_drop_targets() {
    let rows: Vec<(u64, Rect)> = (0..4).map(|i| (i as u64 + 1, Rect::from_min_size(pos2(10.0, 100.0 + i as f32 * 33.0), vec2(200.0, 31.0)))).collect();
    assert_eq!(slot_at(&rows, 90.0), 0);
    assert_eq!(slot_at(&rows, 120.0), 1, "past the middle of the first row is below it");
    assert_eq!(slot_at(&rows, 110.0), 0);
    assert_eq!(slot_at(&rows, 500.0), 4);
    let mut s = SidebarSel::default();
    s.rows = rows.clone();
    s.list = Some(Rect::from_min_max(pos2(0.0, 90.0), pos2(220.0, 300.0)));
    s.view = s.list;
    s.dots = vec![(2, Rect::from_center_size(pos2(40.0, 400.0), vec2(16.0, 16.0)))];
    assert_eq!(s.target_at(pos2(50.0, 280.0)), Some(Target::Slot(4)), "the empty part of the list means last");
    assert_eq!(s.target_at(pos2(41.0, 401.0)), Some(Target::Dot(2)));
    assert_eq!(s.target_at(pos2(50.0, 350.0)), None);
    assert_eq!(s.line_y(1), Some(rows[1].1.min.y - 1.0));
    assert_eq!(s.line_y(4), Some(rows[3].1.max.y + 1.0));
}

#[test]
fn a_bench_opens_after_the_pointer_rests_on_its_dot() {
    let mut s = SidebarSel::default();
    assert_eq!(s.dwell_on(Some(2), 1, 10.0), None);
    assert_eq!(s.dwell_on(Some(2), 1, 10.2), None);
    assert_eq!(s.dwell_on(Some(2), 1, 10.4), Some(2));
    // moving off resets it; the bench already on show never "opens"
    assert_eq!(s.dwell_on(Some(2), 1, 11.0), None);
    assert_eq!(s.dwell_on(None, 1, 11.2), None);
    assert_eq!(s.dwell_on(Some(2), 1, 11.3), None);
    assert_eq!(s.dwell_on(Some(1), 1, 12.0), None);
}

#[test]
fn dragging_a_picked_tab_takes_the_whole_pick_and_an_unpicked_one_goes_alone() {
    let mut s = SidebarSel::default();
    s.click(2); s.range(4, &L, None);
    s.begin_drag(3, &L, vec2(1.0, 1.0), vec2(200.0, 31.0), "x".into(), clonebio_app::icons::Icon::Open);
    assert_eq!(s.drag.as_ref().unwrap().ids, vec![2, 3, 4]);
    s.cancel_drag();
    s.begin_drag(6, &L, vec2(1.0, 1.0), vec2(200.0, 31.0), "x".into(), clonebio_app::icons::Icon::Open);
    assert_eq!(s.drag.as_ref().unwrap().ids, vec![6]);
    assert!(s.multi(), "the pick is left as it was");
}

#[test]
fn the_picked_menu_acts_on_the_pick() {
    let mut a = app_with_tabs(4);
    let t = ids(&a);
    a.new_bench(); a.switch_bench(1);
    a.sel.click(t[0]); a.sel.range(t[2], &t, None);
    ctxmenus::run(&mut a, vec![Act::SetPinned(vec![t[0], t[1]], true)]);
    assert!(a.tabs[0].pinned && a.tabs[1].pinned && !a.tabs[2].pinned);
    assert!(a.sel.is_empty(), "pinning lets go of the pick");
    a.sel.click(t[2]); a.sel.toggle(t[3], Some(t[2]));
    ctxmenus::run(&mut a, vec![Act::MoveTabs(vec![t[2], t[3]], 2)]);
    assert_eq!(open_items(&a, 2), vec![t[2], t[3]]);
    assert!(a.sel.is_empty());
    a.sel.click(t[2]); a.sel.toggle(t[3], Some(t[2]));
    ctxmenus::run(&mut a, vec![Act::CloseMany(vec![t[2], t[3]], true)]);
    assert!(a.tabs.iter().all(|x| x.id != t[2] && x.id != t[3]));
}

#[test]
fn delete_and_cmd_w_close_the_pick_and_escape_lets_go() {
    let mut a = app_with_tabs(4);
    let t = ids(&a);
    assert!(!clonebio_app::sidebar_sel::close_picked(&mut a), "one tab alone is the ordinary close");
    a.sel.click(t[1]); a.sel.range(t[3], &t, None);
    assert!(clonebio_app::sidebar_sel::close_picked(&mut a));
    let acts = std::mem::take(&mut a.glue.acts); ctxmenus::run(&mut a, acts);
    assert_eq!(ids(&a), vec![t[0]]);
    assert!(a.sel.is_empty());
}

// ---- the whole sidebar, driven with pointer and key events through the shell

use eframe::egui::{self, Modifiers, PointerButton, Pos2};
struct Rig { ctx: egui::Context, shell: clonebio_app::shell::Shell, app: AppCtx, t: f64, mods: Modifiers }
impl Rig {
    fn new(app: AppCtx) -> Rig {
        let ctx = egui::Context::default();
        clonebio_app::theme::install_fonts(&ctx);
        clonebio_app::theme::apply(&ctx, false);
        let mut r = Rig { ctx, shell: Default::default(), app, t: 0.0, mods: Modifiers::NONE };
        r.frame(vec![]); r.frame(vec![]);
        r
    }
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.t += 0.1;
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 850.0)));
        input.time = Some(self.t);
        input.modifiers = self.mods;
        input.events = events;
        let (ctx, shell, app) = (&self.ctx, &mut self.shell, &mut self.app);
        let _ = ctx.run(input, |ctx| { clonebio_app::glue::frame(ctx, app); shell.ui(ctx, app); });
    }
    fn mv(&mut self, p: Pos2) { self.frame(vec![egui::Event::PointerMoved(p)]); }
    fn press(&mut self, p: Pos2, m: Modifiers) { self.mods = m; self.frame(vec![egui::Event::PointerMoved(p), egui::Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: m }]); }
    fn release(&mut self, p: Pos2, m: Modifiers) { self.mods = m; self.frame(vec![egui::Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: m }]); self.mods = Modifiers::NONE; self.frame(vec![]); }
    fn click(&mut self, p: Pos2, m: Modifiers) { self.press(p, m); self.release(p, m); }
    fn key(&mut self, k: egui::Key) { self.frame(vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]); self.frame(vec![]); }
    fn row(&self, i: usize) -> Pos2 { self.app.sel.rows[i].1.center() }
    fn open(&self) -> Vec<u64> { open_items(&self.app, self.app.active_bench) }
}
const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
const CMD: Modifiers = Modifiers { command: true, ctrl: true, ..Modifiers::NONE };

#[test]
fn clicks_pick_and_keys_clear_and_close() {
    let mut r = Rig::new(app_with_tabs(5));
    let t = r.open();
    assert_eq!(r.app.sel.rows.len(), 5);
    let p = r.row(1); r.click(p, Modifiers::NONE);
    let p = r.row(3); r.click(p, SHIFT);
    assert_eq!(r.app.sel.list(&t), vec![t[1], t[2], t[3]]);
    let p = r.row(2); r.click(p, CMD);
    assert_eq!(r.app.sel.list(&t), vec![t[1], t[3]]);
    r.key(egui::Key::Escape);
    assert!(r.app.sel.is_empty());
    let p = r.row(0); r.click(p, Modifiers::NONE);
    let p = r.row(2); r.click(p, SHIFT);
    r.key(egui::Key::Delete);
    r.frame(vec![]);
    assert_eq!(r.open(), vec![t[3], t[4]]);
}

#[test]
fn dragging_a_row_reorders_and_a_picked_row_takes_its_group() {
    let mut r = Rig::new(app_with_tabs(5));
    let t = r.open();
    // the last row, dropped on the top half of the second row: it goes second
    let (from, to) = (r.row(4), r.row(1) - vec2(0.0, 8.0));
    r.press(from, Modifiers::NONE);
    r.mv(from - vec2(0.0, 12.0));
    r.mv(to);
    assert!(r.app.sel.dragging());
    r.release(to, Modifiers::NONE);
    assert_eq!(r.open(), vec![t[0], t[4], t[1], t[2], t[3]]);
    // pick the first two, drag the first to the empty part under the list: both go last, in order
    let t = r.open();
    let p = r.row(0); r.click(p, Modifiers::NONE);
    let p = r.row(1); r.click(p, SHIFT);
    let from = r.row(0);
    let below = pos2(from.x, r.app.sel.rows.last().unwrap().1.max.y + 6.0);
    r.press(from, Modifiers::NONE);
    r.mv(from + vec2(0.0, 14.0));
    r.mv(below);
    r.release(below, Modifiers::NONE);
    assert_eq!(r.open(), vec![t[2], t[3], t[4], t[0], t[1]]);
    assert!(r.app.sel.multi(), "the pick survives");
}

#[test]
fn escape_cancels_a_drag_and_a_drop_outside_does_nothing() {
    let mut r = Rig::new(app_with_tabs(4));
    let t = r.open();
    let from = r.row(3);
    r.press(from, Modifiers::NONE); r.mv(from - vec2(0.0, 20.0)); r.mv(r.row(0));
    assert!(r.app.sel.dragging());
    r.key(egui::Key::Escape);
    assert!(!r.app.sel.dragging());
    r.release(r.row(0), Modifiers::NONE);
    assert_eq!(r.open(), t);
    r.press(from, Modifiers::NONE); r.mv(from + vec2(300.0, 0.0)); r.mv(pos2(900.0, 400.0));
    r.release(pos2(900.0, 400.0), Modifiers::NONE);
    assert_eq!(r.open(), t, "dropped on the stage");
}

#[test]
fn dropping_on_a_bench_dot_moves_the_tabs() {
    let mut app = app_with_tabs(3);
    app.new_bench(); app.switch_bench(1);
    let mut r = Rig::new(app);
    let t = r.open();
    let dot = r.app.sel.dots.iter().find(|d| d.0 == 2).unwrap().1.center();
    let from = r.row(0);
    r.press(from, Modifiers::NONE); r.mv(from + vec2(10.0, 20.0)); r.mv(dot);
    r.release(dot, Modifiers::NONE);
    assert_eq!(open_items(&r.app, 2), vec![t[0]]);
    assert_eq!(r.open(), vec![t[1], t[2]]);
}
