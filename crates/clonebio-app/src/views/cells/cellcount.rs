//! The Cell Counter view: `main:app/js/views/cellcount-tab.js` with `main:app/css/cellcount.css`. State and logic are in [`super::model`];
//! this file draws them and turns clicks into calls on the model.
//!
//! App glue: the Open dialog, saving the marked picture and the table go through `Counter::outbox` (see glue/mod.rs); the settings are kept in `settings["cellcount"]` of the library store.
use super::model::*;
use crate::{
    icons::{self, Icon},
    state::AppCtx,
    theme::{self, mix, pal, Palette},
    view::View,
    widgets::{self, Btn, TextInput},
};
use clonebio_core::{cellstats, formats::Doc};
use eframe::egui::{
    self, pos2, text::{LayoutJob, TextFormat}, vec2, Align, Color32, CornerRadius, Layout, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, UiBuilder,
};

pub fn make(_doc: Option<Doc>) -> Box<dyn View> { Box::new(CellCounterView::new()) }

pub struct CellCounterView {
    pub m: Counter,
    tex: Option<(TextureHandle, u64, bool)>,
    open_more: bool, open_conc: bool, open_plan: bool, open_extra: bool, open_cite: bool,
    stage: Rect,
    wired: bool,
    kept: String,
}

const SIDE_W: f32 = 340.0;
const YELLOW: Color32 = Color32::from_rgb(0xff, 0xd3, 0x4d);

impl CellCounterView {
    pub fn new() -> Self { CellCounterView { m: Counter::new(), tex: None, open_more: false, open_conc: true, open_plan: false, open_extra: false, open_cite: false, stage: Rect::NOTHING, wired: false, kept: String::new() } }
    /// What the app should do for the view (open dialog, saves). Drained by the app glue.
    pub fn take_outgoing(&mut self) -> Vec<Outgoing> { std::mem::take(&mut self.m.outbox) }
}

impl Default for CellCounterView {
    fn default() -> Self {
        Self::new()
    }
}

impl View for CellCounterView {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
    fn title(&self) -> String { "Cell Counter".into() }
    fn meta(&self) -> String { "counter".into() }
    fn icon(&self) -> Icon { Icon::Cells }
    fn ui(&mut self, ui: &mut Ui, app: &mut AppCtx) {
        if !self.wired {
            self.m.set_repaint(ui.ctx()); self.wired = true;
            let saved = app.glue.settings["cellcount"].clone();
            if saved.is_object() && self.m.files.is_empty() { self.m.load_saved(&saved); }
            self.kept = self.m.to_saved().to_string();
        }
        // the settings are kept between runs in the library store (the glue writes `settings["cellcount"]` to disk)
        { let now = self.m.to_saved(); let t = now.to_string(); if t != self.kept { self.kept = t; app.glue.settings["cellcount"] = now; } }
        self.m.poll();
        let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() { self.m.load_paths(dropped); }
        if self.m.working() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(30)); }
        // Ctrl/Cmd+Z takes back the last click, unless a box is being typed in
        if !ui.ctx().wants_keyboard_input() && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) { self.m.undo_edit(); }
        let p = pal(ui.ctx());
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.bg);
        let side = Rect::from_min_max(full.min, pos2(full.min.x + SIDE_W, full.max.y));
        let main = Rect::from_min_max(pos2(side.max.x, full.min.y), full.max);
        self.side(ui, side, p);
        self.main(ui, main, p, app);
    }
}

// ================================================================ small pieces

/// Button of a given height (`height: 30px; padding: 0 10px`).
fn cbtn(ui: &mut Ui, text: &str, h: f32, font: f32, padx: f32, primary: bool, enabled: bool, min_w: f32) -> Response {
    let mut b = Btn::new(text).size(font, padx, ((h - 2.0 - font * 1.5) / 2.0).max(0.0)).enabled(enabled).min_width(min_w);
    if primary { b = b.primary(); }
    b.show(ui)
}

fn wrapped_text(ui: &mut Ui, segs: &[(String, bool)], font: f32, bold_font: f32, color: Color32, bold_color: Color32, lh: f32, width: f32) {
    let mut job = LayoutJob::default();
    for (t, b) in segs {
        job.append(t, 0.0, TextFormat { font_id: if *b { theme::bold(bold_font) } else { theme::font(font) }, color: if *b { bold_color } else { color }, line_height: Some(lh.max(if *b { bold_font * 1.2 } else { 0.0 })), ..Default::default() });
    }
    job.wrap.max_width = width;
    let g = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(vec2(width, g.size().y), Sense::hover());
    ui.painter().galley(rect.min, g, Color32::PLACEHOLDER);
}

/// `.cc-hint`: 12px muted.
fn hint(ui: &mut Ui, text: &str) { let w = ui.available_width(); wrapped_text(ui, &[(text.to_string(), false)], 12.0, 12.0, pal(ui.ctx()).muted, pal(ui.ctx()).ink, 18.0, w); }

/// Lines of the side panel; `big` is the font of ordinary lines (the concentration block is 14px with 18px bold numbers).
fn lines(ui: &mut Ui, ls: &[Line], size: f32, bold_size: f32, lh: f32, gap: f32) {
    let p = pal(ui.ctx());
    let w = ui.available_width();
    for (k, l) in ls.iter().enumerate() {
        if k > 0 { ui.add_space(gap); }
        if l.hint {
            let mut job = LayoutJob::default();
            job.append(&l.text(), 0.0, TextFormat { font_id: if l.semibold { theme::semibold(12.0) } else { theme::font(12.0) }, color: p.muted, line_height: Some(18.0), ..Default::default() });
            job.wrap.max_width = w;
            let g = ui.painter().layout_job(job);
            let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
            ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
        } else { wrapped_text(ui, &l.segs, size, bold_size, p.ink, p.ink, lh, w); }
    }
}

/// `h3` of a section: 13px bold, with optional right-hand content.
fn h3(ui: &mut Ui, text: &str) {
    let p = pal(ui.ctx());
    let g = ui.painter().layout_no_wrap(text.to_string(), theme::bold(13.0), p.ink);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
}

/// `label.cc-field` caption: 12px muted.
fn caption(ui: &mut Ui, text: &str) {
    let p = pal(ui.ctx());
    let g = ui.painter().layout(text.to_string(), theme::font(12.0), p.muted, ui.available_width());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y.max(18.0)), Sense::hover());
    ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
}
fn small(ui: &mut Ui, text: &str) {
    let p = pal(ui.ctx());
    let g = ui.painter().layout(text.to_string(), theme::font(11.0), p.muted, ui.available_width());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y.max(16.5)), Sense::hover());
    ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
}

