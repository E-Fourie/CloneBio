//! Cas13 (RNA-targeting) guide design for LwaCas13a and RfxCas13d (CasRx).
//!
//! What is published and used here:
//!   - LwaCas13a: 28-nt spacer, direct repeat on the 5' side of the spacer (Abudayyeh et al. 2017, Nature 550:280; Gootenberg et al. 2017,
//!     Science 356:438). The 3' protospacer-flanking site (PFS) preference "not G" (written H) was reported for LshCas13a in E. coli
//!     (Abudayyeh et al. 2016, Science 353:aaf5573); in mammalian cells LwaCas13a was found largely PFS-independent (Abudayyeh 2017),
//!     so here the PFS is a soft preference (a note and a score term) unless you ask for it as a filter.
//!   - RfxCas13d (CasRx): spacers of 22-30 nt (30 nt is the length used in the paper), direct repeat 5' of the spacer, no PFS requirement
//!     (Konermann et al. 2018, Cell 173:665).
//!   - Wessels et al. 2020 (Nat Biotechnol 38:722) report that guide activity depends on guide sequence features and on how accessible
//!     the target site is; their trained model is NOT reproduced here.
//! Everything that predicts activity below is a HEURISTIC and says so: GC window, poly-U/G-run filters, and an accessibility proxy
//! from a greedy stem finder (not a thermodynamic fold). Direct-repeat sequences are not embedded (they could not be sourced
//! here); give yours in `direct_repeat` to get the full crRNA.
//! The target is the sense (mRNA) sequence; the guide spacer is its reverse complement. A DNA sequence is read as the cDNA.
use super::common::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Cas13Request {
    /// The sense RNA (or its cDNA), A/C/G/T/U.
    pub target: String,
    /// "lwacas13a" or "rfxcas13d".
    pub enzyme: String,
    /// Spacer length; default 28 (Lwa) or 30 (Rfx). Rfx accepts 22-30, Lwa 20-30.
    pub spacer_len: Option<usize>,
    /// Keep only guides whose 3' PFS is H (A, C or U). Soft preference when false.
    pub require_pfs: bool,
    pub min_gc: f64,
    pub max_gc: f64,
    pub forbid_poly_u: bool,
    /// Other transcripts to check for near-matches `(name, sequence)`; the target itself may be among them.
    pub other_transcripts: Vec<(String, String)>,
    pub max_mismatches: usize,
    pub direct_repeat: Option<String>,
    /// Overhangs to put on the 5' ends of the two DNA oligos (top, bottom) for cloning; empty for none.
    pub overhang_top: String,
    pub overhang_bottom: String,
    /// How many guides to return.
    pub top: usize,
}
impl Default for Cas13Request {
    fn default() -> Self { Cas13Request { target: String::new(), enzyme: "rfxcas13d".into(), spacer_len: None, require_pfs: false, min_gc: 0.30, max_gc: 0.70, forbid_poly_u: true, other_transcripts: vec![], max_mismatches: 3, direct_repeat: None, overhang_top: String::new(), overhang_bottom: String::new(), top: 50 } }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cas13Guide {
    /// 1-based start and end of the target site on the target.
    pub start: usize,
    pub end: usize,
    /// The sense site, RNA letters.
    pub target_site: String,
    /// The guide spacer 5' to 3', RNA letters (reverse complement of the site).
    pub spacer: String,
    pub spacer_dna: String,
    pub gc: f64,
    /// The base 5' and 3' of the site on the target ("" at an end).
    pub pfs5: String,
    pub pfs3: String,
    pub pfs_note: String,
    /// HEURISTIC: fraction of the site's bases not in a stem found by the greedy stem finder (0 to 1; higher = more open).
    pub accessibility: f64,
    /// HEURISTIC rank score 0-100. Not a predicted knockdown.
    pub score: f64,
    pub issues: Vec<String>,
    /// Sites in the other transcripts within `max_mismatches` (not counting an identical hit on a transcript named like the target).
    pub off_target_count: usize,
    pub off_targets: Vec<String>,
    pub full_crrna: Option<String>,
    pub oligo_top: String,
    pub oligo_bottom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cas13Result { pub enzyme: String, pub spacer_len: usize, pub target_len: usize, pub candidates: usize, pub passing: usize, pub guides: Vec<Cas13Guide>, pub notes: Vec<String> }

fn pairable(a: u8, b: u8) -> u8 { match (a, b) { (b'G', b'C') | (b'C', b'G') => 3, (b'A', b'T') | (b'T', b'A') => 2, (b'G', b'T') | (b'T', b'G') => 1, _ => 0 } }

/// HEURISTIC stem finder: marks bases that sit in a stem of at least four stacked pairs (hairpin loop of three or more) whose
/// weight (G-C 3, A-U 2, G-U 1 per pair) is at least `min_weight`, taking the heaviest stems first without sharing a base.
/// This is a crude stand-in for a folding calculation; it only ranks sites, and says nothing about the real structure in a cell.
pub fn paired_bases(seq: &[u8], min_weight: u32) -> Vec<bool> {
    let n = seq.len();
    let mut stems: Vec<(u32, usize, usize, usize)> = vec![]; // weight, i, j, length
    for s in 0..(2 * n).saturating_sub(1) {
        // anti-diagonal i + j = s
        let (mut i, mut j) = if s < n { (0usize, s) } else { (s - n + 1, n - 1) };
        let mut run: Vec<(usize, usize, u8)> = vec![];
        loop {
            if i >= j { break }
            let w = pairable(seq[i], seq[j]);
            if w > 0 && j - i > 3 { run.push((i, j, w)) } else { flush(&mut run, &mut stems) }
            if j == 0 { break }
            i += 1; j -= 1;
        }
        flush(&mut run, &mut stems);
    }
    fn flush(run: &mut Vec<(usize, usize, u8)>, out: &mut Vec<(u32, usize, usize, usize)>) {
        if run.len() >= 4 { out.push((run.iter().map(|r| r.2 as u32).sum(), run[0].0, run[0].1, run.len())) }
        run.clear();
    }
    stems.retain(|s| s.0 >= min_weight);
    stems.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut used = vec![false; n];
    for (_, i, j, l) in stems {
        let idx: Vec<usize> = (0..l).flat_map(|k| [i + k, j - k]).collect();
        if idx.iter().any(|&x| used[x]) { continue }
        for x in idx { used[x] = true }
    }
    used
}

/// Fraction of `site` (a range of `seq`) that is unpaired by the heuristic, folding the site with `context` bases either side.
pub fn accessibility(seq: &str, from: usize, to: usize, context: usize) -> f64 {
    let b = seq.as_bytes();
    let lo = from.saturating_sub(context);
    let hi = (to + context).min(b.len());
    let used = paired_bases(&b[lo..hi], 10);
    let site = &used[from - lo..to - lo];
    if site.is_empty() { return 1.0 }
    site.iter().filter(|u| !**u).count() as f64 / site.len() as f64
}

pub fn design(req: &Cas13Request) -> Result<Cas13Result, String> {
    let target = clean_dna(&req.target);
    let (default_len, lo, hi, name) = match req.enzyme.to_lowercase().as_str() {
        "lwacas13a" | "lwa" => (28usize, 20usize, 30usize, "LwaCas13a"),
        "rfxcas13d" | "casrx" | "rfx" => (30, 22, 30, "RfxCas13d (CasRx)"),
        o => return Err(format!("Unknown enzyme \"{o}\". Use lwacas13a or rfxcas13d.")),
    };
    let l = req.spacer_len.unwrap_or(default_len);
    if !(lo..=hi).contains(&l) { return Err(format!("{name} spacers are {lo} to {hi} nt long.")) }
    if target.len() < l { return Err(format!("The target is {} nt, shorter than the {l}-nt spacer.", target.len())) }
    let lwa = name.starts_with("Lwa");
    let others: Vec<(String, String)> = req.other_transcripts.iter().map(|(n, s)| (n.clone(), clean_dna(s))).collect();
    let tb = target.as_bytes();
    let mut guides = vec![];
    let candidates = target.len() - l + 1;
    for st in 0..candidates {
        let site = &target[st..st + l];
        let spacer_dna = rc(site);
        let gc = gc_fraction(&spacer_dna);
        let pfs5 = if st > 0 { (tb[st - 1] as char).to_string() } else { String::new() };
        let pfs3 = if st + l < target.len() { (tb[st + l] as char).to_string() } else { String::new() };
        let mut issues = vec![];
        if gc < req.min_gc || gc > req.max_gc { issues.push(format!("GC {:.0}% outside {:.0}-{:.0}%", gc * 100.0, req.min_gc * 100.0, req.max_gc * 100.0)) }
        if req.forbid_poly_u && spacer_dna.contains("TTTT") { issues.push("UUUU in the spacer (Pol III terminator)".into()) }
        if spacer_dna.contains("GGGG") { issues.push("GGGG run (may form a G-quadruplex)".into()) }
        let pfs_ok = !lwa || pfs3.is_empty() || pfs3 != "G";
        let pfs_note = if lwa { if pfs3.is_empty() { "3' PFS unknown (end of target)".to_string() } else if pfs3 == "G" { "3' PFS is G: disfavoured for LshCas13a in bacteria; LwaCas13a is largely PFS-independent in mammalian cells".to_string() } else { "3' PFS is H (the reported preference)".to_string() } } else { "no PFS requirement reported for RfxCas13d".to_string() };
        if req.require_pfs && lwa && !pfs_ok { issues.push("3' PFS is G".into()) }
        let acc = accessibility(&target, st, st + l, 50);
        // heuristic rank: accessibility 50, GC closeness to 50% 30, no issues 15, PFS 5
        let score = 50.0 * acc + 30.0 * (1.0 - ((gc - 0.5).abs() / 0.5).min(1.0)) + if issues.is_empty() { 15.0 } else { 0.0 } + if pfs_ok { 5.0 } else { 0.0 };
        // off-targets
        let mut ots = vec![];
        let mut count = 0;
        for (nm, s) in &others {
            let sb = s.as_bytes();
            if sb.len() < l { continue }
            for p in 0..=sb.len() - l {
                let mm = sb[p..p + l].iter().zip(site.as_bytes()).filter(|(a, b)| a != b).count();
                if mm <= req.max_mismatches { if mm == 0 && s == &target { continue } count += 1; if ots.len() < 5 { ots.push(format!("{nm}:{}-{} ({mm} mismatches)", p + 1, p + l)) } }
            }
        }
        let dr = req.direct_repeat.as_deref().map(|d| to_rna(&clean_dna(d))).filter(|d| !d.is_empty());
        let full = dr.map(|d| format!("{d}{}", to_rna(&spacer_dna)));
        guides.push(Cas13Guide {
            start: st + 1, end: st + l, target_site: to_rna(site), spacer: to_rna(&spacer_dna), spacer_dna: spacer_dna.clone(), gc: round(gc, 3), pfs5, pfs3, pfs_note, accessibility: round(acc, 3), score: round(score, 1), issues,
            off_target_count: count, off_targets: ots, full_crrna: full,
            oligo_top: format!("{}{}", clean_dna(&req.overhang_top), spacer_dna), oligo_bottom: format!("{}{}", clean_dna(&req.overhang_bottom), rc(&spacer_dna)),
        });
    }
    let passing = guides.iter().filter(|g| g.issues.is_empty()).count();
    guides.sort_by(|a, b| a.issues.is_empty().cmp(&b.issues.is_empty()).reverse().then(b.score.partial_cmp(&a.score).unwrap()).then(a.off_target_count.cmp(&b.off_target_count)).then(a.start.cmp(&b.start)));
    guides.truncate(req.top.max(1));
    let mut notes = vec![
        "Scores and accessibility are heuristics for ranking, not predicted knockdown; the Wessels 2020 model is not reproduced.".to_string(),
        "Accessibility comes from a greedy stem finder over the site plus 50 nt either side, not from a folding calculation. Test several guides.".to_string(),
    ];
    if req.direct_repeat.is_none() { notes.push("No direct repeat was given, so no full crRNA is shown; the spacer goes 3' of your enzyme's direct repeat.".into()) }
    Ok(Cas13Result { enzyme: name.into(), spacer_len: l, target_len: target.len(), candidates, passing, guides, notes })
}

#[cfg(test)]
mod tests {
    use super::*;
    // synthetic target, made up for the test
    const T: &str = "GGCATCGATTGCAAGCTTGCCATGGAACTGACCTAGGATCCGATAGCTAGGCTAACGTTAGCGATCGGATCCAAGTCCATGAGCTTGGCAACTGTCAAGGACCTTGAGCTAACGGATC";
    #[test]
    fn designs_reverse_complements() {
        let r = design(&Cas13Request { target: T.into(), enzyme: "rfxcas13d".into(), ..Default::default() }).unwrap();
        assert_eq!(r.spacer_len, 30);
        assert!(!r.guides.is_empty());
        for g in &r.guides {
            assert_eq!(g.spacer.len(), 30);
            assert_eq!(rc(&clean_dna(&g.spacer)), clean_dna(&g.target_site));
            assert_eq!(&clean_dna(T)[g.start - 1..g.end], clean_dna(&g.target_site));
        }
    }
    #[test]
    fn lwa_is_28_and_pfs_filter_works() {
        let r = design(&Cas13Request { target: T.into(), enzyme: "lwacas13a".into(), require_pfs: true, ..Default::default() }).unwrap();
        assert_eq!(r.spacer_len, 28);
        assert!(r.guides.iter().filter(|g| g.issues.is_empty()).all(|g| g.pfs3 != "G"));
    }
    #[test]
    fn hairpin_is_less_accessible_than_unstructured() {
        let stem = "GCGCGCAT"; // + loop + reverse complement
        let hp = format!("{stem}AAAA{}", rc(stem));
        let open = "AAAAACAAAAACAAAAACAA";
        let a = paired_bases(hp.as_bytes(), 10);
        assert!(a.iter().filter(|x| **x).count() >= 12);
        assert!(paired_bases(open.as_bytes(), 10).iter().filter(|x| **x).count() < 6);
    }
    #[test]
    fn off_targets_found() {
        let other = format!("TTTT{}TTTT", &clean_dna(T)[10..40]);
        let r = design(&Cas13Request { target: T.into(), enzyme: "rfxcas13d".into(), other_transcripts: vec![("x".into(), other)], max_mismatches: 0, top: 1000, ..Default::default() }).unwrap();
        assert!(r.guides.iter().any(|g| g.off_target_count > 0));
    }
    #[test]
    fn bad_input() {
        assert!(design(&Cas13Request { target: "ACGT".into(), ..Default::default() }).is_err());
        assert!(design(&Cas13Request { target: T.into(), enzyme: "x".into(), ..Default::default() }).is_err());
    }
}
