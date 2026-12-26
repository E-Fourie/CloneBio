//! Properties of a protein sequence: mass, charge and isoelectric point, extinction coefficient, hydropathy, stability.
//! Port of `main:app/js/core/protein.js`.
//!
//! Letters that are not one of the 20 standard amino acids (X, B, Z, U, * and so on) are left out of every figure by [`clean`]
//! and reported in `unknown`, so a number is never quietly wrong because of them. The methods follow ExPASy ProtParam and
//! Biopython's ProtParam. The floating point is done with the same operations in the same order as the JavaScript.
//!
//! The functions that take a sequence (`counts`, `charge`, `molecular_weight` ...) expect text that has been through [`clean`], as in
//! the JavaScript; given other letters they give NaN, as the JavaScript does.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Small helpers that give the answers JavaScript gives for strings and numbers; shared by the protein modules.
pub mod js {
    pub use crate::numfmt::{is_js_space as is_space, js_round as round, js_trim as trim};
    /// `s.replace(/[\s\d-]/g, '')`.
    pub fn strip_space_digit_dash(s: &str) -> String { s.chars().filter(|c| !(is_space(*c) || c.is_ascii_digit() || *c == '-')).collect() }
    /// The length JavaScript reports: UTF-16 code units.
    pub fn len16(s: &str) -> usize { s.encode_utf16().count() }
    /// `s.slice(0, n)` for a non-negative `n`, counted in UTF-16 units.
    pub fn prefix16(s: &str, n: usize) -> String {
        if s.is_ascii() { return s[..n.min(s.len())].to_string() }
        let u: Vec<u16> = s.encode_utf16().take(n).collect();
        String::from_utf16_lossy(&u)
    }
    /// `x >>> 0`.
    pub fn to_uint32(x: f64) -> u32 {
        if !x.is_finite() { return 0 }
        let t = x.trunc();
        (t.rem_euclid(4294967296.0)) as u32
    }
    /// `String(number)`: how JavaScript writes a number into a message.
    pub fn num(x: f64) -> String {
        if x.is_nan() { return "NaN".into() }
        if x == 0.0 { return "0".into() }
        if x.is_infinite() { return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() } }
        let sign = if x < 0.0 { "-" } else { "" };
        let e = format!("{:e}", x.abs());
        let (mant, exp) = e.split_once('e').unwrap();
        let digits: String = mant.chars().filter(|c| *c != '.').collect();
        let k = digits.len() as i32;
        let n = exp.parse::<i32>().unwrap() + 1;
        let body = if k <= n && n <= 21 {
            format!("{digits}{}", "0".repeat((n - k) as usize))
        } else if 0 < n && n <= 21 {
            format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
        } else if -6 < n && n <= 0 {
            format!("0.{}{digits}", "0".repeat((-n) as usize))
        } else {
            let ex = n - 1;
            let sg = if ex < 0 { '-' } else { '+' };
            if k == 1 { format!("{digits}e{sg}{}", ex.abs()) } else { format!("{}.{}e{sg}{}", &digits[..1], &digits[1..], ex.abs()) }
        };
        format!("{sign}{body}")
    }
    /// `Number(string)`.
    pub fn to_number(s: &str) -> f64 {
        let t = trim(s);
        if t.is_empty() { return 0.0 }
        for (p, radix) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
            if let Some(r) = t.strip_prefix(p) {
                if r.is_empty() { return f64::NAN }
                let mut v = 0f64;
                for c in r.chars() { match c.to_digit(radix) { Some(d) => v = v * radix as f64 + d as f64, None => return f64::NAN } }
                return v;
            }
        }
        match t { "Infinity" | "+Infinity" => return f64::INFINITY, "-Infinity" => return f64::NEG_INFINITY, _ => {} }
        // [+-]? (digits [. [digits]] | . digits) ([eE] [+-]? digits)?
        let b = t.as_bytes();
        let mut i = 0;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') { i += 1 }
        let (d0, mut nd) = (i, 0);
        while i < b.len() && b[i].is_ascii_digit() { i += 1; nd += 1 }
        let mut frac = 0;
        if i < b.len() && b[i] == b'.' { i += 1; while i < b.len() && b[i].is_ascii_digit() { i += 1; frac += 1 } }
        if nd == 0 && frac == 0 { return f64::NAN }
        let _ = d0;
        if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
            i += 1;
            if i < b.len() && (b[i] == b'+' || b[i] == b'-') { i += 1 }
            let s0 = i;
            while i < b.len() && b[i].is_ascii_digit() { i += 1 }
            if i == s0 { return f64::NAN }
        }
        if i != b.len() { return f64::NAN }
        t.parse::<f64>().unwrap_or(f64::NAN)
    }
    /// `parseInt(s, 10)`: NaN when there are no digits.
    pub fn parse_int10(s: &str) -> f64 {
        let t = s.trim_start_matches(is_space);
        let (neg, r) = match t.as_bytes().first() { Some(b'-') => (true, &t[1..]), Some(b'+') => (false, &t[1..]), _ => (false, t) };
        let digits: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() { return f64::NAN }
        let v: f64 = digits.parse().unwrap_or(f64::INFINITY);
        if neg { -v } else { v }
    }
    /// `s.slice(from, to)` on a byte string, with JavaScript's negative-index and clamping rules.
    pub fn slice(s: &[u8], from: i64, to: i64) -> &[u8] {
        let n = s.len() as i64;
        let fix = |i: i64| if i < 0 { (n + i).max(0) } else { i.min(n) };
        let (a, b) = (fix(from), fix(to));
        if a >= b { &s[0..0] } else { &s[a as usize..b as usize] }
    }
}

