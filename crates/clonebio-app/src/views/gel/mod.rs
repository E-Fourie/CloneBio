//! Simulate Gel: lanes, ladders, bands, labels, and saving as a picture, SVG or PDF.
//! Port of `main:app/js/views/gel-tab.js` (controls and state) and `gel-view.js` (the picture); logic is `clonebio_core::{gel, digest, figures, scene}`.
//! `model` is the state and logic, `canvas` the picture, `chips` the enzyme picker, this file the layout of the tab.
pub mod canvas;
pub mod chips;
pub mod model;
pub mod render;

use crate::icons::{self, Icon};
use crate::state::AppCtx;
use crate::theme::{self, pal, Palette};
use crate::view::{View, ViewKind};
use crate::widgets::{self, Btn};
use clonebio_core::formats::Doc;
use clonebio_core::gel as core_gel;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Id, Margin, Rect, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder};
use model::{DigestSetup, GelModel, Lane, LaneType, Resolved, SeqRef};

pub fn register(ctx: &mut AppCtx) { ctx.register_view(ViewKind::Gel, |_doc| Box::new(GelView::new())); }

const NOTE: &str = "A simulation: bands are placed by size and brightness follows mass for equal amounts of each fragment. Uncut circular DNA runs differently in a real gel (supercoiled DNA runs faster than its length suggests). Ladder sizes follow published values; check your own lot.";

/// Where a saved file goes: given a base name ("gel"), the bytes and the extension, return the saved file's name or the error text.
/// The default writes into the user's Downloads (or home) folder; the app's save flow replaces it.
pub type SaveHook = Box<dyn FnMut(&str, &[u8], &str) -> Result<String, String>>;

pub struct GelView {
    pub model: GelModel,
    /// Replaced by the app's save dialog flow.
    pub save: SaveHook,
    /// Called by "Open a file…"; returns true if a file was opened. None: the tab says to open it from the tab bar.
    pub open_file: Option<Box<dyn FnMut() -> bool>>,
    msg: Option<(String, f64)>,
    resolved: Vec<Resolved>,
    layout: Option<canvas::Layout>,
    sig: Vec<(u64, String, usize, u64)>,
    dirty: bool,
    /// Pixel size asked for by "Save picture…": the screenshot of the window is cropped to the picture.
    #[allow(dead_code)] // not called today; kept as part of the module's helper set
    want_png: bool,
    png_rect: Rect,
    seq_labels: Vec<(u64, String)>,
    /// Enzymes to put in every digest lane when it first appears (used by the screenshot scene and by tools that open the gel with a digest).
    pub initial_enzymes: Option<String>,
    /// Screenshot scenes only: `typed` adds a typed-sizes lane, `custom` sets the ladder to custom sizes, `empty` clears every lane.
    pub scene_tweak: Option<&'static str>,
    settings_applied: bool,
    custom_dirty: bool,
}

impl GelView {
    pub fn new() -> Self {
        GelView { model: GelModel::default(), save: Box::new(default_save), open_file: None, msg: None, resolved: vec![], layout: None, sig: vec![], dirty: true,
            want_png: false, png_rect: Rect::NOTHING, seq_labels: vec![], initial_enzymes: None, scene_tweak: None, settings_applied: false, custom_dirty: false }
    }
    /// What Settings > Simulate Gel and > Enzymes say a new gel starts with: the ladder, the agarose, the picture, the last custom ladder, Dam and Dcm.
    pub fn apply_settings(&mut self, st: &serde_json::Value) {
        let g = &st["settings"];
        if let Some(l) = g["gelLadder"].as_str().filter(|l| !l.is_empty()) { self.model.default_ladder = l.into(); }
        let num = |v: &serde_json::Value| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()));
        if let Some(p) = num(&g["gelPercent"]).filter(|p| *p > 0.0) { self.model.percent = p; }
        if let Some(i) = g["gelStain"].as_str().and_then(|s| model::STAINS.iter().position(|x| *x == s)) { self.model.stain = i; }
        if let Some(c) = g["gelCustomLadder"].as_str() { self.model.last_custom = c.into(); }
        self.model.dam = g["dam"].as_bool().unwrap_or(true); self.model.dcm = g["dcm"].as_bool().unwrap_or(true); self.model.skip_blocked = g["skipBlocked"].as_bool().unwrap_or(true);
    }
    fn say(&mut self, t: &str, now: f64) { self.msg = Some((t.to_string(), now + 4.5)); }
    /// A digest sent from another tool (the Digest tab, the Cloning wizards); needs the open sequences.
    pub fn add_digest(&mut self, setup: &DigestSetup, singles: bool, seqs: &[SeqRef]) { self.model.add_digest(setup, singles, seqs); self.dirty = true; }
    pub fn add_digests(&mut self, list: &[DigestSetup], seqs: &[SeqRef]) { self.model.add_digests(list, seqs); self.dirty = true; }
    pub fn add_sizes(&mut self, sizes: &[i64], label: &str, seqs: &[SeqRef]) { self.model.add_sizes(sizes, label, seqs); self.dirty = true; }
    /// The saved SVG, or `None` when there is no lane.
    pub fn svg(&self) -> Option<Vec<u8>> { (!self.model.lanes.is_empty()).then(|| self.model.svg(&self.resolved)) }
    pub fn pdf(&self) -> Option<Vec<u8>> { (!self.model.lanes.is_empty()).then(|| self.model.pdf(&self.resolved)) }

    fn save_figure(&mut self, fmt: &str, now: f64) {
        if self.model.lanes.is_empty() { self.say("Add a lane first.", now); return; }
        let bytes = if fmt == "svg" { self.model.svg(&self.resolved) } else { self.model.pdf(&self.resolved) };
        match (self.save)("gel", &bytes, fmt) { Ok(name) => self.say(&format!("Saved {name}"), now), Err(e) => self.say(&e, now) }
    }
}

