//! Analysis tools: multiple alignment, trees, proteins, Sanger verification and assembly, structure summaries, sequence lint,
//! and the reference lists (enzymes, nucleases, hosts ...). All read-only.
use super::registry::{Ctx, ToolDef};
use super::sandbox::{err, ToolErr};
use super::tools::*;
use clonebio_core::{align, codon, contig, crispr, dna, docheck, enzymes, formats, gel, phylo, protein, proteolysis, structure, synthscreen, thermo, tracefiles};
use serde_json::{json, Value};

/// Named sequences from `sequences`: strings or {name, sequence}.
fn named_seqs(a: &Value, min: usize, max: usize, max_len: usize) -> Result<Vec<(String, String)>, ToolErr> {
    let l = a.get("sequences").and_then(Value::as_array).ok_or_else(|| err("BAD_ARGUMENT", "sequences is required: a list of strings or {name, sequence}."))?;
    if l.len() < min || l.len() > max { return Err(err("BAD_ARGUMENT", format!("Give {min} to {max} sequences."))) }
    let mut out = vec![];
    for (i, x) in l.iter().enumerate() {
        let (n, s) = match x {
            Value::String(s) => (format!("seq{}", i + 1), s.clone()),
            Value::Object(_) => (x.get("name").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("seq{}", i + 1)), x.get("sequence").and_then(Value::as_str).unwrap_or("").to_string()),
            _ => return Err(err("BAD_ARGUMENT", "Each sequence is a string or {name, sequence}.")),
        };
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        if s.is_empty() || s.len() > max_len { return Err(err("BAD_ARGUMENT", format!("Sequence {} is empty or longer than {max_len} letters.", i + 1))) }
        out.push((n, s));
    }
    Ok(out)
}
fn molecule(a: &Value) -> Result<align::Molecule, ToolErr> {
    match s_arg(a, "molecule").unwrap_or("dna") { "dna" => Ok(align::Molecule::Dna), "protein" => Ok(align::Molecule::Protein), _ => Err(err("BAD_ARGUMENT", "molecule is dna or protein.")) }
}

fn aligned_rows(a: &Value, names_seqs: &[(String, String)]) -> Result<(Vec<String>, &'static str), ToolErr> {
    let seqs: Vec<String> = names_seqs.iter().map(|x| x.1.clone()).collect();
    let o = align::Options { molecule: molecule(a)?, ..Default::default() };
    if seqs.len() > 30 && seqs.iter().map(String::len).sum::<usize>() > 200_000 { return Err(err("TOO_LARGE", "Too much sequence to align here.")) }
    match s_arg(a, "method").unwrap_or("progressive") {
        "progressive" => Ok((align::progressive(&seqs, &o).map_err(|m| err("ALIGN_FAILED", m))?.rows, "progressive")),
        "star" => Ok((align::multiple(&seqs, &o).map_err(|m| err("ALIGN_FAILED", m))?.rows, "star")),
        _ => Err(err("BAD_ARGUMENT", "method is progressive or star.")),
    }
}

fn run_msa(_ctx: &Ctx, a: &Value) -> R {
    let ns = named_seqs(a, 2, 100, 20_000)?;
    let (rows, method) = aligned_rows(a, &ns)?;
    let cons = align::consensus(&rows).ok();
    Ok(json!({"method": method, "columns": rows.first().map_or(0, |r| r.chars().count()),
              "rows": ns.iter().zip(&rows).map(|((n, _), r)| json!({"name": n, "aligned": r})).collect::<Vec<_>>(),
              "consensus": cons.map(|c| serde_json::to_value(c).unwrap_or(Value::Null)), "warnings": []}))
}

