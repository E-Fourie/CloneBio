//! Amplicon NGS editing analysis from FASTQ (single or paired): align each read to the amplicon, count the changes around the cut
//! site, and report unmodified / indel (NHEJ) / substitution-only / HDR / mixed fractions, the commonest alleles, the indel size
//! distribution and a per-position table. The question answered is the one CRISPResso2 answers (Clement et al. 2019, Nat Biotechnol
//! 37:224; the same quantities: modified / unmodified, HDR vs NHEJ by comparing with the donor, a quantification window around the
//! cut), computed here by our own method:
//!   - reads are collapsed to unique sequences, placed by 12-mer seeds (either strand), then aligned end to end inside the amplicon
//!     with a banded affine-gap alignment (match +2, mismatch -3, gap open 6, gap extension 1: our parameters, not CRISPResso2's);
//!   - an event counts when it touches the quantification window (cut site +/- `window` bases, default 3: our default);
//!   - paired reads are merged over their overlap (the higher-quality base wins in the overlap); mates that do not overlap are
//!     analysed as two reads and counted in `unmerged_pairs`;
//!   - with a donor, a read that aligns better to the donor than to the reference is HDR, or mixed HDR+NHEJ if it also carries
//!     an indel/substitution at the edit, otherwise it is classified against the reference.
//! Limits: indel placement inside repeats follows the aligner's tie-breaking (not left-aligned); events outside the window are
//! ignored; adapter read-through is clipped only where a read runs off the end of the amplicon.
use super::common::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::BufRead;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AmpliconRequest {
    pub reference: String,
    pub guide: Option<String>,
    /// 0-based boundary: the cut falls between bases `cut_site - 1` and `cut_site`. Needed when no guide is given or it is not in the amplicon.
    pub cut_site: Option<usize>,
    pub cut_from_pam: usize,
    /// Full amplicon as it would be after HDR (same region as `reference`).
    pub donor: Option<String>,
    pub window: usize,
    /// Bases each side of the cut shown in the allele table.
    pub display_radius: usize,
    pub min_identity: f64,
    pub min_avg_quality: f64,
    pub max_reads: Option<usize>,
    pub min_merge_overlap: usize,
    pub fastq1: String,
    pub fastq2: Option<String>,
}
impl Default for AmpliconRequest {
    fn default() -> Self { AmpliconRequest { reference: String::new(), guide: None, cut_site: None, cut_from_pam: 3, donor: None, window: 3, display_radius: 10, min_identity: 0.7, min_avg_quality: 0.0, max_reads: None, min_merge_overlap: 10, fastq1: String::new(), fastq2: None } }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AlleleRow { pub class: String, pub window_sequence: String, pub reference_window: String, pub events: String, pub reads: usize, pub percent: f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct PositionRow { pub position: usize, pub reference: String, pub coverage: usize, pub a: usize, pub c: usize, pub g: usize, pub t: usize, pub deletions: usize, pub insertions_after: usize }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Counts { pub unmodified: usize, pub indel: usize, pub insertion_only: usize, pub deletion_only: usize, pub insertion_and_deletion: usize, pub substitution_only: usize, pub hdr: usize, pub mixed_hdr_nhej: usize, pub frameshift: usize }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmpliconResult {
    pub reads_in: usize,
    pub merged_pairs: usize,
    pub unmerged_pairs: usize,
    pub low_quality: usize,
    pub unaligned: usize,
    pub not_spanning_window: usize,
    pub quantified: usize,
    pub counts: Counts,
    /// Percent of quantified reads.
    pub unmodified_pct: f64, pub indel_pct: f64, pub substitution_only_pct: f64, pub hdr_pct: f64, pub mixed_pct: f64,
    /// Percent of indel reads whose net change is not a multiple of 3.
    pub frameshift_pct_of_indels: f64,
    pub cut_site: usize,
    pub window: (usize, usize),
    pub alleles: Vec<AlleleRow>,
    /// (net size, reads) over indel reads.
    pub indel_sizes: Vec<(i32, usize)>,
    pub positions: Vec<PositionRow>,
    pub warnings: Vec<String>,
}

// ───────────── FASTQ ─────────────

pub struct Fq { pub seq: Vec<u8>, pub qual: Vec<u8> }

/// Reads FASTQ from a file (plain or gzip), up to `max` records.
pub fn read_fastq(path: &str, max: Option<usize>) -> Result<Vec<Fq>, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("Could not open {path}: {e}"))?;
    let mut head = [0u8; 2];
    let gz = { use std::io::Read; let mut g = &f; g.read(&mut head).map_err(|e| e.to_string())? == 2 && head == [0x1f, 0x8b] };
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let rd: Box<dyn BufRead> = if gz { Box::new(std::io::BufReader::new(flate2::read::MultiGzDecoder::new(f))) } else { Box::new(std::io::BufReader::new(f)) };
    parse_fastq(rd, max)
}
pub fn parse_fastq(rd: impl BufRead, max: Option<usize>) -> Result<Vec<Fq>, String> {
    let mut out = vec![];
    let mut lines = rd.lines();
    while let Some(h) = lines.next() {
        let h = h.map_err(|e| e.to_string())?;
        if h.trim().is_empty() { continue }
        if !h.starts_with('@') { return Err(format!("This is not FASTQ: a record starts with \"{}\" instead of @.", h.chars().take(20).collect::<String>())) }
        let s = lines.next().ok_or("The FASTQ file ends in the middle of a record.")?.map_err(|e| e.to_string())?;
        let _plus = lines.next().ok_or("The FASTQ file ends in the middle of a record.")?.map_err(|e| e.to_string())?;
        let q = lines.next().ok_or("The FASTQ file ends in the middle of a record.")?.map_err(|e| e.to_string())?;
        let seq: Vec<u8> = s.trim().bytes().map(|b| b.to_ascii_uppercase()).collect();
        let qual: Vec<u8> = q.trim().bytes().map(|b| b.saturating_sub(33)).collect();
        if qual.len() != seq.len() { return Err("A FASTQ record has a different number of bases and quality values.".into()) }
        out.push(Fq { seq, qual });
        if max.is_some_and(|m| out.len() >= m) { break }
    }
    Ok(out)
}