impl Default for GelView { fn default() -> Self { Self::new() } }

/// The default way to save: a free file name in Downloads, else the home folder, else the current folder.
fn default_save(base: &str, bytes: &[u8], ext: &str) -> Result<String, String> {
    // in the application the person says where it goes (the host's Save window)
    if crate::native::current().is_some() { return crate::glue::save_bytes(base, bytes, ext).and_then(|n| n.ok_or_else(|| "Not saved.".to_string())); }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(std::path::PathBuf::from);
    let dir = home.as_ref().map(|h| h.join("Downloads")).filter(|d| d.is_dir()).or(home).unwrap_or_else(|| ".".into());
    for n in 0..1000 {
        let name = if n == 0 { format!("{base}.{ext}") } else { format!("{base} ({n}).{ext}") };
        let path = dir.join(&name);
        if !path.exists() { std::fs::write(&path, bytes).map_err(|e| e.to_string())?; return Ok(name); }
    }
    Err("Could not find a free file name.".into())
}

fn seq_sig(doc: &Doc) -> u64 {
    let b = doc.seq.as_bytes();
    let mut h: u64 = b.len() as u64;
    let step = (b.len() / 64).max(1);
    for i in (0..b.len()).step_by(step) { h = h.wrapping_mul(1099511628211).wrapping_add(b[i] as u64); }
    h ^ doc.circular as u64
}

impl View for GelView {
    fn title(&self) -> String { "Simulate Gel".into() }
    fn icon(&self) -> Icon { Icon::Gel }
    fn meta(&self) -> String { "simulation".into() }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let now = ui.input(|i| i.time);
        if let Some((_, until)) = &self.msg { if now > *until { self.msg = None; } else { ui.ctx().request_repaint_after(std::time::Duration::from_millis(500)); } }
        // the DNA sequences open on this bench (other tabs' documents)
        let seqs: Vec<SeqRef> = ctx.tabs.iter().filter(|t| t.bench == ctx.active_bench).filter_map(|t| {
            let d = t.view.as_ref()?.doc()?;
            (d.molecule == "DNA").then(|| SeqRef { tab_id: t.id, name: &d.name, doc: d })
        }).collect();
        if !self.settings_applied { self.settings_applied = true; self.apply_settings(&ctx.glue.settings); }
        if self.layout.is_none() && self.model.lanes.is_empty() && self.sig.is_empty() && self.resolved.is_empty() {
            self.model = GelModel::start(&seqs); self.dirty = true;
            if let Some(e) = self.initial_enzymes.take() { let _ = self.model.set_all_enzymes(&e); }
        }
        else if self.model.import_new(&seqs) { self.dirty = true; if let Some(e) = self.initial_enzymes.take() { let _ = self.model.set_all_enzymes(&e); } }
        if let Some(t) = self.scene_tweak.take() {
            match t {
                "typed" => { let l = self.model.new_lane(LaneType::Sizes, &[]); self.model.lanes.push(l); }
                "custom" => { if let Some(l) = self.model.lanes.first_mut() { l.ladder = "custom".into(); } }
                _ => self.model.lanes.clear(),
            }
            self.dirty = true;
        }
        if self.custom_dirty { self.custom_dirty = false; ctx.glue.settings["settings"]["gelCustomLadder"] = serde_json::json!(self.model.last_custom); }
        let sig: Vec<(u64, String, usize, u64)> = seqs.iter().map(|s| (s.tab_id, s.name.to_string(), s.doc.seq.len(), seq_sig(s.doc))).collect();
        if sig != self.sig { self.sig = sig; self.dirty = true; }
        self.seq_labels = seqs.iter().map(|s| (s.tab_id, format!("{} · {} bp", s.name, crate::fmt_int(s.doc.seq.len())))).collect();

