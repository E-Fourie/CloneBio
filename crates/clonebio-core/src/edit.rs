//! Editing a sequence: insert, delete and replace, with every feature and primer binding site moved so it
//! keeps marking the same bases, plus an undo history. Port of `main:app/js/core/edit.js`.
//!
//! Documents are never changed in place; each edit returns a new document.
//!
//! This file also holds the shared document model of the whole core: [`Document`], [`Feature`], [`Location`]
//! and [`Primer`] have the same JSON shape as the plain JS objects, and fields the JS passes through without
//! looking at them are kept in an `extra` map, so a document read as JSON and written back is unchanged.
//!
//! Rules for an edit that replaces bases `[from, to)` with `L` new ones (`from == to` is a pure insertion):
//!   - Bases typed inside a feature become part of it. Typed exactly at its start or its end, they do not.
//!   - A feature after the edit moves by the change in length.
//!   - A feature that straddles the edit grows or shrinks with it.
//!   - A feature whose bases are all removed disappears. One whose bases are all replaced stays, now over
//!     the new bases.
//!   - A stale /translation note is dropped from any feature the edit touches.

pub use crate::numfmt::is_js_space as js_is_whitespace;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

// ── shared helpers (JS string quirks) ───────────────────────────────────────

/// Length of a string the way JavaScript counts it: in UTF-16 code units.
pub fn u16_len(s: &str) -> usize {
    if s.is_ascii() { s.len() } else { s.encode_utf16().count() }
}

/// `s.slice(a, b)` in UTF-16 code units, with JS clamping (`b` may be past the end, `a >= b` gives "").
pub fn u16_slice(s: &str, a: usize, b: usize) -> String {
    if s.is_ascii() {
        let b = b.min(s.len());
        return if a >= b { String::new() } else { s[a..b].to_string() };
    }
    let u: Vec<u16> = s.encode_utf16().collect();
    let b = b.min(u.len());
    if a >= b { String::new() } else { String::from_utf16_lossy(&u[a..b]) }
}


// ── the document model ──────────────────────────────────────────────────────

/// One part of a feature's location: `{ from, to, strand, ... }` (0-based, half open; `from > to` is one part over
/// the origin of a circular record). See `main:app/js/core/location.js` for the meaning of the optional fields.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Location {
    pub from: i64,
    pub to: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strand: Option<i64>,
    /// A position between two bases (`from == to`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<bool>,
    #[serde(rename = "openFrom", default, skip_serializing_if = "Option::is_none")]
    pub open_from: Option<bool>,
    #[serde(rename = "openTo", default, skip_serializing_if = "Option::is_none")]
    pub open_to: Option<bool>,
    #[serde(rename = "fromMax", default, skip_serializing_if = "Option::is_none")]
    pub from_max: Option<i64>,
    #[serde(rename = "toMin", default, skip_serializing_if = "Option::is_none")]
    pub to_min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<bool>,
    /// Anything else the part carries.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Location {
    pub fn new(from: i64, to: i64, strand: i64) -> Location { Location { from, to, strand: Some(strand), ..Default::default() } }
    /// `p.strand || 0`
    pub fn strand0(&self) -> i64 { self.strand.unwrap_or(0) }
    pub fn is_site_flag(&self) -> bool { self.site == Some(true) }
}

// The part helpers live in `location`; these thin wrappers carry a `Location` (which also keeps unknown fields) through them.

fn to_part(p: &Location) -> crate::location::Part {
    crate::location::Part {
        from: p.from, to: p.to, strand: p.strand0(), site: p.site, open_from: p.open_from, open_to: p.open_to,
        from_max: p.from_max, to_min: p.to_min, pick: p.pick,
    }
}

/// Puts the result of a `location` helper back on a copy of `p`, keeping `p`'s extra fields and an absent strand.
fn from_part(p: &Location, r: crate::location::Part) -> Location {
    let mut q = p.clone();
    q.from = r.from; q.to = r.to; q.site = r.site; q.open_from = r.open_from; q.open_to = r.open_to;
    q.from_max = r.from_max; q.to_min = r.to_min; q.pick = r.pick;
    if !(p.strand.is_none() && r.strand == 0) { q.strand = Some(r.strand) }
    q
}

