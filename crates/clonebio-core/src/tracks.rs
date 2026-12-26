//! Aligned reads drawn under a reference: turns an alignment of a read to the reference (two gapped rows) into one cell per
//! reference base. Port of `main:app/js/core/tracks.js`.

use serde::Serialize;

/// One read laid along the reference.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Track {
    /// `cells[i]` is the read's base at reference base i, `-` where the read lacks it (inside the read), and a space where
    /// the read does not reach.
    pub cells: String,
    /// The reference positions just before which the read has extra bases (an insertion).
    pub ins: Vec<usize>,
    /// The reference range `[from, to)` the read covers.
    pub covered: [usize; 2],
    pub matches: usize,
    pub mismatches: usize,
    pub deletions: usize,
    pub insertions: usize,
}

/// Builds the cells of one read from its alignment to the reference (two gapped rows of the same length).
pub fn from_rows(ref_row: &str, read_row: &str) -> Track {
    let rr: Vec<char> = ref_row.chars().collect();
    let qq: Vec<char> = read_row.chars().collect();
    let len = rr.len() as i64;
    let q_at = |k: i64| qq.get(k as usize).copied();
    let (mut first, mut last) = (0i64, len - 1);
    while first < len && q_at(first) == Some('-') { first += 1 }
    while last >= 0 && q_at(last) == Some('-') { last -= 1 }
    let mut cells = String::new();
    let mut ins = Vec::new();
    let (mut from, mut to) = (-1i64, -1i64);
    let (mut matches, mut mismatches, mut deletions, mut insertions) = (0, 0, 0, 0);
    let mut refpos = 0i64;
    for k in 0..len {
        let r = rr[k as usize];
        let q = q_at(k);
        let inside = k >= first && k <= last;
        if r != '-' {
            if !inside { cells.push(' ') } else {
                // a read shorter than the reference row would give `undefined` in the JS, which prints as nothing
                if let Some(c) = q { cells.push(c) }
                if from < 0 { from = refpos }
                to = refpos + 1;
                if q == Some('-') { deletions += 1 } else if q == Some(r) { matches += 1 } else { mismatches += 1 }
            }
            refpos += 1;
        } else if inside && q != Some('-') {
            ins.push(refpos as usize);
            insertions += 1;
        }
    }
    Track { cells, ins, covered: [from.max(0) as usize, to.max(0) as usize], matches, mismatches, deletions, insertions }
}
