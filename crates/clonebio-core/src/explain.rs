//! Plain-language explanations of a digest and of a cloning construct, by fixed rules. No model, no network, no guessing.
//! Port of `main:app/js/core/explain.js`.
//!
//! Every sentence is a fixed template filled from the computed result. Each number in a sentence is written together with the path to where it
//! lives in `{ doc, result }` (or `{ spec, result }`); the writer reads the value from that path itself and gives an error if it ever disagrees.
//! A claim the result cannot support is not made: a sentence about overhangs is written only when the result holds the overhang.
//! The context is JSON (the digest or cloning result serialised), because the paths read it by name.

use crate::scene::{js_num, js_sort, js_str};
use serde::Serialize;
use serde_json::Value;

/// What the rules cover.
pub const RULES: [&str; 2] = [
    "digest: one sentence on the sequence (length, shape); one per enzyme (how many sites); the fragments with their sizes, largest first; the kind and length of overhang each enzyme leaves; a pointer to the notes; any enzyme names not known",
    "construct: the enzymes used on the vector and on the insert; the pieces each made and which were used; whether the ends allow the insert to go in one direction or both; whether the vector can close on itself; the number and length of the products",
];

/// A number written into a sentence, with the path it was read from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Number { pub value: f64, pub path: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sentence { pub text: String, pub numbers: Vec<Number>, pub names: Vec<String> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Explanation { pub sentences: Vec<Sentence>, pub text: String }

/// Reads a path like `result.fragments[2].length` from the context (`None` where JavaScript gives undefined).
pub fn resolve(ctx: &Value, path: &str) -> Option<Value> {
    let mut cur = ctx.clone();
    for part in path.split(['.', '[', ']']).filter(|p| !p.is_empty()) {
        if cur.is_null() { return None }
        cur = match &cur {
            Value::Object(o) => o.get(part)?.clone(),
            Value::Array(a) => if part == "length" { Value::from(a.len()) } else { a.get(part.parse::<usize>().ok()?)?.clone() },
            Value::String(s) => if part == "length" { Value::from(s.encode_utf16().count()) } else { let i: usize = part.parse().ok()?; Value::String(String::from_utf16_lossy(&[*s.encode_utf16().collect::<Vec<_>>().get(i)?])) },
            _ => return None,
        };
    }
    Some(cur)
}

/// A piece of a sentence: fixed text, a number read from a path, or a name copied from the input.
enum Part { T(String), N(String), Name(String) }

fn t(s: &str) -> Part { Part::T(s.to_string()) }
fn n(s: String) -> Part { Part::N(s) }
fn name(v: &Value) -> Part { Part::Name(js_str(v)) }
fn nm(s: &str) -> Part { Part::Name(s.to_string()) }

fn sentence(ctx: &Value, parts: Vec<Part>) -> Result<Sentence, String> {
    let (mut text, mut numbers, mut names) = (String::new(), vec![], vec![]);
    for p in parts {
        match p {
            Part::T(s) => text.push_str(&s),
            Part::N(path) => {
                let v = resolve(ctx, &path).and_then(|v| if let Value::Number(x) = v { x.as_f64() } else { None });
                match v {
                    Some(x) if x.is_finite() && x >= 0.0 && x.fract() == 0.0 => { numbers.push(Number { value: x, path }); text.push_str(&js_num(x)) }
                    _ => return Err(format!("The explanation cannot use {path}: it is not a whole number in the result.")),
                }
            }
            Part::Name(s) => { names.push(s.clone()); text.push_str(&s) }
        }
    }
    Ok(Sentence { text, numbers, names })
}

fn plural(k: f64, one: &str, many: &str) -> String { if k == 1.0 { one.to_string() } else { many.to_string() } }
fn truthy(v: &Value) -> bool { match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(x) => x.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()), Value::String(s) => !s.is_empty(), _ => true } }
fn or_str(v: &Value, d: &str) -> Part { if truthy(v) { name(v) } else { nm(d) } }
fn list(v: &Value) -> Vec<Value> { v.as_array().cloned().unwrap_or_default() }
fn num(v: &Value) -> f64 { v.as_f64().unwrap_or(f64::NAN) }

