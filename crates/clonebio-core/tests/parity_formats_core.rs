//! coords, location, so, docid and formats must give exactly what the JavaScript gives.
//! Fixtures: `d415f88:scripts/parity/formats-core.js` (run by `node d415f88:scripts/rust-parity-gen.js`). Big results are pinned by the SHA-256 of their
//! canonical JSON (keys sorted, as `serde_json::Value` keeps them); small ones are compared whole.
mod common;

use clonebio_core::formats::{self, Doc, DocParts, Feature, Meta, WriteOpts};
use clonebio_core::location::{self as loc, Part};
use clonebio_core::sha256::sha256_hex_str;
use clonebio_core::{coords, docid, so};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}
fn fixture_typed<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}
fn root_file(rel: &str) -> Vec<u8> {
    let p = format!("{}/tests/corpus/{}", env!("CARGO_MANIFEST_DIR"), rel.strip_prefix("test/").unwrap_or(rel));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))
}
fn u16len(s: &str) -> usize { s.encode_utf16().count() }
fn ok_or_err<T: serde::Serialize>(r: Result<T, String>) -> Value {
    match r { Ok(v) => json!({ "ok": serde_json::to_value(v).unwrap() }), Err(e) => json!({ "err": e }) }
}

/// The pins hash JSON with object keys sorted; the crate keeps insertion order (`preserve_order`), so sort before hashing.
fn sorted_keys(v: &Value) -> Value {
    match v {
        Value::Object(m) => { let mut k: Vec<_> = m.iter().collect(); k.sort_by(|a, b| a.0.cmp(b.0)); Value::Object(k.into_iter().map(|(k, v)| (k.clone(), sorted_keys(v))).collect()) }
        Value::Array(a) => Value::Array(a.iter().map(sorted_keys).collect()),
        _ => v.clone(),
    }
}

/// `got` must be what the pin says: same canonical length and SHA-256, and equal to the whole value when the pin kept it.
fn check_pin(got: &Value, pin: &Value, what: &str) {
    if let Some(w) = pin.get("whole") { assert_eq!(got, w, "{what}") }
    let c = sorted_keys(got).to_string();
    if u16len(&c) as u64 != pin["len"].as_u64().unwrap() {
        // for hunting a difference: CHECK_DUMP=/some/file keeps what Rust made
        if let Ok(p) = std::env::var("CHECK_DUMP") { std::fs::write(p, &c).unwrap() }
    }
    assert_eq!(u16len(&c) as u64, pin["len"].as_u64().unwrap(), "{what}: canonical length");
    assert_eq!(sha256_hex_str(&c), pin["sha"].as_str().unwrap(), "{what}: sha");
}
/// `{ ok: pin }` or `{ err: message }`.
fn check_pin_run(got: Result<Value, String>, want: &Value, what: &str) {
    match got {
        Ok(v) => { assert!(want.get("err").is_none(), "{what}: JS gave an error {} but Rust did not", want["err"]); check_pin(&v, &want["ok"], what) }
        Err(e) => assert_eq!(want.get("err").and_then(|x| x.as_str()), Some(e.as_str()), "{what}: error message"),
    }
}
fn check_text(got: &str, pin: &Value, what: &str) {
    if let Some(t) = pin.get("text") { assert_eq!(got, t.as_str().unwrap(), "{what}") }
    assert_eq!(u16len(got) as u64, pin["len"].as_u64().unwrap(), "{what}: length");
    assert_eq!(sha256_hex_str(got), pin["sha"].as_str().unwrap(), "{what}: sha");
}
#[allow(dead_code)] // not called today; kept as part of the module's helper set
fn check_text_run(got: Result<String, String>, want: &Value, what: &str) {
    match got {
        Ok(t) => { assert!(want.get("err").is_none(), "{what}: JS gave an error {} but Rust did not", want["err"]); check_text(&t, &want["ok"], what) }
        Err(e) => assert_eq!(want.get("err").and_then(|x| x.as_str()), Some(e.as_str()), "{what}: error message"),
    }
}
fn parsed_value(r: Result<formats::Parsed, String>) -> Result<Value, String> { r.map(|p| serde_json::to_value(p).unwrap()) }
fn base64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, _ => 63 };
    let b: Vec<u8> = s.bytes().filter(|c| *c != b'=').collect();
    let mut out = vec![];
    for ch in b.chunks(4) {
        let v: Vec<u32> = ch.iter().map(|c| val(*c) as u32).collect();
        let n = v.iter().enumerate().fold(0u32, |a, (i, x)| a | (x << (18 - 6 * i)));
        out.push((n >> 16) as u8);
        if ch.len() > 2 { out.push((n >> 8) as u8) }
        if ch.len() > 3 { out.push(n as u8) }
    }
    out
}
fn i(v: &Value) -> i64 { v.as_i64().unwrap() }
fn range(v: &Value) -> coords::Range { coords::Range { from: i(&v["from"]), to: i(&v["to"]) } }

