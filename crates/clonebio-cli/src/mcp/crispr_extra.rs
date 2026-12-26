//! CRISPR tools added after the first server: Cas13 guide design, prime editing (pegRNA), Sanger ICE editing analysis and amplicon
//! NGS analysis. Each wraps a request/response of `clonebio_core::crispr::*` behind a strict JSON Schema. Lists are capped and say so.
//! Reading is confined to the allowed folders; `write_amplicon_tables` is the only writer here (a NEW CSV, `--allow-write`).
use super::ext::*;
use super::registry::{Ctx, ToolDef};
use super::sandbox::{err, ToolErr};
use super::tools::*;
use clonebio_core::crispr::{amplicon, cas13, ice, prime};
use serde_json::{json, Value};

const MAX_TARGET: usize = 30_000;

fn text_or_file(ctx: &Ctx, a: &Value, what: &str) -> Result<String, ToolErr> { Ok(dna_text(ctx, a, MAX_TARGET, what)?.0) }

// ── Cas13 ──
fn cas13_props() -> Value {
    json!({"file": {"type": "string", "description": "A sequence file holding the target transcript (cDNA), inside the allowed folder."}, "record": {"type": "integer", "minimum": 1},
        "sequence": {"type": "string", "description": "The sense RNA or its cDNA (A/C/G/T/U), instead of file. Up to 30,000 bases."},
        "enzyme": {"type": "string", "enum": ["lwacas13a", "rfxcas13d"], "description": "Default rfxcas13d (CasRx)."},
        "spacer_len": {"type": "integer", "minimum": 20, "maximum": 30, "description": "Default 28 (Lwa) or 30 (Rfx); Rfx accepts 22-30."},
        "require_pfs": {"type": "boolean", "description": "Keep only guides whose 3' protospacer flanking base is H (A, C or U)."},
        "min_gc": {"type": "number", "minimum": 0, "maximum": 1, "description": "Fraction, default 0.30."}, "max_gc": {"type": "number", "minimum": 0, "maximum": 1, "description": "Fraction, default 0.70."},
        "forbid_poly_u": {"type": "boolean", "description": "Default true."},
        "other_transcripts": named_seq_schema("Other transcripts to check for near-matches (off-targets); the target itself may be among them."),
        "max_mismatches": {"type": "integer", "minimum": 0, "maximum": 5, "description": "Off-target search mismatches, default 3."},
        "direct_repeat": {"type": "string", "description": "A direct-repeat sequence to build the full crRNA (otherwise the enzyme's built-in one is not assumed)."},
        "overhang_top": {"type": "string"}, "overhang_bottom": {"type": "string"},
        "top": {"type": "integer", "minimum": 1, "maximum": 50, "description": "How many guides to return, default 10."}})
}
fn run_cas13(ctx: &Ctx, a: &Value) -> R {
    strict(a, &schema_only(cas13_props(), &[]))?;
    let target = text_or_file(ctx, a, "The target")?;
    let d = cas13::Cas13Request::default();
    let req = cas13::Cas13Request {
        target, enzyme: s_arg(a, "enzyme").unwrap_or("rfxcas13d").to_string(), spacer_len: num_arg(a, "spacer_len")?.map(|x| x as usize),
        require_pfs: bool_arg(a, "require_pfs"), min_gc: num_arg(a, "min_gc")?.unwrap_or(d.min_gc), max_gc: num_arg(a, "max_gc")?.unwrap_or(d.max_gc),
        forbid_poly_u: a.get("forbid_poly_u").and_then(Value::as_bool).unwrap_or(true),
        other_transcripts: named_seqs(ctx, a, "other_transcripts", 20, 200_000)?, max_mismatches: num_arg(a, "max_mismatches")?.map_or(d.max_mismatches, |x| x.clamp(0.0, 5.0) as usize),
        direct_repeat: s_arg(a, "direct_repeat").map(String::from), overhang_top: s_arg(a, "overhang_top").unwrap_or("").to_string(), overhang_bottom: s_arg(a, "overhang_bottom").unwrap_or("").to_string(),
        top: num_arg(a, "top")?.map_or(10, |x| x.clamp(1.0, 50.0) as usize),
    };
    let r = cas13::design(&req).map_err(|m| err("DESIGN_FAILED", m))?;
    let mut v = to_json!(&r)?;
    cap_field(&mut v, "guides", 50);
    v["note"] = json!("Scores and accessibility are HEURISTIC ranks, not predicted knockdown. Check guides against the transcriptome yourself; only the transcripts you gave were searched.");
    v["warnings"] = json!([]);
    Ok(v)
}

