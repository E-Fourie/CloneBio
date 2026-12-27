//! The main window layout of `app/index.html` + `app.css`: custom title bar, sidebar, top bar, stage, dock and status line.
//!
//! ```text
//! +-----------------+--------------------------------------------------+
//! | sb-top (46)     | topbar (46): title + meta ............ [save]     |   <- these two rows are the window's title bar
//! | search/command  +--------------------------------------------------+
//! | pinned          |                                                  |
//! | BENCH NAME  [+] |  stage: the active View::ui fills this           |
//! |  open items     |                                                  |
//! | TOOLS           +--------------------------------------------------+
//! |  five tools     | dock tabs (only if the view asks for them)       |
//! +-----------------+ status line                                      |
//! | bench dots      |                                                  |
//! | open help ... ⚙ |                                                  |
//! +-----------------+--------------------------------------------------+
//! ```
use crate::{
    icons::{self, Icon}, palette::{self, PaletteState, MOD}, state::{AppCtx, Tab},
    theme::{self, mix, pal, px, Palette},
    view::ViewKind,
    widgets::{self, Btn, SidebarItem},
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, CornerRadius, Frame, Id, Rect, ResizeDirection, Sense, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand};

pub const IS_MAC: bool = cfg!(target_os = "macos");
const IS_WINDOWS_LIKE: bool = !IS_MAC;

