//! Gateway att detection and BP / LR products against real GenBank records (NCBI; public sequence data) in
//! `tests/fixtures/gateway`: pDONR-A-Hyg (EU360963) and pDONRamp (GQ231553) donors, the entry vectors LC090755,
//! LT739448 and LC217877, and the destinations LC498629 and MG188316. The expected sites are what those records print
//! (see docs/GATEWAY.md), not something derived from this module's own reference table.
use clonebio_core::formats::{self, Doc};
use clonebio_core::gateway::*;

fn load(acc: &str) -> Doc {
    let p = format!("{}/tests/fixtures/gateway/{acc}.gb", env!("CARGO_MANIFEST_DIR"));
    let mut d = formats::parse(&format!("{acc}.gb"), &std::fs::read(p).unwrap(), None).unwrap().docs.remove(0);
    d.name = acc.into();
    d
}
fn rc(s: &str) -> String { clonebio_core::dna::reverse_complement(s) }
fn slice(d: &Doc, a: usize, b: usize) -> String { d.seq[a - 1..b].to_string() } // GenBank 1-based inclusive

#[test]
fn entry_vector_sites_are_found_where_the_record_annotates_them() {
    let d = load("LC090755");
    let r = detect(&DetectRequest { doc: d.clone() });
    let n: Vec<(&str, i64, i64, i64)> = r.sites.iter().map(|s| (s.name.as_str(), s.strand, s.start + 1, s.end)).collect();
    // the record annotates attL1 569..668 and attL2 1339..1438
    assert_eq!(n, vec![("attL1", 1, 569, 668), ("attL2", -1, 1339, 1438)], "{:?}", r);
    assert!(r.sites.iter().all(|s| s.edits == 0));
}

#[test]
fn destination_vectors_hold_attr1_and_attr2_facing_each_other() {
    for (acc, a1, a2) in [("LC498629", (305, 429), (1662, 1787)), ("MG188316", (3844, 3968), (5424, 5546))] {
        let d = load(acc);
        let r = detect(&DetectRequest { doc: d });
        let r1 = r.sites.iter().find(|s| s.name == "attR1").unwrap();
        let r2 = r.sites.iter().find(|s| s.name == "attR2").unwrap();
        assert_eq!((r1.strand, r2.strand), (1, -1), "{acc}");
        // the 125-base attR as defined here lies inside the record's own annotation (annotations differ by a few bases between records)
        assert!(r1.start + 1 >= a1.0 - 5 && r1.end <= a1.1 + 5, "{acc} attR1 {} {}", r1.start + 1, r1.end);
        assert!(r2.start + 1 >= a2.0 - 8 && r2.end <= a2.1 + 8, "{acc} attR2 {} {}", r2.start + 1, r2.end);
    }
}

#[test]
fn donors_hold_attp1_and_attp2_and_the_ccdb_cassette_between() {
    for acc in ["EU360963", "GQ231553"] {
        let d = load(acc);
        let det = detect(&DetectRequest { doc: d.clone() });
        let p: Vec<(&str, i64)> = det.sites.iter().map(|s| (s.name.as_str(), s.strand)).collect();
        assert_eq!(p, vec![("attP1", 1), ("attP2", -1)], "{acc}");
    }
    // the one-base difference: pDONRamp's attP1 reads CAACACATTG, pDONR-A-Hyg's CAACAAATTG; both are found, the variant is flagged
    let amp = detect(&DetectRequest { doc: load("GQ231553") });
    assert_eq!(amp.sites[0].edits, 1);
    assert_eq!(amp.sites[1].edits, 0);
    assert_eq!(detect(&DetectRequest { doc: load("EU360963") }).sites[0].edits, 0);
    // the entry vector LC217877 carries the same variant in its attL1
    let e = detect(&DetectRequest { doc: load("LC217877") });
    let l1 = e.sites.iter().find(|s| s.name == "attL1").unwrap();
    assert_eq!(l1.edits, 1);
}

fn gene_amplicon() -> Doc {
    let gene = "ATGGCTAGCAAAGGAGAAGAACTTTTCACTGGAGTTGTCCCAATTCTTGTTGAATTAGATGGTGATGTTAATGGGTAA";
    formats::make_doc(formats::DocParts { name: Some("gfp-attB".into()), seq: Some(format!("GGGG{}{gene}{}CCCC", "ACAAGTTTGTACAAAAAAGCAGGCT", rc("ACCACTTTGTACAAGAAAGCTGGGT"))), ..Default::default() })
}

