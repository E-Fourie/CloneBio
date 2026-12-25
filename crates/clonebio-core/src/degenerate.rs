//! Degenerate-codon library design: what a degenerate codon encodes, how many clones to pick, and which codon to
//! use. Port of `main:app/js/core/degenerate.js`.
//!
//! Coverage maths (uniform library, N equally likely variants, T clones picked): P(one given variant present) =
//! 1 - (1 - 1/N)^T, so for a chosen probability P the clones needed are T = ln(1 - P) / ln(1 - 1/N) (Bosley and
//! Ostermeier 2005). For variants of unequal frequency the expected fraction present is the mean of
//! 1 - (1 - p_i)^T, and the chance that every variant is present is approximated by the product of those terms.
//!
//! Named mixtures: "22c" (NDT, VHG, TGG at 12:9:1) and "small-intelligent" (NDT, VMA, ATG, TGG at 12:6:1:1); the
//! table is `data/degenerate-schemes.json`, exported from the JS.

use crate::thermo::{js_max, js_min, js_num_str, js_round};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub const AMINO: &str = "ACDEFGHIKLMNPQRSTVWY";
/// The most real sequences `expand_primer` will list unless told otherwise.
pub const MAX_EXPAND: f64 = 4096.0;
const IUPAC_LETTERS: &str = "ACGTRYSWKMBDHVN";

/// A named scheme: one or more `(codon, ratio)` parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub codons: Vec<(String, f64)>,
    pub about: String,
}

pub fn schemes() -> &'static BTreeMap<String, Scheme> {
    static S: OnceLock<BTreeMap<String, Scheme>> = OnceLock::new();
    S.get_or_init(|| serde_json::from_str(include_str!("../data/degenerate-schemes.json")).expect("degenerate-schemes.json is valid"))
}

fn iupac(c: char) -> &'static str { crate::dna::iupac(c as u8).unwrap_or("") }

/// The standard code for a concrete codon (letters A, C, G, T only).
fn codon_aa(c: &str) -> char {
    crate::dna::codon_to_aa(c.as_bytes()) as char
}

/// The real codons a degenerate codon stands for.
pub fn expand_codon(codon: &str) -> Result<Vec<String>, String> {
    let c = codon.to_uppercase();
    let ok = c.chars().count() == 3 && c.chars().all(|ch| IUPAC_LETTERS.contains(ch));
    if !ok { return Err(format!("A codon is three letters from A, C, G, T and the IUPAC codes; got \"{}\".", codon)) }
    let cs: Vec<char> = c.chars().collect();
    let mut out = Vec::new();
    for a in iupac(cs[0]).chars() { for b in iupac(cs[1]).chars() { for d in iupac(cs[2]).chars() { out.push(format!("{a}{b}{d}")) } } }
    Ok(out)
}

/// Frequencies by amino acid ('*' for stop) of a list of (codon, weight) parts; every real codon inside a part has
/// equal weight. Returns `(freq, codon_count)`.
pub fn mixture_freq(parts: &[(String, f64)]) -> Result<(BTreeMap<String, f64>, BTreeMap<String, usize>), String> {
    let total = parts.iter().fold(0.0, |s, p| s + p.1);
    let (mut freq, mut count) = (BTreeMap::<String, f64>::new(), BTreeMap::<String, usize>::new());
    for (codon, weight) in parts {
        let list = expand_codon(codon)?;
        for x in &list {
            let aa = codon_aa(x).to_string();
            let cur = freq.get(&aa).copied().unwrap_or(0.0);
            freq.insert(aa.clone(), cur + (weight / total) / list.len() as f64);
            *count.entry(aa).or_insert(0) += 1;
        }
    }
    Ok((freq, count))
}

/// What a degenerate codon (or a named scheme) encodes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Analysis {
    pub name: String,
    /// Number of real codons.
    pub codons: usize,
    #[serde(rename = "perAa")]
    pub per_aa: BTreeMap<String, usize>,
    /// Amino acids, sorted, no stop.
    pub aas: Vec<String>,
    #[serde(rename = "nAA")]
    pub n_aa: usize,
    pub stops: usize,
    #[serde(rename = "pStop")]
    pub p_stop: f64,
    pub freq: BTreeMap<String, f64>,
    #[serde(rename = "minFreq")]
    pub min_freq: f64,
    #[serde(rename = "maxFreq")]
    pub max_freq: f64,
    pub about: String,
    pub mixture: bool,
}