/// Run `add` with `ui` restricted to `rect` (absolute placement).
fn at<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R { ui.scope_builder(UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)), add).inner }
/// Like `at`, but the child's size is never counted in its parent: for something drawn off to one side (the bench list a swipe is
/// peeking at). A `SidePanel` is as wide as what it painted, and the page starts where that ends, so a list sliding out of the
/// sidebar would otherwise drag the whole page sideways with it.
fn beside<R>(ui: &mut Ui, rect: Rect, clip: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut c = ui.new_child(UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    c.set_clip_rect(clip.intersect(ui.clip_rect()));
    add(&mut c)
}

#[derive(Default)]
pub struct Shell { pub palette: PaletteState, pub dock_tab: usize, last_active: Option<u64>, pub swipe: crate::swipe::Swipe, /// The first-run checklist: what is kept of it (`clonebio.firstSteps`) and whether it was hidden (`clonebio.firstStepsHidden`).
    pub steps: serde_json::Value, pub steps_hidden: bool, view: Option<crate::swipe::View> }

impl Shell {
    /// Draw the whole window. Call once per frame from `eframe::App::update`.
    pub fn ui(&mut self, ctx: &Context, app: &mut AppCtx) {
        self.shortcuts(ctx, app);
        let p = pal(ctx);
        let tint = self.swipe_frame(ctx, app);
        // Windows and Linux: the menu bar is a strip across the top of the window (a Mac has the system's)
        crate::glue::menu::bar(ctx, app, p);
        // `@media (max-width: 720px)`: the sidebar floats over the page (min(268px, 86vw), shadow `6px 0 28px rgba(0,0,0,.3)`) instead of taking a column
        let narrow = ctx.content_rect().width() < 720.0;
        if app.sidebar_open && narrow {
            let sr = ctx.available_rect().with_max_x(ctx.content_rect().max.x);
            let rect = Rect::from_min_size(sr.min, vec2(px::SIDEBAR_W.min(sr.width() * 0.86), sr.height()));
            egui::Area::new(Id::new("sidebar-float")).order(egui::Order::Foreground).fixed_pos(sr.min).show(ctx, |ui| {
                ui.painter().add(egui::epaint::Shadow { offset: [6, 0], blur: 28, spread: 0, color: Color32::from_black_alpha(77) }.as_shape(rect, CornerRadius::ZERO));
                ui.painter().rect_filled(rect, 0.0, p.sidebar_bg(tint));
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| { ui.set_clip_rect(rect); self.sidebar(ui, app, p, tint); });
            });
        } else if app.sidebar_open {
            egui::SidePanel::left("sidebar").exact_width(px::SIDEBAR_W).resizable(false).show_separator_line(false)
                .frame(Frame::NONE.fill(p.sidebar_bg(tint))).show(ctx, |ui| self.sidebar(ui, app, p, tint));
        }
        egui::CentralPanel::default().frame(Frame::NONE.fill(p.bg)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            self.topbar(ui, app, p);
            crate::glue::dialogs::update_bar(ui, app, p);
            self.stage(ui, app, p);
        });
        palette::show(ctx, app, &mut self.palette);
        app.toasts.show(ctx);
        if IS_WINDOWS_LIKE { resize_edges(ctx); }
    }

    fn shortcuts(&mut self, ctx: &Context, app: &mut AppCtx) {
        let (k, s, n, cmd_n) = ctx.input_mut(|i| (
            i.consume_key(egui::Modifiers::COMMAND, egui::Key::K), i.consume_key(egui::Modifiers::COMMAND, egui::Key::S),
            i.consume_key(egui::Modifiers::COMMAND, egui::Key::N), false));
        let _ = cmd_n;
        if k { app.palette_open = !app.palette_open; }
        if s { app.toggle_sidebar(); }
        if n { palette::run(app, palette::Action::NewSequence); }
        // a pick of several tabs: Delete closes them, Escape lets go of them (a drag in progress takes the Escape first, in `sidebar_sel::drive`)
        if app.sel.multi() && !app.sel.dragging() && app.glue.modal.is_none() && !app.palette_open && !app.glue.menu_open && !ctx.wants_keyboard_input() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)) { crate::sidebar_sel::close_picked(app); }
            else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) { app.sel.clear(); }
        }
        if !app.sidebar_open { app.sel.cancel_drag(); }
        let exists: std::collections::HashSet<u64> = app.tabs.iter().map(|t| t.id).collect();
        app.sel.prune(|id| exists.contains(&id));
    }

    // ------------------------------------------------------------ sidebar
    /// Read the sideways wheel over the sidebar (`app.js`: the bench swipe), move the benches, and say which colour the sidebar wears.
    fn swipe_frame(&mut self, ctx: &Context, app: &mut AppCtx) -> Color32 {
        let now = ctx.input(|i| i.time);
        let w = px::SIDEBAR_W - 17.0;
        let n = app.benches.len();
        let at = |app: &AppCtx| app.benches.iter().position(|b| b.id == app.active_bench).unwrap_or(0);
        let over = app.sidebar_open && ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.x < ctx.content_rect().min.x + px::SIDEBAR_W);
        let mut outs = vec![];
        let evs: Vec<(egui::MouseWheelUnit, egui::Vec2, egui::Modifiers)> = ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = e { Some((*unit, *delta, *modifiers)) } else { None }).collect());
        if crate::swipe::logging() && !evs.is_empty() {
            let (hover, zoom) = (ctx.input(|i| i.pointer.hover_pos()), ctx.input(|i| i.zoom_delta()));
            crate::swipe::log(|| format!("t={now:.3} over={over} hover={hover:?} zoom={zoom:.3} events={}", evs.iter().map(|(u, d, m)| format!("[{u:?} {:.1},{:.1} shift={} cmd={}]", d.x, d.y, m.shift, m.command)).collect::<Vec<_>>().join(" ")));
        }
        if over && app.glue.modal.is_none() {
            for (unit, d, m) in evs {
                // egui's wheel delta is the way the content moves; the DOM's `deltaX` is the other way round
                let dx = if d.x != 0.0 { -d.x } else if m.shift { -d.y } else { 0.0 };
                let mouse = unit != egui::MouseWheelUnit::Point || m.shift;
                if dx == 0.0 || (d.x != 0.0 && !m.shift && d.x.abs() <= d.y.abs()) { continue }
                outs.push(self.swipe.wheel(now, dx, mouse, at(app), n, w));
            }
        }
        outs.push(self.swipe.tick(now, w, n));
        for o in outs {
            match o {
                crate::swipe::Outcome::Switch(k) => { if let Some(b) = app.benches.get(k).map(|b| b.id) { app.switch_bench(b); } }
                crate::swipe::Outcome::None => {}
            }
        }
        if self.swipe.busy() { ctx.request_repaint(); }
        let v = self.swipe.view(now, at(app), n, w);
        let col = |k: usize| app.benches.get(k).map_or(app.bench().color, |b| b.color);
        let tint = if v.lists.len() > 1 { mix(col(v.lists[0].0), 100.0 * v.fade, col(v.lists[1].0)) } else { app.bench().color };
        self.view = Some(v);
        tint
    }

    fn sidebar(&mut self, ui: &mut Ui, app: &mut AppCtx, p: &'static Palette, tint: Color32) {
        let full = ui.max_rect();
        ui.expand_to_include_rect(full);                     // the sidebar is its column, no wider and no narrower, whatever a swipe is painting
        // the right border
        ui.painter().line_segment([pos2(full.max.x - 0.5, full.min.y), pos2(full.max.x - 0.5, full.max.y)], Stroke::new(1.0_f32, p.line));
        let w = full.width() - 1.0;
        let space = tint;
        // ---- .sb-top
        let top = Rect::from_min_size(full.min, vec2(w, px::TITLEBAR_H));
        drag_region(ui, top, "sb-top-drag");
        let left_pad = if IS_MAC { px::TRAFFIC_LIGHTS_W } else { 14.0 };
        at(ui, Rect::from_min_size(top.min + vec2(left_pad, 0.0), vec2(w - left_pad - 44.0, px::TITLEBAR_H)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            icons::icon(ui, Icon::Logo, 22.0, p.ink);
            ui.label(egui::RichText::new("CloneBio").font(theme::bold(15.0)).color(p.ink));
        });
        at(ui, Rect::from_min_size(pos2(top.max.x - 8.0 - px::ICON_BTN, top.min.y + (px::TITLEBAR_H - px::ICON_BTN) / 2.0), vec2(px::ICON_BTN, px::ICON_BTN)), |ui| {
            if widgets::icon_button(ui, Icon::Sidebar, "Hide the sidebar").clicked() { app.toggle_sidebar(); }
        });
        // ---- .sb-cmd
        let cmd = Rect::from_min_size(pos2(full.min.x + 10.0, top.max.y), vec2(w - 20.0, 13.0 * 1.5 + 14.0 + 2.0));
        {
            let resp = ui.interact(cmd, Id::new("sb-cmd"), Sense::click());
            // a translucent CSS border is painted over the element's own background, so mix it with the (opaque) fill, not the sidebar
            let fill = mix(p.panel, 70.0, p.sidebar_bg(space));
            let border = if resp.hovered() { p.accent } else { mix(p.ink, 14.0, fill) };
            ui.painter().rect(cmd, CornerRadius::same(10), fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
            let fg = if resp.hovered() { p.ink } else { p.muted };
            icons::paint(ui.painter(), Rect::from_center_size(pos2(cmd.min.x + 1.0 + 10.0 + 7.5, cmd.center().y), vec2(15.0, 15.0)), Icon::Search, fg);
            let g = widgets::text_galley(ui.painter(), "Search or run a command", theme::font(13.0), fg);
            ui.painter().galley(pos2(cmd.min.x + 1.0 + 10.0 + 15.0 + 8.0, cmd.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
            let kb = format!("{MOD} K");
            let kw = widgets::kbd_galley(ui.painter(), &kb, 11.0, p.muted).size().x + 14.0;
            at(ui, Rect::from_min_size(pos2(cmd.max.x - 1.0 - 10.0 - kw, cmd.center().y - 7.5), vec2(kw, 15.0)), |ui| { widgets::kbd(ui, &kb); });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Search or run a command"));
            if resp.clicked() { app.palette_open = true; }
        }
        // ---- .sb-bottom (fixed height) and .sb-scroll (the rest)
        let bottom_h = 1.0 + 8.0 + 16.0 + 8.0 + px::ICON_BTN + 10.0;
        let bottom = Rect::from_min_max(pos2(full.min.x, full.max.y - bottom_h), pos2(full.min.x + w, full.max.y));
        let scroll = Rect::from_min_max(pos2(full.min.x + 8.0, cmd.max.y + 8.0), pos2(full.min.x + w - 8.0, bottom.min.y));
        let view = self.view.take().unwrap_or(crate::swipe::View { lists: vec![(app.benches.iter().position(|b| b.id == app.active_bench).unwrap_or(0), 0.0)], fade: 0.0 });
        let real = app.active_bench;
        app.sel.rows.clear(); app.sel.dots.clear(); app.sel.list = None; app.sel.real_bench = real; app.sel.view = Some(scroll);
        let clip = scroll.expand2(vec2(8.0, 0.0));
        for (k, (idx, x)) in view.lists.iter().enumerate() {
            let Some(b) = app.benches.get(*idx).map(|b| (b.id, b.color)) else { continue };
            app.active_bench = b.0;
            let rect = scroll.translate(vec2(*x, 0.0));
            ui.push_id(("bench-list", k), |ui| { beside(ui, rect, clip, |ui| self.sidebar_scroll(ui, app, p, b.1)); });
        }
        app.active_bench = real;
        self.sidebar_bottom(ui, app, p, bottom);
        crate::sidebar_sel::drive(ui, app, p);
    }

    fn sidebar_scroll(&mut self, ui: &mut Ui, app: &mut AppCtx, p: &'static Palette, space: Color32) {
        widgets::scroll_area(ui, "sb-scroll", true, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0); // the lists' `gap: 2px` is added by hand below
            ui.set_width(ui.available_width());
            ui.set_max_width(ui.available_width());
            ui.set_min_width(ui.available_width());
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            // pinned tiles
            let pinned: Vec<usize> = app.tabs.iter().enumerate().filter(|(_, t)| t.bench == app.active_bench && t.pinned).map(|(i, _)| i).collect();
            if pinned.is_empty() {
                // the real app: `.sb-pinned { display: grid }` beats the `hidden` attribute, so an empty grid with 4px + 8px padding stays
                ui.add_space(4.0 + 8.0);
            } else {
                let wtot = ui.available_width();
                let cols = (((wtot + 6.0) / (76.0 + 6.0)).floor() as usize).max(1);
                let tile_w = (wtot - 6.0 * (cols as f32 - 1.0)) / cols as f32;
                ui.add_space(4.0);
                let mut clicked = None;
                let mut pin_acts = vec![];
                for row in pinned.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for &i in row {
                            let t = &app.tabs[i];
                            let r = widgets::pinned_tile(ui, t.icon, &t.title, app.active == Some(t.id), t.dirty, space, tile_w);
                            if r.clicked() { clicked = Some(t.id); }
                            let tid = t.id;
                            if r.secondary_clicked() { app.sel.clear(); }
                            widgets::ctx_menu(&r, |ui| crate::glue::ctxmenus::tab_menu(ui, app, tid, &mut pin_acts));
                        }
                    });
                    ui.add_space(6.0);
                }
                if let Some(id) = clicked { app.active = Some(id); app.sel.click(id); }
                app.glue.acts.extend(pin_acts);
                ui.add_space(2.0);
            }
            // .sb-head: bench name + new
            ui.add_space(8.0);
            // The name wraps onto more lines when it is longer than the room left of the "+" (a flex item shrinks), and the row grows with it:
            // `.sb-head { display: flex; align-items: center; justify-content: space-between; padding: 8px 6px 2px }`.
            let name = app.bench().name.clone();
            let room = (ui.available_width() - 12.0 - px::ICON_BTN).max(40.0);
            let label = {
                let mut job = egui::text::LayoutJob::default();
                job.append(&widgets::glyphs(&name.to_uppercase()), 0.0, egui::text::TextFormat { font_id: theme::semibold(11.0), color: p.muted, extra_letter_spacing: 0.06 * 11.0, line_height: Some(11.0 * 1.5), ..Default::default() });
                job.wrap.max_width = room;
                ui.painter().layout_job(job)
            };
            let head = ui.allocate_exact_size(vec2(ui.available_width(), px::ICON_BTN.max(label.size().y)), Sense::hover()).0;
            let lr = Rect::from_min_size(pos2(head.min.x + 6.0, head.center().y - label.size().y / 2.0), label.size());
            let lresp = ui.interact(lr, ui.id().with(("sb-space-name", app.active_bench)), Sense::click());
            ui.painter().galley(lr.min, label, Color32::PLACEHOLDER);
            if lresp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Text); } // `#sb-space-name { cursor: text }`
            at(ui, Rect::from_min_size(pos2(head.max.x - 6.0 - px::ICON_BTN, head.center().y - px::ICON_BTN / 2.0) /* measured 6px in from the head's right edge in the real app */, vec2(px::ICON_BTN, px::ICON_BTN)), |ui| {
                if widgets::icon_button(ui, Icon::Plus, "New sequence").clicked() { palette::run(app, palette::Action::NewSequence); }
            });
            ui.add_space(2.0);
            // open items
            let items: Vec<usize> = app.tabs.iter().enumerate().filter(|(_, t)| t.bench == app.active_bench && !t.pinned).map(|(i, _)| i).collect();
            let order: Vec<u64> = items.iter().map(|&i| app.tabs[i].id).collect();
            let record = app.active_bench == app.sel.real_bench;
            let (mut focus, mut close) = (None, None);
            let mut acts = vec![];
            if record { crate::sidebar_sel::auto_scroll(ui, app); }
            let list_top = ui.cursor().min.y;
            // `.sb-item { min-height: 31px }`, whatever the count. (The stylesheet's `#tabbar { min-height: 40px }` on a stretching
            // grid made a lone tab 40px tall, which read as a different-sized row; the owner asked for one height.)
            let item_h = 31.0;
            for &i in &items {
                let t: &Tab = &app.tabs[i];
                let (tid, title, icon) = (t.id, t.title.clone(), t.icon);
                let r = widgets::sidebar_item(ui, &SidebarItem { icon: t.icon, name: &t.title, meta: &t.meta, active: app.active == Some(t.id), dirty: t.dirty, closable: true, picked: app.sel.is_picked(t.id), space, height: item_h });
                let rect = r.response.rect;
                if record { app.sel.rows.push((tid, rect)); }
                if r.response.clicked() && !r.close_clicked {
                    let m = ui.input(|i| i.modifiers);
                    if m.shift || m.command || m.ctrl { app.sel.modified_click(tid, m.shift, &order, app.active); } else { app.sel.click(tid); focus = Some(tid); }
                }
                if r.close_clicked { close = Some(tid); }
                // double-click renames, middle-click closes (as the Electron sidebar did)
                if r.response.double_clicked() && !r.close_clicked && !ui.input(|i| i.modifiers.any()) && app.active == Some(tid) && !app.sel.multi() { acts.push(crate::glue::ctxmenus::Act::RenameTab(tid)); }
                if r.response.middle_clicked() { close = Some(tid); }
                // with the row focused (Tab or the arrow keys get there), Delete or Backspace closes it and Enter or Space opens it (a click, to egui)
                if r.response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) { close = Some(tid); }
                if r.response.drag_started() && record {
                    let grab = ui.input(|i| i.pointer.press_origin()).map_or(vec2(40.0, rect.height() / 2.0), |o| o - rect.min);
                    app.sel.begin_drag(tid, &order, grab, rect.size(), title, icon);
                }
                // the row being carried fades back, so the ghost reads as the thing in hand
                if app.sel.drag.as_ref().is_some_and(|d| d.ids.contains(&tid)) { ui.painter().rect_filled(rect, CornerRadius::same(px::R_SIDEBAR_ITEM), p.sidebar_bg(space).gamma_multiply(0.55)); }
                ui.add_space(2.0);
                if r.response.secondary_clicked() && !app.sel.is_picked(tid) { app.sel.clear(); app.active = Some(tid); }
                widgets::ctx_menu(&r.response, |ui| if app.sel.is_picked(tid) { crate::glue::ctxmenus::pick_menu(ui, app, &mut acts) } else { crate::glue::ctxmenus::tab_menu(ui, app, tid, &mut acts) });
            }
            // anywhere from the first row down to the foot of the sidebar's scroll area is "the list": a drop there goes last (the real app's `#tabbar` fills its column)
            if record { app.sel.list = Some(Rect::from_min_max(pos2(ui.max_rect().min.x - 8.0, list_top), pos2(ui.max_rect().max.x + 8.0, f32::MAX))); }
            crate::glue::folderpane::folder_pane(ui, app, p);
            if items.is_empty() {
                let g = widgets::wrapped(ui.painter(), "Nothing open on this bench yet. Open a file or press + to start a sequence.", theme::font(12.5), p.muted, ui.available_width() - 12.0, 12.5 * 1.5);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 12.0), Sense::hover());
                ui.painter().galley(r.min + vec2(6.0, 6.0), g, p.muted);
            }
            if let Some(id) = focus { app.active = Some(id); }
            if let Some(id) = close { crate::glue::close_tab(app, id); }
            app.glue.acts.extend(acts);
            // TOOLS
            ui.add_space(14.0 - 2.0); // the list's last item has no trailing gap
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 11.0 * 1.5), Sense::hover());
            at(ui, r.shrink2(vec2(6.0, 0.0)), |ui| { widgets::section_label(ui, "Tools"); });
            ui.add_space(4.0);
            for k in ViewKind::TOOLS {
                if widgets::sidebar_tool(ui, k.icon(), k.tool_label()).clicked() { app.open_tool(k); }
                ui.add_space(2.0);
            }
            ui.add_space(8.0);
            });
        });
    }

    fn sidebar_bottom(&mut self, ui: &mut Ui, app: &mut AppCtx, p: &'static Palette, r: Rect) {
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 1.0)), 0.0, p.ink_a(10.0));
        // bench dots
        let dots = Rect::from_min_size(r.min + vec2(10.0, 1.0 + 8.0), vec2(r.width() - 20.0, 16.0));
        let mut switch = None; let mut add = false; let mut dot_acts = vec![];
        at(ui, dots, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for b in app.benches.clone() {
                let r = widgets::bench_dot(ui, b.color, b.id == app.active_bench, &b.name);
                app.sel.dots.push((b.id, r.rect));
                crate::sidebar_sel::dot_halo(ui, app, b.id, r.rect, b.color);
                if r.clicked() { switch = Some(b.id); }
                widgets::ctx_menu(&r, |ui| crate::glue::ctxmenus::bench_menu(ui, app, b.id, &mut dot_acts));
            }
            if widgets::bench_add_dot(ui).clicked() { add = true; }
        });
        app.glue.acts.extend(dot_acts);
        if let Some(id) = switch { if id == app.active_bench { app.glue.acts.push(crate::glue::ctxmenus::Act::RenameBench(id)); } else { app.switch_bench(id); } }
        if add { app.new_bench(); let id = app.active_bench; app.glue.acts.push(crate::glue::ctxmenus::Act::RenameBench(id)); }
        // actions
        let row = Rect::from_min_size(pos2(r.min.x + 10.0, dots.max.y + 8.0), vec2(r.width() - 20.0, px::ICON_BTN));
        at(ui, row, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let w = row.width();
            let gap = (w - 5.0 * px::ICON_BTN) / 4.0;
            ui.spacing_mut().item_spacing.x = gap.max(0.0);
            for (ic, label) in [(Icon::Open, "Open files"), (Icon::Folders, "Open a folder"), (Icon::Help, "User guide"), (Icon::Keys, "Keyboard shortcuts"), (Icon::Gear, "Settings")] {
                if widgets::icon_button(ui, ic, label).clicked() {
                    use crate::glue::Cmd;
                    app.glue.queue.push(match ic { Icon::Open => Cmd::Open, Icon::Folders => Cmd::OpenFolder, Icon::Help => Cmd::Help, Icon::Keys => Cmd::Shortcuts, _ => Cmd::Settings });
                }
            }
        });
    }

    // ------------------------------------------------------------ top bar
    fn topbar(&mut self, ui: &mut Ui, app: &mut AppCtx, p: &'static Palette) {
        let r = ui.allocate_exact_size(vec2(ui.available_width(), px::TITLEBAR_H), Sense::hover()).0;
        ui.painter().rect_filled(r, 0.0, p.bg);
        ui.painter().line_segment([pos2(r.min.x, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
        drag_region(ui, r, "topbar-drag");
        let mut x = r.min.x + 14.0;
        if !app.sidebar_open {
            if IS_MAC { x = r.min.x + px::TRAFFIC_LIGHTS_W; }
            at(ui, Rect::from_min_size(pos2(x, r.min.y + 8.0), vec2(px::ICON_BTN, px::ICON_BTN)), |ui| { if widgets::icon_button(ui, Icon::Sidebar, "Show the sidebar").clicked() { app.toggle_sidebar(); } });
            x += px::ICON_BTN + 10.0;
        }
        // title and meta, baseline-aligned
        if let Some(t) = app.active_tab() {
            let g = widgets::text_galley(ui.painter(), &t.title, theme::semibold(16.0), p.ink);
            let base = r.center().y + 5.0;
            ui.painter().galley(pos2(x, base - g.size().y * 0.78), g.clone(), Color32::PLACEHOLDER);
            let meta = t.view.as_ref().map_or_else(|| t.meta.clone(), |v| v.topbar_meta());
            if !meta.is_empty() { let m = widgets::text_galley(ui.painter(), &meta, theme::font(12.5), p.muted); ui.painter().galley(pos2(x + g.size().x + 10.0, base - m.size().y * 0.78), m, Color32::PLACEHOLDER); }
        }
        // right side: save button, and on Windows/Linux our own window buttons
        let save_on = app.active.and_then(|id| app.tabs.iter().find(|t| t.id == id)).is_some_and(|t| t.kind == ViewKind::Sequence); // `#btn-save` is disabled on the welcome page and in the tools
        let mut right = r.max.x;
        if IS_WINDOWS_LIKE { right -= window_buttons(ui, Rect::from_min_max(pos2(r.max.x - 3.0 * 46.0, r.min.y), r.max), p); right -= 8.0; } else { right -= 14.0; }
        at(ui, Rect::from_min_size(pos2(right - px::ICON_BTN, r.min.y + 8.0), vec2(px::ICON_BTN, px::ICON_BTN)), |ui| { if widgets::icon_button_ex(ui, Icon::Save, "Save", save_on, 18.0).clicked() { app.glue.queue.push(crate::glue::Cmd::Save); } });
        ui.advance_cursor_after_rect(r);
    }

    // ------------------------------------------------------------ stage
    fn stage(&mut self, ui: &mut Ui, app: &mut AppCtx, p: &'static Palette) {
        let full = ui.available_rect_before_wrap();
        let dock = app.active_tab().and_then(|t| t.view.as_ref().and_then(|v| v.dock()));
        let status_h = 5.0 + 12.0 * 1.5 + 5.0 + 1.0;
        let tabs_h = 5.0 + 13.0 * 1.5 + 6.0 + 2.0 + 5.0 + 1.0;
        let bottom_h = if dock.is_some() { tabs_h + status_h } else { 0.0 };
        let stage = Rect::from_min_max(full.min, pos2(full.max.x, full.max.y - bottom_h));
        let id = app.active;
        // the status line belongs to the view that set it: forget it when the tab changes
        if self.last_active.is_some() && self.last_active != id { app.status.clear(); }
        self.last_active = id;
        let mut child = ui.new_child(UiBuilder::new().max_rect(stage).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(stage);
        // take the view out so it can borrow the context
        let taken = id.and_then(|id| app.tabs.iter_mut().find(|t| t.id == id)).and_then(|t| t.view.take());
        match taken {
            Some(mut v) => {
                // `firstStep('open')`: showing something ticks the first box
                if clonebio_core::onboarding::progress(&self.steps).done.is_empty() { self.steps = serde_json::to_value(clonebio_core::onboarding::mark(&self.steps, "open")).unwrap_or_default(); }
                v.ui(&mut child, app);
                if let Some(t) = id.and_then(|id| app.tabs.iter_mut().find(|t| t.id == id)) { t.title = v.title(); t.meta = v.meta(); t.icon = v.icon(); t.dirty = v.dirty(); t.view = Some(v); }
            }
            None => welcome(&mut child, app, p, &self.steps, &mut self.steps_hidden),
        }
        if let Some(names) = dock {
            let tabs = Rect::from_min_size(pos2(full.min.x, stage.max.y), vec2(full.width(), tabs_h));
            ui.painter().rect_filled(Rect::from_min_max(tabs.min, full.max), 0.0, p.panel);
            ui.painter().rect_filled(Rect::from_min_size(tabs.min, vec2(tabs.width(), 1.0)), 0.0, p.line);
            at(ui, Rect::from_min_size(tabs.min + vec2(12.0, 1.0 + 5.0), vec2(tabs.width() - 24.0, 13.0 * 1.5 + 6.0 + 2.0)), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, n) in names.iter().enumerate() { if widgets::dock_tab(ui, n, false).clicked() { self.dock_tab = i; } }
            });
            let st = Rect::from_min_size(pos2(full.min.x, tabs.max.y), vec2(full.width(), status_h));
            ui.painter().rect_filled(Rect::from_min_size(st.min, vec2(st.width(), 1.0)), 0.0, p.line);
            let status = app.status.clone();
            let g = widgets::ellipsis(ui.painter(), &status, theme::font(12.0), p.muted, st.width() - 28.0);
            ui.painter().galley(pos2(st.min.x + 14.0, st.center().y - g.size().y / 2.0 + 0.5), g, Color32::PLACEHOLDER);
        }
    }
}

/// An invisible strip that drags the window (`-webkit-app-region: drag`); double-click maximises on Windows/Linux.
fn drag_region(ui: &mut Ui, rect: Rect, id: &str) {
    let r = ui.interact(rect, Id::new(id), Sense::click_and_drag());
    if r.drag_started() { ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag); }
    if r.double_clicked() { let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false)); ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max)); }
}

