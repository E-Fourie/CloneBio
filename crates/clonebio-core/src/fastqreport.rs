//! A quality summary of a read file and a per-barcode report of a multiplexed run. Nothing is mapped and nothing is called.
//! Port of `main:app/js/core/fastqreport.js`.
//!
//! Qualities are Phred scores read as Phred+33 (Sanger-style FASTQ; Cock PJA et al. 2010 Nucleic Acids Res 38:1767-1771). Q20 and
//! Q30 are the shares of bases at or above those scores (Phred, Ewing B and Green P 1998, Genome Res 8:186-194). The per-position
//! mean is the arithmetic mean of the Phred scores at that position. Barcodes are matched at the start (or the end) of the read
//! by counting substitutions only (the Hamming distance; no insertions or deletions); N in a read counts as a mismatch.

use crate::numfmt::js_trim;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::align::jsnum;

/// Positions past this are pooled into one mean.
pub const MAX_POSITIONS: usize = 500;
/// The most reads looked at.
pub const MAX_READS: usize = 5_000_000;
/// Lower edges of the length bins (1 to 9, 10 to 19, ...).
const EDGES: [usize; 14] = [1, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000, 100000];
const DEFAULT_MAX_LINE: usize = 1_000_000;

/// An error with a code (and, for a malformed file, the 1-based line).
pub use crate::readers::ReadError as FastqError;

fn err(code: &str, msg: String) -> FastqError { FastqError { code: code.into(), message: msg, line: 0 } }
fn read_err(code: &str, msg: String, line: usize) -> FastqError {
    FastqError { code: code.into(), message: if line > 0 { format!("Line {}: {}", line, msg) } else { msg }, line }
}


// ── reading reads: `readers::fastq_records` ──

pub use crate::readers::FastqRead as Record;

/// The reads of `text`, stopping quietly after `max_records` (a count, possibly fractional, as the JS passes it).
fn read_records(text: &str, max_records: f64) -> crate::readers::FastqRecords<'_> {
    let max = if max_records >= usize::MAX as f64 { usize::MAX } else { max_records.max(0.0) as usize };
    crate::readers::fastq_records(text, crate::readers::ReadOpts { max_records: max, max_line_length: DEFAULT_MAX_LINE, ..Default::default() })
}

// ── the summary of a read file ──

/// One bin of the read-length histogram.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LengthBin { pub label: String, pub count: usize }

/// What the summary reports.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReadSummary {
    pub reads: usize,
    pub bases: usize,
    #[serde(rename = "minLength")]
    pub min_length: Option<usize>,
    #[serde(rename = "maxLength")]
    pub max_length: Option<usize>,
    #[serde(rename = "meanLength")]
    pub mean_length: Option<f64>,
    #[serde(rename = "emptyReads")]
    pub empty_reads: usize,
    #[serde(rename = "lengthBins")]
    pub length_bins: Vec<LengthBin>,
    #[serde(rename = "meanQuality")]
    pub mean_quality: Option<f64>,
    #[serde(rename = "shareQ20")]
    pub share_q20: Option<f64>,
    #[serde(rename = "shareQ30")]
    pub share_q30: Option<f64>,
    pub gc: Option<f64>,
    #[serde(rename = "allNReads")]
    pub all_n_reads: usize,
    #[serde(rename = "perPosition")]
    pub per_position: Vec<f64>,
    #[serde(rename = "positionsPooledAfter")]
    pub positions_pooled_after: Option<usize>,
    #[serde(rename = "meanQualityPooled")]
    pub mean_quality_pooled: Option<f64>,
    pub notes: Vec<String>,
    /// Set by `summarise`: the file had more reads than the limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
}

/// Counters and fixed-size tables only, so memory does not grow with the file.
pub struct Accumulator {
    sum: Vec<f64>, cnt: Vec<f64>, bins: Vec<usize>,
    reads: usize, bases: usize, q20: usize, q30: usize, qsum: f64, gc: usize, acgt: usize, all_n: usize,
    tail_sum: f64, tail_cnt: f64, min_len: usize, max_len: usize, empty: usize,
}

impl Default for Accumulator { fn default() -> Self { Self::new() } }

impl Accumulator {
    pub fn new() -> Self {
        Accumulator { sum: vec![0.0; MAX_POSITIONS], cnt: vec![0.0; MAX_POSITIONS], bins: vec![0; EDGES.len() + 1], reads: 0, bases: 0, q20: 0, q30: 0, qsum: 0.0, gc: 0, acgt: 0, all_n: 0, tail_sum: 0.0, tail_cnt: 0.0, min_len: usize::MAX, max_len: 0, empty: 0 }
    }

