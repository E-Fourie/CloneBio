//! The left panel: the three tabs Image, Lanes and bands, Markup (the `<aside class="side">` of the template, with `.gi .side` CSS).
use super::gi_icons::{self, G};
use super::kit::*;
use super::model::*;
use super::{export, GelImageView};
use crate::theme::{self, mix, pal, Palette};
use crate::widgets::{self, dropdown_w, TextInput};
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui};

#[allow(dead_code)] // not called today; kept as part of the module's helper set
const SIDE_W: f32 = 340.0;

#[allow(dead_code)] // not called today; kept as part of the module's helper set
fn col(c: Rgb) -> Color32 { Color32::from_rgb(c[0], c[1], c[2]) }

impl GelImageView {
    /// The panel, filling `rect`.
    pub(crate) fn side(&mut self, ui: &mut Ui, rect: Rect) {
        let p = pal(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, p.panel);
        ui.painter().vline(rect.max.x - 0.5, rect.y_range(), Stroke::new(1.0_f32, p.line));
        let inner = Rect::from_min_max(rect.min, pos2(rect.max.x - 1.0, rect.max.y));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        let ui = &mut ui;
        // the tabs: a rounded box of three buttons
        ui.add_space(12.0);
        let tabs = [("Image", G::Sliders), ("Lanes & bands", G::Lanes), ("Markup", G::Text)];
        let tr = Rect::from_min_size(pos2(inner.min.x + 14.0, ui.cursor().min.y), vec2(inner.width() - 28.0, 12.5 * 1.5 + 10.0 + 2.0));
        ui.allocate_rect(tr, Sense::hover());
        let clip = ui.painter().with_clip_rect(tr);
        clip.rect_filled(tr, CornerRadius::same(8), p.panel);
        // `.seg button { flex: 1 1 0; padding: 4px 6px }` with an icon and a label: no segment is narrower than its content plus 10px each side
        let mins: Vec<f32> = tabs.iter().map(|(l, _)| ui.painter().layout_no_wrap((*l).to_owned(), theme::semibold(12.5), p.ink).size().x + 12.0 + 20.0).collect();
        let ws = widgets::flex_widths(tr.width(), &mins);
        let mut seg_x = tr.min.x;
        for (i, (label, g)) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(seg_x, tr.min.y), vec2(ws[i], tr.height()));
            seg_x += ws[i];
            let resp = ui.interact(r, ui.id().with(("gitab", i)), Sense::click());
            let on = self.tab == i;
            let cr = CornerRadius { nw: if i == 0 { 7 } else { 0 }, sw: if i == 0 { 7 } else { 0 }, ne: if i == 2 { 7 } else { 0 }, se: if i == 2 { 7 } else { 0 } };
            if on { clip.rect_filled(r, cr, p.accent); } else if resp.hovered() { clip.rect_filled(r, cr, mix(p.accent, 14.0, p.panel)); }
            let c = if on { p.accent_ink } else if resp.hovered() { p.ink } else { p.muted };
            let g1 = ui.painter().layout_no_wrap((*label).to_owned(), if on { theme::semibold(12.5) } else { theme::font(12.5) }, c);
            let tw = 14.0 + 6.0 + g1.size().x; let x = r.center().x - tw / 2.0;
            gi_icons::paint(ui.painter(), Rect::from_min_size(pos2(x, r.center().y - 7.0), vec2(14.0, 14.0)), *g, c);
            clip.galley(pos2(x + 20.0, r.center().y - g1.size().y / 2.0), g1, Color32::PLACEHOLDER);
            if i > 0 { clip.line_segment([pos2(r.min.x, tr.min.y), pos2(r.min.x, tr.max.y)], Stroke::new(1.0_f32, p.ctl_line)); }
            if resp.clicked() { self.tab = i; }
        }
        ui.painter().rect_stroke(tr, CornerRadius::same(8), Stroke::new(1.0_f32, p.ctl_line), StrokeKind::Inside);
        // the panels start 4px under the tabs (egui adds its own item spacing after a widget, so place it by the tabs' edge)
        let area = Rect::from_min_max(pos2(inner.min.x, tr.max.y + 4.0), inner.max);
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink2(vec2(14.0, 0.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        widgets::scroll_with(&mut body, egui::ScrollArea::vertical().id_salt(("giside", self.tab)).auto_shrink([false, false]), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 9.0);
            match self.tab { 0 => self.panel_image(ui, p), 1 => self.panel_lanes(ui, p), _ => self.panel_markup(ui, p) }
            ui.add_space(16.0);
        });
    }

    fn undo_throttle(&mut self, ui: &Ui, secs: f64) { let t = ui.input(|i| i.time); if t - self.prop_t > secs { self.m.push_undo(); } self.prop_t = t; }

    fn panel_image(&mut self, ui: &mut Ui, _p: &'static Palette) {
        let has = self.m.has_image();
        card(ui, false, |ui| {
            h4(ui, "Levels", |ui| { if B::new("Auto").icon(G::Wand).small().fit().tip("Set black and white points from the picture").show(ui).clicked() && has { self.m.auto_levels(); self.m.levels_changed(); } });
            self.histogram(ui);
            let mut b = (self.m.lev.black * 1000.0).round(); let mut w = (self.m.lev.white * 1000.0).round(); let mut g = (self.m.lev.gamma * 100.0).round();
            row_val(ui, "Black point", &format!("{}", (self.m.lev.black * 100.0).round()));
            if range(ui, &mut b, 0.0, 1000.0) { self.m.lev.black = (b / 1000.0).min(self.m.lev.white - 0.005).max(0.0); self.m.levels_changed(); }
            row_val(ui, "White point", &format!("{}", (self.m.lev.white * 100.0).round()));
            if range(ui, &mut w, 0.0, 1000.0) { self.m.lev.white = (w / 1000.0).max(self.m.lev.black + 0.005).min(1.0); self.m.levels_changed(); }
            row_val(ui, "Gamma", &format!("{:.2}", self.m.lev.gamma));
            if range(ui, &mut g, 20.0, 300.0) { self.m.lev.gamma = g / 100.0; self.m.levels_changed(); }
            ui.columns(2, |c| {
                if B::new("Invert").icon(G::Invert).on(self.m.lev.invert).show(&mut c[0]).clicked() && has { self.m.lev.invert = !self.m.lev.invert; let on = self.m.lev.invert; self.m.log_op("invert", serde_json::json!({ "on": on })); self.m.levels_changed(); }
                if B::new("Reset levels").icon(G::Undo).show(&mut c[1]).clicked() && has { self.m.show_sat = false; self.m.reset_levels(); }
            });
        });
        card(ui, false, |ui| {
            h4(ui, "Orientation", |_| {});
            ui.columns(2, |c| {
                if B::new("Rotate 90° left").icon(G::Rotl).show(&mut c[0]).clicked() { if let Some(t) = self.m.rotate90(false) { self.toast(t); } self.fitted = true; }
                if B::new("Rotate 90° right").icon(G::Rotr).show(&mut c[1]).clicked() { if let Some(t) = self.m.rotate90(true) { self.toast(t); } self.fitted = true; }
            });
            row_val(ui, "Straighten", &format!("{:.1}°", self.m.angle));
            let mut a = (self.m.angle * 10.0).round();
            if range(ui, &mut a, -100.0, 100.0) { self.m.angle = a / 10.0; }
            ui.columns(2, |c| {
                if B::new("Level by line").icon(G::Level).tip("Drag along something that should be horizontal, such as a row of wells or the dye front").show(&mut c[0]).clicked() { self.m.set_tool(Tool::Level); }
                if B::new("Apply").kind(K::Primary).enabled(self.m.angle != 0.0).tip("Apply the straightening (Enter)").show(&mut c[1]).clicked() { self.apply_straighten(); }
            });
            note(ui, "Level by line, then press Enter to apply. Straighten before detecting lanes.");
        });
        card(ui, false, |ui| {
            h4(ui, "Crop & original", |_| {});
            ui.columns(2, |c| {
                if B::new("Crop…").icon(G::Crop).show(&mut c[0]).clicked() { self.start_crop(); }
                if B::new("Revert image").icon(G::Undo).kind(K::Danger).show(&mut c[1]).clicked() { let t = self.m.revert_image(); if !t.is_empty() { self.toast(t); } else { self.fitted = true; } }
            });
            let (n, tip) = self.m.orig_note(); if !n.is_empty() { let r = ui.scope(|ui| note(ui, &n)); r.response.on_hover_text(tip); }
            let mut o = *self.open.get("editlog").unwrap_or(&false);
            details(ui, "editlog", "Edit log", &mut o, |ui| { for l in self.m.edit_log_text() { note(ui, &l); } });
            self.open.insert("editlog", o);
        });
        // advanced: how Save As writes
        ui.add_space(12.0);
        let mut o = *self.open.get("adv").unwrap_or(&false);
        details(ui, "adv", "Advanced settings", &mut o, |ui| {
            note(ui, "How a picture is written when you use Save As.");
            let mut fmt = match self.exp.fmt { export::Fmt::Tiff => 0, export::Fmt::Png => 1, export::Fmt::Jpeg => 2 };
            let w2 = (ui.available_width() - 6.0) / 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.vertical(|ui| { ui.set_width(w2); lbl(ui, "Save as"); if dropdown_w(ui, "gi-x-fmt", &mut fmt, &["TIFF", "PNG", "JPEG"], Some(w2)) { self.exp.fmt = [export::Fmt::Tiff, export::Fmt::Png, export::Fmt::Jpeg][fmt]; } });
                if self.exp.fmt != export::Fmt::Jpeg { ui.vertical(|ui| { ui.set_width(w2); lbl(ui, "Resolution (DPI)"); if let Some(v) = num_box(ui, &mut self.dpi_s, "", Some(w2)) { self.exp.dpi = v.clamp(36.0, 2400.0) as u32; } }); }
            });
            if self.exp.fmt == export::Fmt::Tiff {
                lbl(ui, "TIFF type");
                let mut t = match self.exp.tmode { export::TMode::Rgb8 => 0, export::TMode::G16View => 1, export::TMode::G16Raw => 2 };
                if dropdown_w(ui, "gi-x-tmode", &mut t, &["8-bit RGB, as shown", "16-bit grey, as shown (no markup)", "16-bit grey, the raw data"], Some(ui.available_width())) { self.exp.tmode = [export::TMode::Rgb8, export::TMode::G16View, export::TMode::G16Raw][t]; }
            }
            let is16 = self.exp.is16();
            if !is16 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.vertical(|ui| { ui.set_width(w2); lbl(ui, "Scale"); let mut s = (self.exp.scale as usize).saturating_sub(1); if dropdown_w(ui, "gi-x-scale", &mut s, &["1× (native)", "2×", "3×", "4×"], Some(w2)) { self.exp.scale = s as u32 + 1; } });
                    if self.exp.fmt == export::Fmt::Jpeg { ui.vertical(|ui| { ui.set_width(w2); lbl(ui, "JPEG quality"); let mut q = self.exp.quality as f64; if range(ui, &mut q, 50.0, 100.0) { self.exp.quality = q as u8; } }); }
                });
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    widgets::checkbox(ui, &mut self.exp.ann, "Include annotations and lane labels");
                    widgets::checkbox(ui, &mut self.exp.lanes_ui, "Include lane outlines and band boxes");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.vertical(|ui| { ui.set_width(w2); lbl(ui, "Extra margin (px)"); if let Some(v) = num_box(ui, &mut self.margin_s, "", Some(w2)) { self.exp.margin = v.max(0.0) as u32; } });
                        ui.vertical(|ui| { ui.set_width(w2); lbl(ui, "Margin colour"); let mut b = match self.exp.bg { export::Bg::Auto => 0, export::Bg::White => 1, export::Bg::Black => 2, export::Bg::None => 3 }; if dropdown_w(ui, "gi-x-bg", &mut b, &["Match gel", "White", "Black", "Transparent"], Some(w2)) { self.exp.bg = [export::Bg::Auto, export::Bg::White, export::Bg::Black, export::Bg::None][b]; } });
                    });
                });
            }
            let info = export::info(&self.m, &self.exp); if !info.is_empty() { note(ui, &info); }
        });
        self.open.insert("adv", o);
    }

    fn histogram(&mut self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::click_and_drag());
        let (w, h) = (rect.width(), rect.height());
        ui.painter().rect_filled(rect, CornerRadius::same(8), mix(p.ink, 6.0, p.panel));
        if let Some(st) = &self.m.hist {
            let bars = 150usize; let per = 4096.0 / bars as f32; let mut vals = vec![0f32; bars]; let mut mx = 0f32;
            for b in 0..bars { let (a, z) = ((b as f32 * per).floor() as usize, (((b + 1) as f32 * per).floor() as usize).min(4096)); let s: u64 = st.hist[a..z].iter().map(|&v| v as u64).sum(); let v = (1.0 + s as f32).ln(); vals[b] = v; if v > mx { mx = v; } }
            let clip = ui.painter().with_clip_rect(rect);
            for (b, v) in vals.iter().enumerate() { let hh = if mx > 0.0 { v / mx * (h - 6.0) } else { 0.0 }; let x0 = rect.min.x + b as f32 * w / bars as f32; clip.rect_filled(Rect::from_min_max(pos2(x0, rect.max.y - hh), pos2(x0 + (w / bars as f32).ceil(), rect.max.y)), 0.0, Color32::from_rgb(0x9f, 0xb8, 0xb6)); }
            let (bx, wx) = (rect.min.x + self.m.lev.black as f32 * w, rect.min.x + self.m.lev.white as f32 * w);
            let shade = Color32::from_rgba_unmultiplied(128, 128, 128, 77);
            clip.rect_filled(Rect::from_min_max(rect.min, pos2(bx, rect.max.y)), 0.0, shade); clip.rect_filled(Rect::from_min_max(pos2(wx, rect.min.y), rect.max), 0.0, shade);
            clip.line_segment([pos2(bx, rect.min.y), pos2(bx, rect.max.y)], Stroke::new(2.0_f32, p.ink)); clip.line_segment([pos2(wx, rect.min.y), pos2(wx, rect.max.y)], Stroke::new(2.0_f32, p.ink));
            for x in [bx, wx] { let c = pos2(x, rect.max.y - 9.0); clip.circle_filled(c, 6.0, p.panel); clip.circle_stroke(c, 6.0, Stroke::new(2.0_f32, p.ink)); clip.circle_filled(c, 2.6, p.accent); }
        }
        if resp.hovered() || resp.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal); }
        if self.m.has_image() && (resp.dragged() || resp.drag_started()) {
            if let Some(pos) = resp.interact_pointer_pos() {
                let x = ((pos.x - rect.min.x) / w).clamp(0.0, 1.0) as f64;
                if resp.drag_started() { let (nb, nw) = ((x - self.m.lev.black).abs(), (x - self.m.lev.white).abs()); let white = if self.m.lev.black == self.m.lev.white { x >= self.m.lev.black } else { nb > nw }; self.drag = Some(super::Drag::Hist { white }); }
                if let Some(super::Drag::Hist { white }) = &self.drag { if *white { self.m.lev.white = x.max(self.m.lev.black + 0.005); } else { self.m.lev.black = x.min(self.m.lev.white - 0.005); } self.m.levels_changed(); }
            }
        }
        if resp.drag_stopped() && matches!(self.drag, Some(super::Drag::Hist { .. })) { self.drag = None; }
    }

    fn panel_lanes(&mut self, ui: &mut Ui, p: &'static Palette) {
        let has = self.m.has_image();
        card(ui, false, |ui| {
            let isz = ui.spacing().interact_size.y; ui.spacing_mut().interact_size.y = 18.75;
            ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 4.0; lbl(ui, "Lane count"); tip(ui, "Typing the real number of wells gives the most reliable fit. Leave empty to count them automatically."); });
            ui.spacing_mut().interact_size.y = isz;
            ui.add_space(-6.0);
            let _ = num_box(ui, &mut self.lane_count, "Auto", None);
            if B::new("Detect lanes").icon(G::Wand).kind(K::Primary).tip("Find the lanes (Auto polarity is read from the picture)").show(ui).clicked() && has { self.detect_lanes(); }
            if B::new("Detect bands").icon(G::Band).kind(K::Dark).tip("Find the bands in every lane").show(ui).clicked() && has { match self.m.detect_bands() { Ok(t) => self.toast(t), Err(t) if !t.is_empty() => self.toast(t), _ => {} } }
            note(ui, "Drag a lane to move it, its edges to resize it. Double-click empty gel to add a lane.");
        });
        card(ui, false, |ui| {
            let n = self.m.lanes.len();
            h4c(ui, "Lanes", Some(n), |ui| {
                if B::new("Clear").icon(G::Trash).kind(K::Danger).small().fit().tip("Remove every lane and band (Undo brings them back)").show(ui).clicked() && has { let t = self.m.clear_lanes(); self.toast(t); }
                if B::new("Add").icon(G::Plus).small().fit().tip("Add a lane").show(ui).clicked() && has { self.m.add_lane(None); }
                ui.add_space(2.0);
            });
            self.lane_list(ui);
            let mut o = *self.open.get("lane_options").unwrap_or(&false);
            details(ui, "lane_options", "More lane options", &mut o, |ui| {
                ui.columns(2, |c| {
                    widgets::checkbox(&mut c[0], &mut self.m.show_lanes, "Show lanes"); widgets::checkbox(&mut c[1], &mut self.m.show_labels, "Show labels");
                });
                ui.columns(2, |c| {
                    widgets::checkbox(&mut c[0], &mut self.m.link_w, "Link widths").on_hover_text("Resizing one lane resizes them all");
                    widgets::checkbox(&mut c[1], &mut self.m.group, "Move as group").on_hover_text("Dragging one lane moves them all (or hold Shift)");
                });
                ui.columns(2, |c| {
                    if B::new("Even spacing").icon(G::Even).small().show(&mut c[0]).clicked() && has { self.m.even_spacing(); }
                    if B::new("Equal width").icon(G::Eqw).small().show(&mut c[1]).clicked() && has { self.m.equal_width(); }
                });
                ui.columns(2, |c| {
                    if B::new("Shift all left").icon(G::Chevl).small().show(&mut c[0]).clicked() && has { let u = self.m.unit; self.m.nudge_all(-f64::max(1.0, (u * 2.0).round())); }
                    if B::new("Shift all right").icon(G::Chevr).small().show(&mut c[1]).clicked() && has { let u = self.m.unit; self.m.nudge_all(f64::max(1.0, (u * 2.0).round())); }
                });
                if let Some(l) = self.m.lane_sel.and_then(|id| self.m.lane(id)).cloned() {
                    ui.add_space(-3.0);
                    ui.label(egui::RichText::new("Selected lane (px)").font(theme::semibold(12.5)).color(p.ink));
                    self.lane_fields_ui(ui, &l);
                }
            });
            self.open.insert("lane_options", o);
        });
        card(ui, false, |ui| {
            h4(ui, "Lane labels", |_| {});
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let w = ui.available_width() - 6.0 - 60.0;
                let r = TextInput::new(&mut self.quick).hint("M, WT, 1, 2, 3, …").width(w).show(ui).on_hover_text("Type labels separated by commas and press Enter");
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if B::new("Apply").small().tip("Give the labels to the lanes in order").show(ui).clicked() || enter { let q = self.quick.clone(); self.m.quick_labels(&q); }
            });
            let mut o = *self.open.get("label_style").unwrap_or(&false);
            details(ui, "label_style", "Label style", &mut o, |ui| {
                let w3 = (ui.available_width() - 12.0) / 3.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.vertical(|ui| { ui.set_width(w3); note(ui, "Angle"); let mut i = match self.m.lane_style.rot as i32 { 0 => 0, 90 => 2, _ => 1 }; if dropdown_w(ui, "gi-sel-lrot", &mut i, &["0°", "45°", "90°"], Some(w3)) { self.m.lane_style.rot = [0.0, 45.0, 90.0][i]; } });
                    ui.vertical(|ui| { ui.set_width(w3); note(ui, "Size"); if self.lsize.is_empty() && has { let (s, _) = self.m.defaults(); self.lsize = fmt_num(if self.m.lane_style.size > 0.0 { self.m.lane_style.size } else { s }); } if let Some(v) = num_box(ui, &mut self.lsize, "", Some(w3)) { if v > 0.0 { self.m.lane_style.size = v; } } });
                    ui.vertical(|ui| { ui.set_width(w3); note(ui, "Colour");
                        ui.horizontal(|ui| { let mut c = self.m.lane_style.color.unwrap_or_else(|| self.m.ink_auto()); if ui.color_edit_button_srgb(&mut c).changed() { self.m.lane_style.color = Some(c); } if B::new("Auto").small().fit().tip("Match background").show(ui).clicked() { self.m.lane_style.color = None; } });
                    });
                });
            });
            self.open.insert("label_style", o);
        });
        card(ui, false, |ui| {
            h4(ui, "Bands", |ui| { if B::new("Profile").icon(G::Chart).small().fit().tip("Show the intensity along a lane").show(ui).clicked() { self.profile_open = !self.profile_open; } });
            widgets::checkbox(ui, &mut self.m.show_bands, "Show band boxes");
            let mut o = *self.open.get("band_options").unwrap_or(&false);
            details(ui, "band_options", "More band options", &mut o, |ui| {
                row_val(ui, "Sensitivity", &format!("{}", self.m.sens));
                let mut s = self.m.sens; if range(ui, &mut s, 0.0, 100.0) { self.m.sens = s; }
                row_val(ui, "Background window", &format!("{}%", (self.m.base_pct * 100.0).round()));
                let mut b = (self.m.base_pct * 100.0).round(); if range(ui, &mut b, 0.0, 40.0) { self.m.base_pct = b / 100.0; self.m.do_base = b > 0.0; self.m.invalidate(); let ids = self.m.all_lane_ids(); self.m.lane_changed(&ids); }
                self.band_quant_options(ui);
                note(ui, "Drag a band box to move it, its top or bottom edge to resize it, Delete removes it. The Add band tool (B) clicks one in.");
            });
            self.open.insert("band_options", o);
        });
        self.size_card(ui);
        self.norm_card(ui);
        card(ui, true, |ui| {
            h4(ui, "Results", |_| {});
            self.result_table(ui, p);
            note(ui, "Measured on the stored pixel values. Black point, white point, gamma and invert change only the screen. S marks a band on saturated pixels, L one outside the linear range.");
            let rows = self.m.rows(); let warn = self.m.norm_out().warnings.join(" ");
            let base = (if !rows.is_empty() { if self.m.lane_sel.is_some() { "Selected lane. Click empty gel to show all lanes. Rf = fraction of lane length from the top." } else { "All lanes. Rf = fraction of lane length from the top." } } else { "No bands yet — press “Detect bands”." }).to_string();
            note(ui, &if warn.is_empty() { base } else { format!("{base} {warn}") });
        });
    }

    fn lane_fields_ui(&mut self, ui: &mut Ui, l: &Lane) {
        // keep the boxes showing the lane unless one is being typed in
        let vals = [l.x, l.w, l.y0, l.y1];
        let names = ["Left", "Width", "Top", "Bottom"];
        let ids: Vec<Id> = (0..4).map(|i| Id::new(("gi-lf", i))).collect();
        for i in 0..4 { let focused = ui.memory(|m| m.has_focus(ids[i])); if !focused || self.lane_fields_for != Some(l.id) { self.lane_fields[i] = fmt_num(vals[i].round()); } }
        self.lane_fields_for = Some(l.id);
        let w4 = (ui.available_width() - 18.0) / 4.0; let mut changed: Option<(usize, f64)> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for i in 0..4 {
                ui.vertical(|ui| {
                    ui.set_width(w4); note(ui, names[i]);
                    let before = self.lane_fields[i].clone();
                    TextInput::new(&mut self.lane_fields[i]).width(w4).id(ids[i]).show(ui);
                    if self.lane_fields[i] != before { let v = clonebio_core::numfmt::num(&self.lane_fields[i]); if v.is_finite() { changed = Some((i, v)); } }
                });
            }
        });
        if let Some((i, v)) = changed {
            self.undo_throttle(ui, 0.8);
            let Some(im) = self.m.img.clone() else { return };
            let (iw, ih) = (im.w as f64, im.h as f64);
            match i {
                0 => { if let Some(x) = self.m.lanes.iter_mut().find(|q| q.id == l.id) { x.x = v.clamp(0.0, iw - x.w); } }
                1 => { if let Some(x) = self.m.lanes.iter_mut().find(|q| q.id == l.id) { x.w = v.clamp(3.0, iw - x.x); } }
                2 => { for q in &mut self.m.lanes { q.y0 = v.clamp(0.0, q.y1 - 10.0); } }
                _ => { for q in &mut self.m.lanes { q.y1 = v.clamp(q.y0 + 10.0, ih); } }
            }
            let ids = self.m.all_lane_ids(); self.m.lane_changed(&ids);
        }
    }

    fn lane_list(&mut self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        let order = self.m.lane_order();
        let mut select = None; let mut delete = None; let mut edited = false;
        widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("gilanes").max_height(168.0).auto_shrink([false, true]), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
            for (i, l) in order.iter().enumerate() {
                let sel = self.m.lane_sel == Some(l.id);
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.75), Sense::hover()); // 24.75 input + 1px padding + 1px border, twice
                if sel { ui.painter().rect(row, CornerRadius::same(7), mix(p.accent, 14.0, p.panel), Stroke::new(1.0_f32, p.accent), StrokeKind::Inside); }
                let nr = Rect::from_min_size(pos2(row.min.x + 3.0, row.min.y + 2.0), vec2(22.0, 24.75));
                let nresp = ui.interact(nr, Id::new(("gilane-n", l.id)), Sense::click());
                ui.painter().text(nr.center(), egui::Align2::CENTER_CENTER, format!("{}", i + 1), theme::mono(11.5), p.ink);
                if nresp.clicked() { select = Some(l.id); }
                let xr = Rect::from_min_size(pos2(row.max.x - 3.0 - 24.0, row.min.y + 2.0), vec2(24.0, 24.75));
                let xresp = ui.interact(xr, Id::new(("gilane-x", l.id)), Sense::click());
                if xresp.hovered() { ui.painter().rect_filled(xr, CornerRadius::same(5), mix(p.error, 16.0, p.panel)); }
                gi_icons::paint(ui.painter(), Rect::from_center_size(xr.center(), vec2(16.0, 16.0)), G::X, if xresp.hovered() { p.error } else { p.muted });
                if xresp.clicked() { delete = Some(l.id); }
                let ir = Rect::from_min_max(pos2(nr.max.x + 6.0, row.min.y + 2.0), pos2(xr.min.x - 6.0, row.max.y - 2.0));
                let mut label = l.label.clone();
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(ir));
                let r = TextInput::new(&mut label).hint("Label (e.g. M, WT, 1)").width(ir.width()).font_size(12.5).pad(6, 2).id(Id::new(("gilane-t", l.id))).show(&mut child);
                if r.gained_focus() { select = Some(l.id); }
                if label != l.label { if let Some(x) = self.m.lanes.iter_mut().find(|q| q.id == l.id) { x.label = label; edited = true; } }
                if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { if let Some(nx) = order.get(i + 1) { ui.memory_mut(|m| m.request_focus(Id::new(("gilane-t", nx.id)))); } else { r.surrender_focus(); } }
            }
        });
        if edited { self.m.mark_dirty(); }
        if let Some(id) = select { if self.m.lane_sel != Some(id) { self.m.select_lane(Some(id)); } }
        if let Some(id) = delete { self.m.delete_lane(id); }
    }

    fn size_card(&mut self, ui: &mut Ui) {
        self.m.cal_sync();
        card(ui, false, |ui| {
            h4(ui, "Size standard", |ui| { tip(ui, "Pick the lane that holds the marker and the marker itself. Every band then gets a size, worked out from where it ran between the marker bands."); });
            let w2 = (ui.available_width() - 6.0) / 2.0;
            let order = self.m.lane_order();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.vertical(|ui| { ui.set_width(w2); note(ui, "Sample"); let mut k = if self.m.cal.kind == SampleKind::Dna { 0 } else { 1 }; if dropdown_w(ui, "gi-sel-skind", &mut k, &["DNA (bp)", "Protein / Western (kDa)"], Some(w2)) { self.m.cal.kind = if k == 0 { SampleKind::Dna } else { SampleKind::Protein }; self.m.cal_sync(); } });
                ui.vertical(|ui| { ui.set_width(w2); note(ui, "Marker lane");
                    let names: Vec<String> = order.iter().map(|l| format!("Lane {}{}", self.m.lane_index(l.id), if l.label.is_empty() { String::new() } else { format!(" · {}", l.label.replace(['<', '>', '&', '"'], "")) })).collect();
                    let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect(); let mut i = order.iter().position(|l| Some(l.id) == self.m.cal.lane).unwrap_or(0);
                    if dropdown_w(ui, "gi-sel-mlane", &mut i, &refs, Some(w2)) { self.m.cal.lane = order.get(i).map(|l| l.id); } });
            });
            note(ui, "Marker");
            let ladders = self.m.cal_ladders();
            let mut names: Vec<String> = ladders.iter().map(|l| format!("{}{}", l.name, if l.verified { "" } else { " · unverified" })).collect(); names.push("Custom sizes…".into());
            let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
            let mut i = if self.m.cal.ladder == "custom" { ladders.len() } else { ladders.iter().position(|l| l.id == self.m.cal.ladder).unwrap_or(0) };
            if dropdown_w(ui, "gi-sel-ladder", &mut i, &refs, Some(ui.available_width())) { self.m.cal.ladder = if i == ladders.len() { "custom".into() } else { ladders[i].id.clone() }; }
            note(ui, "Model");
            let models = ["piecewise", "loglinear", "poly2", "poly3"]; let mut mi = models.iter().position(|m| *m == self.m.cal.model).unwrap_or(0);
            if dropdown_w(ui, "gi-sel-model", &mut mi, &["Piecewise log-linear (as before)", "One log-linear line", "Polynomial, degree 2", "Polynomial, degree 3"], Some(ui.available_width())) { self.m.cal.model = models[mi].into(); }
            if self.m.cal.ladder == "custom" { note(ui, "Sizes, largest first (comma separated)"); TextInput::new(&mut self.m.cal.custom).hint("250, 150, 100, 75, 50").show(ui); }
            let cal = self.m.cal_markers(); let n = self.m.cal_note(&cal); note(ui, &n);
        });
    }

    fn result_table(&mut self, ui: &mut Ui, p: &'static Palette) {
        let cal = self.m.cal_markers();
        let unit = if cal.is_some() { format!("Size ({})", self.m.cal_unit()) } else { "Size".to_string() };
        let nm = self.m.norm_out(); let rel = nm.on;
        let mut heads: Vec<&str> = vec!["Lane", "#", "Rf", unit.as_str(), "% lane", "Int. density"]; if rel { heads.push("Rel."); }
        let ws: Vec<f32> = if rel { vec![46.0, 22.0, 42.0, 56.0, 44.0, 0.0, 44.0] } else { vec![52.0, 24.0, 46.0, 62.0, 50.0, 0.0] };
        let total = ui.available_width(); let rest = total - ws.iter().sum::<f32>();
        let width = |i: usize| if i == 5 { rest } else { ws[i] };
        let rows = self.m.rows(); let mut click = None;
        widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("gibt").max_height(200.0).auto_shrink([false, true]), |ui| {
            let hh = 12.0 * 1.5 + 6.0 + 1.0;
            let (r, _) = ui.allocate_exact_size(vec2(total, hh), Sense::hover());
            ui.painter().hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0_f32, p.line));
            let mut x = r.min.x;
            for (i, h) in heads.iter().enumerate() { let g = ui.painter().layout_no_wrap((*h).to_owned(), theme::semibold(12.0), p.muted); let w = width(i); let px = if i == 0 { x + 4.0 } else { x + w - 4.0 - g.size().x }; ui.painter().galley(pos2(px, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER); x += w; }
            for row in &rows {
                let (r, resp) = ui.allocate_exact_size(vec2(total, hh), Sense::click());
                if self.m.band_sel == Some(row.band_id) { ui.painter().rect_filled(r, 0.0, mix(p.accent, 24.0, p.panel)); }
                ui.painter().hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0_f32, p.line));
                let mut cells = vec![row.lane_label.clone(), row.band_no.to_string(), format!("{:.3}", row.rf), row.size.clone(), format!("{:.1}", row.pct), format!("{}{}", fmt_int(row.area), row.flags)];
                if rel { cells.push(row.rel.clone()); }
                let mut x = r.min.x;
                for (i, c) in cells.iter().enumerate() { let colr = if i == 5 && !row.flags.is_empty() { Color32::from_rgb(0xc2, 0x41, 0x0c) } else { p.ink }; let g = ui.painter().layout_no_wrap(c.clone(), theme::mono(12.0), colr); let w = width(i); let px = if i == 0 { x + 4.0 } else { x + w - 4.0 - g.size().x }; ui.painter().galley(pos2(px, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER); x += w; }
                if !row.flag_tip.is_empty() || !row.rel_tip.is_empty() { let tip = [row.flag_tip.clone(), row.rel_tip.clone()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"); resp.clone().on_hover_text(tip); }
                if resp.clicked() { click = Some(row.band_id); }
            }
        });
        if let Some(id) = click { self.m.select_band(Some(id)); }
    }

    fn panel_markup(&mut self, ui: &mut Ui, p: &'static Palette) {
        let sel = self.m.sel.and_then(|id| self.m.anno(id)).cloned();
        let t = self.m.markup_type();
        card(ui, false, |ui| {
            h4(ui, "Tools", |_| {});
            let tools = [(Tool::Select, G::Select, "Select (V)"), (Tool::Text, G::Text, "Text (T)"), (Tool::Arrow, G::Arrow, "Arrow (A)"), (Tool::Line, G::Line, "Line (L)"), (Tool::Rect, G::Rect, "Box (R)"), (Tool::Ellipse, G::Ellipse, "Ellipse (O)")];
            ui.spacing_mut().item_spacing.y = 6.0; // the grid's own 6px gap
            ui.columns(4, |c| { for (i, (tl, g, tip)) in tools.iter().take(4).enumerate() { if B::new("").icon(*g).on(self.m.tool == *tl).tip(tip).show(&mut c[i]).clicked() { self.m.set_tool(*tl); } } });
            ui.columns(4, |c| {
                for (i, (tl, g, tip)) in tools.iter().skip(4).enumerate() { if B::new("").icon(*g).on(self.m.tool == *tl).tip(tip).show(&mut c[i]).clicked() { self.m.set_tool(*tl); } }
                if B::new("").icon(G::Ladder).tip("Add size marker labels").show(&mut c[2]).clicked() { self.open_ladder_dialog(); }
                if B::new("").icon(G::Copy).tip("Duplicate (Ctrl+D)").show(&mut c[3]).clicked() { self.m.dup_anno(); }
            });
            note(ui, &match &sel { Some(a) => format!("Drag to move. Handles resize{}. Delete removes. Double-click text to edit.", if a.kind == Kind::Text { " (corners scale the text, top handle rotates)" } else { "" }), None => "Pick a tool, then click or drag on the image. Double-click text to edit it.".to_string() });
        });
        let Some(kind) = t else { card(ui, true, |ui| note(ui, "Select an object to edit its style. New objects use the last style you set.")); return; };
        let (ds, dw) = self.m.defaults(); let st = self.m.style.clone();
        let cur = sel.as_ref().map(|a| (a.color, a.width, a.dash, a.head, a.fill, a.fill_alpha, a.size, a.bold, a.italic, a.font, a.align, a.rot, a.tbg))
            .unwrap_or((st.color.unwrap_or_else(|| self.m.ink_auto()), if st.width > 0.0 { st.width } else { dw }, st.dash, st.head, st.fill, st.fill_alpha, if st.size > 0.0 { st.size } else { ds }, st.bold, st.italic, st.font, st.align, st.rot, st.tbg));
        let (color, width, dash, head, fill, fill_alpha, size, bold, italic, font, align, rot, tbg) = cur;
        let mut prop: Option<Prop> = None;
        card(ui, false, |ui| {
            h4(ui, "Colour", |_| {});
            if let Some(c) = swatches(ui, &SWATCHES, color) { prop = Some(Prop::Color(c)); }
            let mut c = color; if ui.color_edit_button_srgb(&mut c).changed() { prop = Some(Prop::Color(c)); }
        });
        if kind != Kind::Text {
            card(ui, false, |ui| {
                h4(ui, "Stroke", |_| {});
                row_val(ui, "Width", &fmt_num(width));
                let mut w = width; if range(ui, &mut w, 1.0, 40.0) { prop = Some(Prop::Width(w)); }
                let mut d = dash; if widgets::checkbox(ui, &mut d, "Dashed").changed() { prop = Some(Prop::Dash(d)); }
                if kind == Kind::Arrow {
                    note_c(ui, "Arrowheads", Some(p.ink)); ui.add_space(-5.0);
                    let heads = [Head::End, Head::Start, Head::Both, Head::None];
                    if let Some(i) = seg(ui, &["End", "Start", "Both", "None"], heads.iter().position(|h| *h == head)) { prop = Some(Prop::Head(heads[i])); }
                }
            });
        }
        if matches!(kind, Kind::Rect | Kind::Ellipse) {
            card(ui, false, |ui| {
                h4(ui, "Fill", |_| {});
                ui.horizontal(|ui| {
                    let mut on = fill.is_some(); if widgets::checkbox(ui, &mut on, "Fill shape").changed() { prop = Some(Prop::Fill(if on { Some(fill.unwrap_or([255, 255, 255])) } else { None })); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { let mut c = fill.unwrap_or([255, 255, 255]); if ui.color_edit_button_srgb(&mut c).changed() { prop = Some(Prop::Fill(Some(c))); } });
                });
                row_val(ui, "Opacity", &format!("{}%", (fill_alpha * 100.0).round()));
                let mut a = (fill_alpha * 100.0).round(); if range(ui, &mut a, 5.0, 100.0) { prop = Some(Prop::FillAlpha(a / 100.0)); }
            });
        }
        if kind == Kind::Text {
            card(ui, false, |ui| {
                h4(ui, "Text", |_| {});
                let w2 = (ui.available_width() - 6.0) / 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.vertical(|ui| { ui.set_width(w2); note(ui, "Font"); let fonts = [Font::Sans, Font::Serif, Font::Mono]; let mut i = fonts.iter().position(|f| *f == font).unwrap_or(0); if dropdown_w(ui, "gi-sel-font", &mut i, &["Sans", "Serif", "Mono"], Some(w2)) { prop = Some(Prop::Font(fonts[i])); } });
                    ui.vertical(|ui| { ui.set_width(w2); note(ui, "Size (px)");
                        if sel.as_ref().map(|a| a.id) != self.size_for || !ui.memory(|m| m.has_focus(Id::new("gi-n-size"))) { self.tsize = fmt_num(size); self.size_for = sel.as_ref().map(|a| a.id); }
                        let before = self.tsize.clone(); TextInput::new(&mut self.tsize).width(w2).id(Id::new("gi-n-size")).show(ui);
                        if self.tsize != before { let v = clonebio_core::numfmt::num(&self.tsize); if v >= 4.0 { prop = Some(Prop::Size(v)); } } });
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.vertical(|ui| { ui.set_width(w2); let _ = (bold, italic); if let Some(i) = seg2(ui, &["B", "I"], &[bold, italic]) { prop = Some(if i == 0 { Prop::Bold(!bold) } else { Prop::Italic(!italic) }); } });
                    ui.vertical(|ui| { ui.set_width(w2); let al = [Align::Left, Align::Center, Align::Right]; if let Some(i) = seg(ui, &["L", "C", "R"], al.iter().position(|a| *a == align)) { prop = Some(Prop::Align(al[i])); } });
                });
                row_val(ui, "Rotation", &format!("{}°", rot.round()));
                let mut r = rot.round(); if range(ui, &mut r, -180.0, 180.0) { prop = Some(Prop::Rot(r)); }
                ui.columns(4, |c| { for (i, (l, v)) in [("0°", 0.0), ("45°", -45.0), ("90°", -90.0), ("−90°", 90.0)].iter().enumerate() { if B::new(l).small().show(&mut c[i]).clicked() { prop = Some(Prop::Rot(*v)); } } });
                note(ui, "Background");
                let tb = [Tbg::None, Tbg::Halo, Tbg::Box]; if let Some(i) = seg(ui, &["None", "Outline", "Box"], tb.iter().position(|x| *x == tbg)) { prop = Some(Prop::Tbg(tb[i])); }
            });
        }
        if sel.is_some() {
            card(ui, true, |ui| {
                ui.columns(4, |c| {
                    if B::new("Front").small().tip("Bring to front").show(&mut c[0]).clicked() { self.m.z_order(true); }
                    if B::new("Back").small().tip("Send to back").show(&mut c[1]).clicked() { self.m.z_order(false); }
                    if B::new("").icon(G::Copy).small().show(&mut c[2]).clicked() { self.m.dup_anno(); }
                    if B::new("").icon(G::Trash).kind(K::Danger).small().show(&mut c[3]).clicked() { self.m.del_anno(); }
                });
            });
        }
        if let Some(pr) = prop { if (!matches!(pr, Prop::Rot(_)) || sel.is_some()) && sel.is_some() { self.undo_throttle(ui, 0.7); } self.m.apply_prop(pr); }
    }
}

pub(crate) fn fmt_int(v: f64) -> String { if v >= 1e6 { format!("{:.2}M", v / 1e6) } else if v >= 1e3 { format!("{:.1}k", v / 1e3) } else { format!("{:.0}", v) } }