#[test]
fn coords_match_js() {
    for (k, c) in fixture("parity-formats-core-coords.json").as_array().unwrap().iter().enumerate() {
        let fnn = c["fn"].as_str().unwrap();
        let a = c["args"].as_array().unwrap();
        let got: Value = match fnn {
            "fromOneBased" | "fromInsdc" | "fromGff" | "fromSam" => ok_or_err(coords::from_one_based(i(&a[0]), i(&a[1]))),
            "fromZeroBasedHalfOpen" => ok_or_err(coords::from_zero_based_half_open(i(&a[0]), i(&a[1]))),
            "fromZeroBasedInclusive" => ok_or_err(coords::from_zero_based_inclusive(i(&a[0]), i(&a[1]))),
            "vcfRefToRange" => ok_or_err(coords::vcf_ref_to_range(i(&a[0]), i(&a[1]))),
            "samToRange" => ok_or_err(coords::sam_to_range(i(&a[0]), i(&a[1]))),
            "bamToRange" => ok_or_err(coords::bam_to_range(i(&a[0]), i(&a[1]))),
            "fromUi" => ok_or_err(coords::from_ui(i(&a[0]), i(&a[1]), i(&a[2]), a[3].as_bool().unwrap())),
            "toOneBased" | "toGff" | "toInsdc" => ok_or_err(coords::to_one_based(range(&a[0]))),
            "toZeroBasedHalfOpen" => json!({ "ok": coords::to_zero_based_half_open(range(&a[0])) }),
            "toZeroBasedInclusive" => ok_or_err(coords::to_zero_based_inclusive(range(&a[0]))),
            "siteFromCaret" => ok_or_err(coords::site_from_caret(i(&a[0]), i(&a[1]), a[2].as_i64(), a[3].as_bool().unwrap())),
            "siteToCaret" => json!({ "ok": coords::site_to_caret(i(&a[0]), i(&a[1]), a[2].as_bool().unwrap()) }),
            "siteToGff" => json!({ "ok": coords::site_to_gff(i(&a[0])) }),
            "siteFromGff" => ok_or_err(coords::site_from_gff(i(&a[0]), i(&a[1]), a[2].as_str())),
            "insertionToVcf" => json!({ "ok": coords::insertion_to_vcf(i(&a[0])) }),
            "insertionFromVcf" => json!({ "ok": coords::insertion_from_vcf(i(&a[0]), a[1].as_str().unwrap()) }),
            "splitAtOrigin" => json!({ "ok": coords::split_at_origin(range(&a[0]), i(&a[1]), i(&a[2])) }),
            "joinAtOrigin" => {
                let pcs: Vec<coords::Range> = a[0].as_array().unwrap().iter().map(range).collect();
                json!({ "ok": coords::join_at_origin(&pcs, i(&a[1])) })
            }
            "normalize" => json!({ "ok": coords::normalize(range(&a[0]), i(&a[1]), a[2].as_bool().unwrap()) }),
            "length" => json!({ "ok": coords::length(range(&a[0]), i(&a[1])) }),
            "toUiText" => json!({ "ok": coords::to_ui_text(range(&a[0]), i(&a[1])) }),
            other => panic!("unknown coords function {other}"),
        };
        assert_eq!(got, c["expected"], "coords case {k}: {fnn} {:?}", a);
    }
}

