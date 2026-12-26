//! Simple protocol cards with amounts worked out from the open construct. Pure functions. Port of `main:app/js/core/protocol.js`.
//!
//! A card holds only the arithmetic and a plain reminder; times, temperatures, buffers and volumes are for the person to take from their own enzyme or kit
//! sheet. Every card says so (a generic starting point). A field is never given a default: a card that needs a number the person has not typed refuses, and
//! says which. Mass of double-stranded DNA uses calc's average of 650 g/mol per base pair, an approximation. The number of molecules uses the Avogadro
//! constant, 6.02214076e23 per mole (the exact value fixed in the SI).
//!
//! Documents, inputs and cards are JSON values, because the JS reads loose objects (an input may be a number or a string, and a card names the fields it
//! needs). `context(doc, inputs)` gives the values a card can use; `render(card, context)` fills a card in.

use crate::digest::{self, DigestOpts};
use crate::scene::{js_num, js_str, js_trim, to_exponential, to_precision};
use serde::Serialize;
use serde_json::{json, Map, Value};

/// An error with the code the JS gives it (MISSING_FIELD, NO_SEQUENCE, NOT_DNA or UNKNOWN_ENZYME).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProtocolError { pub code: &'static str, pub message: String, #[serde(skip_serializing_if = "Option::is_none")] pub field: Option<String> }

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.message) }
}

fn err(code: &'static str, message: String) -> ProtocolError { ProtocolError { code, message, field: None } }

pub const REMINDER: &str = "Generic starting point: set times, temperatures and volumes from your own enzyme or kit sheet.";
pub const AVOGADRO: f64 = 6.02214076e23;

/// What each card was compared with (read in full 2026-11-18). The cards only claim: (a) the amount of double-stranded DNA is mass over 650 g/mol per base pair;
/// (b) a ligation is set up by an insert-to-vector molar ratio; (c) enzyme amount, buffer, volume, temperature and time come from the maker's sheet; (d) number of
/// molecules = moles x Avogadro constant. Nothing else is stated, and no number is a default. The fragment sizes come from this program's own digest.
pub const SOURCES: [(&str, &str); 3] = [
    ("digest", "Promega, How to Use Restriction Enzymes: A Resource Guide (https://www.promega.com/resources/guides/nucleic-acid-analysis/restriction-enzyme-resource/): its table \"Based on 650 Daltons per base pair\" gives 0.5 pmol per microgram for a 3,000 bp plasmid (this program: 0.51), 2.2 pmol for 700 bp (2.20), 0.0317 pmol for 48,502 bp lambda (0.0317); units needed depend on the substrate and incubation, and buffer and temperature (37 C for most, a few differ) are enzyme specific. NEB protocol pages returned 403 and were not used."),
    ("ligation", "Invitrogen T4 DNA Ligase, Cat. No. 15224-017, manual Doc. Rev. 052002 (https://assets.thermofisher.com/TFS-Assets/LSG/manuals/t4dnaligase_1U_man.pdf): \"Insert: Vector Molar Ratio 3:1\" with buffer, enzyme units, temperature and time listed by the maker (cohesive ends 23-26 C 1 h; blunt 14 C 16-24 h). The maker counts ends in fmol; for a linear molecule with two ends the molar ratio is the same. The ratio is the person's to choose: the card gives none."),
    ("template", "Promega restriction enzyme guide (as for the digest card) for 650 Da per base pair; Avogadro constant 6.02214076e23 per mole, exact, CODATA 2022 (https://physics.nist.gov/cgi-bin/cuu/Value?na). The card states no amount of template for any PCR."),
];

/// The cards: `{ id, title, inputs: [{ key, label, type, unit }], steps: ['text with {fields}'], status: 'VERIFIED' }`.
pub fn cards() -> Value {
    json!([
        { "id": "digest", "title": "Restriction digest of {name}", "status": "VERIFIED",
          "inputs": [{ "key": "enzymes", "label": "Enzymes (comma separated)", "type": "text" }, { "key": "ng", "label": "DNA to cut", "type": "number", "unit": "ng" }],
          "steps": ["Cut {name} ({bp} bp) with {enzymes}.", "DNA to cut: {ng} ng, which is {pmol_from_ng} pmol of this construct.", "Expected fragments (from the sequence as it is now): {fragments}.", "Enzyme amounts, buffer, volume, temperature and time: from the enzyme sheet.", REMINDER] },
        { "id": "ligation", "title": "Ligation into {name}", "status": "VERIFIED",
          "inputs": [{ "key": "vector_ng", "label": "Cut vector", "type": "number", "unit": "ng" }, { "key": "ratio", "label": "Insert to vector, molar ratio", "type": "number", "unit": "to 1" }, { "key": "insert_bp", "label": "Insert length", "type": "number", "unit": "bp" }],
          "steps": ["Vector {name}: {vector_ng} ng of {bp} bp is {vector_pmol} pmol.", "Insert of {insert_bp} bp at a molar ratio of {ratio} to 1 needs {insert_pmol} pmol, which is {insert_ng} ng.", "Ligase, buffer, volume, temperature and time: from the ligase sheet.", REMINDER] },
        { "id": "template", "title": "Template amount of {name}", "status": "VERIFIED",
          "inputs": [{ "key": "ng", "label": "DNA", "type": "number", "unit": "ng" }],
          "steps": ["{ng} ng of {name} ({bp} bp) is {pmol_from_ng} pmol, or {copies} molecules of the double-stranded construct.", "One picomole of this construct weighs {ng_per_pmol} ng.", REMINDER] }
    ])
}


/// `fmt`: four significant digits, in exponent form when large or small.
fn fmt(v: f64) -> String {
    if !v.is_finite() { return js_num(v) }
    let s: f64 = to_precision(v, 4).parse().unwrap();
    if s.abs() >= 1e6 || (s.abs() < 1e-3 && s != 0.0) { to_exponential(s, Some(3)) } else { js_num(s) }
}

/// `Number(v)` for a JSON value.
fn to_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Bool(b) => if *b { 1.0 } else { 0.0 },
        Value::Null => 0.0,
        Value::String(s) => str_number(s),
        Value::Array(_) => str_number(&js_str(v)),
        Value::Object(_) => f64::NAN,
    }
}

