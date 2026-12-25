//! The cloning group (enzymelists, gel, ladders, sizecal, ...) must give exactly what the JavaScript gives.
//! Fixtures come from `node d415f88:scripts/rust-parity-gen.js` (d415f88:scripts/parity/cloning.js).
//!
//! Comparison is on `serde_json::Value`, with numbers compared as numbers (so 3 and 3.0 agree). Where a case uses
//! `ln`, `exp`, `tanh` or `log10`, the JS engine and the system maths library may differ in the last digit, so those
//! comparisons carry an explicit relative tolerance (`REL`); everything else is exact (tolerance 0).
mod common;

use clonebio_core::{enzymelists, gel, ladders, sizecal};
use serde_json::{json, Value};

pub fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}

/// Relative tolerance for results that go through a transcendental function (1e-12 is a few units in the last place).
pub const REL: f64 = 1e-12;

/// Do two JSON values agree? Numbers within `tol` (relative to the larger, floor 1e-300 absolute), everything else exactly.
pub fn same(a: &Value, b: &Value, tol: f64) -> Result<(), String> {
    fn go(a: &Value, b: &Value, tol: f64, path: &mut String) -> Result<(), String> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                if x == y || (x.is_nan() && y.is_nan()) { return Ok(()) }
                let scale = x.abs().max(y.abs());
                if tol > 0.0 && (x - y).abs() <= tol * scale { return Ok(()) }
                Err(format!("{path}: {x:?} != {y:?}"))
            }
            (Value::Array(x), Value::Array(y)) => {
                if x.len() != y.len() { return Err(format!("{path}: array length {} != {}", x.len(), y.len())) }
                for (i, (p, q)) in x.iter().zip(y).enumerate() {
                    let l = path.len(); path.push_str(&format!("[{i}]"));
                    go(p, q, tol, path)?; path.truncate(l);
                }
                Ok(())
            }
            (Value::Object(x), Value::Object(y)) => {
                for k in x.keys() { if !y.contains_key(k) { return Err(format!("{path}: key {k:?} only in left")) } }
                for k in y.keys() { if !x.contains_key(k) { return Err(format!("{path}: key {k:?} only in right")) } }
                for (k, p) in x {
                    let l = path.len(); path.push_str(&format!(".{k}"));
                    go(p, &y[k], tol, path)?; path.truncate(l);
                }
                Ok(())
            }
            _ => if a == b { Ok(()) } else { Err(format!("{path}: {a} != {b}")) },
        }
    }
    go(a, b, tol, &mut String::new())
}

pub fn check(got: &Value, want: &Value, tol: f64, what: &str) {
    if let Err(e) = same(got, want, tol) { panic!("{what}: {e}\n  got:  {}\n  want: {}", short(got), short(want)) }
}

fn short(v: &Value) -> String { let s = v.to_string(); if s.len() > 600 { format!("{}...", &s[..600]) } else { s } }

fn strs(v: &Value) -> Vec<String> { v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect() }
fn nums(v: &Value) -> Vec<f64> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect() }
fn opt_str(v: &Value) -> Option<&str> { v.as_str() }
fn opt_f64(v: &Value) -> Option<f64> { v.as_f64() }

// ── Math functions ──────────────────────────────────────────

fn decode(v: &Value) -> f64 {
    match v { Value::String(s) => match s.as_str() { "NaN" => f64::NAN, "Infinity" => f64::INFINITY, _ => f64::NEG_INFINITY }, v => v.as_f64().unwrap() }
}

#[test]
fn ln_exp_log10_are_bit_exact_with_v8() {
    let f = fixture("parity-cloning-math.json");
    for (name, func) in [("ln", gel::js_ln as fn(f64) -> f64), ("exp", gel::js_exp), ("log10", gel::js_log10)] {
        let mut bad = Vec::new();
        for c in f[name].as_array().unwrap() {
            let (x, want) = (c[0].as_f64().unwrap(), decode(&c[1]));
            let got = func(x);
            if got.to_bits() != want.to_bits() && !(got.is_nan() && want.is_nan()) { bad.push((x, got, want)) }
        }
        assert!(bad.is_empty(), "{name}: {} of {} differ, first {:?}", bad.len(), f[name].as_array().unwrap().len(), &bad[..bad.len().min(3)]);
    }
    // tanh is not ported (it needs expm1): the system one may differ in the last digits, so it gets a stated tolerance
    for c in f["tanh"].as_array().unwrap() {
        let (x, want) = (c[0].as_f64().unwrap(), decode(&c[1]));
        assert!((x.tanh() - want).abs() <= 4e-16 * want.abs().max(1e-300) + 1e-300, "tanh({x})");
    }
}

// ── enzymelists ─────────────────────────────────────────────

#[test]
fn enzymelists_match_js() {
    let f = fixture("parity-cloning-enzymelists.json");
    let builtin: Vec<Vec<String>> = enzymelists::BUILTIN.iter().map(|(a, b)| vec![a.to_string(), b.to_string()]).collect();
    check(&json!(builtin), &f["builtin"], 0.0, "BUILTIN");
    check(&json!(enzymelists::GG), &f["gg"], 0.0, "GG");
    for (i, c) in f["parse"].as_array().unwrap().iter().enumerate() {
        let got = serde_json::to_value(enzymelists::parse(opt_str(&c["text"]))).unwrap();
        check(&got, &c["expected"], 0.0, &format!("parse case {i} {:?}", c["text"]));
    }
    for (i, c) in f["options"].as_array().unwrap().iter().enumerate() {
        let hidden = if c["hidden"].is_null() { vec![] } else { strs(&c["hidden"]) };
        let custom: Vec<enzymelists::CustomList> = if c["custom"].is_null() { vec![] } else { serde_json::from_value(c["custom"].clone()).unwrap() };
        let got = serde_json::to_value(enzymelists::options(&hidden, &custom).iter().map(|(a, b)| vec![a.clone(), b.clone()]).collect::<Vec<_>>()).unwrap();
        check(&got, &c["expected"], 0.0, &format!("options case {i}"));
    }
}

#[test]
fn common_lab_set_is_the_documented_one() {
    let s = enzymelists::enzyme_sets();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].id, "common-lab");
    assert_eq!(s[0].enzymes.len(), 57);
    assert!(s[0].enzymes.iter().all(|n| clonebio_core::enzymes::by_name(n).is_some()), "every Common Lab Set enzyme is in the catalogue");
}

