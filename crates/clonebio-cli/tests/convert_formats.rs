//! `convert` writes the Export formats (xdna, ApE, SBOL 2, GTF, CSV, FASTQ, GCG, alignments) and `convert` reads them back.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap() }
fn run(args: &[&str]) -> Value {
    let o = Command::new(env!("CARGO_BIN_EXE_clonebio")).args(args).output().unwrap();
    serde_json::from_slice(&o.stdout).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&o.stdout)))
}

#[test]
fn convert_writes_the_export_formats_and_reads_them_back() {
    let dir = std::env::temp_dir().join(format!("clonebio-convert-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = root().join("crates/clonebio-core/tests/corpus/golden/seq/small-circular.gb").to_string_lossy().into_owned();
    let want = run(&["info", &src])["result"].clone();
    let len = want["records"][0]["length"].clone();
    for ext in ["xdna", "ape", "sbol", "gtf", "csv", "fastq", "gcg", "bed"] {
        let out = dir.join(format!("out.{ext}")).to_string_lossy().into_owned();
        let r = run(&["convert", &src, &out]);
        assert_eq!(r["ok"], true, "{ext}: {r}");
        assert!(std::fs::metadata(&out).unwrap().len() > 0, "{ext}");
        // the formats that hold a sequence read back with the same length
        if ["xdna", "ape", "sbol", "gcg", "fastq"].contains(&ext) {
            let back = run(&["info", &out]);
            assert_eq!(back["ok"], true, "{ext}: {back}");
            assert_eq!(back["result"]["records"][0]["length"], len, "{ext}");
        }
    }
    // --format names one when the extension does not
    let out = dir.join("noext").to_string_lossy().into_owned();
    assert_eq!(run(&["convert", &src, &out, "--format", "stockholm"])["ok"], true);
    // sequences of different lengths are not an alignment, and the message says so
    let fa = dir.join("two.fa");
    std::fs::write(&fa, ">a\nACGTACGT\n>b\nACGT\n").unwrap();
    let bad = run(&["convert", fa.to_str().unwrap(), &out, "--format", "clustal"]);
    assert_eq!(bad["ok"], false);
    assert!(bad.to_string().contains("same length"), "{bad}");
    let list = run(&["formats", "--all", "true"]);
    let ids: Vec<&str> = list["result"]["formats"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect();
    for id in ["xdna", "ape", "sbol2", "gtf", "features-csv", "fastq", "gcg", "clustal", "stockholm", "phylip"] { assert!(ids.contains(&id), "{id}") }
    std::fs::remove_dir_all(&dir).ok();
}