pub const STANDARD: &str = "ACDEFGHIKLMNPQRSTVWY";

#[derive(Deserialize)]
struct RawConstants {
    average: BTreeMap<String, f64>,
    mono: BTreeMap<String, f64>,
    water: f64,
    #[serde(rename = "waterMono")]
    water_mono: f64,
    #[serde(rename = "posPK")]
    pos_pk: Vec<(String, f64)>,
    #[serde(rename = "negPK")]
    neg_pk: Vec<(String, f64)>,
    cterm: BTreeMap<String, f64>,
    nterm: BTreeMap<String, f64>,
    kd: BTreeMap<String, f64>,
    diwv: BTreeMap<String, BTreeMap<String, f64>>,
}

/// The tables of `data/protein-constants.json`, laid out for lookup by letter. A letter with no entry reads as NaN.
pub struct Constants {
    pub average: [f64; 128],
    pub mono: [f64; 128],
    pub water: f64,
    pub water_mono: f64,
    /// pK of the groups that are positive when protonated, in the order the charge adds them (N-terminus first).
    pub pos_pk: Vec<(String, f64)>,
    /// pK of the groups that are negative when deprotonated (C-terminus first).
    pub neg_pk: Vec<(String, f64)>,
    pub cterm: [f64; 128],
    pub nterm: [f64; 128],
    /// Kyte-Doolittle hydropathy.
    pub kd: [f64; 128],
    /// Dipeptide instability weights (Guruprasad et al. 1990), `diwv[first][second]`.
    pub diwv: Vec<[f64; 128]>,
}

fn table(m: &BTreeMap<String, f64>) -> [f64; 128] {
    let mut t = [f64::NAN; 128];
    for (k, v) in m { t[k.as_bytes()[0] as usize] = *v }
    t
}

pub fn constants() -> &'static Constants {
    static C: OnceLock<Constants> = OnceLock::new();
    C.get_or_init(|| {
        let r: RawConstants = serde_json::from_str(include_str!("../data/protein-constants.json")).expect("protein-constants.json is valid");
        let mut diwv = vec![[f64::NAN; 128]; 128];
        for (a, row) in &r.diwv { diwv[a.as_bytes()[0] as usize] = table(row) }
        Constants { average: table(&r.average), mono: table(&r.mono), water: r.water, water_mono: r.water_mono, pos_pk: r.pos_pk, neg_pk: r.neg_pk,
            cterm: table(&r.cterm), nterm: table(&r.nterm), kd: table(&r.kd), diwv }
    })
}

/// A table lookup by character; anything outside ASCII, or a letter with no entry, is NaN (JavaScript's `undefined` in arithmetic).
pub(crate) fn at(t: &[f64; 128], c: char) -> f64 { if (c as u32) < 128 { t[c as usize] } else { f64::NAN } }

fn is_standard(c: char) -> bool { c.is_ascii_uppercase() && STANDARD.contains(c) }