// ── prime editing ──
fn prime_props() -> Value {
    json!({"file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string", "description": "The target, top strand A/C/G/T (at least 60 bases, up to 30,000), instead of file."},
        "edit_start": {"type": "integer", "minimum": 1, "description": "1-based position of the first base replaced or deleted (for a pure insertion: the base AFTER which the new bases go)."},
        "ref_len": {"type": "integer", "minimum": 0, "description": "Number of reference bases replaced or deleted (0 for a pure insertion). Default 1."},
        "new_seq": {"type": "string", "description": "The bases that replace them (empty for a deletion)."},
        "pam": {"type": "string", "description": "IUPAC PAM of the nickase, default NGG (SpCas9-H840A); NG or NRN for relaxed variants."},
        "max_nick_to_edit": {"type": "integer", "minimum": 1, "maximum": 100, "description": "Default 30."},
        "pbs_len": {"type": "integer", "minimum": 4, "maximum": 30}, "pbs_min": {"type": "integer", "minimum": 4, "maximum": 30}, "pbs_max": {"type": "integer", "minimum": 4, "maximum": 30},
        "rtt_homology": {"type": "integer", "minimum": 1, "maximum": 50, "description": "Unedited bases kept after the edit in the RT template, default 10."},
        "ng_min": {"type": "integer", "minimum": 1}, "ng_max": {"type": "integer", "minimum": 1, "description": "PE3 nicking-guide distance range, default 40-90."},
        "motif": {"type": "string", "description": "Optional 3' epegRNA motif (RNA/DNA letters)."}, "motif_linker": {"type": "string"},
        "vector": {"type": "string", "description": "A guide-cloning vector id (list_reference kind=crispr_vectors), default px330."},
        "ext_overhang_top": {"type": "string"}, "ext_overhang_bottom": {"type": "string"},
        "max_designs": {"type": "integer", "minimum": 1, "maximum": 20, "description": "Default 6."}})
}
fn run_prime(ctx: &Ctx, a: &Value) -> R {
    strict(a, &schema_only(prime_props(), &["edit_start"]))?;
    let target = text_or_file(ctx, a, "The target")?;
    let start = num_arg(a, "edit_start")?.filter(|x| x.fract() == 0.0 && *x >= 1.0).ok_or_else(|| err("BAD_ARGUMENT", "edit_start is required: a whole number from 1 (1-based)."))? as usize;
    let d = prime::PrimeRequest::default();
    let uz = |k: &str, dv: usize| -> Result<usize, ToolErr> { Ok(num_arg(a, k)?.map_or(dv, |x| x.max(0.0) as usize)) };
    let req = prime::PrimeRequest {
        target, edit_start: start - 1, ref_len: uz("ref_len", 1)?, new_seq: s_arg(a, "new_seq").unwrap_or("").to_string(), pam: s_arg(a, "pam").unwrap_or("NGG").to_string(),
        max_nick_to_edit: uz("max_nick_to_edit", d.max_nick_to_edit)?, pbs_len: num_arg(a, "pbs_len")?.map(|x| x as usize), pbs_min: uz("pbs_min", d.pbs_min)?, pbs_max: uz("pbs_max", d.pbs_max)?,
        rtt_homology: uz("rtt_homology", d.rtt_homology)?, ng_min: uz("ng_min", d.ng_min)?, ng_max: uz("ng_max", d.ng_max)?,
        motif: s_arg(a, "motif").map(String::from), motif_linker: s_arg(a, "motif_linker").unwrap_or("").to_string(), vector: s_arg(a, "vector").unwrap_or(&d.vector).to_string(),
        ext_overhang_top: s_arg(a, "ext_overhang_top").unwrap_or("").to_string(), ext_overhang_bottom: s_arg(a, "ext_overhang_bottom").unwrap_or("").to_string(),
        max_designs: num_arg(a, "max_designs")?.map_or(6, |x| x.clamp(1.0, 20.0) as usize),
    };
    let r = prime::design(&req).map_err(|m| err("DESIGN_FAILED", m))?;
    let mut v = to_json!(&r)?;
    cap_field(&mut v, "designs", 20);
    v["note"] = json!("Scores are HEURISTIC ranks, not predicted editing efficiency. Positions in the result are 1-based; edit_start was read as 1-based.");
    v["warnings"] = json!([]);
    Ok(v)
}

