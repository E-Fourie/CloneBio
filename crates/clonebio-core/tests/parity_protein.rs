//! The protein group must give exactly what the JavaScript gives. Fixtures come from `node d415f88:scripts/rust-parity-gen.js`
//! (`d415f88:scripts/parity/protein.js`): each is a list of calls { fn, args, out | err } recorded from the real modules.
//!
//! Numbers are compared as numbers (JSON has no integer/float split, so 5 and 5.0 are equal) and exactly, except where `TOL` says
//! otherwise: see the comment there.
mod common;

use clonebio_core::{aacodes, codon, codonalign, gencode, protein, protein_calc as kc, protein_charge as hc, protein_heuristics as he, protein_import as pi, proteolysis as pl};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

/// Allowed relative difference for the floating point results that go through `pow`, `sin`, `cos`, `exp`, `ln` or `log2`.
/// JavaScript (V8) and Rust call different maths libraries for those, which may differ in the last bit; everything else (sums,
/// products, division) is the same operations in the same order and must match exactly. 0 would demand bit-exactness.
const TOL: f64 = 1e-12;

fn same(a: &Value, b: &Value, tol: f64) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            x == y || (tol > 0.0 && (x - y).abs() <= tol * x.abs().max(y.abs()).max(1e-300))
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q, tol)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w, tol))),
        _ => a == b,
    }
}

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}

/// Puts the long strings back where the fixture wrote `{"$": index}`.
fn resolve(v: &Value, strs: &[Value]) -> Value {
    match v {
        Value::Object(o) if o.len() == 1 && o.contains_key("$") => strs[o["$"].as_u64().unwrap() as usize].clone(),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), resolve(x, strs))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(|x| resolve(x, strs)).collect()),
        _ => v.clone(),
    }
}

fn num(x: f64) -> Value { json!(x) }
fn st(v: &Value) -> String { v.as_str().unwrap().to_string() }
fn ser<T: serde::Serialize>(t: T) -> Value { serde_json::to_value(t).unwrap() }
fn opts<T: DeserializeOwned + Default>(v: &Value) -> T { if v.is_null() { T::default() } else { serde_json::from_value(v.clone()).unwrap() } }
fn res<T: serde::Serialize>(r: Result<T, String>) -> Result<Value, String> { r.map(ser) }

/// Replays every call of a fixture through `f`; collects the differences and fails once, listing them.
fn replay(file: &str, tol: f64, f: impl Fn(&str, &Value, &Value) -> Result<Value, String>) {
    let fx = fixture(file);
    let strs = fx["s"].as_array().unwrap().clone();
    let mut bad: Vec<String> = Vec::new();
    let mut n = 0;
    for c in fx["calls"].as_array().unwrap() {
        n += 1;
        let (name, args) = (c["fn"].as_str().unwrap(), resolve(&c["args"], &strs));
        let got = f(name, &args, c);
        let ok = match (&got, c.get("err")) {
            (Err(m), Some(e)) => e.as_str() == Some(m),
            (Ok(v), None) => same(v, &c["out"], tol),
            _ => false,
        };
        if !ok && bad.len() < 12 {
            let (g, w) = (format!("{got:?}"), format!("{}", c.get("err").unwrap_or(&c["out"])));
            let cut = |s: String| if s.len() > 400 { format!("{}...", &s[..400]) } else { s };
            bad.push(format!("{name} {}\n  rust: {}\n  js:   {}", cut(args.to_string()), cut(g), cut(w)));
        }
        if !ok && bad.len() >= 12 { break }
    }
    assert!(bad.is_empty(), "{file}: differences (after {n} calls):\n{}", bad.join("\n"));
}

fn disulfides(v: &Value) -> kc::Disulfides {
    match v.get("disulfides") { Some(Value::String(s)) if s == "all" => kc::Disulfides::All, Some(Value::Number(n)) => kc::Disulfides::Count(n.as_f64().unwrap()), _ => kc::Disulfides::None }
}
fn dis_f(v: &Value) -> f64 { v.get("disulfides").and_then(|d| d.as_f64()).unwrap_or(0.0) }

