//! LAMP primer-set design (F3, F2, F1c, B1c, B2, B3, loop primers, FIP and BIP) from `clonebio_core::lamp::design_lamp`.
use super::ext::*;
use super::registry::{Ctx, ToolDef};
use super::sandbox::err;
use super::tools::*;
use clonebio_core::lamp;
use serde_json::{json, Value};

const NUMS: &[&str] = &["len_min", "len_max", "loop_len_min", "loop_len_max", "outer_tm_min", "outer_tm_opt", "outer_tm_max", "inner_tm_min", "inner_tm_opt", "inner_tm_max", "loop_tm_min", "loop_tm_opt", "loop_tm_max",
    "gc_min", "gc_max", "end_dg_max", "amplicon_min", "amplicon_max", "loop_min", "loop_max", "outer_gap_min", "outer_gap_max", "core_gap_min", "off_target_mismatches", "max_results", "primer_nm", "mg_mm"];

fn props() -> Value {
    let mut p = json!({"file": {"type": "string", "description": "A sequence file holding the template, inside the allowed folder."}, "record": {"type": "integer", "minimum": 1},
        "sequence": {"type": "string", "description": "The template letters (A/C/G/T/U only), instead of file. Up to 20,000 bases."},
        "region": span_schema("Design only inside this range (1-based, inclusive). Default: the whole template."),
        "loop_primers": {"type": "boolean", "description": "Also design loop primers LF and LB (default true)."},
        "spacer": {"type": "string", "description": "Between F1c and F2 in FIP, and B1c and B2 in BIP; default TTTT, empty for none."},
        "others": named_seq_schema("Sequences the set must NOT amplify; a set is dropped when all six regions land on one within off_target_mismatches."),
        "inclusive": named_seq_schema("Sequences the set should detect; reported only."),
        "conditions": {"type": "object", "description": "Salt/oligo conditions for Tm; default generic."}});
    let m = p.as_object_mut().unwrap();
    for k in NUMS.iter() { m.insert((*k).into(), json!({"type": "number", "description": if *k == "max_results" { "How many sets to return (1-10, default 3)." } else { "Limit of the design; the defaults are the usual LAMP values." }})); }
    p
}

fn run(ctx: &Ctx, a: &Value) -> R {
    strict(a, &schema_only(props(), &[]))?;
    let (template, _) = dna_text(ctx, a, 20_000, "The template")?;
    let mut req = serde_json::Map::new();
    req.insert("template".into(), json!(template));
    for (k, v) in a.as_object().into_iter().flatten() {
        match k.as_str() {
            "file" | "record" | "sequence" | "region" | "others" | "inclusive" => {}
            "loop_primers" => { if !v.is_boolean() { return Err(err("BAD_ARGUMENT", "loop_primers must be true or false.")) } req.insert("loopPrimers".into(), v.clone()); }
            "spacer" | "conditions" => { req.insert(camel(k), v.clone()); }
            _ => { if !v.is_number() { return Err(err("BAD_ARGUMENT", format!("{k} must be a number."))) } req.insert(camel(k), v.clone()); }
        }
    }
    if let Some(s) = span_arg(a, "region")? { req.insert("region".into(), s); }
    for k in ["others", "inclusive"] {
        let l = named_seqs(ctx, a, k, 20, 200_000)?;
        req.insert(k.into(), Value::Array(l.into_iter().map(|(n, s)| json!({"name": n, "seq": s})).collect()));
    }
    if let Some(m) = req.get("maxResults").and_then(Value::as_f64) { if !(1.0..=10.0).contains(&m) { return Err(err("BAD_ARGUMENT", "max_results is 1 to 10.")) } }
    let r: lamp::LampRequest = serde_json::from_value(Value::Object(req)).map_err(|e| err("BAD_ARGUMENT", e.to_string()))?;
    let res = lamp::design_lamp(&r).map_err(|m| err("DESIGN_FAILED", m))?;
    let mut v = to_json!(&res)?;
    cap_field(&mut v, "sets", 10);
    add_one_based(&mut v);
    v["note"] = json!("Spans carry both the core's 0-based half-open from/to and 1-based inclusive start/end. Penalties rank sets; they are not predicted performance. Check the sets against your own background sequences before ordering.");
    v["warnings"] = json!([]);
    Ok(v)
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "lamp_design", title: "Design LAMP primers", description: "LAMP primer sets on a template: F3, B3, FIP (F1c+F2), BIP (B1c+B2) and optional loop primers LF/LB, with Tm, end stability, geometry (amplicon, loop and gap sizes), dimer check, repeated-site check and specificity against `others`/`inclusive` sequences you give. Ranked by penalty; at most max_results (default 3).",
        schema: || schema_only(props(), &[]), writes: false, run },
];
