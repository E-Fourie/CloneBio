//! Compare two sequences, with their features. Port of `main:app/js/core/compare.js`.
//!
//! Documents are read as JSON values (`seq`, `name`, `circular`, `molecule`, `features`, `primers`), the way the JS reads its plain
//! objects. Sequences are compared as UTF-16 units, like the JS `charCodeAt` and `slice`. The result is a JSON value shaped like the JS
//! result. Qualifier order matters (it decides the order of the `changes` text), so `serde_json` is built with `preserve_order`.

use crate::align::jsnum;
use crate::docdiff;
use crate::edit::Document;
use serde::Serialize;
use serde_json::{json, Value};

const MAX_ROW: usize = 2_000_000;

fn u16s(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
fn text(v: &[u16]) -> String { String::from_utf16_lossy(v) }

/// `String(v)` for a value read from a plain JS object.
fn jsstr(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => jsnum::to_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().map(|x| if x.is_null() { String::new() } else { jsstr(Some(x)) }).collect::<Vec<_>>().join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_none_or(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

// ── compare ──

fn loc_text(f: &Value) -> String {
    match f.get("locations") {
        Some(Value::Array(a)) => a.iter().map(|l| {
            let n = |k: &str| l.get(k).and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
            format!("{}..{}", jsnum::to_string(n("from") + 1.0), jsnum::to_string(n("to")))
        }).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

fn feat_text(f: &Value) -> String {
    if !truthy(Some(f)) { return String::new() }
    let name = if truthy(f.get("name")) { jsstr(f.get("name")) } else { "(no name)".to_string() };
    format!("{} ({}, {}{})", name, jsstr(f.get("type")), loc_text(f), if f.get("strand").and_then(|s| s.as_f64()) == Some(-1.0) { ", minus strand" } else { "" })
}

/// The typed document model fills in what a plain feature object may lack (an empty `qualifiers`) and orders keys its own way; the
/// result should show the features as they were given, so each feature of the diff is swapped for the input feature it was made from.
fn restore_features(diff: &mut Value, a: &Value, b: &Value) {
    let originals = |doc: &Value| -> Vec<Value> { doc.get("features").and_then(|f| f.as_array()).cloned().unwrap_or_default() };
    let with_qualifiers = |f: &Value| -> Value {
        let mut g = f.clone();
        if let Value::Object(m) = &mut g { m.entry("qualifiers").or_insert_with(|| json!({})); }
        g
    };
    for (side, doc) in [("a", a), ("b", b)] {
        let orig = originals(doc);
        let mut used = vec![false; orig.len()];
        let Some(list) = diff.get_mut("features").and_then(|f| f.as_array_mut()) else { return };
        for entry in list.iter_mut() {
            let Some(f) = entry.get(side).filter(|f| !f.is_null()).cloned() else { continue };
            if let Some(i) = (0..orig.len()).find(|&i| !used[i] && with_qualifiers(&orig[i]) == f) {
                used[i] = true;
                entry[side] = orig[i].clone();
            }
        }
    }
}

/// A changed document-level field shows the values as the input had them.
fn restore_fields(diff: &mut Value, a: &Value, b: &Value) {
    let Some(list) = diff.get_mut("document").and_then(|d| d.as_array_mut()) else { return };
    for entry in list.iter_mut() {
        let field = entry["field"].as_str().unwrap_or("").to_string();
        let Value::Object(m) = entry else { continue };
        for (key, doc) in [("from", a), ("to", b)] {
            match doc.get(&field) { Some(v) => { m.insert(key.into(), v.clone()); } None => { m.remove(key); } }
        }
    }
}

/// Compares two documents `a` and `b`. `max_text` is the longest piece of changed text kept in `diff` (default 40).
/// The result has `diff`, `identity`, `common`, `lengthA`, `lengthB`, `coarse`, `segments`, `rows` and `features`.
pub fn compare(a: &Value, b: &Value, max_text: Option<f64>) -> Value {
    let as_doc = |v: &Value| -> Document {
        // a plain JS object may hold anything: read each field the way the JS would use it, so a stray type never drops the whole document
        let falsy_none = |k: &str| if truthy(v.get(k)) { Some(jsstr(v.get(k))) } else { None };
        Document {
            name: falsy_none("name"), molecule: falsy_none("molecule"), seq: if truthy(v.get("seq")) { jsstr(v.get("seq")) } else { String::new() },
            circular: if truthy(v.get("circular")) { Some(true) } else { None },
            features: v.get("features").and_then(|f| f.as_array()).map(|l| l.iter().map(|f| serde_json::from_value(f.clone()).unwrap_or_default()).collect()).unwrap_or_default(),
            primers: v.get("primers").and_then(|p| p.as_array()).map(|l| l.iter().map(|p| serde_json::from_value(p.clone()).unwrap_or_default()).collect()),
            ..Default::default()
        }
    };
    let limit = match max_text.unwrap_or(40.0) { x if x != 0.0 && !x.is_nan() => x.max(0.0) as usize, _ => 60 };
    let mut diff = serde_json::to_value(docdiff::diff(&as_doc(a), &as_doc(b), Some(limit))).unwrap();
    restore_features(&mut diff, a, b);
    restore_fields(&mut diff, a, b);
    let (sa, sb) = (u16s(&jsstr(a.get("seq"))), u16s(&jsstr(b.get("seq"))));
    let se = docdiff::seq_edits(&jsstr(a.get("seq")), &jsstr(b.get("seq")));
    let mut segments: Vec<Value> = Vec::new();
    let (mut ia, mut ib, mut common) = (0usize, 0usize, 0usize);
    let (mut row_a, mut row_b): (Vec<u16>, Vec<u16>) = (Vec::new(), Vec::new());
    let mut marks = String::new();
    let (mut row_len, mut rows_cut) = (0usize, false);
    let mut push = |x: &[u16], y: &[u16], m: String| {
        if row_len > MAX_ROW { rows_cut = true; return }
        row_a.extend_from_slice(x); row_b.extend_from_slice(y); marks.push_str(&m); row_len += x.len();
    };
    for e in &se.edits {
        if e.at > ia {
            let n = e.at - ia;
            segments.push(json!({ "kind": "same", "aFrom": ia, "aTo": e.at, "bFrom": ib, "bTo": ib + n }));
            push(&sa[ia..e.at], &sb[ib..ib + n], "|".repeat(n));
            common += n; ib += n; ia = e.at;
        }
        let (del, ins) = (&u16s(&e.del), &u16s(&e.ins));
        segments.push(json!({ "kind": "change", "aFrom": ia, "aTo": ia + del.len(), "bFrom": ib, "bTo": ib + ins.len(), "a": text(del), "b": text(ins) }));
        let w = del.len().max(ins.len());
        let pad = |v: &[u16]| { let mut o = v.to_vec(); o.resize(w, b'-' as u16); o };
        let m: String = (0..w).map(|k| if k < del.len() && k < ins.len() { '.' } else { ' ' }).collect();
        push(&pad(del), &pad(ins), m);
        ia += del.len(); ib += ins.len();
    }
    if ia < sa.len() {
        let n = sa.len() - ia;
        segments.push(json!({ "kind": "same", "aFrom": ia, "aTo": sa.len(), "bFrom": ib, "bTo": ib + n }));
        push(&sa[ia..], &sb[ib.min(sb.len())..(ib + n).min(sb.len())], "|".repeat(n));
        common += n;
    }
    let longest = sa.len().max(sb.len());
    let feat_list = diff["features"].as_array().unwrap();
    let features: Vec<Value> = feat_list.iter().filter(|f| f["kind"] != "unchanged").map(|f| {
        let kind = f["kind"].as_str().unwrap();
        let by = f.get("by").and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
        let t = match kind {
            "added" => format!("Only in the second: {}", feat_text(&f["b"])),
            "removed" => format!("Only in the first: {}", feat_text(&f["a"])),
            "moved" => format!("{} sits {}{}{} in the second", feat_text(&f["a"]), jsnum::to_string(by.abs()), if by.abs() == 1.0 { " base" } else { " bases" }, if by > 0.0 { " further along" } else { " earlier" }),
            _ => format!("{} differs: {}", feat_text(&f["a"]), f["changes"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect::<Vec<_>>().join(", ")),
        };
        json!({ "kind": kind, "a": f["a"], "b": f["b"], "text": t })
    }).collect();
    json!({
        "diff": diff, "identity": if longest > 0 { common as f64 / longest as f64 } else { 1.0 }, "common": common, "lengthA": sa.len(), "lengthB": sb.len(),
        "coarse": se.coarse, "segments": segments, "rows": { "a": text(&row_a), "b": text(&row_b), "marks": marks, "cut": rows_cut }, "features": features,
    })
}

/// One block of the wrapped text view.
#[derive(Clone, Debug, Serialize)]
pub struct Block { pub at: usize, pub a: String, pub marks: String, pub b: String }

/// Wraps the gapped rows into blocks of `width` columns for a text view (`at` = first base of `a` shown, 1-based).
/// `width` is read like the JS `width | 0 || 60`, with a floor of 10.
pub fn blocks(a: &str, marks: &str, b: &str, width: Option<f64>) -> Vec<Block> {
    // ToInt32: not finite is 0, otherwise the truncated value modulo 2^32, as a signed number
    let to_int32 = |x: f64| -> i64 {
        if !x.is_finite() { return 0 }
        let v = (x.trunc() as i128).rem_euclid(1 << 32) as i64;
        if v >= 1 << 31 { v - (1 << 32) } else { v }
    };
    let w0 = to_int32(width.unwrap_or(0.0));
    let w = (if w0 != 0 { w0 } else { 60 }).max(10) as usize;
    let (ua, um, ub) = (u16s(a), u16s(marks), u16s(b));
    let slice = |v: &[u16], i: usize| text(&v[i.min(v.len())..(i + w).min(v.len())]);
    let mut out = Vec::new();
    let mut at = 1usize;
    let mut i = 0;
    while i < ua.len() {
        let seg = &ua[i..(i + w).min(ua.len())];
        out.push(Block { at, a: text(seg), marks: slice(&um, i), b: slice(&ub, i) });
        at += seg.iter().filter(|c| **c != b'-' as u16).count();
        i += w;
    }
    out
}
