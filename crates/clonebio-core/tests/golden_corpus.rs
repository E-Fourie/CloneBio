//! Acceptance: the committed golden corpus (`crates/clonebio-core/tests/corpus/golden`, pinned by the JavaScript project and checked by
//! SHA-256 in its manifest) must come out of the Rust readers and digester unchanged. The expected files here are
//! the project's own, not fixtures generated for this crate.

use clonebio_core::{digest, formats, sha256};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn golden() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/golden") }
fn read_json(p: &std::path::Path) -> Value { serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap() }

fn sorted(m: &Map<String, Value>) -> Value {
    Value::Object(m.iter().collect::<BTreeMap<_, _>>().into_iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn feature_summary(f: &Value) -> Value {
    let locs: Vec<Value> = f["locations"].as_array().map(|a| a.iter().map(|l| json!([l["from"], l["to"], l["strand"]])).collect()).unwrap_or_default();
    let q = f["qualifiers"].as_object().map(sorted).unwrap_or_else(|| json!({}));
    json!({ "type": f["type"], "strand": f["strand"], "locations": locs, "qualifiers": q })
}

fn doc_summary(d: &Value) -> Value {
    let seq = d["seq"].as_str().unwrap();
    json!({
        "name": d["name"], "molecule": d["molecule"], "circular": d["circular"].as_bool().unwrap_or(false),
        "length": seq.len(), "seqSha256": sha256::sha256_hex(seq.as_bytes()),
        "features": d["features"].as_array().map(|a| a.iter().map(feature_summary).collect::<Vec<_>>()).unwrap_or_default(),
    })
}

#[test]
fn golden_corpus_matches() {
    let g = golden();
    let manifest = read_json(&g.join("manifest.json"));
    let (mut parses, mut digests) = (0, 0);
    for e in manifest["entries"].as_array().unwrap() {
        let id = e["id"].as_str().unwrap();
        let rel = e["path"].as_str().unwrap();
        let bytes = std::fs::read(g.join(rel)).unwrap();
        let file_name = rel.rsplit('/').next().unwrap();
        let parsed = formats::parse(file_name, &bytes, None);
        for ex in e["expected"].as_array().unwrap() {
            let want = read_json(&g.join(ex.as_str().unwrap()));
            let what = ex.as_str().unwrap().rsplit('/').next().unwrap().trim_end_matches(".json");
            if what.ends_with(".parse") {
                let got = match &parsed {
                    Ok(p) => {
                        let v = serde_json::to_value(p).unwrap();
                        json!({ "format": v["format"], "records": v["docs"].as_array().unwrap().iter().map(doc_summary).collect::<Vec<_>>() })
                    }
                    Err(m) => json!({ "error": m }),
                };
                assert_eq!(got, want, "{id}: parse");
                parses += 1;
            } else {
                let names: Vec<String> = want["enzymes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect();
                let doc = serde_json::to_value(&parsed.as_ref().unwrap().docs[0]).unwrap();
                let r = digest::digest(doc["seq"].as_str().unwrap(), doc["circular"].as_bool().unwrap_or(false), &names, digest::DigestOpts::default());
                let got = json!({
                    "enzymes": names,
                    "cuts": r.cuts.iter().map(|c| c.pos).collect::<Vec<_>>(),
                    "fragments": r.fragments.iter().map(|f| f.length).collect::<Vec<_>>(),
                    "notes": r.notes, "unknown": r.unknown,
                });
                assert_eq!(sorted(got.as_object().unwrap()), sorted(want.as_object().unwrap()), "{id}: {what}");
                digests += 1;
            }
        }
    }
    println!("golden corpus: {parses} parse files and {digests} digest files match");
    assert_eq!((parses, digests), (24, 3), "the corpus changed: update this count on purpose");
}
