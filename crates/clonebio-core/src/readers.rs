//! Readers for annotation and read files: GTF, BED (3 to 12 columns), VCF 4.x and FASTQ. Port of `main:app/js/core/readers.js`.
//!
//! Positions in GTF and VCF are 1-based and inclusive in the file; in the records returned here GTF start/end stay as written
//! and VCF pos stays as written. BED is 0-based, half open, as written. The feature converters produce CloneBio's own 0-based
//! half-open positions.
//!
//! Parsing reads line by line, refuses lines longer than `max_line_length` (UTF-16 units, as in the JS), stops at `max_records`
//! (`truncated` is then true) and returns a [`ReadError`] with a `code` and the 1-based `line` for anything malformed.
//! The messages are byte-identical to the JS ones.
//!
//! Not ported: the JS `text()` helper accepts a typed array and decodes it, and rejects other types with `NOT_TEXT`; here the input
//! is always `&str` (decode bytes with `String::from_utf8_lossy` first). A GTF attribute named like an `Object.prototype` member
//! (`constructor`, `toString`, `__proto__`...) makes the JS throw a TypeError; this port treats it as an ordinary name.

pub use crate::numfmt::{is_js_space as is_js_ws, js_trim};

use serde::ser::{SerializeMap, Serializer};
use serde::Serialize;

/// The default limits (the JS `DEFAULTS`).
pub const DEFAULTS: ReadOpts = ReadOpts { max_records: 200_000, max_line_length: 1_000_000, max_columns: 20_000 };

/// Reader options: the largest number of records kept, the longest line (UTF-16 units) and the most columns accepted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadOpts {
    pub max_records: usize,
    pub max_line_length: usize,
    pub max_columns: usize,
}
impl Default for ReadOpts {
    fn default() -> Self { DEFAULTS }
}

/// A malformed file: a short `code`, the 1-based `line` (0 when there is none) and a message that already starts with "Line n: ".
#[derive(Debug, Clone, PartialEq)]
pub struct ReadError {
    pub code: String,
    pub message: String,
    pub line: usize,
}
impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.message) }
}
impl std::error::Error for ReadError {}

fn fail(code: &str, msg: &str, line: usize) -> ReadError {
    ReadError { code: code.to_string(), message: if line > 0 { format!("Line {line}: {msg}") } else { msg.to_string() }, line }
}

// ── JS string helpers (shared with fileheader and abif) ──

/// JS `.length`: the number of UTF-16 units.
pub fn u16len(s: &str) -> usize { s.chars().map(|c| c.len_utf16()).sum() }
/// JS `s.slice(0, n)` by UTF-16 units (a pair split in the middle becomes U+FFFD, where JS keeps a lone surrogate).
pub fn slice_u16(s: &str, n: usize) -> String {
    if s.len() <= n { return s.to_string(); }
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}

fn is_uint(s: &str) -> bool { !s.is_empty() && s.len() < 16 && s.bytes().all(|b| b.is_ascii_digit()) }
fn is_num(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || b.len() >= 32 { return false; }
    let mut i = 0;
    if b[i] == b'+' || b[i] == b'-' { i += 1; }
    let digits = |i: &mut usize| { let st = *i; while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } *i - st };
    if i < b.len() && b[i] == b'.' {
        i += 1;
        if digits(&mut i) == 0 { return false; }
    } else {
        if digits(&mut i) == 0 { return false; }
        if i < b.len() && b[i] == b'.' { i += 1; digits(&mut i); }
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') { i += 1; }
        if digits(&mut i) == 0 { return false; }
    }
    i == b.len()
}
fn num(s: &str) -> f64 { s.parse::<f64>().unwrap_or(f64::NAN) }
fn is_seqid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 200 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._*+@|:#=%-".contains(&b))
}
fn check_text(s: &str, n: usize) -> Result<(), ReadError> {
    let mut units = 0;
    for ch in s.chars() {
        if units >= 4096 { break; }
        if ch == '\0' { return Err(fail("BINARY", "a zero byte: this is not a text file.", n)); }
        units += ch.len_utf16();
    }
    Ok(())
}
fn cols(line: &str, max: usize, n: usize) -> Result<Vec<&str>, ReadError> {
    let c: Vec<&str> = line.split('\t').collect();
    if c.len() > max { return Err(fail("TOO_MANY_COLUMNS", &format!("more than {max} columns."), n)); }
    Ok(c)
}

