//! Sequence alignment: two sequences at a time (global, local, or "overlap" with free end gaps for reads against a reference),
//! several sequences at once (a star alignment around a chosen centre, or a guide tree with profile alignment), and the
//! differences from a reference. Port of `main:app/js/core/align.js`.
//!
//! Gaps: a gap of k bases costs `gap_open + (k - 1) * gap_extend`, the convention of EMBOSS needle and water. The defaults for
//! DNA are +5 / -4 with open 10, extend 0.5; for protein BLOSUM62 with open 10, extend 0.5. Ranges are half-open and 0-based;
//! `a_from..a_to` is the part of `a` that is aligned.
//!
//! Letters are handled as Rust `char`s (the JS counts UTF-16 units; the two agree for everything in the basic plane).

use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The most cells (rows x columns) a whole-matrix alignment may fill.
pub const MAX_CELLS: f64 = 64e6;
const NEG: f64 = -1e15;
const EXACT_CELLS: f64 = 3e6;
const BAND_SLACK: i64 = 40;
const MAX_BAND_CELLS: i64 = 120_000_000;
const MAX_PROGRESSIVE: usize = 40;
const PROGRESSIVE_MAX_LEN: usize = 1500;
const PROFILE_MAX_CELLS: f64 = 4e6;

// ── JavaScript number formatting: `numfmt`'s, under the names this group uses ──
pub(crate) mod jsnum {
    pub use crate::numfmt::{js_num as to_string, js_round as round, to_fixed};

    /// `n.toLocaleString('en-US')` for a whole number.
    pub fn group(n: i64) -> String {
        let s = n.unsigned_abs().to_string();
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(',') }
            out.push(c);
        }
        if n < 0 { format!("-{out}") } else { out }
    }
}

// ── scoring ──

/// How the ends of an alignment are treated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Global, Local, Overlap }

/// Which letters are being aligned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Molecule { Dna, Protein }

/// The alignment options. `Default` is the JS default: global, DNA, +5 / -4, gap open 10, extend 0.5.
#[derive(Clone, Debug)]
pub struct Options {
    pub mode: Mode,
    pub molecule: Molecule,
    pub match_score: f64,
    pub mismatch: f64,
    pub gap_open: f64,
    pub gap_extend: f64,
    /// Alignments with more cells than this are done in a band (default 3e6).
    pub exact_cells: Option<f64>,
    /// `false` turns the band off (the JS `band: false`).
    pub band: bool,
    /// The centre sequence of a star alignment; `None` picks one.
    pub center: Option<usize>,
}

impl Default for Options {
    fn default() -> Self {
        Options { mode: Mode::Global, molecule: Molecule::Dna, match_score: 5.0, mismatch: -4.0, gap_open: 10.0, gap_extend: 0.5, exact_cells: None, band: true, center: None }
    }
}

impl Options {
    /// What `readAgainstReference` uses when no mode is given.
    pub fn overlap() -> Self { Options { mode: Mode::Overlap, ..Default::default() } }
}

struct Blosum { rows: HashMap<char, HashMap<char, f64>> }

fn blosum() -> &'static Blosum {
    static B: OnceLock<Blosum> = OnceLock::new();
    B.get_or_init(|| {
        let v: HashMap<String, HashMap<String, f64>> = serde_json::from_str(include_str!("../data/blosum62.json")).expect("blosum62.json");
        let rows = v.into_iter().map(|(k, r)| (k.chars().next().unwrap(), r.into_iter().map(|(c, x)| (c.chars().next().unwrap(), x)).collect())).collect();
        Blosum { rows }
    })
}

/// The letter-pair score for protein: BLOSUM62; a letter it does not list is scored as X.
fn protein_score(x: char, y: char) -> f64 {
    let b = blosum();
    let xx = b.rows[&'X'][&'X'];
    let row = b.rows.get(&x).unwrap_or(&b.rows[&'X']);
    *row.get(&y).unwrap_or(&xx)
}

fn iupac_set(c: char) -> Option<&'static str> {
    if c.is_ascii() { crate::dna::iupac(c as u8) } else { None }
}

/// Ambiguity codes score the average over the bases they stand for; N against anything scores 0.
fn dna_score(x: char, y: char, matchs: f64, mismatch: f64) -> f64 {
    let (sx, sy) = (iupac_set(x), iupac_set(y));
    if x == y && sx.is_some_and(|s| s.len() == 1) { return matchs }
    let (Some(sx), Some(sy)) = (sx, sy) else { return mismatch };
    if x == 'N' || y == 'N' { return 0.0 }
    let mut t = 0.0;
    for p in sx.chars() { for q in sy.chars() { t += if p == q { matchs } else { mismatch } } }
    t / (sx.len() * sy.len()) as f64
}

fn scorer(o: &Options) -> Box<dyn Fn(char, char) -> f64> {
    match o.molecule {
        Molecule::Protein => Box::new(protein_score),
        Molecule::Dna => { let (m, mm) = (o.match_score, o.mismatch); Box::new(move |x, y| dna_score(x, y, m, mm)) }
    }
}

