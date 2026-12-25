//! Records of what was run: for a PCR, a cloning wizard, an assembly or a digest, the inputs, the settings, the version of
//! the tool and what came out, in a form that fits the sidecar's "run" record, and a way to run it again and compare.
//! Port of `main:app/js/core/provenance.js`.
//!
//! The settings never hold sequences. Inputs are named by a fingerprint (SHA-256 of the molecule, shape and letters), the
//! settings point at them by position, and the outputs are fingerprints too, so a record stays small and the person's
//! sequences stay in the person's files. To replay a record the caller supplies the documents that carry the same
//! fingerprints; if one is missing the replay says which.
//!
//! Records are plain JSON ([`serde_json::Value`]), the same as the sidecar stores. Run records are deterministic: no random
//! numbers, no clock and no network are used by any method here.
//!
//! Running a method is one call into the code the wizards use ([`execute`]: `pcr`, `cloning`, `assembly`, `digest`, all native).
//! [`make_run_with`] and [`replay_with`] still take the runner as a closure, so a caller can inject its own (a test double, or a
//! host that runs the work elsewhere); [`make_run`] and [`replay`] use [`execute`].

use crate::sha256::sha256_hex;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::{assembly, cloning, digest, pcr};
use crate::edit::{u16_len, Document};

pub const SCHEMA: i64 = 1;
pub const METHODS: [&str; 7] = ["pcr", "restriction", "golden", "overlap-assemble", "overlap-primers", "ends", "digest"];

/// The sidecar tool name a method is filed under.
pub fn tool_for(method: &str) -> Option<&'static str> {
    Some(match method {
        "pcr" => "pcr",
        "restriction" | "golden" | "overlap-primers" | "ends" => "cloning",
        "overlap-assemble" => "assembly",
        "digest" => "digest",
        _ => return None,
    })
}


/// The fingerprint of a document: SHA-256 of its molecule, shape and upper-case letters (not its name).
pub fn fingerprint(doc: &Document) -> String {
    sha256_hex(format!("{}|{}|{}", if doc.is_protein() { "protein" } else { "DNA" }, if doc.is_circular() { "c" } else { "l" }, doc.seq.to_uppercase()).as_bytes())
}

/// How a run names one of its inputs: `{ role, name, molecule, length, circular, sha256 }`.
pub fn input_ref(doc: &Document, role: Option<&str>) -> Value {
    json!({
        "role": match role { Some(r) if !r.is_empty() => r, _ => "sequence" },
        "name": doc.name.clone().unwrap_or_default(),
        "molecule": if doc.is_protein() { "protein" } else { "DNA" },
        "length": u16_len(&doc.seq),
        "circular": doc.is_circular(),
        "sha256": fingerprint(doc),
    })
}

/// One output of a run, named by its fingerprint.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Output {
    pub name: String,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<usize>,
}

/// What running a method gave: its outputs, and notes for the person.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Executed { pub outputs: Vec<Output>, pub notes: Vec<String> }

/// A runner: `(method, documents, settings) -> outputs`.
pub type Runner<'a> = &'a dyn Fn(&str, &[Document], &Value) -> Result<Executed, String>;

fn text_out(name: &str, lines: &[String]) -> Output { Output { name: name.into(), sha256: sha256_hex(lines.join("\n").as_bytes()), length: None } }

fn need(docs: &[Document], k: usize) -> Result<&Document, String> { docs.get(k).ok_or_else(|| format!("Input {} is missing.", k + 1)) }

fn fp_of(protein: bool, circular: bool, seq: &str) -> String { sha256_hex(format!("{}|{}|{}", if protein { "protein" } else { "DNA" }, if circular { "c" } else { "l" }, seq.to_uppercase()).as_bytes()) }

fn out_doc(name: &str, circular: bool, seq: &str) -> Output { Output { name: name.into(), sha256: fp_of(false, circular, seq), length: Some(u16_len(seq)) } }
fn out_asm(d: &assembly::Doc) -> Output { out_doc(&d.name, d.circular, &d.seq) }

