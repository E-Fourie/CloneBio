//! CRISPR tests. Oracles: the authors' CFD functions and the MIT formula text (fixtures/crispr-scores.json, made by
//! scripts/parity/crispr-scores.py), a brute-force scan written here, hand-counted sites on a short string, and an enumeration of
//! bulged guide variants for the bulge search.
use clonebio_core::crispr::{self, genome::*, FinderOpts};
use clonebio_core::dna;
use serde_json::Value;
use std::collections::BTreeSet;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn dna(&mut self, n: usize) -> String { (0..n).map(|_| b"ACGT"[(self.next() % 4) as usize] as char).collect() }
}

#[test]
fn scores_match_the_reference_fixture() {
    let rows: Vec<Value> = serde_json::from_str(include_str!("fixtures/crispr-scores.json")).unwrap();
    assert_eq!(rows.len(), 60);
    for r in rows {
        let (g, s, p) = (r["guide"].as_str().unwrap(), r["site"].as_str().unwrap(), r["pam"].as_str().unwrap());
        let cfd = crispr::cfd_score(g, s, p).unwrap();
        assert!((cfd - r["cfd"].as_f64().unwrap()).abs() < 1e-12, "cfd {g} {s} {p}");
        let mit = crispr::mit_hit_score(g, s);
        assert!((mit - r["mit"].as_f64().unwrap()).abs() < 1e-9, "mit {g} {s}");
    }
}

#[test]
fn mit_hand_case() {
    // mismatches at spacer positions 6 and 7: (1-0.395)(1-0.317) / ((19-1)/19*4+1) / 4 = 0.0216
    let g = "AAAAAAAAAAAAAAAAAAAA";
    let s = "AAAAACCAAAAAAAAAAAAA";
    assert!((crispr::mit_hit_score(g, s) - 2.1566).abs() < 1e-3);
    assert_eq!(crispr::mit_hit_score(g, g), 100.0);
    assert!((crispr::mit_guide_score(0.0) - 100.0).abs() < 1e-12);
    assert!((crispr::mit_guide_score(100.0) - 50.0).abs() < 1e-12);
}

#[test]
fn cfd_table_is_the_irregular_published_one() {
    // identical sites with the NGG PAM score 1; a PAM score from the paper; and the table is not smooth
    let g = "GACGCATAAAGATGAGACGC";
    assert_eq!(crispr::cfd_score(g, g, "GG"), Some(1.0));
    assert!((crispr::cfd_score(g, g, "AG").unwrap() - 0.259259259).abs() < 1e-9);
    assert_eq!(crispr::cfd_score(g, g, "TT"), Some(0.0));
}

/// A reference scan: both strands as plain strings, PAM compared letter by letter.
fn brute(seq: &str, circular: bool, pam: &str, five: bool, l: usize) -> BTreeSet<(i8, usize, String, String)> {
    let n = seq.len();
    let p = pam.len();
    let w = l + p;
    let mut out = BTreeSet::new();
    for strand in [1i8, -1] {
        let t = if strand == 1 { seq.to_string() } else { dna::reverse_complement(seq) };
        let text = if circular { format!("{t}{}", &t[..w - 1]) } else { t.clone() };
        let count = if circular { n } else { n + 1 - w };
        for i in 0..count {
            let win = &text[i..i + w];
            let (sp, pm) = if five { (&win[p..], &win[..p]) } else { (&win[..l], &win[l..]) };
            if !pm.bytes().zip(pam.bytes()).all(|(b, c)| dna::matches_code(b, c)) { continue }
            if !sp.bytes().all(|b| b"ACGT".contains(&b)) { continue }
            // top-strand start of the protospacer
            let top_start = if strand == 1 { if five { i + p } else { i } } else {
                let end_excl = n - i; // rc window [i, i+w) is top [n-i-w, n-i)
                let spacer_end = if five { (end_excl + n - p) % n } else { end_excl };
                (spacer_end + n - l) % n
            };
            out.insert((strand, top_start % n, sp.to_string(), pm.to_string()));
        }
    }
    out
}

