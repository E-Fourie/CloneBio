//! Size-marker ladders and band identification. Port of `main:app/js/core/ladders.js`.
//!
//! A ladder is `{ id, name, unit: bp | kDa, sizes: [largest first], verified, source, note? }`.
//! RULE: no size in this program is presented as checked against a maker's sheet unless the entry says where it was
//! checked. `verified: true` needs a non-empty `source`.

use crate::gel::{self, js_ln, js_num_str, js_number, js_or_cmp, js_round, js_trim, split_tokens};
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;

const UNVERIFIED_NOTE: &str = "Not checked against a source: typed in from the maker's sheet in an earlier version and not looked at since. Compare with the sheet for your lot, or enter your own sizes.";

/// A ladder entry. `source` is always written (null when there is none); `note` only for built-in ones.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ladder {
    pub id: String,
    pub name: String,
    pub unit: String,
    pub sizes: Vec<f64>,
    pub verified: bool,
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_none_or(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// JavaScript's ToNumber for a JSON value (what `v > 0` and `isFinite(v)` see).
fn to_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Null => 0.0,
        Value::Bool(b) => if *b { 1.0 } else { 0.0 },
        Value::String(s) => js_number(s),
        _ => f64::NAN,
    }
}

/// What is wrong with an entry (empty when it is fine).
pub fn problems(e: &Value) -> Vec<String> {
    let mut p: Vec<String> = Vec::new();
    if !matches!(e, Value::Object(_) | Value::Array(_)) { return vec!["not an entry".into()] }
    let get = |k: &str| e.as_object().and_then(|o| o.get(k));
    if !matches!(get("id"), Some(Value::String(s)) if !s.is_empty()) { p.push("no id".into()) }
    if !truthy(get("name")) { p.push("no name".into()) }
    if !matches!(get("unit"), Some(Value::String(u)) if u == "bp" || u == "kDa") { p.push("unit must be bp or kDa".into()) }
    match get("sizes") {
        Some(Value::Array(s)) if s.len() >= 2 && !s.iter().any(|v| { let f = to_number(v); !(f > 0.0) || !f.is_finite() }) => {
            for i in 1..s.len() {
                let same = match (&s[i], &s[i - 1]) { (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(), (a, b) => a == b };
                if same { p.push(format!("repeated size {}", display_size(&s[i]))) }
                else if to_number(&s[i]) > to_number(&s[i - 1]) { p.push("sizes must run largest first".into()); break }
            }
        }
        _ => p.push("needs two or more positive sizes".into()),
    }
    match get("verified") {
        Some(Value::Bool(_)) => {}
        _ => p.push("verified must be true or false".into()),
    }
    if get("verified") == Some(&Value::Bool(true)) && !matches!(get("source"), Some(Value::String(s)) if !js_trim(s).is_empty()) {
        p.push("marked verified with no source: say where the sizes were checked".into());
    }
    p
}

fn display_size(v: &Value) -> String {
    match v { Value::Number(n) => js_num_str(n.as_f64().unwrap_or(f64::NAN)), Value::String(s) => s.clone(), other => other.to_string() }
}

fn sorted_desc(v: &[f64]) -> Vec<f64> {
    let mut s = v.to_vec();
    s.sort_by(|a, b| b.partial_cmp(a).unwrap_or(Ordering::Equal));
    s
}

fn built_in(id: &str, name: &str, unit: &str, sizes: Vec<f64>, source: &Option<String>) -> Ladder {
    let src = source.clone().filter(|s| !s.is_empty());
    Ladder {
        id: id.into(), name: name.into(), unit: unit.into(), sizes, verified: src.is_some(),
        note: Some(match &src { Some(s) => format!("Checked against the maker's sheet: {s}"), None => UNVERIFIED_NOTE.into() }),
        source: src,
    }
}

/// The built-in lists: the DNA ladders of `gel`, then the protein ladders. Each is verified only if it records a source.
pub fn library() -> Vec<Ladder> {
    let mut out = Vec::new();
    for l in gel::ladders() { out.push(built_in(&l.id, &l.name, "bp", sorted_desc(&l.bands.iter().map(|&b| b as f64).collect::<Vec<_>>()), &l.source)) }
    for l in crate::gel_image::protein_ladders() { out.push(built_in(l.id, l.name, "kDa", sorted_desc(&l.sizes), &Some(l.source.to_string()))) }
    out
}

/// A ladder from typed sizes: `{ ladder }` or `{ error }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum FromUser { Ok { ladder: Ladder }, Err { error: String } }

pub fn from_user(name: Option<&str>, text: Option<&str>, unit: Option<&str>) -> FromUser {
    let err = |e: &str| FromUser::Err { error: e.into() };
    let nums: Vec<f64> = split_tokens(text.unwrap_or(""), &[',', ';']).iter().map(|t| js_number(t)).collect();
    if nums.iter().any(|n| !(*n > 0.0) || !n.is_finite()) { return err("Every size must be a positive number.") }
    let sizes = sorted_desc(&nums);
    if sizes.len() < 2 { return err("Enter at least two sizes.") }
    for i in 1..sizes.len() { if sizes[i] == sizes[i - 1] { return FromUser::Err { error: format!("The size {} is entered twice.", js_num_str(sizes[i])) } } }
    let nm = name.filter(|n| !n.is_empty());
    let slug = {
        let lower = nm.unwrap_or("ladder").to_lowercase();
        let mut s = String::new();
        let mut run = false;
        for c in lower.chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() { s.push(c); run = false } else if !run { s.push('-'); run = true }
        }
        let s = s.strip_prefix('-').unwrap_or(&s);
        s.strip_suffix('-').unwrap_or(s).to_string()
    };
    let e = Ladder {
        id: format!("user-{slug}"), name: nm.unwrap_or("My ladder").to_string(), unit: if unit == Some("kDa") { "kDa".into() } else { "bp".into() },
        sizes, verified: false, source: Some("entered by the user".into()), note: None,
    };
    let pr = problems(&serde_json::to_value(&e).unwrap());
    if !pr.is_empty() { return FromUser::Err { error: pr.join("; ") } }
    FromUser::Ok { ladder: e }
}

