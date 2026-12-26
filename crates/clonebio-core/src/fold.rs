//! Nearest-neighbour fold of short oligos: the most stable hairpin, the most stable duplex of two oligos, and the
//! stability of a primer's 3' end. Port of `main:app/js/core/fold.js`. For ranking and flagging primers; it is not a full
//! thermodynamic fold.
//!
//! Model (energies in kcal/mol at 37 C): stacks from `thermo::stack_dg`; hairpin loops of 3 to 10 bases from
//! SantaLucia and Hicks 2004 with a log extrapolation above 10; one internal mismatch costs a flat 1.0 and replaces
//! the two stacks beside it; each terminal A-T pair at a helix end costs 0.05; a duplex of two oligos pays the helix
//! initiation of 0.98 once. A stem needs at least 3 base pairs and at most 2 mismatches, never next to each other.

use crate::dna;
use crate::thermo::{self, js_round};
use serde::Serialize;
use std::collections::HashMap;

pub const MISMATCH: f64 = 1.0;
pub const TERMINAL_AT: f64 = 0.05;
pub const INIT: f64 = 0.98;
pub const MIN_PAIRS: usize = 3;
pub const MAX_MISMATCHES: usize = 2;
pub const MIN_LOOP: usize = 3;
pub const MAX_LOOP: usize = 30;
pub const MIN_DUPLEX_PAIRS: usize = 3;

/// Hairpin loop penalty for a loop of `l` bases.
pub fn loop_penalty(l: usize) -> f64 {
    match l {
        3 | 4 => 3.5,
        5 => 3.3,
        6 => 4.0,
        7 => 4.2,
        8 => 4.3,
        9 => 4.5,
        10 => 4.6,
        _ => 4.6 + 0.3 * (l as f64 / 10.0).ln(),
    }
}

fn pairs(x: u8, y: u8) -> bool { dna::complement_base(x) == y }
fn is_at(b: u8) -> bool { b == b'A' || b == b'T' }
fn terminal(x: u8, y: u8) -> f64 { if is_at(x) && is_at(y) { TERMINAL_AT } else { 0.0 } }
fn round(v: f64) -> f64 { js_round(v * 1e6) / 1e6 }

/// The most stable hairpin of a sequence. `dg` is 0 and the other fields empty when no stem of 3 pairs can form.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hairpin {
    pub dg: f64,
    /// Number of base pairs.
    pub stem: usize,
    /// Bases in the loop.
    #[serde(rename = "loop")]
    pub loop_len: usize,
    pub pairs: Vec<[usize; 2]>,
    /// Dot-bracket picture.
    pub structure: String,
}

type Memo = HashMap<(usize, usize, usize, usize), Option<(f64, Vec<[usize; 2]>, usize)>>;

/// Best stem whose outer pair is (i, j) and which closes inward to the loop, worked from the outside in:
/// `need` is the number of pairs still to be counted (capped at the minimum), `mm` the mismatches still allowed.
fn inner(s: &[u8], i: usize, j: usize, need: usize, mm: usize, memo: &mut Memo) -> Option<(f64, Vec<[usize; 2]>, usize)> {
    let key = (i, j, need, mm);
    if let Some(r) = memo.get(&key) { return r.clone() }
    let mut best: Option<(f64, Vec<[usize; 2]>, usize)> = None;
    let loop_ = j as i64 - i as i64 - 1;
    if loop_ >= MIN_LOOP as i64 && loop_ <= MAX_LOOP as i64 && need <= 1 {
        best = Some((loop_penalty(loop_ as usize) + terminal(s[i], s[j]), vec![[i, j]], loop_ as usize));
    }
    // a stack: the next pair inward is also a pair
    if loop_ - 2 >= MIN_LOOP as i64 && pairs(s[i + 1], s[j - 1]) {
        if let Some(r) = inner(s, i + 1, j - 1, need.saturating_sub(1), mm, memo) {
            let e = r.0 + thermo::stack_dg(s[i], s[i + 1]);
            if best.as_ref().is_none_or(|b| e < b.0) {
                let mut list = vec![[i, j]];
                list.extend(r.1);
                best = Some((e, list, r.2));
            }
        }
    }
    // one mismatch, then a pair
    if mm > 0 && loop_ - 4 >= MIN_LOOP as i64 && !pairs(s[i + 1], s[j - 1]) && pairs(s[i + 2], s[j - 2]) {
        if let Some(r) = inner(s, i + 2, j - 2, need.saturating_sub(1), mm - 1, memo) {
            let e = r.0 + MISMATCH;
            if best.as_ref().is_none_or(|b| e < b.0) {
                let mut list = vec![[i, j]];
                list.extend(r.1);
                best = Some((e, list, r.2));
            }
        }
    }
    memo.insert(key, best.clone());
    best
}