/// What a degenerate codon (or a named scheme such as "NNK" or "22c") encodes.
pub fn analyse(codon_or_scheme: &str) -> Result<Analysis, String> {
    let key = codon_or_scheme;
    let all = schemes();
    let scheme = all.get(key).or_else(|| all.get(&key.to_uppercase())).cloned().unwrap_or_else(|| Scheme { codons: vec![(key.to_string(), 1.0)], about: String::new() });
    let (freq, count) = mixture_freq(&scheme.codons)?;
    let aas: Vec<String> = freq.keys().filter(|a| *a != "*").cloned().collect(); // BTreeMap keys are already sorted
    let shares: Vec<f64> = aas.iter().map(|a| freq[a]).collect();
    let mut codons = 0;
    for p in &scheme.codons { codons += expand_codon(&p.0)?.len() }
    let min = shares.iter().fold(f64::INFINITY, |a, b| js_min(a, *b));
    let max = shares.iter().fold(f64::NEG_INFINITY, |a, b| js_max(a, *b));
    Ok(Analysis {
        name: key.to_string(), codons, per_aa: count.clone(), n_aa: aas.len(),
        stops: count.get("*").copied().unwrap_or(0), p_stop: freq.get("*").copied().unwrap_or(0.0),
        min_freq: if shares.is_empty() { 0.0 } else { min }, max_freq: if shares.is_empty() { 0.0 } else { max },
        aas, freq, about: scheme.about.clone(), mixture: scheme.codons.len() > 1,
    })
}

// ── coverage ─────────────────────────────────────────────────────────────────

/// Clones needed so that one given variant, among N equally likely ones, is present with probability P.
pub fn clones_for_coverage(n: f64, p: f64) -> f64 {
    if !(n >= 1.0) || !(p > 0.0 && p < 1.0) { return f64::NAN }
    if n == 1.0 { return 1.0 }
    ((1.0 - p).ln() / (1.0 - 1.0 / n).ln() - 1e-9).ceil()
}
/// The same for one variant with frequency `p`.
pub fn clones_for_variant(p: f64, cover: f64) -> f64 {
    if !(p > 0.0 && p < 1.0) || !(cover > 0.0 && cover < 1.0) { f64::NAN } else { ((1.0 - cover).ln() / (1.0 - p).ln() - 1e-9).ceil() }
}
/// Expected fraction of the variants present among `t` clones; `freqs` is a list of variant frequencies.
pub fn expected_coverage(freqs: &[f64], t: f64) -> f64 {
    if freqs.is_empty() { return f64::NAN }
    freqs.iter().fold(0.0, |s, p| s + (1.0 - (1.0 - p).powf(t))) / freqs.len() as f64
}
/// Smallest T so that every variant is present with probability P (independence approximation), by doubling then
/// bisection. Infinity (null in JSON) when it would take more than 1e12 clones.
pub fn clones_for_all(freqs: &[f64], p: f64) -> f64 {
    if freqs.is_empty() || !(p > 0.0 && p < 1.0) { return f64::NAN }
    let ok = |t: f64| { let mut lp = 0.0; for q in freqs { lp += (1.0 - (1.0 - q).powf(t)).ln() } lp >= p.ln() };
    let mut hi = 1.0f64;
    while !ok(hi) { hi *= 2.0; if hi > 1e12 { return f64::INFINITY } }
    let mut lo = (hi / 2.0).floor();
    while hi - lo > 1.0 {
        let mid = ((lo + hi) / 2.0).floor();
        if ok(mid) { hi = mid } else { lo = mid }
    }
    hi
}

/// The library made by several sites.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Library {
    pub sites: usize,
    #[serde(rename = "variantsDna")]
    pub variants_dna: f64,
    #[serde(rename = "variantsProtein")]
    pub variants_protein: f64,
    /// Chance a clone has a stop at any site.
    #[serde(rename = "pStop")]
    pub p_stop: f64,
    pub coverage: f64,
    #[serde(rename = "clonesDna")]
    pub clones_dna: f64,
    #[serde(rename = "clonesProtein")]
    pub clones_protein: f64,
    #[serde(rename = "clonesRarest")]
    pub clones_rarest: f64,
    pub note: String,
}

/// The library made by several sites, each with a scheme name or codon. `coverage` defaults to 0.95 (0 or None).
pub fn multi_site(schemes: &[String], coverage: Option<f64>) -> Result<Library, String> {
    let p = match coverage { Some(c) if c != 0.0 && !c.is_nan() => c, _ => 0.95 };
    let a: Vec<Analysis> = schemes.iter().map(|s| analyse(s)).collect::<Result<_, _>>()?;
    let variants_dna = a.iter().fold(1.0, |s, x| s * x.codons as f64);
    let variants_protein = a.iter().fold(1.0, |s, x| s * x.n_aa as f64);
    let p_no_stop = a.iter().fold(1.0, |s, x| s * (1.0 - x.p_stop));
    let pmin = a.iter().fold(1.0, |s, x| s * x.min_freq / js_max(1e-12, 1.0 - x.p_stop)); // rarest protein variant among the stop-free clones
    Ok(Library {
        sites: a.len(), variants_dna, variants_protein, p_stop: 1.0 - p_no_stop, coverage: p,
        clones_dna: clones_for_coverage(variants_dna, p), clones_protein: clones_for_coverage(variants_protein, p),
        clones_rarest: clones_for_variant(pmin * p_no_stop, p),
        note: format!("Clones needed for {}% chance that one given variant is present: ln(1-P)/ln(1-1/N) (Bosley and Ostermeier 2005). clonesProtein treats every amino-acid variant as equally likely; clonesRarest uses the rarest variant.", js_num_str(js_round(p * 100.0))),
    })
}

