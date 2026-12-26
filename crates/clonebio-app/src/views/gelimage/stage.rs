//! The stage: the options bar, the picture canvas (texture plus vector overlays, tools, pointer and keys), the lane profile and the status line.
use super::gi_icons::{self, G};
use super::kit::*;
use super::model::*;
use super::{Drag, EditKind, GelImageView};
use crate::theme::{self, mix, pal, Palette};
use crate::widgets;
use eframe::egui::{self, epaint::TextShape, pos2, vec2, Align2, Color32, CornerRadius, Id, Key, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureOptions, Ui};

const LANE_D: Color32 = Color32::from_rgb(0x2f, 0x6f, 0x6b);
const BAND: Color32 = Color32::from_rgb(0xe8, 0x59, 0x0c);

fn c32(c: Rgb) -> Color32 { Color32::from_rgb(c[0], c[1], c[2]) }
fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 { Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0) as u8) }
fn rotv(v: Pos2, a: f32) -> Pos2 { let (s, c) = a.sin_cos(); pos2(v.x * c - v.y * s, v.x * s + v.y * c) }
fn contrast(c: Rgb) -> Color32 { if (0.299 * c[0] as f64 + 0.587 * c[1] as f64 + 0.114 * c[2] as f64) / 255.0 > 0.55 { Color32::BLACK } else { Color32::WHITE } }

#[derive(Clone, Debug, PartialEq)]
enum Hit { AHandle(String, u32), Anno(u32), Lane(&'static str, u32), Band(&'static str, u32) }

impl GelImageView {
    /// One frame: the panel on the left, the stage on the right.
    pub(crate) fn frame(&mut self, ui: &mut Ui) {
        let all = { let mut r = ui.max_rect(); r.min.y = r.min.y.max(ui.ctx().content_rect().min.y + crate::theme::px::TITLEBAR_H); r };
        // `.gi .side { width: 340px }`, `@media (max-width: 900px) { .gi .side { width: 290px } }` (the window's width, not the pane's)
        let side_w = if ui.ctx().content_rect().width() <= 900.0 { 290.0 } else { 340.0 };
        let side = Rect::from_min_max(all.min, pos2(all.min.x + side_w, all.max.y));
        let stage = Rect::from_min_max(pos2(side.max.x, all.min.y), all.max);
        self.drop_files(ui);
        self.side(ui, side);
        let bar_h = self.bar_height(ui, stage.width()); let foot_h = 31.0; let prof_h = if self.profile_open { 200.0 } else { 0.0 };
        let bar = Rect::from_min_size(stage.min, vec2(stage.width(), bar_h));
        let foot = Rect::from_min_max(pos2(stage.min.x, stage.max.y - foot_h), stage.max);
        let prof = Rect::from_min_max(pos2(stage.min.x, foot.min.y - prof_h), pos2(stage.max.x, foot.min.y));
        let vp = Rect::from_min_max(pos2(stage.min.x, bar.max.y), pos2(stage.max.x, prof.min.y));
        self.bar(ui, bar);
        self.viewport(ui, vp);
        if self.profile_open { self.profile_panel(ui, prof); }
        self.footer(ui, foot);
        self.dialogs(ui);
        self.keys(ui);
    }

