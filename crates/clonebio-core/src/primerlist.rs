//! The primers a sequence carries. Port of `main:app/js/core/primerlist.js`.
//!
//! A primer on a sequence is a `primer_bind` feature. Its full sequence (5' to 3', including any tail that does not
//! pair) is kept in the feature's note as "primer ACGT..."; without one, the sequence is read off the template.
//! Primers that came from a file without a binding site are kept in `doc.primers` and listed as unbound.
//!
//! Documents and features are loosely typed in the JS (features carry whatever a file gave them), so they are taken
//! as `serde_json::Value` here; sequences are ASCII.

use crate::dna;
use crate::primeralign;
use serde::Serialize;
use serde_json::{json, Value};

pub const PRIMER_COLOR: &str = "#7fc7e0";

use crate::thermo::js_is_space;

/// `String(s).toUpperCase().replace(/[^ACGTRYSWKMBDHVN]/g, '')`.
pub fn clean_seq(s: &str) -> String { s.to_uppercase().chars().filter(|c| "ACGTRYSWKMBDHVN".contains(*c)).collect() }

/// The primer letters in a feature's note (`primer ACGT...`, `primer sequence: ACGT...` or `sequence = ACGT...`),
/// or `None`. Port of the regex `^\s*(?:primer(?: sequence)?|sequence)\s*[:=]?\s*([ACGTRYSWKMBDHVN\s]+)\s*$` (any case).
fn note_match(v: &str) -> Option<String> {
    let chars: Vec<char> = v.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_ascii_lowercase()).collect();
    let mut i = 0;
    while i < chars.len() && js_is_space(chars[i]) { i += 1 }
    // the keyword alternatives in the order the regex tries them
    for kw in ["primer sequence", "primer", "sequence"] {
        let k: Vec<char> = kw.chars().collect();
        if lower.len() < i + k.len() || lower[i..i + k.len()] != k[..] { continue }
        let rest = &chars[i + k.len()..];
        let (mut a, mut p) = (0, 0);
        while p < rest.len() && js_is_space(rest[p]) { p += 1; a += 1 }
        let mut colon = false;
        if p < rest.len() && (rest[p] == ':' || rest[p] == '=') { colon = true; p += 1 }
        let mut c = 0;
        while p < rest.len() && js_is_space(rest[p]) { p += 1; c += 1 }
        let rem = &rest[p..];
        if !rem.iter().all(|ch| js_is_space(*ch) || "ACGTRYSWKMBDHVN".contains(ch.to_ascii_uppercase())) { continue }
        // the group needs at least one character: from what is left, or by taking a white-space character back
        let nonempty = !rem.is_empty() || c > 0 || (!colon && a > 0);
        if !nonempty { continue }
        return Some(rem.iter().collect());
    }
    None
}

/// The primer sequence a feature's note carries, cleaned, or `None`. (An empty string is possible, as in JS.)
pub fn note_sequence(f: &Value) -> Option<String> {
    let notes = f.get("qualifiers").and_then(|q| q.get("note")).and_then(|n| n.as_array())?;
    for v in notes {
        if let Some(m) = v.as_str().and_then(note_match) { return Some(clean_seq(&m)) }
    }
    None
}

/// A primer listed for a document.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrimerEntry {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub strand: i64,
    #[serde(rename = "featureId")]
    pub feature_id: Value,
    pub bound: bool,
    pub tail: i64,
}

fn num(v: &Value, k: &str) -> Option<i64> { v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))) }
fn truthy(v: Option<&Value>) -> bool {
    match v { None | Some(Value::Null) => false, Some(Value::Bool(b)) => *b, Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()), Some(Value::String(s)) => !s.is_empty(), _ => true }
}

/// `seq.slice(a, b)` with JS clamping for the non-negative positions used here.
fn slice(seq: &str, a: i64, b: i64) -> String {
    let n = seq.len() as i64;
    let (a, b) = (a.clamp(0, n), b.clamp(0, n));
    if a >= b { String::new() } else { seq[a as usize..b as usize].to_string() }
}
fn slice_from(seq: &str, a: i64) -> String { slice(seq, a, seq.len() as i64) }
/// `dna.sliceRange`.
fn slice_range(seq: &str, from: i64, to: i64) -> String {
    if from > to { format!("{}{}", slice_from(seq, from), slice(seq, 0, to)) } else { slice(seq, from, to) }
}
fn range_length(from: i64, to: i64, n: i64) -> i64 { if from > to { n - from + to } else { to - from } }