#[test]
fn location_parse_matches_js() {
    for (k, c) in fixture("parity-formats-core-location-parse.json").as_array().unwrap().iter().enumerate() {
        let text = c["text"].as_str().unwrap();
        let got = serde_json::to_value(loc::parse_insdc(text, c["n"].as_i64(), c["circular"].as_bool().unwrap())).unwrap();
        assert_eq!(got, c["expected"], "location case {k}: {text:?} n={} circular={}", c["n"], c["circular"]);
    }
}

#[test]
fn location_big_inputs_match_js() {
    for c in fixture("parity-formats-core-location-big.json").as_array().unwrap() {
        let text = match c["kind"].as_str().unwrap() {
            "deep20" => format!("{}1..2{}", "join(".repeat(20), ")".repeat(20)),
            "deep16" => format!("{}1..2{}", "join(".repeat(16), ")".repeat(16)),
            "parts10050" => format!("join({})", (0..10050).map(|i| format!("{}..{}", i + 1, i + 1)).collect::<Vec<_>>().join(",")),
            "longdigits" => format!("1..{}{}", "9".repeat(1024), " ".repeat(300 * 1024)),
            "as" => "A".repeat(300 * 1024),
            k => panic!("{k}"),
        };
        let got = serde_json::to_value(loc::parse_insdc(&text, c["n"].as_i64(), c["circular"].as_bool().unwrap())).unwrap();
        check_pin(&got, &c["expected"], c["kind"].as_str().unwrap());
    }
}

fn parts(v: &Value) -> Vec<Part> { serde_json::from_value(v.clone()).unwrap() }

#[test]
fn location_format_matches_js() {
    for (k, c) in fixture("parity-formats-core-location-format.json").as_array().unwrap().iter().enumerate() {
        let f = &c["f"];
        let mut warnings = vec![];
        let text = loc::format_insdc(&parts(&f["locations"]), f["locOp"].as_str(), f["remote"].as_str(), i(&c["n"]), c["circular"].as_bool().unwrap(), Some(&mut warnings));
        assert_eq!(json!({ "text": text, "warnings": warnings }), c["expected"], "format case {k}: {f}");
    }
}

#[test]
fn location_validate_matches_js() {
    for (k, c) in fixture("parity-formats-core-location-validate.json").as_array().unwrap().iter().enumerate() {
        let got = loc::validate(&parts(&c["locations"]), c["remote"].as_bool().unwrap(), c["strand"].as_i64(), i(&c["n"]), c["circular"].as_bool().unwrap());
        assert_eq!(json!(got), c["expected"], "validate case {k}: {}", c["locations"]);
    }
}

#[test]
fn location_transforms_match_js() {
    let fx = fixture("parity-formats-core-location-transform.json");
    assert_eq!(fx["limits"], json!({ "text": loc::LIMIT_TEXT, "depth": loc::LIMIT_DEPTH, "parts": loc::LIMIT_PARTS }));
    for (k, c) in fx["tf"].as_array().unwrap().iter().enumerate() {
        let p: Part = serde_json::from_value(c["p"].clone()).unwrap();
        assert_eq!(serde_json::to_value(loc::flip_part(&p, i(&c["total"]))).unwrap(), c["flip"], "flip {k}");
        assert_eq!(serde_json::to_value(loc::shift_part(&p, i(&c["d"]))).unwrap(), c["shift"], "shift {k}");
        assert_eq!(serde_json::to_value(loc::cut_part(&p, i(&c["lo"]), i(&c["hi"]), i(&c["newFrom"]))).unwrap(), c["cut"], "cut {k}");
        assert_eq!(json!(loc::is_site(&p)), c["isSite"], "isSite {k}");
    }
    for (k, c) in fx["phys"].as_array().unwrap().iter().enumerate() {
        assert_eq!(serde_json::to_value(loc::physical_parts(&parts(&c["locations"]), i(&c["n"]))).unwrap(), c["expected"], "physical {k}");
    }
    // dropHints
    let mut p = Part { from: 1, to: 4, strand: 1, from_max: Some(2), to_min: Some(3), pick: Some(true), open_from: Some(true), ..Part::default() };
    loc::drop_hints(&mut p);
    assert_eq!(serde_json::to_value(&p).unwrap(), json!({ "from": 1, "to": 4, "strand": 1, "openFrom": true }));
}

