//! The camera: orbit about a target point, zoom, pan, roll, slab (front and back clipping), perspective or orthographic projection.
//! A column-major 4x4 for OpenGL comes out of `view()` and `proj(aspect)`.
use clonebio_core::structure::geom::V3;

#[derive(Clone, Debug)]
pub struct Camera {
    pub target: V3,
    /// Rows of the view rotation (world to camera).
    pub rot: [[f64; 3]; 3],
    pub dist: f64,
    pub fov: f64,
    pub ortho: bool,
    /// Radius of what is being looked at (sets the default clipping range).
    pub radius: f64,
    /// Fraction (0..1) of the depth range cut away at the front and back.
    pub front_cut: f64,
    pub back_cut: f64,
}

impl Default for Camera {
    fn default() -> Self { Camera { target: [0.0; 3], rot: IDENT, dist: 50.0, fov: 30.0, ortho: false, radius: 20.0, front_cut: 0.0, back_cut: 0.0 } }
}
pub const IDENT: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn mul3(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 { for j in 0..3 { for k in 0..3 { r[i][j] += a[i][k] * b[k][j] } } }
    r
}
pub fn rot_axis(axis: V3, rad: f64) -> [[f64; 3]; 3] {
    let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if n < 1e-12 { return IDENT }
    let (x, y, z) = (axis[0] / n, axis[1] / n, axis[2] / n);
    let (s, c) = rad.sin_cos();
    let k = 1.0 - c;
    [[c + x * x * k, x * y * k - z * s, x * z * k + y * s], [y * x * k + z * s, c + y * y * k, y * z * k - x * s], [z * x * k - y * s, z * y * k + x * s, c + z * z * k]]
}
fn transpose(r: &[[f64; 3]; 3]) -> [[f64; 3]; 3] { [[r[0][0], r[1][0], r[2][0]], [r[0][1], r[1][1], r[2][1]], [r[0][2], r[1][2], r[2][2]]] }
fn orthonormalise(r: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    use clonebio_core::structure::geom::{cross, unit};
    let a = unit(r[0]);
    let c = unit(cross(a, r[1]));
    let b = cross(c, a);
    [a, b, c]
}

