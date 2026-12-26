//! Whole-record operations: `construct_diff` (compare two records), `construct_edit_sequence` (insert, delete or replace bases with
//! the features and primers carried along: the same function the app's Edit dialog uses) and `design_ta_blunt_clone` (TA or blunt
//! insertion of a PCR product into a vector). The edit tool shows its result without a file and writes only to a NEW file.
use super::cloning::{load_docs, product_json};
use super::ext::*;
use super::registry::{Ctx, ToolDef};
use super::sandbox::{err, ToolErr};
use super::tools::*;
use clonebio_core::{cloning, docdiff, edit, formats};
use serde_json::{json, Value};

fn side_props() -> Value {
    json!({"type": "object", "properties": {"file": {"type": "string", "description": "A sequence file inside the allowed folder."}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string"}, "circular": {"type": "boolean"}, "name": {"type": "string"}}, "additionalProperties": false})
}

// ── construct_diff ──
fn diff_schema() -> Value {
    schema_only(json!({"a": side_props(), "b": side_props(),
        "include_unchanged": {"type": "boolean", "description": "List features that did not change too (default false: counted only)."},
        "max_text": {"type": "integer", "minimum": 1, "maximum": 500, "description": "Bases shown in each sequence edit (default 60); the real sizes are in delLength/insLength."},
        "limit": {"type": "integer", "minimum": 1, "maximum": 500, "description": "Most feature differences listed (default 100)."}}), &["a", "b"])
}
fn run_diff(ctx: &Ctx, a: &Value) -> R {
    strict(a, &diff_schema())?;
    let get = |k: &str| -> Result<edit::Document, ToolErr> {
        let o = a.get(k).filter(|v| v.is_object()).ok_or_else(|| err("BAD_ARGUMENT", format!("{k} is required: {{file|sequence, record, circular}}.")))?;
        let l = load(ctx, o)?;
        as_document(&l)
    };
    let (da, db) = (get("a")?, get("b")?);
    let r = docdiff::diff(&da, &db, num_arg(a, "max_text")?.map(|x| x as usize));
    let mut v = to_json!(&r)?;
    let limit = limit_arg(a, 100, 500)?;
    if !bool_arg(a, "include_unchanged") { if let Some(f) = v.get_mut("features").and_then(Value::as_array_mut) { f.retain(|x| x["kind"] != "unchanged") } }
    cap_field(&mut v, "features", limit);
    cap_field(&mut v, "primers", limit);
    // positions in the sequence edits are 0-based offsets in the core: add the 1-based position beside them
    if let Some(es) = v.pointer_mut("/sequence/edits").and_then(Value::as_array_mut) { for e in es { if let Some(at) = e["at"].as_u64() { e["position"] = json!(at + 1) } } }
    v["note"] = json!("Sequence edits are from a to b; `at` is the 0-based offset in a (`position` is the same 1-based), del/ins the bases removed/added. Features are matched by name, type and position, following the bases the edits move. The comparison is of the sequences as written: a circle rotated to a different origin shows as a large edit (coarse). Amino-acid effects of changes are not computed; use list_features/translate on both records.");
    v["warnings"] = json!([]);
    Ok(v)
}

// ── construct_edit_sequence ──
fn edit_schema() -> Value {
    schema_only(json!({"file": {"type": "string", "description": "A sequence file inside the allowed folder (the file itself is never changed)."}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string"}, "circular": {"type": "boolean"}, "name": {"type": "string"},
        "operation": {"type": "string", "enum": ["insert", "delete", "replace"]},
        "position": {"type": "integer", "minimum": 0, "description": "insert: the new bases go AFTER this 1-based base (0 = before the first base)."},
        "start": {"type": "integer", "minimum": 1, "description": "delete/replace: the first base, 1-based."}, "end": {"type": "integer", "minimum": 1, "description": "delete/replace: the last base, 1-based, inclusive."},
        "new_sequence": {"type": "string", "description": "insert/replace: the bases to put in (IUPAC letters; RNA U read as T; spaces and digits ignored). Anything else is refused."},
        "output_path": {"type": "string", "description": "A NEW file inside the allowed folder for the edited record. Without it nothing is written and the result is only previewed."},
        "format": {"type": "string", "enum": all_format_ids(), "description": "A format id; default from the output file's extension."},
        "show_sequence": {"type": "boolean", "description": "Include the edited sequence in the answer (up to 100 kb; default true)."}}), &["operation"])
}
fn run_edit(ctx: &Ctx, a: &Value) -> R {
    strict(a, &edit_schema())?;
    let l = load(ctx, a)?;
    let doc = as_document(&l)?;
    let n = doc.seq.encode_utf16().count() as i64;
    let int = |k: &str| -> Result<Option<i64>, ToolErr> { Ok(num_arg(a, k)?.map(|x| x as i64)) };
    let text = |req: bool| -> Result<String, ToolErr> {
        let raw = s_arg(a, "new_sequence").unwrap_or("");
        if req && raw.is_empty() { return Err(err("BAD_ARGUMENT", "new_sequence is required for this operation.")) }
        let c = edit::check_insert(&doc, raw);
        if !c.rejected.is_empty() { return Err(err("BAD_SEQUENCE", format!("new_sequence has letters this record cannot hold: {}.", c.rejected.join(" ")))) }
        Ok(c.text)
    };
    let range = || -> Result<(i64, i64), ToolErr> {
        let (s, e) = (int("start")?, int("end")?);
        match (s, e) { (Some(s), Some(e)) if s >= 1 && e >= s && e <= n => Ok((s - 1, e)), (Some(_), Some(_)) => Err(err("BAD_ARGUMENT", format!("start and end must satisfy 1 <= start <= end <= {n}. Ranges across the origin are not supported."))), _ => Err(err("BAD_ARGUMENT", "start and end are required for delete and replace.")) }
    };
    let (what, edited) = match need_str(a, "operation")? {
        "insert" => { let p = int("position")?.ok_or_else(|| err("BAD_ARGUMENT", "position is required for insert."))?; if !(0..=n).contains(&p) { return Err(err("BAD_ARGUMENT", format!("position must be from 0 to {n}."))) } let t = text(true)?; ("insert", edit::insert(&doc, p, &t)) }
        "delete" => { let (f, t) = range()?; ("delete", edit::remove(&doc, f, t)) }
        "replace" => { let (f, t) = range()?; let x = text(true)?; ("replace", edit::replace_range(&doc, f, t, &x)) }
        _ => return Err(err("BAD_ARGUMENT", "operation is insert, delete or replace.")),
    };
    let edited = edited.map_err(|m| err("EDIT_FAILED", m))?;
    let out_doc: formats::Doc = serde_json::from_value(to_json!(&edited)?).map_err(|e| err("INTERNAL", e.to_string()))?;
    let d = docdiff::diff(&doc, &edited, Some(60));
    let mut v = json!({"operation": what, "before": {"length": n, "features": doc.features.len()}, "after": doc_summary(&out_doc), "changes": d.lines, "featureCounts": to_json!(&d.counts)?, "written": Value::Null, "warnings": l.warnings.iter().map(|(c, m)| json!({"code": c, "message": m})).collect::<Vec<_>>(),
        "note": "Features and primers move with the bases; a feature the edit cuts into is trimmed or dropped (see changes). Translations of touched features are removed. Nothing was written unless `written` is set."});
    if a.get("show_sequence").and_then(Value::as_bool) == Some(false) { if let Some(m) = v["after"].as_object_mut() { m.remove("sequence"); } }
    if let Some(out) = s_arg(a, "output_path") {
        let (p, id, bytes, w) = write_doc(ctx, &out_doc, out, s_arg(a, "format"))?;
        v["written"] = json!({"path": p.to_string_lossy(), "format": id, "bytes": bytes});
        if let Some(m) = v["warnings"].as_array_mut() { m.extend(w) }
    }
    Ok(v)
}

// ── design_ta_blunt_clone ──
fn ta_schema() -> Value {
    schema_only(json!({"vector": {"type": "object", "description": "The circular vector (file or inline sequence with circular true).", "properties": {"file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string"}, "circular": {"type": "boolean"}, "name": {"type": "string"}}, "additionalProperties": false},
        "insert": {"type": "object", "description": "The insert (a PCR product).", "properties": {"file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string"}, "name": {"type": "string"}}, "additionalProperties": false},
        "site": {"type": "object", "description": "Where the vector is opened: bases start..end (1-based, inclusive) are removed, or `after` (a base number; 0 = before the first) opens it without removing any.",
            "properties": {"start": {"type": "integer", "minimum": 1}, "end": {"type": "integer", "minimum": 1}, "after": {"type": "integer", "minimum": 0}}, "additionalProperties": false},
        "mode": {"type": "string", "enum": ["ta", "blunt"], "description": "ta (default): single 3' T on the vector ends and 3' A on the insert (Taq product). blunt: no overhangs."}}), &["vector", "insert", "site"])
}
fn run_ta(ctx: &Ctx, a: &Value) -> R {
    strict(a, &ta_schema())?;
    let mode = s_arg(a, "mode").unwrap_or("ta");
    if mode != "ta" && mode != "blunt" { return Err(err("BAD_ARGUMENT", "mode is ta or blunt.")) }
    let (v, i) = (a.get("vector").cloned().unwrap_or(Value::Null), a.get("insert").cloned().unwrap_or(Value::Null));
    if !v.is_object() || !i.is_object() { return Err(err("BAD_ARGUMENT", "vector and insert are required objects.")) }
    let docs = load_docs(ctx, &json!({"docs": [v, i]}), 2)?;
    if docs.len() != 2 { return Err(err("BAD_ARGUMENT", "vector and insert are required.")) }
    if !docs[0].circular { return Err(err("BAD_ARGUMENT", "The vector must be circular (set circular true for an inline sequence).")) }
    let n = docs[0].seq.len() as i64;
    let site = a.get("site").filter(|s| s.is_object()).ok_or_else(|| err("BAD_ARGUMENT", "site is required: {start, end} or {after}."))?;
    let g = |k: &str| site.get(k).and_then(Value::as_i64);
    let (from, to) = match (g("start"), g("end"), g("after")) {
        (Some(s), Some(e), None) if s >= 1 && e >= s && e <= n => (s - 1, e),
        (None, None, Some(p)) if (0..=n).contains(&p) => (p, p),
        _ => return Err(err("BAD_ARGUMENT", format!("site is {{start, end}} with 1 <= start <= end <= {n}, or {{after}} from 0 to {n}."))),
    };
    let spec = cloning::EndSpec { vector: cloning::OpenVector { doc: 0, from, to }, insert: cloning::Whole { doc: 1 }, mode: Some(mode.to_string()) };
    let r = cloning::end_clone(&docs, &spec);
    let products: Vec<Value> = r.products.iter().take(4).map(|p| { let mut j = product_json(&p.doc); j["orientation"] = json!(p.orientation); j }).collect();
    Ok(json!({"mode": mode, "products": products, "productsTotal": r.products.len(), "truncated": r.products.len() > 4, "notes": r.notes, "warnings": [],
        "scope": "A design of TA or blunt insertion (ligation of a single-A/T-ended or blunt PCR product into an opened vector). Vendor TOPO kits (topoisomerase-charged vectors, Directional TOPO CACC, Zero Blunt) are not modelled: CloneBio holds no vendor vector data. Save a product with write_sequence_file."}))
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "construct_diff", title: "Compare two records", description: "What changed between record a and record b: the sequence edits (position, bases removed and added), features added, removed, moved or changed (following the bases the edits move), primer changes, name/topology/molecule changes, and plain-language summary lines. Both can be files or inline sequences. Lists are capped with `truncated`.",
        schema: diff_schema, writes: false, run: run_diff },
    ToolDef { name: "construct_edit_sequence", title: "Insert, delete or replace bases (features follow)", description: "Edits a record by position with the features and primers carried along, using the same edit function as the app's Edit dialog. Without output_path it only shows the result and what changed; with output_path it saves the edited record to a NEW file inside the allowed folder (never replaces one), which needs the server started with --allow-write. Ranges across the origin are not supported.",
        schema: edit_schema, writes: true, run: run_edit },
    ToolDef { name: "design_ta_blunt_clone", title: "TA or blunt cloning into a vector", description: "Opens a circular vector at a place (or removes a stretch) and inserts a PCR product with TA overhangs (single 3' T/A) or blunt ends: both orientations as records with features, plus notes. Vendor TOPO kits are not modelled (no vendor vector data).",
        schema: ta_schema, writes: false, run: run_ta },
];