        if self.dirty {
            self.resolved = self.model.resolve_all(&seqs);
            let measure = |s: &str| ui.painter().layout_no_wrap(s.to_string(), theme::font(12.0), Color32::WHITE).size().x;
            self.layout = Some(canvas::compute(&self.resolved, self.model.percent, self.model.spread, &measure));
            self.dirty = false;
        }
        drop(seqs);

        // Cmd/Ctrl-S and Cmd/Ctrl-Shift-S save the gel as a picture
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S) || i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::S)) { self.save_picture(ui, now); }

        // the shell hands a view the area from y=44; the real window's view starts under the 46px top bar
        let full = { let mut r = ui.max_rect(); r.min.y = r.min.y.max(ui.ctx().content_rect().min.y + crate::theme::px::TITLEBAR_H); r };
        ui.painter().rect_filled(full, 0.0, p.panel);
        let side = Rect::from_min_max(full.min, pos2(full.min.x + 340.0, full.max.y));
        let main = Rect::from_min_max(pos2(side.max.x, full.min.y), full.max);
        ui.scope_builder(UiBuilder::new().max_rect(side), |ui| { ui.set_clip_rect(side); self.side_ui(ui, p, now); });
        ui.painter().line_segment([pos2(side.max.x - 0.5, side.min.y), pos2(side.max.x - 0.5, side.max.y)], Stroke::new(1.0_f32, p.line));
        ui.scope_builder(UiBuilder::new().max_rect(main), |ui| { ui.set_clip_rect(main); self.main_ui(ui, p, now); });

    }
}


// ---------------------------------------------------------------- the lanes column

