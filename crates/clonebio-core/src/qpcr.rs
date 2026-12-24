//! qPCR assay design: a primer pair for SYBR Green / intercalating-dye assays, or a primer pair plus a hydrolysis
//! (TaqMan-type) probe.
//!
//! What it does, in the order it does it:
//! 1. Lists every primer that passes hard limits (length, Tm window, GC, a GC clamp of 1 to 3 G/C in the last five
//!    bases, no run of five of one base, hairpin and self-dimer limits, 3' end stability); the number lost to each
//!    limit is reported so a limit that is too tight can be seen.
//! 2. Pairs forward and reverse primers whose product is inside the size window and inside the region, whose Tm
//!    differ by at most `maxTmDiff`, and whose cross-dimer is not strong (stricter for SYBR, since a primer dimer
//!    gives signal there; a probe assay tolerates a little more).
//! 3. For probe assays, finds the best probe between the primers: Tm `probeOffset` degrees above the mean primer Tm
//!    (6 to 10, best 8, the usual advice), no G at the 5' end (a 5' G quenches the reporter), no run of four G, GC
//!    inside limits, a hairpin limit, no strong dimer with a primer, and a preference for more C than G. Either strand
//!    may carry the probe.
//! 4. Checks specificity in ranked order: the pair must make exactly one product on the template, and no product on
//!    the other sequences you give (primers matched with a few mismatches, 3' end intact), or the pair is dropped.
//!    Sequences you list as `inclusive` are reported, not used to drop a pair: mismatches in an oligo against a
//!    variant you want to detect are shown.
//! 5. Optionally asks that a primer or the probe span an exon-exon junction (a position you give on the cDNA), so
//!    genomic DNA does not amplify.
//!
//! The Tm are this program's nearest-neighbour model (SantaLucia 1998 with the Owczarzy 2004/2008 salt correction, which
//! matches primer3's `salt_corrections_method=owczarzy` to 0.05 C; primer3's default salt method reads up to 2 C different), with the reaction
//! conditions you give or, if none, a typical master mix (50 mM monovalent, 3 mM Mg2+, 0.8 mM dNTP, 400 nM primers,
//! 250 nM probe). They do not include the dye, a quencher or a minor-groove binder (which raise a probe's Tm by
//! about 10 C); check a probe's real Tm with its maker's tool. This is a design aid, not a validated assay: run a
//! standard curve and a no-template control.