// ── gel ─────────────────────────────────────────────────────

#[test]
fn gel_matches_js() {
    let f = fixture("parity-cloning-gel.json");
    // the built-in ladders, as drawn in a lane
    for (l, want) in gel::ladders().iter().zip(f["ladders"].as_array().unwrap()) {
        check(&serde_json::to_value(gel::ladder_lane(l)).unwrap(), want, 0.0, &format!("ladder lane {}", l.id));
    }
    assert_eq!(gel::ladders().len(), f["ladders"].as_array().unwrap().len());
    check(&serde_json::to_value(gel::GELS).unwrap(), &f["gels"], 0.0, "GELS");
    assert_eq!((gel::LEAD, gel::TAIL), (f["lead"].as_f64().unwrap(), f["tail"].as_f64().unwrap()));
    for c in f["ladderById"].as_array().unwrap() {
        assert_eq!(gel::ladder_by_id(c["id"].as_str().unwrap_or("undefined")).id, c["expected"].as_str().unwrap(), "ladderById {}", c["id"]);
    }
    for c in f["gelFor"].as_array().unwrap() {
        check(&serde_json::to_value(gel::gel_for(c["percent"].as_f64().unwrap())).unwrap(), &c["expected"], 0.0, "gelFor");
    }
    for (i, c) in f["migration"].as_array().unwrap().iter().enumerate() {
        let got = gel::migration(c["size"].as_f64().unwrap(), c["percent"].as_f64().unwrap());
        check(&json!(got), &c["expected"], REL, &format!("migration case {i} size {} at {}%", c["size"], c["percent"]));
    }
    for (i, c) in f["mergeBands"].as_array().unwrap().iter().enumerate() {
        let items: Vec<gel::BandItem> = serde_json::from_value(c["items"].clone()).unwrap();
        let merged = gel::merge_bands(&items);
        check(&serde_json::to_value(&merged).unwrap(), &c["expected"], 0.0, &format!("mergeBands case {i}"));
        for w in c["withIntensity"].as_array().unwrap() {
            let lit = gel::with_intensity(&merged, opt_f64(&w["floor"]));
            check(&serde_json::to_value(lit).unwrap(), &w["expected"], 0.0, &format!("withIntensity case {i}"));
        }
    }
    check(&serde_json::to_value(gel::with_intensity(&[], None)).unwrap(), &f["withIntensityEmpty"], 0.0, "withIntensity of nothing");
    for (i, c) in f["layout"].as_array().unwrap().iter().enumerate() {
        let lanes: Vec<gel::Lane> = serde_json::from_value(c["lanes"].clone()).unwrap();
        let got = gel::layout(&lanes, c["percent"].as_f64().unwrap(), opt_f64(&c["spread"]));
        check(&serde_json::to_value(got).unwrap(), &c["expected"], REL, &format!("layout case {i}"));
    }
    for c in f["parseSizes"].as_array().unwrap() {
        check(&serde_json::to_value(gel::parse_sizes(opt_str(&c["text"]))).unwrap(), &c["expected"], 0.0, &format!("parseSizes {:?}", c["text"]));
    }
}

#[test]
fn js_helpers_behave_like_javascript() {
    assert_eq!(gel::js_num_str(100.0), "100");
    assert_eq!(gel::js_num_str(1.5), "1.5");
    assert_eq!(gel::js_num_str(1e21), "1e+21");
    assert_eq!(gel::js_num_str(1e-7), "1e-7");
    assert_eq!(gel::js_num_str(0.000001), "0.000001");
    assert_eq!(gel::js_num_str(123456789012345680000.0), "123456789012345680000");
    assert_eq!(gel::js_num_str(-0.5), "-0.5");
    assert_eq!(gel::js_num_str(1.2345e-10), "1.2345e-10");
    assert_eq!(gel::js_round(2.5), 3.0);
    assert_eq!(gel::js_round(-2.5), -2.0);
    assert_eq!(gel::js_round(0.49999999999999994), 0.0);
    assert_eq!(gel::js_slice("abcdef", -2, 100), "ef");
    assert_eq!(gel::js_slice("abcdef", 4, 2), "");
    assert_eq!(gel::js_slice("abcdef", 2, -1), "cde");
    assert!(gel::js_number("1_0").is_nan());
    assert_eq!(gel::js_number("  0x1F "), 31.0);
    assert_eq!(gel::js_number(""), 0.0);
}

// ── ladders ─────────────────────────────────────────────────

#[test]
fn ladders_match_js() {
    let f = fixture("parity-cloning-ladders.json");
    check(&serde_json::to_value(ladders::library()).unwrap(), &f["library"], 0.0, "library");
    for (i, c) in f["problems"].as_array().unwrap().iter().enumerate() {
        check(&json!(ladders::problems(&c["entry"])), &c["expected"], 0.0, &format!("problems case {i}: {}", c["entry"]));
    }
    for (i, c) in f["fromUser"].as_array().unwrap().iter().enumerate() {
        let got = ladders::from_user(opt_str(&c["name"]), opt_str(&c["text"]), opt_str(&c["unit"]));
        check(&serde_json::to_value(got).unwrap(), &c["expected"], 0.0, &format!("fromUser case {i}"));
    }
    for (i, c) in f["nearest"].as_array().unwrap().iter().enumerate() {
        let got = ladders::nearest(c["size"].as_f64().unwrap(), &nums(&c["sizes"]));
        check(&serde_json::to_value(got).unwrap(), &c["expected"], 0.0, &format!("nearest case {i}"));
    }
    for (i, c) in f["assign"].as_array().unwrap().iter().enumerate() {
        let pos = if c["positions"].is_null() { vec![] } else { nums(&c["positions"]) };
        let sizes = if c["sizes"].is_null() { vec![] } else { nums(&c["sizes"]) };
        let max = c["opts"].get("maxCombinations").and_then(|v| v.as_f64());
        let got = serde_json::to_value(ladders::assign(&pos, &sizes, max)).unwrap();
        check(&got, &c["expected"], 0.0, &format!("assign case {i}: {} {}", c["positions"], c["sizes"]));
    }
}

// ── sizecal ─────────────────────────────────────────────────

