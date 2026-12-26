//! The one-time rescue of what the old versions kept only in the browser's own storage, planned as pure functions.
//! Port of `main:app/js/store/legacy-plan.js`. The main process does the writing; this decides what to write and what the new device
//! state should hold. Nothing in the old data is ever deleted by this.

use crate::js::{to_s, truthy_opt};
use crate::legacykeys::{self as lk, Parsed, Problem};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

/// What was found out about a saved document's file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inspection {
    #[serde(rename = "seqHash")]
    pub seq_hash: String,
    pub features: usize,
    pub primers: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stats { #[serde(rename = "seqHash")] pub seq_hash: String, pub features: usize, pub primers: usize }

fn items_of(parsed: &Parsed) -> Vec<&Value> { parsed.session.as_ref().map_or(vec![], |s| s.items.iter().collect()) }
fn docs(parsed: &Parsed) -> Vec<&Value> { items_of(parsed).into_iter().filter(|it| it.get("k").and_then(Value::as_str) == Some("doc")).collect() }

/// What is compared to tell two copies of a document apart: the sequence, and the number of annotations and of primers.
pub fn doc_stats(doc: &Value, hash: &dyn Fn(&str) -> String) -> Stats {
    let feats: &[Value] = doc.get("features").and_then(Value::as_array).map_or(&[], Vec::as_slice);
    Stats {
        seq_hash: hash(doc.get("seq").filter(|v| crate::js::truthy(v)).and_then(Value::as_str).unwrap_or("")),
        features: feats.len(),
        primers: feats.iter().filter(|f| f.get("type").and_then(Value::as_str) == Some("primer_bind")).count(),
    }
}

/// Every document that has a file: the paths to look at.
pub fn needs_inspection(parsed: &Parsed) -> Vec<String> {
    docs(parsed).into_iter().filter(|it| truthy_opt(it.get("path"))).map(|it| to_s(&it["path"])).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanItem {
    pub index: Value,
    pub item: Value,
    pub action: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EmptyTool { pub index: Value, pub kind: Value, #[serde(skip_serializing_if = "Option::is_none")] pub name: Option<Value> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    #[serde(rename = "emptyTools")]
    pub empty_tools: Vec<EmptyTool>,
    pub problems: Vec<Problem>,
}

pub struct PlanCtx<'a> { pub hash: &'a dyn Fn(&str) -> String, pub sanitise: &'a dyn Fn(&str) -> String }

pub fn plan(parsed: &Parsed, inspections: &HashMap<String, Option<Inspection>>, ctx: &PlanCtx) -> Plan {
    let mut out = Plan { items: vec![], empty_tools: vec![], problems: parsed.problems.clone() };
    let Some(session) = &parsed.session else { return out };
    let space_name = |id: &str| parsed.spaces.iter().find(|z| z.id == id).map_or("Bench".to_string(), |z| z.name.clone());
    let mut used: HashSet<String> = HashSet::new();
    let mut name_for = |item: &Value| {
        let space = if truthy_opt(item.get("space")) { to_s(&item["space"]) } else { "s1".into() };
        let dir = (ctx.sanitise)(&space_name(&space));
        let stem_in = if truthy_opt(item.get("name")) { to_s(&item["name"]) } else if truthy_opt(item.get("doc").and_then(|d| d.get("name"))) { to_s(&item["doc"]["name"]) } else { "Untitled".into() };
        let stem = (ctx.sanitise)(&stem_in);
        let mut n = 1;
        loop {
            let rel = format!("{dir}/{stem}{}.gb", if n > 1 { format!(" ({n})") } else { String::new() });
            n += 1;
            if !used.contains(&rel.to_lowercase()) { used.insert(rel.to_lowercase()); return rel }
        }
    };
    for item in &session.items {
        let index = item["index"].clone();
        if item.get("k").and_then(Value::as_str) != Some("doc") {
            out.empty_tools.push(EmptyTool { index: index.clone(), kind: item["k"].clone(), name: item.get("name").cloned() });
            out.items.push(PlanItem { index, item: item.clone(), action: "tool", reason: None, missing: None, target: None });
            continue;
        }
        let path = if truthy_opt(item.get("path")) { Some(to_s(&item["path"])) } else { None };
        let found = path.as_ref().and_then(|p| inspections.get(p).cloned().flatten());
        let missing = path.is_some() && found.is_none();
        let reason = if path.is_none() { Some("path-less") }
            else if truthy_opt(item.get("dirty")) { Some("unsaved-edits") }
            else {
                match &found {
                    None => Some("file-missing"),
                    Some(f) => { let w = doc_stats(&item["doc"], ctx.hash); if f.seq_hash != w.seq_hash || f.features != w.features || f.primers != w.primers { Some("differs") } else { None } }
                }
            };
        out.items.push(match reason {
            Some(r) => PlanItem { index, item: item.clone(), action: "recover", reason: Some(r), missing: Some(missing), target: Some(name_for(item)) },
            None => PlanItem { index, item: item.clone(), action: "keep-path", reason: None, missing: None, target: None },
        });
    }
    out
}

/// The history line written into a recovered file.
pub fn history_text(item: &Value, reason: &str, date_text: &str) -> String {
    let base = format!("Recovered from the previous version of CloneBio on {date_text}");
    if matches!(reason, "unsaved-edits" | "differs" | "file-missing") { format!("{base} (from {})", item.get("path").map_or("undefined".to_string(), to_s)) } else { base }
}

pub struct BuildCtx<'a> { pub mint_id: &'a mut dyn FnMut() -> String, pub recovered_root: Option<(String, String)> }

pub struct Built { pub device: Value, pub settings: Value, pub recoveries: Vec<Value>, pub report: Value, pub space_ids: Vec<(String, String)>, pub recovered_space: Value }

pub fn build_state(parsed: &Parsed, planned: &Plan, files: &HashMap<i64, String>, ctx: &mut BuildCtx) -> Built {
    let built = lk::build_state(parsed, ctx.mint_id, false);
    let (mut device, settings) = (built.device, built.settings);
    let first_space = device["spaces"][0]["id"].clone();
    let space_of = |id: &str, ids: &Vec<(String, String)>| -> Value { ids.iter().find(|(a, _)| a == id).map_or(first_space.clone(), |(_, b)| json!(b)) };
    let mut recovered_space = Value::Null;
    if let (Some((root_id, path)), true) = (&ctx.recovered_root, planned.items.iter().any(|i| i.action == "recover")) {
        let rs = json!({ "id": (ctx.mint_id)(), "name": "Recovered", "color": "hsl(40 78% 54%)", "folders": [{ "rootId": root_id, "path": path }] });
        device["spaces"].as_array_mut().unwrap().push(rs.clone());
        recovered_space = rs;
    }
    let item_space = |it: &PlanItem| if truthy_opt(it.item.get("space")) { to_s(&it.item["space"]) } else { "s1".into() };
    let mut tabs: Vec<Value> = vec![];
    let mut recoveries = vec![];
    let mut by_item: Vec<(i64, usize)> = vec![];
    for it in &planned.items {
        let idx = it.index.as_i64().unwrap_or(-1);
        let space = space_of(&item_space(it), &built.space_ids);
        let tab = match it.action {
            "tool" => { let mut m = Map::new(); m.insert("kind".into(), it.item["k"].clone()); if let Some(n) = it.item.get("name") { m.insert("name".into(), n.clone()); } m.insert("space".into(), space); Value::Object(m) }
            "keep-path" => json!({ "kind": "doc", "path": it.item.get("path").cloned().unwrap_or(Value::Null), "space": space }),
            _ => {
                let Some(file) = files.get(&idx) else { continue };      // it could not be written: the report says so
                // edits to a file that is still there come back as the familiar unsaved tab on the original file; everything else on its recovered file
                if it.reason == Some("unsaved-edits") && truthy_opt(it.item.get("path")) && it.missing != Some(true) {
                    recoveries.push(json!({ "path": it.item["path"], "doc": it.item["doc"] }));
                    json!({ "kind": "doc", "path": it.item["path"], "space": space })
                } else { json!({ "kind": "doc", "path": file, "space": space }) }
            }
        };
        tabs.push(tab);
        by_item.push((idx, tabs.len() - 1));
    }
    let find_tab = |idx: i64| by_item.iter().rev().find(|(i, _)| *i == idx).map(|(_, t)| *t);
    let active_item = parsed.session.as_ref().and_then(|s| s.items.iter().find(|x| x["index"].as_i64() == Some(s.active)));
    let active_tab = active_item.and_then(|a| find_tab(a["index"].as_i64().unwrap_or(-1)));
    device["activeTab"] = json!(active_tab.map_or(-1, |t| t as i64));
    if let Some(s) = &parsed.session {
        if let Some(a) = s.active_space.as_deref().filter(|a| !a.is_empty()) {
            if built.space_ids.iter().any(|(k, _)| k == a) { device["activeSpace"] = space_of(a, &built.space_ids) }
        }
    }
    if let Some(t) = active_tab { device["activeSpace"] = tabs[t]["space"].clone() }
    // pins: a pin by path stays; a pin by name needs exactly one tab of that name, otherwise it is listed and not made
    let mut unmatched = vec![];
    for name in &parsed.name_pins {
        let hits: Vec<&PlanItem> = planned.items.iter().filter(|i| i.item.get("name").and_then(Value::as_str) == Some(name.as_str()) && find_tab(i.index.as_i64().unwrap_or(-1)).is_some()).collect();
        if hits.len() != 1 { unmatched.push(name.clone()); continue }
        let t = find_tab(hits[0].index.as_i64().unwrap_or(-1)).unwrap();
        if truthy_opt(tabs[t].get("path")) { let p = tabs[t]["path"].clone(); device["pins"].as_array_mut().unwrap().push(json!({ "path": p })) } else { tabs[t]["pinned"] = json!(true) }
    }
    device["tabs"] = Value::Array(tabs);
    device["tabsSaved"] = json!(true);
    device["legacyImported"] = json!(true);
    let report = json!({
        "unmatchedPins": unmatched,
        "emptyTools": planned.empty_tools.iter().map(|t| match t.name.as_ref().filter(|n| crate::js::truthy(n)) { Some(n) => n.clone(), None => t.kind.clone() }).collect::<Vec<_>>(),
        "problems": planned.problems.iter().map(|p| format!("{} {}", p.key, p.message)).collect::<Vec<_>>(),
        "recovered": [],
    });
    Built { device, settings, recoveries, report, space_ids: built.space_ids, recovered_space }
}
