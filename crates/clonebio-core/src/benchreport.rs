//! A report of a gel or blot measurement that a reviewer can follow. Pure functions; no clock (a time stamp, if any, comes from the edit log).
//! Port of `main:app/js/core/benchreport.js`.
//!
//! The input and the report are JSON values, because the JS reads loose objects (a missing field prints as "undefined", an unknown setting is
//! listed as it came). `input.provenance` is the provenance of the original file; `input.log` is the entries of the edit log (an array);
//! `input.settings` is `{ polarity, background: { method, ... }, sizeModel, display: { black, white, gamma, invert } }`; `input.bands` is a list of
//! `{ lane, label, band, rf, size, sizeOutside, integratedDensity, percentOfLane, saturated, relative }`; `input.ladder` is `{ name, unit, source, verified }`.

use crate::blot::{self, Display, EditEntry};
use crate::scene::{js_num, js_str, to_fixed, to_precision};
use serde_json::{json, Map, Value};

/// The column names of the CSV, in order.
pub const CSV_COLUMNS: [&str; 14] = ["lane", "label", "band", "rf", "size", "size_outside_markers", "integrated_density", "percent_of_lane", "saturated", "relative", "background_method", "polarity", "original_sha256", "software_version"];

/// `String(v)` where `None` is undefined.
fn s(v: Option<&Value>) -> String { match v { None => "undefined".to_string(), Some(v) => js_str(v) } }

fn truthy(v: Option<&Value>) -> bool {
    match v { None | Some(Value::Null) => false, Some(Value::Bool(b)) => *b, Some(Value::Number(x)) => x.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()), Some(Value::String(t)) => !t.is_empty(), _ => true }
}

/// `show`: a value for a person, or "not recorded".
fn show(v: Option<&Value>) -> String { match v { None | Some(Value::Null) => "not recorded".into(), Some(Value::String(t)) if t.is_empty() => "not recorded".into(), Some(v) => js_str(v) } }

fn fnum(v: Option<&Value>) -> Option<f64> { match v { Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()), _ => None } }

/// `Number.isFinite(v) ? Number(v.toFixed(d)) : null`.
fn num(v: Option<&Value>, d: usize) -> Value {
    match fnum(v) { Some(f) => Value::from(to_fixed(f, d).parse::<f64>().unwrap()), None => Value::Null }
}

/// `JSON.stringify` as JavaScript writes it (compact; numbers the JS way).
pub fn js_json(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => { let f = n.as_f64().unwrap_or(f64::NAN); if f.is_finite() { js_num(f) } else { "null".into() } }
        Value::String(t) => serde_json::to_string(t).unwrap(),
        Value::Array(a) => format!("[{}]", a.iter().map(js_json).collect::<Vec<_>>().join(",")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}:{}", serde_json::to_string(k).unwrap(), js_json(v))).collect::<Vec<_>>().join(",")),
    }
}

/// `Object.keys(v).length` for the values the JS meets.
fn key_count(v: &Value) -> usize { match v { Value::Object(o) => o.len(), Value::Array(a) => a.len(), Value::String(t) => t.encode_utf16().count(), _ => 0 } }

fn entries_of(log: Option<&Value>) -> Vec<Value> {
    match log {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Object(o)) => o.get("entries").and_then(|e| e.as_array()).cloned().unwrap_or_default(),
        _ => vec![],
    }
}

/// Plain findings for a person about to publish: what the edit log and the display settings say, and nothing else (`blot::integrity`).
/// The entries and settings are plain JSON; each is read the way the JS reads it (a stray type never stops the report).
pub fn integrity(entries: &[Value], display: &Value) -> Value {
    let log: Vec<EditEntry> = entries.iter().map(|e| EditEntry {
        n: 0, op: s(e.get("op")), cls: e.get("cls").and_then(|c| c.as_str()).unwrap_or("").to_string(), params: Value::Null, at: Value::Null,
    }).collect();
    let d = Display {
        black: fnum(display.get("black")),
        white: display.get("white").and_then(|w| w.as_f64()),
        gamma: display.get("gamma").and_then(|g| g.as_f64()),
        invert: display.get("invert").cloned(),
    };
    serde_json::to_value(blot::integrity(&log, Some(&d))).unwrap()
}

fn put(m: &mut Map<String, Value>, k: &str, v: Option<&Value>) { if let Some(v) = v { m.insert(k.to_string(), v.clone()); } }

