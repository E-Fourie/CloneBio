//! Linter bar, selection HUD and the self-test.
use clonebio_core::{docheck::*, formats, selftest, thermo};
use serde_json::Value;

fn fx() -> Value { serde_json::from_str(include_str!("fixtures/design-oracle.json")).unwrap() }

#[test]
fn self_test_passes_and_is_quick() {
    let r = selftest::run();
    for c in &r.checks { assert!(c.ok, "{}: {}", c.name, c.detail) }
    assert!(r.checks.len() >= 8);
    println!("{} checks in {} us", r.checks.len(), r.micros);
    assert!(r.micros < 2_000_000);
}

fn doc_of(seq: &str, cds: (i64, i64), strand: i64, circular: bool) -> formats::Doc {
    let mut d = formats::make_doc(formats::DocParts { name: Some("t".into()), seq: Some(seq.into()), circular, ..Default::default() });
    d.features.push(formats::Feature::new("CDS", "orf", strand, vec![clonebio_core::location::Part::new(cds.0, cds.1, strand)], formats::Quals::new()));
    d
}

#[test]
fn linter_finds_planted_internal_sites_with_a_fix() {
    let f = fx();
    let c = &f["cases"][0];
    let reg = &c["regions"][0];
    let d = doc_of(c["seq"].as_str().unwrap(), (reg["from"].as_i64().unwrap(), reg["to"].as_i64().unwrap()), 1, false);
    let p = lint(&d);
    let site = p.iter().find(|x| x.code == "internal-site").expect("a site problem");
    assert!(site.message.contains("3 internal BsaI sites"), "{}", site.message);
    match &site.fix { Some(Fix::Domesticate { enzymes }) => assert!(enzymes.contains(&"BsaI".to_string())), other => panic!("{other:?}") }
    // the spacer site outside the ORF is not counted: planted 3 inside, 1 outside
    assert!(!p.iter().any(|x| x.code == "stop-inside"));
}

#[test]
fn linter_finds_a_stop_inside_and_ambiguity() {
    let d = doc_of("ATGAAATAGAAATTTTAA", (0, 18), 1, false);
    assert!(lint(&d).iter().any(|p| p.code == "stop-inside" && p.severity == Severity::High));
    let d = doc_of("ATGAAANNNTTTTAA", (0, 15), 1, false);
    assert!(lint(&d).iter().any(|p| p.code == "ambiguous"));
    let clean = doc_of("ATGAAATTTTAA", (0, 12), 1, false);
    assert!(lint(&clean).is_empty(), "{:?}", lint(&clean));
}

#[test]
fn selection_numbers_match_hand_and_biopython() {
    let cond = serde_json::to_value(thermo::load_conditions(None)).unwrap();
    let d = formats::make_doc(formats::DocParts { name: Some("s".into()), seq: Some("GGGATGAAATTTGGGTAACCC".into()), ..Default::default() });
    // ATG AAA TTT GGG TAA = M K F G *  (Biopython: Seq("ATGAAATTTGGGTAA").translate() == "MKFG*")
    let s = selection_summary(&d, 3, 18, &cond);
    assert_eq!(s.length, 15);
    assert_eq!(s.translation, "MKFG*");
    assert!((s.gc_percent - 4.0 / 15.0 * 100.0).abs() < 1e-9, "{}", s.gc_percent); // G of ATG and the three of GGG
    assert_eq!(s.tm_kind, "nn");
    assert!(s.tm.unwrap() > 20.0 && s.tm.unwrap() < 70.0);
    // over the origin of a circle
    let c = formats::make_doc(formats::DocParts { name: Some("c".into()), seq: Some("AAATGCC".into()), circular: true, ..Default::default() });
    let w = selection_summary(&c, 5, 3, &cond);
    assert_eq!(w.length, 5); // CC + AAA ... = "CC"+"AAA"
    assert_eq!(w.translation, "P"); // CCAAA: CCA = P, AA left over
    let long = selection_summary(&formats::make_doc(formats::DocParts { name: Some("l".into()), seq: Some("ACGT".repeat(40)), ..Default::default() }), 0, 160, &cond);
    assert_eq!(long.tm_kind, "long");
}
