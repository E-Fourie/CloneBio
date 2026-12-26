//! Counting cells (or nuclei) in a picture: quick, every step in one or two passes over arrays. Port of
//! `main:app/js/core/cellcount.js`, with the logic of `cellcount-worker.js` (hold one picture, run counts against it) as
//! `CellCounter`; the thread and message plumbing of that file belongs to the app, not to the core.
//!
//! What it does, in order: picks the signal that marks a cell for the kind of picture (a colour channel, darkness,
//! greenness, or how far each pixel departs from the local background for clear cells whose edge shows as a ring);
//! takes away the uneven background; smooths a little; thresholds (Otsu's method, nudged by `sens`, or a number you
//! set); fills holes; labels the blobs; drops those that are too small or too large; and splits touching cells at the
//! peaks of the distance transform. A large picture is first averaged down to a working size, which is what makes it
//! fast, and positions are scaled back at the end. The `round` mode finds round cells by voting for their centres
//! (for a photograph of a counting chamber, where cells touch, the light is uneven and grid lines cross the field).
//!
//! Float32 and float64: the JS keeps its working arrays in `Float32Array`s and does sums in doubles; here those are
//! `Vec<f32>` and every store rounds to f32 where the JS's does. `Uint8ClampedArray` stores round halves to even
//! (`clamp_u8`); `Math.round` is `js_round` (halves go up). `Math.hypot` is reproduced the way V8 computes it.
//! `sin`, `cos`, `atan2`, `pow`, `exp` come from the platform maths library, which may differ from the JavaScript
//! engine's in the last binary digit; a cell sitting exactly on a rounding boundary could in theory flip, which the
//! parity test would show. The test requires counts, labels, kinds and reasons to match exactly and every other
//! number to 1e-6 relative.

use crate::cellstats::js_round;
use serde::Serialize;
use std::collections::HashMap;

/// An RGBA picture, row by row (`data.len() == width * height * 4`).
#[derive(Debug, Clone)]
pub struct Image { pub width: usize, pub height: usize, pub data: Vec<u8> }

/// Black point, white point and gamma. `None` for a number the JS did not have (read as `Number(undefined)`).
#[derive(Debug, Clone, Default)]
pub struct Levels { pub black: Option<f64>, pub white: Option<f64>, pub gamma: Option<f64> }

/// The options of `analyse`. A field left at `None` takes the JS's default (see the module docs of the JS for each).
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// `fluor-blue`, `fluor-green`, `fluor-red`, `fluor-gray` (default), `dark`, `green`, `clear`, `round` or `livedead`.
    pub mode: Option<String>,
    /// Radius in pixels of the background to take away (0 = none, default 50).
    pub bg: Option<f64>,
    /// Blur radius 0-4 (default 1).
    pub smooth: Option<f64>,
    /// -60..60, added to the automatic threshold (default 0).
    pub sens: Option<f64>,
    /// A number to use instead of the automatic threshold.
    pub threshold: Option<f64>,
    /// Smallest blob, in the picture's pixels (default 30).
    pub min_area: Option<f64>,
    /// Largest cell (0 = no limit, the default).
    pub max_area: Option<f64>,
    /// Least distance between the centres of touching cells, in pixels (0 = do not split, the default).
    pub split: Option<f64>,
    /// Fill holes in blobs (default true; always for `clear`).
    pub fill: Option<bool>,
    /// Working size of the longer side (default 1600; 0 also means 1600).
    pub max_side: Option<f64>,
    /// For `round` only: the diameter of a cell in the picture's pixels (0 = work it out).
    pub size: Option<f64>,
    /// `off`, `loose`, `normal` (default) or `strict`.
    pub shape: Option<String>,
    pub levels: Option<Levels>,
    /// `Some(false)` turns off the dark-ring field mask for bright-field modes.
    pub field: Option<bool>,
    /// `Some(false)` turns off the second look for pale cells in `green` mode.
    pub pale: Option<bool>,
    /// Opening radius (default worked out from `min_area`).
    pub open: Option<f64>,
    /// `Some(false)` turns off the grid-line rejection in `round` mode.
    pub lines: Option<bool>,
    /// `round` mode: least step out to the background that counts as an edge (default 3).
    pub edge_step: Option<f64>,
    /// `Some(false)` stops `clear` and `green` from trying lower thresholds.
    pub search: Option<bool>,
    /// Also return one record per blob that explains what was measured.
    pub debug: bool,
}

/// One cell (or rejected blob) in the picture's own pixels.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cell {
    pub x: f64,
    pub y: f64,
    pub area: f64,
    pub d: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mean: Option<f64>,
}

/// What `findBlobs` measured for one blob (`debug` only). A measure the JS never made for it is left out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DebugEntry {
    pub x: f64,
    pub y: f64,
    pub area: f64,
    pub multi: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sol: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axis: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mean: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inner: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Analysis {
    pub width: usize,
    pub height: usize,
    pub scale: usize,
    pub cells: Vec<Cell>,
    pub field: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rejected: Option<Vec<Cell>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug: Option<Vec<DebugEntry>>,
    #[serde(rename = "cellSize", skip_serializing_if = "Option::is_none")]
    pub cell_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dead: Option<usize>,
    pub count: usize,
}

/// Holds one picture and counts it with different options, as the worker does (`load`, then `run`).
#[derive(Debug, Clone, Default)]
pub struct CellCounter { img: Option<Image> }
impl CellCounter {
    pub fn new() -> Self { Self { img: None } }
    /// Keeps the picture's RGBA bytes for the runs that follow.
    pub fn load(&mut self, width: usize, height: usize, data: &[u8]) { self.img = Some(Image { width, height, data: data.to_vec() }) }
    /// Counts the loaded picture. Errors read like the worker's: the message of what the JS threw.
    pub fn run(&self, options: &Options) -> Result<Analysis, String> {
        match &self.img { Some(i) => Ok(analyse(i, options)), None => Err("Cannot read properties of null (reading 'width')".into()) }
    }
}

/* ── small JS helpers ── */

/// `Uint8ClampedArray` store: round half to even, clamp to 0..255, NaN to 0.
fn clamp_u8(v: f64) -> u8 { if v.is_nan() || v <= 0.0 { 0 } else if v >= 255.0 { 255 } else { v.round_ties_even() as u8 } }

/// `Math.hypot(a, b)` the way V8 computes it (scale by the larger, add the squares with compensation).
fn js_hypot(a: f64, b: f64) -> f64 {
    let (x, y) = (a.abs(), b.abs());
    if x.is_infinite() || y.is_infinite() { return f64::INFINITY }
    if x.is_nan() || y.is_nan() { return f64::NAN }
    let max = x.max(y);
    if max == 0.0 { return 0.0 }
    let (mut sum, mut comp) = (0.0f64, 0.0f64);
    for v in [x, y] {
        let n = v / max;
        let summand = n * n - comp;
        let prelim = sum + summand;
        comp = (prelim - sum) - summand;
        sum = prelim;
    }
    sum.sqrt() * max
}
fn jmax(a: f64, b: f64) -> f64 { if a.is_nan() || b.is_nan() { f64::NAN } else if a > b { a } else { b } }
fn jmin(a: f64, b: f64) -> f64 { if a.is_nan() || b.is_nan() { f64::NAN } else if a < b { a } else { b } }
fn sort32(v: &mut [f32]) { v.sort_by(|a, b| a.total_cmp(b)) }
fn num_cmp(a: &f64, b: &f64) -> std::cmp::Ordering { a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal) }

/* ── smoothing and background ── */

/// One pass of a box blur along each axis, by running sums; the window is cut at the edges. A radius of 0 or less changes nothing.
pub fn box_blur(src: &[f32], w: usize, h: usize, r: i64) -> Vec<f32> {
    if r <= 0 { return src.to_vec() }
    let (mut tmp, mut out) = (vec![0f32; w * h], vec![0f32; w * h]);
    let (wi, hi_) = (w as i64, h as i64);
    for y in 0..h {
        let row = y * w;
        let mut sum = 0.0f64;
        let mut lo = 0i64;
        let mut hi = r.min(wi - 1);
        for i in 0..=hi { sum += src[row + i as usize] as f64 }
        for x in 0..wi {
            tmp[row + x as usize] = (sum / (hi - lo + 1) as f64) as f32;
            if x + 1 + r < wi { sum += src[row + (x + 1 + r) as usize] as f64; hi = x + 1 + r }
            if x - r >= 0 { sum -= src[row + (x - r) as usize] as f64; lo = x - r + 1 }
        }
    }
    for x in 0..w {
        let mut sum = 0.0f64;
        let mut lo = 0i64;
        let mut hi = r.min(hi_ - 1);
        for i in 0..=hi { sum += tmp[i as usize * w + x] as f64 }
        for y in 0..hi_ {
            out[y as usize * w + x] = (sum / (hi - lo + 1) as f64) as f32;
            if y + 1 + r < hi_ { sum += tmp[(y + 1 + r) as usize * w + x] as f64; hi = y + 1 + r }
            if y - r >= 0 { sum -= tmp[(y - r) as usize * w + x] as f64; lo = y - r + 1 }
        }
    }
    out
}

