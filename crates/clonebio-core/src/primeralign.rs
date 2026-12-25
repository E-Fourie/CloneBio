//! Lines a primer's own letters up against the DNA it is said to bind. Port of `main:app/js/core/primeralign.js`.
//!
//! `primer` is 5' to 3'. `template` is the bound stretch read in the primer's direction (for a reverse primer, the
//! reverse complement of the top strand between the primer's two ends). The whole template stretch is used, the
//! primer's 3' end finishes it, and any letters at the primer's 5' end that come before it are a tail (an overhang
//! that does not pair). Inside the stretch a letter can be:
//!   `m`  pairs with template base `j`          `x`  sits against base `j` but does not match (mismatch)
//!   `i`  is in the primer only (a bulge), between template base `after` and the next one
//!   `d`  template base `j` has no primer letter (a gap in the primer)       `t`  a tail letter

use serde::Serialize;

// A letter that does not pair costs more than a pair earns, so a stretch at the primer's 5' end that does not
// really pair drops out of the alignment and is shown as tail instead of being forced against the DNA.
const MATCH: f64 = 2.0;
const MISS: f64 = -3.0;
const GAP: f64 = -3.0;

/// One step of the alignment. Which of `p`, `j`, `after` are present depends on `t` (see the module notes).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Op {
    pub t: char,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub j: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Alignment {
    pub ops: Vec<Op>,
    pub tail: usize,
    /// Template bases left of where the pairing starts (not part of the site).
    pub trim: usize,
    pub mismatches: usize,
    pub insertions: usize,
    pub deletions: usize,
    /// A polymerase extends from the 3' end, so a primer whose last three letters do not all pair is flagged.
    #[serde(rename = "threePrimeOk")]
    pub three_prime_ok: bool,
}

fn same(a: u16, b: u16) -> bool { a == b || a == b'N' as u16 || b == b'N' as u16 }

/// Aligns `primer` to `template` (both upper-cased first; positions count UTF-16 units, as in JS).
pub fn align(primer: &str, template: &str) -> Alignment {
    let p: Vec<u16> = primer.to_uppercase().encode_utf16().collect();
    let t: Vec<u16> = template.to_uppercase().encode_utf16().collect();
    let (m, n) = (p.len(), t.len());
    let mut h = vec![vec![0f64; n + 1]; m + 1];
    for i in 1..=m {
        for j in 1..=n {
            let diag = h[i - 1][j - 1] + if same(p[i - 1], t[j - 1]) { MATCH } else { MISS };
            // Math.max(0, diag, up, left): no NaN is possible here
            h[i][j] = 0f64.max(diag).max(h[i - 1][j] + GAP).max(h[i][j - 1] + GAP);
        }
    }
    let mut ops: Vec<Op> = Vec::new();
    let (mut i, mut j) = (m, n);
    while i > 0 && j > 0 && h[i][j] > 0.0 {
        let eq = same(p[i - 1], t[j - 1]);
        if h[i][j] == h[i - 1][j - 1] + if eq { MATCH } else { MISS } {
            ops.push(Op { t: if eq { 'm' } else { 'x' }, p: Some(i - 1), j: Some(j - 1), after: None });
            i -= 1;
            j -= 1;
        } else if h[i][j] == h[i - 1][j] + GAP {
            ops.push(Op { t: 'i', p: Some(i - 1), j: None, after: Some(j - 1) });
            i -= 1;
        } else {
            ops.push(Op { t: 'd', p: None, j: Some(j - 1), after: None });
            j -= 1;
        }
    }
    // what is left at the primer's 5' end is tail; template bases left of where the pairing starts are not part of the site
    let trim = j;
    while i > 0 {
        ops.push(Op { t: 't', p: Some(i - 1), j: None, after: None });
        i -= 1;
    }
    ops.reverse();
    let count = |k: char| ops.iter().filter(|o| o.t == k).count();
    let paired: Vec<&Op> = ops.iter().filter(|o| o.t != 't' && o.t != 'd').collect();
    let last3 = &paired[paired.len().saturating_sub(3)..];
    let three_prime_ok = last3.len() == 3 && last3.iter().all(|o| o.t == 'm');
    Alignment { tail: count('t'), trim, mismatches: count('x'), insertions: count('i'), deletions: count('d'), three_prime_ok, ops }
}
