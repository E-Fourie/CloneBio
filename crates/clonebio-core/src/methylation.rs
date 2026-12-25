//! Which enzymes are blocked by Dam and Dcm methylation. Port of `main:app/js/core/methylation.js`.

use crate::enzymes::Site;
use std::collections::HashSet;

pub const DAM: &[&str] = &["AccIII", "BclI", "ClaI", "FbaI", "MboI", "MboII", "MflI", "NruI", "TaqI", "XbaI"];
pub const DCM: &[&str] = &["ApaI", "AvaII", "BalI", "BmgT120I", "Cfr13I", "EaeI", "EcoO109I", "SfiI", "StuI", "Van91I", "VpaK11BI"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sensitivity { pub dam: bool, pub dcm: bool }

pub fn sensitivity(name: &str) -> Sensitivity {
    Sensitivity { dam: DAM.contains(&name), dcm: DCM.contains(&name) }
}

#[derive(Debug, Clone, Copy)]
pub struct Methylation { pub dam: bool, pub dcm: bool }
impl Default for Methylation { fn default() -> Self { Self { dam: true, dcm: true } } }

/// Top-strand positions of every methylated base, for each kind. Both strands count.
pub struct Marks { pub dam: HashSet<usize>, pub dcm: HashSet<usize> }

pub fn methylated(seq: &str, circular: bool) -> Marks {
    let s = seq.as_bytes();
    let n = s.len();
    let mut out = Marks { dam: HashSet::new(), dcm: HashSet::new() };
    if n == 0 { return out }
    let g = |i: usize, k: usize| s[(i + k) % n];
    let last = if circular { n } else { n.saturating_sub(3) };
    for i in 0..last {
        if g(i, 0) == b'G' && g(i, 1) == b'A' && g(i, 2) == b'T' && g(i, 3) == b'C' {
            out.dam.insert((i + 1) % n);
            out.dam.insert((i + 2) % n);
        }
    }
    let last5 = if circular { n } else { n.saturating_sub(4) };
    for i in 0..last5 {
        if g(i, 0) == b'C' && g(i, 1) == b'C' && (g(i, 2) == b'A' || g(i, 2) == b'T') && g(i, 3) == b'G' && g(i, 4) == b'G' {
            out.dcm.insert((i + 1) % n);
            out.dcm.insert((i + 3) % n);
        }
    }
    out
}

fn in_site(site: &Site, pos: i64, n: i64) -> bool {
    let len = if site.to > site.from { site.to - site.from } else { site.to + n - site.from };
    (((pos - site.from) % n) + n) % n < len
}

/// `["Dam"]` / `["Dcm"]` / both / empty: which methylation blocks this site.
pub fn blocked(n: usize, site: &Site, name: &str, opts: Methylation, marks: &Marks) -> Vec<&'static str> {
    let s = sensitivity(name);
    let mut out = Vec::new();
    let n = n as i64;
    if s.dam && opts.dam && marks.dam.iter().any(|&p| in_site(site, p as i64, n)) { out.push("Dam") }
    if s.dcm && opts.dcm && marks.dcm.iter().any(|&p| in_site(site, p as i64, n)) { out.push("Dcm") }
    out
}