#[test]
fn so_matches_js() {
    let fx = fixture("parity-formats-core-so.json");
    let rows: Vec<Value> = so::ROWS.iter().map(|r| json!(r)).collect();
    assert_eq!(Value::Array(rows), fx["rows"]);
    assert_eq!(fx["status"], json!({ "status": so::STATUS_STATUS, "checkedOn": so::STATUS_CHECKED_ON, "source": so::STATUS_SOURCE, "note": so::STATUS_NOTE }));
    for c in fx["cases"].as_array().unwrap() {
        let t = c["text"].as_str().unwrap();
        assert_eq!(json!(so::term_for_key(t)), c["termForKey"], "{t}");
        assert_eq!(json!(so::accession_for_key(t)), c["accessionForKey"], "{t}");
        assert_eq!(json!(so::key_for_term(t)), c["keyForTerm"], "{t}");
        assert_eq!(json!(so::is_mapped(t)), c["isMapped"], "{t}");
    }
}

#[test]
fn docid_matches_js() {
    let fx = fixture("parity-formats-core-docid.json");
    assert_eq!(fx["consts"], json!([docid::ID_KEY, docid::PARENT_KEY]));
    for (k, c) in fx["cases"].as_array().unwrap().iter().enumerate() {
        let doc: Doc = serde_json::from_value(c["doc"].clone()).unwrap();
        assert_eq!(serde_json::to_value(docid::read(&doc)).unwrap(), c["read"], "read {k}");
        let o = &c["opts"];
        let so = docid::StampOpts {
            id: o["id"].as_str().map(str::to_string), parent: o["parent"].as_str().map(str::to_string),
            history: o["history"].as_array().map(|h| h.iter().map(|x| serde_json::from_value(x.clone()).unwrap()).collect()).unwrap_or_default(),
        };
        let st = docid::stamp(&doc, &so);
        assert_eq!(serde_json::to_value(&st).unwrap(), c["stamp"], "stamp {k}");
        assert_eq!(serde_json::to_value(docid::read(&st)).unwrap(), c["stampRead"], "stampRead {k}");
        let sa = &c["sameArgs"];
        let pair = |p: &Value| (p[0].as_str().map(str::to_string), p[1].as_str().map(str::to_string));
        let mut got = vec![];
        for idx in 0..3 { let (a, b) = pair(&sa[idx]); got.push(docid::same(a.as_deref(), b.as_deref())) }
        assert_eq!(json!(got), c["same"], "same {k}");
        let ids = ["gbk", "gp", "embl", "ddbj", "gff3", "fa", "txt", "x"];
        assert_eq!(json!(ids.iter().map(|x| docid::carried_by(x)).collect::<Vec<_>>()), c["carried"]);
    }
}

fn writer_ext(id: &str) -> &'static str {
    match id { "gbk" => "gb", "gp" => "gp", "ddbj" => "ddbj", "embl" => "embl", "gff3" => "gff3", "fa" => "fa", _ => "txt" }
}
/// Writes `doc` in every format and compares text, warnings and what reading the text back gives.
fn check_writers(doc: &Doc, date: (i32, u32, u32), want: &Value, what: &str) {
    for id in ["gbk", "ddbj", "embl", "gff3", "fa", "txt", "gp"] {
        let w = &want[id];
        let mut o = WriteOpts { date: Some(date), warnings: Some(vec![]), ddbj: false };
        let res = formats::write_as(id, doc, &mut o);
        match res {
            Err(e) => assert_eq!(w["err"].as_str(), Some(e.as_str()), "{what}: {id} error"),
            Ok(text) => {
                assert!(w.get("err").is_none(), "{what}: {id}: JS error {} but Rust wrote text", w["err"]);
                check_text(&text, &w["out"], &format!("{what}: {id} text"));
                check_pin(&serde_json::to_value(o.warnings.unwrap()).unwrap(), &w["warnings"], &format!("{what}: {id} warnings"));
                let r = parsed_value(formats::parse(&format!("x.{}", writer_ext(id)), text.as_bytes(), None));
                check_pin_run(r, &w["reparse"], &format!("{what}: {id} reparse"));
            }
        }
    }
}

