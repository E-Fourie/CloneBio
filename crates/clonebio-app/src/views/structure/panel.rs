//! The chrome around the 3D canvas, in CloneBio's own widgets: the toolbar, the command line with its log, and the right-hand
//! panel (objects, selections, display, colour, sequence link, models).
use super::{cmd::FetchSource, scene::*, FetchDlg, StructureView};
use crate::{state::AppCtx, theme::{self, pal}, widgets::{self, Btn}};
use eframe::egui::{self, Align, Layout, Rect, Ui, vec2};

fn at(ui: &mut Ui, r: Rect, add: impl FnOnce(&mut Ui)) { ui.scope_builder(egui::UiBuilder::new().max_rect(r), add); }

pub fn toolbar(v: &mut StructureView, ui: &mut Ui, r: Rect, ctx: &mut AppCtx) {
    let p = pal(ui.ctx());
    ui.painter().rect_filled(r, 0.0, p.bar);
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0_f32, p.line));
    let ectx = ui.ctx().clone();
    at(ui, r.shrink2(vec2(12.0, 8.0)), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if Btn::new("Open…").small().show(ui).clicked() { v.open_dialog(ctx); }
            if Btn::new("Fetch PDB…").small().show(ui).clicked() { v.fetch = Some(FetchDlg { source: FetchSource::Pdb, id: String::new(), confirm: false }); }
            if Btn::new("AlphaFold…").small().show(ui).clicked() { v.fetch = Some(FetchDlg { source: FetchSource::AlphaFold, id: String::new(), confirm: false }); }
            for (src, id) in v.suggest.clone() { if v.sess.objs.is_empty() && Btn::new(&format!("Fetch {} {}…", if src == FetchSource::Pdb { "PDB" } else { "AlphaFold" }, id)).small().primary().show(ui).clicked() { v.fetch = Some(FetchDlg { source: src, id, confirm: true }); } }
            ui.add_space(8.0);
            let has = !v.sess.objs.is_empty();
            if Btn::new("Fit").small().enabled(has).show(ui).on_hover_text("Zoom to everything").clicked() { v.frame_all(); }
            if Btn::new("Orient").small().enabled(has).show(ui).on_hover_text("Standard orientation").clicked() { v.run("orient", ctx, &ectx); }
            let mut o = v.sess.cam.ortho;
            if widgets::checkbox(ui, &mut o, "Orthographic").changed() { v.sess.cam.ortho = o; }
            ui.add_space(8.0);
            let presets = ["Cartoon", "Sticks", "Spheres", "Surface"];
            for (k, nm) in presets.iter().enumerate() {
                if Btn::new(nm).small().enabled(has).show(ui).clicked() {
                    let line = match k { 0 => "hide everything, polymer; show cartoon, polymer", 1 => "hide everything; show sticks, not solvent", 2 => "hide everything; show spheres, not solvent", _ => "show surface, polymer" };
                    for part in line.split(';') { let t = part.trim(); v.run(t, ctx, &ectx); }
                }
            }
            ui.add_space(8.0);
            if Btn::new("Save image…").small().enabled(has).show(ui).clicked() { v.save_picture_dialog(ctx); }
            if Btn::new("Save session…").small().enabled(has).show(ui).clicked() { v.save_session_dialog(ctx); }
            if v.sess.n_states() > 1 {
                ui.add_space(8.0);
                let n = v.sess.n_states();
                let mut k = v.sess.state() + 1;
                if Btn::new(if v.playing { "Pause" } else { "Play" }).small().show(ui).clicked() { v.playing = !v.playing; }
                ui.spacing_mut().slider_width = 110.0;
                if ui.add(egui::Slider::new(&mut k, 1..=n).text("model")).changed() { v.sess.set_state(k - 1); v.playing = false; }
            }
            if v.busy { ui.label(egui::RichText::new("Fetching…").font(theme::font(12.0)).color(p.muted)); }
        });
    });
}

