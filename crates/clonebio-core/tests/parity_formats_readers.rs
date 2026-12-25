//! readers (GTF, BED, VCF, FASTQ), fileheader and abif must give exactly what the JavaScript gives.
//! Fixtures: `d415f88:scripts/parity/formats-readers.js` (run by `node d415f88:scripts/rust-parity-gen.js`).
//! Every refusal is compared by error code, line number and message.
mod common;

use clonebio_core::readers::{self, ReadError, ReadOpts};
use clonebio_core::{abif, fileheader};
use serde::Serialize;
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}

// serde_json keeps integers and floats apart; JS has one number type, so numbers are compared as f64 (NaN and infinity are null on both sides).
fn canon(v: Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.into_iter().map(canon).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, canon(v))).collect()),
        o => o,
    }
}
fn same(got: Value, want: &Value, what: impl std::fmt::Display) {
    assert_eq!(canon(got), canon(want.clone()), "{what}");
}
fn opts(v: &Value) -> ReadOpts {
    let mut o = readers::DEFAULTS;
    if let Some(n) = v["maxRecords"].as_u64() { o.max_records = n as usize; }
    if let Some(n) = v["maxLineLength"].as_u64() { o.max_line_length = n as usize; }
    if let Some(n) = v["maxColumns"].as_u64() { o.max_columns = n as usize; }
    o
}
fn err_json(e: &ReadError) -> Value { json!({ "code": e.code, "message": e.message, "line": e.line }) }
fn expect<T: Serialize>(got: Result<T, ReadError>, want: &Value, what: impl std::fmt::Display) {
    let got = match got { Ok(v) => json!({ "ok": serde_json::to_value(v).unwrap() }), Err(e) => json!({ "err": err_json(&e) }) };
    same(got, want, what);
}
fn s(v: &Value) -> &str { v.as_str().unwrap() }

#[test]
fn gtf_matches_js() {
    for (i, c) in fixture("parity-formats-readers-gtf.json").as_array().unwrap().iter().enumerate() {
        expect(readers::parse_gtf(s(&c["text"]), opts(&c["opts"])), &c["expected"], format!("gtf case {i}: {:?}", c["text"]));
    }
}

#[test]
fn gtf_attributes_match_js() {
    for (i, c) in fixture("parity-formats-readers-gtfattrs.json").as_array().unwrap().iter().enumerate() {
        // the JS fixture used line 7 for every error
        expect(readers::gtf_attributes(s(&c["s"]), 7), &c["expected"], format!("attrs case {i}: {:?}", c["s"]));
    }
}

#[test]
fn bed_matches_js() {
    for (i, c) in fixture("parity-formats-readers-bed.json").as_array().unwrap().iter().enumerate() {
        expect(readers::parse_bed(s(&c["text"]), opts(&c["opts"])), &c["expected"], format!("bed case {i}: {:?}", c["text"]));
    }
}

#[test]
fn vcf_matches_js() {
    for (i, c) in fixture("parity-formats-readers-vcf.json").as_array().unwrap().iter().enumerate() {
        expect(readers::parse_vcf(s(&c["text"]), opts(&c["opts"])), &c["expected"], format!("vcf case {i}: {:?}", c["text"]));
    }
}

#[test]
fn fastq_matches_js() {
    for (i, c) in fixture("parity-formats-readers-fastq.json").as_array().unwrap().iter().enumerate() {
        let (text, o) = (s(&c["text"]), opts(&c["opts"]));
        let what = format!("fastq case {i}: {:?} {:?}", c["text"], c["opts"]);
        // the generator: reads one at a time, the error comes out where the JS throws it, and `take` stops early
        let take = c["take"].as_u64();
        let (mut records, mut error) = (Vec::new(), Value::Null);
        if take != Some(0) {
            for r in readers::fastq_records(text, o) {
                match r {
                    Ok(r) => { records.push(serde_json::to_value(r).unwrap()); if take.is_some_and(|t| records.len() as u64 >= t) { break; } }
                    Err(e) => { error = err_json(&e); break; }
                }
            }
        }
        same(json!({ "records": records, "error": error }), &c["gen"], format!("generator, {what}"));
        expect(readers::parse_fastq(text, o), &c["parse"], format!("parse, {what}"));
        expect(readers::fastq_summary(text, o), &c["summary"], format!("summary, {what}"));
    }
}

#[test]
fn feature_converters_match_js() {
    // one counter for the whole run, as the JS module has; the fixture ids are shifted to start at r1
    let mut counter = 0u64;
    for (i, c) in fixture("parity-formats-readers-convert.json").as_array().unwrap().iter().enumerate() {
        let (text, kind) = (s(&c["text"]), s(&c["kind"]));
        let filter = c["filter"].as_str().unwrap_or("");
        let len = c["seqLength"].as_u64();
        let got = match kind {
            "gtf" => serde_json::to_value(readers::gtf_to_features(&readers::parse_gtf(text, readers::DEFAULTS).unwrap().records, filter, len, &mut counter)),
            "bed" => serde_json::to_value(readers::bed_to_features(&readers::parse_bed(text, readers::DEFAULTS).unwrap().records, filter, len, &mut counter)),
            _ => serde_json::to_value(readers::vcf_to_features(&readers::parse_vcf(text, readers::DEFAULTS).unwrap().records, filter, len, &mut counter)),
        }
        .unwrap();
        same(got, &c["expected"], format!("{kind} converter case {i}: {text:?} filter {filter:?} length {len:?}"));
    }
}

#[test]
fn good_region_matches_js() {
    let num = |v: &Value| -> Option<f64> { if v.is_null() { None } else if v == "NaN" { Some(f64::NAN) } else { v.as_f64() } };
    for (i, c) in fixture("parity-formats-readers-goodregion.json").as_array().unwrap().iter().enumerate() {
        let q: Vec<f64> = c["quality"].as_array().unwrap().iter().map(|v| num(v).unwrap()).collect();
        let (from, to) = abif::good_region(&q, num(&c["minQ"]), num(&c["window"]));
        same(json!({ "from": from, "to": to }), &c["expected"], format!("goodRegion case {i}: {:?}", c));
    }
}

fn unb64(t: &str) -> Vec<u8> {
    let val = |c: u8| match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, _ => 63 };
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in t.bytes().filter(|&c| c != b'=') {
        acc = (acc << 6) | val(c) as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    out
}

#[test]
fn file_head_matches_js() {
    for (i, c) in fixture("parity-formats-readers-fileheader.json").as_array().unwrap().iter().enumerate() {
        let bytes = unb64(s(&c["bytes"]));
        let got = fileheader::scan_head(&bytes, c["name"].as_str(), c["size"].as_f64());
        same(serde_json::to_value(got).unwrap(), &c["expected"], format!("fileheader case {i} ({}): {:?}", s(&c["label"]), String::from_utf8_lossy(&bytes)));
    }
}

#[test]
fn abif_matches_js() {
    let f = fixture("parity-formats-readers-abif.json");
    let files: Vec<Vec<u8>> = f["files"].as_array().unwrap().iter().map(|v| unb64(s(v))).collect();
    for (i, c) in f["cases"].as_array().unwrap().iter().enumerate() {
        let b = &files[c["file"].as_u64().unwrap() as usize];
        let b = match c["len"].as_u64() { Some(n) => &b[..n as usize], None => &b[..] };
        let got = match abif::parse(b) { Ok(t) => json!({ "ok": serde_json::to_value(t).unwrap() }), Err(m) => json!({ "err": m }) };
        same(got, &c["expected"], format!("abif case {i} ({})", s(&c["label"])));
    }
}
