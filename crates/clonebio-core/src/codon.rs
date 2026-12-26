//! Codon usage: how well a coding sequence suits a host organism, and turning a protein into DNA for one. Port of
//! `main:app/js/core/codon.js`.
//!
//! Modes for back-translation: `most` uses the most frequent codon for every amino acid; `weighted` picks codons at random in
//! proportion to how often the host uses them, ignoring very rare ones (a fixed seed gives the same answer every time). `avoid` is a
//! list of enzyme names whose sites must not appear; codons are swapped to remove them where that is possible. The tables
//! (`data/codon-usage.json`, 26 organisms) are counts from GenBank coding sequences (Codon Usage Database), so they describe a
//! typical gene, not one tuned for any particular expression level.

use crate::dna;
use crate::enzymes;
use crate::protein::js;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
struct RawTable { id: String, name: String, cds: f64, codons: f64, counts: BTreeMap<String, f64> }

/// A host organism as `list()` gives it: its name and how many coding sequences and codons were counted.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OrganismInfo { pub id: String, pub name: String, pub cds: f64, pub codons: f64 }

/// A usage table worked out for use: codons grouped by amino acid, most used first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Table {
    pub id: String,
    pub name: String,
    pub counts: BTreeMap<String, f64>,
    /// The codons of each amino acid (stop is `*`), most used first, ties in alphabetical order.
    #[serde(rename = "byAa")]
    pub by_aa: BTreeMap<String, Vec<String>>,
    /// Each codon's share of its amino acid's codons.
    pub fraction: BTreeMap<String, f64>,
    /// Each codon's use relative to the host's favourite for that amino acid (the CAI weight).
    pub w: BTreeMap<String, f64>,
}

const BASES: &[u8] = b"TCAG";

/// The standard code for every ACGT codon.
pub fn aa_of() -> &'static BTreeMap<String, String> {
    static A: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    A.get_or_init(|| {
        let mut m = BTreeMap::new();
        for &a in BASES { for &b in BASES { for &c in BASES {
            m.insert(String::from_utf8(vec![a, b, c]).unwrap(), (dna::codon_to_aa(&[a, b, c]) as char).to_string());
        } } }
        m
    })
}

fn raw() -> &'static [RawTable] {
    static R: OnceLock<Vec<RawTable>> = OnceLock::new();
    R.get_or_init(|| serde_json::from_str(include_str!("../data/codon-usage.json")).expect("codon-usage.json is valid"))
}

fn tables() -> &'static [Table] {
    static T: OnceLock<Vec<Table>> = OnceLock::new();
    T.get_or_init(|| raw().iter().map(|t| {
        let aa = aa_of();
        let mut by_aa: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for cod in t.counts.keys() { by_aa.entry(aa[cod].clone()).or_default().push(cod.clone()) }
        let (mut fraction, mut w) = (BTreeMap::new(), BTreeMap::new());
        for list in by_aa.values_mut() {
            list.sort_by(|x, y| t.counts[y].partial_cmp(&t.counts[x]).unwrap_or(std::cmp::Ordering::Equal).then_with(|| x.cmp(y)));
            let total = list.iter().fold(0.0, |s, c| s + t.counts[c]);
            let max = t.counts[&list[0]];
            for c in list.iter() {
                fraction.insert(c.clone(), if total != 0.0 { t.counts[c] / total } else { 1.0 / list.len() as f64 });
                w.insert(c.clone(), if max != 0.0 { t.counts[c] / max } else { 1.0 });
            }
        }
        Table { id: t.id.clone(), name: t.name.clone(), counts: t.counts.clone(), by_aa, fraction, w }
    }).collect())
}

/// The built-in host tables.
pub fn list() -> Vec<OrganismInfo> {
    raw().iter().map(|t| OrganismInfo { id: t.id.clone(), name: t.name.clone(), cds: t.cds, codons: t.codons }).collect()
}

/// The usage table of an organism by id (`e_coli`, `human`, `yeast` ...).
pub fn table(id: &str) -> Result<&'static Table, String> {
    tables().iter().find(|t| t.id == id).ok_or_else(|| format!("Unknown organism: {id}"))
}

/// The codons of a sequence read in frame from the start: letters other than A, C, G, T, N are dropped first and U counts as T.
fn codons_of(seq: &str) -> Vec<String> {
    let s: Vec<u8> = seq.to_uppercase().replace('U', "T").bytes().filter(|b| b"ACGTN".contains(b)).collect();
    s.as_chunks::<3>().0.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Cai { pub cai: f64, pub counted: usize, pub skipped: usize }

/// Geometric mean of each codon's adaptiveness (its use relative to the host's favourite for that amino acid), Sharp & Li 1987.
/// Methionine, tryptophan and stop codons have no choice, so they are not counted.
pub fn cai(seq: &str, table_id: &str) -> Result<Cai, String> {
    let t = table(table_id)?;
    let (mut sum, mut n, mut skipped) = (0.0f64, 0usize, 0usize);
    for c in codons_of(seq) {
        let Some(aa) = aa_of().get(&c) else { skipped += 1; continue };
        if aa == "*" || aa == "M" || aa == "W" { skipped += 1; continue }
        match t.w.get(&c) { Some(&w) if w > 0.0 => { sum += w.ln(); n += 1 } _ => skipped += 1 }
    }
    Ok(Cai { cai: if n > 0 { (sum / n as f64).exp() } else { f64::NAN }, counted: n, skipped })
}

/// Per-codon counts of a coding sequence (codons with a letter other than A, C, G, T are not counted).
pub fn usage(seq: &str) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for c in codons_of(seq) { if aa_of().contains_key(&c) { *counts.entry(c).or_insert(0) += 1 } }
    counts
}

