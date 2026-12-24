//! RNA secondary structure: minimum-free-energy fold and energy of a given structure (`clonebio_core::rnafold`, Turner 2004, no pseudoknots).
use super::ext::*;
use super::registry::{Ctx, ToolDef};
use super::sandbox::{err, ToolErr};
use super::tools::*;
use clonebio_core::rnafold;
use serde_json::{json, Value};

fn seq_props() -> Value {
    json!({"file": {"type": "string", "description": "A sequence file (the RNA or its DNA), inside the allowed folder."}, "record": {"type": "integer", "minimum": 1},
        "sequence": {"type": "string", "description": "RNA letters (A/C/G/U, T read as U), instead of file."}})
}
fn rna_of(ctx: &Ctx, a: &Value) -> Result<String, ToolErr> {
    // an inline sequence goes to the folder's own cleaner (it names the first bad letter); a file is read as DNA/RNA letters
    if s_arg(a, "file").is_none() { let s = need_str(a, "sequence")?; if s.len() > 20_000 { return Err(err("TOO_LARGE", "The sequence is too long.")) } return Ok(s.to_string()) }
    Ok(dna_text(ctx, a, 20_000, "The sequence")?.0)
}
fn finish(r: Result<rnafold::FoldResult, String>) -> R {
    let r = r.map_err(|m| err(if m.contains("more than") || m.contains("at most") || m.contains("longer") { "TOO_LARGE" } else { "FOLD_FAILED" }, m))?;
    let mut v = to_json!(&r)?;
    cap_field(&mut v, "loops", 400);
    cap_field(&mut v, "pairs", 1200);
    v["maxLength"] = json!(rnafold::MAX_LEN);
    v["warnings"] = json!([]);
    Ok(v)
}
fn run_fold(ctx: &Ctx, a: &Value) -> R {
    strict(a, &schema_only(seq_props(), &[]))?;
    finish(rnafold::run_request(&rnafold::FoldRequest { sequence: rna_of(ctx, a)?, structure: None }))
}
fn run_eval(ctx: &Ctx, a: &Value) -> R {
    let mut p = seq_props();
    p.as_object_mut().unwrap().insert("structure".into(), json!({"type": "string", "description": "Dot-bracket structure, same length as the sequence: ( ) pair, . unpaired."}));
    strict(a, &schema_only(p, &["structure"]))?;
    finish(rnafold::run_request(&rnafold::FoldRequest { sequence: rna_of(ctx, a)?, structure: Some(need_str(a, "structure")?.to_string()) }))
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "fold_rna", title: "Fold an RNA (minimum free energy)", description: "The minimum-free-energy secondary structure of an RNA (up to 1,200 bases) with the Turner 2004 nearest-neighbour model at 37 C, dangles on both sides (RNAfold -d2 arrangement), no pseudoknots: dot-bracket, base pairs, free energy, loop-by-loop energies. No partition function or ensemble.",
        schema: || schema_only(seq_props(), &[]), writes: false, run: run_fold },
    ToolDef { name: "eval_rna_structure", title: "Energy of a given RNA structure", description: "The free energy (Turner 2004, 37 C) of a structure you give in dot-bracket for a sequence, with the loop-by-loop breakdown. Pairs must be A-U, G-C or G-U and the structure must be nested (no pseudoknots).",
        schema: || { let mut p = seq_props(); p.as_object_mut().unwrap().insert("structure".into(), json!({"type": "string", "description": "Dot-bracket structure, same length as the sequence: ( ) pair, . unpaired."})); schema_only(p, &["structure"]) }, writes: false, run: run_eval },
];