/// The most stable hairpin of `seq` (cleaned to A, C, G, T first).
pub fn hairpin(seq: &str) -> Hairpin {
    let cleaned = thermo::clean(seq);
    let s = cleaned.as_bytes();
    let n = s.len();
    let none = Hairpin { dg: 0.0, stem: 0, loop_len: 0, pairs: vec![], structure: ".".repeat(n) };
    if n < 2 * MIN_PAIRS + MIN_LOOP { return none }
    let mut memo = Memo::new();
    let mut best: Option<(f64, Vec<[usize; 2]>, usize)> = None;
    for i in 0..n {
        let mut j = i + MIN_LOOP + 1 + 2 * (MIN_PAIRS - 1);
        while j < n {
            if pairs(s[i], s[j]) {
                if let Some(r) = inner(s, i, j, MIN_PAIRS, MAX_MISMATCHES, &mut memo) {
                    let e = r.0 + terminal(s[i], s[j]) - 0.0;
                    if best.as_ref().is_none_or(|b| e < b.0 - 1e-9) { best = Some((e, r.1, r.2)) }
                }
            }
            j += 1;
        }
    }
    let Some(best) = best.filter(|b| b.0 < 0.0) else { return none };
    let mut st = vec![b'.'; n];
    for [a, b] in &best.1 { st[*a] = b'('; st[*b] = b')' }
    Hairpin { dg: round(best.0), stem: best.1.len(), loop_len: best.2, pairs: best.1, structure: String::from_utf8(st).unwrap() }
}

/// The most stable way two oligos can pair. `endsAt3` says the paired stretch reaches the last base of `a`, so a
/// polymerase could extend `a` from there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dimer {
    pub dg: f64,
    /// Base pairs.
    pub length: usize,
    #[serde(rename = "endsAt3")]
    pub ends_at3: bool,
    /// [index in a, index in b].
    pub pairs: Vec<[usize; 2]>,
}

/// The most stable way oligo `a` can pair with oligo `b` (both written 5' to 3').
pub fn dimer(a: &str, b: &str) -> Dimer {
    let (xs, ybs) = (thermo::clean(a), thermo::clean(b));
    let ys = dna::reverse_complement(&ybs);
    let (x, y, yb_len) = (xs.as_bytes(), ys.as_bytes(), ybs.len() as i64);
    let (xl, yl) = (x.len() as i64, y.len() as i64);
    let mut best = Dimer { dg: 0.0, length: 0, ends_at3: false, pairs: vec![] };
    let mut shift = -(yl - 1);
    while shift < xl {
        // walk this diagonal: x[i] against y[i - shift]
        let lo = shift.max(0);
        let hi = xl.min(yl + shift);
        for start in lo..hi {
            if x[start as usize] != y[(start - shift) as usize] { continue }
            let mut e = INIT + terminal(x[start as usize], y[(start - shift) as usize]);
            let (mut mm, mut np) = (0usize, 1usize);
            let mut list: Vec<[i64; 2]> = vec![[start, start - shift]];
            let mut last = start;
            let consider = |end: i64, e: f64, np: usize, list: &Vec<[i64; 2]>, best: &mut Dimer| {
                if np < MIN_DUPLEX_PAIRS { return }
                let total = e + terminal(x[end as usize], y[(end - shift) as usize]);
                if total < best.dg - 1e-9 {
                    *best = Dimer {
                        dg: round(total), length: np, ends_at3: end == xl - 1,
                        pairs: list.iter().map(|[i, jy]| [*i as usize, (yb_len - 1 - jy) as usize]).collect(),
                    };
                }
            };
            consider(start, e, np, &list, &mut best);
            let mut i = start + 1;
            while i < hi {
                if x[i as usize] == y[(i - shift) as usize] {
                    if x[(i - 1) as usize] == y[(i - 1 - shift) as usize] { e += thermo::stack_dg(x[(i - 1) as usize], x[i as usize]) } else { e += MISMATCH } // the mismatch cost stands in for the two stacks beside it
                    np += 1;
                    list.push([i, i - shift]);
                    last = i;
                    consider(i, e, np, &list, &mut best);
                } else {
                    // one mismatch is allowed, never two in a row, never past the allowed count
                    if mm >= MAX_MISMATCHES || i - 1 != last || i + 1 >= hi { break }
                    if x[(i + 1) as usize] != y[(i + 1 - shift) as usize] { break }
                    mm += 1;
                }
                i += 1;
            }
        }
        shift += 1;
    }
    best
}

/// Free energy (kcal/mol, 37 C, no salt term) of the last `n` bases (default 5) paired with their complement: the
/// "end stability" primer design programs limit. More negative is stickier.
pub fn three_prime_stability(seq: &str, n: Option<usize>) -> f64 {
    let s = thermo::clean(seq);
    let k = match n { Some(k) if k > 0 => k, _ => 5 };
    if s.len() < 2 { return 0.0 }
    let from = s.len().saturating_sub(k);
    round(thermo::duplex_dg(&s[from..]))
}
