//! numfmt, pathrules, ids, hash and sha256 must give exactly what the JavaScript gives.
//! Fixtures: `d415f88:scripts/parity/formats-misc.js` (run by `node d415f88:scripts/rust-parity-gen.js`).
mod common;

use clonebio_core::numfmt::{self, FormatOpts, Numfmt};
use clonebio_core::{hash, ids, pathrules, sha256};
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}

// JSON writes the number 5 for both JS 5 and Rust 5.0, but serde_json keeps an integer and a float apart, so every number is
// compared as an f64 (-0 equals 0, as JS JSON.stringify writes it); NaN is already null on both sides.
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
fn s(v: &Value) -> &str { v.as_str().unwrap() }
fn dec(v: &Value) -> Option<char> { v.as_str().and_then(|x| x.chars().next()) }

// ── sha256 and hash ──
#[test]
fn sha256_matches_js() {
    let f = fixture("parity-formats-misc-sha256.json");
    for (i, c) in f["bytes"].as_array().unwrap().iter().enumerate() {
        let b: Vec<u8> = c["bytes"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect();
        assert_eq!(sha256::sha256_hex(&b), s(&c["sha"]), "sha256 bytes case {i}");
        assert_eq!(hash::sha256_hex(&b), s(&c["hash"]), "hash case {i}");
    }
    for c in f["texts"].as_array().unwrap() {
        assert_eq!(sha256::sha256_hex_str(s(&c["text"])), s(&c["sha"]), "sha256 of {:?}", c["text"]);
    }
}

#[test]
fn sha256_published_vectors() {
    assert_eq!(sha256::sha256_hex_str(""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256::sha256_hex_str("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(sha256::sha256_hex_str("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    assert_eq!(sha256::sha256_hex(&vec![b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

// ── ids ──
#[test]
fn ids_generator_matches_js() {
    let f = fixture("parity-formats-misc-ids.json");
    for (i, c) in f["gen"].as_array().unwrap().iter().enumerate() {
        let salt = c["salt"].as_u64().unwrap();
        let times: Vec<f64> = c["times"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let (mut k, mut t) = (0u64, 0usize);
        let mut g = ids::create(
            || { let v = times[t.min(times.len() - 1)]; t += 1; v },
            |n| (0..n).map(|_| { let b = ((k * 167 + salt * 13 + 5) & 255) as u8; k += 1; b }).collect(),
        );
        let want = c["expected"].as_array().unwrap();
        for (j, w) in want.iter().enumerate() {
            assert_eq!(g.next(), s(w), "ids case {i} call {j}");
        }
    }
}

#[test]
fn ids_text_checks_match_js() {
    let f = fixture("parity-formats-misc-ids.json");
    for c in f["text"].as_array().unwrap() {
        let t = s(&c["text"]);
        assert_eq!(ids::is_valid(t), c["isValid"].as_bool().unwrap(), "isValid {t:?}");
        assert_eq!(ids::normalise(t).map(Value::from).unwrap_or(Value::Null), c["normalise"], "normalise {t:?}");
    }
}

// ── numfmt ──
fn pv(p: &numfmt::Parsed) -> Value { serde_json::to_value(p).unwrap() }

#[test]
fn numfmt_parse_matches_js() {
    let f = fixture("parity-formats-misc-numfmt.json");
    for c in f["parse"].as_array().unwrap() {
        let (t, d) = (s(&c["text"]), dec(&c["decimal"]));
        same(pv(&numfmt::parse(t, d)), &c["parse"], format!("parse {t:?} {d:?}"));
        same(json!(numfmt::parse_number(t, d)), &c["number"], format!("parseNumber {t:?} {d:?}"));
        same(json!(numfmt::parse_integer(t, d)), &c["integer"], format!("parseInteger {t:?} {d:?}"));
    }
    for c in f["nums"].as_array().unwrap() {
        let t = s(&c["text"]);
        same(json!(numfmt::num(t)), &c["num"], format!("num {t:?}"));
        same(json!(numfmt::int(t)), &c["int"], format!("int {t:?}"));
    }
    for c in f["other"].as_array().unwrap() {
        let v = if c["isUndefined"].as_bool().unwrap() { Value::Null } else { c["value"].clone() };
        let got = match v.as_str() {
            Some("__NaN") => numfmt::parse_f64(f64::NAN),
            Some("__Infinity") => numfmt::parse_f64(f64::INFINITY),
            _ => numfmt::parse_value(&v, None),
        };
        same(pv(&got), &c["parse"], format!("parse of non-text {v}"));
    }
}

fn special(v: &Value) -> f64 {
    match v.as_str() {
        Some("NaN") => f64::NAN,
        Some("Infinity") => f64::INFINITY,
        Some("-Infinity") => f64::NEG_INFINITY,
        Some("-0") => -0.0,
        _ => v.as_f64().unwrap(),
    }
}
fn opts_of(o: &Value) -> FormatOpts {
    let mut f = FormatOpts::default();
    if let Some(o) = o.as_object() {
        f.locale = o.get("locale").map(|x| x.as_str().unwrap().to_string());
        f.maximum_fraction_digits = o.get("maximumFractionDigits").map(|x| x.as_i64().unwrap());
        f.minimum_fraction_digits = o.get("minimumFractionDigits").map(|x| x.as_i64().unwrap());
        if let Some(g) = o.get("grouping") { f.grouping = g.as_bool().unwrap(); }
    }
    f
}

#[test]
fn numfmt_format_matches_js() {
    let f = fixture("parity-formats-misc-numfmt.json");
    let nf = Numfmt::new();
    for c in f["fmt"].as_array().unwrap() {
        let n = special(&c["n"]);
        assert_eq!(nf.format(n, &opts_of(&c["opts"])), s(&c["out"]), "format {} {}", c["n"], c["opts"]);
    }
}

#[test]
fn numfmt_locale_state_matches_js() {
    let f = fixture("parity-formats-misc-numfmt.json");
    for c in f["setl"].as_array().unwrap() {
        let mut nf = Numfmt::new();
        nf.set_locale(c["locale"].as_str().unwrap_or(""));
        assert_eq!(nf.get_locale(), s(&c["get"]), "getLocale after {}", c["locale"]);
        assert_eq!(nf.default_decimal("").to_string(), s(&c["decimal"]), "defaultDecimal under {}", c["locale"]);
        for x in c["formats"].as_array().unwrap() {
            assert_eq!(nf.format(x["n"].as_f64().unwrap(), &FormatOpts::default()), s(&x["out"]), "format under {}", c["locale"]);
        }
        for x in c["input"].as_array().unwrap() {
            let t = s(&x["text"]);
            let got = json!({
                "numberType": { "value": nf.from_input(t, true), "int": nf.int_from_input(t, true) },
                "textType": { "value": nf.from_input(t, false), "int": nf.int_from_input(t, false) },
            });
            let mut want = x.clone();
            want.as_object_mut().unwrap().remove("text");
            same(got, &want, format!("fromInput {t:?} under {}", c["locale"]));
        }
    }
}

#[test]
fn numfmt_default_decimal_and_input_string_match_js() {
    let f = fixture("parity-formats-misc-numfmt.json");
    let nf = Numfmt::new();
    for c in f["dd"].as_array().unwrap() {
        assert_eq!(nf.default_decimal(s(&c["locale"])).to_string(), s(&c["out"]), "defaultDecimal {}", c["locale"]);
    }
    for c in f["tis"].as_array().unwrap() {
        assert_eq!(numfmt::to_input_string(special(&c["n"])), s(&c["out"]), "toInputString {}", c["n"]);
    }
}

// ── pathrules ──
#[test]
fn pathrules_matches_js() {
    let f = fixture("parity-formats-misc-pathrules.json");
    assert_eq!(pathrules::SIDECAR, s(&f["consts"]["SIDECAR"]));
    assert_eq!(pathrules::TEMP_PREFIX, s(&f["consts"]["TEMP_PREFIX"]));
    assert_eq!(json!(pathrules::SKIP_DIRS), f["consts"]["SKIP_DIRS"]);
    for c in f["sanitise"].as_array().unwrap() {
        let max = c["max"].as_u64().map(|m| m as usize).unwrap_or(120);
        assert_eq!(pathrules::sanitise_name(Some(s(&c["text"])), s(&c["platform"]), max), s(&c["out"]), "sanitiseName {:?} {} {}", c["text"], c["platform"], c["max"]);
    }
    for c in f["check"].as_array().unwrap() {
        same(serde_json::to_value(pathrules::check_name(Some(s(&c["name"])), s(&c["platform"]))).unwrap(), &c["out"], format!("checkName {:?} {}", c["name"], c["platform"]));
    }
    for c in f["safe"].as_array().unwrap() {
        let got = pathrules::safe_file_name(Some(s(&c["name"])), s(&c["platform"]));
        match c.get("throws") {
            Some(m) => assert_eq!(got, Err(s(m).to_string()).map_err(|e: String| format!("TypeError: {e}")), "safeFileName {:?} should throw", c["name"]),
            None => assert_eq!(got, Ok(s(&c["out"]).to_string()), "safeFileName {:?} {}", c["name"], c["platform"]),
        }
    }
    for c in f["key"].as_array().unwrap() {
        assert_eq!(pathrules::path_key(s(&c["text"]), s(&c["platform"])), s(&c["out"]), "pathKey {:?} {}", c["text"], c["platform"]);
    }
    for c in f["app"].as_array().unwrap() {
        let n = s(&c["name"]);
        assert_eq!(pathrules::is_app_name(n), c["isApp"].as_bool().unwrap(), "isAppName {n:?}");
        assert_eq!(pathrules::listable(n, false), c["listable"].as_bool().unwrap(), "listable {n:?}");
        assert_eq!(pathrules::listable(n, true), c["listableDir"].as_bool().unwrap(), "listable dir {n:?}");
    }
    for c in f["rels"].as_array().unwrap() {
        // a value that is not text is refused in the JS; Rust takes text only, so that case is a type error here
        let got = if c.get("nonString").is_some() { false } else { pathrules::check_rel(s(&c["rel"])) };
        assert_eq!(got, c["out"].as_bool().unwrap(), "checkRel {:?}", c["rel"]);
    }
    for c in f["paths"].as_array().unwrap() {
        let (p, pl) = (s(&c["path"]), s(&c["platform"]));
        same(serde_json::to_value(pathrules::check_length(p, pl)).unwrap(), &c["length"], format!("checkLength {p:?} {pl}"));
        assert_eq!(pathrules::long_path(p, pl), s(&c["long"]), "longPath {p:?} {pl}");
    }
    for c in f["nfc"].as_array().unwrap() {
        assert_eq!(pathrules::nfc(s(&c["text"])), s(&c["out"]), "nfc {:?}", c["text"]);
    }
    // null and undefined names
    let n = &f["nulls"][0];
    assert_eq!(pathrules::sanitise_name(None, "darwin", 120), s(&n["sanitise"]));
    same(serde_json::to_value(pathrules::check_name(None, "win32")).unwrap(), &n["check"], "checkName null");
    assert_eq!(pathrules::safe_file_name(None, "darwin").unwrap(), s(&n["safe"]));
}
