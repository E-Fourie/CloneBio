//! Sanger edit inference in the style of ICE (Synthego; Conant et al. 2022, CRISPR J 5:123, "Inference of CRISPR Edits from Sanger
//! Trace Data") and TIDE (Brinkman et al. 2014, Nucleic Acids Res 42:e168): the trace of an edited pool is a mixture of the traces of
//! its alleles, so it is decomposed against the control trace shifted by each candidate indel, by non-negative least squares
//! (Lawson & Hanson 1974, Solving Least Squares Problems). Method as published, code written here.
//!
//! The model, for each position `p` from the cut site onward, in the per-base signal (the four dye intensities at each called base,
//! scaled to sum to 1):
//!   - wild type: the control's signal at `p`;
//!   - a deletion of `d` bases across the cut: the control's signal at `p + d`;
//!   - an insertion of `n` bases at the cut: the inserted positions are unknown (flat signal, or one base for +1), then the control at `p - n`;
//!   - an optional knock-in allele from a sequence you give (one-hot signal at the cut onward).
//! Indel % is everything but wild type (and the knock-in); the knockout score is the share of alleles that are out of frame (net size not
//! a multiple of 3) or 21 or more bases long, as ICE defines it; R squared is of the fit over the window. The inference range
//! (30 bases of deletion, 10 of insertion, an 80-base window) is our choice and is reported. Limits worth knowing: a deletion is assumed to span
//! the cut; peak heights are not modelled; and a noisy control or low signal lowers R squared, which is how you should read it.
use super::common::*;
use crate::abif;
use serde::{Deserialize, Serialize};

/// The signal of a read at its called bases: four intensities scaled to sum to 1.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalTrace { pub bases: String, pub sig: Vec<[f64; 4]> }

impl SignalTrace {
    /// From the four raw channels (A, C, G, T) and the position of each called base.
    pub fn from_channels(bases: &str, peaks: &[usize], ch: [&[f64]; 4]) -> SignalTrace {
        let n = bases.len().min(peaks.len());
        let mut sig = Vec::with_capacity(n);
        for &pk in peaks.iter().take(n) {
            let mut v = [0.0f64; 4];
            for k in 0..4 {
                let c = ch[k];
                if c.is_empty() { continue }
                let (lo, hi) = (pk.saturating_sub(2), (pk + 3).min(c.len()));
                v[k] = if lo < hi { c[lo..hi].iter().cloned().fold(0.0, f64::max).max(0.0) } else { 0.0 };
            }
            let s: f64 = v.iter().sum();
            sig.push(if s > 0.0 { [v[0] / s, v[1] / s, v[2] / s, v[3] / s] } else { [0.25; 4] });
        }
        SignalTrace { bases: bases.to_uppercase().chars().take(n).collect(), sig }
    }
    pub fn from_abif(t: &abif::Trace) -> SignalTrace {
        let get = |k: &str| -> Vec<f64> { t.traces.get(k).map(|s| s.numbers().into_iter().map(|x| x as f64).collect()).unwrap_or_default() };
        let (a, c, g, tt) = (get("A"), get("C"), get("G"), get("T"));
        let peaks: Vec<usize> = t.peaks.iter().map(|&p| p.max(0) as usize).collect();
        SignalTrace::from_channels(&t.bases, &peaks, [&a, &c, &g, &tt])
    }
    pub fn from_ab1_bytes(b: &[u8]) -> Result<SignalTrace, String> { Ok(SignalTrace::from_abif(&abif::parse(b)?)) }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IceOptions {
    /// The guide spacer, 5' to 3', 17-30 bases, as it is on the target (before the PAM).
    pub guide: String,
    /// Optional expected knock-in sequence spanning the cut (top strand of the read, at least 12 bases before the cut).
    pub donor: Option<String>,
    pub max_deletion: usize,
    pub max_insertion: usize,
    /// Bases from the cut site to fit.
    pub window: usize,
    /// Cut distance from the PAM-proximal end of the spacer (3 for SpCas9).
    pub cut_from_pam: usize,
}
impl Default for IceOptions { fn default() -> Self { IceOptions { guide: String::new(), donor: None, max_deletion: 30, max_insertion: 10, window: 80, cut_from_pam: 3 } } }

/// Request for the file-based entry point (what a tool server would take).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IceFilesRequest { pub control_path: String, pub edited_path: String, #[serde(flatten)] pub options: IceOptions }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Contribution { pub label: String, pub size: i32, pub percent: f64, pub out_of_frame: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IceResult {
    pub indel_percent: f64,
    pub knockout_score: f64,
    pub knockin_percent: f64,
    pub wild_type_percent: f64,
    pub r_squared: f64,
    pub guide_strand: i8,
    /// Called-base index (0-based) of the first base after the cut in the control, and in the edited trace.
    pub cut_control: usize,
    pub cut_edited: usize,
    pub window_used: usize,
    pub contributions: Vec<Contribution>,
    pub warnings: Vec<String>,
}

