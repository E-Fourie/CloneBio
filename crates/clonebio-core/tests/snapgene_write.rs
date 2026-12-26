//! Writing SnapGene files: `write(read(file))` for the Biopython samples, `read(write(doc))` for documents made from GenBank text.
//! No copy of SnapGene was available: what is checked is CloneBio's own reader on its own output, and the five Biopython files.
use clonebio_core::formats::{self, Doc, WriteOpts};
use clonebio_core::snapgene::{self, Kind};

fn fixture(n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/fixtures/snapgene/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }
const FILES: [&str; 5] = ["sample-d.dna", "sample-e.dna", "sample-f.dna", "pFA-KanMX4.dna", "looped_feature.dna"];

fn packets(b: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let (mut p, mut v) = (0, vec![]);
    while p < b.len() { let l = u32::from_be_bytes([b[p + 1], b[p + 2], b[p + 3], b[p + 4]]) as usize; v.push((b[p], b[p + 5..p + 5 + l].to_vec())); p += 5 + l }
    v
}

#[test]
fn unedited_files_come_back_byte_for_byte() {
    for n in FILES {
        let b = fixture(n);
        let d = snapgene::read(&b).unwrap();
        let w = snapgene::write(&d, Kind::Dna, &mut WriteOpts::default()).unwrap();
        assert_eq!(w, b, "{n}");
        // and through the Save-as entry point
        assert_eq!(formats::write_bytes_as("dna", &d, &mut WriteOpts::default()).unwrap(), b, "{n} via write_bytes_as");
    }
}