#[test]
fn sizecal_matches_js() {
    let f = fixture("parity-cloning-sizecal.json");
    for (m, want) in sizecal::MODELS.iter().zip(f["models"].as_array().unwrap()) {
        assert_eq!((m.id, m.label), (want["id"].as_str().unwrap(), want["label"].as_str().unwrap()));
        let got: Vec<u32> = [None, Some(2), Some(3)].iter().map(|d| sizecal::min_markers(m.id, *d)).collect();
        assert_eq!(json!(got), want["min"], "min markers of {}", m.id);
    }
    for (k, v) in f["warnings"].as_object().unwrap() { assert_eq!(sizecal::warning_text(k), v.as_str()); }
    for (i, c) in f["fits"].as_array().unwrap().iter().enumerate() {
        // entries that are not a { rf, size } pair of numbers are dropped by the JS, so they are not passed on here
        let markers: Vec<sizecal::Marker> = c["markers"].as_array().map(|a| a.iter().filter(|m| m.is_object()).map(|m| sizecal::Marker {
            rf: m["rf"].as_f64().unwrap_or(f64::NAN), size: m["size"].as_f64().unwrap_or(f64::NAN),
        }).collect()).unwrap_or_default();
        let degree = c["opts"].get("degree").and_then(|d| d.as_u64()).map(|d| d as u32);
        let got = sizecal::fit(&markers, opt_str(&c["model"]), degree);
        let what = format!("fit case {i}: {} {:?}", c["markers"], c["model"]);
        let want = &c["expected"];
        match &got {
            sizecal::Fitted::Err { .. } => check(&serde_json::to_value(&got).unwrap(), want, 0.0, &what),
            sizecal::Fitted::Ok(fit) => {
                // ln and exp are V8-exact (gel::js_ln, js_exp), so the whole fit is compared exactly
                check(&serde_json::to_value(fit).unwrap(), want, 0.0, &what);
                let predicted = serde_json::to_value(fit.predict(&nums(&c["rfs"]))).unwrap();
                check(&predicted, &c["predicted"], 0.0, &format!("{what} predict"));
            }
        }
    }
}

/// A result as the fixtures record it: the value, or `{ threw: message }` when the JS threw.
fn outcome<T: serde::Serialize>(r: Result<T, String>) -> Value {
    match r { Ok(v) => serde_json::to_value(v).unwrap(), Err(m) => json!({ "threw": m }) }
}

// ── recombinase ─────────────────────────────────────────────

#[test]
fn recombinase_matches_js() {
    use clonebio_core::recombinase as r;
    let f = fixture("parity-cloning-recombinase.json");
    let table: Value = serde_json::from_str(include_str!("../data/recombinase.json")).unwrap();
    check(&serde_json::to_value(r::sites()).unwrap(), &table["sites"], 0.0, "SITES");
    for c in f["sites"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        check(&serde_json::to_value(r::site_status(id)).unwrap(), &c["status"], 0.0, &format!("status {id}"));
    }
    for c in f["status"].as_array().unwrap() {
        check(&serde_json::to_value(r::site_status(c["id"].as_str().unwrap())).unwrap(), &c["expected"], 0.0, &format!("status {}", c["id"]));
    }
    for (i, c) in f["checkData"].as_array().unwrap().iter().enumerate() {
        check(&json!(r::check_data(&c["data"])), &c["expected"], 0.0, &format!("checkData case {i}"));
    }
    for (i, c) in f["findSites"].as_array().unwrap().iter().enumerate() {
        let got = outcome(r::find_sites(c["seq"].as_str().unwrap(), c["id"].as_str().unwrap(), c["circular"].as_bool().unwrap()));
        check(&got, &c["expected"], 0.0, &format!("findSites case {i}: {} {}", c["id"], c["circular"]));
    }
    for (i, c) in f["plan"].as_array().unwrap().iter().enumerate() {
        let got = outcome(r::recombine_plan(c["seq"].as_str().unwrap(), opt_str(&c["system"]), c["circular"].as_bool().unwrap()));
        check(&got, &c["expected"], 0.0, &format!("recombinePlan case {i}: {} {}", c["system"], c["circular"]));
    }
    for (name, which) in [("integrate", 0), ("exchange", 1)] {
        for (i, c) in f[name].as_array().unwrap().iter().enumerate() {
            let t: r::Molecule = serde_json::from_value(c["target"].clone()).unwrap();
            let d: r::Molecule = serde_json::from_value(c["donor"].clone()).unwrap();
            let got = outcome(if which == 0 { r::integrate(&t, &d, opt_str(&c["system"])) } else { r::exchange(&t, &d, opt_str(&c["system"])) });
            check(&got, &c["expected"], 0.0, &format!("{name} case {i}: {}", c["system"]));
        }
    }
    for (i, c) in f["gateway"].as_array().unwrap().iter().enumerate() {
        let inp = &c["input"];
        let blank = |n: &str| r::GwMolecule { name: n.into(), seq: None, circular: false, sites: vec![] };
        let a: r::GwMolecule = serde_json::from_value(inp["a"].clone()).unwrap_or_else(|_| blank("a"));
        let b: r::GwMolecule = serde_json::from_value(inp["b"].clone()).unwrap_or_else(|_| blank("b"));
        let got = serde_json::to_value(r::gateway_plan(opt_str(&inp["reaction"]), &a, &b)).unwrap();
        check(&got, &c["expected"], 0.0, &format!("gatewayPlan case {i}: {}", inp));
    }
    for (i, c) in f["attbPrimers"].as_array().unwrap().iter().enumerate() {
        let inp = &c["input"];
        let sites = inp.get("sites").and_then(|s| s.as_array()).map(|s| [s[0].as_i64().unwrap(), s[1].as_i64().unwrap()]);
        let got = outcome(r::attb_primers(opt_str(&inp["fwd"]), opt_str(&inp["rev"]), sites));
        check(&got, &c["expected"], 0.0, &format!("attbPrimers case {i}: {inp}"));
    }
    for (i, c) in f["topo"].as_array().unwrap().iter().enumerate() {
        let inp = &c["input"];
        let got = serde_json::to_value(r::topo_plan(opt_str(&inp["kind"]), opt_str(&inp["seq"]), opt_str(&inp["fwd"]), opt_str(&inp["rev"]), opt_str(&inp["polymerase"]))).unwrap();
        check(&got, &c["expected"], 0.0, &format!("topoPlan case {i}: {inp}"));
    }
    for (i, c) in f["features"].as_array().unwrap().iter().enumerate() {
        let doc: Option<r::DocIn> = if c["doc"].is_null() { None } else { Some(serde_json::from_value(c["doc"].clone()).unwrap()) };
        check(&serde_json::to_value(r::sites_from_features(doc.as_ref())).unwrap(), &c["sites"], 0.0, &format!("sitesFromFeatures case {i}"));
        check(&serde_json::to_value(r::gateway_molecule(doc.as_ref())).unwrap(), &c["molecule"], 0.0, &format!("gatewayMolecule case {i}"));
    }
}

