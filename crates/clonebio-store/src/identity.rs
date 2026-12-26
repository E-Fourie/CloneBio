//! The rules about a sequence's identifier, as pure functions. Port of `main:app/js/store/identity.js`.

use serde::Serialize;
use serde_json::Value;

use crate::js::{to_s, truthy_opt};

/// Which of several files carrying one identifier is the original. Entries are `{ key, ft }` objects, returned as given.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resolved { pub status: &'static str, pub original: Option<Value>, pub copies: Vec<Value> }

pub fn resolve_duplicates(entries: &[Value], anchor: Option<&Value>) -> Resolved {
    let list = entries;
    if list.len() < 2 { return Resolved { status: "resolved", original: list.first().cloned(), copies: vec![] } }
    let pick = |i: usize| Resolved { status: "resolved", original: Some(list[i].clone()), copies: list.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, e)| e.clone()).collect() };
    // 1. where the sequence was last seen when something was attached to it
    if let Some(a) = anchor {
        if truthy_opt(a.get("key")) {
            if let Some(i) = list.iter().position(|e| e.get("key") == a.get("key")) { return pick(i) }
        }
    }
    // 2. the file the folder index knew about before the others appeared
    let known: Vec<f64> = list.iter().map(|e| e.get("ft").filter(|v| crate::js::truthy(v)).and_then(Value::as_f64).unwrap_or(0.0)).collect();
    let oldest = known.iter().cloned().fold(f64::INFINITY, f64::min);
    let first: Vec<usize> = (0..list.len()).filter(|&i| known[i] == oldest).collect();
    if first.len() == 1 && known.iter().any(|&k| k > oldest) { return pick(first[0]) }
    Resolved { status: "unresolved", original: None, copies: list.to_vec() }
}

#[derive(Debug, Clone, Default)]
pub struct Current { pub id: Option<String>, pub unreadable: bool }

pub struct PlanIdIn<'a, M: FnMut() -> String> {
    pub current: Option<Current>,
    pub remembered: Option<&'a str>,
    pub remembered_parent: Option<&'a str>,
    pub decision: Option<&'a str>,
    pub name: Option<&'a str>,
    pub mint: M,
    pub now_iso: &'a str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistoryLine { pub at: String, pub label: String }

/// What a Save writes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IdPlan { pub id: String, pub parent: Option<String>, pub history: Vec<HistoryLine>, pub minted: bool }

fn nonempty(s: Option<&str>) -> Option<String> { s.filter(|x| !x.is_empty()).map(str::to_string) }

pub fn plan_id<M: FnMut() -> String>(mut o: PlanIdIn<'_, M>) -> IdPlan {
    let cur = o.current.take().unwrap_or_default();
    let have = nonempty(cur.id.as_deref()).or_else(|| nonempty(o.remembered));
    let line = |label: String| HistoryLine { at: o.now_iso.to_string(), label };
    if o.decision == Some("new") {
        let id = (o.mint)();
        let name = nonempty(o.name).unwrap_or_else(|| "another file".into());
        let history = if have.is_some() { vec![line(format!("Copied from {name}"))] } else { vec![] };
        return IdPlan { id, parent: have, history, minted: true };
    }
    if let Some(h) = have { return IdPlan { id: h, parent: nonempty(o.remembered_parent), history: vec![], minted: false } }
    let id = (o.mint)();
    IdPlan { id, parent: None, history: if cur.unreadable { vec![line("Replaced an unreadable identifier".into())] } else { vec![] }, minted: true }
}

pub struct PatchIn { pub dirty: bool, pub own_file: bool, pub carries: bool, pub same_format: bool, pub multi_record: bool }

pub fn plan_patch_or_full(o: &PatchIn) -> &'static str {
    if !o.carries || o.dirty || !o.own_file || !o.same_format || o.multi_record { "full" } else { "patch" }
}

#[allow(dead_code)]
fn _unused(v: &Value) -> String { to_s(v) }
