//! A solvent-excluded molecular surface (Lee and Richards 1971; Connolly 1983) as a triangle mesh.
//!
//! A grid is filled with the solvent-accessible region (points farther than `radius + probe` from every atom: places a probe centre can be).
//! A point is outside the molecule when it lies within one probe radius of such a place, so the surface is the zero level of
//! `probe - distance to the accessible set` (negative inside). That distance comes from an exact squared Euclidean distance transform
//! (Felzenszwalb and Huttenlocher, Theory of Computing 8, 415, 2012). The level set is triangulated by marching tetrahedra (each grid
//! cube split into six tetrahedra), vertices are shared across tetrahedra, and normals come from the field gradient.
use super::cartoon::Mesh;
use super::geom::*;
use std::collections::HashMap;

pub struct SurfaceOpts { pub probe: f64, pub spacing: f64, pub max_cells: usize }
impl Default for SurfaceOpts { fn default() -> Self { SurfaceOpts { probe: 1.4, spacing: 0.6, max_cells: 6_000_000 } } }

fn edt_1d(f: &[f64], d: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    let mut k = 0usize;
    v[0] = 0; z[0] = f64::NEG_INFINITY; z[1] = f64::INFINITY;
    for q in 1..n {
        loop {
            let p = v[k];
            let s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * q as f64 - 2.0 * p as f64);
            if s <= z[k] { if k == 0 { break } k -= 1; continue }
            k += 1; v[k] = q; z[k] = s; z[k + 1] = f64::INFINITY;
            break
        }
        // the loop above with k==0 and s<=z[0] cannot happen since z[0] = -inf
    }
    let mut k = 0;
    for q in 0..n { while z[k + 1] < q as f64 { k += 1 } let p = v[k]; d[q] = ((q as f64 - p as f64).powi(2)) + f[p]; }
}

/// Squared Euclidean distance (in cells) from every cell to the nearest cell where `src` is true.
pub fn edt3(src: &[bool], dim: [usize; 3]) -> Vec<f64> {
    let inf = 1e20;
    let [nx, ny, nz] = dim;
    let mut g: Vec<f64> = src.iter().map(|&b| if b { 0.0 } else { inf }).collect();
    let m = nx.max(ny).max(nz);
    let (mut f, mut d, mut v, mut z) = (vec![0.0; m], vec![0.0; m], vec![0usize; m], vec![0.0; m + 1]);
    for axis in 0..3 {
        let n = [nx, ny, nz][axis];
        let (s0, s1) = match axis { 0 => (ny, nz), 1 => (nx, nz), _ => (nx, ny) };
        for a in 0..s0 { for b in 0..s1 {
            let idx = |t: usize| match axis { 0 => t + nx * (a + ny * b), 1 => a + nx * (t + ny * b), _ => a + nx * (b + ny * t) };
            for t in 0..n { f[t] = g[idx(t)] }
            edt_1d(&f[..n], &mut d[..n], &mut v[..n], &mut z[..n + 1]);
            for t in 0..n { g[idx(t)] = d[t] }
        } }
    }
    g
}

