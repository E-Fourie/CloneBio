//! RNA folding: the energy model against RNAfold 2.7.0 (`-d2`), and known structures.
use clonebio_core::rnafold::{eval_rna, fold_rna};
use serde_json::Value;

fn fixture() -> Vec<Value> { serde_json::from_str(include_str!("fixtures/rnafold_crosscheck.json")).unwrap() }

/// RNAfold's MFE equals ours for every sequence of the fixture (made with `RNAfold -d2 --noPS`, which is RNAfold's default).
#[test]
fn mfe_matches_rnafold() {
    let mut bad = vec![];
    for r in fixture() {
        let (name, seq, want) = (r["name"].as_str().unwrap(), r["seq"].as_str().unwrap(), r["mfe"].as_f64().unwrap());
        let got = fold_rna(seq).unwrap();
        if (got.mfe_kcal_mol - want).abs() > 1e-9 { bad.push(format!("{name}: ours {} RNAfold {want}\n  {}\n  {}", got.mfe_kcal_mol, got.dot_bracket, r["structure"].as_str().unwrap())) }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Evaluating RNAfold's own structure gives RNAfold's energy: the loop-by-loop energy function is the same one.
#[test]
fn eval_matches_rnafold() {
    for r in fixture() {
        let (name, seq, st, want) = (r["name"].as_str().unwrap(), r["seq"].as_str().unwrap(), r["structure"].as_str().unwrap(), r["mfe"].as_f64().unwrap());
        let got = eval_rna(seq, st).unwrap();
        assert!((got.mfe_kcal_mol - want).abs() < 1e-9, "{name}: eval {} want {want}", got.mfe_kcal_mol);
        let sum: f64 = got.loops.iter().map(|l| l.kcal).sum();
        assert!((sum - want).abs() < 1e-6, "{name}: loop terms add to {sum}");
    }
}

#[test]
fn trna_cloverleaf() {
    // yeast tRNA-Phe: acceptor stem, D arm, anticodon arm, T arm
    let r = fold_rna("GCGGAUUUAGCUCAGUUGGGAGAGCGCCAGACUGAAGAUCUGGAGGUCCUGUGUUCGAUCCACAGAAUUCGCACCA").unwrap();
    assert_eq!(r.dot_bracket, "(((((((..((((........)))).(((((.......))))).....(((((.......))))))))))))....");
    assert!((r.mfe_kcal_mol + 22.4).abs() < 1e-9);
    assert_eq!(r.loops.iter().filter(|l| l.kind == "multiloop").count(), 1);
}

#[test]
fn simple_hairpins() {
    let r = fold_rna("GGGCGAAAGCCC").unwrap();
    assert_eq!(r.dot_bracket, "((((....))))");
}

#[test]
fn errors_are_plain() {
    assert!(fold_rna("").is_err());
    assert!(fold_rna("ACGX").unwrap_err().contains("not an RNA base"));
    assert!(eval_rna("GGGAAACCC", "(((...))").is_err());
    assert!(eval_rna("AAAAAAAAA", "(((...)))").unwrap_err().contains("cannot pair"));
    // DNA is read as RNA
    assert_eq!(fold_rna("GGGCTTCGGCCC").unwrap().sequence, "GGGCUUCGGCCC");
    // too short to fold: no pairs, energy 0
    assert_eq!(fold_rna("GGAC").unwrap().mfe_kcal_mol, 0.0);
}