impl GelView {
    fn side_ui(&mut self, ui: &mut Ui, p: &'static Palette, now: f64) {
        let seqs_labels = self.seq_labels.clone();
        widgets::scroll_area(ui, "gel-side", true, false, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            // .gt-head
            let w = ui.available_width();
            let head = egui::Frame::NONE.inner_margin(Margin { left: 14, right: 14, top: 12, bottom: 13 }).show(ui, |ui| {
                ui.set_width(w - 28.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let g = widgets::text_galley(ui.painter(), "Lanes", theme::bold(15.0), p.ink);
                let (r, _) = ui.allocate_exact_size(vec2(w - 28.0, 15.0 * 1.5 + 8.0), Sense::hover());
                ui.painter().galley(pos2(r.min.x, r.min.y + (22.5 - g.size().y) / 2.0), g, Color32::PLACEHOLDER);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    let empty: Vec<SeqRef> = vec![];
                    let _ = &empty;
                    if Btn::new("+ Ladder").show(ui).clicked() { self.add_lane(LaneType::Ladder); }
                    if Btn::new("+ DNA").show(ui).clicked() { self.add_lane(LaneType::Digest); }
                    if Btn::new("+ Typed sizes").show(ui).clicked() { self.add_lane(LaneType::Sizes); }
                    if Btn::new("Open a file…").show(ui).clicked() { self.open_a_file(now); }
                });
                ui.add_space(12.0);
                let g = widgets::text_galley(ui.painter(), "Enzymes for every DNA lane", theme::font(12.0), p.ink);
                let (r, _) = ui.allocate_exact_size(vec2(w - 28.0, 12.0 * 1.5), Sense::hover());
                ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                ui.add_space(6.0); // the chips box sits 6px under its label (measured 200.5 vs 194.5)
                let mut all = self.model.all_enzymes.clone();
                if chips::enzyme_chips(ui, "gel-all-enz", &mut all, "Type an enzyme name", 12.0) {
                    self.model.all_enzymes = all.clone();
                    match self.model.set_all_enzymes(&all) { Ok(()) => self.dirty = true, Err(m) => self.say(m, now) }
                }
            });
            let y = head.response.rect.max.y;
            ui.painter().line_segment([pos2(head.response.rect.min.x, y - 0.5), pos2(head.response.rect.max.x, y - 0.5)], Stroke::new(1.0_f32, p.line));
            // .gt-lanes
            egui::Frame::NONE.inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                let lw = ui.available_width();
                ui.set_width(lw);
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
                if self.model.lanes.is_empty() {
                    let g = widgets::wrapped(ui.painter(), "No lanes yet. Add a ladder, then a digest of an open sequence.", theme::font(13.0), p.muted, lw, 13.0 * 1.5);
                    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
                }
                let heads: Vec<String> = self.layout.as_ref().map(|l| l.lanes.iter().filter(|x| !x.empty).map(|x| x.head.clone()).collect()).unwrap_or_default();
                let ids: Vec<u32> = self.model.lanes.iter().map(|l| l.id).collect();
                let mut act: Option<(u32, &'static str)> = None;
                for (i, id) in ids.iter().enumerate() {
                    let head = heads.get(i).cloned().unwrap_or_default();
                    if let Some(a) = self.lane_card(ui, p, *id, i, &head, &seqs_labels) { act = Some((*id, a)); }
                }
                if let Some((id, a)) = act {
                    match a { "up" => self.model.move_left(id), "down" => self.model.move_right(id), _ => self.model.remove(id) }
                    self.dirty = true;
                }
            });
        });
    }

    fn lane_card(&mut self, ui: &mut Ui, p: &'static Palette, id: u32, i: usize, head: &str, seqs: &[(u64, String)]) -> Option<&'static str> {
        let mut action = None;
        let mut changed = false;
        let mut rebuild_custom = false;
        let w = ui.available_width();
        let problem = self.resolved.get(i).map(|r| r.problem.clone()).unwrap_or_default();
        let placeholder = self.resolved.get(i).map(|r| r.label.clone()).unwrap_or_default();
        let ladders = core_gel::ladders();
        let Some(idx) = self.model.index_of(id) else { return None };
        let mut lane: Lane = self.model.lanes[idx].clone();
        egui::Frame::NONE.fill(p.bg).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(8)).show(ui, |ui| {
            ui.set_width(w - 18.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
            let cw = w - 18.0;
            // .gt-lane-head
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                let g = widgets::text_galley(ui.painter(), head, theme::bold(11.0), p.accent_ink);
                let pw = (g.size().x + 10.0).max(20.0);
                let (r, _) = ui.allocate_exact_size(vec2(pw, 28.0), Sense::hover());
                let pill = Rect::from_center_size(r.center(), vec2(pw, 20.0));
                ui.painter().rect_filled(pill, CornerRadius::same(10), p.accent);
                ui.painter().galley(pill.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
                let t = widgets::tracked(ui.painter(), &lane.ty.title().to_uppercase(), theme::font(11.0), p.muted, 0.44);
                let (r, _) = ui.allocate_exact_size(vec2(t.size().x, 28.0), Sense::hover());
                let tw = t.size().x;
                ui.painter().galley(pos2(r.min.x, r.center().y - t.size().y / 2.0), t, Color32::PLACEHOLDER);
                let used = pw + tw + 3.0 * 28.0 + 5.0 * 6.0;
                if label_field(ui, Id::new(("gel-label", id)), &mut lane.label, &placeholder, (cw - used).max(40.0)) { changed = true; }
                if square_button(ui, p, SqIcon::Left, "Move left") { action = Some("up"); }
                if square_button(ui, p, SqIcon::Right, "Move right") { action = Some("down"); }
                if square_button(ui, p, SqIcon::Close, "Remove lane") { action = Some("del"); }
            });
            // .gt-lane-body
            match lane.ty {
                LaneType::Ladder => {
                    let names: Vec<&str> = ladders.iter().map(|l| l.name.as_str()).chain(std::iter::once("Custom sizes…")).collect();
                    let mut sel = ladders.iter().position(|l| l.id == lane.ladder).unwrap_or(if lane.ladder == "custom" { ladders.len() } else { 0 });
                    if widgets::dropdown_w(ui, ("gel-ladder", id), &mut sel, &names, Some(cw)) {
                        lane.ladder = if sel == ladders.len() { "custom".into() } else { ladders[sel].id.clone() };
                        changed = true; rebuild_custom = true;
                    }
                    if lane.ladder == "custom" {
                        let before = lane.custom_sizes.clone();
                        widgets::TextInput::new(&mut lane.custom_sizes).hint("e.g. 3000, 1500, 750").width(cw).show(ui);
                        if lane.custom_sizes != before { changed = true; }
                    }
                }
                LaneType::Digest => {
                    let names: Vec<&str> = if seqs.is_empty() { vec!["(no sequences open)"] } else { seqs.iter().map(|s| s.1.as_str()).collect() };
                    let mut sel = lane.tab_id.and_then(|t| seqs.iter().position(|s| s.0 == t)).unwrap_or(0);
                    if widgets::dropdown_w(ui, ("gel-seq", id), &mut sel, &names, Some(cw)) { if let Some(s) = seqs.get(sel) { lane.tab_id = Some(s.0); changed = true; } }
                    if chips::enzyme_chips(ui, ("gel-enz", id), &mut lane.enzymes, "Type an enzyme name", 14.0) { changed = true; }
                    if widgets::checkbox(ui, &mut lane.partial, "Partial digest").changed() { changed = true; }
                }
                LaneType::Sizes => {
                    let before = lane.sizes.clone();
                    widgets::TextInput::new(&mut lane.sizes).hint("Fragment sizes in bp, e.g. 2500 1000 500").width(cw).show(ui);
                    if lane.sizes != before { changed = true; }
                }
            }
            if !problem.is_empty() {
                let g = widgets::wrapped(ui.painter(), &problem, theme::font(12.0), p.error, cw, 12.0 * 1.5);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
            }
        });
        let _ = rebuild_custom;
        if changed {
            if lane.ty == LaneType::Ladder && lane.ladder == "custom" { self.model.last_custom = lane.custom_sizes.clone(); }
            self.model.lanes[idx] = lane;
            self.dirty = true;
            self.custom_dirty = true;
        }
        action
    }

    fn add_lane(&mut self, ty: LaneType) {
        // the open DNA sequences are only needed for the default of a new digest lane: take the first one the gel already knows
        let first = self.seq_labels.first().map(|s| s.0);
        let mut l = self.model.new_lane(ty, &[]);
        l.tab_id = first;
        self.model.lanes.push(l);
        self.dirty = true;
    }

    fn open_a_file(&mut self, now: f64) {
        match self.open_file.as_mut() { Some(f) => { if f() { self.dirty = true; } } None => self.say("Open the file from the tab bar first.", now) }
    }
}

