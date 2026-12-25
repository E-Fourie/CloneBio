//! What the old versions kept in the browser's own storage, read by each key's own codec and turned into the new device state
//! and settings. Port of `main:app/js/store/legacy-keys.js`. Pure: the raw keys are given in (`{ 'clonebio.x': '<raw text>' }`).

use crate::devicestate as ds;
use crate::js::{is_integer, is_line_term, number_of, num_value, to_s, truthy_opt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub const ITEM_KINDS: [&str; 6] = ["doc", "gel", "gelimage", "alignment", "cloning", "cellcount"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Space { pub id: String, pub name: String, pub color: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Problem { pub key: String, pub message: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub items: Vec<Value>,
    pub active: i64,
    #[serde(rename = "activeSpace")]
    pub active_space: Option<String>,
    #[serde(rename = "originalCount")]
    pub original_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parsed {
    pub spaces: Vec<Space>,
    pub pins: Vec<String>,
    #[serde(rename = "namePins")]
    pub name_pins: Vec<String>,
    pub session: Option<Session>,
    pub settings: Map<String, Value>,
    #[serde(rename = "pcrConditions")]
    pub pcr_conditions: Map<String, Value>,
    pub cellcount: Map<String, Value>,
    pub ui: Map<String, Value>,
    pub window: Map<String, Value>,
    pub theme: Option<String>,
    pub clean: Option<f64>,
    pub problems: Vec<Problem>,
    pub present: usize,
}

fn present(keys: &Map<String, Value>, name: &str) -> Option<String> {
    match keys.get(&format!("clonebio.{name}")) { Some(Value::String(s)) if !s.is_empty() => Some(s.clone()), _ => None }
}

/// `keys` are the raw texts by key name. Returns what could be read, plus `problems` for keys that could not.
pub fn parse(keys: &Map<String, Value>) -> Parsed {
    let mut out = Parsed { spaces: vec![], pins: vec![], name_pins: vec![], session: None, settings: Map::new(), pcr_conditions: Map::new(), cellcount: Map::new(), ui: Map::new(), window: Map::new(), theme: None, clean: None, problems: vec![], present: 0 };
    for (k, v) in keys { if k.starts_with("clonebio.") && !v.is_null() && v.as_str() != Some("") { out.present += 1 } }
    // JSON.parse of a key: None when absent or unreadable (the latter is reported)
    let json = |out: &mut Parsed, name: &str| -> Option<Value> {
        let raw = present(keys, name)?;
        match serde_json::from_str::<Value>(&raw) {
            Ok(v) => Some(v),
            Err(_) => { out.problems.push(Problem { key: format!("clonebio.{name}"), message: "could not be read and was skipped".into() }); None }
        }
    };

    let sp = json(&mut out, "spaces");
    match &sp {
        Some(Value::Array(a)) => {
            out.spaces = a.iter().filter(|z| z.is_object() && z.get("name").and_then(Value::as_str).is_some_and(|s| !s.is_empty()) && z.get("id").and_then(Value::as_str).is_some_and(|s| !s.is_empty())).map(|z| Space {
                id: z["id"].as_str().unwrap().into(),
                name: z["name"].as_str().unwrap().into(),
                color: match z.get("color").and_then(Value::as_str).filter(|c| !c.is_empty()) {
                    Some(c) => c.into(),
                    None => format!("hsl({} 58% 56%)", match z.get("hue") { Some(h @ Value::Number(_)) => to_s(h), _ => "172".into() }),
                },
            }).collect();
        }
        Some(_) => out.problems.push(Problem { key: "clonebio.spaces".into(), message: "was not a list and was skipped".into() }),
        None => {}
    }

    if let Some(Value::Array(pins)) = json(&mut out, "pinned") {
        for p in &pins {
            let Some(p) = p.as_str().filter(|s| !s.is_empty()) else { continue };
            if let Some(n) = p.strip_prefix("name:") { out.name_pins.push(n.into()) } else { out.pins.push(p.into()) }
        }
    }

    let se = json(&mut out, "session");
    match &se {
        Some(s) if s.is_object() && s.get("items").is_some_and(Value::is_array) => {
            let list = s["items"].as_array().unwrap();
            let mut items = vec![];
            for (index, it) in list.iter().enumerate() {
                let kind = it.get("k").and_then(Value::as_str).filter(|k| ITEM_KINDS.contains(k));
                if !it.is_object() || kind.is_none() {
                    out.problems.push(Problem { key: "clonebio.session".into(), message: format!("item {} was not understood and was skipped", index + 1) });
                    continue;
                }
                if kind == Some("doc") && !(it.get("doc").is_some_and(Value::is_object) && it["doc"].get("seq").is_some_and(Value::is_string)) {
                    let name = if truthy_opt(it.get("name")) { to_s(&it["name"]) } else { String::new() };
                    out.problems.push(Problem { key: "clonebio.session".into(), message: format!("the document \"{name}\" had no readable content") });
                    continue;
                }
                let mut m = Map::new();
                m.insert("index".into(), json!(index));
                for (k, v) in it.as_object().unwrap() { m.insert(k.clone(), v.clone()); }
                items.push(Value::Object(m));
            }
            out.session = Some(Session {
                items,
                active: s.get("active").filter(|a| is_integer(a)).and_then(Value::as_f64).map_or(-1, |f| f as i64),
                active_space: s.get("activeSpace").and_then(Value::as_str).map(str::to_string),
                original_count: list.len(),
            });
        }
        Some(_) => out.problems.push(Problem { key: "clonebio.session".into(), message: "could not be read as a session".into() }),
        None => {}
    }

    for (k, v) in keys {
        let Some(name) = k.strip_prefix("clonebio.setting.") else { continue };
        if name.is_empty() || name.chars().any(is_line_term) { continue }
        let Some(raw) = v.as_str().filter(|s| !s.is_empty()) else { continue };
        match serde_json::from_str::<Value>(raw) {
            Ok(x) => { out.settings.insert(name.into(), x); }
            Err(_) => out.problems.push(Problem { key: k.clone(), message: "could not be read and was skipped".into() }),
        }
    }
    if let Some(Value::Object(c)) = json(&mut out, "pcrConditions") { out.pcr_conditions = c }
    if let Some(cc @ Value::Object(_)) = json(&mut out, "cellcount") {
        let st = cc.get("st").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
        let conc = if cc.get("v").and_then(Value::as_f64) == Some(2.0) { cc.get("conc").filter(|v| v.is_object()).cloned() } else { None }.unwrap_or_else(|| json!({}));
        out.cellcount = json!({ "v": 2, "st": st, "conc": conc }).as_object().unwrap().clone();
    }

    for k in ["mapAbove", "spaced"] { if let Some(raw) = present(keys, k) { out.ui.insert(k.into(), Value::String(raw)); } }
    for k in ["layout", "split"] { if let Some(raw) = present(keys, k) { out.window.insert(k.into(), Value::String(raw)); } }
    if let Some(n) = present(keys, "dockH").and_then(|d| number_of(&d)) { out.window.insert("dockH".into(), num_value(n)); }
    if let Some(Value::Bool(b)) = json(&mut out, "sidebar") { out.window.insert("sidebar".into(), json!(b)); }
    if let Some(th) = present(keys, "theme").filter(|t| ["system", "light", "dark"].contains(&t.as_str())) { out.theme = Some(th) }
    out.clean = present(keys, "clean").and_then(|c| number_of(&c));
    out
}

/// The new device state and settings from what was read. `keep_ids` keeps the old bench identifiers.
pub struct Built { pub device: Value, pub settings: Value, pub space_ids: Vec<(String, String)> }

fn set_pair(v: &mut Vec<(String, String)>, k: &str, val: String) {
    match v.iter_mut().find(|(a, _)| a == k) { Some(p) => p.1 = val, None => v.push((k.into(), val)) }
}

pub fn build_state(parsed: &Parsed, mint_id: &mut dyn FnMut() -> String, keep_ids: bool) -> Built {
    let mut device = ds::default_device(mint_id);
    let mut settings = ds::default_settings();
    let mut space_ids: Vec<(String, String)> = vec![];
    if !parsed.spaces.is_empty() {
        let spaces: Vec<Value> = parsed.spaces.iter().map(|z| {
            let id = if keep_ids { z.id.clone() } else { mint_id() };
            set_pair(&mut space_ids, &z.id, id.clone());
            json!({ "id": id, "name": z.name, "color": z.color, "folders": [] })
        }).collect();
        device["spaces"] = Value::Array(spaces);
    } else {
        let id = device["spaces"][0]["id"].as_str().unwrap().to_string();
        set_pair(&mut space_ids, "s1", id);
    }
    device["activeSpace"] = device["spaces"][0]["id"].clone();
    device["pins"] = Value::Array(parsed.pins.iter().map(|p| json!({ "path": p })).collect());
    let w = device["window"].as_object_mut().unwrap();
    for (k, v) in &parsed.window { w.insert(k.clone(), v.clone()); }
    let s = settings.as_object_mut().unwrap();
    for (k, v) in &parsed.settings { s["settings"].as_object_mut().unwrap().insert(k.clone(), v.clone()); }
    s.insert("pcrConditions".into(), Value::Object(parsed.pcr_conditions.clone()));
    s.insert("cellcount".into(), Value::Object(parsed.cellcount.clone()));
    for (k, v) in &parsed.ui { s["ui"].as_object_mut().unwrap().insert(k.clone(), v.clone()); }
    Built { device, settings, space_ids }
}
