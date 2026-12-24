//! The viewer's document: objects (structures with per-atom representation and colour), named selections, measurements, settings,
//! and the building of GPU vertex data from them. No egui and no OpenGL here.
use super::camera::Camera;
use super::gl::SceneGeom;
use clonebio_core::structure::{self, bonds, cartoon, dssp, geom::*, model::*, sasa, select, surface, Structure};
use std::collections::HashMap;

pub type Rgb = [f32; 3];

pub const R_LINES: u16 = 1;
pub const R_STICKS: u16 = 2;
pub const R_SPHERES: u16 = 4;
pub const R_CARTOON: u16 = 8;
pub const R_SURFACE: u16 = 16;
pub const R_LABELS: u16 = 32;
pub const R_CROSS: u16 = 64;
pub const R_ALL: u16 = 127;

pub fn rep_bit(name: &str) -> Option<u16> {
    Some(match name.to_ascii_lowercase().as_str() {
        "lines" | "line" => R_LINES, "sticks" | "stick" => R_STICKS, "spheres" | "sphere" => R_SPHERES, "cartoon" | "ribbon" => R_CARTOON,
        "surface" => R_SURFACE, "labels" | "label" => R_LABELS, "nonbonded" | "cross" | "crosses" | "dots" => R_CROSS,
        "everything" | "all" => R_ALL, _ => return None,
    })
}

const NAMED: &[(&str, Rgb)] = &[
    ("red", [0.9, 0.15, 0.15]), ("green", [0.2, 0.75, 0.25]), ("blue", [0.2, 0.35, 0.9]), ("yellow", [0.98, 0.9, 0.2]), ("cyan", [0.2, 0.85, 0.9]),
    ("magenta", [0.85, 0.25, 0.8]), ("orange", [1.0, 0.55, 0.1]), ("white", [1.0, 1.0, 1.0]), ("black", [0.0, 0.0, 0.0]), ("gray", [0.5, 0.5, 0.5]),
    ("grey", [0.5, 0.5, 0.5]), ("salmon", [1.0, 0.6, 0.55]), ("pink", [1.0, 0.65, 0.85]), ("purple", [0.6, 0.25, 0.8]), ("teal", [0.1, 0.6, 0.6]),
    ("lime", [0.65, 0.95, 0.2]), ("slate", [0.5, 0.5, 1.0]), ("wheat", [0.96, 0.87, 0.7]), ("brown", [0.6, 0.35, 0.15]), ("marine", [0.0, 0.5, 1.0]),
    ("hotpink", [1.0, 0.0, 0.5]), ("forest", [0.2, 0.6, 0.2]), ("olive", [0.6, 0.6, 0.15]), ("sand", [0.78, 0.7, 0.5]), ("lightblue", [0.65, 0.8, 1.0]),
    ("palegreen", [0.65, 0.95, 0.65]), ("violet", [0.8, 0.55, 1.0]), ("gold", [1.0, 0.8, 0.1]), ("darkgray", [0.3, 0.3, 0.3]), ("lightgray", [0.8, 0.8, 0.8]),
];

pub fn parse_color(s: &str) -> Option<Rgb> {
    let t = s.trim().to_ascii_lowercase();
    if let Some((_, c)) = NAMED.iter().find(|(n, _)| *n == t) { return Some(*c) }
    let hex = t.strip_prefix('#').or_else(|| t.strip_prefix("0x"))?;
    if hex.len() == 6 { let v = u32::from_str_radix(hex, 16).ok()?; return Some([(v >> 16) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]) }
    None
}
pub fn color_names() -> Vec<&'static str> { NAMED.iter().map(|(n, _)| *n).collect() }

pub const CHAIN_COLORS: [Rgb; 10] = [[0.44, 0.78, 0.45], [0.35, 0.72, 0.9], [0.95, 0.72, 0.3], [0.82, 0.5, 0.85], [0.95, 0.55, 0.5], [0.55, 0.8, 0.75], [0.8, 0.85, 0.4], [0.6, 0.6, 0.95], [0.9, 0.62, 0.78], [0.7, 0.7, 0.7]];