    /// Adds one read (its bases and its Phred+33 quality text).
    pub fn add(&mut self, seq: &str, qual: &str) {
        let (s, ql) = (seq.as_bytes(), qual.as_bytes());
        self.reads += 1;
        let n = s.len();
        self.bases += n;
        if n < self.min_len { self.min_len = n }
        if n > self.max_len { self.max_len = n }
        if n == 0 { self.empty += 1 }
        let mut b = 0;
        while b < EDGES.len() && n >= EDGES[b] { b += 1 }
        self.bins[b] += 1;
        let mut nn = 0;
        for i in 0..n {
            // a missing quality character is NaN in the JS (charCodeAt past the end)
            let q = ql.get(i).map_or(f64::NAN, |c| *c as f64 - 33.0);
            let ch = s[i];
            self.qsum += q;
            if q >= 20.0 { self.q20 += 1 }
            if q >= 30.0 { self.q30 += 1 }
            if i < MAX_POSITIONS { self.sum[i] += q; self.cnt[i] += 1.0 } else { self.tail_sum += q; self.tail_cnt += 1.0 }
            if ch == b'G' || ch == b'C' { self.gc += 1; self.acgt += 1 } else if ch == b'A' || ch == b'T' { self.acgt += 1 } else if ch == b'N' { nn += 1 }
        }
        if n > 0 && nn == n { self.all_n += 1 }
    }

    /// The summary so far.
    pub fn result(&self) -> ReadSummary {
        let mut last = MAX_POSITIONS;
        while last > 0 && self.cnt[last - 1] == 0.0 { last -= 1 }
        let labels: Vec<String> = (0..self.bins.len()).map(|i| {
            if i == 0 { "0".to_string() } else if i == EDGES.len() { format!("{} or more", EDGES[EDGES.len() - 1]) } else { format!("{} to {}", EDGES[i - 1], EDGES[i] - 1) }
        }).collect();
        let length_bins = self.bins.iter().enumerate().map(|(i, &c)| (i, LengthBin { label: labels[i].clone(), count: c })).filter(|(i, x)| !(*i == 0 && x.count == 0)).map(|(_, x)| x).collect();
        let (reads, bases) = (self.reads, self.bases);
        let mut notes = vec!["Qualities are read as Phred+33. Nothing was mapped or called; this describes the file only.".to_string()];
        if self.tail_cnt > 0.0 { notes.push(format!("Positions beyond {} are pooled into one mean.", MAX_POSITIONS)) }
        ReadSummary {
            reads, bases,
            min_length: if reads > 0 { Some(self.min_len) } else { None },
            max_length: if reads > 0 { Some(self.max_len) } else { None },
            mean_length: if reads > 0 { Some(bases as f64 / reads as f64) } else { None },
            empty_reads: self.empty, length_bins,
            mean_quality: if bases > 0 { Some(self.qsum / bases as f64) } else { None },
            share_q20: if bases > 0 { Some(self.q20 as f64 / bases as f64) } else { None },
            share_q30: if bases > 0 { Some(self.q30 as f64 / bases as f64) } else { None },
            gc: if self.acgt > 0 { Some(self.gc as f64 / self.acgt as f64) } else { None },
            all_n_reads: self.all_n,
            per_position: (0..last).map(|i| self.sum[i] / self.cnt[i]).collect(),
            positions_pooled_after: if self.tail_cnt > 0.0 { Some(MAX_POSITIONS) } else { None },
            mean_quality_pooled: if self.tail_cnt > 0.0 { Some(self.tail_sum / self.tail_cnt) } else { None },
            notes, truncated: None,
        }
    }
}

/// `(o && o.maxRecords) || MAX_READS`: zero means "not given".
fn limit_of(max_records: Option<f64>) -> f64 { match max_records { Some(x) if x != 0.0 && !x.is_nan() => x, _ => MAX_READS as f64 } }

/// Streams the reads of FASTQ text through the accumulator. `max_records` defaults to 5,000,000.
pub fn summarise(text: &str, max_records: Option<f64>) -> Result<ReadSummary, FastqError> {
    let limit = limit_of(max_records);
    let mut acc = Accumulator::new();
    let (mut n, mut truncated) = (0.0f64, false);
    for r in read_records(text, limit + 1.0) {
        let r = r?;
        n += 1.0;
        if n > limit { truncated = true; break }
        acc.add(&r.seq, &r.qual);
    }
    let mut res = acc.result();
    res.truncated = Some(truncated);
    Ok(res)
}

// ── barcodes ──

