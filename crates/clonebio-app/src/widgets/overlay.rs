//! Dialogs, toasts, tables and scroll areas.
use super::{ellipsis, put, text_galley, Btn};
use crate::theme::{self, pal, px, Palette};
use eframe::egui::{self, pos2, vec2, Align, Align2, Area, Color32, Context, CornerRadius, Frame, Id, Layout, Margin, Modal, Order, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, ViewportBuilder, ViewportCommand, ViewportId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

// ---------------------------------------------------------------- dialogs

/// A modal dialog: `dialog` of app.css (panel fill, 1px line border, radius 10, backdrop `rgba(0,0,0,.45)`, title 20px/600).
/// In the old app these were separate OS windows; here they are in-window modals (egui can also do real windows; see the UI README).
/// ```ignore
/// let mut open = true;
/// Dialog::new("settings", "Settings").width(560.0).show(ctx, &mut open, |ui| { ...; });
/// ```
/// Esc or a click on the backdrop sets `*open = false`. Put the buttons in [`dialog_buttons`].
pub struct Dialog<'a> { id: &'a str, title: &'a str, width: f32, height: f32, pad: (i8, i8, i8), radius: Option<u8>, title_size: f32, title_gap: f32 }
impl<'a> Dialog<'a> {
    pub fn new(id: &'a str, title: &'a str) -> Self { Dialog { id, title, width: 520.0, height: 640.0, pad: (22, 22, 22), radius: None, title_size: 20.0, title_gap: 10.0 } }
    /// Padding as CSS `padding: top x bottom`, the corner radius, the heading size and the gap under it, for dialogs that set their own (`.feature-dlg`, `.edit-dlg`, `.insert-dlg`).
    pub fn look(mut self, top: i8, x: i8, bottom: i8, radius: u8, title_size: f32, title_gap: f32) -> Self { self.pad = (x, top, bottom); self.radius = Some(radius); self.title_size = title_size; self.title_gap = title_gap; self }
    /// Height of a [`Dialog::show_split`] dialog (`height: min(640px, 90vh)`).
    pub fn height(mut self, h: f32) -> Self { self.height = h; self }
    pub fn width(mut self, w: f32) -> Self { self.width = w; self }
    pub fn show<R>(self, ctx: &Context, open: &mut bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        if !*open { return None; }
        if native_on(ctx) { return self.show_native(ctx, open, add); }
        let p = pal(ctx);
        let frame = Frame::NONE.fill(dialog_fill(p)).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(self.radius.unwrap_or(px::R_DIALOG))).inner_margin(Margin { left: self.pad.0, right: self.pad.0, top: self.pad.1, bottom: self.pad.2 }).shadow(theme::shadow_card());
        let mut x_clicked = false;
        let m = Modal::new(Id::new(("dialog", self.id))).frame(frame).backdrop_color(Color32::from_black_alpha(115)).show(ctx, |ui| {
            ui.set_width(self.width);
            // `dialog { max-height: 90vh; overflow: auto }`: the whole dialog scrolls when it is taller than the window
            let max_h = (ctx.content_rect().height() * 0.9 - 46.0).max(120.0);
            scroll_with(ui, egui::ScrollArea::vertical().id_salt(("dlg-scroll", self.id)).max_height(max_h).min_scrolled_height(max_h).auto_shrink([false, true]), |ui| {
                let top = ui.cursor().min;
                ui.label(egui::RichText::new(self.title).font(theme::semibold(self.title_size)).color(p.ink));
                x_clicked = close_x(ui, Rect::from_min_size(pos2(top.x + self.width - px::ICON_BTN + 6.0, top.y - 8.0), vec2(px::ICON_BTN, px::ICON_BTN)));
                ui.add_space(self.title_gap);
                add(ui)
            })
        });
        if x_clicked || modal_should_close(&m) { *open = false; }
        Some(m.inner)
    }
}
impl<'a> Dialog<'a> {
    /// The `.settings-dlg` shape (settings and the user guide): no padding, a 16px title bar, a body of fixed height between two hairlines
    /// and a button row. `width` is the CSS border-box width, capped by `dialog { max-width: min(720px, 92vw) }`; the height is `min(height, 90vh)`.
    pub fn show_split(self, ctx: &Context, open: &mut bool, body: impl FnOnce(&mut Ui), buttons: impl FnOnce(&mut Ui)) {
        if !*open { return; }
        if native_on(ctx) { return self.split_native(ctx, open, body, buttons); }
        let p = pal(ctx);
        let screen = ctx.content_rect();
        let w = self.width.min(720.0).min(screen.width() * 0.92) - 2.0;
        let h = self.height.min(screen.height() * 0.9) - 2.0;
        let (title_h, row_h) = (16.0 + 20.0 + 12.0, 12.0 + 35.0 + 12.0);
        let frame = Frame::NONE.fill(dialog_fill(p)).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(px::R_DIALOG)).shadow(theme::shadow_card());
        let mut x_clicked = false;
        let m = Modal::new(Id::new(("dialog", self.id))).frame(frame).backdrop_color(Color32::from_black_alpha(115)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.set_width(w);
            let (tr, _) = ui.allocate_exact_size(vec2(w, title_h), Sense::hover());
            let g = text_galley(ui.painter(), self.title, theme::semibold(16.0), p.ink);
            ui.painter().galley(pos2(tr.min.x + 26.0, tr.min.y + 16.0 + 10.0 - g.size().y / 2.0), g, Color32::PLACEHOLDER);
            x_clicked = close_x(ui, Rect::from_min_size(pos2(tr.max.x - 14.0 - px::ICON_BTN, tr.min.y + 8.0), vec2(px::ICON_BTN, px::ICON_BTN)));
            let (br, _) = ui.allocate_exact_size(vec2(w, h - title_h - row_h), Sense::hover());
            let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br).layout(Layout::top_down(Align::Min)));
            bui.set_clip_rect(br);
            body(&mut bui);
            ui.painter().rect_filled(Rect::from_min_size(br.min, vec2(w, 1.0)), 0.0, p.line);
            ui.painter().rect_filled(Rect::from_min_size(pos2(br.min.x, br.max.y - 1.0), vec2(w, 1.0)), 0.0, p.line);
            ui.allocate_ui_with_layout(vec2(w, row_h), Layout::right_to_left(Align::Center), |ui| { ui.add_space(26.0); ui.spacing_mut().item_spacing.x = 8.0; buttons(ui); });
        });
        if x_clicked || modal_should_close(&m) { *open = false; }
    }
}