pub fn element_color(el: &str) -> Rgb {
    match el.to_ascii_uppercase().as_str() {
        "H" | "D" => [0.92, 0.92, 0.92], "C" => [0.55, 0.78, 0.55], "N" => [0.22, 0.34, 0.95], "O" => [0.93, 0.22, 0.2], "S" => [0.92, 0.8, 0.2], "P" => [1.0, 0.5, 0.0],
        "FE" => [0.88, 0.4, 0.2], "ZN" => [0.49, 0.5, 0.69], "CA" => [0.24, 0.9, 0.1], "MG" => [0.4, 0.9, 0.1], "NA" => [0.67, 0.36, 0.95], "K" => [0.56, 0.25, 0.83],
        "CL" | "F" => [0.12, 0.85, 0.12], "BR" => [0.65, 0.16, 0.16], "I" => [0.58, 0.0, 0.58], "SE" => [1.0, 0.63, 0.0], "CU" => [0.78, 0.5, 0.2], "MN" => [0.61, 0.48, 0.78],
        _ => [0.8, 0.45, 0.8],
    }
}

fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    [r + v - c, g + v - c, b + v - c]
}
fn lerp3(a: Rgb, b: Rgb, t: f32) -> Rgb { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }

#[derive(Clone, Debug, PartialEq)]
pub enum Scheme { Solid(Rgb), Element, Chain, Ss, Bfactor, ResType, Rainbow, Hydro, Plddt, Match }
impl Scheme {
    pub fn parse(s: &str) -> Option<Scheme> {
        Some(match s.to_ascii_lowercase().as_str() {
            "element" | "elem" | "cpk" | "atoms" => Scheme::Element, "chain" | "chains" | "bychain" => Scheme::Chain, "ss" | "secondary" => Scheme::Ss,
            "b" | "bfactor" | "b_factor" | "bfac" => Scheme::Bfactor, "residue" | "restype" | "resn" | "residuetype" => Scheme::ResType,
            "rainbow" | "spectrum" | "nc" => Scheme::Rainbow, "hydro" | "hydrophobicity" | "kd" => Scheme::Hydro, "plddt" | "confidence" => Scheme::Plddt,
            "match" | "alignment" | "conservation" => Scheme::Match, other => return parse_color(other).map(Scheme::Solid),
        })
    }
}
pub const SCHEME_LABELS: [&str; 9] = ["Element", "Chain", "Secondary structure", "B-factor", "Residue type", "Rainbow N to C", "Hydrophobicity", "Confidence (pLDDT)", "Match to open sequence"];
pub const SCHEME_KEYS: [&str; 9] = ["element", "chain", "ss", "b", "restype", "rainbow", "hydro", "plddt", "match"];

pub struct Obj {
    pub name: String,
    pub s: Structure,
    pub model: usize,
    pub bonds: Vec<(u32, u32)>,
    pub res: Vec<Residue>,
    pub res_of: Vec<u32>,
    /// 'H' 'E' 'C' per residue.
    pub ss: Vec<char>,
    pub ss_from_file: bool,
    pub reps: Vec<u16>,
    pub col: Vec<Rgb>,
    pub labels: HashMap<usize, String>,
    pub visible: bool,
    pub chain_ix: Vec<usize>,
    /// Per atom: Some(true) = residue matches the open sequence, Some(false) = mismatch, None = unmapped.
    pub matches: Option<Vec<Option<bool>>>,
    pub attribution: String,
    pub origin: String,
    cart: Option<(u64, cartoon::Mesh)>,
    surf: Option<(u64, cartoon::Mesh)>,
}

fn fnv(data: &[u8], mut h: u64) -> u64 { for b in data { h ^= *b as u64; h = h.wrapping_mul(0x100000001b3) } h }

