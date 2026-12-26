//! Cloning-design tools: restriction cloning, Golden Gate assembly, overlap-assembly primers, Golden Gate / restriction inserts and
//! ligation amounts. The pieces are `docs`: a list of sequences (each `file` [+ `record`] or inline `sequence` [+ `circular`, `name`]);
//! the design refers to them by their 1-based number in that list.
use super::registry::{Ctx, ToolDef};
use super::sandbox::{err, ToolErr};
use super::tools::*;
use clonebio_core::assembly::Doc as ADoc;
use clonebio_core::cloning;
use serde_json::{json, Value};

pub(super) fn load_docs(ctx: &Ctx, a: &Value, max: usize) -> Result<Vec<ADoc>, ToolErr> {
    let list = a.get("docs").and_then(Value::as_array).ok_or_else(|| err("BAD_ARGUMENT", "docs is required: a list of {file|sequence, record, circular, name}."))?;
    if list.is_empty() || list.len() > max { return Err(err("BAD_ARGUMENT", format!("docs must hold 1 to {max} sequences."))) }
    let mut out = vec![];
    for (i, d) in list.iter().enumerate() {
        let l = load(ctx, d)?;
        dna_only(&l).map_err(|_| err("NOT_DNA", format!("docs[{}] is a protein.", i + 1)))?;
        let v = serde_json::to_value(&l.doc).map_err(|e| err("INTERNAL", e.to_string()))?;
        out.push(serde_json::from_value::<ADoc>(v).map_err(|e| err("INTERNAL", format!("docs[{}]: {e}", i + 1)))?);
    }
    Ok(out)
}

/// A 1-based document number as the core's 0-based index.
fn doc_ix(v: &Value, n: usize, what: &str) -> Result<usize, ToolErr> {
    let i = v.as_u64().ok_or_else(|| err("BAD_ARGUMENT", format!("{what}.doc is required: the 1-based number of a sequence in docs.")))? as usize;
    if i < 1 || i > n { return Err(err("BAD_ARGUMENT", format!("{what}.doc must be from 1 to {n}."))) }
    Ok(i - 1)
}

/// A product as an agent needs it: name, length, topology, features and the sequence (when not huge). 1-based inclusive spans.
pub(super) fn product_json(d: &ADoc) -> Value {
    let n = d.seq.len() as i64;
    let feats: Vec<Value> = d.features.iter().take(200).map(|f| {
        let qual = |k: &str| f.qualifiers.get(k).and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(Value::as_str).map(String::from);
        let name = f.extra.get("name").and_then(Value::as_str).map(String::from).or_else(|| qual("label")).or_else(|| qual("gene")).unwrap_or_default();
        let ty = f.extra.get("type").and_then(Value::as_str).unwrap_or("misc_feature");
        let (s, e) = f.locations.first().map_or((0, 0), |p| (p.from + 1, if p.to == 0 { n } else { p.to }));
        json!({"type": ty, "name": name, "start": s, "end": e, "strand": f.locations.first().and_then(|p| p.strand).unwrap_or(0)})
    }).collect();
    let mut v = json!({"name": d.name, "length": n, "topology": if d.circular {"circular"} else {"linear"}, "features": feats, "featuresTotal": d.features.len()});
    if d.seq.len() <= 100_000 { v["sequence"] = json!(d.seq) } else { v["sequenceOmitted"] = json!("longer than 100 kb; write it with write_sequence_file") }
    v
}

fn frag_summary(f: &cloning::GgPart) -> Value {
    json!({"name": f.name, "candidates": f.candidates, "pick": f.pick, "problem": f.problem, "enzyme": f.enzyme, "sites": f.sites, "fragmentLengths": f.fragments.iter().map(|x| x.top.len()).collect::<Vec<_>>()})
}

fn side(v: &Value, n: usize, what: &str) -> Result<cloning::Side, ToolErr> {
    Ok(cloning::Side {
        doc: doc_ix(v.get("doc").unwrap_or(&Value::Null), n, what)?,
        enzymes: str_list(v, "enzymes"),
        pick: match v.get("pick").and_then(Value::as_u64) { Some(p) if p >= 1 => Some(p as usize - 1), Some(_) => return Err(err("BAD_ARGUMENT", format!("{what}.pick is 1-based."))), None => None },
        name: v.get("name").and_then(Value::as_str).map(String::from),
    })
}