/// The surface of the atoms at `pos` with van der Waals `radii`. `Mesh::res` of each vertex is the index of the nearest atom.
pub fn build(pos: &[V3], radii: &[f64], o: &SurfaceOpts) -> Mesh {
    let mut mesh = Mesh::default();
    if pos.is_empty() { return mesh }
    let rmax = radii.iter().cloned().fold(0.0, f64::max);
    let pad = rmax + 2.0 * o.probe + 1.0;
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in pos { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]) } }
    for k in 0..3 { lo[k] -= pad; hi[k] += pad }
    let mut h = o.spacing;
    let cells = |h: f64| (0..3).map(|k| ((hi[k] - lo[k]) / h).ceil() as usize + 1).product::<usize>();
    while cells(h) > o.max_cells { h *= 1.1 }
    let dim = [0, 1, 2].map(|k| ((hi[k] - lo[k]) / h).ceil() as usize + 1);
    let [nx, ny, nz] = dim;
    let at = |i: usize, j: usize, k: usize| i + nx * (j + ny * k);
    // accessible set: not within radius+probe of any atom
    let mut covered = vec![false; nx * ny * nz];
    for (p, r) in pos.iter().zip(radii) {
        let rr = r + o.probe;
        let (i0, i1) = (((p[0] - rr - lo[0]) / h).floor().max(0.0) as usize, (((p[0] + rr - lo[0]) / h).ceil() as usize).min(nx - 1));
        let (j0, j1) = (((p[1] - rr - lo[1]) / h).floor().max(0.0) as usize, (((p[1] + rr - lo[1]) / h).ceil() as usize).min(ny - 1));
        let (k0, k1) = (((p[2] - rr - lo[2]) / h).floor().max(0.0) as usize, (((p[2] + rr - lo[2]) / h).ceil() as usize).min(nz - 1));
        for k in k0..=k1 { for j in j0..=j1 { for i in i0..=i1 {
            let q = [lo[0] + i as f64 * h, lo[1] + j as f64 * h, lo[2] + k as f64 * h];
            if dist2(q, *p) < rr * rr { covered[at(i, j, k)] = true }
        } } }
    }
    let access: Vec<bool> = covered.iter().map(|c| !*c).collect();
    let d2 = edt3(&access, dim);
    let field: Vec<f32> = d2.iter().map(|d| (o.probe - d.sqrt() * h) as f32).collect(); // negative inside the molecule
    let grad = |i: usize, j: usize, k: usize| -> V3 {
        let f = |a: usize, b: usize, c: usize| field[at(a, b, c)] as f64;
        let (im, ip) = (i.saturating_sub(1), (i + 1).min(nx - 1));
        let (jm, jp) = (j.saturating_sub(1), (j + 1).min(ny - 1));
        let (km, kp) = (k.saturating_sub(1), (k + 1).min(nz - 1));
        unit([f(ip, j, k) - f(im, j, k), f(i, jp, k) - f(i, jm, k), f(i, j, kp) - f(i, j, km)])
    };
    const CORNER: [[usize; 3]; 8] = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]];
    const TETS: [[usize; 4]; 6] = [[0, 5, 1, 6], [0, 1, 2, 6], [0, 2, 3, 6], [0, 3, 7, 6], [0, 7, 4, 6], [0, 4, 5, 6]];
    let mut verts: HashMap<(usize, usize), u32> = HashMap::new();
    let mut vpos: Vec<V3> = vec![];
    let mut vnor: Vec<V3> = vec![];
    let mut edge = |a: [usize; 3], b: [usize; 3], vpos: &mut Vec<V3>, vnor: &mut Vec<V3>| -> u32 {
        let (ia, ib) = (at(a[0], a[1], a[2]), at(b[0], b[1], b[2]));
        let key = (ia.min(ib), ia.max(ib));
        if let Some(&v) = verts.get(&key) { return v }
        let (fa, fb) = (field[ia] as f64, field[ib] as f64);
        let t = if (fb - fa).abs() < 1e-12 { 0.5 } else { (0.0 - fa) / (fb - fa) };
        let pa = [lo[0] + a[0] as f64 * h, lo[1] + a[1] as f64 * h, lo[2] + a[2] as f64 * h];
        let pb = [lo[0] + b[0] as f64 * h, lo[1] + b[1] as f64 * h, lo[2] + b[2] as f64 * h];
        let p = add(scale(pa, 1.0 - t), scale(pb, t));
        let n = unit(add(scale(grad(a[0], a[1], a[2]), 1.0 - t), scale(grad(b[0], b[1], b[2]), t)));
        vpos.push(p); vnor.push(n);
        let id = (vpos.len() - 1) as u32;
        verts.insert(key, id);
        id
    };
    let mut tris: Vec<[u32; 3]> = vec![];
    for k in 0..nz - 1 { for j in 0..ny - 1 { for i in 0..nx - 1 {
        let c: [[usize; 3]; 8] = std::array::from_fn(|q| [i + CORNER[q][0], j + CORNER[q][1], k + CORNER[q][2]]);
        let val: [f32; 8] = std::array::from_fn(|q| field[at(c[q][0], c[q][1], c[q][2])]);
        if val.iter().all(|v| *v >= 0.0) || val.iter().all(|v| *v < 0.0) { continue }
        for t in TETS.iter() {
            let ins: Vec<usize> = t.iter().cloned().filter(|&q| val[q] < 0.0).collect();
            let out: Vec<usize> = t.iter().cloned().filter(|&q| val[q] >= 0.0).collect();
            match ins.len() {
                1 => { let a = ins[0]; let v: Vec<u32> = out.iter().map(|&b| edge(c[a], c[b], &mut vpos, &mut vnor)).collect(); tris.push([v[0], v[1], v[2]]) }
                3 => { let a = out[0]; let v: Vec<u32> = ins.iter().map(|&b| edge(c[a], c[b], &mut vpos, &mut vnor)).collect(); tris.push([v[0], v[1], v[2]]) }
                2 => {
                    let (a, b, cc, d) = (ins[0], ins[1], out[0], out[1]);
                    let v0 = edge(c[a], c[cc], &mut vpos, &mut vnor); let v1 = edge(c[a], c[d], &mut vpos, &mut vnor);
                    let v2 = edge(c[b], c[d], &mut vpos, &mut vnor); let v3 = edge(c[b], c[cc], &mut vpos, &mut vnor);
                    tris.push([v0, v1, v2]); tris.push([v0, v2, v3]);
                }
                _ => {}
            }
        }
    } } }
    // orient every triangle along the outward normal (the field increases outward)
    for t in tris.iter_mut() {
        let (a, b, c) = (vpos[t[0] as usize], vpos[t[1] as usize], vpos[t[2] as usize]);
        let fnrm = cross(sub(b, a), sub(c, a));
        let n = add(add(vnor[t[0] as usize], vnor[t[1] as usize]), vnor[t[2] as usize]);
        if dot(fnrm, n) < 0.0 { t.swap(1, 2) }
    }
    // nearest atom per vertex through a hash of the atoms
    let cell = rmax + o.probe + 1.0;
    let key = |p: V3| ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32, (p[2] / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (i, p) in pos.iter().enumerate() { grid.entry(key(*p)).or_default().push(i) }
    for (p, n) in vpos.iter().zip(&vnor) {
        let (cx, cy, cz) = key(*p);
        let mut best = (f64::MAX, 0usize);
        for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
            if let Some(l) = grid.get(&(cx + dx, cy + dy, cz + dz)) { for &i in l { let d = distance(*p, pos[i]) - radii[i]; if d < best.0 { best = (d, i) } } }
        } } }
        mesh.pos.push([p[0] as f32, p[1] as f32, p[2] as f32]);
        mesh.nor.push([n[0] as f32, n[1] as f32, n[2] as f32]);
        mesh.res.push(best.1 as u32);
    }
    for t in tris { mesh.idx.extend_from_slice(&t) }
    mesh
}

/// Enclosed volume of a closed, outward-oriented mesh (divergence theorem), in cubic angstrom.
pub fn mesh_volume(m: &Mesh) -> f64 {
    let p = |i: u32| { let v = m.pos[i as usize]; [v[0] as f64, v[1] as f64, v[2] as f64] };
    m.idx.chunks(3).map(|t| dot(p(t[0]), cross(p(t[1]), p(t[2]))) / 6.0).sum()
}
