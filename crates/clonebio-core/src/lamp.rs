//! LAMP primer design (loop-mediated isothermal amplification, Notomi et al. 2000, Nucleic Acids Res 28:e63; loop
//! primers: Nagamine et al. 2002, Mol Cell Probes 16:223).
//!
//! A set is six regions along the target's sense strand, 5' to 3': F3, F2, F1 ... B1c, B2c, B3c. The primers:
//! * F3 has the sense sequence of the F3 region; B3 is the reverse complement of the B3c region (the outer primers).
//! * FIP = F1c + F2 (F1c is the reverse complement of the F1 region, F2 the sense sequence of the F2 region),
//!   BIP = B1c + B2 (B1c is the sense sequence of the B1c region, B2 the reverse complement of the B2c region).
//! * Optional loop primers: LF (reverse complement of the sense stretch between F2 and F1) and LB (the sense stretch
//!   between B1c and B2c), which anneal inside the two stem-loops and speed the reaction.
//!
//! The geometry and the limits are the ones the published guidance gives (Eiken's PrimerExplorer V5 manual, which
//! restates Notomi 2000), all adjustable in the request:
//! * F2 5' end to B2c end (the stretch the inner primers amplify): 120 to 160 bases;
//! * F2 5' end to F1 5' end, and B1c end to B2c end (the loop each inner primer closes): 40 to 60 bases;
//! * F3 3' end to F2 5' end, and B2c end to B3c start: 0 to 60 bases;
//! * Tm about 60 C for F3, F2, B2, B3 and about 65 C for F1c, B1c and the loop primers; 18 to 25 bases; GC 40 to 65 %;
//! * a stable end: the 3' end of F3, F2, B3, B2 and the 5' end of F1c, B1c should have a free energy of -4 kcal/mol
//!   or lower (here: the sum of the four nearest-neighbour stacking energies of the end five bases);
//! * no strong primer dimers, and no primer that lands twice on the template.
//!
//! The Tm targets are the literature's numbers, but they are on this program's nearest-neighbour scale
//! (SantaLucia 1998 with the Owczarzy 2004/2008 salt correction; equal to primer3's owczarzy option), not on the scale of PrimerExplorer or any other program, so a design
//! can differ in absolute Tm from what another tool shows for the same primer; move the targets if you want the
//! other tool's scale. Nothing here replaces testing the set with real template and no-template controls.

