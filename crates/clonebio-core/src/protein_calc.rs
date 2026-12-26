//! Protein calculators: extinction coefficient and concentration, and the sequence indices with a helical wheel and moment.
//! Port of `main:app/js/core/protein-calc.js`.
//!
//! Extinction coefficient at 280 nm, Pace CN, Vajdos F, Fee L, Grimsley G, Gray T (1995) Protein Sci 4:2411-2423, who refined the
//! method of Gill SC, von Hippel PH (1989) Anal Biochem 182:319-326:  e280 = nTrp x 5500 + nTyr x 1490 + nCystine x 125 (M-1 cm-1),
//! for the protein unfolded in 6 M guanidinium chloride. Concentration is the Beer-Lambert law: A = e c l.
//!
//! Hydrophobic moment: Eisenberg D, Weiss RM, Terwilliger TC (1982) Nature 299:371-374. For residues i with hydrophobicity h_i and
//! angle delta x i between neighbours (100 degrees for an alpha helix), mu = sqrt((sum h_i sin(i delta))^2 + (sum h_i cos(i delta))^2).

use crate::protein::{self as p, at, js, texts};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// The extinction weights of Trp, Tyr and cystine.
pub const EPS_W: f64 = 5500.0;
pub const EPS_Y: f64 = 1490.0;
pub const EPS_CYSTINE: f64 = 125.0;

/// The published source of each method, as printed with the results.
pub fn source(key: &str) -> &'static str { texts()["sources"][key].as_str().unwrap_or("") }

/// A hydrophobicity scale for the moment and wheel.
pub struct Scale { pub name: String, pub status: String, pub source: String, pub values: [f64; 128] }

/// `"kd"` (Kyte-Doolittle) or `"eisenberg"` (the consensus scale); anything else is Kyte-Doolittle.
pub fn scale(id: &str) -> &'static Scale {
    static S: OnceLock<(Scale, Scale)> = OnceLock::new();
    let (kd, eis) = S.get_or_init(|| {
        let mk = |key: &str| {
            let s = &texts()["scales"][key];
            let mut values = [f64::NAN; 128];
            for (k, v) in s["values"].as_object().unwrap() { values[k.as_bytes()[0] as usize] = v.as_f64().unwrap() }
            Scale { name: s["name"].as_str().unwrap().into(), status: s["status"].as_str().unwrap().into(), source: s["source"].as_str().unwrap().into(), values }
        };
        (mk("kd"), mk("eisenberg"))
    });
    if id == "eisenberg" { eis } else { kd }
}

/// How many disulfide bonds to assume.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Disulfides {
    /// Every Cys is free.
    #[default]
    None,
    /// Every pair of Cys is a cystine, floor(C / 2).
    All,
    /// This many cystines (at most floor(C / 2)); a number that is not finite counts as none.
    Count(f64),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExtinctionResult {
    pub length: usize,
    #[serde(rename = "W")]
    pub w: f64,
    #[serde(rename = "Y")]
    pub y: f64,
    #[serde(rename = "C")]
    pub c: f64,
    pub cystines: f64,
    #[serde(rename = "maxCystines")]
    pub max_cystines: f64,
    pub reduced: f64,
    pub oxidised: f64,
    pub epsilon: f64,
    pub mass: f64,
    pub abs01: f64,
    pub unknown: Vec<String>,
    pub notes: Vec<String>,
    pub source: String,
    pub caveat: String,
}

