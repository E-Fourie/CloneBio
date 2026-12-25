//! Overlap design for homology-based assembly: kit presets and an optimiser that chooses, for every joint, how long
//! the shared stretch is and how much of it each side contributes, then writes the primers.
//! Port of `main:app/js/core/overlapdesign.js`.
//!
//! The presets are GENERIC parameter sets (a length range and a melting-temperature target for the overlap). They
//! are not any manufacturer's protocol. The table is `data/overlap-presets.json`, exported from the JS (with the
//! evidence notes and checked flags), so it cannot drift.
//! Sequences are ASCII, so positions are byte positions.

use crate::dna;
use crate::fold;
use crate::pcr::{self, cmp_f, PenaltyOpts, SiteOpts};
use crate::primers as pr;
use crate::thermo::{self, js_to_fixed};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub const GC_LOW: f64 = 40.0;
pub const GC_HIGH: f64 = 60.0;
pub const RUN_FROM: usize = 5;
pub const HAIRPIN_DG: f64 = -2.0;
pub const DIMER_DG: f64 = -6.0;
pub const REPEAT_PENALTY: f64 = 20.0;
pub const LENGTH_WEIGHT: f64 = 0.02;
pub const BALANCE_WEIGHT: f64 = 0.01;
pub const BIND_MIN: i64 = 18;
pub const BIND_MAX: i64 = 30;
pub const BIND_TM: f64 = 60.0;

/// A kit preset. A custom preset may leave out everything but the three numbers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(rename = "minOverlap")]
    pub min_overlap: i64,
    #[serde(rename = "maxOverlap")]
    pub max_overlap: i64,
    #[serde(rename = "targetTm")]
    pub target_tm: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub citation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(rename = "rangeChecked", skip_serializing_if = "Option::is_none")]
    pub range_checked: Option<bool>,
    #[serde(rename = "citationChecked", skip_serializing_if = "Option::is_none")]
    pub citation_checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

pub fn presets() -> &'static BTreeMap<String, Preset> {
    static P: OnceLock<BTreeMap<String, Preset>> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(include_str!("../data/overlap-presets.json")).expect("overlap-presets.json is valid"))
}

/// A preset by id (`None` for an unknown id).
pub fn preset_of(id: &str) -> Option<&'static Preset> { presets().get(id) }

/// A preset named by id or given whole.
#[derive(Debug, Clone)]
pub enum PresetRef<'a> {
    Id(&'a str),
    Given(&'a Preset),
}
impl PresetRef<'_> {
    fn resolve(&self) -> Option<Preset> {
        match self { PresetRef::Id(i) => preset_of(i).cloned(), PresetRef::Given(p) => Some((*p).clone()) }
    }
}

fn gc_of(s: &str) -> f64 {
    if s.is_empty() { 0.0 } else { (100.0 * s.bytes().filter(|b| *b == b'G' || *b == b'C').count() as f64) / s.len() as f64 }
}
fn has_non_acgt(s: &str) -> bool { s.bytes().any(|b| !matches!(b, b'A' | b'C' | b'G' | b'T')) }

/// Context of `score_overlap` and `optimise_junction`: Tm conditions and the other sequences to check for repeats.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Ctx {
    pub conditions: Value,
    pub others: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Score {
    pub pen: f64,
    pub notes: Vec<String>,
    pub tm: f64,
    pub gc: f64,
    pub hairpin: f64,
    #[serde(rename = "selfDimer")]
    pub self_dimer: f64,
}