fn letter_of(c: usize) -> char { if c < 26 { (65 + c as u8) as char } else if c == 26 { '*' } else { '?' } }
fn code_of(ch: char) -> usize { let c = ch as u32; if (65..=90).contains(&c) { (c - 65) as usize } else if ch == '*' { 26 } else { 27 } }

fn score_table(o: &Options) -> Vec<f64> {
    let f = scorer(o);
    let mut t = vec![0.0; 28 * 28];
    for x in 0..28 { for y in 0..28 { t[x * 28 + y] = f(letter_of(x), letter_of(y)) } }
    t
}

/// What a pairwise alignment returns. `a` and `b` are the gapped strings.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PairResult {
    pub score: f64,
    pub a: String,
    pub b: String,
    #[serde(rename = "aFrom")]
    pub a_from: usize,
    #[serde(rename = "aTo")]
    pub a_to: usize,
    #[serde(rename = "bFrom")]
    pub b_from: usize,
    #[serde(rename = "bTo")]
    pub b_to: usize,
    pub length: usize,
    pub gaps: usize,
    pub matches: usize,
    pub aligned: usize,
    pub identity: f64,
    /// Set (true) when the band was used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub banded: Option<bool>,
    /// Set by `read_against_reference`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reversed: Option<bool>,
}

struct Band { lo: Vec<i64>, hi: Vec<i64>, total: i64 }

/// The cells to fill: for each row i, columns lo[i]..=hi[i]; `None` when there are too few anchors to trust.
fn make_band(a: &[char], b: &[char], o: &Options) -> Option<Band> {
    let (n, m) = (a.len() as i64, b.len() as i64);
    let prot = o.molecule == Molecule::Protein;
    let k: i64 = if prot { 5 } else { 13 };
    if n < k * 4 || m < k * 4 { return None }
    let hashes = |s: &[char]| -> HashMap<u64, i64> {
        let mut out: HashMap<u64, i64> = HashMap::new();
        let (mut h, mut run) = (0u64, 0i64);
        for (i, &ch) in s.iter().enumerate() {
            let v: i64 = if prot { let c = ch as u32; if (65..=90).contains(&c) { (c - 65) as i64 } else { -1 } } else {
                match ch { 'A' => 0, 'C' => 1, 'G' => 2, 'T' => 3, _ => -1 }
            };
            if v < 0 { run = 0; h = 0; continue }
            h = if prot { (h * 32 + v as u64) % 33554432 } else { (h * 4 + v as u64) % 67108864 };
            run += 1;
            if run >= k {
                let p = i as i64 - k + 1;
                let val = if out.contains_key(&h) { -1 } else { p };
                out.insert(h, val);
            }
        }
        out
    };
    let hb = hashes(b);
    let ha = hashes(a);
    let mut pts: Vec<(i64, i64)> = Vec::new();
    for (h, &pa) in &ha {
        if pa < 0 { continue }
        if let Some(&pb) = hb.get(h) { if pb >= 0 { pts.push((pa, pb)) } }
    }
    if pts.len() < 3 { return None }
    pts.sort_by_key(|p| p.0);
    // the longest run of anchors whose positions increase in both sequences
    let mut tails: Vec<usize> = Vec::new();
    let mut prev = vec![-1i64; pts.len()];
    for t in 0..pts.len() {
        let (mut lo, mut hi) = (0usize, tails.len());
        while lo < hi { let mid = (lo + hi) >> 1; if pts[tails[mid]].1 < pts[t].1 { lo = mid + 1 } else { hi = mid } }
        if lo > 0 { prev[t] = tails[lo - 1] as i64 }
        if lo < tails.len() { tails[lo] = t } else { tails.push(t) }
    }
    let mut at: Vec<(i64, i64)> = Vec::new();
    let mut t = *tails.last().unwrap() as i64;
    while t >= 0 { at.push(pts[t as usize]); t = prev[t as usize]; }
    at.reverse();
    if at.len() < 3 { return None }
    // the range of diagonals (column - row) each row may use
    let nu = n as usize;
    let mut dlo = vec![1i64 << 30; nu + 1];
    let mut dhi = vec![-(1i64 << 30); nu + 1];
    let mut span = |r0: i64, r1: i64, d0: i64, d1: i64| {
        let (lo, hi) = (d0.min(d1), d0.max(d1));
        let mut r = r0.max(0);
        while r <= r1.min(n) { let ru = r as usize; if lo < dlo[ru] { dlo[ru] = lo } if hi > dhi[ru] { dhi[ru] = hi } r += 1 }
    };
    let global = o.mode == Mode::Global;
    let (first, last) = (at[0], at[at.len() - 1]);
    let (d_first, d_last) = (first.1 - first.0, last.1 - last.0);
    span(0, first.0, if global { 0 } else { d_first }, d_first);
    for t in 0..at.len() {
        let d = at[t].1 - at[t].0;
        span(at[t].0, at[t].0 + k, d, d);
        if t + 1 < at.len() { span(at[t].0 + k, at[t + 1].0, d, at[t + 1].1 - at[t + 1].0) }
    }
    span(last.0 + k, n, d_last, if global { m - n } else { d_last });
    let mut lo = vec![0i64; nu + 1];
    let mut hi = vec![0i64; nu + 1];
    let mut total = 0i64;
    for r in 0..=nu {
        let ri = r as i64;
        let mut l = ri + dlo[r] - BAND_SLACK;
        let mut h = ri + dhi[r] + BAND_SLACK;
        l = l.min(m).max(0);
        h = h.min(m).max(l);
        if global && r == nu { h = m }
        lo[r] = l; hi[r] = h; total += h - l + 1;
    }
    if total > MAX_BAND_CELLS { return None }
    Some(Band { lo, hi, total })
}

