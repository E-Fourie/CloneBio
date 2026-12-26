//! File formats. Port of `main:app/js/core/formats.js`.
//!
//! Reads GenBank, EMBL, GFF3, FASTA, plain text and the legacy binary `.dna` format. Writes only open formats: GenBank, DDBJ,
//! EMBL, GFF3, FASTA and plain text (never the legacy `.dna` format).
//!
//! A document is `{ name, molecule: 'DNA' | 'protein', seq, circular, features[], primers[], meta }` and a feature is
//! `{ id, type, name, strand: 1 | -1 | 0, locations: [{ from, to, strand }], qualifiers: { key: [values] }, color }`, with positions
//! as in `dna.rs` (0-based, half open; `from > to` means over the origin).
//!
//! Strings in the JS are UTF-16: where a length or a cut matters (column widths, caps, `slice`), this module counts UTF-16 units
//! the same way. The only difference: a cut that would split an astral character in two gives U+FFFD where the JS keeps a lone
//! surrogate. JS multi-line regexes also treat U+2028/U+2029 as line ends; here only `\n` ends a line (a file that has them inside
//! a header line makes the JS reader crash, so no real file does).
//!
//! The clock is not read here: `WriteOpts::date` gives the day the GenBank `LOCUS` line shows when the document has none.

use crate::{coords, dna, location as loc, so};
use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

pub use crate::location::Part;
pub use crate::readers::{is_js_ws, js_trim, u16len};

// ───────────────────────── small string helpers (JS semantics) ─────────────────────────

fn trim_start_js(s: &str) -> &str { s.trim_start_matches(is_js_ws) }
fn trim_end_js(s: &str) -> &str { s.trim_end_matches(is_js_ws) }
fn u16s(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
fn s16(u: &[u16]) -> String { String::from_utf16_lossy(u) }
/// JS `s.slice(a, b)` by UTF-16 units.
fn slice16(s: &str, a: usize, b: usize) -> String {
    if s.is_ascii() { let e = b.min(s.len()); let st = a.min(e); return s[st..e].to_string() }
    let u = u16s(s);
    let e = b.min(u.len());
    let st = a.min(e);
    s16(&u[st..e])
}
/// JS `s.slice(0, n)`.
fn head16(s: &str, n: usize) -> String { slice16(s, 0, n) }
fn is_word(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }
/// Does `s` start with `word` followed by a word boundary (`/^WORD\b/`)?
fn starts_word(s: &str, word: &str) -> bool {
    s.starts_with(word) && s[word.len()..].chars().next().is_none_or(|c| !is_word(c))
}
fn pad_end(s: &str, w: usize) -> String {
    let l = u16len(s);
    if l >= w { s.to_string() } else { format!("{s}{}", " ".repeat(w - l)) }
}
fn pad_start(s: &str, w: usize) -> String {
    let l = u16len(s);
    if l >= w { s.to_string() } else { format!("{}{s}", " ".repeat(w - l)) }
}
fn all_digits(s: &str) -> bool { !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) }
/// JS `Number(digits)` for a digit string, as an integer (large values saturate; the JS keeps a float).
fn num_of(s: &str) -> i64 { s.parse::<f64>().map(|f| f as i64).unwrap_or(0) }
/// `s.split(/\s+/)` on text with no leading or trailing white space.
fn split_ws(s: &str) -> Vec<&str> { s.split(is_js_ws).filter(|x| !x.is_empty()).collect() }
/// Leading run of `c` characters (bytes).
fn lead(s: &str, c: u8) -> usize { s.bytes().take_while(|&b| b == c).count() }
fn nonws(c: Option<char>) -> bool { c.is_some_and(|c| !is_js_ws(c)) }

/// What the readers know about a file's text: the bytes decoded as the browser's `TextDecoder('utf-8')` does (bad bytes become
/// U+FFFD, a leading byte-order mark is dropped).
pub fn decode_utf8(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or_else(|| s.into_owned())
}
fn strip_bom(s: &str) -> &str { s.strip_prefix('\u{feff}').unwrap_or(s) }
/// `.replace(/\r\n?/g, '\n')`
fn norm_newlines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\r' { if it.peek() == Some(&'\n') { it.next(); } out.push('\n') } else { out.push(c) }
    }
    out
}

// ───────────────────────── data model ─────────────────────────

/// Qualifiers: `{ key: [values] }` keeping the order a JS object enumerates in (whole-number keys first, ascending; then the
/// others in the order they were added).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Quals(Vec<(String, Vec<String>)>);

fn is_array_index(k: &str) -> bool {
    !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()) && (k == "0" || !k.starts_with('0')) && k.len() <= 10 && k.parse::<u64>().is_ok_and(|n| n < 4294967295)
}

impl Quals {
    pub fn new() -> Quals { Quals(Vec::new()) }
    pub fn get(&self, k: &str) -> Option<&Vec<String>> { self.0.iter().find(|(x, _)| x == k).map(|(_, v)| v) }
    pub fn get_mut(&mut self, k: &str) -> Option<&mut Vec<String>> { self.0.iter_mut().find(|(x, _)| x == k).map(|(_, v)| v) }
    pub fn contains(&self, k: &str) -> bool { self.get(k).is_some() }
    /// `q[k] = values` (an existing key keeps its place).
    pub fn set(&mut self, k: &str, v: Vec<String>) {
        if let Some(e) = self.get_mut(k) { *e = v } else { self.0.push((k.to_string(), v)) }
    }
    /// `(q[k] = q[k] || []).push(v)`
    pub fn push(&mut self, k: &str, v: String) {
        if let Some(e) = self.get_mut(k) { e.push(v) } else { self.0.push((k.to_string(), vec![v])) }
    }
    /// `delete q[k]`
    pub fn remove(&mut self, k: &str) -> Option<Vec<String>> {
        let i = self.0.iter().position(|(x, _)| x == k)?;
        Some(self.0.remove(i).1)
    }
    /// `q[k] && q[k][0]` where an empty string counts as nothing.
    pub fn first(&self, k: &str) -> Option<&str> { self.get(k).and_then(|v| v.first()).map(|s| s.as_str()).filter(|s| !s.is_empty()) }
    /// `q[k][0]` (an empty string is kept).
    pub fn first_raw(&self, k: &str) -> Option<&str> { self.get(k).and_then(|v| v.first()).map(|s| s.as_str()) }
    pub fn len(&self) -> usize { self.0.len() }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    /// Entries in the order `Object.keys` gives.
    pub fn iter(&self) -> Vec<(&str, &Vec<String>)> {
        let mut idx: Vec<&(String, Vec<String>)> = self.0.iter().filter(|(k, _)| is_array_index(k)).collect();
        idx.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(0));
        let mut out: Vec<(&str, &Vec<String>)> = idx.into_iter().map(|(k, v)| (k.as_str(), v)).collect();
        out.extend(self.0.iter().filter(|(k, _)| !is_array_index(k)).map(|(k, v)| (k.as_str(), v)));
        out
    }
    pub fn keys(&self) -> Vec<&str> { self.iter().into_iter().map(|(k, _)| k).collect() }
}

impl Serialize for Quals {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let it = self.iter();
        let mut m = s.serialize_map(Some(it.len()))?;
        for (k, v) in it { m.serialize_entry(k, v)? }
        m.end()
    }
}
impl<'de> Deserialize<'de> for Quals {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Quals;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("a map of qualifier lists") }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Quals, A::Error> {
                let mut q = Quals::new();
                while let Some((k, v)) = a.next_entry::<String, Vec<String>>()? { q.set(&k, v) }
                Ok(q)
            }
        }
        d.deserialize_map(V)
    }
}

/// `[key, index, flags]`: the order qualifiers were read in (flags: 1 = written without quotes or as a bare flag, 2 = empty quoted value).
pub type QOrder = Vec<(String, usize, u32)>;

/// A feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(rename = "type")]
    pub r#type: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub strand: i64,
    #[serde(default)]
    pub locations: Vec<Part>,
    #[serde(default)]
    pub qualifiers: Quals,
    #[serde(rename = "qOrder", default, skip_serializing_if = "Option::is_none")]
    pub q_order: Option<QOrder>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(rename = "locOp", default, skip_serializing_if = "Option::is_none")]
    pub loc_op: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gff: Option<Gff>,
    #[serde(rename = "nameSetByUser", default, skip_serializing_if = "Option::is_none")]
    pub name_set_by_user: Option<bool>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Feature {
    pub fn new(r#type: &str, name: &str, strand: i64, locations: Vec<Part>, qualifiers: Quals) -> Feature {
        Feature { id: None, r#type: r#type.into(), name: name.into(), strand, locations, qualifiers, q_order: None, color: None, loc_op: None, remote: None, gff: None, name_set_by_user: None, other: Map::new() }
    }
}

/// What a GFF3 line carried that a flat file has no place for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Gff {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// A string, or a list of strings when the feature has several parents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Value>,
}

/// A binding site of a primer (legacy `.dna`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Binding { pub from: i64, pub to: i64, pub strand: i64 }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Primer { pub name: String, pub seq: String, #[serde(default)] pub binding: Vec<Binding> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<i64>,
    pub message: String,
}

/// The whole-molecule `source` entry of a feature table.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Source {
    #[serde(default)]
    pub qualifiers: Quals,
    #[serde(rename = "qOrder", default, skip_serializing_if = "Option::is_none")]
    pub q_order: Option<QOrder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub whole: Option<bool>,
}

/// A feature none of whose parts lie on this record: kept as it was and written back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unplaced {
    #[serde(rename = "type")]
    pub r#type: String,
    pub location: String,
    #[serde(default)]
    pub qualifiers: Quals,
    #[serde(rename = "qOrder", default, skip_serializing_if = "Option::is_none")]
    pub q_order: Option<QOrder>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Organism {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineage: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    #[serde(default)]
    pub n: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authors: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consrtm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pubmed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<Vec<(String, String)>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block { pub tag: String, pub lines: Vec<String> }

/// Header blocks of the file's own format that CloneBio has no field for, kept so the file can be written back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Extra {
    pub format: String,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(rename = "droppedFeatures", default, skip_serializing_if = "Option::is_none")]
    pub dropped_features: Option<Vec<Feature>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Locus {
    #[serde(default)]
    pub name: String,
    #[serde(rename = "moleculeType", default, skip_serializing_if = "Option::is_none")]
    pub molecule_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topology: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub division: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(rename = "dataClass", default, skip_serializing_if = "Option::is_none")]
    pub data_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sv: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryItem { pub at: String, pub label: String }

/// Everything about a record that is not its sequence, features or primers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accession: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keywords: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dblink: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organism: Option<Organism>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<Vec<Reference>>,
    #[serde(rename = "extra", default, skip_serializing_if = "Option::is_none")]
    pub extra_blocks: Option<Extra>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locus: Option<Locus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Source>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unplaced: Option<Vec<Unplaced>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rna: Option<bool>,
    #[serde(rename = "caseStyle", default, skip_serializing_if = "Option::is_none")]
    pub case_style: Option<String>,
    #[serde(rename = "caseRuns", default, skip_serializing_if = "Option::is_none")]
    pub case_runs: Option<Vec<(i64, i64)>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<Vec<HistoryItem>>,
    #[serde(rename = "declaredLength", default, skip_serializing_if = "Option::is_none")]
    pub declared_length: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<Warning>>,
    #[serde(rename = "warningCount", default, skip_serializing_if = "Option::is_none")]
    pub warning_count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guess: Option<String>,
    #[serde(rename = "gffPragmas", default, skip_serializing_if = "Option::is_none")]
    pub gff_pragmas: Option<Vec<String>>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A document: one record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub name: String,
    pub molecule: String,
    pub seq: String,
    pub circular: bool,
    #[serde(default)]
    pub features: Vec<Feature>,
    #[serde(default)]
    pub primers: Vec<Primer>,
    #[serde(default)]
    pub meta: Meta,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// Inputs of `make_doc`; anything left out gets the JS default.
#[derive(Debug, Clone, Default)]
pub struct DocParts {
    pub name: Option<String>,
    pub molecule: Option<String>,
    pub seq: Option<String>,
    pub circular: bool,
    pub features: Vec<Feature>,
    pub primers: Vec<Primer>,
    pub meta: Meta,
}

/// Options of the writers. `date` is `(year, month 1-12, day)` for a new GenBank `LOCUS` line; `warnings` collects what could not
/// be written as it was; `ddbj` writes the DDBJ form of GenBank.
#[derive(Debug, Default)]
pub struct WriteOpts {
    pub date: Option<(i32, u32, u32)>,
    pub warnings: Option<Vec<Warning>>,
    pub ddbj: bool,
}

impl WriteOpts {
    fn warn(&mut self, code: &str, message: String) {
        if let Some(w) = self.warnings.as_mut() { w.push(Warning { code: code.into(), line: None, message }) }
    }
}

// ───────────────────────── colours, names ─────────────────────────

/// Colours that molecular biologists expect for each feature type.
pub const TYPE_COLORS: &[(&str, &str)] = &[
    ("CDS", "#a9d6f5"), ("gene", "#b9e6d3"), ("promoter", "#ffd9b8"), ("terminator", "#ffbfc4"), ("rep_origin", "#cdd3f5"), ("primer_bind", "#e4f1c4"),
    ("misc_feature", "#dde1e8"), ("regulatory", "#fbd5e5"), ("protein_bind", "#e5d8f7"), ("RBS", "#fff0b3"), ("polyA_signal", "#f7c6d9"), ("sig_peptide", "#c9ecd2"),
    ("misc_recomb", "#bfe3fb"), ("enhancer", "#ffe0b3"), ("mRNA", "#d3f0df"), ("tag", "#d7c9f2"), ("source", "#e9ecf0"),
];
pub fn color_for_type(t: &str) -> &'static str {
    TYPE_COLORS.iter().find(|(k, _)| *k == t).map(|(_, v)| *v).unwrap_or("#dde1e8")
}

const HISTORY_KEY: &str = "clonebio_history";
const HISTORY_MAX: usize = 1000;

/// The record of what has been done to a sequence travels in the file as one `/clonebio_history="time|what"` qualifier per step on
/// the source feature; this reads it back into `meta.history`.
fn pull_history(meta: &mut Meta) {
    let Some(src) = meta.source.as_mut() else { return };
    let Some(q) = src.qualifiers.get(HISTORY_KEY) else { return };
    let h: Vec<HistoryItem> = q.iter().filter_map(|v| {
        let i = v.find('|')?;
        Some(HistoryItem { at: v[..i].to_string(), label: v[i + 1..].to_string() })
    }).collect();
    meta.history = Some(h);
    src.qualifiers.remove(HISTORY_KEY);
    // in the JS `meta.source` and `meta.sources[0]` are one object, so the removal shows in both
    if let Some(s0) = meta.sources.as_mut().and_then(|s| s.first_mut()) { s0.qualifiers.remove(HISTORY_KEY); }
}

struct SourceOut { qualifiers: Quals, q_order: Option<QOrder> }
fn source_with_history(meta: &Meta) -> Option<SourceOut> {
    let hist = meta.history.as_deref().unwrap_or(&[]);
    let h = &hist[hist.len().saturating_sub(HISTORY_MAX)..];
    if meta.source.is_none() && h.is_empty() { return None }
    let mut qualifiers = Quals::new();
    if let Some(s) = &meta.source { for (k, v) in s.qualifiers.iter() { qualifiers.set(k, v.clone()) } }
    qualifiers.remove(HISTORY_KEY);
    if !h.is_empty() {
        qualifiers.set(HISTORY_KEY, h.iter().map(|x| format!("{}|{}", x.at, collapse_newlines(&x.label))).collect());
    }
    Some(SourceOut { qualifiers, q_order: meta.source.as_ref().and_then(|s| s.q_order.clone()) })
}
/// `.replace(/[\r\n]+/g, ' ')`
fn collapse_newlines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_run = false;
    for c in s.chars() {
        if c == '\r' || c == '\n' { if !in_run { out.push(' ') } in_run = true } else { out.push(c); in_run = false }
    }
    out
}

/// GenBank and EMBL feature keys are one word of up to 15 characters; any other type is written as misc_feature.
fn feature_key(f: &Feature) -> String {
    let t = &f.r#type;
    let n = u16len(t);
    if (1..=15).contains(&n) && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '\'' | '*' | '-')) { t.clone() } else { "misc_feature".into() }
}

