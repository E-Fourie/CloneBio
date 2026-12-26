//! Restriction enzymes: finding sites and working out where each strand is cut.
//! Port of `main:app/js/core/enzymes.js`. The table is REBASE 610, exported from `main:app/js/data/enzymes.js`.

use crate::dna;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq)]
pub struct Enzyme {
    pub name: String,
    /// IUPAC recognition sequence.
    pub site: String,
    /// Bases from the start of the site, along the top strand, after which each strand is cut.
    pub top: i64,
    pub bottom: i64,
    pub suppliers: String,
}

#[derive(Deserialize)]
struct Table { #[serde(rename = "rebaseVersion")] rebase_version: String, enzymes: Vec<(String, String, i64, i64, String)> }

struct Catalog { rebase_version: String, list: Vec<Enzyme>, by_name: HashMap<String, usize> }

fn catalog_data() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        let t: Table = serde_json::from_str(include_str!("../data/enzymes.json")).expect("enzymes.json is valid");
        let list: Vec<Enzyme> = t.enzymes.into_iter()
            .map(|(name, site, top, bottom, suppliers)| Enzyme { name, site, top, bottom, suppliers }).collect();
        let by_name = list.iter().enumerate().map(|(i, e)| (e.name.clone(), i)).collect();
        Catalog { rebase_version: t.rebase_version, list, by_name }
    })
}

pub fn catalog() -> &'static [Enzyme] { &catalog_data().list }
pub fn rebase_version() -> &'static str { &catalog_data().rebase_version }
pub fn by_name(name: &str) -> Option<&'static Enzyme> {
    let c = catalog_data();
    c.by_name.get(name).map(|&i| &c.list[i])
}

/// Enzymes that cut only DNA that is already methylated.
const MOD_DEPENDENT: &[&str] = &["DpnI", "MspJI", "FspEI", "LpnPI", "AspBHI", "RlaI", "SgeI", "GlaI", "BisI", "BlsI", "McrBC"];
pub fn is_mod_dependent(name: &str) -> bool { MOD_DEPENDENT.contains(&name) }

pub fn is_palindrome(site: &str) -> bool { dna::reverse_complement(site) == site }
/// > 0: 5' overhang, < 0: 3' overhang, 0: blunt.
pub fn overhang_of(e: &Enzyme) -> i64 { e.bottom - e.top }
pub fn overhang_kind(e: &Enzyme) -> &'static str {
    match overhang_of(e).cmp(&0) { Ordering::Greater => "5'", Ordering::Less => "3'", Ordering::Equal => "blunt" }
}
/// Type IIS: cuts away from its recognition site.
pub fn is_type_iis(e: &Enzyme) -> bool {
    let l = e.site.len() as i64;
    e.top < 0 || e.top > l || e.bottom < 0 || e.bottom > l
}

/// A found recognition site. `from`/`to` are boundaries (`to < from` over the origin); cuts are boundary positions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Site {
    pub enzyme: String,
    pub from: i64,
    pub to: i64,
    pub strand: i32,
    #[serde(rename = "cutTop")]
    pub cut_top: i64,
    #[serde(rename = "cutBottom")]
    pub cut_bottom: i64,
}

fn match_at(seq: &[u8], i: usize, site: &[u8]) -> bool {
    let n = seq.len();
    site.iter().enumerate().all(|(k, &c)| dna::matches_code(seq[(i + k) % n], c))
}

/// Start positions where `site` matches `seq`, counting over the origin when circular.
fn match_starts(seq: &[u8], circular: bool, site: &[u8]) -> Vec<usize> {
    let (n, l) = (seq.len(), site.len());
    if n < l { return Vec::new() }
    let last = if circular { n } else { n - l + 1 };
    (0..last).filter(|&i| match_at(seq, i, site)).collect()
}

/// Every site of `e` in `seq`. A site needs its whole recognition sequence on the molecule; on a linear
/// molecule it must also cut inside it.
pub fn find_sites(seq: &str, circular: bool, e: &Enzyme) -> Vec<Site> {
    let s = seq.as_bytes();
    let (n, l) = (s.len() as i64, e.site.len() as i64);
    let mut out = Vec::new();
    if n < l { return out }
    let rc = dna::reverse_complement(&e.site);
    let fwd = match_starts(s, circular, e.site.as_bytes());
    let fwd_set: std::collections::HashSet<usize> = fwd.iter().copied().collect();
    let mut add = |start: i64, strand: i32, cut_top: i64, cut_bottom: i64| {
        if !circular && (cut_top < 0 || cut_top > n || cut_bottom < 0 || cut_bottom > n) { return }
        out.push(Site {
            enzyme: e.name.clone(), from: start, to: if start + l > n { start + l - n } else { start + l }, strand,
            cut_top: dna::norm(cut_top, n, circular), cut_bottom: dna::norm(cut_bottom, n, circular),
        });
    };
    for &i in &fwd { let i = i as i64; add(i, 1, i + e.top, i + e.bottom) }
    // A symmetric site (GAATTC) matches both ways with the same cuts; report that once.
    let symmetric = e.top + e.bottom == l;
    for i in match_starts(s, circular, rc.as_bytes()) {
        if symmetric && fwd_set.contains(&i) { continue }
        let i = i as i64;
        add(i, -1, i + l - e.bottom, i + l - e.top);
    }
    out.sort_by(|a, b| a.from.cmp(&b.from).then(b.strand.cmp(&a.strand)));
    out
}

/// The unpaired bases an enzyme leaves at a cut, as read on the top strand. Worked out round the ring so a
/// cut pair that straddles the origin still reads right.
pub fn overhang_sequence(seq: &str, site: &Site) -> String {
    let n = seq.len();
    if n == 0 { return String::new() }
    let (nf, half) = (n as f64, n as f64 / 2.0);
    let delta = ((((site.cut_bottom - site.cut_top) as f64 + half) % nf + nf) % nf - half).round() as i64;
    let len = delta.unsigned_abs() as usize;
    let start = if delta < 0 { site.cut_top + delta } else { site.cut_top };
    let a = start.rem_euclid(n as i64) as usize;
    if a + len <= n { seq[a..a + len].to_string() } else { format!("{}{}", &seq[a..], &seq[..a + len - n]) }
}

/// JavaScript's `String.prototype.localeCompare` for the names enzymes have (letters and digits): letters
/// compare ignoring case first, digits sort before letters, and on a tie lower case comes before upper.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    fn key(c: char) -> (u8, char) { if c.is_ascii_digit() { (0, c) } else { (1, c.to_ascii_lowercase()) } }
    let primary = a.chars().map(key).cmp(b.chars().map(key));
    if primary != Ordering::Equal { return primary }
    for (x, y) in a.chars().zip(b.chars()) {
        if x != y { return if x.is_lowercase() { Ordering::Less } else { Ordering::Greater } }
    }
    Ordering::Equal
}