/// The upper-case standard residues of some text, and what was left out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cleaned {
    pub seq: String,
    /// Each letter that was left out, sorted, with " ×n" when it appeared more than once.
    pub unknown: Vec<String>,
}

/// Upper-case residues only, with what was left out. Spaces, digits and dashes are ignored without a mention.
pub fn clean(text: &str) -> Cleaned {
    let letters = js::strip_space_digit_dash(&text.to_uppercase());
    let mut kept = String::new();
    let mut unknown: Vec<(String, usize)> = Vec::new();
    for c in letters.chars() {
        if is_standard(c) { kept.push(c) } else {
            let k = c.to_string();
            match unknown.iter_mut().find(|(u, _)| *u == k) { Some(e) => e.1 += 1, None => unknown.push((k, 1)) }
        }
    }
    // Object.keys(..).sort(): by UTF-16 code units
    unknown.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    Cleaned { seq: kept, unknown: unknown.into_iter().map(|(k, n)| if n > 1 { format!("{k} ×{n}") } else { k }).collect() }
}

/// How many of each of the 20 standard residues a (cleaned) sequence holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Counts(pub [usize; 26]);
impl Counts {
    /// The count for one letter (0 for a letter that is not a residue).
    pub fn get(&self, aa: char) -> usize { if aa.is_ascii_uppercase() { self.0[(aa as u8 - b'A') as usize] } else { 0 } }
    pub fn f(&self, aa: char) -> f64 { self.get(aa) as f64 }
}
impl Serialize for Counts {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(20))?;
        for a in STANDARD.chars() { m.serialize_entry(&a.to_string(), &self.get(a))? }
        m.end()
    }
}

pub fn counts(seq: &str) -> Counts {
    let mut c = [0usize; 26];
    for a in seq.chars() { if a.is_ascii_uppercase() { c[(a as u8 - b'A') as usize] += 1 } }
    Counts(c)
}

/// Sum of the free amino acid masses less one water per peptide bond (0 for an empty sequence).
pub fn molecular_weight(seq: &str, mono: bool) -> f64 {
    let n = js::len16(seq);
    if n == 0 { return 0.0 }
    let d = constants();
    let (w, water) = if mono { (&d.mono, d.water_mono) } else { (&d.average, d.water) };
    let mut sum = 0.0;
    for a in seq.chars() { sum += at(w, a) }
    sum - (n as f64 - 1.0) * water
}

/// Charge at a pH from the Henderson-Hasselbalch equation, using the pK of each charged side chain and of the two ends.
pub fn charge(seq: &str, ph: f64) -> f64 {
    if seq.is_empty() { return 0.0 }
    let d = constants();
    let c = counts(seq);
    let first = seq.chars().next().unwrap();
    let last = seq.chars().next_back().unwrap();
    let nt = at(&d.nterm, first);
    let ct = at(&d.cterm, last);
    let mut q = 0.0;
    for (k, pk) in &d.pos_pk {
        let (num, pk) = if k == "Nterm" { (1.0, if nt.is_nan() { *pk } else { nt }) } else { (c.f(k.chars().next().unwrap()), *pk) };
        q += num / (10f64.powf(ph - pk) + 1.0);
    }
    for (k, pk) in &d.neg_pk {
        let (num, pk) = if k == "Cterm" { (1.0, if ct.is_nan() { *pk } else { ct }) } else { (c.f(k.chars().next().unwrap()), *pk) };
        q -= num / (10f64.powf(pk - ph) + 1.0);
    }
    q
}

/// The pH at which the charge is zero, found by bisection (NaN for an empty sequence).
pub fn isoelectric_point(seq: &str) -> f64 {
    if seq.is_empty() { return f64::NAN }
    let (mut lo, mut hi) = (4.05, 12.0);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        let q = charge(seq, mid);
        if q.abs() < 1e-9 { return mid }
        if q > 0.0 { lo = mid } else { hi = mid }
    }
    (lo + hi) / 2.0
}

/// Extinction coefficient at 280 nm in M-1 cm-1 (Pace et al. 1995): tryptophan, tyrosine and, for the oxidised form, cystine.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Extinction { pub reduced: f64, pub oxidised: f64 }

