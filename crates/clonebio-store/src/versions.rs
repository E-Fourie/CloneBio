//! Versions of a sequence, as pure rules: when an edit is destructive enough to deserve a snapshot, how snapshots are named and
//! thinned. Port of `main:app/js/store/versions.js`. Documents are the plain parsed objects (`seq`, `features`, `primers`, `name`).

use crate::js::{to_s, truthy_opt};
use crate::time::{fields, parse_iso, time_value};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct Opts { pub min_bases: Option<f64>, pub fraction: Option<f64>, pub keep_newest: Option<f64>, pub max: Option<f64>, pub days: Option<f64> }
struct Full { min_bases: f64, fraction: f64, keep_newest: f64, max: f64, days: f64 }
fn full(o: &Opts) -> Full {
    Full { min_bases: o.min_bases.unwrap_or(50.0), fraction: o.fraction.unwrap_or(0.1), keep_newest: o.keep_newest.unwrap_or(5.0), max: o.max.unwrap_or(40.0), days: o.days.unwrap_or(30.0) }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Destructive { pub destructive: bool, pub reasons: Vec<String> }

fn units(doc: &Value, k: &str) -> Vec<u16> {
    match doc.get(k) { Some(v) if crate::js::truthy(v) => to_s(v).encode_utf16().collect(), _ => vec![] }
}
fn list<'a>(doc: &'a Value, k: &str) -> &'a [Value] { doc.get(k).and_then(Value::as_array).map_or(&[][..], Vec::as_slice) }
fn or_empty(v: Option<&Value>) -> String { match v { Some(x) if crate::js::truthy(x) => to_s(x), _ => String::new() } }

pub fn is_destructive(before: &Value, after: &Value, opts: &Opts) -> Destructive {
    let o = full(opts);
    let mut reasons = vec![];
    let (sa, sb) = (units(before, "seq"), units(after, "seq"));
    if sa != sb {
        let max = sa.len().min(sb.len());
        let mut p = 0;
        while p < max && sa[p] == sb[p] { p += 1 }
        let mut s = 0;
        while s < max - p && sa[sa.len() - 1 - s] == sb[sb.len() - 1 - s] { s += 1 }
        let removed = (sa.len() - p - s) as f64;
        let added = (sb.len() - p - s) as f64;
        let big = removed >= o.min_bases || (!sa.is_empty() && removed / sa.len() as f64 >= o.fraction && removed >= 10.0);
        if big { reasons.push(if added > 0.0 { format!("replaces {} bases", removed) } else { format!("removes {} bases", removed) }) }
    }
    let key = |f: &Value| format!("{}|{}", or_empty(f.get("type")), or_empty(f.get("name")));
    let mut left: HashMap<String, i64> = HashMap::new();
    for f in list(after, "features") { *left.entry(key(f)).or_insert(0) += 1 }
    let mut lost = 0;
    for f in list(before, "features") {
        let n = left.get(&key(f)).copied().unwrap_or(0);
        if n > 0 { left.insert(key(f), n - 1); } else { lost += 1 }
    }
    if lost > 0 { reasons.push(if lost == 1 { "removes a feature".into() } else { format!("removes {lost} features") }) }
    // Set of names: a missing name is `undefined`, which is not any string
    let nm = |p: &Value| p.get("name").map(|v| v.to_string());
    let pa: HashSet<Option<String>> = list(after, "primers").iter().map(nm).collect();
    let lost_primers = list(before, "primers").iter().filter(|p| !pa.contains(&nm(p))).count();
    if lost_primers > 0 { reasons.push(if lost_primers == 1 { "removes a primer".into() } else { format!("removes {lost_primers} primers") }) }
    Destructive { destructive: !reasons.is_empty(), reasons }
}

fn pad(n: i64, w: usize) -> String { format!("{:0>w$}", n, w = w) }

/// `20261112T093200123Z-<12 hex>`. `iso` is the time (an ISO string or ms); `sha256` the content hash.
pub fn snapshot_id(iso: Option<&Value>, sha256: &str) -> Result<String, String> {
    let ok_sha = sha256.len() >= 12 && sha256.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c));
    let Some(t) = time_value(iso).filter(|_| ok_sha) else { return Err("A snapshot needs a time and a content hash.".into()) };
    let f = fields(t);
    Ok(format!("{}{}{}T{}{}{}{}Z-{}", f.year, pad(f.month, 2), pad(f.day, 2), pad(f.hour, 2), pad(f.min, 2), pad(f.sec, 2), pad(f.ms, 3), &sha256[..12]))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parsed { pub iso: String, pub sha12: String }

pub fn parse_snapshot_id(id: &str) -> Option<Parsed> {
    let b = id.as_bytes();
    // 4+2+2 digits, T, 2+2+2+3 digits, Z, -, 12 hex
    if b.len() != 8 + 1 + 9 + 1 + 1 + 12 { return None }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..8) && b[8] == b'T' && digits(9..18) && b[18] == b'Z' && b[19] == b'-') { return None }
    if !b[20..].iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c)) { return None }
    let s = |r: std::ops::Range<usize>| &id[r];
    Some(Parsed { iso: format!("{}-{}-{}T{}:{}:{}.{}Z", s(0..4), s(4..6), s(6..8), s(9..11), s(11..13), s(13..15), s(15..18)), sha12: id[20..].to_string() })
}

/// The ids of the automatic snapshots to remove. `entries` carry `id`.
pub fn plan_prune(entries: &[Value], now_ms: f64, opts: &Opts) -> Vec<String> {
    let o = full(opts);
    let mut sorted: Vec<(String, f64)> = entries.iter().filter_map(|e| {
        let id = e.get("id").map(to_s).unwrap_or_else(|| "undefined".into());
        parse_snapshot_id(&id).map(|p| { let t = parse_iso(&p.iso).unwrap_or(f64::NAN); (id, t) })
    }).collect();
    sorted.sort_by(|a, b| (b.1 - a.1).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![];
    for (i, (id, t)) in sorted.iter().enumerate() {
        if (i as f64) < o.keep_newest { continue }
        if i as f64 >= o.max || now_ms - t > o.days * 86_400_000.0 { out.push(id.clone()) }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary { pub length: usize, pub features: usize, pub name: String }

pub fn summarise(doc: &Value) -> Summary {
    Summary { length: units(doc, "seq").len(), features: list(doc, "features").len(), name: or_empty(doc.get("name")) }
}

#[allow(dead_code)]
fn _t(v: Option<&Value>) -> bool { truthy_opt(v) }