// ── ICE (Sanger editing analysis) ──
fn ice_props() -> Value {
    json!({"control_file": {"type": "string", "description": "The wild-type / control Sanger trace (.ab1) inside the allowed folder."}, "edited_file": {"type": "string", "description": "The edited-sample trace (.ab1)."},
        "guide": {"type": "string", "description": "The guide spacer, 5' to 3', 17-30 bases, as it is on the target (before the PAM)."},
        "donor": {"type": "string", "description": "Optional expected knock-in sequence spanning the cut (at least 12 bases before the cut)."},
        "max_deletion": {"type": "integer", "minimum": 1, "maximum": 100}, "max_insertion": {"type": "integer", "minimum": 0, "maximum": 30},
        "window": {"type": "integer", "minimum": 20, "maximum": 300, "description": "Bases from the cut site to fit, default 80."},
        "cut_from_pam": {"type": "integer", "minimum": 0, "maximum": 30, "description": "Cut distance from the PAM-proximal end of the spacer, default 3 (SpCas9)."}})
}
fn run_ice(ctx: &Ctx, a: &Value) -> R {
    strict(a, &schema_only(ice_props(), &["control_file", "edited_file", "guide"]))?;
    let p = |k: &str| -> Result<String, ToolErr> { Ok(ctx.sandbox.read_path(need_str(a, k)?)?.to_string_lossy().into_owned()) };
    let d = ice::IceOptions::default();
    let uz = |k: &str, dv: usize| -> Result<usize, ToolErr> { Ok(num_arg(a, k)?.map_or(dv, |x| x.max(0.0) as usize)) };
    let options = ice::IceOptions { guide: need_str(a, "guide")?.to_string(), donor: s_arg(a, "donor").map(String::from), max_deletion: uz("max_deletion", d.max_deletion)?, max_insertion: uz("max_insertion", d.max_insertion)?, window: uz("window", d.window)?, cut_from_pam: uz("cut_from_pam", d.cut_from_pam)? };
    let r = ice::analyze_files(&ice::IceFilesRequest { control_path: p("control_file")?, edited_path: p("edited_file")?, options }).map_err(|m| err("ANALYSIS_FAILED", m))?;
    let mut v = to_json!(&r)?;
    cap_field(&mut v, "contributions", 100);
    v["note"] = json!("A deconvolution of two Sanger traces (ICE/TIDE-style). Read r_squared: a low value means the percentages should not be trusted. Below about 5% indel is inside the method's noise.");
    Ok(v)
}

