//! `qpcr`, `lamp` and `rna-fold`: assay design and RNA folding on the command line (see clonebio_core::{qpcr, lamp, rnafold}).
//! Positions on the command line are 1-based and inclusive like the rest of the CLI; the output carries both the
//! 0-based half-open `from`/`to` of the library and `start`/`end` (1-based, inclusive) beside them.
use super::{fail, is_file, need, read_docs, usage, Args, CliError, Out};
use clonebio_core::{lamp, qpcr, rnafold};
use serde_json::{json, Map, Value};

pub const QPCR_OPTS: &[&str] = &["chemistry", "region", "cover", "amplicon-min", "amplicon-max", "primer-len-min", "primer-len-max", "primer-tm-min", "primer-tm-opt", "primer-tm-max", "max-tm-diff",
    "gc-min", "gc-max", "clamp-min", "clamp-max", "probe-len-min", "probe-len-max", "probe-offset-min", "probe-offset-opt", "probe-offset-max", "probe-gc-min", "probe-gc-max", "probe-gap",
    "junction", "junction-flank", "junction-mode", "others", "inclusive", "off-target-mismatches", "max-results", "primer-nm", "probe-nm", "mg-mm", "record", "molecule"];
pub const LAMP_OPTS: &[&str] = &["region", "loop-primers", "len-min", "len-max", "loop-len-min", "loop-len-max", "outer-tm-min", "outer-tm-opt", "outer-tm-max", "inner-tm-min", "inner-tm-opt", "inner-tm-max",
    "loop-tm-min", "loop-tm-opt", "loop-tm-max", "gc-min", "gc-max", "end-dg-max", "amplicon-min", "amplicon-max", "loop-min", "loop-max", "outer-gap-min", "outer-gap-max", "core-gap-min", "spacer",
    "others", "inclusive", "off-target-mismatches", "max-results", "primer-nm", "mg-mm", "record", "molecule"];
pub const FOLD_OPTS: &[&str] = &["structure", "record", "molecule"];

fn camel(k: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in k.chars() { if c == '-' { up = true } else if up { out.extend(c.to_uppercase()); up = false } else { out.push(c) } }
    out
}

/// The letters of a file's first record (or of a pasted sequence).
fn letters(arg: &str, a: &Args) -> Result<String, CliError> {
    if is_file(arg) {
        let r = read_docs(arg, a)?;
        let i = match a.get("record") { None => 0, Some(s) => s.parse::<usize>().map_err(|_| usage("USAGE_VALUE", "--record must be a whole number."))?.saturating_sub(1) };
        let d = r.docs.get(i).ok_or_else(|| usage("USAGE_VALUE", format!("--record must be from 1 to {}.", r.docs.len())))?;
        Ok(d.seq.clone())
    } else { Ok(arg.to_string()) }
}

fn span(s: &str, key: &str) -> Result<Value, CliError> {
    let bad = || usage("USAGE_VALUE", format!("--{key} needs a range like 100-400 (1-based, both ends included)."));
    let (a, b) = s.split_once('-').ok_or_else(bad)?;
    let (a, b): (usize, usize) = (a.trim().replace(',', "").parse().map_err(|_| bad())?, b.trim().replace(',', "").parse().map_err(|_| bad())?);
    if a < 1 || b < a { return Err(bad()) }
    Ok(json!({"from": a - 1, "to": b}))
}

fn named(list: &str) -> Result<Value, CliError> {
    let mut v = vec![];
    for f in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let name = std::path::Path::new(f).file_name().map_or(f.to_string(), |s| s.to_string_lossy().into_owned());
        let bytes = std::fs::read(f).map_err(|e| fail("READ_FAILED", format!("Could not read {f}: {e}")))?;
        let parsed = clonebio_core::formats::parse(&name, &bytes, None).map_err(|m| fail("PARSE_FAILED", m))?;
        for d in parsed.docs { v.push(json!({"name": format!("{name}:{}", d.name), "seq": d.seq})) }
    }
    Ok(Value::Array(v))
}

fn request(a: &Args, template: String) -> Result<Value, CliError> {
    let mut m = Map::new();
    m.insert("template".into(), json!(template));
    for (k, v) in &a.opt {
        if matches!(k.as_str(), "record" | "molecule") { continue }
        let key = camel(k);
        let val = match k.as_str() {
            "region" | "cover" => span(v, k)?,
            "others" | "inclusive" => named(v)?,
            "junction" => json!(v.trim().replace(',', "").parse::<usize>().map_err(|_| usage("USAGE_VALUE", "--junction needs a position: the junction lies after that base (1-based)."))?),
            "chemistry" | "junction-mode" | "spacer" => json!(v),
            "loop-primers" => json!(!matches!(v.to_lowercase().as_str(), "false" | "no" | "0" | "off")),
            _ => match v.parse::<f64>() {
                Ok(x) if x.fract() == 0.0 && x.abs() < 1e15 && x >= 0.0 => json!(x as u64),
                Ok(x) => json!(x),
                Err(_) => return Err(usage("USAGE_VALUE", format!("--{k} needs a number, not \"{v}\"."))),
            },
        };
        m.insert(if key == "cover" { "mustCover".into() } else { key }, val);
    }
    Ok(Value::Object(m))
}

/// Add 1-based inclusive `start`/`end` next to every `from`/`to` pair.
fn one_based(v: &mut Value) {
    match v {
        Value::Object(m) => {
            if let (Some(f), Some(t)) = (m.get("from").and_then(|x| x.as_u64()), m.get("to").and_then(|x| x.as_u64())) {
                if !m.contains_key("start") { m.insert("start".into(), json!(f + 1)); m.insert("end".into(), json!(t)); }
            }
            for x in m.values_mut() { one_based(x) }
        }
        Value::Array(a) => for x in a { one_based(x) },
        _ => {}
    }
}

pub fn qpcr_cmd(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a sequence or a file")?;
    let mut req = request(a, letters(&a.pos[0], a)?)?;
    if let Some(j) = req.get("junction").and_then(|x| x.as_u64()) { req["junction"] = json!(j) } // after base j (1-based) = index j
    let r: qpcr::QpcrRequest = serde_json::from_value(req).map_err(|e| usage("USAGE_VALUE", e.to_string()))?;
    let res = qpcr::design_qpcr(&r).map_err(|m| fail("DESIGN_FAILED", m))?;
    let mut v = serde_json::to_value(&res).unwrap();
    one_based(&mut v);
    Ok(Out { result: v, warnings: vec![] })
}

pub fn lamp_cmd(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a sequence or a file")?;
    let req = request(a, letters(&a.pos[0], a)?)?;
    let r: lamp::LampRequest = serde_json::from_value(req).map_err(|e| usage("USAGE_VALUE", e.to_string()))?;
    let res = lamp::design_lamp(&r).map_err(|m| fail("DESIGN_FAILED", m))?;
    let mut v = serde_json::to_value(&res).unwrap();
    one_based(&mut v);
    Ok(Out { result: v, warnings: vec![] })
}

pub fn rna_fold_cmd(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a sequence or a file")?;
    let seq = letters(&a.pos[0], a)?;
    let req = rnafold::FoldRequest { sequence: seq, structure: a.get("structure").map(String::from) };
    let res = rnafold::run_request(&req).map_err(|m| fail("FOLD_FAILED", m))?;
    Ok(Out { result: serde_json::to_value(&res).unwrap(), warnings: vec![] })
}