/// A range input (`accent-color: var(--accent)`): grey 4 px track, 16 px accent thumb (Chrome does not fill the track). Returns true when it moved.
fn slider(ui: &mut Ui, id: impl std::hash::Hash, v: &mut f64, min: f64, max: f64, step: f64) -> bool {
    let p = pal(ui.ctx());
    let w = ui.available_width();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, 16.0), Sense::click_and_drag());
    let _ = id;
    let (x0, x1) = (rect.min.x + 8.0, rect.max.x - 8.0);
    let mut changed = false;
    if resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0) as f64;
            let raw = min + t * (max - min);
            let nv = ((raw - min) / step).round() * step + min;
            let nv = (nv * 1e6).round() / 1e6;
            let nv = nv.clamp(min, max);
            if nv != *v { *v = nv; changed = true; resp.mark_changed(); }
        }
    }
    let t = ((*v - min) / (max - min)).clamp(0.0, 1.0) as f32;
    let cy = rect.center().y; let tx = x0 + t * (x1 - x0);
    // measured on the Electron capture: Chrome draws the whole 4 px track in one grey (about ink at 42%, no fill) and a 16 px accent thumb
    ui.painter().rect_filled(Rect::from_min_max(pos2(rect.min.x, cy - 2.0), pos2(rect.max.x, cy + 2.0)), CornerRadius::same(2), p.ink_a(42.0));
    ui.painter().circle_filled(pos2(tx, cy), 8.0, p.accent);
    changed
}

/// `<span>label <b>value</b></span>` above a slider, then the slider, then an optional `small` note.
fn slider_field(ui: &mut Ui, label: &str, value: &str, v: &mut f64, min: f64, max: f64, step: f64, note: Option<&str>, tip: Option<&str>) -> bool {
    let p = pal(ui.ctx());
    ui.spacing_mut().item_spacing.y = 4.0;
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 18.0), Sense::hover());
    let g = ui.painter().layout_no_wrap(label.to_string(), theme::font(12.0), p.muted);
    ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    let g = ui.painter().layout_no_wrap(value.to_string(), theme::semibold(12.0), p.ink);
    ui.painter().galley(pos2(r.max.x - g.size().x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    if let Some(t) = tip { resp.on_hover_text(t); }
    let c = slider(ui, label, v, min, max, step);
    if let Some(n) = note { small(ui, n); }
    c
}

fn number_field(ui: &mut Ui, label: &str, buf: &mut String, hint_text: &str, tip: Option<&str>) -> bool {
    ui.spacing_mut().item_spacing.y = 4.0;
    caption(ui, label);
    let w = ui.available_width();
    let r = TextInput::new(buf).hint(hint_text).width(w).show(ui);
    if let Some(t) = tip { r.clone().on_hover_text(t); }
    r.changed()
}

/// A `.cc-sec`-like block: padding 12px 14px and a line under it.
fn section<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    let out = ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
        egui::Frame::NONE.inner_margin(egui::Margin { left: 14, right: 14, top: 12, bottom: 12 }).show(ui, |ui| { ui.set_width(ui.available_width() - 11.0); add(ui) }).inner
    }).inner;
    let y = ui.cursor().min.y;
    let x0 = ui.max_rect().min.x;
    ui.painter().line_segment([pos2(x0, y - 0.5), pos2(ui.max_rect().max.x, y - 0.5)], Stroke::new(1.0_f32, p.line));
    out
}

/// `<details><summary>`: a triangle and a caption that open and close the body.
fn details(ui: &mut Ui, open: &mut bool, label: &str, bold: bool, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui.ctx());
    let (font, col) = if bold { (theme::semibold(13.0), p.ink) } else { (theme::font(13.0), p.muted) };
    let g = ui.painter().layout_no_wrap(label.to_string(), font, col);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
    if resp.clicked() { *open = !*open; }
    let c = pos2(r.min.x + 5.0, r.center().y);
    let tri = if *open { vec![c + vec2(-4.0, -2.5), c + vec2(4.0, -2.5), c + vec2(0.0, 3.5)] } else { vec![c + vec2(-2.5, -4.0), c + vec2(-2.5, 4.0), c + vec2(3.5, 0.0)] };
    ui.painter().add(Shape::convex_polygon(tri, col, Stroke::NONE));
    ui.painter().galley(pos2(r.min.x + 16.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    if *open { ui.add_space(0.0); add(ui); }
}

fn two_cols(ui: &mut Ui, a: impl FnOnce(&mut Ui), b: impl FnOnce(&mut Ui)) {
    let w = (ui.available_width() - 10.0) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
        ui.vertical(|ui| { ui.set_width(w); a(ui); });
        ui.vertical(|ui| { ui.set_width(w); b(ui); });
    });
}

