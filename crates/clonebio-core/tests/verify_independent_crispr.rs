//! CRISPR readouts against data made by an INDEPENDENT generator (scripts/verify/ice_check.py and amplicon_check.py:
//! Biopython FASTQ writer, a separate Sanger peak simulator with its own ABIF writer), with known allele mixtures.
//! The simulated truth is the allele mixture the generator was given, not this crate's model.
use clonebio_core::crispr::{amplicon, ice};
use std::path::PathBuf;

fn fx(n: &str) -> String { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/independent").join(n).to_string_lossy().into_owned() }

/// 1000 reads of a 273 bp amplicon: truth 34.1% unedited (length-distinguishable alleles: -1 12.6, +1 18.2, -2 8.5, -7 7.2, -3 5.5, +2 5.1, -12 4.4, -20 4.4), 0.3% base errors.
#[test]
fn amplicon_recovers_independent_allele_mixture() {
    let reference = std::fs::read_to_string(fx("amplicon_ref.txt")).unwrap().trim().to_string();
    let req = amplicon::AmpliconRequest { reference, guide: Some("GACCTGGAAGTCCAGAATGC".into()), fastq1: fx("amplicon_se_1000.fastq.gz"), ..Default::default() };
    let r = amplicon::analyze_files(&req).unwrap();
    assert_eq!(r.quantified, 1000);
    assert_eq!(r.cut_site, 137);
    // unedited reads plus the few with a sequencing error beside the cut (substitution only) = 341 of 1000
    assert!((r.unmodified_pct + r.substitution_only_pct - 34.1).abs() < 0.5, "unmodified {} + substitution {}", r.unmodified_pct, r.substitution_only_pct);
    assert!((r.indel_pct - 65.9).abs() < 0.5, "indel {}", r.indel_pct);
    let n = |s: i32| r.indel_sizes.iter().find(|x| x.0 == s).map(|x| x.1).unwrap_or(0);
    for (s, want) in [(1, 182), (-1, 126), (-2, 85), (-7, 72), (-3, 55), (2, 51), (-12, 44), (-20, 44)] { assert_eq!(n(s), want, "size {s}") }
}

/// ICE: traces simulated from allele mixtures with 30% (forward read) and 60% (reverse-strand read) editing.
#[test]
fn ice_recovers_independent_trace_mixtures() {
    for (tag, guide, truth) in [("e30_fwd_n35", "GGTTGTGGAGTACAGTGAAT", 30.0), ("e60_rev_n35", "CCAACTACCAGATATCTCTC", 60.0)] {
        let r = ice::analyze_files(&ice::IceFilesRequest { control_path: fx(&format!("{tag}_control.ab1")), edited_path: fx(&format!("{tag}_edited.ab1")), options: ice::IceOptions { guide: guide.into(), ..Default::default() } }).unwrap();
        assert!((r.indel_percent - truth).abs() < 2.0, "{tag}: indel {}", r.indel_percent);
        assert!(r.r_squared > 0.98, "{tag}: R2 {}", r.r_squared);
        let sz = |s: i32| r.contributions.iter().find(|c| c.size == s).map(|c| c.percent).unwrap_or(0.0);
        // the generator's mix: -1 22%, +1 28%, -2 10%, -4 12%, -7 8%, -12 5%, +2 10%, -3 5% of the edited fraction
        assert!((sz(1) - 0.28 * truth).abs() < 2.5 && (sz(-1) - 0.22 * truth).abs() < 2.5, "{tag}: {:?}", r.contributions);
    }
}
