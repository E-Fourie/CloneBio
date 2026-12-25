//! Picking several sidebar tabs and rearranging them, as `main:app/js/app.js` does (`picked`, `pickClick`, `itemRow`'s drag handlers, the bench dots'
//! `ondragover`). The state machines here have no egui in them, so the tests can drive them; `shell.rs` only feeds them clicks and the pointer.
//!
//! * Shift-click picks the stretch of the list between the anchor (the last tab clicked) and the clicked one; Cmd/Ctrl-click toggles one
//!   (the tab you are on joins the pick first); a plain click, or a click on a pinned tile, clears it. One picked tab is not a pick.
//! * Dragging a tab moves it (or all the picked tabs, if it is one of them) to where the drop line shows; dropping on the empty part of the
//!   list puts them last; holding over a bench's dot for 380 ms opens that bench, and dropping on the dot moves them there.
//! * Pinned tiles are not draggable and not pickable by range, as in the real app (`draggable: !compact`).
use crate::{icons::Icon, state::{AppCtx, TabId}};
use eframe::egui::{Pos2, Rect, Vec2};

/// How long the pointer must rest on another bench's dot before that bench opens under the dragged tabs (`setTimeout(..., 380)`).
pub const DOT_DWELL: f64 = 0.38;

/// A drag in progress.
#[derive(Clone, Debug)]
pub struct Drag {
    /// The tabs being moved, in list order.
    pub ids: Vec<TabId>,
    /// Where on the row the pointer took hold, so the ghost sits under the pointer the way the row did.
    pub grab: Vec2,
    pub size: Vec2,
    pub title: String,
    pub icon: Icon,
}

/// Where a drop would land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target { Slot(usize), Dot(u64) }

#[derive(Default)]
pub struct SidebarSel {
    picked: Vec<TabId>,
    pub anchor: Option<TabId>,
    pub drag: Option<Drag>,
    /// Laid out this frame by the shell: the open rows of the bench on show, the bench dots, the area a drop on "the list" may land in.
    pub rows: Vec<(TabId, Rect)>,
    pub dots: Vec<(u64, Rect)>,
    pub list: Option<Rect>,
    pub view: Option<Rect>,
    pub real_bench: u64,
    /// The dot the pointer is resting on, and since when (seconds).
    pub dwell: Option<(u64, f64)>,
    /// The screenshot scenes hold a drag at this point instead of reading the mouse.
    pub fake_pointer: Option<Pos2>,
}

impl SidebarSel {
    // ---------------------------------------------------------------- picking
    pub fn clear(&mut self) { self.picked.clear(); }
    pub fn len(&self) -> usize { self.picked.len() }
    pub fn is_empty(&self) -> bool { self.picked.is_empty() }
    /// Two or more tabs are picked: the picked look, the picked menu, Delete and Cmd/Ctrl-W act on them.
    pub fn multi(&self) -> bool { self.picked.len() > 1 }
    /// Is this row drawn as picked (`.sb-item.picked`: only when it is a real pick of several)?
    pub fn is_picked(&self, id: TabId) -> bool { self.multi() && self.picked.contains(&id) }
    pub fn contains(&self, id: TabId) -> bool { self.picked.contains(&id) }
    /// The picked tabs in `order` (the list, top to bottom), those no longer there dropped.
    pub fn list(&self, order: &[TabId]) -> Vec<TabId> { order.iter().copied().filter(|id| self.picked.contains(id)).collect() }
    /// Forget tabs that were closed.
    pub fn prune(&mut self, exists: impl Fn(TabId) -> bool) {
        self.picked.retain(|id| exists(*id));
        if let Some(a) = self.anchor { if !exists(a) { self.anchor = None; } }
    }
    /// A plain click on a tab (or on a pinned tile): the pick is gone and this is the anchor.
    pub fn click(&mut self, id: TabId) { self.picked.clear(); self.anchor = Some(id); }
    /// Cmd/Ctrl-click: toggle one tab. The tab you are on joins first, so the first Cmd-click gives you two.
    pub fn toggle(&mut self, id: TabId, active: Option<TabId>) {
        if self.picked.is_empty() { if let Some(a) = active { self.picked.push(a); } }
        if let Some(i) = self.picked.iter().position(|x| *x == id) { self.picked.remove(i); } else { self.picked.push(id); }
        self.anchor = Some(id);
    }
    /// Shift-click: everything from the anchor to `id` in `items` (the open list of the bench, pinned ones left out).
    /// With no anchor on the list it acts as a Cmd-click, as `pickClick` does.
    pub fn range(&mut self, id: TabId, items: &[TabId], active: Option<TabId>) {
        let Some(anchor) = self.anchor else { return self.toggle(id, active) };
        // an anchor that is on another bench (or pinned) gives no stretch, and nothing changes
        if let (Some(a), Some(b)) = (items.iter().position(|x| *x == anchor), items.iter().position(|x| *x == id)) { self.picked = items[a.min(b)..=a.max(b)].to_vec(); }
    }
    /// A click with modifiers on a row of the list.
    pub fn modified_click(&mut self, id: TabId, shift: bool, items: &[TabId], active: Option<TabId>) {
        if shift { self.range(id, items, active); } else { self.toggle(id, active); }
    }

