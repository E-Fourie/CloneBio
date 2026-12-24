//! CloneBio's own tools. Each wraps a function of clonebio-core (or the command line's own function, so the two cannot drift)
//! behind a JSON Schema. A sequence is given inline (`sequence`) or by `file` inside an allowed folder; positions are 1-based
//! and inclusive in both the inputs and the outputs unless the description says otherwise.
use super::registry::{Ctx, ToolDef};
use super::sandbox::{err, ToolErr};
use crate::{Args, Out};
use clonebio_core::{align, digest as digestmod, dna, edit, enzymelists, enzymes, featuredetect, find, formats, gel, orfs, overlapdesign, pcr, plasmidcheck, primerdesign};
use serde_json::{json, Map, Value};

pub(super) type R = Result<Value, ToolErr>;

// ── argument helpers ──
pub(super) fn s_arg<'a>(a: &'a Value, k: &str) -> Option<&'a str> { a.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()) }
pub(super) fn num_arg(a: &Value, k: &str) -> Result<Option<f64>, ToolErr> {
    match a.get(k) { None | Some(Value::Null) => Ok(None), Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| err("BAD_ARGUMENT", format!("{k} must be a number."))) }
}
pub(super) fn bool_arg(a: &Value, k: &str) -> bool { a.get(k).and_then(Value::as_bool).unwrap_or(false) }
pub(super) fn need_str<'a>(a: &'a Value, k: &str) -> Result<&'a str, ToolErr> { s_arg(a, k).ok_or_else(|| err("BAD_ARGUMENT", format!("{k} is required (text)."))) }
pub(super) fn out_json(o: Out) -> Value {
    let mut v = o.result;
    if let Some(m) = v.as_object_mut() { m.insert("warnings".into(), Value::Array(o.warnings.iter().map(|(c, m)| json!({"code": c, "message": m})).collect())); }
    v
}
pub(super) fn cli<T>(r: Result<T, crate::CliError>) -> Result<T, ToolErr> { r.map_err(|e| err(e.code, e.message)) }
pub(super) fn sw(v: &str) -> String { v.to_string() }

pub(super) fn string_or_number(a: &Value, k: &str) -> Option<String> {
    match a.get(k) { Some(Value::String(s)) if !s.is_empty() => Some(s.clone()), Some(Value::Number(n)) => Some(n.to_string()), _ => None }
}

pub(super) struct Loaded { pub doc: formats::Doc, pub warnings: Vec<(String, String)>, pub from_file: Option<std::path::PathBuf> }

/// The sequence the arguments name: `file` (+ `record`, `molecule`) or inline `sequence` (+ `circular`).
pub(super) fn load(ctx: &Ctx, a: &Value) -> Result<Loaded, ToolErr> {
    if let Some(f) = s_arg(a, "file") {
        let (real, bytes) = ctx.sandbox.read_bytes(f)?;
        let molecule = match s_arg(a, "molecule").map(str::to_lowercase).as_deref() { None => None, Some("dna") => Some("DNA"), Some("protein") => Some("protein"), Some(_) => return Err(err("BAD_ARGUMENT", "molecule must be dna or protein.")) };
        let name = real.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let r = formats::parse(&name, &bytes, molecule).map_err(|m| err("PARSE_FAILED", m))?;
        if r.docs.is_empty() { return Err(err("NO_RECORDS", format!("No sequence records were found in {f}."))) }
        let i = num_arg(a, "record")?.unwrap_or(1.0);
        if !(i.fract() == 0.0 && i >= 1.0 && i <= r.docs.len() as f64) { return Err(err("BAD_ARGUMENT", format!("record must be a whole number from 1 to {}.", r.docs.len()))) }
        let mut warnings = Vec::new();
        for w in r.docs.iter().flat_map(|d| d.meta.warnings.iter().flatten()) { warnings.push((w.code.clone(), w.message.clone())) }
        let doc = r.docs[i as usize - 1].clone();
        return Ok(Loaded { doc, warnings, from_file: Some(real) });
    }
    let text = s_arg(a, "sequence").ok_or_else(|| err("BAD_ARGUMENT", "Give either file (a path inside the allowed folder) or sequence (the letters)."))?;
    if text.len() as u64 > ctx.limits.max_file_bytes { return Err(err("TOO_LARGE", "The sequence is longer than the size limit.")) }
    let c = dna::clean_dna_with(text, dna::CleanOpts { gaps_as_n: true, rna: true });
    if c.seq.is_empty() { return Err(err("EMPTY", "There are no nucleotide letters in the sequence.")) }
    let mut warnings = Vec::new();
    if c.invalid > 0 { warnings.push(("SEQ_INVALID".to_string(), format!("{} letter(s) that are not nucleotide codes were read as N.", c.invalid))) }
    let doc = formats::make_doc(formats::DocParts { name: Some(s_arg(a, "name").unwrap_or("sequence").to_string()), molecule: Some("DNA".into()), seq: Some(c.seq), circular: bool_arg(a, "circular"), ..Default::default() });
    Ok(Loaded { doc, warnings, from_file: None })
}
pub(super) fn dna_only(l: &Loaded) -> Result<(), ToolErr> { if l.doc.molecule == "protein" { Err(err("NOT_DNA", "That record is a protein.")) } else { Ok(()) } }
pub(super) fn as_document(l: &Loaded) -> Result<edit::Document, ToolErr> { edit::Document::from_formats(&l.doc).map_err(|m| err("INTERNAL", m)) }