/// Lawson-Hanson non-negative least squares: minimise |A x - b| with x >= 0. `a` is row-major rows x cols.
pub fn nnls(a: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let m = a.len();
    let k = if m > 0 { a[0].len() } else { 0 };
    let mut x = vec![0.0; k];
    let mut passive = vec![false; k];
    let grad = |x: &[f64]| -> Vec<f64> { // A^T (b - A x)
        let r: Vec<f64> = (0..m).map(|i| b[i] - (0..k).map(|j| a[i][j] * x[j]).sum::<f64>()).collect();
        (0..k).map(|j| (0..m).map(|i| a[i][j] * r[i]).sum()).collect()
    };
    for _ in 0..(3 * k + 20) {
        let w = grad(&x);
        let cand = (0..k).filter(|&j| !passive[j] && w[j] > 1e-10).max_by(|&p, &q| w[p].partial_cmp(&w[q]).unwrap());
        let Some(j) = cand else { break };
        passive[j] = true;
        loop {
            let z = ls_on(a, b, &passive);
            if (0..k).filter(|&i| passive[i]).all(|i| z[i] > 1e-12) { x = z; break }
            let alpha = (0..k).filter(|&i| passive[i] && z[i] <= 1e-12).map(|i| x[i] / (x[i] - z[i])).fold(f64::INFINITY, f64::min);
            for i in 0..k { x[i] += alpha * (z[i] - x[i]) }
            for i in 0..k { if passive[i] && x[i] < 1e-12 { passive[i] = false; x[i] = 0.0 } }
            if !passive.iter().any(|p| *p) { break }
        }
    }
    x
}
/// Unconstrained least squares on the columns in `passive` (others zero), by the normal equations with a tiny ridge.
fn ls_on(a: &[Vec<f64>], b: &[f64], passive: &[bool]) -> Vec<f64> {
    let idx: Vec<usize> = (0..passive.len()).filter(|&i| passive[i]).collect();
    let p = idx.len();
    let mut g = vec![vec![0.0; p + 1]; p];
    for (r, &i) in idx.iter().enumerate() {
        for (c, &j) in idx.iter().enumerate() { g[r][c] = a.iter().map(|row| row[i] * row[j]).sum::<f64>() + if r == c { 1e-9 } else { 0.0 } }
        g[r][p] = a.iter().zip(b).map(|(row, bb)| row[i] * bb).sum();
    }
    for c in 0..p {
        let piv = (c..p).max_by(|&x, &y| g[x][c].abs().partial_cmp(&g[y][c].abs()).unwrap()).unwrap();
        g.swap(c, piv);
        let d = g[c][c];
        if d.abs() < 1e-14 { continue }
        for r in 0..p { if r != c { let f = g[r][c] / d; if f != 0.0 { for cc in c..=p { let v = g[c][cc]; g[r][cc] -= f * v } } } }
    }
    let mut z = vec![0.0; passive.len()];
    for (r, &i) in idx.iter().enumerate() { if g[r][r].abs() > 1e-14 { z[i] = g[r][p] / g[r][r] } }
    z
}