// ── choosing a codon ─────────────────────────────────────────────────────────

/// Options of `find_codon`.
#[derive(Debug, Clone, Default)]
pub struct FindOpts {
    /// One-letter amino-acid codes wanted.
    pub want: String,
    /// Amino acids encoded that were not wanted (default: no limit).
    pub max_extra: Option<f64>,
    pub allow_stop: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub codon: String,
    pub extra: usize,
    pub stops: usize,
    pub codons: usize,
    pub aas: Vec<String>,
}

/// The degenerate codon that encodes every amino acid in `want` with the fewest others. Ranking: fewest extra amino
/// acids, then no stops, then fewest codons; ties are broken alphabetically so the answer is repeatable.
pub fn find_codon(opts: &FindOpts) -> Option<Candidate> {
    let want: BTreeSet<char> = opts.want.to_uppercase().chars().filter(|a| AMINO.contains(*a)).collect();
    if want.is_empty() { return None }
    let max_extra = opts.max_extra.unwrap_or(f64::INFINITY);
    let mut best: Option<Candidate> = None;
    for a in IUPAC_LETTERS.chars() { for b in IUPAC_LETTERS.chars() { for c in IUPAC_LETTERS.chars() {
        let codon = format!("{a}{b}{c}");
        let list = expand_codon(&codon).expect("built from IUPAC letters");
        let enc: BTreeSet<char> = list.iter().map(|x| codon_aa(x)).collect();
        if !want.iter().all(|w| enc.contains(w)) { continue }
        let stops = list.iter().filter(|x| codon_aa(x) == '*').count();
        if stops > 0 && !opts.allow_stop { continue }
        let extra = enc.iter().filter(|x| **x != '*' && !want.contains(x)).count();
        if extra as f64 > max_extra { continue }
        let cand = Candidate { codon: codon.clone(), extra, stops, codons: list.len(), aas: enc.iter().filter(|x| **x != '*').map(|c| c.to_string()).collect() };
        let better = match &best {
            None => true,
            Some(b) => extra < b.extra || (extra == b.extra && (stops < b.stops || (stops == b.stops && (cand.codons < b.codons || (cand.codons == b.codons && codon < b.codon))))),
        };
        if better { best = Some(cand) }
    } } }
    best
}

/// The real sequences behind a primer that carries IUPAC codes; fails above `limit` (default 4096) so a library is
/// never expanded by accident.
pub fn expand_primer(seq: &str, limit: Option<f64>) -> Result<Vec<String>, String> {
    let max = match limit { Some(l) if l != 0.0 && !l.is_nan() => l, _ => MAX_EXPAND };
    let s = seq.to_uppercase();
    let mut size = 1.0f64;
    for ch in s.chars() {
        let set = iupac(ch);
        if set.is_empty() || !ch.is_ascii() { return Err(format!("\"{ch}\" is not a base or IUPAC code.")) }
        size *= set.len() as f64;
        if size > max { return Err(format!("This primer stands for more than {} sequences.", js_num_str(max))) }
    }
    let mut out = vec![String::new()];
    for ch in s.chars() {
        let mut next = Vec::new();
        for x in &out { for b in iupac(ch).chars() { next.push(format!("{x}{b}")) } }
        out = next;
    }
    Ok(out)
}

/// How many real sequences `expand_primer(seq, limit)` would return, without listing them (same errors).
pub fn expand_primer_count(seq: &str, limit: Option<f64>) -> Result<f64, String> {
    let max = match limit { Some(l) if l != 0.0 && !l.is_nan() => l, _ => MAX_EXPAND };
    let mut size = 1.0f64;
    for ch in seq.to_uppercase().chars() {
        let set = iupac(ch);
        if set.is_empty() || !ch.is_ascii() { return Err(format!("\"{ch}\" is not a base or IUPAC code.")) }
        size *= set.len() as f64;
        if size > max { return Err(format!("This primer stands for more than {} sequences.", js_num_str(max))) }
    }
    Ok(size)
}