    /* ---------- files ---------- */
    fn drop_files(&mut self, ui: &mut Ui) {
        self.drop_hover = ui.input(|i| !i.raw.hovered_files.is_empty());
        let files = ui.input(|i| i.raw.dropped_files.clone());
        // Only the first dropped file is opened.
        if let Some(f) = files.into_iter().next() {
            let bytes = match (&f.bytes, &f.path) { (Some(b), _) => Some(b.to_vec()), (None, Some(p)) => std::fs::read(p).ok(), _ => None };
            let name = f.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| f.name.clone());
            if let Some(p) = &f.path { if let Some(d) = p.parent() { self.save_dir = Some(d.to_path_buf()); } }
            match bytes { Some(b) => { if let Err(e) = self.load_bytes(&name, &b) { self.toast(e); } } None => self.toast("Could not read that image") }
        }
    }

    /* ---------- actions ---------- */
    pub(crate) fn detect_lanes(&mut self) {
        let n = clonebio_core::numfmt::int(&self.lane_count); let n = if n.is_finite() && n > 0.0 { n } else { 0.0 };
        match self.m.detect_lanes(n) { Ok(t) => self.toast(t), Err(t) if !t.is_empty() => self.toast(t), _ => {} }
    }
    pub(crate) fn apply_straighten(&mut self) { if let Some(t) = self.m.apply_straighten() { self.toast(t); self.fitted = true; } }
    pub(crate) fn start_crop(&mut self) {
        let Some(im) = self.m.img.clone() else { return };
        self.m.set_tool(Tool::Crop);
        if self.m.crop.is_none() { let k = 0.1; self.m.crop = Some(CropRect { x: im.w as f64 * k, y: im.h as f64 * k, w: im.w as f64 * (1.0 - 2.0 * k), h: im.h as f64 * (1.0 - 2.0 * k) }); }
    }
    pub(crate) fn open_ladder_dialog(&mut self) {
        let o = self.m.lane_order();
        if o.is_empty() { self.toast("Detect lanes (and bands) first"); return; }
        if !self.m.bands.iter().any(|b| b.lane == o[0].id) { self.toast("Detect bands first — labels snap to the first lane's bands"); return; }
        let d = self.m.cal_sizes(); let d = if d.is_empty() { vec![10000.0, 8000.0, 6000.0, 5000.0, 4000.0, 3000.0, 2000.0, 1500.0, 1000.0, 500.0] } else { d };
        self.ladder_dlg = Some(d.iter().map(|v| fmt_num(*v)).collect::<Vec<_>>().join(","));
    }
    fn zoom_at(&mut self, f: f64, sx: Option<(f64, f64)>) {
        let (sx, sy) = sx.unwrap_or((self.vp.width() as f64 / 2.0, self.vp.height() as f64 / 2.0));
        let nz = (self.zoom * f).clamp(0.02, 40.0);
        self.pan = (sx - (sx - self.pan.0) * (nz / self.zoom), sy - (sy - self.pan.1) * (nz / self.zoom)); self.zoom = nz; self.fitted = false;
    }
    fn fit_view(&mut self) {
        let Some(im) = &self.m.img else { return };
        let (w, h) = (self.vp.width() as f64, self.vp.height() as f64); let m = 70.0;
        self.zoom = ((w - m) / im.w as f64).min((h - m - 20.0) / im.h as f64).clamp(0.02, 8.0);
        self.pan = ((w - im.w as f64 * self.zoom) / 2.0, (h - im.h as f64 * self.zoom) / 2.0 + 12.0); self.fitted = true;
    }
    fn s2(&self, x: f64, y: f64) -> Pos2 { pos2(self.vp.min.x + (self.pan.0 + x * self.zoom) as f32, self.vp.min.y + (self.pan.1 + y * self.zoom) as f32) }
    fn i2(&self, p: Pos2) -> (f64, f64) { (((p.x - self.vp.min.x) as f64 - self.pan.0) / self.zoom, ((p.y - self.vp.min.y) as f64 - self.pan.1) / self.zoom) }

    /* ---------- the bar ---------- */
    fn bar(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, p.panel);
        ui.painter().hline(rect.x_range(), rect.max.y - 0.5, Stroke::new(1.0_f32, p.line));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(14.0, 8.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        c.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(10.0, 8.0); self.bar_contents(ui, p); });
    }
    /// Height of the bar for this width: the groups wrap onto a second row in a narrow window, like the CSS `flex-wrap`.
    fn bar_height(&mut self, ui: &mut Ui, width: f32) -> f32 {
        let p = pal(ui.ctx());
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(-5000.0, -5000.0), vec2(width - 28.0, 400.0))).layout(egui::Layout::top_down(egui::Align::Min)).invisible());
        c.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(10.0, 8.0); self.bar_contents(ui, p); });
        c.min_rect().height() + 16.0 + 1.0
    }
    fn bar_contents(&mut self, ui: &mut Ui, p: &'static Palette) {
        let has = self.m.has_image();
        group(ui, p, group_w(2.0, 0.0, 0.0), |ui| {
            if bar_btn(ui, Some(G::Undo), "", false, self.m.can_undo(), "Undo").clicked() { self.m.undo(); }
            if bar_btn(ui, Some(G::Redo), "", false, self.m.can_redo(), "Redo").clicked() { self.m.redo(); }
        });
        group(ui, p, group_w(10.0, 2.0, 0.0), |ui| {
            let t = [(Tool::Select, G::Select, "Select / move  (V)"), (Tool::Pan, G::Pan, "Pan  (H or hold Space)"), (Tool::Text, G::Text, "Text  (T)"), (Tool::Arrow, G::Arrow, "Arrow  (A)"), (Tool::Line, G::Line, "Line  (L)"), (Tool::Rect, G::Rect, "Box  (R)"),
                (Tool::Ellipse, G::Ellipse, "Ellipse  (O)"), (Tool::Band, G::Band, "Add band  (B)"), (Tool::Crop, G::Crop, "Crop  (C)"), (Tool::Level, G::Level, "Level: draw along a straight feature")];
            for (i, (tl, g, tip)) in t.iter().enumerate() {
                if i == 2 || i == 7 { sep(ui, p); }
                if bar_btn(ui, Some(*g), "", self.m.tool == *tl, true, tip).clicked() { self.set_tool(*tl); }
            }
        });
        let bands_w = {
            let lab = ui.painter().layout_no_wrap("Bands".into(), theme::font(12.5), p.muted).size().x + 12.0;
            let dd = ["Auto", "Light on dark", "Dark on light"].iter().map(|o| ui.painter().layout_no_wrap((*o).to_owned(), theme::font(12.5), p.ink).size().x).fold(0.0, f32::max) + 34.0;
            group_w(0.0, 0.0, lab + dd)
        };
        group(ui, p, bands_w, |ui| {
            let g = ui.painter().layout_no_wrap("Bands".into(), theme::font(12.5), p.muted); let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 12.0, 28.0), Sense::hover());
            ui.painter().galley(pos2(r.min.x + 8.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
            let pols = ["auto", "bright", "dark"]; let mut i = pols.iter().position(|x| *x == self.m.pol).unwrap_or(0);
            if mini_dropdown(ui, p, "gi-sel-pol", &mut i, &["Auto", "Light on dark", "Dark on light"]) { self.m.pol = pols[i].into(); self.m.invalidate(); self.m.mark_dirty(); }
        });
        let (note, warn, tip) = self.m.pol_note();
        if !note.is_empty() {
            let pw = ui.painter().layout_no_wrap(note.clone(), theme::font(12.0), p.ink).size().x + 35.0;
            flex_wrap(ui, pw);
            let r = pill(ui, p, &note, warn); r.on_hover_text(tip);
        }
        // the grow spacer: push the action group to the right end of the row it lands on
        let widths: f32 = group_w(0.0, 0.0, ["Copy image", "Band table", "Report"].iter().map(|t| ui.painter().layout_no_wrap((*t).to_owned(), theme::font(12.5), p.ink).size().x + 16.0 + 6.0 + 20.0).sum::<f32>() + 4.0);
        let rem = ui.available_size_before_wrap().x; if rem > widths + 10.0 { ui.add_space(rem - widths - 10.0); } else { ui.end_row(); } // the group wraps as a whole, like a flex item
        group(ui, p, widths, |ui| {
            if bar_btn(ui, Some(G::Copy), "Copy image", false, true, "Copy the picture as shown, with its markup").clicked() { self.copy_image(ui, has); }
            if bar_btn(ui, Some(G::Chart), "Band table", false, true, "Save the band table as a CSV file").clicked() {
                match self.save_band_table() { Ok(p) => self.toast(format!("Saved {}", p.display())), Err(e) if e.is_empty() => {}, Err(e) => self.toast(e) }
            }
            let rb = bar_btn(ui, Some(G::Chart), "Report", false, true, "A report of this measurement: the original file, the settings, everything done to the picture and the bands");
            let mut pick: Option<&str> = None;
            egui::Popup::menu(&rb).show(|ui| { for (label, ext) in [("Text (.txt)", "txt"), ("Table (.csv)", "csv"), ("Figure (.svg)", "svg"), ("Figure (.pdf)", "pdf")] { if ui.button(label).clicked() { pick = Some(ext); ui.close(); } } });
            if let Some(e) = pick { self.report(e); }
        });
    }
    fn set_tool(&mut self, t: Tool) {
        if self.editing.is_some() { self.commit_edit(); }
        self.m.set_tool(t);
        if t == Tool::Crop && self.m.crop.is_none() { /* the crop box is drawn by dragging */ }
    }
    /// The report in one of the four forms the JS offers: text, table, figure (SVG) or figure (PDF), saved where the system's window says.
    fn report(&mut self, ext: &str) {
        if !self.m.has_image() { self.toast("Open an image first"); return; }
        let rep = self.m.build_report(crate::glue::dialogs::VERSION);
        let name = format!("{}_report.{ext}", self.m.name);
        let bytes: Vec<u8> = match ext {
            "txt" => clonebio_core::benchreport::to_text(&rep).into_bytes(),
            "csv" => clonebio_core::benchreport::to_csv(&rep).into_bytes(),
            "svg" => clonebio_core::scene::to_svg(&clonebio_core::figures::report_scene(&rep)).into_bytes(),
            _ => clonebio_core::scene::to_pdf(&[clonebio_core::figures::report_scene(&rep)]),
        };
        let kind = match ext { "txt" => "Text", "csv" => "Table", "svg" => "Figure (SVG)", _ => "Figure (PDF)" };
        match self.write_out(&name, kind, &[ext], &bytes) { Ok(p) => self.toast(format!("Saved {}", p.display())), Err(e) if e.is_empty() => {}, Err(e) => self.toast(format!("Could not save the report: {e}")) }
    }
    fn copy_image(&mut self, ui: &Ui, has: bool) {
        if !has { self.toast("Open an image first"); return; }
        let o = super::export::Opts { fmt: super::export::Fmt::Png, ..self.exp.clone() };
        match super::export::build(&self.m, &o) {
            Ok((_, b)) => match super::clip::to_color_image(&b) { Some(ci) => { ui.ctx().copy_image(ci); self.toast("Copied to the clipboard"); } None => self.toast("Could not copy: the picture could not be made") },
            Err(e) => self.toast(format!("Could not copy: {e}")),
        }
    }
    /// Paste: a picture on the clipboard becomes the picture of this tab (or a new one if it already has one).
    #[allow(dead_code)] // not called today; kept as part of the module's helper set
    pub(crate) fn paste_image(&mut self) {
        match super::clip::read_image_png() { Some(b) => match self.load_bytes("pasted-image", &b) { Ok(_) => self.toast("Pasted a picture"), Err(e) => self.toast(e) }, None => self.toast("There is no picture on the clipboard") }
    }

    /* ---------- the viewport ---------- */
    fn upload(&mut self, ui: &Ui) {
        let Some(im) = self.m.img.clone() else { self.tex = None; return };
        let nearest = self.zoom >= 3.0;
        if self.tex.is_some() && self.tex_rev == self.m.pix_rev && self.tex_nearest == nearest { return; }
        let px = display_rgba(&im, &self.m.lev, self.m.show_sat, self.m.sat_level());
        let f = im.w.max(im.h).div_ceil(8192).max(1);
        let (w, h, px) = if f > 1 { let (nw, nh) = (im.w / f, im.h / f); let mut o = Vec::with_capacity(nw * nh * 4); for y in 0..nh { for x in 0..nw { let i = ((y * f) * im.w + x * f) * 4; o.extend_from_slice(&px[i..i + 4]); } } (nw, nh, o) } else { (im.w, im.h, px) };
        self.tex_scale = f;
        let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &px);
        let opts = if nearest { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
        match &mut self.tex { Some(t) => t.set(img, opts), None => self.tex = Some(ui.ctx().load_texture("gelimage", img, opts)) }
        self.tex_rev = self.m.pix_rev; self.tex_nearest = nearest;
    }

    fn viewport(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui.ctx());
        if rect != self.vp { let first = self.vp == Rect::ZERO || self.fitted; self.vp = rect; if first { self.fit_view(); } }
        if self.m.has_image() && self.fitted && !self.loaded_fit_done() { self.fit_view(); }
        ui.painter().rect_filled(rect, 0.0, mix(p.ink, 10.0, p.bg));
        let resp = ui.interact(rect, Id::new("gi-vp"), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        if self.m.has_image() {
            self.upload(ui);
            self.draw_picture(ui, &painter, p);
            self.pointer(ui, &resp);
        } else {
            self.empty_page(ui, &painter, rect, p, &resp);
        }
        self.floats(ui, rect, p);
        self.text_editor(ui);
    }
    fn loaded_fit_done(&mut self) -> bool { true }

    fn draw_picture(&mut self, ui: &Ui, painter: &egui::Painter, p: &Palette) {
        let im = self.m.img.clone().unwrap(); let z = self.zoom as f32;
        let (w, h) = (im.w as f64, im.h as f64);
        let tl = self.s2(0.0, 0.0); let br = self.s2(w, h); let ir = Rect::from_min_max(tl, br);
        let edge = self.m.edge_color();
        painter.add(egui::epaint::Shadow { offset: [0, 0], blur: 20, spread: 0, color: rgba(15, 23, 42, 0.3) }.as_shape(ir, CornerRadius::ZERO));
        painter.rect_filled(ir, 0.0, c32(edge));
        if let Some(tex) = &self.tex {
            let mut mesh = Mesh::with_texture(tex.id());
            if self.m.angle != 0.0 {
                let th = self.m.angle.to_radians() as f32; let c = ir.center();
                let r = |q: Pos2| { let d = rotv(pos2(q.x - c.x, q.y - c.y), th); pos2(c.x + d.x, c.y + d.y) };
                let pts = [r(ir.left_top()), r(ir.right_top()), r(ir.right_bottom()), r(ir.left_bottom())]; let uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
                for (k, q) in pts.iter().enumerate() { mesh.vertices.push(egui::epaint::Vertex { pos: *q, uv: uv[k], color: Color32::WHITE }); }
                mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
            } else { mesh.add_rect_with_uv(ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
            painter.add(Shape::mesh(mesh));
        }
        let _ = z;
        // lanes, bands
        if self.m.show_lanes && !self.m.lanes.is_empty() { self.draw_lanes(painter, p); }
        if self.m.show_bands && !self.m.bands.is_empty() { self.draw_bands(painter); }
        if self.m.show_labels { self.draw_lane_labels(ui, painter); }
        let ids: Vec<u32> = self.m.annos.iter().map(|a| a.id).collect();
        for id in ids { if self.editing == Some((EditKind::Anno, id)) { continue; } self.draw_anno(ui, painter, id); }
        self.draw_selection(painter);
        if let Some(c) = self.m.crop { self.draw_crop(painter, c); }
        if let Some(l) = self.m.level_line { painter.line_segment([self.s2(l.x1, l.y1), self.s2(l.x2, l.y2)], Stroke::new(2.0_f32, Color32::from_rgb(0xff, 0x3b, 0x6b))); }
    }

    fn draw_lanes(&self, painter: &egui::Painter, _p: &Palette) {
        let order = self.m.lane_order();
        for (i, l) in order.iter().enumerate() {
            let sel = self.m.lane_sel == Some(l.id);
            let r = Rect::from_min_max(self.s2(l.x, l.y0), self.s2(l.x + l.w, l.y1));
            painter.rect_filled(r, 0.0, if sel { rgba(152, 198, 195, 0.30) } else { rgba(152, 198, 195, 0.14) });
            let st = Stroke::new(if sel { 2.0 } else { 1.2_f32 }, if sel { LANE_D } else { rgba(79, 133, 130, 0.95) });
            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            if sel { painter.add(Shape::line(pts.to_vec(), st)); } else { painter.extend(Shape::dashed_line(&pts, st, 5.0, 4.0)); }
            let (ph, pw) = (19.0f32, 26.0f32.max(r.width().min(90.0)));
            let pill = Rect::from_min_size(pos2(r.center().x - pw / 2.0, r.min.y + 3.0), vec2(pw, ph));
            painter.rect_filled(pill, CornerRadius::same(5), if sel { LANE_D } else { rgba(79, 133, 130, 0.92) });
            painter.text(pill.center() + vec2(0.0, 0.5), Align2::CENTER_CENTER, format!("{}", i + 1), theme::bold(11.0), Color32::WHITE);
            if sel {
                let my = (r.min.y + r.max.y) / 2.0;
                for q in [pos2(r.min.x, my), pos2(r.max.x, my), pos2(r.center().x, r.max.y), pos2(r.center().x, r.min.y + 3.0 + ph + 8.0)] {
                    let hr = Rect::from_center_size(q, vec2(9.0, 9.0)); painter.rect(hr, CornerRadius::ZERO, Color32::WHITE, Stroke::new(1.5_f32, LANE_D), StrokeKind::Middle);
                }
            }
        }
    }
    fn draw_bands(&self, painter: &egui::Painter) {
        for b in &self.m.bands {
            let Some(l) = self.m.lane(b.lane) else { continue }; let sel = self.m.band_sel == Some(b.id);
            let r = Rect::from_min_max(self.s2(l.x, b.y0), self.s2(l.x + l.w, b.y1));
            painter.rect_filled(r, 0.0, if sel { rgba(232, 89, 12, 0.28) } else { rgba(232, 89, 12, 0.12) });
            let col = if sel { Color32::from_rgb(0xc2, 0x41, 0x0c) } else { BAND }; let st = Stroke::new(if sel { 2.0 } else { 1.2_f32 }, col);
            painter.rect_stroke(r, 0.0, st, StrokeKind::Middle);
            let y = self.s2(0.0, b.yc).y; painter.line_segment([pos2(r.min.x - 4.0, y), pos2(r.min.x, y)], st); painter.line_segment([pos2(r.max.x, y), pos2(r.max.x + 4.0, y)], st);
        }
    }

    /// Text drawn rotated by `ang` (radians, clockwise on screen) about `origin`; `off` is the galley's top-left in the unrotated frame.
    fn put_text(&self, painter: &egui::Painter, origin: Pos2, off: Pos2, ang: f32, galley: std::sync::Arc<egui::Galley>) {
        let d = rotv(off, ang); painter.add(Shape::Text(TextShape::new(pos2(origin.x + d.x, origin.y + d.y), galley, Color32::WHITE).with_angle(ang)));
    }
    fn anno_font(&self, a: &Anno) -> egui::FontId {
        let sz = (a.size * self.zoom).max(1.0) as f32;
        match a.font { Font::Mono => theme::mono(sz), _ => if a.bold { theme::bold(sz) } else { theme::font(sz) } }
    }
    fn lane_label_style(&self) -> (f64, f64, Rgb) { let (ds, _) = self.m.defaults(); let ls = &self.m.lane_style; (if ls.size > 0.0 { ls.size } else { ds }, ls.rot, ls.color.unwrap_or_else(|| self.m.ink_auto())) }
    fn draw_lane_labels(&self, ui: &Ui, painter: &egui::Painter) {
        if self.m.lanes.is_empty() { return; }
        let (size, rot, color) = self.lane_label_style(); let top = self.m.lanes.iter().map(|l| l.y0).fold(f64::MAX, f64::min); let gap = size * 0.45;
        let _ = ui; let sz = (size * self.zoom).max(1.0) as f32;
        for l in &self.m.lanes {
            if l.label.is_empty() || self.editing == Some((EditKind::Lane, l.id)) { continue; }
            let g = painter.layout_no_wrap(l.label.clone(), theme::bold(sz), c32(color));
            let o = self.s2(l.x + l.w / 2.0, top - gap); let ang = -(rot as f32).to_radians();
            if rot == 0.0 { self.put_text(painter, o, pos2(-g.size().x / 2.0, -g.size().y / 2.0 - sz * 0.6), 0.0, g); } else { self.put_text(painter, o, pos2(0.0, -g.size().y / 2.0), ang, g); }
        }
    }
    fn draw_anno(&mut self, ui: &Ui, painter: &egui::Painter, id: u32) {
        let Some(a) = self.m.anno(id).cloned() else { return };
        let z = self.zoom as f32; let col = c32(a.color); let w = (a.width as f32 * z).max(1.0);
        match a.kind {
            Kind::Text => {
                if a.text.is_empty() { return; }
                let font = self.anno_font(&a); let lines: Vec<&str> = a.text.split('\n').collect();
                let gs: Vec<_> = lines.iter().map(|l| painter.layout_no_wrap((*l).to_owned(), font.clone(), col)).collect();
                let tw = gs.iter().map(|g| g.size().x).fold(0.0, f32::max); let lh = (a.size as f32 * 1.2) * z; let th = lh * lines.len() as f32;
                let wimg = (tw / z) as f64; if (wimg - a.tw).abs() > 0.01 { if let Some(m) = self.m.anno_mut(id) { m.tw = wimg.max(a.size * 0.6); } }
                let (gw, gh, cx, cy) = text_geom(&Anno { tw: wimg.max(a.size * 0.6), ..a.clone() }); let _ = (gw, gh);
                let c = self.s2(cx, cy); let ang = a.rot.to_radians() as f32; let (hw, hh) = (tw.max(a.size as f32 * 0.6 * z) / 2.0, th / 2.0);
                let opp = contrast(a.color);
                if a.tbg == Tbg::Box { let pd = a.size as f32 * 0.18 * z; let q: Vec<Pos2> = [(-hw - pd, -hh - pd * 0.4), (hw + pd, -hh - pd * 0.4), (hw + pd, hh + pd * 0.4), (-hw - pd, hh + pd * 0.4)].iter().map(|(x, y)| { let d = rotv(pos2(*x, *y), ang); pos2(c.x + d.x, c.y + d.y) }).collect(); painter.add(Shape::convex_polygon(q, opp.gamma_multiply(0.72), Stroke::NONE)); }
                for (i, l) in lines.iter().enumerate() {
                    let g = &gs[i]; let x = match a.align { Align::Left => -hw, Align::Center => -g.size().x / 2.0, Align::Right => hw - g.size().x }; let y = -hh + lh * i as f32 + lh / 2.0 - g.size().y / 2.0;
                    if a.tbg == Tbg::Halo { let hg = painter.layout_no_wrap((*l).to_owned(), font.clone(), opp); let r = (a.size as f32 * 0.11 * z).max(1.0); for k in 0..8 { let t = k as f32 * std::f32::consts::FRAC_PI_4; self.put_text(painter, c, pos2(x + r * t.cos(), y + r * t.sin()), ang, hg.clone()); } }
                    self.put_text(painter, c, pos2(x, y), ang, g.clone());
                }
            }
            Kind::Line | Kind::Arrow => {
                let (mut p1, mut p2) = (self.s2(a.x1, a.y1), self.s2(a.x2, a.y2)); let (q1, q2) = (p1, p2);
                let ang = (p2.y - p1.y).atan2(p2.x - p1.x); let hl = (8.0f32).max(w * 4.5); let hw = hl * 0.42; let len = (p2 - p1).length();
                let heads = a.kind == Kind::Arrow && len > hl * 0.8;
                if heads { if matches!(a.head, Head::End | Head::Both) { p2 = pos2(p2.x - ang.cos() * hl * 0.85, p2.y - ang.sin() * hl * 0.85); } if matches!(a.head, Head::Start | Head::Both) { p1 = pos2(p1.x + ang.cos() * hl * 0.85, p1.y + ang.sin() * hl * 0.85); } }
                let st = Stroke::new(w, col);
                if a.dash { painter.extend(Shape::dashed_line(&[p1, p2], st, w * 3.0, w * 2.2)); } else { painter.line_segment([p1, p2], st); painter.circle_filled(p1, w / 2.0, col); painter.circle_filled(p2, w / 2.0, col); }
                let head = |at: Pos2, ang: f32| { let b = pos2(at.x - hl * ang.cos(), at.y - hl * ang.sin()); painter.add(Shape::convex_polygon(vec![at, pos2(b.x + hw * ang.sin(), b.y - hw * ang.cos()), pos2(b.x - hw * ang.sin(), b.y + hw * ang.cos())], col, Stroke::NONE)); };
                if heads { if matches!(a.head, Head::End | Head::Both) { head(q2, ang); } if matches!(a.head, Head::Start | Head::Both) { head(q1, ang + std::f32::consts::PI); } }
            }
            Kind::Rect | Kind::Ellipse => {
                let r = Rect::from_min_max(self.s2(a.x, a.y), self.s2(a.x + a.w, a.y + a.h)); let st = Stroke::new(w, col);
                let fill = a.fill.map(|f| c32(f).gamma_multiply(a.fill_alpha as f32));
                if a.kind == Kind::Rect {
                    if let Some(f) = fill { painter.rect_filled(r, 0.0, f); }
                    if a.dash { let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()]; painter.extend(Shape::dashed_line(&pts, st, w * 3.0, w * 2.2)); } else { crate::icons::round_closed(painter, &[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], st); } // `lineJoin = 'round'`
                } else {
                    let c = r.center(); let (rx, ry) = (r.width() / 2.0, r.height() / 2.0);
                    let pts: Vec<Pos2> = (0..=96).map(|k| { let t = std::f32::consts::TAU * k as f32 / 96.0; pos2(c.x + rx * t.cos(), c.y + ry * t.sin()) }).collect();
                    if let Some(f) = fill { painter.add(Shape::convex_polygon(pts.clone(), f, Stroke::NONE)); }
                    if a.dash { painter.extend(Shape::dashed_line(&pts, st, w * 3.0, w * 2.2)); } else { painter.add(Shape::line(pts, st)); }
                }
            }
        }
        let _ = ui;
    }
    fn handles_of(&self, a: &Anno) -> Vec<(String, f64, f64)> {
        match a.kind {
            Kind::Line | Kind::Arrow => vec![("p1".into(), a.x1, a.y1), ("p2".into(), a.x2, a.y2)],
            Kind::Rect | Kind::Ellipse => { let (x, y, w, h) = (a.x, a.y, a.w, a.h); [("nw", x, y), ("n", x + w / 2.0, y), ("ne", x + w, y), ("e", x + w, y + h / 2.0), ("se", x + w, y + h), ("s", x + w / 2.0, y + h), ("sw", x, y + h), ("w", x, y + h / 2.0)].iter().map(|(i, x, y)| (i.to_string(), *x, *y)).collect() }
            Kind::Text => {
                let c = self.text_corners(a); let (_, h, cx, cy) = text_geom(a); let r = a.rot.to_radians(); let off = 26.0 / self.zoom;
                let rp = rot_pt(cx, cy - h / 2.0 - a.size * 0.15 - off, cx, cy, r);
                vec![("nw".into(), c[0].0, c[0].1), ("ne".into(), c[1].0, c[1].1), ("se".into(), c[2].0, c[2].1), ("sw".into(), c[3].0, c[3].1), ("rot".into(), rp.0, rp.1)]
            }
        }
    }
    fn text_corners(&self, a: &Anno) -> [(f64, f64); 4] {
        let (w, h, cx, cy) = text_geom(a); let r = a.rot.to_radians(); let pd = a.size * 0.15;
        [(a.x - pd, a.y - pd), (a.x + w + pd, a.y - pd), (a.x + w + pd, a.y + h + pd), (a.x - pd, a.y + h + pd)].map(|(x, y)| rot_pt(x, y, cx, cy, r))
    }
    fn draw_selection(&self, painter: &egui::Painter) {
        let Some(a) = self.m.sel.and_then(|id| self.m.anno(id)) else { return };
        let st = Stroke::new(1.5_f32, LANE_D);
        match a.kind {
            Kind::Text => { let mut pts: Vec<Pos2> = self.text_corners(a).iter().map(|q| self.s2(q.0, q.1)).collect(); pts.push(pts[0]); painter.extend(Shape::dashed_line(&pts, st, 4.0, 3.0)); }
            Kind::Rect | Kind::Ellipse => { let r = Rect::from_min_max(self.s2(a.x, a.y), self.s2(a.x + a.w, a.y + a.h)); let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()]; painter.extend(Shape::dashed_line(&pts, st, 4.0, 3.0)); }
            _ => painter.extend(Shape::dashed_line(&[self.s2(a.x1, a.y1), self.s2(a.x2, a.y2)], st, 4.0, 3.0)),
        }
        for (id, x, y) in self.handles_of(a) {
            let q = self.s2(x, y);
            if id == "rot" || id == "p1" || id == "p2" { painter.circle_filled(q, 5.0, Color32::WHITE); painter.circle_stroke(q, 5.0, st); }
            else { painter.rect(Rect::from_center_size(q, vec2(8.5, 8.5)), CornerRadius::ZERO, Color32::WHITE, st, StrokeKind::Middle); }
        }
    }
    fn crop_handles(c: &CropRect) -> Vec<(&'static str, f64, f64)> { let (x, y, w, h) = (c.x, c.y, c.w, c.h); vec![("nw", x, y), ("n", x + w / 2.0, y), ("ne", x + w, y), ("e", x + w, y + h / 2.0), ("se", x + w, y + h), ("s", x + w / 2.0, y + h), ("sw", x, y + h), ("w", x, y + h / 2.0)] }
    fn draw_crop(&self, painter: &egui::Painter, c: CropRect) {
        let im = self.m.img.as_ref().unwrap(); let full = Rect::from_min_max(self.s2(0.0, 0.0), self.s2(im.w as f64, im.h as f64)); let r = Rect::from_min_max(self.s2(c.x, c.y), self.s2(c.x + c.w, c.y + c.h));
        let sh = rgba(15, 23, 42, 0.55);
        painter.rect_filled(Rect::from_min_max(full.min, pos2(full.max.x, r.min.y)), 0.0, sh); painter.rect_filled(Rect::from_min_max(pos2(full.min.x, r.max.y), full.max), 0.0, sh);
        painter.rect_filled(Rect::from_min_max(pos2(full.min.x, r.min.y), pos2(r.min.x, r.max.y)), 0.0, sh); painter.rect_filled(Rect::from_min_max(pos2(r.max.x, r.min.y), pos2(full.max.x, r.max.y)), 0.0, sh);
        painter.rect_stroke(r, 0.0, Stroke::new(1.5_f32, Color32::WHITE), StrokeKind::Middle);
        let th = Stroke::new(1.0_f32, rgba(255, 255, 255, 0.5));
        for i in 1..3 { let f = i as f32 / 3.0; painter.line_segment([pos2(r.min.x + r.width() * f, r.min.y), pos2(r.min.x + r.width() * f, r.max.y)], th); painter.line_segment([pos2(r.min.x, r.min.y + r.height() * f), pos2(r.max.x, r.min.y + r.height() * f)], th); }
        for (_, x, y) in Self::crop_handles(&c) { painter.rect(Rect::from_center_size(self.s2(x, y), vec2(10.0, 10.0)), CornerRadius::ZERO, Color32::WHITE, Stroke::new(1.5_f32, LANE_D), StrokeKind::Middle); }
    }

    /* ---------- hit testing ---------- */
    fn hit_test(&self, pos: Pos2, p: (f64, f64)) -> Option<Hit> {
        let z = self.zoom; let tol_px: f64 = 7.0;
        if let Some(sa) = self.m.sel.and_then(|id| self.m.anno(id)) { for (id, x, y) in self.handles_of(sa) { if self.s2(x, y).distance(pos) <= 9.0 { return Some(Hit::AHandle(id, sa.id)); } } }
        for a in self.m.annos.iter().rev() { if self.hit_anno(a, p) { return Some(Hit::Anno(a.id)); } }
        if self.m.show_lanes {
            let mut best: Option<(&'static str, u32)> = None; let mut bd = 1e9;
            for l in &self.m.lanes {
                let tol = tol_px.min(f64::max(2.5, l.w * z * 0.22)) / z; let in_y = p.1 >= l.y0 - tol && p.1 <= l.y1 + tol; let in_x = p.0 >= l.x - tol && p.0 <= l.x + l.w + tol;
                let mut cand = vec![]; if in_y { cand.push(("lane-l", (p.0 - l.x).abs())); cand.push(("lane-r", (p.0 - l.x - l.w).abs())); } if in_x { cand.push(("lane-t", (p.1 - l.y0).abs())); cand.push(("lane-b", (p.1 - l.y1).abs())); }
                for (k, d) in cand { if d <= tol && d < bd { bd = d; best = Some((k, l.id)); } }
            }
            if let Some((k, id)) = best { return Some(Hit::Lane(k, id)); }
            for l in &self.m.lanes { if p.0 >= l.x && p.0 <= l.x + l.w && p.1 >= l.y0 && p.1 <= l.y0 + 24.0 / z { return Some(Hit::Lane("lane", l.id)); } }
        }
        if self.m.show_bands {
            let tol = 5.0 / z;
            for b in &self.m.bands { let Some(l) = self.m.lane(b.lane) else { continue }; if p.0 < l.x || p.0 > l.x + l.w { continue; } if (p.1 - b.y0).abs() <= tol { return Some(Hit::Band("band-t", b.id)); } if (p.1 - b.y1).abs() <= tol { return Some(Hit::Band("band-b", b.id)); } }
            for b in &self.m.bands { if let Some(l) = self.m.lane(b.lane) { if p.0 >= l.x && p.0 <= l.x + l.w && p.1 >= b.y0 && p.1 <= b.y1 { return Some(Hit::Band("band", b.id)); } } }
        }
        if self.m.show_lanes { for l in self.m.lanes.iter().rev() { if p.0 >= l.x && p.0 <= l.x + l.w && p.1 >= l.y0 && p.1 <= l.y1 { return Some(Hit::Lane("lane", l.id)); } } }
        None
    }
    fn hit_anno(&self, a: &Anno, p: (f64, f64)) -> bool {
        let z = self.zoom; let tol = 6.0 / z;
        let seg = |px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64| { let (dx, dy) = (x2 - x1, y2 - y1); let l2 = dx * dx + dy * dy; let t = if l2 > 0.0 { (((px - x1) * dx + (py - y1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 }; (px - (x1 + t * dx)).hypot(py - (y1 + t * dy)) };
        match a.kind {
            Kind::Text => { let (w, h, cx, cy) = text_geom(a); let r = rot_pt(p.0, p.1, cx, cy, -a.rot.to_radians()); let pd = a.size * 0.15 + 2.0 / z; r.0 >= a.x - pd && r.0 <= a.x + w + pd && r.1 >= a.y - pd && r.1 <= a.y + h + pd }
            Kind::Line | Kind::Arrow => seg(p.0, p.1, a.x1, a.y1, a.x2, a.y2) <= tol.max(a.width / 2.0 + 3.0 / z),
            Kind::Rect => { let inx = p.0 >= a.x && p.0 <= a.x + a.w && p.1 >= a.y && p.1 <= a.y + a.h; if a.fill.is_some() && inx { return true; } let t = tol.max(a.width / 2.0 + 2.0 / z);
                if inx { p.0 - a.x < t || a.x + a.w - p.0 < t || p.1 - a.y < t || a.y + a.h - p.1 < t } else { p.0 >= a.x - t && p.0 <= a.x + a.w + t && p.1 >= a.y - t && p.1 <= a.y + a.h + t } }
            Kind::Ellipse => { let (rx, ry) = (a.w / 2.0, a.h / 2.0); if rx < 1.0 || ry < 1.0 { return false; } let d = ((p.0 - a.x - rx) / rx).hypot((p.1 - a.y - ry) / ry); if a.fill.is_some() && d <= 1.0 { return true; } (d - 1.0).abs() <= tol.max(a.width / 2.0 + 2.0 / z) / rx.min(ry) }
        }
    }
    fn cursor_for(h: &Option<Hit>) -> egui::CursorIcon {
        use egui::CursorIcon as C;
        match h { None => C::Default, Some(Hit::AHandle(id, _)) => match id.as_str() { "rot" => C::Grab, "n" | "s" => C::ResizeVertical, "e" | "w" => C::ResizeHorizontal, "nw" | "se" => C::ResizeNwSe, "ne" | "sw" => C::ResizeNeSw, _ => C::Crosshair },
            Some(Hit::Anno(_)) | Some(Hit::Band("band", _)) | Some(Hit::Lane("lane", _)) => C::Move, Some(Hit::Lane("lane-l", _)) | Some(Hit::Lane("lane-r", _)) => C::ResizeHorizontal, Some(Hit::Lane(..)) | Some(Hit::Band(..)) => C::ResizeVertical }
    }

    /* ---------- the pointer ---------- */
    fn pointer(&mut self, ui: &mut Ui, resp: &Response) {
        let (pos, pressed, down, released, mods, scroll, zoomd, middle, secondary) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released(), i.modifiers, i.smooth_scroll_delta, i.zoom_delta(),
            i.pointer.button_pressed(egui::PointerButton::Middle), i.pointer.button_pressed(egui::PointerButton::Secondary)));
        let space = ui.input(|i| i.key_down(Key::Space)) && !ui.ctx().wants_keyboard_input();
        let over = resp.hovered();
        if over {
            if scroll.y != 0.0 || zoomd != 1.0 { if let Some(pp) = pos { let r = (pp.x - self.vp.min.x) as f64; let s = (pp.y - self.vp.min.y) as f64; let f = (scroll.y as f64 * 0.0016).exp() * zoomd as f64; self.zoom_at(f, Some((r, s))); } }
            if let Some(pp) = pos { let q = self.i2(pp); self.cursor_img = Some(q); }
        } else if self.drag.is_none() { self.cursor_img = None; }
        let Some(pos) = pos else { return };
        let p = self.i2(pos); let shift = mods.shift;
        let tool = self.m.tool;
        // press
        if over && (pressed || middle || secondary) && self.drag.is_none() {
            if self.editing.is_some() { self.commit_edit(); }
            if middle || secondary || space || tool == Tool::Pan { self.drag = Some(Drag::Pan { ox: pos.x - self.pan.0 as f32, oy: pos.y - self.pan.1 as f32 }); }
            else if pressed { self.press(ui, pos, p, tool, shift, mods.alt); }
        }
        // move
        if let Some(d) = self.drag.clone() { if down || matches!(d, Drag::Pan { .. }) && ui.input(|i| i.pointer.any_down()) { self.drag_move(pos, p, d, shift); } }
        // release
        if self.drag.is_some() && (released || !ui.input(|i| i.pointer.any_down())) { self.end_drag(pos, p); }
        if over && resp.double_clicked() && tool == Tool::Select { self.double_click(p); }
        // cursor
        if self.drag.is_none() && over {
            let cur = match tool { Tool::Select if !space => Self::cursor_for(&self.hit_test(pos, p)), Tool::Pan => egui::CursorIcon::Grab, Tool::Select => egui::CursorIcon::Grab, _ => egui::CursorIcon::Crosshair };
            ui.ctx().set_cursor_icon(cur);
        } else if matches!(self.drag, Some(Drag::Pan { .. })) { ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing); }
        // the level tool waits for a second click
        if let Some(l) = self.m.level_line.as_mut() { if l.pending && self.drag.is_none() { l.x2 = p.0; l.y2 = p.1; } }
    }

    fn press(&mut self, ui: &Ui, pos: Pos2, p: (f64, f64), tool: Tool, shift: bool, alt: bool) {
        let z = self.zoom;
        match tool {
            Tool::Text => { self.m.push_undo(); let mut a = self.m.new_anno(Kind::Text); a.x = p.0; a.y = p.1; let id = a.id; self.m.annos.push(a); self.m.sel = Some(id); self.m.lane_sel = None; self.m.set_tool(Tool::Select); self.start_edit(EditKind::Anno, id); }
            Tool::Arrow | Tool::Line | Tool::Rect | Tool::Ellipse => {
                self.m.push_undo(); let k = match tool { Tool::Arrow => Kind::Arrow, Tool::Line => Kind::Line, Tool::Rect => Kind::Rect, _ => Kind::Ellipse };
                let mut a = self.m.new_anno(k); if matches!(k, Kind::Line | Kind::Arrow) { a.x1 = p.0; a.y1 = p.1; a.x2 = p.0; a.y2 = p.1; } else { a.x = p.0; a.y = p.1; }
                let id = a.id; self.m.annos.push(a); self.m.sel = Some(id); self.m.lane_sel = None; self.m.band_sel = None; self.drag = Some(Drag::Draw { id, sx: p.0, sy: p.1 });
            }
            Tool::Level => {
                if let Some(l) = self.m.level_line { if l.pending { let mut l = l; l.x2 = p.0; l.y2 = p.1; let t = self.m.finish_level(l, z); self.toast(t); self.m.set_tool(Tool::Select); return; } }
                self.m.level_line = Some(LevelLine { x1: p.0, y1: p.1, x2: p.0, y2: p.1, pending: false }); self.drag = Some(Drag::Level { sx: pos.x, sy: pos.y });
            }
            Tool::Band => { if let Err(e) = self.m.add_band_at(p.0, p.1) { self.toast(e); } }
            Tool::Crop => {
                if let Some(c) = self.m.crop {
                    if let Some((id, _, _)) = Self::crop_handles(&c).into_iter().find(|(_, x, y)| self.s2(*x, *y).distance(pos) <= 10.0) { self.drag = Some(Drag::CropHandle { id: id.into(), orig: c }); return; }
                    if p.0 >= c.x && p.0 <= c.x + c.w && p.1 >= c.y && p.1 <= c.y + c.h { self.drag = Some(Drag::CropMove { orig: c, sx: p.0, sy: p.1 }); return; }
                }
                let im = self.m.img.clone().unwrap(); let (x, y) = (p.0.clamp(0.0, im.w as f64), p.1.clamp(0.0, im.h as f64));
                self.m.crop = Some(CropRect { x, y, w: 0.0, h: 0.0 }); self.drag = Some(Drag::CropNew { sx: x, sy: y });
            }
            Tool::Select => {
                let h = self.hit_test(pos, p); let _ = ui;
                match h {
                    None => { self.m.sel = None; self.m.lane_sel = None; self.m.band_sel = None; }
                    Some(Hit::AHandle(id, aid)) => { let orig = self.m.anno(aid).cloned().unwrap(); self.drag = Some(Drag::AHandle { id, aid, orig, sx: p.0, sy: p.1, moved: false }); }
                    Some(Hit::Anno(id)) => { if self.m.sel != Some(id) { self.m.select_anno(Some(id)); } let orig = self.m.anno(id).cloned().unwrap(); self.drag = Some(Drag::AMove { id, orig, sx: p.0, sy: p.1, moved: false }); }
                    Some(Hit::Lane(k, id)) => { if self.m.lane_sel != Some(id) || self.m.sel.is_some() { self.m.select_lane(Some(id)); } self.drag = Some(Drag::Lane { kind: k.into(), id, origs: self.m.lanes.clone(), sx: p.0, sy: p.1, moved: false, all: self.m.group != shift, alt, shift }); }
                    Some(Hit::Band(k, id)) => { self.m.select_band(Some(id)); let orig = self.m.bands.iter().find(|b| b.id == id).cloned().unwrap(); self.drag = Some(Drag::Band { kind: k.into(), id, orig, sy: p.1, moved: false }); }
                }
            }
            Tool::Pan => {}
        }
    }

    fn drag_move(&mut self, pos: Pos2, p: (f64, f64), d: Drag, shift: bool) {
        let z = self.zoom; let pi = std::f64::consts::PI;
        match d {
            Drag::Pan { ox, oy } => { self.pan = ((pos.x - ox) as f64, (pos.y - oy) as f64); self.fitted = false; }
            Drag::Draw { id, sx, sy } => {
                if let Some(a) = self.m.anno_mut(id) {
                    if matches!(a.kind, Kind::Line | Kind::Arrow) {
                        let (mut x, mut y) = p; if shift { let ang = ((y - sy).atan2(x - sx) / (pi / 4.0)).round() * pi / 4.0; let r = (x - sx).hypot(y - sy); x = sx + r * ang.cos(); y = sy + r * ang.sin(); }
                        a.x2 = x; a.y2 = y;
                    } else {
                        let (mut w, mut h) = (p.0 - sx, p.1 - sy); if shift { let m = w.abs().max(h.abs()); w = if w < 0.0 { -m } else { m }; h = if h < 0.0 { -m } else { m }; }
                        a.x = sx.min(sx + w); a.y = sy.min(sy + h); a.w = w.abs(); a.h = h.abs();
                    }
                }
            }
            Drag::AMove { id, orig, sx, sy, moved } => {
                let (dx, dy) = (p.0 - sx, p.1 - sy); if !moved && dx.hypot(dy) * z < 3.0 { return; }
                if !moved { self.push_undo_with(id, &orig); if let Some(Drag::AMove { moved, .. }) = &mut self.drag { *moved = true; } }
                if let Some(a) = self.m.anno_mut(id) { if matches!(a.kind, Kind::Line | Kind::Arrow) { a.x1 = orig.x1 + dx; a.y1 = orig.y1 + dy; a.x2 = orig.x2 + dx; a.y2 = orig.y2 + dy; } else { a.x = orig.x + dx; a.y = orig.y + dy; } }
            }
            Drag::AHandle { id, aid, orig, sx, sy, moved } => {
                if !moved { self.push_undo_with(aid, &orig); if let Some(Drag::AHandle { moved, .. }) = &mut self.drag { *moved = true; } }
                let Some(a) = self.m.anno_mut(aid) else { return };
                match a.kind {
                    Kind::Line | Kind::Arrow => {
                        let (mut x, mut y) = p; let (fx, fy) = if id == "p1" { (orig.x2, orig.y2) } else { (orig.x1, orig.y1) };
                        if shift { let ang = ((y - fy).atan2(x - fx) / (pi / 4.0)).round() * pi / 4.0; let r = (x - fx).hypot(y - fy); x = fx + r * ang.cos(); y = fy + r * ang.sin(); }
                        if id == "p1" { a.x1 = x; a.y1 = y; } else { a.x2 = x; a.y2 = y; }
                    }
                    Kind::Rect | Kind::Ellipse => {
                        let (mut x0, mut y0, mut x1, mut y1) = (orig.x, orig.y, orig.x + orig.w, orig.y + orig.h);
                        if id.contains('w') { x0 = p.0; } if id.contains('e') { x1 = p.0; } if id.contains('n') { y0 = p.1; } if id.contains('s') { y1 = p.1; }
                        if shift && id.len() == 2 { let (w, h) = (x1 - x0, y1 - y0); let m = w.abs().max(h.abs()); if id.contains('w') { x0 = x1 - if w < 0.0 { -m } else { m }; } else { x1 = x0 + if w < 0.0 { -m } else { m }; } if id.contains('n') { y0 = y1 - if h < 0.0 { -m } else { m }; } else { y1 = y0 + if h < 0.0 { -m } else { m }; } }
                        a.x = x0.min(x1); a.y = y0.min(y1); a.w = (x1 - x0).abs(); a.h = (y1 - y0).abs();
                    }
                    Kind::Text => {
                        let (_, _, cx, cy) = text_geom(&orig);
                        if id == "rot" { let mut ang = (p.1 - cy).atan2(p.0 - cx).to_degrees() + 90.0; if shift { ang = (ang / 15.0).round() * 15.0; } if ang > 180.0 { ang -= 360.0; } a.rot = ang; }
                        else { let (s0, s1) = ((sx - cx).hypot(sy - cy), (p.0 - cx).hypot(p.1 - cy)); if s0 > 1.0 { a.size = f64::max(4.0, (orig.size * s1 / s0).round()); a.tw = 0.0; let (w2, h2, _, _) = text_geom(a); let _ = (w2, h2); a.x = orig.x + (text_geom(&orig).0 - w2) / 2.0; a.y = orig.y + (text_geom(&orig).1 - h2) / 2.0; } }
                    }
                }
            }
            Drag::Lane { kind, id, origs, sx, sy, moved, all, alt, shift } => self.drag_lane(kind, id, origs, (p.0 - sx, p.1 - sy), moved, all, alt, shift),
            Drag::Band { kind, id, orig, sy, moved } => {
                let dy = p.1 - sy; if !moved && dy.abs() * z < 2.0 { return; }
                if !moved { self.m.push_undo(); if let Some(Drag::Band { moved, .. }) = &mut self.drag { *moved = true; } }
                let Some(lane) = self.m.lane(orig.lane).cloned() else { return };
                if let Some(b) = self.m.bands.iter_mut().find(|b| b.id == id) {
                    match kind.as_str() { "band" => { let h = orig.y1 - orig.y0; b.y0 = (orig.y0 + dy).clamp(lane.y0, lane.y1 - h); b.y1 = b.y0 + h; } "band-t" => b.y0 = (orig.y0 + dy).clamp(lane.y0, b.y1 - 3.0), _ => b.y1 = (orig.y1 + dy).clamp(b.y0 + 3.0, lane.y1) }
                    b.yc = (b.y0 + b.y1) / 2.0;
                }
            }
            Drag::Level { .. } => { if let Some(l) = self.m.level_line.as_mut() { l.x2 = p.0; l.y2 = p.1; } }
            Drag::CropNew { sx, sy } => { let im = self.m.img.clone().unwrap(); let (x, y) = (p.0.clamp(0.0, im.w as f64), p.1.clamp(0.0, im.h as f64)); self.m.crop = Some(CropRect { x: sx.min(x), y: sy.min(y), w: (x - sx).abs(), h: (y - sy).abs() }); }
            Drag::CropMove { orig, sx, sy } => { let im = self.m.img.clone().unwrap(); self.m.crop = Some(CropRect { x: (orig.x + p.0 - sx).clamp(0.0, im.w as f64 - orig.w), y: (orig.y + p.1 - sy).clamp(0.0, im.h as f64 - orig.h), ..orig }); }
            Drag::CropHandle { id, orig } => {
                let im = self.m.img.clone().unwrap(); let (mut x0, mut y0, mut x1, mut y1) = (orig.x, orig.y, orig.x + orig.w, orig.y + orig.h);
                let (x, y) = (p.0.clamp(0.0, im.w as f64), p.1.clamp(0.0, im.h as f64));
                if id.contains('w') { x0 = x; } if id.contains('e') { x1 = x; } if id.contains('n') { y0 = y; } if id.contains('s') { y1 = y; }
                self.m.crop = Some(CropRect { x: x0.min(x1), y: y0.min(y1), w: (x1 - x0).abs(), h: (y1 - y0).abs() });
            }
            Drag::Hist { .. } => {}
        }
    }
    /// An undo step taken with the object still in its state from before the drag.
    fn push_undo_with(&mut self, id: u32, orig: &Anno) {
        let cur = self.m.anno(id).cloned(); if let Some(a) = self.m.anno_mut(id) { *a = orig.clone(); } self.m.push_undo(); if let (Some(c), Some(a)) = (cur, self.m.anno_mut(id)) { *a = c; }
        match &mut self.drag { Some(Drag::AMove { moved, .. }) | Some(Drag::AHandle { moved, .. }) => *moved = true, _ => {} }
    }
    #[allow(clippy::too_many_arguments)]
    fn drag_lane(&mut self, kind: String, id: u32, origs: Vec<Lane>, d: (f64, f64), moved: bool, all: bool, alt: bool, shift: bool) {
        let z = self.zoom; let (dx, dy) = d; if !moved && dx.hypot(dy) * z < 3.0 { return; }
        if !moved { let l0 = self.m.lanes.clone(); self.m.lanes = origs.clone(); self.m.push_undo(); self.m.lanes = l0; if let Some(Drag::Lane { moved, .. }) = &mut self.drag { *moved = true; } }
        let im = self.m.img.clone().unwrap(); let (w, h) = (im.w as f64, im.h as f64); let byid = |i: u32| origs.iter().find(|q| q.id == i).cloned().unwrap();
        let om = byid(id);
        match kind.as_str() {
            "lane" => { for l in &mut self.m.lanes { if all || l.id == id { let q = byid(l.id); l.x = f64::round((q.x + dx).clamp(0.0, w - q.w)); } } }
            "lane-l" | "lane-r" => {
                let (nx, nw) = if kind == "lane-l" { let nx = (om.x + dx).clamp(0.0, om.x + om.w - 4.0); (nx, om.x + om.w - nx) } else { ((om.w + dx).clamp(4.0, w - om.x), om.x) };
                let (x, wd) = if kind == "lane-l" { (nx, nw) } else { (nw, nx) };
                let link = self.m.link_w != shift;
                for l in &mut self.m.lanes { if l.id == id { l.x = f64::round(x); l.w = f64::round(wd); } else if link { let q = byid(l.id); let c = q.x + q.w / 2.0; l.w = f64::round(wd); l.x = f64::round((c - wd / 2.0).clamp(0.0, w - wd)); } }
            }
            _ => { let every = !alt; for l in &mut self.m.lanes { if every || l.id == id { let q = byid(l.id); if kind == "lane-t" { l.y0 = f64::round((q.y0 + dy).clamp(0.0, q.y1 - 10.0)); } else { l.y1 = f64::round((q.y1 + dy).clamp(q.y0 + 10.0, h)); } } } }
        }
    }
    fn end_drag(&mut self, pos: Pos2, p: (f64, f64)) {
        let Some(d) = self.drag.take() else { return }; let z = self.zoom; let _ = p;
        match d {
            Drag::Draw { id, .. } => {
                let tiny = match self.m.anno_mut(id) { Some(a) => { if matches!(a.kind, Kind::Line | Kind::Arrow) { (a.x2 - a.x1).hypot(a.y2 - a.y1) * z < 6.0 } else { if a.w < 0.0 { a.x += a.w; a.w = -a.w; } if a.h < 0.0 { a.y += a.h; a.h = -a.h; } a.w * z < 6.0 && a.h * z < 6.0 } } None => false };
                if tiny { self.m.annos.retain(|a| a.id != id); self.m.sel = None; self.m.pop_undo(); }
                self.m.set_tool(Tool::Select);
            }
            Drag::Level { sx, sy } => {
                let l = self.m.level_line.unwrap();
                if (pos.x - sx).hypot(pos.y - sy) < 8.0 { self.m.level_line = Some(LevelLine { x2: l.x1, y2: l.y1, pending: true, ..l }); self.toast("Now click the second point on the same feature"); }
                else { let t = self.m.finish_level(l, z); self.toast(t); self.m.set_tool(Tool::Select); }
            }
            Drag::Lane { moved: true, .. } => { let ids = self.m.all_lane_ids(); self.m.lane_changed(&ids); }
            Drag::Band { id, moved: true, .. } => { if let Some(i) = self.m.bands.iter().position(|b| b.id == id) { self.m.recompute_band(i); } self.m.update_pcts(); }
            Drag::CropNew { .. } | Drag::CropHandle { .. } | Drag::CropMove { .. } if self.m.crop.is_some_and(|c| c.w < 4.0 || c.h < 4.0) => { self.m.crop = None; }
            _ => {}
        }
    }
    fn double_click(&mut self, p: (f64, f64)) {
        let h = self.hit_test(pos2(self.s2(p.0, p.1).x, self.s2(p.0, p.1).y), p); let Some(im) = self.m.img.clone() else { return };
        match h {
            Some(Hit::Anno(id)) | Some(Hit::AHandle(_, id)) if self.m.anno(id).is_some_and(|a| a.kind == Kind::Text) => { self.m.push_undo(); self.start_edit(EditKind::Anno, id); }
            Some(Hit::Lane(_, id)) => { self.m.select_lane(Some(id)); self.start_edit(EditKind::Lane, id); }
            None if p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= im.w as f64 && p.1 <= im.h as f64 => self.m.add_lane(Some(p.0)),
            _ => {}
        }
    }

    /* ---------- the inline text editor ---------- */
    fn start_edit(&mut self, k: EditKind, id: u32) {
        self.edit_buf = match k { EditKind::Anno => self.m.anno(id).map(|a| a.text.clone()).unwrap_or_default(), EditKind::Lane => self.m.lane(id).map(|l| l.label.clone()).unwrap_or_default() };
        self.editing = Some((k, id)); self.edit_focus = true;
    }
    fn commit_edit(&mut self) {
        let Some((k, id)) = self.editing.take() else { return };
        match k {
            EditKind::Anno => { if let Some(a) = self.m.anno_mut(id) { a.text = self.edit_buf.clone(); a.tw = 0.0; } if self.m.anno(id).is_some_and(|a| a.text.trim().is_empty()) { self.m.annos.retain(|a| a.id != id); if self.m.sel == Some(id) { self.m.sel = None; } } }
            EditKind::Lane => { let t = self.edit_buf.trim().to_string(); if let Some(l) = self.m.lanes.iter_mut().find(|l| l.id == id) { l.label = t; } }
        }
        self.m.mark_dirty();
    }
    fn text_editor(&mut self, ui: &mut Ui) {
        let Some((k, id)) = self.editing.clone() else { return };
        let z = self.zoom as f32; let p = pal(ui.ctx());
        let (pos, size, w) = match k {
            EditKind::Anno => { let Some(a) = self.m.anno(id) else { self.editing = None; return }; (self.s2(a.x, a.y) - vec2(2.0, 2.0), (a.size as f32 * z).max(8.0), 200.0f32.max(a.tw as f32 * z + 14.0)) }
            EditKind::Lane => { let Some(l) = self.m.lane(id) else { self.editing = None; return }; let (sz, _, _) = self.lane_label_style(); let top = self.m.lanes.iter().map(|q| q.y0).fold(f64::MAX, f64::min); let s = (sz as f32 * z).max(8.0);
                (self.s2(l.x + l.w / 2.0, top) + vec2(-70.0, -(sz as f32 * 0.45 * z) - s * 1.3), s, 140.0) }
        };
        let mut done = false;
        egui::Area::new(Id::new("gi-editor")).fixed_pos(pos).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::NONE.fill(rgba(255, 255, 255, 0.88)).stroke(Stroke::new(1.5_f32, p.accent)).show(ui, |ui| {
                let te = egui::TextEdit::multiline(&mut self.edit_buf).font(theme::bold(size)).text_color(Color32::from_rgb(0x11, 0x11, 0x11)).frame(false).desired_width(w).desired_rows(1).id(Id::new("gi-editor-te"));
                let r = ui.add(te);
                if self.edit_focus { r.request_focus(); self.edit_focus = false; }
                let (esc, enter, ctrl) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter), i.modifiers.command));
                if esc || (enter && (k == EditKind::Lane || ctrl)) { done = true; }
                if k == EditKind::Lane && ui.input(|i| i.key_pressed(Key::Tab)) { done = true; }
                if r.lost_focus() && !self.edit_focus { done = true; }
            });
        });
        if done {
            let tab = ui.input(|i| i.key_pressed(Key::Tab));
            self.edit_buf = self.edit_buf.trim_end_matches('\n').to_string(); self.commit_edit();
            if tab && k == EditKind::Lane { let o = self.m.lane_order(); if let Some(i) = o.iter().position(|l| l.id == id) { let nx = o[(i + 1) % o.len()].id; self.m.select_lane(Some(nx)); self.start_edit(EditKind::Lane, nx); } }
        }
    }

    /* ---------- floating controls, the empty page ---------- */
    fn empty_page(&mut self, ui: &mut Ui, painter: &egui::Painter, rect: Rect, p: &Palette, resp: &Response) {
        let _ = painter;
        // the card is as wide as the one-line hint plus 2 x 42 padding and the border; 155 tall (measured in the real app)
        let hint = "TIFF (8 or 16 bit), PNG, JPEG, WebP or BMP  ·  or open one from File > Open, or paste with Ctrl+V";
        let hint_w = ui.painter().layout_no_wrap(hint.to_owned(), theme::font(12.5), p.muted).size().x;
        let w = (hint_w + 84.0 + 4.0).min(rect.width() - 40.0);
        let g = widgets::wrapped(ui.painter(), hint, theme::font(12.5), p.muted, w - 88.0, 12.5 * 1.5);
        // 155 tall for the one-line hint (measured in the real app); taller when a narrow pane wraps the hint, so it stays inside the card
        let h = 155.0f32.max(32.0 + 34.0 + 10.0 + 24.0 + 2.0 + g.size().y + 34.0);
        let card = Rect::from_center_size(rect.center(), vec2(w, h));
        let hot = self.drop_hover || resp.hovered() && card.contains(ui.input(|i| i.pointer.latest_pos().unwrap_or_default()));
        ui.painter().rect_filled(card, CornerRadius::same(16), if hot { mix(p.accent, 10.0, p.panel) } else { p.panel });
        crate::shell::dashed_round_rect(ui, card, 16.0, Stroke::new(2.0_f32, if hot { p.accent } else { p.ink_a(25.0) }));
        gi_icons::paint(ui.painter(), Rect::from_center_size(pos2(card.center().x, card.min.y + 32.0 + 17.0), vec2(34.0, 34.0)), G::Upload, p.accent_strong);
        ui.painter().text(pos2(card.center().x, card.min.y + 32.0 + 34.0 + 10.0), Align2::CENTER_TOP, "Drop a gel image here", theme::semibold(16.0), p.ink);
        ui.painter().galley(pos2(card.center().x - g.size().x / 2.0, card.min.y + 32.0 + 34.0 + 10.0 + 24.0 + 2.0), g, Color32::PLACEHOLDER);
        if resp.clicked() && card.contains(ui.input(|i| i.pointer.latest_pos().unwrap_or_default())) { self.toast("Open a picture with File > Open, or drop it here"); }
    }

    fn floats(&mut self, ui: &mut Ui, rect: Rect, p: &Palette) {
        let has = self.m.has_image();
        // zoom controls
        let (bw, n) = (30.0f32, 0);
        let _ = (bw, n);
        let fit_w = 54.0; let w = 4.0 + 28.0 + 4.0 + 46.0 + 4.0 + 28.0 + 4.0 + fit_w + 4.0 + 36.0 + 4.0;
        let r = Rect::from_min_size(pos2(rect.max.x - 12.0 - w, rect.max.y - 12.0 - 38.0), vec2(w, 38.0));
        ui.painter().add(egui::epaint::Shadow { offset: [0, 4], blur: 16, spread: 0, color: rgba(0, 0, 0, 0.14) }.as_shape(r, CornerRadius::same(9)));
        ui.painter().rect(r, CornerRadius::same(9), p.panel, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(4.0)).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.spacing_mut().item_spacing.x = 4.0;
        if B::new("").icon(G::Zout).small().fit().tip("Zoom out (-)").show(&mut child).clicked() && has { self.zoom_at(0.8, None); }
        let (zr, _) = child.allocate_exact_size(vec2(46.0, 22.0), Sense::hover()); child.painter().rect_filled(zr, CornerRadius::same(255), mix(p.ink, 7.0, p.panel));
        child.painter().text(zr.center(), Align2::CENTER_CENTER, format!("{}%", (self.zoom * 100.0).round()), theme::mono(12.0), p.ink);
        if B::new("").icon(G::Zin).small().fit().tip("Zoom in (+)").show(&mut child).clicked() && has { self.zoom_at(1.25, None); }
        if B::new("Fit").icon(G::Fit).small().fit().tip("Fit (0)").show(&mut child).clicked() && has { self.fit_view(); }
        if B::new("1:1").small().fit().tip("100% (1)").show(&mut child).clicked() && has { self.zoom_at(1.0 / self.zoom, None); }
        // the hint of the current tool
        if has { if let Some(h) = self.m.level_line.filter(|l| l.pending).map(|_| "Now click the second point on the same feature").or(self.m.tool.hint()) {
            if ui.ctx().content_rect().width() > 1000.0 {
                let g = ui.painter().layout_no_wrap(h.to_owned(), theme::font(12.0), p.panel); let hr = Rect::from_min_size(pos2(rect.min.x + 12.0, rect.max.y - 12.0 - g.size().y - 12.0), g.size() + vec2(20.0, 12.0));
                ui.painter().rect_filled(hr, CornerRadius::same(7), mix(p.ink, 86.0, Color32::TRANSPARENT)); ui.painter().galley(hr.min + vec2(10.0, 6.0), g, Color32::PLACEHOLDER);
            }
        } }
        // the crop bar
        if let Some(c) = self.m.crop.filter(|c| self.m.tool == Tool::Crop && c.w > 3.0) {
            let t = format!("Crop {} × {} px", c.w.round(), c.h.round()); let g = ui.painter().layout_no_wrap(t, theme::font(12.5), p.ink);
            let w = 8.0 + g.size().x + 8.0 + 112.0 + 8.0 + 104.0 + 8.0; let cr = Rect::from_min_size(pos2(rect.center().x - w / 2.0, rect.min.y + 12.0), vec2(w, 40.0));
            ui.painter().add(egui::epaint::Shadow { offset: [0, 4], blur: 16, spread: 0, color: rgba(0, 0, 0, 0.14) }.as_shape(cr, CornerRadius::same(10)));
            ui.painter().rect(cr, CornerRadius::same(10), p.panel, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
            ui.painter().galley(pos2(cr.min.x + 8.0, cr.center().y - g.size().y / 2.0), g.clone(), Color32::PLACEHOLDER);
            let mut ch = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(cr.min.x + 8.0 + g.size().x + 8.0, cr.min.y + 6.0), cr.max - vec2(8.0, 6.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            ch.spacing_mut().item_spacing.x = 8.0;
            if B::new("Apply (Enter)").kind(K::Primary).small().fit().show(&mut ch).clicked() && self.m.apply_crop() { self.fitted = true; }
            if B::new("Cancel (Esc)").small().fit().show(&mut ch).clicked() { self.m.set_tool(Tool::Select); }
        }
    }

    fn dialogs(&mut self, ui: &mut Ui) {
        let Some(mut txt) = self.ladder_dlg.clone() else { return };
        let mut open = true; let mut ok = false; let mut cancel = false;
        widgets::Dialog::new("gi-ladder", "Marker sizes from the top band down (comma separated):").width(380.0).show(ui.ctx(), &mut open, |ui| {
            widgets::TextInput::new(&mut txt).show(ui);
            widgets::dialog_buttons(ui, |ui| { if widgets::Btn::new("OK").primary().show(ui).clicked() { ok = true; } if widgets::Btn::new("Cancel").show(ui).clicked() { cancel = true; } });
        });
        if !open || cancel { self.ladder_dlg = None; return; }
        self.ladder_dlg = Some(txt.clone());
        if ok { self.ladder_dlg = None; if let Err(e) = self.ladder_labels(&txt) { self.toast(e); } }
    }
    fn ladder_labels(&mut self, txt: &str) -> Result<(), String> {
        let o = self.m.lane_order(); let Some(first) = o.first().cloned() else { return Err("Detect lanes (and bands) first".into()) };
        let mut bs: Vec<Band> = self.m.bands.iter().filter(|b| b.lane == first.id).cloned().collect(); bs.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
        let sizes: Vec<&str> = txt.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|s| !s.is_empty()).collect(); if sizes.is_empty() { return Ok(()); }
        self.m.push_undo(); let (ds, _) = self.m.defaults(); let gap = ds * 0.5;
        for (i, s) in sizes.iter().take(bs.len()).enumerate() {
            let mut a = self.m.new_anno(Kind::Text); a.text = (*s).into(); a.align = Align::Right; a.bold = false; a.size = f64::round(ds * 0.85);
            a.tw = (s.chars().count() as f64 * a.size * 0.55).max(a.size * 0.6); let (w, h, _, _) = text_geom(&a); a.x = first.x - gap - w; a.y = bs[i].yc - h / 2.0; self.m.annos.push(a);
        }
        Ok(())
    }

    /* ---------- the lane profile ---------- */
    fn profile_lane(&self) -> Option<Lane> { let o = self.m.lane_order(); self.m.lane_sel.and_then(|id| o.iter().find(|l| l.id == id).cloned()).or(o.first().cloned()) }
    fn profile_panel(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, p.panel); ui.painter().hline(rect.x_range(), rect.min.y + 0.5, Stroke::new(1.0_f32, p.line));
        let head = Rect::from_min_size(rect.min + vec2(0.0, 1.0), vec2(rect.width(), 37.0)); ui.painter().hline(head.x_range(), head.max.y - 0.5, Stroke::new(1.0_f32, p.line));
        let lane = self.profile_lane();
        let title = match &lane { Some(l) if self.m.img.is_some() => format!("Lane {}{} — intensity along lane (top → bottom)", self.m.lane_index(l.id), if l.label.is_empty() { String::new() } else { format!(" · {}", l.label) }), _ => "Lane profile".into() };
        gi_icons::paint(ui.painter(), Rect::from_min_size(pos2(head.min.x + 10.0, head.center().y - 8.0), vec2(16.0, 16.0)), G::Chart, p.ink);
        let g = widgets::ellipsis(ui.painter(), &title, theme::semibold(12.5), p.ink, (head.width() - 34.0 - 118.0).max(40.0)); ui.painter().galley(pos2(head.min.x + 34.0, head.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
        let mut ch = ui.new_child(egui::UiBuilder::new().max_rect(head.shrink2(vec2(10.0, 5.0))).layout(egui::Layout::right_to_left(egui::Align::Center))); ch.spacing_mut().item_spacing.x = 6.0;
        if B::new("").icon(G::X).small().fit().tip("Close the lane profile").show(&mut ch).clicked() { self.profile_open = false; }
        let step = |s: &mut Self, d: i32| { let o = s.m.lane_order(); if o.is_empty() { return; } let cur = s.profile_lane().and_then(|l| o.iter().position(|q| q.id == l.id)).unwrap_or(0) as i32; let n = o.len() as i32; s.m.select_lane(Some(o[((cur + d + n) % n) as usize].id)); };
        if B::new("").icon(G::Chevr).small().fit().tip("Next lane").show(&mut ch).clicked() { step(self, 1); }
        if B::new("").icon(G::Chevl).small().fit().tip("Previous lane").show(&mut ch).clicked() { step(self, -1); }
        let cv = Rect::from_min_max(pos2(rect.min.x, head.max.y), rect.max);
        let Some(lane) = lane.filter(|_| self.m.img.is_some()) else { ui.painter().text(pos2(cv.min.x + 16.0, cv.min.y + 30.0), Align2::LEFT_CENTER, "Detect lanes to see intensity profiles.", theme::font(13.0), Color32::from_rgb(0x94, 0xa3, 0xb8)); return; };
        let Some(prof) = self.m.profile(lane.id) else { return };
        let n = prof.n; if n < 2 { return; }
        let (l, r, t, b) = (44.0f32, 12.0f32, 12.0f32, 22.0f32); let (pw, ph) = (cv.width() - l - r, cv.height() - t - b);
        let mx = prof.raw.iter().cloned().fold(1e-6f32, f32::max); let mn = prof.raw.iter().cloned().fold(f32::INFINITY, f32::min);
        let lo = if self.m.do_base { mn.min(prof.base.iter().cloned().fold(f32::INFINITY, f32::min)) } else { mn };
        let x = |i: f32| cv.min.x + l + i / (n as f32 - 1.0) * pw; let y = |v: f32| cv.min.y + t + ph - (v - lo) / (if mx - lo == 0.0 { 1.0 } else { mx - lo }) * ph;
        let st = Stroke::new(1.0_f32, p.line);
        for k in 0..=10 { let xx = cv.min.x + l + k as f32 / 10.0 * pw; ui.painter().line_segment([pos2(xx, cv.min.y + t), pos2(xx, cv.min.y + t + ph)], st); ui.painter().text(pos2(xx, cv.max.y - 7.0), Align2::CENTER_CENTER, format!("{:.1}", k as f32 / 10.0), theme::mono(10.0), p.muted); }
        for k in 0..=4 { let v = lo + (mx - lo) * k as f32 / 4.0; let yy = y(v); ui.painter().line_segment([pos2(cv.min.x + l, yy), pos2(cv.min.x + l + pw, yy)], st); ui.painter().text(pos2(cv.min.x + l - 4.0, yy), Align2::RIGHT_CENTER, clonebio_core::numfmt::locale_en((v * 65535.0).round() as f64), theme::mono(10.0), p.muted); }
        let mut bands: Vec<Band> = self.m.bands.iter().filter(|b| b.lane == lane.id).cloned().collect();
        for bd in &bands { let a = x(((bd.y0 - prof.y0) as f32).clamp(0.0, n as f32 - 1.0)); let e = x(((bd.y1 - prof.y0) as f32).clamp(0.0, n as f32 - 1.0)); ui.painter().rect_filled(Rect::from_min_max(pos2(a, cv.min.y + t), pos2(a.max(e - 1.0).max(a + 1.0).max(e), cv.min.y + t + ph)), 0.0, if self.m.band_sel == Some(bd.id) { rgba(232, 89, 12, 0.30) } else { rgba(232, 89, 12, 0.14) }); }
        if self.m.do_base { let pts: Vec<Pos2> = (0..n).map(|i| pos2(x(i as f32), y(prof.base[i]))).collect(); ui.painter().extend(Shape::dashed_line(&pts, Stroke::new(1.0_f32, Color32::from_rgb(0x94, 0xa3, 0xb8)), 4.0, 3.0)); }
        let pts: Vec<Pos2> = (0..n).map(|i| pos2(x(i as f32), y(prof.raw[i]))).collect(); ui.painter().add(Shape::line(pts, Stroke::new(1.8_f32, c32(ACCENT_D))));
        bands.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
        for (i, bd) in bands.iter().enumerate() { ui.painter().text(pos2(x(((bd.yc - prof.y0) as f32).clamp(0.0, n as f32 - 1.0)), cv.min.y + t + 9.0), Align2::CENTER_CENTER, format!("{}", i + 1), theme::bold(10.0), Color32::from_rgb(0xc2, 0x41, 0x0c)); }
        let resp = ui.interact(cv, Id::new("gi-prof"), Sense::click());
        if resp.clicked() { if let Some(pp) = resp.interact_pointer_pos() { let yy = lane.y0 + ((pp.x - cv.min.x - l) / pw) as f64 * n as f64; let mut best = None; let mut bd = 1e9; for b in &bands { let d = (b.yc - yy).abs(); if d < bd { bd = d; best = Some(b.id); } } if bd < n as f64 * 0.04 { self.m.select_band(best); } } }
    }

    /* ---------- the status line ---------- */
    fn footer(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, p.panel); ui.painter().hline(rect.x_range(), rect.min.y + 0.5, Stroke::new(1.0_f32, p.line));
        let mut x = rect.min.x + 14.0; let cy = rect.center().y + 0.5;
        let dim = self.m.img.as_ref().map(|i| format!("{} × {} px", i.w, i.h)).unwrap_or_else(|| "–".into());
        let xy = match self.cursor_img { Some((px, py)) if self.m.has_image() => format!("x: {}, y: {}", px.round(), py.round()), _ => "x: –, y: –".into() };
        let val = match (self.cursor_img, &self.m.img) { (Some((px, py)), Some(im)) if px >= 0.0 && py >= 0.0 && (px as usize) < im.w && (py as usize) < im.h => { let i = py.floor() as usize * im.w + px.floor() as usize; if im.nc == 1 { format!("I: {}", im.data[i]) } else { format!("RGB: {},{},{}", im.data[3 * i] >> 8, im.data[3 * i + 1] >> 8, im.data[3 * i + 2] >> 8) } } _ => String::new() };
        for t in [dim, xy, val] { if t.is_empty() { continue; } x += chip_text(ui, p, x, cy, &t) + 8.0; }
        let lane = self.m.lane_sel.and_then(|id| self.m.lane(id)).map(|l| format!("Lane {}{}", self.m.lane_index(l.id), if l.label.is_empty() { String::new() } else { format!(" ({})", l.label) })).unwrap_or_default();
        if !lane.is_empty() { let g = ui.painter().layout_no_wrap(lane.clone(), theme::mono(12.0), p.muted); let w = g.size().x + 18.0; chip_text(ui, p, rect.max.x - 14.0 - w, cy, &lane); }
    }

    /* ---------- keys ---------- */
    fn keys(&mut self, ui: &mut Ui) {
        if ui.ctx().wants_keyboard_input() || self.editing.is_some() || self.ladder_dlg.is_some() { return; }
        let has = self.m.has_image();
        let (cmd, shift, keys) = ui.input(|i| (i.modifiers.command, i.modifiers.shift, i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, .. } = e { Some(*key) } else { None }).collect::<Vec<_>>()));
        for k in keys {
            if cmd { match k {
                Key::Z => { if shift { self.m.redo() } else { self.m.undo() } }
                Key::Y => self.m.redo(),
                Key::D => self.m.dup_anno(),
                Key::S if shift => { match self.save_image_as() { Ok(p) => self.toast(format!("Saved {}", p.display())), Err(e) => self.toast(e) } }
                _ => {}
            } continue; }
            if !has { continue; }
            let step = if shift { 10.0 } else { 1.0 };
            match k {
                Key::Delete | Key::Backspace => { if self.m.sel.is_some() { self.m.del_anno(); } else if let Some(b) = self.m.band_sel { self.m.delete_band(b); } else if let Some(l) = self.m.lane_sel { self.m.delete_lane(l); } }
                Key::Escape => { if self.m.crop.is_some() { self.m.set_tool(Tool::Select); } else if self.m.tool != Tool::Select { self.m.set_tool(Tool::Select); } else { self.m.sel = None; self.m.lane_sel = None; self.m.band_sel = None; } }
                Key::Enter => { if self.m.crop.is_some() { if self.m.apply_crop() { self.fitted = true; } } else if self.m.angle != 0.0 { self.apply_straighten(); } }
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => {
                    let dx = match k { Key::ArrowLeft => -step, Key::ArrowRight => step, _ => 0.0 }; let dy = match k { Key::ArrowUp => -step, Key::ArrowDown => step, _ => 0.0 };
                    let t = ui.input(|i| i.time);
                    if let Some(id) = self.m.sel { if t - self.prop_t > 0.7 { self.m.push_undo(); } self.prop_t = t; if let Some(a) = self.m.anno_mut(id) { if matches!(a.kind, Kind::Line | Kind::Arrow) { a.x1 += dx; a.x2 += dx; a.y1 += dy; a.y2 += dy; } else { a.x += dx; a.y += dy; } } }
                    else if let (Some(b), true) = (self.m.band_sel, dy != 0.0) { if t - self.prop_t > 0.7 { self.m.push_undo(); } self.prop_t = t; if let Some(i) = self.m.bands.iter().position(|q| q.id == b) { self.m.bands[i].y0 += dy; self.m.bands[i].y1 += dy; self.m.recompute_band(i); self.m.update_pcts(); } }
                    else if let (Some(l), true) = (self.m.lane_sel, dx != 0.0) { if t - self.prop_t > 0.7 { self.m.push_undo(); } self.prop_t = t; let w = self.m.img.as_ref().unwrap().w as f64; let grp = self.m.group; let mut ids = vec![]; for q in &mut self.m.lanes { if grp || q.id == l { q.x = (q.x + dx).clamp(0.0, w - q.w); ids.push(q.id); } } self.m.lane_changed(&ids); }
                }
                Key::V => self.set_tool(Tool::Select), Key::H => self.set_tool(Tool::Pan), Key::T => { self.set_tool(Tool::Text); self.tab = 2; } Key::A => { self.set_tool(Tool::Arrow); self.tab = 2; } Key::L => { self.set_tool(Tool::Line); self.tab = 2; }
                Key::R => { self.set_tool(Tool::Rect); self.tab = 2; } Key::O => { self.set_tool(Tool::Ellipse); self.tab = 2; } Key::B => self.set_tool(Tool::Band), Key::C => { self.set_tool(Tool::Select); self.set_tool(Tool::Crop); self.start_crop(); }
                Key::Plus | Key::Equals => self.zoom_at(1.25, None), Key::Minus => self.zoom_at(0.8, None), Key::Num0 => self.fit_view(), Key::Num1 => self.zoom_at(1.0 / self.zoom, None),
                _ => {}
            }
        }
    }
}