fn idx(v: Option<&Value>, what: &str) -> Result<usize, String> {
    v.and_then(Value::as_u64).map(|x| x as usize).ok_or_else(|| format!("{what} is missing."))
}
fn opt_idx(v: Option<&Value>) -> Option<usize> { v.and_then(Value::as_u64).map(|x| x as usize) }
fn strs(v: Option<&Value>) -> Vec<String> { match v { Some(Value::Array(a)) => a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect(), _ => vec![] } }
fn arr(v: Option<&Value>) -> &[Value] { match v { Some(Value::Array(a)) => a, _ => &[] } }
fn num(v: Option<&Value>) -> Option<f64> { v.and_then(Value::as_f64) }

fn asm_docs(docs: &[Document]) -> Result<Vec<assembly::Doc>, String> {
    docs.iter().map(|d| serde_json::from_value(serde_json::to_value(d).map_err(|e| e.to_string())?).map_err(|e| e.to_string())).collect()
}

/// Runs a method on the given documents: the same code the wizards use (`pcr`, `cloning`, `assembly`, `digest`).
pub fn execute(method: &str, docs: &[Document], settings: &Value) -> Result<Executed, String> {
    let null = Value::Null;
    let s = if settings.is_null() { &Value::Object(Map::new()) } else { settings };
    let _ = &null;
    match method {
        "pcr" => {
            let t = need(docs, 0)?;
            let primers: Vec<pcr::PrimerIn> = arr(s.get("primers")).iter().map(|p| pcr::PrimerIn { name: p.get("name").and_then(Value::as_str).map(String::from), seq: p.get("seq").and_then(Value::as_str).unwrap_or("").to_string() }).collect();
            let o = pcr::PcrOpts { min_exact: num(s.get("minExact")).map(|x| x as usize), max_product: num(s.get("maxProduct")), conditions: s.get("conditions").filter(|c| truthy(Some(c))).cloned().unwrap_or(Value::Null) };
            let prods = pcr::pcr(&t.seq, t.is_circular(), &primers, &o);
            let tv = serde_json::to_value(t).map_err(|e| e.to_string())?;
            let mut outputs = Vec::new();
            for p in &prods {
                let name = format!("{} product {}", t.name.clone().unwrap_or_default(), p.id);
                let d = pcr::product_doc(&tv, p, Some(&name))?;
                outputs.push(out_doc(d.get("name").and_then(Value::as_str).unwrap_or(""), truthy(d.get("circular")), d.get("seq").and_then(Value::as_str).unwrap_or("")));
            }
            Ok(Executed { outputs, notes: vec![] })
        }
        "restriction" => {
            let ad = asm_docs(docs)?;
            let side = |x: &Value, named: bool| -> Result<cloning::Side, String> {
                let i = idx(x.get("input"), "Input")?; need(docs, i)?;
                Ok(cloning::Side { doc: i, enzymes: strs(x.get("enzymes")), pick: opt_idx(x.get("pick")), name: if named { Some(ad[i].name.clone()) } else { None } })
            };
            let v = s.get("vector").ok_or_else(|| "Cannot read properties of undefined (reading 'input')".to_string())?;
            let vector = side(v, true)?;
            let ins: Vec<&Value> = arr(s.get("inserts")).iter().collect();
            let mut spec = cloning::CloneSpec { vector, insert: None, inserts: None };
            if ins.len() == 1 { spec.insert = Some(side(ins[0], false)?) } else { spec.inserts = Some(ins.iter().map(|x| side(x, true)).collect::<Result<_, _>>()?) }
            let r = cloning::restriction_clone(&ad, &spec)?;
            Ok(Executed { outputs: r.products.iter().map(|p| out_asm(&p.doc)).collect(), notes: r.notes })
        }
        "golden" => {
            let ad = asm_docs(docs)?;
            let mut parts = Vec::new();
            for p in arr(s.get("parts")) {
                let i = idx(p.get("input"), "Input")?; need(docs, i)?;
                parts.push(cloning::GgPartSpec { doc: i, name: Some(ad[i].name.clone()), pick: opt_idx(p.get("pick")), enzyme: p.get("enzyme").and_then(Value::as_str).map(String::from) });
            }
            let r = cloning::golden_gate(&ad, &cloning::GgSpec { enzyme: s.get("enzyme").and_then(Value::as_str).unwrap_or("").to_string(), parts })?;
            let mut notes = r.errors.clone();
            notes.extend(r.notes.iter().cloned());
            Ok(Executed { outputs: r.products.iter().map(|p| out_asm(&p.doc)).collect(), notes })
        }
        "overlap-assemble" => {
            let ad = asm_docs(docs)?;
            let mut frags = Vec::new();
            for p in arr(s.get("pieces")) {
                let i = idx(p.get("input"), "Input")?; need(docs, i)?;
                let f = assembly::blunt_fragment(i, &ad[i], num(p.get("from")).unwrap_or(0.0) as i64, num(p.get("to")).unwrap_or(0.0) as i64, p.get("name").and_then(Value::as_str));
                frags.push(if truthy(p.get("flip")) { assembly::flip(&f) } else { f });
            }
            let mut o = cloning::OverlapOpts::default();
            if let Some(m) = num(s.get("minOverlap")) { o.min_overlap = m as i64 }
            let rings = cloning::overlap_assemble(&frags, &o);
            let n = rings.len();
            let outputs = rings.iter().enumerate().map(|(i, r)| {
                let ring = assembly::Ring { order: r.order.clone(), frags: r.frags.clone(), seq: r.seq.clone(), junctions: vec![] };
                let name = format!("Overlap assembly{}", if n > 1 { format!(" {}", i + 1) } else { String::new() });
                out_asm(&assembly::build_doc(&ring, Some(&name), &ad))
            }).collect();
            Ok(Executed { outputs, notes: vec![] })
        }
        "overlap-primers" => {
            let ad = asm_docs(docs)?;
            let mut pieces = Vec::new();
            for p in arr(s.get("pieces")) {
                let i = idx(p.get("input"), "Input")?; need(docs, i)?;
                pieces.push(cloning::OverlapPiece { doc: i, from: num(p.get("from")).unwrap_or(0.0) as i64, to: num(p.get("to")).unwrap_or(0.0) as i64, flip: truthy(p.get("flip")), mode: p.get("mode").and_then(Value::as_str).unwrap_or("").to_string(), name: p.get("name").and_then(Value::as_str).map(String::from) });
            }
            let mut o = cloning::PrimerOpts::default();
            if let Some(v) = num(s.get("overlap")) { o.overlap = v as i64 }
            o.conditions = s.get("conditions").filter(|c| truthy(Some(c))).cloned();
            let r = cloning::design_overlap_primers(&ad, &pieces, &o);
            let mut lines = Vec::new();
            for p in &r.pieces { if let (Some(f), Some(rv)) = (&p.fwd, &p.rev) { lines.push(format!("{}:{}", f.name, f.seq)); lines.push(format!("{}:{}", rv.name, rv.seq)); } }
            Ok(Executed { outputs: vec![text_out("primers", &lines)], notes: r.notes })
        }
        "ends" => {
            let ad = asm_docs(docs)?;
            let v = s.get("vector").ok_or_else(|| "Cannot read properties of undefined (reading 'input')".to_string())?;
            let vi = idx(v.get("input"), "Input")?; need(docs, vi)?;
            let ii = idx(s.get("insert").and_then(|i| i.get("input")), "Input")?; need(docs, ii)?;
            let spec = cloning::EndSpec { vector: cloning::OpenVector { doc: vi, from: num(v.get("from")).unwrap_or(0.0) as i64, to: num(v.get("to")).unwrap_or(0.0) as i64 }, insert: cloning::Whole { doc: ii }, mode: s.get("mode").and_then(Value::as_str).map(String::from) };
            let r = cloning::end_clone(&ad, &spec);
            Ok(Executed { outputs: r.products.iter().map(|p| out_asm(&p.doc)).collect(), notes: r.notes })
        }
        "digest" => {
            let doc = need(docs, 0)?;
            let names = strs(s.get("enzymes"));
            let r = digest::digest(&doc.seq, doc.is_circular(), &names, digest::DigestOpts { partial: truthy(s.get("partial")), ..Default::default() });
            let lines: Vec<String> = r.fragments.iter().map(|f| format!("{}-{}:{}", f.from, f.to, f.length)).collect();
            Ok(Executed { outputs: vec![text_out("fragments", &lines)], notes: r.notes })
        }
        m => Err(format!("Unknown method: {m}")),
    }
}