/// Gotoh over the cells of the band (or all of them when there is none); `None` if the band holds no alignment.
fn gotoh(a: &[char], b: &[char], o: &Options, band: Option<&Band>) -> Option<PairResult> {
    let (n, m) = (a.len(), b.len());
    let table = score_table(o);
    let ca: Vec<usize> = a.iter().map(|&c| code_of(c)).collect();
    let cb: Vec<usize> = b.iter().map(|&c| code_of(c)).collect();
    let (open, ext) = (o.gap_open, o.gap_extend);
    let local = o.mode == Mode::Local;
    let free = o.mode == Mode::Overlap;
    let (lo, hi, total): (Vec<i64>, Vec<i64>, i64) = match band {
        Some(bd) => (bd.lo.clone(), bd.hi.clone(), bd.total),
        None => (vec![0; n + 1], vec![m as i64; n + 1], ((n + 1) * (m + 1)) as i64),
    };
    let mut row_off = vec![0i64; n + 1];
    { let mut acc = 0i64; for r in 0..=n { row_off[r] = acc - lo[r]; acc += hi[r] - lo[r] + 1; } }
    // traceback bits per cell: 0-1 where M came from (0 start, 1 M, 2 X, 3 Y); 2-3 where X came from (0 M, 1 X, 2 Y); 4-5 where Y came from
    let mut tb = vec![0u8; total as usize];
    let w = m + 1;
    let (mut mp, mut xp, mut yp) = (vec![0f64; w], vec![0f64; w], vec![0f64; w]);
    let (mut mc, mut xc, mut yc) = (vec![0f64; w], vec![0f64; w], vec![0f64; w]);
    mp[0] = 0.0; xp[0] = NEG; yp[0] = NEG;
    {
        let mut j = lo[0].max(1);
        while j <= hi[0] {
            let ju = j as usize;
            mp[ju] = if local || free { 0.0 } else { NEG };
            xp[ju] = NEG;
            yp[ju] = if local || free { NEG } else { -(open + (j - 1) as f64 * ext) };
            j += 1;
        }
    }
    let (mut best, mut bi, mut bj, mut bs) = (NEG, 0usize, 0usize, 1u8);
    macro_rules! consider { ($v:expr, $i:expr, $j:expr, $s:expr) => { let v = $v; if v > best { best = v; bi = $i; bj = $j; bs = $s; } }; }
    for i in 1..=n {
        let (l, h, lp, hp, off) = (lo[i], hi[i], lo[i - 1], hi[i - 1], row_off[i]);
        let a_row = ca[i - 1] * 28;
        {
            let mut j = (l - 1).max(0);
            let e = (m as i64).min(h);
            while j <= e { if j < lp || j > hp { let ju = j as usize; mp[ju] = NEG; xp[ju] = NEG; yp[ju] = NEG } j += 1 }
        }
        if l > 0 { let lu = (l - 1) as usize; mc[lu] = NEG; xc[lu] = NEG; yc[lu] = NEG } else {
            mc[0] = if local || free { 0.0 } else { NEG };
            yc[0] = NEG;
            xc[0] = if local || free { NEG } else { -(open + (i - 1) as f64 * ext) };
        }
        let mut j = l.max(1);
        while j <= h {
            let ju = j as usize;
            let s = table[a_row + cb[ju - 1]];
            let (mut from, mut pv) = (1u8, mp[ju - 1]);
            if xp[ju - 1] > pv { pv = xp[ju - 1]; from = 2 }
            if yp[ju - 1] > pv { pv = yp[ju - 1]; from = 3 }
            if (local || free) && (i == 1 || j == 1) && 0.0 >= pv { pv = 0.0; from = 0 }
            if local && pv < 0.0 { pv = 0.0; from = 0 }
            mc[ju] = pv + s;
            let (mut xf, mut xv) = (0u8, mp[ju] - open);
            if xp[ju] - ext > xv { xv = xp[ju] - ext; xf = 1 }
            if yp[ju] - open > xv { xv = yp[ju] - open; xf = 2 }
            xc[ju] = xv;
            let (mut yf, mut yv) = (0u8, mc[ju - 1] - open);
            if yc[ju - 1] - ext > yv { yv = yc[ju - 1] - ext; yf = 1 }
            if xc[ju - 1] - open > yv { yv = xc[ju - 1] - open; yf = 2 }
            yc[ju] = yv;
            tb[(off + j) as usize] = from | (xf << 2) | (yf << 4);
            if local || (free && (i == n || ju == m)) { consider!(mc[ju], i, ju, 1u8); }
            j += 1;
        }
        if !local && !free && i == n && h == m as i64 {
            consider!(mc[m], n, m, 1u8);
            consider!(xc[m], n, m, 2u8);
            consider!(yc[m], n, m, 3u8);
        }
        std::mem::swap(&mut mp, &mut mc); std::mem::swap(&mut xp, &mut xc); std::mem::swap(&mut yp, &mut yc);
    }
    if best <= NEG / 2.0 { return None }
    if !local && !free { bi = n; bj = m }
    let (mut i, mut j, mut state) = (bi, bj, bs as i32);
    let mut ra: Vec<char> = Vec::new();
    let mut rb: Vec<char> = Vec::new();
    if free || local {
        let mut k = n; while k > i { ra.push(a[k - 1]); rb.push('-'); k -= 1 }
        let mut k = m; while k > j { ra.push('-'); rb.push(b[k - 1]); k -= 1 }
    }
    if local { ra.clear(); rb.clear() }
    let cell = |r: usize, c: usize| -> u8 { if (c as i64) >= lo[r] && (c as i64) <= hi[r] { tb[(row_off[r] + c as i64) as usize] } else { 0 } };
    while i > 0 || j > 0 {
        if state == 1 {
            if i == 0 || j == 0 { break }
            let from = (cell(i, j) & 3) as i32;
            ra.push(a[i - 1]); rb.push(b[j - 1]);
            i -= 1; j -= 1;
            if from == 0 { break }
            state = from;
        } else if state == 2 {
            if i == 0 { break }
            let from = (cell(i, j) >> 2) & 3;
            ra.push(a[i - 1]); rb.push('-');
            i -= 1; state = if from == 0 { 1 } else if from == 1 { 2 } else { 3 };
        } else if state == 3 {
            if j == 0 { break }
            let from = (cell(i, j) >> 4) & 3;
            ra.push('-'); rb.push(b[j - 1]);
            j -= 1; state = if from == 0 { 1 } else if from == 1 { 3 } else { 2 };
        } else { break }
    }
    let (a_from, b_from) = (i, j);
    if !local {
        while i > 0 { ra.push(a[i - 1]); rb.push('-'); i -= 1 }
        while j > 0 { ra.push('-'); rb.push(b[j - 1]); j -= 1 }
    }
    ra.reverse(); rb.reverse();
    Some(finish_pair(best, ra, rb, if local { a_from } else { 0 }, if local { bi } else { n }, if local { b_from } else { 0 }, if local { bj } else { m }))
}

