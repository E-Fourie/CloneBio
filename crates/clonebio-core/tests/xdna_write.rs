//! Writing DNA Strider / Serial Cloner files, against the three real Biopython samples (tests/fixtures/xdna, SOURCES.md in
//! tests/fixtures/snapgene) and Biopython's own reader (the oracle: tests/fixtures/snapgene/biopython-expected.json.gz).
use clonebio_core::{formats, interchange, xdna};

fn file(n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/fixtures/xdna/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }

#[test]
fn the_three_real_files_are_written_back_byte_for_byte() {
    for n in ["sample-a.xdna", "sample-b.xdna", "sample-c.xprt"] {
        let b = file(n);
        let d = xdna::read(&b).unwrap();
        let w = xdna::write(&d).unwrap();
        assert!(w.warnings.is_empty(), "{n}: {:?}", w.warnings);
        let first_diff = w.bytes.iter().zip(&b).position(|(x, y)| x != y);
        assert!(w.bytes == b, "{n} differs from the file it was read from (lengths {} and {}, first difference at {first_diff:?})", w.bytes.len(), b.len());
    }
}

#[test]
fn colours_are_read_and_written() {
    let d = xdna::read(&file("sample-a.xdna")).unwrap();
    assert_eq!(d.features[0].color.as_deref(), Some("#bfaf16"));   // 191,175,22
    assert_eq!(d.features[1].color.as_deref(), Some("#84a4c0"));   // 132,164,192
    assert_eq!(formats::parse("x.xdna", &file("sample-a.xdna"), None).unwrap().format, "xdna");
}

#[test]
fn a_document_from_another_format_survives_a_trip_through_xdna() {
    let gb = std::fs::read_to_string(format!("{}/tests/corpus/golden/seq/small-circular.gb", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let doc = formats::parse("small-circular.gb", gb.as_bytes(), None).unwrap().docs.remove(0);
    let out = interchange::export("xdna", std::slice::from_ref(&doc), None).unwrap();
    // kept so that scripts/fixtures/xdna_check.py can load it with Biopython
    let kept = format!("{}/tests/fixtures/xdna/written-by-clonebio.xdna", env!("CARGO_MANIFEST_DIR"));
    if std::env::var("CLONEBIO_WRITE_FIXTURES").is_ok() { std::fs::write(&kept, out.bytes()).unwrap() }
    assert!(std::fs::read(&kept).unwrap() == out.bytes(), "written-by-clonebio.xdna is out of date (CLONEBIO_WRITE_FIXTURES=1 renews it)");
    let back = formats::parse("x.xdna", &out.bytes(), None).unwrap().docs.remove(0);
    assert_eq!(back.seq, doc.seq);
    assert_eq!(back.circular, doc.circular);
    let span = |d: &formats::Doc| { let mut v: Vec<(String, i64, i64, i64)> = d.features.iter().filter(|f| f.r#type != "source").flat_map(|f| f.locations.iter().map(move |p| (f.r#type.clone(), p.from, p.to, p.strand))).collect(); v.sort(); v };
    // one feature per part, as the notes say; compare the parts
    assert_eq!(span(&back), span(&doc));
}

#[test]
fn wrapping_features_reverse_features_and_limits() {
    let mut doc = formats::parse("a.fa", b">p\nACGTACGTACGTACGTACGT\n", None).unwrap().docs.remove(0);
    doc.circular = true;
    let mut q = formats::Quals::new();
    q.set("label", vec!["wrap".into()]);
    q.set("gene", vec!["abc".into()]);
    q.set("note", vec!["first line".into()]);
    doc.features.push(formats::Feature::new("misc_feature", "wrap", -1, vec![formats::Part::new(16, 4, -1)], q));
    let w = xdna::write(&doc).unwrap();
    assert!(w.warnings.iter().any(|m| m.contains("two features")));
    let back = xdna::read(&w.bytes).unwrap();
    assert_eq!(back.features.len(), 2);
    assert!(back.features.iter().all(|f| f.strand == -1 && f.name == "wrap"));
    assert_eq!(back.features[0].qualifiers.first("gene"), Some("abc"));
    assert_eq!(back.features[0].qualifiers.first("note"), Some("first line"));
    let mut ps: Vec<(i64, i64)> = back.features.iter().map(|f| (f.locations[0].from, f.locations[0].to)).collect();
    ps.sort();
    assert_eq!(ps, vec![(0, 4), (16, 20)]);
    // empty sequence is refused; protein goes to the protein type with no topology
    doc.seq.clear();
    assert!(xdna::write(&doc).is_err());
    let prot = formats::parse("p.fa", b">p\nMKVLAAGIVGLLLAQ\n", Some("protein")).unwrap().docs.remove(0);
    let w = xdna::write(&prot).unwrap();
    assert_eq!((w.bytes[1], w.bytes[2]), (4, 0));
    assert_eq!(xdna::read(&w.bytes).unwrap().seq, prot.seq);
    // more than 255 features: the rest are dropped and said so
    let mut many = formats::parse("a.fa", b">p\nACGTACGTACGT\n", None).unwrap().docs.remove(0);
    for _ in 0..300 { many.features.push(formats::Feature::new("misc_feature", "f", 1, vec![formats::Part::new(1, 5, 1)], formats::Quals::new())) }
    let w = xdna::write(&many).unwrap();
    assert!(w.warnings.iter().any(|m| m.contains("255")));
    assert_eq!(xdna::read(&w.bytes).unwrap().features.len(), 255);
}
