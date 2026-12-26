//! qPCR assay design (SYBR primers or TaqMan primers + probe) from `clonebio_core::qpcr::design_qpcr`.
use super::ext::*;
use super::registry::{Ctx, ToolDef};
use super::sandbox::err;
use super::tools::*;
use clonebio_core::qpcr;
use serde_json::{json, Value};

const NUMS: &[&str] = &["amplicon_min", "amplicon_max", "primer_len_min", "primer_len_max", "primer_tm_min", "primer_tm_opt", "primer_tm_max", "max_tm_diff", "gc_min", "gc_max", "clamp_min", "clamp_max",
    "probe_len_min", "probe_len_max", "probe_offset_min", "probe_offset_opt", "probe_offset_max", "probe_gc_min", "probe_gc_max", "probe_gap", "junction_flank", "off_target_mismatches", "max_results", "primer_nm", "probe_nm", "mg_mm", "junction_after"];

fn props() -> Value {
    let mut p = json!({"file": {"type": "string", "description": "A sequence file holding the template (the cDNA or amplified region), inside the allowed folder."}, "record": {"type": "integer", "minimum": 1},
        "sequence": {"type": "string", "description": "The template letters (A/C/G/T/U only; no ambiguity codes), instead of file. Up to 20,000 bases."},
        "chemistry": {"type": "string", "enum": ["sybr", "taqman"], "description": "sybr = primers only; taqman = primers and a hydrolysis probe. Default sybr."},
        "region": span_schema("The product must lie inside this range (1-based, inclusive). Default: the whole template."),
        "must_cover": span_schema("The product must contain this range (for instance a variant)."),
        "junction_after": {"type": "integer", "minimum": 1, "description": "1-based base after which two exons meet (an exon-exon junction)."},
        "junction_mode": {"type": "string", "enum": ["off", "prefer", "primer", "any"], "description": "With a junction: ignore, rank first, a primer must span, or a primer or the probe must span."},
        "others": named_seq_schema("Sequences the assay must NOT amplify (related genes, a genome, a host); a pair is checked against each."),
        "inclusive": named_seq_schema("Sequences the assay should detect (strains, alleles); reported only."),
        "conditions": {"type": "object", "description": "Salt/oligo conditions for Tm (the same object as melting_temperature's presets expand to); default generic Taq."}});
    let m = p.as_object_mut().unwrap();
    for k in NUMS.iter().copied() { m.insert(k.into(), json!({"type": "number", "description": match k { "max_results" => "How many assays to return (1-10, default 5).", "amplicon_min" => "Default 70.", "amplicon_max" => "Default 150.", "primer_tm_opt" => "Default 60.", "off_target_mismatches" => "Mismatches per primer allowed in the off-target scan, default 3.", _ => "See the core defaults (typical qPCR values)." }})); }
    p
}

fn run(ctx: &Ctx, a: &Value) -> R {
    let sch = schema_only(props(), &[]);
    strict(a, &sch)?;
    let (template, _) = dna_text(ctx, a, 20_000, "The template")?;
    let mut req = serde_json::Map::new();
    req.insert("template".into(), json!(template));
    for (k, v) in a.as_object().into_iter().flatten() {
        match k.as_str() {
            "file" | "record" | "sequence" | "region" | "must_cover" | "others" | "inclusive" | "junction_after" => {}
            "chemistry" | "junction_mode" | "conditions" => { req.insert(camel(k), v.clone()); }
            _ => { if !v.is_number() { return Err(err("BAD_ARGUMENT", format!("{k} must be a number."))) } req.insert(camel(k), v.clone()); }
        }
    }
    if let Some(s) = span_arg(a, "region")? { req.insert("region".into(), s); }
    if let Some(s) = span_arg(a, "must_cover")? { req.insert("mustCover".into(), s); }
    if let Some(j) = num_arg(a, "junction_after")? { req.insert("junction".into(), json!(j as u64)); }
    for k in ["others", "inclusive"] {
        let l = named_seqs(ctx, a, k, 20, 200_000)?;
        req.insert(k.into(), Value::Array(l.into_iter().map(|(n, s)| json!({"name": n, "seq": s})).collect()));
    }
    if let Some(m) = req.get("maxResults").and_then(Value::as_f64) { if !(1.0..=10.0).contains(&m) { return Err(err("BAD_ARGUMENT", "max_results is 1 to 10.")) } }
    let r: qpcr::QpcrRequest = serde_json::from_value(Value::Object(req)).map_err(|e| err("BAD_ARGUMENT", e.to_string()))?;
    let res = qpcr::design_qpcr(&r).map_err(|m| err("DESIGN_FAILED", m))?;
    let mut v = to_json!(&res)?;
    cap_field(&mut v, "assays", 10);
    add_one_based(&mut v);
    v["note"] = json!("Spans in the result carry both the core's 0-based half-open from/to and 1-based inclusive start/end. Penalties rank assays; they are not predicted efficiencies. Off-target checks cover only the `others` you gave, not a genome.");
    v["warnings"] = json!([]);
    Ok(v)
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "qpcr_design", title: "Design a qPCR assay", description: "Primer pairs (SYBR) or primer pairs plus a hydrolysis probe (TaqMan) on a template, with Tm, GC, 3' clamp, hairpin and dimer checks, amplicon size and melt estimate, optional exon-junction spanning, a must-cover range, and a specificity check against `others` and detection check against `inclusive` sequences you give. Ranked by penalty; at most max_results (default 5).",
        schema: || schema_only(props(), &[]), writes: false, run },
];