// ---------------------------------------------------------------- the picture column

impl GelView {
    fn main_ui(&mut self, ui: &mut Ui, p: &'static Palette, now: f64) {
        let full = ui.max_rect();
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        // note at the bottom: padding 8 14, border-top
        let note = widgets::wrapped(ui.painter(), NOTE, theme::font(12.0), p.muted, full.width() - 28.0, 12.0 * 1.5);
        let note_h = note.size().y + 16.0 + 1.0;
        let note_r = Rect::from_min_max(pos2(full.min.x, full.max.y - note_h), full.max);
        ui.painter().rect_filled(note_r, 0.0, p.panel);
        ui.painter().line_segment([note_r.left_top() + vec2(0.0, 0.5), note_r.right_top() + vec2(0.0, 0.5)], Stroke::new(1.0_f32, p.line));
        ui.painter().galley(pos2(note_r.min.x + 14.0, note_r.min.y + 9.0), note, Color32::PLACEHOLDER);

        // the bar
        let bar_h = self.bar_ui(ui, p, full, now);
        let stage = Rect::from_min_max(pos2(full.min.x, full.min.y + bar_h), pos2(full.max.x, note_r.min.y));
        ui.painter().rect_filled(stage, 0.0, p.bg);
        // spread column: 44 wide, panel, border-right
        let col = Rect::from_min_size(stage.min, vec2(44.0, stage.height()));
        ui.painter().rect_filled(col, 0.0, p.panel);
        ui.painter().line_segment([col.right_top() - vec2(0.5, 0.0), col.right_bottom() - vec2(0.5, 0.0)], Stroke::new(1.0_f32, p.line));
        ui.painter().text(pos2(col.center().x, col.min.y + 14.0), Align2::CENTER_TOP, "Spread", theme::font(11.0), p.muted);
        let track = Rect::from_min_max(pos2(col.center().x - 10.0, col.min.y + 14.0 + 11.0 * 1.5 + 8.0), pos2(col.center().x + 10.0, col.max.y - 14.0));
        let mut spread = self.model.spread as f32;
        let tip = "Spread: slide up to run the gel longer and pull the bands apart, down to squeeze them together";
        if slider_v(ui, p, track, Id::new("gel-spread"), &mut spread, 0.5, 1.6, 0.02, tip) { self.model.spread = spread as f64; self.dirty = true; }

        // the picture, centred, with 14px around it
        let canvas_r = Rect::from_min_max(pos2(col.max.x, stage.min.y), stage.max);
        let (Some(lay), true) = (self.layout.clone(), true) else { return };
        let ink_cols = canvas::Colors { ink: p.ink, muted: p.muted };
        let mut scroll_ui = ui.new_child(UiBuilder::new().max_rect(canvas_r));
        scroll_ui.set_clip_rect(canvas_r);
        widgets::scroll_area(&mut scroll_ui, "gel-canvas", true, true, |ui| {
            let avail = canvas_r.width();
            let content_w = lay.w + 28.0;
            let (rect, resp) = ui.allocate_exact_size(vec2(content_w.max(avail), lay.h + 28.0), Sense::hover());
            let ox = rect.min.x + ((rect.width() - lay.w) / 2.0).max(14.0);
            let origin = pos2(ox, rect.min.y + 14.0);
            self.png_rect = Rect::from_min_size(origin, vec2(lay.w, lay.h));
            let painter = ui.painter().with_clip_rect(canvas_r.intersect(ui.clip_rect()));
            let hits = canvas::paint(&painter, origin, &lay, self.model.stain, self.model.exposure as f32, self.model.ladder_labels, &ink_cols);
            if let (Some(pos), true) = (ui.input(|i| i.pointer.hover_pos()), resp.contains_pointer() || ui.rect_contains_pointer(self.png_rect)) {
                if canvas_r.contains(pos) { if let Some(h) = hits.iter().find(|h| h.rect.contains(pos)) { tooltip_box(ui, pos, &h.text, rect); } }
            }
        });
    }