#[test]
fn guide_finder_equals_brute_force() {
    let mut rng = Rng(0x9e3779b97f4a7c15);
    for id in ["spcas9", "sacas9", "cas12a", "spry", "cjcas9", "spcas9-vqr"] {
        let nuc = crispr::nuclease(id).unwrap();
        for circular in [false, true] {
            for len in [40usize, 333] {
                let seq = rng.dna(len);
                let want = brute(&seq, circular, nuc.pam, nuc.pam_five_prime, nuc.spacer_len);
                let got: BTreeSet<_> = crispr::find_guides(&seq, nuc, &FinderOpts { circular, ..Default::default() })
                    .into_iter().map(|g| (g.strand, g.range.from as usize, g.spacer, g.pam)).collect();
                assert_eq!(got, want, "{id} circular={circular} len={len}");
            }
        }
    }
}

#[test]
fn hand_counted_sixty_base_string() {
    // a short string, built so the NGG sites are known: top-strand GGs at 24-25 (AGG at 23..26 => site AGG? see below) are counted by hand
    let seq = "ACGTTGCATCGATCGTAGCTAGCTAAGCTTGACCTGATCGGATCCTAGCATGCAAGTCCATTGACGT";
    let nuc = crispr::nuclease("spcas9").unwrap();
    // by hand: 'GG' occurs on the top strand at indices 38-39 (ATCGG) only; a protospacer needs 20 bases before the N, so the N is
    // index 37 and the protospacer is the 20 bases before it. On the bottom strand 'CC' on top: indices 31-32 (ACCTG) and 45-46 (TCCTAG): a CC at
    // i,i+1 gives an NGG site on the bottom strand with the protospacer to the right: it needs i+3+20 <= 60.
    let tops = seq.match_indices("GG").map(|(i, _)| i).collect::<Vec<_>>();
    let bottoms = seq.match_indices("CC").map(|(i, _)| i).collect::<Vec<_>>();
    let want_top = tops.iter().filter(|&&i| i >= 21).count();
    let want_bot = bottoms.iter().filter(|&&i| i + 3 + 20 <= seq.len()).count();
    let g = crispr::find_guides(seq, nuc, &FinderOpts::default());
    assert_eq!(g.iter().filter(|x| x.strand == 1).count(), want_top);
    assert_eq!(g.iter().filter(|x| x.strand == -1).count(), want_bot);
    assert_eq!(want_top, 1);
    // the one top-strand site: protospacer 17..37, PAM 37..40, cut 3 before the PAM
    let t = g.iter().find(|x| x.strand == 1).unwrap();
    let gg = tops.iter().copied().find(|&i| i >= 21).unwrap() as i64; // the N is gg - 1
    assert_eq!((t.range.from, t.range.to, t.pam_range.from, t.cut), (gg - 21, gg - 1, gg - 1, (gg - 4) as usize));
    assert_eq!(t.pam, "CGG");
}

#[test]
fn circular_wrap_and_cut_positions() {
    // GG at the very start, protospacer across the origin: top bases 'GG' at 0,1 and N at 59; protospacer 39..59
    let mut s: Vec<u8> = b"ATATATATATATATATATATATATATATATATATATATATATATATATATATATATATAT".to_vec();
    s.truncate(60);
    s[0] = b'G'; s[1] = b'G';
    let seq = String::from_utf8(s).unwrap();
    let nuc = crispr::nuclease("spcas9").unwrap();
    let lin = crispr::find_guides(&seq, nuc, &FinderOpts::default());
    let circ = crispr::find_guides(&seq, nuc, &FinderOpts { circular: true, ..Default::default() });
    assert!(circ.len() > lin.len());
    let w = circ.iter().find(|g| g.pam_range.from == 59 && g.strand == 1).unwrap();
    assert_eq!((w.range.from, w.range.to, w.pam_range.to), (39, 59, 2)); // the PAM wraps
    assert_eq!(w.cut, 56);
    // minus strand: CC at 10,11 -> protospacer to the right 13..33, cut 3 bases from the PAM
    let mut s2 = vec![b'A'; 60];
    s2[10] = b'C'; s2[11] = b'C';
    let g2 = crispr::find_guides(&String::from_utf8(s2).unwrap(), nuc, &FinderOpts::default());
    let m = g2.iter().find(|g| g.strand == -1).unwrap();
    assert_eq!((m.range.from, m.range.to, m.pam_range.from, m.cut), (13, 33, 10, 16));
    // Cas12a: PAM TTTA at 5..9 on top, protospacer 9..32, cut 18 bases in
    let mut s3 = vec![b'C'; 80];
    s3[5..9].copy_from_slice(b"TTTA");
    let c = crispr::find_guides(&String::from_utf8(s3).unwrap(), crispr::nuclease("cas12a").unwrap(), &FinderOpts::default());
    let t = c.iter().find(|g| g.strand == 1).unwrap();
    assert_eq!((t.range.from, t.range.to, t.cut), (9, 32, 27));
}

