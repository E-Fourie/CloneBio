//! Output tools: order sheets, protocol cards, and the tools that WRITE files (`write_sequence_file`, `write_order_sheet`,
//! `export_sbol3`). The writers are marked `writes: true`, refuse unless the server has `--allow-write`, and go through
//! `Sandbox::write_new`: only a new file, only inside an allowed folder, never replacing anything.
use super::registry::{Ctx, ToolDef};
use super::sandbox::{err, ToolErr};
use super::tools::*;
use clonebio_core::{formats, orders, protocol, sbol3};
use serde_json::{json, Value};

const MAX_TEXT: usize = 200_000;

fn oligos(ctx: &Ctx, a: &Value) -> Result<Vec<orders::Oligo>, ToolErr> {
    if let Some(l) = a.get("oligos").and_then(Value::as_array) {
        if l.len() > 2000 { return Err(err("BAD_ARGUMENT", "At most 2000 oligos.")) }
        return Ok(l.iter().enumerate().map(|(i, o)| orders::Oligo { name: o.get("name").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("oligo_{}", i + 1)), seq: o.get("sequence").and_then(Value::as_str).unwrap_or("").to_string() }).collect());
    }
    let l = load(ctx, a)?;
    Ok(orders::from_doc(&l.doc))
}

fn sheet(ctx: &Ctx, a: &Value) -> Result<(String, Vec<String>, String), ToolErr> {
    let o = oligos(ctx, a)?;
    let vendor = s_arg(a, "vendor").unwrap_or("idt");
    let r = match vendor {
        "idt" => {
            let delimiter = match s_arg(a, "delimiter").unwrap_or("tab") { "tab" => orders::Delimiter::Tab, "comma" => orders::Delimiter::Comma, "semicolon" => orders::Delimiter::Semicolon, _ => return Err(err("BAD_ARGUMENT", "delimiter is tab, comma or semicolon.")) };
            orders::idt_bulk(&o, &orders::IdtOpts { scale: s_arg(a, "scale").unwrap_or("25nm").to_string(), purification: s_arg(a, "purification").unwrap_or("STD").to_string(), delimiter })
        }
        "twist" => orders::twist_csv(&o),
        _ => return Err(err("BAD_ARGUMENT", "vendor is idt or twist.")),
    }.map_err(|m| err("SHEET_FAILED", m))?;
    Ok((r.text, r.notes, vendor.to_string()))
}

fn run_order_sheet(ctx: &Ctx, a: &Value) -> R {
    let (text, notes, vendor) = sheet(ctx, a)?;
    let truncated = text.len() > MAX_TEXT;
    let shown: String = if truncated { text.chars().take(MAX_TEXT).collect() } else { text.clone() };
    Ok(json!({"vendor": vendor, "text": shown, "bytes": text.len(), "truncated": truncated, "notes": notes, "warnings": [],
              "note": "The column layout and codes follow the vendor's public description; check them against the template the vendor gives you before a large order."}))
}
fn run_write_order_sheet(ctx: &Ctx, a: &Value) -> R {
    let (text, notes, vendor) = sheet(ctx, a)?;
    let p = ctx.sandbox.write_new(need_str(a, "output_path")?, text.as_bytes())?;
    Ok(json!({"written": p.to_string_lossy(), "vendor": vendor, "bytes": text.len(), "notes": notes, "warnings": []}))
}

fn run_sbol(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, &json!({"file": need_str(a, "file")?, "record": a.get("record").cloned().unwrap_or(Value::Null)}))?;
    let text = sbol3::write(std::slice::from_ref(&l.doc), s_arg(a, "namespace").unwrap_or("https://example.org/clonebio")).map_err(|m| err("WRITE_FAILED", m))?;
    let p = ctx.sandbox.write_new(need_str(a, "output_path")?, text.as_bytes())?;
    Ok(json!({"written": p.to_string_lossy(), "format": "sbol3", "bytes": text.len(), "record": l.doc.name, "warnings": []}))
}