    /// The bar above the picture; returns its height.
    fn bar_ui(&mut self, ui: &mut Ui, p: &'static Palette, full: Rect, now: f64) -> f32 {
        let inner_w = full.width() - 28.0;
        let bg_slot = ui.painter().add(Shape::Noop);
        let mut bar = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(full.min + vec2(14.0, 8.0), vec2(inner_w, 400.0))));
        let mut pct_i = core_gel::GELS.iter().position(|g| g.percent == self.model.percent).unwrap_or(2);
        let labels = model::percent_labels();
        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let mut bottom = full.min.y + 8.0;
        let mut do_save: Option<&str> = None;
        let mut clear = false;
        let mut picture = false;
        bar.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
            ui.spacing_mut().interact_size.y = 0.0;
            bar_label(ui, p, "Gel");
            let w = dd_width(ui, label_refs[pct_i]);
            if widgets::dropdown_sz(ui, "gel-pct", &mut pct_i, &label_refs, Some(w), 13.0) { self.model.percent = core_gel::GELS[pct_i].percent; self.dirty = true; }
            bar_label(ui, p, "Stain");
            let mut st = self.model.stain;
            let w = dd_width(ui, model::STAIN_LABELS[st]);
            if widgets::dropdown_sz(ui, "gel-stain", &mut st, &model::STAIN_LABELS, Some(w), 13.0) { self.model.stain = st; self.dirty = true; }
            if widgets::checkbox(ui, &mut self.model.ladder_labels, "Ladder sizes").changed() { self.dirty = true; }
            bar_label(ui, p, "Brightness");
            let (r, _) = ui.allocate_exact_size(vec2(129.0, 18.0), Sense::hover());
            let mut e = self.model.exposure as f32;
            if slider_h(ui, p, r, Id::new("gel-exposure"), &mut e, 0.3, 2.0, 0.05) { self.model.exposure = e as f64; self.dirty = true; }
            if Btn::new("Save picture…").show(ui).clicked() { picture = true; }
            if Btn::new("Save as SVG…").show(ui).clicked() { do_save = Some("svg"); }
            if Btn::new("Save as PDF…").show(ui).clicked() { do_save = Some("pdf"); }
            if Btn::new("Clear lanes").show(ui).clicked() { clear = true; }
            if let Some((m, _)) = &self.msg {
                let g = widgets::text_galley(ui.painter(), m, theme::font(12.0), p.muted);
                let (r, _) = ui.allocate_exact_size(vec2(g.size().x, 30.0), Sense::hover());
                ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
            }
            bottom = ui.min_rect().max.y;
        });
        bottom = bottom.max(bar.min_rect().max.y);
        if picture { self.save_picture(ui, now); }
        if let Some(f) = do_save { self.save_figure(f, now); }
        if clear {
            // "Clear lanes" starts again from a single ladder
            let first = self.seq_labels.first().map(|s| s.0);
            let mut l = self.model.new_lane(LaneType::Ladder, &[]);
            l.tab_id = first;
            self.model.lanes = vec![l];
            self.dirty = true;
        }
        let h = bottom + 8.0 - full.min.y + 1.0;
        let r = Rect::from_min_size(full.min, vec2(full.width(), h));
        ui.painter().set(bg_slot, Shape::rect_filled(Rect::from_min_size(r.min, vec2(r.width(), h - 1.0)), 0.0, p.panel));
        ui.painter().line_segment([r.left_bottom() - vec2(0.0, 0.5), r.right_bottom() - vec2(0.0, 0.5)], Stroke::new(1.0_f32, p.line));
        h
    }

    /// "Save picture…": the picture is drawn offscreen at twice its size on white (`render::render_png`), whatever the window looks like.
    fn save_picture(&mut self, _ui: &mut Ui, now: f64) {
        if self.model.lanes.is_empty() { self.say("Add a lane first.", now); return; }
        let Some(lay) = self.layout.clone() else { self.say("Could not make the picture.", now); return };
        let png = render::render_png(&lay, self.model.stain, self.model.exposure as f32, self.model.ladder_labels, 2.0);
        match (self.save)("gel", &png, "png") { Ok(name) => self.say(&format!("Saved {name}"), now), Err(e) => self.say(&e, now) }
    }
    /// The picture as PNG bytes (for tests and callers that save it themselves).
    pub fn png(&self) -> Option<Vec<u8>> { let lay = self.layout.as_ref()?; Some(render::render_png(lay, self.model.stain, self.model.exposure as f32, self.model.ladder_labels, 2.0)) }
}

