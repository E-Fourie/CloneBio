//! `crispr-guides`, `crispr-offtargets` and `crispr-genome`: CRISPR design on the command line (see clonebio_core::crispr).
use super::{fail, need, pick_record, read_docs, usage, Args, CliError, Out};
use clonebio_core::crispr::{self, genome, FinderOpts};
use serde_json::{json, Value};

fn num_opt(a: &Args, k: &str, default: f64) -> Result<f64, CliError> {
    match a.get(k) { None => Ok(default), Some(s) => s.parse::<f64>().map_err(|_| usage("USAGE_VALUE", format!("--{k} needs a number, not \"{s}\"."))) }
}
fn nuc_opt(a: &Args) -> Result<crispr::Nuclease, CliError> {
    if let Some(p) = a.get("pam") {
        let five = a.get("pam-side") == Some("5");
        let len = num_opt(a, "spacer", 20.0)? as usize;
        return crispr::custom_nuclease(p, five, len, if five { 18 } else { 3 }).map_err(|m| usage("USAGE_VALUE", m));
    }
    let id = a.get("nuclease").unwrap_or("spcas9");
    crispr::nuclease(id).cloned().ok_or_else(|| usage("USAGE_VALUE", format!("Unknown nuclease \"{id}\". Known: {}.", crispr::nucleases().iter().map(|n| n.id).collect::<Vec<_>>().join(", "))))
}
fn range_json(r: &clonebio_core::dna::Range, n: usize) -> Value { json!({"start": r.from + 1, "end": if r.to == 0 { n as i64 } else { r.to }, "wraps": r.wraps()}) }

pub fn guides(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a file")?;
    let r = read_docs(&a.pos[0], a)?;
    let d = pick_record(&r.docs, a)?;
    if d.molecule == "protein" { return Err(fail("NOT_DNA", "A protein has no CRISPR sites.")) }
    let nuc = nuc_opt(a)?;
    let o = FinderOpts {
        circular: d.circular, min_gc: num_opt(a, "min-gc", 40.0)? / 100.0, max_gc: num_opt(a, "max-gc", 70.0)? / 100.0,
        forbid_poly_t: a.get("allow-poly-t").is_none(), max_stem: num_opt(a, "max-stem", 4.0)? as usize, region: None,
    };
    let vec = match a.get("vector") { Some(v) => Some(crispr::vector(v).ok_or_else(|| usage("USAGE_VALUE", format!("Unknown vector \"{v}\".")))?), None => None };
    let n = d.seq.len();
    let all = crispr::find_guides(&d.seq, &nuc, &o);
    let keep_all = a.get("all").is_some();
    let items: Vec<Value> = all.iter().filter(|g| keep_all || g.passes()).map(|g| {
        let mut v = json!({
            "strand": g.strand, "protospacer": range_json(&g.range, n), "pam": g.pam, "pamRange": range_json(&g.pam_range, n),
            "spacer": g.spacer, "cutAfter": g.cut, "gc": (g.gc * 1000.0).round() / 10.0, "longestStem": g.stem, "issues": g.issues,
        });
        if let Some(vc) = vec { let ol = crispr::oligos(&g.spacer, vc, false, None, None); v["oligos"] = json!({"vector": vc.id, "enzyme": vc.enzyme, "top": ol.top, "bottom": ol.bottom}) }
        v
    }).collect();
    Ok(Out { result: json!({"name": d.name, "nuclease": nuc.name, "pam": nuc.pam, "found": all.len(), "passing": all.iter().filter(|g| g.passes()).count(), "guides": items}), warnings: vec![] })
}