fn finish_pair(score: f64, ra: Vec<char>, rb: Vec<char>, a_from: usize, a_to: usize, b_from: usize, b_to: usize) -> PairResult {
    let length = ra.len();
    let mut gaps = 0;
    let (mut both, mut matches) = (0usize, 0usize);
    for k in 0..length {
        if ra[k] == '-' || rb[k] == '-' { gaps += 1 }
        if ra[k] != '-' && rb[k] != '-' { both += 1; if ra[k] == rb[k] { matches += 1 } }
    }
    PairResult {
        score, a: ra.into_iter().collect(), b: rb.into_iter().collect(), a_from, a_to, b_from, b_to, length, gaps, matches, aligned: both,
        identity: if both > 0 { matches as f64 / both as f64 } else { 0.0 }, banded: None, reversed: None,
    }
}

fn too_long(n: usize, m: usize, why: &str) -> String {
    format!("These sequences are too long to align as whole ({} × {}){}", jsnum::group(n as i64), jsnum::group(m as i64), why)
}

/// Aligns two sequences (Gotoh, affine gaps). Large alignments use a band around anchor points (see the JS for the details).
pub fn pairwise(a: &str, b: &str, opts: &Options) -> Result<PairResult, String> {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_uppercase().chars().collect(), b.to_uppercase().chars().collect());
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 { return Err("Both sequences need at least one letter.".into()) }
    let cells = ((n + 1) * (m + 1)) as f64;
    if cells > opts.exact_cells.unwrap_or(EXACT_CELLS) && opts.band {
        if let Some(band) = make_band(&a, &b, opts) {
            if let Some(mut r) = gotoh(&a, &b, opts, Some(&band)) { r.banded = Some(true); return Ok(r) }
        }
    }
    if cells > MAX_CELLS {
        return Err(too_long(n, m, " because they share too few unique stretches to line them up quickly. Align a shorter region of one of them."));
    }
    Ok(gotoh(&a, &b, opts, None).expect("a whole matrix always holds an alignment"))
}

/// The plain version: the whole matrix, no band. The reference the fast one is tested against.
pub fn pairwise_reference(a: &str, b: &str, opts: &Options) -> Result<PairResult, String> {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_uppercase().chars().collect(), b.to_uppercase().chars().collect());
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 { return Err("Both sequences need at least one letter.".into()) }
    if ((n + 1) * (m + 1)) as f64 > MAX_CELLS { return Err(too_long(n, m, ". Align a shorter region of one of them.")) }
    Ok(gotoh(&a, &b, opts, None).expect("a whole matrix always holds an alignment"))
}