impl Obj {
    pub fn new(name: &str, mut s: Structure, origin: &str) -> Obj {
        s.first_conformer_only();
        let mut o = Obj { name: name.into(), s, model: 0, bonds: vec![], res: vec![], res_of: vec![], ss: vec![], ss_from_file: false, reps: vec![], col: vec![], labels: HashMap::new(), visible: true, chain_ix: vec![], matches: None, attribution: String::new(), origin: origin.into(), cart: None, surf: None };
        o.rebuild();
        o.default_reps();
        o
    }
    pub fn atoms(&self) -> &[Atom] { &self.s.models[self.model.min(self.s.models.len() - 1)] }
    pub fn n_atoms(&self) -> usize { self.s.models[0].len() }
    /// Recompute residues, bonds and secondary structure after the atom list changed.
    pub fn rebuild(&mut self) {
        let a0 = &self.s.models[0];
        self.res = residues(a0);
        self.res_of = vec![0; a0.len()];
        for (i, r) in self.res.iter().enumerate() { for k in r.start..r.end { self.res_of[k] = i as u32 } }
        self.bonds = bonds::perceive(a0, &self.s.conect);
        self.ss_from_file = !(self.s.helices.is_empty() && self.s.sheets.is_empty());
        self.ss = dssp::secondary_structure(&self.s, a0);
        let chains = self.s.chains();
        self.chain_ix = a0.iter().map(|a| chains.iter().position(|c| *c == a.chain).unwrap_or(0)).collect();
        if self.reps.len() != a0.len() { self.reps = vec![0; a0.len()]; self.col = vec![[0.7; 3]; a0.len()]; }
        self.cart = None; self.surf = None;
    }
    pub fn default_reps(&mut self) {
        let n = self.s.models[0].len();
        let amino: usize = self.res.iter().filter(|r| is_amino(&r.name)).count();
        let mut reps = vec![0u16; n];
        for i in 0..n {
            let at = &self.s.models[0][i];
            let r = &self.res[self.res_of[i] as usize];
            reps[i] = if is_water(&r.name) { 0 } else if is_metal(&at.element) && at.hetero { R_SPHERES } else if is_amino(&r.name) { if amino < 3 { R_STICKS } else { R_CARTOON } } else if is_nucleotide(&r.name) { R_CARTOON | R_STICKS } else { R_STICKS };
        }
        self.reps = reps;
        self.recolor(&vec![true; n], &Scheme::Chain, 0);
        if self.s.source == "AlphaFold DB" { self.recolor(&vec![true; n], &Scheme::Plddt, 0); }
    }
    pub fn ctx_atoms(&self) -> &[Atom] { self.atoms() }