/// Lines one at a time, without splitting the whole input. `\n`, `\r\n` and a lone `\r` all end a line. Yields (text, 1-based number).
struct Lines<'a> {
    t: &'a str,
    p: usize,
    n: usize,
    max_len: usize,
}
impl<'a> Lines<'a> {
    fn new(t: &'a str, max_len: usize) -> Self { Lines { t, p: if t.starts_with('\u{feff}') { 3 } else { 0 }, n: 1, max_len } }
}
impl<'a> Iterator for Lines<'a> {
    type Item = Result<(&'a str, usize), ReadError>;
    fn next(&mut self) -> Option<Self::Item> {
        let b = self.t.as_bytes();
        let len = b.len();
        if self.p >= len { return None; }
        let mut q = self.p;
        while q < len && b[q] != 10 && b[q] != 13 { q += 1; }
        let line = &self.t[self.p..q];
        if q - self.p > self.max_len && u16len(line) > self.max_len {
            self.p = len;
            return Some(Err(fail("LINE_TOO_LONG", &format!("this line is longer than {} characters; it is probably not a text file of this format.", self.max_len), self.n)));
        }
        let n = self.n;
        self.n += 1;
        if q < len && b[q] == 13 && q + 1 < len && b[q + 1] == 10 { q += 1; }
        self.p = q + 1;
        Some(Ok((line, n)))
    }
}

/// An ordered map of name to list of values: GTF attributes. Serialises as a JSON object.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Attrs(pub Vec<(String, Vec<String>)>);
impl Attrs {
    pub fn get(&self, key: &str) -> Option<&Vec<String>> { self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v) }
    /// The first value of `key`, if any.
    pub fn first(&self, key: &str) -> Option<&str> { self.get(key).and_then(|v| v.first()).map(|s| s.as_str()) }
    pub fn push(&mut self, key: &str, val: String) {
        if let Some((_, v)) = self.0.iter_mut().find(|(k, _)| k == key) { v.push(val); } else { self.0.push((key.to_string(), vec![val])); }
    }
    /// Keys in the order JavaScript's `Object.keys` gives them: whole-number names first, ascending, then the rest as inserted.
    pub fn js_key_order(&self) -> Vec<&str> {
        let is_index = |k: &str| !k.is_empty() && k.len() <= 10 && k.bytes().all(|b| b.is_ascii_digit()) && (k == "0" || !k.starts_with('0')) && k.parse::<u64>().map(|v| v < 4294967295).unwrap_or(false);
        let mut ints: Vec<(u64, &str)> = self.0.iter().filter(|(k, _)| is_index(k)).map(|(k, _)| (k.parse().unwrap(), k.as_str())).collect();
        ints.sort();
        let mut out: Vec<&str> = ints.into_iter().map(|x| x.1).collect();
        out.extend(self.0.iter().filter(|(k, _)| !is_index(k)).map(|(k, _)| k.as_str()));
        out
    }
}
impl Serialize for Attrs {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 { m.serialize_entry(k, v)?; }
        m.end()
    }
}

// ── GTF ──

/// One GTF line: columns as written (start and end 1-based, inclusive), score and phase as numbers or null.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GtfRecord {
    pub seqid: String,
    pub source: String,
    #[serde(rename = "type")]
    pub r#type: String,
    pub start: u64,
    pub end: u64,
    pub score: Option<f64>,
    pub strand: String,
    pub phase: Option<u64>,
    pub attributes: Attrs,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GtfResult {
    pub records: Vec<GtfRecord>,
    pub truncated: bool,
    pub warnings: Vec<String>,
}

/// Attributes: `key "value"; key value;` (a repeated key gives a list). Quotes may hold `\"` and `;` inside. `n` is the line number for errors.
pub fn gtf_attributes(s: &str, n: usize) -> Result<Attrs, ReadError> {
    let c: Vec<char> = s.chars().collect();
    let len = c.len();
    let mut out = Attrs::default();
    let mut i = 0;
    while i < len {
        while i < len && (c[i] == ' ' || c[i] == ';' || c[i] == '\t') { i += 1; }
        if i >= len { break; }
        let mut k = i;
        while i < len && c[i] != ' ' && c[i] != '\t' && c[i] != ';' { i += 1; }
        let key: String = c[k..i].iter().collect();
        while i < len && (c[i] == ' ' || c[i] == '\t') { i += 1; }
        let mut val = String::new();
        if i < len && c[i] == '"' {
            i += 1;
            let mut closed = false;
            while i < len {
                if c[i] == '\\' && i + 1 < len { val.push(c[i + 1]); i += 2; continue; }
                if c[i] == '"' { closed = true; i += 1; break; }
                val.push(c[i]);
                i += 1;
            }
            if !closed { return Err(fail("GTF_ATTRIBUTE", "an attribute value starts with a quote that is never closed.", n)); }
        } else {
            k = i;
            while i < len && c[i] != ';' { i += 1; }
            let raw: String = c[k..i].iter().collect();
            val = js_trim(&raw).to_string();
        }
        if key.is_empty() { return Err(fail("GTF_ATTRIBUTE", "an attribute has no name.", n)); }
        if out.0.len() >= 200 && out.get(&key).is_none() { return Err(fail("GTF_ATTRIBUTE", "more than 200 different attributes on one line.", n)); }
        out.push(&key, val);
    }
    Ok(out)
}