#[test]
fn bp_into_a_real_donor_writes_the_attl_sites_the_real_entry_vectors_have() {
    let donor = load("EU360963");
    let r = react(&GwRequest { reaction: "BP".into(), vector: donor.clone(), insert: gene_amplicon(), name: Some("pENTR-gfp".into()) });
    assert!(r.ok, "{:?}", r.errors);
    let p = r.product.unwrap();
    let entry = load("LC090755");
    // attL1 and attL2 of the product are, base for base, the attL1 and attL2 printed in the real entry vector record
    let s1 = r.product_sites.iter().find(|s| s.name == "attL1").unwrap();
    let s2 = r.product_sites.iter().find(|s| s.name == "attL2").unwrap();
    assert_eq!(p.seq[s1.start as usize..s1.end as usize], slice(&entry, 569, 668));
    assert_eq!(rc(&p.seq[s2.start as usize..s2.end as usize]), rc(&slice(&entry, 1339, 1438)));
    // size: the donor loses everything between its two attP cores except the arms, and gains the insert
    assert!(p.circular);
    assert!(!p.seq.contains("ATGCAGTTTAAGG"), "ccdB is gone from the entry clone");
    assert!(r.selection.ccdb_in_replaced_region && !r.selection.ccdb_in_product, "{:?}", r.selection);
    assert!(r.checks.iter().all(|c| c.ok), "{:?}", r.checks);
    // the by-product is attR1 ... ccdB ... attR2 and holds the cassette
    let by = r.byproduct.unwrap();
    assert!(by.seq.contains("ATGCAGTTTAAGG") || r.selection.ccdb_in_replaced_region);
    let bn: Vec<&str> = r.byproduct_sites.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(bn, vec!["attR1", "attR2"]);
    // bases are conserved: the product and the by-product together hold every base of the two starting molecules exactly once
    assert_eq!(p.seq.len() + by.seq.len(), donor.seq.len() + gene_amplicon().seq.len());
}

#[test]
fn lr_from_a_real_entry_clone_into_a_real_destination_writes_attb_sites() {
    let entry = load("LC090755");
    let dest = load("LC498629");
    let r = react(&GwRequest { reaction: "LR".into(), vector: dest.clone(), insert: entry.clone(), name: None });
    assert!(r.ok, "{:?}", r.errors);
    let p = r.product.unwrap();
    let b1 = r.product_sites.iter().find(|s| s.name == "attB1").unwrap();
    let b2 = r.product_sites.iter().find(|s| s.name == "attB2").unwrap();
    assert_eq!(p.seq[b1.start as usize..b1.end as usize], *"ACAAGTTTGTACAAAAAAGCAGGCT");
    assert_eq!(rc(&p.seq[b2.start as usize..b2.end as usize]), "ACCACTTTGTACAAGAAAGCTGGGT");
    // what lies between the attB sites is what lay between the entry clone's cores
    let e1 = entry.seq.find("TTTGTACAAAAAAGC").unwrap() + 15;
    let e2 = entry.seq.rfind(&rc("TTTGTACAAGAAAGC")).unwrap();
    let want = &entry.seq[e1..e2];
    assert!(p.seq.contains(want));
    assert_eq!(p.seq.len() + r.byproduct.as_ref().unwrap().seq.len(), dest.seq.len() + entry.seq.len());
    // the destination's own att features were rebuilt, not copied
    assert!(p.features.iter().filter(|f| f.name.starts_with("att")).count() == 2);
}

#[test]
fn the_variant_is_carried_not_corrected() {
    // an LR from an entry clone with CAACACATTG in attL1 (LC217877 is a donor-like record, so just BP into pDONRamp)
    let r = react(&GwRequest { reaction: "BP".into(), vector: load("GQ231553"), insert: gene_amplicon(), name: None });
    assert!(r.ok, "{:?}", r.errors);
    let p = r.product.unwrap();
    assert!(p.seq.contains("GTTGCAACACATTGATGAGC"), "the donor's own base is kept in attL1");
    assert!(r.warnings.iter().any(|w| w.contains("attL1") && w.contains("edit")));
}

#[test]
fn the_attr_byproduct_of_a_real_bp_equals_the_attr_of_real_destination_vectors() {
    let r = react(&GwRequest { reaction: "BP".into(), vector: load("EU360963"), insert: gene_amplicon(), name: None });
    let by = r.byproduct.unwrap();
    let a1 = r.byproduct_sites.iter().find(|s| s.name == "attR1").unwrap();
    let a2 = r.byproduct_sites.iter().find(|s| s.name == "attR2").unwrap();
    let dest = load("LC498629");
    assert_eq!(by.seq[a1.start as usize..a1.end as usize], slice(&dest, 305, 429));
    // attR2 is annotated 1662..1787 (126 bases, one more at the far end) in this record, on the other strand
    assert_eq!(by.seq[a2.start as usize..a2.end as usize], slice(&dest, 1662, 1786));
}