// ---------------------------------------------------------------- real OS windows

static NATIVE: AtomicBool = AtomicBool::new(false);
/// Dialog viewports shown this frame and last frame (the main window is blocked while any is open).
static OPEN: Mutex<(Vec<ViewportId>, Vec<ViewportId>)> = Mutex::new((Vec::new(), Vec::new()));

/// Switch dialogs between real OS windows (`true`, what the app does) and the old boxes drawn inside the main window (`false`, the default:
/// the screenshot harness and the tests need a single surface).
pub fn set_native_dialogs(on: bool) { NATIVE.store(on, Ordering::Relaxed); }
pub fn native_dialogs() -> bool { NATIVE.load(Ordering::Relaxed) }
fn native_on(ctx: &Context) -> bool { native_dialogs() && !ctx.embed_viewports() }
/// Call once at the start of every frame of the main window.
pub fn begin_frame() { let mut o = OPEN.lock().unwrap(); let cur = std::mem::take(&mut o.0); o.1 = cur; }
fn register(v: ViewportId) { let mut o = OPEN.lock().unwrap(); if !o.0.contains(&v) { o.0.push(v); } }
/// The dialog windows that are open (this frame or the last).
pub fn open_dialogs() -> Vec<ViewportId> { let o = OPEN.lock().unwrap(); let mut v = o.0.clone(); for x in &o.1 { if !v.contains(x) { v.push(*x); } } v }

/// While a dialog window is open the main window takes no input: a transparent layer eats the pointer, dims it a little, and a click on it
/// brings the dialog back to the front. Call last in the main window's frame.
pub fn block_main_window(ctx: &Context) {
    let open = open_dialogs();
    if open.is_empty() { return; }
    let screen = ctx.content_rect();
    let r = Area::new(Id::new("native-dialog-blocker")).order(Order::Tooltip).fixed_pos(screen.min).interactable(true).show(ctx, |ui| {
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(40));
        ui.allocate_rect(screen, Sense::click_and_drag())
    });
    if r.inner.is_pointer_button_down_on() || r.inner.clicked() || ctx.input(|i| i.pointer.any_pressed()) {
        for v in &open { ctx.send_viewport_cmd_to(*v, ViewportCommand::Focus); }
    }
    ctx.set_cursor_icon(egui::CursorIcon::Default);
}