fn table(ui: &mut Ui, t: &Table, right_last: bool) {
    let p = pal(ui.ctx());
    let w = ui.available_width();
    let n = t.head.len();
    let first = if n == 2 { (w - 90.0).max(60.0) } else { w / n as f32 };
    let widths: Vec<f32> = if n == 2 { vec![first, w - first] } else { vec![w / n as f32; n] };
    let (hr, _) = ui.allocate_exact_size(vec2(w, 12.0 * 1.5 + 12.0 + 1.0), Sense::hover());
    ui.painter().rect_filled(hr, 0.0, p.panel);
    ui.painter().line_segment([pos2(hr.min.x, hr.max.y - 0.5), pos2(hr.max.x, hr.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
    let mut x = hr.min.x;
    for (i, h) in t.head.iter().enumerate() {
        let g = ui.painter().layout_no_wrap(h.clone(), theme::semibold(12.0), p.muted);
        let tx = if right_last && i == n - 1 && false { x + widths[i] - 10.0 - g.size().x } else { x + 10.0 };
        ui.painter().galley(pos2(tx, hr.center().y - g.size().y / 2.0 - 0.5), g, Color32::PLACEHOLDER);
        x += widths[i];
    }
    for (ri, row) in t.rows.iter().enumerate() {
        let on = t.on_row == Some(ri);
        let (rr, resp) = ui.allocate_exact_size(vec2(w, 12.0 * 1.5 + 10.0 + 1.0), Sense::hover());
        if resp.hovered() { ui.painter().rect_filled(rr, 0.0, p.row); }
        ui.painter().line_segment([pos2(rr.min.x, rr.max.y - 0.5), pos2(rr.max.x, rr.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
        let mut x = rr.min.x;
        for (i, c) in row.iter().enumerate() {
            let font = if on { theme::semibold(12.0) } else { theme::font(12.0) };
            let g = widgets::ellipsis(ui.painter(), c, font, p.ink, widths[i] - 20.0);
            let tx = if right_last && i == n - 1 { x + widths[i] - 10.0 - g.size().x } else { x + 10.0 };
            ui.painter().galley(pos2(tx, rr.center().y - g.size().y / 2.0 - 0.5), g, Color32::PLACEHOLDER);
            x += widths[i];
        }
    }
}

fn combo(ui: &mut Ui, id: &str, sel: &mut usize, opts: &[&str]) -> bool {
    let w = ui.available_width();
    widgets::dropdown_w(ui, id, sel, opts, Some(w))
}

// ================================================================ the side panel

impl CellCounterView {
    fn side(&mut self, ui: &mut Ui, rect: Rect, p: &'static Palette) {
        ui.painter().rect_filled(rect, 0.0, p.panel);
        ui.painter().line_segment([pos2(rect.max.x - 0.5, rect.min.y), pos2(rect.max.x - 0.5, rect.max.y)], Stroke::new(1.0_f32, p.line));
        let inner = Rect::from_min_max(rect.min, pos2(rect.max.x - 1.0, rect.max.y));
        let mut child = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        let ui = &mut child;
        widgets::scroll_area(ui, "cc-side", true, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            self.sec_count(ui, p);
            self.sec_summary(ui);
            self.sec_preset(ui);
            self.sec_levels(ui, p);
            self.sec_detect(ui);
            self.sec_conc(ui);
            self.sec_plan(ui);
        });
    }

    fn sec_count(&mut self, ui: &mut Ui, p: &'static Palette) {
        let m = &mut self.m;
        section(ui, |ui| {
            h3(ui, "Count");
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
            let col = if m.big_old { p.ink.gamma_multiply(0.45) } else { p.ink };
            let g = ui.painter().layout_no_wrap(m.big.clone(), theme::bold(44.0), col);
            let gp = pos2(r.min.x, r.center().y - g.size().y / 2.0);
            if m.big_old { let y = gp.y + g.size().y / 2.0; ui.painter().line_segment([pos2(gp.x, y), pos2(gp.x + g.size().x, y)], Stroke::new(2.0_f32, col)); }
            ui.painter().galley(gp, g, Color32::PLACEHOLDER);
            let sub = m.sub.clone();
            let w = ui.available_width();
            let g = ui.painter().layout(sub, theme::font(13.0), p.muted, w);
            let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y.max(18.0)), Sense::hover());
            ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
            let off = m.busy || m.batch_running;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let label = if m.busy { "Counting…" } else { "Count" };
                if cbtn(ui, label, 32.0, 14.0, 12.0, true, m.pic.is_some() && !off, 96.0).on_hover_text("Count the cells in this picture with the settings below").clicked() { m.run(); }
                if m.files.len() >= 2 && cbtn(ui, "Count all", 32.0, 14.0, 12.0, false, !off && !m.files.is_empty(), 0.0).on_hover_text("Count every picture, one after another").clicked() { m.count_all(); }
            });
            if !m.conc_lines.is_empty() { lines(ui, &m.conc_lines.clone(), 14.0, 18.0, 22.4, 2.0); }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let roi = m.cur.is_some_and(|i| m.files[i].roi.is_some());
                let label = if m.area_mode { "Drag on the picture…" } else if roi { "Redraw counting area" } else { "Draw counting area" };
                if cbtn(ui, label, 35.0, 14.0, 12.0, false, true, 0.0).clicked() { m.toggle_area(); }
                if roi && cbtn(ui, "Use the whole picture", 35.0, 14.0, 12.0, false, true, 0.0).clicked() { m.clear_area(); }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let f = m.cur.map(|i| &m.files[i]);
                let can_undo = f.is_some_and(|f| !f.edits.undo.is_empty());
                let can_reset = f.is_some_and(|f| f.edits.any());
                if cbtn(ui, "Undo edit", 35.0, 14.0, 12.0, false, can_undo, 0.0).clicked() { m.undo_edit(); }
                if cbtn(ui, "Reset edits", 35.0, 14.0, 12.0, false, can_reset, 0.0).clicked() { m.reset_edits(); }
            });
        });
    }

    fn sec_summary(&mut self, ui: &mut Ui) {
        let m = &mut self.m;
        let Some(s) = m.summary.clone() else { return };
        section(ui, |ui| {
            h3(ui, "Several pictures");
            table(ui, &s.table, true);
            ui.add_space(0.0);
            for l in &s.lines {
                if l.hint { hint(ui, &l.text()); } else { lines(ui, std::slice::from_ref(l), 14.0, 16.0, 21.0, 0.0); }
                ui.add_space(8.0);
            }
            caption(ui, "Cells per mL is worked out from");
            let mut i = if m.basis_mean { 0 } else { 1 };
            if combo(ui, "cc-basis", &mut i, &["The mean of the counted pictures", "This picture only"]) { m.basis_mean = i == 0; m.show_count(); }
        });
    }

    fn sec_preset(&mut self, ui: &mut Ui) {
        let m = &mut self.m;
        section(ui, |ui| {
            h3(ui, "What are you counting?");
            let labels: Vec<&str> = PRESETS.iter().map(|p| p.label).collect();
            let mut i = PRESETS.iter().position(|p| p.id == m.st.preset).unwrap_or(0);
            if combo(ui, "cc-preset", &mut i, &labels) { m.apply_preset(PRESETS[i].id, false); m.settings_changed(); m.show_count(); }
            let pr = m.preset();
            if pr.family == Some("fluor") {
                caption(ui, "Colour channel");
                let names: Vec<&str> = CHANNELS.iter().map(|c| c.1).collect();
                let mut c = CHANNELS.iter().position(|c| c.0 == m.st.channel).unwrap_or(0);
                if combo(ui, "cc-chan", &mut c, &names) { m.st.channel = CHANNELS[c].0.to_string(); m.settings_changed(); }
            }
            hint(ui, pr.hint);
            if m.files.len() >= 2 {
                let mut own = m.cur.is_some_and(|i| m.files[i].own.is_some());
                if widgets::checkbox(ui, &mut own, "These settings for this picture only").on_hover_text("Otherwise this picture follows the settings shared by all pictures").changed() { m.set_own(own); }
            }
        });
    }

    fn sec_levels(&mut self, ui: &mut Ui, p: &'static Palette) {
        let m = &mut self.m;
        section(ui, |ui| {
            let w = ui.available_width();
            let (r, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
            let g = ui.painter().layout_no_wrap("Brightness".into(), theme::bold(13.0), p.ink);
            ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
            let mut c = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::right_to_left(Align::Center)));
            c.spacing_mut().item_spacing.x = 4.0;
            if cbtn(&mut c, "Reset", 24.0, 12.0, 8.0, false, !m.lv.identity(), 0.0).clicked() { m.reset_levels(); }
            if cbtn(&mut c, "Auto", 24.0, 12.0, 8.0, false, true, 0.0).on_hover_text("Stretch the picture from its darkest to its brightest parts").clicked() { m.auto_levels(); }
            // the histogram (300 x 48 canvas stretched to the panel width)
            let (hr, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
            widgets::bordered(ui, hr, 6, p.bg, p.line);
            if let Some(pic) = &m.pic {
                let top = pic.hist.iter().map(|n| (*n as f32).sqrt()).fold(1.0f32, f32::max);
                let bw = (hr.width() - 2.0) / 64.0;
                for (i, n) in pic.hist.iter().enumerate() {
                    let bh = (*n as f32).sqrt() / top * (hr.height() - 2.0 - 2.0);
                    ui.painter().rect_filled(Rect::from_min_max(pos2(hr.min.x + 1.0 + i as f32 * bw, hr.max.y - 1.0 - bh), pos2(hr.min.x + 1.0 + (i as f32 + 1.0) * bw + 0.5, hr.max.y - 1.0)), 0.0, p.muted.gamma_multiply(0.55));
                }
            }
            for v in [m.lv.black, m.lv.white] { let x = hr.min.x + 1.0 + (v as f32 / 255.0) * (hr.width() - 3.0) + 0.5; ui.painter().line_segment([pos2(x, hr.min.y + 1.0), pos2(x, hr.max.y - 1.0)], Stroke::new(1.5_f32, p.accent)); }
            let (b, wh, g) = (m.lv.black, m.lv.white, m.lv.gamma);
            let mut v = b; if slider_field(ui, "Black point", &numfmt_s(b), &mut v, 0.0, 254.0, 1.0, None, None) { m.set_level("black", v); }
            let mut v = wh; if slider_field(ui, "White point", &numfmt_s(wh), &mut v, 1.0, 255.0, 1.0, None, None) { m.set_level("white", v); }
            let mut v = g; if slider_field(ui, "Gamma", &clonebio_core::numfmt::to_fixed(g, 2), &mut v, 0.2, 3.0, 0.05, Some("below 1 darkens the middle tones, above 1 lightens them; the count follows what you see"), None) { m.set_level("gamma", v); }
        });
    }

    fn sec_detect(&mut self, ui: &mut Ui) {
        let m = &mut self.m;
        section(ui, |ui| {
            h3(ui, "Detection");
            let round = m.preset().mode == Some("round");
            let green = m.preset().mode == Some("green");
            let mut ch = false;
            let t = m.value_text("sens"); ch |= slider_field(ui, "Sensitivity", &t, &mut m.st.sens, -50.0, 50.0, 1.0, Some("fewer \u{2190} \u{2192} more cells"), None);
            if round { let t = m.value_text("size"); ch |= slider_field(ui, "Cell size", &t, &mut m.st.size, 0.0, 300.0, 2.0, Some("0 = work it out"), Some("The usual width of a cell in this picture; 0 works it out from the picture itself")); }
            let t = m.value_text("minD"); ch |= slider_field(ui, "Smallest cell", &t, &mut m.st.min_d, 2.0, 80.0, 1.0, None, None);
            let mut open = self.open_more;
            details(ui, &mut open, "More settings", false, |ui| {
                ui.add_space(8.0);
                let t = m.value_text("maxD"); ch |= slider_field(ui, "Largest cell", &t, &mut m.st.max_d, 0.0, 200.0, 1.0, None, None);
                if !round {
                    ui.add_space(8.0);
                    let t = m.value_text("bg"); ch |= slider_field(ui, "Background", &t, &mut m.st.bg, 0.0, 200.0, 5.0, None, Some("How large a patch of light is taken away"));
                    ui.add_space(8.0);
                    let t = m.value_text("smooth"); ch |= slider_field(ui, "Smoothing", &t, &mut m.st.smooth, 0.0, 4.0, 1.0, None, None);
                }
                if green { ui.add_space(8.0); if widgets::checkbox(ui, &mut m.st.pale, "Also look for pale cells").on_hover_text("After counting by colour, also count round, cell-sized, faint dark outlines that have lost their colour (out of focus, or in a tinted part of the field)").changed() { ch = true; } }
                if !round { ui.add_space(8.0); let t = m.value_text("split"); ch |= slider_field(ui, "Split touching cells", &t, &mut m.st.split, 0.0, 40.0, 1.0, None, Some("The least distance between the centres of two touching cells; 0 leaves them joined")); }
                ui.add_space(8.0);
                caption(ui, "Broken or odd-shaped cells");
                let names: Vec<&str> = SHAPES.iter().map(|s| s.1).collect();
                let mut i = SHAPES.iter().position(|s| s.0 == m.st.shape).unwrap_or(0);
                if combo(ui, "cc-shape", &mut i, &names) { m.st.shape = SHAPES[i].0.to_string(); ch = true; }
            });
            self.open_more = open;
            if ch { m.settings_changed(); }
        });
    }

    fn sec_conc(&mut self, ui: &mut Ui) {
        let m = &mut self.m;
        section(ui, |ui| {
            let mut open = self.open_conc;
            details(ui, &mut open, "Concentration", true, |ui| {
                ui.add_space(8.0);
                caption(ui, "Counting chamber");
                let chambers = cellstats::chambers();
                let labels: Vec<&str> = chambers.iter().map(|c| c.label).collect();
                let mut i = chambers.iter().position(|c| c.id == m.conc.chamber).unwrap_or(0);
                if combo(ui, "cc-chamber", &mut i, &labels) { m.set_chamber(chambers[i].id); }
                ui.add_space(8.0);
                let ch = std::cell::Cell::new(false);
                two_cols(ui, |ui| { if number_field(ui, "Squares counted", &mut m.conc.squares, "", None) { ch.set(true); } }, |ui| { if number_field(ui, "Dilution factor", &mut m.conc.dilution, "required", Some("1 if the sample was not diluted; 2 if the cells were mixed 1:1 with trypan blue. Required: it is never assumed.")) { ch.set(true); } });
                two_cols(ui, |ui| { if number_field(ui, "Suspension (mL)", &mut m.conc.susp, "optional", None) { ch.set(true); } }, |ui| { if number_field(ui, "Depth (mm)", &mut m.conc.depth, "", None) { ch.set(true); } });
                if m.conc.chamber == "custom" { two_cols(ui, |ui| { if number_field(ui, "Square side (mm)", &mut m.conc.side, "", None) { ch.set(true); } }, |_| {}); }
                if ch.get() { m.show_count(); }
                ui.add_space(8.0);
                hint(ui, chambers.iter().find(|c| c.id == m.conc.chamber).map_or("", |c| c.rule));
            });
            self.open_conc = open;
        });
    }

    fn sec_plan(&mut self, ui: &mut Ui) {
        let m = &mut self.m;
        section(ui, |ui| {
            let mut open = self.open_plan;
            details(ui, &mut open, "Plan seeding", false, |ui| {
                ui.add_space(8.0);
                let ch = std::cell::Cell::new(false);
                two_cols(ui, |ui| { if number_field(ui, "Vessel area (cm\u{b2})", &mut m.conc.area, "", None) { ch.set(true); } }, |ui| { if number_field(ui, "Cells per cm\u{b2}", &mut m.conc.density, "", None) { ch.set(true); } });
                two_cols(ui, |ui| { if number_field(ui, "Final volume (mL)", &mut m.conc.finalml, "", None) { ch.set(true); } }, |_| {});
                if ch.get() { m.show_count(); }
                if !m.plan_lines.is_empty() { ui.add_space(8.0); lines(ui, &m.plan_lines.clone(), 14.0, 14.0, 21.0, 2.0); }
                ui.add_space(8.0);
                hint(ui, "Uses the cells per mL counted above (live cells when live and dead are counted). Enter the vessel area from its maker's sheet.");
                ui.add_space(8.0);
                // `.cc-moresec` sits inside this block (the JS markup leaves "Plan seeding" open at that point)
                section(ui, |ui| {
                    let mut o2 = self.open_extra;
                    details(ui, &mut o2, "Viability, colonies, coverage and sizes", false, |ui| {
                        ui.add_space(8.0);
                        let w = ui.available_width();
                        wrapped_text(ui, &[("Scale.".into(), true), (" Sizes are in pixels until the picture has a scale.".into(), false)], 12.0, 12.0, pal(ui.ctx()).muted, pal(ui.ctx()).ink, 18.0, w);
                        ui.add_space(8.0);
                        let ch = std::cell::Cell::new(false);
                        two_cols(ui, |ui| { if number_field(ui, "Micrometres per pixel", &mut m.more.um, "", None) { ch.set(true); } }, |ui| { if number_field(ui, "Or a known length (\u{b5}m)", &mut m.more.known, "then draw it", None) { ch.set(true); } });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            if cbtn(ui, "Read scale from the file", 35.0, 14.0, 12.0, false, true, 0.0).on_hover_text("Read the pixel size the picture file records, if it records one").clicked() { m.scale_from_file(); }
                        });
                        ui.horizontal(|ui| { if cbtn(ui, "Measure on the picture", 35.0, 14.0, 12.0, false, true, 0.0).on_hover_text("Drag across the known length on the picture; the width of the box is the length").clicked() { m.scale_by_drawing(); } });
                        if !m.scale_msg.is_empty() { ui.add_space(8.0); hint(ui, &m.scale_msg.clone()); }
                        ui.add_space(8.0);
                        let w = ui.available_width();
                        wrapped_text(ui, &[("Trypan blue.".into(), true), (" Type the live (unstained) and dead (blue) counts. The chamber, squares and dilution above give the cells per mL.".into(), false)], 12.0, 12.0, pal(ui.ctx()).muted, pal(ui.ctx()).ink, 18.0, w);
                        ui.add_space(8.0);
                        two_cols(ui, |ui| { if number_field(ui, "Live", &mut m.more.live, "", None) { ch.set(true); } }, |ui| { if number_field(ui, "Dead", &mut m.more.dead, "", None) { ch.set(true); } });
                        if !m.via.is_empty() { ui.add_space(8.0); lines(ui, &m.via.clone(), 14.0, 14.0, 21.0, 0.0); }
                        ui.add_space(8.0);
                        let w = ui.available_width();
                        wrapped_text(ui, &[("Colonies.".into(), true), (" Colonies on each plate, separated by commas.".into(), false)], 12.0, 12.0, pal(ui.ctx()).muted, pal(ui.ctx()).ink, 18.0, w);
                        ui.add_space(8.0);
                        two_cols(ui, |ui| { if number_field(ui, "Colonies per plate", &mut m.more.colonies, "e.g. 42, 38", None) { ch.set(true); } }, |ui| { if number_field(ui, "Volume plated (mL)", &mut m.more.vol, "", None) { ch.set(true); } });
                        two_cols(ui, |ui| { if number_field(ui, "Dilution factor", &mut m.more.cfudil, "", Some("How many times the sample was diluted for the plated dilution: 10000 for a 10^-4 dilution. Never assumed.")) { ch.set(true); } }, |_| {});
                        if !m.cfu.is_empty() { ui.add_space(8.0); lines(ui, &m.cfu.clone(), 14.0, 14.0, 21.0, 0.0); }
                        ui.add_space(8.0);
                        let w = ui.available_width();
                        wrapped_text(ui, &[("Coverage and sizes".into(), true), (" of what is counted in this picture.".into(), false)], 12.0, 12.0, pal(ui.ctx()).muted, pal(ui.ctx()).ink, 18.0, w);
                        if !m.cov.lines.is_empty() { ui.add_space(8.0); lines(ui, &m.cov.lines.clone(), 14.0, 14.0, 21.0, 0.0); }
                        if let Some(t) = m.cov.bins.clone() { ui.add_space(8.0); table(ui, &t, false); }
                        if ch.get() { m.show_more(); }
                        ui.add_space(8.0);
                        let mut o3 = self.open_cite;
                        details(ui, &mut o3, "How these are worked out", false, |ui| {
                            ui.add_space(8.0);
                            for c in Counter::cite_lines() { hint(ui, &c); ui.add_space(4.0); }
                        });
                        self.open_cite = o3;
                    });
                    self.open_extra = o2;
                });
            });
            self.open_plan = open;
        });
    }
}