/// `crispr-offtargets <file> --guide SPACER [--max-mm 4] [--pam NRG]`: sites in the sequence itself, with MIT and CFD scores.
pub fn offtargets(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a file")?;
    let guide = a.get("guide").ok_or_else(|| usage("USAGE_ARGUMENT", "crispr-offtargets needs --guide with a 20-base spacer."))?.to_uppercase();
    if guide.len() != 20 || !guide.bytes().all(|b| b"ACGT".contains(&b)) { return Err(usage("USAGE_VALUE", "--guide must be 20 bases of A, C, G, T.")) }
    let r = read_docs(&a.pos[0], a)?;
    let d = pick_record(&r.docs, a)?;
    let max_mm = num_opt(a, "max-mm", 4.0)? as usize;
    let pam = a.get("pam").unwrap_or("NRG");
    let n = d.seq.len();
    // the guide's own place, when it is in the sequence exactly with an NGG
    let hits = crispr::scan_sequence(&d.seq, d.circular, &guide, max_mm, pam, None);
    let on = hits.iter().position(|h| h.mismatches.is_empty() && h.pam.get(1..3) == Some("GG"));
    let others: Vec<&crispr::Hit> = hits.iter().enumerate().filter(|(i, _)| Some(*i) != on).map(|(_, h)| h).collect();
    let mit_sum: f64 = others.iter().map(|h| h.mit).sum();
    let cfd_sum: f64 = others.iter().map(|h| h.cfd * 100.0).sum();
    let items: Vec<Value> = others.iter().map(|h| json!({
        "strand": h.strand, "site": range_json(&h.range, n), "sequence": h.site, "pam": h.pam, "mismatches": h.mismatches.len(),
        "mismatchPositions": h.mismatches, "mit": (h.mit * 1000.0).round() / 1000.0, "cfd": (h.cfd * 10000.0).round() / 10000.0,
    })).collect();
    Ok(Out { result: json!({
        "guide": guide, "onTargetFound": on.is_some(), "offTargets": items.len(),
        "mitSpecificity": (crispr::mit_guide_score(mit_sum) * 10.0).round() / 10.0, "cfdSpecificity": (crispr::mit_guide_score(cfd_sum) * 10.0).round() / 10.0,
        "sites": items,
    }), warnings: vec![] })
}

/// `crispr-genome <genome.fasta> --guide SPACER [--max-mm 4] [--dna-bulges n] [--rna-bulges n] [--circular] [--pam NGG]`
pub fn genome_scan(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a FASTA file")?;
    let guide = a.get("guide").ok_or_else(|| usage("USAGE_ARGUMENT", "crispr-genome needs --guide."))?.to_uppercase();
    let text = std::fs::read_to_string(&a.pos[0]).map_err(|e| fail("READ_FAILED", format!("Could not read {}: {e}", a.pos[0])))?;
    let recs = genome::parse_fasta(&text, a.get("circular").is_some());
    if recs.is_empty() { return Err(fail("NO_RECORDS", "No FASTA records were found.")) }
    let max_mm = num_opt(a, "max-mm", 4.0)? as usize;
    let (nd, nr) = (num_opt(a, "dna-bulges", 0.0)? as usize, num_opt(a, "rna-bulges", 0.0)? as usize);
    let nuc = nuc_opt(a)?;
    let ix = genome::Index::build(recs, nuc.pam, nuc.pam_five_prime, nuc.spacer_len, max_mm).map_err(|m| fail("INDEX_FAILED", m))?;
    let mut hits = ix.search(&guide, max_mm).map_err(|m| usage("USAGE_VALUE", m))?;
    if nd + nr > 0 { hits.extend(ix.search_bulges(&guide, max_mm, nd, nr).map_err(|m| usage("USAGE_VALUE", m))?) }
    let items: Vec<Value> = hits.iter().map(|h| json!({
        "record": h.record, "strand": h.strand, "start": h.range.from + 1, "end": h.range.to, "pam": h.pam, "siteRow": h.site_row, "guideRow": h.guide_row,
        "mismatches": h.mismatches.len(), "mismatchPositions": h.mismatches, "dnaBulges": h.dna_bulges, "rnaBulges": h.rna_bulges, "mit": h.mit, "cfd": h.cfd,
    })).collect();
    Ok(Out { result: json!({"sites": ix.site_count(), "indexBytes": ix.index_bytes(), "hits": items.len(), "results": items}), warnings: vec![] })
}