fn rc_bytes(s: &[u8]) -> Vec<u8> { s.iter().rev().map(|b| match b { b'A' => b'T', b'T' => b'A', b'C' => b'G', b'G' => b'C', _ => b'N' }).collect() }

/// Merges a read pair over their overlap; None when they do not overlap by `min_overlap` with at most 10% mismatches.
pub fn merge_pair(r1: &Fq, r2: &Fq, min_overlap: usize) -> Option<Fq> {
    let b = Fq { seq: rc_bytes(&r2.seq), qual: r2.qual.iter().rev().cloned().collect() };
    let (a, bl) = (r1.seq.len(), b.seq.len());
    let mut best: Option<(usize, usize, usize)> = None; // (overlap, mismatches, offset of b in a)
    // b starts at offset `off` of a; the overlap is min(a - off, bl) (off may be 0 when b lies inside a)
    for off in 0..a {
        let ov = (a - off).min(bl);
        if ov < min_overlap { break }
        let mm = (0..ov).filter(|&i| r1.seq[off + i] != b.seq[i] && r1.seq[off + i] != b'N' && b.seq[i] != b'N').count();
        if (mm as f64) <= 0.1 * ov as f64 && best.is_none_or(|(bo, bm, _)| (mm as f64 / ov as f64) < (bm as f64 / bo as f64) - 1e-9 || (mm == bm && ov > bo)) { best = Some((ov, mm, off)) }
    }
    let (ov, _, off) = best?;
    let mut seq = r1.seq[..off].to_vec();
    let mut qual = r1.qual[..off].to_vec();
    for i in 0..ov { if r1.qual[off + i] >= b.qual[i] { seq.push(r1.seq[off + i]); qual.push(r1.qual[off + i]) } else { seq.push(b.seq[i]); qual.push(b.qual[i]) } }
    if off + ov < a { seq.extend_from_slice(&r1.seq[off + ov..]); qual.extend_from_slice(&r1.qual[off + ov..]) }
    if ov < bl { seq.extend_from_slice(&b.seq[ov..]); qual.extend_from_slice(&b.qual[ov..]) }
    Some(Fq { seq, qual })
}

// ───────────── alignment ─────────────

const NEG: i32 = -1_000_000_000;
const MATCH: i32 = 2; const MISMATCH: i32 = -3; const GAP_OPEN: i32 = 6; const GAP_EXT: i32 = 1;
const K: usize = 12;

#[derive(Debug, Clone)]
pub struct Aln { pub score: i32, pub ref_start: usize, pub ref_end: usize, /// '=', 'X', 'I', 'D' per column
    pub ops: Vec<u8>, pub read: Vec<u8>, pub matches: usize }

fn sub(a: u8, b: u8) -> i32 { if a == b'N' || b == b'N' { 0 } else if a == b { MATCH } else { MISMATCH } }