fn numfmt_s(v: f64) -> String { clonebio_core::numfmt::js_num(v) }

// ================================================================ the main area

impl CellCounterView {
    fn main(&mut self, ui: &mut Ui, rect: Rect, p: &'static Palette, app: &mut AppCtx) {
        let mut y = rect.min.y;
        // ---- the bar
        // `.cc-bar { display: flex; flex-wrap: wrap; gap: 8px; padding: 8px 14px }`: Open, the picture arrows, the name (flex-basis 260px),
        // a spacer, the "show" select, the zoom group, Save. Items go onto the next row when the next one's basis does not fit.
        let tw = |ui: &Ui, t: &str, f: f32| ui.painter().layout_no_wrap(t.to_owned(), theme::font(f), p.ink).size().x;
        let name = match self.m.cur { Some(i) => format!("{}{}", self.m.files[i].name, if self.m.files.len() > 1 { format!("  ({} of {})", i + 1, self.m.files.len()) } else { String::new() }), None => String::new() };
        let show_w = SHOWS.iter().map(|s| tw(ui, s.1, 14.0)).fold(0.0, f32::max) + 46.0;
        // 0 Open, 1 arrows, 2 name, 3 show, 4 zoom group, 5 Save
        let ws = [(tw(ui, "Open\u{2026}", 14.0) + 22.0).max(30.0), 64.0 + 4.0, (tw(ui, &name, 12.5) + 6.0).min(260.0), show_w, 3.0 * 30.0 + 8.0 + 4.0, (tw(ui, "Save\u{2026}", 14.0) + 22.0).max(30.0)];
        let full = rect.width() - 28.0;
        let mut rows: Vec<Vec<usize>> = vec![vec![]]; let mut used = 0.0f32;
        for (i, w) in ws.iter().enumerate() {
            let need = if rows.last().unwrap().is_empty() { *w } else { used + 8.0 + *w };
            if need > full && !rows.last().unwrap().is_empty() { rows.push(vec![i]); used = *w; } else { rows.last_mut().unwrap().push(i); used = need; }
        }
        let bar_h = 8.0 + rows.len() as f32 * 30.0 + (rows.len() as f32 - 1.0) * 8.0 + 8.0 + 1.0;
        let bar = Rect::from_min_size(pos2(rect.min.x, y), vec2(rect.width(), bar_h));
        ui.painter().rect_filled(bar, 0.0, p.panel);
        ui.painter().line_segment([pos2(bar.min.x, bar.max.y - 0.5), pos2(bar.max.x, bar.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
        for (ri, row) in rows.iter().enumerate() {
            let top = bar.min.y + 8.0 + ri as f32 * 38.0;
            let content = Rect::from_min_max(pos2(bar.min.x + 14.0, top), pos2(bar.max.x - 14.0, top + 30.0));
            // the items after the spacer sit at the right end of the last row that holds the select
            let (lefts, rights): (Vec<usize>, Vec<usize>) = if row.contains(&3) { (row.iter().cloned().filter(|i| *i < 3).collect(), row.iter().cloned().filter(|i| *i >= 3).collect()) } else { (row.clone(), vec![]) };
            let mut right = ui.new_child(UiBuilder::new().max_rect(content).layout(Layout::right_to_left(Align::Center)));
            right.spacing_mut().item_spacing.x = 8.0;
            for &i in rights.iter().rev() {
                match i {
                    5 => { if cbtn(&mut right, "Save\u{2026}", 30.0, 14.0, 10.0, false, true, 30.0).on_hover_text("Save the picture with the cells marked").clicked() { self.m.save_marked(); } }
                    4 => { right.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let m = &mut self.m;
                        if cbtn(ui, "+", 30.0, 14.0, 10.0, false, true, 30.0).clicked() { m.view_fit = false; m.view_zoom = (m.view_zoom * 1.4).clamp(0.02, 8.0); }
                        if cbtn(ui, "Fit", 30.0, 14.0, 10.0, false, true, 30.0).clicked() { m.view_fit = true; }
                        if cbtn(ui, "\u{2212}", 30.0, 14.0, 10.0, false, true, 30.0).clicked() { m.view_fit = false; m.view_zoom = (m.view_zoom / 1.4).clamp(0.02, 8.0); }
                    }); }
                    3 => {
                        let mut k = SHOWS.iter().position(|s| s.0 == self.m.show).unwrap_or(0);
                        let names: Vec<&str> = SHOWS.iter().map(|s| s.1).collect();
                        if widgets::dropdown_wh(&mut right, "cc-show", &mut k, &names, Some(show_w), 30.0) { self.m.show = SHOWS[k].0; }
                    }
                    _ => {}
                }
            }
            let left = Rect::from_min_max(content.min, pos2(if rights.is_empty() { content.max.x } else { right.min_rect().min.x - 8.0 }, content.max.y));
            let mut lc = ui.new_child(UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)));
            lc.spacing_mut().item_spacing.x = 8.0;
            for &i in &lefts {
                match i {
                    0 => { if cbtn(&mut lc, "Open\u{2026}", 30.0, 14.0, 10.0, true, true, 0.0).on_hover_text("Open one or more pictures").clicked() { self.m.outbox.push(Outgoing::OpenDialog); } }
                    1 => {
                        lc.spacing_mut().item_spacing.x = 4.0;
                        if nav_btn(&mut lc, true).on_hover_text("Previous picture").clicked() { self.m.step(-1); }
                        if nav_btn(&mut lc, false).on_hover_text("Next picture").clicked() { self.m.step(1); }
                        lc.spacing_mut().item_spacing.x = 8.0;
                        lc.add_space(4.0);
                    }
                    2 => {
                        let g = widgets::ellipsis(lc.painter(), &name, theme::font(12.5), p.muted, lc.available_width().max(10.0));
                        let (r, _) = lc.allocate_exact_size(vec2(g.size().x, 20.0), Sense::hover());
                        lc.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                    }
                    5 => { if cbtn(&mut lc, "Save\u{2026}", 30.0, 14.0, 10.0, false, true, 30.0).on_hover_text("Save the picture with the cells marked").clicked() { self.m.save_marked(); } }
                    4 => { lc.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let m = &mut self.m;
                        if cbtn(ui, "\u{2212}", 30.0, 14.0, 10.0, false, true, 30.0).clicked() { m.view_fit = false; m.view_zoom = (m.view_zoom / 1.4).clamp(0.02, 8.0); }
                        if cbtn(ui, "Fit", 30.0, 14.0, 10.0, false, true, 30.0).clicked() { m.view_fit = true; }
                        if cbtn(ui, "+", 30.0, 14.0, 10.0, false, true, 30.0).clicked() { m.view_fit = false; m.view_zoom = (m.view_zoom * 1.4).clamp(0.02, 8.0); }
                    }); }
                    3 => {
                        let mut k = SHOWS.iter().position(|s| s.0 == self.m.show).unwrap_or(0);
                        let names: Vec<&str> = SHOWS.iter().map(|s| s.1).collect();
                        if widgets::dropdown_wh(&mut lc, "cc-show", &mut k, &names, Some(show_w), 30.0) { self.m.show = SHOWS[k].0; }
                    }
                    _ => {}
                }
            }
        }
        y = bar.max.y;

        // ---- the strip (two or more pictures)
        if self.m.files.len() >= 2 {
            let h = self.strip(ui, Rect::from_min_max(pos2(rect.min.x, y), rect.max), p);
            y += h;
        }
        // ---- the stage
        let stage = Rect::from_min_max(pos2(rect.min.x, y), rect.max);
        self.stage_ui(ui, stage, p, app);
    }

    fn strip(&mut self, ui: &mut Ui, area: Rect, p: &'static Palette) -> f32 {
        let slot = ui.painter().add(Shape::Noop);
        let inner = Rect::from_min_max(pos2(area.min.x + 14.0, area.min.y + 6.0), pos2(area.max.x - 14.0, area.max.y));
        let off = self.m.busy || self.m.batch_running;
        // the buttons on the right first, so the pictures wrap in what is left
        let mut rc = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(inner.min, vec2(inner.width(), 28.0))).layout(Layout::right_to_left(Align::Center)));
        rc.spacing_mut().item_spacing.x = 8.0;
        if cbtn(&mut rc, "Table (CSV)…", 28.0, 14.0, 12.0, false, true, 0.0).clicked() { self.m.export_csv(); app_toast_csv(); }
        if cbtn(&mut rc, "Count all", 28.0, 14.0, 12.0, false, !off && !self.m.files.is_empty(), 0.0).clicked() { self.m.count_all(); }
        if !self.m.prog.is_empty() { let t = self.m.prog.clone(); let g = rc.painter().layout_no_wrap(t, theme::font(12.0), p.muted); let (r, _) = rc.allocate_exact_size(g.size(), Sense::hover()); rc.painter().galley(r.min, g, Color32::PLACEHOLDER); }
        let right_x = rc.min_rect().min.x;
        let files_rect = Rect::from_min_max(inner.min, pos2((right_x - 8.0).max(inner.min.x + 60.0), area.max.y));
        let mut fc = ui.new_child(UiBuilder::new().max_rect(files_rect).layout(Layout::left_to_right(Align::Min).with_main_wrap(true)));
        fc.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let mut click = None; let mut remove = None;
        for i in 0..self.m.files.len() {
            let f = &self.m.files[i];
            let on = Some(i) == self.m.cur;
            let count = if f.result.is_some() { fmt(self.m.totals(i).n as f64) } else { "\u{2013}".into() };
            let old = f.result.is_some() && f.stale;
            let name_g = widgets::ellipsis(fc.painter(), &f.name, theme::font(12.5), p.ink, 220.0 - 16.0 - 2.0 - 8.0 * 2.0 - 40.0);
            let cnt_g = fc.painter().layout_no_wrap(count, theme::bold(12.5), p.ink);
            let tag_g = fc.painter().layout_no_wrap("old".into(), theme::font(10.5), p.muted);
            let w = 8.0 + name_g.size().x + 8.0 + cnt_g.size().x + if old { 8.0 + tag_g.size().x + 8.0 } else { 0.0 } + 8.0 + 20.0 + 8.0 - 8.0 + 2.0;
            let (r, resp) = fc.allocate_exact_size(vec2(w.min(220.0), 28.0 - 4.0), Sense::click());
            let fill = if on { mix(p.accent, 12.0, p.bg) } else { p.bg };
            widgets::bordered(&fc, r, 8, fill, if on { p.accent } else { p.line });
            let cy = r.center().y; let mut x = r.min.x + 9.0;
            fc.painter().galley(pos2(x, cy - name_g.size().y / 2.0), name_g.clone(), Color32::PLACEHOLDER); x += name_g.size().x + 8.0;
            fc.painter().galley(pos2(x, cy - cnt_g.size().y / 2.0), cnt_g.clone(), Color32::PLACEHOLDER); x += cnt_g.size().x + 8.0;
            if old {
                let tr = Rect::from_min_size(pos2(x, cy - 8.0), vec2(tag_g.size().x + 8.0 + 2.0, 16.0));
                widgets::bordered(&fc, tr, 6, Color32::TRANSPARENT, p.line);
                fc.painter().galley(pos2(tr.min.x + 5.0, cy - tag_g.size().y / 2.0), tag_g.clone(), Color32::PLACEHOLDER); x += tr.width() + 8.0;
            }
            let xr = Rect::from_center_size(pos2(r.max.x - 9.0 - 6.0, cy), vec2(20.0, 20.0));
            let xresp = fc.interact(xr, egui::Id::new(("cc-rm", f.id)), Sense::click());
            icons::paint(fc.painter(), Rect::from_center_size(xr.center(), vec2(9.0, 9.0)), Icon::Close, if xresp.hovered() { p.ink } else { p.muted });
            let _ = x;
            if xresp.clicked() { remove = Some(i); } else if resp.clicked() { click = Some(i); }
        }
        let h = (files_rect.height().min(f32::MAX)).max(0.0);
        let used = fc.min_rect().height().max(28.0);
        let _ = h;
        let total = 6.0 + used + 6.0 + 1.0;
        let bar = Rect::from_min_size(area.min, vec2(area.width(), total));
        ui.painter().set(slot, Shape::rect_filled(bar, 0.0, p.panel));
        ui.painter().line_segment([pos2(bar.min.x, bar.max.y - 0.5), pos2(bar.max.x, bar.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
        if let Some(i) = remove { self.m.remove_file(i); } else if let Some(i) = click { if Some(i) != self.m.cur { self.m.show(i); } }
        total
    }

    fn stage_ui(&mut self, ui: &mut Ui, stage: Rect, p: &'static Palette, _app: &mut AppCtx) {
        self.stage = stage;
        ui.painter().rect_filled(stage, 0.0, p.bg);
        let mut c = ui.new_child(UiBuilder::new().max_rect(stage).layout(Layout::top_down(Align::Min)));
        c.set_clip_rect(stage.intersect(ui.clip_rect()));
        let ui = &mut c;
        if self.m.cur.is_none() { self.empty(ui, stage, p); return; }
        let Some(pic) = &self.m.pic else { return };
        let (pw, ph) = (pic.image.width as f32, pic.image.height as f32);
        if self.m.view_fit {
            let (w, h) = (stage.width() - 2.0, stage.height() - 2.0);
            self.m.view_zoom = ((w / pw).min(h / ph) as f64).clamp(0.02, 4.0);
        }
        let z = self.m.view_zoom as f32;
        let size = vec2((pw * z).round().max(1.0), (ph * z).round().max(1.0));
        self.ensure_texture(ui.ctx(), z < 1.0);
        let hovered_stage = ui.rect_contains_pointer(stage);
        let zd = if hovered_stage { ui.input(|i| i.zoom_delta()) } else { 1.0 };
        if (zd - 1.0).abs() > 1e-4 { self.m.view_fit = false; self.m.view_zoom = (self.m.view_zoom * zd as f64).clamp(0.02, 8.0); }
        let mut img_rect = Rect::NOTHING;
        widgets::scroll_area(ui, "cc-stage", true, true, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add_space(1.0);
            let (row, _) = ui.allocate_exact_size(vec2((stage.width() - 2.0).max(size.x), size.y), Sense::hover());
            img_rect = Rect::from_min_size(pos2((row.min.x + (row.width() - size.x) / 2.0).round(), row.min.y), size);
            ui.add_space(1.0);
            let resp = ui.interact(img_rect.intersect(ui.clip_rect()), egui::Id::new("cc-canvas"), Sense::click_and_drag());
            if let Some((tex, _, _)) = &self.tex {
                ui.painter().rect_filled(img_rect, 0.0, Color32::BLACK);
                ui.painter().image(tex.id(), img_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            self.paint_marks(&ui.painter().with_clip_rect(ui.clip_rect().intersect(stage)), img_rect.min, z);
            if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair); }
            self.pointer(ui, &resp, img_rect, z);
        });
    }

    fn pointer(&mut self, ui: &mut Ui, resp: &Response, img: Rect, z: f32) {
        let to_pic = |pos: egui::Pos2| ((pos.x - img.min.x) as f64 / z as f64, (pos.y - img.min.y) as f64 / z as f64);
        let (pressed, down, shift) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers.shift));
        let pos = ui.input(|i| i.pointer.latest_pos());
        if pressed && resp.hovered() {
            if let Some(pos) = pos {
                let (x, y) = to_pic(pos);
                if self.m.pic.is_none() { return; }
                if self.m.area_mode || self.m.more.measuring { self.m.drag = Some((x, y, x, y)); }
                else if self.m.click_at(x, y, shift) {}
            }
        }
        if let Some(d) = self.m.drag.as_mut() {
            if down { if let Some(pos) = pos { let (x, y) = to_pic(pos); d.2 = x; d.3 = y; } }
            else { self.m.finish_drag(); }
        }
    }

    fn ensure_texture(&mut self, ctx: &egui::Context, nearest: bool) {
        let Some(pic) = &self.m.pic else { return };
        let ver = self.m.paint_version;
        let ok = matches!(&self.tex, Some((_, v, n)) if *v == ver && *n == !nearest || false);
        let _ = ok;
        if let Some((_, v, n)) = &self.tex { if *v == ver && *n == nearest { return; } }
        let img = &pic.image;
        let lut = clonebio_core::cellcount::levels_lut(Some(&clonebio_core::cellcount::Levels { black: Some(self.m.lv.black), white: Some(self.m.lv.white), gamma: Some(self.m.lv.gamma) }));
        let data = match &lut { Some(l) => clonebio_core::cellcount::apply_lut(&img.data, l), None => img.data.clone() };
        let max = ctx.input(|i| i.max_texture_side).max(512);
        let k = img.width.max(img.height).div_ceil(max).max(1);
        let ci = if k == 1 { egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &data) } else {
            let (w, h) = (img.width / k, img.height / k);
            let mut out = Vec::with_capacity(w * h * 4);
            for y in 0..h { for x in 0..w { let s = ((y * k) * img.width + x * k) * 4; out.extend_from_slice(&data[s..s + 4]); } }
            egui::ColorImage::from_rgba_unmultiplied([w, h], &out)
        };
        let opts = if nearest { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        // `imageSmoothingEnabled = z < 1`: smooth when the picture is shown smaller than it is, hard pixels when it is magnified
        let opts = if nearest { TextureOptions::LINEAR } else { let _ = opts; TextureOptions::NEAREST };
        self.tex = Some((ctx.load_texture("cc-picture", ci, opts), ver, nearest));
    }

    fn paint_marks(&self, painter: &egui::Painter, origin: egui::Pos2, z: f32) {
        let m = &self.m;
        let Some(i) = m.cur else { return };
        let Some(pic) = &m.pic else { return };
        let f = &m.files[i];
        let at = |x: f64, y: f64| pos2(origin.x + x as f32 * z, origin.y + y as f32 * z);
        let full = Rect::from_min_size(origin, vec2(pic.image.width as f32 * z, pic.image.height as f32 * z));
        let dashed_rect = |r: Rect, w: f32| { let pts = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()]; painter.extend(Shape::dashed_line(&pts, Stroke::new(w, YELLOW), 6.0, 4.0)); };
        if let Some(roi) = f.roi {
            let r = Rect::from_min_max(at(roi.x0, roi.y0), at(roi.x1, roi.y1));
            let dim = Color32::from_black_alpha(89);
            painter.rect_filled(Rect::from_min_max(full.min, pos2(full.max.x, r.min.y)), 0.0, dim);
            painter.rect_filled(Rect::from_min_max(pos2(full.min.x, r.max.y), full.max), 0.0, dim);
            painter.rect_filled(Rect::from_min_max(pos2(full.min.x, r.min.y), pos2(r.min.x, r.max.y)), 0.0, dim);
            painter.rect_filled(Rect::from_min_max(pos2(r.max.x, r.min.y), pos2(full.max.x, r.max.y)), 0.0, dim);
            dashed_rect(r, 1.5);
        }
        if let Some((x0, y0, x1, y1)) = m.drag { dashed_rect(Rect::from_two_pos(at(x0, y0), at(x1, y1)), 1.5); }
        if m.show == Show::None { return; }
        let nums = m.show == Show::Numbers;
        if matches!(m.show, Show::All | Show::Numbers) {
            let w = (1.2 * z.sqrt() + 0.3).clamp(1.2, 2.4);
            for c in m.left_out(i) {
                let r = (c.d as f32 / 2.0 * z + 1.5).max(3.0);
                let c0 = at(c.x, c.y);
                let pts: Vec<egui::Pos2> = (0..=48).map(|k| { let a = k as f32 / 48.0 * std::f32::consts::TAU; c0 + vec2(a.cos(), a.sin()) * r }).collect();
                painter.extend(Shape::dashed_line(&pts, Stroke::new(w, Color32::from_rgba_unmultiplied(255, 196, 77, 242)), 4.0, 3.0));
            }
        }
        let w = (1.4 * z.sqrt() + 0.4).clamp(1.4, 3.0);
        let fs = (11.0 * z + 4.0).clamp(10.0, 16.0);
        for (k, c) in m.final_cells(i).iter().enumerate() {
            let r = (c.d as f32 / 2.0 * z + 1.5).max(3.0);
            let col = match c.kind { Some("dead") => Color32::from_rgb(0xff, 0x5a, 0x4d), Some("live") => Color32::from_rgb(0x37, 0xe0, 0x7a), Some("pale") => Color32::from_rgb(0xe0, 0x56, 0xff), _ if c.manual || c.accepted => Color32::from_rgb(0x4d, 0xd0, 0xff), _ => Color32::from_rgb(0xff, 0x4d, 0x4d) };
            painter.circle_stroke(at(c.x, c.y), r, Stroke::new(w, col));
            if nums { painter.text(at(c.x, c.y), egui::Align2::CENTER_CENTER, (k + 1).to_string(), theme::font(fs), Color32::from_rgb(0xff, 0xe0, 0x66)); }
        }
    }

    fn empty(&mut self, ui: &mut Ui, stage: Rect, p: &'static Palette) {
        let r = stage.shrink(18.0);
        let resp = ui.interact(r, egui::Id::new("cc-empty"), Sense::click());
        crate::shell::dashed_round_rect(ui, r, 14.0, Stroke::new(2.0_f32, p.line));
        let c = r.center();
        let lines = [("Open or drop pictures to count the cells in them.", theme::bold(15.0), p.ink), ("TIFF, PNG, JPEG, BMP, WebP or GIF. Nothing is uploaded.", theme::font(13.0), p.muted), ("Click a picture to add a cell that was missed, or to remove a wrong one.", theme::font(13.0), p.muted)];
        // each line wraps inside the dashed box (it ran out of the box, and out of the window, when the pane is narrow)
        let wrap_w = (r.width() - 40.0).max(60.0);
        let gals: Vec<_> = lines.into_iter().map(|(t, f, col)| {
            let h = f.size * 1.5;
            let mut job = egui::text::LayoutJob::default();
            job.append(t, 0.0, egui::TextFormat { font_id: f, color: col, line_height: Some(h), ..Default::default() });
            job.wrap.max_width = wrap_w; job.halign = Align::Center;
            ui.painter().layout_job(job)
        }).collect();
        let total: f32 = gals.iter().map(|g| g.size().y).sum::<f32>() + 12.0;
        let mut y = c.y - total / 2.0;
        for g in gals { let h = g.size().y; ui.painter().galley(pos2(c.x, y), g, Color32::PLACEHOLDER); y += h + 6.0; }
        if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        if resp.clicked() { self.m.outbox.push(Outgoing::OpenDialog); }
    }
}

fn app_toast_csv() {}

/// The ◀ and ▶ buttons: the glyphs are not in the embedded fonts, so the triangles are drawn.
fn nav_btn(ui: &mut Ui, left: bool) -> Response {
    let r = cbtn(ui, "", 30.0, 14.0, 10.0, false, true, 30.0);
    let p = pal(ui.ctx());
    let c = r.rect.center();
    let d = if left { 1.0 } else { -1.0 };
    ui.painter().add(Shape::convex_polygon(vec![c + vec2(-4.0 * d, 0.0), c + vec2(4.0 * d, -5.0), c + vec2(4.0 * d, 5.0)], p.ink, Stroke::NONE));
    r
}

#[allow(dead_code)]
fn _unused(_: StrokeKind) {}
