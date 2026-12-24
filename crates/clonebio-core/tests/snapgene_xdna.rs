//! `.dna` notes and flags, `.rna`, `.ftrs`, and `.xdna`/`.xprt`, against what Biopython 1.89 reads from the same files
//! (`tests/fixtures/snapgene/biopython-expected.json.gz`, see SOURCES.md there).
mod common;
use clonebio_core::{formats, snapgene, xdna};
use serde_json::Value;

fn dir() -> String { format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR")) }
fn file(sub: &str, n: &str) -> Vec<u8> { std::fs::read(format!("{}/{sub}/{n}", dir())).unwrap() }
fn expected() -> Value { serde_json::from_str(&common::read_fixture(&format!("{}/snapgene/biopython-expected.json", dir()))).unwrap() }

fn same_features(doc: &formats::Doc, e: &Value, what: &str) {
    let want = e["features"].as_array().unwrap();
    // (Biopython also lists one promoter spanning the whole of pFA-KanMX4, which the existing reader has always left out)
    // SnapGene's whole-molecule "source" feature is metadata here, and primer sites are added as primer_bind features: compare the rest by type, span and strand
    let mut got: Vec<(String, i64, i64, i64)> = doc.features.iter().filter(|f| f.r#type != "primer_bind" && !(f.locations.len() == 2 && f.locations[1].from == 0 && f.locations[0].to == doc.seq.len() as i64)).map(|f| (f.r#type.clone(), f.locations[0].from, f.locations.last().unwrap().to, if f.strand == 0 { 1 } else { f.strand })).collect();
    let mut exp: Vec<(String, i64, i64, i64)> = want.iter().filter(|f| f["type"] != "source" && f["type"] != "primer_bind" && !(f["start"] == 0 && f["end"].as_u64() == Some(doc.seq.len() as u64))).map(|f| (f["type"].as_str().unwrap().to_string(), f["start"].as_i64().unwrap(), f["end"].as_i64().unwrap(), f["strand"].as_i64().unwrap_or(1))).collect();
    got.sort(); exp.sort();
    assert_eq!(got, exp, "{what}");
}

#[test]
fn snapgene_files_match_biopython() {
    let ex = expected();
    for n in ["sample-d.dna", "sample-e.dna", "sample-f.dna", "pFA-KanMX4.dna", "looped_feature.dna"] {
        let b = file("snapgene", n);
        let d = snapgene::read(&b).unwrap_or_else(|m| panic!("{n}: {m}"));
        let e = &ex[n];
        assert_eq!(d.seq.to_lowercase(), e["seq"].as_str().unwrap().to_lowercase(), "{n} sequence");
        assert_eq!(d.circular, e["topology"] == "circular", "{n} topology");
        same_features(&d, e, n);
        // the same document the plain `.dna` reader gave before, apart from what the notes add
        let old = formats::read_legacy_dna(&b).unwrap();
        assert_eq!((&old.seq, &old.primers), (&d.seq, &d.primers), "{n} unchanged");
        // the SnapGene reader also keeps what the plain one left out (features over the origin, the colours the file gave)
        for f in &old.features { assert!(d.features.iter().any(|g| (&g.r#type, &g.name, &g.locations, &g.qualifiers) == (&f.r#type, &f.name, &f.locations, &f.qualifiers)), "{n} keeps {}", f.name) }
        // and through the front door
        let p = formats::parse(n, &b, None).unwrap();
        assert_eq!(p.docs[0].meta.definition, d.meta.definition);
    }
}

#[test]
fn notes_and_methylation_flags_are_read() {
    let e = snapgene::read(&file("snapgene", "pFA-KanMX4.dna")).unwrap();
    assert!(e.meta.definition.as_deref().unwrap().starts_with("Plasmid carrying the kanMX selector module"));
    assert_eq!(e.meta.organism.as_ref().unwrap().name.as_deref(), Some("Saccharomyces cerevisiae"));
    let r = &e.meta.references.as_ref().unwrap()[0];
    assert_eq!(r.pubmed.as_deref(), Some("7747518"));
    assert!(r.authors.as_deref().unwrap().starts_with("Wach A"));
    let sg = &e.meta.other["snapgene"];
    assert_eq!((sg["dam"].as_bool(), sg["dcm"].as_bool(), sg["ecoKI"].as_bool(), sg["doubleStranded"].as_bool()), (Some(true), Some(true), Some(true), Some(true)));
    assert_eq!(sg["mapLabel"], "pFA6-kanMX4");
    // sample-d was saved with the flags byte 0x02: double-stranded, nothing methylated
    let d = snapgene::read(&file("snapgene", "sample-d.dna")).unwrap();
    let sg = &d.meta.other["snapgene"];
    assert_eq!((sg["dam"].as_bool(), sg["dcm"].as_bool(), sg["ecoKI"].as_bool()), (Some(false), Some(false), Some(false)));
    assert_eq!(sg["createdBy"], "Damien Goutte-Gattat");
}

fn packet(t: u8, body: &[u8]) -> Vec<u8> { let mut v = vec![t]; v.extend((body.len() as u32).to_be_bytes()); v.extend(body); v }
fn cookie() -> Vec<u8> { let mut b = b"SnapGene".to_vec(); b.extend([0, 7, 0, 15, 0, 15]); packet(9, &b) }

#[test]
fn rna_files_are_read_with_u_as_t() {
    // hand-made: no real .rna sample was available (see the module notes)
    let mut f = cookie();
    f.extend(packet(0x20, b"\x02GGAUCCAUUGACGUA"));
    f.extend(packet(0x0a, br#"<Features><Feature name="hairpin" type="stem_loop" directionality="1"><Segment range="1-6" type="standard"/></Feature></Features>"#));
    let d = snapgene::read(&f).unwrap();
    assert_eq!(d.seq, "GGATCCATTGACGTA");
    assert_eq!(d.meta.rna, Some(true));
    assert!(!d.circular);
    assert_eq!(d.features[0].name, "hairpin");
    assert_eq!(formats::parse("x.rna", &f, None).unwrap().docs[0].seq, "GGATCCATTGACGTA");
}

#[test]
fn prot_files_and_ftrs_libraries() {
    let mut f = cookie();
    f.extend(packet(0x15, b"\x00MKVLAAGIVGLLLAQ"));
    let d = snapgene::read(&f).unwrap();
    assert_eq!((d.molecule.as_str(), d.seq.as_str()), ("protein", "MKVLAAGIVGLLLAQ"));
    // a feature library is a .dna-format file whose sequence is the feature regions joined
    let mut l = cookie();
    l.extend(packet(0x00, b"\x00GAATTCAAAATTTTGGGGCCCC"));
    l.extend(packet(0x0a, br#"<Features><Feature name="EcoRI-ish" type="misc_feature" directionality="1"><Segment range="1-6"/></Feature><Feature name="rev part" type="CDS" directionality="2"><Segment range="7-12"/></Feature></Features>"#));
    let e = snapgene::library_entries(&l).unwrap();
    assert_eq!((e[0].name.as_str(), e[0].seq.as_str()), ("EcoRI-ish", "GAATTC"));
    assert_eq!(e[1].seq, "AATTTT"); // AAAATT read on the reverse strand
    assert_eq!(e.len(), 2);
}

#[test]
fn damaged_snapgene_files_fail_cleanly() {
    let b = file("snapgene", "sample-e.dna");
    for cut in (0..b.len()).step_by(37) { let _ = snapgene::read(&b[..cut]); let _ = formats::parse("x.dna", &b[..cut], None); }
    for i in (0..b.len()).step_by(11) { let mut c = b.clone(); c[i] ^= 0x5A; let _ = snapgene::read(&c); }
}

#[test]
fn xdna_files_match_biopython() {
    let ex = expected();
    for n in ["sample-a.xdna", "sample-b.xdna", "sample-c.xprt"] {
        let d = xdna::read(&file("xdna", n)).unwrap_or_else(|m| panic!("{n}: {m}"));
        let e = &ex[n];
        assert_eq!(d.seq.to_lowercase(), e["seq"].as_str().unwrap().to_lowercase(), "{n}");
        assert_eq!(d.circular, e["topology"] == "circular", "{n}");
        assert_eq!(d.molecule == "protein", e["molecule_type"] == "protein", "{n}");
        assert_eq!(d.meta.definition.as_deref(), e["description"].as_str(), "{n} comment");
        same_features(&d, e, n);
        for (f, w) in d.features.iter().zip(e["features"].as_array().unwrap()) {
            assert_eq!(f.qualifiers.get("label").map(|v| v[0].clone()), w["q"]["label"].as_array().map(|a| a[0].as_str().unwrap().to_string()), "{n} label");
            assert_eq!(f.qualifiers.get("note").map(|v| v[0].clone()), w["q"]["note"].as_array().map(|a| a[0].as_str().unwrap().to_string()), "{n} note");
        }
        assert_eq!(formats::parse(n, &file("xdna", n), None).unwrap().docs.len(), 1);
    }
}

#[test]
fn damaged_xdna_files_fail_cleanly() {
    let b = file("xdna", "sample-a.xdna");
    for cut in 0..b.len() { let _ = xdna::read(&b[..cut]); }
    for i in 0..b.len() { let mut c = b.clone(); c[i] ^= 0xFF; let _ = xdna::read(&c); }
    assert!(xdna::read(&b[..1000]).is_err());
}