/// A barcode: a name and its bases.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Barcode { pub name: String, pub seq: String }

/// One barcode per line as "name,sequence" (or tab, or space); blank lines and lines starting with # are skipped.
pub fn parse_barcodes(text: &str) -> Result<Vec<Barcode>, FastqError> {
    let mut out = Vec::new();
    // split(/\r\n|\r|\n/)
    let mut lines: Vec<&str> = Vec::new();
    let b = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\r' || b[i] == b'\n' {
            lines.push(&text[start..i]);
            if b[i] == b'\r' && i + 1 < b.len() && b[i + 1] == b'\n' { i += 1 }
            start = i + 1;
        }
        i += 1;
    }
    lines.push(&text[start..]);
    for (i, raw) in lines.iter().enumerate() {
        let line = js_trim(raw);
        if line.is_empty() || line.starts_with('#') { continue }
        let f: Vec<&str> = line.split([',', '\t', ' ']).filter(|s| !s.is_empty()).collect();
        if f.len() != 2 { return Err(err("BAD_BARCODE_LINE", format!("Line {}: write one barcode as a name and a sequence, such as bc01,ACGTACGT.", i + 1))) }
        out.push(Barcode { name: f[0].to_string(), seq: f[1].to_uppercase() });
    }
    Ok(out)
}

/// One row of the barcode report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarcodeRow {
    pub name: String,
    pub seq: String,
    pub reads: usize,
    pub share: f64,
    pub bases: usize,
    #[serde(rename = "meanLength")]
    pub mean_length: Option<f64>,
    #[serde(rename = "meanQuality")]
    pub mean_quality: Option<f64>,
}

/// The per-barcode report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarcodeReport {
    pub total: usize,
    #[serde(rename = "where")]
    pub where_: String,
    #[serde(rename = "maxMismatch")]
    pub max_mismatch: usize,
    #[serde(rename = "barcodeLength")]
    pub barcode_length: usize,
    pub truncated: bool,
    pub warnings: Vec<String>,
    pub ambiguous: usize,
    pub unassigned: usize,
    pub rows: Vec<BarcodeRow>,
    pub notes: Vec<String>,
}

/// The options of `barcode_report`.
#[derive(Clone, Debug, Default)]
pub struct BarcodeOpts {
    /// Allowed substitutions, a whole number from 0 to 3 (default 1).
    pub max_mismatch: Option<f64>,
    /// Match at the end of the read instead of the start.
    pub at_end: bool,
    pub max_records: Option<f64>,
}

/// A barcode as the checks see it: how its name reads in a message, whether it has one at all (the JS tests `!b.name`), and its bases.
struct Item { name: String, name_ok: bool, seq: String }

fn items(list: &[Barcode]) -> Vec<Item> { list.iter().map(|b| Item { name: b.name.clone(), name_ok: !b.name.is_empty(), seq: b.seq.clone() }).collect() }

fn validate(list: &[Item], m: usize) -> Result<(usize, Vec<String>), FastqError> {
    if list.is_empty() { return Err(err("NO_BARCODES", "Enter at least one barcode.".into())) }
    let len = list[0].seq.encode_utf16().count();
    if len < 4 { return Err(err("BARCODE_TOO_SHORT", format!("A barcode of {} bases is too short to tell apart; use 4 or more.", len))) }
    let (mut names, mut seqs): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    for b in list {
        if !b.name_ok || b.seq.is_empty() || !b.seq.bytes().all(|c| matches!(c, b'A' | b'C' | b'G' | b'T')) {
            return Err(err("BAD_BARCODE", format!("Barcode \"{}\" must be letters A, C, G and T only.", b.name)));
        }
        if b.seq.len() != len { return Err(err("BARCODE_LENGTH", format!("All barcodes must be the same length ({} bases); \"{}\" has {}.", len, b.name, b.seq.len()))) }
        if names.contains(&b.name.as_str()) { return Err(err("DUPLICATE_BARCODE", format!("The name \"{}\" is used twice.", b.name))) }
        if seqs.contains(&b.seq.as_str()) { return Err(err("DUPLICATE_BARCODE", format!("The sequence of \"{}\" is the same as an earlier barcode.", b.name))) }
        names.push(&b.name); seqs.push(&b.seq);
    }
    let mut warnings = Vec::new();
    for i in 0..list.len() { for j in (i + 1)..list.len() {
        let d = list[i].seq.bytes().zip(list[j].seq.bytes()).filter(|(a, b)| a != b).count();
        if d <= 2 * m {
            warnings.push(format!("{} and {} differ in only {} base{}, so reads between them can be counted as ambiguous at {} allowed mismatch{}.", list[i].name, list[j].name, d, if d == 1 { "" } else { "s" }, m, if m == 1 { "" } else { "es" }));
        }
    } }
    Ok((len, warnings))
}

