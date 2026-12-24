//! BED and VCF export (read back by the CloneBio readers and, for VCF, applied to the reference by a brute-force check) and the
//! order sheets (exact text).
use clonebio_core::exports::{self, Change};
use clonebio_core::formats::{self, make_doc, DocParts, Feature, Part, Quals};
use clonebio_core::orders::{self, Delimiter, IdtOpts, Oligo};
use clonebio_core::readers::{self, ReadOpts};

struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 >> 11 } fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize } }

fn seq(r: &mut Rng, n: usize) -> String { (0..n).map(|_| ['A', 'C', 'G', 'T'][r.below(4)]).collect() }

#[test]
fn vcf_records_rebuild_the_other_sequence() {
    let mut r = Rng(0x9E3779B97F4A7C15);
    for case in 0..60 {
        let n = 60 + r.below(300);
        let reference = seq(&mut r, n);
        let mut alt: Vec<char> = reference.chars().collect();
        for _ in 0..r.below(8) {
            let at = r.below(alt.len());
            match r.below(3) {
                0 => alt[at] = ['A', 'C', 'G', 'T'][r.below(4)],
                1 => { for _ in 0..1 + r.below(6) { if at < alt.len() { alt.remove(at); } } }
                _ => { for k in 0..1 + r.below(6) { alt.insert(at.min(alt.len()), ['A', 'C', 'G', 'T'][r.below(4)]); let _ = k; } }
            }
        }
        let alt: String = alt.into_iter().collect();
        if alt.is_empty() { continue }
        let ch = exports::changes(&reference, &alt).unwrap();
        assert_eq!(exports::apply(&reference, &ch).unwrap(), alt, "case {case}");
        // records are in order and do not touch each other
        for w in ch.windows(2) { assert!(w[0].pos + w[0].r#ref.len() <= w[1].pos, "case {case}: overlapping records {w:?}") }
        // and the file reads back to the same records
        let a = make_doc(DocParts { name: Some("ref 1".into()), seq: Some(reference.clone()), ..Default::default() });
        let b = make_doc(DocParts { name: Some("alt".into()), seq: Some(alt.clone()), ..Default::default() });
        let text = exports::vcf(&a, &b).unwrap();
        let v = readers::parse_vcf(&text, ReadOpts::default()).unwrap_or_else(|e| panic!("case {case}: {e:?}"));
        let back: Vec<Change> = v.records.iter().map(|x| Change { pos: x.pos as usize, r#ref: x.r#ref.clone(), alt: x.alt[0].text.clone() }).collect();
        assert_eq!(back, ch, "case {case}");
        assert!(v.records.iter().all(|x| x.chrom == "ref_1"));
    }
}

#[test]
fn vcf_handles_the_ends_and_identical_sequences() {
    let ch = exports::changes("ACGTACGTAC", "ACGTACGTAC").unwrap();
    assert!(ch.is_empty());
    // a base missing at the very start is written with the base after it
    let ch = exports::changes("TTACGGATCCAGGCTA", "TACGGATCCAGGCTA").unwrap();
    assert_eq!(ch, vec![Change { pos: 1, r#ref: "TT".into(), alt: "T".into() }]);
    let ch = exports::changes("ACGGATCCAGGCTAT", "ACGGATCCAGGCTATTT").unwrap();
    assert_eq!(exports::apply("ACGGATCCAGGCTAT", &ch).unwrap(), "ACGGATCCAGGCTATTT");
    let a = make_doc(DocParts { name: Some("a".into()), seq: Some("ACGT".into()), molecule: Some("protein".into()), ..Default::default() });
    assert!(exports::vcf(&a, &a).is_err());
}

fn feature(ty: &str, name: &str, strand: i64, parts: &[(i64, i64)]) -> Feature {
    Feature::new(ty, name, strand, parts.iter().map(|&(a, b)| Part::new(a, b, strand)).collect(), Quals::new())
}

#[test]
fn bed_reads_back_with_the_bed_reader() {
    let features = vec![
        feature("CDS", "lacZ alpha", -1, &[(100, 400)]),
        feature("exon", "two parts", 1, &[(500, 560), (700, 790)]),
        feature("promoter", "p", 0, &[(10, 40)]),
        feature("source", "whole", 0, &[(0, 1000)]),
    ];
    let d = make_doc(DocParts { name: Some("my plasmid".into()), seq: Some("A".repeat(1000)), circular: true, features, ..Default::default() });
    let text = exports::bed(&d).unwrap();
    let r = readers::parse_bed(&text, ReadOpts::default()).unwrap();
    assert_eq!(r.records.len(), 3);
    let a = &r.records[0];
    assert_eq!((a.chrom.as_str(), a.start, a.end, a.name.as_deref(), a.strand.as_str()), ("my_plasmid", 100, 400, Some("lacZ alpha"), "-"));
    let b = &r.records[1];
    assert_eq!((b.start, b.end, b.strand.as_str()), (500, 790, "+"));
    let blocks: Vec<(u64, u64)> = b.blocks.as_ref().unwrap().iter().map(|x| (x.from, x.to)).collect();
    assert_eq!(blocks, vec![(500, 560), (700, 790)]);
    assert_eq!(r.records[2].strand, ".");
    let none = make_doc(DocParts { seq: Some("ACGT".into()), ..Default::default() });
    assert!(exports::bed(&none).is_err());
}

#[test]
fn bed_of_a_real_file_round_trips() {
    // sample-e.dna (Biopython test file): the spans the SnapGene reader gives come back unchanged
    let b = std::fs::read(format!("{}/tests/fixtures/snapgene/pFA-KanMX4.dna", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let d = formats::parse("pFA-KanMX4.dna", &b, None).unwrap().docs.remove(0);
    let r = readers::parse_bed(&exports::bed(&d).unwrap(), ReadOpts::default()).unwrap();
    let want: Vec<(i64, i64)> = d.features.iter().filter(|f| f.r#type != "source").map(|f| (f.locations.iter().map(|p| p.from).min().unwrap(), f.locations.iter().map(|p| p.to).max().unwrap())).collect();
    let got: Vec<(i64, i64)> = r.records.iter().map(|x| (x.start as i64, x.end as i64)).collect();
    assert_eq!(got, want);
}

fn o(n: &str, s: &str) -> Oligo { Oligo { name: n.into(), seq: s.into() } }

#[test]
fn idt_bulk_text_is_exact() {
    let s = orders::idt_bulk(&[o("fwd", "acgtacgt"), o("rev", "TTGGCCAA")], &IdtOpts::default()).unwrap();
    assert_eq!(s.text, "Name\tSequence\tScale\tPurification\r\nfwd\tACGTACGT\t25nm\tSTD\r\nrev\tTTGGCCAA\t25nm\tSTD\r\n");
    assert!(s.notes.is_empty());
    let c = orders::idt_bulk(&[o("a,b", "ACGT")], &IdtOpts { scale: "100nm".into(), purification: "HPLC".into(), delimiter: Delimiter::Comma }).unwrap();
    assert_eq!(c.text, "Name,Sequence,Scale,Purification\r\na_b,ACGT,100nm,HPLC\r\n");
    assert_eq!(c.notes.len(), 1);
}

#[test]
fn order_sheets_refuse_what_the_vendor_would() {
    let d = IdtOpts::default();
    assert!(orders::idt_bulk(&[], &d).is_err());
    assert!(orders::idt_bulk(&[o("x", "ACGU")], &d).unwrap_err().contains("letter U"));
    assert!(orders::idt_bulk(&[o("x", "")], &d).is_err());
    assert!(orders::idt_bulk(&[o("x", "ACGT")], &IdtOpts { scale: "7nm".into(), ..d.clone() }).is_err());
    assert!(orders::idt_bulk(&[o("x", "ACGT")], &IdtOpts { purification: "magic".into(), ..d }).is_err());
    // repeated and empty names are made unique and said so
    let s = orders::twist_csv(&[o("p", "ACGTN"), o("p", "GGGG"), o("", "TTTT")]).unwrap();
    assert_eq!(s.text, "Name,Sequence\r\np,ACGTN\r\np_2,GGGG\r\noligo_3,TTTT\r\n");
    assert_eq!(s.notes.len(), 2);
    assert!(orders::twist_csv(&[o("x", "ACGR")]).is_err());
}

#[test]
fn primers_come_from_the_document() {
    let mut q = Quals::new();
    q.set("note", vec!["primer GGGAATTCACGTACGT".into()]);
    let f = Feature::new("primer_bind", "M13 fwd", 1, vec![Part::new(4, 12, 1)], q);
    let d = make_doc(DocParts { name: Some("t".into()), seq: Some("TTTTACGTACGTAAAA".into()), features: vec![f], ..Default::default() });
    let ol = orders::from_doc(&d);
    assert_eq!(ol, vec![o("M13 fwd", "GGGAATTCACGTACGT")]);
}