/// Where and how big a dialog window is: the size, and the top-left that centres it on the main window.
pub fn centred(main: Option<Rect>, size: egui::Vec2) -> egui::Pos2 {
    let c = main.map(|r| r.center()).unwrap_or(pos2(640.0, 425.0));
    pos2((c.x - size.x / 2.0).max(0.0), (c.y - size.y / 2.0).max(30.0))
}

struct Geo { w: f32, h: Option<f32>, resizable: bool, min: egui::Vec2, pad: (i8, i8, i8) }

/// Lay a fit-to-content dialog's body out in `ui` and say how tall it came out. The body goes in a child Ui of its own, `body_cap` tall:
///
/// * the Ui a `CentralPanel` hands out cannot be measured — the panel ends with `expand_to_include_rect(max_rect)`, so its `min_rect` is
///   the whole window however little is in it, and a dialog asked for its content height answered "as tall as I already am", which is
///   why every one of them used to keep the ~400px the first hidden frame gave it;
/// * the child gets `body_cap` of room whatever size the window happens to be, so the answer does not depend on the window it is
///   measured in. Without that a dialog could shrink but never grow back, and the first (hidden) frame's guess would stick.
///
/// The height comes back no greater than `body_cap`: past that the body scrolls inside the dialog instead of the window growing.
pub fn measure_body<R>(ui: &mut Ui, body_cap: f32, content: impl FnOnce(&mut Ui, f32) -> R) -> (R, f32) {
    let probe = Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), body_cap));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(probe).layout(Layout::top_down(Align::Min)));
    let out = content(&mut child, body_cap);
    let r = child.min_rect();
    ui.advance_cursor_after_rect(r);
    (out, r.height().min(body_cap))
}

