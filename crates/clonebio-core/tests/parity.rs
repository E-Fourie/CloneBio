//! The Rust core must give exactly what the JavaScript gives. Fixtures come from `node d415f88:scripts/rust-parity-gen.js`.
mod common;

use clonebio_core::{digest, dna, enzymes};
use serde_json::{json, Value};

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&common::read_fixture(&p)).unwrap()
}

#[test]
fn digests_match_js() {
    for (i, c) in fixture("parity-digest.json").as_array().unwrap().iter().enumerate() {
        let names: Vec<String> = c["names"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        let o = &c["opts"];
        let opts = digest::DigestOpts {
            partial: o["partial"].as_bool().unwrap(), dam: o["dam"].as_bool().unwrap(),
            dcm: o["dcm"].as_bool().unwrap(), skip_blocked: o["skipBlocked"].as_bool().unwrap(),
        };
        let got = serde_json::to_value(digest::digest(c["seq"].as_str().unwrap(), c["circular"].as_bool().unwrap(), &names, opts)).unwrap();
        assert_eq!(got, c["expected"], "digest case {i}: {names:?} circular={} partial={}", c["circular"], opts.partial);
    }
}

#[test]
fn sites_match_js() {
    for (i, c) in fixture("parity-sites.json").as_array().unwrap().iter().enumerate() {
        let (seq, circ) = (c["seq"].as_str().unwrap(), c["circular"].as_bool().unwrap());
        for (e, want) in enzymes::catalog().iter().zip(c["expected"].as_array().unwrap()) {
            let got = serde_json::to_value(enzymes::find_sites(seq, circ, e)).unwrap();
            assert_eq!(&got, want, "sites case {i}, enzyme {}", e.name);
        }
    }
}

#[test]
fn dna_matches_js() {
    for (i, c) in fixture("parity-dna.json").as_array().unwrap().iter().enumerate() {
        let raw = c["raw"].as_str().unwrap();
        assert_eq!(serde_json::to_value(dna::clean_dna(raw)).unwrap(), c["clean"], "clean {i}");
        assert_eq!(serde_json::to_value(dna::clean_dna_with(raw, dna::CleanOpts { gaps_as_n: true, rna: true })).unwrap(), c["cleanGapsN"], "gapsN {i}");
        assert_eq!(serde_json::to_value(dna::clean_dna_with(raw, dna::CleanOpts { gaps_as_n: false, rna: false })).unwrap(), c["cleanGapsDrop"], "gapsDrop {i}");
        let seq = c["clean"]["seq"].as_str().unwrap();
        assert_eq!(json!(dna::reverse_complement(seq)), c["rc"]);
        assert_eq!(json!(dna::complement(seq)), c["comp"]);
        for f in 0..3 { assert_eq!(json!(dna::translate(seq, f)), c["tr"][f], "translate {i} frame {f}"); }
        assert_eq!(dna::gc_fraction(seq), c["gc"].as_f64().unwrap(), "gc {i}");
    }
}

#[test]
fn name_order_matches_js_locale_compare() {
    let want: Vec<String> = fixture("parity-name-order.json").as_array().unwrap().iter().map(|v| v.as_str().unwrap().into()).collect();
    let mut got: Vec<String> = enzymes::catalog().iter().map(|e| e.name.clone()).collect();
    got.sort_by(|a, b| enzymes::locale_compare(a, b));
    assert_eq!(got, want);
}
