//! The Structure Viewer: a 3D molecular viewer (tool view `ViewKind::Structure`).
//!
//! * `gl`      OpenGL renderer drawn from an egui paint callback (impostor spheres, cylinders, ribbon and surface meshes, MSAA, PNG export)
//! * `scene`   objects, representations, colours, selections, measurements, vertex building (no egui, no GL)
//! * `cmd`     the viewer's command line
//! * `camera`  orbit, zoom, pan, roll, slab, perspective or orthographic
//! The pure parts (readers, DSSP, selection language, geometry, surface, cartoon) are `clonebio_core::structure`.
use crate::{icons::Icon, state::AppCtx, theme::{self, pal}, view::View, widgets::{self, Btn, Dialog}};
use clonebio_core::{formats::Doc, structure};
use eframe::egui::{self, Align2, Color32, PointerButton, Pos2, Rect, Sense, Stroke, Ui, vec2, pos2};
use std::sync::{Arc, Mutex};

pub mod camera;
pub mod cmd;
pub mod gl;
pub mod panel;
pub mod scene;

use cmd::{FetchSource, Request};
use scene::*;

type FetchSlot = Arc<Mutex<Option<Result<clonebio_net::structure_fetch::Fetched, String>>>>;

pub fn make(doc: Option<Doc>) -> Box<dyn View> { let mut v = StructureView::new(); if let Some(d) = doc { v.set_doc(d) } Box::new(v) }

/// Structure ids named in a record: PDB ids (`PDB:1UBQ`, `PDB 1UBQ`) and UniProt accessions (`UniProtKB...:P69905`, or the record's own accession).
pub fn structure_ids(doc: &Doc) -> Vec<(FetchSource, String)> {
    let mut out: Vec<(FetchSource, String)> = vec![];
    let hay = format!("{} {}", serde_json::to_string(&doc.meta).unwrap_or_default(), serde_json::to_string(&doc.features).unwrap_or_default());
    let words: Vec<&str> = hay.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()).collect();
    for (i, w) in words.iter().enumerate() {
        let wl = w.to_ascii_lowercase();
        let next = words.get(i + 1).copied().unwrap_or("");
        if wl == "pdb" { if let Ok(id) = clonebio_net::structure_fetch::check_pdb_id(next) { if !out.iter().any(|o| o.1 == id) { out.push((FetchSource::Pdb, id)) } } }
        if wl.starts_with("uniprotkb") || wl == "uniprot" || wl == "swissprot" { for k in 1..=3 { if let Ok(id) = clonebio_net::structure_fetch::check_uniprot(words.get(i + k).copied().unwrap_or("")) { if !out.iter().any(|o| o.1 == id) { out.push((FetchSource::AlphaFold, id)) } break } } }
    }
    if let Some(a) = doc.meta.accession.as_deref() { if let Ok(id) = clonebio_net::structure_fetch::check_uniprot(a.split('.').next().unwrap_or("")) { if !out.iter().any(|o| o.1 == id) { out.push((FetchSource::AlphaFold, id)) } } }
    out
}

pub struct FetchDlg { pub source: FetchSource, pub id: String, pub confirm: bool }

pub struct StructureView {
    pub sess: Session,
    gpu: gl::Shared,
    pub cmd: String,
    pub history: Vec<String>,
    pub(crate) hist_pos: Option<usize>,
    pub log: Vec<(String, bool)>,
    pub doc: Option<Doc>,
    pub link_chain: usize,
    pub link_msg: String,
    pub fetch: Option<FetchDlg>,
    slot: Option<FetchSlot>,
    pub busy: bool,
    pub pick_mode: usize,
    pub scheme_ix: usize,
    pub playing: bool,
    last_play: f64,
    pub hud: String,
    pub attribution: String,
    key: u64,
    pending_png: Option<(String, Option<u32>, Option<u32>)>,
    pub open_sections: [bool; 5],
    pub sel_text: String,
    pub fps: f32,
    canvas: Rect,
    pub save_dir: Option<std::path::PathBuf>,
    #[allow(dead_code)] // not called today; kept as part of the module's helper set
    focus_cmd: bool,
    pending_path: Option<String>,
    pub suggest: Vec<(FetchSource, String)>,
}

impl StructureView {
    pub fn new() -> StructureView {
        StructureView { sess: Session::new(), gpu: Arc::new(Mutex::new(gl::Gpu::default())), cmd: String::new(), history: vec![], hist_pos: None, log: vec![("Type help for the commands. Drag to rotate, scroll to zoom, shift-drag to pan.".into(), false)], doc: None, link_chain: 0, link_msg: String::new(), fetch: None, slot: None, busy: false, pick_mode: 1, scheme_ix: 1, playing: false, last_play: 0.0, hud: String::new(), attribution: String::new(), key: 0, pending_png: None, open_sections: [true, true, false, true, false], sel_text: String::new(), fps: 8.0, canvas: Rect::NOTHING, save_dir: None, focus_cmd: false, pending_path: None, suggest: vec![] }
    }

    pub fn say(&mut self, t: impl Into<String>, err: bool) { self.log.push((t.into(), err)); if self.log.len() > 200 { self.log.remove(0); } }

