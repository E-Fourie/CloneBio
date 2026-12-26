//! Design tools: CRISPR guides and off-targets, codon optimisation, Golden Gate domestication, synthesis screening, mutagenesis.
//! Positions in and out are 1-based and inclusive unless a description says otherwise. Every list is capped (`limit`, with `truncated`).
use super::registry::{Ctx, ToolDef};
use super::sandbox::err;
use super::tools::*;
use crate::Args;
use clonebio_core::{codon, codonopt, crispr, domesticate, mutagenesis, synthscreen};
use serde_json::{json, Value};

fn crispr_opts(a: &Value, args: &mut Args) {
    for (k, o) in [("nuclease", "nuclease"), ("pam", "pam"), ("pam_side", "pam-side"), ("spacer", "spacer"), ("vector", "vector"), ("min_gc", "min-gc"), ("max_gc", "max-gc"),
                   ("max_stem", "max-stem"), ("max_mismatches", "max-mm"), ("guide", "guide"), ("record", "record"), ("molecule", "molecule"), ("dna_bulges", "dna-bulges"), ("rna_bulges", "rna-bulges")] {
        if let Some(v) = string_or_number(a, k) { args.opt.push((o.to_string(), v)) }
    }
    for (k, o) in [("include_failing", "all"), ("allow_poly_t", "allow-poly-t"), ("circular", "circular")] { if bool_arg(a, k) { args.opt.push((o.to_string(), "true".to_string())) } }
}
fn real_path(ctx: &Ctx, a: &Value) -> Result<String, super::sandbox::ToolErr> { Ok(ctx.sandbox.read_path(need_str(a, "file")?)?.to_string_lossy().into_owned()) }

fn run_crispr_guides(ctx: &Ctx, a: &Value) -> R {
    let limit = limit_arg(a, 100, 2000)?;
    let mut args = Args { pos: vec![real_path(ctx, a)?], opt: vec![] };
    crispr_opts(a, &mut args);
    let mut v = out_json(cli(crate::crispr_cmd::guides(&args))?);
    cap_field(&mut v, "guides", limit);
    Ok(v)
}
fn run_crispr_offtargets(ctx: &Ctx, a: &Value) -> R {
    let limit = limit_arg(a, 100, 2000)?;
    let mut args = Args { pos: vec![real_path(ctx, a)?], opt: vec![] };
    crispr_opts(a, &mut args);
    let mut v = out_json(cli(crate::crispr_cmd::offtargets(&args))?);
    cap_field(&mut v, "sites", limit);
    Ok(v)
}
fn run_crispr_genome(ctx: &Ctx, a: &Value) -> R {
    let limit = limit_arg(a, 200, 5000)?;
    let mut args = Args { pos: vec![real_path(ctx, a)?], opt: vec![] };
    crispr_opts(a, &mut args);
    let mut v = out_json(cli(crate::crispr_cmd::genome_scan(&args))?);
    cap_field(&mut v, "results", limit);
    Ok(v)
}

fn gc_window(a: &Value) -> Result<Option<(usize, f64, f64)>, super::sandbox::ToolErr> {
    let Some(g) = a.get("gc") else { return Ok(None) };
    if g.is_null() { return Ok(None) }
    let f = |k: &str| g.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
    match (f("window"), f("min"), f("max")) {
        (Some(w), Some(lo), Some(hi)) if w >= 8.0 && lo >= 0.0 && hi <= 100.0 && lo < hi => Ok(Some((w as usize, lo, hi))),
        _ => Err(err("BAD_ARGUMENT", "gc must be {window (bases, at least 8), min (percent), max (percent)} with min below max.")),
    }
}