// ───────── editing-design tools: Cas13, prime editing, Sanger ICE, amplicon NGS ─────────
use clonebio_core::crispr::{amplicon, cas13, ice, prime};

fn flag(a: &Args, k: &str) -> bool { a.get(k).is_some() }
/// A sequence given as a file (first record, or --record) or as letters on the command line.
fn seq_or_file(s: &str, a: &Args) -> Result<String, CliError> {
    if super::is_file(s) { let r = read_docs(s, a)?; Ok(pick_record(&r.docs, a)?.seq.clone()) } else { Ok(s.to_string()) }
}
fn to_out(r: Result<Value, serde_json::Error>) -> Result<Out, CliError> { Ok(Out { result: r.map_err(|e| fail("INTERNAL", e.to_string()))?, warnings: vec![] }) }

/// `crispr-cas13 <file|sequence> [--enzyme lwacas13a|rfxcas13d] [--spacer n] [--require-pfs] [--min-gc 30] [--max-gc 70] [--others fasta] [--max-mm 3] [--dr SEQ] [--top 50]`
pub fn cas13_cmd(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a file or a sequence")?;
    let mut req = cas13::Cas13Request { target: seq_or_file(&a.pos[0], a)?, enzyme: a.get("enzyme").unwrap_or("rfxcas13d").into(), ..Default::default() };
    if a.get("spacer").is_some() { req.spacer_len = Some(num_opt(a, "spacer", 0.0)? as usize) }
    req.require_pfs = flag(a, "require-pfs");
    req.min_gc = num_opt(a, "min-gc", 30.0)? / 100.0; req.max_gc = num_opt(a, "max-gc", 70.0)? / 100.0;
    req.max_mismatches = num_opt(a, "max-mm", 3.0)? as usize; req.top = num_opt(a, "top", 50.0)? as usize;
    req.direct_repeat = a.get("dr").map(String::from);
    req.overhang_top = a.get("overhang-top").unwrap_or("").into(); req.overhang_bottom = a.get("overhang-bottom").unwrap_or("").into();
    if let Some(f) = a.get("others") {
        let text = std::fs::read_to_string(f).map_err(|e| fail("READ_FAILED", format!("Could not read {f}: {e}")))?;
        req.other_transcripts = genome::parse_fasta(&text, false).into_iter().map(|r| (r.name.clone(), String::from_utf8_lossy(&r.seq).to_string())).collect();
    }
    to_out(serde_json::to_value(cas13::design(&req).map_err(|m| usage("USAGE_VALUE", m))?))
}

/// `crispr-prime <file|sequence> --pos N (1-based) [--ref-len 1] [--new BASES] [--pam NGG] [--pbs n] [--rtt-homology 10] [--motif SEQ] [--vector id] [--max-designs 10]`
pub fn prime_cmd(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 1, "a file or a sequence")?;
    let pos = num_opt(a, "pos", 0.0)? as usize;
    if pos == 0 { return Err(usage("USAGE_ARGUMENT", "crispr-prime needs --pos, the 1-based position of the first base to change.")) }
    let mut req = prime::PrimeRequest { target: seq_or_file(&a.pos[0], a)?, edit_start: pos - 1, ref_len: num_opt(a, "ref-len", 1.0)? as usize, new_seq: a.get("new").unwrap_or("").into(), ..Default::default() };
    if let Some(p) = a.get("pam") { req.pam = p.into() }
    if a.get("pbs").is_some() { req.pbs_len = Some(num_opt(a, "pbs", 13.0)? as usize) }
    req.rtt_homology = num_opt(a, "rtt-homology", 10.0)? as usize; req.max_designs = num_opt(a, "max-designs", 10.0)? as usize;
    req.max_nick_to_edit = num_opt(a, "max-nick-distance", 30.0)? as usize;
    req.motif = a.get("motif").map(String::from);
    if let Some(v) = a.get("vector") { req.vector = v.into() }
    to_out(serde_json::to_value(prime::design(&req).map_err(|m| usage("USAGE_VALUE", m))?))
}

