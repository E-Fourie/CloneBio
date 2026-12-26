//! Primer pair design on a template with limits the person sets. Port of `main:app/js/core/primerdesign.js`.
//!
//! The limits: a target the product must contain, a product size range, primer length, Tm and GC limits, a G or C
//! clamp, and masks (regions no primer may touch) and variants (known differences between individuals that a primer
//! should not sit on). Every candidate is tested against hard limits first; the number lost to each limit is
//! returned, so when nothing passes the person can see which limit to relax. Candidates that pass are ranked by the
//! penalty of `pcr::primer_penalty` plus pair terms. Coordinates are 0-based, half-open, on the template's top
//! strand; a reverse primer is given by the top-strand range it covers and its own 5' to 3' sequence.

use crate::dna;
use crate::fold;
use crate::pcr::{self, PenaltyOpts, SiteOpts};
use crate::primers as pr;
use crate::thermo::{self, TmOpts};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};

/// The rules a candidate can fail, in the order the failure note lists them.
pub const RULES: [&str; 7] = ["ambiguous", "masked", "variant", "gc", "clamp", "run", "tm"];

/// A half-open range on the template's top strand.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Range {
    pub from: Option<i64>,
    pub to: Option<i64>,
}

/// A variant: a position, or a range (`to` defaults to `from + 1`).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(untagged)]
pub enum Variant {
    Pos(i64),
    Span { from: i64, to: Option<i64> },
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Limit<T> { pub min: Option<T>, pub max: Option<T> }

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct TmLimit { pub min: Option<f64>, pub opt: Option<f64>, pub max: Option<f64> }

/// Everything `design_primers` takes; every field has the default of the JS (`DEFAULTS`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Opts {
    /// The target the product must contain (required).
    pub target: Option<Range>,
    /// Product size range (default 100 to 1000).
    pub product: Limit<i64>,
    /// Primer length (default 18 to 30).
    pub len: Limit<i64>,
    /// Tm limits and the optimum (default 57, 60, 63).
    pub tm: TmLimit,
    /// GC percent (default 40 to 60).
    pub gc: Limit<f64>,
    /// G or C among the last five bases (default 1 to 3).
    pub clamp: Limit<usize>,
    pub masks: Vec<Range>,
    pub variants: Vec<Variant>,
    pub variant_end3: Option<i64>,
    /// "end3" (default) or "anywhere".
    pub variant_avoid: Option<String>,
    /// Treat lower-case runs in the template as masks.
    pub soft_mask: bool,
    pub max_tm_diff: Option<f64>,
    pub max_run: Option<usize>,
    pub top: Option<usize>,
    pub shortlist: Option<usize>,
    pub conditions: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub seq: String,
    pub from: usize,
    pub to: usize,
    pub tm: f64,
    pub cheap: f64,
    pub gc: f64,
    pub clamp: usize,
    pub hairpin: f64,
    #[serde(rename = "selfDimer")]
    pub self_dimer: f64,
    #[serde(rename = "threePrime")]
    pub three_prime: f64,
    pub sites: usize,
    pub pen: f64,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cross {
    pub dg: f64,
    #[serde(rename = "endsAt3")]
    pub ends_at3: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pair {
    pub fwd: Candidate,
    pub rev: Candidate,
    pub size: i64,
    #[serde(rename = "tmDiff")]
    pub tm_diff: f64,
    pub cross: Cross,
    pub penalty: f64,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Rejected {
    pub fwd: BTreeMap<String, usize>,
    pub rev: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Counts {
    pub fwd: usize,
    pub rev: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Design {
    pub pairs: Vec<Pair>,
    pub rejected: Rejected,
    pub candidates: Counts,
    pub notes: Vec<String>,
}

fn overlaps(a0: i64, a1: i64, b0: i64, b1: i64) -> bool { a0 < b1 && b0 < a1 }

/// `a - b || c - d || ...` as a sort comparator.
fn chain(terms: &[f64]) -> Ordering {
    for t in terms { if *t != 0.0 && !t.is_nan() { return if *t < 0.0 { Ordering::Less } else { Ordering::Greater } } }
    Ordering::Equal
}

struct Raw { seq: String, from: usize, to: usize, tm: f64, cheap: f64 }

/// Designs primer pairs for `template` (letters are upper-cased; other characters are dropped).
pub fn design_primers(template: &str, opts: &Opts) -> Result<Design, String> {
    let product = (opts.product.min.unwrap_or(100), opts.product.max.unwrap_or(1000));
    let len = (opts.len.min.unwrap_or(18), opts.len.max.unwrap_or(30));
    let tm = (opts.tm.min.unwrap_or(57.0), opts.tm.opt.unwrap_or(60.0), opts.tm.max.unwrap_or(63.0));
    let gc = (opts.gc.min.unwrap_or(40.0), opts.gc.max.unwrap_or(60.0));
    let clamp = (opts.clamp.min.unwrap_or(1), opts.clamp.max.unwrap_or(3));
    let variant_end3 = opts.variant_end3.unwrap_or(5);
    let anywhere = opts.variant_avoid.as_deref() == Some("anywhere");
    let max_tm_diff = opts.max_tm_diff.unwrap_or(3.0);
    let max_run = opts.max_run.unwrap_or(4);
    let top_n = opts.top.unwrap_or(5);
    let shortlist_n = opts.shortlist.unwrap_or(40);

    let seq: String = template.to_uppercase().chars().filter(|c| c.is_ascii_uppercase()).collect();
    let n = seq.len() as i64;
    let target = opts.target.and_then(|t| Some((t.from?, t.to?)));
    let Some(t) = target.filter(|t| t.0 >= 0 && t.1 > t.0 && t.1 <= n) else { return Err("Choose a target range inside the template.".into()) };
    let mut masks: Vec<(i64, i64)> = opts.masks.iter().map(|m| (m.from.unwrap_or(0), m.to.unwrap_or(0))).collect();
    if opts.soft_mask {
        let letters: Vec<char> = template.chars().filter(|c| c.is_ascii_alphabetic()).collect();
        let mut start: i64 = -1;
        for i in 0..=letters.len() {
            let low = i < letters.len() && letters[i].is_ascii_lowercase();
            if low && start < 0 { start = i as i64 }
            if !low && start >= 0 { masks.push((start, i as i64)); start = -1 }
        }
    }
    let variants: Vec<(i64, i64)> = opts.variants.iter().map(|v| match v { Variant::Pos(p) => (*p, *p + 1), Variant::Span { from, to } => (*from, to.unwrap_or(*from + 1)) }).collect();
    let mut notes: Vec<String> = Vec::new();
    let mut rejected = Rejected::default();
    if product.1 < t.1 - t.0 { notes.push(format!("The largest product allowed ({}) is shorter than the target ({}).", product.1, t.1 - t.0)) }

    // test one candidate (top-strand range [from, to), side 'fwd' or 'rev'); returns the rule that failed, or None
    let test = |from: i64, to: i64, fwd_side: bool, primer: &str| -> Option<&'static str> {
        if primer.bytes().any(|b| !matches!(b, b'A' | b'C' | b'G' | b'T')) { return Some("ambiguous") }
        if masks.iter().any(|m| overlaps(from, to, m.0, m.1)) { return Some("masked") }
        for v in &variants {
            if !overlaps(from, to, v.0, v.1) { continue }
            if anywhere { return Some("variant") }
            let end3 = if fwd_side { (to - variant_end3, to) } else { (from, from + variant_end3) };
            if overlaps(v.0, v.1, end3.0, end3.1) { return Some("variant") }
        }
        let g = pr::gc_percent(primer);
        if g < gc.0 || g > gc.1 { return Some("gc") }
        let cl = primer.as_bytes()[primer.len().saturating_sub(5)..].iter().filter(|b| **b == b'G' || **b == b'C').count();
        if cl < clamp.0 || cl > clamp.1 { return Some("clamp") }
        if pr::longest_run(primer) > max_run { return Some("run") }
        let t = thermo::tm(primer, &opts.conditions, &TmOpts::role("binding")).tm;
        if !(t >= tm.0 && t <= tm.2) { return Some("tm") }
        None
    };

    let (mut fwd, mut rev): (Vec<Raw>, Vec<Raw>) = (vec![], vec![]);
    let s_lo = (t.1 - product.1).max(0);
    let e_hi = n.min(t.0 + product.1);
    let mut s = s_lo;
    while s <= t.0 {
        let mut l = len.0;
        while l <= len.1 && s + l <= n {
            let b = &seq[s as usize..(s + l) as usize];
            match test(s, s + l, true, b) {
                Some(why) => *rejected.fwd.entry(why.into()).or_insert(0) += 1,
                None => fwd.push(Raw { seq: b.to_string(), from: s as usize, to: (s + l) as usize, tm: 0.0, cheap: 0.0 }),
            }
            l += 1;
        }
        s += 1;
    }
    let mut e = t.1;
    while e <= e_hi {
        let mut l = len.0;
        while l <= len.1 && e - l >= 0 {
            let b = dna::reverse_complement(&seq[(e - l) as usize..e as usize]);
            match test(e - l, e, false, &b) {
                Some(why) => *rejected.rev.entry(why.into()).or_insert(0) += 1,
                None => rev.push(Raw { seq: b, from: (e - l) as usize, to: e as usize, tm: 0.0, cheap: 0.0 }),
            }
            l += 1;
        }
        e += 1;
    }
    let (n_fwd, n_rev) = (fwd.len(), rev.len());
    // a cheap first ranking keeps the expensive checks (fold, binding search) to a shortlist
    let shortlist = |mut list: Vec<Raw>| -> Vec<Raw> {
        for c in list.iter_mut() {
            let t = thermo::tm(&c.seq, &opts.conditions, &TmOpts::role("binding")).tm;
            c.tm = t;
            c.cheap = (t - tm.1).abs() + 0.05 * c.seq.len() as f64;
        }
        list.sort_by(|a, b| chain(&[a.cheap - b.cheap, a.from as f64 - b.from as f64, a.to as f64 - b.to as f64]));
        list.truncate(shortlist_n);
        list
    };
    let (f_raw, r_raw) = (shortlist(fwd), shortlist(rev));
    let detail = |c: Raw| -> Candidate {
        let sites = pcr::binding_sites(&seq, false, &c.seq, &SiteOpts { min_exact: Some(c.seq.len().min(14)), ..Default::default() }).len();
        let sc = pcr::primer_penalty(&c.seq, &PenaltyOpts { target_tm: tm.1, conditions: &opts.conditions }, sites);
        let d = &sc.info;
        let mut notes = sc.notes.clone();
        if d.three_prime < -9.0 { notes.push("very stable 3′ end".into()) }
        let hit = variants.iter().filter(|v| overlaps(c.from as i64, c.to as i64, v.0, v.1)).count();
        if hit > 0 { notes.push(format!("covers {} away from the 3′ end", if hit == 1 { "a variant".to_string() } else { format!("{hit} variants") })) }
        Candidate {
            gc: d.gc, clamp: d.clamp, hairpin: d.hairpin.dg, self_dimer: d.self_dimer.dg, three_prime: d.three_prime, sites,
            pen: sc.pen + if d.three_prime < -9.0 { 2.0 + (-9.0 - d.three_prime) } else { 0.0 }, notes, warnings: d.warnings.clone(),
            seq: c.seq, from: c.from, to: c.to, tm: c.tm, cheap: c.cheap,
        }
    };
    let f_list: Vec<Candidate> = f_raw.into_iter().map(&detail).collect();
    let r_list: Vec<Candidate> = r_raw.into_iter().map(&detail).collect();
    let mut pairs: Vec<Pair> = Vec::new();
    for f in &f_list { for r in &r_list {
        let size = r.to as i64 - f.from as i64;
        if size < product.0 || size > product.1 { continue }
        let diff = (f.tm - r.tm).abs();
        if diff > max_tm_diff { continue }
        let cross = fold::dimer(&f.seq, &r.seq);
        let mut pen = f.pen + r.pen + 1.5 * diff + 0.001 * (size - product.0) as f64;
        let mut pn: Vec<String> = Vec::new();
        if cross.dg <= -8.0 { pen += -cross.dg - 7.0 }
        if cross.ends_at3 && cross.dg <= -5.0 { pen += 3.0; pn.push("the primers can pair at a 3′ end (primer-dimer risk)".into()) }
        pairs.push(Pair { fwd: f.clone(), rev: r.clone(), size, tm_diff: diff, cross: Cross { dg: cross.dg, ends_at3: cross.ends_at3 }, penalty: pen, notes: pn });
    } }
    pairs.sort_by(|a, b| chain(&[a.penalty - b.penalty, a.fwd.from as f64 - b.fwd.from as f64, a.rev.to as f64 - b.rev.to as f64]));
    let mut out: Vec<Pair> = Vec::new();
    let mut seen: HashSet<(usize, usize, usize, usize)> = HashSet::new();
    for p in pairs {
        if !seen.insert((p.fwd.from, p.fwd.to, p.rev.from, p.rev.to)) { continue }
        out.push(p);
        if out.len() >= top_n { break }
    }
    if out.is_empty() {
        let sum = |side: &BTreeMap<String, usize>| -> String {
            let parts: Vec<String> = RULES.iter().filter(|r| side.get(**r).copied().unwrap_or(0) > 0).map(|r| format!("{} by {}", side[*r], r)).collect();
            if parts.is_empty() { "none".into() } else { parts.join(", ") }
        };
        notes.push(format!(
            "No pair passes every limit. Forward candidates lost: {}. Reverse candidates lost: {}. {}",
            sum(&rejected.fwd), sum(&rejected.rev),
            if !f_list.is_empty() && !r_list.is_empty() { "Primers passed on both sides but no pair fits the product size and Tm difference limits." } else { "Relax the limit that removed the most." }
        ));
    }
    Ok(Design { pairs: out, rejected, candidates: Counts { fwd: n_fwd, rev: n_rev }, notes })
}
