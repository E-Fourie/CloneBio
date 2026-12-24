//! The viewer commands, run against a [`Session`].
//!
//! `load fetch show hide color select deselect delete remove zoom center orient reset turn distance angle dihedral label bg_color set
//!  png save align super fit rms rms_cur count_atoms frame play stop enable disable dss spectrum clip help`
//!
//! Arguments are comma separated as is common in molecular viewers (`show sticks, chain A and resi 10-50`). A command that needs the window (fetching, files,
//! pictures) leaves a [`Request`] for the view.
use super::scene::*;
use clonebio_core::structure::{self, geom::*, model::*, seqmap};

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Load(String, Option<String>),
    Fetch { source: FetchSource, id: String },
    Png { path: String, w: Option<u32>, h: Option<u32> },
    SaveSession(String),
    SavePdb(String, Option<String>),
    Play(bool),
    OpenFile,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchSource { Pdb, AlphaFold }

pub struct Out { pub text: String, pub requests: Vec<Request> }

/// Split on commas that are not inside quotes or brackets.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = vec![];
    let (mut depth, mut q) = (0i32, None::<char>);
    let mut cur = String::new();
    for c in s.chars() {
        match (c, q) {
            ('"' | '\'', None) => { q = Some(c); cur.push(c) }
            (c2, Some(qc)) if c2 == qc => { q = None; cur.push(c) }
            ('(', None) => { depth += 1; cur.push(c) }
            (')', None) => { depth -= 1; cur.push(c) }
            (',', None) if depth == 0 => { out.push(cur.trim().to_string()); cur.clear() }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() || !out.is_empty() { out.push(cur.trim().to_string()) }
    out
}

pub const HELP: &str = "load path [, name]  fetch ID  fetch af:UNIPROT  show rep [, sel]  hide rep [, sel]  color name|scheme [, sel]  select name, expr  deselect  delete name|all  remove sel  zoom [sel]  center [sel]  orient [sel]  reset  turn x|y|z, deg  distance [name,] a, b  angle [name,] a, b, c  dihedral [name,] a, b, c, d  label sel, expr  bg_color c  set name, value  png file [, w, h]  save file [, sel]  align mobile, target  super  fit  rms_cur a, b  count_atoms [sel]  frame n  play  stop  enable/disable obj  dss  spectrum [sel]  clip front|back, 0-1  help.  reps: lines sticks spheres cartoon surface labels cross everything.  color schemes: element chain ss b restype rainbow hydro plddt match.";

fn unquote(s: &str) -> String { let t = s.trim(); if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) { t[1..t.len() - 1].to_string() } else { t.to_string() } }

fn state_changing(cmd: &str) -> bool { matches!(cmd, "show" | "hide" | "color" | "select" | "deselect" | "delete" | "remove" | "label" | "bg_color" | "set" | "distance" | "angle" | "dihedral" | "dss" | "spectrum" | "align" | "super" | "fit" | "enable" | "disable") }

impl Session {
    fn sel_arg(&self, a: Option<&String>) -> Result<Vec<Vec<bool>>, String> { match a { Some(s) if !s.is_empty() => self.select(s), _ => self.select("all") } }