fn outputs_value(o: &[Output]) -> Value { serde_json::to_value(o).unwrap() }

/// One input of a run to be made: its role and the document.
pub struct SpecInput<'a> { pub role: Option<&'a str>, pub doc: &'a Document }

/// Makes the record of a run with the ported methods. See [`make_run_with`].
pub fn make_run(method: &str, inputs: &[SpecInput], settings: &Value, version: Option<&str>) -> Result<Value, String> {
    make_run_with(method, inputs, settings, version, &execute)
}

/// Runs `method` through `exec` and makes the record: `{ tool, params, result }`. `version` is the tool's version ("unknown" when not given).
pub fn make_run_with(method: &str, inputs: &[SpecInput], settings: &Value, version: Option<&str>, exec: Runner) -> Result<Value, String> {
    if !METHODS.contains(&method) { return Err(format!("Unknown method: {method}")) }
    let docs: Vec<Document> = inputs.iter().map(|i| i.doc.clone()).collect();
    let got = exec(method, &docs, settings)?;
    let settings = if settings.is_null() { json!({}) } else { settings.clone() };
    Ok(json!({
        "tool": tool_for(method),
        "params": {
            "schema": SCHEMA, "method": method,
            "app": { "name": "CloneBio", "version": match version { Some(v) if !v.is_empty() => v, _ => "unknown" } },
            "deterministic": true,
            "inputs": inputs.iter().map(|i| input_ref(i.doc, i.role)).collect::<Vec<_>>(),
            "settings": settings,
        },
        "result": { "count": got.outputs.len(), "outputs": outputs_value(&got.outputs) },
    }))
}