// ── blot ────────────────────────────────────────────────────

fn from<T: serde::de::DeserializeOwned>(v: &Value) -> T { serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v}")) }

#[test]
fn blot_matches_js() {
    use clonebio_core::blot as b;
    let f = fixture("parity-cloning-blot.json");
    let c = &f["constants"];
    let ops: serde_json::Map<String, Value> = b::OPERATIONS.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    check(&Value::Object(ops), &c["operations"], 0.0, "OPERATIONS");
    check(&json!(b::BACKGROUNDS.iter().map(|(i, l)| json!({ "id": i, "label": l })).collect::<Vec<_>>()), &c["backgrounds"], 0.0, "BACKGROUNDS");
    check(&json!(b::CONVENTIONS.iter().map(|x| json!({ "key": x.key, "value": x.value, "text": x.text })).collect::<Vec<_>>()), &c["conventions"], 0.0, "CONVENTIONS");
    for n in c["notes"].as_array().unwrap() { assert_eq!(b::convention_note(n["key"].as_str().unwrap()), n["text"].as_str().unwrap()); }
    for o in f["opClass"].as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        if op != "constructor" { assert_eq!(b::op_class(op), o["expected"].as_str(), "opClass {op}"); }
    }
    for (i, c) in f["provenance"].as_array().unwrap().iter().enumerate() {
        let bytes: Vec<u8> = c["bytes"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect();
        let meta: b::ProvMeta = if c["meta"].is_null() { b::ProvMeta::default() } else { from(&c["meta"]) };
        let p = b::provenance(&bytes, &meta);
        check(&serde_json::to_value(&p).unwrap(), &c["expected"], 0.0, &format!("provenance {i}"));
        let mut other = bytes.clone(); other.push(1);
        let got = [b::verify_original(Some(&p), &bytes), b::verify_original(Some(&p), &other), b::verify_original(Some(&p), bytes.get(1..).unwrap_or(&[]))];
        assert_eq!(json!(got), c["verify"], "verify {i}");
        assert_eq!(b::verify_original(None, &bytes), c["verifyNone"].as_bool().unwrap());
    }
    for (i, c) in f["log"].as_array().unwrap().iter().enumerate() {
        let mut log = b::EditLog::new();
        for (k, s) in c["steps"].as_array().unwrap().iter().enumerate() {
            let r = log.append(s["op"].as_str().unwrap(), Some(s["params"].clone()), Some(s["at"].clone()));
            check(&outcome(r), &s["result"], 0.0, &format!("log {i} step {k}"));
        }
        check(&serde_json::to_value(log.entries()).unwrap(), &c["entries"], 0.0, &format!("log {i} entries"));
        assert_eq!(log.len(), c["length"].as_u64().unwrap() as usize);
        for d in c["integrity"].as_array().unwrap() {
            let disp: Option<b::Display> = if d["display"].is_null() { None } else { Some(from(&d["display"])) };
            check(&serde_json::to_value(b::integrity(&log.entries(), disp.as_ref())).unwrap(), &d["expected"], 0.0, &format!("integrity {i} {}", d["display"]));
        }
    }
    let entries = |v: &[(&str, &str)]| -> Vec<b::EditEntry> { v.iter().enumerate().map(|(n, (cls, op))| b::EditEntry { n: n + 1, op: op.to_string(), cls: cls.to_string(), params: Value::Null, at: Value::Null }).collect() };
    check(&serde_json::to_value(b::integrity(&entries(&[("resample", "straighten"), ("resample", "resize"), ("geometry", "crop"), ("display", "gamma"), ("forbidden", "clone")]), Some(&b::Display { gamma: Some(0.45), ..Default::default() }))).unwrap(), &f["integrityArray"], 0.0, "integrity array");
    check(&serde_json::to_value(b::integrity(&entries(&[("resample", "resize"), ("geometry", "flip")]), None)).unwrap(), &f["integrityOne"], 0.0, "integrity one");

    for (i, c) in f["saturation"].as_array().unwrap().iter().enumerate() {
        let rect: Option<b::Rect> = if c["rect"].is_null() { None } else { Some(from(&c["rect"])) };
        let got = outcome(b::saturation(&nums(&c["raw"]), rect.as_ref(), &from(&c["o"])));
        check(&got, &c["expected"], 0.0, &format!("saturation {i}"));
    }
    for (i, c) in f["quantify"].as_array().unwrap().iter().enumerate() {
        let rect: Option<b::Rect> = if c["rect"].is_null() { None } else { Some(from(&c["rect"])) };
        let got = outcome(b::quantify(&nums(&c["raw"]), c["w"].as_i64().unwrap(), c["h"].as_i64().unwrap(), rect.as_ref(), &from(&c["o"])));
        check(&got, &c["expected"], 0.0, &format!("quantify {i}: {}", c["o"]));
    }
    for (i, c) in f["sensitivity"].as_array().unwrap().iter().enumerate() {
        let rect: b::Rect = from(&c["rect"]);
        let methods: Vec<b::Background> = from(&c["methods"]);
        let limit = c["opts"].get("limit").and_then(|l| l.as_f64());
        let got = b::sensitivity(&nums(&c["raw"]), c["w"].as_i64().unwrap(), c["h"].as_i64().unwrap(), Some(&rect), &from(&c["ctx"]), &methods, limit);
        check(&serde_json::to_value(got).unwrap(), &c["expected"], 0.0, &format!("sensitivity {i}"));
    }
    for (i, c) in f["totalProtein"].as_array().unwrap().iter().enumerate() {
        let lanes: Vec<b::LaneRect> = from(&c["lanes"]);
        let got = outcome(b::total_protein(&nums(&c["raw"]), c["w"].as_i64().unwrap(), c["h"].as_i64().unwrap(), &lanes, &from(&c["o"])));
        check(&got, &c["expected"], 0.0, &format!("totalProtein {i}"));
    }
    for (i, c) in f["linearRange"].as_array().unwrap().iter().enumerate() {
        let pts: Vec<b::Point> = if c["points"].is_null() { vec![] } else { from(&c["points"]) };
        check(&serde_json::to_value(b::linear_range(&pts, c["o"].get("tolerance").and_then(|t| t.as_f64()))).unwrap(), &c["expected"], 0.0, &format!("linearRange {i}"));
    }
    for (i, c) in f["autoLinearRange"].as_array().unwrap().iter().enumerate() {
        let pts: Vec<b::Point> = from(&c["points"]);
        check(&serde_json::to_value(b::auto_linear_range(&pts, c["o"].get("tolerance").and_then(|t| t.as_f64()))).unwrap(), &c["expected"], 0.0, &format!("autoLinearRange {i}"));
    }
    for (i, c) in f["flagBands"].as_array().unwrap().iter().enumerate() {
        let range: Option<b::LinearRange> = if c["range"].is_null() { None } else { Some(LinearRangeIn::to(&c["range"])) };
        let got = b::flag_bands(c["results"].as_array().unwrap(), range.as_ref());
        check(&json!(got), &c["expected"], 0.0, &format!("flagBands {i}"));
    }
    for (i, c) in f["normalise"].as_array().unwrap().iter().enumerate() {
        let lanes: Vec<b::NormLane> = from(&c["lanes"]);
        let o = &c["o"];
        let got = b::normalise(&lanes, o.get("reference"), o.get("cvLimit").and_then(|v| v.as_f64()));
        check(&serde_json::to_value(got).unwrap(), &c["expected"], 0.0, &format!("normalise {i}: {}", c["lanes"]));
    }
    for (i, c) in f["calibrate"].as_array().unwrap().iter().enumerate() {
        let blots: Vec<b::CalBlot> = from(&c["blots"]);
        check(&serde_json::to_value(b::calibrate(&blots)).unwrap(), &c["expected"], 0.0, &format!("calibrate {i}: {}", c["blots"]));
    }
    for (i, c) in f["mapLanes"].as_array().unwrap().iter().enumerate() {
        let lanes: Vec<b::LaneRect> = if c["lanes"].is_null() { vec![] } else { from(&c["lanes"]) };
        let sz = |v: &Value| if v.is_null() { None } else { Some(from::<b::Size>(v)) };
        let got = b::map_lanes(&lanes, sz(&c["from"]), sz(&c["to"]), c["o"].get("dx").and_then(|v| v.as_f64()), c["o"].get("dy").and_then(|v| v.as_f64()));
        check(&serde_json::to_value(got).unwrap(), &c["expected"], 0.0, &format!("mapLanes {i}"));
    }
    for c in f["seriesLoads"].as_array().unwrap() {
        let a = nums(&c["args"]);
        let got = match b::series_loads(a[0], a[1], a[2]) { Ok(l) => json!({ "loads": l }), Err(e) => json!({ "error": e }) };
        check(&got, &c["expected"], 0.0, &format!("seriesLoads {}", c["args"]));
    }
    for c in f["measurementNote"].as_array().unwrap() {
        let r = &c["r"];
        assert_eq!(b::measurement_note(r["polarity"].as_str().unwrap(), r["method"].as_str().unwrap(), r["originalSha256"].as_str()), c["expected"].as_str().unwrap());
    }
}