/// The ladder size closest to `size` (by ratio) and how far off it is, in percent. None when there are no sizes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Nearest { pub size: f64, pub percent: f64 }

pub fn nearest(size: f64, sizes: &[f64]) -> Option<Nearest> {
    let mut best: Option<f64> = None;
    for &s in sizes {
        if best.is_none_or(|b| js_ln(size / s).abs() < js_ln(size / b).abs()) { best = Some(s) }
    }
    best.map(|b| Nearest { size: b, percent: (size / b - 1.0) * 100.0 })
}

/// Least squares line of ln size on position: the slope and the rms of the residuals (in ln units).
fn line_fit(pos: &[f64], sizes: &[f64]) -> Option<(f64, f64)> {
    let n = pos.len() as f64;
    let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
    let ls: Vec<f64> = sizes.iter().map(|s| js_ln(*s)).collect();
    for i in 0..pos.len() { sx += pos[i]; sy += ls[i]; sxx += pos[i] * pos[i]; sxy += pos[i] * ls[i] }
    let d = n * sxx - sx * sx;
    if d == 0.0 || d.is_nan() { return None }
    let slope = (n * sxy - sx * sy) / d;
    let ic = (sy - slope * sx) / n;
    let mut ss = 0.0;
    for i in 0..pos.len() { let r = ls[i] - (ic + slope * pos[i]); ss += r * r }
    Some((slope, (ss / n).sqrt()))
}

/// One way of matching the marker bands seen to ladder sizes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate { pub indices: Vec<usize>, pub sizes: Vec<f64>, pub rms: f64, pub percent: f64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Assignment {
    pub best: Candidate,
    pub candidates: Vec<Candidate>,
    pub ambiguous: bool,
    #[serde(rename = "bandsMatched")]
    pub bands_matched: usize,
    #[serde(rename = "ladderSizes")]
    pub ladder_sizes: usize,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Assigned { Ok(Assignment), Err { error: String } }

/// Which ladder sizes are the marker bands seen. `positions`: how far down the lane each band ran (any order);
/// `sizes`: the ladder's sizes (any order). `max_combinations` caps the search (300000 when not given or 0).
pub fn assign(positions: &[f64], sizes: &[f64], max_combinations: Option<f64>) -> Assigned {
    let err = |e: String| Assigned::Err { error: e };
    let mut pos: Vec<f64> = positions.iter().copied().filter(|p| p.is_finite()).collect();
    pos.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let all = sorted_desc(&sizes.iter().copied().filter(|v| *v > 0.0).collect::<Vec<_>>());
    let (n, m) = (pos.len(), all.len());
    if n < 2 { return err("At least two marker bands are needed.".into()) }
    if (1..n).any(|i| pos[i] - pos[i - 1] < 1e-9) { return err("Two marker bands are at the same position.".into()) }
    if n > m { return err(format!("The lane shows {n} bands but the ladder has only {m} sizes: remove bands that are not marker bands, or choose another ladder.")) }
    // every order-preserving choice of n sizes out of m, the largest at the top
    let mut count = 1.0f64;
    for i in 1..=n { count = count * (m - n + i) as f64 / i as f64 }
    let cap = match max_combinations { Some(c) if c != 0.0 && !c.is_nan() => c, _ => 300000.0 };
    if count > cap { return err(format!("Too many ways to match {n} bands to {m} sizes ({}): mark the first marker band and the last one.", js_num_str(js_round(count)))) }
    let mut cands: Vec<Candidate> = Vec::new();
    let mut idx = vec![0usize; n];
    fn rec(k: usize, start: usize, n: usize, m: usize, idx: &mut Vec<usize>, all: &[f64], pos: &[f64], cands: &mut Vec<Candidate>) {
        if k == n {
            let sz: Vec<f64> = idx.iter().map(|&i| all[i]).collect();
            if let Some((slope, rms)) = line_fit(pos, &sz) {
                if slope < 0.0 { cands.push(Candidate { indices: idx.clone(), sizes: sz, rms, percent: rms * 100.0 }) }
            }
            return;
        }
        for i in start..=(m - (n - k)) { idx[k] = i; rec(k + 1, i + 1, n, m, idx, all, pos, cands) }
    }
    rec(0, 0, n, m, &mut idx, &all, &pos, &mut cands);
    if cands.is_empty() { return err("No order of the ladder sizes runs bigger-at-the-top with these positions: check which end of the lane is the top.".into()) }
    cands.sort_by(|a, b| {
        js_or_cmp(a.rms - b.rms)
            .or_else(|| js_or_cmp(a.indices[0] as f64 - b.indices[0] as f64))
            .or_else(|| js_or_cmp(a.indices[n - 1] as f64 - b.indices[n - 1] as f64))
            .unwrap_or(Ordering::Equal)
    });
    let top: Vec<Candidate> = cands.into_iter().take(3).collect();
    let ambiguous = top.len() > 1 && (if top[0].rms == 0.0 { top[1].rms < 1e-6 } else { top[1].rms < 2.0 * top[0].rms });
    let two = n == 2 && m > 2;
    Assigned::Ok(Assignment {
        best: top[0].clone(), ambiguous: if n == 2 { m > 2 } else { ambiguous }, bands_matched: n, ladder_sizes: m,
        note: if two { Some("Two bands fit any two sizes: mark a third marker band to decide.".into()) } else { None },
        candidates: top,
    })
}
