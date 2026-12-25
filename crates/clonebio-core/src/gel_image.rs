//! Gel image analysis for the Gel Image Editor: lane and band finding on a grey image (`&[u16]`, 0..65535), plus
//! size standards. Port of `main:app/js/core/gel-image.js`. Pure functions, no drawing.
//!
//! Float32 and float64: the JS keeps most pictures and profiles in `Float32Array`s and does the sums in doubles.
//! Here the same arrays are `Vec<f32>`; every store into one rounds to f32 exactly where the JS's store does
//! (`as f32` is round-to-nearest-even, like `Math.fround`), and sums that the JS keeps in a local `let` stay f64.
//! `Math.round` is `js_round` (halves go up). `exp`, `ln`, `pow`, `tan` come from the platform maths library,
//! which may differ from the JavaScript engine's in the last binary digit; the parity test allows a relative 1e-6 on
//! those results (positions and counts, which are rounded integers, are compared exactly).
//!
//! Pictures are `g.len() == w * h`, row by row. A picture whose size does not match is a caller error.

use crate::cellstats::{is_js_space, js_number, js_round, js_to_fixed};
use serde::ser::{SerializeSeq, Serializer};
use serde::Serialize;

fn ser_f32<S: Serializer>(v: &[f32], s: S) -> Result<S::Ok, S::Error> {
    let mut seq = s.serialize_seq(Some(v.len()))?;
    for x in v { seq.serialize_element(&(*x as f64))? }
    seq.end()
}

fn clamp_n(v: f64, a: f64, b: f64) -> f64 { if v < a { a } else if v > b { b } else { v } }
fn sign(v: f64) -> f64 { if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { v } }
fn at(a: &[f32], i: i64) -> f64 { if i < 0 || i as usize >= a.len() { f64::NAN } else { a[i as usize] as f64 } }
fn cmp(a: &f64, b: &f64) -> std::cmp::Ordering { a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal) }
fn to64(a: &[f32]) -> Vec<f64> { a.iter().map(|v| *v as f64).collect() }
/// Float32Array.prototype.sort(): numeric, ascending.
fn sort32(v: &mut [f32]) { v.sort_by(|a, b| a.total_cmp(b)) }

/* 1-D helpers */

/// Gaussian blur of a 1-D signal (the ends repeat). Below sigma 0.4, or for fewer than 3 samples, a copy.
pub fn gauss(src: &[f32], sigma: f64) -> Vec<f32> {
    let n = src.len();
    if sigma < 0.4 || n < 3 { return src.to_vec() }
    let r = (sigma * 3.0).ceil() as i64;
    let mut k = vec![0f32; (2 * r + 1) as usize];
    let mut s = 0.0f64;
    for i in -r..=r {
        let fi = i as f64;
        k[(i + r) as usize] = (-fi * fi / (2.0 * sigma * sigma)).exp() as f32;
        s += k[(i + r) as usize] as f64;
    }
    for v in k.iter_mut() { *v = (*v as f64 / s) as f32 }
    let mut out = vec![0f32; n];
    for i in 0..n as i64 {
        let mut acc = 0.0f64;
        for j in -r..=r {
            let mut p = i + j;
            if p < 0 { p = 0 } else if p >= n as i64 { p = n as i64 - 1 }
            acc += src[p as usize] as f64 * k[(j + r) as usize] as f64;
        }
        out[i as usize] = acc as f32;
    }
    out
}

/// Sliding minimum over `R` samples either side.
pub fn min_f(a: &[f32], r: usize) -> Vec<f32> {
    let n = a.len();
    let mut o = vec![0f32; n];
    for i in 0..n {
        let mut m = f32::INFINITY;
        let e = (n - 1).min(i + r);
        for j in i.saturating_sub(r)..=e { if a[j] < m { m = a[j] } }
        o[i] = m;
    }
    o
}
/// Sliding maximum over `R` samples either side.
pub fn max_f(a: &[f32], r: usize) -> Vec<f32> {
    let n = a.len();
    let mut o = vec![0f32; n];
    for i in 0..n {
        let mut m = f32::NEG_INFINITY;
        let e = (n - 1).min(i + r);
        for j in i.saturating_sub(r)..=e { if a[j] > m { m = a[j] } }
        o[i] = m;
    }
    o
}
/// Rolling-ball style baseline: an opening, smoothed, never above the data.
pub fn baseline(a: &[f32], r: f64) -> Vec<f32> {
    let r = f64::max(1.0, js_round(r));
    let ri = r as usize;
    let op = max_f(&min_f(a, ri), ri);
    let sm = gauss(&op, r * 0.5);
    (0..a.len()).map(|i| sm[i].min(a[i])).collect()
}
/// The middle value (the upper one for an even count); 0 for nothing.
pub fn median(arr: &[f64]) -> f64 {
    let mut t = arr.to_vec();
    t.sort_by(cmp);
    if t.is_empty() { 0.0 } else { t[t.len() >> 1] }
}
/// The value at fraction `q` of the sorted list (no interpolation); 0 for nothing.
pub fn percentile(arr: &[f64], q: f64) -> f64 {
    let mut t = arr.to_vec();
    t.sort_by(cmp);
    if t.is_empty() { return 0.0 }
    let i = f64::min(t.len() as f64 - 1.0, f64::max(0.0, (q * (t.len() as f64 - 1.0)).floor()));
    t[i as usize]
}
fn median32(a: &[f32]) -> f64 { median(&to64(a)) }
fn percentile32(a: &[f32], q: f64) -> f64 { percentile(&to64(a), q) }