struct Shrunk { w: usize, h: usize, data: Vec<u8> }
/// Averages blocks of f x f pixels, so a big picture is worked on at a size that is quick.
fn shrink(img: &Image, f: usize) -> Shrunk {
    if f <= 1 { return Shrunk { w: img.width, h: img.height, data: img.data.clone() } }
    let (w, h) = (img.width / f, img.height / f);
    let mut out = vec![0u8; w * h * 4];
    let n = (f * f) as f64;
    let ww = img.width;
    for y in 0..h { for x in 0..w {
        let (mut r, mut g, mut b) = (0.0f64, 0.0f64, 0.0f64);
        for j in 0..f {
            let mut p = ((y * f + j) * ww + x * f) * 4;
            for _ in 0..f { r += img.data[p] as f64; g += img.data[p + 1] as f64; b += img.data[p + 2] as f64; p += 4 }
        }
        let o = (y * w + x) * 4;
        out[o] = clamp_u8(r / n); out[o + 1] = clamp_u8(g / n); out[o + 2] = clamp_u8(b / n); out[o + 3] = 255;
    } }
    Shrunk { w, h, data: out }
}

/* ── the signal that marks a cell ── */

fn signal_of(d: &[u8], w: usize, h: usize, mode: &str) -> Vec<f32> {
    let n = w * h;
    let mut s = vec![0f32; n];
    for i in 0..n {
        let o = i * 4;
        let (r, g, b) = (d[o] as f64, d[o + 1] as f64, d[o + 2] as f64);
        s[i] = match mode {
            "fluor-blue" => b as f32,
            "fluor-green" => g as f32,
            "fluor-red" => r as f32,
            "dark" => (255.0 - (0.299 * r + 0.587 * g + 0.114 * b)) as f32,
            "green" => { let v = g - 0.5 * (r + b); (if v > 0.0 { v } else { 0.0 }) as f32 }
            _ => (0.299 * r + 0.587 * g + 0.114 * b) as f32,       // fluor-gray, and the start of 'clear'
        };
    }
    s
}

/// Otsu's threshold of a grey picture: the level that best splits dark from bright.
pub fn otsu(u8s: &[u8]) -> usize {
    let mut hist = [0f64; 256];
    for v in u8s { hist[*v as usize] += 1.0 }
    let total = u8s.len() as f64;
    let mut sum_all = 0.0;
    for t in 0..256 { sum_all += t as f64 * hist[t] }
    let (mut w_b, mut sum_b, mut best, mut best_t) = (0.0f64, 0.0f64, 0.0f64, 0usize);
    for t in 0..256 {
        w_b += hist[t];
        if w_b == 0.0 { continue }
        let w_f = total - w_b;
        if w_f == 0.0 { break }
        sum_b += t as f64 * hist[t];
        let (m_b, m_f) = (sum_b / w_b, (sum_all - sum_b) / w_f);
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best { best = between; best_t = t }
    }
    best_t
}

/* ── masks ── */

/// Fills every hole of a mask (background not connected to the picture's edge).
pub fn fill_holes(mask: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut outside = vec![0u8; w * h];
    let mut stack: Vec<usize> = Vec::new();
    let push = |i: usize, stack: &mut Vec<usize>, outside: &mut Vec<u8>| { if mask[i] == 0 && outside[i] == 0 { outside[i] = 1; stack.push(i) } };
    for x in 0..w { push(x, &mut stack, &mut outside); push((h - 1) * w + x, &mut stack, &mut outside) }
    for y in 0..h { push(y * w, &mut stack, &mut outside); push(y * w + w - 1, &mut stack, &mut outside) }
    while let Some(i) = stack.pop() {
        let x = i % w;
        let y = (i - x) / w;
        if x > 0 { push(i - 1, &mut stack, &mut outside) }
        if x < w - 1 { push(i + 1, &mut stack, &mut outside) }
        if y > 0 { push(i - w, &mut stack, &mut outside) }
        if y < h - 1 { push(i + w, &mut stack, &mut outside) }
    }
    (0..w * h).map(|i| if mask[i] != 0 || outside[i] == 0 { 1 } else { 0 }).collect()
}

/// 3 x 3 grow (max) or shrink (min), `times` times, as two passes of three each.
fn morph(mask: &[u8], w: usize, h: usize, times: f64, grow: bool) -> Vec<u8> {
    let mut cur = mask.to_vec();
    let mut t = 0.0;
    while t < times {
        let (mut tmp, mut out) = (vec![0u8; w * h], vec![0u8; w * h]);
        for y in 0..h { for x in 0..w {
            let i = y * w + x;
            let mut v = cur[i];
            if x > 0 { v = if grow { v | cur[i - 1] } else { v & cur[i - 1] } } else if !grow { v = 0 }
            if x < w - 1 { v = if grow { v | cur[i + 1] } else { v & cur[i + 1] } } else if !grow { v = 0 }
            tmp[i] = v;
        } }
        for y in 0..h { for x in 0..w {
            let i = y * w + x;
            let mut v = tmp[i];
            if y > 0 { v = if grow { v | tmp[i - w] } else { v & tmp[i - w] } } else if !grow { v = 0 }
            if y < h - 1 { v = if grow { v | tmp[i + w] } else { v & tmp[i + w] } } else if !grow { v = 0 }
            out[i] = v;
        } }
        cur = out;
        t += 1.0;
    }
    cur
}

/// A connected blob (8 neighbours): ids from 1; `vxx`, `vxy`, `vyy` are the spread of the blob. The fields after `vyy` are what
/// `analyse` measures for the blobs it keeps.
#[derive(Debug, Clone, Default)]
pub struct Blob {
    pub id: usize,
    pub area: f64,
    pub cx: f64,
    pub cy: f64,
    pub vxx: f64,
    pub vxy: f64,
    pub vyy: f64,
    sum: f64,
    pts: Vec<usize>,
    bins: Vec<u8>,
    in_n: f64,
    in_sum: f64,
    band_n: f64,
    band_sum: f64,
    axis: f64,
    solidity: f64,
    mean: Option<f64>,
    ring: Option<f64>,
    inner: Option<f64>,
}
pub struct Components { pub labels: Vec<i32>, pub list: Vec<Blob> }