#[test]
fn writers_match_js() {
    #[derive(Deserialize)]
    struct Case { doc: Box<RawValue>, expected: Value }
    #[derive(Deserialize)]
    struct Fx { date: [i64; 3], cases: Vec<Case> }
    let fx: Fx = fixture_typed("parity-formats-core-writers.json");
    let date = (fx.date[0] as i32, fx.date[1] as u32, fx.date[2] as u32);
    for (k, c) in fx.cases.iter().enumerate() {
        let doc: Doc = serde_json::from_str(c.doc.get()).unwrap_or_else(|e| panic!("doc {k}: {e}"));
        // the document survives a trip through the Rust model unchanged
        assert_eq!(serde_json::to_value(&doc).unwrap(), serde_json::from_str::<Value>(c.doc.get()).unwrap(), "doc {k} round trip");
        check_writers(&doc, date, &c.expected, &format!("writers case {k}"));
    }
}

#[test]
fn gff3_several_records_match_js() {
    #[derive(Deserialize)]
    struct Case { docs: Box<RawValue>, expected: Value }
    let cases: Vec<Case> = fixture_typed("parity-formats-core-gff-multi.json");
    for (k, c) in cases.iter().enumerate() {
        let docs: Vec<Doc> = serde_json::from_str(c.docs.get()).unwrap();
        let mut o = WriteOpts { date: None, warnings: Some(vec![]), ddbj: false };
        let want = &c.expected;
        match formats::write_gff3_records(&docs, &mut o) {
            Err(e) => assert_eq!(want["err"].as_str(), Some(e.as_str()), "multi {k} error"),
            Ok(t) => {
                assert!(want.get("err").is_none(), "multi {k}: JS error {}", want["err"]);
                check_text(&t, &want["out"], &format!("multi {k}"));
                check_pin(&serde_json::to_value(o.warnings.unwrap()).unwrap(), &want["warnings"], &format!("multi {k} warnings"));
                check_pin_run(parsed_value(formats::parse("m.gff3", t.as_bytes(), None)), &want["reparse"], &format!("multi {k} reparse"));
            }
        }
    }
}

#[test]
fn real_files_match_js() {
    let fx = fixture("parity-formats-core-files.json");
    let d = fx["date"].as_array().unwrap();
    let date = (i(&d[0]) as i32, i(&d[1]) as u32, i(&d[2]) as u32);
    for c in fx["cases"].as_array().unwrap() {
        let rel = c["file"].as_str().unwrap();
        let bytes = root_file(rel);
        let name = rel.rsplit('/').next().unwrap();
        let p = formats::parse(name, &bytes, None);
        check_pin_run(parsed_value(p.clone()), &c["parse"], &format!("{rel} parse"));
        check_pin_run(parsed_value(formats::parse(name, &bytes, Some("DNA"))), &c["asDna"], &format!("{rel} as DNA"));
        check_pin_run(parsed_value(formats::parse(name, &bytes, Some("protein"))), &c["asProtein"], &format!("{rel} as protein"));
        if !c["writes"].is_null() {
            let docs = p.unwrap().docs;
            assert_eq!(docs.len(), 1, "{rel}");
            check_writers(&docs[0], date, &c["writes"], rel);
        }
    }
}

#[test]
fn mutated_text_matches_js() {
    for (k, c) in fixture("parity-formats-core-mutated.json").as_array().unwrap().iter().enumerate() {
        let r = parsed_value(formats::parse(c["name"].as_str().unwrap(), c["text"].as_str().unwrap().as_bytes(), c["molecule"].as_str()));
        check_pin_run(r, &c["expected"], &format!("mutated {k} ({}): {:?}", c["name"], c["text"]));
    }
}

#[test]
fn binary_and_legacy_dna_match_js() {
    for (k, c) in fixture("parity-formats-core-binary.json").as_array().unwrap().iter().enumerate() {
        let bytes = base64(c["b64"].as_str().unwrap());
        let r = parsed_value(formats::parse(c["name"].as_str().unwrap(), &bytes, None));
        check_pin_run(r, &c["expected"], &format!("binary {k} ({})", c["name"]));
    }
}