fn run_protocol(ctx: &Ctx, a: &Value) -> R {
    let l = load(ctx, a)?;
    dna_only(&l)?;
    let id = need_str(a, "card")?;
    let cards = protocol::cards();
    let card = cards.as_array().and_then(|c| c.iter().find(|c| c["id"] == id)).ok_or_else(|| err("BAD_ARGUMENT", "card is digest, ligation or template."))?;
    let doc = json!({"seq": l.doc.seq, "name": l.doc.name, "circular": l.doc.circular, "molecule": l.doc.molecule});
    let pe = |e: protocol::ProtocolError| err(if e.code == "MISSING_FIELD" { "MISSING_FIELD" } else { "PROTOCOL_FAILED" }, e.message);
    let ctxv = protocol::context(&doc, a.get("inputs")).map_err(pe)?;
    let r = protocol::render(card, &ctxv).map_err(pe)?;
    Ok(json!({"card": id, "title": r.title, "lines": r.lines, "text": r.text, "inputsNeeded": card["inputs"], "note": protocol::REMINDER, "warnings": []}))
}

fn run_write_sequence(ctx: &Ctx, a: &Value) -> R {
    let seq = need_str(a, "sequence")?;
    let c = clonebio_core::dna::clean_dna_with(seq, clonebio_core::dna::CleanOpts { gaps_as_n: true, rna: true });
    if c.seq.is_empty() { return Err(err("EMPTY", "There are no nucleotide letters in the sequence.")) }
    let n = c.seq.len() as i64;
    let mut features = vec![];
    for (i, f) in a.get("features").and_then(Value::as_array).into_iter().flatten().enumerate().take(500) {
        let (s, e) = (f.get("start").and_then(Value::as_i64), f.get("end").and_then(Value::as_i64));
        let (Some(s), Some(e)) = (s, e) else { return Err(err("BAD_ARGUMENT", format!("features[{i}] needs start and end (1-based, inclusive)."))) };
        if !(s >= 1 && e >= s && e <= n) { return Err(err("BAD_ARGUMENT", format!("features[{i}] must lie within 1..{n}."))) }
        let strand = if f.get("strand").and_then(Value::as_i64) == Some(-1) { -1 } else { 1 };
        let name = f.get("name").and_then(Value::as_str).unwrap_or("");
        let mut q = formats::Quals::new();
        if !name.is_empty() { q.set("label", vec![name.to_string()]) }
        features.push(formats::Feature::new(f.get("type").and_then(Value::as_str).unwrap_or("misc_feature"), name, strand, vec![clonebio_core::location::Part { from: s - 1, to: e, strand, ..Default::default() }], q));
    }
    let doc = formats::make_doc(formats::DocParts { name: Some(s_arg(a, "name").unwrap_or("sequence").to_string()), molecule: Some("DNA".into()), seq: Some(c.seq), circular: bool_arg(a, "circular"), features, ..Default::default() });
    let out = need_str(a, "output_path")?;
    let ext = out.rsplit('.').next().unwrap_or("").to_lowercase();
    let fmt = match s_arg(a, "format") { Some(id) => formats::SAVE_FORMATS.iter().find(|f| f.id == id), None => formats::SAVE_FORMATS.iter().find(|f| f.exts.contains(&ext.as_str())) }
        .ok_or_else(|| err("FORMAT_UNKNOWN", format!("Unknown format; choose one of: {}.", formats::SAVE_FORMATS.iter().map(|f| f.id).collect::<Vec<_>>().join(", "))))?;
    let mut wo = formats::WriteOpts { warnings: Some(Vec::new()), ..Default::default() };
    let text = formats::write_bytes_as(fmt.id, &doc, &mut wo).map_err(|m| err("WRITE_FAILED", m))?;
    let path = ctx.sandbox.write_new(out, &text)?;
    Ok(json!({"written": path.to_string_lossy(), "format": fmt.id, "bytes": text.len(), "features": doc.features.len(), "warnings": wo.warnings.unwrap_or_default().iter().map(|w| json!({"code": w.code, "message": w.message})).collect::<Vec<_>>()}))
}