/// A `.dd-btn` in the bar is as wide as its current label (13px) plus 46px (12 + 10 padding, 10 gap, 12 chevron, 2 border);
/// the hidden sizer is absolutely placed, so the other options do not count.
fn dd_width(ui: &Ui, cur: &str) -> f32 {
    widgets::text_galley(ui.painter(), cur, theme::font(13.0), Color32::WHITE).size().x + 46.0
}

fn bar_label(ui: &mut Ui, p: &Palette, text: &str) {
    let g = widgets::text_galley(ui.painter(), text, theme::font(13.0), p.ink);
    let (r, _) = ui.allocate_exact_size(vec2(g.size().x, 31.5), Sense::hover());
    ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
}

fn tooltip_box(ui: &Ui, pos: egui::Pos2, text: &str, within: Rect) {
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("gel-tip")));
    let g = painter.layout_no_wrap(text.to_string(), theme::font(12.0), Color32::WHITE);
    let size = g.size() + vec2(16.0, 6.0);
    let x = (pos.x + 14.0).min(within.max.x - size.x - 4.0);
    let r = Rect::from_min_size(pos2(x, pos.y + 14.0), size);
    painter.rect_filled(r, CornerRadius::same(4), Color32::from_rgb(0x11, 0x11, 0x11));
    painter.galley(r.min + vec2(8.0, 3.0), g, Color32::WHITE);
}

// ---------------------------------------------------------------- small controls