/// Show `content` in a window of its own. `h` is `None` for a dialog that fits its content (laid out on a hidden first frame, and
/// measured by [`measure_body`] every frame after), else fixed. `content` gets the Ui inside the window's margin and the tallest the
/// window may be.
fn run_native<R>(ctx: &Context, id: &str, title: &str, g: Geo, open: &mut bool, content: impl FnOnce(&mut Ui, f32) -> R) -> Option<R> {
    let p = pal(ctx);
    let dark = ctx.style().visuals.dark_mode;
    let vid = ViewportId::from_hash_of(("clonebio-dialog", id));
    register(vid);
    let st_id = Id::new(("native-dlg", id));
    let st: Option<(egui::Vec2, egui::Pos2)> = ctx.data(|d| d.get_temp(st_id));
    let main = ctx.input(|i| i.viewport().outer_rect);
    let mon_h = ctx.input(|i| i.viewport().monitor_size).map(|m| m.y).unwrap_or(1000.0);
    let cap = (ctx.content_rect().height() * 0.9).min(mon_h * 0.9 - 60.0).max(240.0);
    let size = st.map(|s| s.0).unwrap_or(vec2(g.w, g.h.unwrap_or(cap.min(400.0))));
    let mut b = ViewportBuilder::default().with_title(title).with_inner_size(size).with_resizable(g.resizable)
        .with_minimize_button(false).with_maximize_button(false).with_visible(st.is_some());
    if g.resizable { b = b.with_min_inner_size(g.min); }
    if let Some((_, pos)) = st { b = b.with_position(pos); }
    #[cfg(not(target_os = "macos"))]
    { b = b.with_window_level(egui::WindowLevel::AlwaysOnTop); }
    let mut content = Some(content);
    let mut closing = false;
    let mut fit_h = None;
    let mut out = None;
    ctx.show_viewport_immediate(vid, b, |vctx, _| {
        if vctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) { closing = true; }
        let frame = Frame::NONE.fill(dialog_fill(p)).inner_margin(Margin { left: g.pad.0, right: g.pad.0, top: g.pad.1, bottom: g.pad.2 });
        egui::CentralPanel::default().frame(frame).show(vctx, |ui| {
            let Some(f) = content.take() else { return };
            let body_cap = cap - (g.pad.1 + g.pad.2) as f32;
            if g.h.is_some() { out = Some(f(ui, body_cap)); return }
            let (r, h) = measure_body(ui, body_cap, f);
            out = Some(r);
            fit_h = Some(h + (g.pad.1 + g.pad.2) as f32);
        });
        match st {
            None => {
                let h = g.h.unwrap_or_else(|| fit_h.unwrap_or(300.0).min(cap));
                let size = vec2(g.w, h);
                vctx.data_mut(|d| d.insert_temp(st_id, (size, centred(main, size))));
                vctx.request_repaint();
            }
            Some((sz, pos)) => {
                if g.h.is_none() && !g.resizable {
                    if let Some(h) = fit_h { let h = h.min(cap); if (h - sz.y).abs() > 0.5 { vctx.data_mut(|d| d.insert_temp(st_id, (vec2(sz.x, h), pos))); vctx.request_repaint(); } }
                }
                if !vctx.data(|d| d.get_temp::<bool>(st_id.with("front")).unwrap_or(false)) {
                    vctx.data_mut(|d| d.insert_temp(st_id.with("front"), true));
                    vctx.send_viewport_cmd(ViewportCommand::Focus);
                    #[cfg(target_os = "macos")]
                    crate::macmenu::attach_dialog(title);
                }
                // The title bar and the window's own chrome are drawn by the system, so they follow the window's appearance, not the
                // palette: tell it which the app is in, and again whenever the user switches theme while the dialog is open.
                #[cfg(target_os = "macos")]
                if vctx.data(|d| d.get_temp::<bool>(st_id.with("dark"))) != Some(dark) {
                    vctx.data_mut(|d| d.insert_temp(st_id.with("dark"), dark));
                    crate::macmenu::set_dialog_appearance(title, dark);
                }
                #[cfg(target_os = "macos")]
                if std::env::var_os("CLONEBIO_DIALOG_FACTS").is_some() {
                    if let Some(f) = crate::macmenu::dialog_facts(title) { eprintln!("dialog {id:?}: content {:.0}x{:.0}, window {:.0} tall, dark={} (app dark={dark}), window number {}", f.0, f.1, f.2, f.3, f.4); }
                }
                #[cfg(not(target_os = "macos"))]
                let _ = dark;
            }
        }
    });
    if closing {
        *open = false;
        ctx.data_mut(|d| { d.remove::<(egui::Vec2, egui::Pos2)>(st_id); d.remove::<bool>(st_id.with("front")); d.remove::<bool>(st_id.with("dark")); });
        ctx.request_repaint();
    }
    out
}

/// A title short enough for a window's title bar; a longer one (a question) stays as the heading inside and the bar says "CloneBio".
fn bar_title(t: &str) -> (&str, bool) { if t.chars().count() <= 40 { (t, false) } else { ("CloneBio", true) } }

impl<'a> Dialog<'a> {
    fn show_native<R>(self, ctx: &Context, open: &mut bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let (bar, heading) = bar_title(self.title);
        let p = pal(ctx);
        let g = Geo { w: self.width + 2.0 * self.pad.0 as f32, h: None, resizable: false, min: vec2(0.0, 0.0), pad: (self.pad.0, self.pad.1, self.pad.2) };
        let (id, title, tsize, tgap, w) = (self.id, self.title, self.title_size, self.title_gap, self.width);
        run_native(ctx, id, bar, g, open, |ui, cap| {
            ui.set_width(w);
            scroll_with(ui, ScrollArea::vertical().id_salt(("dlg-scroll", id)).max_height(cap).auto_shrink([false, true]), |ui| {
                if heading { ui.label(egui::RichText::new(title).font(theme::semibold(tsize)).color(p.ink)); ui.add_space(tgap); }
                add(ui)
            })
        })
    }
    fn split_native(self, ctx: &Context, open: &mut bool, body: impl FnOnce(&mut Ui), buttons: impl FnOnce(&mut Ui)) {
        let p = pal(ctx);
        let screen = ctx.content_rect();
        let w = self.width.min(720.0).min(screen.width() * 0.92);
        let h = self.height.min(screen.height() * 0.9);
        let row_h = 12.0 + 35.0 + 12.0;
        let g = Geo { w, h: Some(h - 16.0 - 20.0 - 12.0), resizable: true, min: vec2(480.0, 320.0), pad: (0, 0, 0) };
        run_native(ctx, self.id, self.title, g, open, |ui, _| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (w, h) = (ui.available_width(), ui.available_height());
            let (br, _) = ui.allocate_exact_size(vec2(w, (h - row_h).max(40.0)), Sense::hover());
            let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br).layout(Layout::top_down(Align::Min)));
            bui.set_clip_rect(br);
            body(&mut bui);
            ui.painter().rect_filled(Rect::from_min_size(pos2(br.min.x, br.max.y - 1.0), vec2(w, 1.0)), 0.0, p.line);
            ui.allocate_ui_with_layout(vec2(w, row_h), Layout::right_to_left(Align::Center), |ui| { ui.add_space(26.0); ui.spacing_mut().item_spacing.x = 8.0; buttons(ui); });
        });
    }
}