fn one_hot(c: u8) -> [f64; 4] { match c { b'A' => [1.0, 0.0, 0.0, 0.0], b'C' => [0.0, 1.0, 0.0, 0.0], b'G' => [0.0, 0.0, 1.0, 0.0], b'T' => [0.0, 0.0, 0.0, 1.0], _ => [0.25; 4] } }

/// Where the guide sits in `read`: (start, strand), allowing up to two mismatches.
fn locate(read: &str, guide: &str) -> Option<(usize, i8, usize)> {
    let rb = read.as_bytes();
    let mut best: Option<(usize, usize, i8)> = None;
    for (strand, g) in [(1i8, guide.to_string()), (-1, rc(guide))] {
        let gb = g.as_bytes();
        if rb.len() < gb.len() { continue }
        for s in 0..=rb.len() - gb.len() {
            let mm = rb[s..s + gb.len()].iter().zip(gb).filter(|(a, b)| a != b).count();
            if mm <= 2 && best.is_none_or(|(_, bm, _)| mm < bm) { best = Some((s, mm, strand)) }
        }
    }
    best.map(|(s, mm, st)| (s, st, mm))
}

pub fn analyze(control: &SignalTrace, edited: &SignalTrace, o: &IceOptions) -> Result<IceResult, String> {
    let guide = clean_dna(&o.guide);
    if !(17..=30).contains(&guide.len()) { return Err("The guide must be 17 to 30 bases of A, C, G, T.".into()) }
    let mut warnings = vec![];
    let (gs, strand, mm) = locate(&control.bases, &guide).ok_or("The guide was not found in the control read (even allowing two mismatches). Check the guide, or whether the read covers the target.")?;
    if mm > 0 { warnings.push(format!("The guide matches the control read with {mm} mismatch(es).")) }
    let l = guide.len();
    let cut = if strand == 1 { gs + l - o.cut_from_pam } else { gs + o.cut_from_pam };
    if cut < 30 { return Err("The cut site is too close to the start of the control read; there is no sequence before it to align on.".into()) }
    // align the edited read to the control on the 40 bases before the cut
    let ref_pre = &control.bases.as_bytes()[cut - 30..cut];
    let eb = edited.bases.as_bytes();
    let mut best: Option<(i64, usize)> = None;
    for d in -80i64..=80 {
        let st = cut as i64 - 30 + d;
        if st < 0 || (st + 30) as usize > eb.len() { continue }
        let m = ref_pre.iter().zip(&eb[st as usize..st as usize + 30]).filter(|(a, b)| a == b).count();
        if best.is_none_or(|(_, bm)| m > bm) { best = Some((d, m)) }
    }
    let (d, m) = best.ok_or("The edited read is too short to align to the control.")?;
    if m < 24 { return Err(format!("The edited read does not match the control before the cut ({m} of 30 bases); are these the same amplicon and direction?")) }
    let cut_e = (cut as i64 + d) as usize;
    let max_del = o.max_deletion.min(control.sig.len().saturating_sub(cut + 40));
    let w = o.window.min(edited.sig.len().saturating_sub(cut_e)).min(control.sig.len().saturating_sub(cut + max_del));
    if w < 30 { return Err("Fewer than 30 bases of read remain after the cut site in one of the traces; there is too little to fit.".into()) }
    if max_del < o.max_deletion { warnings.push(format!("Deletions are modelled up to {max_del} bases because the control read ends soon after the cut.")) }
    let obs: Vec<[f64; 4]> = (0..w).map(|p| edited.sig[cut_e + p]).collect();
    // columns
    let mut cols: Vec<(String, i32, Vec<[f64; 4]>)> = vec![];
    cols.push(("Wild type".into(), 0, (0..w).map(|p| control.sig[cut + p]).collect()));
    for dd in 1..=max_del { cols.push((format!("-{dd}"), -(dd as i32), (0..w).map(|p| control.sig[cut + p + dd]).collect())) }
    for (ci, c) in b"ACGT".iter().enumerate() {
        let _ = ci;
        cols.push((format!("+1 ({})", *c as char), 1, (0..w).map(|p| if p == 0 { one_hot(*c) } else { control.sig[cut + p - 1] }).collect()));
    }
    for n in 2..=o.max_insertion { cols.push((format!("+{n}"), n as i32, (0..w).map(|p| if p < n { [0.25; 4] } else { control.sig[cut + p - n] }).collect())) }
    let mut donor_idx = None;
    if let Some(dn) = o.donor.as_deref().map(clean_dna).filter(|s| !s.is_empty()) {
        let anchor = &control.bases[cut - 12..cut];
        if let Some(at) = dn.find(anchor) {
            let from = at + 12;
            if dn.len() >= from + 20 {
                let db = dn.as_bytes();
                let col: Vec<[f64; 4]> = (0..w).map(|p| if from + p < db.len() { one_hot(db[from + p]) } else { [0.25; 4] }).collect();
                donor_idx = Some(cols.len());
                cols.push(("Knock-in".into(), 0, col));
            } else { warnings.push("The donor sequence is too short after the cut to model.".into()) }
        } else { warnings.push("The 12 bases before the cut were not found in the donor sequence, so no knock-in allele was modelled.".into()) }
    }
    let rows = |keep: &[usize]| -> Vec<Vec<f64>> { (0..w * 4).map(|r| keep.iter().map(|&j| cols[j].2[r / 4][r % 4]).collect()).collect() };
    let b: Vec<f64> = obs.iter().flat_map(|v| v.iter().cloned()).collect();
    let mut keep: Vec<usize> = (0..cols.len()).collect();
    let mut x = nnls(&rows(&keep), &b);
    // drop the noise floor (< 1%) and refit
    let total: f64 = x.iter().sum::<f64>().max(1e-12);
    let kept2: Vec<usize> = keep.iter().enumerate().filter(|(i, &j)| j == 0 || x[*i] / total >= 0.01).map(|(_, &j)| j).collect();
    if kept2.len() < keep.len() { keep = kept2; x = nnls(&rows(&keep), &b) }
    let total: f64 = x.iter().sum::<f64>().max(1e-12);
    let wts: Vec<f64> = x.iter().map(|v| v / total).collect();
    // fit quality
    let a = rows(&keep);
    let (mut ss_res, mut ss_tot) = (0.0, 0.0);
    for r in 0..a.len() { let pred: f64 = a[r].iter().zip(&wts).map(|(c, w)| c * w).sum(); ss_res += (b[r] - pred).powi(2); ss_tot += (b[r] - 0.25).powi(2) }
    let r2 = if ss_tot > 1e-12 { 1.0 - ss_res / ss_tot } else { 0.0 };
    // sum the four +1 columns, build the table
    let mut contrib: Vec<Contribution> = vec![];
    let (mut wt, mut ki) = (0.0, 0.0);
    let mut plus1 = 0.0;
    for (i, &j) in keep.iter().enumerate() {
        let (label, size) = (&cols[j].0, cols[j].1);
        let pct = wts[i] * 100.0;
        if j == 0 { wt = pct; continue }
        if Some(j) == donor_idx { ki = pct; continue }
        if label.starts_with("+1 (") { plus1 += pct; continue }
        contrib.push(Contribution { label: label.clone(), size, percent: round(pct, 1), out_of_frame: size % 3 != 0 || size.abs() >= 21 });
    }
    if plus1 > 0.0 { contrib.push(Contribution { label: "+1".into(), size: 1, percent: round(plus1, 1), out_of_frame: true }) }
    contrib.insert(0, Contribution { label: "Wild type".into(), size: 0, percent: round(wt, 1), out_of_frame: false });
    if donor_idx.is_some() { contrib.push(Contribution { label: "Knock-in".into(), size: 0, percent: round(ki, 1), out_of_frame: false }) }
    contrib.sort_by(|a, b| b.percent.partial_cmp(&a.percent).unwrap());
    let indel: f64 = contrib.iter().filter(|c| c.size != 0).map(|c| c.percent).sum();
    let ko: f64 = contrib.iter().filter(|c| c.size != 0 && c.out_of_frame).map(|c| c.percent).sum();
    if r2 < 0.8 { warnings.push(format!("R squared is {r2:.2}: the model fits the edited trace poorly (a noisy trace, a very different edit, or the wrong control). Do not rely on these percentages.")) }
    if w < o.window { warnings.push(format!("Only {w} bases after the cut were available; the fit used those.")) }
    warnings.push("Indel percentages below about 5% are inside this method's noise (ICE and TIDE report the same limit).".into());
    Ok(IceResult { indel_percent: round(indel, 1), knockout_score: round(ko, 1), knockin_percent: round(ki, 1), wild_type_percent: round(wt, 1), r_squared: round(r2, 3), guide_strand: strand, cut_control: cut, cut_edited: cut_e, window_used: w, contributions: contrib, warnings })
}