fn run_tree(_ctx: &Ctx, a: &Value) -> R {
    let ns = named_seqs(a, 3, 100, 20_000)?;
    let rows = if bool_arg(a, "aligned") {
        let w = ns[0].1.chars().count();
        if ns.iter().any(|x| x.1.chars().count() != w) { return Err(err("BAD_ARGUMENT", "aligned=true needs every sequence to have the same length (gaps as -).")) }
        ns.iter().map(|x| x.1.clone()).collect()
    } else { aligned_rows(a, &ns)?.0 };
    let m = molecule(a)?;
    let d = phylo::distances(&rows, &phylo::DistOpts { jc: a.get("correct").and_then(Value::as_bool).unwrap_or(true), protein: m == align::Molecule::Protein }).map_err(|e| err("TREE_FAILED", e))?;
    let names: Vec<String> = ns.iter().map(|x| x.0.clone()).collect();
    let mut t = phylo::neighbour_joining(&d.matrix, &names).map_err(|e| err("TREE_FAILED", e))?;
    if bool_arg(a, "midpoint_root") { t = phylo::midpoint_root(&t) }
    Ok(json!({"method": "neighbour-joining", "newick": phylo::newick(&t, Some(5)), "distances": d.matrix.iter().map(|r| r.iter().map(|x| (x * 1e5).round() / 1e5 + 0.0).collect::<Vec<_>>()).collect::<Vec<_>>(), "names": names,
              "notes": d.notes, "note": "Distances are Jukes-Cantor (DNA) or Poisson (protein) corrected unless correct=false. A quick tree from a quick alignment: not a substitute for a phylogenetics package.", "warnings": []}))
}

fn run_protein(ctx: &Ctx, a: &Value) -> R {
    let text = if let Some(f) = s_arg(a, "file") { let l = load(ctx, &json!({"file": f, "record": a.get("record").cloned().unwrap_or(Value::Null), "molecule": "protein"}))?; l.doc.seq } else { need_str(a, "sequence")?.to_string() };
    if text.len() > 200_000 { return Err(err("TOO_LARGE", "The protein is longer than 200,000 letters.")) }
    let p = protein::properties(&text);
    if p.length == 0 { return Err(err("EMPTY", "There are no amino-acid letters.")) }
    let mut v = serde_json::to_value(&p).map_err(|e| err("INTERNAL", e.to_string()))?;
    if p.length <= 5000 { let h: Vec<Value> = protein::hydropathy(&p.seq, 9).iter().map(|x| x.map_or(Value::Null, |f| json!((f * 100.0).round() / 100.0))).collect(); v["hydropathyWindow9"] = json!(h) }
    v["note"] = json!("Mass in Da; extinction coefficients in 1/(M cm) at 280 nm (reduced = free Cys, oxidised = all Cys paired); instability > 40 suggests an unstable protein (Guruprasad). Predictions from sequence only.");
    v["warnings"] = json!([]);
    Ok(v)
}

fn run_protein_digest(_ctx: &Ctx, a: &Value) -> R {
    let id = need_str(a, "protease")?;
    let o = proteolysis::DigestOpts { missed: num_arg(a, "missed")?.map(|x| x.max(0.0) as u32), min_length: num_arg(a, "min_length")?.map(|x| x as usize), max_length: num_arg(a, "max_length")?.map(|x| x as usize),
        fixed: str_list(a, "fixed_modifications"), charges: None, ignore_proline: bool_arg(a, "ignore_proline") };
    let peps = proteolysis::digest(need_str(a, "sequence")?, id, &o).map_err(|m| err("DIGEST_FAILED", m))?;
    let limit = limit_arg(a, 200, 2000)?;
    let mut v = json!({"protease": id, "peptidesTotal": peps.len(), "peptides": serde_json::to_value(&peps).unwrap_or(Value::Null), "warnings": [],
                       "note": "from/to are 0-based positions; masses in Da, monoisotopic and average; mz by charge."});
    cap_field(&mut v, "peptides", limit);
    Ok(v)
}

// ── Sanger ──
fn trace_reads(ctx: &Ctx, a: &Value) -> Result<Vec<contig::ReadIn>, ToolErr> {
    let mut out = vec![];
    for f in str_list(a, "trace_files") {
        let (real, bytes) = ctx.sandbox.read_bytes(&f)?;
        let t = tracefiles::parse_any(&bytes).map_err(|m| err("TRACE_FAILED", format!("{f}: {m}")))?;
        let name = real.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or(f);
        out.push(contig::ReadIn { name: Some(name), bases: Some(t.bases.clone()), quality: t.quality.iter().map(|q| *q as f64).collect() });
    }
    if let Some(l) = a.get("reads").and_then(Value::as_array) {
        for (i, r) in l.iter().enumerate() {
            let bases = r.get("bases").and_then(Value::as_str).ok_or_else(|| err("BAD_ARGUMENT", "Each read needs bases."))?.to_string();
            let q: Vec<f64> = match r.get("quality").and_then(Value::as_array) { Some(q) => q.iter().filter_map(Value::as_f64).collect(), None => vec![30.0; bases.len()] };
            out.push(contig::ReadIn { name: Some(r.get("name").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("read{}", i + 1))), bases: Some(bases), quality: q });
        }
    }
    if out.is_empty() { return Err(err("BAD_ARGUMENT", "Give trace_files (.ab1, .scf or .ztr files inside the allowed folder) or reads [{name, bases, quality}].")) }
    if out.len() > 96 { return Err(err("BAD_ARGUMENT", "At most 96 reads.")) }
    Ok(out)
}