fn run_codon(_ctx: &Ctx, a: &Value) -> R {
    let host = s_arg(a, "host").unwrap_or("e_coli");
    let mut o = codonopt::Options::new(host);
    codon::table(host).map_err(|m| err("BAD_ARGUMENT", format!("{m}. Known hosts: {}.", codon::list().iter().map(|h| h.id.clone()).collect::<Vec<_>>().join(", "))))?;
    o.strategy = match s_arg(a, "strategy").unwrap_or("max") { "max" => codonopt::Strategy::Max, "weighted" => codonopt::Strategy::Weighted, "harmonise" => codonopt::Strategy::Harmonise, _ => return Err(err("BAD_ARGUMENT", "strategy is max, weighted or harmonise.")) };
    if let Some(h) = s_arg(a, "source_host") { codon::table(h).map_err(|m| err("BAD_ARGUMENT", m))?; o.source_host = Some(h.to_string()) }
    if let Some(s) = num_arg(a, "seed")? { o.seed = s.max(0.0) as u64 }
    if let Some(b) = a.get("stop").and_then(Value::as_bool) { o.stop = b }
    o.avoid_enzymes = str_list(a, "avoid_enzymes");
    o.avoid_motifs = str_list(a, "avoid_motifs");
    if let Some(x) = num_arg(a, "max_homopolymer")? { o.max_homopolymer = Some(x.max(2.0) as usize) }
    o.gc = gc_window(a)?;
    if let Some(x) = num_arg(a, "repeat_len")? { o.repeat_len = Some(x.max(6.0) as usize) }
    if let Some(x) = num_arg(a, "min_fraction")? { o.min_fraction = x.clamp(0.0, 1.0) }
    let r = match (s_arg(a, "protein"), s_arg(a, "cds")) {
        (Some(p), None) => codonopt::optimise_protein(p, &o),
        (None, Some(c)) => codonopt::optimise_dna(c, &o),
        _ => return Err(err("BAD_ARGUMENT", "Give exactly one of protein (amino-acid letters) or cds (DNA read in frame from its first base).")),
    }.map_err(|m| err("OPTIMISE_FAILED", m))?;
    let mut v = serde_json::to_value(&r).map_err(|e| err("INTERNAL", e.to_string()))?;
    v["host"] = json!(host);
    v["strategy"] = json!(s_arg(a, "strategy").unwrap_or("max"));
    v["note"] = json!("Deterministic for a given seed. `remaining` lists constraints that could not be met; `at` is 0-based.");
    cap_field(&mut v, "remaining", 200);
    Ok(v)
}

fn run_domesticate(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let enzymes = str_list(a, "enzymes");
    if enzymes.is_empty() { return Err(err("BAD_ARGUMENT", "enzymes is required: the Type IIS (or other) enzymes whose sites must go, e.g. \"BsaI, BsmBI\".")) }
    let n = l.doc.seq.len() as i64;
    let (regions, skipped) = match a.get("regions").and_then(Value::as_array) {
        Some(list) => {
            let mut out = vec![];
            for r in list {
                let (s, e) = (r.get("start").and_then(Value::as_i64), r.get("end").and_then(Value::as_i64));
                let (Some(s), Some(e)) = (s, e) else { return Err(err("BAD_ARGUMENT", "Each region needs start and end (1-based, inclusive).")) };
                if !(s >= 1 && e >= s && e <= n) { return Err(err("BAD_ARGUMENT", format!("A region must satisfy 1 <= start <= end <= {n}."))) }
                out.push(domesticate::CdsRegion::new(r.get("name").and_then(Value::as_str).unwrap_or("region"), s - 1, e, if r.get("strand").and_then(Value::as_i64) == Some(-1) { -1 } else { 1 }));
            }
            (out, vec![])
        }
        None => domesticate::regions_of(&l.doc.features),
    };
    let o = domesticate::Options { enzymes, host: s_arg(a, "host").map(String::from), circular: l.doc.circular, regions, edit_noncoding: bool_arg(a, "edit_noncoding") };
    let rep = domesticate::domesticate(&l.doc.seq, &o);
    let mut v = serde_json::to_value(&rep).map_err(|e| err("INTERNAL", e.to_string()))?;
    if rep.seq.len() > 200_000 { v["seq"] = Value::Null; v["sequenceOmitted"] = json!("longer than 200 kb") }
    let limit = limit_arg(a, 200, 2000)?;
    for k in ["before", "after", "edits", "unresolved"] { cap_field(&mut v, k, limit) }
    v["codingRegions"] = json!(o.regions.len());
    v["skippedFeatures"] = json!(skipped);
    v["note"] = json!("Site and edit coordinates (from, to) are 0-based half-open on the sequence. Edits are silent synonymous codon changes inside the coding regions only unless edit_noncoding is true.");
    v["warnings"] = json!(l.warnings.iter().map(|(c, m)| json!({"code": c, "message": m})).collect::<Vec<_>>());
    Ok(v)
}

