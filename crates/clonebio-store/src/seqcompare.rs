//! Putting two versions of a sequence file side by side. Port of `main:app/js/store/seqcompare.js`.
//! Documents are the plain parsed objects (`seq`, `circular`, `features`, `name`, `molecule`, `meta`).

use crate::js::{join_s, num_str, to_s, truthy, truthy_opt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// An annotation as the summary shows it. A number that was not one (JS NaN) is `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Brief {
    #[serde(rename = "type")]
    pub kind: String,
    pub label: String,
    pub start: Option<f64>,
    pub end: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub identical: bool,
    #[serde(rename = "sameSequence")]
    pub same_sequence: bool,
    #[serde(rename = "sameShape")]
    pub same_shape: bool,
    #[serde(rename = "lengthA")]
    pub length_a: usize,
    #[serde(rename = "lengthB")]
    pub length_b: usize,
    #[serde(rename = "firstDifference")]
    pub first_difference: i64,
    #[serde(rename = "onlyA")]
    pub only_a: Vec<Brief>,
    #[serde(rename = "onlyB")]
    pub only_b: Vec<Brief>,
    #[serde(rename = "changedNote")]
    pub changed_note: bool,
}

fn label_of(f: &Value) -> String {
    for k in ["name", "label", "gene", "product"] {
        if let Some(Value::String(s)) = f.get(k) { if !s.is_empty() { return s.clone() } }
    }
    if let Some(q) = f.get("qualifiers").filter(|q| truthy(q)) {
        for k in ["label", "gene", "product"] {
            if let Some(first) = q.get(k).filter(|v| truthy(v)).and_then(|v| v.get(0)).filter(|v| truthy(v)) { return to_s(first) }
        }
    }
    String::new()
}
fn locs(f: &Value) -> Option<&Vec<Value>> { f.get("locations").and_then(Value::as_array).filter(|a| !a.is_empty()) }
fn minus(v: Option<&Value>) -> &'static str { if v.and_then(Value::as_f64) == Some(-1.0) { "-" } else { "+" } }
fn places_of(f: &Value) -> String {
    if let Some(ls) = locs(f) {
        ls.iter().map(|l| format!("{},{},{}", join_s(l.get("from")), join_s(l.get("to")), minus(l.get("strand")))).collect::<Vec<_>>().join(";")
    } else {
        let m = if f.get("strand").and_then(Value::as_f64) == Some(-1.0) || f.get("strand").and_then(Value::as_str) == Some("-") { "-" } else { "+" };
        format!("{},{},{}", join_s(f.get("start")), join_s(f.get("end")), m)
    }
}
fn or_empty(v: Option<&Value>) -> String { match v { Some(x) if truthy(x) => to_s(x), _ => String::new() } }
fn key_of(f: &Value) -> String { format!("{}|{}|{}|{}", or_empty(f.get("type")), places_of(f), minus(f.get("strand")), label_of(f)) }
fn num(v: Option<&Value>) -> f64 { v.and_then(Value::as_f64).unwrap_or(f64::NAN) }
fn span_of(f: &Value) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut push = |a: f64, b: f64| { lo = if a.is_nan() || lo.is_nan() { f64::NAN } else { lo.min(a) }; hi = if b.is_nan() || hi.is_nan() { f64::NAN } else { hi.max(b) } };
    match locs(f) {
        Some(ls) => for l in ls { push(num(l.get("from")), num(l.get("to"))) },
        None => push(num(f.get("start")), num(f.get("end"))),
    }
    (lo, hi)
}
fn brief(f: &Value) -> Brief {
    let (s, e) = span_of(f);
    Brief { kind: or_empty(f.get("type")), label: label_of(f), start: if s.is_nan() { None } else { Some(s) }, end: if e.is_nan() { None } else { Some(e) } }
}

/// the features of `x` that `y` does not have, counting repeats
fn missing_from(x: &[Value], y: &[Value]) -> Vec<Brief> {
    let mut count: HashMap<String, i64> = HashMap::new();
    for f in y { *count.entry(key_of(f)).or_insert(0) += 1 }
    let mut out = vec![];
    for f in x {
        let k = key_of(f);
        let c = count.get(&k).copied().unwrap_or(0);
        if c > 0 { count.insert(k, c - 1); } else { out.push(brief(f)) }
    }
    out
}