/// Penalty (lower is better) and notes for one candidate overlap sequence.
pub fn score_overlap(o: &str, preset: &Preset, ctx: &Ctx) -> Score {
    let mut notes: Vec<String> = Vec::new();
    let tm = thermo::tm_overlap(o, &ctx.conditions).tm;
    let gc = gc_of(o);
    let mut pen = (tm - preset.target_tm).abs();
    if gc < GC_LOW { pen += (GC_LOW - gc) * 0.2; notes.push(format!("GC {}% is low", js_to_fixed(gc, 0))) }
    else if gc > GC_HIGH { pen += (gc - GC_HIGH) * 0.2; notes.push(format!("GC {}% is high", js_to_fixed(gc, 0))) }
    let run = pr::longest_run(o);
    if run >= RUN_FROM { pen += (run - RUN_FROM + 1) as f64 * 2.0; notes.push(format!("run of {run} of one base")) }
    let hp = fold::hairpin(o);
    let dm = fold::dimer(o, o);
    if hp.dg < HAIRPIN_DG { pen += (HAIRPIN_DG - hp.dg) * 1.5; notes.push(format!("can fold into a hairpin ({} kcal/mol)", js_to_fixed(hp.dg, 1))) }
    if dm.dg < DIMER_DG { pen += DIMER_DG - dm.dg; notes.push(format!("can pair with itself ({} kcal/mol)", js_to_fixed(dm.dg, 1))) }
    for other in &ctx.others {
        if other.contains(o) || other.contains(&dna::reverse_complement(o)) {
            pen += REPEAT_PENALTY;
            notes.push("also occurs inside a piece, so the joint could form in the wrong place".into());
            break;
        }
    }
    pen += LENGTH_WEIGHT * o.len() as f64;
    Score { pen, notes, tm, gc, hairpin: hp.dg, self_dimer: dm.dg }
}

/// Options of `optimise_junction`. A side that is "fixed" cannot be given a tail, so the other side carries the
/// whole overlap. `top` (default 3) is how many alternatives to list.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct JunctionOpts {
    pub left_mode: Option<String>,
    pub right_mode: Option<String>,
    pub conditions: Value,
    pub others: Vec<String>,
    pub top: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Alternative {
    pub a: usize,
    pub b: usize,
    pub overlap: String,
    pub tm: f64,
    pub pen: f64,
}

/// The best overlap between two ends.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Junction {
    /// Bases taken from the end of the left piece.
    pub a: usize,
    /// Bases taken from the start of the right piece.
    pub b: usize,
    pub overlap: String,
    pub length: usize,
    pub pen: f64,
    pub notes: Vec<String>,
    pub tm: f64,
    pub gc: f64,
    pub hairpin: f64,
    #[serde(rename = "selfDimer")]
    pub self_dimer: f64,
    pub alternatives: Vec<Alternative>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

/// A junction, or `{ error }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum JunctionResult {
    Error { error: String },
    Ok(Box<Junction>),
}

/// The best overlap between the end of `left` and the start of `right` for a preset.
pub fn optimise_junction(left: &str, right: &str, preset_in: &PresetRef, opts: &JunctionOpts) -> JunctionResult {
    let Some(preset) = preset_in.resolve() else { return JunctionResult::Error { error: "Unknown preset.".into() } };
    let (lm, rm) = (opts.left_mode.as_deref().unwrap_or("pcr"), opts.right_mode.as_deref().unwrap_or("pcr"));
    let top = opts.top.unwrap_or(3);
    let (l, r) = (left.to_uppercase(), right.to_uppercase());
    if lm == "fixed" && rm == "fixed" {
        return JunctionResult::Error { error: "Neither piece is amplified, so no primers can create an overlap; the pieces must already share one.".into() };
    }
    let ctx = Ctx { conditions: opts.conditions.clone(), others: opts.others.clone() };
    let mut cands: Vec<Junction> = Vec::new();
    let mut len = preset.min_overlap;
    while len <= preset.max_overlap {
        for a in 0..=len.max(-1) {
            let b = len - a;
            if lm == "fixed" && b > 0 { continue }
            if rm == "fixed" && a > 0 { continue }
            if a as usize > l.len() || b as usize > r.len() { continue }
            let o = format!("{}{}", &l[l.len() - a as usize..], &r[..b as usize]);
            if has_non_acgt(&o) { continue }
            let sc = score_overlap(&o, &preset, &ctx);
            let both = lm == "pcr" && rm == "pcr";
            cands.push(Junction {
                a: a as usize, b: b as usize, overlap: o, length: len as usize,
                pen: sc.pen + if both { BALANCE_WEIGHT * (a - b).abs() as f64 } else { 0.0 },
                notes: sc.notes, tm: sc.tm, gc: sc.gc, hairpin: sc.hairpin, self_dimer: sc.self_dimer, alternatives: vec![], preset: None,
            });
        }
        len += 1;
    }
    if cands.is_empty() { return JunctionResult::Error { error: format!("No overlap of {} to {} bases can be made from these ends.", preset.min_overlap, preset.max_overlap) } }
    cands.sort_by(|x, y| {
        cmp_f(x.pen, y.pen)
            .then(x.length.cmp(&y.length))
            .then((x.a as i64 - x.b as i64).abs().cmp(&(y.a as i64 - y.b as i64).abs()))
            .then(x.a.cmp(&y.a))
    });
    let alternatives = cands.iter().skip(1).take(top).map(|c| Alternative { a: c.a, b: c.b, overlap: c.overlap.clone(), tm: c.tm, pen: c.pen }).collect();
    let mut best = cands.swap_remove(0);
    best.alternatives = alternatives;
    best.preset = preset.id.clone();
    JunctionResult::Ok(Box::new(best))
}