/// Connected blobs of a mask (8 neighbours).
pub fn components(mask: &[u8], w: usize, h: usize) -> Components {
    let mut labels = vec![0i32; w * h];
    let mut stack: Vec<usize> = Vec::new();
    let mut list: Vec<Blob> = Vec::new();
    for s in 0..mask.len() {
        if mask[s] == 0 || labels[s] != 0 { continue }
        let id = list.len() + 1;
        let (mut area, mut sx, mut sy, mut sxx, mut sxy, mut syy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        labels[s] = id as i32;
        stack.push(s);
        while let Some(i) = stack.pop() {
            let x = (i % w) as i64;
            let y = (i as i64 - x) / w as i64;
            area += 1.0; sx += x as f64; sy += y as f64; sxx += (x * x) as f64; sxy += (x * y) as f64; syy += (y * y) as f64;
            for dy in -1i64..=1 {
                let yy = y + dy;
                if yy < 0 || yy >= h as i64 { continue }
                for dx in -1i64..=1 {
                    let xx = x + dx;
                    if xx < 0 || xx >= w as i64 || (dx == 0 && dy == 0) { continue }
                    let j = yy as usize * w + xx as usize;
                    if mask[j] != 0 && labels[j] == 0 { labels[j] = id as i32; stack.push(j) }
                }
            }
        }
        let (cx, cy) = (sx / area, sy / area);
        list.push(Blob { id, area, cx, cy, vxx: sxx / area - cx * cx + 1.0 / 12.0, vxy: sxy / area - cx * cy, vyy: syy / area - cy * cy + 1.0 / 12.0, ..Default::default() });
    }
    Components { labels, list }
}

/// Distance to the nearest background pixel, in pixels (a 3-4 chamfer, so within about 8% of the true distance).
pub fn distance(mask: &[u8], w: usize, h: usize) -> Vec<f32> {
    let inf = 1e9f32;
    let mut d: Vec<f32> = mask.iter().map(|m| if *m != 0 { inf } else { 0.0 }).collect();
    for y in 0..h { for x in 0..w {
        let i = y * w + x;
        if d[i] == 0.0 { continue }
        let mut v = d[i] as f64;
        if x == 0 || y == 0 { v = v.min(3.0) }          // the edge of the picture counts as background
        if x > 0 { v = v.min(d[i - 1] as f64 + 3.0) }
        if y > 0 {
            v = v.min(d[i - w] as f64 + 3.0);
            if x > 0 { v = v.min(d[i - w - 1] as f64 + 4.0) }
            if x < w - 1 { v = v.min(d[i - w + 1] as f64 + 4.0) }
        }
        d[i] = v as f32;
    } }
    for y in (0..h).rev() { for x in (0..w).rev() {
        let i = y * w + x;
        if d[i] == 0.0 { continue }
        let mut v = d[i] as f64;
        if x == w - 1 || y == h - 1 { v = v.min(3.0) }
        if x < w - 1 { v = v.min(d[i + 1] as f64 + 3.0) }
        if y < h - 1 {
            v = v.min(d[i + w] as f64 + 3.0);
            if x < w - 1 { v = v.min(d[i + w + 1] as f64 + 4.0) }
            if x > 0 { v = v.min(d[i + w - 1] as f64 + 4.0) }
        }
        d[i] = v as f32;
    } }
    for v in d.iter_mut() { *v = (*v as f64 / 3.0) as f32 }
    d
}

/// The largest value in a line within r pixels either side (a sliding maximum).
fn slide_max(line: &[f32], r: usize) -> Vec<f32> {
    let len = line.len();
    let mut out = vec![0f32; len];
    let mut q = vec![0usize; len.max(1)];
    let (mut head, mut tail) = (0usize, 0usize);
    for i in 0..len + r {
        if i < len {
            let v = line[i];
            while tail > head && line[q[tail - 1]] <= v { tail -= 1 }
            q[tail] = i;
            tail += 1;
        }
        if i < r { continue }
        let c = i - r;
        while q[head] + r < c { head += 1 }
        out[c] = line[q[head]];
    }
    out
}
/// The largest value within r pixels along each axis (a sliding maximum, so the time does not grow with r).
pub fn max_filter(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let (mut tmp, mut out) = (vec![0f32; w * h], vec![0f32; w * h]);
    for y in 0..h { let l = slide_max(&src[y * w..(y + 1) * w], r); tmp[y * w..(y + 1) * w].copy_from_slice(&l) }
    for x in 0..w {
        let col: Vec<f32> = (0..h).map(|i| tmp[i * w + x]).collect();
        let l = slide_max(&col, r);
        for i in 0..h { out[i * w + x] = l[i] }
    }
    out
}

/* ── how strict to be about shape ── */

/// Smallest solidity, longest long-to-short axis for a fibre and for a cell, how much of a clear cell's ring must be there,
/// and the smallest and largest area against the typical cell.
struct Level { sol: f64, fibre: f64, axis: f64, ring: f64, small: f64, large: f64 }
fn level_of(shape: &str) -> Option<Level> {
    match shape {
        "loose" => Some(Level { sol: 0.8, fibre: 4.0, axis: 2.6, ring: 0.55, small: 0.25, large: 8.0 }),
        "normal" => Some(Level { sol: 0.88, fibre: 3.0, axis: 1.6, ring: 0.75, small: 0.35, large: 5.0 }),
        "strict" => Some(Level { sol: 0.93, fibre: 2.2, axis: 1.35, ring: 0.9, small: 0.45, large: 4.0 }),
        _ => None,
    }
}

/// Area of the convex hull of a blob's outline pixels, widened by half a pixel all round so it can be set against the blob's pixel count.
fn hull_area(pts: &[usize], fallback: f64) -> f64 {
    let n = pts.len() >> 1;
    if n < 3 { return fallback }
    let px = |i: usize| pts[2 * i] as i64;
    let py = |i: usize| pts[2 * i + 1] as i64;
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| px(a).cmp(&px(b)).then(py(a).cmp(&py(b))));
    let cross = |o: usize, a: usize, b: usize| (px(a) - px(o)) * (py(b) - py(o)) - (py(a) - py(o)) * (px(b) - px(o));
    let (mut lower, mut upper): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
    for &i in &idx {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], i) <= 0 { lower.pop(); }
        lower.push(i);
    }
    for &i in idx.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], i) <= 0 { upper.pop(); }
        upper.push(i);
    }
    let mut hull: Vec<usize> = lower[..lower.len() - 1].to_vec();
    hull.extend_from_slice(&upper[..upper.len() - 1]);
    let (mut a, mut per) = (0.0f64, 0.0f64);
    for k in 0..hull.len() {
        let (p, q) = (hull[k], hull[(k + 1) % hull.len()]);
        a += (px(p) * py(q) - px(q) * py(p)) as f64;
        per += js_hypot((px(p) - px(q)) as f64, (py(p) - py(q)) as f64);
    }
    jmax(fallback, a.abs() / 2.0 + per / 2.0 + 1.0)
}

/// Clears runs of at least `min_run` pixels along a row or column that have nothing above and below them: a line, not a cell.
fn strip_lines(mask: &[u8], w: usize, h: usize, min_run: f64) -> Vec<u8> {
    let mut out = mask.to_vec();
    let gap = 5usize;
    let sparse = |get: &dyn Fn(usize) -> u8, from: usize, to: usize| -> bool { let mut n = 0.0; for k in from..to { n += get(k) as f64 } n < 0.25 * (to - from) as f64 };
    for y in 0..h {
        let ya = y.saturating_sub(gap);
        let yb = (h - 1).min(y + gap);
        let mut x = 0;
        while x < w {
            if mask[y * w + x] == 0 { x += 1; continue }
            let mut e = x;
            while e < w && mask[y * w + e] != 0 { e += 1 }
            if (e - x) as f64 >= min_run && sparse(&|k| mask[ya * w + k], x, e) && sparse(&|k| mask[yb * w + k], x, e) { for k in x..e { out[y * w + k] = 0 } }
            x = e;
        }
    }
    for x in 0..w {
        let xa = x.saturating_sub(gap);
        let xb = (w - 1).min(x + gap);
        let mut y = 0;
        while y < h {
            if mask[y * w + x] == 0 { y += 1; continue }
            let mut e = y;
            while e < h && mask[e * w + x] != 0 { e += 1 }
            if (e - y) as f64 >= min_run && sparse(&|k| mask[k * w + xa], y, e) && sparse(&|k| mask[k * w + xb], y, e) { for k in y..e { out[k * w + x] = 0 } }
            y = e;
        }
    }
    out
}

/// A picture taken down a microscope eyepiece has a dark ring round the lit field. Pixels far darker than the field are not part of it; they
/// are left out of the background and of the count. None when the picture has no such dark part.
fn field_mask(d: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
    let n = w * h;
    let mut lum = vec![0f32; n];
    for i in 0..n { let o = i * 4; lum[i] = (0.299 * d[o] as f64 + 0.587 * d[o + 1] as f64 + 0.114 * d[o + 2] as f64) as f32 }
    let rr = jmax(2.0, js_round(w.min(h) as f64 / 120.0)) as i64;
    let soft = box_blur(&lum, w, h, rr);
    let u8s: Vec<u8> = soft.iter().map(|v| (*v as f64).clamp(0.0, 255.0) as u8).collect();
    let t = otsu(&u8s);
    let cut = 0.5 * t as f64;
    let (mut hi, mut n_hi) = (0.0f64, 0.0f64);
    for i in 0..n { if u8s[i] as usize > t { hi += u8s[i] as f64; n_hi += 1.0 } }
    if n_hi == 0.0 || hi / n_hi < 110.0 { return None }                // the picture is dark all over: nothing to leave out
    let mut mask = vec![0u8; n];
    let mut dark = 0.0f64;
    for i in 0..n { mask[i] = if u8s[i] as f64 > cut { 1 } else { 0 }; if mask[i] == 0 { dark += 1.0 } }
    if dark < 0.04 * n as f64 || dark > 0.8 * n as f64 { return None }
    let mask = fill_holes(&mask, w, h);                                 // a dark speck inside the field belongs to it
    Some(morph(&mask, w, h, rr as f64, false))
}

/* ── one picture, one signal ── */

/// The options of `find_blobs` (the JS's `w` object).
#[derive(Debug, Clone, Default)]
struct BlobOpts {
    field: Option<Vec<u8>>,
    mode: String,
    bg: f64,
    smooth: f64,
    threshold: Option<f64>,
    sens: f64,
    min_area: f64,
    max_area: f64,
    split: f64,
    fill: bool,
    shape: Option<String>,
    ref_area: f64,
    line_run: f64,
    open: Option<f64>,
    search: Option<bool>,
    debug: bool,
}

