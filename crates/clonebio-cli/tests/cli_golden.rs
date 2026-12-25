//! Runs the compiled `clonebio` binary over the committed cases and requires the output to be byte-identical
//! to the committed files in crates/clonebio-core/tests/corpus/cli-golden (frozen: they were produced by the
//! JavaScript CLI, see docs/rust-rewrite/TESTING.md).
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap() }
fn seq(name: &str) -> String { root().join("crates/clonebio-core/tests/corpus/golden/seq").join(name).to_string_lossy().into_owned() }
fn gold(name: &str) -> String { std::fs::read_to_string(root().join("crates/clonebio-core/tests/corpus/cli-golden").join(name)).unwrap() }

struct Run { code: i32, out: String, json: Value }
fn run(args: &[&str]) -> Run {
    let o = Command::new(env!("CARGO_BIN_EXE_clonebio")).args(args).output().unwrap();
    assert!(o.stderr.is_empty(), "stderr: {}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8(o.stdout).unwrap();
    let json = serde_json::from_str(&out).unwrap();
    Run { code: o.status.code().unwrap(), out, json }
}
fn keys(v: &Value) -> Vec<&str> { v.as_object().unwrap().keys().map(|s| s.as_str()).collect() }

#[test]
fn golden_cases() {
    let cases: Vec<(&str, Vec<String>)> = vec![
        ("info-small-circular", vec!["info".into(), seq("small-circular.gb")]),
        ("info-multirecord", vec!["info".into(), seq("multirecord.gb")]),
        ("info-gff3", vec!["info".into(), seq("with-fasta.gff3")]),
        ("features-linear-joins", vec!["features".into(), seq("linear-joins.gb")]),
        ("features-gff3", vec!["features".into(), seq("with-fasta.gff3")]),
        ("digest-ecori-hindiii", vec!["digest".into(), seq("small-circular.gb"), "--enzymes".into(), "EcoRI,HindIII,NotAnEnzyme".into()]),
        ("digest-partial", vec!["digest".into(), seq("small-circular.gb"), "--enzymes".into(), "EcoRI,HindIII".into(), "--partial".into()]),
        ("tm-default", vec!["tm".into(), "ATGCGTACGTTAGCCTAGG".into()]),
        ("tm-reference", vec!["tm".into(), "CGATCGATCGATCG".into(), "--preset".into(), "reference-1M".into()]),
        ("translate-plus", vec!["translate".into(), "ATGGCCATTGTAATGGGCCGCTGA".into()]),
        ("translate-minus-frame1", vec!["translate".into(), "ATGGCCATTGTAATGGGCCGCTGAA".into(), "--strand".into(), "-".into(), "--frame".into(), "1".into()]),
        ("formats", vec!["formats".into()]),
    ];
    for (name, argv) in cases {
        let a: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        let r = run(&a);
        assert_eq!(r.code, 0, "{name}: {}", r.out);
        // the Rust CLI lists more formats than the Node one (it also writes SnapGene and others), so `formats` has its own golden file
        let want = if name == "formats" { std::fs::read_to_string(root().join("crates/clonebio-cli/tests/golden/formats.json")).unwrap() } else { gold(&format!("{name}.json")) };
        assert_eq!(r.out, want, "{name} differs from its golden file");
    }
}

#[test]
fn one_document_fixed_keys() {
    let ok = run(&["version"]);
    assert_eq!(keys(&ok.json), ["ok", "command", "result", "warnings"]);
    assert!(ok.out.ends_with("}\n") && ok.out.split('\n').count() == 2);
    let bad = run(&["info", &seq("nonexistent.gb")]);
    assert_eq!(keys(&bad.json), ["ok", "command", "error", "warnings"]);
    assert_eq!(bad.json["error"]["code"], "READ_FAILED");
}

#[test]
fn exit_codes() {
    let sc = seq("small-circular.gb");
    assert_eq!(run(&["version"]).code, 0);
    assert_eq!(run(&[]).code, 0);
    assert_eq!(run(&["nope"]).code, 2);
    assert_eq!(run(&["info"]).code, 2);
    assert_eq!(run(&["info", "a", "b"]).code, 2);
    assert_eq!(run(&["info", "x", "--bogus"]).code, 2);
    assert_eq!(run(&["digest", &sc]).code, 2);
    assert_eq!(run(&["tm", "ACGT", "--mono-mm", "lots"]).code, 2);
    assert_eq!(run(&["translate", "ATG", "--frame", "5"]).code, 2);
    assert_eq!(run(&["info", &seq("nonexistent.gb")]).code, 1);
    assert_eq!(run(&["digest", &sc, "--enzymes", "Nope"]).code, 1);
    assert_eq!(run(&["tm", "A"]).code, 1);
    assert_eq!(run(&["digest", &seq("genpept.gp"), "--enzymes", "EcoRI"]).code, 1);
}

#[test]
fn behaviours() {
    let i = &run(&["info", &seq("multirecord.gb")]).json["result"];
    assert_eq!(i["records"], 3);
    assert_eq!(i["items"].as_array().unwrap().len(), 3);
    let f = run(&["features", &seq("small-circular.gb")]).json;
    let feats = f["result"]["items"][0]["features"].as_array().unwrap();
    let origin = feats.iter().find(|x| x["type"] == "rep_origin").unwrap();
    assert_eq!(origin["soTerm"], "origin_of_replication");
    assert_eq!(origin["soAccession"], "SO:0000296");
    assert!(feats.iter().all(|x| x["start"].as_i64().unwrap() >= 1 && x["end"].as_i64() >= x["start"].as_i64()));

    let r = run(&["digest", &seq("small-circular.gb"), "--enzymes", "ecori hindiii"]).json;
    let total: i64 = r["result"]["fragments"].as_array().unwrap().iter().map(|x| x["length"].as_i64().unwrap()).sum();
    assert_eq!(total, 2657);

    let t = run(&["tm", "ATGCGTACGTTAGCCTAGG", "--mg-mm", "2.5", "--primer-nm", "250"]).json;
    assert!(t["result"]["assumptions"].as_array().unwrap().len() >= 3);
    assert!(t["result"]["footer"].as_str().unwrap().contains("SantaLucia"));

    assert_eq!(run(&["translate", "ATGGCCTGA"]).json["result"]["protein"], "MA*");
    assert_eq!(run(&["translate", "xATGGCCTGA", "--frame", "1"]).json["result"]["protein"], "MA*");
    assert_eq!(run(&["translate", "TCAGGCCAT", "--strand", "-"]).json["result"]["protein"], "MA*");
    let w = &run(&["translate", "ATGZZZTGA"]).json["warnings"];
    assert!(w.as_array().unwrap().iter().any(|x| x["code"] == "SEQ_INVALID"));
    assert_eq!(run(&["translate", &seq("genpept.gp")]).code, 1);
}

fn tempdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cb-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn convert_cases() {
    let dir = tempdir("convert");
    let p = |n: &str| dir.join(n).to_string_lossy().into_owned();
    let sc = seq("small-circular.gb");
    let out = p("out.gff3");
    let r = run(&["convert", &sc, &out]);
    assert_eq!(r.code, 0, "{}", r.out);
    assert_eq!(r.json["result"]["outputFormat"], "gff3");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), gold("convert-small-circular.gff3"));
    assert_eq!(r.out, gold("convert-small-circular.json"));
    let lossy = run(&["convert", &sc, &p("x.fa")]);
    assert_eq!(lossy.code, 0);
    assert!(!lossy.json["warnings"].as_array().unwrap().is_empty());
    let same = p("copy.gb");
    std::fs::copy(&sc, &same).unwrap();
    assert_eq!(run(&["convert", &same, &same]).json["error"]["code"], "SAME_FILE");
    assert_eq!(std::fs::read(&same).unwrap(), std::fs::read(&sc).unwrap());
    assert_eq!(run(&["convert", &same, &p("y.unknownext")]).json["error"]["code"], "FORMAT_UNKNOWN");
    assert_eq!(run(&["convert", &same, &p("y.out"), "--format", "nope"]).json["error"]["code"], "FORMAT_UNKNOWN");
    assert_eq!(run(&["convert", &same, &p("z.out"), "--format", "embl"]).json["result"]["outputFormat"], "embl");
    for e in std::fs::read_dir(&dir).unwrap() { assert!(!e.unwrap().file_name().to_string_lossy().contains(".tmp-")) }
    let multi = run(&["convert", &seq("multirecord.gb"), &p("m.fa")]);
    assert!(multi.json["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "RECORDS_SKIPPED"));
    assert_eq!(run(&["info", &out]).json["result"]["items"][0]["length"], 2657);
    let _ = std::fs::remove_dir_all(&dir);
}
