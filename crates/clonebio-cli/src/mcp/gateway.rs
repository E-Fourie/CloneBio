//! Gateway cloning: att-site detection, BP and LR reaction simulation, and the reference att sequences with their provenance
//! (`clonebio_core::gateway`).
use super::ext::*;
use super::registry::{Ctx, ToolDef};
use super::sandbox::{err, ToolErr};
use super::tools::*;
use clonebio_core::gateway;
use serde_json::{json, Value};

/// The core's site spans are 0-based and half-open; the server's are 1-based and inclusive (`start > end`: over the origin).
fn one_based_sites(v: &mut Value, keys: &[&str]) {
    for k in keys {
        for s in v.get_mut(*k).and_then(Value::as_array_mut).into_iter().flatten() {
            for f in ["start", "coreStart"] { if let Some(x) = s.get(f).and_then(Value::as_i64) { s[f] = json!(x + 1) } }
        }
    }
}
const COORD_NOTE: &str = "Site positions are 1-based and inclusive; start greater than end means the site runs over the origin of a circular record.";

fn seq_props() -> Value {
    json!({"file": {"type": "string", "description": "A sequence file inside the allowed folder (carries its own topology)."}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string", "description": "Letters, instead of file."}, "circular": {"type": "boolean", "description": "For an inline sequence: it is a circle."}})
}
fn run_detect(ctx: &Ctx, a: &Value) -> R {
    strict(a, &schema_only(seq_props(), &[]))?;
    let l = load(ctx, a)?;
    let r = gateway::detect(&gateway::DetectRequest { doc: l.doc.clone() });
    let mut v = to_json!(&r)?;
    one_based_sites(&mut v, &["sites"]);
    for s in v.get_mut("looseCores").and_then(Value::as_array_mut).into_iter().flatten() { if let Some(x) = s.get("coreStart").and_then(Value::as_i64) { s["coreStart"] = json!(x + 1) } }
    v["note"] = json!(COORD_NOTE);
    v["warnings"] = Value::Array(l.warnings.iter().map(|(c, m)| json!({"code": c, "message": m})).collect());
    Ok(v)
}

fn side_schema(what: &str) -> Value {
    json!({"type": "object", "description": what, "properties": {"file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string"}, "circular": {"type": "boolean"}, "name": {"type": "string"}}, "additionalProperties": false})
}
fn react_schema() -> Value {
    schema_only(json!({"reaction": {"type": "string", "enum": ["BP", "LR"], "description": "BP: attB-flanked DNA + donor vector (attP1/attP2) -> entry clone. LR: entry clone (attL1/attL2) + destination vector (attR1/attR2) -> expression clone."},
        "vector": side_schema("The donor vector (BP) or destination vector (LR)."), "insert": side_schema("The attB-flanked DNA (BP; a PCR product or plasmid) or the entry clone (LR)."), "name": {"type": "string", "description": "Name for the product."}}), &["reaction", "vector", "insert"])
}
fn run_react(ctx: &Ctx, a: &Value) -> R {
    strict(a, &react_schema())?;
    let rx = need_str(a, "reaction")?.to_uppercase();
    if rx != "BP" && rx != "LR" { return Err(err("BAD_ARGUMENT", "reaction is BP or LR.")) }
    let side = |k: &str| -> Result<_, ToolErr> {
        let o = a.get(k).filter(|v| v.is_object()).ok_or_else(|| err("BAD_ARGUMENT", format!("{k} is required: {{file|sequence, record, circular}}.")))?;
        let l = load(ctx, o)?;
        dna_only(&l)?;
        Ok(l.doc)
    };
    let req = gateway::GwRequest { reaction: rx, vector: side("vector")?, insert: side("insert")?, name: s_arg(a, "name").map(String::from) };
    let r = gateway::react(&req);
    let mut v = to_json!(&r)?;
    if let Some(m) = v.as_object_mut() { m.remove("product"); m.remove("byproduct"); }
    one_based_sites(&mut v, &["vectorSites", "insertSites", "productSites", "byproductSites"]);
    v["product"] = r.product.as_ref().map_or(Value::Null, doc_summary);
    v["byproduct"] = r.byproduct.as_ref().map_or(Value::Null, doc_summary);
    v["note"] = json!(format!("{COORD_NOTE} A simulation of the recombination on the sequences given; it does not check that the reaction works in a tube. Save a product with write_sequence_file (sequence and features)."));
    v["warnings"] = json!([]);
    Ok(v)
}

fn run_refs(_: &Ctx, a: &Value) -> R {
    strict(a, &schema_only(json!({}), &[]))?;
    let refs = gateway::references();
    Ok(json!({"references": to_json!(&refs)?, "total": refs.len(), "truncated": false, "warnings": [],
              "note": "The provenance of each sequence says what it was compared with and when; read it before relying on a site (some arms have known variants)."}))
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "gateway_detect_sites", title: "Find Gateway att sites", description: "Finds attB, attP, attL and attR sites (1 and 2, both strands, across the origin of a circle) in a record, with edits against the reference arms and any att-like core whose arms match nothing. Positions are 1-based, inclusive.",
        schema: || schema_only(seq_props(), &[]), writes: false, run: run_detect },
    ToolDef { name: "gateway_reaction", title: "Simulate a Gateway BP or LR reaction", description: "Simulates a BP (attB DNA + donor with attP1/attP2 -> entry clone) or LR (entry clone + destination with attR1/attR2 -> expression clone) reaction on the sequences given: the product and by-product (as records, sequence capped at 100 kb), the sites in each, checks, and whether ccdB/CmR stay in the product. Problems come back in `errors` with ok false, not as a failure.",
        schema: react_schema, writes: false, run: run_react },
    ToolDef { name: "gateway_references", title: "Gateway att reference sequences", description: "The eight reference att sequences (attB1/2, attP1/2, attL1/2, attR1/2) CloneBio uses, with their length and where each was checked (provenance), and which are written into products.",
        schema: || schema_only(json!({}), &[]), writes: false, run: run_refs },
];
