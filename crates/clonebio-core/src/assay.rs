//! Pieces shared by the assay designers (`qpcr`, `lamp`): cleaning a template, describing one oligo (Tm, GC, 3' end,
//! hairpin, self-dimer), and the specificity scan: where an oligo lands on a sequence with a few mismatches allowed.
//!
//! All coordinates are 0-based, half-open, on the template's top strand. An oligo is given by the top-strand range it
//! covers, its strand and its own 5' to 3' sequence.

use crate::{dna, fold, thermo};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A sequence with a name, for the "other sequences" lists.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NamedSeq {
    pub name: String,
    pub seq: String,
}

/// A half-open range on the template.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq)]
pub struct Span {
    pub from: usize,
    pub to: usize,
}

/// Upper-case ACGT only; U is read as T. Anything else is an error, since an ambiguity code in a template cannot be designed over.
pub fn clean_template(raw: &str) -> Result<String, String> {
    let mut out = String::new();
    for l in raw.lines() {
        if l.trim_start().starts_with('>') { continue }
        for c in l.chars() {
            if c.is_whitespace() || c.is_ascii_digit() || c == '-' { continue }
            match c.to_ascii_uppercase() {
                'U' => out.push('T'),
                x @ ('A' | 'C' | 'G' | 'T') => out.push(x),
                'N' | 'R' | 'Y' | 'S' | 'W' | 'K' | 'M' | 'B' | 'D' | 'H' | 'V' => out.push('N'),
                o => return Err(format!("\"{o}\" is not a base; the template may hold A, C, G, T (U) and N.")),
            }
        }
    }
    Ok(out)
}

/// Conditions for qPCR/LAMP-type reactions: the caller's, or a typical master mix (50 mM monovalent, `mg` mM Mg, 0.8 mM dNTP).
pub fn conditions(given: &Value, mg: f64, primer_nm: f64) -> Value {
    if given.is_object() && !given.as_object().unwrap().is_empty() { return given.clone() }
    json!({"schema": 2, "mono_mM": 50.0, "mg_mM": mg, "dntp_mM": 0.8, "primer_nM": primer_nm})
}

/// The same conditions with another oligo concentration (a probe is used at lower concentration than the primers).
pub fn with_conc(cond: &Value, nm: f64) -> Value { let mut c = cond.clone(); if let Some(o) = c.as_object_mut() { o.insert("primer_nM".into(), json!(nm)); } c }

pub fn round(v: f64, d: i32) -> f64 { let k = 10f64.powi(d); (v * k).round() / k }

/// Everything the designers want to know about one oligo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Oligo {
    pub seq: String,
    pub from: usize,
    pub to: usize,
    pub strand: i32,
    pub len: usize,
    pub tm: f64,
    /// Percent.
    pub gc: f64,
    /// G or C among the last five bases at the 3' end.
    pub clamp: usize,
    #[serde(rename = "hairpinDg")]
    pub hairpin_dg: f64,
    #[serde(rename = "selfDimerDg")]
    pub self_dimer_dg: f64,
    /// Free energy of the last five bases paired with their complement, kcal/mol (more negative = stickier 3' end).
    #[serde(rename = "threePrimeDg")]
    pub three_prime_dg: f64,
}

pub fn gc_percent(s: &str) -> f64 { 100.0 * dna::gc_fraction(s) }
pub fn gc_clamp(s: &str) -> usize { let b = s.as_bytes(); b[b.len().saturating_sub(5)..].iter().filter(|&&c| c == b'G' || c == b'C').count() }
/// The longest run of one base.
pub fn max_run(s: &str) -> usize {
    let (mut best, mut run, mut prev) = (0, 0, 0u8);
    for b in s.bytes() { if b == prev { run += 1 } else { run = 1; prev = b } best = best.max(run) }
    best
}
/// Describe an oligo. `cond` are the reaction conditions as a JSON object (see [`conditions`]).
pub fn describe(seq: &str, from: usize, to: usize, strand: i32, cond: &Value) -> Oligo {
    let tm = thermo::tm(seq, cond, &thermo::TmOpts::default()).tm;
    Oligo {
        seq: seq.to_string(), from, to, strand, len: seq.len(), tm: round(tm, 1), gc: round(gc_percent(seq), 1), clamp: gc_clamp(seq),
        hairpin_dg: fold::hairpin(seq).dg, self_dimer_dg: fold::dimer(seq, seq).dg, three_prime_dg: fold::three_prime_stability(seq, Some(5)),
    }
}

/// The oligo that lies on the top strand at `from..to` (`strand` 1: its sequence is the template's; -1: the reverse complement).
pub fn oligo_at(template: &str, from: usize, to: usize, strand: i32, cond: &Value) -> Oligo {
    let top = &template[from..to];
    let seq = if strand >= 0 { top.to_string() } else { dna::reverse_complement(top) };
    describe(&seq, from, to, strand, cond)
}

// ───────────────────────────────────────────────────────────── specificity