#[test]
fn protein_matches_js() {
    replay("parity-protein.json", TOL, |name, a, _| {
        let text = || st(&a["text"]);
        let seq = || st(&a["seq"]);
        Ok(match name {
            "clean" => ser(protein::clean(&text())),
            "properties" => ser(protein::properties(&text())),
            "counts" => ser(protein::counts(&seq())),
            "molecularWeight" => num(protein::molecular_weight(&seq(), a["mono"].as_bool().unwrap())),
            "charge" => num(protein::charge(&seq(), a["pH"].as_f64().unwrap())),
            "isoelectricPoint" => num(protein::isoelectric_point(&seq())),
            "extinction" => ser(protein::extinction(&seq())),
            "gravy" => num(protein::gravy(&seq())),
            "instability" => num(protein::instability(&seq())),
            "aliphatic" => num(protein::aliphatic(&seq())),
            "hydropathy" => ser(protein::hydropathy(&seq(), a["window"].as_u64().unwrap() as u32)),
            "k.extinction" => ser(kc::extinction(&text(), disulfides(&a["opts"]))),
            "k.indices" => ser(kc::indices(&text(), a["opts"]["window"].as_u64().map(|w| w as u32))),
            "k.wheel" => ser(kc::wheel(&text(), &opts(&a["opts"]))),
            "k.moment" => ser(kc::moment(&text(), &opts(&a["opts"]))),
            "k.momentScan" => ser(kc::moment_scan(&text(), &opts(&a["opts"]))),
            "k.concentration" => ser(kc::concentration(&opts(&a["o"]))),
            "k.absorbanceFor" => num(kc::absorbance_for(&opts(&a["o"]))),
            "h.sets" => ser(hc::sets()),
            "h.charge" => num(hc::charge(&text(), a["pH"].as_f64().unwrap(), hc::find(a["set"].as_str().unwrap()), dis_f(&a["opts"]))),
            "h.isoelectricPoint" => num(hc::isoelectric_point(&text(), hc::find(a["set"].as_str().unwrap()), dis_f(&a["opts"]))),
            "h.piRange" => ser(hc::pi_range(&text(), &opts(&a["opts"]))),
            "h.curve" => ser(hc::curve(&text(), &opts(&a["opts"]))),
            other => panic!("unknown call {other}"),
        })
    });
}

#[test]
fn proteolysis_matches_js() {
    replay("parity-proteolysis.json", TOL, |name, a, _| {
        let text = || st(&a["text"]);
        match name {
            "proteases" => Ok(ser(pl::proteases())),
            "modifications" => Ok(ser(pl::modifications())),
            "composition" => Ok(ser(pl::composition(&text()))),
            "sites" => res(pl::sites(&text(), &st(&a["id"]), a["opts"]["ignoreProline"].as_bool().unwrap_or(false))),
            "digest" => res(pl::digest(&text(), &st(&a["id"]), &opts(&a["opts"]))),
            "intactMass" => Ok(ser(pl::intact_mass(&text(), &opts(&a["opts"])))),
            "mass" => Ok(num(pl::mass(&serde_json::from_value(a["f"].clone()).unwrap(), &st(&a["kind"])))),
            "formulaText" => Ok(json!(pl::formula_text(&serde_json::from_value(a["f"].clone()).unwrap()))),
            "mz" => Ok(num(pl::mz(a["mono"].as_f64().unwrap(), a["z"].as_f64().unwrap()))),
            other => panic!("unknown call {other}"),
        }
    });
}

#[test]
fn heuristics_match_js() {
    replay("parity-protein-heur.json", TOL, |name, a, _| {
        let text = st(&a["text"]);
        match name {
            "lowComplexity" => res(he::low_complexity(&text, &opts(&a["opts"]))),
            "coiledCoil" => res(he::coiled_coil(&text, &opts(&a["opts"]))),
            "disorder" => res(he::disorder(&text, &opts(&a["opts"]))),
            "modifications" => Ok(ser(he::modifications(&text))),
            other => panic!("unknown call {other}"),
        }
    });
}

