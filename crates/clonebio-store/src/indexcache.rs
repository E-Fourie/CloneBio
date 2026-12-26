//! The optional folder index, as text in and text out. Port of `main:app/js/store/indexcache.js`.

use crate::js::is_finite_opt;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const SCHEMA: i64 = 1;

/// The first line and then one line per entry, each ending in a newline.
pub fn serialise(entries: &[Value], device: Option<&str>, built: Option<&str>) -> String {
    let mut head = Map::new();
    head.insert("kind".into(), json!("index"));
    head.insert("schema".into(), json!(SCHEMA));
    if let Some(d) = device { head.insert("device".into(), json!(d)); }
    if let Some(b) = built { head.insert("built".into(), json!(b)); }
    let mut lines = vec![Value::Object(head).to_string()];
    for e in entries { lines.push(e.to_string()) }
    lines.join("\n") + "\n"
}

/// rel -> entry in the order first seen, or None when the text is not a usable index for this device.
pub fn parse(text: &str, device: &str) -> Option<Vec<(String, Value)>> {
    if text.is_empty() { return None }
    let lines: Vec<&str> = text.split('\n').collect();
    let head: Value = serde_json::from_str(lines[0]).ok()?;
    if head.get("kind").and_then(Value::as_str) != Some("index") || head.get("schema").and_then(Value::as_i64) != Some(SCHEMA) || head.get("device").and_then(Value::as_str) != Some(device) { return None }
    let mut out: Vec<(String, Value)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for l in &lines[1..] {
        if l.is_empty() { continue }
        let Ok(e) = serde_json::from_str::<Value>(l) else { continue };
        let Some(rel) = e.get("rel").and_then(Value::as_str).map(str::to_string) else { continue };
        if !is_finite_opt(e.get("size")) || !is_finite_opt(e.get("mtimeMs")) { continue }
        match at.get(&rel) {
            Some(&i) => out[i].1 = e,
            None => { at.insert(rel.clone(), out.len()); out.push((rel, e)) }
        }
    }
    Some(out)
}

/// A line is used only if the file still has the same size and modification time.
pub fn is_current(entry: Option<&Value>, size: &Value, mtime_ms: &Value) -> bool {
    entry.is_some_and(|e| e.get("size") == Some(size) && e.get("mtimeMs") == Some(mtime_ms))
}