fn run_restriction_clone(ctx: &Ctx, a: &Value) -> R {
    let docs = load_docs(ctx, a, 12)?;
    let vector = side(a.get("vector").ok_or_else(|| err("BAD_ARGUMENT", "vector is required: {doc, enzymes}."))?, docs.len(), "vector")?;
    let mut spec = cloning::CloneSpec { vector, insert: None, inserts: None };
    match (a.get("insert"), a.get("inserts").and_then(Value::as_array)) {
        (Some(i), None) => spec.insert = Some(side(i, docs.len(), "insert")?),
        (None, Some(l)) if !l.is_empty() && l.len() <= 6 => spec.inserts = Some(l.iter().map(|i| side(i, docs.len(), "inserts[]")).collect::<Result<_, _>>()?),
        _ => return Err(err("BAD_ARGUMENT", "Give insert ({doc, enzymes}) or inserts (1 to 6 of them, joined in order).")),
    }
    let r = cloning::restriction_clone(&docs, &spec).map_err(|m| err("CLONE_FAILED", m))?;
    let len = |f: &[clonebio_core::assembly::Fragment]| f.iter().map(|x| x.top.len()).collect::<Vec<_>>();
    Ok(json!({
        "products": r.products.iter().take(20).map(|p| { let mut v = product_json(&p.doc); v["orientation"] = json!(p.orientation); v["orientationText"] = json!(p.orientation_text); v["notes"] = json!(p.notes); v }).collect::<Vec<_>>(),
        "productsTotal": r.products.len(), "truncated": r.products.len() > 20,
        "vectorFragmentLengths": len(&r.vector_fragments), "insertFragmentLengths": len(&r.insert_fragments), "vectorPick": r.vector_pick.map(|x| x + 1), "insertPick": r.insert_pick.map(|x| x + 1),
        "junctions": r.junctions, "selfLigation": r.self_ligation, "directional": r.directional, "unknownEnzymes": r.unknown, "notes": r.notes, "warnings": [],
    }))
}

fn run_golden_gate(ctx: &Ctx, a: &Value) -> R {
    let docs = load_docs(ctx, a, 25)?;
    let enzyme = need_str(a, "enzyme")?.to_string();
    let plist = a.get("parts").and_then(Value::as_array).ok_or_else(|| err("BAD_ARGUMENT", "parts is required: the destination vector first, then each part: {doc, name, pick, enzyme}."))?;
    if plist.len() < 2 || plist.len() > 25 { return Err(err("BAD_ARGUMENT", "Give the destination vector and 1 to 24 parts.")) }
    let mut parts = vec![];
    for p in plist {
        parts.push(cloning::GgPartSpec { doc: doc_ix(p.get("doc").unwrap_or(&Value::Null), docs.len(), "parts[]")?, name: p.get("name").and_then(Value::as_str).map(String::from),
            pick: p.get("pick").and_then(Value::as_u64).filter(|x| *x >= 1).map(|x| x as usize - 1), enzyme: p.get("enzyme").and_then(Value::as_str).map(String::from) });
    }
    let r = cloning::golden_gate(&docs, &cloning::GgSpec { enzyme, parts }).map_err(|m| err("ASSEMBLY_FAILED", m))?;
    Ok(json!({
        "parts": r.parts.iter().map(frag_summary).collect::<Vec<_>>(),
        "products": r.products.iter().take(10).map(|p| product_json(&p.doc)).collect::<Vec<_>>(), "productsTotal": r.products.len(),
        "ends": r.ends, "fidelity": r.fidelity, "notes": r.notes, "errors": r.errors, "warnings": [],
        "note": "Ends list each part's overhangs; fidelity is the predicted ligation fidelity of the overhang set. A fragment's `pick` numbers are 0-based here.",
    }))
}