fn run_sanger_verify(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, &json!({"file": a.get("reference_file"), "sequence": a.get("reference_sequence"), "circular": a.get("circular").cloned().unwrap_or(json!(true)), "record": a.get("record")}))?;
    dna_only(&l)?;
    let reads = trace_reads(ctx, a)?;
    let n = l.doc.seq.len() as i64;
    let mut o = contig::VerifyOpts { circular: l.doc.circular, ..Default::default() };
    if let Some(x) = num_arg(a, "min_quality")? { o.min_q = x }
    if let Some(x) = num_arg(a, "min_depth")? { o.min_depth = x }
    if let Some(x) = num_arg(a, "min_identity")? { o.min_identity = x }
    if a.get("both_strands").is_some() { o.both_strands = bool_arg(a, "both_strands") }
    for r in a.get("required").and_then(Value::as_array).into_iter().flatten() {
        let (s, e) = (r.get("start").and_then(Value::as_i64), r.get("end").and_then(Value::as_i64));
        let (Some(s), Some(e)) = (s, e) else { return Err(err("BAD_ARGUMENT", "Each required region needs start and end (1-based, inclusive).")) };
        if !(s >= 1 && e >= s && e <= n) { return Err(err("BAD_ARGUMENT", format!("A required region must lie within 1..{n}."))) }
        o.required.push(contig::Required { from: s - 1, to: e, label: r.get("label").and_then(Value::as_str).map(String::from) });
    }
    let rep = contig::verify(&l.doc.seq, &reads, &o);
    let text = contig::report_text(&rep);
    let mut v = serde_json::to_value(&rep).map_err(|e| err("INTERNAL", e.to_string()))?;
    if let Some(m) = v.as_object_mut() { m.remove("depth"); m.remove("covered"); }
    let limit = limit_arg(a, 100, 1000)?;
    for k in ["differences", "regions", "uncovered", "uncoveredAll", "reads", "unplaced"] { cap_field(&mut v, k, limit) }
    v["text"] = json!(text);
    v["note"] = json!("Positions (pos, from, to) are 0-based on the reference; the per-base depth arrays are left out (use the regions).");
    v["warnings"] = json!(l.warnings.iter().map(|(c, m)| json!({"code": c, "message": m})).collect::<Vec<_>>());
    Ok(v)
}

fn run_sanger_assemble(ctx: &Ctx, a: &Value) -> R {
    let reads = trace_reads(ctx, a)?;
    let mut o = contig::AssembleOpts::default();
    if let Some(x) = num_arg(a, "min_overlap")? { o.min_overlap = x }
    if let Some(x) = num_arg(a, "min_identity")? { o.min_identity = x }
    let asm = contig::assemble(&reads, &o);
    let contigs: Vec<Value> = asm.contigs.iter().take(20).map(|c| json!({"length": c.consensus.len(), "consensus": if c.consensus.len() <= 100_000 { json!(c.consensus) } else { Value::Null }, "reads": c.reads,
        "flags": c.flags.iter().take(100).collect::<Vec<_>>(), "meanDepth": if c.depth.is_empty() { 0.0 } else { c.depth.iter().sum::<usize>() as f64 / c.depth.len() as f64 }})).collect();
    Ok(json!({"contigs": contigs, "contigsTotal": asm.contigs.len(), "unplaced": asm.unplaced, "warnings": [], "note": "Consensus from overlap-layout-consensus; flags mark low-quality or conflicting columns."}))
}