/// The close (x) button every dialog carries in its title bar. Esc and a click outside also close, through the modal.
fn close_x(ui: &mut Ui, rect: Rect) -> bool {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| super::icon_button(ui, crate::icons::Icon::Close, "Close")).inner.clicked()
}

/// `.st-layout`: a 200px navigation column (`--bg`, right border, padding 12px 10px) beside a scrolling page (padding 18px 28px 28px).
/// Fill the area the dialog body gives you.
pub fn split_layout(ui: &mut Ui, id: &str, nav: impl FnOnce(&mut Ui), page: impl FnOnce(&mut Ui)) {
    let p = pal(ui.ctx());
    let r = ui.max_rect();
    let nav_r = Rect::from_min_max(r.min + vec2(0.0, 1.0), pos2(r.min.x + 200.0, r.max.y - 1.0));
    ui.painter().rect_filled(nav_r, 0.0, nav_fill(p));
    ui.painter().rect_filled(Rect::from_min_size(pos2(nav_r.max.x - 1.0, nav_r.min.y), vec2(1.0, nav_r.height())), 0.0, p.line);
    let mut n = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(nav_r.min + vec2(10.0, 12.0), pos2(nav_r.max.x - 11.0 - 10.0, nav_r.max.y))).layout(Layout::top_down(Align::Min)));
    n.set_clip_rect(nav_r);
    n.spacing_mut().item_spacing = vec2(0.0, 2.0);
    scroll_area(&mut n, (id, "nav"), true, false, nav);
    let page_r = Rect::from_min_max(pos2(nav_r.max.x + 28.0, nav_r.min.y + 18.0), pos2(r.max.x - 28.0, nav_r.max.y));
    let mut pg = ui.new_child(egui::UiBuilder::new().max_rect(page_r).layout(Layout::top_down(Align::Min)));
    pg.set_clip_rect(Rect::from_min_max(pos2(nav_r.max.x, nav_r.min.y), pos2(r.max.x, nav_r.max.y)));
    scroll_area(&mut pg, (id, "page"), true, false, |ui| { page(ui); ui.add_space(28.0); });
}

/// `.st-nav button`: a left-aligned text button, 8px 12px padding, radius 8, muted until hovered or active (accent wash, 600).
pub fn nav_button(ui: &mut Ui, label: &str, active: bool, size: f32) -> Response {
    let p = pal(ui.ctx());
    let w = ui.available_width();
    let lh = size * 1.5;
    let measure = super::wrapped(ui.painter(), label, theme::font(size), p.ink, w - 24.0, lh);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, measure.size().y + 16.0), Sense::click());
    let hover = resp.hovered();
    let (bg, fg, font) = if active { (p.accent_a(30.0), p.ink, theme::semibold(size)) } else if hover { (p.accent_a(14.0), p.ink, theme::font(size)) } else { (Color32::TRANSPARENT, p.muted, theme::font(size)) };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    let g = super::wrapped(ui.painter(), label, font, fg, w - 24.0, lh);
    ui.painter().galley(pos2(rect.min.x + 12.0, rect.min.y + 8.0 + (lh - size) / 2.0 + 0.5), g, Color32::PLACEHOLDER);
    resp
}