/// Primers on a document: every `primer_bind` feature, then the file's own unbound primers.
pub fn primers_of(doc: &Value) -> Vec<PrimerEntry> {
    let mut out: Vec<PrimerEntry> = Vec::new();
    let seq = doc.get("seq").and_then(|v| v.as_str()).unwrap_or("");
    let n = seq.len() as i64;
    let empty = Vec::new();
    for f in doc.get("features").and_then(|v| v.as_array()).unwrap_or(&empty) {
        if f.get("type").and_then(|v| v.as_str()) != Some("primer_bind") { continue }
        // a primer over the origin is written as two parts (...n and 1...); put them back together
        let mut locs: Vec<Value> = f.get("locations").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let tail_i = locs.iter().position(|l| num(l, "to") == Some(n) && num(l, "from").is_some_and(|x| x < n));
        let head_i = locs.iter().position(|l| num(l, "from") == Some(0) && num(l, "to").is_some_and(|x| x > 0));
        if locs.len() == 2 {
            if let (Some(t), Some(h)) = (tail_i, head_i) {
                if t != h {
                    let mut m = locs[t].as_object().cloned().unwrap_or_default();
                    m.insert("to".into(), locs[h].get("to").cloned().unwrap_or(Value::Null));
                    locs = vec![Value::Object(m)];
                }
            }
        }
        // (the JS throws on a primer_bind feature with no location; here it is skipped)
        let Some(loc) = locs.first() else { continue };
        let (lf, lt) = (num(loc, "from").unwrap_or(0), num(loc, "to").unwrap_or(0));
        let strand = match num(f, "strand") { Some(s) if s != 0 => s, _ => match num(loc, "strand") { Some(s) if s != 0 => s, _ => 1 } };
        let site = if locs.len() == 1 {
            slice_range(seq, lf, lt)
        } else {
            let mn = locs.iter().map(|l| num(l, "from").unwrap_or(0)).min().unwrap();
            let mx = locs.iter().map(|l| num(l, "to").unwrap_or(0)).max().unwrap();
            slice_range(seq, mn, mx)
        };
        let derived = if strand < 0 { dna::reverse_complement(&site) } else { site };
        let pseq = note_sequence(f).filter(|s| !s.is_empty()).unwrap_or(derived);
        let name = f.get("name").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("primer").to_string();
        let id = f.get("id").cloned().unwrap_or(Value::Null);
        let key = format!("f{}", match &id { Value::String(s) => s.clone(), Value::Null => "undefined".into(), v => crate::thermo::js_num_str(v.as_f64().unwrap_or(f64::NAN)) });
        let tail = (pseq.len() as i64 - range_length(lf, lt, n)).max(0);
        out.push(PrimerEntry { key, name: Some(name), seq: Some(pseq), from: Some(lf), to: Some(lt), strand, feature_id: id, bound: true, tail });
    }
    for (i, p) in doc.get("primers").and_then(|v| v.as_array()).unwrap_or(&empty).iter().enumerate() {
        let (pname, pseq) = (p.get("name").and_then(|v| v.as_str()), p.get("seq").and_then(|v| v.as_str()));
        // a file's primers that already appear as features are not listed twice
        if out.iter().any(|o| o.name.as_deref() == pname && o.seq.as_deref() == pseq) { continue }
        if let Some(b) = p.get("binding") {
            let has_length = match b { Value::Array(a) => !a.is_empty(), Value::String(s) => !s.is_empty(), Value::Object(_) => truthy(b.get("length")), _ => false };
            if has_length { continue }
        }
        out.push(PrimerEntry { key: format!("p{i}"), name: pname.map(|s| s.to_string()), seq: pseq.map(|s| s.to_string()), from: None, to: None, strand: 0, feature_id: Value::Null, bound: false, tail: 0 });
    }
    out
}

/// A plain range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Span {
    pub from: i64,
    pub to: i64,
}

/// The bases a primer really pairs with: its site less any 5' part of the stretch that does not pair (that part is
/// drawn as the tail). Without the primer's own letters, or for a site in several parts, the whole site is returned.
/// `None` for anything that is not a primer feature.
pub fn bound_range(doc: &Value, f: &Value) -> Option<Span> {
    let locs = f.get("locations").and_then(|v| v.as_array());
    if f.is_null() || f.get("type").and_then(|v| v.as_str()) != Some("primer_bind") || locs.is_none_or(|l| l.is_empty()) { return None }
    let locs = locs.unwrap();
    let l = &locs[0];
    let seq = doc.get("seq").and_then(|v| v.as_str()).unwrap_or("");
    let n = seq.len() as i64;
    let (lf, lt) = (num(l, "from").unwrap_or(0), num(l, "to").unwrap_or(0));
    let whole = Span { from: lf, to: lt };
    let p = if locs.len() == 1 { note_sequence(f).filter(|s| !s.is_empty()) } else { None };
    let len = if lf <= lt { lt - lf } else { n - lf + lt };
    let Some(p) = p else { return Some(whole) };
    if !(1..=600).contains(&len) { return Some(whole) }
    let up = seq.to_uppercase();
    let top = if lf < lt { slice(&up, lf, lt) } else { format!("{}{}", slice_from(&up, lf), slice(&up, 0, lt)) };
    // `f.strand >= 0`: a missing strand is not >= 0, a null one is
    let fwd = match f.get("strand") { None => false, Some(Value::Null) => true, Some(v) => crate::thermo::js_number(v) >= 0.0 };
    let trim = primeralign::align(&p, &if fwd { top } else { dna::reverse_complement(&top) }).trim as i64;
    if trim == 0 || trim >= len { return Some(whole) }
    let md = |x: i64| ((x % n) + n) % n;
    Some(if fwd { Span { from: md(lf + trim), to: lt } } else { Span { from: lf, to: md(lt - trim - 1) + 1 } })
}

/// Where a primer sits: `from`, `to`, `strand`.
#[derive(Debug, Clone, Copy)]
pub struct Site {
    pub from: i64,
    pub to: i64,
    pub strand: i64,
}

/// A `primer_bind` feature for primer `seq` named `name` at `site`.
pub fn primer_feature(name: &str, seq: &str, site: &Site) -> Value {
    json!({
        "type": "primer_bind", "name": name, "strand": site.strand, "color": PRIMER_COLOR,
        "locations": [{ "from": site.from, "to": site.to, "strand": site.strand }],
        "qualifiers": { "label": [name], "note": [format!("primer {}", clean_seq(seq))] }
    })
}