/// The linear range as `flagBands` takes it (only the signal limits matter there).
struct LinearRangeIn;
impl LinearRangeIn {
    fn to(v: &Value) -> clonebio_core::blot::LinearRange {
        let g = |k: &str| v[k].as_f64().unwrap_or(0.0);
        clonebio_core::blot::LinearRange { lo: g("lo"), hi: g("hi"), signal_lo: g("signalLo"), signal_hi: g("signalHi"), slope: g("slope"), intercept: g("intercept"), r2: g("r2"), points: 0, tolerance: g("tolerance"), outside: vec![] }
    }
}

// ── gelmw ───────────────────────────────────────────────────

#[test]
fn gelmw_matches_js() {
    use clonebio_core::gelmw as g;
    let f = fixture("parity-cloning-gelmw.json");
    let t = &f["thresholds"];
    check(&json!([g::T.acidic, g::T.basic, g::T.proline, g::T.tm_window, g::T.tm_average, g::T.small]), &json!([t["acidic"], t["basic"], t["proline"], t["tmWindow"], t["tmAverage"], t["small"]]), 0.0, "thresholds");
    for c in f["sequons"].as_array().unwrap() {
        assert_eq!(json!(g::sequons(c["s"].as_str().unwrap())), c["expected"], "sequons {}", c["s"]);
    }
    for (i, c) in f["estimate"].as_array().unwrap().iter().enumerate() {
        let mut o = g::EstimateOpts::default();
        if let Some(x) = c["opts"].as_object() {
            if let Some(m) = x.get("mods") { o.mods = m.as_array().unwrap().iter().map(|m| g::Mod { id: m["id"].as_str().unwrap().to_string(), count: m.get("count").and_then(|v| v.as_f64()) }).collect(); }
            if let Some(v) = x.get("glycanMass") { o.glycan_mass = v.as_f64().unwrap(); }
            if let Some(v) = x.get("reduced") { o.reduced = v.as_bool().unwrap(); }
            if let Some(v) = x.get("removeMet") { o.remove_met = v.as_bool(); }
        }
        let got = serde_json::to_value(g::estimate(c["seq"].as_str().unwrap(), &o)).unwrap();
        check(&got, &c["expected"], 0.0, &format!("estimate {i}: {} {}", c["seq"], c["opts"]));
    }
    for (i, c) in f["calibrate"].as_array().unwrap().iter().enumerate() {
        let ms: Vec<g::Marker> = c["markers"].as_array().unwrap().iter().map(|m| g::Marker { k_da: m["kDa"].as_f64().unwrap(), rf: if m["rf"] == "NaN" { f64::NAN } else { m["rf"].as_f64().unwrap() } }).collect();
        let r = g::calibrate(&ms);
        check(&outcome(r.clone()), &c["expected"], 0.0, &format!("calibrate {i}"));
        if let Ok(cal) = r {
            // 10^x goes through the platform's pow, which can differ from V8's in the last place
            for s in c["sizeAt"].as_array().unwrap() { check(&json!(g::size_at(&cal, s["rf"].as_f64().unwrap())), &s["expected"], REL, &format!("sizeAt {i}")); }
            for s in c["rfOf"].as_array().unwrap() { check(&json!(g::rf_of(&cal, s["kDa"].as_f64().unwrap())), &s["expected"], 0.0, &format!("rfOf {i}")); }
        }
    }
}