fn modal_should_close<T>(m: &egui::ModalResponse<T>) -> bool { m.should_close() }
/// `.row`: right-aligned button row with 8px gaps, 12px above. Add buttons in reading order (Cancel, then Apply).
pub fn dialog_buttons(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(12.0);
    // one button row tall (not the rest of the dialog: a right-to-left layout otherwise takes all the height left, and the dialog grows to 90vh)
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, 13.0 * 1.5 + 12.0 + 2.0), Layout::right_to_left(Align::Center), |ui| { ui.spacing_mut().item_spacing.x = 8.0; add(ui) });
}
/// Convenience: a dialog with a body and one primary button; returns true when it was pressed (or the dialog closed).
pub fn simple_dialog(ctx: &Context, open: &mut bool, id: &str, title: &str, button: &str, body: impl FnOnce(&mut Ui)) -> bool {
    let mut done = false;
    Dialog::new(id, title).show(ctx, open, |ui| { body(ui); dialog_buttons(ui, |ui| { if Btn::new(button).primary().show(ui).clicked() { done = true; } }); });
    if done { *open = false; }
    done
}

// ---------------------------------------------------------------- toasts

/// Transient notices (`#gi-toast` in gel-image.css): a rounded card with an accent dot, bottom centre, fades after a few seconds.
/// `AppCtx::toast("Saved")` pushes one; the shell calls [`Toasts::show`] once per frame.
#[derive(Default)]
pub struct Toasts { items: Vec<(String, f64)> }
impl Toasts {
    pub fn push(&mut self, msg: impl Into<String>) { self.items.push((msg.into(), f64::NAN)); }
    /// What is on show now (for tests).
    pub fn texts(&self) -> Vec<&str> { self.items.iter().map(|t| t.0.as_str()).collect() }
    pub fn show(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        for t in &mut self.items { if t.1.is_nan() { t.1 = now; } }
        self.items.retain(|t| now - t.1 < 3.5);
        if self.items.is_empty() { return; }
        let p = pal(ctx);
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        for (n, (msg, born)) in self.items.iter().enumerate() {
            let age = (now - born) as f32;
            let a = ((3.5 - age) / 0.4).clamp(0.0, 1.0).min((age / 0.18).clamp(0.0, 1.0));
            Area::new(Id::new(("toast", n))).order(Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -46.0 - 44.0 * n as f32)).interactable(false).show(ctx, |ui| {
                ui.multiply_opacity(a);
                Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(10)).inner_margin(Margin { left: 11, right: 14, top: 8, bottom: 8 }).shadow(theme::shadow_toast()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 9.0;
                        let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.0, p.accent);
                        ui.label(egui::RichText::new(msg).font(theme::font(12.5)).color(p.ink));
                    });
                });
            });
        }
    }
}

// ---------------------------------------------------------------- tables