#[derive(Debug, Clone)]
struct BlobOut { x: f64, y: f64, area: f64, mean: f64, reason: Option<&'static str> }
struct Found { blobs: Vec<BlobOut>, rejected: Vec<BlobOut>, threshold: f64, debug: Option<Vec<DebugEntry>> }

struct Peak { cx: f64, cy: f64, peak: f32 }
struct Entry { x: f64, y: f64, area: f64, c: usize, multi: bool }

fn find_blobs(sig: &[f32], w: usize, h: usize, o: &BlobOpts) -> Found {
    let mut s: Vec<f32> = sig.to_vec();
    // the background is a blur of the picture; with a dark ring round the field, only the field takes part (a blur weighted by the field)
    let field_f: Option<Vec<f32>> = o.field.as_ref().map(|f| f.iter().map(|v| *v as f32).collect());
    let mut memo: HashMap<i64, Vec<f32>> = HashMap::new();
    if let Some(f) = &o.field { for i in 0..s.len() { if f[i] == 0 { s[i] = 0.0 } } }
    let blur_bg = |s: &[f32], r: i64, memo: &mut HashMap<i64, Vec<f32>>| -> Vec<f32> {
        match &field_f {
            None => box_blur(s, w, h, r),
            Some(ff) => {
                let num = box_blur(s, w, h, r);
                let den = memo.entry(r).or_insert_with(|| box_blur(ff, w, h, r));
                (0..w * h).map(|i| if den[i] as f64 > 0.02 { (num[i] as f64 / den[i] as f64) as f32 } else { 0.0 }).collect()
            }
        }
    };
    let in_field = |i: usize| o.field.as_ref().is_none_or(|f| f[i] != 0);
    if o.mode == "clear" {
        // a clear cell shows as an edge: how far a pixel is from its surroundings, either way, is the signal
        let bgr = jmax(4.0, if o.bg != 0.0 { o.bg } else { 12.0 }) as i64;
        let bg_blur = blur_bg(&s, bgr, &mut memo);
        let dev: Vec<f32> = (0..w * h).map(|i| if !in_field(i) { 0.0 } else { (s[i] as f64 - bg_blur[i] as f64).abs() as f32 }).collect();
        s = dev;
    } else if o.bg > 0.0 {
        let bg_blur = blur_bg(&s, o.bg as i64, &mut memo);
        let out: Vec<f32> = (0..w * h).map(|i| { let v = s[i] as f64 - bg_blur[i] as f64; (if v > 0.0 && in_field(i) { v } else { 0.0 }) as f32 }).collect();
        s = out;
    }
    if o.smooth > 0.0 { s = box_blur(&box_blur(&s, w, h, o.smooth as i64), w, h, o.smooth as i64) }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in &s { let v = *v as f64; if v < lo { lo = v } if v > hi { hi = v } }
    if !(hi > lo) { return Found { blobs: vec![], rejected: vec![], threshold: 0.0, debug: None } }
    let k = 255.0 / (hi - lo);
    let mut u8s: Vec<u8> = s.iter().map(|v| ((*v as f64 - lo) * k) as u8).collect();
    if let Some(f) = &o.field { for i in 0..u8s.len() { if f[i] == 0 { u8s[i] = 0 } } }
    let auto = otsu(&u8s);
    let level = level_of(o.shape.as_deref().unwrap_or("normal"));
    let at = |thr: f64| -> (Found, f64) {
        let mut mask: Vec<u8> = u8s.iter().map(|v| if *v as f64 > thr { 1 } else { 0 }).collect();
        // thin straight lines (the grid of a counting chamber, a fibre laid across the picture) come out before blobs are joined up
        mask = strip_lines(&mask, w, h, if o.line_run != 0.0 { o.line_run } else { 40.0 });
        let raw = mask.clone();
        if o.mode == "clear" {
            // the edge ring is joined up (grown), filled, and shrunk back, which gives a solid blob for each cell
            mask = fill_holes(&morph(&mask, w, h, 2.0, true), w, h);
            mask = morph(&mask, w, h, 2.0, false);
        } else if o.fill { mask = fill_holes(&mask, w, h) }
        // Opening (shrink, then grow back) takes away anything thinner than a fraction of the smallest cell: dust, fibres and the arms that join a
        // cell to debris. Whole cells come back to their size.
        let d_min = 2.0 * (jmax(1.0, o.min_area) / std::f64::consts::PI).sqrt();
        let open_r = match o.open { None => jmax(1.0, jmin(4.0, js_round(d_min / 7.0))), Some(v) => v };
        if open_r > 0.0 && o.shape.as_deref() != Some("off") { mask = morph(&morph(&mask, w, h, open_r, false), w, h, open_r, true) }
        let cc = components(&mask, w, h);
        let (min_a, max_a) = (o.min_area, o.max_area);
        let mut keep: Vec<Blob> = cc.list.iter().filter(|c| c.area >= min_a).cloned().collect();
        let ringy = level.is_some() && o.mode == "clear";
        let dist: Option<Vec<f32>> = if o.split > 0.0 || ringy { Some(distance(&mask, w, h)) } else { None };

        // What each blob looks like: its brightness, its outline (for how round it is), and for clear cells how much of the ring is there.
        if level.is_some() && !keep.is_empty() {
            const BINS: usize = 24;
            let mut need: Vec<Option<usize>> = vec![None; cc.list.len() + 2];
            for (k, c) in keep.iter().enumerate() { need[c.id] = Some(k) }
            for c in keep.iter_mut() { c.sum = 0.0; c.pts = vec![]; c.bins = if ringy { vec![0u8; BINS] } else { vec![] }; c.in_n = 0.0; c.in_sum = 0.0; c.band_n = 0.0; c.band_sum = 0.0 }
            let lab = &cc.labels;
            for y in 0..h { for x in 0..w {
                let i = y * w + x;
                let id = lab[i];
                if id == 0 { continue }
                let Some(ci) = need[id as usize] else { continue };
                let c = &mut keep[ci];
                c.sum += u8s[i] as f64;
                if x == 0 || y == 0 || x == w - 1 || y == h - 1 || lab[i - 1] != id || lab[i + 1] != id || lab[i - w] != id || lab[i + w] != id { c.pts.push(x); c.pts.push(y) }
                if ringy {
                    let d = dist.as_ref().unwrap()[i] as f64;
                    if d <= 3.2 {
                        c.band_n += 1.0; c.band_sum += u8s[i] as f64;
                        if raw[i] != 0 {
                            let bin = ((y as f64 - c.cy).atan2(x as f64 - c.cx) + std::f64::consts::PI) / (2.0 * std::f64::consts::PI) * BINS as f64;
                            c.bins[jmin((BINS - 1) as f64, bin.floor()) as usize] = 1;
                        }
                    } else if d > 4.5 { c.in_n += 1.0; c.in_sum += u8s[i] as f64 }
                }
            } }
            for c in keep.iter_mut() {
                let tr = c.vxx + c.vyy;
                let det = c.vxx * c.vyy - c.vxy * c.vxy;
                let disc = jmax(0.0, tr * tr / 4.0 - det).sqrt();
                c.axis = ((tr / 2.0 + disc) / jmax(1e-6, tr / 2.0 - disc)).sqrt();     // long axis over short axis of the best-fitting ellipse
                c.solidity = jmin(1.0, c.area / hull_area(&c.pts, c.area));             // 1 for a smooth round shape, less for notches and arms
                c.mean = Some(c.sum / c.area);
                if ringy {
                    let mut n = 0.0f64;
                    for k in 0..BINS { n += c.bins[k] as f64 }
                    c.ring = Some(n / BINS as f64);
                    c.inner = Some(if c.in_n > 12.0 && c.band_sum > 0.0 { (c.in_sum / c.in_n) / (c.band_sum / c.band_n) } else { 0.0 });
                }
                c.pts = vec![];
            }
        }

        // blobs that hold more than one centre are split; the others are one cell
        let mut entries: Vec<Entry> = Vec::new();
        if o.split > 0.0 && !keep.is_empty() {
            let dist = dist.as_ref().unwrap();
            let mf = max_filter(dist, w, h, jmax(1.0, js_round(o.split)) as usize);
            let mut peaks_m = vec![0u8; w * h];
            for i in 0..peaks_m.len() { if mask[i] != 0 && dist[i] as f64 >= 1.5 && dist[i] as f64 >= mf[i] as f64 - 1e-4 { peaks_m[i] = 1 } }
            let pk = components(&peaks_m, w, h);
            // by_comp keeps insertion order, like the JS Map
            let mut by_comp: Vec<(i32, Vec<Peak>)> = Vec::new();
            let mut pos: HashMap<i32, usize> = HashMap::new();
            for p in &pk.list {
                let li = js_round(p.cy) as usize * w + js_round(p.cx) as usize;
                let id = cc.labels[li];
                if id == 0 { continue }
                let pe = Peak { cx: p.cx, cy: p.cy, peak: dist[li] };
                match pos.get(&id) { Some(&k) => by_comp[k].1.push(pe), None => { pos.insert(id, by_comp.len()); by_comp.push((id, vec![pe])) } }
            }
            // Two centres are two cells only if there is a real neck between them. Taking the pixels of the blob from the deepest inwards, the moment
            // two regions that each hold a centre meet is the neck: if it is nearly as thick as the smaller centre (SADDLE), it was one cell with a
            // bumpy edge, and the centres are joined into one.
            const SADDLE: f64 = 0.85;
            let mut lists: Option<HashMap<i32, Vec<usize>>> = None;          // the pixels of each blob that holds several centres, gathered in one pass
            for bi in 0..by_comp.len() {
                let id = by_comp[bi].0;
                if by_comp[bi].1.len() < 2 { continue }
                if lists.is_none() {
                    let mut l: HashMap<i32, Vec<usize>> = HashMap::new();
                    for (k, ms) in &by_comp { if ms.len() > 1 { l.insert(*k, vec![]); } }
                    for i in 0..mask.len() { if let Some(v) = l.get_mut(&cc.labels[i]) { v.push(i) } }
                    lists = Some(l);
                }
                let mut pix = lists.as_ref().unwrap().get(&id).unwrap().clone();
                pix.sort_by(|&p, &q| dist[q].partial_cmp(&dist[p]).unwrap_or(std::cmp::Ordering::Equal));
                let local: HashMap<usize, usize> = pix.iter().enumerate().map(|(k, p)| (*p, k)).collect();
                let mut parent: Vec<usize> = (0..pix.len()).collect();
                let mut peak = vec![0f32; pix.len()];
                let mut rep = vec![-1i64; pix.len()];
                let mut seen = vec![0u8; pix.len()];
                fn find(parent: &mut [usize], mut x: usize) -> usize { while parent[x] != x { parent[x] = parent[parent[x]]; x = parent[x] } x }
                let ms0 = &by_comp[bi].1;
                for (k, m) in ms0.iter().enumerate() {
                    let li = local.get(&(js_round(m.cy) as usize * w + js_round(m.cx) as usize));
                    if let Some(&li) = li { if m.peak > peak[li] { peak[li] = m.peak; rep[li] = k as i64 } }
                }
                let mut mparent: Vec<usize> = (0..ms0.len()).collect();
                for k in 0..pix.len() {
                    let p = pix[k];
                    let x = (p % w) as i64;
                    let y = (p as i64 - x) / w as i64;
                    seen[k] = 1;
                    for dy in -1i64..=1 { for dx in -1i64..=1 {
                        if dx == 0 && dy == 0 { continue }
                        let (xx, yy) = (x + dx, y + dy);
                        if xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 { continue }
                        let Some(&q) = local.get(&(yy as usize * w + xx as usize)) else { continue };
                        if seen[q] == 0 { continue }
                        let (ra, rb) = (find(&mut parent, k), find(&mut parent, q));
                        if ra == rb { continue }
                        if peak[ra] > 0.0 && peak[rb] > 0.0 && dist[p] as f64 >= SADDLE * (peak[ra].min(peak[rb])) as f64 {
                            let a = find(&mut mparent, rep[ra] as usize);
                            let b = find(&mut mparent, rep[rb] as usize);
                            mparent[a] = b;
                        }
                        let top = if peak[ra] >= peak[rb] { ra } else { rb };
                        let other = if top == ra { rb } else { ra };
                        parent[other] = top;
                    } }
                }
                // the joined centres become one, placed at their average
                let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
                for k in 0..ms0.len() {
                    let g = find(&mut mparent, k);
                    match groups.iter_mut().find(|(gg, _)| *gg == g) { Some(e) => e.1.push(k), None => groups.push((g, vec![k])) }
                }
                let merged: Vec<Peak> = groups.iter().map(|(_, list)| {
                    let cx = list.iter().fold(0.0, |t, &m| t + ms0[m].cx) / list.len() as f64;
                    let cy = list.iter().fold(0.0, |t, &m| t + ms0[m].cy) / list.len() as f64;
                    Peak { cx, cy, peak: 0.0 }
                }).collect();
                by_comp[bi].1 = merged;
            }
            let many: HashMap<i32, usize> = by_comp.iter().enumerate().filter(|(_, (_, ms))| ms.len() > 1).map(|(k, (id, _))| (*id, k)).collect();
            // pixels of the blobs that hold more than one centre go to the nearest centre
            let mut share: HashMap<i32, Vec<f64>> = many.iter().map(|(id, &k)| (*id, vec![0.0; by_comp[k].1.len()])).collect();
            if !many.is_empty() {
                for i in 0..mask.len() {
                    let id = cc.labels[i];
                    if id == 0 { continue }
                    let Some(&k) = many.get(&id) else { continue };
                    let ms = &by_comp[k].1;
                    let x = (i % w) as f64;
                    let y = ((i - i % w) / w) as f64;
                    let (mut best, mut bd) = (0usize, f64::INFINITY);
                    for (m, c) in ms.iter().enumerate() {
                        let (dx, dy) = (x - c.cx, y - c.cy);
                        let dd = dx * dx + dy * dy;
                        if dd < bd { bd = dd; best = m }
                    }
                    share.get_mut(&id).unwrap()[best] += 1.0;
                }
            }
            for (ci, c) in keep.iter().enumerate() {
                if let Some(&k) = many.get(&(c.id as i32)) {
                    let sh = &share[&(c.id as i32)];
                    for (m, p) in by_comp[k].1.iter().enumerate() { entries.push(Entry { x: p.cx, y: p.cy, area: sh[m], c: ci, multi: true }) }
                } else { entries.push(Entry { x: c.cx, y: c.cy, area: c.area, c: ci, multi: false }) }
            }
        } else { for (ci, c) in keep.iter().enumerate() { entries.push(Entry { x: c.cx, y: c.cy, area: c.area, c: ci, multi: false }) } }

        // Which of them are cells worth counting. What a prep looks like sets the measure: the middle of the single blobs is what a cell is here, and
        // anything much smaller or fainter is debris; what is long, notched or lopsided is a fibre, a fragment or a broken cell; a clear cell whose ring
        // has a gap has lost its membrane, and a solid dark blob is not a clear cell at all.
        let (mut blobs, mut rejected) = (Vec::new(), Vec::new());
        // The size and brightness of a cell in this picture: the figure that half of all the blob area lies above, so a crowd of specks does not set it.
        let typical = |f: &dyn Fn(&Entry) -> f64| -> f64 {
            let mut v: Vec<(f64, f64)> = entries.iter().map(|e| (f(e), e.area)).collect();
            v.sort_by(|p, q| num_cmp(&p.0, &q.0));
            let total = v.iter().fold(0.0, |t, x| t + x.1);
            let mut run = 0.0;
            for x in &v { run += x.1; if run >= total / 2.0 { return x.0 } }
            0.0
        };
        let ref_ = o.ref_area > 0.0;
        let singles_count = entries.iter().filter(|e| !e.multi).count();
        let enough = level.is_some() && (ref_ || (singles_count >= 4 && entries.len() >= 6));
        let med_a = if ref_ { o.ref_area } else if enough { typical(&|e| e.area) } else { 0.0 };
        let med_m = if enough && !ref_ { typical(&|e| keep[e.c].mean.unwrap_or(f64::NAN)) } else { 0.0 };
        // A solid dark blob is not a clear cell (which shows as a ring). How solid is "solid" depends on the picture: when the cells themselves look
        // filled in (a blurred picture) only blobs well beyond the usual count.
        let singles: Vec<&Entry> = entries.iter().filter(|e| !e.multi && ringy).collect();
        let mut inners: Vec<f64> = singles.iter().map(|e| keep[e.c].inner.unwrap_or(f64::NAN)).collect();
        inners.sort_by(num_cmp);
        let solid_at = jmax(1.05, if singles.len() >= 6 { 1.5 * inners[inners.len() >> 1] } else { 0.0 });
        let mut sizes: Vec<f64> = entries.iter().filter(|e| !e.multi).map(|e| e.area).collect();
        sizes.sort_by(num_cmp);
        let med_n = if ref_ { o.ref_area } else if !sizes.is_empty() { sizes[sizes.len() >> 1] } else { 0.0 };
        let why = |e: &Entry| -> Option<&'static str> {
            let lv = level.as_ref()?;
            let c = &keep[e.c];
            if enough && e.area < lv.small * med_a { return Some("small") }
            if enough && e.area > lv.large * med_n { return Some("large") }        // far bigger than the usual cell: a clump, or a stain along the edge
            if enough && c.mean.unwrap_or(f64::NAN) < 0.3 * med_m { return Some("faint") }
            if !e.multi {
                if c.axis > lv.fibre { return Some("elongated") }
                if c.solidity < lv.sol || c.axis > lv.axis { return Some("irregular") }
                if ringy {
                    if c.ring.unwrap_or(f64::NAN) < lv.ring { return Some("broken") }
                    if c.inner.unwrap_or(f64::NAN) > solid_at { return Some("debris") }
                }
            }
            None
        };
        for e in &entries {
            if max_a > 0.0 && e.area > max_a { continue }
            let reason = why(e);
            let m = keep[e.c].mean;
            let cell = BlobOut { x: e.x, y: e.y, area: e.area, mean: match m { Some(m) if m != 0.0 => m * (hi - lo) / 255.0, _ => 0.0 }, reason };      // mean: the strength of the signal, in the units it was measured in
            if reason.is_some() { rejected.push(cell) } else { blobs.push(cell) }
        }
        let debug = if o.debug { Some(entries.iter().map(|e| { let c = &keep[e.c]; DebugEntry { x: e.x, y: e.y, area: e.area, multi: e.multi, sol: if level.is_some() { Some(c.solidity) } else { None }, axis: if level.is_some() { Some(c.axis) } else { None }, mean: c.mean, ring: c.ring, inner: c.inner } }).collect()) } else { None };
        (Found { blobs, rejected, threshold: thr, debug }, thr)
    };
    let clamp = |t: f64| jmax(1.0, jmin(254.0, js_round(t)));
    let base = match o.threshold { Some(t) => t, None => clamp(auto as f64 + o.sens) };
    let mut best = at(base).0;
    // Clear cells are faint rings, and strong debris pulls the automatic threshold above them. The count is tried at two lower thresholds too, and the one
    // that gives the most whole cells (those that pass every check) is kept; a higher threshold wins a tie.
    if (o.mode == "clear" || o.mode == "green") && o.threshold.is_none() && o.shape.as_deref() != Some("off") && o.search != Some(false) {
        let fs = if o.mode == "green" { [0.85, 0.72] } else { [0.82, 0.68] };
        for f in fs {
            let t = clamp(base * f);
            if t == base { continue }
            let r = at(t).0;
            if r.blobs.len() as f64 > best.blobs.len() as f64 * 1.04 + 1.0 { best = r } else if o.mode == "green" { break }
        }
    }
    best
}