// ── several sequences: progressive alignment ──

type Rows = Vec<Vec<char>>;

fn profile_align(a: &Rows, b: &Rows, score: &dyn Fn(char, char) -> f64, open: f64, ext: f64) -> (Rows, Rows) {
    let (la, lb) = (a[0].len(), b[0].len());
    let w = lb + 1;
    let size = (la + 1) * w;
    let cols_of = |g: &Rows| -> Vec<Vec<char>> { (0..g[0].len()).map(|c| g.iter().map(|r| r[c]).filter(|&x| x != '-').collect()).collect() };
    let (ca, cb) = (cols_of(a), cols_of(b));
    // a gap against a column that is mostly gaps already costs little: only the rows with a residue there pay
    let fa: Vec<f64> = ca.iter().map(|c| c.len() as f64 / a.len() as f64).collect();
    let fb: Vec<f64> = cb.iter().map(|c| c.len() as f64 / b.len() as f64).collect();
    let s = |i: usize, j: usize| -> f64 {
        let (x, y) = (&ca[i], &cb[j]);
        if x.is_empty() || y.is_empty() { return 0.0 }
        let mut t = 0.0;
        for &p in x { for &q in y { t += score(p, q) } }
        t / (x.len() * y.len()) as f64
    };
    let mut mm = vec![NEG; size];
    let mut xx = vec![NEG; size];
    let mut yy = vec![NEG; size];
    let mut tm = vec![0i8; size];
    let mut tx = vec![0i8; size];
    let mut ty = vec![0i8; size];
    mm[0] = 0.0;
    for i in 1..=la {
        xx[i * w] = (if i == 1 { 0.0 } else { xx[(i - 1) * w] }) - (if i == 1 { open } else { ext }) * fa[i - 1];
        tx[i * w] = if i == 1 { 0 } else { 1 };
    }
    for j in 1..=lb {
        yy[j] = (if j == 1 { 0.0 } else { yy[j - 1] }) - (if j == 1 { open } else { ext }) * fb[j - 1];
        ty[j] = if j == 1 { 0 } else { 2 };
    }
    for i in 1..=la {
        for j in 1..=lb {
            let (at, d, u, l) = (i * w + j, i * w + j - w - 1, i * w + j - w, i * w + j - 1);
            let (mut b0, mut from) = (mm[d], 0i8);
            if xx[d] > b0 { b0 = xx[d]; from = 1 }
            if yy[d] > b0 { b0 = yy[d]; from = 2 }
            mm[at] = b0 + s(i - 1, j - 1); tm[at] = from;
            let (oa, ea) = (open * fa[i - 1], ext * fa[i - 1]);
            let (mut x, mut fx) = (mm[u] - oa, 0i8);
            if xx[u] - ea > x { x = xx[u] - ea; fx = 1 }
            if yy[u] - oa > x { x = yy[u] - oa; fx = 2 }
            xx[at] = x; tx[at] = fx;
            let (ob, eb) = (open * fb[j - 1], ext * fb[j - 1]);
            let (mut y, mut fy) = (mm[l] - ob, 0i8);
            if yy[l] - eb > y { y = yy[l] - eb; fy = 2 }
            if xx[l] - ob > y { y = xx[l] - ob; fy = 1 }
            yy[at] = y; ty[at] = fy;
        }
    }
    let end = la * w + lb;
    let mut state = 0i8;
    let mut best = mm[end];
    if xx[end] > best { best = xx[end]; state = 1 }
    if yy[end] > best { state = 2 }
    let mut ops: Vec<u8> = Vec::new();
    let (mut i, mut j) = (la, lb);
    while i > 0 || j > 0 {
        let at = i * w + j;
        if state == 0 { if i == 0 || j == 0 { break } ops.push(0); state = tm[at]; i -= 1; j -= 1 }
        else if state == 1 { if i == 0 { break } ops.push(1); state = tx[at]; i -= 1 }
        else { if j == 0 { break } ops.push(2); state = ty[at]; j -= 1 }
    }
    ops.reverse();
    let mut out_a: Rows = a.iter().map(|_| Vec::new()).collect();
    let mut out_b: Rows = b.iter().map(|_| Vec::new()).collect();
    let (mut ia, mut ib) = (0usize, 0usize);
    for op in ops {
        if op != 2 { for (k, r) in a.iter().enumerate() { out_a[k].push(r[ia]) } ia += 1 } else { for o in out_a.iter_mut() { o.push('-') } }
        if op != 1 { for (k, r) in b.iter().enumerate() { out_b[k].push(r[ib]) } ib += 1 } else { for o in out_b.iter_mut() { o.push('-') } }
    }
    (out_a, out_b)
}

/// What `progressive` returns. `center` is `None` (JSON null) for a real progressive alignment; `star` is set when the
/// sequences were too long and a star alignment was done instead.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProgressiveResult {
    pub rows: Vec<String>,
    pub center: Option<usize>,
    pub scores: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub star: Option<bool>,
}