    // ---------------------------------------------------------------- dragging
    pub fn dragging(&self) -> bool { self.drag.is_some() }
    /// Take hold of a row: the picked tabs go together if this one is picked, otherwise only this one.
    pub fn begin_drag(&mut self, id: TabId, items: &[TabId], grab: Vec2, size: Vec2, title: String, icon: Icon) {
        let ids = if self.is_picked(id) { self.list(items) } else { vec![id] };
        self.drag = Some(Drag { ids, grab, size, title, icon });
    }
    pub fn cancel_drag(&mut self) { self.drag = None; self.dwell = None; }
    /// What the pointer is over now: a bench dot, a place in the list, or nothing.
    pub fn target_at(&self, p: Pos2) -> Option<Target> {
        if let Some((b, _)) = self.dots.iter().find(|(_, r)| r.expand(3.0).contains(p)) { return Some(Target::Dot(*b)); }
        let area = self.list?;
        let view = self.view.unwrap_or(area);
        if !area.contains(p) || !view.contains(p) { return None }
        Some(Target::Slot(slot_at(&self.rows, p.y)))
    }
    /// The y of the drop line for a slot (a 2px line in the gap above the row, or below the last row).
    pub fn line_y(&self, slot: usize) -> Option<f32> {
        if self.rows.is_empty() { return self.list.map(|l| l.min.y) }
        Some(match self.rows.get(slot) { Some((_, r)) => r.min.y - 1.0, None => self.rows.last()?.1.max.y + 1.0 })
    }
    /// The picking and dragging of the bench dot under the pointer: `Some(bench)` once it has been rested on long enough to open.
    pub fn dwell_on(&mut self, dot: Option<u64>, active_bench: u64, now: f64) -> Option<u64> {
        match dot {
            Some(b) if b != active_bench => {
                match self.dwell { Some((d, since)) if d == b => if now - since >= DOT_DWELL { self.dwell = None; return Some(b) }, _ => self.dwell = Some((b, now)) }
                None
            }
            _ => { self.dwell = None; None }
        }
    }
}

/// The slot (0 = above the first row, `rows.len()` = below the last) the pointer height `y` points at: the first row whose middle is below it.
pub fn slot_at(rows: &[(TabId, Rect)], y: f32) -> usize { rows.iter().position(|(_, r)| y < r.center().y).unwrap_or(rows.len()) }

/// The tab to insert before when dropping `moving` at `slot` of `items`: the first tab from the slot on that is not itself being moved
/// (dropping a group inside its own stretch changes nothing). `None` is the end of the list.
pub fn insertion_point(items: &[TabId], moving: &[TabId], slot: usize) -> Option<TabId> {
    items.iter().skip(slot).copied().find(|id| !moving.contains(id))
}

/// Move `moving` (kept in their present order) to just before `before`, or to the end. Everything else keeps its order.
pub fn move_before(order: &mut Vec<TabId>, moving: &[TabId], before: Option<TabId>) {
    let group: Vec<TabId> = order.iter().copied().filter(|id| moving.contains(id)).collect();
    if group.is_empty() { return }
    order.retain(|id| !group.contains(id));
    let at = before.and_then(|b| order.iter().position(|x| *x == b)).unwrap_or(order.len());
    for (k, id) in group.into_iter().enumerate() { order.insert(at + k, id); }
}

/// The open (unpinned) tabs of a bench, in sidebar order.
pub fn open_items(app: &AppCtx, bench: u64) -> Vec<TabId> { app.tabs.iter().filter(|t| t.bench == bench && !t.pinned).map(|t| t.id).collect() }