    pub fn exec(&mut self, line: &str) -> Result<Out, String> {
        let line = line.trim();
        let mut o = Out { text: String::new(), requests: vec![] };
        if line.is_empty() || line.starts_with('#') { return Ok(o) }
        // Both forms are accepted: "cmd arg, arg" and "cmd(arg, arg)"
        let (cmd, rest) = match line.find(|c: char| c.is_whitespace() || c == '(') {
            Some(i) if line.as_bytes()[i] == b'(' && line.ends_with(')') => (line[..i].to_string(), line[i + 1..line.len() - 1].to_string()),
            Some(i) => (line[..i].to_string(), line[i..].trim().to_string()),
            None => (line.to_string(), String::new()),
        };
        let cmd = cmd.to_ascii_lowercase();
        let args = split_args(&rest);
        // `select` is special: the expression may hold commas only inside parentheses, handled by split_args already
        let n_sel_before = self.sels.len();
        let _ = n_sel_before;
        match cmd.as_str() {
            "help" | "?" => o.text = HELP.into(),
            "load" => {
                let p = args.first().map(|a| unquote(a)).ok_or("load needs a file name.")?;
                o.requests.push(Request::Load(p, args.get(1).map(|a| unquote(a))));
            }
            "fetch" => {
                let id = args.first().map(|a| unquote(a)).ok_or("fetch needs an id, like 1ubq or af:P69905.")?;
                let (src, id) = if id.len() > 3 && id[..3].eq_ignore_ascii_case("af:") { (FetchSource::AlphaFold, id[3..].to_string()) } else { (FetchSource::Pdb, id) };
                let src = if args.iter().any(|a| a.to_ascii_lowercase().contains("alphafold") || a.eq_ignore_ascii_case("type=af")) { FetchSource::AlphaFold } else { src };
                if src == FetchSource::Pdb { structure_check_pdb(&id)? } else { structure_check_uniprot(&id)? }
                o.requests.push(Request::Fetch { source: src, id });
            }
            "show" | "hide" => {
                let rep = args.first().ok_or_else(|| format!("{cmd} needs a representation, like {cmd} cartoon."))?;
                let bit = rep_bit(rep).ok_or_else(|| format!("'{rep}' is not a representation (lines, sticks, spheres, cartoon, surface, labels, cross, everything)."))?;
                let m = self.sel_arg(args.get(1))?;
                if cmd == "show" {
                    if bit == R_ALL { return Err("Show everything is not a thing; choose a representation.".into()) }
                    self.show(bit, &m);
                } else { self.hide(bit, &m); }
                o.text = format!("{} {} ({} atoms)", if cmd == "show" { "Showing" } else { "Hiding" }, rep, Session::count(&m));
            }
            "color" | "colour" => {
                let c = args.first().ok_or("color needs a colour or scheme, like color red, chain A.")?;
                let sch = Scheme::parse(c).ok_or_else(|| format!("'{c}' is not a colour name, #rrggbb, or scheme (element chain ss b restype rainbow hydro plddt match)."))?;
                let m = self.sel_arg(args.get(1))?;
                self.color(&sch, &m);
                o.text = format!("Coloured {} atoms", Session::count(&m));
            }
            "spectrum" => { let m = self.sel_arg(args.first())?; self.color(&Scheme::Rainbow, &m); o.text = "Rainbow from N to C".into(); }
            "dss" => {
                for ob in self.objs.iter_mut() { ob.s.helices.clear(); ob.s.sheets.clear(); ob.rebuild(); }
                self.geom_dirty = true; o.text = "Secondary structure assigned from coordinates (DSSP)".into();
            }
            "select" | "sele" | "sel" => {
                let (name, expr) = if args.len() >= 2 { (args[0].clone(), args[1..].join(", ")) } else if args.len() == 1 { ("sele".to_string(), args[0].clone()) } else { return Err("select needs an expression, like select ligand, organic.".into()) };
                let name = name.trim_start_matches('(').trim_end_matches(')').to_string();
                let m = self.select(&expr)?;
                let n = Session::count(&m);
                self.set_sel(&name, m);
                o.text = format!("Selection \"{name}\" defined with {n} atoms");
            }
            "deselect" => { self.delete_sel("sele"); o.text = "Selection cleared".into(); }
            "delete" => {
                let t = args.first().ok_or("delete needs a name or all.")?.clone();
                if t == "all" || t == "*" { self.objs.clear(); self.sels.clear(); self.sel_order.clear(); self.measures.clear(); self.picked = None; o.text = "Everything deleted".into(); }
                else if let Some(i) = self.obj_by_name(&t) {
                    self.objs.remove(i);
                    for v in self.sels.values_mut() { if v.len() > i { v.remove(i); } }
                    self.measures.retain(|m| m.pts.iter().all(|p| p.0 != i));
                    for m in self.measures.iter_mut() { for p in m.pts.iter_mut() { if p.0 > i { p.0 -= 1 } } }
                    self.picked = None; self.prune_sels();
                    o.text = format!("Deleted {t}");
                } else if self.delete_sel(&t) { o.text = format!("Deleted selection {t}") }
                else if let Some(k) = self.measures.iter().position(|m| m.name == t) { self.measures.remove(k); o.text = format!("Deleted {t}") }
                else { return Err(format!("There is no object, selection or measurement called '{t}'.")) }
                self.geom_dirty = true;
            }
            "remove" => {
                let m = self.select(args.first().ok_or("remove needs a selection.")?)?;
                let n = Session::count(&m);
                for (ob, mk) in self.objs.iter_mut().zip(&m) {
                    if !mk.iter().any(|b| *b) { continue }
                    for model in ob.s.models.iter_mut() { let mut k = 0; model.retain(|_| { let keep = !mk.get(k).copied().unwrap_or(false); k += 1; keep }); }
                    let mut k = 0; ob.reps.retain(|_| { let keep = !mk[k]; k += 1; keep });
                    let mut k = 0; ob.col.retain(|_| { let keep = !mk[k]; k += 1; keep });
                    ob.labels.clear(); ob.matches = None;
                    ob.s.conect.clear();
                    if ob.s.models[0].is_empty() { ob.visible = false; }
                    else { ob.rebuild(); }
                }
                self.objs.retain(|ob| !ob.s.models[0].is_empty());
                self.sels.clear(); self.sel_order.clear(); self.measures.clear(); self.picked = None;
                self.geom_dirty = true;
                o.text = format!("Removed {n} atoms");
            }
            "zoom" | "center" => {
                let m = self.sel_arg(args.first())?;
                let (c, r) = self.bounds(Some(&m)).ok_or("Nothing is selected.")?;
                if cmd == "zoom" { self.cam.frame(c, r); } else { self.cam.target = c; }
            }
            "orient" => {
                let m = self.sel_arg(args.first())?;
                let pts = self.points(Some(&m));
                let (c, r) = self.bounds(Some(&m)).ok_or("Nothing is selected.")?;
                self.cam.orient(&pts);
                self.cam.frame(c, r);
            }
            "reset" => { self.cam.rot = super::camera::IDENT; if let Some((c, r)) = self.bounds(None) { self.cam.frame(c, r) } }
            "turn" => {
                let ax = args.first().ok_or("turn needs an axis (x, y or z) and an angle in degrees.")?.to_ascii_lowercase();
                let deg: f64 = args.get(1).and_then(|a| a.parse().ok()).ok_or("turn needs an angle in degrees.")?;
                let v = match ax.as_str() { "x" => [1.0, 0.0, 0.0], "y" => [0.0, 1.0, 0.0], "z" => [0.0, 0.0, 1.0], _ => return Err("The axis must be x, y or z.".into()) };
                self.cam.turn_world(v, deg.to_radians());
            }
            "clip" => {
                let side = args.first().ok_or("clip needs front or back and a number from 0 to 1.")?.to_ascii_lowercase();
                let v: f64 = args.get(1).and_then(|a| a.parse().ok()).ok_or("clip needs a number from 0 to 1.")?;
                match side.as_str() { "front" | "near" => self.cam.front_cut = v.clamp(0.0, 0.95), "back" | "far" => self.cam.back_cut = v.clamp(0.0, 0.95), "off" | "reset" => { self.cam.front_cut = 0.0; self.cam.back_cut = 0.0 } _ => return Err("clip takes front or back.".into()) }
                self.geom_dirty = true;
            }
            "distance" | "dist" | "angle" | "dihedral" => {
                let need = match cmd.as_str() { "distance" | "dist" => 2, "angle" => 3, _ => 4 };
                let (name, sels) = if args.len() == need { (None, &args[..]) } else if args.len() == need + 1 { (Some(args[0].clone()), &args[1..]) } else { return Err(format!("{cmd} needs {need} selections (and an optional name first).")) };
                let mut pts = vec![];
                for s in sels {
                    let m = self.select(s)?;
                    let hit: Vec<(usize, usize)> = m.iter().enumerate().flat_map(|(oi, v)| v.iter().enumerate().filter(|(_, b)| **b).map(move |(i, _)| (oi, i))).collect();
                    if hit.is_empty() { return Err(format!("The selection '{s}' is empty.")) }
                    // several atoms: the one nearest the centre of the selection
                    let ps: Vec<V3> = hit.iter().map(|(oi, i)| self.objs[*oi].atoms()[*i].pos).collect();
                    let c = centre_of_mass(&ps, &[]);
                    let best = (0..hit.len()).min_by(|&a, &b| distance(ps[a], c).partial_cmp(&distance(ps[b], c)).unwrap()).unwrap();
                    pts.push(hit[best]);
                }
                let kind = match need { 2 => 0, 3 => 1, _ => 2 };
                let nm = name.unwrap_or_else(|| format!("{}{:02}", match kind { 0 => "dist", 1 => "angle", _ => "dihedral" }, self.measures.len() + 1));
                let m = Measure { name: nm.clone(), kind, pts };
                let v = self.measure_value(&m).ok_or("Could not measure.")?;
                o.text = format!("{nm}: {:.2}{}", v, if kind == 0 { " A" } else { " degrees" });
                self.measures.push(m);
                self.geom_dirty = true;
            }
            "label" => {
                let m = self.sel_arg(args.first())?;
                let expr = args.get(1..).map(|a| a.join(", ")).unwrap_or_default();
                let expr = if expr.is_empty() { "resn+resi".to_string() } else { expr };
                for (ob, mk) in self.objs.iter_mut().zip(&m) {
                    for i in 0..mk.len() { if mk[i] { let t = format_label(ob, i, &expr); ob.labels.insert(i, t); ob.reps[i] |= R_LABELS; } }
                }
                o.text = format!("Labelled {} atoms", Session::count(&m));
            }
            "bg_color" | "bg" => { let c = parse_color(args.first().ok_or("bg_color needs a colour.")?).ok_or("That is not a colour name or #rrggbb.")?; self.settings.bg = c; self.geom_dirty = true; }
            "set" => {
                let k = args.first().ok_or("set needs a setting name and a value.")?.to_ascii_lowercase();
                let v = args.get(1).map(|a| unquote(a)).unwrap_or_default();
                let f = || v.parse::<f32>().map_err(|_| format!("'{v}' is not a number."));
                let b = || matches!(v.to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes");
                let st = &mut self.settings;
                match k.as_str() {
                    "stick_radius" => st.stick_radius = f()?.clamp(0.02, 2.0), "sphere_scale" => st.sphere_scale = f()?.clamp(0.05, 5.0), "line_width" => st.line_width = f()?.clamp(1.0, 8.0),
                    "bg_color" => st.bg = parse_color(&v).ok_or("That is not a colour.")?, "depth_cue" | "fog" => st.depth_cue = b(), "ambient" => st.ambient = f()?.clamp(0.0, 1.5),
                    "specular" => st.specular = f()?.clamp(0.0, 1.5), "shininess" => st.shininess = f()?.clamp(1.0, 200.0), "transparency" | "surface_alpha" => { let t = f()?; st.surf_alpha = if k == "transparency" { 1.0 - t.clamp(0.0, 1.0) } else { t.clamp(0.0, 1.0) } }
                    "solvent_radius" | "surface_probe" => st.probe = f()?.clamp(0.0, 3.0), "cartoon_tube" | "cartoon_helix_tube" => st.helix_tube = b(), "cartoon_loop_radius" => st.loop_radius = f()?.clamp(0.05, 1.0),
                    "label_size" => st.label_size = f()?.clamp(6.0, 60.0), "label_color" => st.label_color = Some(parse_color(&v).ok_or("That is not a colour.")?),
                    "orthoscopic" | "ortho" => self.cam.ortho = b(), "field_of_view" | "fov" => { let x = f()?.clamp(5.0, 90.0); st.fov = x; self.cam.fov = x as f64 }
                    "fog_start" => st.fog_start = f()?.clamp(0.0, 1.0),
                    _ => return Err(format!("'{k}' is not a setting I know (stick_radius sphere_scale line_width bg_color depth_cue ambient specular shininess transparency solvent_radius cartoon_tube cartoon_loop_radius label_size label_color orthoscopic field_of_view fog_start).")),
                }
                // per-selection set of a representation setting is not supported; say so rather than silently apply it everywhere
                if args.len() > 2 { o.text = "Note: settings apply to the whole scene; the selection was ignored.".into(); }
                for ob in self.objs.iter_mut() { ob.invalidate(); }
                self.geom_dirty = true;
            }
            "png" => {
                let p = unquote(args.first().ok_or("png needs a file name.")?);
                let w = args.get(1).and_then(|a| a.parse().ok());
                let h = args.get(2).and_then(|a| a.parse().ok());
                o.requests.push(Request::Png { path: p, w, h });
            }
            "save" => {
                let p = unquote(args.first().ok_or("save needs a file name (.pdb or .cbs).")?);
                if p.to_ascii_lowercase().ends_with(".cbs") { o.requests.push(Request::SaveSession(p)) } else { o.requests.push(Request::SavePdb(p, args.get(1).cloned())) }
            }
            "align" | "super" | "fit" => {
                if args.len() < 2 { return Err(format!("{cmd} needs a mobile and a target selection.")) }
                o.text = self.align(&args[0], &args[1], cmd == "fit")?;
            }
            "rms_cur" | "rms" => {
                if args.len() < 2 { return Err("rms_cur needs two selections with the same number of atoms.".into()) }
                let (a, b) = (self.coords_of(&args[0])?, self.coords_of(&args[1])?);
                if a.len() != b.len() { return Err(format!("The selections have {} and {} atoms; they must match.", a.len(), b.len())) }
                o.text = format!("RMS = {:.3} A over {} atoms (no fitting)", rmsd_no_fit(&a, &b), a.len());
            }
            "count_atoms" => { let m = self.sel_arg(args.first())?; o.text = format!("{} atoms", Session::count(&m)); }
            "frame" => { let k: usize = args.first().and_then(|a| a.parse().ok()).ok_or("frame needs a number.")?; self.set_state(k.saturating_sub(1)); }
            "play" | "mplay" => o.requests.push(Request::Play(true)),
            "stop" | "mstop" => o.requests.push(Request::Play(false)),
            "enable" | "disable" => {
                let t = args.first().ok_or("enable needs an object name.")?;
                let on = cmd == "enable";
                if t == "all" { for ob in self.objs.iter_mut() { ob.visible = on } } else { let i = self.obj_by_name(t).ok_or_else(|| format!("There is no object called '{t}'."))?; self.objs[i].visible = on; }
                self.geom_dirty = true;
            }
            "openfile" => o.requests.push(Request::OpenFile),
            other => return Err(format!("'{other}' is not a command here. Type help.")),
        }
        if state_changing(&cmd) { self.script.push(line.to_string()) }
        Ok(o)
    }

    pub fn coords_of(&self, expr: &str) -> Result<Vec<V3>, String> {
        let m = self.select(expr)?;
        let mut v = vec![];
        for (ob, mk) in self.objs.iter().zip(&m) { for (i, a) in ob.atoms().iter().enumerate() { if mk[i] { v.push(a.pos) } } }
        Ok(v)
    }

    /// Superpose the object holding `mobile` on `target`: pair the CA atoms by a sequence alignment (or by order for `fit`), fit, move the whole object.
    fn align(&mut self, mobile: &str, target: &str, by_order: bool) -> Result<String, String> {
        let (mm, tm) = (self.select(mobile)?, self.select(target)?);
        let oi_m = mm.iter().position(|v| v.iter().any(|b| *b)).ok_or("The mobile selection is empty.")?;
        let oi_t = tm.iter().position(|v| v.iter().any(|b| *b)).ok_or("The target selection is empty.")?;
        if oi_m == oi_t { return Err("Mobile and target are in the same object; load a second structure to align.".into()) }
        let ca = |oi: usize, mk: &[bool]| -> (Vec<usize>, String) {
            let o = &self.objs[oi];
            let a = o.atoms();
            let idx: Vec<usize> = (0..a.len()).filter(|&i| mk[i] && a[i].name == "CA" && is_amino(&a[i].res_name)).collect();
            let seq: String = idx.iter().map(|&i| one_letter(&a[i].res_name).unwrap_or('X')).collect();
            (idx, seq)
        };
        let (im, sm) = ca(oi_m, &mm[oi_m]);
        let (it, st) = ca(oi_t, &tm[oi_t]);
        if im.len() < 3 || it.len() < 3 { return Err("Each selection needs at least 3 residues with a CA atom.".into()) }
        let mut pairs: Vec<(usize, usize)> = vec![];
        if by_order { if im.len() != it.len() { return Err(format!("fit needs equal numbers of CA atoms ({} and {}).", im.len(), it.len())) } pairs = im.iter().cloned().zip(it.iter().cloned()).collect(); }
        else {
            let opts = clonebio_core::align::Options { mode: clonebio_core::align::Mode::Local, molecule: clonebio_core::align::Molecule::Protein, gap_open: 10.0, gap_extend: 0.5, ..Default::default() };
            let r = clonebio_core::align::pairwise(&sm, &st, &opts)?;
            let (mut ia, mut ib) = (r.a_from, r.b_from);
            for (x, y) in r.a.chars().zip(r.b.chars()) {
                if x != '-' && y != '-' { pairs.push((im[ia], it[ib])) }
                if x != '-' { ia += 1 }
                if y != '-' { ib += 1 }
            }
            if pairs.len() < 3 { return Err("The sequences share too little to align.".into()) }
        }
        let pm: Vec<V3> = pairs.iter().map(|p| self.objs[oi_m].atoms()[p.0].pos).collect();
        let pt: Vec<V3> = pairs.iter().map(|p| self.objs[oi_t].atoms()[p.1].pos).collect();
        let (mut rig, mut rms) = superpose(&pm, &pt).ok_or("Could not superpose.")?;
        // up to 5 cycles of outlier rejection at 2 A beyond the mean, like a refinement
        let mut keep: Vec<usize> = (0..pm.len()).collect();
        for _ in 0..5 {
            let d: Vec<f64> = keep.iter().map(|&k| distance(rig.apply(pm[k]), pt[k])).collect();
            let cut = (rms * 2.0).max(2.0);
            let next: Vec<usize> = keep.iter().zip(&d).filter(|(_, d)| **d <= cut).map(|(k, _)| *k).collect();
            if next.len() == keep.len() || next.len() < 3 { break }
            keep = next;
            let (a, b): (Vec<V3>, Vec<V3>) = (keep.iter().map(|&k| pm[k]).collect(), keep.iter().map(|&k| pt[k]).collect());
            let (r2, e2) = superpose(&a, &b).ok_or("Could not superpose.")?;
            rig = r2; rms = e2;
        }
        for model in self.objs[oi_m].s.models.iter_mut() { for a in model.iter_mut() { a.pos = rig.apply(a.pos) } }
        self.objs[oi_m].invalidate();
        self.geom_dirty = true;
        Ok(format!("RMS = {:.3} A over {} aligned CA atoms ({} of {} pairs kept); {} moved", rms, keep.len(), keep.len(), pairs.len(), self.objs[oi_m].name))
    }
}

fn structure_check_pdb(id: &str) -> Result<(), String> { clonebio_net::structure_fetch::check_pdb_id(id).map(|_| ()) }
fn structure_check_uniprot(id: &str) -> Result<(), String> { clonebio_net::structure_fetch::check_uniprot(id).map(|_| ()) }

/// `resn+resi`, `name`, `"text"`, `b`, ... joined with `+`, in a simple form.
pub fn format_label(o: &Obj, i: usize, expr: &str) -> String {
    let a = &o.atoms()[i];
    let mut out = String::new();
    let mut parts: Vec<String> = vec![];
    let (mut cur, mut q) = (String::new(), None::<char>);
    for c in expr.chars() {
        match (c, q) { ('"' | '\'', None) => { q = Some(c); cur.push(c) } (c2, Some(qc)) if c2 == qc => { q = None; cur.push(c) } ('+', None) => { parts.push(cur.clone()); cur.clear() } _ => cur.push(c) }
    }
    parts.push(cur);
    for p in parts {
        let p = p.trim();
        if p.len() >= 2 && (p.starts_with('"') || p.starts_with('\'')) { out.push_str(&p[1..p.len() - 1]); continue }
        match p.to_ascii_lowercase().as_str() {
            "name" => out.push_str(&a.name), "resn" => out.push_str(&a.res_name), "resi" => out.push_str(&format!("{}{}", a.res_seq, if a.icode != ' ' { a.icode.to_string() } else { String::new() })),
            "chain" => out.push_str(&a.chain), "elem" => out.push_str(&a.element), "b" => out.push_str(&format!("{:.1}", a.bfac)), "q" => out.push_str(&format!("{:.2}", a.occ)),
            "oneletter" => out.push(one_letter(&a.res_name).unwrap_or('X')), "ss" => out.push(o.ss[o.res_of[i] as usize]), "index" => out.push_str(&(i + 1).to_string()), "id" => out.push_str(&a.serial.to_string()),
            "" => {} other => out.push_str(other),
        }
    }
    out
}

pub fn map_chain_to_doc(o: &Obj, chain: &str, target: &str) -> Result<(seqmap::Mapping, Vec<Option<bool>>), String> {
    let cs = structure::seqmap::chain_sequences(o.atoms()).into_iter().find(|c| c.chain == chain).ok_or_else(|| format!("Chain {chain} has no sequence."))?;
    let m = seqmap::map_to_sequence(&cs, target)?;
    let t: Vec<char> = target.to_ascii_uppercase().chars().collect();
    let mut per_atom = vec![None; o.n_atoms()];
    let a = o.atoms();
    for (ri, pos) in &m.pairs {
        let r = &o.res[*ri];
        let same = one_letter(&r.name).is_some_and(|l| t.get(*pos) == Some(&l)) || (is_nucleotide(&r.name) && false);
        for i in r.start..r.end { if i < per_atom.len() { per_atom[i] = Some(same) } }
    }
    let _ = a;
    Ok((m, per_atom))
}