pub fn command_line(v: &mut StructureView, ui: &mut Ui, r: Rect, ctx: &mut AppCtx) {
    let p = pal(ui.ctx());
    ui.painter().rect_filled(r, 0.0, p.panel);
    ui.painter().hline(r.x_range(), r.top() + 0.5, egui::Stroke::new(1.0_f32, p.line));
    let ectx = ui.ctx().clone();
    let mut run: Option<String> = None;
    at(ui, r.shrink2(vec2(10.0, 6.0)), |ui| {
        let log_h = r.height() - 52.0;
        let (lr, _) = ui.allocate_exact_size(vec2(ui.available_width(), log_h), egui::Sense::hover());
        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(lr));
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(&mut lui, |ui| {
            for (t, err) in v.log.iter().rev().take(60).collect::<Vec<_>>().into_iter().rev() {
                ui.label(egui::RichText::new(t).font(theme::mono(11.5)).color(if *err { p.error } else if t.starts_with('>') { p.ink } else { p.muted }));
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("viewer>").font(theme::mono(12.0)).color(p.muted));
            let w = ui.available_width();
            let resp = widgets::TextInput::new(&mut v.cmd).hint("show sticks, resn LIG   ·   color red, chain A   ·   distance d1, /A/10/CA, /A/20/CA   ·   help").mono().width(w).id(egui::Id::new("struct-cmd")).show(ui);
            if resp.has_focus() {
                if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) && !v.history.is_empty() { let k = v.hist_pos_step(-1); v.cmd = v.history[k].clone(); }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) && !v.history.is_empty() { let k = v.hist_pos_step(1); v.cmd = if k >= v.history.len() { String::new() } else { v.history[k].clone() }; }
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { run = Some(std::mem::take(&mut v.cmd)); resp.request_focus(); }
        });
    });
    if let Some(l) = run { for part in l.split(';') { v.run(part.trim(), ctx, &ectx); } }
}

impl StructureView {
    fn hist_pos_step(&mut self, d: i32) -> usize {
        let n = self.history.len();
        let cur = self.hist_pos.unwrap_or(n);
        let next = (cur as i32 + d).clamp(0, n as i32) as usize;
        self.hist_pos = Some(next);
        next
    }
}

fn head(ui: &mut Ui, text: &str, open: &mut bool) {
    let r = widgets::section_label(ui, text);
    let r = r.interact(egui::Sense::click());
    if r.clicked() { *open = !*open; }
    ui.add_space(2.0);
}

