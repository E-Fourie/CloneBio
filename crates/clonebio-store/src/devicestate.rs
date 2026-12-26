//! What this computer remembers between runs: the benches, the open tabs, the pins, the window and the settings.
//! Port of `main:app/js/store/devicestate.js`. Pure: no files, no clock, no randomness; new identifiers come from `mint_id`.
//! States are plain JSON objects, because a file from a newer version keeps the fields this one does not know.

use crate::js::{is_integer, truthy_opt};
use serde_json::{json, Map, Value};

pub const DEVICE_SCHEMA: i64 = 1;
pub const SETTINGS_SCHEMA: i64 = 1;
pub const DEFAULT_COLOUR: &str = "hsl(172 55% 52%)";
pub const TAB_KINDS: [&str; 6] = ["doc", "gel", "gelimage", "alignment", "cloning", "cellcount"];

/// What loading gives: the state, whether it may be rewritten, a fresh state made, and a sentence when something was wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded { pub state: Value, pub read_only: bool, pub fresh: bool, pub problem: Option<String> }

impl Loaded {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("state".into(), self.state.clone());
        m.insert("readOnly".into(), json!(self.read_only));
        if self.fresh { m.insert("fresh".into(), json!(true)); }
        if let Some(p) = &self.problem { m.insert("problem".into(), json!(p)); }
        Value::Object(m)
    }
}

fn int_schema(v: &Value) -> Option<i64> { v.get("schema").filter(|s| is_integer(s)).and_then(|s| s.as_i64().or_else(|| s.as_f64().map(|f| f as i64))) }

/// Forward steps: there is none yet (schema 1 is the first), so a state below the current schema has no way up.
fn run_migrations(state: &Value, current: i64) -> Result<Value, String> {
    let s = state.clone();
    let from = int_schema(&s).unwrap_or(0);
    if from < current { return Err(format!("No step from schema {from}")) }
    Ok(s)
}

pub fn default_device(mint_id: &mut dyn FnMut() -> String) -> Value {
    let device_id = mint_id();
    let space_id = mint_id();
    json!({ "kind": "device-state", "schema": DEVICE_SCHEMA, "deviceId": device_id, "spaces": [{ "id": space_id, "name": "Bench", "color": DEFAULT_COLOUR, "folders": [] }], "activeSpace": null, "tabs": [], "activeTab": -1, "pins": [], "window": {} })
}

pub fn default_settings() -> Value {
    json!({ "kind": "settings", "schema": SETTINGS_SCHEMA, "settings": {}, "pcrConditions": {}, "cellcount": {}, "ui": {} })
}

fn nonempty_str(v: Option<&Value>) -> Option<&str> { v.and_then(Value::as_str).filter(|s| !s.is_empty()) }

/// A stored space, made safe: a name, a colour (old entries had a hue), folders as `[{ rootId, path }]`.
pub fn clean_space(z: &Value, mint_id: &mut dyn FnMut() -> String) -> Option<Value> {
    let zo = z.as_object()?;
    nonempty_str(z.get("name"))?;
    let mut out = zo.clone();
    let id = match nonempty_str(z.get("id")) { Some(s) => s.to_string(), None => mint_id() };
    out.insert("id".into(), json!(id));
    let color = match nonempty_str(z.get("color")) {
        Some(c) => c.to_string(),
        None => format!("hsl({} 58% 56%)", match z.get("hue") { Some(h @ Value::Number(_)) => crate::js::to_s(h), _ => "172".into() }),
    };
    out.insert("color".into(), json!(color));
    out.shift_remove("hue");
    let folders: Vec<Value> = z.get("folders").and_then(Value::as_array).map(|a| a.iter().filter(|f| f.is_object() && nonempty_str(f.get("path")).is_some()).cloned().collect()).unwrap_or_default();
    out.insert("folders".into(), Value::Array(folders));
    Some(Value::Object(out))
}

pub fn clean_tab(t: &Value) -> Option<Value> {
    if t.is_object() && t.get("kind").and_then(Value::as_str).is_some_and(|k| TAB_KINDS.contains(&k)) { Some(t.clone()) } else { None }
}

pub fn clean_pin(p: &Value) -> Option<Value> {
    match p {
        Value::String(s) => if !s.is_empty() && !s.starts_with("name:") { Some(json!({ "path": s })) } else { None },
        Value::Object(_) if p.get("path").is_some_and(Value::is_string) || p.get("seqId").is_some_and(Value::is_string) => Some(p.clone()),
        _ => None,
    }
}