/// A place an oligo lands on a sequence.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    /// Top-strand range the oligo covers.
    pub from: usize,
    pub to: usize,
    /// 1: the oligo has the top strand's letters (it primes to the right); -1: its reverse complement does (it primes to the left).
    pub strand: i32,
    pub mismatches: usize,
    /// Mismatches among the last five bases at the oligo's 3' end.
    #[serde(rename = "threePrimeMismatches")]
    pub three_prime_mismatches: usize,
}

/// Every place `oligo` lands on `target` on either strand with at most `max_mm` mismatches (no gaps). N in the target counts as a mismatch.
pub fn scan_hits(oligo: &str, target: &str, max_mm: usize) -> Vec<Hit> {
    let o = oligo.as_bytes();
    let t = target.as_bytes();
    let l = o.len();
    let mut out = vec![];
    if l == 0 || t.len() < l { return out }
    let rc = dna::reverse_complement(oligo);
    // the oligo with the top strand's letters lands on the top strand; its reverse complement lands where the oligo binds the top strand from the other side
    for (strand, probe) in [(1i32, o), (-1i32, rc.as_bytes())] {
        for s in 0..=t.len() - l {
            let mut mm = 0;
            for k in 0..l {
                if t[s + k] != probe[k] { mm += 1; if mm > max_mm { break } }
            }
            if mm > max_mm { continue }
            // the 3' end of the oligo is the right end on the top strand when strand = 1, the left end when -1
            let three = (0..5.min(l)).filter(|&k| { let idx = if strand == 1 { l - 1 - k } else { k }; t[s + idx] != probe[idx] }).count();
            out.push(Hit { from: s, to: s + l, strand, mismatches: mm, three_prime_mismatches: three });
        }
    }
    out
}

/// A product two primers could make on a sequence: forward hit, reverse hit, size.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OffProduct {
    pub sequence: String,
    pub from: usize,
    pub to: usize,
    pub size: usize,
    #[serde(rename = "forwardMismatches")]
    pub forward_mismatches: usize,
    #[serde(rename = "reverseMismatches")]
    pub reverse_mismatches: usize,
    /// Both primers pair perfectly at their 3' five bases and have at most `strong_mm` mismatches overall: would very likely amplify.
    pub strong: bool,
}

/// Products of a primer pair on `target` allowing up to `max_mm` mismatches per primer (3' end five bases must have at most one).
pub fn off_products(name: &str, f: &str, r: &str, target: &str, max_mm: usize, strong_mm: usize, max_size: usize) -> Vec<OffProduct> {
    let fh: Vec<Hit> = scan_hits(f, target, max_mm).into_iter().filter(|h| h.strand == 1 && h.three_prime_mismatches <= 1).collect();
    let rh: Vec<Hit> = scan_hits(r, target, max_mm).into_iter().filter(|h| h.strand == -1 && h.three_prime_mismatches <= 1).collect();
    let mut out = vec![];
    for a in &fh {
        for b in &rh {
            if b.to > a.from && b.to - a.from <= max_size && b.from >= a.from {
                out.push(OffProduct {
                    sequence: name.to_string(), from: a.from, to: b.to, size: b.to - a.from, forward_mismatches: a.mismatches, reverse_mismatches: b.mismatches,
                    strong: a.mismatches <= strong_mm && b.mismatches <= strong_mm && a.three_prime_mismatches == 0 && b.three_prime_mismatches == 0,
                });
            }
        }
    }
    out
}

/// The template as a sequence the specificity scan reads: the same letters, N kept (it matches nothing).
pub fn is_acgt(s: &str) -> bool { s.bytes().all(|b| matches!(b, b'A' | b'C' | b'G' | b'T')) }

/// Cleaned others (skip empties, errors named).
pub fn clean_others(others: &[NamedSeq]) -> Result<Vec<(String, String)>, String> {
    let mut v = vec![];
    for (i, o) in others.iter().enumerate() {
        let name = if o.name.trim().is_empty() { format!("sequence {}", i + 1) } else { o.name.clone() };
        let seq = clean_template(&o.seq).map_err(|e| format!("{name}: {e}"))?;
        if !seq.is_empty() { v.push((name, seq)) }
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_both_strands() {
        let t = "AAAAACGTACGTTGCAAAAA";
        let h = scan_hits("ACGTACGT", t, 0);
        assert!(h.iter().any(|x| x.strand == 1 && x.from == 4));
        // the reverse complement of the oligo on the top strand is a reverse-primer site
        let rc = dna::reverse_complement("TTGCAAAA");
        let h2 = scan_hits(&rc, t, 0);
        assert!(h2.iter().any(|x| x.strand == -1 && x.from == 11));
    }

    #[test]
    fn mismatch_count_and_three_prime() {
        let t = "GGGGACGTACGTAGGGG";
        let h = scan_hits("ACGTACGTAC", t, 2);
        let x = h.iter().find(|h| h.strand == 1 && h.from == 4).unwrap();
        assert_eq!(x.mismatches, 1);
        assert_eq!(x.three_prime_mismatches, 1);
    }

    #[test]
    fn runs() {
        assert_eq!(max_run("AAAACGT"), 4);
        assert_eq!(gc_clamp("AAAAAGCGCA"), 4);
    }
}