/// Column widths for [`table_header`] / [`table_row`]: a width in px, or `0.0` for "take the rest" (only one such column).
pub fn table_header(ui: &mut Ui, widths: &[f32], labels: &[&str]) {
    let p = pal(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0 * 1.5 + 12.0 + 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.panel);
    ui.painter().line_segment([pos2(rect.min.x, rect.max.y - 0.5), pos2(rect.max.x, rect.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
    let xs = col_x(rect.min.x, rect.width(), widths);
    for (i, l) in labels.iter().enumerate() {
        let g = ellipsis(ui.painter(), l, theme::semibold(13.0), p.muted, xs[i + 1] - xs[i] - 20.0);
        put(ui.painter(), xs[i] + 10.0, rect.center().y - 0.5, g);
    }
}
fn col_x(x0: f32, total: f32, widths: &[f32]) -> Vec<f32> {
    let fixed: f32 = widths.iter().sum();
    let flex = widths.iter().filter(|w| **w == 0.0).count().max(1) as f32;
    let mut xs = vec![x0];
    for w in widths { let w = if *w == 0.0 { ((total - fixed) / flex).max(40.0) } else { *w }; xs.push(xs.last().unwrap() + w); }
    xs
}
/// One body row of text cells (`td`: padding 5px 10px, bottom line). `selected` uses `--row-on`, hover `--row`.
pub fn table_row(ui: &mut Ui, widths: &[f32], selected: bool, cells: &[&str]) -> Response {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0 * 1.5 + 10.0 + 1.0), Sense::click());
    let bg = if selected { Some(p.row_on) } else if resp.hovered() { Some(p.row) } else { None };
    if let Some(bg) = bg { ui.painter().rect_filled(rect, 0.0, bg); }
    ui.painter().line_segment([pos2(rect.min.x, rect.max.y - 0.5), pos2(rect.max.x, rect.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
    let xs = col_x(rect.min.x, rect.width(), widths);
    for (i, c) in cells.iter().enumerate() {
        let g = ellipsis(ui.painter(), c, theme::font(13.0), p.ink, xs[i + 1] - xs[i] - 20.0);
        put(ui.painter(), xs[i] + 10.0, rect.center().y - 0.5, g);
    }
    resp
}

// ---------------------------------------------------------------- scrolling

/// A scroll area with the app's thin rounded bars: a solid 10px gutter that is reserved beside the content (so the bar never covers
/// text, rows or table cells) holding a 5px thumb, `ink` at 22% resting, 42% hover, no track. Use instead of a bare `egui::ScrollArea`.
pub fn scroll_area<R>(ui: &mut Ui, id: impl std::hash::Hash, vertical: bool, horizontal: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let area = match (vertical, horizontal) { (true, true) => ScrollArea::both(), (true, false) => ScrollArea::vertical(), (false, true) => ScrollArea::horizontal(), _ => ScrollArea::neither() };
    scroll_with(ui, area.id_salt(id).auto_shrink([false, false]), add)
}

/// [`scroll_area`] for a pre-configured `ScrollArea` (max height, auto shrink, stick to bottom...): same thumb colours and reserved gutter.
pub fn scroll_with<R>(ui: &mut Ui, area: ScrollArea, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    let saved = ui.style().clone();
    ui.scope(|ui| {
        let v = &mut ui.style_mut().visuals.widgets;
        v.inactive.bg_fill = theme::scroll_thumb(p, false); v.hovered.bg_fill = theme::scroll_thumb(p, true); v.active.bg_fill = theme::scroll_thumb(p, true);
        for w in [&mut v.inactive, &mut v.hovered, &mut v.active] { w.corner_radius = CornerRadius::same(8); }
        area.show(ui, |ui| { ui.set_style(saved); add(ui) }).inner
    }).inner
}

/// Paint helper for a stroked rounded rect that the CSS draws with `border` (egui draws strokes centred by default).
pub fn bordered(ui: &Ui, rect: egui::Rect, radius: u8, fill: Color32, border: Color32) { ui.painter().rect(rect, CornerRadius::same(radius), fill, Stroke::new(1.0_f32, border), StrokeKind::Inside); }

/// The surface every dialog window is drawn on: the app's own surface colour (pure white in light, `--panel` in dark), not the
/// cream `--panel` the cards use, so Settings and the small dialogs match each other and the page behind.
pub fn dialog_fill(p: &Palette) -> Color32 { if p.dark { p.panel } else { p.bg } }
/// The Settings navigation column: a hair off the page so the two read as two areas (light), or the app background (dark).
pub fn nav_fill(p: &Palette) -> Color32 { if p.dark { p.bg } else { Color32::from_rgb(0xf6, 0xf6, 0xf4) } }

#[cfg(test)]
mod native_tests {
    use super::*;
    #[test]
    fn centres_on_the_main_window_and_stays_below_the_top() {
        let main = Rect::from_min_size(pos2(100.0, 100.0), vec2(1000.0, 800.0));
        assert_eq!(centred(Some(main), vec2(400.0, 300.0)), pos2(400.0, 350.0));
        assert_eq!(centred(Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0))), vec2(400.0, 300.0)).y, 30.0);
    }
    #[test]
    fn registry_tracks_open_dialogs_across_frames() {
        let v = ViewportId::from_hash_of("t-reg");
        begin_frame(); begin_frame();
        register(v);
        assert!(open_dialogs().contains(&v));
        begin_frame(); assert!(open_dialogs().contains(&v), "still blocked for the frame after");
        begin_frame(); assert!(!open_dialogs().contains(&v));
    }
    #[test]
    fn long_titles_stay_in_the_window() {
        assert_eq!(bar_title("Settings"), ("Settings", false));
        assert_eq!(bar_title("Marker sizes from the top band down (comma separated):"), ("CloneBio", true));
    }
}