fn join_list(items: Vec<Vec<Part>>) -> Vec<Part> {
    let count = items.len();
    let mut out = vec![];
    for (i, it) in items.into_iter().enumerate() {
        if i > 0 { out.push(t(if i == count - 1 { " and " } else { ", " })) }
        out.extend(it);
    }
    out
}

fn finish(sentences: Vec<Sentence>) -> Explanation {
    let text = sentences.iter().map(|s| s.text.clone()).collect::<Vec<_>>().join(" ");
    Explanation { sentences, text }
}

/// Explains a digest. `ctx` is `{ doc, result }` with `result` the digest result as JSON.
pub fn explain_digest(ctx: &Value) -> Result<Explanation, String> {
    let (doc, result) = (&ctx["doc"], &ctx["result"]);
    let mut out = vec![];
    let s = |parts: Vec<Part>, out: &mut Vec<Sentence>| -> Result<(), String> { out.push(sentence(ctx, parts)?); Ok(()) };
    let bp = |path: String| vec![n(path), t(" bp")];
    s(vec![t("\""), or_str(&doc["name"], "The sequence"), t("\" is "), n("doc.seq.length".into()), t(" bp long and "), t(if truthy(&result["circular"]) { "circular (a ring)" } else { "linear" }), t(".")], &mut out)?;
    for (i, e) in list(&result["perEnzyme"]).iter().enumerate() {
        let k = num(&e["sites"]);
        let p = format!("result.perEnzyme[{i}].sites");
        if k == 0.0 { s(vec![name(&e["name"]), t(" has no site in this sequence, so it does not cut it.")], &mut out)? }
        else { s(vec![name(&e["name"]), t(" cuts at "), n(p), t(" "), Part::T(plural(k, "site", "sites")), t(".")], &mut out)? }
    }
    let unknown = list(&result["unknown"]);
    if !unknown.is_empty() { s(vec![t("These enzyme names are not in the list, so they were left out: "), Part::Name(unknown.iter().map(js_str).collect::<Vec<_>>().join(", ")), t(".")], &mut out)? }
    let fr = list(&result["fragments"]);
    let cuts = list(&result["cuts"]);
    if cuts.is_empty() {
        s(vec![t("Nothing cuts, so the sequence stays whole at "), n("result.fragments[0].length".into()), t(" bp.")], &mut out)?;
    } else {
        let mut order: Vec<usize> = (0..fr.len()).collect();
        js_sort(&mut order, |a, b| num(&fr[*b]["length"]) - num(&fr[*a]["length"]));
        if truthy(&result["circular"]) && cuts.len() == 1 {
            let mut parts = vec![t("One cut opens the ring into a single straight piece as long as the whole ring, ")];
            parts.extend(bp("result.fragments[0].length".into()));
            parts.push(t("."));
            s(parts, &mut out)?;
        } else {
            let items: Vec<Vec<Part>> = order.iter().take(12).map(|i| bp(format!("result.fragments[{i}].length"))).collect();
            let mut parts = vec![n("result.fragments.length".into()), t(" "), Part::T(plural(fr.len() as f64, "fragment", "fragments")), t(if truthy(&result["partial"]) { " are possible if some sites are left uncut" } else { " result" }), t(": ")];
            parts.extend(join_list(items));
            parts.push(t(if order.len() > 12 { " (the largest 12 are listed)" } else { "" }));
            parts.push(t(". On a gel the largest runs slowest."));
            s(parts, &mut out)?;
        }
        // the overhang each enzyme leaves, read from the first fragment end that carries it
        for e in list(&result["perEnzyme"]) {
            if !truthy(&e["sites"]) { continue }
            let mut found: Option<(String, Value)> = None;
            for (i, f) in fr.iter().enumerate() {
                if found.is_some() { break }
                for side in ["leftEnd", "rightEnd"] {
                    let enzyme = if side == "leftEnd" { &f["leftEnzyme"] } else { &f["rightEnzyme"] };
                    if truthy(&f[side]) && enzyme == &e["name"] { found = Some((format!("result.fragments[{i}].{side}"), f[side].clone())); break }
                }
            }
            let Some((path, end)) = found else { continue };
            if end["nt"].as_f64() == Some(0.0) {
                s(vec![name(&e["name"]), t(" cuts straight through both strands, leaving blunt ends.")], &mut out)?;
            } else {
                let nt = num(&end["nt"]);
                s(vec![name(&e["name"]), t(" leaves a "), t(if end["kind"] == "5'" { "5' overhang" } else { "3' overhang" }), t(" of "), n(format!("{path}.nt")), t(" "), Part::T(plural(nt, "base", "bases")), t(", "), name(&end["bases"]), t("; ends with the same overhang can be joined by ligase.")], &mut out)?;
            }
        }
    }
    let notes = list(&result["notes"]);
    if !notes.is_empty() {
        s(vec![t("The digest also gives "), n("result.notes.length".into()), t(" "), Part::T(plural(notes.len() as f64, "note", "notes")), t(" (for example about methylation); read them with the fragments.")], &mut out)?;
    }
    Ok(finish(out))
}

