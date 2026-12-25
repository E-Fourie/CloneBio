//! Reads Sanger sequencing trace files in the ABIF format (`.ab1`): the called bases, their quality values, where each peak is, and
//! the four fluorescence traces. Read only. Port of `main:app/js/core/abif.js`.
//!
//! File layout (ABIF 1.0): the text "ABIF", a version, then a directory entry that says where the list of entries is. Every entry
//! names a tag such as "PBAS", gives a type, an element size and count, and where its data is; data of 4 bytes or fewer is held in
//! the entry itself. All numbers are big-endian. The edited calls (PBAS2, PCON2, PLOC2) are used when present, otherwise the
//! instrument's own (PBAS1, PCON1, PLOC1).
//!
//! Differences from the JS, both for files nobody writes: a PLOC entry stored as text gives the JS an array of one-letter strings
//! (here the character codes), and a typed-array name or base entry is joined with commas as `String(array)` does (that is kept).

use crate::readers::js_trim;
use serde::ser::{SerializeSeq, Serializer};
use serde::Serialize;
use std::collections::BTreeMap;

const BYTE: i32 = 1;
const CHAR: i32 = 2;
const USHORT: i32 = 3;
const SHORT: i32 = 4;
const LONG: i32 = 5;
const PSTRING: i32 = 18;
const CSTRING: i32 = 19;

const DAMAGED: &str = "This trace file is damaged or cut short.";

/// One data series of a trace: a typed array in the file, text for a text-typed entry. Serialises as an array of numbers (or a string).
#[derive(Debug, Clone, PartialEq)]
pub enum Series {
    U8(Vec<u8>),
    U16(Vec<u16>),
    I16(Vec<i16>),
    I32(Vec<i32>),
    Text(String),
}
impl Series {
    /// JS `.length`.
    pub fn len(&self) -> usize {
        match self { Series::U8(v) => v.len(), Series::U16(v) => v.len(), Series::I16(v) => v.len(), Series::I32(v) => v.len(), Series::Text(s) => s.chars().count() }
    }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    /// The values as numbers (text gives its character codes).
    pub fn numbers(&self) -> Vec<i64> {
        match self {
            Series::U8(v) => v.iter().map(|&x| x as i64).collect(),
            Series::U16(v) => v.iter().map(|&x| x as i64).collect(),
            Series::I16(v) => v.iter().map(|&x| x as i64).collect(),
            Series::I32(v) => v.iter().map(|&x| x as i64).collect(),
            Series::Text(s) => s.chars().map(|c| c as i64).collect(),
        }
    }
    /// JS `String(x)`: text as it is, an array joined with commas.
    fn js_string(&self) -> String {
        match self {
            Series::Text(s) => s.clone(),
            o => o.numbers().iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","),
        }
    }
}
impl Serialize for Series {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Series::Text(t) => s.serialize_str(t),
            o => {
                let n = o.numbers();
                let mut seq = s.serialize_seq(Some(n.len()))?;
                for x in n { seq.serialize_element(&x)?; }
                seq.end()
            }
        }
    }
}

/// A parsed trace.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trace {
    pub name: String,
    pub bases: String,
    pub quality: Vec<i64>,
    pub peaks: Vec<i64>,
    /// The four fluorescence traces by base letter (A, C, G, T).
    pub traces: BTreeMap<String, Series>,
    pub length: usize,
    pub order: String,
    pub instrument: String,
    pub run: String,
}

/// Why a read failed: a message for the person. A read past the end of the data is reported as the "damaged" message, as in the JS.
enum Fail {
    Msg(String),
    Range,
}
type Res<T> = Result<T, Fail>;
fn msg<T>(m: &str) -> Res<T> { Err(Fail::Msg(m.to_string())) }

struct View<'a>(&'a [u8]);
impl View<'_> {
    fn u8(&self, o: i64) -> Res<u8> { if o < 0 { return Err(Fail::Range); } self.0.get(o as usize).copied().ok_or(Fail::Range) }
    fn bytes<const N: usize>(&self, o: i64) -> Res<[u8; N]> {
        let mut a = [0u8; N];
        for (i, x) in a.iter_mut().enumerate() { *x = self.u8(o + i as i64)?; }
        Ok(a)
    }
    fn i32(&self, o: i64) -> Res<i32> { Ok(i32::from_be_bytes(self.bytes::<4>(o)?)) }
    fn i16(&self, o: i64) -> Res<i16> { Ok(i16::from_be_bytes(self.bytes::<2>(o)?)) }
    fn u16(&self, o: i64) -> Res<u16> { Ok(u16::from_be_bytes(self.bytes::<2>(o)?)) }
    fn ascii(&self, o: i64, n: i64) -> Res<String> {
        let mut s = String::new();
        let mut i = 0;
        while i < n { s.push(self.u8(o + i)? as char); i += 1; }
        Ok(s)
    }
}

