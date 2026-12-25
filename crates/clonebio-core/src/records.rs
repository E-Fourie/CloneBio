//! Files with many records, and windows onto long sequences. Port of `main:app/js/core/records.js`.
//!
//!   - [`scan`] lists the records of a GenBank (LOCUS), EMBL (ID) or FASTA (>) file by their record-start lines, in one pass
//!     and without parsing features. `start` and `end` are offsets into the text counted in UTF-16 units (as JS counts them).
//!   - [`read`] parses only one record (its slice of the text); the parser itself is passed in, since reading formats is
//!     another module.
//!   - [`window_of`] cuts a window onto a long sequence: a new document whose name says where it came from, with the features
//!     that touch the window cut at its edges (a cut end is marked in a qualifier so that nothing reads it as a whole feature).
//!   - [`window_list`] gives consecutive windows that cover a sequence.

use serde::Serialize;
use serde_json::{Map, Number, Value};

use crate::edit::{js_is_whitespace, u16_len, u16_slice, Document, Feature, Location};

pub const MAX_RECORDS: usize = 1_000_000;

/// One record found by [`scan`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Record {
    pub index: usize,
    pub name: String,
    /// The number of bases the record says it has (GenBank, EMBL) or that its lines hold (FASTA).
    pub length: Number,
    pub start: usize,
    pub end: usize,
}

/// What [`scan`] found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scan { pub format: Option<String>, pub records: Vec<Record>, pub truncated: bool }

/// A JS number as a JSON number: whole values stay whole.
pub fn js_number(x: f64) -> Number {
    if x.fract() == 0.0 && x.abs() < 1e15 { Number::from(x as i64) } else { Number::from_f64(x).unwrap_or_else(|| Number::from(0)) }
}

/// `Number(text)` for the plain cases a file header holds: decimal, exponent, hex/octal/binary, Infinity; NaN otherwise.
pub fn js_to_number(text: &str) -> f64 {
    let t: &str = text.trim_matches(js_is_whitespace);
    if t.is_empty() { return 0.0 }
    let (sign, body) = match t.as_bytes()[0] { b'-' => (-1.0, &t[1..]), b'+' => (1.0, &t[1..]), _ => (1.0, t) };
    if body == "Infinity" { return sign * f64::INFINITY }
    if t.len() == body.len() {
        for (p, radix) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
            if let Some(d) = body.strip_prefix(p) {
                return if !d.is_empty() && d.chars().all(|c| c.is_digit(radix)) { d.chars().fold(0.0, |a, c| a * radix as f64 + c.to_digit(radix).unwrap() as f64) } else { f64::NAN };
            }
        }
    }
    // [digits][.digits][e[+-]digits] with at least one digit in the mantissa
    let b = body.as_bytes();
    let (mut i, mut digits) = (0, 0);
    while i < b.len() && b[i].is_ascii_digit() { i += 1; digits += 1 }
    if i < b.len() && b[i] == b'.' { i += 1; while i < b.len() && b[i].is_ascii_digit() { i += 1; digits += 1 } }
    if digits == 0 { return f64::NAN }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') { i += 1 }
        let st = i;
        while i < b.len() && b[i].is_ascii_digit() { i += 1 }
        if i == st { return f64::NAN }
    }
    if i != b.len() { return f64::NAN }
    sign * body.parse::<f64>().unwrap_or(f64::NAN)
}

fn is_ws(c: u16) -> bool { char::from_u32(c as u32).is_some_and(js_is_whitespace) }
fn is_word(c: u16) -> bool { c < 128 && ((c as u8).is_ascii_alphanumeric() || c == b'_' as u16) }
fn lit(t: &[u16], at: usize, s: &str) -> bool { s.encode_utf16().enumerate().all(|(k, c)| t.get(at + k) == Some(&c)) }
fn s16(t: &[u16]) -> String { String::from_utf16_lossy(t) }
fn is_line_break(c: u16) -> bool { matches!(c, 10 | 13 | 0x2028 | 0x2029) }

/// Starts of lines for a JS `^` in multiline mode.
fn line_starts(t: &[u16]) -> Vec<usize> {
    let mut v = vec![0];
    for (i, &c) in t.iter().enumerate() { if is_line_break(c) { v.push(i + 1) } }
    v
}

/// `/^\s*LOCUS\b/m`
fn has_locus(t: &[u16]) -> bool {
    line_starts(t).into_iter().any(|p| {
        let mut q = p;
        while q < t.len() && is_ws(t[q]) { q += 1 }
        lit(t, q, "LOCUS") && !t.get(q + 5).is_some_and(|&c| is_word(c))
    })
}

/// `/^ID {3}\S/m`
fn has_embl_id(t: &[u16]) -> bool {
    line_starts(t).into_iter().any(|p| lit(t, p, "ID   ") && t.get(p + 5).is_some_and(|&c| !is_ws(c)))
}