fn to_rows(v: &[String]) -> Rows { v.iter().map(|s| s.chars().collect()).collect() }
fn from_rows(v: Rows) -> Vec<String> { v.into_iter().map(|r| r.into_iter().collect()).collect() }

/// A guide tree from the pairwise distances (UPGMA), then profile alignment up the tree.
pub fn progressive(seqs: &[String], opts: &Options) -> Result<ProgressiveResult, String> {
    let k = seqs.len();
    if k < 2 { return Err("Choose at least two sequences.".into()) }
    if k > MAX_PROGRESSIVE { return Err(format!("Progressive alignment is limited to {} sequences at a time.", MAX_PROGRESSIVE)) }
    let s: Vec<String> = seqs.iter().map(|x| x.to_uppercase()).collect();
    if s.iter().map(|x| x.chars().count()).max().unwrap() > PROGRESSIVE_MAX_LEN {
        let o2 = Options { mode: Mode::Global, center: None, ..opts.clone() };
        let r = multiple(&s, &o2)?;
        return Ok(ProgressiveResult { rows: r.rows, center: Some(r.center), scores: r.scores, star: Some(true) });
    }
    let mut dist = vec![vec![0f64; k]; k];
    let og = Options { mode: Mode::Global, ..opts.clone() };
    for a in 0..k { for b in (a + 1)..k {
        let r = pairwise(&s[a], &s[b], &og)?;
        let d = 1.0 - r.identity;
        dist[a][b] = d; dist[b][a] = d;
    } }
    struct Group { idx: Vec<usize>, rows: Rows }
    let mut groups: Vec<Group> = s.iter().enumerate().map(|(i, x)| Group { idx: vec![i], rows: vec![x.chars().collect()] }).collect();
    let mut d = dist;
    let score = scorer(opts);
    while groups.len() > 1 {
        let (mut bi, mut bj, mut bd) = (0usize, 1usize, f64::INFINITY);
        for a in 0..groups.len() { for b in (a + 1)..groups.len() { if d[a][b] < bd { bd = d[a][b]; bi = a; bj = b } } }
        let (g1, g2) = (&groups[bi], &groups[bj]);
        let (ra, rb) = profile_align(&g1.rows, &g2.rows, &*score, opts.gap_open, opts.gap_extend);
        let mut idx = g1.idx.clone(); idx.extend(g2.idx.iter());
        let mut rows = ra; rows.extend(rb);
        let (n1, n2) = (g1.idx.len() as f64, g2.idx.len() as f64);
        let nd: Vec<f64> = d.iter().enumerate().map(|(x, row)| if x == bi || x == bj { 0.0 } else { (row[bi] * n1 + row[bj] * n2) / (n1 + n2) }).collect();
        let keep: Vec<usize> = (0..groups.len()).filter(|&x| x != bi && x != bj).collect();
        let mut new_d: Vec<Vec<f64>> = keep.iter().enumerate().map(|(r, &x)| { let mut row: Vec<f64> = keep.iter().map(|&y| d[x][y]).collect(); row.push(nd[keep[r]]); row }).collect();
        let mut last: Vec<f64> = keep.iter().map(|&x| nd[x]).collect(); last.push(0.0);
        new_d.push(last);
        let mut old: Vec<Option<Group>> = groups.into_iter().map(Some).collect();
        let mut ng: Vec<Group> = keep.iter().map(|&x| old[x].take().unwrap()).collect();
        ng.push(Group { idx, rows });
        groups = ng;
        d = new_d;
    }
    let g = groups.pop().unwrap();
    let mut rows = vec![String::new(); k];
    for (pos, original) in g.idx.iter().enumerate() { rows[*original] = g.rows[pos].iter().collect() }
    Ok(ProgressiveResult { rows, center: None, scores: vec![], star: None })
}

/// What `align_profiles` returns: both groups aligned, and `rows` = A then B.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProfileResult {
    #[serde(rename = "rowsA")]
    pub rows_a: Vec<String>,
    #[serde(rename = "rowsB")]
    pub rows_b: Vec<String>,
    pub rows: Vec<String>,
}

/// Lines up two groups of already aligned rows. Rows inside a group keep their letters and order.
pub fn align_profiles(rows_a: &[String], rows_b: &[String], opts: &Options) -> Result<ProfileResult, String> {
    for (name, g) in [("first", rows_a), ("second", rows_b)] {
        if g.is_empty() { return Err(format!("The {name} group has no sequences.")) }
        let l = g[0].chars().count();
        if g.iter().any(|r| r.chars().count() != l) { return Err(format!("The rows of the {name} group are not all the same length, so it is not an alignment.")) }
    }
    let up = |g: &[String]| to_rows(&g.iter().map(|r| r.to_uppercase()).collect::<Vec<_>>());
    let (a, b) = (up(rows_a), up(rows_b));
    if a[0].is_empty() || b[0].is_empty() { return Err("A group with no columns cannot be aligned.".into()) }
    if ((a[0].len() + 1) * (b[0].len() + 1)) as f64 > PROFILE_MAX_CELLS {
        let r = PROFILE_MAX_CELLS.sqrt().floor();
        return Err(format!("These alignments are too long to join as profiles ({} by {} columns; the limit is about {} by {}).", a[0].len(), b[0].len(), r, r));
    }
    let score = scorer(opts);
    let (ra, rb) = profile_align(&a, &b, &*score, opts.gap_open, opts.gap_extend);
    let (ra, rb) = (from_rows(ra), from_rows(rb));
    let mut rows = ra.clone();
    rows.extend(rb.iter().cloned());
    Ok(ProfileResult { rows_a: ra, rows_b: rb, rows })
}

