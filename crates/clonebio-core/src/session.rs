//! Choosing what fits in the saved session. Port of `main:app/js/core/session.js`.
//!
//! The open items are kept for the next start in a small store that has a size limit. When the open documents together are
//! too big, something has to be left out. This decides what, in a way that never throws away the only copy of someone's work
//! without saying so:
//!   1. items that are not documents (they are tiny) always stay;
//!   2. documents that exist only here (never saved to a file, or with unsaved edits) come next;
//!   3. documents that are saved and unchanged come last, because their file still has them.
//!
//! Within a group, smaller documents are kept first so that as many as possible fit. Sizes are the length of the item's JSON
//! text in UTF-16 units, as the JS counts them. Items are plain JSON: `{ k: 'doc' | 'gel' | ..., name, path?, dirty?, ... }`.

use serde::Serialize;
use serde_json::{Map, Value};

pub const DEFAULT_CAP: f64 = 4e6;

/// What was left out of the saved session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dropped {
    pub index: usize,
    pub name: Value,
    pub size: usize,
    /// True when the item's file does not hold its content (so leaving it out loses work unless it is saved).
    #[serde(rename = "onlyCopy")]
    pub only_copy: bool,
}

/// The outcome of [`pack`]: `kept_indexes` are the items that were kept, in their original order.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Packed {
    #[serde(rename = "keptIndexes")]
    pub kept_indexes: Vec<usize>,
    pub dropped: Vec<Dropped>,
    pub size: usize,
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        _ => true,
    }
}

/// The length `JSON.stringify(v).length` would have.
fn js_json_len(v: &Value) -> usize { serde_json::to_string(v).unwrap_or_default().encode_utf16().count() }

/// A document is the only copy when it was never saved to a file or has edits the file does not have.
pub fn only_copy(it: &Value) -> bool { it.get("k").and_then(Value::as_str) == Some("doc") && (!truthy(it.get("path")) || truthy(it.get("dirty"))) }

fn is_doc(it: &Value) -> bool { it.get("k").and_then(Value::as_str) == Some("doc") }

/// Decides what fits. `cap` is the largest allowed size of the saved text (default 4,000,000); `extra` holds fields that
/// are added to the saved text (active tab, space).
pub fn pack(items: &[Value], cap: Option<f64>, extra: Option<&Map<String, Value>>) -> Packed {
    let cap = cap.unwrap_or(DEFAULT_CAP);
    let sizes: Vec<usize> = items.iter().map(|it| js_json_len(it) + 1).collect();
    // room for the wrapper that carries the active tab and the active space
    let mut wrapper = Map::new();
    wrapper.insert("items".into(), Value::Array(vec![]));
    wrapper.insert("active".into(), Value::from(-1));
    if let Some(e) = extra { for (k, v) in e { wrapper.insert(k.clone(), v.clone()); } }
    let mut used = js_json_len(&Value::Object(wrapper)) + 16;
    let mut keep = vec![false; items.len()];
    let order = |group: &dyn Fn(usize) -> bool| -> Vec<usize> {
        let mut v: Vec<usize> = (0..items.len()).filter(|&i| group(i)).collect();
        v.sort_by(|&a, &b| sizes[a].cmp(&sizes[b]).then(a.cmp(&b)));
        v
    };
    // tiny items always stay, even if the total is then over the cap (they are a few hundred characters each)
    for i in order(&|i| !is_doc(&items[i])) { keep[i] = true; used += sizes[i] }
    let groups: [&dyn Fn(usize) -> bool; 2] = [&|i| only_copy(&items[i]), &|i| is_doc(&items[i]) && !only_copy(&items[i])];
    for g in groups {
        for i in order(g) { if (used + sizes[i]) as f64 <= cap { keep[i] = true; used += sizes[i] } }
    }
    let kept_indexes: Vec<usize> = (0..items.len()).filter(|&i| keep[i]).collect();
    let dropped = items.iter().enumerate().filter(|(i, _)| !keep[*i]).map(|(i, it)| Dropped {
        index: i, name: if truthy(it.get("name")) { it["name"].clone() } else { Value::String("Untitled".into()) }, size: sizes[i], only_copy: only_copy(it),
    }).collect();
    Packed { kept_indexes, dropped, size: used }
}

/// The text to store, with `active` given as an index into the original item list (-1 for none).
pub fn serialise(items: &[Value], packed: &Packed, active: i64, extra: Option<&Map<String, Value>>) -> String {
    let kept: Vec<Value> = packed.kept_indexes.iter().map(|&i| items[i].clone()).collect();
    let pos = packed.kept_indexes.iter().position(|&i| i as i64 == active).map_or(-1, |p| p as i64);
    let mut m = Map::new();
    m.insert("items".into(), Value::Array(kept));
    m.insert("active".into(), Value::from(pos));
    if let Some(e) = extra { for (k, v) in e { m.insert(k.clone(), v.clone()); } }
    serde_json::to_string(&Value::Object(m)).unwrap_or_default()
}

fn js_string(v: &Value) -> String {
    match v { Value::String(s) => s.clone(), Value::Null => "null".into(), other => other.to_string() }
}

/// What to tell the person, or "" when nothing needs saying. Documents that are saved and unchanged are left out quietly:
/// their files still hold them.
pub fn warning(dropped: &[Dropped]) -> String {
    let lost: Vec<&Dropped> = dropped.iter().filter(|d| d.only_copy).collect();
    if lost.is_empty() { return String::new() }
    let names = lost.iter().take(3).map(|d| format!("\"{}\"", js_string(&d.name))).collect::<Vec<_>>().join(", ")
        + &if lost.len() > 3 { format!(" and {} more", lost.len() - 3) } else { String::new() };
    let one = lost.len() == 1;
    format!("{}{names}{} too big to keep for the next start. Save {} to a file so nothing is lost.",
        if one { "The open document " } else { "These open documents: " }, if one { " is" } else { " are" }, if one { "it" } else { "them" })
}
