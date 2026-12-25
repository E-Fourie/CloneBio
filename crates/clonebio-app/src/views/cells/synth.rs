//! Pictures made from scratch with a known number of cells, for the tests and the screenshot scenes. Ported from `main:test/cellcount.test.js`
//! (`picture`, `centres`, `chamber`), with the same seeded generator, so the counts mean what they mean there.
//! The chamber photos of the owner have squares 323 px wide (a block of 16 squares is a third of a 2584 x 1936 frame), so the grid
//! pitch of [`chamber`] is a parameter and [`CHAMBER_SQUARE_PX`] is the real one.
use clonebio_core::cellcount::Image;

/// One grid square of the owner's counting-chamber photographs (`TC_*.tif`, 2584 x 1936).
pub const CHAMBER_SQUARE_PX: f64 = 323.0;

pub struct Rng(u32);
impl Rng {
    pub fn new(seed: u32) -> Rng { Rng(seed) }
    /// `() => { s = (imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296 }`
    pub fn next(&mut self) -> f64 { self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223); self.0 as f64 / 4294967296.0 }
    fn noise(&mut self) -> f64 { (self.next() - 0.5) * 2.0 }
}
fn clamp(v: f64) -> u8 { v.clamp(0.0, 255.0) as u8 }

pub fn picture(w: usize, h: usize, mut fill: impl FnMut(f64, f64) -> [f64; 3]) -> Image {
    let mut data = vec![255u8; w * h * 4];
    for y in 0..h { for x in 0..w { let c = fill(x as f64, y as f64); let o = (y * w + x) * 4; data[o] = clamp(c[0]); data[o + 1] = clamp(c[1]); data[o + 2] = clamp(c[2]); } }
    Image { width: w, height: h, data }
}

/// Non-overlapping centres, at least `gap` apart and `margin` from the edges.
pub fn centres(n: usize, w: f64, h: f64, gap: f64, margin: f64, seed: u32) -> Vec<(f64, f64)> {
    let mut r = Rng::new(seed); let mut out: Vec<(f64, f64)> = vec![]; let mut tries = 0;
    while out.len() < n && tries < 20000 {
        tries += 1;
        let (x, y) = (margin + r.next() * (w - 2.0 * margin), margin + r.next() * (h - 2.0 * margin));
        if out.iter().all(|c| (c.0 - x).hypot(c.1 - y) >= gap) { out.push((x, y)); }
    }
    out
}

/// Bright nuclei on a dark field that grows brighter to one side, in the blue channel (the `fluor-blue` test picture).
pub fn nuclei(w: usize, h: usize, cs: &[(f64, f64)], seed: u32) -> Image {
    let mut r = Rng::new(seed);
    picture(w, h, |x, y| {
        let mut v = 20.0 + 25.0 * (x / w as f64) + r.noise() * 6.0;
        for &(cx, cy) in cs { let d = (x - cx).hypot(y - cy); if d < 11.0 { v += 180.0 * (-(d * d) / 150.0).exp() + 30.0; } }
        [0.0, 0.0, v]
    })
}
/// Green and red cells on a dark field: `live` glow green (FDA), `dead` red (propidium iodide).
pub fn live_dead(w: usize, h: usize, live: &[(f64, f64)], dead: &[(f64, f64)], rad: f64, seed: u32) -> Image {
    let mut r = Rng::new(seed);
    picture(w, h, |x, y| {
        let (mut g, mut rd) = (12.0 + r.noise() * 3.0, 10.0 + r.noise() * 3.0);
        for &(cx, cy) in live { let d = (x - cx).hypot(y - cy); if d < rad + 1.0 { g += 190.0 * (1.0 - 0.3 * (d / rad).powi(2)); } }
        for &(cx, cy) in dead { let d = (x - cx).hypot(y - cy); if d < rad + 1.0 { rd += 190.0 * (1.0 - 0.3 * (d / rad).powi(2)); } }
        [rd, g, 14.0]
    })
}

pub struct ChamberOpts { pub grid: f64, pub debris: Vec<(f64, f64, f64)>, pub seed: u32, pub rim: f64, pub inside: f64 }
impl Default for ChamberOpts { fn default() -> Self { ChamberOpts { grid: 110.0, debris: vec![], seed: 31, rim: 55.0, inside: 18.0 } } }

/// A photograph of a counting chamber: cells that touch, bright grid lines across the field, light that falls off to one corner, debris.
/// Each cell is a disc with a darker rim, as it looks down a microscope (`counts as mode: round`).
pub fn chamber(w: usize, h: usize, cells: &[(f64, f64, f64)], o: &ChamberOpts) -> Image {
    let mut r = Rng::new(o.seed);
    let (wf, hf) = (w as f64, h as f64);
    picture(w, h, |x, y| {
        let mut v = 182.0 - 26.0 * (x / wf) - 16.0 * (y / hf) + r.noise() * 2.5;
        if o.grid > 0.0 && (((x % o.grid) - o.grid / 2.0).abs() < 1.6 || ((y % o.grid) - o.grid / 2.0).abs() < 1.6) { v += 46.0; }
        for &(cx, cy, rad) in cells {
            let d = (x - cx).hypot(y - cy);
            if d > rad + 1.0 { continue; }
            v -= if d > rad - 3.5 { o.rim } else { o.inside - 10.0 * (d * 0.9).cos() };
        }
        for &(dx, dy, dr) in &o.debris { if (x - dx).hypot(y - dy) < dr { v -= 60.0; } }
        [v, v, v + 6.0]
    })
}