/// The file-based entry point: two `.ab1` files and the guide.
pub fn analyze_files(req: &IceFilesRequest) -> Result<IceResult, String> {
    let rd = |p: &str| std::fs::read(p).map_err(|e| format!("Could not read {p}: {e}"));
    analyze(&SignalTrace::from_ab1_bytes(&rd(&req.control_path)?)?, &SignalTrace::from_ab1_bytes(&rd(&req.edited_path)?)?, &req.options)
}

#[cfg(test)]
mod tests {
    use super::*;
    // SYNTHETIC data: a made-up amplicon and a made-up mixture; no real trace is involved.
    fn lcg(s: &mut u64) -> f64 { *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((*s >> 33) as f64) / (1u64 << 31) as f64 }
    fn seq(n: usize) -> String { let mut s = 7u64; (0..n).map(|_| b"ACGT"[(lcg(&mut s) * 4.0) as usize % 4] as char).collect() }
    fn render(per_pos: &[[f64; 4]], bases: &str) -> SignalTrace {
        let n = per_pos.len();
        let mut ch = vec![vec![0.0f64; n * 10 + 10]; 4];
        for (i, v) in per_pos.iter().enumerate() { for k in 0..4 { for t in 0..10 { let x = (t as f64 - 5.0) / 2.0; ch[k][i * 10 + t] += 1000.0 * v[k] * (-x * x / 2.0).exp() } } }
        let peaks: Vec<usize> = (0..n).map(|i| i * 10 + 5).collect();
        SignalTrace::from_channels(bases, &peaks, [&ch[0], &ch[1], &ch[2], &ch[3]])
    }
    fn amps(n: usize, seed: u64) -> Vec<f64> { let mut s = seed; (0..n).map(|_| 0.8 + 0.4 * lcg(&mut s)).collect() }
    fn allele(c: &str, cut: usize, size: i32, ins: &str) -> String { if size < 0 { format!("{}{}", &c[..cut], &c[cut + (-size) as usize..]) } else { format!("{}{}{}", &c[..cut], ins, &c[cut..]) } }
    fn make(c: &str, mix: &[(i32, &str, f64)], cut: usize) -> SignalTrace {
        let n = c.len() - 40;
        let a = amps(n, 99);
        let alleles: Vec<(String, f64)> = mix.iter().map(|(sz, ins, w)| (if *sz == 0 { c.to_string() } else { allele(c, cut, *sz, ins) }, *w)).collect();
        let per: Vec<[f64; 4]> = (0..n).map(|i| { let mut v = [0.0; 4]; for (s, w) in &alleles { let b = s.as_bytes()[i]; let o = one_hot(b); for k in 0..4 { v[k] += w * a[i] * o[k] } } let t: f64 = v.iter().sum(); [v[0] / t, v[1] / t, v[2] / t, v[3] / t] }).collect();
        let called: String = per.iter().map(|v| b"ACGT"[(0..4).max_by(|&x, &y| v[x].partial_cmp(&v[y]).unwrap()).unwrap()] as char).collect();
        render(&per, &called)
    }
    #[test]
    fn recovers_a_known_mixture() {
        let c = seq(300);
        let guide = &c[100..120];
        let cut = 117;
        let ctrl = make(&c, &[(0, "", 1.0)], cut);
        let ed = make(&c, &[(0, "", 0.5), (-2, "", 0.2), (1, "A", 0.15), (-7, "", 0.15)], cut);
        let r = analyze(&ctrl, &ed, &IceOptions { guide: guide.into(), ..Default::default() }).unwrap();
        assert_eq!(r.cut_control, 117);
        assert!((r.indel_percent - 50.0).abs() < 6.0, "indel {}", r.indel_percent);
        assert!(r.r_squared > 0.9, "r2 {}", r.r_squared);
        let get = |l: &str| r.contributions.iter().find(|c| c.label == l).map(|c| c.percent).unwrap_or(0.0);
        assert!((get("-2") - 20.0).abs() < 6.0 && (get("-7") - 15.0).abs() < 6.0 && (get("+1") - 15.0).abs() < 6.0, "{:?}", r.contributions);
        // -2 and +1 are out of frame, -7 is out of frame too (7 % 3 != 0): all of them
        assert!((r.knockout_score - r.indel_percent).abs() < 0.2);
    }
    #[test]
    fn unedited_reads_as_wild_type_and_inframe_is_not_knockout() {
        let c = seq(300);
        let ctrl = make(&c, &[(0, "", 1.0)], 117);
        let r = analyze(&ctrl, &ctrl, &IceOptions { guide: c[100..120].into(), ..Default::default() }).unwrap();
        assert!(r.indel_percent < 2.0 && r.r_squared > 0.99);
        let ed = make(&c, &[(0, "", 0.6), (-3, "", 0.4)], 117);
        let r = analyze(&ctrl, &ed, &IceOptions { guide: c[100..120].into(), ..Default::default() }).unwrap();
        assert!((r.indel_percent - 40.0).abs() < 6.0 && r.knockout_score < 3.0, "{:?}", r);
    }
    #[test]
    fn an_unedited_sample_reports_zero_not_negative_zero() {
        let c = seq(300);
        let ctrl = make(&c, &[(0, "", 1.0)], 117);
        let r = analyze(&ctrl, &ctrl, &IceOptions { guide: c[100..120].into(), ..Default::default() }).unwrap();
        let j = serde_json::to_string(&r).unwrap();
        assert!(!j.contains("-0.0"), "{j}");
        assert!(r.indel_percent.is_sign_positive() && r.knockout_score.is_sign_positive());
    }
    #[test]
    fn reverse_strand_guide_and_errors() {
        let c = seq(300);
        let ctrl = make(&c, &[(0, "", 1.0)], 103);
        let g = rc(&c[100..120]);
        let r = analyze(&ctrl, &ctrl, &IceOptions { guide: g, ..Default::default() }).unwrap();
        assert_eq!((r.guide_strand, r.cut_control), (-1, 103));
        assert!(analyze(&ctrl, &ctrl, &IceOptions { guide: "ACGTACGTACGTACGTAGGG".into(), ..Default::default() }).is_err());
        assert!(analyze(&ctrl, &ctrl, &IceOptions { guide: "ACG".into(), ..Default::default() }).is_err());
    }
    #[test]
    fn nnls_matches_a_known_answer() {
        let a = vec![vec![1.0, 0.0], vec![0.0, 1.0], vec![1.0, 1.0]];
        let x = nnls(&a, &[2.0, -1.0, 1.0]);
        assert!((x[0] - 1.5).abs() < 1e-6 && x[1].abs() < 1e-9, "{x:?}");
        assert!(x.iter().all(|v| *v >= 0.0));
    }
}