/// What `add_to_alignment` returns.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AddResult {
    pub rows: Vec<String>,
    pub existing: Vec<String>,
    pub added: Vec<String>,
}

/// Puts each new unaligned sequence onto an alignment in turn; the existing rows are never realigned among themselves.
pub fn add_to_alignment(rows: &[String], new_seqs: &[String], opts: &Options) -> Result<AddResult, String> {
    let mut cur: Vec<String> = rows.iter().map(|r| r.to_uppercase()).collect();
    for s in new_seqs {
        let seq: String = s.to_uppercase().replace('-', "");
        if seq.is_empty() { return Err("A sequence to add is empty.".into()) }
        cur = align_profiles(&cur, &[seq], opts)?.rows;
    }
    let existing = cur[..rows.len()].to_vec();
    let added = cur[rows.len()..].to_vec();
    Ok(AddResult { rows: cur, existing, added })
}

/// What `multiple` returns.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MultipleResult {
    pub rows: Vec<String>,
    pub center: usize,
    pub scores: Vec<f64>,
}

/// A star alignment around the centre: every other sequence is aligned to it and the alignments are merged, so a gap one of
/// them puts in the centre is kept for all. A centre outside the list is an error here (the JS goes on with the text
/// "UNDEFINED"; nothing calls it that way).
pub fn multiple(seqs: &[String], opts: &Options) -> Result<MultipleResult, String> {
    let k = seqs.len();
    if k < 2 { return Err("Choose at least two sequences.".into()) }
    let mut scores = vec![0f64; k];
    let mode = if opts.mode == Mode::Local { Mode::Global } else { opts.mode };
    let om = Options { mode, ..opts.clone() };
    let center = match opts.center {
        Some(c) => c,
        None => {
            let mut center = 0;
            if k <= 12 {
                for i in 0..k { for j in (i + 1)..k { let s = pairwise(&seqs[i], &seqs[j], &om)?.score; scores[i] += s; scores[j] += s } }
                // Array.indexOf(Math.max(...scores)): the first of the highest
                let mx = scores.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                center = scores.iter().position(|&x| x == mx).unwrap_or(0);
            }
            center
        }
    };
    if center >= k { return Err("The centre must be one of the sequences.".into()) }
    let mut cen: Vec<char> = seqs[center].to_uppercase().chars().collect();
    let mut rows: Vec<Option<Vec<char>>> = vec![None; k];
    rows[center] = Some(cen.clone());
    for r in (0..k).filter(|&r| r != center) {
        let ungapped: String = cen.iter().filter(|&&c| c != '-').collect();
        let p = pairwise(&ungapped, &seqs[r], &om)?;
        let pa: Vec<char> = p.a.chars().collect();
        let pb: Vec<char> = p.b.chars().collect();
        let mut new_cen: Vec<char> = Vec::new();
        let existing: Vec<usize> = (0..k).filter(|&x| rows[x].is_some()).collect();
        let mut out_rows: HashMap<usize, Vec<char>> = existing.iter().map(|&x| (x, Vec::new())).collect();
        let mut out_read: Vec<char> = Vec::new();
        let (mut ci, mut pi) = (0usize, 0usize);
        while ci < cen.len() || pi < pa.len() {
            let cc = cen.get(ci).copied();
            let pc = pa.get(pi).copied();
            if cc == Some('-') {
                // a gap already in the layout: the read gets a gap here
                new_cen.push('-');
                for &x in &existing { let c = rows[x].as_ref().unwrap()[ci]; out_rows.get_mut(&x).unwrap().push(c) }
                out_read.push('-'); ci += 1;
            } else if pc == Some('-') {
                // the read has letters the centre lacks: add a gap column to all existing rows
                new_cen.push('-');
                for &x in &existing { out_rows.get_mut(&x).unwrap().push('-') }
                out_read.push(pb[pi]); pi += 1;
            } else if let (Some(cc), Some(_)) = (cc, pc) {
                new_cen.push(cc);
                for &x in &existing { let c = rows[x].as_ref().unwrap()[ci]; out_rows.get_mut(&x).unwrap().push(c) }
                out_read.push(pb[pi]); ci += 1; pi += 1;
            } else { break }
        }
        cen = new_cen;
        for &x in &existing { rows[x] = out_rows.remove(&x) }
        rows[r] = Some(out_read);
    }
    Ok(MultipleResult { rows: rows.into_iter().map(|r| r.unwrap().into_iter().collect()).collect(), center, scores })
}

// ── differences ──