/* ── round cells found by their edge: for a photograph down a microscope of cells in a counting chamber ──

   Thresholding asks "is this pixel part of a cell"; where cells touch, where the light is uneven, and where a chamber's grid lines
   cross the field, that question has no good answer and whole clumps come out as one blob. This asks a different question: "is there
   a round edge here". Every strong edge pixel votes for the centre it would have if it lay on a circle of a given size, so a round
   cell's whole edge votes for the same point and its centre adds up, whether or not it touches its neighbours. Debris votes in all
   directions and adds up nowhere. The size of the cells is worked out from the picture, then each cell's own size is measured from
   its edge, and a cell is kept only if enough of its edge is really there, which is what leaves out debris and grid lines. */

/// A quantile from a sample of the pixels: sorting every one of them is by far the slowest step.
fn sample_quantile(arr: &[f32], q: f64) -> f64 {
    let step = usize::max(1, arr.len() / 60000);
    let m = arr.len() / step;
    if m < 1 { return 0.0 }
    let mut a: Vec<f32> = (0..m).map(|j| arr[j * step]).collect();
    sort32(&mut a);
    a[jmin((m - 1) as f64, jmax(0.0, (m as f64 * q).floor())) as usize] as f64
}

struct Grad { gx: Vec<f32>, gy: Vec<f32>, mag: Vec<f32> }
/// The slope of the picture at each pixel (a Sobel pair), and how steep it is.
fn gradients(lum: &[f32], w: usize, h: usize) -> Grad {
    let g = box_blur(lum, w, h, 1);
    let (mut gx, mut gy, mut mag) = (vec![0f32; w * h], vec![0f32; w * h], vec![0f32; w * h]);
    for y in 1..h.saturating_sub(1) { for x in 1..w.saturating_sub(1) {
        let i = y * w + x;
        let v = |k: usize| g[k] as f64;
        let (a, b, c, d, e, f, k, l) = (v(i - w - 1), v(i - w), v(i - w + 1), v(i - 1), v(i + 1), v(i + w - 1), v(i + w), v(i + w + 1));
        let sx = (c + 2.0 * e + l) - (a + 2.0 * d + f);
        let sy = (f + 2.0 * k + l) - (a + 2.0 * b + c);
        gx[i] = sx as f32; gy[i] = sy as f32; mag[i] = (sx * sx + sy * sy).sqrt() as f32;
    } }
    Grad { gx, gy, mag }
}