/// Windows/Linux minimise, maximise, close (46px wide each, like Electron's title bar overlay). Returns total width.
fn window_buttons(ui: &mut Ui, area: Rect, p: &'static Palette) -> f32 {
    let maxed = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    for (k, kind) in ["min", "max", "close"].into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(area.min.x + 46.0 * k as f32, area.min.y), vec2(46.0, area.height()));
        let resp = ui.interact(r, Id::new(("winbtn", kind)), Sense::click());
        let close = kind == "close";
        if resp.hovered() { ui.painter().rect_filled(r, 0.0, if close { Color32::from_rgb(0xe8, 0x11, 0x23) } else { p.icon_hover() }); }
        let col = if close && resp.hovered() { Color32::WHITE } else { p.ink };
        let c = r.center(); let s = Stroke::new(1.0_f32, col);
        match kind {
            "min" => { ui.painter().line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], s); }
            "max" => { if maxed { ui.painter().rect_stroke(Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0)), 0.0, s, StrokeKind::Middle); ui.painter().line_segment([c + vec2(-1.0, -4.0), c + vec2(4.0, -4.0)], s); ui.painter().line_segment([c + vec2(4.0, -4.0), c + vec2(4.0, 2.0)], s); } else { ui.painter().rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 0.0, s, StrokeKind::Middle); } }
            _ => { ui.painter().line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s); ui.painter().line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s); }
        }
        if resp.clicked() {
            ui.ctx().send_viewport_cmd(match kind { "min" => ViewportCommand::Minimized(true), "max" => ViewportCommand::Maximized(!maxed), _ => ViewportCommand::Close });
        }
    }
    46.0 * 3.0
}