struct Entry {
    name: String,
    number: i32,
    typ: i32,
    count: i32,
    data_size: i32,
    data_offset: i32,
    at: i64,
}

/// Reads a trace file. A file that is not one, or is cut short or damaged, gives the message to show.
pub fn parse(bytes: &[u8]) -> Result<Trace, String> {
    match parse_bytes(bytes) {
        Ok(t) => Ok(t),
        Err(Fail::Msg(m)) => Err(m),
        Err(Fail::Range) => Err(DAMAGED.to_string()),
    }
}

fn index_of_abif(b: &[u8]) -> Option<usize> {
    let lim = (b.len() as i64 - 4).min(1024);
    let mut i = 0i64;
    while i < lim {
        let u = i as usize;
        if b[u..u + 4] == *b"ABIF" { return Some(u); }
        i += 1;
    }
    None
}

fn parse_bytes(bytes: &[u8]) -> Res<Trace> {
    let mut start = 0;
    if !(bytes.len() >= 4 && &bytes[..4] == b"ABIF") {
        match index_of_abif(bytes) { Some(s) => start = s, None => return msg("This is not an ABIF trace file (.ab1).") }
    }
    let view = View(&bytes[start..]);
    let size = view.0.len() as i64;
    let dir_count = view.i32(18)? as i64;
    let dir_offset = view.i32(26)? as i64;
    if !(dir_count > 0) || dir_offset < 0 || dir_offset + dir_count * 28 > size { return msg("This trace file is damaged: its directory is outside the file."); }
    let mut entries = Vec::new();
    for i in 0..dir_count {
        let o = dir_offset + i * 28;
        entries.push(Entry {
            name: view.ascii(o, 4)?, number: view.i32(o + 4)?, typ: view.i16(o + 8)? as i32, count: view.i32(o + 12)?,
            data_size: view.i32(o + 16)?, data_offset: view.i32(o + 20)?, at: o,
        });
    }
    let find = |name: &str, number: i32| entries.iter().find(|e| e.name == name && e.number == number);
    let first = |a: (&str, i32), b: (&str, i32)| find(a.0, a.1).or_else(|| find(b.0, b.1));

    // where an entry's bytes start: inside the entry itself when they fit in four bytes
    let where_ = |e: &Entry| -> Res<i64> {
        let off = if e.data_size <= 4 { e.at + 20 } else { e.data_offset as i64 };
        if off < 0 || off + e.data_size as i64 > size { return Err(Fail::Msg(format!("This trace file is damaged: {} lies outside the file.", e.name))); }
        Ok(off)
    };
    // The data of an entry; None for a missing entry or a type that is not read.
    let read = |e: Option<&Entry>| -> Res<Option<Series>> {
        let Some(e) = e else { return Ok(None) };
        let off = where_(e)?;
        let n = e.count as i64;
        let arr = |n: i64| -> Res<usize> { if n < 0 { Err(Fail::Range) } else { Ok(n as usize) } };
        Ok(match e.typ {
            BYTE => { let n = arr(n)?; let mut v = Vec::new(); for i in 0..n { v.push(view.u8(off + i as i64)?); } Some(Series::U8(v)) }
            CHAR => Some(Series::Text(view.ascii(off, n)?)),
            USHORT => { let n = arr(n)?; let mut v = Vec::new(); for i in 0..n { v.push(view.u16(off + i as i64 * 2)?); } Some(Series::U16(v)) }
            SHORT => { let n = arr(n)?; let mut v = Vec::new(); for i in 0..n { v.push(view.i16(off + i as i64 * 2)?); } Some(Series::I16(v)) }
            LONG => { let n = arr(n)?; let mut v = Vec::new(); for i in 0..n { v.push(view.i32(off + i as i64 * 4)?); } Some(Series::I32(v)) }
            PSTRING => Some(Series::Text(view.ascii(off + 1, view.u8(off)? as i64)?)),
            CSTRING => Some(Series::Text(view.ascii(off, (n - 1).max(0))?)),
            _ => None,
        })
    };
    // JS truthiness of a value read: null and the empty string are false, an array (even empty) is true
    let truthy = |s: &Option<Series>| match s { None => false, Some(Series::Text(t)) => !t.is_empty(), Some(_) => true };

    let bases_entry = first(("PBAS", 2), ("PBAS", 1));
    let Some(bases_entry) = bases_entry else { return msg("This trace file has no base calls.") };
    let bases_read = read(Some(bases_entry))?;
    let bases: String = match &bases_read { None => "null".to_string(), Some(s) => s.js_string() }.chars().flat_map(|c| c.to_uppercase()).collect();
    let blen = bases.chars().count();
    // quality values are bytes, but many files store them with the text type, so text is read as character codes
    let q = read(first(("PCON", 2), ("PCON", 1)))?;
    let mut qual: Vec<i64> = if truthy(&q) { q.unwrap().numbers() } else { vec![0; blen] };
    let p = read(first(("PLOC", 2), ("PLOC", 1)))?;
    let mut peaks: Vec<i64> = if truthy(&p) { p.unwrap().numbers() } else { vec![0; blen] };
    let o = read(find("FWO_", 1))?;
    let mut order = if truthy(&o) { o.unwrap().js_string() } else { "GATC".to_string() }.to_uppercase();
    let ob = order.as_bytes();
    let distinct = { let mut s: Vec<u8> = ob.to_vec(); s.sort(); s.dedup(); s.len() };
    if !(ob.len() == 4 && ob.iter().all(|b| b"ACGT".contains(b))) || distinct != 4 { order = "GATC".to_string(); }
    let mut traces = BTreeMap::new();
    let mut length = 0;
    for i in 0..4 {
        let mut d = read(find("DATA", 9 + i))?;
        if !truthy(&d) { d = read(find("DATA", 1 + i))?; }
        if !truthy(&d) { return msg("This trace file has no trace data."); }
        let d = d.unwrap();
        length = length.max(d.len());
        traces.insert(order[i as usize..i as usize + 1].to_string(), d);
    }
    let mut name = read(find("SMPL", 1))?;
    if !truthy(&name) { name = read(find("LIMS", 1))?; }
    let name = if truthy(&name) { name.unwrap().js_string() } else { String::new() };
    qual.truncate(blen);
    peaks.truncate(blen);
    let modl = read(find("MODL", 1))?;
    let instrument = if truthy(&modl) { js_trim(&modl.unwrap().js_string()).to_string() } else { String::new() };
    let rund = read(find("RUND", 1))?;
    let run = if truthy(&rund) { rund.unwrap().js_string() } else { String::new() };
    Ok(Trace { name: js_trim(&name).to_string(), bases, quality: qual, peaks, traces, length, order, instrument, run })
}