/// `isSite`: a site is marked, or has no length.
pub fn is_site(p: &Location) -> bool { crate::location::is_site(&to_part(p)) }

/// The same part, moved `d` bases along.
pub fn shift_part(p: &Location, d: i64) -> Location { from_part(p, crate::location::shift_part(&to_part(p), d)) }

/// Drops the uncertain-position hints (`fromMax`, `toMin`, `pick`).
pub fn drop_hints(p: &mut Location) { p.from_max = None; p.to_min = None; p.pick = None; }

/// A feature's parts as physical pieces in reading order: a part over the origin becomes its two pieces.
pub fn physical_parts(locations: &[Location], n: i64) -> Vec<Location> {
    let mut out = Vec::new();
    for p in locations {
        for r in crate::location::physical_parts(std::slice::from_ref(&to_part(p)), n) { out.push(from_part(p, r)) }
    }
    out
}

/// The same part, mirrored in a sequence of `total` bases (a reverse-complement copy).
pub fn flip_part(p: &Location, total: i64) -> Location {
    let mut q = from_part(p, crate::location::flip_part(&to_part(p), total));
    q.strand = Some(q.strand0());
    q
}

/// Keeps bases `[lo, hi)` of a part that does not run over the origin and puts them at `new_from`.
pub fn cut_part(ph: &Location, lo: i64, hi: i64, new_from: i64) -> Location {
    from_part(ph, crate::location::cut_part(&to_part(ph), lo, hi, new_from))
}

/// An annotation: `{ id, type, name, strand, locations, qualifiers, color, ... }`. `locations` and `qualifiers` are
/// always present in a real document (they default to empty when reading).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Feature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strand: Option<i64>,
    #[serde(default)]
    pub locations: Vec<Location>,
    #[serde(default)]
    pub qualifiers: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(rename = "locOp", default, skip_serializing_if = "Option::is_none")]
    pub loc_op: Option<String>,
    #[serde(rename = "qOrder", default, skip_serializing_if = "Option::is_none")]
    pub q_order: Option<Value>,
    /// The whole original location text when some part is on another record (kept verbatim).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Feature {
    /// `f.type || ''`
    pub fn type0(&self) -> &str { self.type_.as_deref().unwrap_or("") }
    /// `f.strand || 0`
    pub fn strand0(&self) -> i64 { self.strand.unwrap_or(0) }
}

