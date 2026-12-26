//! Prime-editing guide design: pegRNA for PE2, with the nicking guide for PE3 and PE3b.
//!
//! Rules used, from Anzalone et al. 2019 (Nature 576:149, "Search-and-replace genome editing without double-strand breaks or donor DNA"):
//!   - the pegRNA is spacer + scaffold + reverse-transcriptase template (RTT) + primer binding site (PBS), 5' to 3';
//!   - SpCas9 H840A nicks the PAM-containing strand 3 bp 5' of the PAM; the 3' end of the nicked strand pairs with the PBS and is
//!     extended by the RTT, so the PBS is the reverse complement of the bases just 5' of the nick and the RTT encodes the edited
//!     sequence from the nick onward;
//!   - PBS lengths of about 8-15 nt were used (13 nt as the starting point) and RTTs of about 10-16 nt in the first optimisation
//!     (longer for larger edits); the edit sits downstream of the nick (positions +1 to about +30 were edited);
//!   - the first base of the RTT should not be C (it would pair with G81 of the scaffold; Anzalone 2019, Fig. 2 and Methods);
//!   - PE3: an extra sgRNA nicks the other strand, 40-90 nt from the pegRNA nick; PE3b: that sgRNA's spacer matches only the edited
//!     sequence, so it nicks after the edit and not before (Anzalone 2019). PE3b guides are kept at least 10 nt from the pegRNA nick
//!     (our choice, to keep opposite nicks from sitting so close that they make a double-strand break).
//! Defaults not in that paper are ours and are marked in the field docs. The rank is a HEURISTIC, not an efficiency prediction
//! (use PRIDICT / DeepPrime for that). The PBS "Tm" is the DNA/DNA nearest-neighbour value (SantaLucia 1998) used as a proxy for
//! the RNA/DNA hybrid. The scaffold is the standard SpCas9 sgRNA scaffold (Jinek 2012; Ran 2013); epegRNA 3' motifs (Nelson 2022) are not embedded because their sequences could not be sourced here; pass yours in `motif`.
use super::common::*;
use crate::thermo;
use serde::{Deserialize, Serialize};