/// Put `moving` into `bench`, before `before` (a tab of that bench) or last.
pub fn place(app: &mut AppCtx, moving: &[TabId], before: Option<TabId>, bench: u64) {
    let mut order: Vec<TabId> = app.tabs.iter().map(|t| t.id).collect();
    move_before(&mut order, moving, before);
    for t in app.tabs.iter_mut().filter(|t| moving.contains(&t.id)) { t.bench = bench; }
    app.tabs.sort_by_key(|t| order.iter().position(|x| *x == t.id).unwrap_or(usize::MAX));
}

/// Cmd/Ctrl-W and Delete with a pick: close the picked tabs (asking about unsaved work one by one). `false` when there is no pick of several.
pub fn close_picked(app: &mut AppCtx) -> bool {
    if !app.sel.multi() { return false }
    let list = app.sel.list(&open_items_all(app));
    app.sel.clear();
    app.glue.acts.push(crate::glue::ctxmenus::Act::CloseMany(list, true));
    true
}
fn open_items_all(app: &AppCtx) -> Vec<TabId> { app.tabs.iter().map(|t| t.id).collect() }

// ---------------------------------------------------------------------------------------------------- the egui side
use crate::{icons, theme::{self, mix, Palette}, widgets};
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Stroke, StrokeKind, Ui};

fn pointer(ctx: &egui::Context, sel: &SidebarSel) -> Option<Pos2> { sel.fake_pointer.or_else(|| ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()))) }

/// While a drag is on and the pointer is near the top or bottom edge of the list, scroll it (faster the closer to the edge). Call inside the scroll area.
pub fn auto_scroll(ui: &mut Ui, app: &AppCtx) {
    if !app.sel.dragging() { return }
    let Some(p) = pointer(ui.ctx(), &app.sel) else { return };
    let view = ui.clip_rect();
    const ZONE: f32 = 32.0;
    if p.x < view.min.x - 8.0 || p.x > view.max.x + 8.0 { return }
    let speed = |d: f32| ((ZONE - d.max(0.0)) / ZONE).clamp(0.0, 1.0) * 14.0;
    if p.y < view.min.y + ZONE { ui.scroll_with_delta(vec2(0.0, speed(p.y - view.min.y))); }
    else if p.y > view.max.y - ZONE { ui.scroll_with_delta(vec2(0.0, -speed(view.max.y - p.y))); }
    ui.ctx().request_repaint();
}