fn order_props() -> Value {
    json!({"file": {"type": "string", "description": "A sequence file whose primers are ordered."}, "record": {"type": "integer", "minimum": 1}, "sequence": {"type": "string"}, "oligos": {"type": "array", "maxItems": 2000, "items": {"type": "object", "properties": {"name": {"type": "string"}, "sequence": {"type": "string"}}, "required": ["sequence"]}, "description": "Oligos given directly (instead of file)."},
        "vendor": {"type": "string", "enum": ["idt", "twist"]}, "scale": {"type": "string", "enum": ["25nm", "100nm", "250nm", "1um", "2um", "5um", "10um"]}, "purification": {"type": "string", "enum": ["STD", "PAGE", "HPLC", "IEHPLC"]}, "delimiter": {"type": "string", "enum": ["tab", "comma", "semicolon"]}})
}

pub static TOOLS: &[ToolDef] = &[
    ToolDef { name: "order_sheet", title: "Order sheet text (oligos)", description: "The text of an IDT bulk-input or Twist CSV order sheet for the primers of a file (or oligos given directly), with notes on anything renamed. Nothing is sent anywhere; use write_order_sheet to save it.",
        schema: || schema_only(order_props(), &[]), writes: false, run: run_order_sheet },
    ToolDef { name: "protocol_card", title: "Bench protocol card", description: "A short protocol with the amounts worked out from a construct: restriction digest (enzymes, ng), ligation (vector ng, ratio, insert bp) or template amount. Times, buffers and volumes are left to the kit sheet and say so.",
        schema: || schema(json!({"card": {"type": "string", "enum": ["digest", "ligation", "template"]}, "inputs": {"type": "object", "description": "The card's inputs, e.g. {enzymes: \"EcoRI,BamHI\", ng: 500} (digest); {vector_ng, ratio, insert_bp} (ligation); {ng} (template)."}}), &["card"]), writes: false, run: run_protocol },
    ToolDef { name: "write_order_sheet", title: "Write an order sheet file", description: "Saves the order sheet to a NEW file inside the allowed folder (never replaces one). Needs the server started with --allow-write.",
        schema: || { let mut p = order_props(); p.as_object_mut().unwrap().insert("output_path".into(), json!({"type": "string", "description": "A new file inside the allowed folder."})); schema_only(p, &["output_path"]) }, writes: true, run: run_write_order_sheet },
    ToolDef { name: "export_sbol3", title: "Write an SBOL 3 file", description: "Writes a sequence file's record as SBOL 3 (RDF/XML) to a NEW file (never replaces one). Needs --allow-write.",
        schema: || schema_only(json!({"file": {"type": "string"}, "record": {"type": "integer", "minimum": 1}, "output_path": {"type": "string"}, "namespace": {"type": "string", "description": "An http(s) base address you own; default https://example.org/clonebio."}}), &["file", "output_path"]), writes: true, run: run_sbol },
    ToolDef { name: "write_sequence_file", title: "Write a sequence (with features) to a new file", description: "Creates a GenBank/FASTA/EMBL/DDBJ/GFF3 or SnapGene (.dna) file from a sequence and optional features (for example a product another tool designed). Writes a NEW file inside the allowed folder, never replaces one. Needs --allow-write.",
        schema: || schema_only(json!({"sequence": {"type": "string"}, "name": {"type": "string"}, "circular": {"type": "boolean"}, "features": {"type": "array", "maxItems": 500, "items": {"type": "object", "properties": {"type": {"type": "string"}, "name": {"type": "string"}, "start": {"type": "integer", "minimum": 1}, "end": {"type": "integer", "minimum": 1}, "strand": {"type": "integer", "enum": [1, -1]}}, "required": ["start", "end"]}},
            "output_path": {"type": "string"}, "format": {"type": "string", "enum": formats::SAVE_FORMATS.iter().map(|f| f.id).collect::<Vec<_>>(), "description": "A save-format id (list_reference kind=save_formats): gbk, gp, embl, ddbj, gff3, fa, txt, and SnapGene dna, rna, prot. Default from the file extension."}}), &["sequence", "output_path"]), writes: true, run: run_write_sequence },
];