/// The votes for a centre at one size: each steep enough pixel votes at that distance either way along its slope.
fn vote_centres(g: &Grad, w: usize, h: usize, r: f64, cut: f64, skip: Option<&[u8]>) -> Vec<f32> {
    let mut acc = vec![0f32; w * h];
    for y in 1..h.saturating_sub(1) { for x in 1..w.saturating_sub(1) {
        let i = y * w + x;
        let m = g.mag[i] as f64;
        if m < cut || skip.is_some_and(|s| s[i] != 0) { continue }
        let (ux, uy) = (g.gx[i] as f64 / m, g.gy[i] as f64 / m);
        let mut xx = js_round(x as f64 + r * ux);
        let mut yy = js_round(y as f64 + r * uy);
        if xx >= 0.0 && yy >= 0.0 && xx < w as f64 && yy < h as f64 { let k = yy as usize * w + xx as usize; acc[k] = (acc[k] as f64 + m) as f32 }
        xx = js_round(x as f64 - r * ux); yy = js_round(y as f64 - r * uy);
        if xx >= 0.0 && yy >= 0.0 && xx < w as f64 && yy < h as f64 { let k = yy as usize * w + xx as usize; acc[k] = (acc[k] as f64 + m) as f32 }
    } }
    box_blur(&acc, w, h, jmax(1.0, js_round(r * 0.16)) as i64)      // votes a pixel or two apart are the same vote
}

/// How much a map of votes stands out: a size that matches the cells gives sharp peaks, one that does not gives a flat map.
fn stand_out(acc: &[f32]) -> f64 {
    let (hi, mid, nine) = (sample_quantile(acc, 0.9995), sample_quantile(acc, 0.5), sample_quantile(acc, 0.9));
    if hi <= mid { 0.0 } else { (hi - mid) / (nine - mid + 1e-6) }
}

/// A first guess at the size of a cell here: the radius whose votes stand out most, looked for over the allowed range.
fn guess_radius(g: &Grad, w: usize, h: usize, rmin: f64, rmax: f64, cut: f64, skip: Option<&[u8]>) -> f64 {
    let (mut best_r, mut best_p) = (rmin, -1.0f64);
    let mut r = rmin;
    while r <= rmax + 1e-9 {
        let p = stand_out(&vote_centres(g, w, h, r, cut, skip));
        if p > best_p { best_r = r; best_p = p }
        r *= 1.25;
    }
    for k in [0.8, 0.9, 1.1, 1.25] {                            // a size half way between two of those steps is common
        let r = best_r * k;
        if r < rmin || r > rmax { continue }
        let p = stand_out(&vote_centres(g, w, h, r, cut, skip));
        if p > best_p { best_r = r; best_p = p }
    }
    best_r
}

struct TopPeak { x: usize, y: usize, score: f32 }
/// The peaks of a map, at least `sep` apart, strongest first. The grid of boxes keeps this quick when there are many.
fn top_peaks(score: &[f32], w: usize, h: usize, sep: f64, min_score: f64) -> Vec<TopPeak> {
    let mut idx: Vec<usize> = Vec::new();
    for y in 1..h.saturating_sub(1) { for x in 1..w.saturating_sub(1) {
        let i = y * w + x;
        let v = score[i];
        if (v as f64) < min_score { continue }
        if v < score[i - 1] || v < score[i + 1] || v < score[i - w] || v < score[i + w] || v < score[i - w - 1] || v < score[i - w + 1] || v < score[i + w - 1] || v < score[i + w + 1] { continue }
        idx.push(i);
    } }
    idx.sort_by(|&a, &b| (score[b] as f64 - score[a] as f64).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(&b)));
    let bx_size = jmax(2.0, js_round(sep));
    let gw = (w as f64 / bx_size).ceil() as i64 + 2;
    let mut grid: HashMap<i64, Vec<(f64, f64)>> = HashMap::new();
    let mut out = Vec::new();
    for i in idx {
        let (x, y) = (i % w, i / w);
        let (bx, by) = ((x as f64 / bx_size).floor() as i64, (y as f64 / bx_size).floor() as i64);
        let mut clash = false;
        'o: for dy in -1i64..=1 { for dx in -1i64..=1 {
            if let Some(list) = grid.get(&((by + dy) * gw + (bx + dx))) {
                for j in list { if js_hypot(x as f64 - j.0, y as f64 - j.1) < sep { clash = true; break 'o } }
            }
        } }
        if clash { continue }
        grid.entry(by * gw + bx).or_default().push((x as f64, y as f64));
        out.push(TopPeak { x, y, score: score[i] });
    }
    out
}

/// The edge of a cell, sampled all the way round at one radius. At a real edge the picture steps up from the cell to the lighter
/// background, so the step outward is what is measured: the inside of a cell is darker than the background too, and darkness alone
/// would pick a radius well inside the cell. Returns (fraction of the circle with a step above `step`, mean step).
fn edge_round(lum: &[f32], w: usize, h: usize, x: f64, y: f64, r: f64, n: usize, step: f64) -> (f64, f64) {
    let (mut on, mut used, mut sum) = (0.0f64, 0.0f64, 0.0f64);
    for k in 0..n {
        let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
        let (ca, sa) = (a.cos(), a.sin());
        let (xi, yi) = (js_round(x + 0.82 * r * ca), js_round(y + 0.82 * r * sa));
        let (xo, yo) = (js_round(x + 1.22 * r * ca), js_round(y + 1.22 * r * sa));
        let (wf, hf) = (w as f64, h as f64);
        if xi < 1.0 || yi < 1.0 || xi >= wf - 1.0 || yi >= hf - 1.0 || xo < 1.0 || yo < 1.0 || xo >= wf - 1.0 || yo >= hf - 1.0 { continue }
        let d = lum[yo as usize * w + xo as usize] as f64 - lum[yi as usize * w + xi as usize] as f64;
        used += 1.0; sum += d;
        if d > step { on += 1.0 }
    }
    if used >= n as f64 * 0.6 { (on / used, sum / used) } else { (0.0, 0.0) }
}