pub fn side(v: &mut StructureView, ui: &mut Ui, r: Rect, ctx: &mut AppCtx) {
    let p = pal(ui.ctx());
    let ectx = ui.ctx().clone();
    ui.painter().rect_filled(r, 0.0, p.panel);
    ui.painter().vline(r.left() + 0.5, r.y_range(), egui::Stroke::new(1.0_f32, p.line));
    let mut todo: Vec<String> = vec![];
    at(ui, r.shrink2(vec2(12.0, 8.0)), |ui| {
        widgets::scroll_area(ui, "struct-side", true, false, |ui| {
            ui.set_width(r.width() - 28.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            // objects
            head(ui, "Objects", &mut true);
            if v.sess.objs.is_empty() { ui.label(egui::RichText::new("Nothing loaded.").font(theme::font(12.5)).color(p.muted)); }
            let names: Vec<(String, bool)> = v.sess.objs.iter().map(|o| (o.name.clone(), o.visible)).collect();
            let mut remove: Option<String> = None;
            for (k, (name, vis)) in names.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let mut on = *vis;
                    if widgets::checkbox(ui, &mut on, "").changed() { v.sess.objs[k].visible = on; v.sess.geom_dirty = true; }
                    ui.label(egui::RichText::new(name).font(theme::semibold(12.5)).color(if *vis { p.ink } else { p.muted }));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (lab, kind) in [("C", 4), ("L", 3), ("H", 2), ("S", 1), ("A", 0)] {
                            let resp = Btn::new(lab).small().show(ui);
                            widgets::button_menu(&resp, |ui| {
                                let sel = name.clone();
                                match kind {
                                    0 => { for (t, c) in [("zoom", format!("zoom {sel}")), ("center", format!("center {sel}")), ("orient", format!("orient {sel}")), ("assign secondary structure", "dss".into()), ("delete", format!("delete {sel}"))] { if widgets::ctx_item(ui, t, "", true) { todo.push(c); ui.close(); } } if widgets::ctx_item(ui, "align to first object", "", k > 0) { todo.push(format!("super {sel}, {}", names[0].0)); ui.close(); } }
                                    1 => { for rep in ["lines", "sticks", "spheres", "cartoon", "surface", "labels", "cross"] { if widgets::ctx_item(ui, rep, "", true) { todo.push(if rep == "labels" { format!("label {sel}") } else { format!("show {rep}, {sel}") }); ui.close(); } } }
                                    2 => { for rep in ["lines", "sticks", "spheres", "cartoon", "surface", "labels", "cross", "everything"] { if widgets::ctx_item(ui, rep, "", true) { todo.push(format!("hide {rep}, {sel}")); ui.close(); } } }
                                    3 => { for (t, c) in [("residue names", "label {s}, resn+resi"), ("atom names", "label {s}, name"), ("chains", "label {s} and name CA, chain"), ("B-factor", "label {s}, b")] { if widgets::ctx_item(ui, t, "", true) { todo.push(c.replace("{s}", &sel)); ui.close(); } } }
                                    _ => { for (t, key) in SCHEME_LABELS.iter().zip(SCHEME_KEYS.iter()) { if widgets::ctx_item(ui, t, "", true) { todo.push(format!("color {key}, {sel}")); ui.close(); } } ui.separator(); for c in ["red", "green", "blue", "yellow", "orange", "cyan", "magenta", "white", "gray"] { if widgets::ctx_item(ui, c, "", true) { todo.push(format!("color {c}, {sel}")); ui.close(); } } }
                                }
                            });
                        }
                    });
                });
                if let Some(o) = v.sess.objs.get(k) { if !o.s.title.is_empty() { ui.label(egui::RichText::new(format!("{}{}", o.s.title.chars().take(70).collect::<String>(), if o.s.resolution.is_some() { format!("  ·  {} Å", o.s.resolution.unwrap()) } else { String::new() })).font(theme::font(11.0)).color(p.muted)); } }
            }
            let _ = &mut remove;
            // selections
            if !v.sess.sel_order.is_empty() {
                ui.add_space(8.0);
                head(ui, "Selections", &mut true);
                for name in v.sess.sel_order.clone() {
                    let n = v.sess.sels.get(&name).map(|m| Session::count(m)).unwrap_or(0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("({name})")).font(theme::mono(12.0)).color(p.accent_strong));
                        ui.label(egui::RichText::new(format!("{n} atoms")).font(theme::font(11.5)).color(p.muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let resp = Btn::new("A").small().show(ui);
                            widgets::button_menu(&resp, |ui| {
                                for (t, c) in [("zoom", format!("zoom {name}")), ("show sticks", format!("show sticks, {name}")), ("show spheres", format!("show spheres, {name}")), ("show surface", format!("show surface, {name}")), ("hide", format!("hide everything, {name}")), ("label residues", format!("label {name}")), ("colour by element", format!("color element, {name}")), ("remove atoms", format!("remove {name}")), ("delete selection", format!("delete {name}"))] { if widgets::ctx_item(ui, t, "", true) { todo.push(c); ui.close(); } }
                            });
                        });
                    });
                }
            }
            if !v.sess.measures.is_empty() {
                ui.add_space(8.0);
                head(ui, "Measurements", &mut true);
                for m in v.sess.measures.clone() { let val = v.sess.measure_value(&m).unwrap_or(0.0); ui.horizontal(|ui| { ui.label(egui::RichText::new(format!("{}  {:.2}{}", m.name, val, if m.kind == 0 { " Å" } else { "°" })).font(theme::mono(12.0)).color(p.ink)); ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if widgets::icon_button_ex(ui, crate::icons::Icon::Close, "Delete", true, 12.0).clicked() { todo.push(format!("delete {}", m.name)); } }); }); }
            }
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Click selects").font(theme::font(12.0)).color(p.muted));
            let mut pm = v.pick_mode;
            widgets::segmented(ui, &mut pm, &["Atom", "Residue", "Chain", "Object"]);
            v.pick_mode = pm;
            // selection by expression
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Select by expression").font(theme::font(12.0)).color(p.muted));
            let resp = widgets::TextInput::new(&mut v.sel_text).hint("chain A and resi 10-50 and name CA").mono().width(ui.available_width()).show(ui);
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !v.sel_text.trim().is_empty() { todo.push(format!("select sele, {}", v.sel_text)); }
            ui.horizontal_wrapped(|ui| { for (t, e) in [("Ligand", "organic"), ("Water", "solvent"), ("Helix", "helix"), ("Sheet", "sheet"), ("Sidechains", "sidechain")] { if Btn::new(t).small().show(ui).clicked() { todo.push(format!("select sele, {e}")); } } });
            // colour
            ui.add_space(10.0);
            head(ui, "Colour", &mut true);
            let mut ix = v.scheme_ix;
            let w = ui.available_width();
            widgets::dropdown_w(ui, "struct-scheme", &mut ix, &SCHEME_LABELS, Some(w));
            v.scheme_ix = ix;
            ui.horizontal(|ui| { if Btn::new("Apply to selection").small().show(ui).clicked() { let t = if v.sess.sels.contains_key("sele") { "sele" } else { "all" }; todo.push(format!("color {}, {t}", SCHEME_KEYS[v.scheme_ix])); } if Btn::new("Apply to all").small().show(ui).clicked() { todo.push(format!("color {}, all", SCHEME_KEYS[v.scheme_ix])); } });
            // display
            ui.add_space(10.0);
            head(ui, "Display", &mut true);
            ui.spacing_mut().slider_width = 84.0;
            let (mut fc, mut bc) = (v.sess.cam.front_cut as f32, v.sess.cam.back_cut as f32);
            if ui.add(egui::Slider::new(&mut fc, 0.0..=0.95).text("front slab")).changed() { v.sess.cam.front_cut = fc as f64; }
            if ui.add(egui::Slider::new(&mut bc, 0.0..=0.95).text("back slab")).changed() { v.sess.cam.back_cut = bc as f64; }
            let st = &mut v.sess.settings;
            let (mut sr, mut ss, mut tr) = (st.stick_radius, st.sphere_scale, 1.0 - st.surf_alpha);
            let mut dirty = false;
            if ui.add(egui::Slider::new(&mut sr, 0.05..=0.6).text("stick radius")).changed() { st.stick_radius = sr; dirty = true; }
            if ui.add(egui::Slider::new(&mut ss, 0.1..=1.5).text("sphere scale")).changed() { st.sphere_scale = ss; dirty = true; }
            if ui.add(egui::Slider::new(&mut tr, 0.0..=0.9).text("see-through")).changed() { st.surf_alpha = 1.0 - tr; }
            let mut fov = v.sess.cam.fov as f32;
            if ui.add(egui::Slider::new(&mut fov, 8.0..=70.0).text("perspective")).changed() { v.sess.cam.fov = fov as f64; }
            let st = &mut v.sess.settings;
            widgets::checkbox(ui, &mut st.depth_cue, "Depth cue").changed();
            if widgets::checkbox(ui, &mut st.helix_tube, "Helices as tubes").changed() { dirty = true; for o in v.sess.objs.iter_mut() { o.invalidate(); } }
            if dirty { v.sess.geom_dirty = true; }
            ui.label(egui::RichText::new("Background").font(theme::font(12.0)).color(p.muted));
            ui.horizontal(|ui| { for (n, c) in [("black", [0.0f32, 0.0, 0.0]), ("dark", [0.08, 0.09, 0.11]), ("grey", [0.5, 0.5, 0.52]), ("white", [1.0, 1.0, 1.0])] { if Btn::new(n).small().show(ui).clicked() { v.sess.settings.bg = c; } } });
            // sequence link
            if let Some(doc) = v.doc.clone() {
                ui.add_space(10.0);
                head(ui, "Open sequence", &mut true);
                ui.label(egui::RichText::new(format!("{} ({} {})", doc.name, doc.seq.len(), if doc.molecule == "protein" { "aa" } else { "bp" })).font(theme::font(12.0)).color(p.ink));
                if !v.link_msg.is_empty() { ui.label(egui::RichText::new(v.link_msg.clone()).font(theme::font(11.5)).color(p.muted)); }
                if Btn::new("Colour by match").small().show(ui).clicked() { todo.push("color match, all".into()); }
            }
            if !v.attribution.is_empty() { ui.add_space(10.0); ui.label(egui::RichText::new(v.attribution.clone()).font(theme::font(10.5)).color(p.muted)); }
            if !v.sess.objs.is_empty() { ui.add_space(10.0); ui.label(egui::RichText::new("Left drag rotate · shift drag or middle drag pan · right drag or scroll zoom · alt drag roll · click select · double click centre").font(theme::font(10.5)).color(p.muted)); }
        });
    });
    for c in todo { v.run(&c, ctx, &ectx); }
}