#[test]
fn js_to_fixed_matches_javascript() {
    use clonebio_core::gelmw::js_to_fixed as t;
    assert_eq!(t(0.5, 0), "1");
    assert_eq!(t(2.5, 0), "3");
    assert_eq!(t(1.005, 2), "1.00");
    assert_eq!(t(1.45, 1), "1.4");
    assert_eq!(t(0.125, 2), "0.13");
    assert_eq!(t(-0.125, 2), "-0.13");
    assert_eq!(t(-0.001, 2), "-0.00");
    assert_eq!(t(9.5, 0), "10");
    assert_eq!(t(99.95, 1), "100.0");
    assert_eq!(t(0.0, 2), "0.00");
    assert_eq!(t(f64::NAN, 1), "NaN");
}

// ── assembly ────────────────────────────────────────────────

mod asm {
    use super::*;
    pub use clonebio_core::assembly as a;

    pub fn end(v: &Value) -> Option<a::End> { if v.is_null() { None } else { Some(from(v)) } }
    pub fn frag_json(f: &a::Fragment) -> Value { serde_json::to_value(f).unwrap() }
    /// A fragment from a recorded `{ds, left, right, extra}` case.
    pub fn from_ends(c: &Value) -> a::Fragment {
        let extra = c.get("extra").filter(|e| e.is_object()).map(|e| a::FragmentParts { name: e.get("name").and_then(|n| n.as_str()).map(String::from), ..Default::default() });
        let (l, r) = (end(&c["left"]), end(&c["right"]));
        a::fragment_with_ends(c["ds"].as_str().unwrap(), l.as_ref(), r.as_ref(), extra)
    }
}

#[test]
fn assembly_matches_js() {
    use asm::a;
    let f = fixture("parity-cloning-assembly.json");
    for (i, c) in f["ends"].as_array().unwrap().iter().enumerate() {
        let what = format!("ends {i}: {} {}", c["left"], c["right"]);
        let fr = asm::from_ends(c);
        check(&asm::frag_json(&fr), &c["frag"], 0.0, &what);
        check(&serde_json::to_value(a::end_info(&fr, true)).unwrap(), &c["endLeft"], 0.0, &what);
        check(&serde_json::to_value(a::end_info(&fr, false)).unwrap(), &c["endRight"], 0.0, &what);
        assert_eq!(json!(a::is_paired(&fr)), c["paired"], "{what}");
        if c.get("flipped").is_some() {
            let g = a::flip(&fr);
            check(&asm::frag_json(&g), &c["flipped"], 0.0, &what);
            assert_eq!(json!(a::is_paired(&g)), c["flipPaired"], "{what}");
            { let b = a::flip(&g); check(&json!({ "top": b.top, "bot": b.bot, "topFrom": b.top_from, "botFrom": b.bot_from }), &c["back"], 0.0, &what); }
        }
    }
    for (i, c) in f["unpaired"].as_array().unwrap().iter().enumerate() {
        let fr = a::make_fragment(a::FragmentParts { top: c["top"].as_str().unwrap().into(), bot: c["bot"].as_str().unwrap().into(), top_from: c["topFrom"].as_i64().unwrap(), bot_from: c["botFrom"].as_i64().unwrap(), ..Default::default() });
        check(&asm::frag_json(&fr), &c["frag"], 0.0, &format!("unpaired {i}"));
        assert_eq!(json!(a::is_paired(&fr)), c["paired"], "unpaired {i}");
    }
    for (i, c) in f["joins"].as_array().unwrap().iter().enumerate() {
        let mk = |x: &Value, name: &str| a::fragment_with_ends(x["ds"].as_str().unwrap(), asm::end(&x["left"]).as_ref(), asm::end(&x["right"]).as_ref(), Some(a::FragmentParts { name: Some(name.into()), ..Default::default() }));
        let (fa, fb) = (mk(&c["a"], "a"), mk(&c["b"], "b"));
        assert_eq!(json!(a::can_join(&fa, &fb)), c["canJoin"], "canJoin {i}");
        check(&asm::frag_json(&a::join(&fa, &fb)), &c["joined"], 0.0, &format!("join {i}"));
    }
    for (i, c) in f["blunt"].as_array().unwrap().iter().enumerate() {
        let doc: a::Doc = from(&c["doc"]);
        let got = a::blunt_fragment(0, &doc, c["from"].as_i64().unwrap(), c["to"].as_i64().unwrap(), c["name"].as_str());
        check(&asm::frag_json(&got), &c["expected"], 0.0, &format!("blunt {i}: {}", c["doc"]));
    }
    for (i, c) in f["digest"].as_array().unwrap().iter().enumerate() {
        let doc: a::Doc = from(&c["doc"]);
        let got = a::fragments_from_digest(0, &doc, &strs(&c["names"]));
        check(&serde_json::to_value(got).unwrap(), &c["expected"], 0.0, &format!("digest {i}: {} {}", c["doc"]["seq"], c["names"]));
    }
    for (i, c) in f["assemble"].as_array().unwrap().iter().enumerate() {
        let docs: Vec<a::Doc> = from(&c["docs"]);
        let mut frags = Vec::new();
        for p in c["parts"].as_array().unwrap() {
            match p["kind"].as_str().unwrap() {
                "digest" => frags.push(a::fragments_from_digest(p["doc"].as_u64().unwrap() as usize, &docs[p["doc"].as_u64().unwrap() as usize], &strs(&p["names"])).fragments[p["which"].as_u64().unwrap() as usize].clone()),
                "blunt" => { let d = p["doc"].as_u64().unwrap() as usize; frags.push(a::blunt_fragment(d, &docs[d], p["from"].as_i64().unwrap(), p["to"].as_i64().unwrap(), p["name"].as_str())) }
                _ => frags.push(a::fragment_with_ends(p["ds"].as_str().unwrap(), asm::end(&p["left"]).as_ref(), asm::end(&p["right"]).as_ref(), Some(a::FragmentParts { name: p["name"].as_str().map(String::from), ..Default::default() }))),
            }
        }
        let mut o = a::RingOpts::default();
        if let Some(x) = c["opts"].as_object() {
            if let Some(v) = x.get("limit") { o.limit = v.as_u64().unwrap() as usize; }
            if let Some(v) = x.get("budget") { o.budget = v.as_u64().unwrap() as usize; }
        }
        let rings = a::assemble_circular(&frags, &o);
        let got: Vec<Value> = rings.iter().map(|r| json!({
            "order": r.order, "seq": r.seq, "junctions": r.junctions,
            "frags": r.frags.iter().map(asm::frag_json).collect::<Vec<_>>(),
            "doc": a::build_doc(r, c["name"].as_str(), &docs),
        })).collect();
        check(&json!(got), &c["expected"], 0.0, &format!("assemble {i}"));
    }
}