/// How a replay went: `status` is "same", "different", "missing-input" or "not-replayable".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Replay {
    pub status: String,
    pub message: String,
    pub expected: Option<Value>,
    pub got: Option<Value>,
    pub missing: Vec<String>,
    #[serde(rename = "toolChanged")]
    pub tool_changed: bool,
}

/// Replays a record with the ported methods. See [`replay_with`].
pub fn replay(run: &Value, docs: &[Document], version: Option<&str>) -> Replay { replay_with(run, docs, version, &execute) }

fn js_str(v: Option<&Value>) -> String {
    match v { None | Some(Value::Null) => String::new(), Some(Value::String(s)) => s.clone(), Some(o) => o.to_string() }
}

fn truthy(v: Option<&Value>) -> bool {
    match v { None | Some(Value::Null) | Some(Value::Bool(false)) => false, Some(Value::String(s)) => !s.is_empty(), Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0), _ => true }
}

/// Runs the record again on the documents that carry the same fingerprints, and compares the outputs with what was recorded.
/// `version` is the version of the tool that is replaying ("a different version" is noticed when both are known).
pub fn replay_with(run: &Value, docs: &[Document], version: Option<&str>, exec: Runner) -> Replay {
    let p = run.get("params").filter(|p| !p.is_null());
    let replayable = p.is_some_and(|p| p.get("schema").and_then(Value::as_i64) == Some(SCHEMA)
        && p.get("method").and_then(Value::as_str).is_some_and(|m| METHODS.contains(&m))
        && p.get("inputs").is_some_and(Value::is_array))
        && run.get("result").is_some_and(|r| r.get("outputs").is_some_and(Value::is_array));
    if !replayable {
        return Replay { status: "not-replayable".into(), message: "This record does not hold what is needed to run it again (it was made by something other than the wizards, or by a newer version).".into(), expected: None, got: None, missing: vec![], tool_changed: false };
    }
    let p = p.unwrap();
    let inputs = p["inputs"].as_array().unwrap();
    let mut have: Vec<(String, &Document)> = Vec::new();
    for d in docs {
        let fp = fingerprint(d);
        if let Some(e) = have.iter_mut().find(|e| e.0 == fp) { e.1 = d } else { have.push((fp, d)) }
    }
    let found: Vec<Option<&Document>> = inputs.iter().map(|i| i.get("sha256").and_then(Value::as_str).and_then(|h| have.iter().find(|e| e.0 == h).map(|e| e.1))).collect();
    let missing: Vec<String> = inputs.iter().zip(&found).filter(|(_, f)| f.is_none()).map(|(i, _)| if truthy(i.get("name")) { js_str(i.get("name")) } else { js_str(i.get("role")) }).collect();
    let app_version = p.get("app").and_then(|a| a.get("version"));
    let tool_changed = version.is_some_and(|v| !v.is_empty()) && p.get("app").is_some_and(|a| truthy(Some(a))) && app_version.and_then(Value::as_str) != version;
    let expected_outputs = run["result"]["outputs"].clone();
    if !missing.is_empty() {
        return Replay { status: "missing-input".into(), message: format!("To run this again you need {} exactly as it was (same letters and shape).", missing.join(", ")), expected: Some(expected_outputs), got: None, missing, tool_changed };
    }
    let docs_found: Vec<Document> = found.into_iter().map(|d| d.unwrap().clone()).collect();
    let settings = p.get("settings").cloned().unwrap_or(Value::Null);
    let method = p["method"].as_str().unwrap();
    let got = match exec(method, &docs_found, &settings) {
        Ok(g) => g,
        Err(e) => return Replay { status: "different".into(), message: format!("Running it again failed: {e}"), expected: Some(expected_outputs), got: Some(json!([])), missing: vec![], tool_changed },
    };
    let a = expected_outputs.as_array().unwrap().iter().map(|o| js_str(o.get("sha256"))).collect::<Vec<_>>().join(",");
    let b = got.outputs.iter().map(|o| o.sha256.clone()).collect::<Vec<_>>().join(",");
    let same = a == b;
    let message = if same {
        format!("Running it again gives the same {}", if got.outputs.len() == 1 { "result.".to_string() } else { format!("{} results.", got.outputs.len()) })
    } else {
        format!("Running it again gives a different result{}", if tool_changed { format!(". It was made by version {} and this is {}, so a change in the program may explain it.", js_str(app_version), version.unwrap_or("")) } else { ".".to_string() })
    };
    Replay { status: if same { "same" } else { "different" }.into(), message, expected: Some(expected_outputs), got: Some(outputs_value(&got.outputs)), missing: vec![], tool_changed }
}