struct Measured { r: f64, frac: f64, mean: f64 }
/// One cell's own size: the radius near the usual one whose edge is clearest the whole way round.
fn measure_radius(lum: &[f32], w: usize, h: usize, x: f64, y: f64, r0: f64, step: f64) -> Measured {
    let mut best: Option<(f64, Measured)> = None;
    let mut r = r0 * 0.55;
    while r <= r0 * 1.6 + 1e-9 {
        let (frac, mean) = edge_round(lum, w, h, x, y, r, 36, step);
        let v = frac + mean / 30.0;
        if best.as_ref().is_none_or(|b| v > b.0) { best = Some((v, Measured { r, frac, mean })) }
        r += jmax(0.5, r0 * 0.06);
    }
    match best { Some((_, m)) => m, None => Measured { r: r0, frac: 0.0, mean: 0.0 } }
}

/// Long, thin, bright lines (a counting chamber's grid, a scratch): a bright run far longer than a cell. Their edges do not vote,
/// so a line is never read as a row of cells.
fn bright_lines(lum: &[f32], w: usize, h: usize, bg: &[f32], min_run: f64) -> Vec<u8> {
    let bright: Vec<u8> = (0..w * h).map(|i| if lum[i] as f64 - bg[i] as f64 > 3.0 { 1 } else { 0 }).collect();
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        let mut x = 0;
        while x < w {
            if bright[y * w + x] == 0 { x += 1; continue }
            let mut e = x;
            while e < w && bright[y * w + e] != 0 { e += 1 }
            if (e - x) as f64 >= min_run { for k in x..e { out[y * w + k] = 1 } }
            x = e;
        }
    }
    for x in 0..w {
        let mut y = 0;
        while y < h {
            if bright[y * w + x] == 0 { y += 1; continue }
            let mut e = y;
            while e < h && bright[e * w + x] != 0 { e += 1 }
            if (e - y) as f64 >= min_run { for k in y..e { out[k * w + x] = 1 } }
            y = e;
        }
    }
    out
}

/// How much of a cell's edge has to be there: `off` keeps every centre the votes found; the stricter the level, the more of the circle must show.
fn round_ring(shape: &str) -> f64 { match shape { "loose" => 0.5, "normal" => 0.62, "strict" => 0.75, _ => 0.0 } }

/// The options of `find_round`: sizes are in the picture's working pixels.
#[derive(Debug, Clone, Default)]
pub struct RoundOpts {
    pub rmin: f64,
    pub rmax: f64,
    /// A cell's radius when known (0 or less: work it out).
    pub r: f64,
    pub shape: Option<String>,
    pub sens: f64,
    /// `Some(false)` turns off the grid-line rejection.
    pub lines: Option<bool>,
    pub edge_step: Option<f64>,
}
/// A round cell found by `find_round`: centre, radius, how much of its ring is there (`ring`), how deep its edge is (`edge`), and its vote score.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoundCell {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub ring: f64,
    pub edge: f64,
    pub score: f64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub faint: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoundFound {
    pub cells: Vec<RoundCell>,
    pub rejected: Vec<RoundCell>,
    pub radius: f64,
    #[serde(rename = "edgeDepth")]
    pub edge_depth: f64,
}

/// Round cells in one picture of brightness values (working pixels in, working pixels out), and those left out.
pub fn find_round(lum: &[f32], w: usize, h: usize, o: &RoundOpts) -> RoundFound {
    let rmin = jmax(3.0, o.rmin);
    let rmax = jmax(rmin + 1.0, o.rmax);
    let bg = box_blur(lum, w, h, js_round(jmax(8.0, rmax * 2.5)) as i64);
    let mut skip: Option<Vec<u8>> = if o.lines == Some(false) { None } else { Some(bright_lines(lum, w, h, &bg, js_round(rmax * 3.0))) };
    if let Some(s) = &skip { skip = Some(morph(s, w, h, 2.0, true)) }      // the slope on either side of a line is part of the line
    let g = gradients(lum, w, h);
    let cut = sample_quantile(&g.mag, 0.8);
    let need = round_ring(o.shape.as_deref().unwrap_or("normal"));
    let step = o.edge_step.unwrap_or(3.0);
    let guess = if o.r > 0.0 { o.r } else {
        // the usual size is looked for on a coarse copy: a size is wanted here, not a position, and coarse is quick
        let q = jmax(1.0, js_round(w.max(h) as f64 / 430.0)) as usize;
        if q == 1 { guess_radius(&g, w, h, rmin, rmax, cut, skip.as_deref()) } else {
            let (cw, ch) = (w / q, h / q);
            let mut cl = vec![0f32; cw * ch];
            let mut cs: Option<Vec<u8>> = skip.as_ref().map(|_| vec![0u8; cw * ch]);
            for y in 0..ch { for x in 0..cw {
                let (mut s, mut sk) = (0.0f64, 0u8);
                for j in 0..q { for i in 0..q {
                    let p = (y * q + j) * w + x * q + i;
                    s += lum[p] as f64;
                    if let Some(sp) = &skip { if sp[p] != 0 { sk = 1 } }
                } }
                cl[y * cw + x] = (s / (q * q) as f64) as f32;
                if let Some(c) = cs.as_mut() { c[y * cw + x] = sk }
            } }
            let cg = gradients(&cl, cw, ch);
            let cq = sample_quantile(&cg.mag, 0.8);
            guess_radius(&cg, cw, ch, jmax(2.0, rmin / q as f64), jmax(3.0, rmax / q as f64), cq, cs.as_deref()) * q as f64
        }
    };
    let sens = o.sens;
    struct Round { kept: Vec<RoundCell>, out: Vec<RoundCell> }
    let one_round = |r0: f64| -> Round {
        let acc = vote_centres(&g, w, h, r0, cut, skip.as_deref());
        let min_score = sample_quantile(&acc, 0.995) * (0.35 * 10f64.powf(sens / 50.0));
        let (mut kept, mut out) = (Vec::new(), Vec::new());
        for p in top_peaks(&acc, w, h, 0.5 * 2.0 * r0, min_score) {
            let m = measure_radius(lum, w, h, p.x as f64, p.y as f64, r0, step);
            let cell = RoundCell { x: p.x as f64, y: p.y as f64, r: m.r, ring: m.frac, edge: m.mean, score: p.score as f64, faint: false };
            if m.frac >= need { kept.push(cell) } else { out.push(cell) }
        }
        Round { kept, out }
    };
    // The first size is only a guess, and a guess that is out moves the count: too large and two neighbours merge into
    // one, too small and one cell is found twice. So the cells found have their own size measured, and the round is
    // repeated at that size until it stops moving.
    let mut r0 = guess;
    let mut r = one_round(r0);
    let mut k = 0;
    while k < 3 && r.kept.len() >= 8 {
        let mut rs: Vec<f64> = r.kept.iter().map(|c| c.r).collect();
        rs.sort_by(num_cmp);
        let med = rs[rs.len() >> 1];
        if med > r0 * 0.93 && med < r0 * 1.07 { break }
        r0 = med;
        r = one_round(r0);
        k += 1;
    }
    // How deep a cell's edge is in this picture, taken from the ones whose edge is there the whole way round.
    // A candidate whose edge is far shallower than that is not a cell but a patch of background, which is what the
    // closely ruled part of a counting chamber throws up: parallel lines a cell's width apart point at each other.
    let mut sure: Vec<f64> = r.kept.iter().filter(|c| c.ring >= 0.9).map(|c| c.edge).collect();
    sure.sort_by(num_cmp);
    let faint_at = if sure.len() >= 6 { jmax(4.0, 0.3 * sure[sure.len() >> 1]) } else { 0.0 };
    let (mut strong, mut faint): (Vec<RoundCell>, Vec<RoundCell>) = (Vec::new(), Vec::new());
    for c in r.kept { if c.edge >= faint_at { strong.push(c) } else { faint.push(c) } }
    // two circles sitting almost on top of each other are one cell: the weaker one goes
    let mut sorted = strong.clone();
    sorted.sort_by(|a, b| num_cmp(&(b.score - a.score), &0.0).then(num_cmp(&(a.x - b.x), &0.0)));
    let mut keep: Vec<RoundCell> = Vec::new();
    for c in sorted { if keep.iter().any(|k| js_hypot(k.x - c.x, k.y - c.y) < 0.55 * (k.r + c.r)) { continue } keep.push(c) }
    let mut rejected = r.out;
    rejected.extend(faint.into_iter().map(|mut c| { c.faint = true; c }));
    RoundFound { cells: keep, rejected, radius: r0, edge_depth: faint_at }
}

/* ── levels ── */