    /// Apply a colour scheme to the masked atoms. `obj_index` offsets the chain palette so two objects differ.
    pub fn recolor(&mut self, mask: &[bool], scheme: &Scheme, obj_index: usize) {
        let atoms: Vec<Atom> = self.s.models[0].clone();
        let carbon_by_chain = |i: usize| -> Rgb { CHAIN_COLORS[(self.chain_ix[i] + obj_index) % CHAIN_COLORS.len()] };
        match scheme {
            Scheme::Solid(c) => { for i in 0..atoms.len() { if mask[i] { self.col[i] = *c } } }
            Scheme::Element => { for i in 0..atoms.len() { if mask[i] { self.col[i] = element_color(&atoms[i].element) } } }
            Scheme::Chain => {
                for i in 0..atoms.len() { if mask[i] {
                    let rn = &self.res[self.res_of[i] as usize].name;
                    let polymer = is_amino(rn) || is_nucleotide(rn);
                    self.col[i] = if atoms[i].element != "C" { element_color(&atoms[i].element) } else if polymer { carbon_by_chain(i) } else { [0.95, 0.85, 0.55] };
                } }
            }
            Scheme::Ss => { for i in 0..atoms.len() { if mask[i] { self.col[i] = match self.ss[self.res_of[i] as usize] { 'H' => [0.9, 0.35, 0.4], 'E' => [0.98, 0.82, 0.25], _ => [0.65, 0.78, 0.7] } } } }
            Scheme::Bfactor => {
                let vals: Vec<f32> = (0..atoms.len()).filter(|&i| mask[i]).map(|i| atoms[i].bfac).collect();
                let (lo, hi) = vals.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                for i in 0..atoms.len() { if mask[i] { let t = if hi > lo { (atoms[i].bfac - lo) / (hi - lo) } else { 0.5 }; self.col[i] = if t < 0.5 { lerp3([0.15, 0.3, 0.9], [0.95, 0.95, 0.95], t * 2.0) } else { lerp3([0.95, 0.95, 0.95], [0.9, 0.15, 0.15], (t - 0.5) * 2.0) } } }
            }
            Scheme::Plddt => { for i in 0..atoms.len() { if mask[i] { let b = atoms[i].bfac; self.col[i] = if b > 90.0 { [0.0, 0.33, 0.84] } else if b > 70.0 { [0.4, 0.8, 0.95] } else if b > 50.0 { [1.0, 0.86, 0.07] } else { [1.0, 0.49, 0.27] } } } }
            Scheme::ResType => {
                for i in 0..atoms.len() { if mask[i] {
                    let rn = self.res[self.res_of[i] as usize].name.to_ascii_uppercase();
                    self.col[i] = match rn.as_str() { "ALA" | "VAL" | "LEU" | "ILE" | "MET" | "PHE" | "TRP" | "PRO" => [0.95, 0.65, 0.25], "SER" | "THR" | "ASN" | "GLN" | "TYR" | "CYS" => [0.45, 0.8, 0.5], "LYS" | "ARG" | "HIS" => [0.3, 0.45, 0.95], "ASP" | "GLU" => [0.92, 0.28, 0.28], "GLY" => [0.9, 0.9, 0.9], _ => element_color(&atoms[i].element) };
                } }
            }
            Scheme::Hydro => {
                for i in 0..atoms.len() { if mask[i] {
                    self.col[i] = match hydropathy(&self.res[self.res_of[i] as usize].name) { Some(h) => { let t = (h as f32 / 4.5).clamp(-1.0, 1.0); if t < 0.0 { lerp3([0.95, 0.95, 0.95], [0.2, 0.35, 0.95], -t) } else { lerp3([0.95, 0.95, 0.95], [0.95, 0.5, 0.1], t) } } None => [0.6, 0.6, 0.6] };
                } }
            }
            Scheme::Rainbow => {
                // per chain, residues from blue (N terminus) to red (C terminus); only polymer residues count
                let chains = self.s.chains();
                for ch in &chains {
                    let idx: Vec<usize> = (0..self.res.len()).filter(|&r| self.res[r].chain == *ch && (is_amino(&self.res[r].name) || is_nucleotide(&self.res[r].name))).collect();
                    for (k, r) in idx.iter().enumerate() {
                        let t = if idx.len() > 1 { k as f32 / (idx.len() - 1) as f32 } else { 0.0 };
                        let c = hsv(240.0 * (1.0 - t), 0.85, 0.95);
                        for i in self.res[*r].start..self.res[*r].end { if mask[i] { self.col[i] = c } }
                    }
                }
                for i in 0..atoms.len() { if mask[i] { let r = &self.res[self.res_of[i] as usize]; if !(is_amino(&r.name) || is_nucleotide(&r.name)) { self.col[i] = element_color(&atoms[i].element) } } }
            }
            Scheme::Match => {
                for i in 0..atoms.len() { if mask[i] { self.col[i] = match self.matches.as_ref().and_then(|m| m.get(i).copied().flatten()) { Some(true) => [0.25, 0.75, 0.4], Some(false) => [0.9, 0.25, 0.25], None => [0.6, 0.6, 0.6] } } }
            }
        }
    }

    pub fn centre_radius(&self, mask: Option<&[bool]>) -> Option<(V3, f64)> {
        let a = self.atoms();
        let pts: Vec<V3> = (0..a.len()).filter(|&i| mask.is_none_or(|m| m.get(i).copied().unwrap_or(false))).map(|i| a[i].pos).collect();
        if pts.is_empty() { return None }
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in &pts { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]) } }
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        let r = pts.iter().map(|p| distance(*p, c)).fold(0.0, f64::max);
        Some((c, r + 1.5))
    }
}

#[derive(Clone, Debug)]
pub struct Measure { pub name: String, pub kind: u8, pub pts: Vec<(usize, usize)> }

#[derive(Clone, Debug)]
pub struct Settings {
    pub stick_radius: f32, pub sphere_scale: f32, pub line_width: f32, pub bg: Rgb, pub depth_cue: bool, pub fog_start: f32, pub ambient: f32, pub specular: f32, pub shininess: f32,
    pub surf_alpha: f32, pub probe: f32, pub helix_tube: bool, pub loop_radius: f32, pub label_size: f32, pub label_color: Option<Rgb>, pub fov: f32,
}
impl Default for Settings {
    fn default() -> Self { Settings { stick_radius: 0.2, sphere_scale: 1.0, line_width: 1.5, bg: [0.08, 0.09, 0.11], depth_cue: true, fog_start: 0.45, ambient: 0.55, specular: 0.25, shininess: 40.0, surf_alpha: 0.85, probe: 1.4, helix_tube: false, loop_radius: 0.25, label_size: 13.0, label_color: None, fov: 30.0 } }
}