#[test]
fn filters_and_stems() {
    assert_eq!(crispr::longest_stem(b"GGGGAAAACCCC"), 4);
    assert_eq!(crispr::longest_stem(b"ACACACACACACACACACAC"), 0);
    let nuc = crispr::nuclease("spcas9").unwrap();
    let seq = format!("{}TTTTCAGCAGCAGCAGAGCGCGG", "A".repeat(2));
    let g = crispr::find_guides(&seq, nuc, &FinderOpts::default());
    assert!(g.iter().any(|x| x.issues.iter().any(|i| i.contains("TTTT"))));
}

#[test]
fn oligos_for_vectors() {
    let v = crispr::vector("px330").unwrap();
    let o = crispr::oligos("GACGCATAAAGATGAGACGC", v, false, None, None);
    assert_eq!((o.top.as_str(), o.bottom.as_str(), o.added_g), ("CACCGACGCATAAAGATGAGACGC", "AAACGCGTCTCATCTTTATGCGTC", false));
    let o = crispr::oligos("TACGCATAAAGATGAGACGC", v, false, None, None);
    assert_eq!((o.top.as_str(), o.bottom.as_str(), o.added_g), ("CACCGTACGCATAAAGATGAGACGC", "AAACGCGTCTCATCTTTATGCGTAC", true));
}

#[test]
fn base_editor_window() {
    let e = &crispr::editors()[0];
    assert_eq!(crispr::editing_window("AAACCCAAAAAAAAAAAAAA", e), vec![4, 5, 6]);
}

fn mutate(rng: &mut Rng, s: &str, n: usize) -> String {
    let mut b: Vec<u8> = s.bytes().collect();
    let mut done = BTreeSet::new();
    while done.len() < n { let i = (rng.next() % b.len() as u64) as usize; if done.insert(i) { b[i] = *b"ACGT".iter().find(|&&c| c != b[i]).unwrap() } }
    String::from_utf8(b).unwrap()
}

#[test]
fn genome_search_equals_brute_force() {
    let mut rng = Rng(12345);
    let mut genome = rng.dna(30_000);
    let guide = rng.dna(20);
    // plant copies with 0 to 5 mismatches, both strands, each followed by a PAM
    let mut at = 1000;
    for (k, mm) in [0, 1, 2, 3, 4, 5, 4, 2].iter().enumerate() {
        let site = format!("{}{}", mutate(&mut rng, &guide, *mm), if k % 3 == 0 { "TGG" } else { "AGG" });
        let site = if k % 2 == 1 { dna::reverse_complement(&site) } else { site };
        genome.replace_range(at..at + 23, &site);
        at += 2500;
    }
    let rec = Record { name: "chrT".into(), seq: genome.clone().into_bytes(), circular: true };
    for max in [1usize, 2, 4] {
        let ix = Index::build(vec![rec.clone()], "NGG", false, 20, max).unwrap();
        for m in 0..=max {
            let got: BTreeSet<_> = ix.search(&guide, m).unwrap().into_iter().map(|h| (h.strand, h.range.from as usize, h.site_row)).collect();
            let want: BTreeSet<_> = brute(&genome, true, "NGG", false, 20).into_iter()
                .filter(|(_, _, s, _)| s.bytes().zip(guide.bytes()).filter(|(a, b)| a != b).count() <= m)
                .map(|(st, p, s, _)| (st, p, s)).collect();
            assert_eq!(got, want, "index built for {max}, asked {m}");
        }
    }
    // per-site mismatch positions are right
    let ix = Index::build(vec![rec], "NGG", false, 20, 4).unwrap();
    for h in ix.search(&guide, 4).unwrap() {
        let diff: Vec<usize> = guide.bytes().zip(h.site_row.bytes()).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i + 1).collect();
        assert_eq!(h.mismatches, diff);
    }
}