fn fresh(state: Value, problem: Option<&str>) -> Loaded { Loaded { state, read_only: false, fresh: true, problem: problem.map(str::to_string) } }

/// `raw` is whatever was in the file (already parsed), or None.
pub fn load_device(raw: Option<&Value>, mint_id: &mut dyn FnMut() -> String) -> Loaded {
    let raw = match raw { None | Some(Value::Null) => return fresh(default_device(mint_id), None), Some(r) => r };
    if raw.get("kind").and_then(Value::as_str) != Some("device-state") || !raw.is_object() || !raw.get("schema").is_some_and(is_integer) {
        return fresh(default_device(mint_id), Some("The saved arrangement could not be read and was set aside."));
    }
    if int_schema(raw).unwrap_or(0) > DEVICE_SCHEMA {
        return Loaded { state: raw.clone(), read_only: true, fresh: false, problem: Some("The saved arrangement was made by a newer CloneBio, so it is read but not changed.".into()) };
    }
    let mut s = match run_migrations(raw, DEVICE_SCHEMA) { Ok(s) => s, Err(_) => return fresh(default_device(mint_id), Some("The saved arrangement could not be updated and was set aside.")) };
    let o = s.as_object_mut().unwrap();
    if nonempty_str(o.get("deviceId")).is_none() { let id = mint_id(); o.insert("deviceId".into(), json!(id)); }
    let spaces_in: Vec<Value> = o.get("spaces").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut spaces: Vec<Value> = spaces_in.iter().filter_map(|z| clean_space(z, mint_id)).collect();
    if spaces.is_empty() { spaces = default_device(mint_id)["spaces"].as_array().cloned().unwrap_or_default() }
    let active = o.get("activeSpace").cloned();
    let first_id = spaces[0]["id"].clone();
    let known = spaces.iter().any(|z| z.get("id") == active.as_ref());
    o.insert("spaces".into(), Value::Array(spaces));
    if !known { o.insert("activeSpace".into(), first_id); }
    let tabs: Vec<Value> = o.get("tabs").and_then(Value::as_array).map(|a| a.iter().filter_map(clean_tab).collect()).unwrap_or_default();
    let at = o.get("activeTab").cloned().unwrap_or(Value::Null);
    let ok = is_integer(&at) && at.as_f64().is_some_and(|f| f >= 0.0 && (f as usize) < tabs.len());
    o.insert("tabs".into(), Value::Array(tabs));
    o.insert("activeTab".into(), if ok { at } else { json!(-1) });
    let pins: Vec<Value> = o.get("pins").and_then(Value::as_array).map(|a| a.iter().filter_map(clean_pin).collect()).unwrap_or_default();
    o.insert("pins".into(), Value::Array(pins));
    if !o.get("window").is_some_and(Value::is_object) { o.insert("window".into(), json!({})); }
    Loaded { state: s, read_only: false, fresh: false, problem: None }
}

pub fn load_settings(raw: Option<&Value>) -> Loaded {
    let raw = match raw { None | Some(Value::Null) => return fresh(default_settings(), None), Some(r) => r };
    if raw.get("kind").and_then(Value::as_str) != Some("settings") || !raw.is_object() || !raw.get("schema").is_some_and(is_integer) {
        return fresh(default_settings(), Some("The saved settings could not be read and were set aside."));
    }
    if int_schema(raw).unwrap_or(0) > SETTINGS_SCHEMA {
        return Loaded { state: raw.clone(), read_only: true, fresh: false, problem: Some("The saved settings were made by a newer CloneBio, so they are read but not changed.".into()) };
    }
    let mut s = match run_migrations(raw, SETTINGS_SCHEMA) { Ok(s) => s, Err(_) => return fresh(default_settings(), Some("The saved settings could not be updated and were set aside.")) };
    let o = s.as_object_mut().unwrap();
    for k in ["settings", "pcrConditions", "cellcount", "ui"] { if !o.get(k).is_some_and(Value::is_object) { o.insert(k.into(), json!({})); } }
    Loaded { state: s, read_only: false, fresh: false, problem: None }
}

/// The text written to disk: two-space indent and a final newline.
pub fn stringify(state: &Value) -> String { serde_json::to_string_pretty(state).unwrap_or_default() + "\n" }

#[allow(dead_code)]
fn _u(v: Option<&Value>) -> bool { truthy_opt(v) }
