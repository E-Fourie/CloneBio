//! Primer specificity against sequences the person supplies: where else a primer could bind, how well, and what
//! products a pair could make. Port of `main:app/js/core/primerspec.js`.
//!
//! NOT genome-wide: it looks only in the sequences it is given, and a primer with no other site here may still have
//! many elsewhere.
//!
//! Method. The target is indexed by every k-mer (default k = 8, packed two bits a base). A primer is looked up by
//! its last k bases (its 3' end, where a polymerase starts) on both strands: a site is a place where those k bases
//! match exactly. The rest of the primer is then compared base by base. Each mismatch costs a weight that is largest
//! at the 3' end and falls to 1 ten bases in: weight(d) = 1 + 3 * (W - d + 1) / W for d <= W = 10, else 1. The sum
//! is the site's score; a lower score means a tighter, more likely binding site. A site is kept when its score is at
//! most `maxScore`. Because the seed is exact, a site with a mismatch in its last k bases is never found.
//! Insertions and deletions are not searched. No melting temperature is calculated for imperfect sites. Every weight
//! and limit is the program's own setting (status UNVERIFIED, no source exists), written down so it can be read and
//! changed; nothing here is a published scoring scheme, and the result says so.
//!
//! Sequence text is handled as UTF-16 units, as in the JS.

use crate::dna;
use crate::thermo::js_is_space;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One setting, marked as the program's own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Limit {
    pub value: f64,
    pub status: String,
    pub source: Option<String>,
    pub note: String,
}

fn limit(value: f64, note: &str) -> Limit {
    Limit { value, status: "UNVERIFIED".into(), source: None, note: format!("{note} The program's own setting, not taken from any published source.") }
}

/// Every setting, each marked UNVERIFIED.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Limits {
    pub seed: Limit,
    pub window: Limit,
    #[serde(rename = "maxScore")]
    pub max_score: Limit,
    #[serde(rename = "maxProduct")]
    pub max_product: Limit,
    #[serde(rename = "maxBases")]
    pub max_bases: Limit,
    #[serde(rename = "maxSites")]
    pub max_sites: Limit,
}

pub fn limits() -> Limits {
    Limits {
        seed: limit(8.0, "Bases at the 3' end that must match exactly for a site to be found."),
        window: limit(10.0, "W: mismatches within this many bases of the 3' end are weighted more."),
        max_score: limit(8.0, "Sites with a weighted score above this are not reported."),
        max_product: limit(5000.0, "Longest product reported, in bases."),
        max_bases: limit(5000000.0, "Most bases of target sequence accepted in one check; larger input is refused so that nobody mistakes this for a genome search."),
        max_sites: limit(200.0, "Most sites kept for one primer."),
    }
}

pub const SCOPE_TEXT: &str = "This looks only in the sequences you gave. It is not a genome-wide check: a primer that has no other site here can still bind many places in a genome. The scoring and every limit are the program's own setting, not taken from any published source; this is not a published or measured model.";

const WINDOW: f64 = 10.0;

/// The penalty of a mismatch `d` bases from the 3' end (d = 1 is the last base).
pub fn mismatch_weight(d: f64) -> f64 { if d <= WINDOW { 1.0 + 3.0 * (WINDOW - d + 1.0) / WINDOW } else { 1.0 } }

fn code(c: u16) -> Option<u64> { match c { 65 => Some(0), 67 => Some(1), 71 => Some(2), 84 => Some(3), _ => None } }

fn clean16(s: &str) -> Vec<u16> { s.to_uppercase().chars().filter(|c| !js_is_space(*c)).collect::<String>().encode_utf16().collect() }
fn to_s(u: &[u16]) -> String { String::from_utf16_lossy(u) }

/// A sequence the person supplies to look in.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Target {
    pub name: String,
    pub seq: String,
    pub circular: bool,
}

/// A target with its k-mer table (`k-mer value -> start positions`).
#[derive(Debug, Clone)]
pub struct IndexTarget {
    pub name: String,
    pub length: usize,
    pub circular: bool,
    pub seq: String,
    pub table: HashMap<u64, Vec<usize>>,
    seq16: Vec<u16>,
}

#[derive(Debug, Clone)]
pub struct Index {
    pub k: usize,
    pub targets: Vec<IndexTarget>,
    pub bases: usize,
}