#[test]
fn format_detection_windows_match_js() {
    for (k, c) in fixture("parity-formats-core-detect.json").as_array().unwrap().iter().enumerate() {
        let r = parsed_value(formats::parse(c["name"].as_str().unwrap(), c["text"].as_str().unwrap().as_bytes(), None));
        check_pin_run(r, &c["expected"], &format!("detect {k}"));
    }
}

#[test]
fn helpers_match_js() {
    let fx = fixture("parity-formats-core-misc.json");
    for c in fx["guess"].as_array().unwrap() {
        let (m, low) = formats::guess_molecule(c["letters"].as_str().unwrap(), c["header"].as_str().unwrap());
        let got = if low { json!({ "molecule": m, "guess": "low" }) } else { json!({ "molecule": m }) };
        assert_eq!(got, c["expected"], "{c}");
    }
    for c in fx["threePrime"].as_array().unwrap() {
        assert_eq!(json!(formats::three_prime_pairs(c["primer"].as_str().unwrap(), c["template"].as_str().unwrap(), i(&c["from"]), i(&c["to"]), i(&c["strand"]))), c["expected"], "{c}");
    }
    // the SnapGene formats (dna, rna, prot) are CloneBio's own addition; the JavaScript never wrote them (tests/snapgene_write.rs)
    let sf: Vec<Value> = formats::SAVE_FORMATS.iter().filter(|f| !f.is_binary()).map(|f| json!({ "id": f.id, "label": f.label, "exts": f.exts, "dnaOnly": f.dna_only, "proteinOnly": f.protein_only })).collect();
    assert_eq!(Value::Array(sf), fx["saveFormats"]);
    for c in fx["saveFormatsFor"].as_array().unwrap() {
        let doc = formats::make_doc(DocParts { molecule: c["molecule"].as_str().map(str::to_string), ..DocParts::default() });
        let ids: Vec<&str> = formats::save_formats_for(&doc).iter().filter(|f| !f.is_binary()).map(|f| f.id).collect();
        assert_eq!(json!(ids), c["ids"]);
    }
    let doc = formats::make_doc(DocParts::default());
    assert_eq!(formats::write_as("nope", &doc, &mut WriteOpts::default()).unwrap_err(), fx["writeAsUnknown"].as_str().unwrap());
    assert_eq!(formats::reparse_as("a.fa", b">x\nAC", "x").unwrap_err(), fx["reparseBad"].as_str().unwrap());
    let colors: serde_json::Map<String, Value> = formats::TYPE_COLORS.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    assert_eq!(Value::Object(colors), fx["typeColors"]);
    for c in fx["colorFor"].as_array().unwrap() {
        assert_eq!(json!(formats::color_for_type(c[0].as_str().unwrap())), c[1]);
    }
    for c in fx["parseLocation"].as_array().unwrap() {
        assert_eq!(json!(formats::parse_location(c["t"].as_str().unwrap(), Some(10), false)), c["expected"]);
    }
    // makeDoc
    for c in fx["makeDoc"].as_array().unwrap() {
        let p = &c["p"];
        let features: Vec<Feature> = p["features"].as_array().map(|a| a.iter().map(|x| serde_json::from_value(x.clone()).unwrap()).collect()).unwrap_or_default();
        let d = formats::make_doc(DocParts {
            name: p["name"].as_str().map(str::to_string), molecule: p["molecule"].as_str().map(str::to_string), seq: p["seq"].as_str().map(str::to_string),
            circular: p["circular"].as_i64().is_some_and(|x| x != 0), features, primers: vec![], meta: Meta::default(),
        });
        assert_eq!(serde_json::to_value(d).unwrap(), c["expected"]);
    }
    // needsMoleculeAnswer
    let mut d = formats::make_doc(DocParts::default());
    assert!(!formats::needs_molecule_answer(&d));
    d.meta.guess = Some("low".into());
    assert!(formats::needs_molecule_answer(&d));
}