#[test]
fn edited_files_keep_what_snapgene_put_there() {
    for n in FILES {
        let b = fixture(n);
        let mut d = snapgene::read(&b).unwrap();
        d.meta.definition = Some("An edited description".into());
        if let Some(f) = d.features.first_mut() { f.name = format!("{} renamed", f.name); f.qualifiers.set("label", vec![f.name.clone()]) }
        let w = snapgene::write(&d, Kind::Dna, &mut WriteOpts::default()).unwrap();
        // packets CloneBio does not understand are the same, in the same order
        let known = [0x09, 0x00, 0x05, 0x06, 0x0a];
        let keep = |p: &[(u8, Vec<u8>)]| p.iter().filter(|x| !known.contains(&x.0)).cloned().collect::<Vec<_>>();
        assert_eq!(keep(&packets(&w)), keep(&packets(&b)), "{n} unknown packets");
        let r = snapgene::read(&w).unwrap();
        assert_eq!((&r.seq, r.circular), (&d.seq, d.circular), "{n}");
        assert_eq!(r.meta.definition.as_deref(), Some("An edited description"), "{n}");
        assert_eq!(r.features.len(), d.features.len(), "{n}");
        assert_eq!(r.features.iter().map(|f| (&f.name, &f.r#type, &f.locations, &f.qualifiers, &f.color)).collect::<Vec<_>>(), d.features.iter().map(|f| (&f.name, &f.r#type, &f.locations, &f.qualifiers, &f.color)).collect::<Vec<_>>(), "{n}");
        assert_eq!(r.primers, d.primers, "{n}");
        assert_eq!(r.meta.other["snapgene"]["dam"], d.meta.other["snapgene"]["dam"], "{n} flags");
        // the notes element that was not edited is still there
        assert_eq!(r.meta.other["snapgene"]["createdBy"], d.meta.other["snapgene"]["createdBy"], "{n}");
    }
}

#[test]
fn an_edited_sequence_drops_the_compressed_copy() {
    // none of the samples has packet 0x01, so make one: a copy of the sequence packet under that type
    let b = fixture("sample-e.dna");
    let mut with01 = b[..19].to_vec();
    let ps = packets(&b);
    for (t, body) in &ps[1..] { with01.extend([*t]); with01.extend((body.len() as u32).to_be_bytes()); with01.extend(body); if *t == 0 { with01.extend([1]); with01.extend((body.len() as u32).to_be_bytes()); with01.extend(body) } }
    let mut d = snapgene::read(&with01).unwrap();
    assert!(packets(&snapgene::write(&d, Kind::Dna, &mut WriteOpts::default()).unwrap()).iter().any(|p| p.0 == 1));
    d.seq.push('A');
    assert!(!packets(&snapgene::write(&d, Kind::Dna, &mut WriteOpts::default()).unwrap()).iter().any(|p| p.0 == 1));
}

fn genbank() -> String {
    let n = 240;
    let base = "GATTACAGGCTTAACCGGTACGTTAGCATCGAGCTAGCTAGGATCCAAGCTTGAATTCGCGGCCGC";
    let seq: String = base.chars().cycle().take(n).collect();
    let mut o = String::from("LOCUS       TESTPLAS                 240 bp    DNA     circular SYN 01-JAN-2020\nDEFINITION  A test plasmid, with a second line.\nACCESSION   X12345\nVERSION     X12345.1\nSOURCE      Escherichia coli\n  ORGANISM  Escherichia coli\n");
    o.push_str("REFERENCE   1  (bases 1 to 240)\n  AUTHORS   Smith J, Jones K.\n  TITLE     A title\n  JOURNAL   Nature 1:1-2 (2020)\n  PUBMED    12345\nCOMMENT     Made for a test.\nFEATURES             Location/Qualifiers\n");
    o.push_str("     source          1..240\n                     /organism=\"Escherichia coli\"\n                     /mol_type=\"genomic DNA\"\n");
    o.push_str("     CDS             complement(20..80)\n                     /label=\"revgene\"\n                     /note=\"a reverse gene\"\n                     /codon_start=1\n                     /transl_table=11\n");
    o.push_str("     misc_feature    join(100..110,130..150)\n                     /label=\"two pieces\"\n");
    o.push_str("     promoter        join(235..240,1..9)\n                     /label=\"over the origin\"\n                     /note=\"wraps\"\n");
    o.push_str("     gene            160..200\n                     /gene=\"abc\"\n                     /label=\"abc\"\n                     /note=\"one\"\n                     /note=\"two\"\n");
    o.push_str("ORIGIN\n");
    for (i, c) in seq.as_bytes().chunks(60).enumerate() {
        o.push_str(&format!("{:>9}", i * 60 + 1));
        for g in c.chunks(10) { o.push(' '); o.push_str(&String::from_utf8_lossy(g).to_lowercase()) }
        o.push('\n');
    }
    o.push_str("//\n");
    o
}

fn doc_from_genbank() -> Doc {
    let mut d = formats::parse_genbank(&genbank()).remove(0);
    assert_eq!(d.features.len(), 4, "{:?}", d.features.iter().map(|f| &f.name).collect::<Vec<_>>());
    // a colour of the person's own, and two primers (one on each strand)
    d.features[1].color = Some("#12ab34".into());
    let s = d.seq.clone();
    let fwd = s[10..35].to_string();
    let rev = clonebio_core::dna::reverse_complement(&s[120..145]);
    d.primers = vec![
        formats::Primer { name: "fwd primer".into(), seq: fwd, binding: vec![formats::Binding { from: 10, to: 35, strand: 1 }] },
        formats::Primer { name: "rev primer".into(), seq: rev, binding: vec![formats::Binding { from: 120, to: 145, strand: -1 }] },
    ];
    d
}

fn shape(d: &Doc) -> serde_json::Value {
    let feats: Vec<_> = d.features.iter().filter(|f| f.r#type != "primer_bind").map(|f| serde_json::json!([f.r#type, f.name, f.strand, f.locations.iter().map(|p| (p.from, p.to)).collect::<Vec<_>>(), f.qualifiers, f.color])).collect();
    serde_json::json!({"seq": d.seq, "circ": d.circular, "feats": feats, "primers": d.primers, "def": d.meta.definition, "comment": d.meta.comment,
        "org": d.meta.organism.as_ref().map(|o| &o.name), "acc": d.meta.accession, "refs": d.meta.references.as_ref().map(|r| r.iter().map(|x| (&x.title, &x.authors, &x.journal, &x.pubmed)).collect::<Vec<_>>()),
        "src": d.meta.source.as_ref().map(|s| s.qualifiers.iter().into_iter().filter(|(k, _)| *k != "label").collect::<Vec<_>>())})
}

#[test]
fn a_genbank_document_survives_dna_files() {
    let d = doc_from_genbank();
    let mut o = WriteOpts { date: Some((2026, 12, 23)), ..Default::default() };
    let b = formats::write_bytes_as("dna", &d, &mut o).unwrap();
    assert_eq!(&b[..19], &[9, 0, 0, 0, 14, b'S', b'n', b'a', b'p', b'G', b'e', b'n', b'e', 0, 1, 0, 13, 0, 11][..]);
    let r = formats::parse("x.dna", &b, None).unwrap().docs.remove(0);
    assert_eq!(shape(&r), shape(&d));
    // the wrap is one segment that ends before it starts, as SnapGene writes it
    let feat = packets(&b).into_iter().find(|p| p.0 == 0x0a).unwrap().1;
    let xml = String::from_utf8(feat).unwrap();
    assert!(xml.contains("range=\"235-9\""), "{xml}");
    assert!(xml.contains("directionality=\"2\""));
    assert!(xml.contains("color=\"#12ab34\""));
    // written again after being read back, nothing changes
    assert_eq!(formats::write_bytes_as("dna", &r, &mut o).unwrap(), b);
    // flags: circular and double-stranded
    assert_eq!(packets(&b)[1].1[0], 3);
}

#[test]
fn linear_and_flagged_dna() {
    let mut d = doc_from_genbank();
    d.circular = false;
    d.features.retain(|f| f.name != "over the origin");
    let b = formats::write_bytes_as("dna", &d, &mut WriteOpts::default()).unwrap();
    assert_eq!(packets(&b)[1].1[0], 2);
    let r = snapgene::read(&b).unwrap();
    assert!(!r.circular);
    assert_eq!(shape(&r), shape(&d));
}

#[test]
fn rna_and_protein_files() {
    let mut d = doc_from_genbank();
    d.circular = false;
    d.features.retain(|f| f.name != "over the origin");
    d.primers.clear();
    let b = formats::write_bytes_as("rna", &d, &mut WriteOpts::default()).unwrap();
    let ps = packets(&b);
    assert_eq!(ps[1].0, 0x20);
    assert!(ps[1].1[1..].contains(&b'U') && !ps[1].1[1..].contains(&b'T'));
    let r = formats::parse("x.rna", &b, None).unwrap().docs.remove(0);
    assert_eq!((r.seq.as_str(), r.meta.rna), (d.seq.as_str(), Some(true)));
    assert_eq!(shape(&r)["feats"], shape(&d)["feats"]);
    // unedited, it is written back as it was
    assert_eq!(formats::write_bytes_as("rna", &r, &mut WriteOpts::default()).unwrap(), b);
    // a protein
    let gp = "LOCUS       PROT1                     12 aa            linear   UNK 01-JAN-2020\nDEFINITION  A peptide.\nACCESSION   P1\nFEATURES             Location/Qualifiers\n     Region          3..8\n                     /label=\"middle\"\n                     /note=\"a region\"\nORIGIN\n        1 mkvlaagivgll\n//\n";
    let p = formats::parse_genbank(gp).remove(0);
    assert_eq!(p.molecule, "protein");
    let b = formats::write_bytes_as("prot", &p, &mut WriteOpts::default()).unwrap();
    assert_eq!(packets(&b)[1].0, 0x15);
    let r = formats::parse("x.prot", &b, None).unwrap().docs.remove(0);
    assert_eq!((r.molecule.as_str(), r.seq.as_str()), ("protein", "MKVLAAGIVGLL"));
    assert_eq!((r.features[0].name.as_str(), r.features[0].locations[0].from, r.features[0].locations[0].to, r.features[0].qualifiers.first("note")), ("middle", 2, 8, Some("a region")));
    assert_eq!(r.meta.definition.as_deref(), Some("A peptide."));
    // each kind refuses the wrong molecule
    assert!(formats::write_bytes_as("dna", &p, &mut WriteOpts::default()).is_err());
    assert!(formats::write_bytes_as("rna", &p, &mut WriteOpts::default()).is_err());
    assert!(formats::write_bytes_as("prot", &d, &mut WriteOpts::default()).is_err());
}

#[test]
fn save_formats_and_text_writers() {
    let d = doc_from_genbank();
    let ids: Vec<&str> = formats::save_formats_for(&d).iter().map(|f| f.id).collect();
    assert!(ids.contains(&"dna") && ids.contains(&"rna") && !ids.contains(&"prot"));
    let p = formats::parse_genbank("LOCUS       P  3 aa  linear\nORIGIN\n        1 mkv\n//\n").remove(0);
    let ids: Vec<&str> = formats::save_formats_for(&p).iter().map(|f| f.id).collect();
    assert!(ids.contains(&"prot") && !ids.contains(&"dna"));
    assert!(formats::write_as("dna", &d, &mut WriteOpts::default()).is_err());
    // text formats still come through write_bytes_as
    assert_eq!(formats::write_bytes_as("fa", &d, &mut WriteOpts::default()).unwrap(), formats::write_as("fa", &d, &mut WriteOpts::default()).unwrap().into_bytes());
}

#[test]
fn feature_libraries_round_trip() {
    let entries = vec![
        clonebio_core::featuredetect::LibraryEntry { name: "EcoRI-ish".into(), type_: "misc_feature".into(), seq: "GAATTC".into(), source: None, extra: Default::default() },
        clonebio_core::featuredetect::LibraryEntry { name: "a CDS".into(), type_: "CDS".into(), seq: "ATGAAATAA".into(), source: None, extra: Default::default() },
    ];
    let b = snapgene::write_ftrs(&entries).unwrap();
    let back = snapgene::library_entries(&b).unwrap();
    assert_eq!(back.iter().map(|e| (e.name.as_str(), e.type_.as_str(), e.seq.as_str())).collect::<Vec<_>>(), vec![("EcoRI-ish", "misc_feature", "GAATTC"), ("a CDS", "CDS", "ATGAAATAA")]);
}