/// Explains a restriction-cloning construct. `ctx` is `{ spec, result }` with `result` the result of `cloning.restrictionClone(spec)` as JSON.
pub fn explain_construct(ctx: &Value) -> Result<Explanation, String> {
    let (spec, result) = (&ctx["spec"], &ctx["result"]);
    let mut out: Vec<Sentence> = vec![];
    let s = |parts: Vec<Part>, out: &mut Vec<Sentence>| -> Result<(), String> { out.push(sentence(ctx, parts)?); Ok(()) };
    let join = |v: &Value, sep: &str| list(v).iter().map(js_str).collect::<Vec<_>>().join(sep);
    let vname = or_str(&spec["vector"]["doc"]["name"], "the vector");
    let iname = or_str(&spec["insert"]["doc"]["name"], "the insert");
    s(vec![t("The vector \""), vname, t("\" is cut with "), Part::Name(join(&spec["vector"]["enzymes"], " and ")), t(" and the insert \""), iname, t("\" with "), Part::Name(join(&spec["insert"]["enzymes"], " and ")), t(".")], &mut out)?;
    if !list(&result["unknown"]).is_empty() { s(vec![t("These enzyme names are not in the list, so they were left out: "), Part::Name(join(&result["unknown"], ", ")), t(".")], &mut out)? }
    let vf = list(&result["vectorFragments"]);
    if !vf.is_empty() {
        s(vec![t("The vector gives "), n("result.vectorFragments.length".into()), t(" "), Part::T(plural(vf.len() as f64, "piece", "pieces")), t("; the piece used is "), n(format!("result.vectorFragments[{}].top.length", result.get("vectorPick").map_or("undefined".to_string(), js_str))), t(" bases long.")], &mut out)?;
    } else { s(vec![t("The vector gives no pieces with these enzymes.")], &mut out)? }
    let inf = list(&result["insertFragments"]);
    if !inf.is_empty() {
        s(vec![t("The insert gives "), n("result.insertFragments.length".into()), t(" "), Part::T(plural(inf.len() as f64, "piece", "pieces")), t("; the piece used is "), n(format!("result.insertFragments[{}].top.length", result.get("insertPick").map_or("undefined".to_string(), js_str))), t(" bases long.")], &mut out)?;
    } else { s(vec![t("The insert gives no pieces with these enzymes.")], &mut out)? }
    let products = list(&result["products"]);
    if products.is_empty() {
        s(vec![t("These two pieces cannot be joined, because their ends do not match, so no construct is made.")], &mut out)?;
    } else {
        let items: Vec<Vec<Part>> = products.iter().enumerate().map(|(i, p)| vec![n(format!("result.products[{i}].seq.length")), t(" bp (insert "), t(if p["orientation"] == "reverse" { "reversed" } else { "forward" }), t(")")]).collect();
        let mut parts = vec![n("result.products.length".into()), t(" "), Part::T(plural(products.len() as f64, "construct is", "constructs are")), t(" possible: ")];
        parts.extend(join_list(items));
        parts.push(t("."));
        s(parts, &mut out)?;
        s(vec![t(if truthy(&result["directional"]) { "Only one direction of the insert fits the ends of the vector, so it goes in one way." } else if products.len() > 1 { "The insert can go in either direction, so expect both products." } else { "Only one direction of the insert fits." })], &mut out)?;
        if truthy(&result["selfLigation"]) { s(vec![t("The vector's own two ends match, so it can close up again without the insert; treating it with phosphatase before ligation reduces this.")], &mut out)? }
    }
    Ok(finish(out))
}