struct Bind {
    binding: String,
    pen: f64,
    notes: Vec<String>,
    tm: f64,
}

/// The best annealing part for a primer at the start (`start`) or end of a piece, by the same penalty as the PCR designer.
fn bind_best(seq: &str, start_side: bool, conditions: &Value) -> Option<Bind> {
    let mut best: Option<Bind> = None;
    let mut len = BIND_MIN;
    while len <= BIND_MAX.min(seq.len() as i64) {
        let b = if start_side { seq[..len as usize].to_string() } else { dna::reverse_complement(&seq[seq.len() - len as usize..]) };
        len += 1;
        if has_non_acgt(&b) { continue }
        let sites = pcr::binding_sites(seq, false, &b, &SiteOpts { min_exact: Some(b.len().min(14)), ..Default::default() }).len();
        let sc = pcr::primer_penalty(&b, &PenaltyOpts { target_tm: BIND_TM, conditions }, sites);
        if best.as_ref().is_none_or(|x| sc.pen < x.pen) { best = Some(Bind { binding: b, pen: sc.pen, notes: sc.notes, tm: sc.info.tm }) }
    }
    best
}

/// A piece to join: an optional name, its letters and whether it is amplified (`pcr`, the default) or `fixed`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PieceIn {
    pub name: Option<String>,
    pub seq: String,
    pub mode: Option<String>,
}

/// Options of `plan_assembly`: `linear` (the last piece does not join the first) and `conditions`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PlanOpts {
    pub linear: bool,
    pub conditions: Value,
}