pub fn extinction(seq: &str) -> Extinction {
    let c = counts(seq);
    let base = c.f('W') * 5500.0 + c.f('Y') * 1490.0;
    Extinction { reduced: base, oxidised: base + (c.f('C') / 2.0).floor() * 125.0 }
}

/// Mean Kyte-Doolittle hydropathy (NaN for an empty sequence).
pub fn gravy(seq: &str) -> f64 {
    let n = js::len16(seq);
    if n == 0 { return f64::NAN }
    let kd = &constants().kd;
    let mut s = 0.0;
    for a in seq.chars() { s += at(kd, a) }
    s / n as f64
}

/// Guruprasad et al. 1990: above 40 predicts an unstable protein. NaN for fewer than two residues.
pub fn instability(seq: &str) -> f64 {
    let s: Vec<char> = seq.chars().collect();
    if s.len() < 2 { return f64::NAN }
    let d = constants();
    let mut sum = 0.0;
    for i in 0..s.len() - 1 {
        let a = s[i];
        sum += if (a as u32) < 128 { at(&d.diwv[a as usize], s[i + 1]) } else { f64::NAN };
    }
    (10.0 / s.len() as f64) * sum
}

/// Ikai 1980: the relative volume taken by the aliphatic side chains (NaN for an empty sequence).
pub fn aliphatic(seq: &str) -> f64 {
    let n = js::len16(seq);
    if n == 0 { return f64::NAN }
    let c = counts(seq);
    let n = n as f64;
    100.0 * (c.f('A') / n + 2.9 * (c.f('V') / n) + 3.9 * ((c.f('I') + c.f('L')) / n))
}

/// Per-residue Kyte-Doolittle values averaged over a window (made odd by adding one when even); `None` near the ends and everywhere
/// when the sequence is shorter than the window.
pub fn hydropathy(seq: &str, window: u32) -> Vec<Option<f64>> {
    let w = if window % 2 == 1 { window } else { window + 1 } as usize;
    let half = (w - 1) / 2;
    let s: Vec<char> = seq.chars().collect();
    let mut out = vec![None; s.len()];
    if s.len() < w { return out }
    let kd = &constants().kd;
    let wf = w as f64;
    let mut sum = 0.0;
    for c in &s[..w] { sum += at(kd, *c) }
    out[half] = Some(sum / wf);
    for i in half + 1..s.len() - half {
        sum += at(kd, s[i + half]) - at(kd, s[i - half - 1]);
        out[i] = Some(sum / wf);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Composition { pub aa: String, pub count: usize, pub percent: f64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Properties {
    pub length: usize,
    pub seq: String,
    pub unknown: Vec<String>,
    pub mass: f64,
    #[serde(rename = "monoisotopicMass")]
    pub monoisotopic_mass: f64,
    #[serde(rename = "pI")]
    pub pi: f64,
    pub charge7: f64,
    #[serde(rename = "extinctionReduced")]
    pub extinction_reduced: f64,
    #[serde(rename = "extinctionOxidised")]
    pub extinction_oxidised: f64,
    pub gravy: f64,
    pub instability: f64,
    pub aliphatic: f64,
    pub composition: Vec<Composition>,
}

/// Everything at once for some pasted text.
pub fn properties(text: &str) -> Properties {
    let Cleaned { seq, unknown } = clean(text);
    let c = counts(&seq);
    let e = extinction(&seq);
    let n = seq.len();
    Properties {
        length: n, mass: molecular_weight(&seq, false), monoisotopic_mass: molecular_weight(&seq, true),
        pi: isoelectric_point(&seq), charge7: charge(&seq, 7.0), extinction_reduced: e.reduced, extinction_oxidised: e.oxidised,
        gravy: gravy(&seq), instability: instability(&seq), aliphatic: aliphatic(&seq),
        composition: STANDARD.chars().map(|a| Composition { aa: a.to_string(), count: c.get(a), percent: if n > 0 { (c.f(a) / n as f64) * 100.0 } else { 0.0 } }).collect(),
        seq, unknown,
    }
}

/// The long texts that live inside the JavaScript modules (sources, rules, method sentences), taken from the real output by
/// `d415f88:scripts/parity/protein.js` into `data/protein-texts.json`.
pub(crate) fn texts() -> &'static serde_json::Value {
    static T: OnceLock<serde_json::Value> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../data/protein-texts.json")).expect("protein-texts.json is valid"))
}