    /// Add a structure from file text; zooms to it when it is the first object.
    pub fn load_text(&mut self, name: &str, text: &str, origin: &str, attribution: &str) -> Result<usize, String> {
        let mut s = scene::parse_struct_text(name, text)?;
        if origin.contains("alphafold") || origin.contains("AlphaFold") { s.source = "AlphaFold DB".into(); } else if origin.contains("rcsb") { s.source = "RCSB PDB".into(); }
        let first = self.sess.objs.is_empty();
        let nm = std::path::Path::new(name).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| name.to_string());
        let i = self.sess.add(&nm, s, origin, attribution);
        if !attribution.is_empty() { self.attribution = attribution.to_string(); }
        if first { if let Some((c, r)) = self.sess.bounds(None) { self.sess.cam.frame(c, r); let pts = self.sess.points(None); self.sess.cam.orient(&pts); self.sess.cam.frame(c, r); } }
        self.sess.picked = None;
        let o = &self.sess.objs[i];
        let msg = format!("Loaded {}: {} atoms, {} residues, {} chain{}{}", o.name, crate::fmt_int(o.n_atoms()), o.res.iter().filter(|r| !r.hetero).count(), o.s.chains().len(), if o.s.chains().len() == 1 { "" } else { "s" }, if o.s.n_models() > 1 { format!(", {} models", o.s.n_models()) } else { String::new() });
        self.say(msg, false);
        if !self.sess.objs[i].ss_from_file { self.say("No helix or sheet records in the file: secondary structure assigned from coordinates (DSSP).", false); }
        self.link_sequence();
        Ok(i)
    }
    /// Load a file's bytes (PDB or mmCIF, plain or gzip).
    pub fn load_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<usize, String> {
        let raw = if structure::is_gzip(bytes) { clonebio_net::structure_fetch::gunzip(bytes, clonebio_net::structure_fetch::MAX_TEXT)? } else { bytes.to_vec() };
        let text = String::from_utf8_lossy(&raw).into_owned();
        let name = name.strip_suffix(".gz").unwrap_or(name);
        self.load_text(name, &text, "file", "")
    }

    /// Colour residues by whether they match the open sequence and remember the mapping message.
    pub fn link_sequence(&mut self) {
        let Some(doc) = self.doc.clone() else { return };
        if doc.molecule != "protein" && doc.molecule != "DNA" { return }
        let mut best: Option<(usize, String, f64, usize)> = None;
        for (oi, o) in self.sess.objs.iter().enumerate() {
            for cs in structure::seqmap::chain_sequences(o.atoms()) {
                if (cs.molecule == "protein") != (doc.molecule == "protein") { continue }
                if let Ok(m) = structure::seqmap::map_to_sequence(&cs, &doc.seq) { if best.as_ref().is_none_or(|b| m.aligned > b.3) { best = Some((oi, cs.chain.clone(), m.identity, m.aligned)) } }
            }
        }
        if let Some((oi, chain, ident, aligned)) = best {
            if let Ok((m, per)) = cmd::map_chain_to_doc(&self.sess.objs[oi], &chain, &doc.seq) {
                self.sess.objs[oi].matches = Some(per);
                self.link_msg = format!("{}: chain {} lines up with the open sequence: {} residues, {:.0}% identical", self.sess.objs[oi].name, chain, m.pairs.len(), if ident <= 1.0 { ident * 100.0 } else { ident });
                let _ = aligned;
            }
        }
    }

    fn frame(&self, w: f32, h: f32) -> gl::Frame {
        let st = &self.sess.settings;
        let c = &self.sess.cam;
        let (near, far) = c.near_far();
        gl::Frame {
            view: c.view(), proj: c.proj((w / h.max(1.0)) as f64), bg: st.bg, ortho: c.ortho,
            fog_start: (near + (far - near) * st.fog_start as f64) as f32, fog_end: far as f32, fog_strength: if st.depth_cue { 0.8 } else { 0.0 },
            ambient: st.ambient, diffuse: 0.75, specular: st.specular, shininess: st.shininess, surf_alpha: st.surf_alpha, line_width: st.line_width,
        }
    }

    fn handle(&mut self, req: Request, ctx: &mut AppCtx, ectx: &egui::Context) {
        match req {
            Request::Fetch { source, id } => { self.fetch = Some(FetchDlg { source, id, confirm: true }); }
            Request::Load(p, name) => {
                let path = expand(&p);
                match std::fs::read(&path) {
                    Ok(b) => { let nm = name.unwrap_or_else(|| path.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or(p.clone())); if let Err(e) = self.load_bytes(&nm, &b) { self.say(e, true) } }
                    Err(e) => self.say(format!("Could not read {p}: {e}"), true),
                }
            }
            Request::Png { path, w, h } => { self.pending_png = Some((path, w, h)); ectx.request_repaint(); }
            Request::SavePdb(path, sel) => {
                let mask = sel.as_deref().map(|s| self.sess.select(s)).transpose();
                match mask {
                    Err(e) => self.say(e, true),
                    Ok(mask) => {
                        let mut text = String::new();
                        for (k, o) in self.sess.objs.iter().enumerate() {
                            let mut s = o.s.clone();
                            if let Some(m) = &mask { for model in s.models.iter_mut() { let mut i = 0; model.retain(|_| { let keep = m[k][i]; i += 1; keep }); } }
                            if s.models[0].is_empty() { continue }
                            text.push_str(&structure::pdb::write_models(&s));
                        }
                        match std::fs::write(expand(&path), text) { Ok(_) => self.say(format!("Saved {path}"), false), Err(e) => self.say(format!("Could not save: {e}"), true) }
                    }
                }
            }
            Request::SaveSession(path) => match self.save_session(&expand(&path)) { Ok(_) => self.say(format!("Saved session {path}"), false), Err(e) => self.say(e, true) },
            Request::Play(p) => self.playing = p && self.sess.n_states() > 1,
            Request::OpenFile => self.open_dialog(ctx),
        }
    }

    pub fn run(&mut self, line: &str, ctx: &mut AppCtx, ectx: &egui::Context) {
        if line.trim().is_empty() { return }
        self.say(format!("> {line}"), false);
        if self.history.last().map(|s| s.as_str()) != Some(line) { self.history.push(line.to_string()) }
        self.hist_pos = None;
        match self.sess.exec(line) {
            Ok(out) => { if !out.text.is_empty() { self.say(out.text, false) } for r in out.requests { self.handle(r, ctx, ectx) } }
            Err(e) => self.say(e, true),
        }
    }

    pub fn open_dialog(&mut self, ctx: &mut AppCtx) {
        let Some(n) = ctx.glue.native.clone() else { return };
        let ff = vec![clonebio_host::dialogs::FileFilter { name: "Structures".into(), extensions: ["pdb", "ent", "cif", "mmcif", "gz", "cbs"].iter().map(|s| s.to_string()).collect() }, clonebio_host::dialogs::FileFilter { name: "All files".into(), extensions: vec!["*".into()] }];
        if let Some(paths) = n.dialogs.open_dialog(&clonebio_host::dialogs::OpenDialog { title: Some("Open a structure".into()), directory: false, multi: true, filters: ff }) {
            for p in paths {
                match std::fs::read(&p) {
                    Ok(b) => {
                        let name = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                        if name.ends_with(".cbs") { if let Err(e) = self.load_session(&String::from_utf8_lossy(&b)) { self.say(e, true) } }
                        else if let Err(e) = self.load_bytes(&name, &b) { self.say(e, true) }
                    }
                    Err(e) => self.say(format!("Could not read the file: {e}"), true),
                }
            }
        }
    }

    pub fn save_picture_dialog(&mut self, ctx: &mut AppCtx) {
        let Some(n) = ctx.glue.native.clone() else { return };
        let name = self.sess.objs.first().map(|o| o.name.clone()).unwrap_or_else(|| "structure".into());
        if let Some(p) = n.dialogs.save_dialog(&clonebio_host::dialogs::SaveDialog { default_path: format!("{name}.png"), filters: vec![clonebio_host::dialogs::FileFilter { name: "PNG picture".into(), extensions: vec!["png".into()] }] }) {
            let (w, h) = (self.canvas.width().max(100.0) as u32 * 2, self.canvas.height().max(100.0) as u32 * 2);
            self.pending_png = Some((p.to_string_lossy().to_string(), Some(w), Some(h)));
        }
    }
    pub fn save_session_dialog(&mut self, ctx: &mut AppCtx) {
        let Some(n) = ctx.glue.native.clone() else { return };
        if let Some(p) = n.dialogs.save_dialog(&clonebio_host::dialogs::SaveDialog { default_path: "session.cbs".into(), filters: vec![clonebio_host::dialogs::FileFilter { name: "Structure session".into(), extensions: vec!["cbs".into()] }] }) {
            match self.save_session(&p) { Ok(_) => self.say(format!("Saved {}", p.display()), false), Err(e) => self.say(e, true) }
        }
    }

    /// A session file: every object's coordinates (all models), the commands that styled it, the camera and the settings.
    pub fn save_session(&self, path: &std::path::Path) -> Result<(), String> {
        let st = &self.sess.settings;
        let c = &self.sess.cam;
        let objs: Vec<serde_json::Value> = self.sess.objs.iter().map(|o| serde_json::json!({ "name": o.name, "pdb": structure::pdb::write_models(&o.s), "origin": o.origin, "attribution": o.attribution, "visible": o.visible, "source": o.s.source, "id": o.s.id, "title": o.s.title }))
            .collect();
        let script: Vec<&String> = self.sess.script.iter().filter(|l| { let w = l.split_whitespace().next().unwrap_or(""); !matches!(w, "align" | "super" | "fit" | "remove" | "delete") }).collect();
        let j = serde_json::json!({ "clonebio-structure-session": 1, "objects": objs, "script": script,
            "camera": { "target": c.target, "rot": c.rot, "dist": c.dist, "fov": c.fov, "ortho": c.ortho, "radius": c.radius, "front": c.front_cut, "back": c.back_cut },
            "settings": { "stick_radius": st.stick_radius, "sphere_scale": st.sphere_scale, "line_width": st.line_width, "bg": st.bg, "depth_cue": st.depth_cue, "ambient": st.ambient, "specular": st.specular, "surf_alpha": st.surf_alpha, "probe": st.probe, "helix_tube": st.helix_tube } });
        std::fs::write(path, serde_json::to_string_pretty(&j).unwrap()).map_err(|e| format!("Could not save the session: {e}"))
    }
    pub fn load_session(&mut self, text: &str) -> Result<(), String> {
        let j: serde_json::Value = serde_json::from_str(text).map_err(|_| "That is not a structure session file.".to_string())?;
        if j.get("clonebio-structure-session").is_none() { return Err("That is not a structure session file.".into()) }
        self.sess = Session::new();
        for o in j["objects"].as_array().ok_or("The session has no objects.")? {
            let mut s = structure::pdb::parse(o["pdb"].as_str().unwrap_or(""))?;
            s.source = o["source"].as_str().unwrap_or("").into(); s.id = o["id"].as_str().unwrap_or("").into(); s.title = o["title"].as_str().unwrap_or("").into();
            let i = self.sess.add(o["name"].as_str().unwrap_or("obj"), s, o["origin"].as_str().unwrap_or(""), o["attribution"].as_str().unwrap_or(""));
            self.sess.objs[i].visible = o["visible"].as_bool().unwrap_or(true);
        }
        for l in j["script"].as_array().into_iter().flatten() { if let Some(l) = l.as_str() { let _ = self.sess.exec(l); } }
        let c = &j["camera"];
        let f = |k: &str| c[k].as_f64().unwrap_or(0.0);
        let cam = &mut self.sess.cam;
        if let Some(t) = c["target"].as_array() { for k in 0..3 { cam.target[k] = t[k].as_f64().unwrap_or(0.0) } }
        if let Some(r) = c["rot"].as_array() { for i in 0..3 { for k in 0..3 { cam.rot[i][k] = r[i][k].as_f64().unwrap_or(0.0) } } }
        cam.dist = f("dist").max(1.0); cam.fov = f("fov").max(5.0); cam.ortho = c["ortho"].as_bool().unwrap_or(false); cam.radius = f("radius").max(1.0); cam.front_cut = f("front"); cam.back_cut = f("back");
        let s = &j["settings"];
        let st = &mut self.sess.settings;
        let g = |k: &str, d: f32| s[k].as_f64().map(|x| x as f32).unwrap_or(d);
        st.stick_radius = g("stick_radius", st.stick_radius); st.sphere_scale = g("sphere_scale", st.sphere_scale); st.line_width = g("line_width", st.line_width); st.ambient = g("ambient", st.ambient);
        st.specular = g("specular", st.specular); st.surf_alpha = g("surf_alpha", st.surf_alpha); st.probe = g("probe", st.probe); st.depth_cue = s["depth_cue"].as_bool().unwrap_or(true); st.helix_tube = s["helix_tube"].as_bool().unwrap_or(false);
        if let Some(b) = s["bg"].as_array() { for k in 0..3 { st.bg[k] = b[k].as_f64().unwrap_or(0.0) as f32 } }
        self.sess.geom_dirty = true;
        self.say("Session opened.", false);
        Ok(())
    }

    fn poll_fetch(&mut self, ctx: &mut AppCtx) {
        let Some(s) = self.slot.clone() else { return };
        let done = s.lock().unwrap().take();
        if let Some(r) = done {
            self.slot = None; self.busy = false;
            match r {
                Err(e) => { self.say(e.clone(), true); ctx.toast(e); }
                Ok(f) => {
                    let name = f.name.clone();
                    match self.load_text(&format!("{name}{}", if f.mmcif { ".cif" } else { ".pdb" }), &f.text, &f.url, &f.attribution) {
                        Ok(_) => { let l = self.sess.objs.len() - 1; self.sess.objs[l].s.source = f.source.clone(); if f.source == "AlphaFold DB" { let m = vec![true; self.sess.objs[l].n_atoms()]; self.sess.objs[l].recolor(&m, &Scheme::Plddt, l); self.sess.geom_dirty = true; } self.say(format!("Source: {}  {}", f.source, f.attribution), false) }
                        Err(e) => self.say(e, true),
                    }
                }
            }
        }
    }

    fn start_fetch(&mut self, source: FetchSource, id: String, ectx: &egui::Context) {
        let slot: FetchSlot = Arc::new(Mutex::new(None));
        let (s, c) = (slot.clone(), ectx.clone());
        std::thread::spawn(move || {
            let tr = clonebio_net::transport::UreqTransport::new();
            let r = match source { FetchSource::Pdb => clonebio_net::structure_fetch::fetch_pdb(&id, &tr), FetchSource::AlphaFold => clonebio_net::structure_fetch::fetch_alphafold(&id, &tr) };
            *s.lock().unwrap() = Some(r);
            c.request_repaint();
        });
        self.slot = Some(slot); self.busy = true;
    }

    fn fetch_dialog(&mut self, ectx: &egui::Context) {
        let Some(d) = self.fetch.as_mut() else { return };
        let mut open = true;
        let (mut go, mut cancel) = (false, false);
        let (title, host, what) = match d.source { FetchSource::Pdb => ("Fetch from the PDB", "files.rcsb.org", "the PDB id"), FetchSource::AlphaFold => ("Fetch an AlphaFold model", "alphafold.ebi.ac.uk", "the UniProt accession") };
        let src = d.source;
        let mut id = d.id.clone();
        let mut confirm = d.confirm;
        Dialog::new("structure-fetch", title).width(480.0).height(320.0).show(ectx, &mut open, |ui| {
            let p = pal(ui.ctx());
            if !confirm || id.is_empty() {
                ui.label(egui::RichText::new(if src == FetchSource::Pdb { "PDB id (4 characters, like 1UBQ)" } else { "UniProt accession (like P69905)" }).font(theme::font(13.0)).color(p.muted));
                widgets::TextInput::new(&mut id).hint(if src == FetchSource::Pdb { "1UBQ" } else { "P69905" }).width(ui.available_width()).show(ui);
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new(format!("This sends {} ({}) to {host}, and nothing else, over the internet. {}", what, id.trim().to_uppercase(), if src == FetchSource::Pdb { "The Protein Data Bank's data is public (CC0)." } else { "AlphaFold DB models are licensed CC-BY 4.0; the attribution is kept with the structure." })).font(theme::font(13.0)).color(p.ink));
            widgets::dialog_buttons(ui, |ui| {
                if Btn::new("Fetch").primary().show(ui).clicked() { go = true }
                if Btn::new("Cancel").show(ui).clicked() { cancel = true }
            });
        });
        confirm = true; let _ = confirm;
        d.id = id.clone();
        if go {
            let ok = match src { FetchSource::Pdb => clonebio_net::structure_fetch::check_pdb_id(&id), FetchSource::AlphaFold => clonebio_net::structure_fetch::check_uniprot(&id) };
            match ok { Ok(v) => { self.fetch = None; self.start_fetch(src, v, ectx); } Err(e) => { self.say(e, true); } }
        } else if cancel || !open { self.fetch = None; }
    }

    pub fn frame_all(&mut self) { if let Some((c, r)) = self.sess.bounds(None) { self.sess.cam.frame(c, r); } }
}

