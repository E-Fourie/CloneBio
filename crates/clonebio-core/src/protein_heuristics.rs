//! Protein features by simple rules, each labelled as a heuristic. Port of `main:app/js/core/protein-heuristics.js`.
//!
//! NOTHING HERE IS A PREDICTION IN THE USUAL SENSE. Every result carries `label: "HEURISTIC"`, the rule in words (`method`), its
//! parameters and a status per parameter set. Positions are 0-based and half open. The sentences that describe each rule, and the
//! catalogue of modification motifs with its sources, are kept in `data/protein-texts.json` (written from the JavaScript) so the
//! text a person reads is the same in both.
//!
//! - Low complexity: Shannon entropy of the residue counts in a sliding window; windows at or below the trigger are flagged and merged.
//! - Coiled coil: heptad periodicity, the best of seven registers per window.
//! - Disorder: the charge-hydropathy rule of Uversky, Gillespie and Fink (2000).
//! - Modifications: matches of published consensus residue patterns only.

use crate::protein::{at, constants, texts};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub const LABEL: &str = "HEURISTIC";

/// `String(seq).toUpperCase().replace(/[^A-Z]/g, '')`.
fn clean(seq: &str) -> Vec<u8> { seq.to_uppercase().bytes().filter(|b| b.is_ascii_uppercase()).collect() }

/// Sorts by start and joins spans that touch or overlap (within `gap`).
fn merge(spans: &[(usize, usize)], gap: usize) -> Vec<(usize, usize)> {
    let mut v = spans.to_vec();
    v.sort_by_key(|s| s.0);
    let mut out: Vec<(usize, usize)> = Vec::new();
    for s in v {
        match out.last_mut() { Some(last) if s.0 <= last.1 + gap => last.1 = last.1.max(s.1), _ => out.push(s) }
    }
    out
}

fn whole_number(x: f64) -> bool { x.is_finite() && x.fract() == 0.0 }

fn h(key: &str) -> &'static Value { &texts()["heuristics"][key] }

fn params(key: &str, set: &[(&str, Value)]) -> Value {
    let mut m = Map::new();
    for (k, v) in set { m.insert((*k).to_string(), v.clone()); }
    for (k, v) in h(key)["params"].as_object().unwrap() { m.insert(k.clone(), v.clone()); }
    Value::Object(m)
}

