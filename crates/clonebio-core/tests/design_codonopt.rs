//! Codon optimiser oracles: the standard code written out independently, Biopython's CAI, Kazusa spot checks, brute-force constraint checks.
use clonebio_core::{codon, codonopt::*};
use serde_json::Value;

fn fixture() -> Value { serde_json::from_str(include_str!("fixtures/design-oracle.json")).unwrap() }

/// The NCBI standard code, in TCAG order (written here, not taken from the crate).
fn translate(dna: &str) -> String {
    let code = b"FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG";
    let idx = |c: u8| "TCAG".bytes().position(|x| x == c).unwrap();
    dna.as_bytes().as_chunks::<3>().0.iter().map(|t| code[idx(t[0]) * 16 + idx(t[1]) * 4 + idx(t[2])] as char).collect()
}

#[test]
fn protein_identity_on_1000_random_proteins() {
    let f = fixture();
    let prots = f["random_proteins"].as_array().unwrap();
    assert_eq!(prots.len(), 1000);
    for (i, p) in prots.iter().enumerate() {
        let p = p.as_str().unwrap();
        let host = ["e_coli", "human", "yeast", "arabidopsis"][i % 4];
        let mut o = Options::new(host);
        o.strategy = [Strategy::Max, Strategy::Weighted][i % 2];
        o.seed = i as u64 + 1;
        o.avoid_enzymes = vec!["BsaI".into(), "BsmBI".into(), "BbsI".into()];
        o.max_homopolymer = Some(5);
        o.gc = Some((50, 30.0, 70.0));
        let r = optimise_protein(p, &o).unwrap();
        assert!(r.protein_identical);
        assert_eq!(translate(&r.dna), format!("{p}*"), "protein {i}");
        for m in ["GGTCTC", "GAGACC", "CGTCTC", "GAGACG", "GAAGAC", "GTCTTC"] {
            if !r.remaining.iter().any(|x| x.kind == "motif") { assert!(!r.dna.contains(m), "protein {i} still has {m}") }
        }
    }
}

#[test]
fn constraints_are_met_when_a_fix_exists() {
    let f = fixture();
    let prots = f["random_proteins"].as_array().unwrap();
    let mut met = 0;
    for (i, p) in prots.iter().take(60).enumerate() {
        let mut o = Options::new("e_coli");
        o.avoid_enzymes = vec!["BsaI".into(), "BsmBI".into()];
        o.max_homopolymer = Some(6);
        o.gc = Some((60, 25.0, 75.0));
        o.repeat_len = Some(24);
        let r = optimise_protein(p.as_str().unwrap(), &o).unwrap();
        if r.remaining.is_empty() {
            met += 1;
            let d = r.dna.as_bytes();
            let mut run = 1; for k in 1..d.len() { if d[k] == d[k - 1] { run += 1; assert!(run <= 6, "run {i}") } else { run = 1 } }
            for w in d.windows(60) { let g = w.iter().filter(|&&b| b == b'G' || b == b'C').count() as f64 * 100.0 / 60.0; assert!((25.0 - 1e-9..=75.0 + 1e-9).contains(&g), "gc {i}") }
            let mut seen = std::collections::HashMap::new();
            for (k, w) in d.windows(24).enumerate() { if let Some(&first) = seen.get(w) { assert!(k < first + 24, "repeat {i}") } else { seen.insert(w, k); } }
        }
    }
    assert!(met >= 55, "only {met} of 60 met every constraint");
}

#[test]
fn max_mode_is_the_hosts_favourite_codon_for_every_residue() {
    let r = optimise_protein("MKLLAGWSTV", &Options::new("e_coli")).unwrap();
    let t = codon::table("e_coli").unwrap();
    let want: String = "MKLLAGWSTV".chars().map(|a| t.by_aa[&a.to_string()][0].as_str()).collect::<String>() + &t.by_aa["*"][0];
    assert_eq!(r.dna, want);
}

#[test]
fn cai_equals_biopython() {
    // Biopython's CodonAdaptationIndex built from reference genes holding each codon of the table as often as the table counts it.
    let f = fixture();
    for h in f["cai"].as_array().unwrap() {
        let host = h["host"].as_str().unwrap();
        for t in h["tests"].as_array().unwrap() {
            let mine = codon::cai(t["seq"].as_str().unwrap(), host).unwrap().cai;
            let theirs = t["cai"].as_f64().unwrap();
            assert!((mine - theirs).abs() < 1e-9, "{host}: {mine} vs {theirs}");
        }
    }
}

#[test]
fn tables_match_kazusa_spot_values() {
    // Kazusa Codon Usage Database, Homo sapiens: CTG 39.6 per thousand.
    let human = codon::list().into_iter().find(|o| o.id == "human").unwrap();
    let per_k = codon::table("human").unwrap().counts["CTG"] / human.codons * 1000.0;
    assert!((per_k - 39.6).abs() < 0.1, "{per_k}");
    // E. coli: this table counts all GenBank E. coli genes (53.1 per thousand); Kazusa's K-12 figure is 52.8.
    let ec = codon::list().into_iter().find(|o| o.id == "e_coli").unwrap();
    let per_k = codon::table("e_coli").unwrap().counts["CTG"] / ec.codons * 1000.0;
    assert!((per_k - 52.8).abs() < 1.0, "{per_k}");
}

#[test]
fn harmonise_keeps_the_rhythm_and_the_protein() {
    let src = "ATGCTACTGCTACTGAAAAAGTAA";
    let mut o = Options::new("human");
    o.strategy = Strategy::Harmonise;
    o.source_host = Some("e_coli".into());
    let r = optimise_dna(src, &o).unwrap();
    assert!(r.protein_identical);
    assert_eq!(translate(&r.dna), translate(src));
    // CTA (rare in E. coli) must not become the human favourite CTG; CTG (E. coli favourite) does
    assert_ne!(&r.dna[3..6], "CTG");
    assert_eq!(&r.dna[6..9], "CTG");
    assert!(optimise_dna(src, &Options::new("human")).unwrap().protein_identical);
}