#[test]
fn aacodes_gencode_match_js() {
    let docs = fixture("parity-gencode-docs.json");
    let docs: Vec<String> = docs.as_array().unwrap().iter().map(|d| st(&d["seq"])).collect();
    replay("parity-gencode.json", TOL, |name, a, _| {
        let tbl = || a["table"].as_i64().unwrap();
        let codon = || st(&a["codon"]);
        let sep = a["opts"]["sep"].as_str().unwrap_or("");
        let gopts = |o: &Value| gencode::TranslateOpts {
            table: o["table"].as_i64().unwrap_or(1), frame: o["frame"].as_u64().unwrap_or(0) as usize, to_stop: o["toStop"].as_bool().unwrap_or(false),
        };
        let feat = || -> gencode::Feature { serde_json::from_value(a["f"].clone()).unwrap() };
        match name {
            "toThree" => Ok(json!(aacodes::to_three(&st(&a["seq"]), sep))),
            "toOne" => Ok(json!(aacodes::to_one(&st(&a["text"])))),
            "aa.translate" => Ok(json!(aacodes::translate(&st(&a["seq"]), a["frame"].as_u64().unwrap() as usize))),
            "g.list" => Ok(ser(gencode::list())),
            "g.get" => res(gencode::get(a["id"].as_i64().unwrap()).cloned()),
            "g.allCodons" => {
                let mut cods = Vec::new();
                for x in "TCAG".chars() { for y in "TCAG".chars() { for z in "TCAG".chars() { cods.push(format!("{x}{y}{z}")) } } }
                let t = tbl();
                let mut o = json!({ "aa": [], "start": [], "stop": [] });
                for c in &cods {
                    o["aa"].as_array_mut().unwrap().push(json!(gencode::codon_aa(c, t)?.to_string()));
                    o["start"].as_array_mut().unwrap().push(json!(gencode::is_start(c, t)?));
                    o["stop"].as_array_mut().unwrap().push(json!(gencode::is_stop(c, t)?));
                }
                Ok(o)
            }
            "g.codonAa" => gencode::codon_aa(&codon(), tbl()).map(|c| json!(c.to_string())),
            "g.isStart" => gencode::is_start(&codon(), tbl()).map(|b| json!(b)),
            "g.isStop" => gencode::is_stop(&codon(), tbl()).map(|b| json!(b)),
            "g.translate" => gencode::translate(&st(&a["seq"]), &gopts(&a["opts"])).map(|s| json!(s)),
            "g.cdsSequence" => Ok(ser(gencode::cds_sequence(&docs[a["doc"].as_u64().unwrap() as usize], &feat()))),
            "g.translateCds" => res(gencode::translate_cds(&docs[a["doc"].as_u64().unwrap() as usize], &feat(), a["opts"]["table"].as_i64())),
            "g.cdsToGenomic" => {
                let cds = gencode::cds_sequence(&docs[a["doc"].as_u64().unwrap() as usize], &feat());
                Ok(ser(gencode::cds_to_genomic(&cds, a["offset"].as_i64().unwrap())))
            }
            other => panic!("unknown call {other}"),
        }
    });
}

#[test]
fn codon_matches_js() {
    replay("parity-codon.json", TOL, |name, a, _| match name {
        "c.list" => Ok(ser(codon::list())),
        "c.table" => res(codon::table(&st(&a["id"])).cloned()),
        "c.AA_OF" => Ok(ser(codon::aa_of())),
        "c.cai" => res(codon::cai(&st(&a["seq"]), &st(&a["id"]))),
        "c.usage" => Ok(ser(codon::usage(&st(&a["seq"])))),
        "c.gc" => Ok(num(codon::gc(&st(&a["s"])))),
        "c.backTranslate" => res(codon::back_translate(&st(&a["protein"]), &opts(&a["opts"]))),
        other => panic!("unknown call {other}"),
    });
}

#[test]
fn codonalign_matches_js() {
    replay("parity-codonalign.json", 0.0, |name, a, _| match name {
        "codonAlign" => {
            let seqs: Vec<String> = a["seqs"].as_array().unwrap().iter().map(st).collect();
            res(codonalign::codon_align(&seqs, &opts(&a["opts"])))
        }
        "thread" => {
            let rows: Vec<String> = a["rows"].as_array().unwrap().iter().map(st).collect();
            let coding: Vec<String> = a["coding"].as_array().unwrap().iter().map(st).collect();
            res(codonalign::thread(&rows, &coding))
        }
        other => panic!("unknown call {other}"),
    });
}

#[test]
fn protein_import_matches_js() {
    replay("parity-protein-import.json", 0.0, |name, a, _c| match name {
        "checkAccession" => Ok(ser(pi::check_accession(&st(&a["text"])))),
        "buildRequest" => res(pi::build_request(&st(&a["accession"]))),
        "parseRecord" => {
            res(pi::parse_record(&st(&a["text"]), &opts(&a["ctx"])))
        }
        other => panic!("unknown call {other}"),
    });
}

// Values the existing JavaScript tests pin (main:test/protein.test.js, proteolysis.test.js, gencode.test.js), kept as plain checks.
#[test]
fn pinned_values() {
    // human beta-globin mass and the monoisotopic mass of a short peptide are exercised across the fixtures; these are direct reads
    assert_eq!(aacodes::to_three("MAG*", ""), "MetAlaGlyTer");
    assert_eq!(aacodes::to_one("MetAlaGlyTer"), "MAG*");
    assert_eq!(gencode::codon_aa("TGA", 2).unwrap(), 'W');
    assert_eq!(gencode::get(7).unwrap_err(), "There is no genetic code table 7 here. Tables 1 to 6, 9 to 16 and 21 to 25 are available.");
    assert_eq!(protein::molecular_weight("", false), 0.0);
    assert!(protein::isoelectric_point("").is_nan());
    let s = pl::sites("AAKPAARAA", "trypsin", false).unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].blocked, Some(true));
    assert_eq!(pi::check_accession("np_000509.1").kind, Some("RefSeq protein"));
}