/// Reads GTF text into records.
pub fn parse_gtf(t: &str, o: ReadOpts) -> Result<GtfResult, ReadError> {
    let mut records = Vec::new();
    let mut truncated = false;
    for item in Lines::new(t, o.max_line_length) {
        let (line, n) = item?;
        if js_trim(line).is_empty() || line.starts_with('#') { continue; }
        check_text(line, n)?;
        let c = cols(line, o.max_columns, n)?;
        if c.len() < 8 || c.len() > 9 { return Err(fail("GTF_COLUMNS", &format!("a GTF line has 9 tab-separated columns; this one has {}.", c.len()), n)); }
        if !is_seqid(c[0]) { return Err(fail("GTF_SEQID", &format!("the sequence name \"{}\" has characters that are not allowed.", slice_u16(c[0], 40)), n)); }
        if !is_uint(c[3]) || !is_uint(c[4]) { return Err(fail("GTF_POSITION", "start and end must be whole numbers.", n)); }
        let (start, end): (u64, u64) = (c[3].parse().unwrap(), c[4].parse().unwrap());
        if start < 1 { return Err(fail("GTF_POSITION", "positions start at 1.", n)); }
        if end < start { return Err(fail("GTF_POSITION", &format!("the end ({end}) is before the start ({start})."), n)); }
        if c[5] != "." && !is_num(c[5]) { return Err(fail("GTF_SCORE", "the score must be a number or a dot.", n)); }
        if c[6] != "+" && c[6] != "-" && c[6] != "." { return Err(fail("GTF_STRAND", "the strand must be +, - or a dot.", n)); }
        if c[7] != "." && c[7] != "0" && c[7] != "1" && c[7] != "2" { return Err(fail("GTF_FRAME", "the frame must be 0, 1, 2 or a dot.", n)); }
        if c[2] == "CDS" && c[7] == "." { return Err(fail("GTF_FRAME", "a CDS line must give its frame (0, 1 or 2).", n)); }
        if records.len() >= o.max_records { truncated = true; break; }
        records.push(GtfRecord {
            seqid: c[0].to_string(), source: c[1].to_string(), r#type: c[2].to_string(), start, end,
            score: if c[5] == "." { None } else { Some(num(c[5])) }, strand: c[6].to_string(),
            phase: if c[7] == "." { None } else { Some(c[7].parse().unwrap()) },
            attributes: if c.len() > 8 { gtf_attributes(c[8], n)? } else { Attrs::default() },
        });
    }
    Ok(GtfResult { records, truncated, warnings: Vec::new() })
}

// ── BED ──

