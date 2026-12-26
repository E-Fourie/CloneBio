//! SBOL 2 against pySBOL2 1.4.1 (the oracle; see tests/fixtures/sbol2/SOURCES.md).
use clonebio_core::{formats, interchange, sbol2};
use serde_json::Value;

fn fx(n: &str) -> String { std::fs::read_to_string(format!("{}/tests/fixtures/sbol2/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }

#[test]
fn reads_what_pysbol2_wrote() {
    let r = sbol2::read(&fx("pysbol2-demo.xml")).unwrap();
    let e: Value = serde_json::from_str(&fx("pysbol2-demo.json")).unwrap();
    assert_eq!(r.docs.len(), 3);
    for d in &r.docs {
        let key = &e[d.name.as_str()];
        assert!(key.is_object(), "{}", d.name);
        let want = key["elements"].as_str().unwrap().replace('U', "T");
        assert_eq!(d.seq, want, "{} sequence", d.name);
        let types: Vec<&str> = key["types"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
        assert_eq!(d.circular, types.iter().any(|t| t.ends_with("SO:0000988")), "{} topology", d.name);
        assert_eq!(d.meta.definition.as_deref(), key["description"].as_str(), "{}", d.name);
        assert_eq!(d.meta.rna == Some(true), types.iter().any(|t| t.ends_with("RnaRegion")));
        assert_eq!(d.molecule == "protein", types.iter().any(|t| t.ends_with("#Protein")));
        let anns = key["annotations"].as_array().unwrap();
        assert_eq!(d.features.len(), anns.len(), "{} annotations", d.name);
        for a in anns {
            let g = d.features.iter().find(|x| x.name == a["name"].as_str().unwrap()).unwrap();
            let mut want: Vec<(i64, i64)> = a["ranges"].as_array().unwrap().iter().map(|r| (r[0].as_i64().unwrap() - 1, r[1].as_i64().unwrap())).collect();
            let mut got: Vec<(i64, i64)> = g.locations.iter().map(|p| (p.from, p.to)).collect();
            want.sort(); got.sort();
            assert_eq!(got, want, "{}", g.name);
            let o = a["ranges"][0][2].as_str().unwrap();
            assert_eq!(g.strand, if o.ends_with("reverseComplement") { -1 } else { 1 }, "{}", g.name);
        }
    }
    let p = r.docs.iter().find(|d| d.name == "pDemo").unwrap();
    let t = |n: &str| p.features.iter().find(|f| f.name == n).unwrap().r#type.clone();
    assert_eq!((t("demoPromoter").as_str(), t("demoCDS").as_str(), t("two parts").as_str()), ("promoter", "CDS", "RBS"));
    // the file sorts to the annotation order of the sequence, not the order RDF happens to list them
    assert!(p.features.windows(2).all(|w| w[0].locations[0].from <= w[1].locations[0].from));
    assert_eq!(formats::parse("x.xml", fx("pysbol2-demo.xml").as_bytes(), None).unwrap().format, "sbol2");
}

#[test]
fn what_we_write_is_what_we_read_and_matches_the_golden_file() {
    let r = sbol2::read(&fx("pysbol2-demo.xml")).unwrap();
    let ns = "https://example.org/clonebio";
    let text = sbol2::write(&r.docs, ns).unwrap();
    // pySBOL2 loaded and validated this file when it was made (scripts/fixtures/sbol2_check.py)
    let kept = format!("{}/tests/fixtures/sbol2/written-by-clonebio.xml", env!("CARGO_MANIFEST_DIR"));
    if std::env::var("CLONEBIO_WRITE_FIXTURES").is_ok() { std::fs::write(&kept, &text).unwrap() }
    assert_eq!(text, std::fs::read_to_string(&kept).unwrap(), "renew with CLONEBIO_WRITE_FIXTURES=1 and re-run scripts/fixtures/sbol2_check.py");
    let back = sbol2::read(&text).unwrap();
    assert_eq!(back.docs.len(), 3);
    for d in &back.docs {
        let o = r.docs.iter().find(|x| x.name == d.name).unwrap();
        assert_eq!((&d.seq, d.circular, &d.molecule, d.meta.rna, &d.meta.definition), (&o.seq, o.circular, &o.molecule, o.meta.rna, &o.meta.definition));
        let f = |x: &formats::Doc| x.features.iter().map(|f| (f.name.clone(), f.r#type.clone(), f.strand, f.locations.iter().map(|p| (p.from, p.to)).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(f(d), f(o));
    }
    assert!(sbol2::write(&r.docs, "not a url").is_err());
    assert!(sbol2::write(&[], ns).is_err());
}

#[test]
fn a_range_past_the_end_is_skipped_and_said() {
    let t = fx("pysbol2-demo.xml").replace("<sbol:end>109</sbol:end>", "<sbol:end>999</sbol:end>");
    let r = sbol2::read(&t).unwrap();
    assert!(r.warnings.iter().any(|w| w.contains("outside")), "{:?}", r.warnings);
    assert_eq!(r.docs.iter().find(|d| d.name == "pDemo").unwrap().features.len(), 3);
}

#[test]
fn a_feature_over_the_origin_is_two_ranges() {
    let mut doc = formats::parse("a.fa", b">p circular\nACGTACGTACGTACGTACGT\n", None).unwrap().docs.remove(0);
    assert!(doc.circular);
    doc.features.push(formats::Feature::new("misc_feature", "wrap", 1, vec![formats::Part::new(16, 4, 1)], formats::Quals::new()));
    let t = sbol2::write(&[doc], "https://example.org/x").unwrap();
    let back = sbol2::read(&t).unwrap();
    let mut got: Vec<(i64, i64)> = back.docs[0].features[0].locations.iter().map(|p| (p.from, p.to)).collect();
    got.sort();
    assert_eq!(got, vec![(0, 4), (16, 20)]);
}

#[test]
fn export_front_door_and_refusals() {
    let r = sbol2::read(&fx("pysbol2-demo.xml")).unwrap();
    let o = interchange::export("sbol2", &r.docs, Some("https://lab.example/parts")).unwrap();
    assert!(String::from_utf8(o.bytes()).unwrap().contains("https://lab.example/parts/pDemo/1"));
    assert!(o.notes.is_empty());
    assert!(interchange::export("sbol2", &r.docs, None).unwrap().notes[0].contains("example.org"));
    assert!(sbol2::read("<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/>").is_err());
    // an SBOL 3 file is not read as SBOL 2 and the other way round
    let s3 = std::fs::read_to_string(format!("{}/tests/fixtures/sbol3/pysbol3-demo.xml", env!("CARGO_MANIFEST_DIR"))).unwrap();
    assert!(sbol2::read(&s3).is_err());
    assert_eq!(formats::parse("x.xml", s3.as_bytes(), None).unwrap().format, "sbol3");
    // damaged input never panics
    let b = fx("pysbol2-demo.xml");
    for cut in (0..b.len()).step_by(61) { if b.is_char_boundary(cut) { let _ = sbol2::read(&b[..cut]); let _ = formats::parse("x.xml", b[..cut].as_bytes(), None); } }
}