// ── structure ──
fn run_structure(ctx: &Ctx, a: &Value) -> R {
    let (real, bytes) = ctx.sandbox.read_bytes(need_str(a, "file")?)?;
    if structure::is_gzip(&bytes) { return Err(err("UNSUPPORTED", "Compressed structure files are not read here; give the .pdb or .cif file.")) }
    let text = formats::decode_utf8(&bytes);
    let s = structure::parse(&text).map_err(|m| err("PARSE_FAILED", m))?;
    let atoms = s.atoms();
    let chains: Vec<Value> = structure::seqmap::chain_sequences(atoms).iter().map(|c| json!({"chain": c.chain, "molecule": c.molecule, "residues": c.seq.len(), "sequence": if c.seq.len() <= 5000 { json!(c.seq) } else { Value::Null }})).collect();
    let hetero: std::collections::BTreeMap<String, usize> = structure::model::residues(atoms).iter().filter(|r| r.hetero && r.name != "HOH").fold(Default::default(), |mut m, r| { *m.entry(r.name.clone()).or_insert(0) += 1; m });
    let waters = structure::model::residues(atoms).iter().filter(|r| r.name == "HOH").count();
    let bf: Vec<f64> = atoms.iter().filter(|x| x.name == "CA").map(|x| x.bfac as f64).collect();
    Ok(json!({"file": real.file_name().map(|s| s.to_string_lossy().into_owned()), "id": s.id, "title": s.title, "method": s.method, "resolution": s.resolution, "source": s.source, "models": s.n_models(), "atoms": atoms.len(),
              "chains": chains, "ligands": hetero, "waters": waters, "helixRecords": s.helices.len(), "sheetStrands": s.sheets.len(), "entities": s.entities.iter().map(|e| json!({"id": e.id, "type": e.kind, "chains": e.chains, "length": e.seq.len()})).collect::<Vec<_>>(),
              "meanCaBFactor": if bf.is_empty() { Value::Null } else { json!((bf.iter().sum::<f64>() / bf.len() as f64 * 100.0).round() / 100.0) },
              "note": "A summary of the first model. For AlphaFold models the B-factor column is pLDDT.", "warnings": []}))
}

// ── lint, reverse complement, reference ──
fn run_lint(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let probs = docheck::lint(&l.doc);
    let items: Vec<Value> = probs.iter().map(|p| json!({"severity": format!("{:?}", p.severity).to_lowercase(), "code": p.code, "message": p.message, "at": p.at.map(|(f, t)| json!({"start": f + 1, "end": t})), "fix": p.fix.as_ref().map(|f| match f { docheck::Fix::Domesticate { enzymes } => json!({"tool": "domesticate_sequence", "enzymes": enzymes}) })})).collect();
    Ok(json!({"record": l.doc.name, "problems": items, "count": items.len(), "warnings": l.warnings.iter().map(|(c, m)| json!({"code": c, "message": m})).collect::<Vec<_>>()}))
}

fn run_rc(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let (from, to) = (num_arg(a, "start")?.map_or(1, |x| x as usize), num_arg(a, "end")?.map_or(l.doc.seq.len(), |x| x as usize));
    if !(from >= 1 && to >= from && to <= l.doc.seq.len()) { return Err(err("BAD_ARGUMENT", format!("start/end must satisfy 1 <= start <= end <= {}.", l.doc.seq.len()))) }
    let sub = &l.doc.seq[from - 1..to];
    if sub.len() > 200_000 { return Err(err("TOO_LARGE", "More than 200 kb requested.")) }
    Ok(json!({"start": from, "end": to, "length": sub.len(), "reverseComplement": dna::reverse_complement(sub), "warnings": []}))
}