use crate::assay::{self, clean_others, clean_template, conditions, describe, off_products, round, scan_hits, NamedSeq, Oligo, Span};
use crate::{dna, fold, thermo};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QpcrRequest {
    pub template: String,
    /// "sybr" (primers only) or "taqman" (primers and a hydrolysis probe).
    pub chemistry: String,
    /// The product must lie inside this range (default the whole template).
    pub region: Option<Span>,
    /// The product must contain this range (for instance a variant).
    pub must_cover: Option<Span>,
    pub amplicon_min: usize,
    pub amplicon_max: usize,
    pub primer_len_min: usize,
    pub primer_len_max: usize,
    pub primer_tm_min: f64,
    pub primer_tm_opt: f64,
    pub primer_tm_max: f64,
    pub max_tm_diff: f64,
    pub gc_min: f64,
    pub gc_max: f64,
    pub clamp_min: usize,
    pub clamp_max: usize,
    pub probe_len_min: usize,
    pub probe_len_max: usize,
    /// Probe Tm minus the mean primer Tm: the limits and the best value.
    pub probe_offset_min: f64,
    pub probe_offset_opt: f64,
    pub probe_offset_max: f64,
    pub probe_gc_min: f64,
    pub probe_gc_max: f64,
    /// Bases kept free between a primer's 3' end and the probe.
    pub probe_gap: usize,
    /// Position on the template between base `junction - 1` and `junction` (0-based) where two exons meet.
    pub junction: Option<usize>,
    /// Bases each side of the junction an oligo needs to count as spanning it (default 5).
    pub junction_flank: usize,
    /// With a junction: "off" (ignore), "prefer" (rank first), "primer" (a primer must span), "any" (a primer or the probe must span).
    pub junction_mode: String,
    /// Sequences the assay must not amplify (a related gene, the genome, a host).
    pub others: Vec<NamedSeq>,
    /// Sequences the assay should detect (strains, alleles): reported only.
    pub inclusive: Vec<NamedSeq>,
    /// Mismatches per primer allowed in the off-target scan (default 3).
    pub off_target_mismatches: usize,
    pub max_results: usize,
    pub conditions: Value,
    pub primer_nm: f64,
    pub probe_nm: f64,
    pub mg_mm: f64,
}
impl Default for QpcrRequest {
    fn default() -> Self {
        QpcrRequest {
            template: String::new(), chemistry: "sybr".into(), region: None, must_cover: None, amplicon_min: 70, amplicon_max: 150,
            primer_len_min: 18, primer_len_max: 25, primer_tm_min: 58.0, primer_tm_opt: 60.0, primer_tm_max: 62.0, max_tm_diff: 2.0,
            gc_min: 40.0, gc_max: 60.0, clamp_min: 1, clamp_max: 3,
            probe_len_min: 18, probe_len_max: 30, probe_offset_min: 6.0, probe_offset_opt: 8.0, probe_offset_max: 10.0, probe_gc_min: 30.0, probe_gc_max: 80.0, probe_gap: 1,
            junction: None, junction_flank: 5, junction_mode: "off".into(), others: vec![], inclusive: vec![], off_target_mismatches: 3, max_results: 5,
            conditions: Value::Null, primer_nm: 400.0, probe_nm: 250.0, mg_mm: 3.0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Specificity {
    /// Products the pair makes on the template itself (1 is right).
    #[serde(rename = "templateProducts")]
    pub template_products: usize,
    /// Products on each of the other sequences (none is right).
    #[serde(rename = "offTargets")]
    pub off_targets: Vec<assay::OffProduct>,
    pub specific: bool,
    /// For each inclusive sequence: mismatches of each oligo with its best site.
    pub inclusive: Vec<InclusiveRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InclusiveRow {
    pub sequence: String,
    pub forward: Option<usize>,
    pub reverse: Option<usize>,
    pub probe: Option<usize>,
    /// Mismatches in the last five bases of a primer count against detection.
    pub detected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Amplicon {
    pub from: usize,
    pub to: usize,
    pub size: usize,
    pub gc: f64,
    /// Estimated melting temperature of the product, for the melt curve of a SYBR assay (the long-DNA formula: a guide, not a prediction).
    pub tm: f64,
    pub seq: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct QpcrAssay {
    pub rank: usize,
    /// Lower is better; the sum of the penalties, which are listed.
    pub penalty: f64,
    pub forward: Oligo,
    pub reverse: Oligo,
    pub probe: Option<Oligo>,
    pub amplicon: Amplicon,
    #[serde(rename = "tmDiff")]
    pub tm_diff: f64,
    /// Probe Tm minus mean primer Tm.
    #[serde(rename = "probeOffset")]
    pub probe_offset: Option<f64>,
    #[serde(rename = "crossDimerDg")]
    pub cross_dimer_dg: f64,
    #[serde(rename = "spansJunction")]
    pub spans_junction: Option<String>,
    pub specificity: Specificity,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QpcrResult {
    pub chemistry: String,
    #[serde(rename = "templateLength")]
    pub template_length: usize,
    pub assays: Vec<QpcrAssay>,
    #[serde(rename = "forwardCandidates")]
    pub forward_candidates: usize,
    #[serde(rename = "reverseCandidates")]
    pub reverse_candidates: usize,
    /// How many primer candidates each limit removed.
    pub rejected: BTreeMap<String, usize>,
    /// How many pairs were lost at each pairing step.
    #[serde(rename = "pairsRejected")]
    pub pairs_rejected: BTreeMap<String, usize>,
    pub notes: Vec<String>,
}

fn bump(m: &mut BTreeMap<String, usize>, k: &str) { *m.entry(k.to_string()).or_insert(0) += 1 }

struct Cand { o: Oligo, pen: f64 }

fn primer_penalty(o: &Oligo, r: &QpcrRequest) -> f64 {
    let last = o.seq.as_bytes().last().copied().unwrap_or(b'A');
    (o.tm - r.primer_tm_opt).abs() + (o.gc - 50.0).abs() * 0.04 + if last == b'G' || last == b'C' { 0.0 } else { 0.5 }
        + (-o.hairpin_dg - 1.0).max(0.0) * 0.4 + (-o.self_dimer_dg - 3.0).max(0.0) * 0.3
}

fn spans(from: usize, to: usize, j: usize, flank: usize) -> bool { from + flank <= j && j + flank <= to }

/// Design assays for the request.
pub fn design_qpcr(req: &QpcrRequest) -> Result<QpcrResult, String> {
    let t = clean_template(&req.template)?;
    let n = t.len();
    let sybr = match req.chemistry.to_lowercase().as_str() { "sybr" | "dye" | "sybr green" => true, "taqman" | "probe" | "hydrolysis" => false, o => return Err(format!("chemistry must be \"sybr\" or \"taqman\", not \"{o}\".")) };
    let region = req.region.unwrap_or(Span { from: 0, to: n });
    if region.to > n || region.from >= region.to { return Err(format!("The region must be inside the {n}-base template.")) }
    if req.amplicon_min > req.amplicon_max || req.amplicon_min < 2 * req.primer_len_min { return Err("The smallest product must be at least two primers long and no larger than the largest.".into()) }
    if req.primer_len_min < 12 || req.primer_len_min > req.primer_len_max { return Err("Primer length: the smallest must be 12 or more and not above the largest.".into()) }
    if region.to - region.from < req.amplicon_min { return Err(format!("The region is {} bases, shorter than the smallest product ({}).", region.to - region.from, req.amplicon_min)) }
    let others = clean_others(&req.others)?;
    let inclusive = clean_others(&req.inclusive)?;
    let cond = conditions(&req.conditions, req.mg_mm, req.primer_nm);
    let probe_cond = assay::with_conc(&cond, req.probe_nm);
    let jmode = req.junction_mode.to_lowercase();
    if !matches!(jmode.as_str(), "off" | "prefer" | "primer" | "any") { return Err("junctionMode is one of off, prefer, primer, any.".into()) }
    if jmode != "off" && req.junction.is_none() { return Err("A junction mode needs a junction position.".into()) }
    let mut notes = vec![];
    let mut rejected: BTreeMap<String, usize> = BTreeMap::new();

    // 1. primer candidates
    let mut fwd: Vec<Cand> = vec![];
    let mut rev: Vec<Cand> = vec![];
    for len in req.primer_len_min..=req.primer_len_max {
        if region.to - region.from < len { continue }
        for s in region.from..=region.to - len {
            let top = &t[s..s + len];
            if top.contains('N') { bump(&mut rejected, "ambiguous"); continue }
            let gc = assay::gc_percent(top);
            if gc < req.gc_min || gc > req.gc_max { bump(&mut rejected, "gc"); continue }
            for strand in [1i32, -1] {
                let seq = if strand == 1 { top.to_string() } else { dna::reverse_complement(top) };
                let clamp = assay::gc_clamp(&seq);
                if clamp < req.clamp_min || clamp > req.clamp_max { bump(&mut rejected, "clamp"); continue }
                if assay::max_run(&seq) > 4 { bump(&mut rejected, "run"); continue }
                let tm = thermo::tm(&seq, &cond, &thermo::TmOpts::default()).tm;
                if tm < req.primer_tm_min || tm > req.primer_tm_max { bump(&mut rejected, "tm"); continue }
                let o = describe(&seq, s, s + len, strand, &cond);
                if o.three_prime_dg < -9.0 { bump(&mut rejected, "threePrimeStability"); continue }
                if o.hairpin_dg < -2.5 { bump(&mut rejected, "hairpin"); continue }
                if o.self_dimer_dg < -6.0 { bump(&mut rejected, "selfDimer"); continue }
                let pen = primer_penalty(&o, req);
                // a primer must land once on the template (the 3' twelve bases exact)
                let c = Cand { o, pen };
                if strand == 1 { fwd.push(c) } else { rev.push(c) }
            }
        }
    }
    let (nf, nr) = (fwd.len(), rev.len());
    if nf == 0 || nr == 0 {
        notes.push(format!("No {} passed the primer limits; the counts of what each limit removed are in \"rejected\" (relax the one with the most).", if nf == 0 { "forward primer" } else { "reverse primer" }));
        return Ok(QpcrResult { chemistry: if sybr { "sybr" } else { "taqman" }.into(), template_length: n, assays: vec![], forward_candidates: nf, reverse_candidates: nr, rejected, pairs_rejected: BTreeMap::new(), notes });
    }
    // shortlist: best 60 of each by penalty, then keep only those that bind once
    fwd.sort_by(|a, b| a.pen.partial_cmp(&b.pen).unwrap());
    rev.sort_by(|a, b| a.pen.partial_cmp(&b.pen).unwrap());
    let shortlist = |v: Vec<Cand>, rej: &mut BTreeMap<String, usize>| -> Vec<Cand> {
        let mut out = vec![];
        for c in v {
            if out.len() >= 80 { break }
            let l = c.o.seq.len().min(16);
            let sites = scan_hits(&c.o.seq[c.o.seq.len() - l..], &t, 0).len();
            if sites > 1 { bump(rej, "repeatedOnTemplate"); continue }
            out.push(c);
        }
        out
    };
    let fwd = shortlist(fwd, &mut rejected);
    let rev = shortlist(rev, &mut rejected);

    // 2. pairs
    let mut pairs_rejected: BTreeMap<String, usize> = BTreeMap::new();
    struct Pair { f: usize, r: usize, pen: f64, dimer: f64, size: usize }
    let mut pairs: Vec<Pair> = vec![];
    for (fi, f) in fwd.iter().enumerate() {
        for (ri, r) in rev.iter().enumerate() {
            let (from, to) = (f.o.from, r.o.to);
            if to <= from || r.o.from < f.o.to { bump(&mut pairs_rejected, "order"); continue }
            let size = to - from;
            if size < req.amplicon_min || size > req.amplicon_max { bump(&mut pairs_rejected, "size"); continue }
            if let Some(c) = req.must_cover { if from > c.from || to < c.to { bump(&mut pairs_rejected, "target"); continue } }
            let dtm = (f.o.tm - r.o.tm).abs();
            if dtm > req.max_tm_diff { bump(&mut pairs_rejected, "tmDiff"); continue }
            let d1 = fold::dimer(&f.o.seq, &r.o.seq);
            let d2 = fold::dimer(&r.o.seq, &f.o.seq);
            let (lim, lim3) = if sybr { (-5.0, -3.5) } else { (-7.0, -4.5) };
            let worst = d1.dg.min(d2.dg);
            if worst < lim || (d1.ends_at3 && d1.dg < lim3) || (d2.ends_at3 && d2.dg < lim3) { bump(&mut pairs_rejected, "primerDimer"); continue }
            let spans_f = req.junction.is_some_and(|j| spans(f.o.from, f.o.to, j, req.junction_flank));
            let spans_r = req.junction.is_some_and(|j| spans(r.o.from, r.o.to, j, req.junction_flank));
            if jmode == "primer" && !(spans_f || spans_r) { bump(&mut pairs_rejected, "junction"); continue }
            let mut pen = f.pen + r.pen + dtm * 1.5 + (-worst - 2.0).max(0.0) * 0.5 + (size as f64 - 100.0).abs() * 0.01;
            if jmode == "prefer" && !(spans_f || spans_r) { pen += 3.0 }
            pairs.push(Pair { f: fi, r: ri, pen, dimer: worst, size });
        }
    }
    pairs.sort_by(|a, b| a.pen.partial_cmp(&b.pen).unwrap());

    // 3 and 4: probe, specificity, in ranked order
    let mut assays: Vec<QpcrAssay> = vec![];
    let mut used_f: Vec<String> = vec![];
    let mut used_r: Vec<String> = vec![];
    let mut probe_cache: HashMap<(usize, usize, i32), Option<Oligo>> = HashMap::new();
    let mut tried = 0;
    for pr in &pairs {
        if assays.len() >= req.max_results.max(1) || tried >= 400 { break }
        let (f, r) = (&fwd[pr.f].o, &rev[pr.r].o);
        if used_f.contains(&f.seq) || used_r.contains(&r.seq) { continue }
        tried += 1;
        // probe
        let mut probe: Option<(Oligo, f64)> = None;
        let mut spans_by = None;
        if !sybr {
            let lo = f.to + req.probe_gap;
            let hi = r.from.saturating_sub(req.probe_gap);
            let mean_tm = (f.tm + r.tm) / 2.0;
            let mut best: Option<(f64, Oligo)> = None;
            if hi > lo {
                for len in req.probe_len_min..=req.probe_len_max {
                    if hi - lo < len { continue }
                    for s in lo..=hi - len {
                        for strand in [1i32, -1] {
                            let o = match probe_cache.entry((s, len, strand)) {
                                std::collections::hash_map::Entry::Occupied(e) => e.get().clone(),
                                std::collections::hash_map::Entry::Vacant(e) => e.insert(probe_candidate(&t, s, len, strand, req, &probe_cond)).clone(),
                            };
                            let Some(o) = o else { continue };
                            let off = o.tm - mean_tm;
                            if off < req.probe_offset_min || off > req.probe_offset_max { continue }
                            let c = o.seq.bytes().filter(|&b| b == b'C').count();
                            let g = o.seq.bytes().filter(|&b| b == b'G').count();
                            let mut pen = (off - req.probe_offset_opt).abs() + (-o.hairpin_dg - 1.0).max(0.0) * 0.5 + (-o.self_dimer_dg - 3.0).max(0.0) * 0.3 + if g > c { 1.0 } else { 0.0 }
                                + (s as f64 - lo as f64) * 0.01;
                            // a probe over the 3' end of a primer is out; one that dimerises with a primer is dropped
                            let d = fold::dimer(&o.seq, &f.seq).dg.min(fold::dimer(&o.seq, &r.seq).dg).min(fold::dimer(&f.seq, &o.seq).dg).min(fold::dimer(&r.seq, &o.seq).dg);
                            if d < -6.0 { continue }
                            pen += (-d - 3.0).max(0.0) * 0.3;
                            let sp = req.junction.is_some_and(|j| spans(o.from, o.to, j, req.junction_flank));
                            if jmode == "any" && !sp && !req.junction.is_some_and(|j| spans(f.from, f.to, j, req.junction_flank) || spans(r.from, r.to, j, req.junction_flank)) { continue }
                            if sp { pen -= 1.0 }
                            if best.as_ref().is_none_or(|b| pen < b.0) { best = Some((pen, o)) }
                        }
                    }
                }
            }
            match best { Some((pen, o)) => { probe = Some((o, pen)) } None => { bump(&mut pairs_rejected, "noProbe"); continue } }
        }
        if let Some(j) = req.junction {
            let sf = spans(f.from, f.to, j, req.junction_flank);
            let sr = spans(r.from, r.to, j, req.junction_flank);
            let sp = probe.as_ref().is_some_and(|(o, _)| spans(o.from, o.to, j, req.junction_flank));
            spans_by = if sf { Some("forward primer".to_string()) } else if sr { Some("reverse primer".to_string()) } else if sp { Some("probe".to_string()) } else { None };
        }
        // specificity
        let prod_t = off_products("template", &f.seq, &r.seq, &t, 0, 0, req.amplicon_max.max(2000)).len();
        let mut off = vec![];
        for (name, seq) in &others { off.extend(off_products(name, &f.seq, &r.seq, seq, req.off_target_mismatches, 1, 5000)) }
        if prod_t > 1 { bump(&mut pairs_rejected, "multipleOnTemplate"); continue }
        if off.iter().any(|p| p.strong) { bump(&mut pairs_rejected, "offTarget"); continue }
        let mut incl = vec![];
        for (name, seq) in &inclusive {
            let best = |s: &str, strand: i32| -> Option<usize> { scan_hits(s, seq, 6).into_iter().filter(|h| h.strand == strand).map(|h| h.mismatches + 100 * (h.three_prime_mismatches > 0) as usize).min() };
            let (bf, br) = (best(&f.seq, 1), best(&r.seq, -1));
            let bp = probe.as_ref().and_then(|(o, _)| scan_hits(&o.seq, seq, 6).into_iter().map(|h| h.mismatches).min());
            let ok = |x: Option<usize>| x.is_some_and(|v| v < 100);
            incl.push(InclusiveRow { sequence: name.clone(), forward: bf.map(|v| v % 100), reverse: br.map(|v| v % 100), probe: bp, detected: ok(bf) && ok(br) });
        }
        let specificity = Specificity { template_products: prod_t, specific: off.is_empty(), off_targets: off, inclusive: incl };
        // warnings
        let mut warnings = vec![];
        if !specificity.specific { warnings.push("A weaker product could form on another sequence (see the list); check it with a melt curve or gel.".to_string()) }
        if let Some(p) = specificity.inclusive.iter().find(|p| !p.detected) { warnings.push(format!("May miss \"{}\": a primer has a mismatch at its 3' end or no site.", p.sequence)) }
        if req.junction.is_some() && spans_by.is_none() && jmode != "off" { warnings.push("No oligo spans the junction.".into()) }
        if f.hairpin_dg < -1.5 || r.hairpin_dg < -1.5 { warnings.push("A primer can fold on itself a little; mostly harmless at the annealing temperature.".into()) }
        let (a_from, a_to) = (f.from, r.to);
        let amp_seq = t[a_from..a_to].to_string();
        let gc = assay::gc_percent(&amp_seq);
        let amp_tm = thermo::long_dna_tm(gc, amp_seq.len() as f64, &cond);
        if amp_seq.contains('N') { warnings.push("The product contains N.".into()) }
        let (probe_o, ppen) = match probe { Some((o, p)) => (Some(o), p), None => (None, 0.0) };
        let probe_offset = probe_o.as_ref().map(|o| round(o.tm - (f.tm + r.tm) / 2.0, 1));
        if let Some(o) = &probe_o { if o.seq.starts_with('G') { warnings.push("The probe starts with G.".into()) } }
        used_f.push(f.seq.clone());
        used_r.push(r.seq.clone());
        assays.push(QpcrAssay {
            rank: assays.len() + 1, penalty: round(pr.pen + ppen, 2), forward: f.clone(), reverse: r.clone(), probe: probe_o,
            amplicon: Amplicon { from: a_from, to: a_to, size: pr.size, gc: round(gc, 1), tm: round(amp_tm, 1), seq: amp_seq },
            tm_diff: round((f.tm - r.tm).abs(), 1), probe_offset, cross_dimer_dg: pr.dimer, spans_junction: spans_by, specificity, warnings,
        });
    }
    if assays.is_empty() {
        notes.push(format!("{} primer pairs were tried and none passed; see \"pairsRejected\" for the step that removed most.", pairs.len()));
    }
    notes.push("Tm are this program's nearest-neighbour estimates, not a dye- or quencher-corrected value; confirm a probe's Tm with its maker's calculator.".into());
    if sybr { notes.push("Dye assays amplify any product, so run a melt curve: the product's expected Tm is listed.".into()) } else { notes.push("A 5' G next to the reporter quenches it: probes starting with G are skipped (the other strand is tried).".into()) }
    Ok(QpcrResult { chemistry: if sybr { "sybr" } else { "taqman" }.into(), template_length: n, assays, forward_candidates: nf, reverse_candidates: nr, rejected, pairs_rejected, notes })
}

/// A probe candidate at top-strand `s..s+len` on `strand`, or None if a hard limit fails.
fn probe_candidate(t: &str, s: usize, len: usize, strand: i32, req: &QpcrRequest, cond: &Value) -> Option<Oligo> {
    let top = &t[s..s + len];
    if top.contains('N') { return None }
    let seq = if strand == 1 { top.to_string() } else { dna::reverse_complement(top) };
    if seq.starts_with('G') { return None }
    let gc = assay::gc_percent(&seq);
    if gc < req.probe_gc_min || gc > req.probe_gc_max { return None }
    if seq.contains("GGGG") || assay::max_run(&seq) > 4 { return None }
    let o = describe(&seq, s, s + len, strand, cond);
    if o.hairpin_dg < -3.0 { return None }
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed pseudo-random template with no repeats to speak of.
    pub fn template(n: usize, seed: u64) -> String {
        let mut x = seed;
        (0..n).map(|_| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); b"ACGT"[((x >> 33) % 4) as usize] as char }).collect()
    }

    #[test]
    fn sybr_pair_obeys_limits() {
        let t = template(600, 5);
        let r = design_qpcr(&QpcrRequest { template: t.clone(), ..Default::default() }).unwrap();
        assert!(!r.assays.is_empty(), "{:?} {:?}", r.rejected, r.pairs_rejected);
        for a in &r.assays {
            assert!(a.amplicon.size >= 70 && a.amplicon.size <= 150);
            assert!(a.tm_diff <= 2.0 + 1e-9);
            for o in [&a.forward, &a.reverse] {
                assert!(o.tm >= 58.0 - 0.05 && o.tm <= 62.0 + 0.05, "tm {}", o.tm);
                assert!(o.clamp >= 1 && o.clamp <= 3);
                assert!(o.gc >= 40.0 && o.gc <= 60.0);
            }
            // forward primer is the template's own letters; reverse is the reverse complement
            assert_eq!(a.forward.seq, t[a.forward.from..a.forward.to]);
            assert_eq!(a.reverse.seq, dna::reverse_complement(&t[a.reverse.from..a.reverse.to]));
            assert_eq!(a.specificity.template_products, 1);
            assert!(a.probe.is_none());
        }
    }

    #[test]
    fn taqman_probe_rules() {
        let t = template(600, 11);
        let r = design_qpcr(&QpcrRequest { template: t.clone(), chemistry: "taqman".into(), ..Default::default() }).unwrap();
        assert!(!r.assays.is_empty(), "{:?} {:?}", r.rejected, r.pairs_rejected);
        for a in &r.assays {
            let p = a.probe.as_ref().unwrap();
            let off = p.tm - (a.forward.tm + a.reverse.tm) / 2.0;
            assert!((5.9..=10.1).contains(&off), "offset {off}");
            assert!(!p.seq.starts_with('G'), "5' G");
            assert!(!p.seq.contains("GGGG"));
            // inside the product, not on a primer
            assert!(p.from >= a.forward.to && p.to <= a.reverse.from);
        }
    }

    #[test]
    fn off_target_pair_is_dropped() {
        let t = template(500, 21);
        let base = design_qpcr(&QpcrRequest { template: t.clone(), ..Default::default() }).unwrap();
        let best = &base.assays[0];
        // a "related gene" that contains the whole best product plus flanks: the same pair amplifies it
        let other = format!("{}{}{}", template(40, 3), &t[best.amplicon.from..best.amplicon.to], template(40, 4));
        let r = design_qpcr(&QpcrRequest { template: t, others: vec![NamedSeq { name: "paralog".into(), seq: other }], ..Default::default() }).unwrap();
        assert!(r.assays.iter().all(|a| a.forward.seq != best.forward.seq || a.reverse.seq != best.reverse.seq));
        assert!(r.pairs_rejected.get("offTarget").copied().unwrap_or(0) > 0);
    }

    #[test]
    fn junction_required_is_spanned() {
        let t = template(500, 33);
        let r = design_qpcr(&QpcrRequest { template: t, junction: Some(200), junction_mode: "primer".into(), ..Default::default() }).unwrap();
        for a in &r.assays { assert!(a.spans_junction.is_some()); }
    }

    #[test]
    fn bad_input_is_explained() {
        assert!(design_qpcr(&QpcrRequest { template: "ACGTX".into(), ..Default::default() }).is_err());
        assert!(design_qpcr(&QpcrRequest { template: template(300, 1), chemistry: "foo".into(), ..Default::default() }).is_err());
        let r = design_qpcr(&QpcrRequest { template: "ACGT".repeat(40), ..Default::default() }).unwrap();
        assert!(r.assays.is_empty());
    }
}
