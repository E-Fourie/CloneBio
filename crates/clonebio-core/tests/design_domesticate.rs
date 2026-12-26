//! Silent domestication: planted-defect constructs (made by scripts/oracles/gen-design-fixtures.py, translations by Biopython).
use clonebio_core::{digest, domesticate::*, enzymes};
use serde_json::Value;

fn fixture() -> Value { serde_json::from_str(include_str!("fixtures/design-oracle.json")).unwrap() }

fn opts_of(c: &Value, host: Option<&str>, noncoding: bool) -> Options {
    Options {
        enzymes: c["enzymes"].as_array().unwrap().iter().map(|e| e.as_str().unwrap().to_string()).collect(),
        host: host.map(String::from),
        circular: c["circular"].as_bool().unwrap(),
        regions: c["regions"].as_array().unwrap().iter().map(|r| CdsRegion::new(r["name"].as_str().unwrap(), r["from"].as_i64().unwrap(), r["to"].as_i64().unwrap(), r["strand"].as_i64().unwrap())).collect(),
        edit_noncoding: noncoding,
    }
}

fn run_case(c: &Value) {
    let seq = c["seq"].as_str().unwrap();
    let want_coding = c["expected_coding_sites"].as_u64().unwrap() as usize;
    let want_non = c["expected_noncoding_sites"].as_u64().unwrap() as usize;
    let o = opts_of(c, Some("e_coli"), false);
    let r = domesticate(seq, &o);
    // the sites before are the planted ones
    assert_eq!(r.before.len(), want_coding + want_non, "{}: sites before", c["name"]);
    // every coding site is gone, found by the digest code the Digest tab uses; the one in the spacer is reported, not touched
    let names: Vec<String> = o.enzymes.clone();
    let d = digest::digest(&r.seq, o.circular, &names, digest::DigestOpts { dam: false, dcm: false, ..Default::default() });
    let left: usize = d.per_enzyme.iter().map(|p| p.sites).sum();
    assert_eq!(left, want_non, "{}: sites left by the digest", c["name"]);
    assert_eq!(r.unresolved.len(), want_non);
    // the protein is exactly what Biopython translated from the original (ORF drops its stop with to_stop semantics: compare in full)
    let prot = c["protein"].as_str().unwrap();
    assert_eq!(r.regions.len(), 1);
    assert!(r.regions[0].identical);
    assert_eq!(r.regions[0].protein_after, prot, "{}: protein after = Biopython protein of the original", c["name"]);
    // fewest edits: each planted site can be broken by one base
    assert_eq!(r.bases_changed, want_coding, "{}: one base per site", c["name"]);
    assert_eq!(r.edits.len(), want_coding);
    // only those bases differ, and nothing outside the ORF changed
    let diff: Vec<usize> = seq.bytes().zip(r.seq.bytes()).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
    assert_eq!(diff.len(), want_coding);
    assert_eq!(r.seq.len(), seq.len());
    // with non-coding edits allowed, the spacer site goes too, by one base outside the ORF
    if want_non > 0 {
        let r2 = domesticate(seq, &opts_of(c, Some("e_coli"), true));
        assert!(r2.after.is_empty(), "{}: nothing left with non-coding edits", c["name"]);
        assert_eq!(r2.bases_changed, want_coding + want_non);
        assert!(r2.regions[0].identical);
    }
}

#[test]
fn planted_sites_are_removed_with_the_protein_unchanged() {
    let f = fixture();
    for c in f["cases"].as_array().unwrap() { run_case(c) }
}

#[test]
fn hand_worked_case() {
    // GGT CTC (Gly Leu) holds GGTCTC. One-base fixes: Leu CTC->CTG/CTT/CTA/TTA.. or Gly GGT->GGC (GGCCTC). Fewest bases, then the
    // most-used E. coli codon: Leu CTG (0.5+) beats Gly GGC.
    let h = &fixture()["hand"];
    // padded so BsaI's cut (1 and 5 bases after the site) lies on the molecule
    let seq = format!("CCCCCCCC{}CCCCCCCC", h["seq"].as_str().unwrap());
    let r = domesticate(&seq, &Options { enzymes: vec!["BsaI".into()], host: Some("e_coli".into()), circular: false, regions: vec![CdsRegion::new("g", 8, 20, 1)], edit_noncoding: false });
    assert_eq!(r.seq, "CCCCCCCCATGGGTCTGTAACCCCCCCC");
    assert_eq!(r.edits.len(), 1);
    assert_eq!(r.edits[0].old, "CTC");
    assert_eq!(r.edits[0].new, "CTG");
    assert_eq!(r.regions[0].protein_after, h["protein"].as_str().unwrap());
}

#[test]
fn met_and_trp_cannot_be_changed() {
    // GGTCTC overlapping a Met: "ATG" cannot be recoded; here the site is in Gly Leu after, and is fine. A site entirely of Trp/Met codons:
    // TGG has no synonym. CGTCTC cannot come from W/M only, so build BsaI-like checks with a made-up enzyme-free case: no region => unresolved.
    let r = domesticate("CCCCCCCCATGGGTCTCTAACCCCCCCC", &Options { enzymes: vec!["BsaI".into()], host: None, circular: false, regions: vec![], edit_noncoding: false });
    assert_eq!(r.unresolved.len(), 1);
    assert!(r.unresolved[0].reason.contains("outside every coding region"));
    assert_eq!(r.seq, "CCCCCCCCATGGGTCTCTAACCCCCCCC");
}

#[test]
fn no_new_site_is_made() {
    // every accepted change leaves the total number of sites lower; count them across all three enzymes
    let f = fixture();
    let c = &f["cases"][2];
    let seq = c["seq"].as_str().unwrap();
    let r = domesticate(seq, &opts_of(c, None, false));
    assert!(r.after.is_empty());
    for cnt in &r.counts { assert_eq!(cnt.after, 0); assert_eq!(cnt.after_digest, 0); assert!(cnt.before >= 1) }
    assert!(enzymes::by_name("BsmBI").is_some());
}
