//! Helpers shared by the tool modules added after the first server (CRISPR extras, assays, RNA folding, Gateway, SnapGene history,
//! search/diff/edit). Nothing here reaches outside the sandbox.
use super::registry::Ctx;
use super::sandbox::{err, ToolErr};
use super::tools::*;
use clonebio_core::formats;
use serde_json::{json, Value};

/// Refuses an argument the schema does not declare (the schemas say additionalProperties:false; this makes the server say so too).
pub(super) fn strict(a: &Value, schema: &Value) -> Result<(), ToolErr> {
    let props = schema.get("properties").and_then(Value::as_object);
    if let (Some(obj), Some(props)) = (a.as_object(), props) {
        if let Some(k) = obj.keys().find(|k| !props.contains_key(k.as_str())) {
            return Err(err("BAD_ARGUMENT", format!("Unknown argument \"{k}\". Allowed: {}.", props.keys().cloned().collect::<Vec<_>>().join(", "))));
        }
    }
    Ok(())
}


/// The text of a nucleotide sequence from `file`/`record` or inline `sequence` (upper case, as the loaders clean it).
pub(super) fn dna_text(ctx: &Ctx, a: &Value, max_len: usize, what: &str) -> Result<(String, String), ToolErr> {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    if l.doc.seq.len() > max_len { return Err(err("TOO_LARGE", format!("{what} is {} bases; this tool takes at most {max_len}. Give a region (a smaller sequence).", l.doc.seq.len()))) }
    Ok((l.doc.seq.clone(), l.doc.name.clone()))
}