/// Counts the reads of each barcode, matched at the start (or end) of the read with up to `max_mismatch` substitutions.
/// A read that is equally close to two barcodes is counted as ambiguous.
pub fn barcode_report(text: &str, barcodes: &[Barcode], o: &BarcodeOpts) -> Result<BarcodeReport, FastqError> {
    barcode_report_text(Some(text), &items(barcodes), o)
}

/// As `barcode_report`, with text that may not be text at all (`None`): the checks on the options and barcodes come first,
/// as in the JS, and the missing text is reported when the reading starts.
fn barcode_report_text(text: Option<&str>, barcodes: &[Item], o: &BarcodeOpts) -> Result<BarcodeReport, FastqError> {
    let mm = o.max_mismatch.unwrap_or(1.0);
    if !(mm.is_finite() && mm.fract() == 0.0) || mm < 0.0 || mm > 3.0 { return Err(err("BAD_MISMATCH", "Allowed mismatches is a whole number from 0 to 3.".into())) }
    let m = mm as usize;
    let at_end = o.at_end;
    let (len, warnings) = validate(barcodes, m)?;
    let limit = limit_of(o.max_records);
    let Some(text) = text else { return Err(read_err("NOT_TEXT", "The input is not text.".into(), 0)) };
    struct Row { name: String, seq: Vec<u8>, reads: usize, bases: usize, qsum: f64 }
    let mut rows: Vec<Row> = barcodes.iter().map(|b| Row { name: b.name.clone(), seq: b.seq.as_bytes().to_vec(), reads: 0, bases: 0, qsum: 0.0 }).collect();
    let (mut ambiguous, mut unassigned, mut total, mut truncated) = (0usize, 0usize, 0.0f64, false);
    for r in read_records(text, limit + 1.0) {
        let r = r?;
        total += 1.0;
        if total > limit { total -= 1.0; truncated = true; break }
        let s = r.seq.as_bytes();
        if s.len() < len { unassigned += 1; continue }
        let tag = if !at_end { &s[..len] } else { &s[s.len() - len..] };
        let (mut best, mut tied, mut best_d) = (-1i64, false, m + 1);
        for (i, row) in rows.iter().enumerate() {
            let mut d = 0;
            let mut k = 0;
            while k < len && d <= m { if tag[k] != row.seq[k] { d += 1 } k += 1 }
            if d > m { continue }
            if d < best_d { best_d = d; best = i as i64; tied = false } else if d == best_d { tied = true }
        }
        if best < 0 { unassigned += 1 } else if tied { ambiguous += 1 } else {
            let row = &mut rows[best as usize];
            row.reads += 1;
            row.bases += s.len();
            for c in r.qual.bytes() { row.qsum += c as f64 - 33.0 }
        }
    }
    let total_n = total as usize;
    Ok(BarcodeReport {
        total: total_n, where_: if at_end { "end".into() } else { "start".into() }, max_mismatch: m, barcode_length: len, truncated, warnings, ambiguous, unassigned,
        rows: rows.iter().map(|r| BarcodeRow {
            name: r.name.clone(), seq: String::from_utf8(r.seq.clone()).unwrap(), reads: r.reads,
            share: if total_n > 0 { r.reads as f64 / total } else { 0.0 }, bases: r.bases,
            mean_length: if r.reads > 0 { Some(r.bases as f64 / r.reads as f64) } else { None },
            mean_quality: if r.bases > 0 { Some(r.qsum / r.bases as f64) } else { None },
        }).collect(),
        notes: vec![format!("Barcodes are matched by substitutions only, at the {} of each read; nothing is trimmed, mapped or called.", if at_end { "end" } else { "start" })],
    })
}

/// A CSV cell: quoted, and a leading = + - @ tab or return that is not a plain number is defused with an apostrophe.
fn cell(t: &str) -> String {
    let b = t.as_bytes();
    let formulaic = !b.is_empty() && matches!(b[0], b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r');
    let numeric = {
        let u = t.strip_prefix('-').unwrap_or(t);
        let (int, frac) = match u.split_once('.') { Some((i, f)) => (i, Some(f)), None => (u, None) };
        !int.is_empty() && int.bytes().all(|c| c.is_ascii_digit()) && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|c| c.is_ascii_digit()))
    };
    let t = if formulaic && !numeric { format!("'{}", t) } else { t.to_string() };
    format!("\"{}\"", t.replace('"', "\"\""))
}

