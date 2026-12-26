//! Compressed files, GFF3 with its sequence in another file, Swiss-Prot, FASTQ, GCG, GTF, CSV tables, ApE and Geneious.
//! Real files: the Biopython samples that pStash (MIT) also carries (tests/fixtures/pstash/SOURCES.md). Hand-made inputs are marked
//! "hand-made" where they are used.
use clonebio_core::{ape, archive, formats, geneious, interchange, readers, seqfiles};

fn fx(sub: &str, n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/fixtures/{sub}/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }
fn golden(n: &str) -> String { std::fs::read_to_string(format!("{}/tests/corpus/golden/seq/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }

// ───────── gzip and BGZF ─────────

#[test]
fn gzip_and_bgzf_files_open_as_what_is_inside() {
    let gb = formats::parse("cor6_6.gb.bgz", &fx("pstash", "cor6_6.gb.bgz"), None).unwrap();
    assert_eq!(gb.format, "genbank");
    assert_eq!(gb.docs.len(), 6);
    assert_eq!(gb.docs[0].name, "ATCOR66M");
    let pro = formats::parse("flowers.pro.gz", &fx("pstash", "flowers.pro.gz"), None).unwrap();
    assert_eq!((pro.format.as_str(), pro.docs.len(), pro.docs[0].molecule.as_str()), ("fasta", 3, "protein"));
    assert!(pro.docs[0].seq.starts_with("XAGLPVIMCLKSNN"));
    let fq = formats::parse("example_dos.fastq.bgz", &fx("pstash", "example_dos.fastq.bgz"), None).unwrap();
    assert_eq!(fq.format, "fastq");
    assert!(!fq.docs.is_empty());
    // not gzip after all: a clear error, and the cap on what a small file may inflate to
    assert!(archive::gunzip(b"\x1f\x8bnot really").is_err());
}

// ───────── GFF3 with the sequence elsewhere ─────────

#[test]
fn a_gff_without_a_sequence_opens_on_the_fasta_that_goes_with_it() {
    let gff = String::from_utf8(fx("pstash", "multi_ex.gff")).unwrap();
    // alone it says what is missing
    let alone = formats::parse("multi_ex.gff", gff.as_bytes(), None).unwrap_err();
    assert!(alone.contains("##FASTA"), "{alone}");
    assert!(interchange::gff3_lacks_sequence(&gff));
    assert_eq!(interchange::companion_names("dir/multi_ex.gff")[0], "dir/multi_ex.fa");
    // the UniProt FASTA headers carry the accession among pipe-separated fields; two of the file's eight sequences are given
    let fa: Vec<u8> = [fx("pstash", "P00750.fasta"), fx("pstash", "P56540.fasta")].concat();
    let p = interchange::parse_gff3_onto(&gff, "multi_ex.fasta", &fa).unwrap();
    assert_eq!(p.docs.len(), 2);
    let tpa = p.docs.iter().find(|d| d.name == "P00750").unwrap();
    assert_eq!(tpa.seq.len(), 562);
    let want = gff.lines().filter(|l| l.starts_with("P00750\t")).count();
    assert_eq!(tpa.features.len(), want);
    let sig = tpa.features.iter().find(|f| f.name.to_lowercase().contains("signal")).unwrap();
    assert_eq!((sig.locations[0].from, sig.locations[0].to), (0, 22));
    // names that match nothing: refused, not guessed
    assert!(interchange::parse_gff3_onto(&gff, "x.fa", b">other\nACGT\n").is_err());
    // a GFF3 that has its own ##FASTA is unchanged
    assert!(!interchange::gff3_lacks_sequence(&golden("with-fasta.gff3")));
}

// ───────── Swiss-Prot ─────────

#[test]
fn swiss_prot_entries_open_as_proteins() {
    // pStash opens this file through its EMBL reader; so does CloneBio
    let p = formats::parse("sp016", &fx("pstash", "sp016"), None).unwrap();
    assert_eq!(p.format, "uniprot");
    // the same text in a `.txt` file stays as the JS app read it (the parity tests pin that): nucleotides
    assert_eq!(formats::parse("sp016.txt", &fx("pstash", "sp016"), None).unwrap().docs[0].molecule, "DNA");
    assert_eq!(p.docs.len(), 1);
    assert_eq!((p.docs[0].name.as_str(), p.docs[0].molecule.as_str(), p.docs[0].seq.len()), ("FOS_HUMAN", "protein", 380));
    // Biopython 1.89 (SeqIO "swiss") reads the same sequence: starts MMFSGFNADYEASSSRCSSASPAGDSLSYY, ends SLSSPTLLAL
    assert!(p.docs[0].seq.starts_with("MMFSGFNADYEASSSRCSSASPAGDSLSYY") && p.docs[0].seq.ends_with("SLSSPTLLAL"));
}

// ───────── FASTQ ─────────

#[test]
fn fastq_reads_become_documents_and_write_back_with_their_quality() {
    let t = String::from_utf8(archive::gunzip(&fx("pstash", "example_dos.fastq.bgz")).unwrap()).unwrap();
    let (docs, w) = seqfiles::read_fastq(&t).unwrap();
    assert!(w.is_empty());
    let want = readers::parse_fastq(&t, readers::ReadOpts::default()).unwrap();
    assert_eq!(docs.len(), want.records.len());
    for (d, r) in docs.iter().zip(&want.records) { assert_eq!((&d.name, &d.seq), (&r.name, &r.seq)); assert_eq!(d.other["quality"].as_str().unwrap(), r.qual) }
    let (out, notes) = seqfiles::write_fastq(&docs).unwrap();
    assert!(notes.is_empty());
    let back = readers::parse_fastq(&out, readers::ReadOpts::default()).unwrap();
    assert_eq!(back.records.iter().map(|r| (&r.name, &r.seq, &r.qual)).collect::<Vec<_>>(), want.records.iter().map(|r| (&r.name, &r.seq, &r.qual)).collect::<Vec<_>>());
    // a sequence that never came from FASTQ has no quality: the writer says what it made up
    let fa = formats::parse("a.fa", b">a\nACGTACGT\n", None).unwrap();
    let (o, n) = seqfiles::write_fastq(&fa.docs).unwrap();
    assert_eq!(o, "@a\nACGTACGT\n+\nIIIIIIII\n");
    assert!(n[0].contains("Phred 40"));
    assert!(seqfiles::write_fastq(&formats::parse("p.fa", b">p\nMKVLAAGIVG\n", Some("protein")).unwrap().docs).is_err());
}

// ───────── GCG ─────────

#[test]
fn gcg_checksum_matches_biopython_and_the_file_round_trips() {
    // Bio.SeqUtils.CheckSum.gcg("ACGTACGTAC") == 3899 (Biopython 1.89, run when this was written)
    assert_eq!(seqfiles::gcg_checksum("ACGTACGTAC"), 3899);
    let doc = formats::parse("small-circular.gb", golden("small-circular.gb").as_bytes(), None).unwrap().docs.remove(0);
    let text = seqfiles::write_gcg(&doc);
    assert!(seqfiles::looks_like_gcg(&text));
    let (back, warnings) = seqfiles::read_gcg(&text).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!((back.seq.as_str(), back.name.as_str()), (doc.seq.as_str(), doc.name.as_str()));
    let p = formats::parse("x.gcg", text.as_bytes(), None).unwrap();
    assert_eq!(p.format, "gcg");
    // a changed sequence is noticed
    let bad = text.replacen("Check: ", "Check: 1", 1);
    assert!(!seqfiles::read_gcg(&bad).unwrap().1.is_empty());
    // hand-made: a GCG 8 style file with a heading and a protein
    let h = "!!AA_SEQUENCE 1.0\n\nA made-up peptide\n\npep1  Length: 10  Type: P  Check: 0  ..\n\n       1 MKVLAAGIVG\n";
    let (d, _) = seqfiles::read_gcg(h).unwrap();
    assert_eq!((d.molecule.as_str(), d.seq.as_str(), d.meta.definition.as_deref()), ("protein", "MKVLAAGIVG", Some("A made-up peptide")));
}

// ───────── GTF ─────────

#[test]
fn gtf_is_written_in_a_form_the_gtf_reader_reads_back() {
    let doc = formats::parse("a.gb", golden("linear-joins.gb").as_bytes(), None).unwrap().docs.remove(0);
    let t = seqfiles::write_gtf(&doc).unwrap();
    let r = readers::parse_gtf(&t, Default::default()).unwrap();
    // the `100^101` site between two bases has no length and is not a GTF record
    let parts: usize = doc.features.iter().filter(|f| f.r#type != "source").flat_map(|f| f.locations.iter()).filter(|p| p.to > p.from).count();
    assert_eq!(r.records.len(), parts);
    for rec in &r.records { assert!(rec.attributes.first("gene_id").is_some() && rec.attributes.first("transcript_id").is_some()); assert!(rec.r#type != "CDS" || rec.phase.is_some()); }
    let mut c = 0;
    let back = readers::gtf_to_features(&r.records, &doc.name, Some(doc.seq.len() as u64), &mut c);
    assert!(back.skipped.is_empty());
    assert!(!back.features.is_empty());
    assert!(seqfiles::write_gtf(&formats::parse("a.fa", b">a\nACGT\n", None).unwrap().docs[0]).is_err());
}

// ───────── CSV ─────────

#[test]
fn feature_tables_round_trip_and_cells_are_made_safe() {
    let doc = formats::parse("small-circular.gb", golden("small-circular.gb").as_bytes(), None).unwrap().docs.remove(0);
    let csv = seqfiles::features_csv(&doc).unwrap();
    assert!(csv.starts_with("Name,Type,Start,End,Strand,Length,Color,Sequence,Notes\n"));
    let (fs, skipped) = seqfiles::read_features_csv(&csv, doc.seq.len() as i64).unwrap();
    assert_eq!(skipped, 0);
    let want: Vec<(i64, i64, i64)> = doc.features.iter().filter(|f| f.r#type != "source").flat_map(|f| f.locations.iter().map(|p| (p.from, p.to, p.strand))).collect();
    let got: Vec<(i64, i64, i64)> = fs.iter().map(|f| (f.locations[0].from, f.locations[0].to, f.locations[0].strand)).collect();
    assert_eq!(got, want);
    // the Sequence column is the part read 5' to 3' along the feature
    for (row, f) in csv.lines().skip(1).zip(doc.features.iter().filter(|f| f.r#type != "source")) {
        let seq = row.split(',').nth(7).unwrap();
        let p = &f.locations[0];
        let s = &doc.seq[p.from as usize..p.to as usize];
        assert_eq!(seq, if p.strand < 0 { clonebio_core::dna::reverse_complement(s) } else { s.to_string() });
    }
    // a name that a spreadsheet would run as a formula is defanged
    let mut d2 = doc.clone();
    d2.features[1].name = "=HYPERLINK(\"x\")".into();
    assert!(seqfiles::features_csv(&d2).unwrap().contains("'=HYPERLINK"));
}

#[test]
fn a_table_of_sequences_opens_one_document_per_row() {
    // hand-made table
    let t = "Name,Sequence,Topology,Description\nfirst,ACGTACGTACGTACGTACGT,circular,\"a, quoted\"\nsecond,GGGGCCCCGGGGCCCC,linear,\nempty,,linear,\n";
    let p = formats::parse("plasmids.csv", t.as_bytes(), None).unwrap();
    assert_eq!((p.format.as_str(), p.docs.len()), ("csv", 2));
    assert!(p.docs[0].circular && !p.docs[1].circular);
    assert_eq!(p.docs[0].meta.definition.as_deref(), Some("a, quoted"));
    assert!(formats::parse("x.csv", b"a,b\n1,2\n", None).is_err());
}

// ───────── ApE ─────────

#[test]
fn ape_files_keep_their_colours_and_ours_carry_them() {
    let doc = formats::parse("small-circular.gb", golden("small-circular.gb").as_bytes(), None).unwrap().docs.remove(0);
    let text = ape::write(&doc, &mut formats::WriteOpts::default());
    assert!(text.contains("/ApEinfo_fwdcolor=\"#") && text.contains("/ApEinfo_revcolor=\"#"));
    let p = formats::parse("x.ape", text.as_bytes(), None).unwrap();
    assert_eq!(p.format, "genbank");   // the format label stays GenBank: our own GenBank files carry the ApE colour qualifiers too
    let back = &p.docs[0];
    assert_eq!(back.seq, doc.seq);
    assert_eq!(back.features.len(), doc.features.len());
    for (a, b) in back.features.iter().zip(&doc.features) { assert_eq!((&a.r#type, a.color.as_deref().map(str::to_lowercase)), (&b.r#type, b.color.as_deref().map(str::to_lowercase)), "{}", b.name) }
    // hand-made: a file by ApE with a Tk colour name and a reversed feature
    let h = "LOCUS       t       30 bp ds-DNA     circular     01-JAN-2026\nFEATURES             Location/Qualifiers\n     CDS             complement(3..20)\n                     /label=demo\n                     /ApEinfo_fwdcolor=cyan\n                     /ApEinfo_revcolor=\"#12ab34\"\nORIGIN\n        1 acgtacgtac gtacgtacgt acgtacgtac\n//\n";
    let q = formats::parse("t.ape", h.as_bytes(), None).unwrap();
    assert_eq!(q.docs[0].features[0].color.as_deref(), Some("#12ab34"));   // a minus-strand feature takes the reverse colour
    assert_eq!(ape::resolve_colour("cyan").as_deref(), Some("#00ffff"));
    assert_eq!(ape::resolve_colour("#ABC").as_deref(), Some("#aabbcc"));
    assert_eq!(ape::resolve_colour("191,175,22,").as_deref(), Some("#bfaf16"));
    assert_eq!(ape::resolve_colour("slateblue3"), None);
}

#[test]
fn vector_nti_exports_are_read_as_genbank_and_named() {
    // hand-made: no real Vector NTI file was available; this has the qualifier and the program's name the exports carry
    let h = "LOCUS       vt       24 bp ds-DNA     linear       01-JAN-2026\nCOMMENT     Exported from Vector NTI.\nFEATURES             Location/Qualifiers\n     CDS             1..12\n                     /label=x\n                     /vntifkey=\"4\"\nORIGIN\n        1 acgtacgtac gtacgtacgt acgt\n//\n";
    let p = formats::parse("v.gb", h.as_bytes(), None).unwrap();
    assert_eq!((p.format.as_str(), p.docs[0].features.len()), ("vnti", 1));
    assert!(interchange::closed_format_error("x.cm5").unwrap().contains("Clone Manager"));
    assert!(formats::parse("x.cx5", b"\x00\x01\x02binary", None).unwrap_err().contains("GenBank"));
}

// ───────── Geneious and zip ─────────

const GENEIOUS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<geneiousDocument version="1">
  <name>hand-made insert</name>
  <description>made by hand for this test</description>
  <isCircular>true</isCircular>
  <charSequence>ACGTACGTACGTACGTACGTACGTACGTACGTACGTACGTACGT</charSequence>
  <sequenceAnnotations>
    <annotation>
      <name>promoter one</name><type>promoter</type>
      <intervals><interval><minimumIndex>1</minimumIndex><maximumIndex>10</maximumIndex><direction>leftToRight</direction></interval></intervals>
      <qualifiers><qualifier><name>note</name><value>a &amp; b</value></qualifier><qualifier><name>.color</name><value>#ff8800</value></qualifier></qualifiers>
    </annotation>
    <annotation>
      <name>fwd primer</name><type>primer_bind</type>
      <intervals><interval><minimumIndex>21</minimumIndex><maximumIndex>30</maximumIndex><direction>rightToLeft</direction></interval></intervals>
      <qualifiers><qualifier><name>5' extension</name><value>GGATCC</value></qualifier></qualifiers>
    </annotation>
  </sequenceAnnotations>
</geneiousDocument>"#;

#[test]
fn geneious_documents_and_archives_are_read() {
    // hand-made: the element names are pStash's (see geneious.rs); no real Geneious file was available
    let docs = geneious::read_xml(GENEIOUS_XML, "x.geneious").unwrap();
    let d = &docs[0];
    assert_eq!((d.name.as_str(), d.circular, d.seq.len(), d.features.len()), ("hand-made insert", true, 44, 2));
    assert_eq!(d.meta.definition.as_deref(), Some("made by hand for this test"));
    assert_eq!((d.features[0].r#type.as_str(), d.features[0].color.as_deref(), d.features[0].qualifiers.first("note")), ("promoter", Some("#ff8800"), Some("a & b")));
    assert_eq!((d.features[1].strand, d.features[1].locations[0].from, d.features[1].locations[0].to), (-1, 20, 30));
    assert_eq!(d.primers.len(), 1);
    assert_eq!(d.primers[0].seq, format!("GGATCC{}", clonebio_core::dna::reverse_complement(&d.seq[20..30])));
    // inside a zip with a folder, and beside a file that is not a sequence
    let z = archive::write_zip_stored(&[("Project/docs/insert.geneious", GENEIOUS_XML.as_bytes()), ("Project/readme.txt", b"hello")]);
    let p = formats::parse("project.geneious", &z, None).unwrap();
    assert_eq!((p.format.as_str(), p.docs.len()), ("geneious", 1));
    assert_eq!(p.docs[0].other["geneious"]["folder"], "Project/docs");
    assert!(formats::parse("x.geneious", &archive::write_zip_stored(&[("a.txt", b"nothing")]), None).is_err());
}

#[test]
fn a_zip_of_sequence_files_is_read_file_by_file() {
    // a Benchling export is a zip of GenBank files with CSV beside them; hand-made zip here, real GenBank inside
    let gb = golden("small-circular.gb");
    let z = archive::write_zip_stored(&[("export/plasmid one.gb", gb.as_bytes()), ("export/other.fa", b">other\nACGTACGTACGTACGT\n"), ("export/features.csv", b"Name,Type\nx,y\n"), ("__MACOSX/export/._plasmid one.gb", b"junk")]);
    let p = formats::parse("benchling.zip", &z, None).unwrap();
    assert_eq!(p.format, "zip");
    assert_eq!(p.docs.len(), 2);
    assert!(p.docs[0].meta.warnings.as_ref().unwrap()[0].message.contains("skipped"));
    // the archive reader on a damaged archive
    for cut in (0..z.len()).step_by(7) { let _ = archive::read_zip(&z[..cut]); let _ = formats::parse("x.zip", &z[..cut], None); }
}

// ───────── damaged input ─────────

#[test]
fn cut_and_scrambled_files_never_panic() {
    let gb = golden("small-circular.gb");
    let inputs: Vec<(&str, Vec<u8>)> = vec![
        ("a.geneious", GENEIOUS_XML.as_bytes().to_vec()),
        ("a.gcg", seqfiles::write_gcg(&formats::parse("a.gb", gb.as_bytes(), None).unwrap().docs[0]).into_bytes()),
        ("a.fastq", archive::gunzip(&fx("pstash", "example_dos.fastq.bgz")).unwrap()),
        ("a.csv", seqfiles::features_csv(&formats::parse("a.gb", gb.as_bytes(), None).unwrap().docs[0]).unwrap().into_bytes()),
        ("a.ape", gb.clone().into_bytes()),
        ("a.gff", fx("pstash", "multi_ex.gff")),
        ("a.gz", fx("pstash", "flowers.pro.gz")),
        ("a.bgz", fx("pstash", "cor6_6.gb.bgz")),
        ("a.dat", fx("pstash", "sp016")),
    ];
    for (n, b) in &inputs {
        for cut in (0..b.len()).step_by((b.len() / 150).max(1)) { let _ = formats::parse(n, &b[..cut], None); }
        let mut m = b.clone();
        for i in (0..m.len()).step_by(17) { m[i] = m[i].wrapping_add(113) }
        let _ = formats::parse(n, &m, None);
    }
}