fn run_synth(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let vendor = s_arg(a, "vendor").unwrap_or("twist_gene");
    if synthscreen::vendor(vendor).is_none() { return Err(err("BAD_ARGUMENT", format!("Unknown vendor. Known: {}.", synthscreen::vendors().iter().map(|v| v.id.as_str()).collect::<Vec<_>>().join(", ")))) }
    let o = synthscreen::Options { enzymes: str_list(a, "enzymes"), program_checks: a.get("program_checks").and_then(Value::as_bool).unwrap_or(true) };
    let r = synthscreen::screen(&l.doc.seq, vendor, &o).map_err(|m| err("SCREEN_FAILED", m))?;
    let mut v = serde_json::to_value(&r).map_err(|e| err("INTERNAL", e.to_string()))?;
    cap_field(&mut v, "findings", limit_arg(a, 200, 2000)?);
    v["note"] = json!("Finding `at` is 0-based, `len` 0 means the whole sequence. This checks the vendor's published rules and CloneBio's own; the vendor's own screening decides.");
    v["warnings"] = json!(l.warnings.iter().map(|(c, m)| json!({"code": c, "message": m})).collect::<Vec<_>>());
    Ok(v)
}

fn int(a: &Value, k: &str) -> Option<i64> { a.get(k).and_then(Value::as_i64) }

fn run_mutagenesis(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let c = a.get("change").filter(|c| c.is_object()).ok_or_else(|| err("BAD_ARGUMENT", "change is required: {type: substitution|deletion|insertion, ...}."))?;
    let kind = c.get("type").and_then(Value::as_str).unwrap_or("substitution");
    let n = l.doc.seq.len() as i64;
    let mut ch = mutagenesis::Change { kind: Some(kind.to_string()), ..Default::default() };
    match kind {
        "substitution" | "deletion" => {
            let (Some(s), Some(e)) = (int(c, "start"), int(c, "end")) else { return Err(err("BAD_ARGUMENT", "change.start and change.end are required (1-based, inclusive).")) };
            if !(s >= 1 && e >= s && e <= n) { return Err(err("BAD_ARGUMENT", format!("change must satisfy 1 <= start <= end <= {n}."))) }
            ch.from = Some(s - 1); ch.to = Some(e);
            if kind == "substitution" { ch.replacement = Some(c.get("replacement").and_then(Value::as_str).unwrap_or("").to_string()) }
        }
        "insertion" => {
            let after = int(c, "after").ok_or_else(|| err("BAD_ARGUMENT", "change.after is required: insert after this 1-based base (0 = before the first)."))?;
            if !(0..=n).contains(&after) { return Err(err("BAD_ARGUMENT", format!("change.after must be from 0 to {n}."))) }
            ch.at = Some(after);
            ch.insert = Some(c.get("insert").and_then(Value::as_str).unwrap_or("").to_string());
        }
        _ => return Err(err("BAD_ARGUMENT", "change.type is substitution, deletion or insertion.")),
    }
    let o: mutagenesis::DesignOpts = serde_json::from_value(a.get("options").cloned().unwrap_or_else(|| json!({}))).map_err(|e| err("BAD_ARGUMENT", format!("options: {e}")))?;
    let d = mutagenesis::design(&l.doc.seq, l.doc.circular, &ch, &o).map_err(|m| err("DESIGN_FAILED", m))?;
    let mut v = serde_json::to_value(&d).map_err(|e| err("INTERNAL", e.to_string()))?;
    v["note"] = json!("Coordinates inside the design are 0-based half-open template positions. Options: method (q5-sdm | overlapping | ...), targetTm, minLen, maxLen, tailMax, circularise.");
    Ok(v)
}