/// One difference between a reference row and a read row. Positions are 1-based in each sequence's own letters.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Variant {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(rename = "refPos")]
    pub ref_pos: usize,
    #[serde(rename = "readPos")]
    pub read_pos: usize,
    #[serde(rename = "ref")]
    pub ref_: String,
    pub alt: String,
    pub column: usize,
}

/// The differences between two gapped rows of equal length. Where the read does not cover the reference, or runs past its
/// ends, is not counted as a difference.
pub fn variants(ref_row: &str, read_row: &str) -> Vec<Variant> {
    let rr: Vec<char> = ref_row.chars().collect();
    let qq: Vec<char> = read_row.chars().collect();
    let mut out: Vec<Variant> = Vec::new();
    let at = |i: usize| rr.get(i).copied();
    let mut first = 0usize;
    let mut last = qq.len() as i64 - 1;
    while first < qq.len() && (qq[first] == '-' || at(first) == Some('-')) { first += 1 }
    while last >= 0 && (qq[last as usize] == '-' || at(last as usize) == Some('-')) { last -= 1 }
    let (mut rp, mut qp) = (0usize, 0usize);
    for k in 0..first { if at(k) != Some('-') { rp += 1 } }
    let mut k = first;
    while (k as i64) <= last {
        let (r, q) = (at(k), qq[k]);
        if r != Some('-') { rp += 1 }
        if q != '-' { qp += 1 }
        if r == Some(q) { k += 1; continue }
        let rc = r.map(|c| c.to_string()).unwrap_or_default();
        if r != Some('-') && q != '-' {
            out.push(Variant { kind: "substitution".into(), ref_pos: rp, read_pos: qp, ref_: rc, alt: q.to_string(), column: k });
        } else if q == '-' {
            match out.last_mut() {
                Some(prev) if prev.kind == "deletion" && prev.column + prev.ref_.chars().count() == k => prev.ref_.push_str(&rc),
                _ => out.push(Variant { kind: "deletion".into(), ref_pos: rp, read_pos: qp, ref_: rc, alt: String::new(), column: k }),
            }
        } else {
            match out.last_mut() {
                Some(prev) if prev.kind == "insertion" && prev.column + prev.alt.chars().count() == k => prev.alt.push(q),
                _ => out.push(Variant { kind: "insertion".into(), ref_pos: rp, read_pos: qp, ref_: String::new(), alt: q.to_string(), column: k }),
            }
        }
        k += 1;
    }
    out
}

/// The consensus of an alignment and how conserved each column is.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Consensus {
    pub consensus: String,
    pub conservation: Vec<f64>,
}

/// The most common letter in each column, and how much of the column agrees with it (gaps count against it).
pub fn consensus(rows: &[String]) -> Result<Consensus, String> {
    if rows.is_empty() { return Err("Cannot read properties of undefined (reading 'length')".into()) }
    let grid: Vec<Vec<char>> = rows.iter().map(|r| r.chars().collect()).collect();
    let len = grid[0].len();
    let (mut cons, mut cov) = (String::new(), Vec::new());
    for c in 0..len {
        // counts in the order a JS object lists its keys: digit keys first, in numeric order, then the others as first seen
        let mut count: Vec<(char, usize)> = Vec::new();
        for r in &grid {
            let ch = match r.get(c) { Some(&ch) => ch, None => continue };
            if ch == '-' { continue }
            match count.iter_mut().find(|(k, _)| *k == ch) { Some(e) => e.1 += 1, None => count.push((ch, 1)) }
        }
        let (mut digits, others): (Vec<_>, Vec<_>) = count.into_iter().partition(|(k, _)| k.is_ascii_digit());
        digits.sort_by_key(|(k, _)| *k);
        let (mut best_ch, mut best_n) = ('-', 0usize);
        for (ch, n) in digits.into_iter().chain(others) { if n > best_n { best_n = n; best_ch = ch } }
        cons.push(best_ch);
        cov.push(best_n as f64 / rows.len() as f64);
    }
    Ok(Consensus { consensus: cons, conservation: cov })
}

fn reverse_complement(seq: &str) -> String {
    seq.chars().rev().map(|c| if c.is_ascii() { crate::dna::complement_base(c as u8) as char } else { 'N' }).collect()
}

/// Aligns a read to a reference in either orientation and returns the better, with the orientation noted. Set `opts.mode` to
/// `Mode::Overlap` (see `Options::overlap`) for the JS default.
pub fn read_against_reference(ref_: &str, read: &str, opts: &Options) -> Result<PairResult, String> {
    let fwd = pairwise(ref_, read, opts);
    if opts.molecule == Molecule::Protein {
        return fwd.map(|mut r| { r.reversed = Some(false); r });
    }
    let rev = pairwise(ref_, &reverse_complement(read), opts);
    match (fwd, rev) {
        (Err(e), Err(_)) => Err(e),
        (Err(_), Ok(mut r)) => { r.reversed = Some(true); Ok(r) }
        (Ok(mut f), Err(_)) => { f.reversed = Some(false); Ok(f) }
        (Ok(mut f), Ok(mut r)) => if r.score > f.score { r.reversed = Some(true); Ok(r) } else { f.reversed = Some(false); Ok(f) },
    }
}