fn run_overlap_primers(ctx: &Ctx, a: &Value) -> R {
    let docs = load_docs(ctx, a, 12)?;
    let pl = a.get("pieces").and_then(Value::as_array).ok_or_else(|| err("BAD_ARGUMENT", "pieces is required: [{doc, start, end, mode: pcr|fixed, flip, name}] in ring order."))?;
    if pl.len() < 2 || pl.len() > 12 { return Err(err("BAD_ARGUMENT", "Give 2 to 12 pieces.")) }
    let mut pieces = vec![];
    for p in pl {
        let d = doc_ix(p.get("doc").unwrap_or(&Value::Null), docs.len(), "pieces[]")?;
        let n = docs[d].seq.len() as i64;
        let (s, e) = (p.get("start").and_then(Value::as_i64).unwrap_or(1), p.get("end").and_then(Value::as_i64).unwrap_or(n));
        if !(s >= 1 && e >= s && e <= n) { return Err(err("BAD_ARGUMENT", format!("A piece must satisfy 1 <= start <= end <= {n} (the length of its doc)."))) }
        let mode = p.get("mode").and_then(Value::as_str).unwrap_or("pcr");
        if mode != "pcr" && mode != "fixed" { return Err(err("BAD_ARGUMENT", "mode is pcr or fixed.")) }
        pieces.push(cloning::OverlapPiece { doc: d, from: s - 1, to: e, flip: p.get("flip").and_then(Value::as_bool).unwrap_or(false), mode: mode.to_string(), name: p.get("name").and_then(Value::as_str).map(String::from) });
    }
    let o: cloning::PrimerOpts = serde_json::from_value(a.get("options").cloned().unwrap_or_else(|| json!({}))).map_err(|e| err("BAD_ARGUMENT", format!("options: {e}")))?;
    let r = cloning::design_overlap_primers(&docs, &pieces, &o);
    let mut v = serde_json::to_value(&r).map_err(|e| err("INTERNAL", e.to_string()))?;
    v["warnings"] = json!([]);
    v["note"] = json!("Pieces are joined in the order given and the last joins the first (a ring). options: overlap (total shared bases, 30), targetTm (60), minLen, maxLen.");
    Ok(v)
}

fn run_insert(_ctx: &Ctx, a: &Value) -> R {
    let cds = need_str(a, "cds")?.to_string();
    if cds.len() > 100_000 { return Err(err("TOO_LARGE", "The CDS is longer than 100 kb.")) }
    let clamp = s_arg(a, "clamp").map(String::from);
    let r = match s_arg(a, "method").unwrap_or("golden_gate") {
        "golden_gate" => cloning::golden_gate_part(&cloning::PartSpec { enzyme: need_str(a, "enzyme")?.to_string(), cds, left: s_arg(a, "left_overhang").map(String::from), right: s_arg(a, "right_overhang").map(String::from), clamp }),
        "restriction" => cloning::restriction_insert(&cloning::InsertSpec { enzymes: str_list(a, "enzymes"), cds, clamp }),
        _ => return Err(err("BAD_ARGUMENT", "method is golden_gate or restriction.")),
    }.map_err(|m| err("DESIGN_FAILED", m))?;
    Ok(json!({"dna": r.dna, "length": r.dna.len(), "notes": r.warnings, "warnings": []}))
}

fn run_ligation(_ctx: &Ctx, a: &Value) -> R {
    let g = |k: &str| num_arg(a, k).and_then(|x| x.ok_or_else(|| err("BAD_ARGUMENT", format!("{k} is required (a number above 0)."))));
    let r = cloning::ligation(g("vector_bp")?, g("vector_ng")?, g("insert_bp")?, num_arg(a, "ratio")?.unwrap_or(3.0)).ok_or_else(|| err("BAD_ARGUMENT", "All four numbers must be finite and above 0."))?;
    let mut v = serde_json::to_value(r).map_err(|e| err("INTERNAL", e.to_string()))?;
    v["note"] = json!("Uses 650 g/mol per base pair of double-stranded DNA. Enzyme, buffer, volume and time come from your kit sheet.");
    v["warnings"] = json!([]);
    Ok(v)
}