#[derive(Default)]
pub struct Session {
    pub objs: Vec<Obj>,
    pub sels: HashMap<String, Vec<Vec<bool>>>,
    pub sel_order: Vec<String>,
    pub measures: Vec<Measure>,
    pub settings: Settings,
    pub cam: Camera,
    pub picked: Option<(usize, usize)>,
    pub geom_dirty: bool,
    /// State-changing commands since the objects were loaded, saved with the session.
    pub script: Vec<String>,
}

impl Session {
    pub fn new() -> Session { Session { geom_dirty: true, ..Default::default() } }

    pub fn unique_name(&self, base: &str) -> String {
        let clean: String = base.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let mut n = clean.clone();
        let mut k = 1;
        while self.objs.iter().any(|o| o.name == n) { k += 1; n = format!("{clean}_{k}") }
        n
    }
    pub fn add(&mut self, name: &str, s: Structure, origin: &str, attribution: &str) -> usize {
        let name = self.unique_name(name);
        let mut o = Obj::new(&name, s, origin);
        let idx = self.objs.len();
        o.recolor(&vec![true; o.n_atoms()], &Scheme::Chain, idx);
        if o.s.source == "AlphaFold DB" { let m = vec![true; o.n_atoms()]; o.recolor(&m, &Scheme::Plddt, idx); }
        o.attribution = attribution.into();
        self.objs.push(o);
        self.geom_dirty = true;
        idx
    }
    pub fn obj_by_name(&self, n: &str) -> Option<usize> { self.objs.iter().position(|o| o.name == n) }
    pub fn n_states(&self) -> usize { self.objs.iter().map(|o| o.s.n_models()).max().unwrap_or(1) }
    pub fn set_state(&mut self, k: usize) { for o in self.objs.iter_mut() { o.model = k.min(o.s.n_models() - 1); } self.geom_dirty = true; }
    pub fn state(&self) -> usize { self.objs.first().map_or(0, |o| o.model) }

    /// Evaluate a selection expression in every object: one mask per object.
    pub fn select(&self, expr: &str) -> Result<Vec<Vec<bool>>, String> {
        let parsed = select::parse(expr)?;
        let mut out = vec![];
        for (oi, o) in self.objs.iter().enumerate() {
            let n = o.n_atoms();
            let mut c = select::SelCtx::new(&o.s.models[0], o.ss.clone(), &o.bonds);
            for (name, masks) in &self.sels { if let Some(m) = masks.get(oi) { c.named.insert(name.clone(), m.clone()); } }
            for (k, other) in self.objs.iter().enumerate() { c.named.insert(other.name.clone(), vec![k == oi; n]); }
            out.push(select::eval(&parsed, &c)?);
        }
        Ok(out)
    }
    pub fn count(m: &[Vec<bool>]) -> usize { m.iter().map(|v| v.iter().filter(|b| **b).count()).sum() }
    pub fn set_sel(&mut self, name: &str, m: Vec<Vec<bool>>) { if !self.sel_order.iter().any(|n| n == name) { self.sel_order.push(name.to_string()) } self.sels.insert(name.to_string(), m); }
    pub fn delete_sel(&mut self, name: &str) -> bool { self.sel_order.retain(|n| n != name); self.sels.remove(name).is_some() }
    /// Selections go stale when atoms are removed; keep only those whose shapes still fit.
    pub fn prune_sels(&mut self) {
        let lens: Vec<usize> = self.objs.iter().map(|o| o.n_atoms()).collect();
        let bad: Vec<String> = self.sels.iter().filter(|(_, m)| m.len() != lens.len() || m.iter().zip(&lens).any(|(v, n)| v.len() != *n)).map(|(k, _)| k.clone()).collect();
        for b in bad { self.delete_sel(&b); }
    }

