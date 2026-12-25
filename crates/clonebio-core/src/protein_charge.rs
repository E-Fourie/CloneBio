//! Charge against pH and the isoelectric point as a range over several sets of pK values. Port of `main:app/js/core/protein-charge.js`.
//!
//! Each ionisable group contributes a fraction of a charge by the Henderson-Hasselbalch relation: a group with pK, positive when
//! protonated (N-end, Lys, Arg, His), is +1 / (1 + 10^(pH - pK)); a group that is negative when deprotonated (C-end, Asp, Glu, Cys,
//! Tyr) is -1 / (1 + 10^(pK - pH)). The pI is the pH where the sum is zero; the charge falls as pH rises, so it is found by bisection
//! between 0 and 14. A range is shown because published pK sets disagree and because every real protein shifts pK values with its
//! surroundings.

use crate::protein::{self as p, js};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// One published set of pK values.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PkaSet {
    pub id: String,
    pub name: String,
    pub source: String,
    /// `"verified"` or `"UNVERIFIED"`.
    pub status: String,
    #[serde(rename = "checkedOn", default)]
    pub checked_on: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    pub nterm: f64,
    pub cterm: f64,
    /// pK of the K, R, H, D, E, C and Y side chains.
    pub side: BTreeMap<String, f64>,
    /// N-end pK that depends on the first residue, where the set has one.
    #[serde(rename = "ntermByResidue", default)]
    pub nterm_by_residue: Option<BTreeMap<String, f64>>,
    #[serde(rename = "ctermByResidue", default)]
    pub cterm_by_residue: Option<BTreeMap<String, f64>>,
}

/// The built-in sets, Bjellqvist first (the one used when a name is not found).
pub fn all_sets() -> &'static [PkaSet] {
    static S: OnceLock<Vec<PkaSet>> = OnceLock::new();
    S.get_or_init(|| serde_json::from_str(include_str!("../data/pka-sets.json")).expect("pka-sets.json is valid"))
}

/// What `sets()` lists about each set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetInfo {
    pub id: String,
    pub name: String,
    pub source: String,
    pub status: String,
    #[serde(rename = "checkedOn", skip_serializing_if = "Option::is_none")]
    pub checked_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

pub fn sets() -> Vec<SetInfo> {
    all_sets().iter().map(|s| SetInfo { id: s.id.clone(), name: s.name.clone(), source: s.source.clone(), status: s.status.clone(), checked_on: s.checked_on.clone(), note: s.note.clone() }).collect()
}

/// The set with this id; the first set when there is none of that name.
pub fn find(id: &str) -> &'static PkaSet { all_sets().iter().find(|s| s.id == id).unwrap_or(&all_sets()[0]) }

fn side(s: &PkaSet, k: &str) -> f64 { s.side.get(k).copied().unwrap_or(f64::NAN) }

/// Net charge at a pH. `disulfides` is the number of Cys pairs held in disulfides, which do not ionise.
pub fn charge(text: &str, ph: f64, set: &PkaSet, disulfides: f64) -> f64 {
    let seq = p::clean(text).seq;
    let c = p::counts(&seq);
    if seq.is_empty() { return 0.0 }
    let d = if disulfides.is_nan() { 0.0 } else { disulfides };
    let free = (c.f('C') - 2.0 * d.floor().max(0.0)).max(0.0);
    let count = |k: &str| match k { "K" => c.f('K'), "R" => c.f('R'), "H" => c.f('H'), "D" => c.f('D'), "E" => c.f('E'), "C" => free, _ => c.f('Y') };
    let first = seq[..1].to_string();
    let last = seq[seq.len() - 1..].to_string();
    let n_pk = set.nterm_by_residue.as_ref().and_then(|m| m.get(&first)).copied().unwrap_or(set.nterm);
    let c_pk = set.cterm_by_residue.as_ref().and_then(|m| m.get(&last)).copied().unwrap_or(set.cterm);
    let mut q = 1.0 / (10f64.powf(ph - n_pk) + 1.0) - 1.0 / (10f64.powf(c_pk - ph) + 1.0);
    for k in ["K", "R", "H"] { q += count(k) / (10f64.powf(ph - side(set, k)) + 1.0) }
    for k in ["D", "E", "C", "Y"] { q -= count(k) / (10f64.powf(side(set, k) - ph) + 1.0) }
    q
}

