//! Genetic codes and intron-aware translation. Port of `main:app/js/core/gencode.js`.
//!
//! The NCBI tables 1-6, 9-16 and 21-25 (`data/genetic-codes.json`; `status` says whether each was checked against the NCBI page).
//! A coding feature may be a join of parts (exons). The coding sequence is the parts joined in the order the feature lists them
//! (reading order), each part read from its own strand; `codon_start` (1 to 3) skips that many bases at the start and `transl_table`
//! picks the code. A codon whose three bases lie in two parts is translated like any other and listed in `splitCodons`.
//!
//! A record's sequence is ASCII, as in `dna.rs`; positions are 0-based and half open.

use crate::dna;
use crate::protein::js;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// One genetic code: 64 amino acids and 64 start marks, with codons in T, C, A, G order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub id: i64,
    pub name: String,
    pub aas: String,
    pub starts: String,
    pub status: String,
    #[serde(rename = "checkedOn")]
    pub checked_on: String,
    pub source: String,
}

/// What `list()` gives about each table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TableInfo {
    pub id: i64,
    pub name: String,
    pub status: String,
    #[serde(rename = "checkedOn")]
    pub checked_on: String,
    pub source: String,
}

fn tables() -> &'static [Table] {
    static T: OnceLock<Vec<Table>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../data/genetic-codes.json")).expect("genetic-codes.json is valid"))
}

pub fn list() -> Vec<TableInfo> {
    tables().iter().map(|t| TableInfo { id: t.id, name: t.name.clone(), status: t.status.clone(), checked_on: t.checked_on.clone(), source: t.source.clone() }).collect()
}

/// The table with this id, or the message the JavaScript gives.
pub fn get(id: i64) -> Result<&'static Table, String> {
    tables().iter().find(|t| t.id == id).ok_or_else(|| format!("There is no genetic code table {id} here. Tables 1 to 6, 9 to 16 and 21 to 25 are available."))
}

const ORDER: &[u8] = b"TCAG";

/// Position of a codon in the 64-letter strings, or None when a base is not T, C, A or G.
fn index3(a: u8, b: u8, c: u8) -> Option<usize> {
    let f = |x: u8| ORDER.iter().position(|&o| o == x);
    Some(f(a)? * 16 + f(b)? * 4 + f(c)?)
}

fn clean(codon: &str) -> String { codon.to_uppercase().replace('U', "T") }

/// The first three UTF-16 units of a cleaned codon as an index, as `index()` reads it in the JavaScript.
fn index_of(c: &str) -> Option<usize> {
    let u: Vec<u16> = c.encode_utf16().take(3).collect();
    if u.len() < 3 || u.iter().any(|&x| x >= 128) { return None }
    index3(u[0] as u8, u[1] as u8, u[2] as u8)
}

/// The amino acid for a codon (one letter, `*` for stop). Ambiguity codes give X unless every reading agrees.
pub fn codon_aa(codon: &str, table: i64) -> Result<char, String> {
    let t = get(table)?;
    let c = clean(codon);
    if js::len16(&c) != 3 || !c.is_ascii() { return Ok('X') }
    let b = c.as_bytes();
    if let Some(i) = index3(b[0], b[1], b[2]) { return Ok(t.aas.as_bytes()[i] as char) }
    let (Some(x), Some(y), Some(z)) = (dna::iupac(b[0]), dna::iupac(b[1]), dna::iupac(b[2])) else { return Ok('X') };
    let mut found: Option<u8> = None;
    for p in x.bytes() { for q in y.bytes() { for r in z.bytes() {
        let aa = t.aas.as_bytes()[index3(p, q, r).unwrap()];
        match found { None => found = Some(aa), Some(f) if f != aa => return Ok('X'), _ => {} }
    } } }
    Ok(found.map(|f| f as char).unwrap_or('X'))
}

pub fn is_stop(codon: &str, table: i64) -> Result<bool, String> { Ok(codon_aa(codon, table)? == '*') }

/// True when the codon can start translation in this code. (A codon that is not three of T, C, A, G is not a start, and the table
/// is not looked up for it, so a bad table number is not reported then.)
pub fn is_start(codon: &str, table: i64) -> Result<bool, String> {
    match index_of(&clean(codon)) { Some(i) => Ok(get(table)?.starts.as_bytes()[i] == b'M'), None => Ok(false) }
}

/// Options of [`translate`]: the table (1), the frame (0) and whether to stop at the first stop codon.
#[derive(Debug, Clone, Copy)]
pub struct TranslateOpts { pub table: i64, pub frame: usize, pub to_stop: bool }
impl Default for TranslateOpts { fn default() -> Self { TranslateOpts { table: 1, frame: 0, to_stop: false } } }

/// Protein letters for a coding sequence.
pub fn translate(seq: &str, o: &TranslateOpts) -> Result<String, String> {
    get(o.table)?;
    let mut out = String::new();
    // returns true when translation should stop
    let mut step = |codon: &str| -> Result<bool, String> {
        let aa = codon_aa(codon, o.table)?;
        if aa == '*' && o.to_stop { return Ok(true) }
        out.push(aa);
        Ok(false)
    };
    if seq.is_ascii() {
        let mut i = o.frame;
        while i + 3 <= seq.len() { if step(&seq[i..i + 3])? { break } i += 3 }
    } else {
        let u: Vec<u16> = seq.encode_utf16().collect();
        let mut i = o.frame;
        while i + 3 <= u.len() { if step(&String::from_utf16_lossy(&u[i..i + 3]))? { break } i += 3 }
    }
    Ok(out)
}