impl Default for StructureView {
    fn default() -> Self {
        Self::new()
    }
}

fn expand(p: &str) -> std::path::PathBuf {
    if let Some(r) = p.strip_prefix("~/") { if let Some(h) = std::env::var_os("HOME") { return std::path::PathBuf::from(h).join(r) } }
    std::path::PathBuf::from(p)
}

impl View for StructureView {
    fn title(&self) -> String { match self.sess.objs.len() { 0 => "Structure Viewer".into(), 1 => self.sess.objs[0].name.clone(), n => format!("{} + {}", self.sess.objs[0].name, n - 1) } }
    fn icon(&self) -> Icon { Icon::Protein }
    fn meta(&self) -> String { let n: usize = self.sess.objs.iter().map(|o| o.n_atoms()).sum(); if n == 0 { String::new() } else { format!("{} atoms", crate::fmt_int(n)) } }
    fn set_doc(&mut self, doc: Doc) { self.suggest = structure_ids(&doc); self.doc = Some(doc); self.link_sequence(); }
    fn doc(&self) -> Option<&Doc> { self.doc.as_ref() }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let ectx = ui.ctx().clone();
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.panel);
        self.poll_fetch(ctx);
        if self.busy { ectx.request_repaint_after(std::time::Duration::from_millis(200)); }
        // model playback
        if self.playing && self.sess.n_states() > 1 {
            let now = ectx.input(|i| i.time);
            if now - self.last_play > 1.0 / self.fps.max(1.0) as f64 { self.last_play = now; let n = self.sess.n_states(); let k = (self.sess.state() + 1) % n; self.sess.set_state(k); }
            ectx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        // layout: toolbar on top, panel on the right, command line at the bottom, the canvas in the middle
        let (tool_h, panel_w, cmd_h) = (46.0, 292.0, 128.0);
        let tool = Rect::from_min_size(full.min, vec2(full.width(), tool_h));
        let side = Rect::from_min_max(pos2(full.right() - panel_w, full.top() + tool_h), full.max);
        let cmdr = Rect::from_min_max(pos2(full.left(), full.bottom() - cmd_h), pos2(side.left(), full.bottom()));
        let canvas = Rect::from_min_max(pos2(full.left(), full.top() + tool_h), pos2(side.left(), cmdr.top()));
        self.canvas = canvas;
        panel::toolbar(self, ui, tool, ctx);
        self.canvas_ui(ui, canvas, ctx);
        panel::command_line(self, ui, cmdr, ctx);
        panel::side(self, ui, side, ctx);
        self.fetch_dialog(&ectx);
        let n = self.sess.objs.len();
        ctx.status = if n == 0 { "Open a .pdb or .cif file, or fetch one from the PDB or AlphaFold.".into() } else { self.hud.clone() };
    }
}

