//! Solvent-accessible surface area by the Shrake-Rupley method (A. Shrake and J. A. Rupley, J. Mol. Biol. 79, 351, 1973):
//! each atom's sphere (van der Waals radius plus the probe radius) carries a set of evenly spread points, and the area is the
//! fraction of points that lie outside every other atom's inflated sphere times the sphere's area. Points are spread on the
//! golden spiral (Fibonacci lattice). Van der Waals radii are Bondi's (A. Bondi, J. Phys. Chem. 68, 441, 1964).
use super::geom::*;
use std::collections::HashMap;

/// Bondi van der Waals radius in angstrom (1.70 for an unknown element, the carbon value).
pub fn vdw_radius(el: &str) -> f64 {
    match el.to_ascii_uppercase().as_str() {
        "H" | "D" => 1.20, "C" => 1.70, "N" => 1.55, "O" => 1.52, "F" => 1.47, "P" => 1.80, "S" => 1.80, "CL" => 1.75, "BR" => 1.85, "I" => 1.98,
        "SE" => 1.90, "NA" => 2.27, "MG" => 1.73, "K" => 2.75, "ZN" => 1.39, "CU" => 1.40, "NI" => 1.63, "CA" => 2.31, "FE" => 1.40, _ => 1.70,
    }
}

/// `n` points evenly spread over the unit sphere (golden spiral).
pub fn sphere_points(n: usize) -> Vec<V3> {
    let ga = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    (0..n).map(|i| {
        let z = 1.0 - (2.0 * i as f64 + 1.0) / n as f64;
        let r = (1.0 - z * z).max(0.0).sqrt();
        let t = ga * i as f64;
        [r * t.cos(), r * t.sin(), z]
    }).collect()
}

/// Accessible area of each atom in square angstrom. `pos` and `radii` are parallel; `probe` is the solvent radius (1.4 for water).
pub fn sasa(pos: &[V3], radii: &[f64], probe: f64, n_points: usize) -> Vec<f64> {
    let n = pos.len();
    let pts = sphere_points(n_points.max(4));
    let rmax = radii.iter().cloned().fold(0.0, f64::max) + probe;
    let cell = (2.0 * rmax).max(1.0);
    let key = |p: V3| ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32, (p[2] / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (i, p) in pos.iter().enumerate() { grid.entry(key(*p)).or_default().push(i); }
    let mut out = vec![0.0; n];
    for i in 0..n {
        let ri = radii[i] + probe;
        let (cx, cy, cz) = key(pos[i]);
        let mut near: Vec<(V3, f64)> = vec![];
        for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
            if let Some(l) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                for &j in l { if j != i { let rj = radii[j] + probe; if dist2(pos[i], pos[j]) < (ri + rj) * (ri + rj) { near.push((pos[j], rj * rj)) } } }
            }
        } } }
        let mut free = 0usize;
        for u in &pts {
            let p = [pos[i][0] + ri * u[0], pos[i][1] + ri * u[1], pos[i][2] + ri * u[2]];
            if !near.iter().any(|(c, r2)| dist2(p, *c) < *r2) { free += 1 }
        }
        out[i] = 4.0 * std::f64::consts::PI * ri * ri * free as f64 / pts.len() as f64;
    }
    out
}