// ── amplicon NGS ──
fn amp_props() -> Value {
    json!({"reference_file": {"type": "string", "description": "A sequence file holding the reference amplicon."}, "record": {"type": "integer", "minimum": 1}, "reference_sequence": {"type": "string", "description": "The reference amplicon letters, instead of reference_file."},
        "fastq1": {"type": "string", "description": "FASTQ (read 1) inside the allowed folder."}, "fastq2": {"type": "string", "description": "Optional mate FASTQ (read 2); pairs are merged."},
        "guide": {"type": "string", "description": "The guide spacer (as on the amplicon); gives the cut site."},
        "cut_after": {"type": "integer", "minimum": 0, "description": "1-based: the cut falls AFTER this base (use when there is no guide, or it is not in the amplicon)."},
        "cut_from_pam": {"type": "integer", "minimum": 0, "maximum": 30, "description": "Default 3."}, "donor": {"type": "string", "description": "The full amplicon as it would be after HDR."},
        "window": {"type": "integer", "minimum": 0, "maximum": 50, "description": "Bases each side of the cut that count (default 3)."}, "display_radius": {"type": "integer", "minimum": 1, "maximum": 50, "description": "Default 10."},
        "min_identity": {"type": "number", "minimum": 0, "maximum": 1}, "min_avg_quality": {"type": "number", "minimum": 0, "maximum": 60},
        "max_reads": {"type": "integer", "minimum": 1, "maximum": 200000, "description": "Default 20000."}, "min_merge_overlap": {"type": "integer", "minimum": 1, "maximum": 300}})
}
fn amp_request(ctx: &Ctx, a: &Value) -> Result<amplicon::AmpliconRequest, ToolErr> {
    let reference = match (s_arg(a, "reference_file"), s_arg(a, "reference_sequence")) {
        (Some(f), _) => { let l = load(ctx, &json!({"file": f, "record": a.get("record").cloned().unwrap_or(Value::Null)}))?; dna_only(&l)?; l.doc.seq }
        (None, Some(s)) => { let l = load(ctx, &json!({"sequence": s}))?; l.doc.seq }
        _ => return Err(err("BAD_ARGUMENT", "Give reference_file or reference_sequence.")),
    };
    if reference.len() > 10_000 { return Err(err("TOO_LARGE", "The reference amplicon is longer than 10,000 bases.")) }
    let d = amplicon::AmpliconRequest::default();
    let f = |k: &str, dv: f64| -> Result<f64, ToolErr> { Ok(num_arg(a, k)?.unwrap_or(dv)) };
    let rp = |k: &str| -> Result<String, ToolErr> { Ok(ctx.sandbox.read_path(need_str(a, k)?)?.to_string_lossy().into_owned()) };
    Ok(amplicon::AmpliconRequest {
        reference, guide: s_arg(a, "guide").map(String::from), cut_site: num_arg(a, "cut_after")?.map(|x| x as usize), cut_from_pam: f("cut_from_pam", d.cut_from_pam as f64)? as usize,
        donor: s_arg(a, "donor").map(String::from), window: f("window", d.window as f64)? as usize, display_radius: f("display_radius", d.display_radius as f64)? as usize,
        min_identity: f("min_identity", d.min_identity)?, min_avg_quality: f("min_avg_quality", d.min_avg_quality)?, max_reads: Some(f("max_reads", 20_000.0)?.clamp(1.0, 200_000.0) as usize),
        min_merge_overlap: f("min_merge_overlap", d.min_merge_overlap as f64)? as usize, fastq1: rp("fastq1")?, fastq2: if s_arg(a, "fastq2").is_some() { Some(rp("fastq2")?) } else { None },
    })
}
fn run_amplicon(ctx: &Ctx, a: &Value) -> R {
    let mut sch = amp_props();
    sch.as_object_mut().unwrap().insert("include_positions".into(), json!({"type": "boolean", "description": "Add the per-position coverage table (capped at 400 rows). Default false."}));
    strict(a, &schema_only(sch, &["fastq1"]))?;
    let req = amp_request(ctx, &strip(a, &["include_positions"]))?;
    let r = amplicon::analyze_files(&req).map_err(|m| err("ANALYSIS_FAILED", m))?;
    let mut v = to_json!(&r)?;
    cap_field(&mut v, "alleles", 50);
    cap_field(&mut v, "indel_sizes", 100);
    if bool_arg(a, "include_positions") { cap_field(&mut v, "positions", 400) } else if let Some(m) = v.as_object_mut() { let n = m.get("positions").and_then(Value::as_array).map_or(0, |p| p.len()); m.remove("positions"); m.insert("positionsOmitted".into(), json!(n)); }
    v["note"] = json!("Percentages are of quantified reads. Alignment-based, CRISPResso-style classes; the first max_reads reads are used (see reads_in).");
    Ok(v)
}
fn strip(a: &Value, keys: &[&str]) -> Value { let mut b = a.clone(); if let Some(m) = b.as_object_mut() { for k in keys { m.remove(*k); } } b }
fn run_amplicon_tables(ctx: &Ctx, a: &Value) -> R {
    let mut sch = amp_props();
    let m = sch.as_object_mut().unwrap();
    m.insert("table".into(), json!({"type": "string", "enum": ["alleles", "positions", "indel_sizes", "summary"], "description": "Which table to write. alleles, positions and indel_sizes are CSV; summary is plain text."}));
    m.insert("output_path".into(), json!({"type": "string", "description": "A new file inside the allowed folder."}));
    strict(a, &schema_only(sch, &["fastq1", "table", "output_path"]))?;
    let table = need_str(a, "table")?;
    if !["alleles", "positions", "indel_sizes", "summary"].contains(&table) { return Err(err("BAD_ARGUMENT", "table is alleles, positions, indel_sizes or summary.")) }
    let out = need_str(a, "output_path")?;
    let req = amp_request(ctx, &strip(a, &["table", "output_path"]))?;
    let r = amplicon::analyze_files(&req).map_err(|m| err("ANALYSIS_FAILED", m))?;
    let text = match table { "alleles" => amplicon::alleles_csv(&r), "positions" => amplicon::positions_csv(&r), "indel_sizes" => amplicon::indel_sizes_csv(&r), _ => amplicon::summary_text(&r) };
    let p = ctx.sandbox.write_new(out, text.as_bytes())?;
    Ok(json!({"written": p.to_string_lossy(), "table": table, "bytes": text.len(), "readsIn": r.reads_in, "quantified": r.quantified, "warnings": r.warnings}))
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "cas13_design", title: "Design Cas13 guides (RNA knockdown)", description: "Ranks Cas13 (LwaCas13a or RfxCas13d/CasRx) guide spacers along a target transcript: GC, 3' protospacer-flanking base, poly-U, target accessibility (a heuristic stem finder), near-matches in other transcripts you give, and cloning oligos. Ranks are heuristic, not predicted knockdown. Returns at most `top` guides.",
        schema: || schema_only(cas13_props(), &[]), writes: false, run: run_cas13 },
    ToolDef { name: "prime_edit_design", title: "Design prime-editing pegRNAs", description: "pegRNAs for a substitution, insertion or deletion on a target (PBS, RT template, extension, PE3/PE3b nicking guides, spacer and extension oligos, a note when the edit blocks re-nicking). Scores are heuristic ranks, not predicted efficiency. edit_start is 1-based.",
        schema: || schema_only(prime_props(), &["edit_start"]), writes: false, run: run_prime },
    ToolDef { name: "ice_analyze", title: "Sanger editing analysis (ICE-style)", description: "Estimates indel %, knockout score, knock-in % and the contributing alleles from two Sanger traces (.ab1): an unedited control and an edited sample, with the guide. Check r_squared; below about 5% indel is inside the method's noise.",
        schema: || schema_only(ice_props(), &["control_file", "edited_file", "guide"]), writes: false, run: run_ice },
    ToolDef { name: "amplicon_analyze", title: "Amplicon NGS editing analysis", description: "Aligns amplicon FASTQ reads (single or paired, merged) to a reference around a cut site and classifies them (unmodified, indel, substitution-only, HDR, mixed, frameshift) with an allele table and indel-size distribution. Reads at most max_reads (default 20,000). Per-position table only when include_positions is set (capped). Writes nothing; use write_amplicon_tables to save a table.",
        schema: || { let mut p = amp_props(); p.as_object_mut().unwrap().insert("include_positions".into(), json!({"type": "boolean", "description": "Add the per-position coverage table (capped at 400 rows). Default false."})); schema_only(p, &["fastq1"]) }, writes: false, run: run_amplicon },
    ToolDef { name: "write_amplicon_tables", title: "Write an amplicon analysis table", description: "Runs the amplicon analysis and saves one table (alleles, positions, indel_sizes as CSV, or the summary text) to a NEW file inside the allowed folder (never replaces one). Needs the server started with --allow-write.",
        schema: || { let mut p = amp_props(); let m = p.as_object_mut().unwrap(); m.insert("table".into(), json!({"type": "string", "enum": ["alleles", "positions", "indel_sizes", "summary"], "description": "Which table to write. alleles, positions and indel_sizes are CSV; summary is plain text."})); m.insert("output_path".into(), json!({"type": "string", "description": "A new file inside the allowed folder."})); schema_only(p, &["fastq1", "table", "output_path"]) }, writes: true, run: run_amplicon_tables },
];