impl StructureView {
    fn canvas_ui(&mut self, ui: &mut Ui, r: Rect, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let ectx = ui.ctx().clone();
        let st_bg = self.sess.settings.bg;
        let bgc = Color32::from_rgb((st_bg[0] * 255.0) as u8, (st_bg[1] * 255.0) as u8, (st_bg[2] * 255.0) as u8);
        ui.painter().rect_filled(r, 0.0, bgc);
        let resp = ui.allocate_rect(r, Sense::click_and_drag());
        let (w, h) = (r.width(), r.height());
        // input
        let (shift, alt, cmdk) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt, i.modifiers.command || i.modifiers.ctrl));
        let mut moved = false;
        if resp.dragged() {
            let d = resp.drag_delta();
            if resp.dragged_by(PointerButton::Primary) {
                if shift { self.sess.cam.pan(d.x as f64, d.y as f64, h as f64) } else if alt || cmdk { self.sess.cam.roll(d.x as f64 * 0.01) } else { self.sess.cam.orbit(d.x as f64 * 0.008, d.y as f64 * 0.008) }
            } else if resp.dragged_by(PointerButton::Secondary) { self.sess.cam.zoom(-d.y as f64 * 0.01) }
            else if resp.dragged_by(PointerButton::Middle) { self.sess.cam.pan(d.x as f64, d.y as f64, h as f64) }
            moved = true;
        }
        if resp.hovered() {
            let (sc, z) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if shift { if sc != egui::Vec2::ZERO { self.sess.cam.pan(sc.x as f64, sc.y as f64, h as f64); moved = true } }
            else if alt { if sc.y != 0.0 { self.sess.cam.front_cut = (self.sess.cam.front_cut + sc.y as f64 * 0.002).clamp(0.0, 0.95); moved = true } }
            else { if sc.y != 0.0 { self.sess.cam.zoom(sc.y as f64 * 0.003); moved = true } if sc.x != 0.0 { self.sess.cam.orbit(sc.x as f64 * 0.004, 0.0); moved = true } }
            if (z - 1.0).abs() > 1e-4 { self.sess.cam.zoom((z as f64).ln()); moved = true }
        }
        let _ = moved;
        // picking
        let local = |pos: Pos2| (pos.x - r.left(), pos.y - r.top());
        if resp.clicked_by(PointerButton::Primary) || resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let (x, y) = local(pos);
                let hit = self.sess.pick(x as f64, y as f64, w as f64, h as f64);
                if resp.double_clicked() { if let Some((oi, i)) = hit { self.sess.cam.target = self.sess.objs[oi].atoms()[i].pos; } }
                else { self.select_picked(hit, shift); }
            }
        }
        if resp.hovered() && !resp.dragged() {
            if let Some(pos) = resp.hover_pos() { let (x, y) = local(pos); if let Some((oi, i)) = self.sess.pick(x as f64, y as f64, w as f64, h as f64) { self.hud = self.sess.describe(oi, i); } else if self.sess.picked.is_none() { self.hud.clear(); } }
        }
        // GPU
        if self.sess.geom_dirty { let g = self.sess.build_geom(); let mut gp = self.gpu.lock().unwrap(); gp.pending = Some(g); gp.dirty = true; }
        let frame = self.frame(w, h);
        {
            let mut gp = self.gpu.lock().unwrap();
            let key = { let mut k = 0xcbf29ce484222325u64; for f in frame.view.iter().chain(frame.proj.iter()).chain(frame.bg.iter()) { k = (k ^ f.to_bits() as u64).wrapping_mul(0x100000001b3) } for f in [frame.fog_start, frame.fog_end, frame.fog_strength, frame.ambient, frame.specular, frame.shininess, frame.surf_alpha, frame.line_width] { k = (k ^ f.to_bits() as u64).wrapping_mul(0x100000001b3) } k };
            if key != self.key { self.key = key; gp.dirty = true; }
            gp.frame = Some(frame.clone());
            if let Some((path, cw, ch)) = self.pending_png.take() {
                let (cw, ch) = (cw.unwrap_or((w * 2.0) as u32).max(16), ch.unwrap_or((h * 2.0) as u32).max(16));
                let mut f2 = frame.clone();
                f2.proj = self.sess.cam.proj(cw as f64 / ch as f64);
                f2.line_width = (frame.line_width * cw as f32 / w.max(1.0)).clamp(1.0, 8.0);
                gp.capture = Some(gl::CaptureReq { w: cw, h: ch, frame: f2 });
                self.pending_path = Some(path);
            }
        }
        if self.sess.objs.iter().any(|o| o.visible) { ui.painter().add(gl::callback(r, self.gpu.clone())); }
        // a finished picture
        let cap = self.gpu.lock().unwrap().captured.take();
        if let Some(c) = cap {
            match c {
                Ok((cw, ch, px)) => { if let Some(path) = self.pending_path.take() { let img = image::RgbaImage::from_raw(cw, ch, px); match img.map(|i| i.save(expand(&path))) { Some(Ok(_)) => { self.say(format!("Saved {path} ({cw} x {ch})"), false); ctx.toast(format!("Saved {path}")) } _ => self.say("Could not write the picture.", true) } } }
                Err(e) => self.say(e, true),
            }
        }
        { let gp = self.gpu.lock().unwrap(); if !gp.error.is_empty() { let m = gp.error.clone(); drop(gp); ui.painter().text(r.center(), Align2::CENTER_CENTER, m, theme::font(14.0), Color32::from_rgb(240, 120, 110)); } }
        if self.sess.objs.is_empty() {
            let ink = if (st_bg[0] + st_bg[1] + st_bg[2]) / 3.0 > 0.5 { Color32::from_gray(60) } else { Color32::from_gray(190) };
            ui.painter().text(r.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, "Structure Viewer", theme::semibold(18.0), ink);
            // wrapped and centred, so a narrow pane shows all of it instead of cutting it at both edges
            let mut job = eframe::egui::text::LayoutJob::default();
            job.append("Open a .pdb or .cif file, drop one here, or fetch from the PDB or AlphaFold DB.", 0.0, eframe::egui::TextFormat { font_id: theme::font(13.0), color: ink.gamma_multiply(0.8), ..Default::default() });
            job.wrap.max_width = (r.width() - 40.0).max(80.0); job.halign = eframe::egui::Align::Center;
            let g = ui.painter().layout_job(job);
            ui.painter().galley(r.center() + vec2(0.0, 14.0 - 9.0), g, Color32::PLACEHOLDER);
        }
        self.overlays(ui, r, bgc, p);
        // dropped structure files are handled by the app's open flow; hint while dragging over
        if ectx.input(|i| !i.raw.hovered_files.is_empty()) && resp.hovered() { ui.painter().rect_stroke(r.shrink(3.0), 4.0, Stroke::new(2.0_f32, p.accent_strong), egui::StrokeKind::Inside); }
    }

    fn select_picked(&mut self, hit: Option<(usize, usize)>, add: bool) {
        self.sess.picked = hit;
        let Some((oi, i)) = hit else { if !add { self.sess.delete_sel("sele"); self.hud.clear(); } return };
        self.hud = self.sess.describe(oi, i);
        let mut masks: Vec<Vec<bool>> = self.sess.objs.iter().map(|o| vec![false; o.n_atoms()]).collect();
        {
            let o = &self.sess.objs[oi];
            let a = o.atoms();
            match self.pick_mode {
                0 => masks[oi][i] = true,
                1 => { let r = &o.res[o.res_of[i] as usize]; for k in r.start..r.end { masks[oi][k] = true } }
                2 => { for k in 0..a.len() { if a[k].chain == a[i].chain { masks[oi][k] = true } } }
                _ => { for k in 0..a.len() { masks[oi][k] = true } }
            }
        }
        if add { if let Some(old) = self.sess.sels.get("sele") { for (m, o) in masks.iter_mut().zip(old) { for k in 0..m.len().min(o.len()) { m[k] = m[k] || o[k] } } } }
        let n = Session::count(&masks);
        self.sess.set_sel("sele", masks);
        self.sess.script.retain(|l| !l.starts_with("select sele"));
        self.say(format!("{}   [{} atoms in sele]", self.hud, n), false);
    }

    fn overlays(&mut self, ui: &mut Ui, r: Rect, bg: Color32, p: &theme::Palette) {
        let (w, h) = (r.width() as f64, r.height() as f64);
        let painter = ui.painter_at(r);
        let lum = (bg.r() as f32 + bg.g() as f32 + bg.b() as f32) / 765.0;
        let ink = if lum > 0.5 { Color32::from_rgb(20, 24, 30) } else { Color32::from_rgb(235, 238, 240) };
        let to = |x: f64, y: f64| pos2(r.left() + x as f32, r.top() + y as f32);
        // labels
        let st = &self.sess.settings;
        let lc = st.label_color.map(|c| Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8)).unwrap_or(ink);
        let font = theme::semibold(st.label_size);
        for o in self.sess.objs.iter().filter(|o| o.visible) {
            if o.labels.is_empty() { continue }
            let a = o.atoms();
            for (i, t) in &o.labels {
                if o.reps.get(*i).is_none_or(|x| x & R_LABELS == 0) { continue }
                if let Some((x, y, d)) = self.sess.cam.project(a[*i].pos, w, h) { let (n, f) = self.sess.cam.near_far(); if d > n && d < f { painter.text(to(x + 4.0, y - 4.0), Align2::LEFT_BOTTOM, t, font.clone(), lc); } }
            }
        }
        // measurement values
        for m in &self.sess.measures {
            let Some(v) = self.sess.measure_value(m) else { continue };
            let pts: Vec<_> = m.pts.iter().filter_map(|(o, a)| self.sess.objs.get(*o).and_then(|ob| ob.atoms().get(*a)).map(|x| x.pos)).collect();
            if pts.len() != m.pts.len() { continue }
            let mid = match m.kind { 0 => [(pts[0][0] + pts[1][0]) / 2.0, (pts[0][1] + pts[1][1]) / 2.0, (pts[0][2] + pts[1][2]) / 2.0], _ => pts[1] };
            if let Some((x, y, _)) = self.sess.cam.project(mid, w, h) { painter.text(to(x, y), Align2::CENTER_CENTER, if m.kind == 0 { format!("{v:.2} \u{00c5}") } else { format!("{v:.1}\u{00b0}") }, theme::semibold(12.0), Color32::from_rgb(255, 214, 80)); }
        }
        // selection squares
        let sel = ["sele"].iter().filter_map(|n| self.sess.sels.get(*n)).next();
        if let Some(masks) = sel {
            let mut drawn = 0;
            for (oi, m) in masks.iter().enumerate() {
                let Some(o) = self.sess.objs.get(oi) else { continue };
                if !o.visible { continue }
                let a = o.atoms();
                for i in 0..m.len().min(a.len()) { if m[i] && o.reps[i] & !R_LABELS != 0 && drawn < 4000 {
                    if let Some((x, y, _)) = self.sess.cam.project(a[i].pos, w, h) { painter.rect_filled(Rect::from_center_size(to(x, y), vec2(6.0, 6.0)), 1.0, Color32::from_rgb(255, 80, 190)); drawn += 1; }
                } }
            }
        }
        // axes gizmo
        let c0 = pos2(r.left() + 44.0, r.bottom() - 44.0);
        for (k, (nm, col)) in [("x", Color32::from_rgb(235, 90, 90)), ("y", Color32::from_rgb(110, 200, 110)), ("z", Color32::from_rgb(100, 140, 240))].iter().enumerate() {
            let v = [self.sess.cam.rot[0][k], -self.sess.cam.rot[1][k]];
            let e = c0 + vec2(v[0] as f32, v[1] as f32) * 26.0;
            painter.line_segment([c0, e], Stroke::new(2.0_f32, *col));
            painter.text(e + vec2(v[0] as f32, v[1] as f32) * 7.0, Align2::CENTER_CENTER, nm, theme::font(11.0), *col);
        }
        // HUD
        if !self.hud.is_empty() {
            let g = painter.layout_no_wrap(self.hud.clone(), theme::mono(11.5), ink);
            let rc = Rect::from_min_size(pos2(r.left() + 84.0, r.bottom() - 10.0 - g.size().y - 6.0), g.size() + vec2(14.0, 8.0));
            painter.rect_filled(rc, 6.0, Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 190));
            painter.galley(rc.min + vec2(7.0, 4.0), g, ink);
        }
        if !self.attribution.is_empty() { painter.text(pos2(r.right() - 8.0, r.top() + 8.0), Align2::RIGHT_TOP, self.attribution.chars().take(120).collect::<String>(), theme::font(10.5), ink.gamma_multiply(0.7)); }
        let _ = p;
    }
}

