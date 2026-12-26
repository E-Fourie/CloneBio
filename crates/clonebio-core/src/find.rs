//! Finding a short sequence inside a longer one. Port of `main:app/js/core/find.js`.
//!
//! DNA: the query may use ambiguity codes (N matches any base, R is A or G, and so on) and is searched on both strands
//! unless told otherwise; a circular sequence is searched across its origin. Protein: plain letters, with X matching any
//! residue. Matches may overlap. Each result is `{ from, to, strand, mismatches }` with the positions described in `dna`;
//! a match over the origin has `from > to`. Sequences are ASCII, as everywhere in the core.

use serde::Serialize;
use std::collections::HashSet;

use crate::dna;
use crate::edit::{js_is_whitespace, u16_len, Document};

/// One match.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit { pub from: i64, pub to: i64, pub strand: i64, pub mismatches: usize }

/// Options: search both strands (default true) and how many substitutions a match may have (default 0).
#[derive(Debug, Clone, Copy)]
pub struct FindOpts { pub both_strands: bool, pub mismatches: f64 }

impl Default for FindOpts { fn default() -> Self { FindOpts { both_strands: true, mismatches: 0.0 } } }

/// A query cleaned to the letters its molecule allows (spaces and digits dropped, upper case, U read as T in DNA).
pub fn clean_query(molecule: Option<&str>, text: &str) -> String {
    let letters: String = text.chars().filter(|c| !js_is_whitespace(*c) && !c.is_ascii_digit()).collect::<String>().to_uppercase();
    if molecule == Some("protein") { letters.chars().filter(|c| c.is_ascii_uppercase() || *c == '*').collect() }
    else { letters.replace('U', "T").chars().filter(|c| "ACGTRYSWKMBDHVN".contains(*c)).collect() }
}

fn scan_for(seq: &[u8], circular: bool, query: &[u8], strand: i64, out: &mut Vec<Hit>, is_protein: bool, max_mis: usize) {
    let (n, m) = (seq.len(), query.len());
    if m == 0 || m > n { return }
    let last = if circular { n } else { n - m + 1 };
    let all_acgt = |s: &[u8]| !s.is_empty() && s.iter().all(|c| b"ACGT".contains(c));
    let simple = if is_protein { !query.contains(&b'X') } else { all_acgt(query) && all_acgt(seq) };
    for i in 0..last {
        let mut mis = 0;
        for k in 0..m {
            let (b, q) = (seq[(i + k) % n], query[k]);
            let ok = if is_protein { q == b'X' || b == q } else if simple { b == q } else { dna::matches_code(b, q) };
            if !ok { mis += 1; if mis > max_mis { break } }
        }
        if mis <= max_mis {
            out.push(Hit { from: i as i64, to: if i + m > n { (i + m - n) as i64 } else { (i + m) as i64 }, strand, mismatches: mis });
        }
    }
}

/// All matches of `query` in the document's sequence, in order along the sequence. With `mismatches` set, a match may differ
/// from the query in up to that many places (substitutions only), so similar sequences are found too.
pub fn find_all(doc: &Document, query: &str, opts: Option<FindOpts>) -> Vec<Hit> {
    let o = opts.unwrap_or_default();
    let mm = o.mismatches.floor();
    let mm = if mm.is_nan() { 0.0 } else { mm };
    let max_mis = mm.min((u16_len(query) / 2) as f64).max(0.0) as usize;
    let is_protein = doc.is_protein();
    let q = clean_query(doc.molecule.as_deref(), query);
    let mut out = Vec::new();
    if q.is_empty() { return out }
    let seq = doc.seq.as_bytes();
    scan_for(seq, doc.is_circular(), q.as_bytes(), 1, &mut out, is_protein, max_mis);
    if !is_protein && o.both_strands {
        let rc = dna::reverse_complement(&q);
        if rc != q || q.chars().any(|c| "RYSWKMBDHVN".contains(c)) {
            let mut rev = Vec::new();
            scan_for(seq, doc.is_circular(), rc.as_bytes(), -1, &mut rev, false, max_mis);
            // a site that reads the same on both strands is reported once
            let seen: HashSet<(i64, i64)> = out.iter().map(|h| (h.from, h.to)).collect();
            for h in rev { if !seen.contains(&(h.from, h.to)) { out.push(h) } }
        }
    }
    out.sort_by(|a, b| a.from.cmp(&b.from).then(b.strand.cmp(&a.strand)));
    out
}
