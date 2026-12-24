//! Codon optimiser: turns a protein (or re-codes a coding sequence) for a host, using CloneBio's 26 host usage tables (`codon.rs`).
//!
//! The protein never changes: every codon placed is one of the synonymous codons of the same amino acid in the host's table, and the
//! result is checked by translating it (`Result::protein_identical`).
//!
//! Strategy of the first pass: `Max` uses the host's favourite codon for every amino acid; `Weighted` draws codons in proportion to
//! the host's use (seeded, repeatable); `Harmonise` keeps the rhythm of the source gene: each source codon is replaced by the target
//! host's codon whose share of its amino acid is closest to the share the source codon has in the source host (the "closest relative
//! frequency" idea of Angov et al. 2008, PLoS ONE 3:e2189; needs the source DNA and a source host).
//!
//! Then constraints are repaired one violation at a time by swapping synonymous codons, always taking the change that lowers the total
//! violation score most and, on a tie, the codon the host likes best. The constraints are all switched off unless set:
//! sites of listed enzymes or listed motifs (either strand), longest homopolymer run, a GC window (percent GC of every window of
//! `gc_window` bases kept inside `gc_min..gc_max`), and repeats (no stretch of `repeat_len` bases occurring twice on the same strand).
//! The numbers are the caller's: they are settings, not facts about any vendor (see `synthscreen.rs` for the vendors' own rules).
//! What could not be satisfied is listed in `remaining`; the optimiser never silently gives up on a constraint.

use crate::codon::{self, Table};
use crate::dna;
use crate::enzymes;
use crate::gencode;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Strategy { Max, Weighted, Harmonise }

#[derive(Debug, Clone)]
pub struct Options {
    pub host: String,
    pub strategy: Strategy,
    /// Host the source DNA came from (Harmonise only).
    pub source_host: Option<String>,
    pub seed: u64,
    /// Add a stop codon after a protein (a source DNA keeps its own stop).
    pub stop: bool,
    pub avoid_enzymes: Vec<String>,
    /// Plain A/C/G/T motifs to keep out, either strand.
    pub avoid_motifs: Vec<String>,
    /// Longest allowed run of one base (None: no limit).
    pub max_homopolymer: Option<usize>,
    /// (window, min %, max %): None switches it off.
    pub gc: Option<(usize, f64, f64)>,
    /// No stretch of this many bases may occur twice (None: no check).
    pub repeat_len: Option<usize>,
    /// Do not use codons below this share of their amino acid (0 allows all). Keeps rare codons out of the first pass.
    pub min_fraction: f64,
}