/// `/(\d+) (BP|AA)\b/i`
fn embl_length(line: &[u16]) -> Option<f64> {
    let digit = |c: u16| (b'0' as u16..=b'9' as u16).contains(&c);
    let mut k = 0;
    while k < line.len() {
        if digit(line[k]) {
            let mut m = k;
            while m < line.len() && digit(line[m]) { m += 1 }
            if line.get(m) == Some(&32) {
                let tag = [line.get(m + 1).copied(), line.get(m + 2).copied()];
                let ci = |c: Option<u16>, a: u8| c.is_some_and(|c| c == a as u16 || c == a.to_ascii_lowercase() as u16);
                if ((ci(tag[0], b'B') && ci(tag[1], b'P')) || (ci(tag[0], b'A') && ci(tag[1], b'A'))) && !line.get(m + 3).is_some_and(|&c| is_word(c)) {
                    return Some(js_to_number(&s16(&line[k..m])));
                }
            }
            k = m;
        } else { k += 1 }
    }
    None
}

/// `line.trim().split(/\s+/)`
fn words(s: &[u16]) -> Vec<String> {
    let mut a = 0;
    let mut b = s.len();
    while a < b && is_ws(s[a]) { a += 1 }
    while b > a && is_ws(s[b - 1]) { b -= 1 }
    let s = &s[a..b];
    let mut out = Vec::new();
    let mut cur: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if is_ws(s[i]) { out.push(s16(&cur)); cur.clear(); while i < s.len() && is_ws(s[i]) { i += 1 } } else { cur.push(s[i]); i += 1 }
    }
    out.push(s16(&cur));
    out
}

/// Lists the records of a GenBank, EMBL or FASTA file by their record-start lines.
pub fn scan(text: &str) -> Scan {
    let t: Vec<u16> = text.encode_utf16().collect();
    let len = t.len();
    let first = &t[..len.min(5000)];
    let format = if has_locus(first) { "genbank" } else if has_embl_id(first) { "embl" } else {
        let mut q = 0;
        while q < first.len() && is_ws(first[q]) { q += 1 }
        if first.get(q) == Some(&(b'>' as u16)) { "fasta" } else { return Scan { format: None, records: vec![], truncated: false } }
    };
    let mut records: Vec<Record> = Vec::new();
    let (mut truncated, mut p) = (false, 0usize);
    let mut cur: Option<Record> = None;
    let mut fasta_len = 0usize;
    macro_rules! close { ($at:expr) => { if let Some(mut c) = cur.take() { c.end = $at; if format == "fasta" { c.length = Number::from(fasta_len) } records.push(c); } }; }
    while p < len {
        let q = t[p..].iter().position(|&c| c == 10).map_or(len, |i| p + i);
        let line = &t[p..q.min(p + 300)];
        if format == "genbank" && lit(line, 0, "LOCUS") {
            close!(p);
            if records.len() >= MAX_RECORDS { truncated = true; break }
            let f = words(line);
            let n = f.get(2).map_or(f64::NAN, |x| js_to_number(x));
            cur = Some(Record { index: records.len(), name: f.get(1).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| "Untitled".into()), length: js_number(if n.is_finite() { n } else { 0.0 }), start: p, end: len });
        } else if format == "embl" && lit(line, 0, "ID   ") {
            close!(p);
            if records.len() >= MAX_RECORDS { truncated = true; break }
            let name = s16(&line[5.min(line.len())..]).split(';').next().unwrap_or("").trim_matches(js_is_whitespace).to_string();
            let n = embl_length(line);
            cur = Some(Record { index: records.len(), name: if name.is_empty() { "Untitled".into() } else { name }, length: js_number(n.unwrap_or(0.0)), start: p, end: len });
        } else if format == "fasta" && line.first() == Some(&(b'>' as u16)) {
            close!(p);
            if records.len() >= MAX_RECORDS { truncated = true; break }
            fasta_len = 0;
            let name = words(&line[1..]).into_iter().next().unwrap_or_default();
            cur = Some(Record { index: records.len(), name: if name.is_empty() { "Untitled".into() } else { name }, length: Number::from(0), start: p, end: len });
        } else if format == "fasta" && cur.is_some() && line.first() != Some(&(b';' as u16)) {
            fasta_len += t[p..q].iter().filter(|&&c| c > 32).count();
        }
        p = q + 1;
    }
    close!(len);
    Scan { format: Some(format.to_string()), records, truncated }
}

/// Parses only the record `entry` (its slice of `text`) with `formats::parse`, under the name `file_name` (default "record.gb").
pub fn read(text: &str, entry: &Record, file_name: Option<&str>) -> Result<Document, String> {
    let slice = u16_slice(text, entry.start, entry.end);
    let name = match file_name { Some(n) if !n.is_empty() => n, _ => "record.gb" };
    let parsed = crate::formats::parse(name, slice.as_bytes(), None)?;
    match parsed.docs.first() { Some(d) => Document::from_formats(d), None => Err("That record could not be read.".to_string()) }
}