/// The pH where the charge is zero, by 80 halvings of 0 to 14 (NaN for an empty sequence).
pub fn isoelectric_point(text: &str, set: &PkaSet, disulfides: f64) -> f64 {
    let seq = p::clean(text).seq;
    if seq.is_empty() { return f64::NAN }
    let (mut lo, mut hi) = (0.0, 14.0);
    for _ in 0..80 {
        let mid = (lo + hi) / 2.0;
        if charge(&seq, mid, set, disulfides) > 0.0 { lo = mid } else { hi = mid }
    }
    (lo + hi) / 2.0
}

/// Options of [`curve`] and [`pi_range`]: pH from, to and step (0, 14 and 0.1 when absent), the set ids (all when absent) and the
/// number of disulfide pairs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CurveOpts {
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub step: Option<f64>,
    pub sets: Option<Vec<String>>,
    pub disulfides: Option<f64>,
}

fn chosen(o: &CurveOpts) -> Vec<&'static PkaSet> {
    match &o.sets { Some(ids) => ids.iter().map(|i| find(i)).collect(), None => all_sets().iter().collect() }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Series {
    pub id: String,
    pub name: String,
    pub status: String,
    pub charge: Vec<f64>,
    #[serde(rename = "pI")]
    pub pi: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Curve {
    #[serde(rename = "pH")]
    pub ph: Vec<f64>,
    pub series: Vec<Series>,
}

/// Charge over a range of pH for each set, with each set's pI.
pub fn curve(text: &str, o: &CurveOpts) -> Curve {
    let from = o.from.unwrap_or(0.0);
    let to = o.to.unwrap_or(14.0);
    let step = match o.step { Some(s) if s != 0.0 && !s.is_nan() => s, _ => 0.1 };
    let dis = o.disulfides.unwrap_or(0.0);
    let list = chosen(o);
    let mut ph = Vec::new();
    let mut i = 0.0f64;
    while from + i * step <= to + 1e-9 {
        ph.push(js::round((from + i * step) * 1e6) / 1e6);
        i += 1.0;
    }
    let series = list.iter().map(|s| Series {
        id: s.id.clone(), name: s.name.clone(), status: s.status.clone(),
        charge: ph.iter().map(|&x| charge(text, x, s, dis)).collect(),
        pi: isoelectric_point(text, s, dis),
    }).collect();
    Curve { ph, series }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PerSet { pub id: String, pub name: String, pub status: String, #[serde(rename = "pI")] pub pi: f64 }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VerifiedRange { pub min: f64, pub max: f64, pub n: usize }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PiRange {
    #[serde(rename = "perSet")]
    pub per_set: Vec<PerSet>,
    pub min: f64,
    pub max: f64,
    pub spread: f64,
    pub verified: Option<VerifiedRange>,
}

/// The pI under each set, and the range they span.
pub fn pi_range(text: &str, o: &CurveOpts) -> PiRange {
    let dis = o.disulfides.unwrap_or(0.0);
    let per_set: Vec<PerSet> = chosen(o).iter().map(|s| PerSet { id: s.id.clone(), name: s.name.clone(), status: s.status.clone(), pi: isoelectric_point(text, s, dis) }).collect();
    let vals: Vec<f64> = per_set.iter().map(|x| x.pi).filter(|v| v.is_finite()).collect();
    let ver: Vec<f64> = per_set.iter().filter(|x| x.status == "verified").map(|x| x.pi).filter(|v| v.is_finite()).collect();
    if vals.is_empty() { return PiRange { per_set, min: f64::NAN, max: f64::NAN, spread: f64::NAN, verified: None } }
    let mn = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
    let mx = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (min, max) = (mn(&vals), mx(&vals));
    let verified = if ver.is_empty() { None } else { Some(VerifiedRange { min: mn(&ver), max: mx(&ver), n: ver.len() }) };
    PiRange { per_set, min, max, spread: max - min, verified }
}