/// Extinction coefficient at 280 nm and the mass it goes with.
pub fn extinction(text: &str, disulfides: Disulfides) -> ExtinctionResult {
    let c = p::clean(text);
    let n = p::counts(&c.seq);
    let max_pairs = (n.f('C') / 2.0).floor();
    let mut pairs = match disulfides {
        Disulfides::All => max_pairs,
        Disulfides::Count(d) if d.is_finite() => d.floor().max(0.0),
        _ => 0.0,
    };
    let mut notes = Vec::new();
    if pairs > max_pairs {
        notes.push(format!("The protein has {} Cys, enough for at most {} disulfide bond(s); {} used.", js::num(n.f('C')), js::num(max_pairs), js::num(max_pairs)));
        pairs = max_pairs;
    }
    let base = n.f('W') * EPS_W + n.f('Y') * EPS_Y;
    let mass_used = p::molecular_weight(&c.seq, false) - pairs * 2.0 * 1.00794; // each disulfide bond takes two hydrogens off
    if n.get('W') == 0 && n.get('Y') == 0 { notes.push("There is no Trp or Tyr, so absorbance at 280 nm is small and this estimate is unreliable.".into()) }
    ExtinctionResult {
        length: c.seq.len(), w: n.f('W'), y: n.f('Y'), c: n.f('C'), cystines: pairs, max_cystines: max_pairs,
        reduced: base, oxidised: base + max_pairs * EPS_CYSTINE, epsilon: base + pairs * EPS_CYSTINE,
        mass: mass_used, abs01: if mass_used != 0.0 && !mass_used.is_nan() { (base + pairs * EPS_CYSTINE) / mass_used } else { f64::NAN },
        unknown: c.unknown, notes, source: source("extinction").into(),
        caveat: "For the unfolded protein in 6 M guanidinium chloride, good to about 5 percent for proteins with Trp and Tyr. A native protein can differ.".into(),
    }
}

/// What a concentration needs. Missing values read as JavaScript's `undefined` does.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Reading {
    pub absorbance: Option<f64>,
    pub extinction: Option<f64>,
    pub path_length: Option<f64>,
    pub dilution: Option<f64>,
    pub baseline: Option<f64>,
    pub mass: Option<f64>,
    pub molar: Option<f64>,
    pub mg_per_ml: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Concentration {
    pub molar: f64,
    #[serde(rename = "mgPerMl")]
    pub mg_per_ml: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub micromolar: Option<f64>,
    #[serde(rename = "absorbanceUsed")]
    pub absorbance_used: f64,
}

/// c = (A - baseline) x dilution / (e x l). The baseline (for example the reading at 340 nm) is taken off first.
pub fn concentration(o: &Reading) -> Concentration {
    let l = o.path_length.unwrap_or(1.0);
    let dil = o.dilution.unwrap_or(1.0);
    let baseline = match o.baseline { Some(b) if b != 0.0 && !b.is_nan() => b, _ => 0.0 };
    let a = o.absorbance.unwrap_or(f64::NAN) - baseline;
    let ext = o.extinction.unwrap_or(f64::NAN);
    if !(ext > 0.0) || !(l > 0.0) { return Concentration { molar: f64::NAN, mg_per_ml: f64::NAN, micromolar: None, absorbance_used: a } }
    let molar = (a * dil) / (ext * l);
    let mass = o.mass.unwrap_or(f64::NAN);
    Concentration { molar, mg_per_ml: if mass > 0.0 { molar * mass } else { f64::NAN }, micromolar: Some(molar * 1e6), absorbance_used: a }
}