/// Builds a document: numbers the features from 1 and gives each its type's colour when it has none.
pub fn make_doc(p: DocParts) -> Doc {
    let mut features = p.features;
    for (i, f) in features.iter_mut().enumerate() {
        f.id = Some(Value::from(i as i64 + 1));
        if f.color.as_deref().is_none_or(str::is_empty) { f.color = Some(color_for_type(&f.r#type).to_string()) }
    }
    Doc {
        name: p.name.filter(|s| !s.is_empty()).unwrap_or_else(|| "Untitled".into()),
        molecule: p.molecule.filter(|s| !s.is_empty()).unwrap_or_else(|| "DNA".into()),
        seq: p.seq.unwrap_or_default(), circular: p.circular, features, primers: p.primers, meta: p.meta, other: Map::new(),
    }
}

fn feature_name(t: &str, q: &Quals) -> String {
    for k in ["label", "gene", "product", "standard_name", "note"] {
        if let Some(v) = q.first(k) { return head16(v, 80) }
    }
    t.to_string()
}
fn strand_of(parts: &[Part]) -> i64 { parts.first().map_or(0, |p| p.strand) }

/// Location text such as `join(complement(1..5),8..10)` to parts in reading order (see `location.rs`). `None` when no part lies on this
/// record (a location on another record, which CloneBio does not follow, or text that cannot be read).
pub fn parse_location(text: &str, n: Option<i64>, circular: bool) -> Option<Vec<Part>> {
    let r = loc::parse_insdc(text, n, circular);
    if r.parts.is_empty() { None } else { Some(r.parts) }
}

// ───────────────────────── warnings ─────────────────────────

/// A warning collector for one record: at most 200 are kept, all are counted.
#[derive(Default)]
pub struct Warner { pub list: Vec<Warning>, pub count: usize }
impl Warner {
    fn warn(&mut self, code: &str, message: impl Into<String>) { self.warn_at(code, message, None) }
    fn warn_at(&mut self, code: &str, message: impl Into<String>, line: Option<i64>) {
        self.count += 1;
        if self.list.len() < 200 { self.list.push(Warning { code: code.into(), line: line.filter(|l| *l != 0), message: message.into() }) }
    }
}
fn attach_warnings(meta: &mut Meta, w: Warner) {
    if w.count > 0 { meta.warnings = Some(w.list); meta.warning_count = Some(w.count as i64) }
}

// ───────────────────────── GenBank: qualifiers and feature table ─────────────────────────

fn is_qual_key_char(c: char) -> bool { c.is_ascii_alphanumeric() || matches!(c, '_' | '\'' | '-') }
/// The INSDC qualifier names: letters, digits, underscore, apostrophe and hyphen (`/^[A-Za-z0-9_'-]+$/`).
fn is_qual_key(k: &str) -> bool { !k.is_empty() && k.chars().all(is_qual_key_char) }
/// `/^\/([A-Za-z0-9_'-]+)(=|$)/`: the key, and whether the line was a bare flag (no `=`), with the length of the match.
fn qual_start(t: &str) -> Option<(&str, bool, usize)> {
    let rest = t.strip_prefix('/')?;
    let k = rest.bytes().take_while(|&b| is_qual_key_char(b as char)).count();
    if k == 0 { return None }
    match rest.as_bytes().get(k) {
        None => Some((&rest[..k], true, 1 + k)),
        Some(b'=') => Some((&rest[..k], false, 2 + k)),
        _ => None,
    }
}
/// Qualifiers whose wrapped lines are joined with nothing (they hold no spaces).
const GLUE_KEYS: [&str; 5] = ["translation", "transl_except", "anticodon", "db_xref", "protein_id"];
/// Keys the feature table defines as literal text or controlled vocabulary: written without quotes.
const LITERAL_KEYS: [&str; 13] = ["anticodon", "citation", "codon_start", "compare", "direction", "estimated_length", "mod_base", "number", "rpt_type", "rpt_unit_range", "tag_peptide", "transl_except", "transl_table"];
/// A line of this many characters after the 21 columns of indent reaches column 79: it was cut, not wrapped.
const FORCED_CUT: usize = 58;
const CAP_VALUE: usize = 64 * 1024;
const CAP_TRANSLATION: usize = 1024 * 1024;
const CAP_PER_FEATURE: usize = 1000;
const CAP_FEATURES: usize = 200000;
const CAP_LINE: usize = 1024 * 1024;
const CAP_BLOCK: usize = 256 * 1024;

fn cap_of(k: &str) -> usize { if k == "translation" { CAP_TRANSLATION } else { CAP_VALUE } }
fn cap_line(l: &str) -> String { if l.len() > CAP_LINE && u16len(l) > CAP_LINE { head16(l, CAP_LINE) } else { l.to_string() } }
fn odd_quotes(s: &str) -> bool { s.bytes().filter(|&b| b == b'"').count() & 1 == 1 }

struct QualState { q: Quals, order: QOrder, key: Option<String>, value: String, is_flag: bool, open: bool, count: usize, capped: bool }
impl QualState {
    fn flush(&mut self, w: &mut Warner) {
        let Some(key) = self.key.clone() else { return };
        let mut v = self.value.clone();
        let mut flags = 0;
        if self.is_flag { v = String::new(); flags = 1 }
        else if v.starts_with('"') {
            v = if v.len() >= 2 && v.ends_with('"') && !self.open { v[1..v.len() - 1].to_string() } else { v[1..].to_string() };
            v = v.replace("\"\"", "\"");
            if v.is_empty() { flags = 2 }
        } else { flags = 1 }
        let cap = cap_of(&key);
        if v.len() > cap && u16len(&v) > cap {
            v = head16(&v, cap);
            w.warn("QUAL_CAP", format!("The value of /{key} was longer than {cap} characters and was cut."));
        }
        if self.count >= CAP_PER_FEATURE {
            if !self.capped { w.warn("QUAL_CAP", format!("A feature with more than {CAP_PER_FEATURE} qualifiers was cut.")) }
            self.capped = true;
            return;
        }
        self.count += 1;
        self.q.push(&key, v);
        let idx = self.q.get(&key).map_or(0, |x| x.len() - 1);
        self.order.push((key, idx, flags));
    }
}

/// Lines of a feature's qualifiers (as they stand in the file, with their indent) to the qualifiers and the order they were read in.
/// A line starts a new qualifier only when no quote is open and it looks like `/name` or `/name=`; a quote is open while an odd
/// number of `"` has been read in the value.
fn parse_qualifiers(lines: &[String], w: &mut Warner) -> (Quals, QOrder) {
    let mut st = QualState { q: Quals::new(), order: vec![], key: None, value: String::new(), is_flag: false, open: false, count: 0, capped: false };
    let (mut prev_text, mut prev_value_part) = (String::new(), String::new());
    for raw in lines {
        let line0 = cap_line(raw);
        let ind = line0.bytes().take(21).take_while(|&b| b == b' ').count();
        let line = trim_end_js(&line0[ind..]).to_string();
        let t = trim_start_js(&line).to_string();
        let m = if st.open { None } else { qual_start(&t) };
        if let Some((k, flag, mlen)) = m {
            st.flush(w);
            st.key = Some(k.to_string());
            st.is_flag = flag;
            st.value = if flag { String::new() } else { t[mlen..].to_string() };
            st.open = odd_quotes(&st.value);
            prev_text = t.clone();
            prev_value_part = st.value.strip_prefix('"').unwrap_or(&st.value).to_string();
        } else if let Some(key) = st.key.clone() {
            // translations are one long word, a cut line has no space in it; everything else was wrapped at a space
            let glue = GLUE_KEYS.contains(&key.as_str())
                || (u16len(&prev_text) >= FORCED_CUT && (line.starts_with(' ') || !trim_start_js(&prev_value_part).contains(' ')));
            if !glue { st.value.push(' ') }
            st.value.push_str(&line);
            if odd_quotes(&line) { st.open = !st.open }
            prev_text = line.clone();
            prev_value_part = line;
            let cap = cap_of(&key);
            if st.value.len() > cap + 8 && u16len(&st.value) > cap + 8 { st.value = head16(&st.value, cap + 8) }
        }
    }
    st.flush(w);
    (st.q, st.order)
}

// The private colour qualifiers: other programs keep a feature's colour in a pair of qualifiers named like <prefix>_fwdcolor and
// <prefix>_revcolor. They are opaque here: held and written like any other qualifier, in the order read.
const DEFAULT_COLOUR_KEYS: [&str; 2] = ["ApEinfo_fwdcolor", "ApEinfo_revcolor"];
/// `/_(fwd|rev)colou?r$/i`: which of the two a key ends in, case-insensitively.
fn colour_dir(k: &str) -> Option<&'static str> {
    let l = k.to_ascii_lowercase();
    let base = l.strip_suffix("color").or_else(|| l.strip_suffix("colour"))?;
    if base.ends_with("_fwd") { Some("fwd") } else if base.ends_with("_rev") { Some("rev") } else { None }
}
fn colour_keys(q: &Quals) -> Vec<String> {
    q.keys().into_iter().filter(|k| colour_dir(k).is_some() && q.get(k).is_some_and(|v| !v.is_empty())).map(str::to_string).collect()
}
/// The colour shown for a feature is read from the first pair (the reverse one for a minus-strand feature).
fn colour_of(q: &Quals, strand: i64) -> Option<String> {
    let ks = colour_keys(q);
    let pick = |which: &str| ks.iter().find(|k| colour_dir(k) == Some(which));
    let k = if strand < 0 { pick("rev").or_else(|| pick("fwd")) } else { pick("fwd").or_else(|| pick("rev")) };
    k.and_then(|k| q.get(k)).and_then(|v| v.first()).cloned()
}
/// Only when the colour was changed in CloneBio are the values of the pairs present set to the new colour, in place; with no pair
/// present, one is added.
fn with_colour(q: &mut Quals, f: &Feature) {
    let def = color_for_type(&f.r#type);
    let from_file = colour_of(q, f.strand);
    let fcol = f.color.as_deref().filter(|c| !c.is_empty()).unwrap_or(def);
    if fcol == from_file.as_deref().unwrap_or(def) { return }
    let ks = colour_keys(q);
    let want = f.color.as_deref().filter(|c| !c.is_empty() && *c != def);
    if !ks.is_empty() {
        for k in ks {
            match want {
                Some(w) => { if let Some(v) = q.get_mut(&k) { if !v.is_empty() { v[0] = w.to_string() } } }
                None => { q.remove(&k); }
            }
        }
    } else if let Some(w) = want {
        for k in DEFAULT_COLOUR_KEYS { q.set(k, vec![w.to_string()]) }
    }
}

struct Table { features: Vec<Feature>, sources: Vec<Source>, unplaced: Vec<Unplaced> }
struct Cur { r#type: String, loc: Vec<String>, q: Vec<String> }

fn finish_entry(cur: Cur, n: Option<i64>, circular: bool, w: &mut Warner, t: &mut Table, over_cap: &mut bool) {
    if t.features.len() + t.unplaced.len() >= CAP_FEATURES {
        if !*over_cap { w.warn("QUAL_CAP", format!("A record with more than {CAP_FEATURES} features was cut.")) }
        *over_cap = true;
        return;
    }
    let mut cur = cur;
    let text = cur.loc.concat();
    let r = loc::parse_insdc(&text, n, circular);
    for x in &r.warnings { w.warn(&x.code, format!("{} ({} {})", x.message, cur.r#type, head16(&text, 60))) }
    let (mut q, order) = parse_qualifiers(&cur.q, w);
    if cur.r#type == "source" {
        let whole = n.is_some_and(|n| text == format!("1..{n}"));
        t.sources.push(Source { qualifiers: q, q_order: Some(order), location: Some(text), whole: if whole { Some(true) } else { None } });
    } else if r.parts.is_empty() {
        t.unplaced.push(Unplaced { r#type: cur.r#type.clone(), location: r.remote.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| text.clone()), qualifiers: q, q_order: Some(order) });
        w.warn("LOC_DROPPED", format!("The {} at {} has no part on this record, so it is kept but not drawn.", cur.r#type, head16(&text, 60)));
    } else {
        let mut parts = r.parts;
        // GenBank cannot say "no direction"; CloneBio notes it in a qualifier so a saved file reads back the same.
        let undirected = q.first_raw("clonebio_direction") == Some("none");
        q.remove("clonebio_direction");
        // a feature type that is not a valid GenBank key was saved as misc_feature, with its own name kept alongside
        if let Some(v) = q.get("clonebio_type") { if let Some(x) = v.first() { cur.r#type = x.clone() } q.remove("clonebio_type"); }
        if undirected { for p in parts.iter_mut() { p.strand = 0 } }
        let strand = strand_of(&parts);
        let color = colour_of(&q, strand);
        let mut f = Feature::new(&cur.r#type, &feature_name(&cur.r#type, &q), strand, parts, q);
        f.q_order = Some(order);
        f.color = color;
        if r.loc_op == "order" { f.loc_op = Some("order".into()) }
        if let Some(rm) = r.remote.filter(|s| !s.is_empty()) { f.remote = Some(rm) }
        t.features.push(f);
    }
}

/// Reads the feature table. Returns the features, the sources (the qualifiers of the whole-molecule `source` entries, kept apart so
/// they do not draw as one giant feature) and the features none of whose parts lie on this record.
fn parse_feature_table(lines: &[String], n: Option<i64>, circular: bool, w: &mut Warner) -> Table {
    let mut t = Table { features: vec![], sources: vec![], unplaced: vec![] };
    let mut cur: Option<Cur> = None;
    let mut over_cap = false;
    for line in lines {
        if js_trim(line).is_empty() { continue }
        let k = lead(line, b' ');
        if (1..=8).contains(&k) && nonws(line[k..].chars().next()) {
            if let Some(c) = cur.take() { finish_entry(c, n, circular, w, &mut t, &mut over_cap) }
            // /^ {1,8}(\S+)\s+(\S.*)$/
            let rest = &line[k..];
            let key_end = rest.find(is_js_ws).unwrap_or(rest.len());
            let after = &rest[key_end..];
            let loc_start = after.trim_start_matches(is_js_ws);
            if key_end < rest.len() && nonws(loc_start.chars().next()) && !loc_start.contains(['\u{2028}', '\u{2029}']) {
                cur = Some(Cur { r#type: rest[..key_end].to_string(), loc: vec![js_trim(loc_start).to_string()], q: vec![] });
            }
        } else if let Some(c) = cur.as_mut() {
            let tt = js_trim(line);
            if tt.starts_with('/') || !c.q.is_empty() { c.q.push(line.clone()) } else { c.loc.push(tt.to_string()) }
        }
    }
    if let Some(c) = cur.take() { finish_entry(c, n, circular, w, &mut t, &mut over_cap) }
    t
}

// ───────────────────────── sequence letters of a flat file ─────────────────────────

/// The result of reading the sequence section of a record.
pub struct SeqRead {
    pub seq: String,
    pub protein: bool,
    pub rna: bool,
    pub mixed_ut: bool,
    /// `None` when the JS gives `null` (no letters) or leaves it out (protein).
    pub style: Option<String>,
    pub runs: Option<Vec<(i64, i64)>>,
}

/// Reads the sequence section of a record: digits and white space are ignored; U is read as T (`meta.rna` says so); a gap or any
/// character that is not a nucleotide code becomes N so that no position shifts, and every such change is counted into a warning.
/// Case is kept as runs of lower-case letters. A protein record keeps its letters.
fn read_sequence(raw: &str, protein: bool, w: &mut Warner, drop_gaps: bool) -> SeqRead {
    if protein {
        let cleaned: String = raw.chars().filter(|c| !c.is_ascii_digit()).collect();
        return SeqRead { seq: dna::clean_protein(&cleaned), protein: true, rna: false, mixed_ut: false, style: None, runs: None };
    }
    let mut out: Vec<u8> = Vec::with_capacity(raw.len());
    let mut runs: Vec<(i64, i64)> = vec![];
    let (mut gaps, mut invalid, mut saw_t, mut saw_u, mut lower_n, mut upper_n) = (0usize, 0usize, false, false, 0usize, 0usize);
    let mut run_from: i64 = -1;
    for c in raw.encode_utf16() {
        if c <= 32 || (48..=57).contains(&c) { continue }
        let is_letter = (65..=90).contains(&c) || (97..=122).contains(&c);
        let lower = (97..=122).contains(&c);
        let mut ch: u8 = if c < 128 { c as u8 } else { 0 };
        if is_letter {
            ch = ch.to_ascii_uppercase();
            if ch == b'U' { saw_u = true; ch = b'T' } else if ch == b'T' { saw_t = true }
            if !b"ACGTRYSWKMBDHVN".contains(&ch) { invalid += 1; ch = b'N' }
            if lower { lower_n += 1 } else { upper_n += 1 }
        } else if drop_gaps && (c == b'-' as u16 || c == b'.' as u16) { gaps += 1; continue }
        else {
            if c == b'-' as u16 || c == b'.' as u16 { gaps += 1 } else { invalid += 1 }
            ch = b'N';
        }
        let pos = out.len() as i64;
        out.push(ch);
        if lower && is_letter { if run_from < 0 { run_from = pos } } else if run_from >= 0 { runs.push((run_from, pos)); run_from = -1 }
    }
    if run_from >= 0 { runs.push((run_from, out.len() as i64)) }
    let mut res = SeqRead { seq: String::from_utf8(out).unwrap_or_default(), protein: false, rna: saw_u && !saw_t, mixed_ut: saw_u && saw_t, style: None, runs: None };
    if gaps > 0 {
        w.warn("SEQ_GAP", format!("{gaps}{}", if drop_gaps { " gap character(s) were removed from the sequence." } else { " gap character(s) in the sequence were read as N so that positions do not move." }));
    }
    if invalid > 0 { w.warn("SEQ_INVALID", format!("{invalid} character(s) that are not nucleotide codes were read as N.")) }
    if res.mixed_ut { w.warn("SEQ_MIXED_UT", "The sequence has both T and U; every U was read as T.") }
    if lower_n == 0 && upper_n == 0 { res.style = None }
    else if upper_n == 0 && runs.is_empty() { res.style = Some("lower".into()) }
    else if runs.is_empty() { res.style = Some("upper".into()) }
    else if runs.len() > 100000 { res.style = Some("upper".into()); w.warn("QUAL_CAP", "More than 100000 lower-case runs; the letters were read as upper case.") }
    else { res.style = Some("mixed".into()); res.runs = Some(runs) }
    res
}
fn apply_sequence_meta(meta: &mut Meta, sq: &SeqRead) {
    if sq.rna { meta.rna = Some(true) }
    if let Some(s) = &sq.style { meta.case_style = Some(s.clone()) }
    if let Some(r) = &sq.runs { meta.case_runs = Some(r.clone()) }
}

/// The letters of a document as a file writes them: U for T when the record is RNA, and the case it had (flat files default to lower
/// case, FASTA to upper case, when the record carries no case of its own).
fn sequence_text(doc: &Doc, default_lower: bool) -> String {
    let meta = &doc.meta;
    let protein = doc.molecule == "protein";
    let mut s = doc.seq.clone();
    if meta.rna == Some(true) && !protein { s = s.replace('T', "U") }
    if meta.case_style.as_deref() == Some("mixed") && !protein {
        if let Some(runs) = &meta.case_runs {
            let up: Vec<char> = s.to_uppercase().chars().collect();
            let slen = s.chars().count() as i64;
            let mut out = String::new();
            let mut at: i64 = 0;
            for &(a, b) in runs {
                let (x, y) = (a.min(slen), b.min(slen));
                if y <= x || x < at { continue }
                out.extend(up[at as usize..x as usize].iter());
                out.push_str(&up[x as usize..y as usize].iter().collect::<String>().to_lowercase());
                at = y;
            }
            out.extend(up[(at as usize).min(up.len())..].iter());
            return out;
        }
    }
    match meta.case_style.as_deref() {
        Some("upper") => s.to_uppercase(),
        Some("lower") => s.to_lowercase(),
        _ => if default_lower { s.to_lowercase() } else { s.to_uppercase() },
    }
}

// ───────────────────────── header blocks (shared by GenBank and EMBL) ─────────────────────────

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
/// `String(s || 'Untitled').replace(/\s+/g, '_').slice(0, 255)`
fn clean_name(s: &str) -> String {
    let s = if s.is_empty() { "Untitled" } else { s };
    let mut out = String::new();
    let mut in_ws = false;
    for c in s.chars() {
        if is_js_ws(c) { if !in_ws { out.push('_') } in_ws = true } else { out.push(c); in_ws = false }
    }
    head16(&out, 255)
}
/// Wrapped header lines are joined with a space, except after a line cut at the full width that holds one unbroken word.
fn join_text<S: AsRef<str>>(parts: &[S], width: usize) -> String {
    let mut out = String::new();
    let mut prev = String::new();
    for raw in parts {
        let s = js_trim(raw.as_ref());
        if s.is_empty() { continue }
        if !out.is_empty() && !(u16len(&prev) >= width && !prev.contains(' ')) { out.push(' ') }
        out.push_str(s);
        prev = s.to_string();
    }
    out
}

/// `LOCUS <name> <length> bp|aa [<molecule type>] [linear|circular] [<division>] [<date>]`, read by tokens.
struct LocusLine { name: String, length: i64, unit: String, date: Option<String>, topology: Option<String>, molecule_type: Option<String>, division: Option<String> }

fn is_date_token(x: &str) -> bool {
    let p: Vec<&str> = x.split('-').collect();
    p.len() == 3 && (1..=2).contains(&p[0].len()) && all_digits(p[0]) && p[1].len() == 3 && p[1].bytes().all(|b| b.is_ascii_alphabetic()) && p[2].len() == 4 && all_digits(p[2])
}
fn parse_locus_line(line: &str, w: &mut Warner) -> Option<LocusLine> {
    let tok = split_ws(js_trim(line));
    if tok.len() < 4 || !all_digits(tok[2]) || !(tok[3].eq_ignore_ascii_case("bp") || tok[3].eq_ignore_ascii_case("aa")) { return None }
    let mut out = LocusLine { name: tok[1].to_string(), length: num_of(tok[2]), unit: tok[3].to_ascii_lowercase(), date: None, topology: None, molecule_type: None, division: None };
    if u16len(&out.name) > 255 {
        w.warn("QUAL_CAP", "A record name longer than 255 characters was cut.");
        out.name = head16(&out.name, 255);
    }
    let mut rest: Vec<&str> = tok[4..].to_vec();
    if let Some(di) = rest.iter().position(|x| is_date_token(x)) { out.date = Some(rest[di].to_string()); rest.remove(di); }
    let is_topo = |x: &str| x.eq_ignore_ascii_case("linear") || x.eq_ignore_ascii_case("circular");
    if let Some(ti) = rest.iter().position(|x| is_topo(x)) {
        out.topology = Some(rest[ti].to_ascii_lowercase());
        out.molecule_type = Some(rest[..ti].join(" "));
        rest = rest[ti + 1..].to_vec();
    } else if !rest.is_empty() && { let l = rest[0].to_ascii_uppercase(); l.contains("DNA") || l.contains("RNA") } {
        out.molecule_type = Some(rest[0].to_string());
        rest = rest[1..].to_vec();
    }
    if !rest.is_empty() && rest[0].len() == 3 && rest[0].bytes().all(|b| b.is_ascii_uppercase()) { out.division = Some(rest[0].to_string()) }
    if out.molecule_type.as_deref() == Some("") { out.molecule_type = None }
    Some(out)
}

struct HBlock { tag: String, head: String, rest: Vec<String> }

/// The header of a GenBank record (the lines between LOCUS and FEATURES) as blocks: a line starting in column 1 opens a block,
/// indented lines continue it.
fn genbank_blocks(lines: &[String], w: &mut Warner) -> Vec<HBlock> {
    let mut blocks: Vec<HBlock> = vec![];
    let mut size = 0usize;
    for l in lines {
        if js_trim(l).is_empty() { continue }
        if nonws(l.chars().next()) {
            let e = l.find(is_js_ws).unwrap_or(l.len());
            let head = trim_start_js(&l[e..]).to_string();
            blocks.push(HBlock { tag: l[..e].to_string(), head, rest: vec![] });
            size = u16len(l);
        } else if let Some(b) = blocks.last_mut() {
            let ll = u16len(l);
            size += ll;
            if size > CAP_BLOCK {
                if size - ll <= CAP_BLOCK { w.warn("QUAL_CAP", format!("A header block longer than {CAP_BLOCK} characters was cut.")) }
                continue;
            }
            b.rest.push(l.clone());
        }
    }
    blocks
}

fn ref_field(tag: &str) -> Option<&'static str> {
    Some(match tag { "AUTHORS" => "authors", "CONSRTM" => "consrtm", "TITLE" => "title", "JOURNAL" => "journal", "MEDLINE" => "medline", "PUBMED" => "pubmed", "REMARK" => "remark", _ => return None })
}
fn set_ref_field(r: &mut Reference, field: &str, v: String) {
    match field {
        "authors" => r.authors = Some(v), "consrtm" => r.consrtm = Some(v), "title" => r.title = Some(v), "journal" => r.journal = Some(v),
        "medline" => r.medline = Some(v), "pubmed" => r.pubmed = Some(v), _ => r.remark = Some(v),
    }
}
fn genbank_reference(b: &HBlock) -> Reference {
    let d = b.head.bytes().take_while(|x| x.is_ascii_digit()).count();
    let mut r = Reference::default();
    if d > 0 {
        r.n = Some(num_of(&b.head[..d]));
        r.range = Some(trim_start_js(&b.head[d..]).to_string());
    } else {
        r.n = None;
        r.range = Some(b.head.clone());
    }
    let mut cur: Option<String> = None;
    let mut text: Vec<String> = vec![];
    fn end(r: &mut Reference, cur: &mut Option<String>, text: &mut Vec<String>) {
        if let Some(c) = cur.take() {
            let j = join_text(text, 67);
            if let Some(f) = ref_field(&c) { set_ref_field(r, f, j) } else { r.other.get_or_insert_with(Vec::new).push((c, j)) }
        }
        text.clear();
    }
    for l in &b.rest {
        let k = lead(l, b' ');
        let tag_len = l[k..].bytes().take_while(|x| x.is_ascii_uppercase()).count();
        if (1..=3).contains(&k) && tag_len > 0 {
            end(&mut r, &mut cur, &mut text);
            cur = Some(l[k..k + tag_len].to_string());
            text = vec![trim_start_js(&l[k + tag_len..]).to_string()];
        } else { text.push(l.clone()) }
    }
    end(&mut r, &mut cur, &mut text);
    r
}
/// `x.replace(/^ {1,12}/, '')`
fn strip_indent12(x: &str) -> String { let k = lead(x, b' ').min(12); x[k..].to_string() }

fn apply_genbank_blocks(blocks: &[HBlock], meta: &mut Meta) {
    let mut extra: Vec<Block> = vec![];
    for b in blocks {
        let mut all: Vec<&str> = vec![b.head.as_str()];
        all.extend(b.rest.iter().map(|s| s.as_str()));
        match b.tag.as_str() {
            "DEFINITION" => meta.definition = Some(join_text(&all, 67)),
            "ACCESSION" => meta.accession = Some(join_text(&all, 67)),
            "VERSION" => meta.version = Some(join_text(&all, 67)),
            "KEYWORDS" => meta.keywords = Some(join_text(&all, 67)),
            "DBLINK" => meta.dblink = Some(all.iter().map(|x| js_trim(x)).filter(|x| !x.is_empty()).map(str::to_string).collect()),
            "COMMENT" => {
                let mut v = vec![b.head.clone()];
                v.extend(b.rest.iter().map(|x| strip_indent12(x)));
                meta.comment = Some(js_trim(&v.join("\n")).to_string());
            }
            "SOURCE" => {
                let mut org = Organism { source: Some(js_trim(&b.head).to_string()), ..Organism::default() };
                let i = b.rest.iter().position(|x| { let k = lead(x, b' '); (1..=3).contains(&k) && starts_word(&x[k..], "ORGANISM") });
                if let Some(i) = i {
                    let x = &b.rest[i];
                    let k = lead(x, b' ');
                    org.name = Some(js_trim(trim_start_js(&x[k + 8..])).to_string());
                    org.lineage = Some(join_text(&b.rest[i + 1..], 67));
                }
                meta.organism = Some(org);
            }
            "REFERENCE" => meta.references.get_or_insert_with(Vec::new).push(genbank_reference(b)),
            _ => {
                let mut lines = vec![b.head.clone()];
                lines.extend(b.rest.iter().map(|x| strip_indent12(x)));
                extra.push(Block { tag: b.tag.clone(), lines });
            }
        }
    }
    if !extra.is_empty() { meta.extra_blocks = Some(Extra { format: "genbank".into(), blocks: extra, dropped_features: None }) }
}

/// Puts what the feature table gave into the record's meta: the sources (the first is also `meta.source`), and the features that
/// have no part on this record.
fn apply_table(meta: &mut Meta, table: &mut Table) {
    if !table.sources.is_empty() { meta.sources = Some(table.sources.clone()); meta.source = Some(table.sources[0].clone()) }
    if !table.unplaced.is_empty() { meta.unplaced = Some(std::mem::take(&mut table.unplaced)) }
}

/// Splits text at the lines that are only `//` (and spaces or tabs), as `text.split(/^\/\/[ \t]*$/m)` does.
fn split_records(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let mut pos = 0;
    while pos <= text.len() {
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i);
        let line = &text[pos..end];
        if line.starts_with("//") && line[2..].bytes().all(|b| b == b' ' || b == b'\t') {
            out.push(&text[start..pos]);
            start = end;
        }
        if end >= text.len() { break }
        pos = end + 1;
    }
    out.push(&text[start..]);
    out
}
fn split_lines(block: &str) -> Vec<String> { block.split('\n').map(cap_line).collect() }

fn is_locus(l: &str) -> bool { l.starts_with("LOCUS") && l[5..].chars().next().is_some_and(is_js_ws) }

pub fn parse_genbank(text: &str) -> Vec<Doc> {
    let mut docs = vec![];
    for block in split_records(&norm_newlines(strip_bom(text))) {
        let lines = split_lines(block);
        let Some(i_locus) = lines.iter().position(|l| is_locus(l)) else { continue };
        let mut w = Warner::default();
        let Some(locus) = parse_locus_line(&lines[i_locus], &mut w) else { continue };
        let i_feat: i64 = lines.iter().position(|l| starts_word(l, "FEATURES")).map_or(-1, |i| i as i64);
        let i_orig: i64 = lines.iter().position(|l| starts_word(l, "ORIGIN")).map_or(-1, |i| i as i64);
        let i_end_c: i64 = lines.iter().enumerate().position(|(i, l)| i as i64 > i_feat && (starts_word(l, "CONTIG") || starts_word(l, "BASE COUNT"))).map_or(-1, |i| i as i64);
        let i_end = [i_orig, i_end_c].into_iter().filter(|&i| i >= 0).min();
        let nl = lines.len() as i64;
        let slice = |a: i64, b: i64| -> Vec<String> { if a >= b || a >= nl { vec![] } else { lines[a as usize..b.min(nl) as usize].to_vec() } };
        let feature_lines = if i_feat < 0 { vec![] } else { slice(i_feat + 1, i_end.unwrap_or(nl)) };
        let i_head_end = [i_feat, i_orig].into_iter().filter(|&i| i >= 0).min();
        let protein = locus.unit == "aa";
        let raw_seq = if i_orig < 0 { String::new() } else { slice(i_orig + 1, nl).join("\n") };
        let sq = read_sequence(&raw_seq, protein, &mut w, false);
        let seq = sq.seq.clone();
        let mut meta = Meta::default();
        let header_lines = slice(i_locus as i64 + 1, i_head_end.unwrap_or(nl));
        let mut blocks = genbank_blocks(&header_lines, &mut w);
        // a CONTIG block sits after the features in a file; it is kept with the others
        if i_feat >= 0 {
            let i_c = lines.iter().enumerate().position(|(i, l)| i as i64 > i_feat && starts_word(l, "CONTIG")).map_or(-1, |i| i as i64);
            if i_c >= 0 {
                let upto = if i_orig >= 0 && i_orig > i_c { i_orig } else { nl };
                let sel: Vec<String> = slice(i_c, upto).into_iter().filter(|l| !starts_word(l, "BASE COUNT")).collect();
                blocks.extend(genbank_blocks(&sel, &mut w));
            }
        }
        apply_genbank_blocks(&blocks, &mut meta);
        let mut lc = Locus { name: locus.name.clone(), ..Locus::default() };
        if let Some(v) = locus.molecule_type.clone().filter(|s| !s.is_empty()) { lc.molecule_type = Some(v) }
        if let Some(v) = locus.topology.clone().filter(|s| !s.is_empty()) { lc.topology = Some(v) }
        if let Some(v) = locus.division.clone().filter(|s| !s.is_empty()) { lc.division = Some(v) }
        if let Some(v) = locus.date.clone().filter(|s| !s.is_empty()) { lc.date = Some(v) }
        meta.locus = Some(lc);
        let circular = !protein && locus.topology.as_deref() == Some("circular");
        let mut table = parse_feature_table(&feature_lines, Some(seq.chars().count() as i64), circular, &mut w);
        apply_table(&mut meta, &mut table);
        apply_sequence_meta(&mut meta, &sq);
        pull_history(&mut meta);
        meta.declared_length = Some(locus.length);
        let slen = seq.len() as i64;
        if !protein && locus.length != slen { w.warn("SEQ_LENGTH_MISMATCH", format!("The header says {} bases but {} were read.", locus.length, slen)) }
        let (kept, dropped) = if protein { (table.features, vec![]) } else { drop_unpaired_primers(table.features, &seq, &mut w) };
        if !dropped.is_empty() {
            let mut e = meta.extra_blocks.take().unwrap_or(Extra { format: "genbank".into(), blocks: vec![], dropped_features: None });
            e.dropped_features = Some(dropped);
            meta.extra_blocks = Some(e);
        }
        attach_warnings(&mut meta, w);
        docs.push(make_doc(DocParts { name: Some(locus.name), molecule: Some(if protein { "protein" } else { "DNA" }.into()), seq: Some(seq), circular, features: kept, primers: vec![], meta }));
    }
    docs
}

// ───────────────────────── wrapping and flat-file writing ─────────────────────────

/// Hard cut every `width` characters (location text and anything that has no spaces to break at).
fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let u = u16s(text);
    let out: Vec<String> = u.chunks(width).map(s16).collect();
    if out.is_empty() { vec![String::new()] } else { out }
}

/// Wraps text for a column of `width` characters. A break goes at a space that has a non-space before it (the space is dropped, and
/// the reader puts exactly one back), never so that the next line starts with "/", and always so that the line is at most width - 1
/// long, so that a line of `width` characters can only be a cut one. Text with no such space is cut at exactly `width`.
/// `no_break` text (translations and the like) is always cut.
fn wrap_value(text: &str, width: usize, no_break: bool) -> Vec<String> {
    let mut out = vec![];
    let mut rest = u16s(text);
    while rest.len() > width {
        let mut cut: Option<usize> = None;
        // a continuation starting with "/" is avoided where another space allows; otherwise it is taken, since a cut line must hold no space
        if !no_break {
            for strict in [true, false] {
                for i in (1..width).rev() {
                    if rest[i] == 32 && rest[i - 1] != 32 && (!strict || rest.get(i + 1) != Some(&(b'/' as u16))) { cut = Some(i); break }
                }
                if cut.is_some() { break }
            }
        }
        match cut {
            None => { out.push(s16(&rest[..width])); rest = rest[width..].to_vec() }
            Some(c) => { out.push(s16(&rest[..c])); rest = rest[c + 1..].to_vec() }
        }
    }
    out.push(s16(&rest));
    out
}
fn wrap_qualifier(text: &str, key: &str, width: usize) -> Vec<String> { wrap_value(text, width, GLUE_KEYS.contains(&key)) }

struct QItem { k: String, v: String, bare: bool, empty_quoted: bool }

/// One qualifier as text. Keys the feature table defines as literal are written without quotes when the value allows it, and so is any
/// value that was read without quotes; everything else is quoted, with `"` doubled.
fn qualifier_text(key: &str, v: &str, bare: bool, empty_quoted: bool) -> String {
    if v.is_empty() { return if empty_quoted { format!("/{key}=\"\"") } else { format!("/{key}") } }
    let simple = u16len(v) <= 50 && !v.chars().any(|c| is_js_ws(c) || c == '"');
    if (LITERAL_KEYS.contains(&key) || bare) && simple { return format!("/{key}={v}") }
    format!("/{key}=\"{}\"", v.replace('"', "\"\""))
}

/// A feature's qualifiers in the order they were read (`q_order`), then any added since in object order.
fn ordered_qualifiers(q: &Quals, q_order: Option<&QOrder>) -> Vec<QItem> {
    let mut out = vec![];
    let mut used: std::collections::HashSet<(String, usize)> = Default::default();
    for (k, i, flags) in q_order.map(|o| o.as_slice()).unwrap_or(&[]) {
        let Some(v) = q.get(k).and_then(|x| x.get(*i)) else { continue };
        used.insert((k.clone(), *i));
        out.push(QItem { k: k.clone(), v: v.clone(), bare: flags & 1 != 0, empty_quoted: flags & 2 != 0 });
    }
    for (k, vs) in q.iter() {
        for (i, v) in vs.iter().enumerate() {
            if !used.contains(&(k.to_string(), i)) { out.push(QItem { k: k.to_string(), v: v.clone(), bare: false, empty_quoted: false }) }
        }
    }
    out
}

/// The text lines (without the left margin) of qualifiers. A newline in a value becomes one space and a name that is not a valid
/// qualifier name is not written; both are reported.
fn qualifier_lines(list: &[QItem], o: &mut WriteOpts) -> Vec<String> {
    let mut lines = vec![];
    for it in list {
        if !is_qual_key(&it.k) {
            o.warn("QUAL_KEY", format!("The qualifier name \"{}\" is not allowed in a feature table and was not written.", head16(&it.k, 30)));
            continue;
        }
        let mut val = it.v.clone();
        if val.contains(['\r', '\n']) {
            val = collapse_newlines(&val);
            o.warn("QUAL_NEWLINE", format!("A line break in the value of /{} was written as a space.", it.k));
        }
        lines.extend(wrap_qualifier(&qualifier_text(&it.k, &val, it.bare, it.empty_quoted), &it.k, 58));
    }
    lines
}

struct Entry { key: String, location: String, quals: Vec<QItem> }

/// Everything a flat file writes for one feature: its key, location text and qualifier list. Nothing is invented for a feature that was
/// read from a file; one made in the program gets /label from its name so the name survives.
fn feature_entry(f: &Feature, doc: &Doc, o: &mut WriteOpts) -> Entry {
    let mut q = Quals::new();
    for (k, v) in f.qualifiers.iter() { q.set(k, v.clone()) }
    with_colour(&mut q, f);
    if (f.q_order.is_none() || f.name_set_by_user == Some(true)) && !q.contains("label") && !q.contains("gene") && !q.contains("product") && !f.name.is_empty() && f.name != f.r#type {
        q.set("label", vec![f.name.clone()]);
    }
    if f.strand == 0 { q.set("clonebio_direction", vec!["none".into()]) }
    if feature_key(f) != f.r#type { q.set("clonebio_type", vec![f.r#type.clone()]) }
    let n = u16len(&doc.seq) as i64;
    let location = {
        let mut ws: Vec<loc::Warn> = vec![];
        let want = o.warnings.is_some();
        let t = loc::format_insdc(&f.locations, f.loc_op.as_deref(), f.remote.as_deref(), n, doc.circular, if want { Some(&mut ws) } else { None });
        for w in ws { o.warn(&w.code, w.message) }
        t
    };
    Entry { key: feature_key(f), location, quals: ordered_qualifiers(&q, f.q_order.as_ref()) }
}

fn plain_entry(key: String, location: String, q: &Quals, q_order: Option<&QOrder>) -> Entry {
    let mut c = Quals::new();
    for (k, v) in q.iter() { c.set(k, v.clone()) }
    Entry { key, location, quals: ordered_qualifiers(&c, q_order) }
}

/// The feature table of a document as entries: the source, then the features, then those that could not be placed.
fn feature_entries(doc: &Doc, o: &mut WriteOpts) -> Vec<Entry> {
    let n = u16len(&doc.seq);
    let meta = &doc.meta;
    let mut entries = vec![];
    if let Some(src_out) = source_with_history(meta) {
        let loc_of = |s: Option<&Source>| -> String {
            match s.and_then(|s| s.location.as_ref()).filter(|l| !l.is_empty()) {
                Some(l) if s.and_then(|s| s.whole) != Some(true) => l.clone(),
                _ => format!("1..{n}"),
            }
        };
        entries.push(Entry { key: "source".into(), location: loc_of(meta.source.as_ref()), quals: ordered_qualifiers(&src_out.qualifiers, src_out.q_order.as_ref()) });
        for s in meta.sources.as_deref().unwrap_or(&[]).iter().skip(1) {
            entries.push(plain_entry("source".into(), loc_of(Some(s)), &s.qualifiers, s.q_order.as_ref()));
        }
    }
    for f in &doc.features { entries.push(feature_entry(f, doc, o)) }
    if let Some(e) = &meta.extra_blocks { for g in e.dropped_features.as_deref().unwrap_or(&[]) { entries.push(feature_entry(g, doc, o)) } }
    for u in meta.unplaced.as_deref().unwrap_or(&[]) {
        entries.push(plain_entry(u.r#type.clone(), u.location.clone(), &u.qualifiers, u.q_order.as_ref()));
    }
    entries
}

/// Entries as feature-table lines: `lead` + key padded to 16 + location, continuation lines `cont` + text.
fn entry_lines(entries: &[Entry], lead: &str, cont: &str, o: &mut WriteOpts) -> Vec<String> {
    let mut out = vec![];
    for e in entries {
        let loc_lines = wrap_text(&e.location, 58);
        out.push(format!("{lead}{}{}", pad_end(&e.key, 16), loc_lines[0]));
        for l in &loc_lines[1..] { out.push(format!("{cont}{l}")) }
        for l in qualifier_lines(&e.quals, o) { out.push(format!("{cont}{l}")) }
    }
    out
}

/// A header block: TAG padded to 12 columns, the text wrapped to the rest of the line, continuation lines indented 12.
fn header_block(tag: &str, text: &str, out: &mut Vec<String>, indent: usize) {
    let lines = wrap_value(&collapse_newlines(text), 79 - indent, false);
    out.push(format!("{}{}", pad_end(tag, indent), lines[0]));
    for l in &lines[1..] { out.push(format!("{}{l}", " ".repeat(indent))) }
}
/// `/^(\d+)\s*-\s*(\d+)$/` on the trimmed text.
fn split_range(t: &str, sep: &str) -> Option<(String, String)> {
    let _ = sep;
    let d1 = t.bytes().take_while(|b| b.is_ascii_digit()).count();
    if d1 == 0 { return None }
    let r = trim_start_js(&t[d1..]);
    let r = r.strip_prefix('-')?;
    let r = trim_start_js(r);
    if all_digits(r) { Some((t[..d1].to_string(), r.to_string())) } else { None }
}
fn range_to_genbank(r: &str) -> String {
    match split_range(js_trim(r), "-") { Some((a, b)) => format!("(bases {a} to {b})"), None => r.to_string() }
}
fn range_to_embl(r: &str) -> String {
    let t = js_trim(r);
    if let Some(x) = t.strip_prefix("(bases ").and_then(|x| x.strip_suffix(')')) {
        if let Some((a, b)) = x.split_once(" to ") {
            if all_digits(a) && all_digits(b) { return format!("{a}-{b}") }
        }
    }
    r.to_string()
}
fn truthy(s: &Option<String>) -> Option<&str> { s.as_deref().filter(|x| !x.is_empty()) }
/// 60 bases a line in groups of ten: JS `.match(/.{1,10}/g) || []`.
fn groups10(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    c.chunks(10).map(|x| x.iter().collect()).collect()
}
fn chunk_str(s: &str, from: usize, to: usize) -> String { s.chars().skip(from).take(to - from).collect() }

/// A format that holds no annotations says so when the record has some.
fn warn_lossy(doc: &Doc, o: &mut WriteOpts, what: &str) {
    if o.warnings.is_none() { return }
    let meta = &doc.meta;
    if !doc.features.is_empty() || meta.references.as_ref().is_some_and(|r| !r.is_empty()) || truthy(&meta.comment).is_some() {
        o.warn("FMT_UNSUPPORTED_BY_TARGET", format!("{what} holds only the sequence; the features, references and comments were not written."));
    }
}

/// GenBank (and, with `opts.ddbj`, DDBJ) flat file text for a document.
pub fn write_genbank(doc: &Doc, opts: &mut WriteOpts) -> String {
    let n = u16len(&doc.seq);
    let is_prot = doc.molecule == "protein";
    let meta = &doc.meta;
    let default_lc = Locus::default();
    let lc = meta.locus.as_ref().unwrap_or(&default_lc);
    let name = clean_name(&doc.name);
    let (y, mo, d) = opts.date.unwrap_or((1970, 1, 1));
    let today = format!("{:02}-{}-{}", d, MONTHS[(mo as usize).clamp(1, 12) - 1], y);
    let mol = truthy(&lc.molecule_type).map(str::to_string).unwrap_or_else(|| if meta.rna == Some(true) { "RNA".into() } else { "DNA".into() });
    let mut out: Vec<String> = vec![];
    let tail = if is_prot { " aa            ".to_string() } else { format!(" bp    {}{}", pad_end(&mol, 8), if doc.circular { "circular" } else { "linear  " }) };
    out.push(format!("LOCUS       {} {}{} {} {}", pad_end(&name, 16), pad_start(&n.to_string(), 11), tail, truthy(&lc.division).unwrap_or("SYN"), truthy(&lc.date).map(str::to_string).unwrap_or(today)));
    header_block("DEFINITION", truthy(&meta.definition).unwrap_or("."), &mut out, 12);
    header_block("ACCESSION", truthy(&meta.accession).unwrap_or("."), &mut out, 12);
    if let Some(v) = truthy(&meta.version) { header_block("VERSION", v, &mut out, 12) }
    if let Some(db) = meta.dblink.as_ref().filter(|d| !d.is_empty()) {
        out.push(format!("DBLINK      {}", db[0]));
        for l in &db[1..] { out.push(format!("{}{l}", " ".repeat(12))) }
    }
    if truthy(&meta.keywords).is_some() || opts.ddbj { header_block("KEYWORDS", truthy(&meta.keywords).unwrap_or("."), &mut out, 12) }
    if let Some(org) = &meta.organism {
        header_block("SOURCE", truthy(&org.source).or(truthy(&org.name)).unwrap_or("."), &mut out, 12);
        if let Some(nm) = truthy(&org.name) {
            header_block("  ORGANISM", nm, &mut out, 12);
            if let Some(lin) = truthy(&org.lineage) { for l in wrap_value(lin, 67, false) { out.push(format!("{}{l}", " ".repeat(12))) } }
        }
    }
    for r in meta.references.as_deref().unwrap_or(&[]) {
        out.push(format!("REFERENCE   {}{}", r.n.map_or(String::new(), |n| n.to_string()), match truthy(&r.range) { Some(x) => format!("  {}", range_to_genbank(x)), None => String::new() }));
        let fields: [(&str, &Option<String>); 7] = [("AUTHORS", &r.authors), ("CONSRTM", &r.consrtm), ("TITLE", &r.title), ("JOURNAL", &r.journal), ("MEDLINE", &r.medline), ("PUBMED", &r.pubmed), ("REMARK", &r.remark)];
        for (tag, v) in fields { if let Some(v) = truthy(v) { header_block(&format!("  {tag}"), v, &mut out, 12) } }
        for (tag, v) in r.other.as_deref().unwrap_or(&[]) { header_block(&format!("  {tag}"), v, &mut out, 12) }
    }
    if let Some(c) = truthy(&meta.comment) {
        out.push(format!("COMMENT     {}", c.replace('\r', "").split('\n').collect::<Vec<_>>().join("\n            ")));
    }
    if let Some(e) = meta.extra_blocks.as_ref().filter(|e| !e.blocks.is_empty()) {
        if e.format == "genbank" {
            for b in &e.blocks {
                out.push(format!("{}{}", pad_end(&b.tag, 12), b.lines.first().map(|s| s.as_str()).unwrap_or("")));
                for l in b.lines.iter().skip(1) { out.push(format!("{}{l}", " ".repeat(12))) }
            }
        } else { opts.warn("HDR_DROPPED", format!("{} header block(s) of another format were not written.", e.blocks.len())) }
    }
    out.push("FEATURES             Location/Qualifiers".into());
    let entries = feature_entries(doc, opts);
    out.extend(entry_lines(&entries, "     ", &" ".repeat(21), opts));
    out.push("ORIGIN".into());
    let letters = sequence_text(doc, true);
    let mut i = 0;
    while i < n {
        out.push(format!("{} {}", pad_start(&(i + 1).to_string(), 9), groups10(&chunk_str(&letters, i, i + 60)).join(" ")));
        i += 60;
    }
    out.push("//".into());
    out.join("\n") + "\n"
}

/// DDBJ publishes its records in the same INSDC flat-file layout as GenBank, so a DDBJ file is the GenBank layout with the header
/// fields DDBJ always fills in (here KEYWORDS).
pub fn write_ddbj(doc: &Doc, opts: &mut WriteOpts) -> String {
    let was = opts.ddbj;
    opts.ddbj = true;
    let r = write_genbank(doc, opts);
    opts.ddbj = was;
    r
}

// ───────────────────────── FASTA ─────────────────────────

/// A guess at what a string of letters is: `(molecule, low_confidence)`.
///
/// A RefSeq-style accession prefix in the header decides first. Any letter that only a protein uses (E F I J L O P Q Z) means
/// protein. All letters in ACGTUN and 12 or more of them is DNA. A string that is mostly nucleotide letters but is short, holds X or
/// an ambiguity code, is called DNA with low confidence so the program can ask.
pub fn guess_molecule(letters: &str, header: &str) -> (&'static str, bool) {
    let first = header.split(is_js_ws).next().unwrap_or("");
    if ["NP_", "XP_", "YP_", "WP_"].iter().any(|p| first.starts_with(p)) { return ("protein", false) }
    if ["NC_", "NM_", "NR_", "XM_", "XR_", "NG_"].iter().any(|p| first.starts_with(p)) { return ("DNA", false) }
    if letters.is_empty() { return ("DNA", false) }
    if letters.chars().any(|c| "EFIJLOPQZ*".contains(c)) { return ("protein", false) }
    let plain = letters.chars().filter(|c| "ACGTUN".contains(*c)).count();
    let frac = plain as f64 / letters.chars().count() as f64;
    if frac < 0.7 { return ("protein", false) }
    if frac == 1.0 && letters.chars().count() >= 12 { return ("DNA", false) }
    ("DNA", true)
}
const GUESS_WARNING: &str = "The sequence is short or has unusual letters, so it is not certain that it is DNA. Check whether it is DNA or protein.";

struct PlainRead { molecule: &'static str, seq: String, sq: Option<SeqRead>, guess: bool }
/// One record's sequence text to its sequence and molecule. `force` ('DNA' or 'protein') is the person's answer for a sequence too
/// short to tell: it replaces the guess and no note is raised.
fn read_plain_sequence(body: &str, header: &str, w: &mut Warner, force: Option<&str>) -> PlainRead {
    let letters: String = body.chars().filter(|c| c.is_ascii_alphabetic() || *c == '*').collect::<String>().to_ascii_uppercase();
    let (mol, low) = match force { Some("protein") => ("protein", false), Some("DNA") => ("DNA", false), _ => guess_molecule(&letters, header) };
    if mol == "protein" { return PlainRead { molecule: "protein", seq: letters, sq: None, guess: false } }
    let sq = read_sequence(body, false, w, true);
    if low { w.warn("GUESS_MOLECULE", GUESS_WARNING) }
    PlainRead { molecule: "DNA", seq: sq.seq.clone(), sq: Some(sq), guess: low }
}
/// `/\bcircular\b/i`
fn has_circular_word(h: &str) -> bool {
    let l = h.to_ascii_lowercase();
    let b = l.as_bytes();
    let mut from = 0;
    while let Some(i) = l[from..].find("circular") {
        let s = from + i;
        let e = s + 8;
        let before = s == 0 || !is_word(b[s - 1] as char) || b[s - 1] >= 128;
        let after = e >= b.len() || !is_word(b[e] as char) || b[e] >= 128;
        if before && after { return true }
        from = s + 1;
    }
    false
}

/// Reads every record of a FASTA file. `force` is the person's answer ('DNA' or 'protein') for a sequence too short to tell.
pub fn parse_fasta(text: &str, force: Option<&str>) -> Vec<Doc> {
    let mut docs = vec![];
    let t = norm_newlines(strip_bom(text));
    // split(/^>/m): a '>' at the start of the text or of a line ends the piece before it
    let mut pieces: Vec<&str> = vec![];
    let mut start = 0;
    for (i, _) in t.match_indices('>') {
        if i == 0 || t.as_bytes()[i - 1] == b'\n' {
            pieces.push(&t[start..i]);
            start = i + 1;
        }
    }
    pieces.push(&t[start..]);
    for block in pieces.into_iter().skip(1) {
        let nl = block.find('\n');
        let header = js_trim(match nl { None => block, Some(i) => &block[..i] }).to_string();
        // lines starting with ; inside a record are comments
        let body = match nl { None => String::new(), Some(i) => block[i + 1..].split('\n').filter(|l| !l.starts_with(';')).collect::<Vec<_>>().join("\n") };
        let mut w = Warner::default();
        let r = read_plain_sequence(&body, &header, &mut w, force);
        let mut meta = Meta { definition: Some(header.clone()), ..Meta::default() };
        if let Some(sq) = &r.sq { apply_sequence_meta(&mut meta, sq) }
        if r.guess { meta.guess = Some("low".into()) }
        attach_warnings(&mut meta, w);
        let circular = has_circular_word(&header);
        let name = header.split(is_js_ws).next().unwrap_or("").to_string();
        docs.push(make_doc(DocParts { name: Some(name), molecule: Some(r.molecule.into()), seq: Some(r.seq), circular: r.molecule == "DNA" && circular, features: vec![], primers: vec![], meta }));
    }
    docs
}

pub fn write_fasta(doc: &Doc, opts: &mut WriteOpts) -> String {
    warn_lossy(doc, opts, "FASTA");
    let name = {
        let n = if doc.name.is_empty() { "Untitled" } else { &doc.name };
        let mut out = String::new();
        let mut in_ws = false;
        for c in n.chars() { if is_js_ws(c) { if !in_ws { out.push('_') } in_ws = true } else { out.push(c); in_ws = false } }
        out
    };
    let def = match truthy(&doc.meta.definition) { Some(d) if d != "." => collapse_newlines(d), _ => String::new() };
    let mut header = if !def.is_empty() { if def == name || def.starts_with(&format!("{name} ")) { def } else { format!("{name} {def}") } } else { name };
    if doc.circular && !has_circular_word(&header) { header.push_str(" circular") }
    let mut lines = vec![format!(">{header}")];
    let letters: Vec<char> = sequence_text(doc, false).chars().collect();
    for c in letters.chunks(70) { lines.push(c.iter().collect()) }
    lines.join("\n") + "\n"
}

// ───────────────────────── EMBL ─────────────────────────

fn embl_lines(tag: &str, text: &str, out: &mut Vec<String>, width: usize) {
    for l in wrap_value(&collapse_newlines(text), width, false) { out.push(format!("{tag}   {l}")) }
}
/// `s.replace(/;?$/, ';')`: a final `;` is kept, otherwise one is added.
fn end_semicolon(s: &str) -> String { if s.ends_with(';') { s.to_string() } else { format!("{s};") } }

pub fn write_embl(doc: &Doc, opts: &mut WriteOpts) -> Result<String, String> {
    if doc.molecule == "protein" { return Err("EMBL files hold nucleotide sequences. Save a protein as GenBank, FASTA or plain text.".into()) }
    let n = u16len(&doc.seq);
    let meta = &doc.meta;
    let default_lc = Locus::default();
    let lc = meta.locus.as_ref().unwrap_or(&default_lc);
    let from_embl = meta.extra_blocks.as_ref().is_some_and(|e| e.format == "embl");
    let name = clean_name(&doc.name);
    let mol = match (from_embl, truthy(&lc.molecule_type)) { (true, Some(m)) => m.to_string(), _ => if meta.rna == Some(true) { "genomic RNA".into() } else { "genomic DNA".into() } };
    let sv = match (from_embl, truthy(&lc.sv)) {
        (true, Some(s)) => s.to_string(),
        _ => {
            let v = truthy(&meta.version).unwrap_or("");
            let b = v.as_bytes();
            let mut found = None;
            for i in 0..b.len() { if b[i] == b'.' && b.get(i + 1).is_some_and(|c| c.is_ascii_digit()) { found = Some(i); break } }
            match found {
                Some(i) => v[i + 1..].bytes().take_while(|c| c.is_ascii_digit()).map(|c| c as char).collect(),
                None => "1".into(),
            }
        }
    };
    let mut out: Vec<String> = vec![];
    out.push(format!("ID   {name}; SV {sv}; {}; {mol}; {}; {}; {n} BP.", if doc.circular { "circular" } else { "linear" },
        if from_embl { truthy(&lc.data_class).unwrap_or("STD") } else { "STD" }, truthy(&lc.division).unwrap_or("SYN")));
    out.push("XX".into());
    out.push(format!("AC   {}", match truthy(&meta.accession) { Some(a) if a != "." => end_semicolon_ac(a), _ => "unknown;".into() }));
    out.push("XX".into());
    if from_embl {
        for b in &meta.extra_blocks.as_ref().unwrap().blocks {
            if b.tag == "DT" { for l in &b.lines { out.push(format!("DT   {l}")) } out.push("XX".into()) }
        }
    }
    embl_lines("DE", truthy(&meta.definition).unwrap_or("."), &mut out, 75);
    out.push("XX".into());
    if let Some(k) = truthy(&meta.keywords) { embl_lines("KW", k, &mut out, 75); out.push("XX".into()) }
    if let Some(org) = &meta.organism {
        if let Some(nm) = truthy(&org.name) {
            embl_lines("OS", nm, &mut out, 75);
            if let Some(l) = truthy(&org.lineage) { embl_lines("OC", l, &mut out, 75) }
            out.push("XX".into());
        }
    }
    for r in meta.references.as_deref().unwrap_or(&[]) {
        out.push(format!("RN   [{}]", r.n.unwrap_or(1)));
        if let Some(x) = truthy(&r.remark) { embl_lines("RC", x, &mut out, 75) }
        if let Some(x) = truthy(&r.range) { out.push(format!("RP   {}", range_to_embl(x))) }
        if let Some(x) = truthy(&r.pubmed) { out.push(format!("RX   PUBMED; {x}.")) }
        if let Some(x) = truthy(&r.consrtm) { embl_lines("RG", x, &mut out, 75) }
        if let Some(x) = truthy(&r.authors) { embl_lines("RA", &end_semicolon(x), &mut out, 75) }
        if let Some(x) = truthy(&r.title) { embl_lines("RT", &format!("\"{x}\";"), &mut out, 75) }
        if let Some(x) = truthy(&r.journal) { embl_lines("RL", x, &mut out, 75) }
        for (tag, v) in r.other.as_deref().unwrap_or(&[]) { embl_lines("RL", &format!("{tag}: {v}"), &mut out, 75) }
        out.push("XX".into());
    }
    for x in meta.dblink.as_deref().unwrap_or(&[]) {
        // /^([^:]+):\s*(.*)$/
        let text = match x.find(':') {
            Some(i) if i > 0 => format!("{}; {}.", &x[..i], trim_start_js(&x[i + 1..])),
            _ => x.clone(),
        };
        embl_lines("DR", &text, &mut out, 75);
    }
    if meta.dblink.as_ref().is_some_and(|d| !d.is_empty()) { out.push("XX".into()) }
    if let Some(c) = truthy(&meta.comment) {
        for l in c.replace('\r', "").split('\n') { out.push(format!("CC   {l}")) }
        out.push("XX".into());
    }
    if let Some(e) = meta.extra_blocks.as_ref().filter(|e| !e.blocks.is_empty()) {
        if from_embl {
            for b in &e.blocks {
                if b.tag != "DT" {
                    for l in &b.lines { out.push(format!("{}   {l}", head16(&b.tag, 2))) }
                    out.push("XX".into());
                }
            }
        } else { opts.warn("HDR_DROPPED", format!("{} header block(s) of another format were not written.", e.blocks.len())) }
    }
    out.push("FH   Key             Location/Qualifiers".into());
    out.push("FH".into());
    let entries = feature_entries(doc, opts);
    out.extend(entry_lines(&entries, "FT   ", &format!("FT{}", " ".repeat(19)), opts));
    out.push("XX".into());
    let letters = sequence_text(doc, true);
    let lower = letters.to_lowercase();
    let count = |ch: char| lower.chars().filter(|c| *c == ch).count();
    let (a, c, g, t) = (count('a'), count('c'), count('g'), count('t') + count('u'));
    out.push(format!("SQ   Sequence {n} BP; {a} A; {c} C; {g} G; {t} T; {} other;", n as i64 - (a + c + g + t) as i64));
    let mut i = 0;
    while i < n {
        let body = format!("     {}", groups10(&chunk_str(&letters, i, i + 60)).iter().map(|x| pad_end(x, 10)).collect::<Vec<_>>().join(" "));
        out.push(format!("{}{}", pad_end(&body, 71), pad_start(&n.min(i + 60).to_string(), 9)));
        i += 60;
    }
    out.push("//".into());
    Ok(out.join("\n") + "\n")
}
/// `s.replace(/;?\s*$/, ';')`
fn end_semicolon_ac(s: &str) -> String { end_semicolon(trim_end_js(s)) }

/// ID line, new form (`name; SV 1; circular; genomic DNA; STD; SYN; 400 BP.`) and old form (`name  standard; circular DNA; SYN; 40 BP.`).
struct EmblId { name: String, sv: Option<String>, topology: Option<String>, molecule_type: Option<String>, data_class: Option<String>, division: Option<String>, length: Option<i64>, protein: bool }

fn find_ci(h: &str, needle: &str) -> Option<usize> { h.to_ascii_lowercase().find(needle) }
fn parse_embl_id(rest: &str) -> EmblId {
    let f: Vec<String> = rest.split(';').map(|x| js_trim(x).to_string()).collect();
    let f0 = f.first().map(String::as_str).unwrap_or("");
    let f1 = f.get(1).map(String::as_str).unwrap_or("");
    let f2 = f.get(2).map(String::as_str).unwrap_or("");
    let mut out = EmblId { name: head16(f0.split(is_js_ws).next().unwrap_or(""), 255), sv: None, topology: None, molecule_type: None, data_class: None, division: None, length: None, protein: false };
    let sv_form = f1.len() >= 2 && f1[..2].eq_ignore_ascii_case("SV") && { let r = &f1[2..]; let t = trim_start_js(r); t.len() < r.len() && nonws(t.chars().next()) };
    if sv_form {
        out.sv = Some(trim_start_js(&f1[2..]).to_string());
        if f2.eq_ignore_ascii_case("linear") || f2.eq_ignore_ascii_case("circular") { out.topology = Some(f2.to_ascii_lowercase()) }
        if let Some(x) = f.get(3).filter(|x| !x.is_empty()) { out.molecule_type = Some(x.clone()) }
        if let Some(x) = f.get(4).filter(|x| !x.is_empty()) { out.data_class = Some(x.clone()) }
        if let Some(x) = f.get(5).filter(|x| !x.is_empty()) { out.division = Some(x.clone()) }
    } else {
        let (pc, pl) = (find_ci(f1, "circular"), find_ci(f1, "linear"));
        let hit = match (pc, pl) { (Some(a), Some(b)) => Some(if a <= b { (a, 8) } else { (b, 6) }), (Some(a), None) => Some((a, 8)), (None, Some(b)) => Some((b, 6)), _ => None };
        let mut mt = f1.to_string();
        if let Some((p, l)) = hit {
            out.topology = Some(f1[p..p + l].to_ascii_lowercase());
            mt = format!("{}{}", &f1[..p], &f1[p + l..]);
        }
        let mt = js_trim(&mt);
        if !mt.is_empty() { out.molecule_type = Some(mt.to_string()) }
        let cls = f0.split(is_js_ws).filter(|x| !x.is_empty()).skip(1).collect::<Vec<_>>().join(" ");
        if !cls.is_empty() { out.data_class = Some(cls) }
        if f2.len() == 3 && f2.bytes().all(|b| b.is_ascii_uppercase()) { out.division = Some(f2.to_string()) }
    }
    // /(\d+)\s*(BP|AA)\b/i
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let s = i;
            while i < b.len() && b[i].is_ascii_digit() { i += 1 }
            let e = i;
            let after = trim_start_js(&rest[e..]);
            let unit = after.as_bytes().get(..2);   // bytes: `after[..2]` would split a multi-byte letter
            if let Some(u) = unit.filter(|u| u.eq_ignore_ascii_case(b"bp") || u.eq_ignore_ascii_case(b"aa")).filter(|_| after[2..].chars().next().is_none_or(|c| !is_word(c))) {
                out.length = Some(num_of(&rest[s..e]));
                out.protein = u.eq_ignore_ascii_case(b"aa");   // a Swiss-Prot entry: `380 AA.`
                break;
            }
        } else { i += 1 }
    }
    out
}

fn embl_text(lines: &[String], tag: &str) -> Vec<String> {
    lines.iter().filter(|l| l.starts_with(&format!("{tag} ")) || l.as_str() == tag).map(|l| slice16(l, 5, usize::MAX)).collect()
}
/// Is `l` two capital letters then a space or the end (`/^[A-Z]{2}( |$)/`)?
fn is_embl_tag_line(l: &str) -> bool {
    let b = l.as_bytes();
    b.len() >= 2 && b[0].is_ascii_uppercase() && b[1].is_ascii_uppercase() && (b.len() == 2 || b[2] == b' ')
}
/// `s.replace(/;\s*$/, '')`
fn strip_end_semicolon(s: &str) -> String {
    let t = trim_end_js(s);
    match t.strip_suffix(';') { Some(p) => p.to_string(), None => s.to_string() }
}
/// `.replace(/^"/, '').replace(/";?\s*$/, '')`
fn strip_title_quotes(s: &str) -> String {
    let s = s.strip_prefix('"').unwrap_or(s);
    for (i, c) in s.char_indices() {
        if c == '"' {
            let r = &s[i + 1..];
            let r = r.strip_prefix(';').unwrap_or(r);
            if trim_start_js(r).is_empty() { return s[..i].to_string() }
        }
    }
    s.to_string()
}

pub fn parse_embl(text: &str) -> Vec<Doc> { parse_embl_with(text, false) }

/// `swiss_prot`: an entry whose ID line counts amino acids (`380 AA.`) is a protein. The JS app read these as nucleotides (the parity tests
/// pin that for `.txt` files), so only files named like UniProt downloads (`.dat`, `.sp`, `.swiss`, `.uniprot`) or with no extension ask for it.
pub fn parse_embl_with(text: &str, swiss_prot: bool) -> Vec<Doc> {
    let mut docs = vec![];
    for block in split_records(&norm_newlines(strip_bom(text))) {
        let lines = split_lines(block);
        let Some(id_line) = lines.iter().find(|l| l.starts_with("ID   ") && nonws(l[5..].chars().next())) else { continue };
        let mut w = Warner::default();
        let id = parse_embl_id(&slice16(id_line, 5, usize::MAX));
        let mut meta = Meta::default();
        let de = join_text(&embl_text(&lines, "DE"), 75);
        if !de.is_empty() && de != "." { meta.definition = Some(de) }
        let ac = strip_end_semicolon(&join_text(&embl_text(&lines, "AC"), 67));
        if !ac.is_empty() && ac != "unknown" { meta.accession = Some(ac) }
        if let (Some(sv), Some(acc)) = (id.sv.as_ref().filter(|s| !s.is_empty()), meta.accession.as_ref()) {
            meta.version = Some(format!("{}.{}", acc.split(|c: char| c == ';' || is_js_ws(c)).next().unwrap_or(""), sv));
        }
        let kw = join_text(&embl_text(&lines, "KW"), 75);
        if !kw.is_empty() { meta.keywords = Some(kw) }
        let os = join_text(&embl_text(&lines, "OS"), 75);
        if !os.is_empty() { meta.organism = Some(Organism { source: None, name: Some(os), lineage: Some(join_text(&embl_text(&lines, "OC"), 75)) }) }
        let dr: Vec<String> = embl_text(&lines, "DR").iter().map(|x| js_trim(x).to_string()).filter(|x| !x.is_empty()).collect();
        if !dr.is_empty() {
            meta.dblink = Some(dr.iter().map(|x| {
                // /^([^;]+);\s*(.*?)\.?$/
                match x.find(';') {
                    Some(i) if i > 0 => { let r = trim_start_js(&x[i + 1..]); format!("{}: {}", &x[..i], r.strip_suffix('.').unwrap_or(r)) }
                    _ => x.clone(),
                }
            }).collect());
        }
        let cc = js_trim(&lines.iter().filter(|l| l.starts_with("CC") && (l.len() == 2 || l.as_bytes()[2] == b' ')).map(|l| slice16(l, 5, usize::MAX)).collect::<Vec<_>>().join("\n")).to_string();
        if !cc.is_empty() { meta.comment = Some(cc) }
        // references: RN opens one, the other R lines belong to it
        let mut refs: Vec<Reference> = vec![];
        let mut extra: Vec<Block> = vec![];
        let mut last_tag: Option<String> = None;
        let mut have_ref = false;
        for l in &lines {
            let tag = slice16(l, 0, 2);
            if !is_embl_tag_line(l) { continue }
            let body = slice16(l, 5, usize::MAX);
            if tag == "RN" {
                let d: String = body.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
                let n = if d.is_empty() { 0 } else { num_of(&d) };
                refs.push(Reference { n: if n == 0 { None } else { Some(n) }, ..Reference::default() });
                have_ref = true;
                continue;
            }
            if have_ref && ["RC", "RP", "RX", "RG", "RA", "RT", "RL"].contains(&tag.as_str()) {
                let r = refs.last_mut().unwrap();
                fn add(slot: &mut Option<String>, v: &str) {
                    *slot = Some(match slot.as_deref().filter(|s| !s.is_empty()) { Some(old) => format!("{old} {}", js_trim(v)), None => js_trim(v).to_string() });
                }
                match tag.as_str() {
                    "RP" => r.range = Some(js_trim(&body).to_string()),
                    "RX" => {
                        // /PUBMED;\s*(\d+)/i
                        let low = body.to_ascii_lowercase();
                        let mut from = 0;
                        while let Some(i) = low[from..].find("pubmed;") {
                            let rest = trim_start_js(&body[from + i + 7..]);
                            let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                            if !d.is_empty() { r.pubmed = Some(d); break }
                            from += i + 1;
                        }
                    }
                    "RA" => add(&mut r.authors, &strip_end_semicolon(&body)),
                    "RT" => add(&mut r.title, &strip_title_quotes(&body)),
                    "RL" => add(&mut r.journal, &body),
                    "RG" => add(&mut r.consrtm, &body),
                    _ => add(&mut r.remark, &body),
                }
                continue;
            }
            if ["ID", "AC", "DE", "KW", "OS", "OC", "DR", "CC", "XX", "FH", "FT", "SQ", "SV"].contains(&tag.as_str()) { last_tag = None; continue }
            if last_tag.as_deref() == Some(tag.as_str()) && !extra.is_empty() { extra.last_mut().unwrap().lines.push(body) }
            else { extra.push(Block { tag: tag.clone(), lines: vec![body] }); last_tag = Some(tag) }
        }
        if !refs.is_empty() { meta.references = Some(refs) }
        if !extra.is_empty() { meta.extra_blocks = Some(Extra { format: "embl".into(), blocks: extra, dropped_features: None }) }
        let mut lc = Locus { name: id.name.clone(), ..Locus::default() };
        lc.molecule_type = id.molecule_type.clone();
        lc.topology = id.topology.clone();
        lc.division = id.division.clone();
        lc.data_class = id.data_class.clone();
        lc.sv = id.sv.clone().filter(|s| !s.is_empty());
        meta.locus = Some(lc);
        if meta.extra_blocks.is_none() { meta.extra_blocks = Some(Extra { format: "embl".into(), blocks: vec![], dropped_features: None }) }
        let i_sq = lines.iter().position(|l| l.starts_with("SQ") && l[2..].chars().next().is_some_and(is_js_ws));
        let raw = match i_sq { Some(i) => lines[i + 1..].join("\n"), None => String::new() };
        let sq = read_sequence(&raw, id.protein && swiss_prot, &mut w, false);
        let seq = sq.seq.clone();
        let circular = id.topology.as_deref() == Some("circular");
        let ft: Vec<String> = lines.iter().filter(|l| l.starts_with("FT")).map(|l| format!("  {}", slice16(l, 2, usize::MAX))).collect();
        let mut table = parse_feature_table(&ft, Some(seq.len() as i64), circular, &mut w);
        apply_table(&mut meta, &mut table);
        apply_sequence_meta(&mut meta, &sq);
        pull_history(&mut meta);
        if let Some(l) = id.length { if l != seq.len() as i64 { w.warn("SEQ_LENGTH_MISMATCH", format!("The header says {} bases but {} were read.", l, seq.len())) } }
        let (kept, dropped) = drop_unpaired_primers(table.features, &seq, &mut w);
        if !dropped.is_empty() { meta.extra_blocks.as_mut().unwrap().dropped_features = Some(dropped) }
        attach_warnings(&mut meta, w);
        docs.push(make_doc(DocParts { name: Some(id.name), molecule: Some(if id.protein && swiss_prot { "protein" } else { "DNA" }.into()), seq: Some(seq), circular, features: kept, primers: vec![], meta }));
    }
    docs
}

// ───────────────────────── GFF3 ─────────────────────────
// Annotation lines (seqid, source, type, start, end, score, strand, phase, attributes) followed by the sequence in a ##FASTA section
// (GFF3 version 1.26). A feature of several parts is several lines sharing an ID; a part over the origin is split at the origin.
// The type column is a Sequence Ontology term (`so.rs`).

fn hex2(c: u32) -> String { format!("%{:02X}", c) }
/// Column 9 values and tag names: tab, newline, carriage return, every control character, % ; = & , are written as %XX.
fn gff_esc(v: &str) -> String {
    let mut out = String::new();
    for ch in v.chars() {
        let c = ch as u32;
        if c < 0x20 || c == 0x7f || matches!(ch, '%' | ';' | '=' | '&' | ',') { out.push_str(&hex2(c)) } else { out.push(ch) }
    }
    out
}
/// Column 1 (the sequence id): everything outside `[a-zA-Z0-9.:^*$@!+_?|-]` is written as %XX per UTF-8 byte.
fn gff_seqid(v: &str) -> String {
    let mut out = String::new();
    for ch in v.chars() {
        if ch.is_ascii_alphanumeric() || ".:^*$@!+_?|-".contains(ch) { out.push(ch) }
        else { let mut b = [0u8; 4]; for x in ch.encode_utf8(&mut b).bytes() { out.push_str(&hex2(x as u32)) } }
    }
    out
}
/// %XX runs are decoded as UTF-8; a run that is not valid UTF-8 stays as written (only that run, not the whole value).
fn gff_unesc(v: &str) -> String {
    let b = v.as_bytes();
    let pct = |i: usize| i + 3 <= b.len() && b[i] == b'%' && (b[i + 1] as char).is_ascii_hexdigit() && (b[i + 2] as char).is_ascii_hexdigit();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if pct(i) {
            let mut j = i;
            let mut bytes = vec![];
            while pct(j) { bytes.push(u8::from_str_radix(&v[j + 1..j + 3], 16).unwrap()); j += 3 }
            match std::str::from_utf8(&bytes) { Ok(s) => out.push_str(s), Err(_) => out.push_str(&v[i..j]) }
            i = j;
        } else {
            let ch = v[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}
fn gff_tag_of(k: &str) -> &str { match k { "note" => "Note", "db_xref" => "Dbxref", _ => k } }
fn qual_of_tag(k: &str) -> &str { match k { "Note" => "note", "Dbxref" => "db_xref", _ => k } }
const GFF_CHILD_OF_GENE: [&str; 7] = ["exon", "mRNA", "CDS", "tRNA", "rRNA", "ncRNA", "misc_RNA"];

/// Phase of part i of a CDS read in `parts` order: the bases to skip at its start so that it begins on a codon boundary.
fn gff_phase(consumed: i64, codon_start: i64) -> i64 { (3 - (((consumed - (codon_start - 1)) % 3) + 3) % 3) % 3 }
/// JS `parseInt(s, 10)`; `None` for NaN.
fn js_parse_int(s: &str) -> Option<i64> {
    let t = trim_start_js(s);
    let (neg, r) = match t.as_bytes().first() { Some(b'-') => (true, &t[1..]), Some(b'+') => (false, &t[1..]), _ => (false, t) };
    let d: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
    if d.is_empty() { return None }
    let v = num_of(&d);
    Some(if neg { -v } else { v })
}

fn gene_tag(f: &Feature) -> String {
    f.qualifiers.first("locus_tag").or_else(|| f.qualifiers.first("gene")).unwrap_or("").to_string()
}
fn inside_pieces(inner: &Feature, outer: &Feature, n: i64) -> bool {
    let a = loc::physical_parts(&inner.locations, n);
    let b = loc::physical_parts(&outer.locations, n);
    !a.is_empty() && a.iter().all(|p| b.iter().any(|r| p.from >= r.from && p.to <= r.to))
}

/// Parents of a feature as its `gff.parent` says: a string or a list.
fn parents_of(f: &Feature) -> Vec<String> {
    match f.gff.as_ref().and_then(|g| g.parent.as_ref()) {
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect(),
        _ => vec![],
    }
}

#[derive(Default)]
struct GffCtx { seqids: std::collections::HashSet<String>, used: std::collections::HashSet<String>, pragmas: std::collections::HashSet<String> }

fn is_uuid36(v: &str) -> bool { u16len(v) == 36 && v.chars().all(|c| c.is_ascii_hexdigit() || c == '-') }

/// One record: its comment lines, ##sequence-region, feature lines and its FASTA lines. `ctx` holds what a file shares between records:
/// the seqids and feature IDs already used (a GFF3 ID is unique in the whole file) and the pragmas already written.
fn gff_record(doc: &Doc, o: &mut WriteOpts, ctx: &mut GffCtx) -> Result<(Vec<String>, Vec<String>), String> {
    if doc.molecule == "protein" { return Err("GFF3 describes nucleotide sequences. Save a protein as GenBank, FASTA or plain text.".into()) }
    let meta = &doc.meta;
    let n = u16len(&doc.seq) as i64;
    let name: &str = if doc.name.is_empty() { "Untitled" } else { &doc.name };
    let mut id = gff_seqid(name);
    if ctx.seqids.contains(&id) {
        let mut k = 2;
        while ctx.seqids.contains(&format!("{id}_{k}")) { k += 1 }
        o.warn("GFF_SEQID_RENAMED", format!("Two records are named \"{name}\"; the second was written as {id}_{k} so that the file keeps them apart."));
        id = format!("{id}_{k}");
    }
    ctx.seqids.insert(id.clone());
    if o.warnings.is_some() && (meta.references.as_ref().is_some_and(|r| !r.is_empty()) || meta.extra_blocks.as_ref().is_some_and(|e| !e.blocks.is_empty()) || truthy(&meta.comment).is_some() || truthy(&meta.keywords).is_some()) {
        o.warn("HDR_DROPPED", "GFF3 holds no header blocks (references, keywords, comments); they were not written.".into());
    }
    // the identifier travels as a plain comment line (every reader ignores it) and as an attribute of the region line
    let gq = meta.source.as_ref().map(|s| &s.qualifiers);
    let gff_ident = |k: &str| -> Option<String> { gq.and_then(|q| q.first_raw(k)).filter(|v| is_uuid36(v)).map(str::to_string) };
    let gff_id = gff_ident("clonebio_id");
    let gff_parent = gff_ident("clonebio_parent");
    let mut out: Vec<String> = vec![];
    if let Some(i) = &gff_id { out.push(format!("# clonebio_id={i}")) }
    if let Some(p) = &gff_parent { out.push(format!("# clonebio_parent={p}")) }
    let region = coords::to_gff(coords::Range { from: 0, to: n })?;
    out.push(format!("##sequence-region {id} {} {n}", region.start));
    for pr in meta.gff_pragmas.as_deref().unwrap_or(&[]) {
        if !ctx.pragmas.contains(pr) { ctx.pragmas.insert(pr.clone()); out.push(pr.clone()) }
    }
    let mut region_id = format!("{name}_region");
    let mut rk = 2;
    while ctx.used.contains(&region_id) { region_id = format!("{name}_region_{rk}"); rk += 1 }
    ctx.used.insert(region_id.clone());
    out.push([id.clone(), "CloneBio".into(), "region".into(), "1".into(), n.to_string(), ".".into(), "+".into(), ".".into(),
        format!("ID={};Name={}{}{}", gff_esc(&region_id), gff_esc(name), if doc.circular { ";Is_circular=true" } else { "" }, match &gff_id { Some(i) => format!(";clonebio_id={i}"), None => String::new() })].join("\t"));

    // one ID per feature, never two the same (a copied feature would otherwise merge with its original on reading)
    let mut final_id: Vec<String> = vec![];
    let mut first_of: std::collections::HashMap<String, String> = Default::default();
    for (i, f) in doc.features.iter().enumerate() {
        let want = f.gff.as_ref().and_then(|g| g.id.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("feature{}", i + 1));
        let mut idv = want.clone();
        let mut k = 2;
        while ctx.used.contains(&idv) { idv = format!("{want}_{k}"); k += 1 }
        ctx.used.insert(idv.clone());
        final_id.push(idv.clone());
        first_of.entry(want).or_insert(idv);
    }
    // a feature with no parent of its own, from a flat file: the mRNA or gene that has its tag and holds its span
    let parent_of = |f: &Feature, i: usize| -> Option<Vec<String>> {
        let ps = parents_of(f);
        if !ps.is_empty() { return Some(ps.iter().map(|p| first_of.get(p).cloned().unwrap_or_else(|| p.clone())).collect()) }
        if !GFF_CHILD_OF_GENE.contains(&f.r#type.as_str()) { return None }
        let tag = gene_tag(f);
        if tag.is_empty() { return None }
        let want: &[&str] = if f.r#type == "CDS" || f.r#type == "exon" { &["mRNA", "gene"] } else { &["gene"] };
        for t in want {
            if let Some(j) = doc.features.iter().enumerate().position(|(k, h)| k != i && h.r#type == *t && gene_tag(h) == tag && inside_pieces(f, h, n)) { return Some(vec![final_id[j].clone()]) }
        }
        None
    };
    let mut unmapped: std::collections::HashSet<String> = Default::default();
    for (i, f) in doc.features.iter().enumerate() {
        let mut q = Quals::new();
        for (k, v) in f.qualifiers.iter() { if k != "label" { q.set(k, v.clone()) } }
        let default_gff = Gff::default();
        let g = f.gff.as_ref().unwrap_or(&default_gff);
        let codon_start = q.first_raw("codon_start").or(Some("1")).and_then(js_parse_int).filter(|v| *v != 0).unwrap_or(1);
        let mut attrs: Vec<String> = vec![format!("ID={}", gff_esc(&final_id[i])), format!("Name={}", gff_esc(if f.name.is_empty() { &f.r#type } else { &f.name }))];
        if let Some(ps) = parent_of(f, i) { if !ps.is_empty() { attrs.push(format!("Parent={}", ps.iter().map(|p| gff_esc(p)).collect::<Vec<_>>().join(","))) } }
        if let Some(c) = f.color.as_deref().filter(|c| !c.is_empty() && *c != color_for_type(&f.r#type)) { attrs.push(format!("color={}", gff_esc(c))) }
        for (k, v) in q.iter() { attrs.push(format!("{}={}", gff_esc(gff_tag_of(k)), v.iter().map(|x| gff_esc(x)).collect::<Vec<_>>().join(","))) }
        if f.strand == 0 { attrs.push("clonebio_direction=none".into()) }
        if truthy(&f.remote).is_some() { o.warn("LOC_REMOTE", format!("The {} \"{}\" has parts on another record or gaps; only the parts on this record were written.", f.r#type, f.name)) }
        if f.locations.iter().any(|p| p.from_max.is_some() || p.to_min.is_some() || p.pick == Some(true)) {
            o.warn("FMT_UNSUPPORTED_BY_TARGET", format!("An uncertain position of \"{}\" was written as its outer span.", f.name));
        }
        let so_term = so::term_for_key(&f.r#type);
        if so_term.is_none() && !unmapped.contains(&f.r#type) {
            unmapped.insert(f.r#type.clone());
            o.warn("SO_UNMAPPED", format!("The feature type \"{}\" has no Sequence Ontology term in the built-in table; it was written as it is.", f.r#type));
        }
        let type_col = gff_esc(so_term.unwrap_or(&f.r#type));
        let parts = loc::physical_parts(&f.locations, n);
        let mut consumed = 0i64;
        for (k, p) in parts.iter().enumerate() {
            let strand = if f.strand == 0 { "." } else if p.strand < 0 { "-" } else { "+" };
            let mut own = attrs.clone();
            if parts.len() > 1 { own.push(format!("clonebio_part={}", k + 1)) }
            let r = if loc::is_site(p) { own.push(format!("clonebio_site={}", p.from)); coords::site_to_gff(p.from) } else { coords::to_gff(coords::Range { from: p.from, to: p.to })? };
            let open: Vec<&str> = [if p.open_from == Some(true) { "from" } else { "" }, if p.open_to == Some(true) { "to" } else { "" }].into_iter().filter(|x| !x.is_empty()).collect();
            if !open.is_empty() { own.push(format!("clonebio_open={}", open.join(","))) }
            let phase = if f.r#type == "CDS" { gff_phase(consumed, codon_start).to_string() } else { ".".into() };
            consumed += if loc::is_site(p) { 0 } else { p.to - p.from };
            out.push([id.clone(), gff_esc(truthy(&g.source).unwrap_or("CloneBio")), type_col.clone(), r.start.to_string(), r.end.to_string(), truthy(&g.score).unwrap_or(".").to_string(), strand.into(), phase, own.join(";")].join("\t"));
        }
    }
    let mut fasta = vec![format!(">{id}{}", if doc.circular { " circular" } else { "" })];
    let letters: Vec<char> = sequence_text(doc, false).chars().collect();
    for c in letters.chunks(70) { fasta.push(c.iter().collect()) }
    Ok((out, fasta))
}

/// The writer of one document (what the app's Save does for one tab).
pub fn write_gff3(doc: &Doc, opts: &mut WriteOpts) -> Result<String, String> { write_gff3_records(std::slice::from_ref(doc), opts) }

/// Several documents in one file: one `##gff-version` line, then for each record its `##sequence-region`, region line and features,
/// then a single `##FASTA` section with every sequence. Records keep their own seqid; a repeated name or feature ID gets a numeric
/// suffix because an ID is unique in the whole file.
pub fn write_gff3_records(docs: &[Doc], opts: &mut WriteOpts) -> Result<String, String> {
    if docs.is_empty() { return Err("There is no record to write.".into()) }
    let mut ctx = GffCtx::default();
    let mut out = vec!["##gff-version 3".to_string()];
    let mut fasta = vec![];
    for d in docs {
        let (lines, fa) = gff_record(d, opts, &mut ctx)?;
        out.extend(lines);
        fasta.extend(fa);
    }
    out.push("##FASTA".into());
    out.extend(fasta);
    Ok(out.join("\n") + "\n")
}

const GFF_OWN: [&str; 8] = ["ID", "Name", "color", "Parent", "clonebio_direction", "clonebio_part", "clonebio_site", "clonebio_open"];
/// The stated phases of a CDS (in reading order, from the first) against the part lengths: the phase after a part is fixed by its length.
fn phases_agree(stated: &[i64], lengths: &[i64]) -> bool {
    let mut ph = stated[0];
    for i in 0..lengths.len() {
        if stated[i] != ph { return false }
        ph = (3 - ((((lengths[i] - ph) % 3) + 3) % 3)) % 3;
    }
    true
}
fn is_phase_digit(p: &str) -> bool { matches!(p, "0" | "1" | "2") }

/// `/^##(gff-version|sequence-region|FASTA)\b/`
fn is_gff_own_pragma(l: &str) -> bool {
    let Some(r) = l.strip_prefix("##") else { return false };
    ["gff-version", "sequence-region", "FASTA"].iter().any(|w| starts_word(r, w))
}
fn is_feature_line(l: &str) -> bool {
    let c: Vec<&str> = l.split('\t').collect();
    c.len() >= 9 && all_digits(c[3]) && all_digits(c[4])
}
fn attrs_of(c: &[&str]) -> Quals {
    let mut a = Quals::new();
    for kv in c.get(8).copied().unwrap_or("").split(';') {
        if let Some(e) = kv.find('=') {
            if e > 0 { a.set(&gff_unesc(&kv[..e]), kv[e + 1..].split(',').map(gff_unesc).collect()) }
        }
    }
    a
}
fn comment_of(head: &[&str], key: &str) -> Option<String> {
    for l in head {
        let Some(r) = l.strip_prefix('#') else { continue };
        let r = r.trim_start_matches([' ', '\t']);
        if let Some(v) = r.strip_prefix(key).and_then(|x| x.strip_prefix('=')) {
            let t: String = v.chars().take_while(|c| !is_js_ws(*c)).collect();
            if !t.is_empty() { return Some(t) }
        }
    }
    None
}
/// `/^##sequence-region\s+(\S+)\s+(\d+)\s+(\d+)/`
fn parse_region_line(l: &str) -> Option<(String, i64, i64)> {
    let r = l.strip_prefix("##sequence-region")?;
    let r2 = trim_start_js(r);
    if r2.len() == r.len() { return None }
    let e = r2.find(is_js_ws).unwrap_or(r2.len());
    let id = &r2[..e];
    if id.is_empty() { return None }
    let r3 = trim_start_js(&r2[e..]);
    if r3.len() == r2.len() - e { return None }
    let d1 = r3.bytes().take_while(|b| b.is_ascii_digit()).count();
    if d1 == 0 { return None }
    let r4 = trim_start_js(&r3[d1..]);
    if r4.len() == r3.len() - d1 { return None }
    let d2 = r4.bytes().take_while(|b| b.is_ascii_digit()).count();
    if d2 == 0 { return None }
    Some((id.to_string(), num_of(&r3[..d1]), num_of(&r4[..d2])))
}

struct GffFeat { f: Feature, none: bool, rows: Vec<(Option<f64>, String)> }

pub fn parse_gff3(text: &str) -> Vec<Doc> { parse_gff3_inner(text, None) }
/// A GFF3 file with no `##FASTA` section, read onto the sequences of a FASTA text kept in another file.
pub fn parse_gff3_with_sequence(text: &str, fasta: &str) -> Vec<Doc> { parse_gff3_inner(text, Some(fasta)) }

fn parse_gff3_inner(text: &str, companion: Option<&str>) -> Vec<Doc> {
    let norm = norm_newlines(strip_bom(text));
    let lines: Vec<&str> = norm.split('\n').collect();
    let i_fa = lines.iter().position(|l| l.starts_with("##FASTA") && trim_start_js(&l[7..]).is_empty());
    let fasta = match i_fa {
        None => match companion {
            // only the sequences the annotations name are opened
            Some(fa) => {
                let named: std::collections::HashSet<&str> = lines.iter().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').next()).collect();
                parse_fasta(fa, None).into_iter().filter(|d| named.contains(d.name.as_str())).collect()
            }
            None => vec![],
        },
        Some(i) => parse_fasta(&lines[i + 1..].iter().filter(|l| !is_feature_line(l)).copied().collect::<Vec<_>>().join("\n"), None),
    };
    let head: Vec<&str> = match i_fa { None => lines.clone(), Some(i) => lines[..i].to_vec() };
    let pragmas: Vec<String> = head.iter().filter(|l| l.starts_with("##") && !is_gff_own_pragma(l)).map(|s| s.to_string()).collect();
    let mut regions: std::collections::HashMap<String, (i64, i64)> = Default::default();
    for l in &head { if let Some((id, a, b)) = parse_region_line(l) { regions.insert(id, (a, b)); } }
    let rows: Vec<(Vec<&str>, i64)> = head.iter().enumerate().map(|(i, l)| (l.split('\t').collect::<Vec<_>>(), i as i64 + 1))
        .filter(|(c, _)| !c[0].is_empty() && !c[0].starts_with('#') && c.len() >= 8).collect();
    let after_fasta = match i_fa { None => 0, Some(i) => lines[i + 1..].iter().filter(|l| is_feature_line(l)).count() };
    // every ID in the file, to check each Parent against
    let mut all_ids: std::collections::HashSet<String> = Default::default();
    for (c, _) in &rows { let a = attrs_of(c); if let Some(v) = a.get("ID") { all_ids.insert(v[0].clone()); } }
    let fasta_len = fasta.len();
    let mut result = vec![];
    for mut doc in fasta {
        let mut w = Warner::default();
        for x in doc.meta.warnings.clone().unwrap_or_default() { w.warn(&x.code, x.message) }
        let n = doc.seq.chars().count() as i64;
        let raw_name = doc.name.clone();
        if after_fasta > 0 {
            w.warn("GFF_AFTER_FASTA", format!("{after_fasta} feature line{} after the ##FASTA line {} not used (annotations come before the sequence).", if after_fasta == 1 { "" } else { "s" }, if after_fasta == 1 { "was" } else { "were" }));
        }
        if let Some(&(a, b)) = regions.get(&raw_name) {
            if a != 1 || b != n { w.warn("GFF_REGION", format!("The ##sequence-region line says {a}..{b} but the sequence has {n} bases.")) }
        }
        let (mut region_id, mut region_name): (Option<String>, Option<String>) = (None, None);
        let mut by_id: std::collections::HashMap<String, usize> = Default::default();
        let mut features: Vec<GffFeat> = vec![];
        for (c, line) in rows.iter().filter(|(c, _)| c[0] == raw_name) {
            let attrs = attrs_of(c);
            let type_name = gff_unesc(c[2]);
            let c3 = coords::js_number(c[3]);
            let c4 = coords::js_number(c[4]);
            if type_name == "region" && attrs.contains("ID") && attrs.get("ID").unwrap()[0].ends_with("_region") && c3 == 1.0 && c4 == n as f64 {
                if let Some(v) = attrs.get("Is_circular") { doc.circular = v[0].to_ascii_lowercase().contains("true") }
                if let Some(v) = attrs.get("clonebio_id") { region_id = Some(v[0].clone()) }
                if let Some(v) = attrs.get("Name") { region_name = Some(v[0].clone()) }
                continue;
            }
            let strand = match c[6] { "-" => -1, "+" => 1, _ => 0 };
            let attempt: Result<Part, String> = (|| {
                let site_at = coords::site_from_gff(num_of(c[3]), num_of(c[4]), attrs.first_raw("clonebio_site"))?;
                if let Some(s) = site_at {
                    if s > n { return Err("The site is past the end of the sequence.".into()) }
                    return Ok(Part { from: s, to: s, strand, site: Some(true), ..Part::default() });
                }
                if !all_digits(c[3]) || !all_digits(c[4]) { return Err("The start and end must be whole numbers.".into()) }
                let r = coords::from_gff(num_of(c[3]), num_of(c[4]))?;
                if r.to > n { return Err(format!("The end {} is past the end of the sequence ({} bases).", r.to, n)) }
                Ok(Part::new(r.from, r.to, strand))
            })();
            let mut part = match attempt {
                Ok(p) => p,
                Err(e) => {
                    w.warn_at("LOC_RANGE", format!("Line {line} ({type_name} {}..{}) was not used: {e}", c[3], c[4]), Some(*line));
                    continue;
                }
            };
            if let Some(v) = attrs.get("clonebio_open") {
                let o = v.join(",");
                if o.contains("from") { part.open_from = Some(true) }
                if o.contains("to") { part.open_to = Some(true) }
            }
            let k = attrs.get("clonebio_part").map(|v| coords::js_number(&v[0]));
            let key = format!("{}|{}", attrs.first_raw("ID").map(str::to_string).unwrap_or_else(|| "undefined".into()), c[2]);
            let existing = if attrs.contains("ID") { by_id.get(&key).copied() } else { None };
            let fi = match existing {
                Some(i) => i,
                None => {
                    let mut q = Quals::new();
                    for (a, vals) in attrs.iter() {
                        if !GFF_OWN.contains(&a) {
                            let qa = qual_of_tag(a);
                            let mut cur = q.get(qa).cloned().unwrap_or_default();
                            cur.extend(vals.iter().cloned());
                            q.set(qa, cur);
                        }
                    }
                    if let Some(v) = attrs.get("Name") { q.set("label", vec![v[0].clone()]) }
                    let ty = so::key_for_term(&type_name);
                    let mut f = Feature::new(&ty, &feature_name(&ty, &q), strand, vec![], q);
                    f.color = attrs.get("color").map(|v| v[0].clone());
                    let g = Gff {
                        source: if c[1] != "." && c[1] != "CloneBio" { Some(gff_unesc(c[1])) } else { None },
                        score: if c[5] != "." { Some(c[5].to_string()) } else { None },
                        id: attrs.get("ID").map(|v| v[0].clone()),
                        parent: attrs.get("Parent").map(|v| if v.len() > 1 { Value::Array(v.iter().cloned().map(Value::String).collect()) } else { Value::String(v[0].clone()) }),
                    };
                    if g.source.is_some() || g.score.is_some() || g.id.is_some() || g.parent.is_some() { f.gff = Some(g) }
                    features.push(GffFeat { f, none: attrs.contains("clonebio_direction"), rows: vec![] });
                    let i = features.len() - 1;
                    if attrs.contains("ID") { by_id.insert(key, i); }
                    i
                }
            };
            features[fi].f.locations.push(part);
            features[fi].rows.push((k, c[7].to_string()));
        }
        for gf in features.iter_mut() {
            // parts in reading order: by clonebio_part when every line has it; otherwise by position (the far end first for the minus
            // strand), with a pair of parts meeting at the origin of a circular record read across it
            let locs = &gf.f.locations;
            let mut idx: Vec<usize> = (0..locs.len()).collect();
            if gf.rows.iter().all(|r| r.0.is_some_and(|k| k >= 1.0)) {
                idx.sort_by(|&a, &b| gf.rows[a].0.unwrap().partial_cmp(&gf.rows[b].0.unwrap()).unwrap_or(std::cmp::Ordering::Equal));
            } else if locs.len() > 1 {
                idx.sort_by(|&a, &b| locs[a].from.cmp(&locs[b].from).then(locs[a].to.cmp(&locs[b].to)));
                let has_end = locs.iter().any(|p| p.to == n && !loc::is_site(p));
                let lo = idx.iter().copied().find(|&i| locs[i].from == 0 && locs[i].to > 0);
                if doc.circular && has_end {
                    if let Some(lo) = lo { let p = idx.iter().position(|&x| x == lo).unwrap(); idx.remove(p); idx.push(lo); }
                }
                if gf.f.strand < 0 { idx.reverse() }
            }
            let first_phase = gf.rows[idx[0]].1.clone();
            let stated: Vec<String> = idx.iter().map(|&i| gf.rows[i].1.clone()).collect();
            let new_locs: Vec<Part> = idx.iter().map(|&i| locs[i].clone()).collect();
            gf.f.locations = new_locs;
            if gf.f.r#type == "CDS" && stated.iter().all(|p| is_phase_digit(p)) {
                let st: Vec<i64> = stated.iter().map(|p| p.parse().unwrap()).collect();
                let lens: Vec<i64> = gf.f.locations.iter().map(|p| p.to - p.from).collect();
                if !phases_agree(&st, &lens) {
                    let nm = gf.f.gff.as_ref().and_then(|g| truthy(&g.id).map(str::to_string)).unwrap_or_else(|| gf.f.name.clone());
                    w.warn("GFF_PHASE", format!("The phases of the CDS \"{nm}\" do not fit the lengths of its parts."));
                }
            }
            if gf.f.r#type == "CDS" && is_phase_digit(&first_phase) && first_phase != "0" && !gf.f.qualifiers.contains("codon_start") {
                gf.f.qualifiers.set("codon_start", vec![(first_phase.parse::<i64>().unwrap() + 1).to_string()]);
            }
            gf.f.strand = gf.f.locations[0].strand;
            if gf.none || gf.f.strand == 0 { gf.f.strand = 0; for p in gf.f.locations.iter_mut() { p.strand = 0 } }
        }
        let features: Vec<Feature> = features.into_iter().map(|g| g.f).collect();
        // the Parent links: each must name an ID in the file, and none may lead back to itself
        let mut graph: Vec<(String, Vec<String>)> = vec![];
        for f in &features {
            if let Some(id) = f.gff.as_ref().and_then(|g| truthy(&g.id)) {
                let ps = parents_of(f);
                if let Some(e) = graph.iter_mut().find(|(k, _)| k == id) { e.1 = ps } else { graph.push((id.to_string(), ps)) }
            }
        }
        for f in &features {
            for p in parents_of(f) {
                if !all_ids.contains(&p) {
                    let g_id = f.gff.as_ref().and_then(|g| truthy(&g.id)).map(str::to_string).unwrap_or_else(|| f.name.clone());
                    w.warn("GFF_PARENT", format!("The {} \"{}\" names the parent \"{}\", which is not in the file.", f.r#type, g_id, p));
                }
            }
        }
        let mut loop_seen: std::collections::HashSet<String> = Default::default();
        for (start, _) in &graph {
            let mut seen: std::collections::HashSet<String> = [start.clone()].into_iter().collect();
            let mut at = vec![start.clone()];
            while !at.is_empty() {
                let mut next = vec![];
                for x in &at {
                    let ps = graph.iter().find(|(k, _)| k == x).map(|(_, v)| v.clone()).unwrap_or_default();
                    for p in ps {
                        if &p == start {
                            if !loop_seen.contains(start) { loop_seen.insert(start.clone()); w.warn("GFF_PARENT_LOOP", format!("The parent links of \"{start}\" lead back to itself.")) }
                            continue;
                        }
                        if !seen.contains(&p) { seen.insert(p.clone()); next.push(p) }
                    }
                }
                at = next;
            }
        }
        doc.features = features;
        for (i, f) in doc.features.iter_mut().enumerate() {
            f.id = Some(Value::from(i as i64 + 1));
            if f.color.as_deref().is_none_or(str::is_empty) { f.color = Some(color_for_type(&f.r#type).to_string()) }
        }
        // the record's own name: the region line has it exactly; otherwise the id with its escapes decoded
        doc.name = match &region_name { Some(rn) if gff_seqid(rn) == raw_name => rn.clone(), _ => gff_unesc(&raw_name) };
        if !pragmas.is_empty() { doc.meta.gff_pragmas = Some(pragmas.clone()) }
        if fasta_len == 1 {
            let idents = [("clonebio_id", comment_of(&head, "clonebio_id").or(region_id.clone().filter(|s| !s.is_empty()))), ("clonebio_parent", comment_of(&head, "clonebio_parent"))];
            for (k, v) in idents {
                if let Some(v) = v {
                    let src = doc.meta.source.get_or_insert_with(Source::default);
                    src.qualifiers.set(k, vec![v]);
                }
            }
        }
        attach_warnings(&mut doc.meta, w);
        result.push(doc);
    }
    result
}

// ───────────────────────── plain text ─────────────────────────

/// Only the letters of the sequence, in blocks of ten with sixty to a line, and nothing else (no name, numbers or annotations).
pub fn write_plain(doc: &Doc, opts: &mut WriteOpts) -> String {
    warn_lossy(doc, opts, "Plain text");
    let letters: Vec<char> = sequence_text(doc, false).chars().collect();
    let lines: Vec<String> = letters.chunks(60).map(|c| groups10(&c.iter().collect::<String>()).join(" ")).collect();
    lines.join("\n") + "\n"
}
pub fn parse_plain(text: &str, name: &str, force: Option<&str>) -> Vec<Doc> {
    let raw = strip_bom(text);
    let letters: String = raw.chars().filter(|c| !is_js_ws(*c) && !c.is_ascii_digit()).collect();
    if letters.is_empty() || !letters.chars().all(|c| c.is_ascii_alphabetic() || c == '*' || c == '-') { return vec![] }
    let mut w = Warner::default();
    let r = read_plain_sequence(raw, "", &mut w, force);
    let mut meta = Meta::default();
    if let Some(sq) = &r.sq { apply_sequence_meta(&mut meta, sq) }
    if r.guess { meta.guess = Some("low".into()) }
    attach_warnings(&mut meta, w);
    vec![make_doc(DocParts { name: Some(name.to_string()), molecule: Some(r.molecule.into()), seq: Some(r.seq), circular: false, features: vec![], primers: vec![], meta })]
}

/// A format a document can be saved as.
#[derive(Debug, Clone, Serialize)]
pub struct SaveFormat {
    pub id: &'static str,
    pub label: &'static str,
    pub exts: &'static [&'static str],
    #[serde(rename = "dnaOnly", skip_serializing_if = "std::ops::Not::not")]
    pub dna_only: bool,
    #[serde(rename = "proteinOnly", skip_serializing_if = "std::ops::Not::not")]
    pub protein_only: bool,
}
impl SaveFormat {
    /// SnapGene's binary files: written by [`write_bytes_as`], not [`write_as`].
    pub fn is_binary(&self) -> bool { matches!(self.id, "dna" | "rna" | "prot") }
}
/// The formats a document can be saved as. A protein cannot go into the nucleotide-only ones.
// SnapGene's `.ftrs` (feature library) is deliberately NOT in this list. `snapgene::write_ftrs` builds one from library parts, not from a
// document: saving a document as `.ftrs` would drop the rest of the sequence, the topology and the primers, and a file reloaded from it
// is a library, not the document. Its output has also never been checked against SnapGene. So it is read-only here (`.ftrs` is in the
// host's READ_ONLY extensions) and `write_ftrs` stays available for exporting library entries.
pub const SAVE_FORMATS: &[SaveFormat] = &[
    SaveFormat { id: "gbk", label: "GenBank (keeps annotations)", exts: &["gb", "gbk"], dna_only: true, protein_only: false },
    // GenBank's own layout for protein records is called GenPept; the extension is .gp
    SaveFormat { id: "gp", label: "GenPept (protein, keeps annotations)", exts: &["gp"], dna_only: false, protein_only: true },
    SaveFormat { id: "embl", label: "EMBL flat file", exts: &["embl"], dna_only: true, protein_only: false },
    SaveFormat { id: "ddbj", label: "DDBJ flat file", exts: &["ddbj"], dna_only: true, protein_only: false },
    SaveFormat { id: "gff3", label: "GFF3 (annotations and sequence)", exts: &["gff3", "gff"], dna_only: true, protein_only: false },
    SaveFormat { id: "fa", label: "FASTA (sequence only)", exts: &["fa", "fasta"], dna_only: false, protein_only: false },
    SaveFormat { id: "txt", label: "Plain text (sequence only)", exts: &["txt"], dna_only: false, protein_only: false },
    // SnapGene's files (binary: see `write_bytes_as`)
    SaveFormat { id: "dna", label: "SnapGene DNA (keeps annotations and primers)", exts: &["dna"], dna_only: true, protein_only: false },
    SaveFormat { id: "rna", label: "SnapGene RNA (keeps annotations)", exts: &["rna"], dna_only: true, protein_only: false },
    SaveFormat { id: "prot", label: "SnapGene protein (keeps annotations)", exts: &["prot"], dna_only: false, protein_only: true },
];
pub fn save_formats_for(doc: &Doc) -> Vec<&'static SaveFormat> {
    SAVE_FORMATS.iter().filter(|f| !(f.dna_only && doc.molecule == "protein") && !(f.protein_only && doc.molecule != "protein")).collect()
}
/// Writes a document in the format with this id.
pub fn write_as(id: &str, doc: &Doc, opts: &mut WriteOpts) -> Result<String, String> {
    match id {
        "gbk" | "gp" => Ok(write_genbank(doc, opts)),
        "embl" => write_embl(doc, opts),
        "ddbj" => Ok(write_ddbj(doc, opts)),
        "gff3" => write_gff3(doc, opts),
        "fa" => Ok(write_fasta(doc, opts)),
        "txt" => Ok(write_plain(doc, opts)),
        "dna" | "rna" | "prot" => Err(format!("{id} is a binary file format; write it with write_bytes_as.")),
        _ => Err(format!("Unknown file format {id}")),
    }
}
/// Writes a document in the format with this id as the bytes of the file: the text formats of [`write_as`], and SnapGene's `dna`, `rna`
/// and `prot`.
pub fn write_bytes_as(id: &str, doc: &Doc, opts: &mut WriteOpts) -> Result<Vec<u8>, String> {
    match crate::snapgene::Kind::from_id(id) {
        Some(k) => crate::snapgene::write(doc, k, opts),
        None => write_as(id, doc, opts).map(String::into_bytes),
    }
}

// ───────────────────────── legacy binary .dna (read only) ─────────────────────────
// A file is a run of packets: [1 byte type][4 byte big-endian length][content]. The first packet is a header (type 9). CloneBio only
// ever reads this format. A file is taken to be one when its packets, followed one after another, fit the file exactly and include a
// sequence.

const PACKET_HEADER: u8 = 0x09;
const PACKET_SEQUENCE: u8 = 0x00;
const PACKET_PRIMERS: u8 = 0x05;
const PACKET_FEATURES: u8 = 0x0a;
const PACKET_PROTEIN: u8 = 0x15;
fn be32(b: &[u8], at: usize) -> u64 { u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as u64 }

pub fn is_legacy_dna(bytes: &[u8]) -> bool {
    if bytes.len() < 19 || bytes[0] != PACKET_HEADER { return false }
    let first = be32(bytes, 1);
    if !(8..=256).contains(&first) { return false }
    let (mut pos, mut found) = (0usize, false);
    while pos < bytes.len() {
        if pos + 5 > bytes.len() { return false }
        let end = pos + 5 + be32(bytes, pos + 1) as usize;
        if end > bytes.len() { return false }
        if bytes[pos] == PACKET_SEQUENCE || bytes[pos] == PACKET_PROTEIN { found = true }
        pos = end;
    }
    found
}

/// `&(quot|apos|lt|gt|amp|#\d+|#x[0-9a-fA-F]+);` replaced by the character. A code point past U+10FFFF is an error, as `String.fromCodePoint` throws.
pub(crate) fn unxml(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        if rest.starts_with('&') {
            if let Some(semi) = rest.find(';') {
                let name = &rest[1..semi];
                let rep: Option<Result<String, String>> = match name {
                    "quot" => Some(Ok("\"".into())), "apos" => Some(Ok("'".into())), "lt" => Some(Ok("<".into())), "gt" => Some(Ok(">".into())), "amp" => Some(Ok("&".into())),
                    _ => {
                        let (digits, radix) = if let Some(h) = name.strip_prefix("#x") { (h, 16) } else if let Some(d) = name.strip_prefix('#') { (d, 10) } else { ("", 0) };
                        if radix != 0 && !digits.is_empty() && digits.chars().all(|c| c.is_digit(radix)) {
                            let code = if radix == 10 { digits.parse::<f64>().unwrap_or(f64::INFINITY) } else { digits.chars().fold(0.0f64, |acc, c| acc * radix as f64 + c.to_digit(radix).unwrap() as f64) };
                            if code > 1114111.0 { Some(Err(format!("Invalid code point {}", crate::numfmt::js_number_to_string(code)))) }
                            else { Some(Ok(char::from_u32(code as u32).map_or("\u{FFFD}".to_string(), |c| c.to_string()))) }
                        } else { None }
                    }
                };
                if let Some(r) = rep { out.push_str(&r?); i += semi + 1; continue }
            }
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(out)
}

/// `/([\w:.-]+)\s*=\s*"([^"]*)"/g` as a list of (name, unescaped value); a repeated name keeps the last.
pub(crate) fn xml_attrs(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut a: Vec<(String, String)> = vec![];
    let b = text.as_bytes();
    let isn = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'.' | b'-');
    let mut i = 0;
    while i < b.len() {
        if !isn(b[i]) { i += 1; continue }
        let s = i;
        while i < b.len() && isn(b[i]) { i += 1 }
        let name = &text[s..i];
        let r = trim_start_js(&text[i..]);
        let Some(r) = r.strip_prefix('=') else { continue };
        let r = trim_start_js(r);
        let Some(r) = r.strip_prefix('"') else { continue };
        let Some(q) = r.find('"') else { continue };
        let v = unxml(&r[..q])?;
        if let Some(e) = a.iter_mut().find(|(k, _)| k == name) { e.1 = v } else { a.push((name.to_string(), v)) }
        // continue after the closing quote
        i = text.len() - r.len() + q + 1;
    }
    Ok(a)
}
pub(crate) fn attr<'a>(a: &'a [(String, String)], k: &str) -> Option<&'a str> { a.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str()) }
pub(crate) fn attr_truthy<'a>(a: &'a [(String, String)], k: &str) -> Option<&'a str> { attr(a, k).filter(|v| !v.is_empty()) }

/// Finds `<Tag` followed by a word boundary at or after `from`.
fn find_tag(s: &str, tag: &str, from: usize) -> Option<usize> {
    let pat = format!("<{tag}");
    let mut f = from;
    while f <= s.len() {
        let i = s[f..].find(&pat)? + f;
        let e = i + pat.len();
        if s[e..].chars().next().is_none_or(|c| !is_word(c)) { return Some(i) }
        f = i + 1;
    }
    None
}
/// Elements like `/<Tag\b([^>]*?)(?:\/>|>([\s\S]*?)<\/Tag>)/g`: (attribute text, body).
pub(crate) fn xml_elements(s: &str, tag: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let close = format!("</{tag}>");
    let mut from = 0;
    while let Some(i) = find_tag(s, tag, from) {
        let ps = i + 1 + tag.len();
        let Some(g) = s[ps..].find('>').map(|x| x + ps) else { break };
        if g > ps && s.as_bytes()[g - 1] == b'/' { out.push((s[ps..g - 1].to_string(), String::new())); from = g + 1; continue }
        if let Some(c) = s[g + 1..].find(&close) {
            out.push((s[ps..g].to_string(), s[g + 1..g + 1 + c].to_string()));
            from = g + 1 + c + close.len();
        } else { from = i + 1 }
    }
    out
}
/// Elements like `/<Tag\b([^>]*?)>([\s\S]*?)<\/Tag>/g`.
pub(crate) fn xml_pairs(s: &str, tag: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let close = format!("</{tag}>");
    let mut from = 0;
    while let Some(i) = find_tag(s, tag, from) {
        let ps = i + 1 + tag.len();
        let Some(g) = s[ps..].find('>').map(|x| x + ps) else { break };
        if let Some(c) = s[g + 1..].find(&close) {
            out.push((s[ps..g].to_string(), s[g + 1..g + 1 + c].to_string()));
            from = g + 1 + c + close.len();
        } else { from = i + 1 }
    }
    out
}
/// Elements like `/<Tag\b([^>]*?)\/?>/g`: the attribute text.
pub(crate) fn xml_empties(s: &str, tag: &str) -> Vec<String> {
    let mut out = vec![];
    let mut from = 0;
    while let Some(i) = find_tag(s, tag, from) {
        let ps = i + 1 + tag.len();
        let Some(g) = s[ps..].find('>').map(|x| x + ps) else { break };
        let e = if g > ps && s.as_bytes()[g - 1] == b'/' { g - 1 } else { g };
        out.push(s[ps..e].to_string());
        from = g + 1;
    }
    out
}

/// Case-insensitive removal of `<open ... </close>` (lazy), as `s.replace(/<open[\s\S]*?<\/close>/gi, '')` does.
fn remove_between(s: &str, open: &str, close: &str) -> String {
    let low = s.to_ascii_lowercase();
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        if low[i..].starts_with(open) {
            if let Some(c) = low[i + open.len()..].find(close) { i = i + open.len() + c + close.len(); continue }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Notes in .dna files are often small rich-text (HTML) documents. Keep only their words.
pub(crate) fn plain_text(v: &str) -> String {
    let t = trim_start_js(v);
    let low = t.to_ascii_lowercase();
    let ok = low.strip_prefix('<').is_some_and(|r| ["html", "body", "p", "span", "div"].iter().any(|w| starts_word(r, w)));
    if !ok { return v.to_string() }
    let s = remove_between(v, "<head", "</head>");
    let s = remove_between(&s, "<style", "</style>");
    // <br\s*\/?>  to a space
    let low = s.to_ascii_lowercase();
    let mut t2 = String::new();
    let mut i = 0;
    while i < s.len() {
        if low[i..].starts_with("<br") {
            let r = trim_start_js(&s[i + 3..]);
            let r2 = r.strip_prefix('/').unwrap_or(r);
            if let Some(rest) = r2.strip_prefix('>') { t2.push(' '); i = s.len() - rest.len(); continue }
        }
        let ch = s[i..].chars().next().unwrap();
        t2.push(ch);
        i += ch.len_utf8();
    }
    // <[^>]*>
    let mut t3 = String::new();
    let mut i = 0;
    while i < t2.len() {
        if t2.as_bytes()[i] == b'<' { if let Some(g) = t2[i..].find('>') { i += g + 1; continue } }
        let ch = t2[i..].chars().next().unwrap();
        t3.push(ch);
        i += ch.len_utf8();
    }
    // one pass, as the JS regex does: a replacement is never looked at again
    let mut t4 = String::new();
    let mut i = 0;
    while i < t3.len() {
        if t3.as_bytes()[i] == b'&' {
            let mut hit = false;
            for (k, rep) in [("nbsp", " "), ("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'")] {
                if t3[i + 1..].starts_with(k) && t3[i + 1 + k.len()..].starts_with(';') { t4.push_str(rep); i += k.len() + 2; hit = true; break }
            }
            if hit { continue }
        }
        let ch = t3[i..].chars().next().unwrap();
        t4.push(ch);
        i += ch.len_utf8();
    }
    t3 = t4;
    js_trim(&collapse_ws(&t3)).to_string()
}
fn collapse_ws(s: &str) -> String {
    let mut out = String::new();
    let mut in_ws = false;
    for c in s.chars() { if is_js_ws(c) { if !in_ws { out.push(' ') } in_ws = true } else { out.push(c); in_ws = false } }
    out
}

/// A `#rrggbb` colour from a SnapGene segment, lower case; white (what SnapGene writes for "no colour") is not a colour.
pub(crate) fn snapgene_color(c: Option<&str>) -> Option<String> {
    let c = c?.trim().to_ascii_lowercase();
    let ok = c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit());
    (ok && c != "#ffffff").then_some(c)
}

/// `rich` also reads what the JavaScript reader leaves out: a feature over the origin, and the colour the file gave a feature.
pub(crate) fn parse_dna_features_opts(xml: &str, n: i64, rich: bool) -> Result<Vec<Feature>, String> {
    let mut features = vec![];
    for (attr_text, body) in xml_elements(xml, "Feature") {
        let a = xml_attrs(&attr_text)?;
        let mut locations: Vec<Part> = vec![];
        let mut seg_color: Option<String> = None;
        for seg in xml_empties(&body, "Segment") {
            let sa = xml_attrs(&seg)?;
            if let Some(t) = attr_truthy(&sa, "type") { if t != "standard" { continue } }
            let range = attr(&sa, "range").unwrap_or("");
            let Some((x, y)) = range.split_once('-').filter(|(x, y)| all_digits(x) && all_digits(y)) else { continue };
            // a segment whose end is before its start runs over the origin of a circle (SnapGene writes it so: "3925-2")
            let (xs, ys) = (num_of(x), num_of(y));
            if rich && ys < xs && ys >= 1 && xs >= 1 && xs <= n {
                locations.push(Part::new(xs - 1, n, 0));
                locations.push(Part::new(0, ys, 0));
                if rich && seg_color.is_none() { seg_color = snapgene_color(attr(&sa, "color")) }
                continue
            }
            let Ok(r) = coords::from_one_based(xs, ys) else { continue };
            if r.to > n { continue }
            locations.push(Part::new(r.from, r.to, 0));
            if rich && seg_color.is_none() { seg_color = snapgene_color(attr(&sa, "color")) }
        }
        if locations.is_empty() { continue }
        let strand = match attr(&a, "directionality") { Some("2") => -1, Some("1") => 1, _ => 0 };
        for l in locations.iter_mut() { l.strand = strand }
        let mut q = Quals::new();
        for (qa, qbody) in xml_pairs(&body, "Q") {
            let qn = attr(&xml_attrs(&qa)?, "name").map(str::to_string);
            let Some(qn) = qn.filter(|s| !s.is_empty()) else { continue };
            for v in xml_empties(&qbody, "V") {
                let va = xml_attrs(&v)?;
                let val = attr(&va, "text").or(attr(&va, "int")).or(attr(&va, "predef"));
                if let Some(val) = val { q.push(&qn, plain_text(val)) }
            }
        }
        let ty = attr_truthy(&a, "type").unwrap_or("misc_feature").to_string();
        let name = attr_truthy(&a, "name").map(str::to_string).unwrap_or_else(|| feature_name(&ty, &q));
        // The name shown in the source program is the one people know the feature by, so the label follows it.
        if let Some(nm) = attr_truthy(&a, "name") { q.set("label", vec![nm.to_string()]) }
        // a colour the file chose for the feature is kept; a feature without one (or white, SnapGene's "none") gets the palette's by type
        let mut f = Feature::new(&ty, &name, strand, locations, q);
        f.color = seg_color;
        features.push(f);
    }
    Ok(features)
}

/// Does the 3′ end of `primer` pair with the DNA where it sits? The site is `[from, to)` on the top strand; for a primer on the top
/// strand its 3′ end is the site's last bases, for one on the bottom strand the site's first bases. Positions wrap round the origin
/// (a site from 2650 to 20 on a 2700 bp circle), which only matters for circular DNA.
pub fn three_prime_pairs(primer: &str, template: &str, from: i64, to: i64, strand: i64) -> bool {
    let t = template.as_bytes();
    let n = t.len() as i64;
    let p = primer.as_bytes();
    let k = 4.min(p.len() as i64);
    if n == 0 || k < 1 { return false }
    let tail: Vec<u8> = p[p.len() - k as usize..].iter().map(|b| b.to_ascii_uppercase()).collect();
    let at = |i: i64| (((i % n) + n) % n) as usize;
    // primers may carry ambiguity codes (N, R, Y ...), so a letter pairs when the template base is one the code allows
    for i in 0..k {
        let code = if strand > 0 { tail[i as usize] } else { tail[(k - 1 - i) as usize] };
        let raw = t[at(if strand > 0 { to - k + i } else { from + i })].to_ascii_uppercase();
        let base = if strand > 0 { raw } else { dna::complement_base(raw) };
        if !dna::matches_code(base, code) { return false }
    }
    true
}

/// The stretch of the top strand a feature covers, whatever order its parts are read in.
fn top_span(locations: &[Part], n: i64) -> (i64, i64) {
    let pieces = loc::physical_parts(locations, n);
    if locations.len() == 1 && locations[0].from > locations[0].to { return (locations[0].from, locations[0].to) }
    let hi = pieces.iter().position(|p| p.to == n && p.from < n);
    let lo = pieces.iter().position(|p| p.from == 0 && p.to > 0);
    if let (Some(h), Some(l)) = (hi, lo) { if h != l && pieces.len() == 2 { return (pieces[h].from, pieces[l].to) } }
    (pieces.iter().map(|p| p.from).min().unwrap_or(0), pieces.iter().map(|p| p.to).max().unwrap_or(0))
}

/// `/primer\s+([ACGTRYSWKMBDHVN]+)(?![A-Za-z])/i`: the letters after the word "primer".
fn primer_letters(note: &str) -> Option<String> {
    let low = note.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find("primer") {
        let s = from + i + 6;
        let r = trim_start_js(&note[s..]);
        if r.len() < note[s..].len() {
            let run: String = r.chars().take_while(|c| "ACGTRYSWKMBDHVNacgtryswkmbdhvn".contains(*c)).collect();
            if !run.is_empty() && !r[run.len()..].chars().next().is_some_and(|c| c.is_ascii_alphabetic()) { return Some(run) }
        }
        from += i + 1;
    }
    None
}

/// A primer feature in a GenBank or EMBL file whose own letters are in its note: when its 3′ end does not pair with the DNA there it is
/// not a place the primer can be extended from, so it is not kept as a primer site. A feature with no direction is read as forward, as
/// GenBank does. A feature in several parts, or one that runs over the origin, is judged at its real 3′ end. Returns the kept and the
/// dropped features.
fn drop_unpaired_primers(features: Vec<Feature>, template: &str, w: &mut Warner) -> (Vec<Feature>, Vec<Feature>) {
    let (mut kept, mut dropped) = (vec![], vec![]);
    for f in features {
        let mut ok = true;
        if f.r#type == "primer_bind" && !f.locations.is_empty() {
            let note = f.qualifiers.first("note").unwrap_or("");
            if let Some(m) = primer_letters(note) {
                if m.len() >= 8 {
                    let (from, to) = top_span(&f.locations, template.len() as i64);
                    ok = three_prime_pairs(&m, template, from, to, if f.strand < 0 { -1 } else { 1 });
                }
            }
        }
        if ok { kept.push(f) } else {
            w.warn("LOC_DROPPED", format!("The primer site \"{}\" was not used because its 3\u{2032} end does not pair with the DNA there; it is kept in the file.", f.name));
            dropped.push(f);
        }
    }
    (kept, dropped)
}

pub(crate) fn parse_dna_primers(xml: &str, n: i64, template: &str) -> Result<Vec<Primer>, String> {
    let mut primers = vec![];
    for (attr_text, body) in xml_elements(xml, "Primer") {
        let a = xml_attrs(&attr_text)?;
        let seq = dna::clean_dna(attr(&a, "sequence").unwrap_or("")).seq;
        let mut binding = vec![];
        for (battr, _) in xml_elements(&body, "BindingSite") {
            let ba = xml_attrs(&battr)?;
            let loc_t = attr(&ba, "location").unwrap_or("");
            let Some((x, y)) = loc_t.split_once('-').filter(|(x, y)| all_digits(x) && all_digits(y)) else { continue };
            let Ok(site) = coords::from_zero_based_inclusive(num_of(x), num_of(y)) else { continue };
            let (from, to) = (site.from, site.to);
            let annealed = match attr_truthy(&ba, "annealedBases") { Some(s) => u16len(s) as f64, None => (to - from) as f64 };
            if to > n || annealed < 12f64.max(0.6 * seq.len() as f64) { continue }   // a weak partial match, not a binding site
            let strand = if attr(&ba, "boundStrand") == Some("1") { -1 } else { 1 };
            // a primer is extended from its 3′ end, so a site where the 3′ end does not pair is not a place it can prime
            if !template.is_empty() && !three_prime_pairs(&seq, template, from, to, strand) { continue }
            binding.push(Binding { from, to, strand });
        }
        primers.push(Primer { name: attr_truthy(&a, "name").unwrap_or("primer").to_string(), seq, binding });
    }
    Ok(primers)
}

/// Reads the legacy `.dna` format.
pub fn read_legacy_dna(bytes: &[u8]) -> Result<Doc, String> { read_legacy_dna_opts(bytes, false) }
/// `rich`: see `parse_dna_features_opts`. SnapGene files (`snapgene::read`) are read rich; the plain reader stays as the JavaScript's.
pub(crate) fn read_legacy_dna_opts(bytes: &[u8], rich: bool) -> Result<Doc, String> {
    if !is_legacy_dna(bytes) {
        let plausible = bytes.len() >= 19 && bytes[0] == PACKET_HEADER && be32(bytes, 1) <= 256;
        return Err(if plausible { "This file is incomplete or damaged." } else { "This is not a readable .dna or .prot file." }.into());
    }
    let (mut pos, mut seq, mut circular, mut features_xml, mut primers_xml, mut protein): (usize, Option<String>, bool, String, String, Option<String>) = (0, None, false, String::new(), String::new(), None);
    while pos + 5 <= bytes.len() {
        let t = bytes[pos];
        let len = be32(bytes, pos + 1) as usize;
        let start = pos + 5;
        let end = start + len;
        if end > bytes.len() { return Err("This file is incomplete or damaged.".into()) }
        let sub = |a: usize, b: usize| -> String { if a >= b { String::new() } else { decode_utf8(&bytes[a..b]) } };
        if t == PACKET_SEQUENCE && seq.is_none() {
            circular = bytes.get(start).map_or(0, |b| b & 1) == 1;
            seq = Some(dna::clean_dna(&sub(start + 1, end)).seq);
        } else if t == PACKET_PROTEIN && protein.is_none() {
            // a protein file: a flag byte, then one letter per residue
            protein = Some(dna::clean_protein(&sub(start + 1, end)));
        } else if t == PACKET_FEATURES { features_xml.push_str(&sub(start, end)) }
        else if t == PACKET_PRIMERS { primers_xml.push_str(&sub(start, end)) }
        pos = end;
    }
    if seq.is_none() && protein.is_none() { return Err("No sequence was found in this file.".into()) }
    let Some(seq) = seq else {
        let protein = protein.unwrap();
        let feats = parse_dna_features_opts(&features_xml, protein.len() as i64, rich)?;
        let mut meta = Meta::default();
        if let Some(s) = feats.iter().find(|f| f.r#type == "source") { meta.source = Some(Source { qualifiers: s.qualifiers.clone(), ..Source::default() }) }
        return Ok(make_doc(DocParts { seq: Some(protein), molecule: Some("protein".into()), circular: false, features: feats.into_iter().filter(|f| f.r#type != "source").collect(), meta, ..DocParts::default() }));
    };
    let all = parse_dna_features_opts(&features_xml, seq.len() as i64, rich)?;
    let mut meta = Meta::default();
    if let Some(s) = all.iter().find(|f| f.r#type == "source") { meta.source = Some(Source { qualifiers: s.qualifiers.clone(), ..Source::default() }) }
    let primers = parse_dna_primers(&primers_xml, seq.len() as i64, &seq)?;
    let mut features: Vec<Feature> = all.into_iter().filter(|f| f.r#type != "source").collect();
    // a primer's binding sites are drawn as primer_bind features, which GenBank also understands
    for p in &primers {
        for b in &p.binding {
            if features.iter().any(|f| f.r#type == "primer_bind" && f.name == p.name && f.locations[0].from == b.from && f.locations[0].to == b.to) { continue }
            let mut q = Quals::new();
            q.set("label", vec![p.name.clone()]);
            q.set("note", vec![format!("primer {}", p.seq)]);
            let mut f = Feature::new("primer_bind", &p.name, b.strand, vec![Part::new(b.from, b.to, b.strand)], q);
            f.color = Some(color_for_type("primer_bind").to_string());
            features.push(f);
        }
    }
    Ok(make_doc(DocParts { seq: Some(seq), circular, features, primers, meta, ..DocParts::default() }))
}

// ───────────────────────── entry point ─────────────────────────

/// What `parse` found: the format and its documents. `format` is `trace` for an `.ab1` file (reported, not turned into a document).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parsed {
    pub format: String,
    pub docs: Vec<Doc>,
}

/// True when some line of `s` (a line starts at the beginning, and after `\n`, `\r`, U+2028 or U+2029) satisfies `f` on the text from there.
fn at_line_starts(s: &str, f: impl Fn(&str) -> bool) -> bool {
    if f(s) { return true }
    for (i, c) in s.char_indices() {
        if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') && f(&s[i + c.len_utf8()..]) { return true }
    }
    false
}

/// Works out the format from the content (the extension only breaks ties) and returns `{ format, docs }`.
/// `molecule` ('DNA' or 'protein') settles a FASTA or plain-text sequence that is too short to tell (see `needs_molecule_answer`).
pub fn parse(file_name: &str, bytes: &[u8], molecule: Option<&str>) -> Result<Parsed, String> {
    // gzip and BGZF: the same file inside, named without the .gz
    if crate::archive::is_gzip(bytes) {
        let inner = crate::archive::gunzip(bytes)?;
        let lower = file_name.to_ascii_lowercase();
        let name = [".gz", ".bgz", ".bgzf"].iter().find(|e| lower.ends_with(**e)).map_or(file_name, |e| &file_name[..file_name.len() - e.len()]);
        return parse(name, &inner, molecule);
    }
    let base: String = match file_name.rfind('.') { Some(i) if i + 1 < file_name.len() => file_name[..i].to_string(), _ => file_name.to_string() };
    let with_name = |mut docs: Vec<Doc>| -> Vec<Doc> {
        if docs.len() == 1 && (docs[0].name.is_empty() || docs[0].name == "Untitled") { docs[0].name = if base.is_empty() { "Untitled".into() } else { base.clone() } }
        docs
    };
    if bytes.len() >= 4 && &bytes[..4] == b"ABIF" || crate::tracefiles::kind(bytes).is_some() { return Ok(Parsed { format: "trace".into(), docs: vec![] }) }
    if crate::snapgene::cookie(bytes).is_some() {
        let mut d = crate::snapgene::read(bytes)?;
        d.name = if base.is_empty() { "Untitled".into() } else { base.clone() };
        return Ok(Parsed { format: "dna".into(), docs: vec![d] });
    }
    let lower_name = file_name.to_ascii_lowercase();
    if (lower_name.ends_with(".xdna") || lower_name.ends_with(".xprt")) && crate::xdna::is_xdna(bytes) {
        let mut d = crate::xdna::read(bytes)?;
        d.name = if base.is_empty() { "Untitled".into() } else { base.clone() };
        return Ok(Parsed { format: "xdna".into(), docs: vec![d] });
    }
    if is_legacy_dna(bytes) {
        let mut d = read_legacy_dna(bytes)?;
        d.name = if base.is_empty() { "Untitled".into() } else { base.clone() };
        return Ok(Parsed { format: "dna".into(), docs: vec![d] });
    }
    if crate::archive::is_zip(bytes) { return crate::interchange::parse_zip(file_name, bytes, molecule) }
    if let Some(m) = crate::interchange::closed_format_error(file_name) { if !bytes.starts_with(b"LOCUS") { return Err(m) } }
    let text = decode_utf8(bytes);
    if text.len() > 40 && head16(&text, 8192).contains(crate::sbol2::NS) && head16(&text, 8192).contains("RDF") {
        let r = crate::sbol2::read(&text)?;
        return Ok(Parsed { format: "sbol2".into(), docs: r.docs });
    }
    if text.len() > 40 && head16(&text, 8192).contains(crate::sbol3::NS) && head16(&text, 8192).contains("RDF") {
        let r = crate::sbol3::read(&text)?;
        return Ok(Parsed { format: "sbol3".into(), docs: r.docs });
    }
    if at_line_starts(&head16(&text, 5000), |r| starts_word(trim_start_js(r), "LOCUS")) {
        let mut docs = parse_genbank(&text);
        if !docs.is_empty() {
            // ApE and Vector NTI write GenBank with private qualifiers. CloneBio's own GenBank files carry the ApE colour qualifiers too
            // (the JS app wrote them, and the parity tests pin the format as "genbank"), so only Vector NTI is named; ApE colours are read either way.
            let format = if crate::ape::is_vnti(&text) { "vnti" } else { "genbank" };
            if crate::ape::is_ape(&text) { crate::ape::normalise_colours(&mut docs) }
            return Ok(Parsed { format: format.into(), docs })
        }
    }
    if at_line_starts(&head16(&text, 3000), |r| r.starts_with("ID   ") && nonws(r[5..].chars().next())) {
        let ext = file_name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        let swiss = !file_name.rsplit('/').next().unwrap_or("").contains('.') || matches!(ext.as_deref(), Some("dat" | "sp" | "swiss" | "uniprot" | "sprot"));
        let docs = parse_embl_with(&text, swiss);
        if !docs.is_empty() { return Ok(Parsed { format: if docs.iter().all(|d| d.molecule == "protein") { "uniprot" } else { "embl" }.into(), docs }) }
    }
    if at_line_starts(&head16(&text, 2000), |r| r.strip_prefix("##gff-version").is_some_and(|x| { let t = trim_start_js(x); t.len() < x.len() && t.starts_with('3') })) {
        let docs = parse_gff3(&text);
        if !docs.is_empty() { return Ok(Parsed { format: "gff3".into(), docs }) }
        return Err("This GFF3 file has no sequence (no ##FASTA section), so there is nothing to open. Open the sequence first and add the annotations to it.".into());
    }
    if trim_start_js(&text).starts_with('>') {
        let docs = parse_fasta(&text, molecule);
        if !docs.is_empty() { return Ok(Parsed { format: "fasta".into(), docs: with_name(docs) }) }
    }
    if let Some(p) = crate::interchange::parse_text_extra(file_name, &text, molecule)? { return Ok(Parsed { format: p.format, docs: with_name(p.docs) }) }
    let lower = file_name.to_ascii_lowercase();
    if [".txt", ".seq", ".text"].iter().any(|e| lower.ends_with(e)) {
        let docs = with_name(parse_plain(&text, &base, molecule));
        if !docs.is_empty() { return Ok(Parsed { format: "text".into(), docs }) }
    }
    Err("CloneBio could not tell what kind of sequence file this is.".into())
}

/// True for a document whose DNA-or-protein reading was only a guess (very short, or unusual letters), so the program can ask.
pub fn needs_molecule_answer(doc: &Doc) -> bool { doc.meta.guess.as_deref() == Some("low") }
/// The same document read again as the person said ('DNA' or 'protein'); only FASTA and plain text have a choice to make.
pub fn reparse_as(file_name: &str, bytes: &[u8], molecule: &str) -> Result<Parsed, String> {
    if molecule != "DNA" && molecule != "protein" { return Err("The molecule must be DNA or protein.".into()) }
    parse(file_name, bytes, Some(molecule))
}