/// The standard SpCas9 sgRNA scaffold (DNA letters), 76 nt (Jinek 2012 fusion; Ran 2013). Checked 2026-12-24: this exact 76-base string occurs, with no differences, in six public NCBI records (PQ243184.1 and PQ243183.1, CRISPR Cas9 cassette constructs; MP527395.1, MP585007.1, MP585008.1 and MP585010.1, plasmid sequences from patent filings). Still: the scaffold in YOUR vector may be an improved variant (extended stem, A-U flip), so compare it with your vector before ordering.
pub const SCAFFOLD: &str = "GTTTTAGAGCTAGAAATAGCAAGTTAAAATAAGGCTAGTCCGTTATCAACTTGAAAAAGTGGCACCGAGTCGGTGC";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrimeRequest {
    /// Target sequence, top strand, A/C/G/T.
    pub target: String,
    /// 0-based start of the edit on the target.
    pub edit_start: usize,
    /// Number of reference bases replaced or deleted (0 for a pure insertion).
    pub ref_len: usize,
    /// Bases that replace them ("" for a deletion).
    pub new_seq: String,
    /// PAM of the nickase in IUPAC letters (default NGG, SpCas9-H840A; NG or NRN for the relaxed variants).
    pub pam: String,
    /// Largest distance from the nick to the first edited base (default 30; Anzalone 2019 edited up to about +30).
    pub max_nick_to_edit: usize,
    /// PBS length; None picks the length from `pbs_min..=pbs_max` nearest 13 nt with GC 30-70%.
    pub pbs_len: Option<usize>,
    pub pbs_min: usize,
    pub pbs_max: usize,
    /// Bases of unedited homology kept after the edit in the RTT (default 10, ours).
    pub rtt_homology: usize,
    pub ng_min: usize,
    pub ng_max: usize,
    /// Optional 3' epegRNA motif (RNA/DNA letters), appended after the PBS (with `motif_linker` between).
    pub motif: Option<String>,
    pub motif_linker: String,
    /// Cloning vector id from `crispr::vectors()` for the spacer oligos (default px330: BbsI, CACC/AAAC).
    pub vector: String,
    /// Overhangs for the scaffold+extension duplex (top, bottom); empty if you clone it as one fragment.
    pub ext_overhang_top: String,
    pub ext_overhang_bottom: String,
    pub max_designs: usize,
}
impl Default for PrimeRequest {
    fn default() -> Self { PrimeRequest { target: String::new(), edit_start: 0, ref_len: 1, new_seq: String::new(), pam: "NGG".into(), max_nick_to_edit: 30, pbs_len: None, pbs_min: 8, pbs_max: 15, rtt_homology: 10, ng_min: 40, ng_max: 90, motif: None, motif_linker: String::new(), vector: "px330".into(), ext_overhang_top: String::new(), ext_overhang_bottom: String::new(), max_designs: 10 } }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NickingGuide {
    /// "PE3" (40-90 nt away) or "PE3b" (matches only the edited sequence).
    pub kind: String,
    pub spacer: String,
    pub pam: String,
    pub strand: i8,
    /// Distance between the two nicks in bases.
    pub distance: usize,
    pub oligo_top: String,
    pub oligo_bottom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pegrna {
    pub strand: i8,
    pub spacer: String,
    pub pam: String,
    /// 1-based target base after which the nick falls (top strand).
    pub nick_after: usize,
    pub nick_to_edit: usize,
    pub pbs: String,
    pub pbs_len: usize,
    pub pbs_gc: f64,
    /// DNA/DNA nearest-neighbour Tm of the PBS (proxy for the RNA/DNA hybrid), degrees C.
    pub pbs_tm: f64,
    pub rtt: String,
    pub rtt_len: usize,
    /// RTT + PBS, RNA, 5' to 3'.
    pub extension: String,
    /// spacer + scaffold + extension (+ linker + motif), RNA.
    pub pegrna_rna: String,
    /// The same as DNA, ready for a synthesis order or a U6 insert (add the terminator yourself).
    pub pegrna_dna: String,
    /// Spacer oligos for the vector (top, bottom) and the scaffold+extension duplex.
    pub spacer_oligo_top: String,
    pub spacer_oligo_bottom: String,
    pub extension_oligo_top: String,
    pub extension_oligo_bottom: String,
    /// True when the edit removes the PAM or the protospacer, so the edited allele is not nicked again.
    pub edit_blocks_renicking: bool,
    pub ngrnas: Vec<NickingGuide>,
    /// HEURISTIC rank, higher is better; not an efficiency prediction.
    pub score: f64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrimeResult { pub edited_window: String, pub designs: Vec<Pegrna>, pub notes: Vec<String> }

struct Site { p: usize } // protospacer start in the oriented frame

fn find_sites(seq: &str, pam: &str) -> Vec<Site> {
    let (n, pl) = (seq.len(), pam.len());
    if n < 20 + pl { return vec![] }
    (0..=n - 20 - pl).filter(|&p| iupac_match(pam, &seq[p + 20..p + 20 + pl])).map(|p| Site { p }).collect()
}

/// Opposite-strand protospacers of `seq`: (spacer, pam, nick coordinate on the top strand) where the nick lies between nick-1 and nick.
fn opposite_sites(seq: &str, pam: &str) -> Vec<(String, String, usize)> {
    let (n, pl) = (seq.len(), pam.len());
    let rcp = rc_iupac(pam);
    if n < 20 + pl { return vec![] }
    (0..=n - 20 - pl).filter(|&q| iupac_match(&rcp, &seq[q..q + pl])).map(|q| {
        let sp = rc(&seq[q + pl..q + pl + 20]);
        let pm = rc(&seq[q..q + pl]);
        (sp, pm, q + pl + 3)
    }).collect()
}

pub fn design(req: &PrimeRequest) -> Result<PrimeResult, String> {
    let seq = clean_dna(&req.target);
    let n = seq.len();
    let new = clean_dna(&req.new_seq);
    let pam = req.pam.trim().to_uppercase();
    if pam.is_empty() || pam.len() > 6 { return Err("The PAM is one to six IUPAC letters, such as NGG.".into()) }
    if n < 60 { return Err("The target must be at least 60 bases.".into()) }
    if req.edit_start + req.ref_len > n { return Err("The edit runs past the end of the target.".into()) }
    if req.ref_len == 0 && new.is_empty() { return Err("Nothing to edit: give bases to replace, insert, or delete.".into()) }
    if req.ref_len > 0 && new.as_bytes() == &seq.as_bytes()[req.edit_start..req.edit_start + req.ref_len] { return Err("The new bases are the same as the old ones.".into()) }
    if req.pbs_min < 4 || req.pbs_max < req.pbs_min || req.pbs_max > 30 { return Err("PBS length limits must be 4 to 30 with min <= max.".into()) }
    let edited = format!("{}{}{}", &seq[..req.edit_start], new, &seq[req.edit_start + req.ref_len..]);
    let vector = super::vector(&req.vector).ok_or_else(|| format!("Unknown vector \"{}\".", req.vector))?;
    let cond = thermo::load_conditions(None);
    let mut designs: Vec<Pegrna> = vec![];
    let hom = req.rtt_homology.max(1);

    for strand in [1i8, -1] {
        let (so, eo, s_o, e_end) = if strand == 1 { (seq.clone(), edited.clone(), req.edit_start, req.edit_start + req.ref_len) } else { (rc(&seq), rc(&edited), n - (req.edit_start + req.ref_len), n - req.edit_start) };
        // edited-frame end of the new bases
        let new_end = s_o + new.len();
        let _ = e_end;
        for site in find_sites(&so, &pam) {
            let nick = site.p + 17; // first base 3' of the nick, on the PAM strand
            if s_o < nick || s_o - nick > req.max_nick_to_edit { continue }
            let pam_seq = so[site.p + 20..site.p + 20 + pam.len()].to_string();
            let spacer = so[site.p..site.p + 20].to_string();
            let rt_end = new_end + hom;
            if rt_end > eo.len() { continue }
            // PBS
            let mut options: Vec<usize> = match req.pbs_len { Some(l) => vec![l], None => (req.pbs_min..=req.pbs_max).collect() };
            options.retain(|&l| l <= nick && l >= 4);
            if options.is_empty() { continue }
            let pbs_of = |l: usize| so[nick - l..nick].to_string();
            let best = *options.iter().min_by(|&&a, &&b| {
                let pen = |l: usize| { let g = gc_fraction(&pbs_of(l)); (l as f64 - 13.0).abs() + if (0.30..=0.70).contains(&g) { 0.0 } else { 3.0 } };
                pen(a).partial_cmp(&pen(b)).unwrap()
            }).unwrap();
            let pbs_dna = pbs_of(best);
            let pbs = to_rna(&rc(&pbs_dna));
            let rtt_dna = &eo[nick..rt_end];
            let rtt = to_rna(&rc(rtt_dna));
            let extension = format!("{rtt}{pbs}");
            let motif = req.motif.as_deref().map(clean_dna).filter(|m| !m.is_empty());
            let tail = match &motif { Some(m) => format!("{}{}", to_rna(&clean_dna(&req.motif_linker)), to_rna(m)), None => String::new() };
            let pegrna_rna = format!("{}{}{}{}", to_rna(&spacer), to_rna(SCAFFOLD), extension, tail);
            let pegrna_dna = pegrna_rna.replace('U', "T");
            let ol = super::oligos(&spacer, vector, false, None, None);
            let ext_dna = format!("{SCAFFOLD}{}{}", extension.replace('U', "T"), tail.replace('U', "T"));
            let (xt, xb) = (clean_dna(&req.ext_overhang_top), clean_dna(&req.ext_overhang_bottom));
            let ext_top = format!("{xt}{ext_dna}");
            let ext_bot = format!("{xb}{}", rc(&ext_dna));
            // re-nicking: does the whole protospacer+PAM survive in the edited sequence?
            let key = &so[site.p..site.p + 20 + pam.len()];
            let blocks = !eo.contains(key);
            let nick_to_edit = s_o - nick;
            let nick_after = if strand == 1 { nick } else { n - nick };
            let mut warnings = vec![];
            if rtt.starts_with('C') { warnings.push("The RTT starts with C, which can pair with G81 of the scaffold and lower activity (Anzalone 2019); try another PBS/RTT length or another guide.".into()) }
            let pg = gc_fraction(&pbs_dna);
            if !(0.30..=0.70).contains(&pg) { warnings.push(format!("PBS GC is {:.0}%.", pg * 100.0)) }
            if rtt_dna.len() > 40 { warnings.push("The RTT is longer than 40 nt; long templates tend to work less well.".into()) }
            if spacer.contains("TTTT") { warnings.push("TTTT in the spacer ends Pol III transcription of the pegRNA.".into()) }
            if extension.contains("UUUU") { warnings.push("UUUU in the extension ends Pol III transcription of the pegRNA.".into()) }
            if !blocks { warnings.push("The edited allele keeps the PAM and protospacer, so it can be nicked again; PE3b or a PAM-blocking silent change helps.".into()) }
            // score (heuristic)
            let mut score = 50.0 - nick_to_edit as f64 * 0.8 - (best as f64 - 13.0).abs() * 1.5 - (rtt_dna.len() as f64 - 20.0).max(0.0) * 0.5;
            if blocks { score += 8.0 }
            if !rtt.starts_with('C') { score += 6.0 }
            if (0.30..=0.70).contains(&pg) { score += 4.0 }
            if spacer.contains("TTTT") { score -= 20.0 }
            // nicking guides
            let mut ng: Vec<NickingGuide> = vec![];
            let nick_o = nick; // peg nick, same coordinate in original and edited oriented frames (it is upstream of the edit)
            let mk = |kind: &str, sp: &str, pm: &str, dist: usize| { let o = super::oligos(sp, vector, false, None, None); NickingGuide { kind: kind.into(), spacer: sp.into(), pam: pm.into(), strand: -strand, distance: dist, oligo_top: o.top, oligo_bottom: o.bottom } };
            let orig_opp = opposite_sites(&so, &pam);
            for (sp, pm, nk) in &orig_opp {
                if *nk >= nick_o + req.ng_min && *nk <= nick_o + req.ng_max { ng.push(mk("PE3", sp, pm, nk - nick_o)) }
            }
            for (sp, pm, nk) in opposite_sites(&eo, &pam) {
                // present only after the edit: matches the edited sequence, not the original
                let key2 = format!("{sp}{pm}");
                let in_orig = orig_opp.iter().any(|(s2, p2, _)| format!("{s2}{p2}") == key2);
                if !in_orig && nk >= nick_o + 10 && nk <= nick_o + req.ng_max { ng.push(mk("PE3b", &sp, &pm, nk - nick_o)) }
            }
            ng.sort_by(|a, b| (a.kind != "PE3b").cmp(&(b.kind != "PE3b")).then((a.distance as i64 - 65).abs().cmp(&(b.distance as i64 - 65).abs())));
            ng.truncate(4);
            if ng.iter().any(|g| g.kind == "PE3b") { score += 4.0 }
            designs.push(Pegrna {
                strand, spacer, pam: pam_seq, nick_after, nick_to_edit, pbs_len: best, pbs_gc: round(pg, 3), pbs_tm: round(thermo::tm_c(&pbs_dna, &cond, &Default::default()).tm, 1), pbs, rtt_len: rtt_dna.len(), rtt, extension, pegrna_rna, pegrna_dna,
                spacer_oligo_top: ol.top, spacer_oligo_bottom: ol.bottom, extension_oligo_top: ext_top, extension_oligo_bottom: ext_bot, edit_blocks_renicking: blocks, ngrnas: ng, score: round(score, 1), warnings,
            });
        }
    }
    designs.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap().then(a.nick_to_edit.cmp(&b.nick_to_edit)));
    designs.truncate(req.max_designs.max(1));
    let w0 = req.edit_start.saturating_sub(15);
    let window = format!("{}[{}->{}]{}", &seq[w0..req.edit_start], &seq[req.edit_start..req.edit_start + req.ref_len], new, &seq[req.edit_start + req.ref_len..(req.edit_start + req.ref_len + 15).min(n)]);
    let mut notes = vec![
        "Ranks are heuristics (nick-to-edit distance, PBS and RTT length, first RTT base, re-nicking); they are not predicted efficiencies.".to_string(),
        "PBS Tm is a DNA/DNA nearest-neighbour proxy for the RNA/DNA hybrid.".to_string(),
    ];
    if designs.is_empty() { notes.push(format!("No {pam} site puts a nick within {} bases upstream of the edit on either strand. Try a relaxed PAM (NG, NRN) or a larger distance.", req.max_nick_to_edit)) }
    if req.motif.is_none() { notes.push("No epegRNA 3' motif was given; pass `motif` to add one.".into()) }
    Ok(PrimeResult { edited_window: window, designs, notes })
}

#[cfg(test)]
mod tests {
    use super::*;
    // synthetic 140-base target, made up for the test; the NGG at 61..64 is "AGG"
    fn target() -> String { "ATGCCGTAAGCTTGGACCTAGCATTCGAGGCTAACGTTCCAGTCAATGCCGATTGACCGTAGCTAGGCTTACGGTAACCGATTAGCCGATGGCATCCGATTGACGCTAGCAACGTTCCGATGGACTTCAGGCAATGCCTAGCAGTCCATTAGGC".into() }
    #[test]
    fn substitution_pegrna_is_consistent() {
        let t = target();
        let nb = if &t[60..61] == "A" { "C" } else { "A" };
        let r = design(&PrimeRequest { target: t.clone(), edit_start: 60, ref_len: 1, new_seq: nb.into(), ..Default::default() }).unwrap();
        assert!(!r.designs.is_empty());
        let n = t.len();
        let edited = format!("{}{}{}", &t[..60], nb, &t[61..]);
        for d in &r.designs {
            // PBS pairs with the 3' end of the nicked strand: rc(PBS) occurs right before the nick in the oriented sequence
            let (so, eo) = if d.strand == 1 { (t.clone(), edited.clone()) } else { (rc(&t), rc(&edited)) };
            let nick = if d.strand == 1 { d.nick_after } else { n - d.nick_after };
            assert_eq!(rc(&d.pbs.replace('U', "T")), &so[nick - d.pbs_len..nick]);
            // reading the RTT back gives the edited sequence after the nick
            assert!(eo[nick..].starts_with(&rc(&d.rtt.replace('U', "T"))));
            assert_eq!(d.pegrna_rna.len(), 20 + SCAFFOLD.len() + d.rtt_len + d.pbs_len);
            assert!(d.pegrna_rna.starts_with(&d.spacer.replace('T', "U")));
        }
    }
    #[test]
    fn deletion_and_insertion_work() {
        let t = target();
        let d = design(&PrimeRequest { target: t.clone(), edit_start: 60, ref_len: 3, new_seq: String::new(), ..Default::default() }).unwrap();
        let i = design(&PrimeRequest { target: t, edit_start: 60, ref_len: 0, new_seq: "GGG".into(), ..Default::default() }).unwrap();
        assert!(!d.designs.is_empty() && !i.designs.is_empty());
    }
    #[test]
    fn ng_distances_are_in_range() {
        let r = design(&PrimeRequest { target: target(), edit_start: 60, ref_len: 1, new_seq: if &target()[60..61] == "A" { "C".into() } else { "A".into() }, pam: "NRN".into(), ..Default::default() }).unwrap();
        for d in &r.designs { for g in &d.ngrnas { assert!(g.distance <= 90); if g.kind == "PE3" { assert!(g.distance >= 40) } } }
    }
    #[test]
    fn bad_edits_rejected() {
        assert!(design(&PrimeRequest { target: target(), edit_start: 10, ref_len: 1, new_seq: target()[10..11].into(), ..Default::default() }).is_err());
        assert!(design(&PrimeRequest { target: "ACGT".into(), ..Default::default() }).is_err());
    }
}