impl Options {
    pub fn new(host: &str) -> Self {
        Options { host: host.into(), strategy: Strategy::Max, source_host: None, seed: 1, stop: true, avoid_enzymes: vec![], avoid_motifs: vec![],
            max_homopolymer: None, gc: None, repeat_len: None, min_fraction: 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Remaining { pub kind: String, pub at: usize, pub detail: String }

#[derive(Debug, Clone, Serialize)]
pub struct Result {
    pub dna: String,
    pub protein: String,
    pub protein_identical: bool,
    /// CAI against the host table (Sharp and Li 1987; Met, Trp and stop not counted).
    pub cai: f64,
    pub gc: f64,
    /// Codons that differ from the first-pass choice because of a constraint.
    pub repaired: usize,
    pub remaining: Vec<Remaining>,
    pub notes: Vec<String>,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 { // splitmix64
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct Constraints { motifs: Vec<Vec<u8>>, homo: Option<usize>, gc: Option<(usize, f64, f64)>, rep: Option<usize> }

/// Violation score of a whole sequence; 0 means every constraint is met. Also lists the violations when `out` is given.
fn score(seq: &[u8], c: &Constraints, mut out: Option<&mut Vec<Remaining>>) -> f64 {
    let n = seq.len();
    let mut total = 0.0;
    for m in &c.motifs {
        if m.is_empty() || m.len() > n { continue }
        for i in 0..=n - m.len() { if &seq[i..i + m.len()] == m.as_slice() {
            total += 1000.0;
            if let Some(o) = out.as_deref_mut() { o.push(Remaining { kind: "motif".into(), at: i, detail: String::from_utf8_lossy(m).into_owned() }) }
        } }
    }
    if let Some(h) = c.homo {
        let mut i = 0;
        while i < n {
            let mut j = i; while j < n && seq[j] == seq[i] { j += 1 }
            if j - i > h { total += 100.0 * (j - i - h) as f64; if let Some(o) = out.as_deref_mut() { o.push(Remaining { kind: "homopolymer".into(), at: i, detail: format!("{} x {}", seq[i] as char, j - i) }) } }
            i = j;
        }
    }
    if let Some((w, lo, hi)) = c.gc {
        if w > 0 && n >= w {
            let mut gc = seq[..w].iter().filter(|&&b| b == b'G' || b == b'C').count();
            let mut bad_from: Option<usize> = None;
            for i in 0..=n - w {
                if i > 0 { if seq[i - 1] == b'G' || seq[i - 1] == b'C' { gc -= 1 } if seq[i + w - 1] == b'G' || seq[i + w - 1] == b'C' { gc += 1 } }
                let p = gc as f64 * 100.0 / w as f64;
                let excess = if p < lo { lo - p } else if p > hi { p - hi } else { 0.0 };
                if excess > 0.0 { total += 10.0 * excess; if bad_from.is_none() { bad_from = Some(i) } }
                else if let Some(b) = bad_from.take() { if let Some(o) = out.as_deref_mut() { o.push(Remaining { kind: "gc-window".into(), at: b, detail: format!("windows of {w} bases outside {lo}-{hi}% from {b}") }) } }
            }
            if let (Some(b), Some(o)) = (bad_from, out.as_deref_mut()) { o.push(Remaining { kind: "gc-window".into(), at: b, detail: format!("windows of {w} bases outside {lo}-{hi}% from {b}") }) }
        }
    }
    if let Some(k) = c.rep {
        if k > 0 && n >= k {
            let mut seen: HashMap<&[u8], usize> = HashMap::new();
            let mut reported: HashSet<&[u8]> = HashSet::new();
            for i in 0..=n - k {
                let w = &seq[i..i + k];
                match seen.get(w) { Some(&first) if i >= first + k => { total += 50.0; if reported.insert(w) { if let Some(o) = out.as_deref_mut() { o.push(Remaining { kind: "repeat".into(), at: i, detail: format!("{} bases repeat the stretch at {}", k, first) }) } } } None => { seen.insert(w, i); } _ => {} }
            }
        }
    }
    total
}

fn aa_of(c: &str) -> char { gencode::codon_aa(c, 1).unwrap_or('X') }

fn fix_codons(codons: &[String]) -> Vec<u8> { codons.concat().into_bytes() }

/// Optimises a protein for a host. Letters other than the 20 amino acids (and a trailing `*`) are an error.
pub fn optimise_protein(protein: &str, o: &Options) -> std::result::Result<Result, String> {
    let up: String = protein.to_uppercase().chars().filter(|c| !c.is_whitespace() && !c.is_ascii_digit() && *c != '-').collect();
    let aas = up.strip_suffix('*').unwrap_or(&up).to_string();
    if aas.is_empty() { return Err("There is no protein to turn into DNA.".into()) }
    let t = codon::table(&o.host)?;
    for a in aas.chars() { if !t.by_aa.contains_key(&a.to_string()) || a == '*' { return Err(format!("{a} is not an amino acid that can be turned into DNA.")) } }
    run(&aas.chars().map(|a| a.to_string()).collect::<Vec<_>>(), None, o, t, o.stop, None)
}

/// Re-codes a coding sequence (DNA read in frame from its first base) for a host. A final stop codon is kept as the host's favourite stop.
pub fn optimise_dna(cds: &str, o: &Options) -> std::result::Result<Result, String> {
    let s: String = cds.to_uppercase().replace('U', "T").chars().filter(|c| "ACGT".contains(*c)).collect();
    if s.len() < 3 { return Err("There is no coding sequence to re-code.".into()) }
    let t = codon::table(&o.host)?;
    let src: Vec<String> = s.as_bytes().as_chunks::<3>().0.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
    let mut aas: Vec<String> = src.iter().map(|c| aa_of(c).to_string()).collect();
    let mut stop = false;
    if aas.last().map(|a| a == "*").unwrap_or(false) { aas.pop(); stop = true }
    if aas.iter().any(|a| a == "*" || a == "X") { return Err("The coding sequence has a stop codon before its end.".into()) }
    let st = match (&o.strategy, &o.source_host) {
        (Strategy::Harmonise, Some(h)) => Some(codon::table(h)?),
        (Strategy::Harmonise, None) => return Err("Harmonising needs the host the sequence came from.".into()),
        _ => None,
    };
    run(&aas, Some(&src[..aas.len()]), o, t, stop, st)
}

fn run(aas: &[String], src: Option<&[String]>, o: &Options, t: &Table, stop: bool, src_table: Option<&Table>) -> std::result::Result<Result, String> {
    let mut rng = Rng(o.seed);
    let mut notes = Vec::new();
    let allowed = |aa: &str| -> Vec<String> {
        let list = &t.by_aa[aa];
        let ok: Vec<String> = list.iter().filter(|c| t.fraction[*c] >= o.min_fraction).cloned().collect();
        if ok.is_empty() { vec![list[0].clone()] } else { ok }
    };
    let mut codons: Vec<String> = Vec::with_capacity(aas.len() + 1);
    for (i, a) in aas.iter().enumerate() {
        let pool = allowed(a);
        let pick = match o.strategy {
            Strategy::Max => pool[0].clone(),
            Strategy::Weighted => {
                let tot: f64 = pool.iter().map(|c| t.fraction[c]).sum();
                let mut r = rng.next() * tot;
                let mut chosen = pool.last().unwrap().clone();
                for c in &pool { r -= t.fraction[c]; if r <= 0.0 { chosen = c.clone(); break } }
                chosen
            }
            Strategy::Harmonise => {
                let (s, st) = (&src.unwrap()[i], src_table.unwrap());
                let f = st.fraction.get(s).copied().unwrap_or(0.0);
                let mut best = pool[0].clone();
                let mut bd = f64::MAX;
                for c in &pool { let d = (t.fraction[c] - f).abs(); if d < bd - 1e-12 { bd = d; best = c.clone() } }
                best
            }
        };
        codons.push(pick);
    }
    if stop { codons.push(t.by_aa["*"][0].clone()) }
    let first_pass = codons.clone();

    let mut motifs: Vec<Vec<u8>> = Vec::new();
    for e in &o.avoid_enzymes {
        match enzymes::by_name(e) {
            Some(en) if !en.site.bytes().any(|b| !b"ACGT".contains(&b)) => { motifs.push(en.site.clone().into_bytes()); let rc = dna::reverse_complement(&en.site); if rc != en.site { motifs.push(rc.into_bytes()) } }
            Some(en) => notes.push(format!("{} has an ambiguous site ({}); it is not avoided.", en.name, en.site)),
            None => notes.push(format!("Unknown enzyme: {e}")),
        }
    }
    for m in &o.avoid_motifs {
        let m = m.to_uppercase();
        if m.is_empty() || m.bytes().any(|b| !b"ACGT".contains(&b)) { notes.push(format!("The motif {m} is not plain A, C, G, T and was ignored.")); continue }
        let rc = dna::reverse_complement(&m);
        motifs.push(m.clone().into_bytes());
        if rc != m { motifs.push(rc.into_bytes()) }
    }
    let c = Constraints { motifs, homo: o.max_homopolymer, gc: o.gc, rep: o.repeat_len };
    let active = !c.motifs.is_empty() || c.homo.is_some() || c.gc.is_some() || c.rep.is_some();
    if active {
        let mut cur = score(&fix_codons(&codons), &c, None);
        let mut guard = 0;
        while cur > 0.0 && guard < 5000 {
            guard += 1;
            let seq = fix_codons(&codons);
            let mut viol = Vec::new();
            score(&seq, &c, Some(&mut viol));
            let mut improved = false;
            for v in &viol {
                // codons around the violation (a window or a repeat is wide: try the codons it covers, capped)
                let span = match v.kind.as_str() { "motif" => v.detail.len(), "homopolymer" => v.detail.split(" x ").nth(1).and_then(|x| x.parse().ok()).unwrap_or(3), "gc-window" => c.gc.map(|g| g.0).unwrap_or(3), _ => c.rep.unwrap_or(3) };
                let first = v.at / 3;
                let last = ((v.at + span.max(1) - 1) / 3).min(codons.len() - 1);
                let last = last.min(first + 60);
                let mut best: Option<(usize, String, f64, f64)> = None;
                for i in first..=last {
                    if i >= aas.len() { continue } // the stop codon is left alone
                    for alt in &t.by_aa[&aas[i]] {
                        if *alt == codons[i] { continue }
                        let old = std::mem::replace(&mut codons[i], alt.clone());
                        let s = score(&fix_codons(&codons), &c, None);
                        codons[i] = old;
                        let w = t.w[alt];
                        let better = match &best { None => s < cur, Some((_, _, bs, bw)) => s < *bs - 1e-9 || ((s - *bs).abs() <= 1e-9 && w > *bw) };
                        if better { best = Some((i, alt.clone(), s, w)) }
                    }
                }
                if let Some((i, alt, s, _)) = best { codons[i] = alt; cur = s; improved = true; break }
            }
            if !improved { break }
        }
    }
    let repaired = codons.iter().zip(&first_pass).filter(|(a, b)| a != b).count();
    let out = codons.concat();
    let mut remaining = Vec::new();
    score(out.as_bytes(), &c, Some(&mut remaining));
    let protein: String = codons.iter().take(aas.len()).map(|c| aa_of(c)).collect();
    let want: String = aas.concat();
    let cai = codon::cai(&out, &o.host)?.cai;
    Ok(Result { gc: codon::gc(&out), cai, protein_identical: protein == want, protein, dna: out, repaired, remaining, notes })
}