/* image statistics */

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistStats {
    pub p001: f64, pub p01: f64, pub p50: f64, pub p99: f64, pub p999: f64, pub p9995: f64,
    pub hist: Vec<u32>,
    pub n: usize,
}
/// Percentiles of a 4096-bin histogram of the picture (sampled on a grid for a big one).
pub fn hist_stats(g: &[u16], w: usize, h: usize) -> HistStats {
    let step = usize::max(1, ((w * h) as f64 / 400000.0).sqrt().floor() as usize);
    let mut hist = vec![0u32; 4096];
    let mut n = 0usize;
    let mut y = 0;
    while y < h {
        let o = y * w;
        let mut x = 0;
        while x < w { hist[(g[o + x] >> 4) as usize] += 1; n += 1; x += step }
        y += step;
    }
    let q = |f: f64| -> f64 {
        let t = f * n as f64;
        let mut c = 0.0;
        for i in 0..4096 { c += hist[i] as f64; if c >= t { return (i * 16 + 8) as f64 } }
        65535.0
    };
    HistStats { p001: q(0.001), p01: q(0.01), p50: q(0.5), p99: q(0.99), p999: q(0.999), p9995: q(0.9995), hist: hist.clone(), n }
}
/// The old rule (is the middle of the histogram light or dark?): only a last resort now.
pub fn histogram_polarity(g: &[u16], w: usize, h: usize) -> &'static str {
    let s = hist_stats(g, w, h);
    let mid = (s.p01 + s.p999) / 2.0;
    if s.p50 > mid { "dark" } else { "bright" }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum PolarityDetail { Fallback { fallback: bool }, Per { per: Vec<f64> } }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PolarityEvidence { pub pol: &'static str, pub conf: f64, pub score: f64, pub detail: PolarityDetail }

fn blur_box(src: &[f32], sw: usize, sh: usize, r: usize) -> Vec<f32> {
    // mean over a (2r+1) square; at an edge, over what is there
    let n = sw * sh;
    let (mut tmp, mut out) = (vec![0f32; n], vec![0f32; n]);
    let (swi, shi, ri) = (sw as i64, sh as i64, r as i64);
    for y in 0..sh {
        let mut acc = 0.0f64;
        let o = y * sw;
        for x in 0..sw.min(r) { acc += src[o + x] as f64 }
        for x in 0..swi {
            if x + ri < swi { acc += src[o + (x + ri) as usize] as f64 }
            if x - ri > 0 { acc -= src[o + (x - ri - 1) as usize] as f64 }
            tmp[o + x as usize] = (acc / ((swi - 1).min(x + ri) - 0i64.max(x - ri) + 1) as f64) as f32;
        }
    }
    for x in 0..sw {
        let mut acc = 0.0f64;
        for y in 0..sh.min(r) { acc += tmp[y * sw + x] as f64 }
        for y in 0..shi {
            if y + ri < shi { acc += tmp[(y + ri) as usize * sw + x] as f64 }
            if y - ri > 0 { acc -= tmp[(y - ri - 1) as usize * sw + x] as f64 }
            out[y as usize * sw + x] = (acc / ((shi - 1).min(y + ri) - 0i64.max(y - ri) + 1) as f64) as f32;
        }
    }
    out
}

/// Which way round are the bands? Bands, wells and dust are small features that stand out from their surroundings in ONE
/// direction (bright on a dark gel, dark on a light one); haze, vignetting and the frame are slow or flat. The picture is
/// shrunk, a blurred copy is subtracted at three scales, the flat frame and a margin round it are ignored, and the most
/// extreme pixels on each side (0.01% tails, in units of the typical residual) are compared.
pub fn polarity_evidence(g: &[u16], w: usize, h: usize) -> PolarityEvidence {
    let f = usize::max(1, (usize::max(w, h) as f64 / 480.0).ceil() as usize);
    let sw = usize::max(16, w / f);
    let sh = usize::max(16, h / f);
    let n = sw * sh;
    let mut a = vec![0f32; n];
    for y in 0..sh {
        for x in 0..sw {
            let (mut s, mut c) = (0.0f64, 0.0f64);
            for yy in y * f..h.min(y * f + f) { for xx in x * f..w.min(x * f + f) { s += g[yy * w + xx] as f64; c += 1.0 } }
            a[y * sw + x] = if c != 0.0 { (s / c) as f32 } else { 0.0 };
        }
    }
    let rm = usize::max(3, js_round(0.03 * usize::max(sw, sh) as f64) as usize);
    let bm = blur_box(&a, sw, sh, rm);
    let b2 = blur_box(&a, sw, sh, 2);
    let mut sq = vec![0f32; n];
    for i in 0..n { let d = a[i] as f64 - b2[i] as f64; sq[i] = (d * d) as f32 }
    let sd = blur_box(&sq, sw, sh, 2);
    let mut sorted = a.clone();
    sort32(&mut sorted);
    let lo = sorted[(0.01 * (n as f64 - 1.0)).floor() as usize] as f64;
    let hi = sorted[(0.99 * (n as f64 - 1.0)).floor() as usize] as f64;
    let range = f64::max(1.0, hi - lo);
    // the flat frame (saturated black or white margins), and a margin round its edges, do not count
    let mut flat = vec![0u8; n];
    for i in 0..n { flat[i] = ((sd[i] as f64).sqrt() < 0.006 * range && ((bm[i] as f64) < lo + 0.05 * range || (bm[i] as f64) > hi - 0.05 * range)) as u8 }
    let (mut tmp_m, mut grown) = (vec![0u8; n], vec![0u8; n]);
    let gm = rm + 2;       // grown by the widest blur, so nothing near the frame's edge is counted
    for y in 0..sh { for x in 0..sw {
        let mut v = 0;
        let mut xx = x.saturating_sub(gm);
        while xx <= (sw - 1).min(x + gm) && v == 0 { v = flat[y * sw + xx]; xx += 1 }
        tmp_m[y * sw + x] = v;
    } }
    for x in 0..sw { for y in 0..sh {
        let mut v = 0;
        let mut yy = y.saturating_sub(gm);
        while yy <= (sh - 1).min(y + gm) && v == 0 { v = tmp_m[yy * sw + x]; yy += 1 }
        grown[y * sw + x] = v;
    } }
    let (mut total, mut used) = (0.0f64, 0usize);
    let mut per = Vec::new();
    for rr in [0.006, 0.015, 0.03] {
        let r = usize::max(2, js_round(rr * usize::max(sw, sh) as f64) as usize);
        let b = blur_box(&a, sw, sh, r);
        let mut res: Vec<f32> = Vec::new();
        for y in rm..sh - rm { for x in rm..sw - rm { let i = y * sw + x; if grown[i] == 0 { res.push((a[i] as f64 - b[i] as f64) as f32) } } }
        if res.len() < 400 { continue }
        let mut srt = res.clone();
        sort32(&mut srt);
        let m = srt.len();
        let q = |p: f64| srt[(p * (m as f64 - 1.0)).floor() as usize] as f64;
        let mut ab: Vec<f32> = res.iter().map(|v| v.abs()).collect();
        sort32(&mut ab);
        let mad = 1.4826 * ab[m >> 1] as f64;
        if !(mad > 1e-6) { continue }
        let t = (q(0.9999) + q(0.0001)) / mad;        // positive: the bright extreme is further out
        per.push(js_number(&js_to_fixed(t, 1)));
        total += t;
        used += 1;
    }
    if used == 0 { return PolarityEvidence { pol: histogram_polarity(g, w, h), conf: 0.0, score: 0.0, detail: PolarityDetail::Fallback { fallback: true } } }
    PolarityEvidence { pol: if total >= 0.0 { "bright" } else { "dark" }, conf: f64::min(1.0, total.abs() / 40.0), score: js_number(&js_to_fixed(total, 1)), detail: PolarityDetail::Per { per } }
}

pub fn auto_polarity(g: &[u16], w: usize, h: usize) -> &'static str { polarity_evidence(g, w, h).pol }

/// Column profile: the mean of the positive signal above `bg`. `wts` weights the rows (a row with no weight above zero is skipped).
pub fn col_profile(g: &[u16], w: usize, _h: usize, pol: &str, bg: f64, ya: i64, yb: i64, wts: Option<&[f32]>) -> Vec<f32> {
    let step_y = i64::max(1, ((yb - ya) as f64 / 500.0).floor() as i64);
    let mut col = vec![0f32; w];
    let mut cnt = 0.0f64;
    let mut y = ya;
    while y < yb {
        let wt = match wts { Some(ws) => at(ws, y), None => 1.0 };
        if !(wt > 0.0) { y += step_y; continue }
        cnt += wt;
        let o = y as usize * w;
        for x in 0..w {
            let mut s = g[o + x] as f64;
            if pol == "dark" { s = 65535.0 - s }
            let d = s - bg;
            if d > 0.0 { col[x] = (col[x] as f64 + d * wt) as f32 }
        }
        y += step_y;
    }
    let sc = 1.0 / (f64::max(1e-9, cnt) * 65535.0);
    for v in col.iter_mut() { *v = (*v as f64 * sc) as f32 }
    col
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pitch { pub pitch: usize, pub score: f64 }
/// The lane spacing, from the first strong repeat of the profile's autocorrelation. None when nothing repeats.
pub fn autocorr_pitch(x: &[f32]) -> Option<Pitch> {
    let n = x.len();
    let hp = gauss(x, 1.0);
    let lo = gauss(x, n as f64 / 8.0);
    let mut d = vec![0f32; n];
    let mut mean = 0.0f64;
    for i in 0..n { d[i] = (hp[i] as f64 - lo[i] as f64) as f32; mean += d[i] as f64 }
    mean /= n as f64;
    let mut e0 = 0.0f64;
    for i in 0..n { d[i] = (d[i] as f64 - mean) as f32; e0 += d[i] as f64 * d[i] as f64 }
    if e0 <= 0.0 { return None }
    let min_lag = usize::max(6, js_round(n as f64 * 0.012) as usize);
    let max_lag = n / 2;
    let mut ac = vec![0f32; max_lag + 2];
    let mut lag = 1;
    while lag <= max_lag + 1 && lag < n {
        let mut s = 0.0f64;
        for i in 0..n - lag { s += d[i] as f64 * d[i + lag] as f64 }
        ac[lag] = (s / e0) as f32;
        lag += 1;
    }
    let acs = gauss(&ac, 1.5);
    let mut best = 0.0f64;
    let mut cands = Vec::new();
    for l in min_lag..max_lag {
        if acs[l] > acs[l - 1] && acs[l] >= acs[l + 1] && acs[l] > 0.0 { cands.push(l); if acs[l] as f64 > best { best = acs[l] as f64 } }
    }
    if cands.is_empty() || best < 0.05 { return None }
    for l in cands { if acs[l] as f64 >= 0.5 * best { return Some(Pitch { pitch: l, score: acs[l] as f64 }) } }
    None
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CombFit { pub pitch: f64, pub first: f64, pub score: f64 }
/// Comb fit: `n` evenly spaced peaks (with low valleys between), by trying every spacing and start. `max_bins` defaults to 1200.
pub fn comb_fit(sm: &[f32], n: f64, p_min: f64, p_max: f64, max_bins: Option<f64>) -> CombFit {
    let w = sm.len();
    let mb = match max_bins { Some(m) if m != 0.0 => m, _ => 1200.0 };
    let f = f64::max(1.0, (w as f64 / mb).floor());
    let nb = (w as f64 / f).ceil() as usize;
    let mut b = vec![0f32; nb];
    for i in 0..nb {
        let (mut s, mut c) = (0.0f64, 0.0f64);
        let from = (i as f64 * f) as usize;
        let to = (w as f64).min(i as f64 * f + f) as usize;
        for j in from..to { s += sm[j] as f64; c += 1.0 }
        b[i] = (s / c) as f32;
    }
    let bw = nb as f64;
    let atb = |t: f64| -> f64 { let i = js_round(t); if i < 0.0 || i >= bw { 0.0 } else { b[i as usize] as f64 } };
    let (b_min, b_max) = (p_min / f, p_max / f);
    let (mut best, mut bp, mut bo) = (f64::NEG_INFINITY, b_min, 0.0f64);
    let p_step = f64::max(0.25, 0.5 / f * 1.0);
    let mut p = b_min;
    while p <= b_max + 1e-6 {
        let o_max = bw - 1.0 - (n - 1.0) * p;
        if !(o_max < -0.5) {
            let mut o = 0.0f64;
            while o <= f64::max(0.0, o_max) {
                let mut sc = 0.0f64;
                let mut k = 0.0f64;
                while k < n { let c = o + k * p; sc += atb(c); sc -= atb(c + p / 2.0); k += 1.0 }
                if sc > best { best = sc; bp = p; bo = o }
                o += 1.0;
            }
        }
        p += p_step;
    }
    CombFit { pitch: bp * f, first: bo * f, score: best }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LocalMax { pub i: i64, pub v: f64 }
/// The largest value of `sm` between two positions (clipped to the array) and where it is.
pub fn local_max(sm: &[f32], from: i64, to: i64) -> LocalMax {
    let (mut m, mut mi) = (f64::NEG_INFINITY, from);
    let e = (sm.len() as i64 - 1).min(to);
    let mut i = from.max(0);
    while i <= e { if sm[i as usize] as f64 > m { m = sm[i as usize] as f64; mi = i } i += 1 }
    LocalMax { i: mi, v: m }
}

/* lane detection */

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lane { pub x: f64, pub w: f64 }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Wells { pub y: f64, pub score: f64 }
/// What the lane finders return. `angle` and `wells` are set only by `detect_lanes_v2` (and so by the robust finder when it keeps that answer).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LaneResult {
    pub pol: String,
    pub lanes: Vec<Lane>,
    pub y0: f64,
    pub y1: f64,
    pub pitch: f64,
    pub n: f64,
    pub note: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wells: Option<Option<Wells>>,
}

/// Extra inputs of `detect_lanes`: the rows to look in, and a weight per row.
#[derive(Debug, Clone, Default)]
pub struct DetectOpts<'a> { pub rows: Option<(f64, f64)>, pub weights: Option<&'a [f32]> }

struct Prof { c: Vec<f32>, sm: Vec<f32> }
struct Edge { c: f64, w: f64, ok: bool }

#[allow(clippy::too_many_arguments)]
fn profiles(g: &[u16], w: usize, h: usize, pol: &str, bg: f64, weights: Option<&[f32]>, ya: i64, yb: i64, pitch_guess: f64, use_w: bool) -> Prof {
    let raw = col_profile(g, w, h, pol, bg, ya, yb, if use_w { weights } else { None });
    let r = f64::max(4.0, js_round(pitch_guess * 0.75));
    let base = baseline(&raw, r);
    let c: Vec<f32> = (0..w).map(|i| f64::max(0.0, raw[i] as f64 - base[i] as f64) as f32).collect();
    let sm = gauss(&c, f64::max(1.2, pitch_guess * 0.035));
    Prof { c, sm }
}

/// Edge-based refinement: centre and width from where the lane profile crosses a level between valley and peak.
fn edges(p: &Prof, centres: &[f64], pitch: f64, w: usize) -> Vec<Edge> {
    let sm3 = gauss(&p.c, f64::max(1.2, pitch * 0.04));
    let wm1 = w as f64 - 1.0;
    let pks: Vec<f64> = centres.iter().map(|c| at(&sm3, clamp_n(js_round(*c), 0.0, wm1) as i64)).collect();
    let med_pk = median(&pks);
    centres.iter().map(|&c| {
        let ci = clamp_n(js_round(c), 0.0, wm1) as i64;
        let hw = js_round(pitch * 0.5) as i64;
        let (mut pv, mut pi) = (-1.0f64, ci);
        let rr = js_round(pitch * 0.3) as i64;
        let mut x = (ci - rr).max(0);
        while x <= (w as i64 - 1).min(ci + rr) { if at(&sm3, x) > pv { pv = at(&sm3, x); pi = x } x += 1 }
        if pv < 0.3 * med_pk || med_pk <= 0.0 { return Edge { c, w: f64::NAN, ok: false } }
        let mut base = f64::INFINITY;
        let mut x = (pi - hw).max(0);
        while x <= (w as i64 - 1).min(pi + hw) { base = base.min(at(&sm3, x)); x += 1 }
        let lvl = base + 0.3 * (pv - base);
        let (mut l, mut r) = (pi, pi);
        while l > pi - hw && l > 0 && at(&sm3, l) > lvl { l -= 1 }
        while r < pi + hw && r < w as i64 - 1 && at(&sm3, r) > lvl { r += 1 }
        let mut cc = (l + r) as f64 / 2.0;
        if (cc - c).abs() > pitch * 0.2 { cc = c + sign(cc - c) * pitch * 0.2 }
        Edge { c: cc, w: (r - l) as f64, ok: true }
    }).collect()
}

/// The rows the lanes run over: per-lane signal along y; a row counts when ANY lane has signal (so a faint ladder lane extends the range).
#[allow(clippy::too_many_arguments)]
fn lane_rows(g: &[u16], w: usize, h: usize, pol: &str, bg: f64, centres: &[f64], pitch: f64) -> (f64, f64) {
    let hw = f64::max(2.0, js_round(pitch * 0.2));
    let mut m = vec![0f32; h];
    let mut mean = vec![0f32; h];
    for y in 0..h {
        let o = y * w;
        let (mut mx, mut sum) = (0.0f64, 0.0f64);
        for &c in centres {
            let (mut s, mut n) = (0.0f64, 0.0f64);
            let mut x = js_round(c - hw);
            while x <= js_round(c + hw) {
                if x >= 0.0 && x < w as f64 {
                    let mut v = g[o + x as usize] as f64;
                    if pol == "dark" { v = 65535.0 - v }
                    let d = v - bg;
                    s += if d > 0.0 { d } else { 0.0 };
                    n += 1.0;
                }
                x += 1.0;
            }
            let mm = if n != 0.0 { s / n / 65535.0 } else { 0.0 };
            if mm > mx { mx = mm }
            sum += mm;
        }
        m[y] = mx as f32;
        mean[y] = (sum / centres.len() as f64) as f32;
    }
    let sg = f64::max(1.5, h as f64 * 0.004);
    let ms = gauss(&m, sg);
    let ps = gauss(&mean, sg);
    let trim = js_round(h as f64 * 0.005) as usize;
    let (bs0, be0) = (trim.min(h), h.saturating_sub(trim));
    let body: &[f32] = if be0 > bs0 { &ms[bs0..be0] } else { &[] };
    let hi = percentile32(body, 0.995);
    let lo = percentile32(body, 0.3);
    let thr = lo + 0.12 * (hi - lo);
    let gap = f64::max(3.0, js_round(h as f64 * 0.15));
    // runs above threshold merged across small gaps; dust-sized runs are ignored, the rest are chained outward from the strongest
    struct Run { s: i64, e: i64, tot: f64 }
    let mut runs: Vec<Run> = Vec::new();
    let mut cur: Option<usize> = None;
    let gap1 = f64::max(3.0, js_round(h as f64 * 0.06));
    let mut y = trim as i64;
    while y < h as i64 - trim as i64 {
        if ms[y as usize] as f64 > thr {
            match cur {
                Some(ci) if (y - runs[ci].e) as f64 <= gap1 => runs[ci].e = y,
                _ => { runs.push(Run { s: y, e: y, tot: 0.0 }); cur = Some(runs.len() - 1) }
            }
            runs[cur.unwrap()].tot += ps[y as usize] as f64;
        }
        y += 1;
    }
    if runs.is_empty() { return (trim as f64, h as f64 - trim as f64) }
    let mut bi = 0;
    for (i, r) in runs.iter().enumerate() { if r.tot > runs[bi].tot { bi = i } }
    let (mut bs, mut be) = (runs[bi].s, runs[bi].e);
    let sig = |r: &Run| r.tot >= 0.04 * runs[bi].tot && r.e - r.s >= 3;
    let mut i = bi as i64 - 1;
    while i >= 0 {
        let r = &runs[i as usize];
        if sig(r) { if (bs - r.e) as f64 <= gap { bs = r.s } else { break } }
        i -= 1;
    }
    for r in runs.iter().skip(bi + 1) {
        if !sig(r) { continue }
        if (r.s - be) as f64 <= gap { be = r.e } else { break }
    }
    let pad = js_round((be - bs) as f64 * 0.04) + 2.0;
    (f64::max(0.0, bs as f64 - pad), f64::min(h as f64, be as f64 + pad))
}

const THROW_PICK: &str = "Cannot read properties of undefined (reading 'p')";

/// Detects lanes. `n` = 0 means an automatic count. A throw in the JS (the picture is too narrow to find a spacing) is an `Err` with its message.
pub fn detect_lanes(g: &[u16], w: usize, h: usize, pol: &str, n_lanes: f64, opts: &DetectOpts) -> Result<LaneResult, String> {
    let st = hist_stats(g, w, h);
    let pol: String = if pol == "auto" || pol.is_empty() { auto_polarity(g, w, h).to_string() } else { pol.to_string() };
    let pol = pol.as_str();
    let bg = if pol == "dark" { 65535.0 - st.p50 } else { st.p50 };
    let (ya0, yb0) = match opts.rows { Some((a, b)) => (a as i64, b as i64), None => (js_round(h as f64 * 0.02) as i64, js_round(h as f64 * 0.98) as i64) };
    let mut out = LaneResult { pol: pol.to_string(), lanes: vec![], y0: 0.0, y1: h as f64, pitch: 0.0, n: 0.0, note: String::new(), angle: None, wells: None };
    let wf = w as f64;
    let prof = |ya: i64, yb: i64, pg: f64, use_w: bool| profiles(g, w, h, pol, bg, opts.weights, ya, yb, pg, use_w);

    let mut centres: Vec<f64> = Vec::new();
    let mut pitch;
    let mut p;
    if n_lanes == 1.0 {
        p = prof(ya0, yb0, wf / 2.0, true);
        let m = local_max(&p.sm, 0, w as i64 - 1);
        centres = vec![m.i as f64];
        pitch = wf * 0.5;
    } else if n_lanes >= 2.0 {
        p = prof(ya0, yb0, wf / n_lanes, true);
        let p_max_a = (wf - 1.0) / (n_lanes - 1.0);
        let fit = comb_fit(&p.sm, n_lanes, f64::max(5.0, p_max_a * 0.35), f64::max(6.0, p_max_a), None);
        pitch = fit.pitch;
        let mut k = 0.0;
        while k < n_lanes { centres.push(fit.first + k * pitch); k += 1.0 }
    } else {
        // automatic count: find the pitch of an unbounded lattice with peaks on the lanes and valleys between them,
        // then keep the lattice points that sit on lane-like signal
        p = prof(ya0, yb0, wf / 6.0, true);
        let sm = gauss(&p.c, f64::max(1.5, wf * 0.004));
        let f = f64::max(1.0, (wf / 1500.0).floor());
        let bw = (wf / f).ceil() as usize;
        let mut b = vec![0f32; bw];
        for i in 0..bw {
            let (mut t, mut c) = (0.0f64, 0.0f64);
            let mut j = i as f64 * f;
            while j < wf.min(i as f64 * f + f) { t += sm[j as usize] as f64; c += 1.0; j += 1.0 }
            b[i] = (t / c) as f32;
        }
        let atb = |t: f64| -> f64 { let i = js_round(t); if i < 0.0 || i >= bw as f64 { 0.0 } else { b[i as usize] as f64 } };
        let min_p = f64::max(8.0, wf * 0.012) / f;
        let max_p = wf / 2.4 / f;
        struct Cand { p: f64, sc: f64, o: f64 }
        let mut cand: Vec<Cand> = Vec::new();
        let mut pp = min_p;
        while pp <= max_p {
            let (mut bs, mut bo2) = (f64::NEG_INFINITY, 0.0f64);
            let mut o = 0.0f64;
            while o < pp {
                let mut sc = 0.0f64;
                let mut c = o;
                while c < bw as f64 { sc += atb(c) - atb(c + pp / 2.0); c += pp }
                if sc > bs { bs = sc; bo2 = o }
                o += 1.0;
            }
            cand.push(Cand { p: pp, sc: bs, o: bo2 });
            pp *= 1.006;
        }
        let mut top = f64::NEG_INFINITY;
        for c in &cand { if c.sc > top { top = c.sc } }
        // sub-harmonics (half the true pitch) score almost as well as the truth; take the largest pitch that is a local maximum and >= 80% of the best
        if cand.is_empty() { return Err(THROW_PICK.into()) }
        let mut pick = 0usize;
        for i in 1..cand.len().saturating_sub(1) {
            let c = &cand[i];
            if c.sc >= 0.8 * top && c.sc >= cand[i - 1].sc && c.sc >= cand[i + 1].sc { pick = i }
        }
        for (i, c) in cand.iter().enumerate() { if c.sc == top && cand[pick].sc < 0.8 * top { pick = i } }
        let (bp, bo) = (cand[pick].p, cand[pick].o);
        pitch = bp * f;
        let first0 = bo * f;
        // lattice points across the image
        let mut pts: Vec<f64> = Vec::new();
        let mut c = first0 - (first0 / pitch).floor() * pitch;
        while c < wf - 1.0 { pts.push(c); c += pitch }
        let hw = f64::max(2.0, js_round(pitch * 0.2));
        let vals: Vec<f64> = pts.iter().map(|c| local_max(&sm, js_round(c - hw) as i64, js_round(c + hw) as i64).v).collect();
        let mut sorted = vals.clone();
        sorted.sort_by(|x, y| cmp(y, x));
        let med = if sorted.is_empty() { 0.0 } else { let v = sorted[(sorted.len() - 1).min((sorted.len() as f64 * 0.25).floor() as usize)]; if v.is_nan() { 0.0 } else { v } };
        let (mut i0, mut i1) = (0i64, pts.len() as i64 - 1);
        while i0 < i1 && vals[i0 as usize] < 0.35 * med { i0 += 1 }
        while i1 > i0 && vals[i1 as usize] < 0.35 * med { i1 -= 1 }
        let n_found = (i1 - i0 + 1) as f64;
        let fit = if n_found >= 2.0 { Some(comb_fit(&sm, n_found, pitch * 0.92, f64::min(pitch * 1.08, (wf - 1.0) / (n_found - 1.0)), None)) } else { None };
        if let Some(fit) = fit {
            pitch = fit.pitch;
            let mut k = 0.0;
            while k < n_found { centres.push(fit.first + k * pitch); k += 1.0 }
        } else { centres.push(pts[i0 as usize]) }
        p = prof(ya0, yb0, pitch, true);
    }
    if centres.is_empty() { out.note.push_str(" no lanes found"); return Ok(out) }

    let bgv = bg;
    let mut ed = edges(&p, &centres, pitch, w);
    centres = ed.iter().map(|e| e.c).collect();
    let ext = lane_rows(g, w, h, pol, bgv, &centres, pitch);
    if ext.1 - ext.0 > 8.0 && (ext.0 > h as f64 * 0.04 || ext.1 < h as f64 * 0.96) {
        p = prof(ext.0 as i64, ext.1 as i64, pitch, false);
        ed = edges(&p, &centres, pitch, w);
        centres = ed.iter().map(|e| e.c).collect();
    }
    let wl: Vec<f64> = ed.iter().filter(|e| e.ok).map(|e| e.w).collect();
    let mut wd = if !wl.is_empty() { median(&wl) } else { pitch * 0.7 };
    wd = clamp_n(wd * 1.04, pitch * 0.35, pitch * 0.92);
    out.lanes = centres.iter().map(|c| Lane { x: js_round(c - wd / 2.0), w: js_round(wd) }).collect();
    out.y0 = ext.0;
    out.y1 = ext.1;
    out.pitch = pitch;
    out.n = centres.len() as f64;
    Ok(out)
}

/* robust pre-processing for real gels (dust, black borders, haze) */

#[derive(Debug, Clone, PartialEq)]
pub struct Down { pub a: Vec<f32>, pub w: usize, pub h: usize }
/// Averages blocks of f x f pixels to 0..1 (inverted for dark bands).
pub fn box_down(g: &[u16], w: usize, h: usize, f: usize, pol: &str) -> Down {
    let (w2, h2) = (w / f, h / f);
    let mut o = vec![0f32; w2 * h2];
    let inv = 1.0 / ((f * f) as f64 * 65535.0);
    for y in 0..h2 { for x in 0..w2 {
        let mut s = 0.0f64;
        for j in 0..f { let r = (y * f + j) * w + x * f; for i in 0..f { s += g[r + i] as f64 } }
        s *= inv;
        o[y * w2 + x] = (if pol == "dark" { 1.0 - s } else { s }) as f32;
    } }
    Down { a: o, w: w2, h: h2 }
}
/// A square minimum or maximum filter of width `k`, as two passes.
pub fn filt(a: &[f32], w: usize, h: usize, k: usize, is_min: bool) -> Vec<f32> {
    let r = (k - 1) >> 1;
    let (mut tmp, mut out) = (vec![0f32; a.len()], vec![0f32; a.len()]);
    let better = |v: f32, m: f32| if is_min { v < m } else { v > m };
    let init = if is_min { f32::INFINITY } else { f32::NEG_INFINITY };
    for y in 0..h {
        let o = y * w;
        for x in 0..w {
            let mut m = init;
            for i in x.saturating_sub(r)..=(w - 1).min(x + r) { let v = a[o + i]; if better(v, m) { m = v } }
            tmp[o + x] = m;
        }
    }
    for x in 0..w { for y in 0..h {
        let mut m = init;
        for j in y.saturating_sub(r)..=(h - 1).min(y + r) { let v = tmp[j * w + x]; if better(v, m) { m = v } }
        out[y * w + x] = m;
    } }
    out
}
/// Minimum then maximum: removes structures thinner than the kernel.
pub fn opening(a: &[f32], w: usize, h: usize, k: usize) -> Vec<f32> { filt(&filt(a, w, h, k, true), w, h, k, false) }
/// The longest run of values above `frac` times the middle of the profile (first and last index), or the whole profile when it is too dark.
pub fn run_box(prof: &[f32], frac: f64) -> (i64, i64) {
    let len = prof.len();
    let ref_ = median32(&prof[len / 4..(len * 3) / 4]);
    let thr = ref_ * frac;
    let mut best = (0i64, len as i64 - 1);
    let (mut bl, mut cs) = (0i64, -1i64);
    for i in 0..=len as i64 {
        let on = i < len as i64 && prof[i as usize] as f64 > thr;
        if on && cs < 0 { cs = i } else if !on && cs >= 0 { if i - cs > bl { bl = i - cs; best = (cs, i - 1) } cs = -1 }
    }
    if ref_ > 0.003 { best } else { (0, len as i64 - 1) }
}
/// A very blurred copy of the picture (for the uneven light): shrunk, blurred along both axes, and spread back by bilinear interpolation.
pub fn lowpass(a: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let q = f64::max(1.0, (sigma / 10.0).floor()) as usize;
    let (w2, h2) = ((w as f64 / q as f64).ceil() as usize, (h as f64 / q as f64).ceil() as usize);
    let mut d = vec![0f32; w2 * h2];
    for y in 0..h2 { for x in 0..w2 {
        let (mut s, mut c) = (0.0f64, 0.0f64);
        for j in y * q..h.min(y * q + q) { for i in x * q..w.min(x * q + q) { s += a[j * w + i] as f64; c += 1.0 } }
        d[y * w2 + x] = (s / c) as f32;
    } }
    let sg = sigma / q as f64;
    let mut tmp = vec![0f32; w2 * h2];
    for y in 0..h2 { let r = gauss(&d[y * w2..(y + 1) * w2], sg); tmp[y * w2..(y + 1) * w2].copy_from_slice(&r) }
    let mut col = vec![0f32; h2];
    for x in 0..w2 {
        for y in 0..h2 { col[y] = tmp[y * w2 + x] }
        let r = gauss(&col, sg);
        for y in 0..h2 { d[y * w2 + x] = r[y] }
    }
    let mut out = vec![0f32; w * h];
    let qf = q as f64;
    for y in 0..h {
        let fy = f64::min(h2 as f64 - 1.0, f64::max(0.0, (y as f64 + 0.5) / qf - 0.5));
        let y0 = fy.floor();
        let y1 = f64::min(h2 as f64 - 1.0, y0 + 1.0);
        let ty = fy - y0;
        for x in 0..w {
            let fx = f64::min(w2 as f64 - 1.0, f64::max(0.0, (x as f64 + 0.5) / qf - 0.5));
            let x0 = fx.floor();
            let x1 = f64::min(w2 as f64 - 1.0, x0 + 1.0);
            let tx = fx - x0;
            let dv = |yy: f64, xx: f64| d[yy as usize * w2 + xx as usize] as f64;
            out[y * w + x] = ((dv(y0, x0) * (1.0 - tx) + dv(y0, x1) * tx) * (1.0 - ty) + (dv(y1, x0) * (1.0 - tx) + dv(y1, x1) * tx) * ty) as f32;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Prepared { pub t: Vec<u16>, pub bw: usize, pub bh: usize, pub f: usize, pub x0: i64, pub y0: i64 }
/// The picture cleaned for the older lane finder: shrunk, dust taken out, black borders cut off, uneven light taken away, scaled to 16 bits.
pub fn prepare(g: &[u16], w: usize, h: usize, pol: &str) -> Result<Prepared, String> {
    let f = usize::max(1, js_round(usize::max(w, h) as f64 / 800.0) as usize);
    let d = box_down(g, w, h, f, pol);
    let (ww, hh) = (d.w, d.h);
    let ds = opening(&d.a, ww, hh, if f >= 2 { 3 } else { 5 });      // remove dust: structures thinner than the kernel
    let (mut x0, mut x1, mut y0, mut y1) = (0i64, ww as i64 - 1, 0i64, hh as i64 - 1);
    if pol != "dark" {                                                // black imaging borders (fluorescence imagers)
        let mut cm = vec![0f32; ww];
        let stp = usize::max(1, hh >> 7);
        for x in 0..ww { let mut v = Vec::new(); let mut y = 0; while y < hh { v.push(ds[y * ww + x] as f64); y += stp } cm[x] = median(&v) as f32 }
        let r = run_box(&cm, 0.35); x0 = r.0; x1 = r.1;
        let mut rm = vec![0f32; hh];
        let sx = i64::max(1, (x1 - x0) >> 7);
        for y in 0..hh { let mut v = Vec::new(); let mut x = x0; while x <= x1 { v.push(ds[y * ww + x as usize] as f64); x += sx } rm[y] = median(&v) as f32 }
        let r = run_box(&rm, 0.35); y0 = r.0; y1 = r.1;
        let mx = js_round((x1 - x0) as f64 * 0.015) as i64;
        let my = js_round((y1 - y0) as f64 * 0.015) as i64;
        x0 += mx; x1 -= mx; y0 += my; y1 -= my;
    }
    let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
    if bw < 1 || bh < 1 { return Err(format!("Invalid typed array length: {}", bw * bh)) }
    let (bw, bh) = (bw as usize, bh as usize);
    let mut bx = vec![0f32; bw * bh];
    for y in 0..bh { for x in 0..bw { bx[y * bw + x] = ds[(y + y0 as usize) * ww + x + x0 as usize] } }
    let lp = lowpass(&bx, bw, bh, f64::max(20.0, usize::min(bw, bh) as f64 * 0.22));
    let th: Vec<f32> = (0..bw * bh).map(|i| f64::max(0.0, bx[i] as f64 - lp[i] as f64) as f32).collect();
    let hi = f64::max(1e-4, if th.len() > 200000 { percentile(&th.iter().enumerate().filter(|(i, _)| i % 7 == 0).map(|(_, v)| *v as f64).collect::<Vec<_>>(), 0.995) } else { percentile32(&th, 0.995) });
    let t: Vec<u16> = th.iter().map(|v| f64::min(65535.0, *v as f64 / hi * 40000.0) as u16).collect();
    Ok(Prepared { t, bw, bh, f, x0, y0 })
}
/// The first version of the lane finder, kept as the fallback for gels without a visible comb of lanes.
pub fn detect_lanes_legacy(g: &[u16], w: usize, h: usize, pol: &str, n_lanes: f64) -> Result<LaneResult, String> {
    let pol: String = if pol == "auto" || pol.is_empty() { auto_polarity(g, w, h).to_string() } else { pol.to_string() };
    let pr = prepare(g, w, h, &pol)?;
    let (bw, bh, f) = (pr.bw, pr.bh, pr.f as f64);
    // row weights: rows that carry signal count more when building the column profile (dust/haze rows count ~0)
    let mut rp = vec![0f32; bh];
    for y in 0..bh { let mut s = 0.0f64; for x in 0..bw { s += pr.t[y * bw + x] as f64 } rp[y] = (s / bw as f64 / 65535.0) as f32 }
    let rs = gauss(&rp, f64::max(1.5, bh as f64 * 0.006));
    let flo = percentile32(&rs, 0.4);
    let wts: Vec<f32> = (0..bh).map(|y| f64::max(0.0, rs[y] as f64 - flo) as f32).collect();
    let mut res = detect_lanes(&pr.t, bw, bh, "bright", n_lanes, &DetectOpts { rows: None, weights: Some(&wts) })?;
    res.pol = pol;
    res.lanes = res.lanes.iter().map(|l| Lane { x: js_round((l.x + pr.x0 as f64) * f), w: js_round(l.w * f) }).collect();
    res.y0 = js_round((res.y0 + pr.y0 as f64) * f);
    res.y1 = f64::min(h as f64, js_round((res.y1 + pr.y0 as f64) * f));
    res.pitch *= f;
    Ok(res)
}

/* bands */

/// One lane's signal down its length. `base`, `corr` and `sm` are filled by `prep_profile`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LaneProfile {
    pub y0: f64,
    pub n: usize,
    #[serde(serialize_with = "ser_f32")]
    pub raw: Vec<f32>,
    pub cw: usize,
    pub x0: f64,
    pub x1: f64,
    #[serde(serialize_with = "ser_f32")]
    pub base: Vec<f32>,
    #[serde(serialize_with = "ser_f32")]
    pub corr: Vec<f32>,
    #[serde(serialize_with = "ser_f32")]
    pub sm: Vec<f32>,
}
/// The box of a lane for `lane_profile`: x and width across, y0 and y1 down.
#[derive(Debug, Clone, Copy)]
pub struct LaneBox { pub x: f64, pub w: f64, pub y0: f64, pub y1: f64 }

/// The signal down the middle of a lane: for each row, the mean of the middle half (by brightness) of the lane's pixels, 0..1.
pub fn lane_profile(g: &[u16], w: usize, h: usize, pol: &str, lane: LaneBox) -> LaneProfile {
    let x0 = clamp_n(js_round(lane.x + lane.w * 0.2), 0.0, w as f64 - 1.0);
    let x1 = clamp_n(js_round(lane.x + lane.w * 0.8), x0 + 1.0, w as f64);
    let y0 = clamp_n(js_round(lane.y0), 0.0, h as f64 - 1.0);
    let y1 = clamp_n(js_round(lane.y1), y0 + 1.0, h as f64);
    let n = (y1 - y0) as usize;
    let cw = (x1 - x0) as usize;
    let mut raw = vec![0f32; n];
    let mut buf = vec![0f32; cw];
    let lo = (cw as f64 * 0.25).floor() as usize;
    let hi = usize::max(lo + 1, (cw as f64 * 0.75).ceil() as usize);
    for y in 0..n {
        let o = (y + y0 as usize) * w;
        for x in 0..cw { buf[x] = g[o + x0 as usize + x] as f32 }
        sort32(&mut buf);
        let mut s = 0.0f64;
        for i in lo..hi { s += buf[i] as f64 }
        s /= (hi - lo) as f64;
        raw[y] = (if pol == "dark" { 1.0 - s / 65535.0 } else { s / 65535.0 }) as f32;
    }
    LaneProfile { y0, n, raw, cw, x0, x1, base: vec![], corr: vec![], sm: vec![] }
}
/// Fills `base` (the baseline, unless `do_base` is false), `corr` (signal above it) and `sm` (smoothed) of a lane profile.
pub fn prep_profile(mut prof: LaneProfile, baseline_pct: f64, do_base: bool) -> LaneProfile {
    let n = prof.n;
    let r = f64::max(2.0, js_round(n as f64 * baseline_pct * 0.5));
    let base = if do_base { baseline(&prof.raw, r) } else { vec![0f32; n] };
    let corr: Vec<f32> = (0..n).map(|i| f64::max(0.0, prof.raw[i] as f64 - base[i] as f64) as f32).collect();
    prof.sm = gauss(&corr, f64::max(1.0, n as f64 * 0.004));
    prof.base = base;
    prof.corr = corr;
    prof
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Peak { pub i: usize, pub prom: f64, pub base: f64 }
/// Local maxima with their prominence (height above the higher of the two valleys on either side) and that valley level.
pub fn peaks(c: &[f32]) -> Vec<Peak> {
    let n = c.len();
    let mut res = Vec::new();
    if n < 3 { return res }
    for i in 1..n - 1 {
        if c[i] > c[i - 1] && c[i] >= c[i + 1] {
            let mut j = i as i64 - 1;
            let mut min_l = c[i];
            while j >= 0 && c[j as usize] <= c[i] { if c[j as usize] < min_l { min_l = c[j as usize] } j -= 1 }
            let mut k = i + 1;
            let mut min_r = c[i];
            while k < n && c[k] <= c[i] { if c[k] < min_r { min_r = c[k] } k += 1 }
            let hi = f32::max(min_l, min_r) as f64;
            res.push(Peak { i, prom: c[i] as f64 - hi, base: hi });
        }
    }
    res
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BandStats { pub area: f64, pub peak: f64, pub yc: f64 }
/// Area, peak height and centre row of the signal between two rows of a prepared lane profile.
pub fn band_stats(prof: &LaneProfile, y0: f64, y1: f64) -> BandStats {
    let a = clamp_n(js_round(y0 - prof.y0), 0.0, prof.n as f64 - 1.0);
    let b = clamp_n(js_round(y1 - prof.y0), a + 1.0, prof.n as f64);
    let (mut area, mut pk) = (0.0f64, 0.0f64);
    let mut pi = a;
    let mut i = a;
    while i < b {
        let c = prof.corr[i as usize] as f64;
        area += c;
        if c > pk { pk = c; pi = i }
        i += 1.0;
    }
    BandStats { area: area * prof.cw as f64 * 65535.0, peak: pk, yc: prof.y0 + pi + 0.5 }
}

/// The thin-feature map of a picture (`features`): `t` is W x H, 0..1.5, `a` the shrunk picture, `f` the shrink factor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Features {
    #[serde(rename = "T", serialize_with = "ser_f32")]
    pub t: Vec<f32>,
    #[serde(rename = "W")]
    pub w: usize,
    #[serde(rename = "H")]
    pub h: usize,
    pub f: usize,
    #[serde(serialize_with = "ser_f32")]
    pub a: Vec<f32>,
}

/// Is there a thin, lane-wide feature (a band) in these rows of this lane?
pub fn thin_feature_at(feat: &Features, prof: &LaneProfile, y0: f64, y1: f64) -> bool {
    let f = feat.f as f64;
    let xa = f64::max(0.0, (prof.x0 / f).floor()) as i64;
    let xb = f64::min(feat.w as f64 - 1.0, (prof.x1 / f).ceil()) as i64;
    let ya = f64::max(0.0, (y0 / f).floor() - 1.0) as i64;
    let yb = f64::min(feat.h as f64 - 1.0, (y1 / f).ceil() + 1.0) as i64;
    let mut best = 0.0f64;
    let mut y = ya;
    while y <= yb {
        let mut s = 0.0f64;
        let mut x = xa;
        while x <= xb { s += feat.t[y as usize * feat.w + x as usize] as f64; x += 1 }
        s /= f64::max(1.0, (xb - xa + 1) as f64);
        if s > best { best = s }
        y += 1;
    }
    best >= 0.1
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Band { pub y0: f64, pub y1: f64, pub yc: f64, pub peak: f64, pub area: f64 }

/// Bands read from the thin-feature map: one profile per lane down its core, peaks with enough prominence, extents from where the
/// profile falls to half the peak. Faint and thin bands that the plain profile loses in haze show up here. `sens` is 0..100.
pub fn find_bands_t(profs: &[LaneProfile], sens: f64, feat: &Features) -> Vec<Vec<Band>> {
    let abs_min = 0.015 + 0.12 * (1.0 - sens / 100.0).powf(1.5);
    let f = feat.f as f64;
    profs.iter().map(|prof| {
        let xa = f64::max(0.0, ((prof.x0 + (prof.x1 - prof.x0) * 0.1) / f).floor()) as i64;
        let xb = f64::min(feat.w as f64 - 1.0, ((prof.x1 - (prof.x1 - prof.x0) * 0.1) / f).ceil()) as i64;
        let ya = f64::max(0.0, (prof.y0 / f).floor()) as i64;
        let yb = f64::min(feat.h as f64, ((prof.y0 + prof.n as f64) / f).ceil()) as i64;
        if yb - ya < 6 || xb <= xa { return vec![] }
        let n = (yb - ya) as usize;
        let mut tp = vec![0f32; n];
        for y in 0..n { let mut s = 0.0f64; for x in xa..=xb { s += feat.t[(y + ya as usize) * feat.w + x as usize] as f64 } tp[y] = (s / (xb - xa + 1) as f64) as f32 }
        let c = gauss(&tp, 0.7);
        let dif: Vec<f32> = (0..n - 1).map(|i| (tp[i + 1] as f64 - tp[i] as f64).abs() as f32).collect();
        let noise = median32(&dif) * 1.4826 / std::f64::consts::SQRT_2;
        let thr = f64::max(abs_min, 5.0 * noise);
        let mut out = Vec::new();
        for p in peaks(&c) {
            if p.prom < thr { continue }
            let lvl = p.base + 0.5 * p.prom;
            let (mut l, mut r) = (p.i, p.i);
            while l > 0 && c[l] as f64 > lvl { l -= 1 }
            while r < n - 1 && c[r] as f64 > lvl { r += 1 }
            let y0 = f64::max(prof.y0, (ya as f64 + l as f64) * f);
            let y1 = f64::min(prof.y0 + prof.n as f64, (ya as f64 + r as f64 + 1.0) * f);
            if y1 - y0 < 2.0 { continue }
            let st = band_stats(prof, y0, y1);
            out.push(Band { y0, y1, yc: (ya as f64 + p.i as f64 + 0.5) * f, peak: st.peak, area: st.area });
        }
        out
    }).collect()
}

/// Bands of every prepared lane profile. `sens` is 0..100; with `feat` (the output of `features`), a peak with no thin feature under it is dropped as haze, an edge or dust.
pub fn find_bands(profs: &[LaneProfile], sens: f64, feat: Option<&Features>) -> Vec<Vec<Band>> {
    let frac = 0.30 * (1.0 - sens / 100.0).powf(1.3) + 0.012;
    let p99: Vec<f64> = profs.iter().map(|p| percentile32(&p.sm, 0.995)).filter(|v| *v > 0.0).collect();
    let ref_ = if !p99.is_empty() { median(&p99) } else { 0.0 };
    profs.iter().map(|prof| {
        let c = &prof.sm;
        let n = prof.n;
        if n < 12 { return vec![] }
        let med = median32(c);
        let mad = median(&c.iter().map(|v| (*v as f64 - med).abs()).collect::<Vec<_>>()) * 1.4826;
        let thr = f64::max(f64::max(frac * ref_, 5.0 * mad), 0.004);
        let mut out = Vec::new();
        for p in peaks(c) {
            if p.prom < thr { continue }
            let lvl = p.base + 0.2 * p.prom;
            let (mut l, mut r) = (p.i, p.i);
            let cp = c[p.i] as f64;
            while l > 0 && c[l] as f64 > lvl && !(c[l - 1] > c[l] && (c[l] as f64) < cp * 0.6) { l -= 1 }
            while r < n - 1 && c[r] as f64 > lvl && !(c[r + 1] > c[r] && (c[r] as f64) < cp * 0.6) { r += 1 }
            if r - l < 3 { l = p.i.saturating_sub(2); r = (n - 1).min(p.i + 2) }
            let y0 = prof.y0 + l as f64;
            let y1 = prof.y0 + r as f64 + 1.0;
            if let Some(ft) = feat { if !thin_feature_at(ft, prof, y0, y1) { continue } }     // haze, an edge or dust, not a band
            let st = band_stats(prof, y0, y1);
            out.push(Band { y0, y1, yc: prof.y0 + p.i as f64 + 0.5, peak: st.peak, area: st.area });
        }
        out
    }).collect()
}

/* ===== lane finding, second version ===== */

/// A 1-D minimum or maximum filter of width `k`, along rows (`vertical` false) or columns.
pub fn filt1(a: &[f32], w: usize, h: usize, k: usize, is_min: bool, vertical: bool) -> Vec<f32> {
    let r = (k - 1) >> 1;
    let mut out = vec![0f32; a.len()];
    let better = |v: f32, m: f32| if is_min { v < m } else { v > m };
    let init = if is_min { f32::INFINITY } else { f32::NEG_INFINITY };
    if !vertical {
        for y in 0..h {
            let o = y * w;
            for x in 0..w {
                let mut m = init;
                for i in x.saturating_sub(r)..=(w - 1).min(x + r) { let v = a[o + i]; if better(v, m) { m = v } }
                out[o + x] = m;
            }
        }
    } else {
        for x in 0..w { for y in 0..h {
            let mut m = init;
            for j in y.saturating_sub(r)..=(h - 1).min(y + r) { let v = a[j * w + x]; if better(v, m) { m = v } }
            out[y * w + x] = m;
        } }
    }
    out
}
fn odd(n: f64) -> usize { let n = f64::max(3.0, js_round(n)) as usize; if n % 2 == 1 { n } else { n + 1 } }

/// Features: bands, wells and dust-free structure of the right shape, 0..1.5, and the shrink factor. A vertical top-hat keeps what is
/// thinner than a band is tall; a short horizontal opening drops dust.
pub fn features(g: &[u16], w: usize, h: usize, pol: &str) -> Features {
    let f = usize::max(1, js_round(usize::max(w, h) as f64 / 700.0) as usize);
    let d = box_down(g, w, h, f, pol);
    let (ww, hh) = (d.w, d.h);
    let a = d.a;
    let kv = odd(0.05 * hh as f64);
    let open = filt1(&filt1(&a, ww, hh, kv, true, true), ww, hh, kv, false, true);
    let t: Vec<f32> = (0..ww * hh).map(|i| f64::max(0.0, a[i] as f64 - open[i] as f64) as f32).collect();
    let lh = odd(f64::max(5.0, 0.012 * ww as f64));
    let mut t2 = filt1(&filt1(&t, ww, hh, lh, true, false), ww, hh, lh, false, false);
    let hi = f64::max(1e-4, if t2.len() > 150000 { percentile(&t2.iter().enumerate().filter(|(i, _)| i % 5 == 0).map(|(_, v)| *v as f64).collect::<Vec<_>>(), 0.995) } else { percentile32(&t2, 0.995) });
    for v in t2.iter_mut() { *v = f64::min(1.5, *v as f64 / hi) as f32 }
    Features { t: t2, w: ww, h: hh, f, a }
}
/// The mean of the feature map down rows y0..y1, for each column.
pub fn col_sum(t: &[f32], w: usize, h: usize, y0: i64, y1: i64) -> Vec<f32> {
    let mut p = vec![0f32; w];
    let y0 = y0.max(0);
    let y1 = y1.min(h as i64);
    let mut y = y0;
    while y < y1 {
        let o = y as usize * w;
        for x in 0..w { p[x] = (p[x] as f64 + t[o + x] as f64) as f32 }
        y += 1;
    }
    let n = i64::max(1, y1 - y0) as f64;
    for v in p.iter_mut() { *v = (*v as f64 / n) as f32 }
    p
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PeriodScore { pub s: f64, pub lag: f64 }
/// How well a profile repeats with a period near `p0` (0..1), and the lag that fits best.
pub fn period_score(prof: &[f32], p0: f64) -> PeriodScore {
    let n = prof.len();
    let hp = gauss(prof, 1.0);
    let lo = gauss(prof, p0 * 1.5);
    let mut d = vec![0f32; n];
    let mut e0 = 0.0f64;
    for i in 0..n { d[i] = (hp[i] as f64 - lo[i] as f64) as f32; e0 += d[i] as f64 * d[i] as f64 }
    if e0 <= 1e-9 { return PeriodScore { s: 0.0, lag: p0 } }
    let (mut best, mut bl) = (-1.0f64, p0);
    let mut l = js_round(p0 * 0.88);
    while l <= js_round(p0 * 1.12) {
        let mut s = 0.0f64;
        let li = l as usize;
        for i in 0..n.saturating_sub(li) { s += d[i] as f64 * d[i + li] as f64 }
        s /= e0;
        if s > best { best = s; bl = l }
        l += 1.0;
    }
    PeriodScore { s: best, lag: bl }
}
/// How far the lanes lean from vertical, in degrees (positive = the lane tops lean right): the angle at which the column sums of
/// the thin-feature map are sharpest. Rows `ya`..`yb` only (the lane area).
pub fn estimate_skew(feat: &Features, ya: i64, yb: i64) -> f64 {
    let w = feat.w;
    let ya = ya.max(0);
    let yb = yb.min(feat.h as i64);
    if yb - ya < 20 { return 0.0 }
    let mid = (ya + yb) as f64 / 2.0;
    let (mut best, mut ba) = (-1.0f64, 0.0f64);
    let mut a = -4.0f64;
    while a <= 4.001 {
        let t = (a * std::f64::consts::PI / 180.0).tan();
        let mut col = vec![0f32; w];
        let mut y = ya;
        while y < yb {
            let sx = -(y as f64 - mid) * t;
            let o = y as usize * w;
            for x in 0..w {
                let xx = js_round(x as f64 + sx);
                if xx >= 0.0 && xx < w as f64 { col[x] = (col[x] as f64 + feat.t[o + xx as usize] as f64) as f32 }
            }
            y += 2;
        }
        let mut sc = 0.0f64;
        for x in 0..w { sc += col[x] as f64 * col[x] as f64 }
        if sc > best { best = sc; ba = a }
        a += 0.25;
    }
    ba
}

/// A column span of full-resolution pixels, for `gel_bottom`.
#[derive(Debug, Clone, Copy)]
pub struct ColSpan { pub x0: f64, pub x1: f64 }
fn to_int(v: f64) -> i64 { if v.is_finite() { v.trunc() as i64 } else { 0 } }

/// Where the gel ends, going down the lanes: the lowest clear step in the lanes' average brightness (the gel's edge, or the blank frame
/// under it). `top` and `from` are rows to look below. Returns a row.
pub fn gel_bottom(g: &[u16], w: usize, h: usize, cols: &[ColSpan], top: f64, from: f64) -> f64 {
    let mut m = vec![0f32; h];
    for y in 0..h {
        let (mut s, mut n) = (0.0f64, 0.0f64);
        let o = y * w;
        for c in cols {
            let mut x = to_int(c.x0).max(0);
            while x < (w as i64).min(to_int(c.x1)) { s += g[o + x as usize] as f64; n += 1.0; x += 2 }
        }
        m[y] = (if n != 0.0 { s / n } else { 0.0 }) as f32;
    }
    let sm = gauss(&m, f64::max(1.5, h as f64 * 0.004));
    let wd = usize::max(5, js_round(h as f64 * 0.05) as usize);
    let gap = usize::max(2, js_round(h as f64 * 0.006) as usize);
    // a step in the level: the middle values of the stretch just below against the stretch just above. Middle values (not averages), so a
    // narrow band, which comes and goes, does not count as an edge, while the gel's end, which stays changed, does.
    let med = |from0: usize, n: usize| -> f64 {
        let mut a: Vec<f64> = sm[from0.min(h)..(from0 + n).min(h)].iter().map(|v| *v as f64).collect();
        a.sort_by(cmp);
        if a.is_empty() { f64::NAN } else { a[a.len() >> 1] }
    };
    let mut e = vec![0f32; h];
    let mut y = wd + gap;
    while y + wd + gap < h { e[y] = (med(y + gap, wd) - med(y - gap - wd, wd)).abs() as f32; y += 1 }
    let lo = usize::max(wd + gap, js_round(top).max(0.0) as usize);
    let end = h.saturating_sub(wd + gap);
    let mut seg: Vec<f64> = if lo < end { e[lo..end].iter().map(|v| *v as f64).collect() } else { vec![] };
    seg.sort_by(cmp);
    if seg.len() < 8 { return h as f64 - js_round(h as f64 * 0.03) }
    let med0 = seg[seg.len() >> 1];
    let tail = &sm[lo.min(h)..];
    let range = f64::max(1.0, percentile32(tail, 0.99) - percentile32(tail, 0.01));
    let start = (lo as f64).max(js_round(from));
    let mut mx = 0.0f64;
    let mut y = start;
    while y < end as f64 { if e[y as usize] as f64 > mx { mx = e[y as usize] as f64 } y += 1.0 }
    let thr = f64::max(f64::max(0.4 * mx, 6.0 * med0), 0.04 * range);
    let mut found: i64 = -1;
    let mut y = start;
    while y < end as f64 {
        let yi = y as usize;
        if e[yi] as f64 >= thr && e[yi] >= e[yi - 1] && e[yi] >= e[yi + 1] { found = yi as i64 }      // the lowest clear edge
        y += 1.0;
    }
    if found >= 0 {          // the level step is a plateau of equal values: put the edge where the brightness changes fastest
        let (mut best, mut bg) = (found, 0.0f64);
        let mut y = i64::max(2, found - wd as i64);
        while y <= i64::min(h as i64 - 3, found + wd as i64) {
            let d = (sm[(y + 2) as usize] as f64 - sm[(y - 2) as usize] as f64).abs();
            if d > bg { bg = d; best = y }
            y += 1;
        }
        return f64::max(from, best as f64 - js_round(h as f64 * 0.008));
    }
    h as f64 - js_round(h as f64 * 0.03)
}

/// The feature-based lane finder: a comb fitted to the column profile of the thin-feature map and, when a row of wells is visible,
/// to the wells too (so empty lanes count). `n_lanes` = 0 means automatic.
pub fn detect_lanes_v2(g: &[u16], w: usize, h: usize, pol: &str, n_lanes: f64) -> LaneResult {
    let pol: String = if pol == "auto" || pol.is_empty() { auto_polarity(g, w, h).to_string() } else { pol.to_string() };
    let feat = features(g, w, h, &pol);
    let (t, ww, hh, f) = (&feat.t, feat.w, feat.h, feat.f as f64);
    let wf = ww as f64;
    let mut out = LaneResult { pol: pol.clone(), lanes: vec![], y0: 0.0, y1: h as f64, pitch: 0.0, n: 0.0, note: String::new(), angle: None, wells: None };
    let prof = col_sum(t, ww, hh, 0, hh as i64);
    let sm = gauss(&prof, f64::max(1.2, wf * 0.004));
    // The wells, when a row of them is visible, are the most reliable thing to read the lane spacing from: look at thin strips near the top
    // and keep the one whose profile repeats most regularly. Otherwise the spacing comes from the bands themselves.
    let mut wells: Option<(i64, f64)> = None;
    let mut pitch0 = 0.0f64;
    let sh = i64::max(2, js_round(hh as f64 * 0.012) as i64);
    let min_lag = f64::max(6.0, js_round(wf * 0.012)) as usize;
    let max_lag = js_round(wf * 0.22) as usize;
    let repeat = |strip: &[f32]| -> (f64, f64) {          // first strong repeat of a profile: (strength 0..1, lag)
        let n = strip.len();
        let hp = gauss(strip, 1.0);
        let lo = gauss(strip, wf * 0.05);
        let mut d = vec![0f32; n];
        let mut e0 = 0.0f64;
        for i in 0..n { d[i] = (hp[i] as f64 - lo[i] as f64) as f32; e0 += d[i] as f64 * d[i] as f64 }
        if e0 <= 1e-9 { return (0.0, 0.0) }
        let mut ac = vec![0f32; max_lag + 2];
        for l in 2..=max_lag + 1 {
            let mut tt = 0.0f64;
            for i in 0..n.saturating_sub(l) { tt += d[i] as f64 * d[i + l] as f64 }
            ac[l] = (tt / e0) as f32;
        }
        let mut best = 0.0f64;
        for l in min_lag..=max_lag { if ac[l] as f64 > best { best = ac[l] as f64 } }
        for l in min_lag..max_lag {
            if ac[l] > ac[l - 1] && ac[l] >= ac[l + 1] && ac[l] as f64 >= 0.6 * best { return (ac[l] as f64, l as f64) }
        }
        (0.0, 0.0)
    };
    let mut wells_top: i64 = -1;          // where the TOP-most strongly repeating strip ends (a row of bands lower down can repeat as well; the lanes start under the first row)
    {
        let (mut best, mut by, mut bl) = (0.0f64, -1i64, 0.0f64);
        let mut cands: Vec<(i64, f64)> = Vec::new();
        let mut y = js_round(hh as f64 * 0.01) as i64;
        while (y as f64) < hh as f64 * 0.4 {
            let r = repeat(&col_sum(t, ww, hh, y, y + sh));
            cands.push((y, r.0));
            if r.0 > best { best = r.0; by = y; bl = r.1 }
            y += i64::max(1, sh >> 1);
        }
        if best > 0.3 && by >= 0 {
            wells = Some((by, best));
            pitch0 = bl;
            let k = cands.iter().position(|c| c.1 >= f64::max(0.25, 0.4 * best)).unwrap();
            let c0 = cands[k];
            let mut last = c0.0;
            let mut j = k + 1;
            while j < cands.len() && cands[j].1 >= 0.45 * c0.1 { last = cands[j].0; j += 1 }
            wells_top = last + sh;
        }
    }
    if pitch0 == 0.0 {
        if n_lanes >= 2.0 {
            let lo = percentile32(&sm, 0.02);
            let (mut first, mut last) = (0i64, ww as i64 - 1);
            let thr = lo + 0.2 * (percentile32(&sm, 0.99) - lo);
            while first < ww as i64 - 1 && (sm[first as usize] as f64) < thr { first += 1 }
            while last > 0 && (sm[last as usize] as f64) < thr { last -= 1 }
            pitch0 = if (last - first) as f64 > wf * 0.2 { (last - first) as f64 / f64::max(1.0, n_lanes - 1.0) } else { wf / (n_lanes + 0.5) };
        } else {
            let ac = autocorr_pitch(&sm);
            pitch0 = match ac { Some(a) => a.pitch as f64, None => wf / 8.0 };
        }
    }
    // combined evidence along x
    let norm = |v: &[f32]| -> Vec<f32> { let m = f64::max(1e-6, percentile32(v, 0.995)); v.iter().map(|x| (*x as f64 / m) as f32).collect() };
    let mut ev = norm(&sm);
    if let Some((wy, _)) = wells {
        let ws = gauss(&col_sum(t, ww, hh, wy, wy + sh), f64::max(1.2, wf * 0.004));
        let wn = norm(&ws);
        ev = ev.iter().enumerate().map(|(i, v)| (*v as f64 + wn[i] as f64) as f32).collect();
    }
    // extents of the lane field
    let evs = gauss(&ev, pitch0 * 0.6);
    let top = percentile32(&evs, 0.98);
    let lowv = percentile32(&evs, 0.05);
    let thr = lowv + 0.22 * (top - lowv);
    let (mut x0, mut x1) = (0i64, ww as i64 - 1);
    while x0 < ww as i64 - 1 && (evs[x0 as usize] as f64) < thr { x0 += 1 }
    while x1 > 0 && (evs[x1 as usize] as f64) < thr { x1 -= 1 }
    let mut n = if n_lanes >= 1.0 { n_lanes } else { f64::max(1.0, js_round((x1 - x0) as f64 / pitch0)) };
    let ev_g = gauss(&ev, f64::max(1.2, pitch0 * 0.04));
    let mut centres: Vec<f64> = Vec::new();
    let mut pitch = pitch0;
    if n_lanes >= 2.0 {
        let fit = comb_fit(&ev_g, n, pitch0 * 0.5, pitch0 * 1.6, Some(1500.0));
        pitch = fit.pitch;
        let mut k = 0.0;
        while k < n { centres.push(fit.first + k * pitch); k += 1.0 }
    } else if n_lanes == 1.0 {
        centres = vec![local_max(&ev_g, 0, ww as i64 - 1).i as f64];
    } else {
        // fit one lattice with room to spare, then drop the lattice points at either end that carry no signal
        let room = n + 1.0;
        let fit = comb_fit(&ev_g, room, pitch0 * 0.9, f64::min(pitch0 * 1.1, (wf - 1.0) / f64::max(1.0, room - 1.0)), Some(1500.0));
        pitch = fit.pitch;
        let (mut pts, mut val) = (Vec::new(), Vec::new());
        let mut k = 0.0;
        while k < room {
            let c = fit.first + k * pitch;
            pts.push(c);
            val.push(if c < -pitch * 0.3 || c > wf - 1.0 + pitch * 0.3 { 0.0 } else { local_max(&ev_g, js_round(c - pitch * 0.22) as i64, js_round(c + pitch * 0.22) as i64).v });
            k += 1.0;
        }
        let ref_ = percentile(&val, 0.75);
        let keep: Vec<bool> = val.iter().map(|v| *v >= 0.3 * ref_).collect();
        let (mut i0, mut i1) = (0usize, room as usize - 1);
        while i0 < i1 && !keep[i0] { i0 += 1 }
        while i1 > i0 && !keep[i1] { i1 -= 1 }
        for k in i0..=i1 { centres.push(pts[k]) }
        n = centres.len() as f64;
    }
    let wd = f64::max(3.0, pitch * 0.72);
    // vertical extent: below the wells, down to the last rows with band-like signal in the lanes. A row that is "on" across nearly the whole
    // width is the edge of the gel (or a ruler), not bands, so it never counts.
    let hw = f64::max(1.0, js_round(pitch * 0.2));
    let mut row_sig = vec![0f32; hh];
    let xa = f64::max(0.0, js_round(x0 as f64 - pitch)) as i64;
    let xb = f64::min(wf - 1.0, js_round(x1 as f64 + pitch)) as i64;
    for y in 0..hh {
        let (mut s, mut on) = (0.0f64, 0.0f64);
        for x in xa..=xb { if t[y * ww + x as usize] as f64 > 0.18 { on += 1.0 } }
        let edge = on > 0.88 * (xb - xa + 1) as f64;
        for &c in &centres {
            let mut x = js_round(c - hw);
            while x <= js_round(c + hw) { if x >= 0.0 && x < wf { s += t[y * ww + x as usize] as f64 } x += 1.0 }
        }
        row_sig[y] = if edge { 0.0 } else { (s / (centres.len() as f64 * (2.0 * hw + 1.0))) as f32 };
    }
    let rs = gauss(&row_sig, f64::max(1.0, hh as f64 * 0.004));
    let mut ya: i64 = match wells { Some((wy, _)) => js_round(wy as f64 + sh as f64 * 2.8) as i64, None => 0 };
    let yb: i64;
    let rmax = percentile32(&rs[(ya.min(hh as i64 - 2)).max(0) as usize..], 0.995);
    let rthr = f64::max(0.1 * rmax, 0.015);       // the wells do not set the scale
    let rsv = |i: i64| -> f64 { at(&rs, i) };
    if wells.is_none() { while ya < hh as i64 - 1 && rsv(ya) < rthr { ya += 1 } }
    {   // rows with signal, chained downward from the first one: a long empty stretch ends the lanes (below it is the gel's edge or noise)
        let gap_max = js_round(hh as f64 * 0.15) as i64;
        let mut first = ya;
        while first < hh as i64 - 1 && rsv(first) < rthr { first += 1 }
        let mut last = first;
        let mut y = first;
        while y < hh as i64 { if rsv(y) >= rthr { last = y } else if y - last > gap_max { break } y += 1 }
        yb = i64::max(last, ya + 2);
    }
    let pad = js_round(hh as f64 * 0.025);
    out.lanes = centres.iter().map(|c| Lane { x: js_round((c - wd / 2.0) * f), w: js_round(wd * f) }).collect();
    let mut y_top = ya as f64 - if wells.is_some() { 0.0 } else { pad };
    if wells_top >= 0 { y_top = f64::min(y_top, js_round(wells_top as f64 + sh as f64 * 0.8)) }
    out.y0 = f64::max(0.0, js_round(y_top * f));
    out.y1 = f64::min(h as f64, js_round((yb as f64 + pad) * f));
    out.pitch = pitch * f;
    out.n = n;
    // the lanes run the whole length of the gel, not only as far as the last band that stood out
    let cols: Vec<ColSpan> = centres.iter().map(|c| ColSpan { x0: (c - hw * 0.7) * f, x1: (c + hw * 0.7) * f }).collect();
    out.y1 = f64::max(out.y1, f64::min(h as f64, js_round(gel_bottom(g, w, h, &cols, out.y0, out.y1))));
    out.angle = Some(estimate_skew(&feat, ya, yb));
    out.note = if wells.is_some() { "wells found".into() } else { "no wells seen".into() };
    out.wells = Some(wells.map(|(wy, score)| Wells { y: js_round(wy as f64 * f), score }));
    out
}

/// The lane finder the tool uses: the feature-based comb fit, and the older profile fit when that finds fewer than two lanes.
pub fn detect_lanes_robust(g: &[u16], w: usize, h: usize, pol: &str, n_lanes: f64) -> Result<LaneResult, String> {
    let pol: String = if pol == "auto" || pol.is_empty() { auto_polarity(g, w, h).to_string() } else { pol.to_string() };
    let r = detect_lanes_v2(g, w, h, &pol, n_lanes);
    if r.n >= 2.0 && n_lanes != 1.0 { return Ok(r) }
    let mut l = detect_lanes_legacy(g, w, h, &pol, n_lanes)?;
    if l.n >= r.n { l.note.push_str(" (profile fit)"); return Ok(l) }
    Ok(r)
}

/* size standards: working out how big a band is from the markers beside it */

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProteinLadder { pub id: &'static str, pub name: &'static str, pub sizes: Vec<f64>, pub source: &'static str }
/// Protein standards, in kDa from the top of the gel down, as the makers print them. Check them against the sheet for your lot, or choose Custom.
pub fn protein_ladders() -> Vec<ProteinLadder> {
    vec![
        ProteinLadder { id: "thermo-pagerul-prestained", name: "Thermo PageRuler Prestained (10–180 kDa)", sizes: vec![180.0, 130.0, 100.0, 70.0, 55.0, 40.0, 35.0, 25.0, 15.0, 10.0], source: "Thermo Scientific PageRuler Prestained Protein Ladder product information, Pub. No. MAN0011772 Rev. C.00 (catalog 26616, 26617, 26618): ten proteins, 10 to 180 kDa; sizes are the apparent weights the sheet prints for Tris-Glycine gels (other gel and buffer systems print different apparent weights, e.g. 140 and 115 on Bis-Tris); compared on 2026-11-18" },
        ProteinLadder { id: "thermo-pagerul-plus", name: "Thermo PageRuler Plus Prestained (10–250 kDa)", sizes: vec![250.0, 130.0, 100.0, 70.0, 55.0, 35.0, 25.0, 15.0, 10.0], source: "Thermo Scientific PageRuler Plus Prestained Protein Ladder product information, Pub. No. MAN0011773 Rev. C.01 (catalog 26619, 26620, 26621): nine proteins, 10 to 250 kDa, reference bands at about 70 and 25 kDa (orange) and 10 kDa (green); sizes are the apparent weights the sheet prints for Tris-Glycine gels (other systems print different apparent weights, e.g. 185 and 115 on Bis-Tris); compared on 2026-11-18" },
        ProteinLadder { id: "biorad-precision-plus", name: "Bio-Rad Precision Plus (10–250 kDa)", sizes: vec![250.0, 150.0, 100.0, 75.0, 50.0, 37.0, 25.0, 20.0, 15.0, 10.0], source: "Bio-Rad Precision Plus Protein Dual Color Standards instruction manual, bulletin 4110025 Rev C (catalog 161-0374), compared on 2026-11-21: ten bands 10, 15, 20, 25, 37, 50, 75, 100, 150 and 250 kD. Other versions of Precision Plus were not read" },
        ProteinLadder { id: "neb-color-prestained", name: "NEB Color Prestained Broad Range (10–250 kDa)", sizes: vec![250.0, 180.0, 130.0, 95.0, 72.0, 55.0, 43.0, 34.0, 26.0, 17.0, 10.0], source: "NEB Color Prestained Protein Standard, Broad Range (10-250 kDa) P7719, product page and its gel figure (neb.com), compared on 2026-11-21: 11 bands 250, 180, 130, 95, 72 (orange reference), 55, 43, 34, 26 (green reference), 17, 10. This replaces the older 11-245 kDa product" },
        ProteinLadder { id: "novex-sharp", name: "Invitrogen Novex Sharp (3.5–260 kDa)", sizes: vec![260.0, 160.0, 110.0, 80.0, 60.0, 50.0, 40.0, 30.0, 20.0, 15.0, 10.0, 3.5], source: "Invitrogen Novex Sharp Protein Standard user guide, Pub. No. MAN0005693 (LC5800.pps) Rev. date 25 May 2012 (catalog LC5800): 12 bands, 3.5 to 260 kDa, same estimates in NuPAGE, Tris-Glycine and Tricine gels (the 3.5 kDa band shows only on NuPAGE with MES buffer); compared on 2026-11-18" },
    ]
}

/// A marker: how far down the lane (`rf`, 0..1) and its size. A missing number is NaN.
#[derive(Debug, Clone, Copy)]
pub struct Marker { pub rf: f64, pub size: f64 }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SizeAt { pub size: f64, pub outside: bool }
/// Size from position. Between two markers the log of the size is taken to fall in a straight line with distance, which is how gels
/// behave; past the end markers the last stretch is carried on and the answer is flagged `outside`. None when fewer than two usable markers.
pub fn size_from_markers(markers: &[Marker], rfs: &[f64]) -> Option<Vec<SizeAt>> {
    let mut m: Vec<(f64, f64)> = markers.iter().filter(|x| x.rf.is_finite() && x.size > 0.0).map(|x| (x.rf, x.size.ln())).collect();
    m.sort_by(|a, b| cmp(&a.0, &b.0));
    // two markers at the same place cannot define a slope
    let pts: Vec<(f64, f64)> = m.iter().enumerate().filter(|(i, x)| *i == 0 || x.0 - m[i - 1].0 > 1e-6).map(|(_, x)| *x).collect();
    if pts.len() < 2 { return None }
    Some(rfs.iter().map(|&rf| {
        let mut i = 0;
        while i < pts.len() - 2 && rf > pts[i + 1].0 { i += 1 }
        let (a, b) = (pts[i], pts[i + 1]);
        let t = (rf - a.0) / (b.0 - a.0);
        SizeAt { size: (a.1 + t * (b.1 - a.1)).exp(), outside: rf < pts[0].0 - 1e-9 || rf > pts[pts.len() - 1].0 + 1e-9 }
    }).collect())
}

/// "250, 150 100" -> [250, 150, 100], largest first. Anything that is not a positive finite number is dropped.
pub fn parse_sizes(text: &str) -> Vec<f64> {
    let mut v: Vec<f64> = text.split(|c: char| is_js_space(c) || c == ',' || c == ';').map(js_number).filter(|n| *n > 0.0 && n.is_finite()).collect();
    v.sort_by(|a, b| cmp(b, a));
    v
}