/// One part of a feature's location: 0-based, half open, `strand` 1, -1, 0 or absent (then the feature's strand decides).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Part {
    pub from: i64,
    pub to: i64,
    #[serde(default)]
    pub strand: Option<i64>,
}

/// The parts of a feature, in reading order, and the qualifiers `translate_cds` reads (`transl_table`, `codon_start`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Feature {
    #[serde(default)]
    pub strand: Option<i64>,
    #[serde(default)]
    pub locations: Vec<Part>,
    #[serde(default)]
    pub qualifiers: BTreeMap<String, Vec<String>>,
}

/// Where a coding part came from: its place on the record, its strand and where it sits along the coding sequence.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CdsPart { pub from: i64, pub to: i64, pub strand: i64, pub offset: usize, pub length: usize }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CdsSequence { pub seq: String, pub parts: Vec<CdsPart> }

/// A feature's parts as physical pieces in reading order (`location::physical_parts`); an absent strand stays absent.
fn physical_parts(locations: &[Part], n: i64) -> Vec<Part> {
    let mut out = Vec::new();
    for p in locations {
        let one = crate::location::Part::new(p.from, p.to, p.strand.unwrap_or(0));
        for r in crate::location::physical_parts(&[one], n) { out.push(Part { from: r.from, to: r.to, strand: p.strand }) }
    }
    out
}

/// The coding bases: each physical part in reading order, from its own strand.
pub fn cds_sequence(seq: &str, f: &Feature) -> CdsSequence {
    let n = js::len16(seq) as i64;
    let mut out = String::new();
    let mut parts = Vec::new();
    for p in physical_parts(&f.locations, n) {
        let strand = if p.strand == Some(-1) || (p.strand.is_none() && f.strand == Some(-1)) { -1 } else { 1 };
        let raw = String::from_utf8_lossy(js::slice(seq.as_bytes(), p.from, p.to)).into_owned();
        let piece = if strand == -1 { dna::reverse_complement(&raw) } else { raw };
        parts.push(CdsPart { from: p.from, to: p.to, strand, offset: out.len(), length: piece.len() });
        out.push_str(&piece);
    }
    CdsSequence { seq: out, parts }
}

/// Where a base of the coding sequence sits on the record.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Genomic { pub pos: i64, pub strand: i64 }

/// Where base `offset` (0-based, along the coding sequence) lies on the record; None when it is past the end.
pub fn cds_to_genomic(cds: &CdsSequence, offset: i64) -> Option<Genomic> {
    for p in &cds.parts {
        if offset >= p.offset as i64 && offset < (p.offset + p.length) as i64 {
            let k = offset - p.offset as i64;
            return Some(Genomic { pos: if p.strand == -1 { p.to - 1 - k } else { p.from + k }, strand: p.strand });
        }
    }
    None
}

fn qual<'a>(f: &'a Feature, k: &str) -> Option<&'a str> {
    f.qualifiers.get(k).and_then(|v| v.first()).map(|s| s.as_str()).filter(|s| !s.is_empty())
}

/// A coding feature translated, with what was odd about it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranslatedCds {
    pub protein: String,
    pub dna: String,
    pub table: i64,
    #[serde(rename = "codonStart")]
    pub codon_start: i64,
    pub partial: bool,
    #[serde(rename = "stopInside")]
    pub stop_inside: bool,
    #[serde(rename = "startOk")]
    pub start_ok: bool,
    #[serde(rename = "splitCodons")]
    pub split_codons: Vec<i64>,
    pub notes: Vec<String>,
    pub cds: CdsSequence,
}

/// Translates a coding feature of a record. `table` overrides the feature's `transl_table` (which falls back to the standard code,
/// with a note, when it names a table that is not here).
pub fn translate_cds(seq: &str, f: &Feature, table: Option<i64>) -> Result<TranslatedCds, String> {
    let tq = qual(f, "transl_table");
    let known = |v: f64| tables().iter().find(|t| t.id as f64 == v).map(|t| t.id);
    let table_id = match table {
        Some(t) => t,
        None => tq.and_then(|q| known(js::to_number(q))).unwrap_or(1),
    };
    get(table_id)?;
    let mut notes = Vec::new();
    if let (None, Some(q)) = (table, tq) {
        if known(js::to_number(q)).is_none() { notes.push(format!("The feature asks for genetic code table {q}, which is not available here; the standard code was used.")) }
    }
    let cds = cds_sequence(seq, f);
    let v = js::parse_int10(qual(f, "codon_start").unwrap_or("1"));
    let v = if v.is_nan() || v == 0.0 { 1.0 } else { v };
    let cs = v.clamp(1.0, 3.0) as i64;
    let coding = cds.seq.get((cs - 1) as usize..).unwrap_or("");
    let protein = translate(coding, &TranslateOpts { table: table_id, ..Default::default() })?;
    let stop_inside = !protein.is_empty() && protein[..protein.len() - 1].contains('*');
    let start_ok = coding.len() >= 3 && is_start(&coding[..3], table_id)?;
    let mut split_codons = Vec::new();
    for p in cds.parts.iter().skip(1) {
        let rel = p.offset as i64 - (cs - 1);
        if rel >= 0 && rel % 3 != 0 { split_codons.push(rel.div_euclid(3)) }
    }
    let partial = coding.len() % 3 != 0;
    if partial { notes.push(format!("The coding sequence is {} bases after codon_start, not a whole number of codons; the last {} are left out.", coding.len(), coding.len() % 3)) }
    if stop_inside { notes.push("A stop codon appears before the end of the feature.".into()) }
    Ok(TranslatedCds { protein, dna: coding.to_string(), table: table_id, codon_start: cs, partial, stop_inside, start_ok, split_codons, notes, cds })
}