/// One joint of a plan: the chosen overlap, or the error.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanJunction {
    pub between: [usize; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlap: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gc: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alternatives: Option<Vec<Alternative>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanPrimer {
    pub name: String,
    pub tail: String,
    pub binding: String,
    pub seq: String,
    pub tm: f64,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanPiece {
    pub name: String,
    pub mode: String,
    pub length: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fwd: Option<PlanPrimer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rev: Option<PlanPrimer>,
    #[serde(rename = "productLength", skip_serializing_if = "Option::is_none")]
    pub product_length: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    pub preset: Preset,
    pub junctions: Vec<PlanJunction>,
    pub pieces: Vec<PlanPiece>,
    pub notes: Vec<String>,
}

fn js_or_undefined(o: &Option<String>) -> String { o.clone().unwrap_or_else(|| "undefined".into()) }

/// Plans a whole assembly. Pieces are in the order they join; the last joins the first unless `linear`.
pub fn plan_assembly(pieces: &[PieceIn], preset_in: &PresetRef, o: &PlanOpts) -> Result<Plan, String> {
    let Some(preset) = preset_in.resolve() else {
        return Err(format!("Unknown preset: {}", match preset_in { PresetRef::Id(i) => i.to_string(), PresetRef::Given(_) => "[object Object]".into() }));
    };
    let n = pieces.len();
    let s: Vec<String> = pieces.iter().map(|p| p.seq.to_uppercase()).collect();
    let mut out = Plan {
        preset: preset.clone(), junctions: vec![], pieces: vec![],
        notes: vec![format!(
            "Generic {} starting values ({} to {} bases, overlap Tm near {} °C): {}",
            js_or_undefined(&preset.label), preset.min_overlap, preset.max_overlap, thermo::js_num_str(preset.target_tm), js_or_undefined(&preset.note)
        )],
    };
    if n < 2 {
        out.notes.push("Add at least two pieces.".into());
        return Ok(out);
    }
    let count = if o.linear { n - 1 } else { n };
    let pref = PresetRef::Given(&preset);
    for i in 0..count {
        let j = (i + 1) % n;
        let mut others: Vec<String> = s.iter().enumerate().filter(|(k, _)| *k != i && *k != j).map(|(_, x)| x.clone()).collect();
        others.push(s[i].clone());
        others.push(s[j].clone());
        let jo = JunctionOpts {
            left_mode: Some(pieces[i].mode.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| "pcr".into())),
            right_mode: Some(pieces[j].mode.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| "pcr".into())),
            conditions: o.conditions.clone(), others, top: None,
        };
        let empty = PlanJunction { between: [i, j], a: None, b: None, overlap: None, length: None, tm: None, gc: None, notes: None, alternatives: None, error: None };
        match optimise_junction(&s[i], &s[j], &pref, &jo) {
            JunctionResult::Error { error } => {
                out.notes.push(format!("Joint {} to {}: {}", i + 1, j + 1, error));
                out.junctions.push(PlanJunction { error: Some(error), ..empty });
            }
            JunctionResult::Ok(r) => out.junctions.push(PlanJunction {
                a: Some(r.a), b: Some(r.b), overlap: Some(r.overlap), length: Some(r.length), tm: Some(r.tm), gc: Some(r.gc), notes: Some(r.notes), alternatives: Some(r.alternatives), ..empty
            }),
        }
    }
    for (i, p) in pieces.iter().enumerate() {
        let name = p.name.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| format!("piece {}", i + 1));
        let mode = p.mode.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| "pcr".into());
        let mut info = PlanPiece { name: name.clone(), mode: mode.clone(), length: s[i].len(), fwd: None, rev: None, product_length: None };
        if mode == "pcr" {
            let prev_j = out.junctions.iter().find(|x| x.between[1] == i && x.error.is_none());
            let next_j = out.junctions.iter().find(|x| x.between[0] == i && x.error.is_none());
            let f = bind_best(&s[i], true, &o.conditions);
            let r = bind_best(&s[i], false, &o.conditions);
            match (f, r) {
                (Some(f), Some(r)) => {
                    let prev_seq = prev_j.map(|j| s[j.between[0]].as_str()).unwrap_or("");
                    let next_seq = next_j.map(|j| s[j.between[1]].as_str()).unwrap_or("");
                    let ftail = match prev_j.and_then(|j| j.a).filter(|a| *a > 0) { Some(a) => prev_seq[prev_seq.len() - a..].to_string(), None => String::new() };
                    let rtail = match next_j.and_then(|j| j.b).filter(|b| *b > 0) { Some(b) => dna::reverse_complement(&next_seq[..b]), None => String::new() };
                    info.fwd = Some(PlanPrimer { name: format!("{name}_F"), seq: format!("{ftail}{}", f.binding), tail: ftail.clone(), binding: f.binding, tm: f.tm, notes: f.notes });
                    info.rev = Some(PlanPrimer { name: format!("{name}_R"), seq: format!("{rtail}{}", r.binding), tail: rtail.clone(), binding: r.binding, tm: r.tm, notes: r.notes });
                    info.product_length = Some(ftail.len() + s[i].len() + rtail.len());
                }
                _ => out.notes.push(format!("{name}: no annealing part with a usable melting temperature could be made from the ends of the piece.")),
            }
        }
        out.pieces.push(info);
    }
    if preset.id.as_deref() == Some("user") {
        out.notes.push("For USER, replace one T inside each tail with a uracil (deoxyuridine) when ordering the primers; the uracil should not be in the annealing part.".into());
    }
    Ok(out)
}