/// Resize handles for the undecorated window (Windows/Linux): 5px edges and corners.
fn resize_edges(ctx: &Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) { return; }
    let s = ctx.content_rect(); let t = 5.0;
    let edges = [
        (Rect::from_min_max(s.left_top(), pos2(s.min.x + t, s.min.y + t)), ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe),
        (Rect::from_min_max(pos2(s.max.x - t, s.min.y), pos2(s.max.x, s.min.y + t)), ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw),
        (Rect::from_min_max(pos2(s.min.x, s.max.y - t), pos2(s.min.x + t, s.max.y)), ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw),
        (Rect::from_min_max(pos2(s.max.x - t, s.max.y - t), s.max), ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe),
        (Rect::from_min_max(pos2(s.min.x + t, s.min.y), pos2(s.max.x - t, s.min.y + t)), ResizeDirection::North, egui::CursorIcon::ResizeVertical),
        (Rect::from_min_max(pos2(s.min.x + t, s.max.y - t), pos2(s.max.x - t, s.max.y)), ResizeDirection::South, egui::CursorIcon::ResizeVertical),
        (Rect::from_min_max(pos2(s.min.x, s.min.y + t), pos2(s.min.x + t, s.max.y - t)), ResizeDirection::West, egui::CursorIcon::ResizeHorizontal),
        (Rect::from_min_max(pos2(s.max.x - t, s.min.y + t), pos2(s.max.x, s.max.y - t)), ResizeDirection::East, egui::CursorIcon::ResizeHorizontal),
    ];
    egui::Area::new(Id::new("resize-edges")).order(egui::Order::Foreground).fixed_pos(s.min).show(ctx, |ui| {
        for (i, (r, dir, cursor)) in edges.into_iter().enumerate() {
            let resp = ui.interact(r, Id::new(("edge", i)), Sense::drag());
            if resp.hovered() { ui.ctx().set_cursor_icon(cursor); }
            if resp.drag_started() { ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(dir)); }
        }
    });
}