/// Shannon entropy in bits of counts, summed in the order the letters first appeared in the window.
fn entropy(count: &[(u8, usize)], total: f64) -> f64 {
    let mut e = 0.0;
    for &(_, n) in count { let f = n as f64 / total; e -= f * f.log2() }
    e
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LowComplexityOpts {
    /// Window in residues, a whole number from 4 to 200 (12 when absent).
    pub window: Option<f64>,
    /// Entropy in bits at or below which a window is flagged (2.2 when absent).
    pub trigger: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LowComplexityRegion { pub from: usize, pub to: usize, pub entropy: f64, pub composition: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LowComplexity {
    pub label: &'static str,
    pub method: String,
    pub params: Value,
    pub regions: Vec<LowComplexityRegion>,
    pub windows: Vec<f64>,
}

pub fn low_complexity(seq: &str, o: &LowComplexityOpts) -> Result<LowComplexity, String> {
    let (window, trigger) = (o.window.unwrap_or(12.0), o.trigger.unwrap_or(2.2));
    let s = clean(seq);
    if !whole_number(window) || window < 4.0 || window > 200.0 { return Err("The window is a whole number of residues from 4 to 200.".into()) }
    let w = window as usize;
    let mut windows = Vec::new();
    let mut flagged: Vec<(usize, usize)> = Vec::new();
    if s.len() >= w {
        let mut count: Vec<(u8, usize)> = Vec::new();
        for i in 0..s.len() {
            match count.iter_mut().find(|e| e.0 == s[i]) { Some(e) => e.1 += 1, None => count.push((s[i], 1)) }
            if i >= w {
                if let Some(pos) = count.iter().position(|e| e.0 == s[i - w]) {
                    if count[pos].1 == 1 { count.remove(pos); } else { count[pos].1 -= 1; }
                }
            }
            if i + 1 >= w {
                let e = entropy(&count, w as f64);
                windows.push(e);
                if e <= trigger + 1e-12 { flagged.push((i + 1 - w, i + 1)) }
            }
        }
    }
    let regions = merge(&flagged, 0).into_iter().map(|(from, to)| {
        let sub = &s[from..to];
        let mut c: Vec<(u8, usize)> = Vec::new();
        for &ch in sub { match c.iter_mut().find(|e| e.0 == ch) { Some(e) => e.1 += 1, None => c.push((ch, 1)) } }
        LowComplexityRegion { from, to, entropy: entropy(&c, sub.len() as f64), composition: String::from_utf8_lossy(sub).into_owned() }
    }).collect();
    Ok(LowComplexity { label: LABEL, method: h("lowComplexity")["method"].as_str().unwrap().into(), params: params("lowComplexity", &[("window", json!(w)), ("trigger", json!(trigger))]), regions, windows })
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CoiledCoilOpts {
    /// Window in residues, a whole number from 14 to 200 (28 when absent).
    pub window: Option<f64>,
    /// Smallest best-register score that flags a window (0.5 when absent).
    pub min_score: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CoiledCoilRegion { pub from: usize, pub to: usize, pub register: usize, pub score: f64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CoiledCoil {
    pub label: &'static str,
    pub method: String,
    pub params: Value,
    pub regions: Vec<CoiledCoilRegion>,
    pub scores: Vec<f64>,
}

pub fn coiled_coil(seq: &str, o: &CoiledCoilOpts) -> Result<CoiledCoil, String> {
    let (window, min_score) = (o.window.unwrap_or(28.0), o.min_score.unwrap_or(0.5));
    let s = clean(seq);
    if !whole_number(window) || window < 14.0 || window > 200.0 { return Err("The window is a whole number of residues from 14 to 200.".into()) }
    let w = window as usize;
    let mut scores = Vec::new();
    let mut flagged: Vec<CoiledCoilRegion> = Vec::new();
    let mut i = 0;
    while i + w <= s.len() {
        let (mut best, mut reg) = (f64::NEG_INFINITY, 0usize);
        for r in 0..7 {
            let (mut ad, mut n_ad, mut other, mut n_other) = (0.0, 0.0, 0.0, 0.0);
            for k in 0..w {
                let pos = (k + r) % 7;
                let hyd = if b"LIVMFYW".contains(&s[i + k]) { 1.0 } else { 0.0 };
                if pos == 0 || pos == 3 { ad += hyd; n_ad += 1.0 } else { other += hyd; n_other += 1.0 }
            }
            let sc = ad / n_ad - other / n_other;
            if sc > best + 1e-12 { best = sc; reg = r }
        }
        scores.push(best);
        if best >= min_score - 1e-12 { flagged.push(CoiledCoilRegion { from: i, to: i + w, register: reg, score: best }) }
        i += 1;
    }
    let spans: Vec<(usize, usize)> = flagged.iter().map(|f| (f.from, f.to)).collect();
    let regions = merge(&spans, 0).into_iter().map(|(from, to)| {
        let inside: Vec<&CoiledCoilRegion> = flagged.iter().filter(|f| f.from >= from && f.to <= to).collect();
        CoiledCoilRegion { from, to, register: inside[0].register, score: inside.iter().map(|f| f.score).fold(f64::NEG_INFINITY, f64::max) }
    }).collect();
    Ok(CoiledCoil { label: LABEL, method: h("coiledCoil")["method"].as_str().unwrap().into(), params: params("coiledCoil", &[("window", json!(w)), ("minScore", json!(min_score))]), regions, scores })
}

/// The charge-hydropathy measure of a stretch: mean rescaled hydropathy, absolute mean net charge, the boundary and the verdict.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChargeHydropathy { pub hydropathy: f64, pub charge: f64, pub boundary: f64, pub disordered: bool, pub n: usize }

fn charge_hydropathy(s: &[u8]) -> ChargeHydropathy {
    let kd = &constants().kd;
    let (mut hh, mut q, mut n) = (0.0f64, 0.0f64, 0usize);
    for &ch in s {
        let k = at(kd, ch as char);
        if k.is_nan() { continue }
        hh += (k + 4.5) / 9.0;
        q += match ch { b'K' | b'R' => 1.0, b'D' | b'E' => -1.0, _ => 0.0 };
        n += 1;
    }
    if n == 0 { return ChargeHydropathy { hydropathy: f64::NAN, charge: f64::NAN, boundary: f64::NAN, disordered: false, n } }
    let nf = n as f64;
    let (hm, r) = (hh / nf, q.abs() / nf);
    let boundary = (r + 1.151) / 2.785;
    ChargeHydropathy { hydropathy: hm, charge: r, boundary, disordered: hm < boundary, n }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DisorderOpts {
    /// Window in residues, a whole number from 9 to 301 (41 when absent).
    pub window: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Span { pub from: usize, pub to: usize }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Disorder {
    pub label: &'static str,
    pub method: String,
    pub params: Value,
    pub whole: ChargeHydropathy,
    pub regions: Vec<Span>,
}

pub fn disorder(seq: &str, o: &DisorderOpts) -> Result<Disorder, String> {
    let window = o.window.unwrap_or(41.0);
    let s = clean(seq);
    if !whole_number(window) || window < 9.0 || window > 301.0 { return Err("The window is a whole number of residues from 9 to 301.".into()) }
    let w = window as usize;
    let mut flagged = Vec::new();
    let mut i = 0;
    while i + w <= s.len() {
        if charge_hydropathy(&s[i..i + w]).disordered { flagged.push((i, i + w)) }
        i += 1;
    }
    Ok(Disorder {
        label: LABEL, method: h("disorder")["method"].as_str().unwrap().into(), params: params("disorder", &[("window", json!(w))]),
        whole: charge_hydropathy(&s), regions: merge(&flagged, 0).into_iter().map(|(from, to)| Span { from, to }).collect(),
    })
}

/// One consensus pattern: each position is a string of allowed residues, `.` for any, or `^X` for any except those residues.
#[derive(Debug, Clone, Deserialize)]
pub struct Motif {
    pub id: String,
    pub name: String,
    pub pattern: Vec<String>,
    pub site: usize,
    pub span: usize,
    pub status: String,
}

/// The catalogue of modification consensus patterns (N-glycosylation, CK2, cAMP-dependent kinase, 14-3-3, SUMO, N-myristoylation).
pub fn catalogue() -> &'static [Motif] {
    static C: std::sync::OnceLock<Vec<Motif>> = std::sync::OnceLock::new();
    C.get_or_init(|| serde_json::from_value(h("catalogue").clone()).expect("catalogue is valid"))
}

fn fits(token: &str, ch: u8) -> bool {
    if token == "." { true } else if let Some(rest) = token.strip_prefix('^') { !rest.as_bytes().contains(&ch) } else { token.as_bytes().contains(&ch) }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MotifMatch {
    pub id: String,
    pub name: String,
    pub from: usize,
    pub to: usize,
    pub site: usize,
    #[serde(rename = "match")]
    pub matched: String,
    pub note: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Modifications {
    pub label: &'static str,
    pub method: String,
    pub motifs: Vec<MotifMatch>,
    /// Each pattern with its source, status, check date and note.
    pub catalogue: Value,
}

/// Where the residues fit a published consensus. That does not show the site is modified.
pub fn modifications(seq: &str) -> Modifications {
    let s = clean(seq);
    let mut motifs = Vec::new();
    for m in catalogue() {
        let l = m.pattern.len();
        let mut i = 0;
        while i + l <= s.len() {
            if (0..l).all(|k| fits(&m.pattern[k], s[i + k])) {
                motifs.push(MotifMatch {
                    id: m.id.clone(), name: m.name.clone(), from: i, to: i + m.span, site: i + m.site,
                    matched: String::from_utf8_lossy(&s[i..(i + m.span).min(s.len())]).into_owned(),
                    note: "The residues fit the consensus; that does not show the site is modified.".into(), status: m.status.clone(),
                });
            }
            i += 1;
        }
    }
    motifs.sort_by(|a, b| a.from.cmp(&b.from).then(a.id.cmp(&b.id)));
    Modifications { label: LABEL, method: h("modifications")["method"].as_str().unwrap().into(), motifs, catalogue: h("modifications")["catalogue"].clone() }
}