fn note_text(doc: &Document, from: i64, to: i64, cut_left: bool, cut_right: bool) -> String {
    let name = doc.name.as_deref().filter(|n| !n.is_empty()).unwrap_or("the sequence");
    format!("Cut by a window onto {name} ({}..{to}){}{}", from + 1, if cut_left { ": starts before the window" } else { "" },
        if cut_right { format!("{} ends after it", if cut_left { " and" } else { ":" }) } else { String::new() })
}

/// The bases `from..to` (0-based, half open) as a new document with the features that touch them, cut to the window.
/// Errors when the window is empty or outside the sequence.
pub fn window_of(doc: &Document, from: i64, to: i64) -> Result<Document, String> {
    let n = u16_len(&doc.seq) as i64;
    if from < 0 || to > n || from >= to { return Err(format!("The window must lie inside the sequence (0 to {n}) and hold at least one base.")) }
    let mut feats: Vec<Feature> = Vec::new();
    for f in &doc.features {
        let mut parts: Vec<Location> = Vec::new();
        let (mut cut_left, mut cut_right) = (false, false);
        for l in &f.locations {
            // a part over the origin is two pieces for this purpose
            let pieces: Vec<(i64, i64)> = if l.from > l.to { vec![(l.from, n), (0, l.to)] } else { vec![(l.from, l.to)] };
            for (pf, pt) in pieces {
                let (a, b) = (pf.max(from), pt.min(to));
                if a >= b && !(pf == pt && pf >= from && pf <= to) { continue }
                if pf < from { cut_left = true }
                if pt > to { cut_right = true }
                let mut p = l.clone();
                p.from = pf.max(from) - from;
                p.to = pt.min(to) - from;
                parts.push(p);
            }
        }
        if parts.is_empty() { continue }
        let mut q = f.qualifiers.clone();
        if cut_left || cut_right {
            let mut note = match q.get("note") { Some(Value::Array(a)) => a.clone(), _ => vec![] };
            note.push(Value::String(note_text(doc, from, to, cut_left, cut_right)));
            q.insert("note".into(), Value::Array(note));
        }
        for p in parts.iter_mut() { p.open_from = None; p.open_to = None }
        let last = parts.len() - 1;
        if cut_left { let i = if f.strand == Some(-1) { last } else { 0 }; parts[i].open_from = Some(true) }
        if cut_right { let i = if f.strand == Some(-1) { 0 } else { last }; parts[i].open_to = Some(true) }
        let mut nf = f.clone();
        nf.locations = parts;
        nf.qualifiers = q;
        nf.remote = None;
        feats.push(nf);
    }
    let num = |x: f64| -> Value { if x.fract() == 0.0 { Value::from(x as i64) } else { Value::from(x) } };
    let primers = doc.primers.clone().unwrap_or_default().into_iter().filter_map(|mut p| {
        let (pf, pt) = (p.extra.get("from")?.as_f64()?, p.extra.get("to")?.as_f64()?);
        if pf >= from as f64 && pt <= to as f64 { p.extra.insert("from".into(), num(pf - from as f64)); p.extra.insert("to".into(), num(pt - from as f64)); Some(p) } else { None }
    }).collect();
    let mut meta: Map<String, Value> = match &doc.meta { Some(Value::Object(m)) => m.clone(), _ => Map::new() };
    let mut w = Map::new();
    w.insert("source".into(), Value::String(doc.name.clone().unwrap_or_default()));
    w.insert("from".into(), Value::from(from));
    w.insert("to".into(), Value::from(to));
    w.insert("length".into(), Value::from(n));
    meta.insert("window".into(), Value::Object(w));
    Ok(Document {
        name: Some(format!("{} [{}..{}]", doc.name.as_deref().filter(|n| !n.is_empty()).unwrap_or("Untitled"), from + 1, to)),
        molecule: doc.molecule.clone(), seq: u16_slice(&doc.seq, from as usize, to as usize), circular: Some(false),
        features: feats, primers: Some(primers), meta: Some(Value::Object(meta)), extra: Map::new(),
    })
}

/// A window of bases: `from..to`, half open.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Window { pub from: i64, pub to: i64 }

/// Consecutive windows of `size` bases that cover a sequence of `length` bases.
pub fn window_list(length: i64, size: i64) -> Result<Vec<Window>, String> {
    if size <= 0 { return Err("A window size is a whole number of bases above zero.".to_string()) }
    let mut out = Vec::new();
    let mut a = 0;
    while a < length { out.push(Window { from: a, to: length.min(a + size) }); a += size }
    Ok(out)
}
