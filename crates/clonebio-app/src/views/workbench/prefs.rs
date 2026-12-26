//! The workbench's layout choices kept between runs (`LS.get('clonebio.*')` in the JS): the stage layout, the split between map and
//! sequence, the height of the tools, and the Display choices. One small JSON file in the app-data folder; with no running desktop
//! (tests, screenshots) nothing is read or written.
use serde_json::{json, Value};
use std::path::PathBuf;

fn file() -> Option<PathBuf> { crate::native::current().map(|n| n.platform.user_data().join("workbench-layout.json")) }

pub fn load() -> Value { file().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null) }

/// Written only when it differs from what was last written (the caller compares).
pub fn save(v: &Value) { if let Some(p) = file() { if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); } let _ = std::fs::write(p, serde_json::to_vec_pretty(v).unwrap_or_default()); } }

pub fn snapshot(layout: usize, split: f32, dock_h: Option<f32>, d: &super::Display) -> Value {
    json!({ "layout": layout, "split": (split * 1000.0).round() / 1000.0, "dockH": dock_h.map(|h| h.round()), "mapAbove": d.map_above, "spaced": d.spaced, "palette": d.palette, "perRow": d.per_row })
}

pub fn apply(v: &Value, layout: &mut usize, split: &mut f32, dock_h: &mut Option<f32>, d: &mut super::Display, dna: bool, has_seq: bool) {
    if !v.is_object() { return }
    if dna && has_seq { if let Some(l) = v["layout"].as_u64().filter(|l| *l <= 2) { *layout = l as usize } }
    if let Some(s) = v["split"].as_f64().filter(|s| (0.1..=0.9).contains(s)) { *split = s as f32 }
    if let Some(h) = v["dockH"].as_f64().filter(|h| *h >= 160.0) { *dock_h = Some(h as f32) }
    if let Some(b) = v["mapAbove"].as_bool() { d.map_above = b }
    if let Some(b) = v["spaced"].as_bool() { d.spaced = b }
    if let Some(p) = v["palette"].as_u64().filter(|p| *p <= 1) { d.palette = p as usize }
    if let Some(s) = v["perRow"].as_str() { d.per_row = s.to_string() }
}
