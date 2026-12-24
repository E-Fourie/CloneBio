//! Cartoon geometry: a smooth ribbon through the CA atoms (the P atoms for nucleic acids), as triangles.
//!
//! The path is a uniform Catmull-Rom spline through the residue positions. A ribbon's width direction follows the peptide's carbonyl
//! (O minus C, made consistent from one residue to the next), so a strand's ribbon lies in its pleated sheet and a helix ribbon wraps its
//! axis. The cross-section changes with the secondary structure of the residue: a round tube for a loop, a flat oval for a helix,
//! a flat rectangle-like oval for a strand which ends in an arrowhead. Nothing here draws; the mesh goes to the renderer.
use super::geom::*;
use super::model::*;

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
    /// Index into `residues(atoms)` of the nearest residue, for colouring and picking.
    pub res: Vec<u32>,
    pub idx: Vec<u32>,
}

impl Mesh {
    pub fn tri_count(&self) -> usize { self.idx.len() / 3 }
    fn vert(&mut self, p: V3, n: V3, r: usize) -> u32 { self.pos.push([p[0] as f32, p[1] as f32, p[2] as f32]); self.nor.push([n[0] as f32, n[1] as f32, n[2] as f32]); self.res.push(r as u32); (self.pos.len() - 1) as u32 }
}

#[derive(Clone, Debug)]
pub struct CartoonOpts {
    /// Spline samples per residue.
    pub subdiv: usize,
    /// Points around the cross-section.
    pub ring: usize,
    pub loop_radius: f64,
    pub helix_width: f64, pub helix_thick: f64,
    pub sheet_width: f64, pub sheet_thick: f64,
    pub arrow_scale: f64,
    /// Draw helices as round tubes along the helix axis instead of ribbons.
    pub helix_tube: bool,
    pub tube_radius: f64,
}
impl Default for CartoonOpts {
    fn default() -> Self { CartoonOpts { subdiv: 8, ring: 16, loop_radius: 0.25, helix_width: 1.15, helix_thick: 0.22, sheet_width: 1.1, sheet_thick: 0.2, arrow_scale: 1.9, helix_tube: false, tube_radius: 0.85 } }
}

struct Seg { res: Vec<usize>, p: Vec<V3>, g: Vec<V3>, kind: Vec<u8> /* 0 loop 1 helix 2 sheet */ }

