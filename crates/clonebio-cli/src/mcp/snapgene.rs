//! SnapGene file history (`clonebio_core::snapgene::history`): the nodes of the version history stored in a `.dna` file.
//! (Writing `.dna`, `.rna` and `.prot` is done by `convert_file` and `write_sequence_file`.)
use super::ext::*;
use super::registry::{Ctx, ToolDef};
use super::sandbox::err;
use super::tools::*;
use clonebio_core::snapgene;
use serde_json::{json, Value};

fn props() -> Value {
    json!({"file": {"type": "string", "description": "A SnapGene .dna file inside the allowed folder."},
        "node_id": {"type": "integer", "description": "Also return the stored earlier sequence of this history node (when the node stores one; capped at 100 kb)."},
        "limit": {"type": "integer", "minimum": 1, "maximum": 500, "description": "Most nodes to return, default 200."}})
}
fn cut(s: &mut Value, key: &str, n: usize) {
    if let Some(t) = s.get(key).and_then(Value::as_str) { if t.len() > n { let c: String = t.chars().take(n).collect(); s[key] = json!(c); s[format!("{key}Truncated")] = json!(true) } }
}
fn run(ctx: &Ctx, a: &Value) -> R {
    strict(a, &schema_only(props(), &["file"]))?;
    let (_, bytes) = ctx.sandbox.read_bytes(need_str(a, "file")?)?;
    let nodes = snapgene::history(&bytes).map_err(|m| err("NOT_SNAPGENE", m))?;
    let limit = limit_arg(a, 200, 500)?;
    let total = nodes.len();
    let want = num_arg(a, "node_id")?.map(|x| x as i64);
    let mut items: Vec<Value> = nodes.iter().take(limit).map(|n| { let mut s = n.summary(); cut(&mut s, "manipulationXml", 4000); s }).collect();
    for s in &mut items { cut(s, "comment", 4000) }
    let mut out = json!({"nodes": items, "nodesTotal": total, "truncated": total > limit, "oldestFirst": true, "warnings": [],
        "note": "Oldest node first; the file's current state is not a node (the newest entry is the state just before it). Whether a node stores its sequence is reported per node (document.sequenceStored)."});
    if let Some(id) = want {
        let n = nodes.iter().find(|n| n.id == id).ok_or_else(|| err("BAD_ARGUMENT", format!("The file has no history node {id}.")))?;
        out["node"] = match &n.doc { Some(d) => doc_summary(&clonebio_core::formats::Doc::clone(d)), None => json!({"sequenceStored": false}) };
    }
    if total == 0 { out["note"] = json!("This file has no history (it may never have been edited in SnapGene, or history was removed).") }
    Ok(out)
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "snapgene_history", title: "Read a SnapGene file's history", description: "The version history stored in a SnapGene .dna file: each node's id, parents, operation, name, length, topology, dates, comment and the manipulation (redo/undo action lists), and optionally the earlier sequence of one node when it was stored. Read-only; at most `limit` nodes.",
        schema: || schema_only(props(), &["file"]), writes: false, run },
];
