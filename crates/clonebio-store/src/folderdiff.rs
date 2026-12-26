//! What changed in a folder, and which "removed" and "added" files are really one renamed file. Port of `main:app/js/store/folderdiff.js`.
//! Entries are the plain objects the host lists (`name`, `size`, `mtimeMs`, `kind`, and for renames `id` and `fp`).

use crate::js::{is_finite, truthy_opt};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub struct Diff { pub added: Vec<Value>, pub removed: Vec<Value>, pub changed: Vec<Value> }

pub fn diff_dir(before: &[Value], after: &[Value]) -> Diff {
    let mut prev: HashMap<String, &Value> = HashMap::new();
    for e in before { prev.insert(key_name(e), e); }
    let (mut added, mut changed, mut seen) = (vec![], vec![], HashSet::new());
    for e in after {
        let n = key_name(e);
        seen.insert(n.clone());
        match prev.get(&n) {
            None => added.push(e.clone()),
            Some(p) => if p.get("kind") != e.get("kind") || p.get("size") != e.get("size") || p.get("mtimeMs") != e.get("mtimeMs") { changed.push(e.clone()) },
        }
    }
    let removed = before.iter().filter(|e| !seen.contains(&key_name(e))).cloned().collect();
    Diff { added, removed, changed }
}

// a Map key: the name as the JS would hold it (names are strings)
fn key_name(e: &Value) -> String { e.get("name").map(|v| v.to_string()).unwrap_or_else(|| "undefined".into()) }

pub struct Renames { pub renamed: Vec<(Value, Value)>, pub removed: Vec<Value>, pub added: Vec<Value> }
impl Renames {
    pub fn to_json(&self) -> Value {
        json!({ "renamed": self.renamed.iter().map(|(f, t)| json!({ "from": f, "to": t })).collect::<Vec<_>>(), "removed": self.removed, "added": self.added })
    }
}

fn id_key(e: &Value) -> Option<String> {
    if truthy_opt(e.get("id")) { Some(format!("id:{}", crate::js::to_s(&e["id"]).to_lowercase())) } else { None }
}
fn fp_key(e: &Value) -> Option<String> {
    if !truthy_opt(e.get("id")) && truthy_opt(e.get("fp")) { Some(format!("fp:{}", crate::js::to_s(&e["fp"]))) } else { None }
}

// the keys that occur exactly once among the entries not yet used
fn unique(list: &[&Value], key: fn(&Value) -> Option<String>) -> HashSet<String> {
    let mut count: HashMap<String, usize> = HashMap::new();
    for e in list { if let Some(k) = key(e) { *count.entry(k).or_insert(0) += 1 } }
    count.into_iter().filter(|(_, c)| *c == 1).map(|(k, _)| k).collect()
}

pub fn match_renames(removed: &[Value], added: &[Value]) -> Renames {
    let (mut renamed, mut used_r, mut used_a) = (vec![], vec![false; removed.len()], vec![false; added.len()]);
    let mut pass = |key: fn(&Value) -> Option<String>| {
        let rs: Vec<&Value> = removed.iter().enumerate().filter(|(i, _)| !used_r[*i]).map(|(_, e)| e).collect();
        let as_: Vec<&Value> = added.iter().enumerate().filter(|(i, _)| !used_a[*i]).map(|(_, e)| e).collect();
        let (u_r, u_a) = (unique(&rs, key), unique(&as_, key));
        for (ri, r) in removed.iter().enumerate() {
            if used_r[ri] { continue }
            let Some(k) = key(r) else { continue };
            if !u_r.contains(&k) { continue }
            let found = added.iter().enumerate().find(|(ai, x)| !used_a[*ai] && key(x).as_deref() == Some(k.as_str()));
            if let Some((ai, a)) = found {
                if u_a.contains(&k) { renamed.push((r.clone(), a.clone())); used_r[ri] = true; used_a[ai] = true }
            }
        }
    };
    pass(id_key);
    // a file with an identifier is matched by it alone; the fingerprint is for files that have none
    pass(fp_key);
    let _ = is_finite;
    Renames {
        renamed,
        removed: removed.iter().enumerate().filter(|(i, _)| !used_r[*i]).map(|(_, e)| e.clone()).collect(),
        added: added.iter().enumerate().filter(|(i, _)| !used_a[*i]).map(|(_, e)| e.clone()).collect(),
    }
}