/// GC content in percent (NaN for an empty string).
pub fn gc(s: &str) -> f64 {
    let n = js::len16(s);
    if n == 0 { return f64::NAN }
    (s.chars().filter(|&c| c == 'G' || c == 'C').count() as f64 / n as f64) * 100.0
}

/// The seeded generator the weighted mode uses (a mulberry32 variant). A seed of 0 is 1.
struct Rng(u32);
impl Rng {
    fn new(seed: f64) -> Rng { let s = js::to_uint32(seed); Rng(if s == 0 { 1 } else { s }) }
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

/// Options of [`back_translate`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BackOpts {
    /// Organism id (`e_coli` when absent).
    pub table: Option<String>,
    /// `most` (the default) or `weighted`.
    pub mode: Option<String>,
    /// Seed of the weighted mode (1 when absent).
    pub seed: Option<f64>,
    /// Enzyme names whose sites must not appear.
    pub avoid: Vec<String>,
    /// Add a stop codon (true when absent).
    pub stop: Option<bool>,
    /// In weighted mode, codons below this share of their amino acid are ignored (0.1 when absent).
    pub min_fraction: Option<f64>,
}

/// A recognition site left in the sequence.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Remaining { pub enzyme: String, pub from: i64, pub to: i64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BackTranslation {
    pub dna: String,
    pub protein: String,
    pub cai: f64,
    pub gc: f64,
    pub remaining: Vec<Remaining>,
    pub changed: usize,
}

/// Turns a protein into DNA for a host. A trailing `*` is dropped (a stop is added when `stop` is set).
pub fn back_translate(protein: &str, opts: &BackOpts) -> Result<BackTranslation, String> {
    let table_id = opts.table.as_deref().unwrap_or("e_coli");
    let weighted = opts.mode.as_deref() == Some("weighted");
    let stop = opts.stop.unwrap_or(true);
    let min_fraction = opts.min_fraction.unwrap_or(0.1);
    let t = table(table_id)?;
    let up = js::strip_space_digit_dash(&protein.to_uppercase());
    let aas: String = up.strip_suffix('*').unwrap_or(&up).to_string();
    let mut bad: Vec<String> = Vec::new();
    for a in aas.chars() {
        let s = a.to_string();
        if (!t.by_aa.contains_key(&s) || a == '*') && !bad.contains(&s) { bad.push(s) }
    }
    if !bad.is_empty() { return Err(format!("These letters are not amino acids that can be turned into DNA: {}", bad.join(", "))) }
    if aas.is_empty() { return Err("There is no protein to translate.".into()) }
    let mut rng = Rng::new(opts.seed.unwrap_or(1.0));
    let mut pick = |aa: &str| -> String {
        let list = &t.by_aa[aa];
        if !weighted { return list[0].clone() }
        let ok: Vec<&String> = list.iter().filter(|c| t.fraction[*c] >= min_fraction).collect();
        let pool: Vec<&String> = if ok.is_empty() { vec![&list[0]] } else { ok };
        let tot = pool.iter().fold(0.0, |s, c| s + t.fraction[*c]);
        let mut r = rng.next() * tot;
        for c in &pool { r -= t.fraction[*c]; if r <= 0.0 { return (*c).clone() } }
        (*pool.last().unwrap()).clone()
    };
    let mut codons: Vec<String> = aas.chars().map(|a| pick(&a.to_string())).collect();
    if stop { codons.push(t.by_aa["*"][0].clone()) }

    // Remove unwanted sites by swapping synonymous codons.
    let enzs: Vec<&enzymes::Enzyme> = opts.avoid.iter().filter_map(|n| enzymes::by_name(n)).collect();
    let hits = |cs: &[String]| -> usize { let s = cs.concat(); enzs.iter().map(|e| enzymes::find_sites(&s, false, e).len()).sum() };
    let sites_in = |cs: &[String]| -> Vec<Remaining> {
        let s = cs.concat();
        let mut out = Vec::new();
        for e in &enzs { for x in enzymes::find_sites(&s, false, e) { out.push(Remaining { enzyme: e.name.clone(), from: x.from, to: if x.to > x.from { x.to } else { s.len() as i64 } }) } }
        out
    };
    let mut changed = 0;
    if !enzs.is_empty() {
        for _pass in 0..20 {
            let found = sites_in(&codons);
            if found.is_empty() { break }
            let mut progress = false;
            for f in &found {
                let first = (f.from / 3) as usize;
                let last = (f.to - 1).div_euclid(3);
                let mut best: Option<(usize, String, usize, f64)> = None;
                let before = hits(&codons);
                let mut i = first;
                while (i as i64) <= last && i < codons.len() {
                    let aa = aa_of()[&codons[i]].clone();
                    if aa == "*" && i == codons.len() - 1 && !stop { i += 1; continue }
                    for alt in &t.by_aa[&aa] {
                        if *alt == codons[i] { continue }
                        let old = std::mem::replace(&mut codons[i], alt.clone());
                        let n = hits(&codons);
                        codons[i] = old;
                        let better = match &best { None => true, Some((_, _, bn, bf)) => n < *bn || (n == *bn && t.fraction[alt] > *bf) };
                        if n < before && better { best = Some((i, alt.clone(), n, t.fraction[alt])) }
                    }
                    i += 1;
                }
                if let Some((bi, alt, _, _)) = best { codons[bi] = alt; changed += 1; progress = true; break } // sites have moved: look again
            }
            if !progress { break }
        }
    }
    let out = codons.concat();
    Ok(BackTranslation { cai: cai(&out, table_id)?.cai, gc: gc(&out), remaining: sites_in(&codons), changed, protein: aas, dna: out })
}