use crate::assay::{self, clean_others, clean_template, conditions, round, scan_hits, NamedSeq, Oligo, Span};
use crate::{dna, fold, thermo};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LampRequest {
    pub template: String,
    pub region: Option<Span>,
    pub loop_primers: bool,
    pub len_min: usize,
    pub len_max: usize,
    pub loop_len_min: usize,
    pub loop_len_max: usize,
    /// Tm (min, opt, max) of F3, F2, B2, B3.
    pub outer_tm_min: f64,
    pub outer_tm_opt: f64,
    pub outer_tm_max: f64,
    /// Tm of F1c and B1c.
    pub inner_tm_min: f64,
    pub inner_tm_opt: f64,
    pub inner_tm_max: f64,
    /// Tm of LF and LB.
    pub loop_tm_min: f64,
    pub loop_tm_opt: f64,
    pub loop_tm_max: f64,
    pub gc_min: f64,
    pub gc_max: f64,
    /// Largest (least negative) free energy of an end, kcal/mol (stacks of the end five bases).
    pub end_dg_max: f64,
    pub amplicon_min: usize,
    pub amplicon_max: usize,
    pub loop_min: usize,
    pub loop_max: usize,
    pub outer_gap_min: usize,
    pub outer_gap_max: usize,
    /// Bases kept between the F1 region and the B1c region.
    pub core_gap_min: usize,
    /// Between F1c and F2 in FIP, and B1c and B2 in BIP ("TTTT" is the usual choice, "" for none).
    pub spacer: String,
    pub others: Vec<NamedSeq>,
    pub inclusive: Vec<NamedSeq>,
    /// A set is dropped when all six regions land on another sequence with at most this many mismatches (default 2).
    pub off_target_mismatches: usize,
    pub max_results: usize,
    pub conditions: Value,
    pub primer_nm: f64,
    pub mg_mm: f64,
}
impl Default for LampRequest {
    fn default() -> Self {
        LampRequest {
            template: String::new(), region: None, loop_primers: true, len_min: 18, len_max: 25, loop_len_min: 15, loop_len_max: 25,
            outer_tm_min: 58.0, outer_tm_opt: 60.0, outer_tm_max: 62.0, inner_tm_min: 63.0, inner_tm_opt: 65.0, inner_tm_max: 67.0, loop_tm_min: 62.0, loop_tm_opt: 65.0, loop_tm_max: 68.0,
            gc_min: 40.0, gc_max: 65.0, end_dg_max: -4.0, amplicon_min: 120, amplicon_max: 160, loop_min: 40, loop_max: 60, outer_gap_min: 0, outer_gap_max: 60, core_gap_min: 0,
            spacer: "TTTT".into(), others: vec![], inclusive: vec![], off_target_mismatches: 2, max_results: 3, conditions: Value::Null, primer_nm: 500.0, mg_mm: 4.0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Region {
    /// "F3", "F2", "F1c", "B1c", "B2", "B3", "LF" or "LB".
    pub name: String,
    pub oligo: Oligo,
    /// Free energy of the end the guidance asks to be stable (3' for most, 5' for F1c and B1c).
    #[serde(rename = "endDg")]
    pub end_dg: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LampSpecificity {
    /// Primers that land more than once on the template (names).
    #[serde(rename = "repeatedOnTemplate")]
    pub repeated_on_template: Vec<String>,
    /// For each other sequence: the fewest mismatches of each region.
    pub others: Vec<SeqRow>,
    pub inclusive: Vec<SeqRow>,
}
#[derive(Debug, Clone, Serialize)]
pub struct SeqRow {
    pub sequence: String,
    /// Region name to the fewest mismatches anywhere on the sequence (`null`: none within 6).
    pub mismatches: BTreeMap<String, Option<usize>>,
    /// All six regions within the limit with an intact 3' end: the set would likely work on this sequence.
    pub amplifies: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Geometry {
    /// F2 5' end to B2c end.
    pub amplicon: usize,
    #[serde(rename = "forwardLoop")]
    pub forward_loop: usize,
    #[serde(rename = "reverseLoop")]
    pub reverse_loop: usize,
    #[serde(rename = "f3ToF2")]
    pub f3_to_f2: usize,
    #[serde(rename = "b2ToB3")]
    pub b2_to_b3: usize,
    #[serde(rename = "coreGap")]
    pub core_gap: usize,
    /// Whole stretch from the F3 5' end to the B3c end.
    pub span: Span,
}

#[derive(Debug, Clone, Serialize)]
pub struct LampSet {
    pub rank: usize,
    pub penalty: f64,
    pub regions: Vec<Region>,
    pub fip: String,
    pub bip: String,
    pub geometry: Geometry,
    /// Worst primer-dimer free energy among the primers of the set.
    #[serde(rename = "worstDimerDg")]
    pub worst_dimer_dg: f64,
    pub specificity: LampSpecificity,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LampResult {
    #[serde(rename = "templateLength")]
    pub template_length: usize,
    pub sets: Vec<LampSet>,
    /// Windows that passed each role's single-oligo limits.
    pub candidates: BTreeMap<String, usize>,
    pub rejected: BTreeMap<String, usize>,
    pub notes: Vec<String>,
}

#[derive(Clone)]
struct Win { s: usize, e: usize, tm: f64, gc: f64, left: f64, right: f64 }

fn stacks(seq: &str) -> f64 { let b = seq.as_bytes(); b.windows(2).map(|w| thermo::stack_dg(w[0], w[1])).sum() }

fn windows(t: &str, region: Span, lo: usize, hi: usize, cond: &Value, tm: (f64, f64), gc: (f64, f64), rej: &mut BTreeMap<String, usize>) -> Vec<Win> {
    let mut v = vec![];
    for len in lo..=hi {
        if region.to - region.from < len { continue }
        for s in region.from..=region.to - len {
            let w = &t[s..s + len];
            if w.contains('N') { continue }
            let g = assay::gc_percent(w);
            if g < gc.0 || g > gc.1 { *rej.entry("gc".into()).or_insert(0) += 1; continue }
            if assay::max_run(w) > 4 { *rej.entry("run".into()).or_insert(0) += 1; continue }
            let m = thermo::tm(w, cond, &thermo::TmOpts::default()).tm;
            if m < tm.0 || m > tm.1 { *rej.entry("tm".into()).or_insert(0) += 1; continue }
            v.push(Win { s, e: s + len, tm: m, gc: g, left: stacks(&w[..5]), right: stacks(&w[len - 5..]) });
        }
    }
    v
}

fn pen(w: &Win, opt: f64) -> f64 { (w.tm - opt).abs() + (w.gc - 50.0).abs() * 0.04 }

/// Design LAMP primer sets.
pub fn design_lamp(req: &LampRequest) -> Result<LampResult, String> {
    let t = clean_template(&req.template)?;
    let n = t.len();
    let region = req.region.unwrap_or(Span { from: 0, to: n });
    if region.to > n || region.from >= region.to { return Err(format!("The region must be inside the {n}-base template.")) }
    if req.len_min < 15 || req.len_min > req.len_max { return Err("Primer length: the smallest must be 15 or more and not above the largest.".into()) }
    let spacer = req.spacer.to_uppercase();
    if !assay::is_acgt(&spacer) { return Err("The spacer may hold A, C, G, T only.".into()) }
    let others = clean_others(&req.others)?;
    let inclusive = clean_others(&req.inclusive)?;
    let cond = conditions(&req.conditions, req.mg_mm, req.primer_nm);
    let mut rejected: BTreeMap<String, usize> = BTreeMap::new();
    let mut notes = vec![];
    let min_span = req.amplicon_min + 40;
    if region.to - region.from < min_span {
        return Err(format!("The region is {} bases; a LAMP set needs at least about {} (the inner primers alone span {} to {}).", region.to - region.from, min_span, req.amplicon_min, req.amplicon_max));
    }
    let gc = (req.gc_min, req.gc_max);
    let outer = windows(&t, region, req.len_min, req.len_max, &cond, (req.outer_tm_min, req.outer_tm_max), gc, &mut rejected);
    let inner = windows(&t, region, req.len_min, req.len_max, &cond, (req.inner_tm_min, req.inner_tm_max), gc, &mut rejected);
    let mut candidates = BTreeMap::new();
    // role pools (end stability picks the end that matters for each role)
    let stable = |x: f64| x <= req.end_dg_max;
    let f_out: Vec<Win> = outer.iter().filter(|w| stable(w.right)).cloned().collect(); // F3, F2: 3' end is the right end
    let b_out: Vec<Win> = outer.iter().filter(|w| stable(w.left)).cloned().collect(); // B2c, B3c regions: 3' end of the primer is the left end
    let f1: Vec<Win> = inner.iter().filter(|w| stable(w.right)).cloned().collect(); // F1c's 5' end is the F1 region's right end
    let b1: Vec<Win> = inner.iter().filter(|w| stable(w.left)).cloned().collect(); // B1c's 5' end is its region's left end
    for (k, v) in [("F3/F2", &f_out), ("B2/B3", &b_out), ("F1c", &f1), ("B1c", &b1)] { candidates.insert(k.to_string(), v.len()); }
    let dropped = (outer.len() - f_out.len()) + (outer.len() - b_out.len()) + (inner.len() - f1.len()) + (inner.len() - b1.len());
    if dropped > 0 { rejected.insert("endStability".into(), dropped); }

    // pair F2 with B2c; for each, the best F3, B3 and top F1, B1c windows
    #[derive(Clone)]
    struct Combo { f3: Win, f2: Win, f1: Win, b1: Win, b2: Win, b3: Win, pen: f64 }
    let mut combos: Vec<Combo> = vec![];
    // index the pools by start position for quick range scans
    let by_end = |v: &Vec<Win>, lo: usize, hi: usize| -> Vec<Win> { v.iter().filter(|w| w.e >= lo && w.e <= hi).cloned().collect() };
    let by_start = |v: &Vec<Win>, lo: usize, hi: usize| -> Vec<Win> { v.iter().filter(|w| w.s >= lo && w.s <= hi).cloned().collect() };
    let best_k = |mut v: Vec<Win>, opt: f64, k: usize| -> Vec<Win> { v.sort_by(|a, b| pen(a, opt).partial_cmp(&pen(b, opt)).unwrap()); v.truncate(k); v };
    let mut fside: Vec<(Win, Win, Vec<Win>)> = vec![]; // F2, F3, F1 options
    for f2 in f_out.iter().filter(|w| w.s >= region.from) {
        // F3 ends 0..60 bases before F2 starts
        let lo3 = f2.s.saturating_sub(req.outer_gap_max);
        let f3s = by_end(&f_out, lo3, f2.s.saturating_sub(req.outer_gap_min));
        let f3s: Vec<Win> = f3s.into_iter().filter(|w| w.e <= f2.s && w.s >= region.from).collect();
        let Some(f3) = best_k(f3s, req.outer_tm_opt, 1).into_iter().next() else { continue };
        // F1 starts 40..60 after F2's start
        let f1s: Vec<Win> = by_start(&f1, f2.s + req.loop_min, f2.s + req.loop_max).into_iter().filter(|w| w.s >= f2.e).collect();
        let f1s = best_k(f1s, req.inner_tm_opt, 4);
        if f1s.is_empty() { continue }
        fside.push((f2.clone(), f3, f1s));
    }
    let mut bside: Vec<(Win, Win, Vec<Win>)> = vec![]; // B2c, B3c, B1c options
    for b2 in b_out.iter().filter(|w| w.e <= region.to) {
        // B3c starts 0..60 after B2c ends
        let b3s: Vec<Win> = by_start(&b_out, b2.e + req.outer_gap_min, b2.e + req.outer_gap_max).into_iter().filter(|w| w.e <= region.to).collect();
        let Some(b3) = best_k(b3s, req.outer_tm_opt, 1).into_iter().next() else { continue };
        // B1c ends 40..60 before B2c ends
        let b1s: Vec<Win> = by_end(&b1, b2.e.saturating_sub(req.loop_max), b2.e.saturating_sub(req.loop_min)).into_iter().filter(|w| w.e <= b2.s).collect();
        let b1s = best_k(b1s, req.inner_tm_opt, 4);
        if b1s.is_empty() { continue }
        bside.push((b2.clone(), b3, b1s));
    }
    candidates.insert("forward side".into(), fside.len());
    candidates.insert("reverse side".into(), bside.len());
    for (f2, f3, f1s) in &fside {
        for (b2, b3, b1s) in &bside {
            if b2.e <= f2.s { continue }
            let amp = b2.e - f2.s;
            if amp < req.amplicon_min || amp > req.amplicon_max { continue }
            let mut best: Option<(f64, Win, Win)> = None;
            for f1 in f1s { for b1 in b1s {
                if b1.s < f1.e + req.core_gap_min { *rejected.entry("coreOverlap".into()).or_insert(0) += 1; continue }
                let p = pen(f1, req.inner_tm_opt) + pen(b1, req.inner_tm_opt);
                if best.as_ref().is_none_or(|x| p < x.0) { best = Some((p, f1.clone(), b1.clone())) }
            } }
            let Some((p, f1, b1)) = best else { continue };
            let total = p + pen(f2, req.outer_tm_opt) + pen(b2, req.outer_tm_opt) + pen(f3, req.outer_tm_opt) + pen(b3, req.outer_tm_opt)
                + (amp as f64 - 140.0).abs() * 0.01;
            combos.push(Combo { f3: f3.clone(), f2: f2.clone(), f1, b1, b2: b2.clone(), b3: b3.clone(), pen: total });
        }
    }
    combos.sort_by(|a, b| a.pen.partial_cmp(&b.pen).unwrap());
    if combos.is_empty() {
        notes.push("No arrangement of F3, F2, F1c, B1c, B2, B3 met the geometry and the limits; \"candidates\" and \"rejected\" show which role ran out (widen the Tm windows, the region or the end-stability limit).".into());
    }

    let mut sets: Vec<LampSet> = vec![];
    let mut used: Vec<(usize, usize)> = vec![];
    let mut checked = 0;
    for c in &combos {
        if sets.len() >= req.max_results.max(1) || checked >= 400 { break }
        if used.iter().any(|&(a, b)| a == c.f2.s || b == c.b2.s) { continue }
        checked += 1;
        let mk = |name: &str, w: &Win, strand: i32| -> Region {
            let o = assay::oligo_at(&t, w.s, w.e, strand, &cond);
            let end = match name { "F3" | "F2" | "F1c" => w.right, _ => w.left };
            Region { name: name.into(), oligo: o, end_dg: round(end, 2) }
        };
        let mut regions = vec![mk("F3", &c.f3, 1), mk("F2", &c.f2, 1), mk("F1c", &c.f1, -1), mk("B1c", &c.b1, 1), mk("B2", &c.b2, -1), mk("B3", &c.b3, -1)];
        // a region that folds hard on itself is dropped
        if regions.iter().any(|r| r.oligo.hairpin_dg < -3.5) { *rejected.entry("hairpin".into()).or_insert(0) += 1; continue }
        let fip = format!("{}{}{}", regions[2].oligo.seq, spacer, regions[1].oligo.seq);
        let bip = format!("{}{}{}", regions[3].oligo.seq, spacer, regions[4].oligo.seq);
        // loop primers
        if req.loop_primers {
            let lw = |lo: usize, hi: usize, strand: i32, rej: &mut BTreeMap<String, usize>| -> Option<Region> {
                if hi <= lo { return None }
                let sub = Span { from: lo, to: hi };
                let ws = windows(&t, sub, req.loop_len_min, req.loop_len_max, &cond, (req.loop_tm_min, req.loop_tm_max), gc, rej);
                let mut best: Option<(f64, Win)> = None;
                for w in ws {
                    let end = if strand == -1 { w.left } else { w.right }; // the primer's 3' end
                    if end > req.end_dg_max { continue }
                    let p = pen(&w, req.loop_tm_opt);
                    if best.as_ref().is_none_or(|b| p < b.0) { best = Some((p, w)) }
                }
                let (_, w) = best?;
                let o = assay::oligo_at(&t, w.s, w.e, strand, &cond);
                if o.hairpin_dg < -3.5 { return None }
                Some(Region { name: if strand == -1 { "LF" } else { "LB" }.into(), end_dg: round(if strand == -1 { w.left } else { w.right }, 2), oligo: o })
            };
            let mut scratch = BTreeMap::new();
            if let Some(r) = lw(c.f2.e, c.f1.s, -1, &mut scratch) { regions.push(r) } else { notes.push(format!("No loop primer LF fits between F2 and F1 of the set at {}.", c.f2.s + 1)) }
            if let Some(r) = lw(c.b1.e, c.b2.s, 1, &mut scratch) { regions.push(r) } else { notes.push(format!("No loop primer LB fits between B1c and B2 of the set at {}.", c.f2.s + 1)) }
        }
        // dimers among the full primers
        let mut full: Vec<(String, String)> = vec![("F3".into(), regions[0].oligo.seq.clone()), ("B3".into(), regions[5].oligo.seq.clone()), ("FIP".into(), fip.clone()), ("BIP".into(), bip.clone())];
        for r in regions.iter().skip(6) { full.push((r.name.clone(), r.oligo.seq.clone())) }
        let mut worst = 0.0f64;
        let mut bad = false;
        'd: for i in 0..full.len() {
            for j in i..full.len() {
                let d = fold::dimer(&full[i].1, &full[j].1);
                let d2 = if i == j { d.clone() } else { fold::dimer(&full[j].1, &full[i].1) };
                for x in [&d, &d2] {
                    worst = worst.min(x.dg);
                    if x.dg < -7.0 || (x.ends_at3 && x.dg < -4.5) { bad = true; break 'd }
                }
            }
        }
        if bad { *rejected.entry("primerDimer".into()).or_insert(0) += 1; continue }
        // specificity
        let mut repeated = vec![];
        for r in &regions {
            let l = r.oligo.seq.len().min(16);
            if scan_hits(&r.oligo.seq[r.oligo.seq.len() - l..], &t, 0).len() > 1 { repeated.push(r.name.clone()) }
        }
        if !repeated.is_empty() { *rejected.entry("repeatedOnTemplate".into()).or_insert(0) += 1; continue }
        let six = ["F3", "F2", "F1c", "B1c", "B2", "B3"];
        let row = |name: &str, seq: &str| -> SeqRow {
            let mut mm: BTreeMap<String, Option<usize>> = BTreeMap::new();
            let mut ok = true;
            for r in regions.iter().filter(|r| six.contains(&r.name.as_str())) {
                let hits = scan_hits(&r.oligo.seq, seq, 6);
                let best = hits.iter().min_by_key(|h| (h.mismatches + 100 * (h.three_prime_mismatches > 0 && matches!(r.name.as_str(), "F3" | "F2" | "B2" | "B3")) as usize, h.mismatches));
                let m = best.map(|h| h.mismatches);
                let tail_bad = best.is_none_or(|h| h.three_prime_mismatches > 0 && matches!(r.name.as_str(), "F3" | "F2" | "B2" | "B3"));
                if m.is_none_or(|v| v > req.off_target_mismatches) || tail_bad { ok = false }
                mm.insert(r.name.clone(), m);
            }
            SeqRow { sequence: name.to_string(), mismatches: mm, amplifies: ok }
        };
        let off_rows: Vec<SeqRow> = others.iter().map(|(nm, s)| row(nm, s)).collect();
        if off_rows.iter().any(|r| r.amplifies) { *rejected.entry("offTarget".into()).or_insert(0) += 1; continue }
        let inc_rows: Vec<SeqRow> = inclusive.iter().map(|(nm, s)| row(nm, s)).collect();
        let mut warnings = vec![];
        for r in &inc_rows { if !r.amplifies { warnings.push(format!("May not amplify \"{}\": a region has more than {} mismatches or a 3' end mismatch.", r.sequence, req.off_target_mismatches)) } }
        if req.loop_primers && regions.len() < 8 { warnings.push("One or both loop primers could not be placed; the set works without them but more slowly.".into()) }
        let geometry = Geometry {
            amplicon: c.b2.e - c.f2.s, forward_loop: c.f1.s - c.f2.s, reverse_loop: c.b2.e - c.b1.e, f3_to_f2: c.f2.s - c.f3.e, b2_to_b3: c.b3.s - c.b2.e,
            core_gap: c.b1.s - c.f1.e, span: Span { from: c.f3.s, to: c.b3.e },
        };
        used.push((c.f2.s, c.b2.s));
        let _ = dna::reverse_complement;
        sets.push(LampSet {
            rank: sets.len() + 1, penalty: round(c.pen, 2), regions, fip, bip, geometry, worst_dimer_dg: round(worst, 2),
            specificity: LampSpecificity { repeated_on_template: vec![], others: off_rows, inclusive: inc_rows }, warnings,
        });
    }
    notes.push("Tm targets are the literature's, on this program's nearest-neighbour scale; another tool's Tm for the same primer will differ.".into());
    notes.push(format!("FIP = F1c + {} + F2 and BIP = B1c + {} + B2.", if spacer.is_empty() { "(no spacer)".into() } else { spacer.clone() }, if spacer.is_empty() { "(no spacer)".into() } else { spacer.clone() }));
    Ok(LampResult { template_length: n, sets, candidates, rejected, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(n: usize, seed: u64) -> String {
        let mut x = seed;
        (0..n).map(|_| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); b"ACGT"[((x >> 33) % 4) as usize] as char }).collect()
    }

    fn find(s: &LampSet, n: &str) -> Region { s.regions.iter().find(|r| r.name == n).unwrap().clone() }

    #[test]
    fn geometry_and_primer_construction() {
        let t = template(700, 9);
        let r = design_lamp(&LampRequest { template: t.clone(), max_results: 3, ..Default::default() }).unwrap();
        assert!(!r.sets.is_empty(), "{:?} {:?} {:?}", r.candidates, r.rejected, r.notes);
        for s in &r.sets {
            let g = &s.geometry;
            assert!(g.amplicon >= 120 && g.amplicon <= 160, "amplicon {}", g.amplicon);
            assert!(g.forward_loop >= 40 && g.forward_loop <= 60);
            assert!(g.reverse_loop >= 40 && g.reverse_loop <= 60);
            assert!(g.f3_to_f2 <= 60 && g.b2_to_b3 <= 60);
            let (f3, f2, f1c, b1c, b2, b3) = (find(s, "F3"), find(s, "F2"), find(s, "F1c"), find(s, "B1c"), find(s, "B2"), find(s, "B3"));
            // regions in order along the sense strand
            assert!(f3.oligo.to <= f2.oligo.from && f2.oligo.to <= f1c.oligo.from && f1c.oligo.to <= b1c.oligo.from && b1c.oligo.to <= b2.oligo.from && b2.oligo.to <= b3.oligo.from);
            // primer sequences: F3 and F2 are sense, F1c / B2 / B3 reverse complements, B1c sense
            assert_eq!(f3.oligo.seq, t[f3.oligo.from..f3.oligo.to]);
            assert_eq!(f2.oligo.seq, t[f2.oligo.from..f2.oligo.to]);
            assert_eq!(f1c.oligo.seq, dna::reverse_complement(&t[f1c.oligo.from..f1c.oligo.to]));
            assert_eq!(b1c.oligo.seq, t[b1c.oligo.from..b1c.oligo.to]);
            assert_eq!(b2.oligo.seq, dna::reverse_complement(&t[b2.oligo.from..b2.oligo.to]));
            assert_eq!(b3.oligo.seq, dna::reverse_complement(&t[b3.oligo.from..b3.oligo.to]));
            assert_eq!(s.fip, format!("{}TTTT{}", f1c.oligo.seq, f2.oligo.seq));
            assert_eq!(s.bip, format!("{}TTTT{}", b1c.oligo.seq, b2.oligo.seq));
            for r in [&f3, &f2, &b2, &b3] { assert!(r.oligo.tm >= 57.9 && r.oligo.tm <= 62.1, "{} tm {}", r.name, r.oligo.tm); assert!(r.end_dg <= -4.0); }
            for r in [&f1c, &b1c] { assert!(r.oligo.tm >= 62.9 && r.oligo.tm <= 67.1); assert!(r.end_dg <= -4.0); }
            // loop primers sit in the loops
            if let Some(lf) = s.regions.iter().find(|r| r.name == "LF") {
                assert!(lf.oligo.from >= f2.oligo.to && lf.oligo.to <= f1c.oligo.from);
                assert_eq!(lf.oligo.seq, dna::reverse_complement(&t[lf.oligo.from..lf.oligo.to]));
            }
            if let Some(lb) = s.regions.iter().find(|r| r.name == "LB") {
                assert!(lb.oligo.from >= b1c.oligo.to && lb.oligo.to <= b2.oligo.from);
                assert_eq!(lb.oligo.seq, t[lb.oligo.from..lb.oligo.to]);
            }
        }
    }

    #[test]
    fn no_spacer_and_no_loops() {
        let t = template(700, 9);
        let r = design_lamp(&LampRequest { template: t, loop_primers: false, spacer: String::new(), ..Default::default() }).unwrap();
        let s = &r.sets[0];
        assert_eq!(s.regions.len(), 6);
        assert_eq!(s.fip, format!("{}{}", find(s, "F1c").oligo.seq, find(s, "F2").oligo.seq));
    }

    #[test]
    fn cross_reactive_set_is_dropped() {
        let t = template(700, 9);
        let base = design_lamp(&LampRequest { template: t.clone(), ..Default::default() }).unwrap();
        let top = &base.sets[0];
        // another sequence that contains the whole F3..B3 stretch: all six regions land there
        let other = format!("{}{}{}", template(30, 1), &t[top.geometry.span.from..top.geometry.span.to], template(30, 2));
        let r = design_lamp(&LampRequest { template: t, others: vec![NamedSeq { name: "relative".into(), seq: other }], ..Default::default() }).unwrap();
        assert!(r.sets.iter().all(|s| s.geometry.span != top.geometry.span));
        assert!(r.rejected.get("offTarget").copied().unwrap_or(0) > 0);
    }

    #[test]
    fn too_short_is_explained() {
        assert!(design_lamp(&LampRequest { template: template(100, 1), ..Default::default() }).unwrap_err().contains("needs at least"));
    }
}