/// Cost of the cheapest way to line the guide up with the bases before a PAM, by listing every guide variant: delete `r` guide bases,
/// put `d` wildcard bases in.
fn variants(g: &[u8], r: usize, d: usize) -> Vec<Vec<Option<u8>>> {
    let mut cur: Vec<Vec<Option<u8>>> = vec![g.iter().map(|&b| Some(b)).collect()];
    for _ in 0..r { cur = cur.iter().flat_map(|v| (0..v.len()).map(move |i| { let mut w = v.clone(); w.remove(i); w })).collect() }
    for _ in 0..d { cur = cur.iter().flat_map(|v| (0..=v.len()).map(move |i| { let mut w = v.clone(); w.insert(i, None); w })).collect() }
    cur
}

#[test]
fn bulge_search_equals_enumeration() {
    let mut rng = Rng(777);
    let mut genome = rng.dna(6_000);
    let guide = rng.dna(20);
    // a copy with a base missing (DNA lacks one: RNA bulge), one with an extra base (DNA bulge), one plain
    let del: String = format!("{}{}", &guide[..9], &guide[10..]);
    let ins = format!("{}T{}", &guide[..12], &guide[12..]);
    genome.replace_range(500..500 + 22, &format!("{del}TGG"));
    genome.replace_range(2000..2000 + 24, &format!("{ins}CGG"));
    genome.replace_range(4000..4000 + 23, &format!("{}AGG", mutate(&mut rng, &guide, 2)));
    let rec = Record { name: "g".into(), seq: genome.clone().into_bytes(), circular: true };
    let ix = Index::build(vec![rec], "NGG", false, 20, 2).unwrap();
    let (max_mm, max_r, max_d) = (2usize, 1usize, 1usize);
    let got = ix.search_bulges(&guide, max_mm, max_d, max_r).unwrap();
    assert!(got.iter().any(|h| h.rna_bulges == 1 && h.strand == 1 && h.range.from == (501 - 1) || h.rna_bulges == 1));
    assert!(got.iter().any(|h| h.dna_bulges == 1));
    // oracle: every PAM position on both strands, every guide variant
    let n = genome.len();
    let mut want: BTreeSet<(i8, usize, usize)> = BTreeSet::new(); // strand, PAM top start, cost
    let vs: Vec<(usize, usize, Vec<Vec<Option<u8>>>)> = (0..=max_r).flat_map(|r| (0..=max_d).map(move |d| (r, d))).map(|(r, d)| (r, d, variants(guide.as_bytes(), r, d))).collect();
    for strand in [1i8, -1] {
        let t = if strand == 1 { genome.clone() } else { dna::reverse_complement(&genome) };
        let text = format!("{t}{}", &t[..60]);
        for i in 0..n {
            // PAM at i..i+3 on this strand: N G G
            if &text[i + 1..i + 3] != "GG" { continue }
            let mut best: Option<(usize, usize)> = None; // cost, bulges
            for (r, d, vlist) in &vs {
                for v in vlist {
                    // the variant is aligned with its last base next to the PAM
                    let len = v.len();
                    let win = (i + n - len) % n;
                    let wtext = if win + len <= text.len() { text[win..win + len].to_string() } else { continue };
                    let wtext = if i >= len { wtext } else { let tt = format!("{t}{t}"); tt[(i + n - len)..(i + n)].to_string() };
                    let mm = v.iter().zip(wtext.bytes()).filter(|(a, b)| a.is_some_and(|x| x != *b)).count();
                    if mm > max_mm { continue }
                    let key = (mm + r + d, r + d);
                    if best.is_none_or(|b| key < b) { best = Some(key) }
                }
            }
            if let Some((cost, bulges)) = best {
                if bulges > 0 {
                    let pam_top = if strand == 1 { i } else { n - i - 3 };
                    want.insert((strand, pam_top, cost));
                }
            }
        }
    }
    let have: BTreeSet<(i8, usize, usize)> = got.iter().map(|h| {
        // PAM top start: the hit's range ends or starts at the PAM
        let pam_top = if h.strand == 1 { h.range.to as usize } else { (h.range.from as usize + n - 3) % n };
        (h.strand, pam_top, h.mismatches.len() + h.dna_bulges + h.rna_bulges)
    }).collect();
    assert_eq!(have, want);
    // the two planted bulge sites carry the right alignment rows
    let r = got.iter().find(|h| h.rna_bulges == 1 && h.mismatches.is_empty()).unwrap();
    assert_eq!(r.site_row.replace('-', ""), del);
    assert_eq!(r.guide_row.replace('-', ""), guide);
}