fn smoothstep(x: f64) -> f64 { let t = x.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

fn catmull(p: [V3; 4], t: f64) -> (V3, V3) {
    let (t2, t3) = (t * t, t * t * t);
    let mut pos = [0.0; 3];
    let mut der = [0.0; 3];
    for k in 0..3 {
        pos[k] = 0.5 * ((2.0 * p[1][k]) + (-p[0][k] + p[2][k]) * t + (2.0 * p[0][k] - 5.0 * p[1][k] + 4.0 * p[2][k] - p[3][k]) * t2 + (-p[0][k] + 3.0 * p[1][k] - 3.0 * p[2][k] + p[3][k]) * t3);
        der[k] = 0.5 * ((-p[0][k] + p[2][k]) + 2.0 * (2.0 * p[0][k] - 5.0 * p[1][k] + 4.0 * p[2][k] - p[3][k]) * t + 3.0 * (-p[0][k] + 3.0 * p[1][k] - 3.0 * p[2][k] + p[3][k]) * t2);
    }
    (pos, der)
}

/// Builds the cartoon of the residues for which `include(residue index)` is true. `ss` is 'H' 'E' 'C' per residue.
pub fn build(atoms: &[Atom], ss: &[char], o: &CartoonOpts, include: &dyn Fn(usize) -> bool) -> Mesh {
    let res = residues(atoms);
    let mut segs: Vec<Seg> = vec![];
    let mut cur: Option<Seg> = None;
    let mut last_pt: Option<V3> = None;
    let mut last_chain = String::new();
    for (ri, r) in res.iter().enumerate() {
        let at = &atoms[r.start..r.end];
        let (anchor, guide, nuc) = if is_amino(&r.name) {
            let ca = at.iter().find(|a| a.name == "CA").map(|a| a.pos);
            let c = at.iter().find(|a| a.name == "C").map(|a| a.pos);
            let ox = at.iter().find(|a| a.name == "O").map(|a| a.pos);
            (ca, match (c, ox) { (Some(c), Some(ox)) => Some(sub(ox, c)), _ => None }, false)
        } else if is_nucleotide(&r.name) { (at.iter().find(|a| a.name == "P").or_else(|| at.iter().find(|a| a.name == "C4'")).map(|a| a.pos), None, true) } else { (None, None, false) };
        let (Some(p), true) = (anchor, include(ri)) else { if let Some(s) = cur.take() { segs.push(s) } last_pt = None; continue };
        let max_gap = if nuc { 9.0 } else { 4.6 };
        let broken = match last_pt { Some(q) => distance(p, q) > max_gap || last_chain != r.chain, None => true };
        if broken { if let Some(s) = cur.take() { segs.push(s) } }
        let s = cur.get_or_insert_with(|| Seg { res: vec![], p: vec![], g: vec![], kind: vec![] });
        let kind = if nuc { 0 } else { match ss.get(ri) { Some('H') => 1, Some('E') => 2, _ => 0 } };
        let mut g = guide.map(unit).unwrap_or([0.0, 0.0, 0.0]);
        if let Some(prev) = s.g.last() { if dot(g, *prev) < 0.0 { g = scale(g, -1.0) } }
        s.res.push(ri); s.p.push(p); s.g.push(g); s.kind.push(kind);
        last_pt = Some(p);
        last_chain = r.chain.clone();
    }
    if let Some(s) = cur.take() { segs.push(s) }
    let mut mesh = Mesh::default();
    for mut s in segs {
        if s.res.len() < 2 { continue }
        // short one- or two-residue "helices" and "strands" are loops
        let n = s.res.len();
        let mut i = 0;
        while i < n { let k = s.kind[i]; let mut j = i; while j < n && s.kind[j] == k { j += 1 } if k != 0 && j - i < 2 { for q in i..j { s.kind[q] = 0 } } i = j; }
        // smooth the guide (a moving average) and repair zero guides
        let mut g2 = s.g.clone();
        for i in 0..n {
            let mut acc = s.g[i];
            if i > 0 { acc = add(acc, s.g[i - 1]) }
            if i + 1 < n { acc = add(acc, s.g[i + 1]) }
            g2[i] = if norm(acc) > 1e-6 { unit(acc) } else { [0.0, 0.0, 1.0] };
        }
        s.g = g2;
        if o.helix_tube {
            // axis points: the mean of four consecutive CA positions inside a helix
            let orig = s.p.clone();
            for i in 0..n { if s.kind[i] == 1 && i >= 1 && i + 2 < n && s.kind[i - 1] == 1 && s.kind[i + 1] == 1 && s.kind[i + 2] == 1 { s.p[i] = scale(add(add(orig[i - 1], orig[i]), add(orig[i + 1], orig[i + 2])), 0.25) } }
        }
        emit_segment(&mut mesh, &s, o);
    }
    mesh
}

struct Ring { c: V3, w: V3, h: V3, a: f64, b: f64, res: usize }

fn profile(o: &CartoonOpts, kind: u8) -> (f64, f64) {
    match kind { 1 => if o.helix_tube { (o.tube_radius, o.tube_radius) } else { (o.helix_width, o.helix_thick) }, 2 => (o.sheet_width, o.sheet_thick), _ => (o.loop_radius, o.loop_radius) }
}

fn emit_segment(m: &mut Mesh, s: &Seg, o: &CartoonOpts) {
    let n = s.res.len();
    let ext = |i: isize| -> V3 {
        if i < 0 { sub(scale(s.p[0], 2.0), s.p[1]) } else if i as usize >= n { sub(scale(s.p[n - 1], 2.0), s.p[n - 2]) } else { s.p[i as usize] }
    };
    // strips: Vec<Vec<Ring>>; a new strip begins at an arrowhead shoulder
    let mut strips: Vec<Vec<Ring>> = vec![vec![]];
    let sub_n = o.subdiv.max(2);
    let total = (n - 1) * sub_n;
    let arrow_res: Vec<bool> = (0..n).map(|i| s.kind[i] == 2 && (i + 1 >= n || s.kind[i + 1] != 2)).collect();
    let mut prev_w: Option<V3> = None;
    for step in 0..=total {
        let t = step as f64 / sub_n as f64;
        let i = (t.floor() as usize).min(n - 2);
        let f = t - i as f64;
        let ii = i as isize;
        let (pos, der) = catmull([ext(ii - 1), ext(ii), ext(ii + 1), ext(ii + 2)], f);
        let tan = unit(der);
        let g = unit(add(scale(s.g[i], 1.0 - f), scale(s.g[i + 1], f)));
        let mut w = sub(g, scale(tan, dot(g, tan)));
        if norm(w) < 1e-3 { w = match prev_w { Some(p) => p, None => { let a = if tan[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }; cross(tan, a) } } }
        let mut w = unit(sub(w, scale(tan, dot(w, tan))));
        if let Some(p) = prev_w { if dot(w, p) < 0.0 { w = scale(w, -1.0) } }
        prev_w = Some(w);
        let h = unit(cross(tan, w));
        // profile blend across the boundary between residue i and i+1 (the boundary sits at f = 0.5)
        let (a0, b0) = profile(o, s.kind[i]);
        let (a1, b1) = profile(o, s.kind[i + 1]);
        let k = smoothstep((f - 0.35) / 0.3);
        let (mut a, mut b) = (a0 + (a1 - a0) * k, b0 + (b1 - b0) * k);
        let near = if f < 0.5 { i } else { i + 1 };
        // arrowhead over the last strand residue: from the boundary before it to the CA of the last residue
        if arrow_res[i + 1] && f >= 0.5 {
            let u = (f - 0.5) / 0.5; // 0 at the shoulder, 1 at the tip (the CA)
            a = o.sheet_width * o.arrow_scale * (1.0 - u) + 0.02;
            b = o.sheet_thick;
        }
        let ring = Ring { c: pos, w, h, a, b, res: s.res[near] };
        strips.last_mut().unwrap().push(ring);
    }
    // Arrowheads: split rings where the width jumps (a ring much wider than its predecessor starts a new strip)
    let mut final_strips: Vec<Vec<Ring>> = vec![];
    let mut shoulders: Vec<(usize, usize)> = vec![]; // (strip index of narrow end, ...)
    for st in strips {
        let mut cur: Vec<Ring> = vec![];
        for r in st {
            if let Some(l) = cur.last() { if r.a > l.a * 1.25 && r.a > o.sheet_width * 1.3 { final_strips.push(std::mem::take(&mut cur)); shoulders.push((final_strips.len() - 1, 0)); } }
            cur.push(r);
        }
        final_strips.push(cur);
    }
    // an arrowhead's first ring is wide; the shoulder joins the previous strip's last ring to it
    let mut prev: Option<usize> = None;
    for (si, st) in final_strips.iter().enumerate() {
        if st.len() < 2 { continue }
        let first_vert = m.pos.len() as u32;
        emit_strip(m, st, o.ring, true);
        let _ = first_vert;
        if let Some(pi) = prev { if shoulders.iter().any(|(a, _)| *a == pi) && pi + 1 == si { emit_shoulder(m, final_strips[pi].last().unwrap(), &st[0], o.ring) } }
        prev = Some(si);
    }
}

fn ring_pt(r: &Ring, th: f64) -> (V3, V3) {
    let (s, c) = th.sin_cos();
    let p = add(r.c, add(scale(r.w, r.a * c), scale(r.h, r.b * s)));
    let n = unit(add(scale(r.w, c / r.a.max(0.02)), scale(r.h, s / r.b.max(0.02))));
    (p, n)
}

fn emit_strip(m: &mut Mesh, rings: &[Ring], k: usize, caps: bool) {
    let mut base: Vec<u32> = vec![];
    for r in rings {
        let b0 = m.pos.len() as u32;
        for j in 0..k { let (p, n) = ring_pt(r, std::f64::consts::TAU * j as f64 / k as f64); m.vert(p, n, r.res); }
        base.push(b0);
    }
    for w in base.windows(2) {
        for j in 0..k as u32 {
            let (a, b, c, d) = (w[0] + j, w[0] + (j + 1) % k as u32, w[1] + j, w[1] + (j + 1) % k as u32);
            m.idx.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    if caps {
        for (ri, flip) in [(0usize, true), (rings.len() - 1, false)] {
            let r = &rings[ri];
            if r.a < 0.1 { continue }
            let tan = unit(cross(r.w, r.h));
            let nrm = if flip { scale(tan, -1.0) } else { tan };
            let c0 = m.vert(r.c, nrm, r.res);
            let b0 = m.pos.len() as u32;
            for j in 0..k { let (p, _) = ring_pt(r, std::f64::consts::TAU * j as f64 / k as f64); m.vert(p, nrm, r.res); }
            for j in 0..k as u32 { let (x, y) = (b0 + j, b0 + (j + 1) % k as u32); if flip { m.idx.extend_from_slice(&[c0, y, x]) } else { m.idx.extend_from_slice(&[c0, x, y]) } }
        }
    }
}

/// The flat step where a strand widens into its arrowhead: a band from the narrow ring out to the wide one, facing backwards along the ribbon.
fn emit_shoulder(m: &mut Mesh, narrow: &Ring, wide: &Ring, k: usize) {
    let tan = unit(cross(wide.w, wide.h));
    let nrm = scale(tan, -1.0);
    let (b0, b1) = (m.pos.len() as u32, m.pos.len() as u32 + k as u32);
    for j in 0..k { let (p, _) = ring_pt(narrow, std::f64::consts::TAU * j as f64 / k as f64); m.vert(p, nrm, narrow.res); }
    for j in 0..k { let (p, _) = ring_pt(wide, std::f64::consts::TAU * j as f64 / k as f64); m.vert(p, nrm, wide.res); }
    for j in 0..k as u32 { let (a, b, c, d) = (b0 + j, b0 + (j + 1) % k as u32, b1 + j, b1 + (j + 1) % k as u32); m.idx.extend_from_slice(&[a, b, c, b, d, c]); }
}