/// Indexes every k-mer of every target. `k` is 4 to 12 (default 8).
pub fn build_index(targets: &[Target], k: Option<usize>) -> Result<Index, String> {
    let k = match k { Some(k) if k != 0 => k, _ => 8 };
    if !(4..=12).contains(&k) { return Err("The seed length is 4 to 12.".into()) }
    let mut bases = 0;
    let mut out = Vec::new();
    let mask = 4u64.pow(k as u32);
    for t in targets {
        let seq16 = clean16(&t.seq);
        let n = seq16.len();
        bases += n;
        let mut table: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut text = seq16.clone();
        if t.circular { text.extend_from_slice(&seq16[..(k - 1).min(n)]) }
        let (mut h, mut valid) = (0u64, 0usize);
        for (i, &ch) in text.iter().enumerate() {
            let Some(c) = code(ch) else { valid = 0; h = 0; continue };
            h = (h * 4 + c) % mask;
            valid += 1;
            if valid >= k {
                let start = i + 1 - k;
                if start < n { table.entry(h).or_default().push(start) }
            }
        }
        out.push(IndexTarget { name: t.name.clone(), length: n, circular: t.circular, seq: to_s(&seq16), table, seq16 });
    }
    Ok(Index { k, targets: out, bases })
}

fn hash_of(kmer: &[u16]) -> Option<u64> {
    let mut h = 0u64;
    for &ch in kmer { h = h * 4 + code(ch)? }
    Some(h)
}

/// A primer to check: a name, its letters and how many 5' bases are a tail that does not pair.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PrimerIn {
    pub name: Option<String>,
    pub seq: String,
    pub tail: f64,
}

/// Options of `check`. `k`, `max_score` and `max_product` default to the limits.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CheckOpts {
    pub k: Option<usize>,
    pub max_score: Option<f64>,
    pub max_product: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Site {
    pub target: String,
    pub strand: i32,
    pub from: usize,
    pub to: usize,
    pub mismatches: usize,
    #[serde(rename = "mismatchFrom3")]
    pub mismatch_from3: Vec<usize>,
    pub score: f64,
    pub exact3: usize,
    pub perfect: bool,
    pub text: String,
    pub wraps: bool,
}