/// The welcome page shown when nothing is open (`#welcome`): logo + heading, a paragraph and the drop zone.
fn welcome(ui: &mut Ui, app: &mut AppCtx, p: &'static Palette, kept: &serde_json::Value, hidden: &mut bool) {
    let show_steps = !*hidden && !clonebio_core::onboarding::finished(kept);
    let done = clonebio_core::onboarding::progress(kept).done;
    let area = ui.max_rect();
    widgets::scroll_area(ui, "welcome", true, false, |ui| {
        let w = 640f32.min(area.width() - 32.0);
        let x0 = area.center().x - w / 2.0;
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.add_space(32.0 + 18.8); // main padding + h1 margin
        let (row, _) = ui.allocate_exact_size(vec2(area.width(), 42.0), Sense::hover());
        let head = ui.painter().layout_no_wrap("Welcome to CloneBio".into(), theme::bold(28.0), p.ink);
        ui.painter().galley(pos2(x0 + 52.0, row.center().y - head.size().y / 2.0 + 2.0), head, Color32::PLACEHOLDER);
        icons::paint_logo(ui.painter(), Rect::from_min_size(pos2(x0, row.center().y - 19.0), vec2(40.0, 40.0)));
        ui.add_space(18.8);
        let para = widgets::wrapped(ui.painter(), "Open GenBank (.gbk), FASTA, protein, .dna or .ab1 files to begin. You can open several at once and switch between them in the sidebar, or double-click a file in your folder. Use New (+) to start a blank sequence.", theme::font(14.0), p.ink, w, 21.0);
        let (pr, _) = ui.allocate_exact_size(vec2(area.width(), para.size().y), Sense::hover());
        ui.painter().galley(pos2(x0, pr.min.y + 4.0), para, p.ink); // egui puts the text at the top of the 21px line box, CSS centres it
        ui.add_space(20.0);
        // .dropzone: dashed 2px border, radius 14, padding 34 20, centred
        let h = 2.0 * 2.0 + 34.0 * 2.0 + 16.0 * 1.5 + 8.0 + 14.0 * 1.5 + 8.0 + 35.0 + 8.0 + 35.0;
        let (z, resp) = ui.allocate_exact_size(vec2(area.width(), h), Sense::hover());
        let zr = Rect::from_min_size(pos2(x0, z.min.y), vec2(w, h));
        let col = if ui.rect_contains_pointer(zr) { p.accent } else { p.line };
        dashed_round_rect(ui, zr, 14.0, Stroke::new(2.0_f32, col));
        let c = zr.center().x;
        let mut y = zr.min.y + 2.0 + 34.0;
        ui.painter().text(pos2(c, y + 12.0), Align2::CENTER_CENTER, "Drop sequence files here", theme::semibold(16.0), p.ink); y += 24.0 + 8.0;
        ui.painter().text(pos2(c, y + 10.5), Align2::CENTER_CENTER, "GenBank, FASTA, protein, .dna or .ab1 files, several at once if you like", theme::font(14.0), p.muted); y += 21.0 + 8.0;
        let _ = resp;
        let bw = 300.0;
        for (label, primary, cmd) in [("Or choose files…", true, crate::glue::Cmd::Open), ("Open a folder…", false, crate::glue::Cmd::OpenFolder)] {
            at(ui, Rect::from_min_size(pos2(c - bw / 2.0, y), vec2(bw, 35.0)), |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    let b = Btn::new(label); let b = if primary { b.primary() } else { b };
                    if b.show(ui).clicked() { app.glue.queue.push(cmd.clone()); }
                });
            });
            y += 35.0 + 8.0;
        }
        // the "First steps" card (`.checklist`): hidden once ticked off or put away
        let steps = clonebio_core::onboarding::steps();
        let ch = 14.0 + 15.0 * 1.25 + 8.0 + 6.0 * 19.5 + 5.0 * 6.0 + 12.0 + 35.0 + 14.0 + 2.0;
        let card_top = zr.max.y + 24.0;
        let below = if show_steps { ch + 32.0 } else { 32.0 };
        ui.allocate_exact_size(vec2(area.width(), (card_top - ui.cursor().min.y).max(0.0) + below), Sense::hover());
        if show_steps {
            let card = Rect::from_min_size(pos2(x0, card_top), vec2(w, ch + 4.0));
            widgets::bordered(ui, card, 10, Color32::TRANSPARENT, p.line);
            ui.painter().text(card.min + vec2(17.0, 18.0), Align2::LEFT_TOP, "First steps", theme::bold(15.0), p.ink);
            let mut y = card.min.y + 14.0 + 15.0 * 1.25 + 8.0 + 4.0;
            for s in &steps {
                if done.iter().any(|d| d == s.id) { ui.painter().text(pos2(card.min.x + 17.0, y + 3.0), Align2::LEFT_TOP, "\u{2713}", theme::font(13.0), p.ink); }
                else { ui.painter().circle_stroke(pos2(card.min.x + 17.0 + 6.0, y + 9.75 + 3.0), 4.5, Stroke::new(1.0_f32, p.ink)); }
                ui.painter().text(pos2(card.min.x + 17.0 + 16.0, y + 3.0), Align2::LEFT_TOP, s.text, theme::font(13.0), p.ink);
                y += 19.5 + 6.0;
            }
            let by = y + 6.0;
            let mut right = card.max.x - 17.0;
            for (label, msg) in [("Hide these steps", None), ("Open the annotation example", Some(crate::glue::Cmd::ExampleTransfer)), ("Open the gel example", Some(crate::glue::Cmd::ExampleDigest))] {
                let wb = widgets::text_galley(ui.painter(), label, theme::font(14.0), p.ink).size().x + 26.0;
                at(ui, Rect::from_min_size(pos2(right - wb, by), vec2(wb, 35.0)), |ui| {
                    if Btn::new(label).show(ui).clicked() { match msg.clone() { Some(c) => app.glue.queue.push(c), None => *hidden = true } }
                });
                right -= wb + 8.0;
            }
        }
    });
}

/// A dashed rounded rectangle (`border: 2px dashed`), drawn as short arcs and lines.
pub fn dashed_round_rect(ui: &Ui, r: Rect, radius: f32, stroke: Stroke) {
    let mut pts: Vec<egui::Pos2> = vec![];
    let corner = |pts: &mut Vec<egui::Pos2>, c: egui::Pos2, a0: f32| { for k in 0..=8 { let a = a0 + std::f32::consts::FRAC_PI_2 * k as f32 / 8.0; pts.push(c + vec2(a.cos(), a.sin()) * radius); } };
    let r = r.shrink(stroke.width / 2.0);
    corner(&mut pts, pos2(r.max.x - radius, r.min.y + radius), -std::f32::consts::FRAC_PI_2);
    corner(&mut pts, pos2(r.max.x - radius, r.max.y - radius), 0.0);
    corner(&mut pts, pos2(r.min.x + radius, r.max.y - radius), std::f32::consts::FRAC_PI_2);
    corner(&mut pts, pos2(r.min.x + radius, r.min.y + radius), std::f32::consts::PI);
    pts.push(pts[0]);
    ui.painter().extend(egui::Shape::dashed_line(&pts, stroke, 6.0, 4.0));
}