/// Screenshot scenes (`--view structure`, `structure-sticks`, `structure-surface`, `structure-hsg`, `structure-ens`): the test structures are read from
/// the core crate's fixtures at run time, so nothing is compiled into the binary.
pub fn demo(name: &str) -> Option<AppCtx> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../clonebio-core/tests/fixtures/structure/");
    let read = |f: &str| std::fs::read(format!("{dir}{f}")).ok();
    let mut v = StructureView::new();
    let mut a = AppCtx::default();
    let ex = |v: &mut StructureView, cmds: &[&str]| { for c in cmds { if let Err(e) = v.sess.exec(c) { v.say(e, true); } } };
    match name {
        "structure-empty" => {}
        "structure-hsg" => { v.load_bytes("1HSG.pdb", &read("1HSG.pdb")?).ok()?; ex(&mut v, &["show surface, chain A and polymer", "set transparency, 0.55", "color slate, chain A and polymer", "color white, chain B and polymer", "show sticks, organic", "color element, organic", "select pocket, byres (polymer within 4.5 of organic)", "show sticks, pocket", "zoom organic"]); v.sess.cam.zoom(-1.0); }
        "structure-sticks" => { v.load_bytes("1CRN.pdb", &read("1CRN.pdb")?).ok()?; ex(&mut v, &["hide everything", "show sticks", "color element", "label name CA, resn+resi", "distance d1, /A/10/CA, /A/30/CA"]); }
        "structure-surface" => { v.load_bytes("1UBQ.pdb", &read("1UBQ.pdb")?).ok()?; ex(&mut v, &["show surface, polymer", "color hydro", "set transparency, 0.2"]); }
        "structure-ens" => { v.load_bytes("1L2Y.pdb.gz", &read("1L2Y.pdb.gz")?).ok()?; ex(&mut v, &["hide everything", "show cartoon", "show sticks, polymer", "color rainbow"]); }
        "structure-rainbow" => { v.load_bytes("2LZM.pdb", &read("2LZM.pdb")?).ok()?; ex(&mut v, &["color rainbow, polymer", "bg_color white"]); }
        _ => { v.load_bytes("1UBQ.pdb", &read("1UBQ.pdb")?).ok()?; ex(&mut v, &["color ss, polymer"]); }
    }
    a.open_view(crate::view::ViewKind::Structure, Box::new(v));
    Some(a)
}