/// The part of the read worth trusting: trimmed from each end until a base that is itself at or above `min_quality` and sits in a
/// window (default 10 bases) whose average is also at or above it. Returns `(from, to)` as a half-open range of base positions
/// (`(0, 0)` when no such stretch exists). `None` for the minimum means 20; a window of 0 or NaN means 10, less than 1 means 1.
pub fn good_region(quality: &[f64], min_quality: Option<f64>, window: Option<f64>) -> (usize, usize) {
    let q = min_quality.unwrap_or(20.0);
    let wv = window.unwrap_or(10.0);
    let w = 1f64.max(if wv == 0.0 || wv.is_nan() { 10.0 } else { wv });
    let n = quality.len() as f64;
    // an index that is not a whole number inside the array reads as undefined, which is NaN in sums and false in comparisons
    let at = |i: f64| -> f64 { if i >= 0.0 && i < n && i.fract() == 0.0 { quality[i as usize] } else { f64::NAN } };
    let mean = |a: f64, b: f64| -> f64 {
        let mut t = 0.0;
        let mut i = a;
        while i < b { t += at(i); i += 1.0; }
        t / (b - a)
    };
    let mut from: i64 = -1;
    let mut i = 0.0;
    while i + w <= n {
        if at(i) >= q && mean(i, i + w) >= q { from = i as i64; break; }
        i += 1.0;
    }
    if from < 0 { return (0, 0); }
    let mut to: i64 = -1;
    let mut j = n - 1.0;
    while j - w + 1.0 >= 0.0 {
        if at(j) >= q && mean(j - w + 1.0, j + 1.0) >= q { to = j as i64 + 1; break; }
        j -= 1.0;
    }
    if to > from { (from as usize, to as usize) } else { (0, 0) }
}