/// The report as CSV text.
pub fn barcode_csv(rep: &BarcodeReport) -> String {
    let line = |cells: Vec<String>| cells.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",");
    let mut out = vec![line(["barcode", "sequence", "reads", "share_of_reads", "bases", "mean_length", "mean_quality"].iter().map(|s| s.to_string()).collect())];
    for r in &rep.rows {
        out.push(line(vec![
            r.name.clone(), r.seq.clone(), r.reads.to_string(), jsnum::to_fixed(r.share, 6), r.bases.to_string(),
            r.mean_length.map_or(String::new(), |v| jsnum::to_fixed(v, 2)), r.mean_quality.map_or(String::new(), |v| jsnum::to_fixed(v, 2)),
        ]));
    }
    for (label, n) in [("ambiguous", rep.ambiguous), ("unassigned", rep.unassigned)] {
        out.push(line(vec![label.into(), String::new(), n.to_string(), if rep.total > 0 { jsnum::to_fixed(n as f64 / rep.total as f64, 6) } else { String::new() }, String::new(), String::new(), String::new()]));
    }
    format!("{}\n", out.join("\n"))
}

// ── the worker's message handler ──

fn js_str(v: Option<&Value>) -> String {
    match v { None => "undefined".into(), Some(Value::Null) => "null".into(), Some(Value::String(s)) => s.clone(), Some(Value::Number(n)) => jsnum::to_string(n.as_f64().unwrap_or(f64::NAN)), Some(Value::Bool(b)) => b.to_string(), Some(other) => other.to_string() }
}

/// The message handler of the read-file worker: `{ id, type: 'summary' | 'barcodes', text, barcodes?, options? }` gives
/// `{ id, result }` or `{ id, error, code, line }`. A message that is not an object gives the TypeError the JS gives.
pub fn handle(m: &Value) -> Value {
    let mut out = Map::new();
    let id = m.get("id");
    let fail = |out: &mut Map<String, Value>, id: Option<&Value>, msg: String, code: &str, line: usize| {
        if let Some(id) = id { out.insert("id".into(), id.clone()); }
        out.insert("error".into(), json!(msg)); out.insert("code".into(), json!(code)); out.insert("line".into(), json!(line));
    };
    if m.is_null() {
        out.insert("id".into(), Value::Null);
        out.insert("error".into(), json!("Cannot read properties of null (reading 'type')")); out.insert("code".into(), json!("ERROR")); out.insert("line".into(), json!(0));
        return Value::Object(out);
    }
    let opts = m.get("options").filter(|o| truthy(o));
    let text = m.get("text").and_then(|t| t.as_str());
    let max_records = opts.and_then(|o| o.get("maxRecords")).and_then(|x| x.as_f64());
    let result: Result<Value, FastqError> = match m.get("type").and_then(|t| t.as_str()) {
        Some("summary") => match text {
            Some(t) => summarise(t, max_records).map(|r| serde_json::to_value(r).unwrap()),
            None => Err(read_err("NOT_TEXT", "The input is not text.".into(), 0)),
        },
        Some("barcodes") => {
            let o = opts;
            let mm = match o.and_then(|o| o.get("maxMismatch")) { None => None, Some(Value::Number(n)) => n.as_f64(), Some(_) => Some(f64::NAN) };
            let bo = BarcodeOpts { max_mismatch: mm, at_end: o.and_then(|o| o.get("where")).and_then(|w| w.as_str()) == Some("end"), max_records };
            let list: Vec<Item> = m.get("barcodes").and_then(|b| b.as_array()).map(|a| a.iter().map(|b| {
                let name = b.get("name");
                Item { name: js_str(name), name_ok: name.is_some_and(truthy), seq: js_str(b.get("seq")) }
            }).collect()).unwrap_or_default();
            barcode_report_text(text, &list, &bo).map(|r| serde_json::to_value(r).unwrap())
        }
        _ => {
            if let Some(id) = id { out.insert("id".into(), id.clone()); }
            out.insert("error".into(), json!("Unknown request.")); out.insert("code".into(), json!("BAD_REQUEST"));
            return Value::Object(out);
        }
    };
    match result {
        Ok(r) => { if let Some(id) = id { out.insert("id".into(), id.clone()); } out.insert("result".into(), r); }
        Err(e) => fail(&mut out, id, e.message, &e.code, e.line),
    }
    Value::Object(out)
}

fn truthy(v: &Value) -> bool {
    match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(n) => n.as_f64().is_none_or(|x| x != 0.0 && !x.is_nan()), Value::String(s) => !s.is_empty(), _ => true }
}