/// The reading to expect from a known concentration (the other way round).
pub fn absorbance_for(o: &Reading) -> f64 {
    let l = o.path_length.unwrap_or(1.0);
    let molar = match o.molar { Some(m) => m, None => o.mg_per_ml.unwrap_or(f64::NAN) / o.mass.unwrap_or(f64::NAN) };
    o.extinction.unwrap_or(f64::NAN) * molar * l
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Instability { pub value: f64, pub verdict: String, pub threshold: f64, pub source: String }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Valued { pub value: f64, pub source: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Indices {
    pub length: usize,
    pub unknown: Vec<String>,
    pub instability: Instability,
    pub aliphatic: Valued,
    pub gravy: Valued,
    pub hydropathy: Vec<Option<f64>>,
}

/// The sequence indices, each with its published source. `window` is the hydropathy window (9 when 0 or absent).
pub fn indices(text: &str, window: Option<u32>) -> Indices {
    let c = p::clean(text);
    let s = &c.seq;
    let inst = p::instability(s);
    Indices {
        length: s.len(), unknown: c.unknown,
        instability: Instability {
            value: inst,
            verdict: if inst.is_finite() { if inst > 40.0 { "predicted unstable" } else { "predicted stable" } } else { "too short" }.into(),
            threshold: 40.0, source: source("instability").into(),
        },
        aliphatic: Valued { value: p::aliphatic(s), source: source("aliphatic").into() },
        gravy: Valued { value: p::gravy(s), source: source("hydropathy").into() },
        hydropathy: p::hydropathy(s, match window { Some(w) if w != 0 => w, _ => 9 }),
    }
}

/// Options of the wheel and the moment. `angle` is the turn between neighbours in degrees (100 when absent); `scale` is `"kd"` or
/// `"eisenberg"`; `from` and `to` pick a stretch of the cleaned sequence (as `slice`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MomentOpts {
    pub angle: Option<f64>,
    pub scale: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub window: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WheelPoint { pub index: usize, pub aa: String, pub angle: f64, pub x: f64, pub y: f64, pub h: f64 }

/// Position on a helical wheel: residue i sits i x angle degrees round from the top, radius 1, y up.
pub fn wheel(text: &str, o: &MomentOpts) -> Vec<WheelPoint> {
    let angle = o.angle.unwrap_or(100.0);
    let sc = scale(o.scale.as_deref().unwrap_or(""));
    let s = p::clean(text).seq;
    s.chars().enumerate().map(|(i, aa)| {
        let deg = (i as f64 * angle) % 360.0;
        let r = deg * std::f64::consts::PI / 180.0;
        WheelPoint { index: i, aa: aa.to_string(), angle: deg, x: r.sin(), y: r.cos(), h: at(&sc.values, aa) }
    }).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Moment {
    pub mu: f64,
    #[serde(rename = "perResidue")]
    pub per_residue: f64,
    pub direction: f64,
    pub n: usize,
    pub angle: f64,
    pub scale: String,
    #[serde(rename = "scaleStatus")]
    pub scale_status: String,
    pub source: String,
}

/// The hydrophobic moment of a stretch.
pub fn moment(text: &str, o: &MomentOpts) -> Moment {
    let angle = o.angle.unwrap_or(100.0);
    let sc = scale(o.scale.as_deref().unwrap_or(""));
    let all = p::clean(text).seq;
    let s = js::slice(all.as_bytes(), o.from.unwrap_or(0), o.to.unwrap_or(all.len() as i64));
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    for (i, &ch) in s.iter().enumerate() {
        let r = (i as f64 * angle) * std::f64::consts::PI / 180.0;
        let h = sc.values[ch as usize];
        sx += h * r.sin();
        sy += h * r.cos();
    }
    let mu = (sx * sx + sy * sy).sqrt();
    Moment {
        mu, per_residue: if !s.is_empty() { mu / s.len() as f64 } else { f64::NAN },
        direction: (((sx.atan2(sy) * 180.0 / std::f64::consts::PI) + 360.0) % 360.0),
        n: s.len(), angle,
        scale: match o.scale.as_deref() { Some(x) if !x.is_empty() => x.to_string(), _ => "kd".to_string() },
        scale_status: sc.status.clone(), source: source("moment").into(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScanPoint { pub start: usize, pub mu: f64, #[serde(rename = "perResidue")] pub per_residue: f64 }

/// The moment of every window along the sequence (`window` is 11 when absent or 0).
pub fn moment_scan(text: &str, o: &MomentOpts) -> Vec<ScanPoint> {
    let w = match o.window { Some(w) if w != 0 => w as usize, _ => 11 };
    let s = p::clean(text).seq;
    let mut out = Vec::new();
    let mut i = 0;
    while i + w <= s.len() {
        let m = moment(&s, &MomentOpts { from: Some(i as i64), to: Some((i + w) as i64), angle: o.angle, scale: o.scale.clone(), window: None });
        out.push(ScanPoint { start: i, mu: m.mu, per_residue: m.per_residue });
        i += 1;
    }
    out
}