/// Called once at the end of the sidebar: work out where the drag would land, draw the drop line and the ghost, open a bench the pointer rests on,
/// and finish the drop when the button is let go (Escape, or letting go outside the list and the dots, cancels).
pub fn drive(ui: &mut Ui, app: &mut AppCtx, p: &'static Palette) {
    let ctx = ui.ctx().clone();
    if !app.sel.dragging() { return }
    let now = ctx.input(|i| i.time);
    let Some(pp) = pointer(&ctx, &app.sel) else { app.sel.cancel_drag(); return };
    let cancel = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let released = app.sel.fake_pointer.is_none() && !ctx.input(|i| i.pointer.primary_down());
    let target = app.sel.target_at(pp);
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    ctx.request_repaint();
    let dot = if let Some(Target::Dot(b)) = target { Some(b) } else { None };
    let active = app.active_bench;
    if let Some(b) = app.sel.dwell_on(dot, active, now) { app.switch_bench(b); }
    if cancel { app.sel.cancel_drag(); return }
    if released {
        let d = app.sel.drag.take().unwrap();
        app.sel.dwell = None;
        match target {
            Some(Target::Slot(k)) => {
                let items = open_items(app, active);
                let before = insertion_point(&items, &d.ids, k);
                place(app, &d.ids, before, active);
            }
            Some(Target::Dot(b)) => { crate::glue::ctxmenus::run(app, vec![crate::glue::ctxmenus::Act::MoveTabs(d.ids, b)]); }
            None => {}
        }
        return;
    }
    let d = app.sel.drag.clone().unwrap();
    // the drop line
    if let Some(Target::Slot(k)) = target {
        if let (Some(y), Some(view)) = (app.sel.line_y(k), app.sel.view) {
            let x = app.sel.rows.first().map_or(view.min.x, |r| r.1.min.x); let x2 = app.sel.rows.first().map_or(view.max.x, |r| r.1.max.x);
            ui.painter().with_clip_rect(view.expand2(vec2(0.0, 2.0))).rect_filled(egui::Rect::from_min_max(pos2(x, y - 1.0), pos2(x2, y + 1.0)), CornerRadius::same(1), p.accent);
        }
    }
    // the ghost: the row, a little see-through, under the pointer; a group is a small stack with its count
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("tab-ghost"));
    let g = ctx.layer_painter(layer);
    let top = pp - d.grab;
    let r = egui::Rect::from_min_size(top, d.size);
    let n = d.ids.len();
    for k in (1..n.min(3)).rev() {
        let o = vec2(4.0, 4.0) * k as f32;
        g.rect(r.translate(o), CornerRadius::same(theme::px::R_SIDEBAR_ITEM), p.panel.gamma_multiply(0.7), Stroke::new(1.0_f32, mix(p.ink, 20.0, p.panel)), StrokeKind::Inside);
    }
    g.rect(r, CornerRadius::same(theme::px::R_SIDEBAR_ITEM), p.panel.gamma_multiply(0.92), Stroke::new(1.0_f32, p.accent), StrokeKind::Inside);
    icons::paint(&g, egui::Rect::from_center_size(pos2(r.min.x + 10.0 + 9.0, r.center().y), vec2(17.0, 17.0)), d.icon, p.ink.gamma_multiply(0.85));
    let label = if n > 1 { format!("{} and {} more", d.title, n - 1) } else { d.title.clone() };
    let gal = widgets::ellipsis(&g, &label, theme::font(13.0), p.ink, r.width() - 42.0);
    g.galley(pos2(r.min.x + 10.0 + 18.0 + 8.0, r.center().y - gal.size().y / 2.0), gal, Color32::PLACEHOLDER);
    if n > 1 {
        let c = pos2(r.max.x - 2.0, r.min.y + 2.0);
        g.circle_filled(c, 9.0, p.accent);
        let t = g.layout_no_wrap(n.to_string(), theme::semibold(11.0), p.accent_ink);
        g.galley(c - t.size() / 2.0, t, Color32::PLACEHOLDER);
    }
}

/// Halo for the bench dot a drag is over (`.sb-dot.drop`: scale 1.45 and a ring of the bench colour).
pub fn dot_halo(ui: &Ui, app: &AppCtx, bench: u64, rect: egui::Rect, color: Color32) {
    if !app.sel.dragging() { return }
    let Some(pp) = pointer(ui.ctx(), &app.sel) else { return };
    if !rect.expand(3.0).contains(pp) { return }
    let _ = bench;
    ui.painter().circle_filled(rect.center(), 8.0 * 1.45, color);
    ui.painter().circle_stroke(rect.center(), 8.0 * 1.45 + 1.5, Stroke::new(3.0_f32, color.gamma_multiply(0.4)));
}

/// Demo states for the screenshot harness: `sel` (a pick of three), `sel-drag` (a drag in progress, drop line showing).
pub mod demo {
    use super::*;
    use crate::view::ViewKind;
    fn base() -> AppCtx {
        let mut a = crate::demo::workspace();
        for k in [ViewKind::Gel, ViewKind::Cells, ViewKind::Align, ViewKind::Cloning] { a.open_tool(k); }
        a.open_doc(clonebio_core::formats::make_doc(clonebio_core::formats::DocParts { name: Some("pUC19".into()), seq: Some("ACGT".repeat(50)), circular: true, ..Default::default() }));
        a.tabs[1].pinned = true;
        a.sel.real_bench = a.active_bench;
        a
    }
    pub fn by_name(name: &str) -> Option<AppCtx> {
        let mut a = base();
        let ids: Vec<TabId> = a.tabs.iter().filter(|t| !t.pinned).map(|t| t.id).collect();
        match name {
            "sel" => { a.sel.click(ids[1]); a.sel.range(ids[3], &ids, a.active); }
            "sel-drag" => {
                a.sel.click(ids[0]); a.sel.toggle(ids[2], a.active);
                a.sel.begin_drag(ids[2], &ids, Vec2::new(60.0, 15.0), Vec2::new(236.0, 31.0), "Alignment".into(), Icon::Open);
                a.sel.fake_pointer = Some(Pos2::new(150.0, 250.0));
            }
            _ => return None,
        }
        Some(a)
    }
}