/// The lane label box: 28px tall, radius 8, 12px text.
fn label_field(ui: &mut Ui, id: Id, text: &mut String, hint: &str, w: f32) -> bool {
    let p = pal(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    let focused = ui.memory(|m| m.has_focus(id));
    let hovered = ui.rect_contains_pointer(rect);
    if focused { ui.painter().rect_stroke(rect.expand(3.0), CornerRadius::same(11), Stroke::new(3.0_f32, p.focus_ring()), StrokeKind::Inside); }
    ui.painter().rect(rect, CornerRadius::same(8), p.panel, Stroke::new(1.0_f32, if focused || hovered { p.accent } else { p.ctl_line }), StrokeKind::Inside);
    let inner = rect.shrink2(vec2(10.0, 0.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let before = text.clone();
    child.add(egui::TextEdit::singleline(text).id(id).frame(false).font(theme::font(12.0)).text_color(p.ink)
        .hint_text(egui::RichText::new(hint).color(p.muted.gamma_multiply(0.8))).margin(Margin::ZERO).desired_width(inner.width()).vertical_align(egui::Align::Center));
    *text != before
}

#[derive(Clone, Copy)]
enum SqIcon { Left, Right, Close }

/// The 28x28 arrow and remove buttons of a lane head (`.gt-lane-head button`).
fn square_button(ui: &mut Ui, p: &Palette, icon: SqIcon, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let border = if resp.hovered() { p.accent } else { p.line };
    let fill = if resp.is_pointer_button_down_on() { p.accent_on_panel(28.0) } else { p.panel };
    ui.painter().rect(rect, CornerRadius::same(6), fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    let (c, s) = (rect.center(), Stroke::new(1.5_f32, p.ink));
    match icon {
        SqIcon::Close => icons::paint(ui.painter(), Rect::from_center_size(c, vec2(9.0, 9.0)), Icon::Close, p.ink),
        SqIcon::Left | SqIcon::Right => {
            let d = if matches!(icon, SqIcon::Left) { -1.0 } else { 1.0 };
            crate::icons::round_segment(ui.painter(), c - vec2(5.5 * d, 0.0), c + vec2(5.5 * d, 0.0), s);
            crate::icons::round_polyline(ui.painter(), &[c + vec2(2.0 * d, -3.5), c + vec2(5.5 * d, 0.0), c + vec2(2.0 * d, 3.5)], s);
        }
    }
    resp.on_hover_text(tip).clicked()
}

/// `input[type=range]` of app.css: 4px track in `--ctl-line`, a 16px accent thumb with a 2px panel ring and a 1px `--ctl-line` outline.
fn slider_h(ui: &mut Ui, p: &Palette, rect: Rect, id: Id, v: &mut f32, lo: f32, hi: f32, step: f32) -> bool {
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let (x0, x1) = (rect.min.x + 8.0, rect.max.x - 8.0);
    let mut changed = false;
    if let (true, Some(pos)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let t = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        let nv = ((lo + t * (hi - lo)) / step).round() * step;
        if (nv - *v).abs() > 1e-6 { *v = nv.clamp(lo, hi); changed = true; }
    }
    let t = (*v - lo) / (hi - lo);
    let cy = rect.center().y;
    ui.painter().rect_filled(Rect::from_min_max(pos2(rect.min.x, cy - 2.0), pos2(rect.max.x, cy + 2.0)), CornerRadius::same(2), p.ctl_line);
    thumb(ui, p, pos2(x0 + t * (x1 - x0), cy), resp.has_focus() || resp.dragged());
    changed
}

fn slider_v(ui: &mut Ui, p: &Palette, rect: Rect, id: Id, v: &mut f32, lo: f32, hi: f32, step: f32, tip: &str) -> bool {
    let resp = ui.interact(rect, id, Sense::click_and_drag()).on_hover_text(tip);
    let (y0, y1) = (rect.max.y - 8.0, rect.min.y + 8.0);
    let mut changed = false;
    if let (true, Some(pos)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let t = ((y0 - pos.y) / (y0 - y1)).clamp(0.0, 1.0);
        let nv = ((lo + t * (hi - lo)) / step).round() * step;
        if (nv - *v).abs() > 1e-6 { *v = nv.clamp(lo, hi); changed = true; }
    }
    let t = (*v - lo) / (hi - lo);
    let cx = rect.center().x;
    ui.painter().rect_filled(Rect::from_min_max(pos2(cx - 2.0, rect.min.y), pos2(cx + 2.0, rect.max.y)), CornerRadius::same(2), p.line);
    thumb(ui, p, pos2(cx, y0 + t * (y1 - y0)), resp.has_focus() || resp.dragged());
    changed
}

fn thumb(ui: &Ui, p: &Palette, c: egui::Pos2, focus: bool) {
    if focus { ui.painter().circle_filled(c, 8.0 + 3.0, p.accent_a(45.0)); }
    ui.painter().circle_filled(c, 9.0, p.ctl_line);
    ui.painter().circle_filled(c, 8.0, p.panel);
    ui.painter().circle_filled(c, 6.0, p.accent);
}

/// A tiny PNG writer (stored deflate blocks, no compression): enough to save the picture without another dependency.
pub mod png {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; } }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec(); body.extend(data);
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    }
    pub fn encode_rgba(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut raw = Vec::with_capacity(rgba.len() + h as usize);
        for y in 0..h as usize { raw.push(0); raw.extend(&rgba[y * w as usize * 4..(y + 1) * w as usize * 4]); }
        let mut z = vec![0x78, 0x01];
        let mut chunks = raw.chunks(65535).peekable();
        while let Some(c) = chunks.next() {
            z.push(if chunks.peek().is_none() { 1 } else { 0 });
            z.extend((c.len() as u16).to_le_bytes()); z.extend((!(c.len() as u16)).to_le_bytes()); z.extend(c);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &x in &raw { a = (a + x as u32) % 65521; b = (b + a) % 65521; }
        z.extend(((b << 16) | a).to_be_bytes());
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let mut ihdr = vec![]; ihdr.extend(w.to_be_bytes()); ihdr.extend(h.to_be_bytes()); ihdr.extend([8, 6, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr); chunk(&mut out, b"IDAT", &z); chunk(&mut out, b"IEND", &[]);
        out
    }
}