/// `crispr-ice <control.ab1> <edited.ab1> --guide SPACER [--donor SEQ] [--max-del 30] [--max-ins 10] [--window 80]`
pub fn ice_cmd(a: &Args) -> Result<Out, CliError> {
    need(&a.pos, 2, "a control .ab1 and an edited .ab1")?;
    let guide = a.get("guide").ok_or_else(|| usage("USAGE_ARGUMENT", "crispr-ice needs --guide."))?;
    let o = ice::IceOptions { guide: guide.into(), donor: a.get("donor").map(String::from), max_deletion: num_opt(a, "max-del", 30.0)? as usize, max_insertion: num_opt(a, "max-ins", 10.0)? as usize, window: num_opt(a, "window", 80.0)? as usize, cut_from_pam: num_opt(a, "cut-from-pam", 3.0)? as usize };
    let r = ice::analyze_files(&ice::IceFilesRequest { control_path: a.pos[0].clone(), edited_path: a.pos[1].clone(), options: o }).map_err(|m| fail("ICE_FAILED", m))?;
    to_out(serde_json::to_value(&r))
}

/// `crispr-amplicon <reads_R1.fastq[.gz]> [reads_R2] --ref SEQ|FILE (--guide SPACER | --cut-site N) [--donor SEQ|FILE] [--window 3] [--min-q 0] [--max-reads n] [--out PREFIX]`
pub fn amplicon_cmd(a: &Args) -> Result<Out, CliError> {
    if a.pos.is_empty() || a.pos.len() > 2 { return Err(usage("USAGE_ARGUMENT", "crispr-amplicon needs one FASTQ file, or two for a pair.")) }
    let rf = a.get("ref").ok_or_else(|| usage("USAGE_ARGUMENT", "crispr-amplicon needs --ref, the amplicon sequence or a file holding it."))?;
    let req = amplicon::AmpliconRequest {
        reference: seq_or_file(rf, a)?, guide: a.get("guide").map(String::from), cut_site: if a.get("cut-site").is_some() { Some(num_opt(a, "cut-site", 0.0)? as usize) } else { None },
        donor: match a.get("donor") { Some(d) => Some(seq_or_file(d, a)?), None => None },
        window: num_opt(a, "window", 3.0)? as usize, min_avg_quality: num_opt(a, "min-q", 0.0)?, max_reads: if a.get("max-reads").is_some() { Some(num_opt(a, "max-reads", 0.0)? as usize) } else { None },
        fastq1: a.pos[0].clone(), fastq2: a.pos.get(1).cloned(), ..Default::default()
    };
    let r = amplicon::analyze_files(&req).map_err(|m| fail("AMPLICON_FAILED", m))?;
    if let Some(p) = a.get("out") {
        for (suffix, text) in [("alleles.csv", amplicon::alleles_csv(&r)), ("positions.csv", amplicon::positions_csv(&r)), ("indel_sizes.csv", amplicon::indel_sizes_csv(&r)), ("summary.txt", amplicon::summary_text(&r))] {
            std::fs::write(format!("{p}_{suffix}"), text).map_err(|e| fail("WRITE_FAILED", format!("Could not write {p}_{suffix}: {e}")))?;
        }
    }
    let mut v = serde_json::to_value(&r).map_err(|e| fail("INTERNAL", e.to_string()))?;
    if let Some(o) = v.as_object_mut() { o.remove("positions"); } // the full table goes to --out; keep the JSON short
    Ok(Out { result: v, warnings: vec![] })
}