/* ---------- bar pieces ---------- */
/// Widths inside a `.gi .seg` strip: `bar_btn` is 28 wide, `sep` 7, the strip's items are 2 apart and its frame adds 3 each side.
fn group_w(buttons: f32, seps: f32, extra: f32) -> f32 {
    let items = buttons + seps + if extra > 0.0 { 2.0 } else { 0.0 };
    6.0 + buttons * 28.0 + seps * 7.0 + extra + (items - 1.0).max(0.0) * 2.0
}
/// Move to the next row of a wrapping bar when `w` will not fit in what is left of this one, so a strip is never cut in half
/// by the edge of the pane. `.gi .gi-bar { display: flex; flex-wrap: wrap; gap: 8px 10px }` wraps whole flex items this way.
fn flex_wrap(ui: &mut Ui, w: f32) {
    if ui.available_size_before_wrap().x < w && ui.cursor().min.x > ui.max_rect().min.x + 0.5 { ui.end_row(); }
}
fn group(ui: &mut Ui, p: &Palette, w: f32, add: impl FnOnce(&mut Ui)) {
    flex_wrap(ui, w);
    egui::Frame::NONE.fill(mix(p.ink, 4.0, p.panel)).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(3)).show(ui, |ui| { ui.spacing_mut().item_spacing.x = 2.0; ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 2.0; add(ui) }); });
}
fn sep(ui: &mut Ui, p: &Palette) { let (r, _) = ui.allocate_exact_size(vec2(1.0 + 6.0, 18.0), Sense::hover()); ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0_f32, p.line)); }
fn bar_btn(ui: &mut Ui, g: Option<G>, text: &str, active: bool, enabled: bool, tip: &str) -> Response {
    let p = pal(ui.ctx());
    let tg = ui.painter().layout_no_wrap(text.to_owned(), theme::font(12.5), p.ink);
    let iw = if g.is_some() { 16.0 + if text.is_empty() { 0.0 } else { 6.0 } } else { 0.0 };
    let w = if text.is_empty() { 28.0 } else { (tg.size().x + iw + 20.0).max(28.0) };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    let hover = resp.hovered() && enabled;
    if active { ui.painter().add(egui::epaint::Shadow { offset: [0, 1], blur: 3, spread: 0, color: rgba(0, 0, 0, 0.12) }.as_shape(r, CornerRadius::same(7))); ui.painter().rect(r, CornerRadius::same(7), p.panel, Stroke::new(1.0_f32, rgba(p.accent.r(), p.accent.g(), p.accent.b(), 0.7)), StrokeKind::Inside); }
    else if hover { ui.painter().rect_filled(r, CornerRadius::same(7), p.ink_a(9.0)); }
    let col = if !enabled { p.muted.gamma_multiply(0.35) } else if active || hover || !text.is_empty() { p.ink } else { p.muted };
    let mut x = r.center().x - (tg.size().x + iw) / 2.0;
    if let Some(g) = g { gi_icons::paint(ui.painter(), Rect::from_min_size(pos2(x, r.center().y - 8.0), vec2(16.0, 16.0)), g, col); x += iw; }
    if !text.is_empty() { let g2 = ui.painter().layout_no_wrap(text.to_owned(), theme::font(12.5), col); ui.painter().galley(pos2(x, r.center().y - g2.size().y / 2.0), g2, Color32::PLACEHOLDER); }
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}
fn pill(ui: &mut Ui, p: &Palette, text: &str, warn: bool) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_owned(), theme::font(12.0), if warn { p.error } else { p.ink });
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 22.0 + 13.0, 26.0), Sense::hover());
    ui.painter().rect(r, CornerRadius::same(255), if warn { mix(p.error, 12.0, p.panel) } else { mix(p.accent, 16.0, p.panel) }, Stroke::new(1.0_f32, if warn { mix(p.error, 40.0, p.line) } else { p.line }), StrokeKind::Inside);
    ui.painter().circle_filled(pos2(r.min.x + 11.0 + 3.5, r.center().y), 3.5, if warn { p.error } else { p.accent });
    ui.painter().galley(pos2(r.min.x + 11.0 + 13.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER); resp
}
fn chip_text(ui: &mut Ui, p: &Palette, x: f32, cy: f32, t: &str) -> f32 {
    let g = ui.painter().layout_no_wrap(t.to_owned(), theme::mono(12.0), p.muted); let w = g.size().x + 18.0;
    let r = Rect::from_min_size(pos2(x, cy - 10.0), vec2(w, 20.0)); ui.painter().rect_filled(r, CornerRadius::same(255), mix(p.ink, 6.0, p.panel));
    ui.painter().galley(pos2(x + 9.0, cy - g.size().y / 2.0), g, Color32::PLACEHOLDER); w
}
/// `.gi-sel`: the borderless 28px select of the bar.
fn mini_dropdown(ui: &mut Ui, p: &Palette, id: &str, sel: &mut usize, opts: &[&str]) -> bool {
    let wid = ui.make_persistent_id(id);
    let widest = opts.iter().map(|o| ui.painter().layout_no_wrap((*o).to_owned(), theme::font(12.5), p.ink).size().x).fold(0.0, f32::max);
    let (r, resp) = ui.allocate_exact_size(vec2(widest + 8.0 + 26.0, 28.0), Sense::click());
    ui.painter().rect_filled(r, CornerRadius::same(7), p.panel);
    let g = ui.painter().layout_no_wrap(opts[*sel].to_owned(), theme::font(12.5), p.ink); ui.painter().galley(pos2(r.min.x + 8.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    crate::icons::paint(ui.painter(), Rect::from_center_size(pos2(r.max.x - 13.0, r.center().y), vec2(11.0, 11.0)), crate::icons::Icon::ChevronDown, p.muted);
    // the same `.dd-menu` list every other select in the app drops; only the button is this bar's own borderless one
    widgets::dropdown_list(&resp, wid, sel, opts)
}