fn feats(d: &Value) -> Vec<Value> { d.get("features").and_then(Value::as_array).cloned().unwrap_or_default() }
fn units(d: &Value) -> Vec<u16> {
    match d.get("seq") { Some(v) if truthy(v) => to_s(v).to_lowercase().encode_utf16().collect(), _ => vec![] }
}

pub fn compare_docs(a: &Value, b: &Value) -> Comparison {
    let (sa, sb) = (units(a), units(b));
    let same_sequence = sa == sb;
    let same_shape = truthy_opt(a.get("circular")) == truthy_opt(b.get("circular"));
    let mut first_difference = -1;
    if !same_sequence {
        let n = sa.len().min(sb.len());
        let mut i = 0;
        while i < n && sa[i] == sb[i] { i += 1 }
        first_difference = i as i64;
    }
    let (fa, fb) = (feats(a), feats(b));
    let (only_a, only_b) = (missing_from(&fa, &fb), missing_from(&fb, &fa));
    let identical = same_sequence && same_shape && only_a.is_empty() && only_b.is_empty();
    let note = |d: &Value| {
        let def = d.get("meta").and_then(|m| m.get("definition")).filter(|v| truthy(v)).cloned().unwrap_or(Value::String(String::new()));
        let nm = d.get("name").filter(|v| truthy(v)).cloned().unwrap_or(Value::String(String::new()));
        let mol = d.get("molecule").filter(|v| truthy(v)).cloned().unwrap_or(Value::String(String::new()));
        Value::Array(vec![nm, def, mol]).to_string()
    };
    Comparison { identical, same_sequence, same_shape, length_a: sa.len(), length_b: sb.len(), first_difference, only_a, only_b, changed_note: identical && note(a) != note(b) }
}

fn plural(n: usize, w: &str) -> String { format!("{n} {w}{}", if n == 1 { "" } else { "s" }) }
fn show_feature(f: &Brief) -> String {
    let lab = if f.label.is_empty() { String::new() } else { format!("{} ", f.label) };
    let kind = if f.kind.is_empty() { "feature" } else { &f.kind };
    let pos = match f.start { Some(s) => format!(" {}..{}", num_str(s), f.end.map_or("NaN".into(), num_str)), None => String::new() };
    format!("{lab}({kind}{pos})")
}

/// Plain English lines for a window. `labels` are the names of the two versions (defaults "the original" and "the other copy").
pub fn describe(cmp: &Comparison, labels: Option<(&str, &str)>) -> Vec<String> {
    let a = labels.map(|l| l.0).filter(|s| !s.is_empty()).unwrap_or("the original");
    let b = labels.map(|l| l.1).filter(|s| !s.is_empty()).unwrap_or("the other copy");
    let mut out = vec![];
    if cmp.identical {
        out.push("The sequence and its annotations are the same in both files.".to_string());
        if cmp.changed_note { out.push("Only the name or description text differs.".into()) }
        return out;
    }
    if cmp.same_sequence { out.push(format!("The sequence is the same in both files ({}).", plural(cmp.length_a, "base"))) }
    else { out.push(format!("The sequences differ: {a} has {}, {b} has {}, and they first differ at position {}.", plural(cmp.length_a, "base"), plural(cmp.length_b, "base"), cmp.first_difference + 1)) }
    if !cmp.same_shape { out.push("One is circular and the other is linear.".into()) }
    let mut list = |who: &str, fs: &[Brief]| {
        if !fs.is_empty() {
            let more = if fs.len() > 5 { format!(" and {} more", fs.len() - 5) } else { String::new() };
            out.push(format!("Only in {who}: {}{more}.", fs.iter().take(5).map(show_feature).collect::<Vec<_>>().join(", ")));
        }
    };
    list(a, &cmp.only_a);
    list(b, &cmp.only_b);
    out
}