fn str_number(s: &str) -> f64 {
    let t = js_trim(s);
    if t.is_empty() { return 0.0 }
    for (p, radix) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
        if let Some(rest) = t.strip_prefix(p) { return if rest.is_empty() { f64::NAN } else { u128::from_str_radix(rest, radix).map_or(f64::NAN, |x| x as f64) } }
    }
    match t { "Infinity" | "+Infinity" => return f64::INFINITY, "-Infinity" => return f64::NEG_INFINITY, _ => {} }
    if !t.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) { return f64::NAN }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

fn utf16_len(s: &str) -> usize { s.encode_utf16().count() }

fn truthy(v: Option<&Value>) -> bool {
    match v { None | Some(Value::Null) => false, Some(Value::Bool(b)) => *b, Some(Value::Number(x)) => x.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()), Some(Value::String(t)) => !t.is_empty(), _ => true }
}

/// The values a card can use: name, bp, ng_per_pmol, the inputs given, and (when `enzymes` is typed) the fragments the digest makes.
pub fn context(doc: &Value, inputs: Option<&Value>) -> Result<Value, ProtocolError> {
    let seq = match doc.get("seq").and_then(|s| s.as_str()) { Some(s) if !s.is_empty() => s, _ => return Err(err("NO_SEQUENCE", "A card needs a sequence to work from.".into())) };
    if doc.get("molecule").and_then(|m| m.as_str()) == Some("protein") { return Err(err("NOT_DNA", "The cards work on DNA.".into())) }
    let mut ctx: Map<String, Value> = match inputs { Some(Value::Object(o)) => o.clone(), _ => Map::new() };
    let bp = utf16_len(seq);
    ctx.insert("name".into(), if truthy(doc.get("name")) { doc["name"].clone() } else { Value::String("this sequence".into()) });
    ctx.insert("bp".into(), json!(bp));
    ctx.insert("ng_per_pmol".into(), json!(ds_dna_ng(1.0, bp as f64)));
    if let Some(text) = ctx.get("enzymes").and_then(|e| e.as_str()).filter(|t| !js_trim(t).is_empty()).map(String::from) {
        let names: Vec<String> = text.split(',').map(|s| js_trim(s).to_string()).filter(|s| !s.is_empty()).collect();
        let r = digest::digest(seq, truthy(doc.get("circular")), &names, DigestOpts::default());
        if !r.unknown.is_empty() { return Err(err("UNKNOWN_ENZYME", format!("Unknown enzyme: {}.", r.unknown.join(", ")))) }
        let fragments = if r.fragments.iter().any(|f| f.uncut == Some(true)) { format!("none: these enzymes do not cut ({bp} bp stays whole)") } else {
            let mut l: Vec<i64> = r.fragments.iter().map(|f| f.length).collect();
            l.sort_by(|a, b| b.cmp(a));
            format!("{} bp", l.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "))
        };
        ctx.insert("fragments".into(), Value::String(fragments));
    }
    Ok(Value::Object(ctx))
}

/// A filled-in card.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rendered { pub title: String, pub lines: Vec<String>, pub text: String }

/// Fills a card in from the context. Refuses, with code MISSING_FIELD naming the field, when a field the card uses has no value.
pub fn render(card: &Value, ctx: &Value) -> Result<Rendered, ProtocolError> {
    let mut v: Map<String, Value> = match ctx { Value::Object(o) => o.clone(), _ => Map::new() };
    let num = |v: &Map<String, Value>, k: &str| -> Option<f64> {
        let x = v.get(k)?;
        if matches!(x, Value::Null) || x.as_str() == Some("") { return None }
        let n = to_number(x);
        if n.is_finite() && n > 0.0 { Some(n) } else { None }
    };
    // derived fields exist only when what they need was typed
    if let (Some(ng), Some(bp)) = (num(&v, "ng"), num(&v, "bp")) {
        v.insert("pmol_from_ng".into(), Value::String(fmt(ds_dna_pmol(ng, bp))));
        v.insert("copies".into(), Value::String(fmt(ds_dna_pmol(ng, bp) * 1e-12 * AVOGADRO)));
    }
    if let (Some(vng), Some(bp)) = (num(&v, "vector_ng"), num(&v, "bp")) { v.insert("vector_pmol".into(), Value::String(fmt(ds_dna_pmol(vng, bp)))); }
    if let (Some(vng), Some(bp), Some(ratio), Some(ibp)) = (num(&v, "vector_ng"), num(&v, "bp"), num(&v, "ratio"), num(&v, "insert_bp")) {
        let pm = ds_dna_pmol(vng, bp) * ratio;
        v.insert("insert_pmol".into(), Value::String(fmt(pm)));
        v.insert("insert_ng".into(), Value::String(fmt(ds_dna_ng(pm, ibp))));
    }
    if let Some(f) = v.get("ng_per_pmol").and_then(|x| x.as_f64()) { v.insert("ng_per_pmol".into(), Value::String(fmt(f))); }
    let fill = |s: &str| -> Result<String, ProtocolError> {
        let ch: Vec<char> = s.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < ch.len() {
            if ch[i] == '{' {
                let mut j = i + 1;
                while j < ch.len() && (ch[j].is_ascii_lowercase() || ch[j] == '_') { j += 1 }
                if j > i + 1 && j < ch.len() && ch[j] == '}' {
                    let k: String = ch[i + 1..j].iter().collect();
                    match v.get(&k) {
                        None | Some(Value::Null) => return Err(ProtocolError { code: "MISSING_FIELD", message: format!("The card needs \"{k}\" and it has no value."), field: Some(k) }),
                        Some(Value::String(t)) if t.is_empty() => return Err(ProtocolError { code: "MISSING_FIELD", message: format!("The card needs \"{k}\" and it has no value."), field: Some(k) }),
                        Some(x) => out.push_str(&js_str(x)),
                    }
                    i = j + 1;
                    continue;
                }
            }
            out.push(ch[i]);
            i += 1;
        }
        Ok(out)
    };
    let title = fill(card["title"].as_str().unwrap_or(""))?;
    let mut lines = vec![];
    for s in card["steps"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) { lines.push(fill(s.as_str().unwrap_or(""))?) }
    let text = format!("{title}\n{}", lines.iter().enumerate().map(|(i, l)| format!("{}. {l}", i + 1)).collect::<Vec<_>>().join("\n"));
    Ok(Rendered { title, lines, text })
}


// The two amounts are `calc`'s; every caller passes a length above zero, so the error case (which the JS throws) cannot arise.
fn ds_dna_pmol(ng: f64, bp: f64) -> f64 { crate::calc::ds_dna_pmol(ng, bp, None).unwrap_or(f64::NAN) }
fn ds_dna_ng(pmol: f64, bp: f64) -> f64 { crate::calc::ds_dna_ng(pmol, bp, None).unwrap_or(f64::NAN) }