/// End-to-end alignment of `rd` inside `rf` (free reference ends), banded around diagonal `d0` (= reference index minus read index).
fn banded(rf: &[u8], rd: &[u8], d0: i64, band: usize) -> Option<Aln> {
    let (q, r, w) = (rd.len(), rf.len(), 2 * band + 1);
    if q == 0 { return None }
    let jof = |i: usize, k: usize| i as i64 + d0 - band as i64 + k as i64;
    let ix = |i: usize, k: usize| i * w + k;
    let mut m = vec![NEG; (q + 1) * w];
    let mut ii = vec![NEG; (q + 1) * w];
    let mut dd = vec![NEG; (q + 1) * w];
    for k in 0..w { let j = jof(0, k); if j >= 0 && j <= r as i64 { m[ix(0, k)] = 0 } }
    let best3 = |a: i32, b: i32, c: i32| a.max(b).max(c);
    for i in 1..=q {
        for k in 0..w {
            let j = jof(i, k);
            if j < 0 || j > r as i64 { continue }
            if j > 0 { let p = best3(m[ix(i - 1, k)], ii[ix(i - 1, k)], dd[ix(i - 1, k)]); if p > NEG / 2 { m[ix(i, k)] = p + sub(rd[i - 1], rf[j as usize - 1]) } }
            if k + 1 < w { let (a, b, c) = (m[ix(i - 1, k + 1)], ii[ix(i - 1, k + 1)], dd[ix(i - 1, k + 1)]); let v = (a - GAP_OPEN).max(b - GAP_EXT).max(c - GAP_OPEN); if a.max(b).max(c) > NEG / 2 { ii[ix(i, k)] = v } }
            if j > 0 && k >= 1 { let (a, b, c) = (m[ix(i, k - 1)], dd[ix(i, k - 1)], ii[ix(i, k - 1)]); let v = (a - GAP_OPEN).max(b - GAP_EXT).max(c - GAP_OPEN); if a.max(b).max(c) > NEG / 2 { dd[ix(i, k)] = v } }
        }
    }
    let mut best: Option<(i32, usize, u8)> = None;
    for k in 0..w {
        let j = jof(q, k);
        if j < 0 || j > r as i64 { continue }
        for (st, v) in [(0u8, m[ix(q, k)]), (1, ii[ix(q, k)]), (2, dd[ix(q, k)])] { if v > NEG / 2 && best.is_none_or(|(bv, _, _)| v > bv) { best = Some((v, k, st)) } }
    }
    let (score, mut k, mut st) = best?;
    let ref_end = jof(q, k) as usize;
    let mut i = q;
    let mut ops: Vec<u8> = vec![];
    let mut matches = 0;
    while i > 0 {
        let j = jof(i, k) as usize;
        match st {
            0 => {
                let eq = rd[i - 1] == rf[j - 1];
                ops.push(if eq { b'=' } else { b'X' }); if eq { matches += 1 }
                let cur = m[ix(i, k)] - sub(rd[i - 1], rf[j - 1]);
                st = if m[ix(i - 1, k)] == cur { 0 } else if ii[ix(i - 1, k)] == cur { 1 } else { 2 };
                i -= 1;
            }
            1 => {
                ops.push(b'I');
                let cur = ii[ix(i, k)];
                let (a, b, c) = (m[ix(i - 1, k + 1)], ii[ix(i - 1, k + 1)], dd[ix(i - 1, k + 1)]);
                st = if a - GAP_OPEN == cur { 0 } else if b - GAP_EXT == cur { 1 } else { debug_assert!(c - GAP_OPEN == cur); 2 };
                k += 1; i -= 1;
            }
            _ => {
                ops.push(b'D');
                let cur = dd[ix(i, k)];
                let (a, b, c) = (m[ix(i, k - 1)], dd[ix(i, k - 1)], ii[ix(i, k - 1)]);
                st = if a - GAP_OPEN == cur { 0 } else if b - GAP_EXT == cur { 2 } else { debug_assert!(c - GAP_OPEN == cur); 1 };
                k -= 1;
            }
        }
    }
    // a deletion at the very start would be a free reference skip: drop leading D ops (they are never optimal) by construction
    ops.reverse();
    let ref_start = jof(0, k) as usize;
    Some(Aln { score, ref_start, ref_end, ops, read: rd.to_vec(), matches })
}