fn run_reference(_ctx: &Ctx, a: &Value) -> R {
    let kind = need_str(a, "kind")?;
    let q = s_arg(a, "query").map(str::to_lowercase);
    let limit = limit_arg(a, 100, 1000)?;
    let keep = |s: &str| q.as_ref().is_none_or(|q| s.to_lowercase().contains(q));
    let items: Vec<Value> = match kind {
        "enzymes" => enzymes::catalog().iter().filter(|e| keep(&e.name)).map(|e| json!({"name": e.name, "site": e.site, "overhang": enzymes::overhang_kind(e), "typeIIS": enzymes::is_type_iis(e), "suppliers": e.suppliers})).collect(),
        "nucleases" => crispr::nucleases().iter().filter(|n| keep(n.id) || keep(n.name)).map(|n| json!({"id": n.id, "name": n.name, "pam": n.pam, "pamSide": if n.pam_five_prime {"5'"} else {"3'"}, "spacerLength": n.spacer_len, "source": n.source, "verified": n.verified})).collect(),
        "crispr_vectors" => crispr::vectors().iter().filter(|v| keep(v.id) || keep(v.name)).map(|v| json!({"id": v.id, "name": v.name, "enzyme": v.enzyme, "topOverhang": v.top, "bottomOverhang": v.bottom})).collect(),
        "codon_hosts" => codon::list().iter().filter(|h| keep(&h.id) || keep(&h.name)).map(|h| json!({"id": h.id, "name": h.name})).collect(),
        "synthesis_vendors" => synthscreen::vendors().iter().filter(|v| keep(&v.id) || keep(&v.name)).map(|v| json!({"id": v.id, "name": v.name, "lengthRange": v.length})).collect(),
        "proteases" => proteolysis::proteases().iter().filter(|p| keep(&p.id) || keep(&p.name)).map(|p| json!({"id": p.id, "name": p.name, "rule": p.rule})).collect(),
        "ladders" => gel::ladders().iter().filter(|l| keep(&l.id) || keep(&l.name)).map(|l| json!({"id": l.id, "name": l.name})).collect(),
        "save_formats" => formats::SAVE_FORMATS.iter().filter(|f| keep(f.id)).map(|f| json!({"id": f.id, "label": f.label, "extensions": f.exts})).collect(),
        "tm_presets" => thermo::presets().keys().filter(|k| keep(k)).map(|k| json!({"id": k})).collect(),
        _ => return Err(err("BAD_ARGUMENT", format!("Unknown kind {kind}."))),
    };
    let total = items.len();
    let (items, truncated) = cap(items, limit);
    Ok(json!({"kind": kind, "total": total, "returned": items.len(), "truncated": truncated, "items": items, "warnings": []}))
}

const REFERENCE_KINDS: [&str; 9] = ["enzymes", "nucleases", "crispr_vectors", "codon_hosts", "synthesis_vendors", "proteases", "ladders", "save_formats", "tm_presets"];