// ── schema helpers ──
pub(super) fn seq_props() -> Map<String, Value> {
    let mut p = Map::new();
    p.insert("file".into(), json!({"type": "string", "description": "Path of a sequence file (GenBank, FASTA, EMBL, SnapGene .dna, GFF ...) inside the folder the user allowed. Relative paths are taken inside that folder."}));
    p.insert("record".into(), json!({"type": "integer", "minimum": 1, "description": "Which record of a multi-record file (1-based, default 1)."}));
    p.insert("sequence".into(), json!({"type": "string", "description": "The nucleotide letters, instead of file."}));
    p.insert("circular".into(), json!({"type": "boolean", "description": "For an inline sequence: it is a circle (a plasmid). Files carry their own topology."}));
    p
}
pub(super) fn schema(extra: Value, required: &[&str]) -> Value {
    let mut props = seq_props();
    if let Some(m) = extra.as_object() { for (k, v) in m { props.insert(k.clone(), v.clone()); } }
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}
/// At most `limit` items of `v`, and whether some were dropped (every list an agent can ask for is capped like this).
pub(super) fn cap<T>(mut v: Vec<T>, limit: usize) -> (Vec<T>, bool) { let cut = v.len() > limit; v.truncate(limit); (v, cut) }
/// The `limit` argument: a whole number from 1 to `max` (default `default`).
pub(super) fn limit_arg(a: &Value, default: usize, max: usize) -> Result<usize, ToolErr> {
    match num_arg(a, "limit")? { None => Ok(default), Some(x) if x.fract() == 0.0 && x >= 1.0 && x <= max as f64 => Ok(x as usize), Some(_) => Err(err("BAD_ARGUMENT", format!("limit must be a whole number from 1 to {max}."))) }
}
/// Caps the array at `v[key]` and records `<key>Total` and `truncated` beside it.
pub(super) fn cap_field(v: &mut Value, key: &str, limit: usize) {
    let total = v.get(key).and_then(Value::as_array).map(|a| a.len());
    if let (Some(total), Some(m)) = (total, v.as_object_mut()) {
        if total > limit { if let Some(Value::Array(a)) = m.get_mut(key) { a.truncate(limit) } m.insert("truncated".into(), json!(true)); }
        m.insert(format!("{key}Total"), json!(total));
        m.entry("truncated").or_insert(json!(false));
    }
}
/// A list argument written as an array of strings or one comma-separated string.
pub(super) fn str_list(a: &Value, k: &str) -> Vec<String> {
    match a.get(k) {
        Some(Value::Array(x)) => x.iter().filter_map(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        Some(Value::String(s)) => s.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}
pub(super) fn schema_only(props: Value, required: &[&str]) -> Value { json!({"type": "object", "properties": props, "required": required, "additionalProperties": false}) }

// ── tools ──
fn run_info(ctx: &Ctx, a: &Value) -> R {
    let p = ctx.sandbox.read_path(need_str(a, "file")?)?;
    let mut args = Args { pos: vec![p.to_string_lossy().into_owned()], opt: vec![] };
    if let Some(r) = string_or_number(a, "record") { args.opt.push((sw("record"), r)) }
    if let Some(m) = s_arg(a, "molecule") { args.opt.push((sw("molecule"), m.to_string())) }
    Ok(out_json(cli(crate::info(&args))?))
}
fn run_features(ctx: &Ctx, a: &Value) -> R {
    let p = ctx.sandbox.read_path(need_str(a, "file")?)?;
    let mut args = Args { pos: vec![p.to_string_lossy().into_owned()], opt: vec![] };
    if let Some(r) = string_or_number(a, "record") { args.opt.push((sw("record"), r)) }
    if let Some(m) = s_arg(a, "molecule") { args.opt.push((sw("molecule"), m.to_string())) }
    Ok(out_json(cli(crate::features(&args))?))
}

fn run_digest(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    let mut args = Args { pos: vec![], opt: vec![(sw("enzymes"), need_str(a, "enzymes")?.to_string())] };
    if bool_arg(a, "partial") { args.opt.push((sw("partial"), sw("true"))) }
    // blocked_by_methylation: flag (default: cut, and flag the site) or skip (leave Dam/Dcm-blocked sites uncut); dam / dcm: false = a dam- / dcm- strain or a PCR product
    match s_arg(a, "blocked_by_methylation") { None | Some("flag") => {}, Some("skip") => args.opt.push((sw("blocked-by-methylation"), sw("skip"))), Some(_) => return Err(err("BAD_ARGUMENT", "blocked_by_methylation is flag or skip.")) }
    if a.get("dam").and_then(Value::as_bool) == Some(false) { args.opt.push((sw("no-dam"), sw("true"))) }
    if a.get("dcm").and_then(Value::as_bool) == Some(false) { args.opt.push((sw("no-dcm"), sw("true"))) }
    Ok(out_json(cli(crate::digest_doc(&l.doc, l.warnings, &args))?))
}

fn run_sites(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let want = enzymelists::parse(Some(need_str(a, "enzymes")?));
    if want.names.is_empty() { return Err(err("NO_ENZYMES", format!("None of the enzyme names is known: {}.", want.unknown.join(", ")))) }
    let n = l.doc.seq.len() as i64;
    // blocked_by_methylation: include (default; each site lists what blocks it), exclude (drop Dam/Dcm-blocked sites), only (keep just those)
    let filter = s_arg(a, "blocked_by_methylation").unwrap_or("include");
    if !["include", "exclude", "only"].contains(&filter) { return Err(err("BAD_ARGUMENT", "blocked_by_methylation is include, exclude or only.")) }
    let meth = clonebio_core::methylation::Methylation { dam: a.get("dam").and_then(Value::as_bool).unwrap_or(true), dcm: a.get("dcm").and_then(Value::as_bool).unwrap_or(true) };
    let marks = clonebio_core::methylation::methylated(&l.doc.seq, l.doc.circular);
    let mut per = Vec::new();
    for name in &want.names {
        let e = enzymes::by_name(name).ok_or_else(|| err("NO_ENZYMES", format!("Unknown enzyme {name}.")))?;
        let all = enzymes::find_sites(&l.doc.seq, l.doc.circular, e);
        let total = all.len();
        let mut dropped = 0usize;
        let sites: Vec<Value> = all.iter().filter_map(|s| {
            let blocked = clonebio_core::methylation::blocked(l.doc.seq.len(), s, e.name.as_str(), meth, &marks);
            if (filter == "exclude" && !blocked.is_empty()) || (filter == "only" && blocked.is_empty()) { dropped += 1; return None }
            Some(json!({"start": s.from + 1, "end": if s.to == 0 { n } else { s.to }, "strand": s.strand,
                "cutTopAfter": s.cut_top, "cutBottomAfter": s.cut_bottom, "wrapsOrigin": s.to < s.from, "blockedByMethylation": blocked}))
        }).collect();
        per.push(json!({"enzyme": e.name, "recognition": e.site, "count": sites.len(), "sitesInSequence": total, "filteredOut": dropped, "sites": sites}));
    }
    Ok(json!({"record": l.doc.name, "length": n, "topology": if l.doc.circular {"circular"} else {"linear"}, "enzymes": per, "unknownEnzymes": want.unknown, "rebase": enzymes::rebase_version(),
              "note": "Cut positions are the number of bases from the start of the sequence after which each strand is cut. blockedByMethylation lists Dam/Dcm (the only methylation CloneBio has a sourced enzyme list for; CpG sensitivity is not modelled).", "warnings": []}))
}

fn run_gel(ctx: &Ctx, a: &Value) -> R {
    let percent = num_arg(a, "percent")?.unwrap_or(1.0);
    if !(0.3..=4.0).contains(&percent) { return Err(err("BAD_ARGUMENT", "percent must be between 0.3 and 4 (agarose %).")) }
    let ladder = gel::ladder_by_id(s_arg(a, "ladder").unwrap_or("neb-1kb-plus"));
    let lanes_in = a.get("lanes").and_then(Value::as_array).ok_or_else(|| err("BAD_ARGUMENT", "lanes is required: a list of {label, sizes} or {label, file|sequence, enzymes}."))?;
    if lanes_in.len() > 24 { return Err(err("BAD_ARGUMENT", "At most 24 lanes.")) }
    let mut lanes = vec![("Ladder".to_string(), gel::ladder_lane(ladder), true)];
    let mut warnings: Vec<Value> = vec![];
    for (i, l) in lanes_in.iter().enumerate() {
        let label = l.get("label").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("Lane {}", i + 1));
        let sizes: Vec<f64> = if let Some(arr) = l.get("sizes").and_then(Value::as_array) {
            let mut v = Vec::new();
            for x in arr { let f = x.as_f64().filter(|f| *f >= 1.0 && *f <= 1e7).ok_or_else(|| err("BAD_ARGUMENT", "sizes must be numbers of base pairs from 1 to 10,000,000."))?; v.push(f.round()) }
            v
        } else {
            let ld = load(ctx, l)?;
            dna_only(&ld)?;
            let want = enzymelists::parse(l.get("enzymes").and_then(Value::as_str));
            if want.names.is_empty() { return Err(err("BAD_ARGUMENT", format!("Lane \"{label}\" needs sizes, or a sequence/file with enzymes."))) }
            let d = digestmod::digest(&ld.doc.seq, ld.doc.circular, &want.names, digestmod::DigestOpts::default());
            for u in &want.unknown { warnings.push(json!({"code": "UNKNOWN_ENZYME", "message": format!("{label}: unknown enzyme {u}")})) }
            d.fragments.iter().map(|f| f.length as f64).collect()
        };
        let items: Vec<gel::BandItem> = sizes.iter().map(|&s| gel::BandItem { size: s, count: None }).collect();
        lanes.push((label, gel::with_intensity(&gel::merge_bands(&items), None), false));
    }
    let lane_json: Vec<Value> = lanes.iter().map(|(label, bands, is_ladder)| json!({
        "label": label, "ladder": is_ladder,
        "bands": bands.iter().map(|b| json!({"size": b.size, "count": b.count, "migration": (gel::migration(b.size, percent) * 1000.0).round() / 1000.0, "intensity": (b.intensity * 100.0).round() / 100.0})).collect::<Vec<_>>(),
    })).collect();
    // a plain-text picture: rows are 2% of the run from the well (top) to the front (bottom)
    let rows = 40usize;
    let mut grid = vec![vec![' '; lanes.len() * 8]; rows + 1];
    for (c, (_, bands, _)) in lanes.iter().enumerate() {
        for b in bands { let r = ((gel::migration(b.size, percent) * rows as f64).round() as usize).min(rows); for x in 1..6 { grid[r][c * 8 + x] = if b.intensity > 0.5 { '=' } else { '-' } } }
    }
    let mut picture = format!("wells: {}\n", lanes.iter().map(|l| format!("{:<8}", l.0.chars().take(7).collect::<String>())).collect::<String>().trim_end());
    for row in &grid { picture.push_str(row.iter().collect::<String>().trim_end()); picture.push('\n') }
    Ok(json!({"percent": percent, "ladder": {"id": ladder.id, "name": ladder.name}, "lanes": lane_json, "picture": picture,
              "note": "A simulation from a size-to-distance curve, not a measurement; real gels shift with voltage, buffer and stain.", "warnings": warnings}))
}

fn run_primers(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let (f, t) = (num_arg(a, "target_from")?, num_arg(a, "target_to")?);
    let (Some(f), Some(t)) = (f, t) else { return Err(err("BAD_ARGUMENT", "target_from and target_to are required (1-based, inclusive): the region the product must contain.")) };
    let n = l.doc.seq.len() as f64;
    if !(f >= 1.0 && t >= f && t <= n) { return Err(err("BAD_ARGUMENT", format!("The target must satisfy 1 <= target_from <= target_to <= {n}."))) }
    let mut opts = a.get("options").cloned().unwrap_or_else(|| json!({}));
    if !opts.is_object() { return Err(err("BAD_ARGUMENT", "options must be an object.")) }
    opts["target"] = json!({"from": f as i64 - 1, "to": t as i64});
    let o: primerdesign::Opts = serde_json::from_value(opts).map_err(|e| err("BAD_ARGUMENT", format!("options: {e}")))?;
    let d = primerdesign::design_primers(&l.doc.seq, &o).map_err(|m| err("DESIGN_FAILED", m))?;
    let mut v = serde_json::to_value(&d).map_err(|e| err("INTERNAL", e.to_string()))?;
    v["note"] = json!("Primer from/to inside candidates are 0-based half-open template coordinates.");
    Ok(v)
}

fn run_pcr(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let primers: Vec<pcr::PrimerIn> = serde_json::from_value(a.get("primers").cloned().unwrap_or(Value::Null)).map_err(|e| err("BAD_ARGUMENT", format!("primers must be a list of {{name, seq}}: {e}")))?;
    if primers.len() < 2 || primers.len() > 50 { return Err(err("BAD_ARGUMENT", "Give between 2 and 50 primers.")) }
    let o = pcr::PcrOpts { min_exact: num_arg(a, "min_exact")?.map(|x| x as usize), max_product: num_arg(a, "max_product")?, conditions: Value::Null };
    let products = pcr::pcr(&l.doc.seq, l.doc.circular, &primers, &o);
    Ok(json!({"template": l.doc.name, "length": l.doc.seq.len(), "topology": if l.doc.circular {"circular"} else {"linear"}, "products": serde_json::to_value(&products).unwrap(), "count": products.len(),
              "note": "Product from/to are 0-based half-open positions on the template.", "warnings": []}))
}

fn run_assembly(_ctx: &Ctx, a: &Value) -> R {
    let pieces: Vec<overlapdesign::PieceIn> = serde_json::from_value(a.get("pieces").cloned().unwrap_or(Value::Null)).map_err(|e| err("BAD_ARGUMENT", format!("pieces must be a list of {{name, seq, mode}}: {e}")))?;
    if pieces.len() < 2 || pieces.len() > 12 { return Err(err("BAD_ARGUMENT", "Give between 2 and 12 pieces, in the order they join.")) }
    if pieces.iter().any(|p| p.seq.len() > 200_000) { return Err(err("TOO_LARGE", "A piece is longer than 200 kb.")) }
    let preset = s_arg(a, "preset").unwrap_or("gibson");
    let o = overlapdesign::PlanOpts { linear: bool_arg(a, "linear"), conditions: Value::Null };
    let plan = overlapdesign::plan_assembly(&pieces, &overlapdesign::PresetRef::Id(preset), &o).map_err(|m| err("PLAN_FAILED", m))?;
    Ok(json!({"plan": serde_json::to_value(&plan).unwrap(), "warnings": []}))
}

fn run_align(_ctx: &Ctx, a: &Value) -> R {
    let (x, y) = (need_str(a, "a")?, need_str(a, "b")?);
    if x.len() > 30_000 || y.len() > 30_000 { return Err(err("TOO_LARGE", "Each sequence may have at most 30,000 letters here.")) }
    let mode = match s_arg(a, "mode").unwrap_or("global") { "global" => align::Mode::Global, "local" => align::Mode::Local, "overlap" => align::Mode::Overlap, _ => return Err(err("BAD_ARGUMENT", "mode is global, local or overlap.")) };
    let molecule = match s_arg(a, "molecule").unwrap_or("dna") { "dna" => align::Molecule::Dna, "protein" => align::Molecule::Protein, _ => return Err(err("BAD_ARGUMENT", "molecule is dna or protein.")) };
    let opts = align::Options { mode, molecule, ..Default::default() };
    let r = if bool_arg(a, "read_against_reference") { align::read_against_reference(x, y, &opts) } else { align::pairwise(x, y, &opts) }.map_err(|m| err("ALIGN_FAILED", m))?;
    Ok(json!({"alignment": serde_json::to_value(&r).unwrap(), "warnings": []}))
}

fn run_translate(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    if l.doc.molecule == "protein" { return Err(err("NOT_DNA", "That record is a protein; there is nothing to translate.")) }
    let frame = num_arg(a, "frame")?.unwrap_or(0.0);
    if !(frame == 0.0 || frame == 1.0 || frame == 2.0) { return Err(err("BAD_ARGUMENT", "frame must be 0, 1 or 2.")) }
    let minus = match s_arg(a, "strand") { None | Some("+") => false, Some("-") => true, _ => return Err(err("BAD_ARGUMENT", "strand must be + or -.")) };
    let seq = l.doc.seq.clone();
    let template = if minus { dna::reverse_complement(&seq) } else { seq.clone() };
    let protein = dna::translate(&template, frame as usize);
    let mut w = l.warnings.clone();
    if l.from_file.is_none() { w.clear() }
    Ok(json!({"strand": if minus {"-"} else {"+"}, "frame": frame as usize, "nucleotides": seq.len(), "residues": protein.chars().count(), "protein": protein, "geneticCode": "standard (table 1)",
              "warnings": w.iter().map(|(c, m)| json!({"code": c, "message": m})).collect::<Vec<_>>()}))
}

fn run_orfs(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let strands = match s_arg(a, "strand").unwrap_or("both") { "both" => vec![1, -1], "+" => vec![1], "-" => vec![-1], _ => return Err(err("BAD_ARGUMENT", "strand is both, + or -.")) };
    let o = orfs::OrfOpts { min_codons: num_arg(a, "min_codons")?.map_or(100, |x| x.max(1.0) as usize), strands, circular: l.doc.circular, ..Default::default() };
    let all = orfs::find_orfs(&l.doc.seq, &o);
    let limit = num_arg(a, "limit")?.map_or(100, |x| x.max(1.0) as usize);
    let n = l.doc.seq.len() as i64;
    let items: Vec<Value> = all.iter().take(limit).map(|f| json!({"start": f.from + 1, "end": if f.to == 0 { n } else { f.to }, "strand": f.strand, "frame": f.frame, "codons": f.codons, "wrapsOrigin": f.from >= f.to, "protein": f.protein})).collect();
    Ok(json!({"record": l.doc.name, "total": all.len(), "returned": items.len(), "orfs": items, "minCodons": o.min_codons, "note": "ATG start, standard code; codons count includes the stop.", "warnings": []}))
}

fn run_detect(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let d = as_document(&l)?;
    let hits = featuredetect::detect(&d, featuredetect::feature_library(), num_arg(a, "min_identity")?);
    Ok(json!({"record": l.doc.name, "library": "built-in common plasmid features", "found": serde_json::to_value(&hits).unwrap(),
              "note": "from/to are 0-based half-open; existing=true marks features already annotated in the file.", "warnings": []}))
}

fn run_find(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let d = as_document(&l)?;
    let q = find::clean_query(Some("DNA"), need_str(a, "query")?);
    if q.is_empty() { return Err(err("BAD_ARGUMENT", "The query has no nucleotide letters.")) }
    let o = find::FindOpts { both_strands: a.get("both_strands").and_then(Value::as_bool).unwrap_or(true), mismatches: num_arg(a, "mismatches")?.unwrap_or(0.0).clamp(0.0, 8.0) };
    let hits = find::find_all(&d, &q, Some(o));
    let items: Vec<Value> = hits.iter().take(500).map(|h| json!({"start": h.from + 1, "end": h.to, "strand": h.strand, "mismatches": h.mismatches})).collect();
    Ok(json!({"query": q, "total": hits.len(), "hits": items, "warnings": []}))
}

fn run_tm(_ctx: &Ctx, a: &Value) -> R {
    let mut args = Args { pos: vec![need_str(a, "sequence")?.to_string()], opt: vec![] };
    for (k, o) in [("preset", "preset"), ("primer_nm", "primer-nm"), ("mono_mm", "mono-mm"), ("mg_mm", "mg-mm"), ("dntp_mm", "dntp-mm")] {
        if let Some(v) = string_or_number(a, k) { args.opt.push((o.to_string(), v)) }
    }
    Ok(out_json(cli(crate::tm(&args))?))
}

fn run_plasmid_check(ctx: &Ctx, a: &Value) -> R {
    let mut ra = json!({});
    if let Some(f) = s_arg(a, "reference_file") { ra["file"] = json!(f) }
    if let Some(s) = s_arg(a, "reference_sequence") { ra["sequence"] = json!(s); ra["circular"] = json!(a.get("circular").and_then(Value::as_bool).unwrap_or(true)) }
    if let Some(r) = a.get("record") { ra["record"] = r.clone() }
    let l = load(ctx, &ra)?;
    let (_, bytes) = ctx.sandbox.read_bytes(need_str(a, "reads_file")?)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut args = Args { pos: vec![], opt: vec![] };
    if bool_arg(a, "linear") { args.opt.push((sw("linear"), sw("true"))) }
    for (k, o) in [("min_depth", "min-depth"), ("min_fraction", "min-fraction"), ("min_identity", "min-identity"), ("max_reads", "max-reads")] {
        if let Some(v) = string_or_number(a, k) { args.opt.push((o.to_string(), v)) }
    }
    let mut o = cli(crate::plasmid_check_doc(&l.doc, &text, &args))?;
    o.warnings.extend(l.warnings);
    let _ = plasmidcheck::CheckOpts::default;
    Ok(out_json(o))
}

fn convert_schema() -> Value {
    schema_only(json!({"file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "output_path": {"type": "string"}, "format": {"type": "string"}, "all_records": {"type": "boolean"}, "namespace": {"type": "string"}, "molecule": {"type": "string"}}), &["file", "output_path"])
}
fn run_convert(ctx: &Ctx, a: &Value) -> R {
    super::ext::strict(a, &convert_schema())?;
    let l = load(ctx, &json!({"file": need_str(a, "file")?, "record": a.get("record").cloned().unwrap_or(Value::Null)}))?;
    let out = need_str(a, "output_path")?;
    let ext = out.rsplit('.').next().unwrap_or("").to_lowercase();
    let save = match s_arg(a, "format") {
        Some(id) => formats::SAVE_FORMATS.iter().find(|f| f.id == id),
        None => formats::SAVE_FORMATS.iter().find(|f| f.exts.contains(&ext.as_str())),
    };
    let mut w = l.warnings.clone();
    let (id, bytes): (&str, Vec<u8>) = if let Some(fmt) = save {
        let mut wo = formats::WriteOpts { warnings: Some(Vec::new()), ..Default::default() };
        let bytes = formats::write_bytes_as(fmt.id, &l.doc, &mut wo).map_err(|m| err("WRITE_FAILED", m))?;
        for x in wo.warnings.unwrap_or_default() { w.push((x.code, x.message)) }
        (fmt.id, bytes)
    } else {
        // the other formats (BED, SBOL, ApE, xdna, GTF, CSV, FASTQ, GCG, alignments) of `interchange::EXPORT_FORMATS`; one record is loaded
        let f = match s_arg(a, "format") { Some(id) => clonebio_core::interchange::export_format(id), None => clonebio_core::interchange::export_format_for_ext(&ext) }
            .ok_or_else(|| err("FORMAT_UNKNOWN", format!("Unknown format; choose one of: {}.", formats::SAVE_FORMATS.iter().map(|f| f.id).chain(clonebio_core::interchange::EXPORT_FORMATS.iter().map(|f| f.id)).collect::<Vec<_>>().join(", "))))?;
        let ns = s_arg(a, "namespace");
        let all_docs: Vec<formats::Doc>;
        let docs: &[formats::Doc] = if bool_arg(a, "all_records") && f.multi {
            let (real, bytes) = ctx.sandbox.read_bytes(need_str(a, "file")?)?;
            let name = real.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            all_docs = formats::parse(&name, &bytes, None).map_err(|m| err("PARSE_FAILED", m))?.docs;
            if all_docs.len() > 5000 { return Err(err("TOO_LARGE", "More than 5000 records; convert part of the file.")) }
            &all_docs
        } else { std::slice::from_ref(&l.doc) };
        let x = clonebio_core::interchange::export(f.id, docs, ns).map_err(|m| err("WRITE_FAILED", m))?;
        if docs.len() > 1 { w.push(("RECORDS_WRITTEN".into(), format!("{} records were written.", docs.len()))) }
        for n in &x.notes { w.push(("EXPORT_NOTE".into(), n.clone())) }
        (f.id, x.bytes())
    };
    let path = ctx.sandbox.write_new(out, &bytes)?;
    Ok(json!({"written": path.to_string_lossy(), "format": id, "bytes": bytes.len(), "record": l.doc.name, "features": l.doc.features.len(),
              "warnings": w.iter().map(|(c, m)| json!({"code": c, "message": m})).collect::<Vec<_>>()}))
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "sequence_info", title: "Summarise a sequence file", description: "Name, topology, length, GC, feature counts and header summary of every record in a sequence file.",
        schema: || schema_only(json!({"file": {"type": "string", "description": "Path inside the allowed folder."}, "record": {"type": "integer", "minimum": 1}, "molecule": {"type": "string", "enum": ["dna", "protein"], "description": "Only to settle a sequence too short to tell."}}), &["file"]), writes: false, run: run_info },
    ToolDef { name: "list_features", title: "List annotated features", description: "Every feature of a sequence file with type, location, 1-based span, Sequence Ontology term and qualifiers.",
        schema: || schema_only(json!({"file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "molecule": {"type": "string", "enum": ["dna", "protein"]}}), &["file"]), writes: false, run: run_features },
    ToolDef { name: "find_enzyme_sites", title: "Find restriction sites", description: "Positions of the recognition sites and cut points of named restriction enzymes (REBASE catalogue). Each site says whether Dam or Dcm methylation blocks it; blocked_by_methylation=exclude drops those sites, only keeps just them.",
        schema: || schema(json!({"enzymes": {"type": "string", "description": "Comma-separated names, e.g. \"EcoRI, BamHI\"."}, "blocked_by_methylation": {"type": "string", "enum": ["include", "exclude", "only"], "description": "include (default): every site, each marked; exclude: drop sites blocked by Dam/Dcm; only: keep just the blocked ones."}, "dam": {"type": "boolean", "description": "Treat the DNA as Dam-methylated (default true; false for a dam- strain or a PCR product)."}, "dcm": {"type": "boolean", "description": "Treat the DNA as Dcm-methylated (default true)."}}), &["enzymes"]), writes: false, run: run_sites },
    ToolDef { name: "digest", title: "Virtual restriction digest", description: "Fragments, cut positions and end types of a digest with one or more enzymes, circular or linear. Sites blocked by Dam/Dcm methylation are flagged; blocked_by_methylation=skip leaves them uncut (as in a dam+/dcm+ strain's DNA).",
        schema: || schema(json!({"enzymes": {"type": "string", "description": "Comma-separated names, e.g. \"EcoRI,HindIII\"."}, "partial": {"type": "boolean", "description": "Also list partial-digest fragments."}, "blocked_by_methylation": {"type": "string", "enum": ["flag", "skip"], "description": "flag (default): cut every site and flag the blocked ones; skip: leave Dam/Dcm-blocked sites uncut."}, "dam": {"type": "boolean", "description": "Treat the DNA as Dam-methylated (default true; false for a dam- strain or a PCR product)."}, "dcm": {"type": "boolean", "description": "Treat the DNA as Dcm-methylated (default true)."}}), &["enzymes"]), writes: false, run: run_digest },
    ToolDef { name: "simulate_gel", title: "Simulate an agarose gel", description: "Where bands of given sizes (or the fragments of a digest) run in an agarose gel next to a ladder, with a text picture. A guide, not a measurement.",
        schema: || schema_only(json!({"percent": {"type": "number", "description": "Agarose percent, default 1."}, "ladder": {"type": "string", "description": "A ladder id such as neb-1kb-plus (default), neb-1kb, thermo-1kb, lambda-hindiii."},
            "lanes": {"type": "array", "maxItems": 24, "items": {"type": "object", "properties": {"label": {"type": "string"}, "sizes": {"type": "array", "items": {"type": "number"}, "description": "Fragment sizes in bp."}, "file": {"type": "string"}, "sequence": {"type": "string"}, "circular": {"type": "boolean"}, "enzymes": {"type": "string"}}}}}), &["lanes"]), writes: false, run: run_gel },
    ToolDef { name: "design_primers", title: "Design PCR primer pairs", description: "Ranked primer pairs that amplify a region (1-based, inclusive) of a template, with Tm, GC, hairpin, dimer and 3' checks. Rejected candidates are counted by rule.",
        schema: || schema(json!({"target_from": {"type": "integer", "minimum": 1}, "target_to": {"type": "integer", "minimum": 1}, "options": {"type": "object", "description": "Optional: product {min,max}, len {min,max}, tm {min,opt,max}, gc {min,max}, clamp {min,max}, top, conditions."}}), &["target_from", "target_to"]), writes: false, run: run_primers },
    ToolDef { name: "pcr", title: "Virtual PCR", description: "The products of a PCR on a template with the given primers (exact and tailed matches), with their sites and sizes.",
        schema: || schema(json!({"primers": {"type": "array", "minItems": 2, "maxItems": 50, "items": {"type": "object", "properties": {"name": {"type": "string"}, "seq": {"type": "string", "description": "5' to 3'."}}, "required": ["seq"]}}, "min_exact": {"type": "integer"}, "max_product": {"type": "number"}}), &["primers"]), writes: false, run: run_pcr },
    ToolDef { name: "plan_assembly", title: "Plan an overlap assembly", description: "Overlap sequences and primers to join pieces in order (Gibson, HiFi, In-Fusion, SLIC, CPEC, USER presets).",
        schema: || schema_only(json!({"pieces": {"type": "array", "minItems": 2, "maxItems": 12, "items": {"type": "object", "properties": {"name": {"type": "string"}, "seq": {"type": "string"}, "mode": {"type": "string", "enum": ["pcr", "fixed"]}}, "required": ["seq"]}}, "preset": {"type": "string", "enum": ["gibson", "hifi", "infusion", "slic", "cpec", "user"]}, "linear": {"type": "boolean", "description": "The last piece does not join the first."}}), &["pieces"]), writes: false, run: run_assembly },
    ToolDef { name: "align_sequences", title: "Align two sequences", description: "Pairwise alignment with affine gaps (global, local or overlap), DNA or protein; returns the gapped rows and score.",
        schema: || schema_only(json!({"a": {"type": "string"}, "b": {"type": "string"}, "mode": {"type": "string", "enum": ["global", "local", "overlap"]}, "molecule": {"type": "string", "enum": ["dna", "protein"]}, "read_against_reference": {"type": "boolean", "description": "Try b on both strands (a read against a reference)."}}), &["a", "b"]), writes: false, run: run_align },
    ToolDef { name: "translate", title: "Translate DNA", description: "Translate a sequence in a frame on either strand (standard genetic code).",
        schema: || schema(json!({"frame": {"type": "integer", "enum": [0, 1, 2]}, "strand": {"type": "string", "enum": ["+", "-"]}}), &[]), writes: false, run: run_translate },
    ToolDef { name: "find_orfs", title: "Find open reading frames", description: "ATG-to-stop reading frames on either strand (over the origin for a circle).",
        schema: || schema(json!({"min_codons": {"type": "integer", "description": "Default 100, counting the stop."}, "strand": {"type": "string", "enum": ["both", "+", "-"]}, "limit": {"type": "integer"}}), &[]), writes: false, run: run_orfs },
    ToolDef { name: "detect_features", title: "Detect common features", description: "Finds the built-in library of common plasmid features (promoters, tags, resistance genes, origins) in a sequence by identity.",
        schema: || schema(json!({"min_identity": {"type": "number", "description": "0 to 1, default 0.95."}}), &[]), writes: false, run: run_detect },
    ToolDef { name: "find_sequence", title: "Search for a sequence", description: "Exact or approximate (substitutions only) matches of a short DNA query on both strands. IUPAC codes allowed.",
        schema: || schema(json!({"query": {"type": "string"}, "mismatches": {"type": "integer", "minimum": 0, "maximum": 8}, "both_strands": {"type": "boolean"}}), &["query"]), writes: false, run: run_find },
    ToolDef { name: "melting_temperature", title: "Melting temperature", description: "Nearest-neighbour Tm of a primer or oligo with the salt and oligo conditions stated.",
        schema: || schema_only(json!({"sequence": {"type": "string"}, "preset": {"type": "string", "enum": ["generic-taq", "generic-taq-highmg", "generic-proofreading", "reference-1M"]}, "primer_nm": {"type": "number"}, "mono_mm": {"type": "number"}, "mg_mm": {"type": "number"}, "dntp_mm": {"type": "number"}}), &["sequence"]), writes: false, run: run_tm },
    ToolDef { name: "plasmid_check", title: "Check a plasmid against sequencing reads", description: "Does this FASTQ run match this plasmid? Aligns the reads to the reference (either strand, over the origin), calls the consensus, and reports substitutions, indels, coverage gaps, reads across the origin and a verdict in words.",
        schema: || schema_only(json!({"reference_file": {"type": "string"}, "reference_sequence": {"type": "string"}, "circular": {"type": "boolean", "description": "For reference_sequence; default true."}, "record": {"type": "integer", "minimum": 1}, "reads_file": {"type": "string", "description": "FASTQ inside the allowed folder."},
            "linear": {"type": "boolean"}, "min_depth": {"type": "integer"}, "min_fraction": {"type": "number"}, "min_identity": {"type": "number"}, "max_reads": {"type": "integer"}}), &["reads_file"]), writes: false, run: run_plasmid_check },
    ToolDef { name: "convert_file", title: "Convert a sequence file", description: "Writes a sequence file in another format to a NEW file (never replaces one): GenBank, GenPept, EMBL, DDBJ, GFF3, FASTA, text, SnapGene (.dna, .rna, .prot), ApE, SBOL 2 and 3, DNA Strider/Serial Cloner (.xdna), GTF, BED, feature CSV, FASTQ, GCG and Clustal/Stockholm/PHYLIP alignments (see the format enum). Needs the user to have started the server with --allow-write.",
        schema: || schema_only(json!({"file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "output_path": {"type": "string", "description": "A new file inside the allowed folder."}, "format": {"type": "string", "enum": crate::mcp::ext::all_format_ids(), "description": "Output format id; default from the extension of output_path. SnapGene: dna, rna, prot. GenBank gbk, GenPept gp, embl, ddbj, gff3, fa (FASTA), txt. Others: ape, sbol2, sbol3, xdna (DNA Strider/Serial Cloner), gtf, bed, features-csv, fastq, gcg, and the alignments clustal, stockholm, phylip, phylip-relaxed (alignments and SBOL take every record with all_records)."}, "all_records": {"type": "boolean", "description": "For formats that hold several records (sbol2, sbol3, fastq, clustal, stockholm, phylip): write every record of the file, not just `record`."}, "namespace": {"type": "string", "description": "SBOL base address (http/https) for sbol2/sbol3; default https://example.org/clonebio."}}), &["file", "output_path"]), writes: true, run: run_convert },
];