/// One block of a BED12 line, already moved to sequence positions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BedBlock {
    pub from: u64,
    pub to: u64,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BedRecord {
    pub chrom: String,
    pub start: u64,
    pub end: u64,
    pub name: Option<String>,
    pub score: Option<u64>,
    pub strand: String,
    #[serde(rename = "thickStart")]
    pub thick_start: Option<u64>,
    #[serde(rename = "thickEnd")]
    pub thick_end: Option<u64>,
    pub rgb: Option<Vec<u64>>,
    pub blocks: Option<Vec<BedBlock>>,
    pub columns: usize,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BedResult {
    pub records: Vec<BedRecord>,
    pub header: Vec<String>,
    pub truncated: bool,
}

/// Reads BED text (3 to 9 or 12 columns, tab or space separated).
pub fn parse_bed(t: &str, o: ReadOpts) -> Result<BedResult, ReadError> {
    let (mut records, mut header) = (Vec::new(), Vec::<String>::new());
    let (mut truncated, mut width) = (false, 0usize);
    for item in Lines::new(t, o.max_line_length) {
        let (line, n) = item?;
        if js_trim(line).is_empty() { continue; }
        if line.starts_with('#') || line.starts_with("track") || line.starts_with("browser") {
            if header.len() < 1000 { header.push(line.to_string()); }
            continue;
        }
        check_text(line, n)?;
        let c: Vec<&str> = if line.contains('\t') { line.split('\t').map(js_trim).collect() } else { js_trim(line).split(' ').filter(|s| !s.is_empty()).map(js_trim).collect() };
        if c.len() > o.max_columns { return Err(fail("TOO_MANY_COLUMNS", &format!("more than {} columns.", o.max_columns), n)); }
        if c.len() < 3 || c.len() > 12 { return Err(fail("BED_COLUMNS", &format!("a BED line has 3 to 12 columns; this one has {}.", c.len()), n)); }
        if c.len() == 10 || c.len() == 11 { return Err(fail("BED_COLUMNS", &format!("a BED line with {} columns is not a layout BED defines (use 3 to 9 or 12).", c.len()), n)); }
        if width == 0 { width = c.len(); } else if c.len() != width { return Err(fail("BED_COLUMNS", &format!("this line has {} columns but the lines before it had {}.", c.len(), width), n)); }
        if !is_seqid(c[0]) { return Err(fail("BED_SEQID", &format!("the sequence name \"{}\" has characters that are not allowed.", slice_u16(c[0], 40)), n)); }
        if !is_uint(c[1]) || !is_uint(c[2]) { return Err(fail("BED_POSITION", "start and end must be whole numbers (0-based start).", n)); }
        let (start, end): (u64, u64) = (c[1].parse().unwrap(), c[2].parse().unwrap());
        if end < start { return Err(fail("BED_POSITION", &format!("the end ({end}) is before the start ({start})."), n)); }
        let mut r = BedRecord { chrom: c[0].to_string(), start, end, name: if c.len() > 3 { Some(c[3].to_string()) } else { None }, score: None, strand: ".".to_string(), thick_start: None, thick_end: None, rgb: None, blocks: None, columns: c.len() };
        if c.len() > 4 {
            if !is_uint(c[4]) || c[4].parse::<u64>().unwrap() > 1000 { return Err(fail("BED_SCORE", "the score must be a whole number from 0 to 1000.", n)); }
            r.score = Some(c[4].parse().unwrap());
        }
        if c.len() > 5 {
            if c[5] != "+" && c[5] != "-" && c[5] != "." { return Err(fail("BED_STRAND", "the strand must be +, - or a dot.", n)); }
            r.strand = c[5].to_string();
        }
        if c.len() > 7 {
            if !is_uint(c[6]) || !is_uint(c[7]) { return Err(fail("BED_THICK", "thickStart and thickEnd must be whole numbers.", n)); }
            let (ts, te): (u64, u64) = (c[6].parse().unwrap(), c[7].parse().unwrap());
            r.thick_start = Some(ts);
            r.thick_end = Some(te);
            if ts > te || ts < start || te > end { return Err(fail("BED_THICK", "the thick part must lie inside the feature.", n)); }
        }
        if c.len() > 8 && c[8] != "0" && c[8] != "." {
            let p: Vec<&str> = c[8].split(',').collect();
            if p.len() != 3 || p.iter().any(|x| !is_uint(x) || x.parse::<u64>().unwrap() > 255) { return Err(fail("BED_RGB", "itemRgb must be 0 or three numbers from 0 to 255.", n)); }
            r.rgb = Some(p.iter().map(|x| x.parse().unwrap()).collect());
        }
        if c.len() == 12 {
            if !is_uint(c[9]) || c[9].parse::<u64>().unwrap() < 1 || c[9].parse::<u64>().unwrap() > 100000 { return Err(fail("BED_BLOCKS", "blockCount must be a whole number from 1 to 100000.", n)); }
            let count: usize = c[9].parse().unwrap();
            let strip = |s: &'_ str| -> Vec<String> { s.strip_suffix(',').unwrap_or(s).split(',').map(|x| x.to_string()).collect() };
            let (sizes, starts) = (strip(c[10]), strip(c[11]));
            if sizes.len() != count || starts.len() != count { return Err(fail("BED_BLOCKS", &format!("blockCount is {} but there are {} sizes and {} starts.", count, sizes.len(), starts.len()), n)); }
            if !sizes.iter().all(|x| is_uint(x)) || !starts.iter().all(|x| is_uint(x)) { return Err(fail("BED_BLOCKS", "block sizes and starts must be whole numbers.", n)); }
            let mut blocks = Vec::new();
            let mut prev_end = 0u64;
            for i in 0..count {
                let (s, z): (u64, u64) = (starts[i].parse().unwrap(), sizes[i].parse().unwrap());
                if z < 1 { return Err(fail("BED_BLOCKS", "a block must be at least 1 base long.", n)); }
                if i == 0 && s != 0 { return Err(fail("BED_BLOCKS", "the first block must start at 0.", n)); }
                if i > 0 && s < prev_end { return Err(fail("BED_BLOCKS", "blocks must be in order and must not overlap.", n)); }
                blocks.push(BedBlock { from: start + s, to: start + s + z });
                prev_end = s + z;
            }
            if prev_end != end - start { return Err(fail("BED_BLOCKS", "the last block must end at the end of the feature.", n)); }
            r.blocks = Some(blocks);
        }
        if records.len() >= o.max_records { truncated = true; break; }
        records.push(r);
    }
    Ok(BedResult { records, header, truncated })
}

// ── VCF ──

/// An ALT allele: its text and kind (`sequence`, `symbolic`, `breakend`, `deleted` or `none`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VcfAlt {
    pub text: String,
    pub kind: String,
}
/// An INFO value: a flag (`true`) or text.
#[derive(Debug, Clone, PartialEq)]
pub enum InfoValue {
    Flag,
    Text(String),
}
/// INFO as an ordered map; serialises as a JSON object with `true` or a string per key.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Info(pub Vec<(String, InfoValue)>);
impl Info {
    pub fn get(&self, key: &str) -> Option<&InfoValue> { self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v) }
}
impl Serialize for Info {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            match v { InfoValue::Flag => m.serialize_entry(k, &true)?, InfoValue::Text(t) => m.serialize_entry(k, t)? }
        }
        m.end()
    }
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VcfRecord {
    pub chrom: String,
    pub pos: u64,
    pub id: Vec<String>,
    #[serde(rename = "ref")]
    pub r#ref: String,
    pub alt: Vec<VcfAlt>,
    pub qual: Option<f64>,
    pub filter: Option<Vec<String>>,
    pub info: Info,
    pub format: Option<Vec<String>>,
    pub calls: Vec<Vec<String>>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VcfResult {
    pub version: String,
    pub meta: Vec<String>,
    pub samples: Vec<String>,
    pub records: Vec<VcfRecord>,
    pub truncated: bool,
}

fn is_bases(s: &str) -> bool { !s.is_empty() && s.bytes().all(|b| b"ACGTNacgtn".contains(&b)) }
fn pct_decode(s: &str) -> String {
    if !s.contains('%') { return s.to_string(); }
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut start = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            out.push_str(&s[start..i]);
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap() as char);
            i += 3;
            start = i;
        } else { i += 1; }
    }
    out.push_str(&s[start..]);
    out
}
fn vcf_alt(a: &str, n: usize) -> Result<VcfAlt, ReadError> {
    if a == "*" || a == "." { return Ok(VcfAlt { text: a.to_string(), kind: if a == "*" { "deleted" } else { "none" }.to_string() }); }
    if is_bases(a) { return Ok(VcfAlt { text: a.to_ascii_uppercase(), kind: "sequence".to_string() }); }
    let ch: Vec<char> = a.chars().collect();
    if ch.len() > 2 && ch[0] == '<' && ch[ch.len() - 1] == '>' && !a.contains(',') && !a[1..].contains('<') {
        return Ok(VcfAlt { text: a.to_string(), kind: "symbolic".to_string() });
    }
    if a.contains('[') || a.contains(']') {
        if u16len(a) < 5 || u16len(a) > 4096 || a.chars().any(|c| !(c.is_ascii_alphanumeric() || ":[]<>._*|-".contains(c))) {
            return Err(fail("VCF_ALT", "a breakend ALT allele is malformed.", n));
        }
        return Ok(VcfAlt { text: a.to_string(), kind: "breakend".to_string() });
    }
    Err(fail("VCF_ALT", &format!("the ALT allele \"{}\" is not a base string, a symbolic allele, a breakend or * .", slice_u16(a, 40)), n))
}