/// A list of named sequences ({name, seq} or {name, file, record}) as (name, text); at most `max_n`, each at most `max_len`.
pub(super) fn named_seqs(ctx: &Ctx, a: &Value, key: &str, max_n: usize, max_len: usize) -> Result<Vec<(String, String)>, ToolErr> {
    let Some(v) = a.get(key) else { return Ok(vec![]) };
    let list = v.as_array().ok_or_else(|| err("BAD_ARGUMENT", format!("{key} must be a list of {{name, seq}} or {{name, file}}.")))?;
    if list.len() > max_n { return Err(err("BAD_ARGUMENT", format!("{key} holds at most {max_n} sequences."))) }
    let mut out = vec![];
    for (i, x) in list.iter().enumerate() {
        let name = x.get("name").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("{key}[{}]", i + 1));
        let text = if let Some(s) = x.get("seq").and_then(Value::as_str) { s.to_string() } else {
            let ld = load(ctx, x)?;
            dna_only(&ld)?;
            ld.doc.seq
        };
        if text.len() > max_len { return Err(err("TOO_LARGE", format!("{key}[{}] is {} bases; at most {max_len}.", i + 1, text.len()))) }
        out.push((name, text));
    }
    Ok(out)
}
pub(super) fn named_seq_schema(what: &str) -> Value {
    json!({"type": "array", "maxItems": 20, "description": what, "items": {"type": "object", "properties": {"name": {"type": "string"}, "seq": {"type": "string", "description": "The letters (or give file)."}, "file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}}, "additionalProperties": false}})
}

/// A record as an agent needs it: name, length, topology, features (capped) and the sequence when not huge. 1-based inclusive spans.
pub(super) fn doc_summary(d: &formats::Doc) -> Value {
    let n = d.seq.len() as i64;
    let feats: Vec<Value> = d.features.iter().take(200).map(|f| {
        let (s, e) = f.locations.first().map_or((0, 0), |p| (p.from + 1, if p.to == 0 { n } else { p.to }));
        json!({"type": f.r#type, "name": f.name, "start": s, "end": e, "strand": f.strand})
    }).collect();
    let mut v = json!({"name": d.name, "molecule": d.molecule, "length": n, "topology": if d.circular {"circular"} else {"linear"}, "features": feats, "featuresTotal": d.features.len(), "featuresTruncated": d.features.len() > 200});
    if d.seq.len() <= 100_000 { v["sequence"] = json!(d.seq) } else { v["sequenceOmitted"] = json!("longer than 100 kb") }
    v
}


/// `a_b_c` as `aBC` (the core's request structs use camelCase).
pub(super) fn camel(s: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in s.chars() { if c == '_' { up = true } else if up { out.push(c.to_ascii_uppercase()); up = false } else { out.push(c) } }
    out
}

/// Adds `start` (1-based) and `end` (inclusive) beside every `from`/`to` pair of a result (the core's spans are 0-based and half-open).
pub(super) fn add_one_based(v: &mut Value) {
    match v {
        Value::Object(m) => {
            if let (Some(f), Some(t)) = (m.get("from").and_then(Value::as_u64), m.get("to").and_then(Value::as_u64)) {
                if !m.contains_key("start") { m.insert("start".into(), json!(f + 1)); m.insert("end".into(), json!(t)); }
            }
            for x in m.values_mut() { add_one_based(x) }
        }
        Value::Array(a) => for x in a { add_one_based(x) },
        _ => {}
    }
}

/// A 1-based inclusive `{start, end}` argument as the core's 0-based half-open `{from, to}`.
pub(super) fn span_arg(a: &Value, k: &str) -> Result<Option<Value>, ToolErr> {
    let Some(s) = a.get(k).filter(|v| !v.is_null()) else { return Ok(None) };
    let (st, en) = (s.get("start").and_then(Value::as_u64), s.get("end").and_then(Value::as_u64));
    match (st, en) { (Some(x), Some(y)) if x >= 1 && y >= x => Ok(Some(json!({"from": x - 1, "to": y}))), _ => Err(err("BAD_ARGUMENT", format!("{k} must be {{start, end}}: whole numbers, 1-based, start <= end."))) }
}
pub(super) fn span_schema(what: &str) -> Value { json!({"type": "object", "description": what, "properties": {"start": {"type": "integer", "minimum": 1}, "end": {"type": "integer", "minimum": 1}}, "required": ["start", "end"], "additionalProperties": false}) }

/// Writes `doc` to a NEW file `out` in the format named (a save-format id or an export-format id) or the one the extension says.
/// Returns (path, format id, bytes written, warnings).
pub(super) fn write_doc(ctx: &Ctx, doc: &formats::Doc, out: &str, format: Option<&str>) -> Result<(std::path::PathBuf, String, usize, Vec<Value>), ToolErr> {
    let ext = out.rsplit('.').next().unwrap_or("").to_lowercase();
    let save = match format { Some(id) => formats::SAVE_FORMATS.iter().find(|f| f.id == id), None => formats::SAVE_FORMATS.iter().find(|f| f.exts.contains(&ext.as_str())) };
    let mut w: Vec<Value> = vec![];
    let (id, bytes): (String, Vec<u8>) = if let Some(fmt) = save {
        if (fmt.dna_only && doc.molecule == "protein") || (fmt.protein_only && doc.molecule != "protein") { return Err(err("FORMAT_UNSUITABLE", format!("{} cannot hold this kind of record.", fmt.label))) }
        let mut wo = formats::WriteOpts { warnings: Some(Vec::new()), ..Default::default() };
        let b = formats::write_bytes_as(fmt.id, doc, &mut wo).map_err(|m| err("WRITE_FAILED", m))?;
        for x in wo.warnings.unwrap_or_default() { w.push(json!({"code": x.code, "message": x.message})) }
        (fmt.id.to_string(), b)
    } else {
        let f = match format { Some(id) => clonebio_core::interchange::export_format(id), None => clonebio_core::interchange::export_format_for_ext(&ext) }
            .ok_or_else(|| err("FORMAT_UNKNOWN", format!("Unknown format; choose one of: {}.", all_format_ids().join(", "))))?;
        let x = clonebio_core::interchange::export(f.id, std::slice::from_ref(doc), None).map_err(|m| err("WRITE_FAILED", m))?;
        for n in &x.notes { w.push(json!({"code": "EXPORT_NOTE", "message": n})) }
        (f.id.to_string(), x.bytes())
    };
    let p = ctx.sandbox.write_new(out, &bytes)?;
    Ok((p, id, bytes.len(), w))
}
/// Every format id a writer can be asked for (the save formats and the interchange exports).
pub(super) fn all_format_ids() -> Vec<&'static str> { formats::SAVE_FORMATS.iter().map(|f| f.id).chain(clonebio_core::interchange::EXPORT_FORMATS.iter().map(|f| f.id)).collect() }