fn label(method: &str) -> Option<&'static str> {
    Some(match method {
        "pcr" => "PCR", "restriction" => "Restriction cloning", "golden" => "Golden Gate", "overlap-assemble" => "Overlap assembly",
        "overlap-primers" => "Overlap primers", "ends" => "TA or blunt cloning", "digest" => "Digest", _ => return None,
    })
}

/// One line saying what the run was, for example "PCR of tmpl · 1 result · CloneBio 0.3.0".
pub fn describe(run: &Value) -> String {
    let empty = Map::new();
    let p = run.get("params").and_then(Value::as_object).unwrap_or(&empty);
    let names: Vec<String> = p.get("inputs").and_then(Value::as_array).map(|a| a.iter().filter(|i| truthy(i.get("name"))).map(|i| js_str(i.get("name"))).collect()).unwrap_or_default();
    let n = run.get("result").and_then(|r| r.get("count")).filter(|c| !c.is_null());
    let lead = p.get("method").and_then(Value::as_str).and_then(label).map(str::to_string)
        .or_else(|| run.get("tool").filter(|t| truthy(Some(t))).map(|t| js_str(Some(t)))).unwrap_or_else(|| "Run".to_string());
    let version = p.get("app").and_then(|a| a.get("version")).filter(|v| truthy(Some(v)));
    format!("{lead}{}{}{}",
        if names.is_empty() { String::new() } else { format!(" of {}", names.join(", ")) },
        n.map_or(String::new(), |n| format!(" \u{b7} {}{}", js_str(Some(n)), if n.as_i64() == Some(1) { " result" } else { " results" })),
        version.map_or(String::new(), |v| format!(" \u{b7} CloneBio {}", js_str(Some(v)))))
}
