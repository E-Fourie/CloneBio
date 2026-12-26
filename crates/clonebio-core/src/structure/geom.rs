//! Geometry on points in space: distance, angle, dihedral, centre of mass, and the best rigid superposition of two point sets.
//!
//! Superposition is Horn's closed form (B. K. P. Horn, J. Opt. Soc. Am. A 4, 629, 1987): the rotation that minimises the RMSD is the
//! eigenvector of the largest eigenvalue of a symmetric 4x4 matrix built from the cross-covariance; it is found here by Jacobi
//! rotations. A proper rotation always results, never a reflection.

pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn scale(a: V3, k: f64) -> V3 { [a[0] * k, a[1] * k, a[2] * k] }
pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn norm(a: V3) -> f64 { dot(a, a).sqrt() }
pub fn unit(a: V3) -> V3 { let n = norm(a); if n < 1e-300 { [0.0, 0.0, 0.0] } else { scale(a, 1.0 / n) } }
pub fn distance(a: V3, b: V3) -> f64 { norm(sub(a, b)) }
pub fn dist2(a: V3, b: V3) -> f64 { let d = sub(a, b); dot(d, d) }

/// The angle a-b-c at b, in degrees (0 to 180).
pub fn angle(a: V3, b: V3, c: V3) -> f64 {
    let (u, v) = (unit(sub(a, b)), unit(sub(c, b)));
    dot(u, v).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The dihedral a-b-c-d in degrees, IUPAC sign (-180 to 180): looking down b->c, positive is clockwise from the a side to the d side.
pub fn dihedral(a: V3, b: V3, c: V3, d: V3) -> f64 {
    let b1 = sub(b, a);
    let b2 = sub(c, b);
    let b3 = sub(d, c);
    let n1 = cross(b1, b2);
    let n2 = cross(b2, b3);
    let y = dot(cross(n1, n2), unit(b2));
    let x = dot(n1, n2);
    y.atan2(x).to_degrees()
}

/// Centre of mass of points with masses (all equal when `masses` is empty).
pub fn centre_of_mass(pts: &[V3], masses: &[f64]) -> V3 {
    let mut c = [0.0; 3];
    let mut m = 0.0;
    for (i, p) in pts.iter().enumerate() {
        let w = masses.get(i).copied().unwrap_or(1.0);
        c = add(c, scale(*p, w));
        m += w;
    }
    if m == 0.0 { [0.0; 3] } else { scale(c, 1.0 / m) }
}

/// Atomic masses (u) of the common elements, IUPAC standard atomic weights (2013), rounded to 3 decimals; 12.011 for an unknown element.
pub fn atomic_mass(el: &str) -> f64 {
    match el.to_ascii_uppercase().as_str() {
        "H" | "D" => 1.008, "C" => 12.011, "N" => 14.007, "O" => 15.999, "P" => 30.974, "S" => 32.06, "SE" => 78.971, "F" => 18.998, "CL" => 35.45, "BR" => 79.904,
        "I" => 126.904, "NA" => 22.990, "MG" => 24.305, "K" => 39.098, "CA" => 40.078, "MN" => 54.938, "FE" => 55.845, "CO" => 58.933, "NI" => 58.693,
        "CU" => 63.546, "ZN" => 65.38, _ => 12.011,
    }
}

/// A rigid motion: `x' = R x + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rigid { pub r: [[f64; 3]; 3], pub t: V3 }

impl Rigid {
    pub fn identity() -> Rigid { Rigid { r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] } }
    pub fn apply(&self, p: V3) -> V3 {
        let r = &self.r;
        [r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + self.t[0], r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] + self.t[1], r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + self.t[2]]
    }
    /// Rotation about a unit axis by `deg` degrees, then translation.
    pub fn from_axis_angle(axis: V3, deg: f64, t: V3) -> Rigid {
        let a = unit(axis);
        let (s, c) = deg.to_radians().sin_cos();
        let k = 1.0 - c;
        let r = [
            [c + a[0] * a[0] * k, a[0] * a[1] * k - a[2] * s, a[0] * a[2] * k + a[1] * s],
            [a[1] * a[0] * k + a[2] * s, c + a[1] * a[1] * k, a[1] * a[2] * k - a[0] * s],
            [a[2] * a[0] * k - a[1] * s, a[2] * a[1] * k + a[0] * s, c + a[2] * a[2] * k],
        ];
        Rigid { r, t }
    }
}

/// Root-mean-square deviation between two equally long point lists as they are (no fitting).
pub fn rmsd_no_fit(a: &[V3], b: &[V3]) -> f64 {
    if a.is_empty() || a.len() != b.len() { return f64::NAN }
    (a.iter().zip(b).map(|(p, q)| dist2(*p, *q)).sum::<f64>() / a.len() as f64).sqrt()
}

