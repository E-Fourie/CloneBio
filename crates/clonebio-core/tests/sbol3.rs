//! SBOL 3 against pySBOL3 1.2 (see tests/fixtures/sbol3/SOURCES.md) and the RDF/XML reader on its own.
use clonebio_core::{formats, rdfxml, sbol3};
use serde_json::Value;

fn fx(n: &str) -> String { std::fs::read_to_string(format!("{}/tests/fixtures/sbol3/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }

#[test]
fn reads_what_pysbol3_wrote() {
    let r = sbol3::read(&fx("pysbol3-demo.xml")).unwrap();
    let e: Value = serde_json::from_str(&fx("pysbol3-demo.json")).unwrap();
    assert_eq!(r.docs.len(), 3);
    for d in &r.docs {
        let key = e.as_object().unwrap().iter().find(|(_, v)| v["name"] == d.name.as_str()).unwrap_or_else(|| panic!("{}", d.name)).1;
        let want = key["elements"].as_str().unwrap().replace('U', "T");
        assert_eq!(d.seq, want, "{} sequence", d.name);
        let types: Vec<&str> = key["types"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
        assert_eq!(d.circular, types.contains(&"https://identifiers.org/SO:0000988"), "{} topology", d.name);
        assert_eq!(d.meta.definition.as_deref(), key["description"].as_str(), "{}", d.name);
        assert_eq!(d.meta.rna == Some(true), types.contains(&"https://identifiers.org/SBO:0000250"));
        assert_eq!(d.molecule == "protein", types.contains(&"https://identifiers.org/SBO:0000252"));
        let feats = key["features"].as_array().unwrap();
        assert_eq!(d.features.len(), feats.len(), "{} features", d.name);
        for f in feats {
            let g = d.features.iter().find(|x| x.name == f["name"].as_str().unwrap()).unwrap();
            let ranges: Vec<(i64, i64)> = f["ranges"].as_array().unwrap().iter().map(|r| (r[0].as_i64().unwrap() - 1, r[1].as_i64().unwrap())).collect();
            let mut got: Vec<(i64, i64)> = g.locations.iter().map(|p| (p.from, p.to)).collect();
            got.sort();
            let mut want = ranges.clone();
            want.sort();
            assert_eq!(got, want, "{}", g.name);
            // a feature takes the orientation of its first oriented range
            let o = f["ranges"].as_array().unwrap().iter().map(|r| r[2].as_str().unwrap()).find(|o| !o.is_empty()).unwrap_or("");
            assert_eq!(g.strand, if o.ends_with("reverseComplement") { -1 } else if o.ends_with("inline") { 1 } else { 0 }, "{}", g.name);
        }
    }
    let p = r.docs.iter().find(|d| d.name == "pDemo").unwrap();
    let types: Vec<(&str, &str)> = p.features.iter().map(|f| (f.name.as_str(), f.r#type.as_str())).collect();
    assert!(types.contains(&("pTest", "promoter")) && types.contains(&("cdsRev", "CDS")) && types.contains(&("two parts", "RBS")) && types.contains(&("unmapped role", "misc_feature")));
}

#[test]
fn what_we_write_is_what_we_read_and_matches_the_golden_file() {
    let r = sbol3::read(&fx("pysbol3-demo.xml")).unwrap();
    let ns = "https://example.org/clonebio";
    let text = sbol3::write(&r.docs, ns).unwrap();
    // pySBOL3 loaded and validated this file when it was made (scripts/fixtures/sbol3_check.py)
    assert_eq!(text, fx("written-by-clonebio.xml"));
    let back = sbol3::read(&text).unwrap();
    assert_eq!(back.docs.len(), 3);
    for d in &back.docs {
        let o = r.docs.iter().find(|x| x.name == d.name).unwrap();
        assert_eq!((&d.seq, d.circular, &d.molecule, d.meta.rna), (&o.seq, o.circular, &o.molecule, o.meta.rna));
        let f = |x: &formats::Doc| x.features.iter().map(|f| (f.name.clone(), f.r#type.clone(), f.strand, f.locations.iter().map(|p| (p.from, p.to)).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(f(d).len(), f(o).len());
        for x in f(o) { assert!(f(d).contains(&x), "{x:?}") }
    }
    assert!(sbol3::write(&r.docs, "not a url").is_err());
    assert!(sbol3::write(&[], ns).is_err());
}

#[test]
fn sbol_files_open_through_parse() {
    let p = formats::parse("x.xml", fx("pysbol3-demo.xml").as_bytes(), None).unwrap();
    assert_eq!((p.format.as_str(), p.docs.len()), ("sbol3", 3));
}

fn t(x: &str) -> Vec<rdfxml::Triple> { rdfxml::parse(x).unwrap() }

#[test]
fn rdfxml_reader_follows_the_grammar() {
    // the examples of the RDF/XML specification, section 7 (https://www.w3.org/TR/rdf-syntax-grammar/): typed node, rdf:ID, parseType Resource, nodeID, datatype, entities, xml:base
    let x = r#"<?xml version="1.0"?>
<!DOCTYPE rdf:RDF [ <!ENTITY xsd "http://www.w3.org/2001/XMLSchema#"> ]>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/" xml:base="http://example.org/base/">
  <ex:Thing rdf:ID="a" ex:plain="attr">
    <ex:n rdf:datatype="&xsd;integer">5</ex:n>
    <ex:link rdf:resource="b"/>
    <ex:blank rdf:parseType="Resource"><ex:inner>x &amp; y</ex:inner></ex:blank>
    <ex:nested><rdf:Description rdf:nodeID="z"><ex:k>v</ex:k></rdf:Description></ex:nested>
    <ex:empty/>
  </ex:Thing>
</rdf:RDF>"#;
    let tr = t(x);
    let a = rdfxml::Term::Iri("http://example.org/base/#a".into());
    let has = |p: &str, o: rdfxml::Term| tr.iter().any(|x| x.s == a && x.p == p && x.o == o);
    assert!(has(&format!("{}type", rdfxml::RDF), rdfxml::Term::Iri("http://example.org/Thing".into())));
    assert!(has("http://example.org/plain", rdfxml::Term::Literal { value: "attr".into(), datatype: None, lang: None }));
    assert!(has("http://example.org/n", rdfxml::Term::Literal { value: "5".into(), datatype: Some("http://www.w3.org/2001/XMLSchema#integer".into()), lang: None }));
    assert!(has("http://example.org/link", rdfxml::Term::Iri("http://example.org/base/b".into())));
    assert!(has("http://example.org/empty", rdfxml::Term::Literal { value: String::new(), datatype: None, lang: None }));
    assert!(tr.iter().any(|x| x.p == "http://example.org/inner" && x.o.text() == Some("x & y")));
    assert!(tr.iter().any(|x| x.p == "http://example.org/k" && x.s == rdfxml::Term::Blank("nz".into())));
    assert_eq!(tr.len(), 9);
}

#[test]
fn rdfxml_reader_refuses_clearly_and_survives_damage() {
    let rdf = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/">"#;
    assert!(rdfxml::parse(&format!("{rdf}<rdf:Description><ex:p rdf:parseType=\"Collection\"/></rdf:Description></rdf:RDF>")).unwrap_err().contains("Collection"));
    assert!(rdfxml::parse("<a:b/>").unwrap_err().contains("prefix"));
    assert!(rdfxml::parse(&format!("{rdf}<rdf:Description><ex:p>&nope;</ex:p></rdf:Description></rdf:RDF>")).is_err());
    assert!(sbol3::read(&format!("{rdf}<rdf:Description><ex:p>1</ex:p></rdf:Description></rdf:RDF>")).unwrap_err().contains("SBOL 3"));
    let b = fx("pysbol3-demo.xml");
    for cut in (0..b.len()).step_by(53) { if b.is_char_boundary(cut) { let _ = sbol3::read(&b[..cut]); } }
    let mut bytes = b.clone().into_bytes();
    for i in (0..bytes.len()).step_by(41) { let o = bytes[i]; bytes[i] = b'<'; if let Ok(s) = std::str::from_utf8(&bytes) { let _ = sbol3::read(s); } bytes[i] = o; }
    // deep nesting stops instead of overflowing the stack
    let deep = format!("{rdf}{}{}</rdf:RDF>", "<ex:a><rdf:Description>".repeat(5000), "</rdf:Description></ex:a>".repeat(5000));
    assert!(rdfxml::parse(&deep).is_err());
}
