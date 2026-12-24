//! Whole-plasmid check from reads. The oracle is a simulation written here: a random plasmid, a mutant made from it with three
//! planted SNPs (one beside the origin, one at the far end) and one 9-base deletion, and noisy reads drawn from the mutant over
//! both strands and across the origin. The truth (the mutant's own sequence and the planted changes) is known without the code.
use clonebio_core::contig::ReadIn;
use clonebio_core::plasmidcheck::{check, reads_from_fastq, CheckOpts};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    fn chance(&mut self, p: f64) -> bool { (self.next() % 1_000_000) as f64 / 1e6 < p }
}
fn random_dna(r: &mut Rng, n: usize) -> String { (0..n).map(|_| b"ACGT"[r.below(4)] as char).collect() }
fn rc(s: &str) -> String { s.chars().rev().map(|c| match c { 'A' => 'T', 'T' => 'A', 'C' => 'G', _ => 'C' }).collect() }

/// Reads of `lo..hi` bases from a circle, either strand, with substitutions, insertions and deletions at the given rates.
fn simulate(r: &mut Rng, circle: &str, count: usize, lo: usize, hi: usize, sub: f64, indel: f64) -> Vec<ReadIn> {
    let n = circle.len();
    let doubled = format!("{circle}{circle}");
    (0..count).map(|k| {
        let len = lo + r.below(hi - lo + 1);
        let start = r.below(n);
        let mut s: String = doubled[start..start + len].to_string();
        if r.chance(0.5) { s = rc(&s) }
        let mut out = String::new();
        for c in s.chars() {
            if r.chance(indel / 2.0) { continue }                       // deletion
            if r.chance(indel / 2.0) { out.push(b"ACGT"[r.below(4)] as char) } // insertion
            if r.chance(sub) { let mut d = b"ACGT"[r.below(4)] as char; while d == c { d = b"ACGT"[r.below(4)] as char } out.push(d) } else { out.push(c) }
        }
        let q = vec![20.0; out.len()];
        ReadIn { name: Some(format!("read{k}")), bases: Some(out), quality: q }
    }).collect()
}

fn plasmid() -> String { random_dna(&mut Rng(0x9E3779B97F4A7C15), 1800) }

#[test]
fn finds_planted_snps_and_deletion_and_rebuilds_the_mutant() {
    let reference = plasmid();
    // planted: SNPs at 1-based 15, 900, 1790; deletion of 9 bases starting at 1-based 1300
    let mut m: Vec<char> = reference.chars().collect();
    let snps = [15usize, 900, 1790];
    for &p in &snps { m[p - 1] = match m[p - 1] { 'A' => 'C', 'C' => 'G', 'G' => 'T', _ => 'A' } }
    let mut mutant: String = m.iter().collect();
    let deleted: String = mutant[1299..1308].to_string();
    mutant.replace_range(1299..1308, "");
    let reads = simulate(&mut Rng(12345), &mutant, 30, 600, 1700, 0.02, 0.01);
    let rep = check(&reference, &reads, &CheckOpts::default());
    assert_eq!(rep.verdict, "differences", "{}", rep.text);
    let called: Vec<_> = rep.variants.iter().filter(|v| v.status == "called").collect();
    for &p in &snps {
        let v = called.iter().find(|v| v.kind == "substitution" && v.pos == p).unwrap_or_else(|| panic!("SNP at {p} missing:\n{}", rep.text));
        assert_eq!(v.ref_, reference[p - 1..p]);
        assert_eq!(v.alt, m[p - 1].to_string());
    }
    let del = called.iter().find(|v| v.kind == "deletion").unwrap_or_else(|| panic!("no deletion:\n{}", rep.text));
    assert_eq!(del.ref_.len(), 9);
    assert!((del.pos as i64 - 1300).abs() <= 3, "deletion at {}", del.pos);
    assert_eq!(called.len(), 4, "nothing else may be called:\n{}", rep.text);
    // the strongest check: the consensus is the mutant, base for base (the shifted-deletion alternatives give the same string)
    assert_eq!(rep.consensus, mutant);
    assert_eq!(rep.consensus_length, 1791);
    assert!(rep.origin.spanning_reads > 0);
    assert!(rep.reads.forward > 0 && rep.reads.reverse > 0);
    assert!(rep.coverage.gaps.is_empty(), "{:?}", rep.coverage.gaps);
    let _ = deleted;
}

#[test]
fn identical_plasmid_matches() {
    let reference = plasmid();
    let reads = simulate(&mut Rng(777), &reference, 30, 600, 1700, 0.02, 0.01);
    let rep = check(&reference, &reads, &CheckOpts::default());
    assert_eq!(rep.verdict, "match", "{}", rep.text);
    assert!(rep.variants.iter().all(|v| v.status != "called"));
    assert_eq!(rep.consensus, reference);
}

#[test]
fn unrelated_reads_do_not_match() {
    let reference = plasmid();
    let other = random_dna(&mut Rng(42), 1800);
    let reads = simulate(&mut Rng(5), &other, 15, 600, 1500, 0.02, 0.01);
    let rep = check(&reference, &reads, &CheckOpts::default());
    assert_eq!(rep.verdict, "no_match", "{}", rep.text);
}

#[test]
fn too_few_reads_is_incomplete_not_a_match() {
    let reference = plasmid();
    let reads = simulate(&mut Rng(9), &reference, 3, 500, 800, 0.01, 0.005);
    let rep = check(&reference, &reads, &CheckOpts::default());
    assert_eq!(rep.verdict, "incomplete", "{}", rep.text);
    assert!(!rep.coverage.gaps.is_empty());
}

#[test]
fn fastq_text_is_read_with_phred33() {
    let reads = reads_from_fastq("@a\nACGT\n+\nI#5!\n", 10).unwrap();
    assert_eq!(reads[0].quality, vec![40.0, 2.0, 20.0, 0.0]);
    assert!(reads_from_fastq("@a\nACGT\n+\n", 10).is_err());
}