// ── cloning ─────────────────────────────────────────────────

#[test]
fn cloning_matches_js() {
    use clonebio_core::assembly as a;
    use clonebio_core::cloning as c;
    let f = fixture("parity-cloning-cloning.json");
    let docs_of = |v: &Value| -> Vec<a::Doc> { from(v) };

    for (i, k) in f["clone"].as_array().unwrap().iter().enumerate() {
        let docs = docs_of(&k["docs"]);
        let spec: c::CloneSpec = from(&k["spec"]);
        check(&outcome(c::restriction_clone(&docs, &spec)), &k["expected"], 0.0, &format!("clone {i}: {}", k["spec"]));
    }
    for (i, k) in f["junctions"].as_array().unwrap().iter().enumerate() {
        let docs = docs_of(&k["docs"]);
        let en = strs(&k["enzymes"]);
        let dv = a::fragments_from_digest(0, &docs[0], &en).fragments;
        let di = a::fragments_from_digest(1, &docs[1], &en).fragments;
        let picks = nums(&k["picks"]);
        let rings = a::assemble_circular(&[dv[picks[0] as usize].clone(), di[picks[1] as usize].clone()], &a::RingOpts::default());
        let got: Vec<Value> = rings.iter().map(|p| json!({
            "positions": (0..p.frags.len()).map(|n| p.frags[..n].iter().map(|g| g.top.len()).sum::<usize>()).collect::<Vec<_>>(),
            "sites": c::sites_at_junctions(p, &strs(&k["names"])),
        })).collect();
        check(&json!(got), &k["expected"], 0.0, &format!("junctions {i}"));
    }
    for k in f["goldenGatePart"].as_array().unwrap() {
        let spec: c::PartSpec = from(&k["spec"]);
        check(&outcome(c::golden_gate_part(&spec)), &k["expected"], 0.0, &format!("goldenGatePart {}", k["spec"]));
    }
    for k in f["restrictionInsert"].as_array().unwrap() {
        let spec: c::InsertSpec = from(&k["spec"]);
        check(&outcome(c::restriction_insert(&spec)), &k["expected"], 0.0, &format!("restrictionInsert {}", k["spec"]));
    }
    for (i, k) in f["goldenGate"].as_array().unwrap().iter().enumerate() {
        let docs = docs_of(&k["docs"]);
        let spec: c::GgSpec = from(&k["spec"]);
        check(&outcome(c::golden_gate(&docs, &spec)), &k["expected"], 0.0, &format!("goldenGate {i}: {}", k["spec"]));
    }
    for k in f["overlapLength"].as_array().unwrap() {
        assert_eq!(json!(c::overlap_length(k["a"].as_str().unwrap(), k["b"].as_str().unwrap(), k["min"].as_i64().unwrap())), k["expected"], "overlapLength {k}");
    }
    for (i, k) in f["overlap"].as_array().unwrap().iter().enumerate() {
        let docs = docs_of(&k["docs"]);
        let frags: Vec<a::Fragment> = docs.iter().enumerate().map(|(n, d)| a::blunt_fragment(n, d, 0, d.seq.len() as i64, None)).collect();
        let mut o = c::OverlapOpts::default();
        if let Some(x) = k["opts"].as_object() {
            if let Some(v) = x.get("minOverlap") { o.min_overlap = v.as_i64().unwrap(); }
            if let Some(v) = x.get("limit") { o.limit = v.as_u64().unwrap() as usize; }
            if let Some(v) = x.get("budget") { o.budget = v.as_u64().unwrap() as usize; }
        }
        check(&serde_json::to_value(c::overlap_assemble(&frags, &o)).unwrap(), &k["expected"], 0.0, &format!("overlap {i}"));
    }
    for (i, k) in f["trim"].as_array().unwrap().iter().enumerate() {
        let doc: a::Doc = from(&k["doc"]);
        let mut fr = a::blunt_fragment(0, &doc, k["from"].as_i64().unwrap(), k["to"].as_i64().unwrap(), None);
        if k["flipped"].as_bool().unwrap() { fr = a::flip(&fr); }
        check(&serde_json::to_value(c::trim_fragment(&fr, k["left"].as_i64().unwrap(), k["right"].as_i64().unwrap())).unwrap(), &k["expected"], 0.0, &format!("trim {i}"));
    }
    for (i, k) in f["hasSite"].as_array().unwrap().iter().enumerate() {
        let doc: a::Doc = from(&k["doc"]);
        let e = clonebio_core::enzymes::by_name(k["enzyme"].as_str().unwrap()).unwrap();
        let frags: Vec<a::Fragment> = if let Some(tops) = k.get("tops") {
            strs(tops).iter().map(|s| a::make_fragment(a::FragmentParts { top: s.clone(), bot: clonebio_core::dna::complement(s), ..Default::default() })).collect()
        } else {
            let mut v = a::fragments_from_digest(0, &doc, std::slice::from_ref(&e.name)).fragments;
            v.push(a::blunt_fragment(0, &doc, 0, doc.seq.len() as i64, None));
            v
        };
        let got: Vec<Value> = frags.iter().map(|g| json!({ "top": g.top, "has": c::has_site(g, e) })).collect();
        check(&json!(got), &k["expected"], 0.0, &format!("hasSite {i}"));
    }
    for (i, k) in f["overlapPrimers"].as_array().unwrap().iter().enumerate() {
        let docs = docs_of(&k["docs"]);
        let pieces: Vec<c::OverlapPiece> = from(&k["pieces"]);
        let opts: c::PrimerOpts = if k["opts"].is_null() { Default::default() } else { from(&k["opts"]) };
        check(&serde_json::to_value(c::design_overlap_primers(&docs, &pieces, &opts)).unwrap(), &k["expected"], 0.0, &format!("overlapPrimers {i}"));
    }
    for (i, k) in f["endClone"].as_array().unwrap().iter().enumerate() {
        let docs = docs_of(&k["docs"]);
        let spec: c::EndSpec = from(&k["spec"]);
        check(&serde_json::to_value(c::end_clone(&docs, &spec)).unwrap(), &k["expected"], 0.0, &format!("endClone {i}: {}", k["spec"]));
    }
    for k in f["ligation"].as_array().unwrap() {
        let a = k["args"].as_array().unwrap().iter().map(|x| match x.as_str() { Some("NaN") => f64::NAN, Some("Infinity") => f64::INFINITY, _ => x.as_f64().unwrap() }).collect::<Vec<_>>();
        check(&serde_json::to_value(c::ligation(a[0], a[1], a[2], a[3])).unwrap(), &k["expected"], 0.0, &format!("ligation {}", k["args"]));
    }
}

