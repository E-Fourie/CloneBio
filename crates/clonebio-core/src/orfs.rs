//! Open reading frames: a start codon followed in frame by a stop codon, on either strand. Port of `main:app/js/core/orfs.js`.
//!
//! With `circular: true`, ORFs that run over the origin are found too (their `from` is then greater than `to`).
//! Sequences are ASCII, as everywhere in the core.

use serde::Serialize;

use crate::dna;

/// The three stop codons.
pub const STOPS: [&str; 3] = ["TAA", "TAG", "TGA"];

/// Options: `min_codons` (default 100, counting the stop), `starts` (default `ATG`; `None` is stop-to-stop),
/// `strands` (default both) and `circular` (default false).
#[derive(Debug, Clone)]
pub struct OrfOpts { pub min_codons: usize, pub starts: Option<Vec<String>>, pub strands: Vec<i64>, pub circular: bool }

impl Default for OrfOpts {
    fn default() -> Self { OrfOpts { min_codons: 100, starts: Some(vec!["ATG".to_string()]), strands: vec![1, -1], circular: false } }
}

/// One reading frame found. `to` is after the stop codon, in top-strand coordinates; `frame` is 1-3 on the top strand, -1 to -3 below.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Orf { pub from: i64, pub to: i64, pub strand: i64, pub frame: i64, pub codons: usize, pub protein: String }

/// Finds the open reading frames of `seq`, sorted by position.
pub fn find_orfs(seq: &str, opts: &OrfOpts) -> Vec<Orf> {
    let n = seq.len() as i64;
    let mut found: Vec<Orf> = Vec::new();
    let wrap = |x: i64| -> i64 { let w = ((x % n) + n) % n; if w == 0 { n } else { w } };
    for &strand in &opts.strands {
        let s0 = if strand == 1 { seq.to_string() } else { dna::reverse_complement(seq) };
        // on a circle the sequence is read twice, so an ORF that starts before the end can finish after it; only starts in the first copy count
        let s = if opts.circular { format!("{s0}{s0}") } else { s0 };
        let l = s.len() as i64;
        for frame in 0..3i64 {
            let mut open: i64 = -1;
            let mut i = frame;
            while i + 3 <= l {
                if i >= n && open < 0 { break }
                let codon = &s[i as usize..i as usize + 3];
                let is_stop = STOPS.contains(&codon);
                if open < 0 && i < n && (match &opts.starts { Some(set) => set.iter().any(|c| c == codon), None => !is_stop }) { open = i }
                if is_stop {
                    if open >= 0 {
                        let codons = ((i + 3 - open) / 3) as usize;
                        if codons >= opts.min_codons && i + 3 - open <= n {
                            let a = if strand == 1 { open } else { n - (i + 3) };
                            let b = if strand == 1 { i + 3 } else { n - open };
                            found.push(Orf {
                                from: if wrap(a) == n { 0 } else { wrap(a) }, to: wrap(b), strand,
                                frame: strand * (frame + 1), codons, protein: dna::translate(&s[open as usize..i as usize + 3], 0),
                            });
                        }
                    }
                    open = -1;
                }
                i += 3;
            }
        }
    }
    found.sort_by(|a, b| a.from.cmp(&b.from).then(a.to.cmp(&b.to)));
    found
}
