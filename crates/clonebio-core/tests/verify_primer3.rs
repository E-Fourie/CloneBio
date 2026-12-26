//! qPCR/primer thermodynamics against primer3-py (Primer3 library): Tm and GC must match; the hairpin and
//! self-dimer values are a simpler screening model and are checked only for agreement in trend (see
//! docs/rust-rewrite/VERIFICATION.md for the measured deviations).
use clonebio_core::{assay, fold};
use serde_json::Value;

fn fixture() -> Vec<Value> { serde_json::from_str::<Value>(include_str!("fixtures/primer3_crosscheck.json")).unwrap()["oligos"].as_array().unwrap().clone() }

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let num: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    num / (a.iter().map(|x| (x - ma).powi(2)).sum::<f64>().sqrt() * b.iter().map(|y| (y - mb).powi(2)).sum::<f64>().sqrt())
}

#[test]
fn tm_and_gc_match_primer3() {
    let cond = assay::conditions(&Value::Null, 3.0, 400.0);
    for r in fixture() {
        let s = r["seq"].as_str().unwrap();
        let o = assay::describe(s, 0, s.len(), 1, &cond);
        assert!((o.tm - r["tm"].as_f64().unwrap()).abs() <= 0.06, "{s}: Tm ours {} primer3 {}", o.tm, r["tm"]);
        assert!((o.gc - r["gc"].as_f64().unwrap()).abs() <= 0.06, "{s}: GC");
    }
}

#[test]
fn hairpin_and_dimer_track_primer3() {
    let (mut h, mut ph, mut d, mut pd) = (vec![], vec![], vec![], vec![]);
    for r in fixture() {
        let s = r["seq"].as_str().unwrap();
        h.push(fold::hairpin(s).dg); ph.push(r["hairpinDg"].as_f64().unwrap());
        d.push(fold::dimer(s, s).dg); pd.push(r["homodimerDg"].as_f64().unwrap());
    }
    assert!(pearson(&h, &ph) > 0.8, "hairpin correlation {}", pearson(&h, &ph));
    assert!(pearson(&d, &pd) > 0.75, "dimer correlation {}", pearson(&d, &pd));
    // the screen is never harsher than primer3 by much: no oligo we call a strong hairpin (< -3) is a weak one for primer3 (> -1)
    for (a, b) in h.iter().zip(&ph) { assert!(!(*a < -3.0 && *b > -1.0), "ours {a}, primer3 {b}") }
}

/// The non-negative least squares behind Sanger ICE against scipy.optimize.nnls on 25 random problems.
#[test]
fn nnls_matches_scipy() {
    let f: Value = serde_json::from_str(include_str!("fixtures/nnls_scipy.json")).unwrap();
    for (i, c) in f["cases"].as_array().unwrap().iter().enumerate() {
        let a: Vec<Vec<f64>> = c["A"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect()).collect();
        let b: Vec<f64> = c["b"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let want: Vec<f64> = c["x"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let got = clonebio_core::crispr::ice::nnls(&a, &b);
        let res = |x: &[f64]| -> f64 { a.iter().zip(&b).map(|(r, bb)| (r.iter().zip(x).map(|(p, q)| p * q).sum::<f64>() - bb).powi(2)).sum::<f64>().sqrt() };
        assert!(got.iter().all(|v| *v >= 0.0), "case {i}");
        assert!(res(&got) <= res(&want) * (1.0 + 1e-6) + 1e-9, "case {i}: residual ours {} scipy {}", res(&got), res(&want));
        for (g, w) in got.iter().zip(&want) { assert!((g - w).abs() < 1e-4, "case {i}: ours {got:?} scipy {want:?}") }
    }
}