// ── fidelity ────────────────────────────────────────────────

mod fid {
    use super::*;
    use clonebio_core::fidelity as f;

    /// The tables a case can name, read from the fixture.
    pub struct Tables(pub Vec<(String, f::Table)>);
    impl Tables {
        pub fn new(v: &Value) -> Tables { Tables(v.as_object().unwrap().iter().map(|(k, t)| (k.clone(), f::Table::from_json(t))).collect()) }
    }
    /// Builds the options of a case ({ enzyme?, data? }) where `data` is a whole table written out in the case.
    pub fn opts<'a>(o: &'a Value, owned: &'a mut Option<f::Table>) -> f::Opts<'a> {
        *owned = o.get("data").map(f::Table::from_json);
        f::Opts { data: owned.as_ref(), enzyme: o.get("enzyme").and_then(|e| e.as_str()) }
    }
}

#[test]
fn fidelity_matches_js() {
    use clonebio_core::fidelity as f;
    let fx = fixture("parity-cloning-fidelity.json");
    let c = &fx["constants"];
    assert_eq!((f::LIMIT_MEDIUM, f::LIMIT_HIGH), (c["limits"]["medium"].as_f64().unwrap(), c["limits"]["high"].as_f64().unwrap()));
    assert_eq!(json!(f::all()), c["all"]);
    assert_eq!(f::basis_texts().0, c["basisText"]["measured"].as_str().unwrap());
    assert_eq!(f::basis_texts().1, c["basisText"]["placeholder"].as_str().unwrap());
    let tables = fid::Tables::new(&fx["tables"]);
    let table = |name: &str| &tables.0.iter().find(|(k, _)| k == name).unwrap().1;

    for c in fx["forEnzyme"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap_or("");
        // (the fixture records no table for an empty name: table_for never asks for one)
        let got = if c["name"].is_null() || name.is_empty() { None } else { f::for_enzyme(name).and_then(|t| t.meta.as_ref().and_then(|m| m.enzyme.clone())) };
        assert_eq!(got.as_deref(), c["enzyme"].as_str(), "forEnzyme {name:?}");
    }
    for (i, c) in fx["affinity"].as_array().unwrap().iter().enumerate() {
        let d = match c["table"].as_str() { None => None, Some("bsmbi") => f::for_enzyme("BsmBI"), Some(t) => Some(table(t)) };
        assert_eq!(f::affinity(c["x"].as_str().unwrap(), c["y"].as_str().unwrap(), d), c["expected"].as_f64().unwrap(), "affinity case {i}");
    }
    for c in fx["basisTexts"].as_array().unwrap() {
        let t = table(c["table"].as_str().unwrap());
        assert_eq!((f::basis_of(t), f::basis_text_of(t)), (c["basis"].as_str().unwrap(), c["text"].as_str().unwrap().to_string()), "basis of {}", c["table"]);
    }
    for c in fx["risk"].as_array().unwrap() { assert_eq!(f::risk(c["f"].as_f64().unwrap()), c["expected"].as_str().unwrap()); }
    for c in fx["usable"].as_array().unwrap() { assert_eq!(f::usable(c["x"].as_str().unwrap()), c["expected"].as_bool().unwrap(), "usable {}", c["x"]); }
    for (i, c) in fx["check"].as_array().unwrap().iter().enumerate() {
        check(&serde_json::to_value(f::check(&strs(&c["set"]))).unwrap(), &c["expected"], 0.0, &format!("check case {i}"));
    }
    for (i, c) in fx["setFidelity"].as_array().unwrap().iter().enumerate() {
        let mut own = None;
        let got = f::set_fidelity(&strs(&c["set"]), &fid::opts(&c["opts"], &mut own));
        check(&serde_json::to_value(got).unwrap(), &c["expected"], 0.0, &format!("setFidelity case {i}: {} {}", c["set"], c["opts"]));
    }
    for (i, c) in fx["designSet"].as_array().unwrap().iter().enumerate() {
        let mut own = None;
        let o = &c["opts"];
        let opts = f::DesignOpts {
            fixed: o.get("fixed").map(strs).unwrap_or_default(), exclude: o.get("exclude").map(strs).unwrap_or_default(),
            passes: o.get("passes").and_then(|p| p.as_u64()).map(|p| p as u32), table: fid::opts(o, &mut own),
        };
        let got = f::design_set(c["n"].as_u64().unwrap() as usize, &opts);
        check(&serde_json::to_value(got).unwrap(), &c["expected"], 0.0, &format!("designSet case {i}: n={} {}", c["n"], o));
    }
    for (i, c) in fx["designJunctions"].as_array().unwrap().iter().enumerate() {
        let mut own = None;
        let o = &c["opts"];
        let opts = f::JunctionOpts {
            window: o.get("window").and_then(|p| p.as_i64()), fixed: o.get("fixed").map(strs).unwrap_or_default(),
            beam: o.get("beam").and_then(|p| p.as_u64()).map(|p| p as usize), table: fid::opts(o, &mut own),
        };
        let positions: Vec<i64> = c["positions"].as_array().unwrap().iter().map(|p| p.as_i64().unwrap()).collect();
        let got = serde_json::to_value(f::design_junctions(c["seq"].as_str().unwrap(), &positions, &opts)).unwrap();
        check(&got, &c["expected"], 0.0, &format!("designJunctions case {i}: {positions:?}"));
    }
}