/// Reads VCF 4.0 to 4.3 text.
pub fn parse_vcf(t: &str, o: ReadOpts) -> Result<VcfResult, ReadError> {
    let (mut records, mut meta) = (Vec::new(), Vec::<String>::new());
    let mut samples: Vec<String> = Vec::new();
    let mut version = String::new();
    let (mut header, mut truncated, mut first) = (false, false, true);
    for item in Lines::new(t, o.max_line_length) {
        let (line, n) = item?;
        if first {
            first = false;
            if !line.starts_with("##fileformat=VCFv") { return Err(fail("VCF_VERSION", "a VCF file starts with a ##fileformat=VCFv4.x line.", n)); }
            version = js_trim(&line["##fileformat=VCFv".len()..]).to_string();
            let vb = version.as_bytes();
            if !(vb.len() == 3 && vb[0] == b'4' && vb[1] == b'.' && (b'0'..=b'3').contains(&vb[2])) {
                return Err(fail("VCF_VERSION", &format!("VCF version \"{}\" is not supported (4.0 to 4.3 are).", slice_u16(&version, 20)), n));
            }
        }
        if js_trim(line).is_empty() { continue; }
        check_text(line, n)?;
        if line.starts_with("##") { if meta.len() < 100000 { meta.push(line.to_string()); } continue; }
        if line.starts_with('#') {
            let c = cols(line, o.max_columns, n)?;
            let fixed = ["#CHROM", "POS", "ID", "REF", "ALT", "QUAL", "FILTER", "INFO"];
            if c.len() < 8 || fixed.iter().enumerate().any(|(i, x)| c[i] != *x) { return Err(fail("VCF_HEADER", "the column header line must start #CHROM, POS, ID, REF, ALT, QUAL, FILTER, INFO.", n)); }
            if c.len() == 9 { return Err(fail("VCF_HEADER", "a FORMAT column needs at least one sample column after it.", n)); }
            if c.len() > 9 && c[8] != "FORMAT" { return Err(fail("VCF_HEADER", "the ninth column must be FORMAT.", n)); }
            samples = c[9.min(c.len())..].iter().map(|s| s.to_string()).collect();
            header = true;
            continue;
        }
        if !header { return Err(fail("VCF_HEADER", "a data line comes before the #CHROM header line.", n)); }
        let c = cols(line, o.max_columns, n)?;
        if c.len() != 8 && c.len() != 9 + samples.len() {
            return Err(fail("VCF_COLUMNS", &format!("this line has {} columns; the header promises {}.", c.len(), if samples.is_empty() { 8 } else { 9 + samples.len() }), n));
        }
        if c[0].is_empty() || c[0].chars().any(|ch| is_js_ws(ch) || ch == ':' || ch == '<' || ch == '>') || u16len(c[0]) > 200 { return Err(fail("VCF_CHROM", "the CHROM value is not allowed.", n)); }
        if !is_uint(c[1]) { return Err(fail("VCF_POS", "POS must be a whole number.", n)); }
        if !is_bases(c[3]) { return Err(fail("VCF_REF", "REF must be one or more of A, C, G, T, N.", n)); }
        let mut alt = Vec::new();
        for a in c[4].split(',') { alt.push(vcf_alt(a, n)?); }
        if c[5] != "." && !is_num(c[5]) { return Err(fail("VCF_QUAL", "QUAL must be a number or a dot.", n)); }
        let mut info = Info::default();
        if c[7] != "." {
            for kv in c[7].split(';') {
                if kv.is_empty() { continue; }
                let e = kv.find('=');
                let k = match e { None => kv, Some(e) => &kv[..e] };
                if k.is_empty() || k.chars().any(|ch| is_js_ws(ch) || ch == '=') { return Err(fail("VCF_INFO", "an INFO key is empty or has a space.", n)); }
                let v = match e { None => InfoValue::Flag, Some(e) => InfoValue::Text(pct_decode(&kv[e + 1..])) };
                if let Some(slot) = info.0.iter_mut().find(|(kk, _)| kk == k) { slot.1 = v; } else { info.0.push((k.to_string(), v)); }
            }
        }
        let mut r = VcfRecord {
            chrom: c[0].to_string(), pos: c[1].parse().unwrap(), id: if c[2] == "." { vec![] } else { c[2].split(';').map(|s| s.to_string()).collect() },
            r#ref: c[3].to_ascii_uppercase(), alt, qual: if c[5] == "." { None } else { Some(num(c[5])) },
            filter: if c[6] == "." { None } else { Some(c[6].split(';').map(|s| s.to_string()).collect()) }, info, format: None, calls: vec![],
        };
        if c.len() > 8 {
            r.format = Some(c[8].split(':').map(|s| s.to_string()).collect());
            r.calls = c[9..].iter().map(|s| s.split(':').map(|x| x.to_string()).collect()).collect();
        }
        if records.len() >= o.max_records { truncated = true; break; }
        records.push(r);
    }
    if first { return Err(fail("VCF_VERSION", "the file is empty.", 0)); }
    Ok(VcfResult { version, meta, samples, records, truncated })
}