fn seqs_prop() -> Value { json!({"type": "array", "minItems": 2, "maxItems": 100, "items": {"anyOf": [{"type": "string"}, {"type": "object", "properties": {"name": {"type": "string"}, "sequence": {"type": "string"}}, "required": ["sequence"]}]}, "description": "Strings, or {name, sequence}."}) }
fn reads_props() -> Value { json!({"trace_files": {"type": "array", "items": {"type": "string"}, "maxItems": 96, "description": ".ab1, .scf or .ztr files inside the allowed folder."},
    "reads": {"type": "array", "maxItems": 96, "items": {"type": "object", "properties": {"name": {"type": "string"}, "bases": {"type": "string"}, "quality": {"type": "array", "items": {"type": "number"}}}, "required": ["bases"]}, "description": "Reads given inline (quality defaults to 30)."}}) }

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "multiple_alignment", title: "Multiple sequence alignment", description: "Aligns 2 to 100 sequences (DNA or protein): progressive (guide tree) or star; returns the gapped rows and a consensus.",
        schema: || schema_only(json!({"sequences": seqs_prop(), "molecule": {"type": "string", "enum": ["dna", "protein"]}, "method": {"type": "string", "enum": ["progressive", "star"]}}), &["sequences"]), writes: false, run: run_msa },
    ToolDef { name: "phylogenetic_tree", title: "Neighbour-joining tree", description: "Aligns the sequences (or uses them as aligned), computes corrected distances and a neighbour-joining tree in Newick, optionally midpoint-rooted.",
        schema: || schema_only(json!({"sequences": seqs_prop(), "aligned": {"type": "boolean", "description": "They are already aligned rows of equal length."}, "molecule": {"type": "string", "enum": ["dna", "protein"]}, "method": {"type": "string", "enum": ["progressive", "star"]}, "correct": {"type": "boolean"}, "midpoint_root": {"type": "boolean"}}), &["sequences"]), writes: false, run: run_tree },
    ToolDef { name: "protein_properties", title: "Protein properties", description: "Mass, pI, charge at pH 7, extinction coefficients, GRAVY, instability and aliphatic indices, composition and a hydropathy profile of a protein sequence.",
        schema: || schema_only(json!({"sequence": {"type": "string"}, "file": {"type": "string", "description": "A protein file instead."}, "record": {"type": "integer", "minimum": 1}}), &[]), writes: false, run: run_protein },
    ToolDef { name: "protein_digest", title: "Protease digest with masses", description: "Peptides of a protein from a protease (trypsin, Lys-C, Glu-C, CNBr ...) with missed cleavages, monoisotopic and average masses and m/z.",
        schema: || schema_only(json!({"sequence": {"type": "string"}, "protease": {"type": "string", "description": "An id from list_reference kind=proteases."}, "missed": {"type": "integer"}, "min_length": {"type": "integer"}, "max_length": {"type": "integer"}, "fixed_modifications": {"type": "array", "items": {"type": "string"}}, "ignore_proline": {"type": "boolean"}, "limit": {"type": "integer", "minimum": 1}}), &["sequence", "protease"]), writes: false, run: run_protein_digest },
    ToolDef { name: "sanger_verify", title: "Verify a construct with Sanger reads", description: "Aligns Sanger traces (or reads) to a reference (either strand, over the origin), trims by quality, and reports coverage, differences with evidence, uncovered regions and a verdict; required regions can be marked.",
        schema: || { let mut p = reads_props(); let m = p.as_object_mut().unwrap(); for (k, v) in json!({"reference_file": {"type": "string"}, "reference_sequence": {"type": "string"}, "circular": {"type": "boolean", "description": "For reference_sequence; default true."}, "record": {"type": "integer", "minimum": 1},
            "min_quality": {"type": "number"}, "min_depth": {"type": "number"}, "min_identity": {"type": "number"}, "both_strands": {"type": "boolean"}, "required": {"type": "array", "items": {"type": "object", "properties": {"start": {"type": "integer"}, "end": {"type": "integer"}, "label": {"type": "string"}}, "required": ["start", "end"]}}, "limit": {"type": "integer", "minimum": 1}}).as_object().unwrap() { m.insert(k.clone(), v.clone()); } schema_only(p, &[]) }, writes: false, run: run_sanger_verify },
    ToolDef { name: "sanger_assemble", title: "Assemble Sanger reads into contigs", description: "Overlap-layout-consensus assembly of Sanger traces (or inline reads) into contigs with a quality-weighted consensus and flagged columns.",
        schema: || { let mut p = reads_props(); let m = p.as_object_mut().unwrap(); for (k, v) in json!({"min_overlap": {"type": "number"}, "min_identity": {"type": "number"}}).as_object().unwrap() { m.insert(k.clone(), v.clone()); } schema_only(p, &[]) }, writes: false, run: run_sanger_assemble },
    ToolDef { name: "structure_summary", title: "Summarise a PDB / mmCIF structure", description: "Header, chains with their sequences, ligands, secondary-structure record counts and mean CA B-factor (pLDDT for AlphaFold) of a .pdb or .cif file.",
        schema: || schema_only(json!({"file": {"type": "string"}}), &["file"]), writes: false, run: run_structure },
    ToolDef { name: "lint_sequence", title: "Check a construct for problems", description: "Flags broken CDS features (internal stops, partial codons, no start), Golden Gate sites inside coding regions and similar problems, each with a severity and, where one exists, the tool that fixes it.",
        schema: || schema(json!({}), &[]), writes: false, run: run_lint },
    ToolDef { name: "reverse_complement", title: "Reverse complement", description: "The reverse complement of a region (default all) of a sequence.",
        schema: || schema(json!({"start": {"type": "integer", "minimum": 1}, "end": {"type": "integer", "minimum": 1}}), &[]), writes: false, run: run_rc },
    ToolDef { name: "list_reference", title: "List built-in reference data", description: "Names and ids the other tools accept: enzymes, CRISPR nucleases and vectors, codon-usage hosts, synthesis vendors, proteases, gel ladders, save formats, Tm presets. Optional text filter.",
        schema: || schema_only(json!({"kind": {"type": "string", "enum": REFERENCE_KINDS}, "query": {"type": "string"}, "limit": {"type": "integer", "minimum": 1}}), &["kind"]), writes: false, run: run_reference },
];