impl Camera {
    /// Turn about the screen axes: `dx`, `dy` in radians (drag right turns the molecule about the vertical axis).
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        let r = mul3(&rot_axis([1.0, 0.0, 0.0], dy), &mul3(&rot_axis([0.0, 1.0, 0.0], dx), &self.rot));
        self.rot = orthonormalise(r);
    }
    pub fn roll(&mut self, rad: f64) { self.rot = orthonormalise(mul3(&rot_axis([0.0, 0.0, 1.0], rad), &self.rot)); }
    pub fn turn_world(&mut self, axis: V3, rad: f64) {
        // an axis given in the camera frame: x right, y up, z toward the viewer
        let r = mul3(&rot_axis(axis, rad), &self.rot);
        self.rot = orthonormalise(r);
    }
    /// Zoom by moving toward or away from the target; `amount` > 0 zooms in.
    pub fn zoom(&mut self, amount: f64) { self.dist = (self.dist * (-amount).exp()).clamp(self.radius * 0.05 + 1.0, self.radius * 40.0 + 100.0); }
    /// Pan by pixels of a canvas `h` pixels tall.
    pub fn pan(&mut self, dx_px: f64, dy_px: f64, h_px: f64) {
        let half = if self.ortho { self.ortho_half() } else { self.dist * (self.fov.to_radians() / 2.0).tan() };
        let k = 2.0 * half / h_px.max(1.0);
        let rt = transpose(&self.rot);
        let d = [-dx_px * k, dy_px * k, 0.0];
        for i in 0..3 { self.target[i] += rt[i][0] * d[0] + rt[i][1] * d[1] + rt[i][2] * d[2]; }
    }
    pub fn ortho_half(&self) -> f64 { self.dist * (self.fov.to_radians() / 2.0).tan() }
    /// Frame a sphere: centre and radius.
    pub fn frame(&mut self, c: V3, radius: f64) {
        self.target = c;
        self.radius = radius.max(1.0);
        self.dist = self.radius / (self.fov.to_radians() / 2.0).sin() * 1.05;
        self.front_cut = 0.0; self.back_cut = 0.0;
    }
    pub fn near_far(&self) -> (f64, f64) {
        let r = self.radius * 1.15;
        let near = (self.dist - r + 2.0 * r * self.front_cut).max(0.2);
        let far = (self.dist + r - 2.0 * r * self.back_cut).max(near + 0.5);
        (near, far)
    }
    /// World -> view matrix, column-major.
    pub fn view(&self) -> [f32; 16] {
        let r = &self.rot;
        let t = self.target;
        let tr = [-(r[0][0] * t[0] + r[0][1] * t[1] + r[0][2] * t[2]), -(r[1][0] * t[0] + r[1][1] * t[1] + r[1][2] * t[2]), -(r[2][0] * t[0] + r[2][1] * t[1] + r[2][2] * t[2]) - self.dist];
        let m = [[r[0][0], r[0][1], r[0][2], tr[0]], [r[1][0], r[1][1], r[1][2], tr[1]], [r[2][0], r[2][1], r[2][2], tr[2]], [0.0, 0.0, 0.0, 1.0]];
        let mut o = [0f32; 16];
        for i in 0..4 { for j in 0..4 { o[j * 4 + i] = m[i][j] as f32 } }
        o
    }
    pub fn proj(&self, aspect: f64) -> [f32; 16] {
        let (n, f) = self.near_far();
        let mut m = [[0.0f64; 4]; 4];
        if self.ortho {
            let h = self.ortho_half();
            let w = h * aspect;
            m[0][0] = 1.0 / w; m[1][1] = 1.0 / h; m[2][2] = -2.0 / (f - n); m[2][3] = -(f + n) / (f - n); m[3][3] = 1.0;
        } else {
            let t = 1.0 / (self.fov.to_radians() / 2.0).tan();
            m[0][0] = t / aspect; m[1][1] = t; m[2][2] = -(f + n) / (f - n); m[2][3] = -2.0 * f * n / (f - n); m[3][2] = -1.0;
        }
        let mut o = [0f32; 16];
        for i in 0..4 { for j in 0..4 { o[j * 4 + i] = m[i][j] as f32 } }
        o
    }
    /// Project a world point to canvas pixels (origin top-left); returns (x, y, depth along the view axis).
    pub fn project(&self, p: V3, w: f64, h: f64) -> Option<(f64, f64, f64)> {
        let r = &self.rot;
        let d = [p[0] - self.target[0], p[1] - self.target[1], p[2] - self.target[2]];
        let v = [r[0][0] * d[0] + r[0][1] * d[1] + r[0][2] * d[2], r[1][0] * d[0] + r[1][1] * d[1] + r[1][2] * d[2], r[2][0] * d[0] + r[2][1] * d[1] + r[2][2] * d[2] - self.dist];
        let depth = -v[2];
        let half = if self.ortho { self.ortho_half() } else { if depth < 0.1 { return None } depth * (self.fov.to_radians() / 2.0).tan() };
        let k = (h / 2.0) / half;
        Some((w / 2.0 + v[0] * k, h / 2.0 - v[1] * k, depth))
    }
    /// Pixels per angstrom at a depth.
    pub fn px_per_a(&self, depth: f64, h: f64) -> f64 { let half = if self.ortho { self.ortho_half() } else { depth.max(0.1) * (self.fov.to_radians() / 2.0).tan() }; (h / 2.0) / half }
    /// Make the current view the standard orientation of the points: longest axis horizontal, shortest toward the viewer.
    pub fn orient(&mut self, pts: &[V3]) {
        if pts.len() < 3 { return }
        let ax = clonebio_core::structure::geom::principal_axes(pts);
        self.rot = orthonormalise([ax[0], ax[1], clonebio_core::structure::geom::cross(ax[0], ax[1])]);
    }
}