fn run_saturation(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let n = l.doc.seq.len() as i64;
    let c = a.get("cds").filter(|c| c.is_object()).ok_or_else(|| err("BAD_ARGUMENT", "cds is required: {start, end, strand} (1-based, inclusive)."))?;
    let (Some(s), Some(e)) = (int(c, "start"), int(c, "end")) else { return Err(err("BAD_ARGUMENT", "cds.start and cds.end are required.")) };
    if !(s >= 1 && e >= s && e <= n && (e - s + 1) % 3 == 0) { return Err(err("BAD_ARGUMENT", format!("cds must satisfy 1 <= start <= end <= {n} and be a whole number of codons."))) }
    let codons: Vec<f64> = a.get("codons").and_then(Value::as_array).map(|x| x.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    if codons.is_empty() || codons.len() > 50 { return Err(err("BAD_ARGUMENT", "codons is required: 1 to 50 codon numbers (1-based within the CDS).")) }
    let spec = mutagenesis::Spec {
        cds: mutagenesis::Cds { from: s - 1, to: e, strand: Some(if int(c, "strand") == Some(-1) { -1 } else { 1 }) }, codons,
        scheme: s_arg(a, "scheme").map(String::from), method: s_arg(a, "method").map(String::from),
        options: match a.get("options") { Some(o) if o.is_object() => Some(serde_json::from_value(o.clone()).map_err(|e| err("BAD_ARGUMENT", format!("options: {e}")))?), _ => None },
    };
    let r = mutagenesis::saturation(&l.doc.seq, l.doc.circular, &spec).map_err(|m| err("DESIGN_FAILED", m))?;
    serde_json::to_value(&r).map_err(|e| err("INTERNAL", e.to_string()))
}

fn file_schema(extra: Value, required: &[&str]) -> Value {
    let mut p = json!({"file": {"type": "string", "description": "Path inside the allowed folder."}, "record": {"type": "integer", "minimum": 1}, "molecule": {"type": "string", "enum": ["dna", "protein"]}, "limit": {"type": "integer", "minimum": 1, "description": "Most items to return; `truncated` says if more existed."}});
    if let (Some(m), Some(e)) = (p.as_object_mut(), extra.as_object()) { for (k, v) in e { m.insert(k.clone(), v.clone()); } }
    schema_only(p, required)
}
fn nuclease_ids() -> Vec<&'static str> { crispr::nucleases().iter().map(|n| n.id).collect() }

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "crispr_guides", title: "Find CRISPR guides", description: "Guide RNAs (protospacer + PAM) in a sequence file for a nuclease (SpCas9, SaCas9, Cas12a ... or a custom PAM), with GC, stem and Pol III issues, and cloning oligos for a vector if asked. Passing guides only unless include_failing.",
        schema: || file_schema(json!({"nuclease": {"type": "string", "enum": nuclease_ids(), "description": "Default spcas9."}, "pam": {"type": "string", "description": "A custom PAM (IUPAC) instead of nuclease."}, "pam_side": {"type": "string", "enum": ["3", "5"]}, "spacer": {"type": "integer"},
            "vector": {"type": "string", "description": "A guide-cloning vector id (see list_reference kind=crispr_vectors): adds the oligos to order."}, "min_gc": {"type": "number"}, "max_gc": {"type": "number"}, "max_stem": {"type": "integer"}, "allow_poly_t": {"type": "boolean"}, "include_failing": {"type": "boolean"}}), &["file"]), writes: false, run: run_crispr_guides },
    ToolDef { name: "crispr_offtargets", title: "Off-targets inside a sequence", description: "Sites in a sequence file that a 20-base guide could also cut (up to max_mismatches mismatches), with MIT and CFD scores and a specificity score.",
        schema: || file_schema(json!({"guide": {"type": "string", "description": "20 bases A/C/G/T."}, "max_mismatches": {"type": "integer", "minimum": 0, "maximum": 6}, "pam": {"type": "string", "description": "Default NRG."}}), &["file", "guide"]), writes: false, run: run_crispr_offtargets },
    ToolDef { name: "crispr_genome_offtargets", title: "Genome-wide off-target search", description: "Indexes a FASTA genome file (inside the allowed folder, up to the size limit) and lists every site within max_mismatches mismatches and optional DNA/RNA bulges of a guide. Local only; large genomes may hit the time limit.",
        schema: || schema_only(json!({"file": {"type": "string", "description": "A FASTA file."}, "guide": {"type": "string"}, "max_mismatches": {"type": "integer", "minimum": 0, "maximum": 6}, "dna_bulges": {"type": "integer", "minimum": 0, "maximum": 2}, "rna_bulges": {"type": "integer", "minimum": 0, "maximum": 2},
            "circular": {"type": "boolean", "description": "Treat the records as circles."}, "nuclease": {"type": "string", "enum": nuclease_ids()}, "pam": {"type": "string"}, "pam_side": {"type": "string", "enum": ["3", "5"]}, "spacer": {"type": "integer"}, "limit": {"type": "integer", "minimum": 1}}), &["file", "guide"]), writes: false, run: run_crispr_genome },
    ToolDef { name: "codon_optimize", title: "Codon-optimise a coding sequence", description: "Re-codes a protein or an in-frame CDS for a host (usage table), keeping the protein identical, while avoiding restriction sites and motifs, long homopolymers, GC extremes and repeats. Reports CAI, GC and any constraint it could not meet.",
        schema: || schema_only(json!({"protein": {"type": "string", "description": "Amino-acid letters (instead of cds)."}, "cds": {"type": "string", "description": "DNA read in frame from its first base (instead of protein)."},
            "host": {"type": "string", "enum": codon::list().iter().map(|h| h.id.clone()).collect::<Vec<_>>(), "description": "Default e_coli."}, "strategy": {"type": "string", "enum": ["max", "weighted", "harmonise"]}, "source_host": {"type": "string", "description": "For harmonise."}, "seed": {"type": "integer"}, "stop": {"type": "boolean"},
            "avoid_enzymes": {"type": "array", "items": {"type": "string"}}, "avoid_motifs": {"type": "array", "items": {"type": "string"}}, "max_homopolymer": {"type": "integer"}, "gc": {"type": "object", "properties": {"window": {"type": "integer"}, "min": {"type": "number"}, "max": {"type": "number"}}}, "repeat_len": {"type": "integer"}, "min_fraction": {"type": "number"}}), &[]), writes: false, run: run_codon },
    ToolDef { name: "domesticate_sequence", title: "Golden Gate domestication", description: "Removes internal sites of the named enzymes (e.g. BsaI, BsmBI) from coding regions by silent synonymous codon changes, proving the protein is unchanged. Regions default to the file's single-part CDS features, or give regions.",
        schema: || schema(json!({"enzymes": {"type": "array", "items": {"type": "string"}, "description": "Or one comma-separated string."}, "host": {"type": "string", "description": "A codon-usage host id to prefer common codons."}, "regions": {"type": "array", "items": {"type": "object", "properties": {"name": {"type": "string"}, "start": {"type": "integer", "minimum": 1}, "end": {"type": "integer", "minimum": 1}, "strand": {"type": "integer", "enum": [1, -1]}}, "required": ["start", "end"]}},
            "edit_noncoding": {"type": "boolean"}, "limit": {"type": "integer", "minimum": 1}}), &["enzymes"]), writes: false, run: run_domesticate },
    ToolDef { name: "synthesis_screen", title: "Screen a sequence for gene synthesis", description: "Checks a sequence against a synthesis vendor's published rules (length, GC, homopolymers, alphabet) and CloneBio's own (repeats, extreme local GC, unwanted enzyme sites). Says what was not checked.",
        schema: || schema(json!({"vendor": {"type": "string", "enum": synthscreen::vendors().iter().map(|v| v.id.clone()).collect::<Vec<_>>()}, "enzymes": {"type": "array", "items": {"type": "string"}}, "program_checks": {"type": "boolean"}, "limit": {"type": "integer", "minimum": 1}}), &[]), writes: false, run: run_synth },
    ToolDef { name: "design_mutagenesis", title: "Design site-directed mutagenesis primers", description: "Primers for a substitution, deletion or insertion on a template (Q5-style back-to-back, overlapping QuikChange-style), with Tm and the method choice explained.",
        schema: || schema(json!({"change": {"type": "object", "properties": {"type": {"type": "string", "enum": ["substitution", "deletion", "insertion"]}, "start": {"type": "integer", "minimum": 1}, "end": {"type": "integer", "minimum": 1}, "replacement": {"type": "string"}, "after": {"type": "integer", "minimum": 0}, "insert": {"type": "string"}}, "description": "substitution: start,end,replacement (1-based, inclusive). deletion: start,end. insertion: after,insert."},
            "options": {"type": "object", "description": "method, targetTm, minLen, maxLen, tailMax, circularise."}}), &["change"]), writes: false, run: run_mutagenesis },
    ToolDef { name: "saturation_mutagenesis", title: "Saturation / degenerate-codon mutagenesis", description: "Primers and library statistics for degenerate codons (NNK, NNS, NDT, 22c-trick ...) at chosen codons of a CDS.",
        schema: || schema(json!({"cds": {"type": "object", "properties": {"start": {"type": "integer", "minimum": 1}, "end": {"type": "integer", "minimum": 1}, "strand": {"type": "integer", "enum": [1, -1]}}, "required": ["start", "end"]}, "codons": {"type": "array", "maxItems": 50, "items": {"type": "integer", "minimum": 1}, "description": "Codon numbers within the CDS."},
            "scheme": {"type": "string", "description": "Default NNK."}, "method": {"type": "string"}, "options": {"type": "object"}}), &["cds", "codons"]), writes: false, run: run_saturation },
];