/// What the check found for one primer, or why it could not look.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrimerReport {
    pub name: String,
    pub seq: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annealing: Option<String>,
    pub sites: Vec<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub perfect: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capped: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Product {
    pub target: String,
    pub from: usize,
    pub to: usize,
    pub size: i64,
    pub fwd: String,
    pub rev: String,
    pub score: f64,
    pub intended: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scope {
    pub targets: usize,
    pub bases: usize,
    pub k: usize,
    #[serde(rename = "genomeWide")]
    pub genome_wide: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckReport {
    pub primers: Vec<PrimerReport>,
    pub products: Vec<Product>,
    pub scope: Scope,
    pub limits: Limits,
    pub notes: Vec<String>,
}

/// The result of `check`: a report, or `{ error }` when there is nothing to look in.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CheckResult {
    Error { error: String },
    Report(Box<CheckReport>),
}

fn cmp16(a: &str, b: &str) -> std::cmp::Ordering { a.encode_utf16().cmp(b.encode_utf16()) }

/// Looks for every place each primer could bind in `targets`, and the products a pair could make.
/// An `Err` is where the JS throws (a bad seed length).
pub fn check(primers: &[PrimerIn], targets: &[Target], opts: &CheckOpts) -> Result<CheckResult, String> {
    let lim = limits();
    let max_score = opts.max_score.unwrap_or(lim.max_score.value);
    let max_product = opts.max_product.unwrap_or(lim.max_product.value);
    let total: usize = targets.iter().map(|t| clean16(&t.seq).len()).sum();
    if targets.is_empty() || total == 0 { return Ok(CheckResult::Error { error: "Give at least one target sequence to look in.".into() }) }
    if total as f64 > lim.max_bases.value {
        return Ok(CheckResult::Error { error: format!("The target sequences hold {} bases; this check accepts at most {} (it is not a genome-wide search).", total, crate::thermo::js_num_str(lim.max_bases.value)) });
    }
    let k = match opts.k { Some(k) if k != 0 => k, _ => lim.seed.value as usize };
    let index = build_index(targets, Some(k))?;
    let notes = vec![SCOPE_TEXT.to_string()];
    let mut res: Vec<PrimerReport> = Vec::new();
    for pr in primers {
        let full16 = clean16(&pr.seq);
        let full = to_s(&full16);
        let tail = if pr.tail.is_nan() { 0 } else { pr.tail.max(0.0) as usize };
        let seq16: Vec<u16> = full16[tail.min(full16.len())..].to_vec();
        let seq = to_s(&seq16);
        let name = pr.name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "primer".into());
        let err = |error: String| PrimerReport { name: name.clone(), seq: full.clone(), error: Some(error), tail: None, annealing: None, sites: vec![], perfect: None, near: None, capped: None, verdict: None };
        if seq16.is_empty() || !seq16.iter().all(|c| code(*c).is_some()) {
            res.push(err("A primer must be A, C, G and T only (found other letters).".into()));
            continue;
        }
        if seq16.len() < k + 2 {
            res.push(err(format!("The annealing part is {} bases; at least {} are needed to search.", seq16.len(), k + 2)));
            continue;
        }
        let mut sites: Vec<Site> = Vec::new();
        let lp = seq16.len();
        let seed3 = &seq16[lp - k..];
        let seed_rc: Vec<u16> = to_s(seed3).bytes().rev().map(|b| dna::complement_base(b) as u16).collect();
        let rc_seq: Vec<u16> = seq.bytes().rev().map(|b| dna::complement_base(b) as u16).collect();
        let (hf, hr) = (hash_of(seed3), hash_of(&seed_rc));
        for t in &index.targets {
            let mut text = t.seq16.clone();
            if t.circular { text.extend_from_slice(&t.seq16[..lp.min(t.seq16.len())]) }
            let n = t.length as i64;
            let mut scan = |starts: Option<&Vec<usize>>, forward: bool| {
                for &st in starts.map(|v| v.as_slice()).unwrap_or(&[]) {
                    // forward: the primer equals top[from .. from+Lp), its seed at the right end; reverse: rc(primer) equals top[from .. from+Lp), its seed at the left end
                    let mut from = if forward { st as i64 + k as i64 - lp as i64 } else { st as i64 };
                    if from < 0 && t.circular { from += n }
                    if from < 0 || from as usize + lp > text.len() { continue }
                    let from = from as usize;
                    let win = &text[from..from + lp];
                    let reference = if forward { &seq16 } else { &rc_seq };
                    let mut bad: Vec<usize> = Vec::new(); // d: distance from the 3' end (1 = last base)
                    for i in 0..lp { if win[i] != reference[i] { bad.push(if forward { lp - i } else { i + 1 }) } }
                    let score = bad.iter().fold(0.0, |a, d| a + mismatch_weight(*d as f64));
                    if score > max_score { continue }
                    let mut exact3 = 0;
                    for d in 1..=lp { if bad.contains(&d) { break } exact3 += 1 }
                    let mut sorted = bad.clone();
                    sorted.sort();
                    let at = from % t.length;
                    sites.push(Site {
                        target: t.name.clone(), strand: if forward { 1 } else { -1 }, from: at, to: at + lp, mismatches: bad.len(), mismatch_from3: sorted, score,
                        exact3, perfect: bad.is_empty(), text: to_s(win), wraps: at + lp > t.length,
                    });
                }
            };
            if let Some(h) = hf { scan(t.table.get(&h), true) }
            if let Some(h) = hr { scan(t.table.get(&h), false) }
        }
        sites.sort_by(|a, b| {
            crate::pcr::cmp_f(a.score, b.score).then_with(|| {
                let c = cmp16(&a.target, &b.target);
                if c != std::cmp::Ordering::Equal { c } else { a.from.cmp(&b.from) }
            })
        });
        let total_sites = sites.len();
        sites.truncate(lim.max_sites.value as usize);
        let kept = sites;
        let perfect = kept.iter().filter(|s| s.perfect).count();
        let near = kept.len() - perfect;
        let verdict = if perfect == 0 {
            format!("No perfect site in the sequences given{}.", if near > 0 { format!("; {near} imperfect site(s) found") } else { String::new() })
        } else if perfect == 1 {
            format!("One perfect site{} in the sequences given.", if near > 0 { format!(" and {near} imperfect site(s)") } else { " and no other site".into() })
        } else {
            format!("{perfect} perfect sites in the sequences given: the primer is not specific to one place here.")
        };
        let capped = total_sites > kept.len();
        res.push(PrimerReport { name, seq: full, error: None, tail: Some(tail), annealing: Some(seq), sites: kept, perfect: Some(perfect), near: Some(near), capped: Some(capped), verdict: Some(verdict) });
    }
    // products from a forward-type site and a reverse-type site that face each other
    let mut products: Vec<Product> = Vec::new();
    for a in &res { for f in &a.sites {
        if f.strand != 1 { continue }
        for b in &res { for r in &b.sites {
            if r.strand != -1 || r.target != f.target { continue }
            let t = index.targets.iter().find(|x| x.name == f.target).expect("site's target is in the index");
            let n = t.length as i64;
            let mut size = r.to as i64 - f.from as i64;
            if t.circular && size <= 0 { size += n }
            if size < 1 || size as f64 > max_product || (!t.circular && r.to <= f.from) { continue }
            products.push(Product { target: f.target.clone(), from: f.from, to: r.to, size, fwd: a.name.clone(), rev: b.name.clone(), score: f.score + r.score, intended: f.perfect && r.perfect });
        } }
    } }
    products.sort_by(|a, b| crate::pcr::cmp_f(a.score, b.score).then(a.size.cmp(&b.size)));
    products.truncate(200);
    Ok(CheckResult::Report(Box::new(CheckReport { primers: res, products, scope: Scope { targets: targets.len(), bases: total, k, genome_wide: false }, limits: lim, notes })))
}