    pub fn show(&mut self, rep: u16, masks: &[Vec<bool>]) { for (o, m) in self.objs.iter_mut().zip(masks) { for i in 0..m.len() { if m[i] { o.reps[i] |= rep } } o.cart = None; o.surf = None; } self.geom_dirty = true; }
    pub fn hide(&mut self, rep: u16, masks: &[Vec<bool>]) { for (o, m) in self.objs.iter_mut().zip(masks) { for i in 0..m.len() { if m[i] { o.reps[i] &= !rep } } } self.geom_dirty = true; }
    pub fn color(&mut self, scheme: &Scheme, masks: &[Vec<bool>]) { for (k, (o, m)) in self.objs.iter_mut().zip(masks).enumerate() { o.recolor(m, scheme, k); } self.geom_dirty = true; }

    /// Centre and radius of the masked atoms of the visible objects (all atoms when `masks` is None).
    pub fn bounds(&self, masks: Option<&[Vec<bool>]>) -> Option<(V3, f64)> {
        let mut pts: Vec<V3> = vec![];
        for (k, o) in self.objs.iter().enumerate().filter(|(_, o)| o.visible) {
            let a = o.atoms();
            for i in 0..a.len() { if masks.is_none_or(|m| m[k][i]) { pts.push(a[i].pos) } }
        }
        if pts.is_empty() { return None }
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in &pts { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]) } }
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        Some((c, pts.iter().map(|p| distance(*p, c)).fold(0.0, f64::max) + 1.5))
    }
    pub fn points(&self, masks: Option<&[Vec<bool>]>) -> Vec<V3> {
        let mut pts = vec![];
        for (k, o) in self.objs.iter().enumerate().filter(|(_, o)| o.visible) { let a = o.atoms(); for i in 0..a.len() { if masks.is_none_or(|m| m[k][i]) { pts.push(a[i].pos) } } }
        pts
    }

    pub fn measure_value(&self, m: &Measure) -> Option<f64> {
        let p = |k: usize| self.objs.get(m.pts.get(k)?.0).and_then(|o| o.atoms().get(m.pts[k].1)).map(|a| a.pos);
        Some(match m.kind { 0 => distance(p(0)?, p(1)?), 1 => angle(p(0)?, p(1)?, p(2)?), _ => dihedral(p(0)?, p(1)?, p(2)?, p(3)?) })
    }

    /// Build the vertex data for everything visible.
    pub fn build_geom(&mut self) -> SceneGeom {
        let mut g = SceneGeom::default();
        let st = self.settings.clone();
        for (oi, o) in self.objs.iter_mut().enumerate() {
            if !o.visible { continue }
            let n = o.n_atoms();
            let a: Vec<Atom> = o.atoms().to_vec();
            let a = &a[..n.min(a.len())];
            for i in 0..a.len() {
                let (p, c, r) = (a[i].pos, o.col[i], o.reps[i]);
                let pf = [p[0] as f32, p[1] as f32, p[2] as f32];
                if r & R_SPHERES != 0 { g.spheres.extend_from_slice(&[pf[0], pf[1], pf[2], (sasa::vdw_radius(&a[i].element) as f32 * st.sphere_scale).max(0.1), c[0], c[1], c[2]]); }
                else if r & R_STICKS != 0 { g.spheres.extend_from_slice(&[pf[0], pf[1], pf[2], st.stick_radius, c[0], c[1], c[2]]); }
                if r & R_CROSS != 0 {
                    let h = 0.3f32;
                    for ax in 0..3 { let mut q0 = pf; let mut q1 = pf; q0[ax] -= h; q1[ax] += h; g.lines.extend_from_slice(&[q0[0], q0[1], q0[2], c[0], c[1], c[2], q1[0], q1[1], q1[2], c[0], c[1], c[2]]); }
                }
            }
            for &(x, y) in &o.bonds {
                let (x, y) = (x as usize, y as usize);
                if x >= a.len() || y >= a.len() { continue }
                let (rx, ry) = (o.reps[x], o.reps[y]);
                let (p, q) = (a[x].pos, a[y].pos);
                let (cx, cy) = (o.col[x], o.col[y]);
                if rx & R_STICKS != 0 && ry & R_STICKS != 0 {
                    g.sticks.extend_from_slice(&[p[0] as f32, p[1] as f32, p[2] as f32, st.stick_radius, q[0] as f32, q[1] as f32, q[2] as f32, 0.0, cx[0], cx[1], cx[2], cy[0], cy[1], cy[2]]);
                } else if rx & R_LINES != 0 && ry & R_LINES != 0 {
                    let m = [(p[0] + q[0]) as f32 / 2.0, (p[1] + q[1]) as f32 / 2.0, (p[2] + q[2]) as f32 / 2.0];
                    g.lines.extend_from_slice(&[p[0] as f32, p[1] as f32, p[2] as f32, cx[0], cx[1], cx[2], m[0], m[1], m[2], cx[0], cx[1], cx[2], m[0], m[1], m[2], cy[0], cy[1], cy[2], q[0] as f32, q[1] as f32, q[2] as f32, cy[0], cy[1], cy[2]]);
                }
            }
            // atoms with lines but no bonds at all are left out (no dot): nothing to draw
            // cartoon
            let want: Vec<bool> = (0..o.res.len()).map(|r| (o.res[r].start..o.res[r].end).any(|i| i < a.len() && o.reps[i] & R_CARTOON != 0)).collect();
            if want.iter().any(|b| *b) {
                let key = {
                    let mut h = fnv(&[o.model as u8, st.helix_tube as u8], 0xcbf29ce484222325);
                    h = fnv(&st.loop_radius.to_le_bytes(), h);
                    for (i, b) in want.iter().enumerate() { if *b { h = fnv(&(i as u32).to_le_bytes(), h) } }
                    h
                };
                if o.cart.as_ref().is_none_or(|c| c.0 != key) {
                    let dense = want.iter().filter(|b| **b).count() > 4000;
                    let opts = cartoon::CartoonOpts { helix_tube: st.helix_tube, loop_radius: st.loop_radius as f64, subdiv: if dense { 4 } else { 8 }, ring: if dense { 10 } else { 16 }, ..Default::default() };
                    let m = cartoon::build(a, &o.ss, &opts, &|r| want[r]);
                    o.cart = Some((key, m));
                }
                let m = &o.cart.as_ref().unwrap().1;
                let base = (g.mesh_v.len() / 9) as u32;
                for k in 0..m.pos.len() {
                    let r = &o.res[m.res[k] as usize];
                    let ai = (r.start..r.end).find(|&i| a[i].name == "CA" || a[i].name == "P").unwrap_or(r.start);
                    let c = o.col[ai];
                    g.mesh_v.extend_from_slice(&[m.pos[k][0], m.pos[k][1], m.pos[k][2], m.nor[k][0], m.nor[k][1], m.nor[k][2], c[0], c[1], c[2]]);
                }
                g.mesh_i.extend(m.idx.iter().map(|i| i + base));
            }
            // surface
            let sidx: Vec<usize> = (0..a.len()).filter(|&i| o.reps[i] & R_SURFACE != 0).collect();
            if !sidx.is_empty() {
                let key = { let mut h = fnv(&[o.model as u8], 0x84222325cbf29ce4); h = fnv(&st.probe.to_le_bytes(), h); for i in &sidx { h = fnv(&(*i as u32).to_le_bytes(), h) } h };
                if o.surf.as_ref().is_none_or(|c| c.0 != key) {
                    let pos: Vec<V3> = sidx.iter().map(|&i| a[i].pos).collect();
                    let rad: Vec<f64> = sidx.iter().map(|&i| sasa::vdw_radius(&a[i].element)).collect();
                    let m = surface::build(&pos, &rad, &surface::SurfaceOpts { probe: st.probe as f64, spacing: if sidx.len() > 12000 { 0.9 } else if sidx.len() > 4000 { 0.7 } else { 0.5 }, max_cells: 3_000_000 });
                    o.surf = Some((key, m));
                }
                let m = &o.surf.as_ref().unwrap().1;
                let base = (g.surf_v.len() / 9) as u32;
                for k in 0..m.pos.len() {
                    let c = o.col[sidx[(m.res[k] as usize).min(sidx.len() - 1)]];
                    g.surf_v.extend_from_slice(&[m.pos[k][0], m.pos[k][1], m.pos[k][2], m.nor[k][0], m.nor[k][1], m.nor[k][2], c[0], c[1], c[2]]);
                }
                g.surf_i.extend(m.idx.iter().map(|i| i + base));
            }
            let _ = oi;
        }
        // measurements: dashed lines
        for m in &self.measures {
            let p = |k: usize| -> Option<V3> { let (o, a) = *m.pts.get(k)?; self.objs.get(o)?.atoms().get(a).map(|x| x.pos) };
            let col = [1.0f32, 0.85, 0.2];
            let mut seg = |a: V3, b: V3| {
                let d = distance(a, b);
                let n = ((d / 0.35) as usize).max(1);
                for k in 0..n { if k % 2 == 0 { let (t0, t1) = (k as f64 / n as f64, (k as f64 + 1.0) / n as f64); let l = |t: f64| [(a[0] + (b[0] - a[0]) * t) as f32, (a[1] + (b[1] - a[1]) * t) as f32, (a[2] + (b[2] - a[2]) * t) as f32]; let (x, y) = (l(t0), l(t1)); g.lines.extend_from_slice(&[x[0], x[1], x[2], col[0], col[1], col[2], y[0], y[1], y[2], col[0], col[1], col[2]]); } }
            };
            match m.kind { 0 => { if let (Some(a), Some(b)) = (p(0), p(1)) { seg(a, b) } } 1 => { if let (Some(a), Some(b), Some(c)) = (p(0), p(1), p(2)) { seg(a, b); seg(b, c) } } _ => { if let (Some(a), Some(b), Some(c), Some(d)) = (p(0), p(1), p(2), p(3)) { seg(a, b); seg(b, c); seg(c, d) } } }
        }
        self.geom_dirty = false;
        g
    }

    /// Atom nearest the pixel (x, y) in a `w` x `h` canvas, among atoms that are drawn. Returns (object, atom).
    pub fn pick(&self, x: f64, y: f64, w: f64, h: f64) -> Option<(usize, usize)> {
        let mut best: Option<(f64, usize, usize)> = None;
        let (near, far) = self.cam.near_far();
        for (oi, o) in self.objs.iter().enumerate().filter(|(_, o)| o.visible) {
            let a = o.atoms();
            for i in 0..a.len() {
                let r = o.reps[i] & !(R_LABELS | R_SURFACE);
                if r == 0 { continue }
                // cartoon atoms are pickable by their CA only
                if r == R_CARTOON && a[i].name != "CA" && a[i].name != "P" { continue }
                let Some((px, py, d)) = self.cam.project(a[i].pos, w, h) else { continue };
                if d < near || d > far { continue }
                let rad_px = (if r & R_SPHERES != 0 { sasa::vdw_radius(&a[i].element) * self.settings.sphere_scale as f64 } else if r == R_CARTOON { 1.2 } else { self.settings.stick_radius as f64 + 0.15 }) * self.cam.px_per_a(d, h);
                let dd = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
                let lim = rad_px.max(5.0);
                if dd <= lim { let score = d - 0.0 * dd; if best.is_none_or(|b| score < b.0) { best = Some((score, oi, i)) } }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    pub fn describe(&self, oi: usize, i: usize) -> String {
        let o = &self.objs[oi];
        let a = &o.atoms()[i];
        let r = &o.res[o.res_of[i] as usize];
        let ss = match o.ss[o.res_of[i] as usize] { 'H' => " helix", 'E' => " sheet", _ => "" };
        format!("{} /{}/{}`{}{}/{}   {}   B {:.1}  occ {:.2}  ({:.2}, {:.2}, {:.2}){}", o.name, a.chain, a.res_name, a.res_seq, if a.icode != ' ' { a.icode.to_string() } else { String::new() }, a.name, a.element, a.bfac, a.occ, a.pos[0], a.pos[1], a.pos[2], if r.hetero && !is_amino(&r.name) { "  hetero" } else { ss })
    }
}

pub fn parse_struct_text(name: &str, text: &str) -> Result<Structure, String> {
    let mut s = structure::parse(text)?;
    if s.id.is_empty() { s.id = name.to_string() }
    Ok(s)
}

impl Obj {
    /// Forget cached meshes (after coordinates or settings changed).
    pub fn invalidate(&mut self) { self.cart = None; self.surf = None; }
}
