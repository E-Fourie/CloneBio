//! Sequence basics: cleaning, complements, translation, ranges. Port of `main:app/js/core/dna.js`.
//! Sequences are ASCII, so everything works on bytes.

use serde::Serialize;

/// The bases an IUPAC nucleotide code stands for.
pub fn iupac(code: u8) -> Option<&'static str> {
    Some(match code {
        b'A' => "A", b'C' => "C", b'G' => "G", b'T' => "T",
        b'R' => "AG", b'Y' => "CT", b'S' => "CG", b'W' => "AT", b'K' => "GT", b'M' => "AC",
        b'B' => "CGT", b'D' => "AGT", b'H' => "ACT", b'V' => "ACG", b'N' => "ACGT",
        _ => return None,
    })
}

pub fn complement_base(b: u8) -> u8 {
    match b {
        b'A' => b'T', b'C' => b'G', b'G' => b'C', b'T' => b'A',
        b'R' => b'Y', b'Y' => b'R', b'S' => b'S', b'W' => b'W', b'K' => b'M', b'M' => b'K',
        b'B' => b'V', b'D' => b'H', b'H' => b'D', b'V' => b'B', b'N' => b'N',
        _ => b'N',
    }
}

/// Standard genetic code, codons ordered T, C, A, G.
const CODE: &[u8; 64] = b"FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG";

fn base_index(b: u8) -> Option<usize> {
    match b { b'T' => Some(0), b'C' => Some(1), b'A' => Some(2), b'G' => Some(3), _ => None }
}

fn codon_exact(a: u8, b: u8, c: u8) -> Option<u8> {
    Some(CODE[base_index(a)? * 16 + base_index(b)? * 4 + base_index(c)?])
}

pub const AA3: &[(&str, &str)] = &[
    ("A", "Ala"), ("R", "Arg"), ("N", "Asn"), ("D", "Asp"), ("C", "Cys"), ("Q", "Gln"), ("E", "Glu"), ("G", "Gly"),
    ("H", "His"), ("I", "Ile"), ("L", "Leu"), ("K", "Lys"), ("M", "Met"), ("F", "Phe"), ("P", "Pro"), ("S", "Ser"),
    ("T", "Thr"), ("W", "Trp"), ("Y", "Tyr"), ("V", "Val"), ("*", "Stop"), ("X", "Xaa"),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cleaned {
    pub seq: String,
    pub invalid: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gaps: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rna: Option<bool>,
    #[serde(rename = "mixedUT", skip_serializing_if = "Option::is_none")]
    pub mixed_ut: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CleanOpts {
    /// `-` and `.` become N (positions stay) instead of being dropped; either way they are counted.
    pub gaps_as_n: bool,
    /// Read U as T, and report `rna` / `mixedUT`.
    pub rna: bool,
}

const CODES: &str = "ACGTRYSWKMBDHVN";

/// Letters only, upper-cased; anything that is not an IUPAC code becomes N and is counted.
pub fn clean_dna(text: &str) -> Cleaned {
    let mut seq = String::new();
    let mut invalid = 0;
    for ch in text.chars().filter(|c| c.is_ascii_alphabetic()) {
        let u = ch.to_ascii_uppercase();
        if CODES.contains(u) { seq.push(u) } else { invalid += 1; seq.push('N') }
    }
    Cleaned { seq, invalid, gaps: None, rna: None, mixed_ut: None }
}

/// The file-input form: gaps and RNA are handled as `opts` says.
pub fn clean_dna_with(text: &str, opts: CleanOpts) -> Cleaned {
    let (mut seq, mut invalid, mut gaps) = (String::new(), 0, 0);
    let (mut saw_t, mut saw_u) = (false, false);
    for mut ch in text.chars() {
        if ch == '-' || ch == '.' {
            gaps += 1;
            if opts.gaps_as_n { seq.push('N') }
            continue;
        }
        if !ch.is_ascii_alphabetic() { continue }
        ch = ch.to_ascii_uppercase();
        if opts.rna && ch == 'U' { saw_u = true; ch = 'T' } else if ch == 'T' { saw_t = true }
        if !CODES.contains(ch) { invalid += 1; ch = 'N' }
        seq.push(ch);
    }
    Cleaned { seq, invalid, gaps: Some(gaps), rna: Some(saw_u && !saw_t), mixed_ut: Some(saw_u && saw_t) }
}

pub fn clean_protein(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_alphabetic() || *c == '*').map(|c| c.to_ascii_uppercase()).collect()
}

pub fn complement(seq: &str) -> String {
    seq.bytes().map(|b| complement_base(b) as char).collect()
}

pub fn reverse_complement(seq: &str) -> String {
    seq.bytes().rev().map(|b| complement_base(b) as char).collect()
}

/// Does base `b` satisfy IUPAC code `code`?
pub fn matches_code(b: u8, code: u8) -> bool {
    if b == code { return true }
    match (iupac(code), iupac(b)) {
        (Some(set), Some(have)) => have.bytes().all(|h| set.as_bytes().contains(&h)),
        _ => false,
    }
}

/// Translates from `frame` (0, 1 or 2). Codons with ambiguity codes give X unless every reading agrees.
pub fn translate(seq: &str, frame: usize) -> String {
    let s = seq.as_bytes();
    let mut out = String::new();
    let mut i = frame;
    while i + 3 <= s.len() {
        out.push(codon_to_aa(&s[i..i + 3]) as char);
        i += 3;
    }
    out
}

pub fn codon_to_aa(codon: &[u8]) -> u8 {
    if let Some(aa) = codon_exact(codon[0], codon[1], codon[2]) { return aa }
    let (Some(a), Some(b), Some(c)) = (iupac(codon[0]), iupac(codon[1]), iupac(codon[2])) else { return b'X' };
    let mut found: Option<u8> = None;
    for x in a.bytes() { for y in b.bytes() { for z in c.bytes() {
        let t = codon_exact(x, y, z).unwrap_or(b'X');
        match found { None => found = Some(t), Some(f) if f != t => return b'X', _ => {} }
    } } }
    found.unwrap_or(b'X')
}

pub fn gc_fraction(seq: &str) -> f64 {
    let (mut gc, mut n) = (0u32, 0u32);
    for c in seq.bytes() {
        match c { b'G' | b'C' | b'S' => { gc += 1; n += 1 } b'A' | b'T' | b'W' => n += 1, _ => {} }
    }
    if n > 0 { gc as f64 / n as f64 } else { 0.0 }
}

// ── ranges ───────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range { pub from: i64, pub to: i64 }

impl Range {
    pub fn wraps(&self) -> bool { self.from > self.to }
    pub fn len(&self, n: i64) -> i64 { if self.wraps() { n - self.from + self.to } else { self.to - self.from } }
    pub fn is_empty(&self) -> bool { self.from == self.to }
    pub fn slice(&self, seq: &str) -> String {
        let (f, t) = (self.from as usize, self.to as usize);
        if self.wraps() { format!("{}{}", &seq[f..], &seq[..t]) } else { seq[f..t].to_string() }
    }
    pub fn contains(&self, pos: i64) -> bool {
        if self.wraps() { pos >= self.from || pos < self.to } else { pos >= self.from && pos < self.to }
    }
}

/// Position `p` moved onto the sequence: wrapped when circular, clamped when linear.
pub fn norm(p: i64, n: i64, circular: bool) -> i64 {
    if circular { ((p % n) + n) % n } else { p.clamp(0, n) }
}