struct Index { rf: Vec<u8>, kmers: HashMap<u32, Vec<u32>> }
fn enc(s: &[u8]) -> Option<u32> { let mut v = 0u32; for &b in s { v = (v << 2) | match b { b'A' => 0, b'C' => 1, b'G' => 2, b'T' => 3, _ => return None } } Some(v) }
impl Index {
    fn new(rf: &[u8]) -> Index {
        let mut kmers: HashMap<u32, Vec<u32>> = HashMap::new();
        if rf.len() >= K { for p in 0..=rf.len() - K { if let Some(e) = enc(&rf[p..p + K]) { kmers.entry(e).or_default().push(p as u32) } } }
        Index { rf: rf.to_vec(), kmers }
    }
    /// Best diagonal and its seed votes.
    fn diag(&self, rd: &[u8]) -> Option<(i64, u32)> {
        if rd.len() < K { return None }
        let mut votes: HashMap<i64, u32> = HashMap::new();
        for p in 0..=rd.len() - K { if let Some(e) = enc(&rd[p..p + K]) { if let Some(v) = self.kmers.get(&e) { for &rp in v { *votes.entry(rp as i64 - p as i64).or_default() += 1 } } } }
        // sum votes over a small neighbourhood so an indel does not split the evidence
        let mut best: Option<(i64, u32)> = None;
        for &d in votes.keys() { let s: u32 = (-8i64..=8).map(|o| votes.get(&(d + o)).copied().unwrap_or(0)).sum(); if best.is_none_or(|(bd, bs)| s > bs || (s == bs && d < bd)) { best = Some((d, s)) } }
        best.filter(|b| b.1 >= 2)
    }
    /// Aligns `rd` (either orientation); returns the alignment of the better orientation.
    fn align(&self, rd: &[u8], band: usize) -> Option<Aln> {
        let rcr = rc_bytes(rd);
        let f = self.diag(rd);
        let r = self.diag(&rcr);
        let (read, (d0, _)) = match (f, r) { (Some(a), Some(b)) => if a.1 >= b.1 { (rd.to_vec(), a) } else { (rcr, b) }, (Some(a), None) => (rd.to_vec(), a), (None, Some(b)) => (rcr, b), _ => return None };
        // clip bases that hang off either end of the amplicon (adapter read-through)
        let lead = (-d0).max(0) as usize;
        let rlen = self.rf.len() as i64;
        let trail = (read.len() as i64 + d0 - rlen).max(0) as usize;
        if lead + trail + 20 >= read.len() { return None }
        let core = &read[lead..read.len() - trail];
        let d = d0 + lead as i64;
        // fast path: the read is the reference
        if d >= 0 && (d as usize + core.len()) <= self.rf.len() && &self.rf[d as usize..d as usize + core.len()] == core {
            return Some(Aln { score: MATCH * core.len() as i32, ref_start: d as usize, ref_end: d as usize + core.len(), ops: vec![b'='; core.len()], read: core.to_vec(), matches: core.len() });
        }
        banded(&self.rf, core, d, band)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Ev { Sub(usize), Del(usize, usize), Ins(usize, usize) } // ref position(s); Del [a,b), Ins at a with length

fn events(a: &Aln) -> Vec<Ev> {
    let mut v = vec![];
    let (mut rp, mut qp) = (a.ref_start, 0usize);
    let _ = &mut qp;
    let mut i = 0;
    while i < a.ops.len() {
        match a.ops[i] {
            b'=' => { rp += 1; i += 1 }
            b'X' => { v.push(Ev::Sub(rp)); rp += 1; i += 1 }
            b'D' => { let s = rp; while i < a.ops.len() && a.ops[i] == b'D' { rp += 1; i += 1 } v.push(Ev::Del(s, rp)) }
            _ => { let mut l = 0; while i < a.ops.len() && a.ops[i] == b'I' { l += 1; i += 1 } v.push(Ev::Ins(rp, l)) }
        }
    }
    v
}
fn in_window(e: &Ev, lo: usize, hi: usize) -> bool { // window is [lo, hi) of reference bases / positions between them
    match *e { Ev::Sub(p) => p >= lo && p < hi, Ev::Del(a, b) => a < hi && b > lo, Ev::Ins(p, _) => p >= lo && p <= hi }
}
fn describe(e: &Ev) -> String { match *e { Ev::Sub(p) => format!("sub@{}", p + 1), Ev::Del(a, b) => format!("del{}@{}", b - a, a + 1), Ev::Ins(p, l) => format!("ins{}@{}", l, p + 1) } }

/// The read's bases over reference [lo, hi): '-' for deleted reference bases, lower case for inserted bases.
fn window_string(a: &Aln, lo: usize, hi: usize) -> String {
    let mut s = String::new();
    let (mut rp, mut qp) = (a.ref_start, 0usize);
    for &o in &a.ops {
        match o {
            b'=' | b'X' => { if rp >= lo && rp < hi { s.push(a.read[qp] as char) } rp += 1; qp += 1 }
            b'D' => { if rp >= lo && rp < hi { s.push('-') } rp += 1 }
            _ => { if rp > lo && rp < hi { s.push((a.read[qp] as char).to_ascii_lowercase()) } qp += 1 }
        }
    }
    s
}

// ───────────── the analysis ─────────────

pub struct Prepared { pub reads: Vec<Fq>, pub merged: usize, pub unmerged: usize }

/// Reads the FASTQ file(s) of the request and merges pairs.
pub fn prepare(req: &AmpliconRequest) -> Result<Prepared, String> {
    let r1 = read_fastq(&req.fastq1, req.max_reads)?;
    let Some(p2) = &req.fastq2 else { return Ok(Prepared { reads: r1, merged: 0, unmerged: 0 }) };
    let r2 = read_fastq(p2, req.max_reads)?;
    if r1.len() != r2.len() { return Err(format!("The two FASTQ files have {} and {} reads; paired files must match.", r1.len(), r2.len())) }
    let (mut reads, mut merged, mut unmerged) = (vec![], 0, 0);
    for (a, b) in r1.into_iter().zip(r2) {
        match merge_pair(&a, &b, req.min_merge_overlap) { Some(m) => { merged += 1; reads.push(m) } None => { unmerged += 1; reads.push(a); reads.push(Fq { seq: rc_bytes(&b.seq), qual: b.qual.iter().rev().cloned().collect() }) } }
    }
    Ok(Prepared { reads, merged, unmerged })
}

pub fn analyze_files(req: &AmpliconRequest) -> Result<AmpliconResult, String> {
    let p = prepare(req)?;
    analyze_reads(req, &p.reads, p.merged, p.unmerged)
}

pub fn analyze_reads(req: &AmpliconRequest, reads: &[Fq], merged: usize, unmerged: usize) -> Result<AmpliconResult, String> {
    let rf = clean_dna(&req.reference).into_bytes();
    if rf.len() < 40 { return Err("The reference amplicon must be at least 40 bases.".into()) }
    let mut warnings = vec![];
    // cut site
    let cut = if let Some(c) = req.cut_site { if c == 0 || c >= rf.len() { return Err("The cut site is outside the amplicon.".into()) } c } else if let Some(g) = req.guide.as_deref().map(clean_dna).filter(|g| !g.is_empty()) {
        let rs = String::from_utf8_lossy(&rf).to_string();
        if let Some(p) = rs.find(&g) { p + g.len() - req.cut_from_pam }
        else if let Some(p) = rs.find(&rc(&g)) { p + req.cut_from_pam }
        else { return Err("The guide was not found in the reference amplicon (either strand); give --cut-site instead.".into()) }
    } else { return Err("Give a guide, or a cut site.".into()) };
    let (lo, hi) = (cut.saturating_sub(req.window), (cut + req.window).min(rf.len()));
    let idx = Index::new(&rf);
    // donor
    let donor_rf = req.donor.as_deref().map(clean_dna).filter(|d| !d.is_empty()).map(|d| d.into_bytes());
    struct Donor { idx: Index, cut: usize, lo: usize, hi: usize }
    let donor = match &donor_rf {
        None => None,
        Some(d) => {
            if d == &rf { return Err("The donor is the same as the reference.".into()) }
            let band = (d.len() as i64 - rf.len() as i64).unsigned_abs() as usize + 20;
            let a = idx.align(d, band.max(40)).ok_or("The donor could not be aligned to the reference amplicon.")?;
            // donor coordinates of the cut and of the edit
            let (mut rp, mut dp) = (a.ref_start, 0usize);
            let (mut cut_d, mut first, mut last) = (None, usize::MAX, 0usize);
            for &o in &a.ops {
                if rp == cut && cut_d.is_none() && o != b'I' { cut_d = Some(dp) }
                match o { b'=' => { rp += 1; dp += 1 } b'X' => { first = first.min(dp); last = last.max(dp + 1); rp += 1; dp += 1 } b'D' => { first = first.min(dp); last = last.max(dp); rp += 1 } _ => { first = first.min(dp); last = last.max(dp + 1); dp += 1 } }
            }
            let cut_d = cut_d.unwrap_or(dp);
            if first == usize::MAX { return Err("The donor does not differ from the reference.".into()) }
            let (dlo, dhi) = ((cut_d.saturating_sub(req.window)).min(first), (cut_d + req.window).max(last).min(d.len()));
            Some(Donor { idx: Index::new(d), cut: cut_d, lo: dlo, hi: dhi })
        }
    };
    // unique reads
    let mut uniq: HashMap<Vec<u8>, usize> = HashMap::new();
    let (mut low_q, mut n_reads) = (0, 0);
    for r in reads {
        n_reads += 1;
        if req.min_avg_quality > 0.0 && !r.qual.is_empty() && (r.qual.iter().map(|&q| q as f64).sum::<f64>() / r.qual.len() as f64) < req.min_avg_quality { low_q += 1; continue }
        *uniq.entry(r.seq.clone()).or_default() += 1;
    }
    let mut counts = Counts::default();
    let (mut unaligned, mut not_span, mut quantified) = (0usize, 0usize, 0usize);
    let mut allele_map: HashMap<(String, String), (String, String, usize)> = HashMap::new(); // key (class, window seq) -> (reference window, events, n)
    let mut sizes: BTreeMap<i32, usize> = BTreeMap::new();
    let mut pos = vec![PositionRow::default(); rf.len()];
    for (i, p) in pos.iter_mut().enumerate() { p.position = i + 1; p.reference = (rf[i] as char).to_string() }
    let (dlo, dhi) = (cut.saturating_sub(req.display_radius), (cut + req.display_radius).min(rf.len()));
    let ref_disp = String::from_utf8_lossy(&rf[dlo..dhi]).to_string();
    let band = 40usize.max(donor.as_ref().map_or(0, |d| (d.idx.rf.len() as i64 - rf.len() as i64).unsigned_abs() as usize + 20));
    let mut sorted: Vec<(&Vec<u8>, &usize)> = uniq.iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (seq, &n) in sorted {
        let Some(a) = idx.align(seq, band) else { unaligned += n; continue };
        let cols = a.ops.len().max(1);
        if (a.matches as f64) / (cols as f64) < req.min_identity { unaligned += n; continue }
        // donor comparison
        let mut use_donor: Option<Aln> = None;
        if let Some(d) = &donor { if let Some(da) = d.idx.align(seq, band) { if da.score > a.score { use_donor = Some(da) } } }
        let (class, evs, win_s, ref_w, ev_txt): (String, Vec<Ev>, String, String, String);
        if let (Some(da), Some(d)) = (&use_donor, &donor) {
            if da.ref_start > d.lo || da.ref_end < d.hi { not_span += n; continue }
            let e: Vec<Ev> = events(da).into_iter().filter(|e| in_window(e, d.lo, d.hi)).collect();
            let c = if e.is_empty() { counts.hdr += n; "HDR" } else { counts.mixed_hdr_nhej += n; "Mixed HDR+NHEJ" };
            let (a0, a1) = (d.cut.saturating_sub(req.display_radius), (d.cut + req.display_radius).min(d.idx.rf.len()));
            class = c.into(); win_s = window_string(da, a0, a1); ref_w = String::from_utf8_lossy(&d.idx.rf[a0..a1]).to_string(); ev_txt = e.iter().map(describe).collect::<Vec<_>>().join(";"); evs = e;
            quantified += n;
            let _ = &evs;
        } else {
            if a.ref_start > lo || a.ref_end < hi { not_span += n; continue }
            quantified += n;
            // per-position profile
            let (mut rp, mut qp) = (a.ref_start, 0usize);
            for &o in &a.ops {
                match o {
                    b'=' | b'X' => { let p = &mut pos[rp]; p.coverage += n; match a.read[qp] { b'A' => p.a += n, b'C' => p.c += n, b'G' => p.g += n, b'T' => p.t += n, _ => {} } rp += 1; qp += 1 }
                    b'D' => { let p = &mut pos[rp]; p.coverage += n; p.deletions += n; rp += 1 }
                    _ => { if rp > 0 { pos[rp - 1].insertions_after += n } qp += 1 }
                }
            }
            let e: Vec<Ev> = events(&a).into_iter().filter(|e| in_window(e, lo, hi)).collect();
            let ins: usize = e.iter().map(|e| if let Ev::Ins(_, l) = e { *l } else { 0 }).sum();
            let del: usize = e.iter().map(|e| if let Ev::Del(a, b) = e { b - a } else { 0 }).sum();
            let has_i = e.iter().any(|e| matches!(e, Ev::Ins(..)));
            let has_d = e.iter().any(|e| matches!(e, Ev::Del(..)));
            let c = if e.is_empty() { counts.unmodified += n; "Unmodified" }
                else if has_i || has_d {
                    counts.indel += n;
                    if has_i && has_d { counts.insertion_and_deletion += n } else if has_i { counts.insertion_only += n } else { counts.deletion_only += n }
                    let net = ins as i32 - del as i32;
                    if net % 3 != 0 { counts.frameshift += n }
                    *sizes.entry(net).or_default() += n;
                    "Indel"
                } else { counts.substitution_only += n; "Substitution only" };
            class = c.into(); win_s = window_string(&a, dlo, dhi); ref_w = ref_disp.clone(); ev_txt = e.iter().map(describe).collect::<Vec<_>>().join(";"); evs = e;
            let _ = &evs;
        }
        let ent = allele_map.entry((class.clone(), win_s.clone())).or_insert((ref_w, ev_txt, 0));
        ent.2 += n;
    }
    let q = quantified.max(1) as f64;
    let pct = |x: usize| round(100.0 * x as f64 / q, 2);
    let mut alleles: Vec<AlleleRow> = allele_map.into_iter().map(|((class, ws), (rw, ev, n))| AlleleRow { class, window_sequence: ws, reference_window: rw, events: ev, reads: n, percent: pct(n) }).collect();
    alleles.sort_by(|a, b| b.reads.cmp(&a.reads).then(a.window_sequence.cmp(&b.window_sequence)));
    alleles.truncate(50);
    if quantified < 100 { warnings.push(format!("Only {quantified} reads could be quantified; percentages from so few reads are rough.")) }
    if unaligned * 5 > n_reads.max(1) { warnings.push(format!("{unaligned} of {n_reads} reads did not align to the amplicon: check the reference and the read orientation.")) }
    if unmerged > 0 { warnings.push(format!("{unmerged} pairs did not overlap and were analysed as two reads each.")) }
    warnings.push("Events outside the quantification window are ignored; indels in repeats are placed by the aligner, not left-aligned.".into());
    Ok(AmpliconResult {
        reads_in: n_reads, merged_pairs: merged, unmerged_pairs: unmerged, low_quality: low_q, unaligned, not_spanning_window: not_span, quantified,
        unmodified_pct: pct(counts.unmodified), indel_pct: pct(counts.indel), substitution_only_pct: pct(counts.substitution_only), hdr_pct: pct(counts.hdr), mixed_pct: pct(counts.mixed_hdr_nhej),
        frameshift_pct_of_indels: if counts.indel > 0 { round(100.0 * counts.frameshift as f64 / counts.indel as f64, 2) } else { 0.0 },
        counts, cut_site: cut, window: (lo, hi), alleles, indel_sizes: sizes.into_iter().collect(), positions: pos, warnings,
    })
}

// ───────────── output ─────────────

fn csv_cell(s: &str) -> String { if s.contains(',') || s.contains('"') || s.contains('\n') { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() } }

pub fn alleles_csv(r: &AmpliconResult) -> String {
    let mut s = String::from("rank,class,window_sequence,reference_window,events,reads,percent\n");
    for (i, a) in r.alleles.iter().enumerate() { s += &format!("{},{},{},{},{},{},{}\n", i + 1, csv_cell(&a.class), a.window_sequence, a.reference_window, csv_cell(&a.events), a.reads, a.percent) }
    s
}
pub fn positions_csv(r: &AmpliconResult) -> String {
    let mut s = String::from("position,reference,coverage,A,C,G,T,deletions,insertions_after\n");
    for p in &r.positions { s += &format!("{},{},{},{},{},{},{},{},{}\n", p.position, p.reference, p.coverage, p.a, p.c, p.g, p.t, p.deletions, p.insertions_after) }
    s
}
pub fn indel_sizes_csv(r: &AmpliconResult) -> String {
    let mut s = String::from("net_size,reads,percent_of_quantified\n");
    for (z, n) in &r.indel_sizes { s += &format!("{z},{n},{:.2}\n", 100.0 * *n as f64 / r.quantified.max(1) as f64) }
    s
}
pub fn summary_text(r: &AmpliconResult) -> String {
    let c = &r.counts;
    let mut s = format!("Reads in: {} ({} pairs merged, {} unmerged)\nLow quality: {}   Did not align: {}   Not spanning the window: {}\nQuantified: {}\n\n", r.reads_in, r.merged_pairs, r.unmerged_pairs, r.low_quality, r.unaligned, r.not_spanning_window, r.quantified);
    s += &format!("Cut site: between bases {} and {}; window {}-{}\n", r.cut_site, r.cut_site + 1, r.window.0 + 1, r.window.1);
    s += &format!("Unmodified          {:>8}  {:>6.2}%\nIndel (NHEJ)        {:>8}  {:>6.2}%   (insertion {}, deletion {}, both {}; frameshift {:.1}% of indels)\nSubstitution only   {:>8}  {:>6.2}%\nHDR                 {:>8}  {:>6.2}%\nMixed HDR + NHEJ    {:>8}  {:>6.2}%\n", c.unmodified, r.unmodified_pct, c.indel, r.indel_pct, c.insertion_only, c.deletion_only, c.insertion_and_deletion, r.frameshift_pct_of_indels, c.substitution_only, r.substitution_only_pct, c.hdr, r.hdr_pct, c.mixed_hdr_nhej, r.mixed_pct);
    for w in &r.warnings { s += &format!("Note: {w}\n") }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    // SYNTHETIC: a made-up 200 bp amplicon and made-up reads.
    fn amp() -> String { let mut s = 11u64; (0..200).map(|_| { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); b"ACGT"[((s >> 33) % 4) as usize] as char }).collect() }
    fn rd(s: &str) -> Fq { Fq { seq: s.bytes().collect(), qual: vec![35; s.len()] } }
    fn req(a: &str) -> AmpliconRequest { AmpliconRequest { reference: a.into(), cut_site: Some(100), ..Default::default() } }
    fn mutate(a: &str, kind: &str) -> String { match kind { "del3" => format!("{}{}", &a[..98], &a[101..]), "ins1" => format!("{}T{}", &a[..100], &a[100..]), "sub" => { let c = if &a[100..101] == "A" { "C" } else { "A" }; format!("{}{}{}", &a[..100], c, &a[101..]) } "far" => { let c = if &a[20..21] == "A" { "C" } else { "A" }; format!("{}{}{}", &a[..20], c, &a[21..]) } _ => a.to_string() } }
    #[test]
    fn classifies_a_known_pool() {
        let a = amp();
        let mut reads = vec![];
        for (k, n) in [("wt", 50), ("del3", 20), ("ins1", 15), ("sub", 10), ("far", 5)] { for _ in 0..n { reads.push(rd(&mutate(&a, k))) } }
        let r = analyze_reads(&req(&a), &reads, 0, 0).unwrap();
        assert_eq!(r.quantified, 100);
        assert_eq!(r.counts.unmodified, 55, "{:?}", r.counts); // wt + a substitution 80 bases from the cut
        assert_eq!(r.counts.indel, 35);
        assert_eq!(r.counts.deletion_only, 20);
        assert_eq!(r.counts.insertion_only, 15);
        assert_eq!(r.counts.substitution_only, 10);
        assert_eq!(r.counts.frameshift, 15); // +1 only; -3 is in frame
        assert!(r.indel_sizes.contains(&(-3, 20)) && r.indel_sizes.contains(&(1, 15)));
        assert!(alleles_csv(&r).lines().count() > 3 && positions_csv(&r).lines().count() == 201);
    }
    #[test]
    fn reverse_reads_and_clipped_ends_align() {
        let a = amp();
        let reads: Vec<Fq> = vec![rd(&rc(&a[10..190])), rd(&format!("GGGGGGGG{}", &a[0..150])), rd(&mutate(&a, "del3")[30..170])];
        let r = analyze_reads(&req(&a), &reads, 0, 0).unwrap();
        assert_eq!(r.counts.unmodified, 2, "{:?} unaligned {}", r.counts, r.unaligned);
        assert_eq!(r.counts.deletion_only, 1);
    }
    #[test]
    fn hdr_vs_nhej_with_a_donor() {
        let a = amp();
        let donor = format!("{}GATC{}", &a[..100], &a[104..]); // 4-base substitution at the cut
        let mut reads = vec![];
        for _ in 0..30 { reads.push(rd(&donor)) }
        for _ in 0..10 { reads.push(rd(&mutate(&a, "del3"))) }
        for _ in 0..40 { reads.push(rd(&a)) }
        for _ in 0..5 { reads.push(rd(&format!("{}GATC{}", &a[..99], &a[104..]))) } // donor allele with a 1-base deletion beside the edit
        let mut q = req(&a); q.donor = Some(donor);
        let r = analyze_reads(&q, &reads, 0, 0).unwrap();
        assert_eq!((r.counts.hdr, r.counts.indel, r.counts.unmodified), (30, 10, 40), "{:?}", r.counts);
        assert_eq!(r.counts.mixed_hdr_nhej, 5);
    }
    #[test]
    fn pairs_merge() {
        let a = amp();
        let r1 = rd(&a[40..140]);
        let r2 = rd(&rc(&a[90..190]));
        let m = merge_pair(&r1, &r2, 10).unwrap();
        assert_eq!(String::from_utf8(m.seq).unwrap(), a[40..190]);
        let far = rd(&rc(&a[150..199]));
        assert!(merge_pair(&r1, &far, 10).is_none());
    }
    #[test]
    fn guide_gives_the_cut_and_fastq_parses() {
        let a = amp();
        let q = AmpliconRequest { reference: a.clone(), guide: Some(a[80..100].into()), ..Default::default() };
        let fq = format!("@r1\n{}\n+\n{}\n", &a[..150], "I".repeat(150));
        let reads = parse_fastq(std::io::Cursor::new(fq), None).unwrap();
        let r = analyze_reads(&q, &reads, 0, 0).unwrap();
        assert_eq!(r.cut_site, 97);
        assert!(parse_fastq(std::io::Cursor::new("not fastq"), None).is_err());
    }
}