/// Black point, white point and gamma, as a table from every input level to its output: below the black point is black, above
/// the white point is white, and a gamma above 1 lightens the middle tones. None when the levels change nothing.
pub fn levels_lut(l: Option<&Levels>) -> Option<[u8; 256]> {
    let l = l?;
    let nz = |v: f64| if v.is_nan() || v == 0.0 { 0.0 } else { v };
    let black = jmax(0.0, jmin(254.0, nz(l.black.unwrap_or(f64::NAN))));
    let white = jmax(black + 1.0, jmin(255.0, l.white.unwrap_or(255.0)));
    let gamma = jmax(0.05, { let g = nz(l.gamma.unwrap_or(f64::NAN)); if g == 0.0 { 1.0 } else { g } });
    if black == 0.0 && white == 255.0 && gamma == 1.0 { return None }
    let mut lut = [0u8; 256];
    for i in 0..256 { lut[i] = clamp_u8(js_round(255.0 * jmax(0.0, jmin(1.0, (i as f64 - black) / (white - black))).powf(1.0 / gamma))) }
    Some(lut)
}
/// The picture's RGBA bytes with every colour channel looked up in `lut` (the alpha stays).
pub fn apply_lut(data: &[u8], lut: &[u8; 256]) -> Vec<u8> {
    let mut out = vec![0u8; data.len()];
    let mut i = 0;
    while i + 3 < data.len() {
        out[i] = lut[data[i] as usize]; out[i + 1] = lut[data[i + 1] as usize]; out[i + 2] = lut[data[i + 2] as usize]; out[i + 3] = data[i + 3];
        i += 4;
    }
    out
}

/* ── the whole count ── */

fn blob_cell(b: &BlobOut, f: f64, f2: f64, kind: Option<&'static str>) -> Cell {
    Cell { x: (b.x + 0.5) * f, y: (b.y + 0.5) * f, area: b.area * f2, d: 2.0 * (b.area * f2 / std::f64::consts::PI).sqrt(), kind, reason: b.reason.map(|r| r.to_string()), ring: None, mean: None }
}

/// Counts the cells of a picture. Positions, areas and diameters are in the picture's own pixels.
pub fn analyse(img: &Image, options: &Options) -> Analysis {
    let mode = options.mode.clone().unwrap_or_else(|| "fluor-gray".into());
    let (o_bg, o_smooth, o_sens) = (options.bg.unwrap_or(50.0), options.smooth.unwrap_or(1.0), options.sens.unwrap_or(0.0));
    let (o_min, o_max, o_split) = (options.min_area.unwrap_or(30.0), options.max_area.unwrap_or(0.0), options.split.unwrap_or(0.0));
    let o_fill = options.fill.unwrap_or(true);
    let max_side = { let m = options.max_side.unwrap_or(1600.0); if m == 0.0 || m.is_nan() { 1600.0 } else { m } };
    let f = jmax(1.0, (img.width.max(img.height) as f64 / max_side).ceil()) as usize;
    let lut = levels_lut(options.levels.as_ref());
    let shrunk = shrink(img, f);
    let small = match &lut { Some(l) => Shrunk { w: shrunk.w, h: shrunk.h, data: apply_lut(&shrunk.data, l) }, None => shrunk };
    let f2 = (f * f) as f64;
    let ff = f as f64;
    // sizes and radii are given in the picture's pixels; the work is done on the shrunken copy
    let bright_field = mode == "green" || mode == "dark" || mode == "clear";
    let field = if bright_field && options.field != Some(false) { field_mask(&small.data, small.w, small.h) } else { None };
    let w = BlobOpts {
        field: field.clone(), mode: mode.clone(), bg: js_round(o_bg / ff), smooth: if o_smooth > 0.0 { jmax(1.0, js_round(o_smooth / ff)) } else { 0.0 },
        threshold: options.threshold, sens: o_sens, min_area: jmax(2.0, o_min / f2), max_area: o_max / f2, split: o_split / ff, fill: o_fill, shape: options.shape.clone(),
        ref_area: 0.0, line_run: jmax(12.0, js_round(40.0 / ff)), open: options.open, search: options.search, debug: options.debug,
    };
    let mut out = Analysis { width: img.width, height: img.height, scale: f, cells: vec![], field: field.is_some(), rejected: None, threshold: None, debug: None, cell_size: None, live: None, dead: None, count: 0 };
    if mode == "round" {
        let n = small.w * small.h;
        let mut lum = vec![0f32; n];
        for i in 0..n { let p = i * 4; lum[i] = (0.299 * small.data[p] as f64 + 0.587 * small.data[p + 1] as f64 + 0.114 * small.data[p + 2] as f64) as f32 }
        // sizes are given in the picture's own pixels; the work is done on the shrunken copy
        let min_d = if o_min > 0.0 { 2.0 * (o_min / std::f64::consts::PI).sqrt() } else { 0.0 };
        let max_d = if o_max > 0.0 { 2.0 * (o_max / std::f64::consts::PI).sqrt() } else { 0.0 };
        let size = options.size.unwrap_or(0.0);
        let r = find_round(&lum, small.w, small.h, &RoundOpts {
            rmin: jmax(3.0, (if min_d > 0.0 { min_d / 2.0 } else { 8.0 }) / ff), rmax: jmax(5.0, (if max_d > 0.0 { max_d / 2.0 } else { 70.0 }) / ff),
            r: if size > 0.0 { size / 2.0 / ff } else { 0.0 }, shape: options.shape.clone(), sens: o_sens, lines: options.lines, edge_step: options.edge_step,
        });
        let round = |c: &RoundCell, reason: Option<&str>| Cell { x: (c.x + 0.5) * ff, y: (c.y + 0.5) * ff, d: 2.0 * c.r * ff, area: std::f64::consts::PI * (c.r * ff) * (c.r * ff), kind: None, reason: reason.map(|s| s.to_string()), ring: Some(c.ring), mean: Some(c.edge) };
        out.cells = r.cells.iter().filter(|c| { let d2 = 2.0 * c.r * ff; (min_d == 0.0 || d2 >= min_d) && (max_d == 0.0 || d2 <= max_d) }).map(|c| round(c, None)).collect();
        let mut rej: Vec<Cell> = r.rejected.iter().map(|c| round(c, Some(if c.faint { "faint" } else { "not round" }))).collect();
        rej.extend(r.cells.iter().filter(|c| { let d2 = 2.0 * c.r * ff; (min_d != 0.0 && d2 < min_d) || (max_d != 0.0 && d2 > max_d) }).map(|c| round(c, Some(if 2.0 * c.r * ff < min_d { "small" } else { "large" }))));
        out.rejected = Some(rej);
        out.cell_size = Some(2.0 * r.radius * ff);
        out.count = out.cells.len();
        return out;
    }
    if mode == "livedead" {
        let live = find_blobs(&signal_of(&small.data, small.w, small.h, "fluor-green"), small.w, small.h, &BlobOpts { mode: "fluor-green".into(), ..w.clone() });
        let dead = find_blobs(&signal_of(&small.data, small.w, small.h, "fluor-red"), small.w, small.h, &BlobOpts { mode: "fluor-red".into(), ..w.clone() });
        out.cells = live.blobs.iter().map(|b| blob_cell(b, ff, f2, Some("live"))).chain(dead.blobs.iter().map(|b| blob_cell(b, ff, f2, Some("dead")))).collect();
        out.rejected = Some(live.rejected.iter().map(|b| blob_cell(b, ff, f2, Some("live"))).chain(dead.rejected.iter().map(|b| blob_cell(b, ff, f2, Some("dead")))).collect());
        out.live = Some(live.blobs.len());
        out.dead = Some(dead.blobs.len());
        out.threshold = Some(live.threshold);
    } else {
        let r = find_blobs(&signal_of(&small.data, small.w, small.h, if mode == "clear" { "fluor-gray" } else { &mode }), small.w, small.h, &w);
        out.cells = r.blobs.iter().map(|b| blob_cell(b, ff, f2, None)).collect();
        out.rejected = Some(r.rejected.iter().map(|b| blob_cell(b, ff, f2, None)).collect());
        out.threshold = Some(r.threshold);
        out.debug = r.debug.clone();
        // Green protoplasts that lost their colour (out of focus, or in a tinted part of the field) still show as faint dark round outlines. A second
        // look, by brightness, adds the round, cell-sized ones that are not already a cell found by colour, or one left out.
        if mode == "green" && options.pale != Some(false) && options.shape.as_deref() != Some("off") && r.blobs.len() >= 4 {
            let mut areas: Vec<f64> = r.blobs.iter().map(|b| b.area).collect();
            areas.sort_by(num_cmp);
            let ref_area = areas[areas.len() >> 1];
            let pr = find_blobs(&signal_of(&small.data, small.w, small.h, "dark"), small.w, small.h, &BlobOpts { mode: "dark".into(), ref_area, shape: Some("strict".into()), ..w.clone() });
            let known: Vec<&BlobOut> = r.blobs.iter().chain(r.rejected.iter()).collect();
            let rad = |b: &BlobOut| (b.area / std::f64::consts::PI).sqrt();
            for b in &pr.blobs {
                if b.area < 0.6 * ref_area || b.area > 1.8 * ref_area { continue }
                if b.mean > 55.0 { continue }                                    // dark and solid: debris, not a faint cell
                if known.iter().any(|k| js_hypot(k.x - b.x, k.y - b.y) < 0.9 * (rad(k) + rad(b))) { continue }
                if !r.blobs.iter().any(|k| js_hypot(k.x - b.x, k.y - b.y) < 12.0 * rad(b)) { continue }       // far from every cell found by colour: not part of this prep
                let mut c = blob_cell(b, ff, f2, Some("pale"));
                c.mean = Some(b.mean);
                out.cells.push(c);
            }
        }
    }
    out.count = out.cells.len();
    out
}