/// Jacobi eigen-decomposition of a symmetric 4x4 matrix: (eigenvalues, eigenvectors as columns).
fn jacobi4(mut a: [[f64; 4]; 4]) -> ([f64; 4], [[f64; 4]; 4]) {
    let mut v = [[0.0; 4]; 4];
    for i in 0..4 { v[i][i] = 1.0 }
    for _ in 0..100 {
        let mut off = 0.0;
        for i in 0..4 { for j in i + 1..4 { off += a[i][j] * a[i][j] } }
        if off < 1e-30 { break }
        for p in 0..4 {
            for q in p + 1..4 {
                if a[p][q].abs() < 1e-300 { continue }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..4 { let (akp, akq) = (a[k][p], a[k][q]); a[k][p] = c * akp - s * akq; a[k][q] = s * akp + c * akq; }
                for k in 0..4 { let (apk, aqk) = (a[p][k], a[q][k]); a[p][k] = c * apk - s * aqk; a[q][k] = s * apk + c * aqk; }
                for k in 0..4 { let (vkp, vkq) = (v[k][p], v[k][q]); v[k][p] = c * vkp - s * vkq; v[k][q] = s * vkp + c * vkq; }
            }
        }
    }
    ([a[0][0], a[1][1], a[2][2], a[3][3]], v)
}

/// The rigid motion that moves `mobile` onto `target` with least squared distance, and the RMSD after it.
/// `None` when the lists differ in length or are shorter than one point.
pub fn superpose(mobile: &[V3], target: &[V3]) -> Option<(Rigid, f64)> {
    let n = mobile.len();
    if n == 0 || n != target.len() { return None }
    let cm = centre_of_mass(mobile, &[]);
    let ct = centre_of_mass(target, &[]);
    let mut s = [[0.0; 3]; 3];
    for (p, q) in mobile.iter().zip(target) {
        let (p, q) = (sub(*p, cm), sub(*q, ct));
        for i in 0..3 { for j in 0..3 { s[i][j] += p[i] * q[j] } }
    }
    let (sxx, sxy, sxz, syx, syy, syz, szx, szy, szz) = (s[0][0], s[0][1], s[0][2], s[1][0], s[1][1], s[1][2], s[2][0], s[2][1], s[2][2]);
    let nm = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let (ev, vec) = jacobi4(nm);
    let mut best = 0;
    for i in 1..4 { if ev[i] > ev[best] { best = i } }
    let q = [vec[0][best], vec[1][best], vec[2][best], vec[3][best]];
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    let r = [
        [w * w + x * x - y * y - z * z, 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
        [2.0 * (x * y + w * z), w * w - x * x + y * y - z * z, 2.0 * (y * z - w * x)],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), w * w - x * x - y * y + z * z],
    ];
    let rot = Rigid { r, t: [0.0; 3] };
    let rc = rot.apply(cm);
    let t = sub(ct, rc);
    let rig = Rigid { r, t };
    let moved: Vec<V3> = mobile.iter().map(|p| rig.apply(*p)).collect();
    Some((rig, rmsd_no_fit(&moved, target)))
}

/// RMSD after the best superposition (the Kabsch problem).
pub fn rmsd_fit(a: &[V3], b: &[V3]) -> Option<f64> { superpose(a, b).map(|x| x.1) }

/// The principal axes of a point cloud (unit vectors, longest spread first), from the covariance matrix by Jacobi rotation.
pub fn principal_axes(pts: &[V3]) -> [V3; 3] {
    let c = centre_of_mass(pts, &[]);
    let mut m = [[0.0f64; 3]; 3];
    for p in pts { let d = sub(*p, c); for i in 0..3 { for j in 0..3 { m[i][j] += d[i] * d[j] } } }
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..60 {
        let mut off = 0.0;
        for i in 0..3 { for j in i + 1..3 { off += m[i][j] * m[i][j] } }
        if off < 1e-24 { break }
        for p in 0..3 { for q in p + 1..3 {
            if m[p][q].abs() < 1e-300 { continue }
            let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let t = if theta == 0.0 { 1.0 } else { theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt()) };
            let cs = 1.0 / (t * t + 1.0).sqrt();
            let sn = t * cs;
            for k in 0..3 { let (a, b) = (m[k][p], m[k][q]); m[k][p] = cs * a - sn * b; m[k][q] = sn * a + cs * b; }
            for k in 0..3 { let (a, b) = (m[p][k], m[q][k]); m[p][k] = cs * a - sn * b; m[q][k] = sn * a + cs * b; }
            for k in 0..3 { let (a, b) = (v[k][p], v[k][q]); v[k][p] = cs * a - sn * b; v[k][q] = sn * a + cs * b; }
        } }
    }
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&a, &b| m[b][b].partial_cmp(&m[a][a]).unwrap());
    [[v[0][idx[0]], v[1][idx[0]], v[2][idx[0]]], [v[0][idx[1]], v[1][idx[1]], v[2][idx[1]]], [v[0][idx[2]], v[1][idx[2]], v[2][idx[2]]]]
}