// ── FASTQ ──

/// One read: name, the rest of the header line, upper-case bases, quality characters and the line of its header.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FastqRead {
    pub name: String,
    pub description: String,
    pub seq: String,
    pub qual: String,
    pub line: usize,
}

/// Reads one record at a time (nothing is kept); the error comes out when the JS would throw it, and the iterator ends after it.
pub struct FastqRecords<'a> {
    lines: Lines<'a>,
    max_records: usize,
    state: u8,
    name: String,
    desc: String,
    seq: String,
    count: usize,
    start_line: usize,
    done: bool,
}
/// The generator `fastqRecords(text, opts)`.
pub fn fastq_records(t: &str, o: ReadOpts) -> FastqRecords<'_> {
    FastqRecords { lines: Lines::new(t, o.max_line_length), max_records: o.max_records, state: 0, name: String::new(), desc: String::new(), seq: String::new(), count: 0, start_line: 0, done: false }
}
impl<'a> Iterator for FastqRecords<'a> {
    type Item = Result<FastqRead, ReadError>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.done { return None; }
        loop {
            let (line, n) = match self.lines.next() {
                None => {
                    self.done = true;
                    if self.state != 0 { return Some(Err(fail("FASTQ_TRUNCATED", &format!("the file ends in the middle of read \"{}\".", slice_u16(&self.name, 40)), self.start_line))); }
                    return None;
                }
                Some(Err(e)) => { self.done = true; return Some(Err(e)); }
                Some(Ok(x)) => x,
            };
            macro_rules! bail { ($c:expr, $m:expr) => {{ self.done = true; return Some(Err(fail($c, &$m, n))); }}; }
            match self.state {
                0 => {
                    if js_trim(line).is_empty() { continue; }
                    if !line.starts_with('@') { bail!("FASTQ_HEADER", "a read must start with a line beginning @.".to_string()); }
                    let h = &line[1..];
                    let sp = h.find([' ', '\t']);
                    self.name = match sp { None => h, Some(i) => &h[..i] }.to_string();
                    self.desc = match sp { None => String::new(), Some(i) => js_trim(&h[i + 1..]).to_string() };
                    if self.name.is_empty() { bail!("FASTQ_HEADER", "a read has no name after the @.".to_string()); }
                    self.start_line = n;
                    self.state = 1;
                }
                1 => {
                    if !line.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-' || b == b'.' || b == b'*') {
                        bail!("FASTQ_SEQUENCE", format!("the sequence of read \"{}\" has a character that is not a letter.", slice_u16(&self.name, 40)));
                    }
                    self.seq = line.to_string();
                    self.state = 2;
                }
                2 => {
                    if !line.starts_with('+') { bail!("FASTQ_SEPARATOR", "the third line of a read must begin with +.".to_string()); }
                    let again = js_trim(&line[1..]);
                    if !again.is_empty() && again.split([' ', '\t']).next().unwrap() != self.name {
                        bail!("FASTQ_SEPARATOR", format!("the name after + ({}) is not the read name.", slice_u16(again, 40)));
                    }
                    self.state = 3;
                }
                _ => {
                    if u16len(line) != self.seq.len() {
                        bail!("FASTQ_LENGTH", format!("read \"{}\" has {} bases but {} quality characters.", slice_u16(&self.name, 40), self.seq.len(), u16len(line)));
                    }
                    if !line.bytes().all(|b| (33..=126).contains(&b)) { bail!("FASTQ_QUALITY", "a quality character is outside the printable range (! to ~).".to_string()); }
                    self.count += 1;
                    if self.count > self.max_records { self.done = true; return None; }
                    self.state = 0;
                    return Some(Ok(FastqRead { name: self.name.clone(), description: self.desc.clone(), seq: self.seq.to_ascii_uppercase(), qual: line.to_string(), line: self.start_line }));
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FastqResult {
    pub records: Vec<FastqRead>,
    pub truncated: bool,
}
/// The reads collected, up to `max_records` (`truncated` when there were more).
pub fn parse_fastq(t: &str, o: ReadOpts) -> Result<FastqResult, ReadError> {
    let mut records = Vec::new();
    let inner = ReadOpts { max_records: o.max_records.saturating_add(1), ..o };
    for r in fastq_records(t, inner) {
        let r = r?;
        if records.len() >= o.max_records { return Ok(FastqResult { records, truncated: true }); }
        records.push(r);
    }
    Ok(FastqResult { records, truncated: false })
}

/// Counts and averages over a whole file with memory that does not grow with the file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FastqSummary {
    pub reads: u64,
    pub bases: u64,
    #[serde(rename = "minLength")]
    pub min_length: u64,
    #[serde(rename = "maxLength")]
    pub max_length: u64,
    #[serde(rename = "meanLength")]
    pub mean_length: f64,
    #[serde(rename = "meanQuality")]
    pub mean_quality: f64,
    pub gc: f64,
    #[serde(rename = "lowestQualityChar")]
    pub lowest_quality_char: String,
    #[serde(rename = "highestQualityChar")]
    pub highest_quality_char: String,
}
/// Summary of every read (the record limit is ignored, as in the JS).
pub fn fastq_summary(t: &str, o: ReadOpts) -> Result<FastqSummary, ReadError> {
    let (mut reads, mut bases, mut min_l, mut max_l, mut qsum, mut gc) = (0u64, 0u64, u64::MAX, 0u64, 0u64, 0u64);
    let (mut lo, mut hi) = (127u8, 0u8);
    for r in fastq_records(t, ReadOpts { max_records: usize::MAX, ..o }) {
        let r = r?;
        reads += 1;
        let l = r.seq.len() as u64;
        bases += l;
        min_l = min_l.min(l);
        max_l = max_l.max(l);
        for (q, b) in r.qual.bytes().zip(r.seq.bytes()) {
            qsum += (q - 33) as u64;
            lo = lo.min(q);
            hi = hi.max(q);
            if b == b'G' || b == b'C' { gc += 1; }
        }
    }
    Ok(FastqSummary {
        reads, bases, min_length: if reads > 0 { min_l } else { 0 }, max_length: max_l,
        mean_length: if reads > 0 { bases as f64 / reads as f64 } else { 0.0 },
        mean_quality: if bases > 0 { qsum as f64 / bases as f64 } else { 0.0 },
        gc: if bases > 0 { gc as f64 / bases as f64 } else { 0.0 },
        lowest_quality_char: if reads > 0 { (lo as char).to_string() } else { String::new() },
        highest_quality_char: if reads > 0 { (hi as char).to_string() } else { String::new() },
    })
}

// ── to document features ──

/// One part of a feature as the converters make it (positions 0-based, half open).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FeaturePart {
    pub from: i64,
    pub to: i64,
    pub strand: i64,
}
/// A feature as `gtfToFeatures`, `bedToFeatures` and `vcfToFeatures` make it. Same JSON as the JS object (`id` is `r1`, `r2`, ...).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReaderFeature {
    pub id: String,
    #[serde(rename = "type")]
    pub r#type: String,
    pub name: String,
    pub strand: i64,
    pub locations: Vec<FeaturePart>,
    pub qualifiers: Attrs,
    pub color: Option<String>,
}
/// The shared feature type of the document model (`formats::Feature`); the fields map one to one, in the same order.
impl From<ReaderFeature> for crate::formats::Feature {
    fn from(f: ReaderFeature) -> Self {
        serde_json::from_value(serde_json::to_value(&f).expect("a reader feature is plain data")).expect("a reader feature has the shape of a feature")
    }
}