fn docs_prop() -> Value {
    json!({"type": "array", "minItems": 1, "maxItems": 25, "description": "The sequences to work from; the design refers to them by 1-based number.", "items": {"type": "object", "properties": {
        "file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string"}, "circular": {"type": "boolean"}, "name": {"type": "string"}}}})
}
fn side_prop(what: &str) -> Value {
    json!({"type": "object", "description": what, "properties": {"doc": {"type": "integer", "minimum": 1}, "enzymes": {"type": "array", "items": {"type": "string"}}, "pick": {"type": "integer", "minimum": 1, "description": "Which fragment to use (1-based, from the fragment list)."}, "name": {"type": "string"}}, "required": ["doc", "enzymes"]})
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "design_restriction_clone", title: "Restriction cloning", description: "Cuts a vector and one insert (or several, in order) with enzymes and ligates in silico: the products with features, orientation, junction compatibility and self-ligation risk. Compatible overhangs only; says when a joint will not work.",
        schema: || schema_only(json!({"docs": docs_prop(), "vector": side_prop("The vector: its doc number and enzymes."), "insert": side_prop("One insert."), "inserts": {"type": "array", "maxItems": 6, "items": side_prop("An insert."), "description": "Several inserts, joined in order (instead of insert)."}}), &["docs", "vector"]), writes: false, run: run_restriction_clone },
    ToolDef { name: "design_golden_gate_assembly", title: "Golden Gate assembly", description: "Type IIS assembly of parts into a destination vector: finds each part's released fragment, matches overhangs, orders the parts, and scores the overhang set's predicted ligation fidelity. Errors name the part and the problem.",
        schema: || schema_only(json!({"docs": docs_prop(), "enzyme": {"type": "string", "description": "BsaI, BsmBI, BbsI, Esp3I, SapI, PaqCI ..."}, "parts": {"type": "array", "minItems": 2, "maxItems": 25, "description": "The destination vector first, then the parts.", "items": {"type": "object", "properties": {"doc": {"type": "integer", "minimum": 1}, "name": {"type": "string"}, "pick": {"type": "integer", "minimum": 1}, "enzyme": {"type": "string"}}, "required": ["doc"]}}}), &["docs", "enzyme", "parts"]), writes: false, run: run_golden_gate },
    ToolDef { name: "design_overlap_primers", title: "Gibson / HiFi / In-Fusion overlap primers", description: "Primers with overlapping tails to join regions of the given sequences in a ring (Gibson, HiFi, In-Fusion, SLIC), with Tm of each primer and each overlap.",
        schema: || schema_only(json!({"docs": docs_prop(), "pieces": {"type": "array", "minItems": 2, "maxItems": 12, "items": {"type": "object", "properties": {"doc": {"type": "integer", "minimum": 1}, "start": {"type": "integer", "minimum": 1}, "end": {"type": "integer", "minimum": 1}, "flip": {"type": "boolean"}, "mode": {"type": "string", "enum": ["pcr", "fixed"]}, "name": {"type": "string"}}, "required": ["doc"]}},
            "options": {"type": "object", "description": "overlap, targetTm, minLen, maxLen."}}), &["docs", "pieces"]), writes: false, run: run_overlap_primers },
    ToolDef { name: "design_insert", title: "Wrap a CDS for cloning", description: "Adds the clamp and enzyme sites (restriction) or Type IIS sites with chosen overhangs (golden_gate) around a coding sequence, and checks the site counts of the result.",
        schema: || schema_only(json!({"method": {"type": "string", "enum": ["golden_gate", "restriction"]}, "cds": {"type": "string"}, "enzyme": {"type": "string", "description": "golden_gate: the Type IIS enzyme."}, "left_overhang": {"type": "string"}, "right_overhang": {"type": "string"}, "enzymes": {"type": "array", "items": {"type": "string"}, "description": "restriction: the 5' then 3' enzyme."}, "clamp": {"type": "string"}}), &["cds"]), writes: false, run: run_insert },
    ToolDef { name: "ligation_amounts", title: "Ligation amounts", description: "Mass of insert for an insert:vector molar ratio, from the sizes and the vector mass (650 g/mol per bp).",
        schema: || schema_only(json!({"vector_bp": {"type": "number"}, "vector_ng": {"type": "number"}, "insert_bp": {"type": "number"}, "ratio": {"type": "number", "description": "Default 3."}}), &["vector_bp", "vector_ng", "insert_bp"]), writes: false, run: run_ligation },
];