/// A primer: its name and bases, and where it binds. Any other field (`from`, `to`, ...) goes in `extra`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Primer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<Vec<Location>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A sequence document: `{ name, molecule, seq, circular, features, primers, meta }`; `meta` and anything
/// unknown pass through untouched.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Document {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub molecule: Option<String>,
    #[serde(default)]
    pub seq: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circular: Option<bool>,
    #[serde(default)]
    pub features: Vec<Feature>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primers: Option<Vec<Primer>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Document {
    /// The document of the `formats` reader as this model (the two have the same JSON shape).
    pub fn from_formats(d: &crate::formats::Doc) -> Result<Document, String> {
        serde_json::from_value(serde_json::to_value(d).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
    pub fn is_protein(&self) -> bool { self.molecule.as_deref() == Some("protein") }
    pub fn is_circular(&self) -> bool { self.circular == Some(true) }
}

// ── mapping positions through an edit ───────────────────────────────────────

/// Where a start boundary lands after replacing `[from, to)` with `l` bases.
pub fn map_start(a: i64, from: i64, to: i64, l: i64) -> i64 {
    if from == to { return if a >= from { a + l } else { a } }
    if a <= from { a } else if a >= to { a + l - (to - from) } else { from }
}

/// Where an end boundary lands after replacing `[from, to)` with `l` bases.
pub fn map_end(b: i64, from: i64, to: i64, l: i64) -> i64 {
    if from == to { return if b > from { b + l } else { b } }
    if b <= from { b } else if b >= to { b + l - (to - from) } else { from + l }
}

/// One location part `-> [part]` (empty when its bases are gone). A part over the origin is handled as its two pieces
/// and joined again if they still meet at the origin. A site is never deleted. Partial-end flags are kept; the
/// uncertain-position hints travel with a part that is only moved and are dropped from one that is resized.
pub fn map_location(part: &Location, from: i64, to: i64, l: i64, old_n: i64, new_n: i64) -> Vec<Location> {
    let mapped = |src: &Location, m: (i64, i64)| -> Location {
        let mut q = src.clone();
        q.from = m.0;
        q.to = m.1;
        let moved = m.0 - src.from;
        if m.1 - m.0 == src.to - src.from && src.from <= src.to {
            if moved != 0 {
                if let Some(v) = q.from_max { q.from_max = Some(v + moved) }
                if let Some(v) = q.to_min { q.to_min = Some(v + moved) }
            }
        } else { drop_hints(&mut q) }
        q
    };
    if part.from == part.to {
        let b = part.from;
        let nb = if b <= from { b } else if b >= to { b + l - (to - from) } else { from };
        let mut q = part.clone();
        q.from = nb;
        q.to = nb;
        q.site = Some(true);
        return vec![q];
    }
    let one = |a: i64, b: i64| -> Option<(i64, i64)> {
        let (a2, b2) = (map_start(a, from, to, l), map_end(b, from, to, l));
        if a2 < b2 { Some((a2, b2)) } else { None }
    };
    if part.from < part.to {
        return match one(part.from, part.to) { Some(m) => vec![mapped(part, m)], None => vec![] };
    }
    // an insertion exactly at the origin lies inside a feature that runs over it: the feature grows to hold the new bases
    if from == to && l > 0 && (from == 0 || from == old_n) {
        return vec![if from == 0 { shift_part(part, l) } else { part.clone() }];
    }
    let (p1, p2) = (one(part.from, old_n), one(0, part.to));
    if let (Some(a), Some(b)) = (p1, p2) {
        if a.1 == new_n && b.0 == 0 {
            // still one wrapped range; if the gap between its ends was removed it now covers everything
            let m = if a.0 == b.1 { (0, new_n) } else { (a.0, b.1) };
            let mut q = part.clone();
            q.from = m.0;
            q.to = m.1;
            if m.0 != part.from || m.1 != part.to { drop_hints(&mut q) }
            return vec![q];
        }
    }
    // cut in two: the piece at the end of the sequence keeps the start flag, the piece at the start keeps the end flag,
    // and the pieces are listed in the reading order of the part's strand
    let hi = p1.map(|m| {
        let mut h = part.clone();
        h.from = m.0; h.to = m.1;
        h.open_to = None; h.to_min = None; h.pick = None;
        if h.from_max.is_some() && m.0 != part.from { h.from_max = None }
        h
    });
    let lo = p2.map(|m| {
        let mut h = part.clone();
        h.from = m.0; h.to = m.1;
        h.open_from = None; h.from_max = None; h.pick = None;
        if h.to_min.is_some() && m.1 != part.to { h.to_min = None }
        h
    });
    let pair = if part.strand0() < 0 { [lo, hi] } else { [hi, lo] };
    pair.into_iter().flatten().collect()
}

fn map_feature(f: &Feature, from: i64, to: i64, l: i64, old_n: i64, new_n: i64) -> Option<Feature> {
    let locations: Vec<Location> = f.locations.iter().flat_map(|p| map_location(p, from, to, l, old_n, new_n)).collect();
    if locations.is_empty() { return None }
    let mut g = f.clone();
    g.locations = locations;
    // the text of a location that is partly on another record is only right for the positions it was read at
    if g.remote.as_deref().is_some_and(|r| !r.is_empty()) && g.locations != f.locations { g.remote = None }
    let touched = f.locations.iter().any(|p| {
        let a = p.from;
        let b = if p.from > p.to { old_n + p.to } else { p.to };
        (from < b && to > a) || (from == to && from > a && from < b)
    });
    if touched { g.qualifiers.shift_remove("translation"); }
    Some(g)
}

/// Replaces bases `[from, to)` (0 <= from <= to <= length) with `text` and returns the new document.
/// Errors with "That range is outside the sequence." for a range that does not fit.
pub fn replace_range(doc: &Document, from: i64, to: i64, text: &str) -> Result<Document, String> {
    let old_n = u16_len(&doc.seq) as i64;
    if from < 0 || to < from || to > old_n { return Err("That range is outside the sequence.".to_string()) }
    let l = u16_len(text) as i64;
    let seq = format!("{}{}{}", u16_slice(&doc.seq, 0, from as usize), text, u16_slice(&doc.seq, to as usize, usize::MAX));
    let new_n = u16_len(&seq) as i64;
    let features: Vec<Feature> = doc.features.iter().filter_map(|f| map_feature(f, from, to, l, old_n, new_n)).collect();
    // what the file said beyond the features follows the edit too: dropped features, the soft-mask runs, and the date of the record
    let mut meta = doc.meta.clone();
    if let Some(Value::Object(m)) = &mut meta {
        let has_date = m.get("locus").and_then(|v| v.get("date")).is_some_and(truthy);
        if has_date {
            if let Some(Value::Object(lo)) = m.get_mut("locus") { lo.shift_remove("date"); }
        }
        if let Some(Value::Object(ex)) = m.get_mut("extra") {
            if let Some(Value::Array(dropped)) = ex.get("droppedFeatures") {
                let mapped: Vec<Value> = dropped.iter().filter_map(|v| match serde_json::from_value::<Feature>(v.clone()) {
                    Ok(f) => map_feature(&f, from, to, l, old_n, new_n).map(|g| serde_json::to_value(g).unwrap()),
                    Err(_) => Some(v.clone()),
                }).collect();
                ex.insert("droppedFeatures".to_string(), Value::Array(mapped));
            }
        }
        if let Some(Value::Array(runs)) = m.get("caseRuns") {
            let mapped: Vec<Value> = runs.iter().filter_map(|r| {
                let (a, b) = (r.get(0)?.as_i64()?, r.get(1)?.as_i64()?);
                let (a, b) = (map_start(a, from, to, l), map_end(b, from, to, l));
                if b > a { Some(Value::Array(vec![a.into(), b.into()])) } else { None }
            }).collect();
            m.insert("caseRuns".to_string(), Value::Array(mapped));
        }
    }
    let primers: Vec<Primer> = doc.primers.clone().unwrap_or_default().into_iter().map(|mut p| {
        p.binding = Some(p.binding.take().unwrap_or_default().iter().flat_map(|b| map_location(b, from, to, l, old_n, new_n)).collect());
        p
    }).collect();
    let mut out = doc.clone();
    out.seq = seq;
    out.features = features;
    out.primers = Some(primers);
    out.meta = meta;
    Ok(out)
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// Inserts `text` at `pos`.
pub fn insert(doc: &Document, pos: i64, text: &str) -> Result<Document, String> { replace_range(doc, pos, pos, text) }

/// Removes bases `[from, to)`.
pub fn remove(doc: &Document, from: i64, to: i64) -> Result<Document, String> { replace_range(doc, from, to, "") }

/// What [`check_insert`] found: the letters that can go in, and the characters that cannot (each listed once).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checked { pub text: String, pub rejected: Vec<String> }

/// Text typed or pasted into a document, checked against its alphabet (nothing is dropped silently).
pub fn check_insert(doc: &Document, raw: &str) -> Checked {
    let mut letters: String = raw.chars().filter(|c| !js_is_whitespace(*c) && !c.is_ascii_digit()).collect::<String>().to_uppercase();
    // RNA text (U) goes into DNA as T
    if !doc.is_protein() { letters = letters.replace('U', "T") }
    let ok = |c: char| if doc.is_protein() { c.is_ascii_uppercase() || c == '*' } else { "ACGTRYSWKMBDHVN".contains(c) };
    let mut text = String::new();
    let mut rejected: Vec<String> = Vec::new();
    for ch in letters.chars() {
        if ok(ch) { text.push(ch) } else if !rejected.iter().any(|r| r.starts_with(ch)) { rejected.push(ch.to_string()) }
    }
    Checked { text, rejected }
}

/// An undo history for `doc` (see [`crate::oplog`]); `clock` gives the time in milliseconds for each record.
pub fn create_history(doc: &Document, selection: Value, limit: Option<usize>, clock: Box<dyn FnMut() -> i64>) -> crate::oplog::History {
    let Value::Object(m) = serde_json::to_value(doc).unwrap() else { unreachable!() };
    crate::oplog::History::new(m, selection, limit, clock)
}