/// The features made, and the records that could not be used (past the end of the sequence, or an allele that is not a base string).
#[derive(Debug, Clone, PartialEq)]
pub struct Converted<R> {
    pub features: Vec<ReaderFeature>,
    pub skipped: Vec<R>,
}
impl<R: Serialize> Serialize for Converted<R> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(2))?;
        m.serialize_entry("features", &self.features)?;
        m.serialize_entry("skipped", &self.skipped)?;
        m.end()
    }
}

/// `mk`: the JS keeps a module-level counter for the ids; here the caller owns it (start at 0).
fn mk(counter: &mut u64, r#type: &str, name: String, locations: Vec<FeaturePart>, strand: i64, qualifiers: Attrs) -> ReaderFeature {
    *counter += 1;
    ReaderFeature { id: format!("r{counter}"), r#type: r#type.to_string(), name, strand, locations, qualifiers, color: None }
}
fn strand_of(c: &str) -> i64 { match c { "-" => -1, "+" => 1, _ => 0 } }
fn nz(strand: i64) -> i64 { if strand == 0 { 1 } else { strand } }

/// GTF records on `seqid` (all when empty) become features: exon and CDS lines of one transcript are joined into one feature each, in
/// reading order along the transcript; other lines become one feature each. `seq_length` skips (does not clip) lines past the end.
pub fn gtf_to_features(records: &[GtfRecord], seqid: &str, seq_length: Option<u64>, counter: &mut u64) -> Converted<GtfRecord> {
    struct Group { key: String, r#type: String, strand: i64, q: Attrs, parts: Vec<FeaturePart>, name: String }
    let (mut out, mut skipped, mut groups): (Vec<ReaderFeature>, Vec<GtfRecord>, Vec<Group>) = (vec![], vec![], vec![]);
    for r in records {
        if !seqid.is_empty() && r.seqid != seqid { continue; }
        if seq_length.is_some_and(|n| r.end > n) { skipped.push(r.clone()); continue; }
        let strand = strand_of(&r.strand);
        let tid = r.attributes.first("transcript_id").filter(|t| !t.is_empty());
        let mut q = Attrs::default();
        for k in r.attributes.js_key_order() { q.0.push((k.to_string(), r.attributes.get(k).unwrap().clone())); }
        let part = FeaturePart { from: r.start as i64 - 1, to: r.end as i64, strand: nz(strand) };
        if (r.r#type == "exon" || r.r#type == "CDS") && tid.is_some() {
            let tid = tid.unwrap();
            let key = format!("{}\0{}", r.r#type, tid);
            if !groups.iter().any(|g| g.key == key) {
                let name = ["gene_name", "gene_id"].iter().find_map(|k| r.attributes.get(k)).map(|v| v[0].clone()).unwrap_or_else(|| tid.to_string());
                groups.push(Group { key: key.clone(), r#type: r.r#type.clone(), strand, q, parts: vec![], name });
            }
            groups.iter_mut().find(|g| g.key == key).unwrap().parts.push(part);
        } else {
            let name = ["gene_name", "gene_id", "transcript_id"].iter().find_map(|k| r.attributes.get(k)).map(|v| v[0].clone()).unwrap_or_else(|| r.r#type.clone());
            out.push(mk(counter, &r.r#type, name, vec![part], strand, q));
        }
    }
    for mut g in groups {
        g.parts.sort_by_key(|p| p.from);
        if g.strand == -1 { g.parts.reverse(); }
        out.push(mk(counter, &g.r#type, g.name, g.parts, g.strand, g.q));
    }
    Converted { features: out, skipped }
}

/// BED records on `chrom` (all when empty) become `misc_feature`s; blocks become parts, a score a note, an item colour a `#rrggbb` colour.
pub fn bed_to_features(records: &[BedRecord], chrom: &str, seq_length: Option<u64>, counter: &mut u64) -> Converted<BedRecord> {
    let (mut out, mut skipped) = (vec![], vec![]);
    for r in records {
        if !chrom.is_empty() && r.chrom != chrom { continue; }
        if seq_length.is_some_and(|n| r.end > n) { skipped.push(r.clone()); continue; }
        let strand = strand_of(&r.strand);
        let mut parts: Vec<FeaturePart> = match &r.blocks {
            Some(b) => b.iter().map(|b| FeaturePart { from: b.from as i64, to: b.to as i64, strand: nz(strand) }).collect(),
            None => vec![FeaturePart { from: r.start as i64, to: r.end as i64, strand: nz(strand) }],
        };
        if strand == -1 { parts.reverse(); }
        let name = match &r.name { Some(n) if !n.is_empty() => n.clone(), _ => "BED feature".to_string() };
        let mut f = mk(counter, "misc_feature", name, parts, strand, Attrs::default());
        if let Some(sc) = r.score { f.qualifiers.push("note", format!("BED score {sc}")); }
        if let Some(rgb) = &r.rgb { f.color = Some(format!("#{}", rgb.iter().map(|x| format!("{x:02x}")).collect::<String>())); }
        out.push(f);
    }
    Converted { features: out, skipped }
}

/// One `variation` feature per sequence allele of each VCF record: from POS over the length of REF, with the change in a note.
pub fn vcf_to_features(records: &[VcfRecord], chrom: &str, seq_length: Option<u64>, counter: &mut u64) -> Converted<VcfRecord> {
    let (mut out, mut skipped) = (vec![], vec![]);
    for r in records {
        if !chrom.is_empty() && r.chrom != chrom { continue; }
        if seq_length.is_some_and(|n| r.pos - 1 + r.r#ref.len() as u64 > n) { skipped.push(r.clone()); continue; }
        for a in &r.alt {
            if a.kind != "sequence" { skipped.push(r.clone()); continue; }
            let name = if r.id.is_empty() { format!("{}>{}", r.r#ref, a.text) } else { r.id[0].clone() };
            let filter = match &r.filter { Some(f) if f.join(";") != "PASS" => format!(" (filter {})", f.join(";")), _ => String::new() };
            let mut q = Attrs::default();
            q.push("note", format!("{} to {}{}", r.r#ref, a.text, filter));
            let p = FeaturePart { from: r.pos as i64 - 1, to: (r.pos - 1 + r.r#ref.len() as u64) as i64, strand: 1 };
            out.push(mk(counter, "variation", name, vec![p], 1, q));
        }
    }
    Converted { features: out, skipped }
}

#[cfg(test)]
mod feature_conversion {
    use super::*;

    #[test]
    fn a_reader_feature_becomes_a_document_feature_with_the_same_json() {
        let mut q = Attrs::default();
        q.push("gene_id", "g1".into());
        q.push("10", "ten".into());
        q.push("note", "a".into());
        q.push("note", "b".into());
        let mut counter = 0;
        let f = mk(&mut counter, "exon", "n".into(), vec![FeaturePart { from: 1, to: 9, strand: -1 }], -1, q);
        let want = serde_json::to_value(&f).unwrap();
        let shared: crate::formats::Feature = f.into();
        assert_eq!(serde_json::to_value(&shared).unwrap(), want);
        assert_eq!(shared.qualifiers.get("note"), Some(&vec!["a".to_string(), "b".to_string()]));
    }
}