/// Builds the report: the file, the settings, what was done to the picture, the integrity findings, every band, and sections of text.
pub fn build(input: &Value) -> Value {
    let empty = Value::Object(Map::new());
    let input = if input.is_null() { &empty } else { input };
    let prov = input.get("provenance").filter(|p| truthy(Some(p)));
    let st = input.get("settings").filter(|x| truthy(Some(x))).unwrap_or(&empty);
    let bg_default = json!({ "method": "none" });
    let bg = st.get("background").filter(|x| truthy(Some(x))).unwrap_or(&bg_default);
    let entries = if truthy(input.get("log")) { entries_of(input.get("log")) } else { vec![] };
    let display_default = empty.clone();
    let integ = integrity(&entries, st.get("display").filter(|x| truthy(Some(x))).unwrap_or(&display_default));
    let edits: Vec<Value> = entries.iter().map(|e| { let mut m = Map::new(); for k in ["n", "op", "cls", "params", "at"] { put(&mut m, k, e.get(k)) } Value::Object(m) }).collect();
    let bands: Vec<Value> = input.get("bands").and_then(|b| b.as_array()).cloned().unwrap_or_default().iter().map(|b| {
        let mut m = Map::new();
        put(&mut m, "lane", b.get("lane"));
        m.insert("label".into(), if truthy(b.get("label")) { b["label"].clone() } else { Value::String(String::new()) });
        put(&mut m, "band", b.get("band"));
        m.insert("rf".into(), num(b.get("rf"), 4));
        m.insert("size".into(), match fnum(b.get("size")) { Some(f) => Value::from(to_precision(f, 4).parse::<f64>().unwrap()), None => Value::Null });
        m.insert("sizeOutside".into(), Value::Bool(truthy(b.get("sizeOutside"))));
        m.insert("integratedDensity".into(), num(b.get("integratedDensity"), 0));
        m.insert("percentOfLane".into(), num(b.get("percentOfLane"), 2));
        m.insert("saturated".into(), Value::Bool(truthy(b.get("saturated"))));
        m.insert("relative".into(), match b.get("relative") { None | Some(Value::Null) => Value::Null, Some(v) => v.clone() });
        Value::Object(m)
    }).collect();
    let software = json!({ "name": "CloneBio", "version": show(input.get("version")) });
    let original = prov.map(|p| { let mut m = Map::new(); for k in ["name", "bytes", "sha256", "width", "height", "bitDepth", "channels"] { put(&mut m, k, p.get(k)) } Value::Object(m) });
    let ladder = input.get("ladder").filter(|x| truthy(Some(x))).map(|l| {
        let mut m = Map::new();
        put(&mut m, "name", l.get("name"));
        put(&mut m, "unit", l.get("unit"));
        m.insert("source".into(), if truthy(l.get("source")) { l["source"].clone() } else { Value::Null });
        m.insert("verified".into(), Value::Bool(truthy(l.get("verified"))));
        Value::Object(m)
    });
    let mut sections: Vec<Value> = vec![];
    let mut section = |h: &str, lines: Vec<String>| sections.push(json!({ "heading": h, "lines": lines }));
    section("What was measured", match &original {
        Some(o) => vec![format!("File: {}", s(o.get("name"))), format!("SHA-256 of the original file: {}", s(o.get("sha256"))),
            format!("Size of the file: {} bytes; picture {} by {} pixels, {} bits, {} channel(s)", s(o.get("bytes")), s(o.get("width")), s(o.get("height")), show(o.get("bitDepth")), show(o.get("channels")))],
        None => vec!["The original file was not recorded for this picture, so the measurements cannot be tied to a file.".to_string()],
    });
    let extra: Vec<String> = bg.as_object().map(|o| o.iter().filter(|(k, _)| *k != "method").map(|(k, v)| format!("{} {}", k, js_str(v))).collect()).unwrap_or_default();
    let ladder_text = match &ladder {
        Some(l) => format!("; ladder {} in {}{}", show(l.get("name")), show(l.get("unit")),
            if truthy(l.get("verified")) { format!(" (source: {})", show(l.get("source"))) } else { format!(" (sizes not verified against a source: {})", if truthy(l.get("source")) { s(l.get("source")) } else { "no source recorded".into() }) }),
        None => String::new(),
    };
    section("Settings", vec![
        format!("Polarity: {}", show(st.get("polarity"))),
        format!("Background method: {}{}", show(bg.get("method")), if extra.is_empty() { String::new() } else { format!(" ({})", extra.join(", ")) }),
        format!("Size model: {}{}", show(st.get("sizeModel")), ladder_text),
    ]);
    section("What was done to the picture", if edits.is_empty() { vec!["No edits were logged.".to_string()] } else {
        edits.iter().map(|e| format!("{}. {} ({}){}{}", s(e.get("n")), s(e.get("op")), s(e.get("cls")),
            match e.get("params") { Some(p) if truthy(Some(p)) && key_count(p) > 0 => format!(" {}", js_json(p)), _ => String::new() },
            if truthy(e.get("at")) { format!(" at {}", s(e.get("at"))) } else { String::new() })).collect()
    });
    let mut findings: Vec<String> = integ["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect();
    findings.push(integ["figureNote"].as_str().unwrap().to_string());
    section("Integrity findings", findings);
    section("Bands", if bands.is_empty() { vec!["No bands were measured.".to_string()] } else {
        bands.iter().map(|b| format!("Lane {}{}, band {}: Rf {}{}, integrated density {}, {}% of the lane{}{}", s(b.get("lane")),
            if truthy(b.get("label")) { format!(" ({})", s(b.get("label"))) } else { String::new() }, s(b.get("band")), show(b.get("rf")),
            if !b["size"].is_null() { format!(", size {}{}", if b["sizeOutside"] == true { "~" } else { "" }, s(b.get("size"))) } else { String::new() },
            show(b.get("integratedDensity")), show(b.get("percentOfLane")),
            if !b["relative"].is_null() { format!(", relative {}", s(b.get("relative"))) } else { String::new() },
            if b["saturated"] == true { ", SATURATED" } else { "" })).collect()
    });
    if let Some(Value::Array(notes)) = input.get("notes") { if !notes.is_empty() { section("Notes", notes.iter().map(js_str).collect()) } }
    section("Software", vec![format!("{} version {}. Measurements were made on the stored pixel values, not on what the screen shows.", software["name"].as_str().unwrap(), software["version"].as_str().unwrap())]);
    let mut out = Map::new();
    let title = if truthy(input.get("title")) { input.get("title").cloned() } else { match &original { Some(o) => o.get("name").cloned(), None => Some(Value::String("Gel or blot report".into())) } };
    if let Some(t) = title { out.insert("title".into(), t); }
    out.insert("software".into(), software);
    out.insert("original".into(), original.unwrap_or(Value::Null));
    let or_null = |k: &str| if truthy(st.get(k)) { st[k].clone() } else { Value::Null };
    out.insert("settings".into(), json!({ "polarity": or_null("polarity"), "background": bg, "sizeModel": or_null("sizeModel"), "display": or_null("display") }));
    out.insert("ladder".into(), ladder.unwrap_or(Value::Null));
    out.insert("edits".into(), Value::Array(edits));
    out.insert("integrity".into(), integ);
    out.insert("bands".into(), Value::Array(bands));
    out.insert("notes".into(), if truthy(input.get("notes")) { input["notes"].clone() } else { Value::Array(vec![]) });
    out.insert("sections".into(), Value::Array(sections));
    Value::Object(out)
}

/// The report as plain text: the title, then each section under its heading.
pub fn to_text(report: &Value) -> String {
    let title = s(report.get("title"));
    let tl = title.encode_utf16().count();
    let mut out: Vec<String> = vec![title, "=".repeat(tl.min(60)), String::new()];
    for sec in report["sections"].as_array().cloned().unwrap_or_default() {
        let h = s(sec.get("heading"));
        out.push(h.clone());
        out.push("-".repeat(h.encode_utf16().count()));
        for l in sec["lines"].as_array().cloned().unwrap_or_default() { out.push(js_str(&l)) }
        out.push(String::new());
    }
    out.join("\n")
}

fn cell(v: Option<&Value>) -> String {
    let mut t = match v { None | Some(Value::Null) => String::new(), Some(v) => js_str(v) };
    let first = t.chars().next();
    let plain_number = {
        let b = t.strip_prefix('-').unwrap_or(&t);
        let (int, frac) = match b.split_once('.') { Some((i, f)) => (i, Some(f)), None => (b, None) };
        !int.is_empty() && int.bytes().all(|c| c.is_ascii_digit()) && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|c| c.is_ascii_digit()))
    };
    if matches!(first, Some('=' | '+' | '-' | '@' | '\t' | '\r')) && !plain_number { t = format!("'{t}") }
    format!("\"{}\"", t.replace('"', "\"\""))
}

/// One row per band, every field quoted; a cell that starts like a formula is made safe with a leading apostrophe.
pub fn to_csv(report: &Value) -> String {
    let mut rows: Vec<String> = vec![CSV_COLUMNS.iter().map(|c| cell(Some(&Value::String(c.to_string())))).collect::<Vec<_>>().join(",")];
    let yes = |b: &Value| Value::String(if truthy(Some(b)) { "yes".into() } else { "no".into() });
    for b in report["bands"].as_array().cloned().unwrap_or_default() {
        let cells: Vec<Value> = vec![b["lane"].clone(), b["label"].clone(), b["band"].clone(), b["rf"].clone(), b["size"].clone(), yes(&b["sizeOutside"]), b["integratedDensity"].clone(), b["percentOfLane"].clone(), yes(&b["saturated"]), b["relative"].clone(),
            report["settings"]["background"]["method"].clone(), report["settings"]["polarity"].clone(),
            if report["original"].is_null() { Value::String(String::new()) } else { report["original"]["sha256"].clone() }, report["software"]["version"].clone()];
        rows.push(cells.iter().map(|c| cell(Some(c))).collect::<Vec<_>>().join(","));
    }
    format!("{}\n", rows.join("\n"))
}
