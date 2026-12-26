//! Reads a BAM file (BGZF blocks holding the BAM records) and summarises the reads that fall on one reference: coverage, base counts for
//! variant calling, and a sample of reads for the pileup. Port of `main:electron/bam.js` and `main:electron/bam-worker.js`. Inflate is `flate2` with the
//! pure-Rust miniz_oxide backend.
//!
//! A read is used when it is mapped and is not secondary, supplementary or a duplicate. Coverage counts the reference positions a read's
//! M / = / X cigar operations lie on (deleted bases are not covered). A base counts towards a variant only when its quality is at least `min_bq`.
//! A sampled read is `{ pos, end, reverse, mapq, cigar, mismatches: [[refPos, base]], insertions: [refPos] }`, 0-based, `end` exclusive.
//!
//! The JS file has no index (.bai) reading or region query, only `reg2bin`; the same is true here.

use flate2::read::DeflateDecoder;
use serde_json::{json, Value};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub const MAX_REF: i64 = 2_000_000;
const CIGAR_OPS: &[u8] = b"MIDNSHP=X";
const SEQ_CODES: &[u8] = b"=ACMGRSVTWYHKDBN";
const SKIP_FLAGS: u16 = 0x4 | 0x100 | 0x400 | 0x800;
const MAX_RECORD: i64 = 64 * 1024 * 1024;
const CHUNK: usize = 4 << 20;
const MAX_BLOCK_OUT: usize = 1 << 20;

const DAMAGED: &str = "This BAM file is damaged or cut short.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference { pub name: String, pub length: i32 }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub ref_id: i32,
    pub pos: i32,
    pub mapq: u8,
    pub flag: u16,
    /// (length, op) with op an index into `MIDNSHP=X`.
    pub cigar: Vec<(u32, u8)>,
    pub seq: Vec<u8>,
    pub qual: Vec<u8>,
    pub name: String,
}

fn u16_at(b: &[u8], p: usize) -> Result<u16, String> { b.get(p..p + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| DAMAGED.to_string()) }
fn i32_at(b: &[u8], p: usize) -> Result<i32, String> { b.get(p..p + 4).map(|s| i32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| DAMAGED.to_string()) }
fn u32_at(b: &[u8], p: usize) -> Result<u32, String> { i32_at(b, p).map(|v| v as u32) }
fn latin1(b: &[u8]) -> String { b.iter().map(|&c| c as char).collect() }

/// Yields the uncompressed content of each BGZF block of a file, reading it in pieces.
struct Blocks<R: Read> { r: R, pending: Vec<u8>, off: usize, eof: bool }

impl<R: Read> Blocks<R> {
    fn new(r: R) -> Self { Blocks { r, pending: Vec::new(), off: 0, eof: false } }
    fn more(&mut self) -> Result<(), String> {
        if self.off > 0 { self.pending.drain(..self.off); self.off = 0; }
        let mut b = vec![0u8; CHUNK];
        let n = self.r.read(&mut b).map_err(|e| e.to_string())?;
        if n == 0 { self.eof = true } else { self.pending.extend_from_slice(&b[..n]) }
        Ok(())
    }
    fn avail(&self) -> usize { self.pending.len() - self.off }

    fn next_block(&mut self) -> Result<Option<Vec<u8>>, String> {
        loop {
            while self.avail() < 18 && !self.eof { self.more()? }
            if self.avail() == 0 { return Ok(None) }
            let p = &self.pending[self.off..];
            if p.len() < 18 || p[0] != 31 || p[1] != 139 { return Err("This is not a BAM file (it is not BGZF compressed).".into()) }
            let xlen = u16_at(p, 10)? as usize;
            let mut size: i64 = -1;
            let mut q = 12usize;
            while q + 4 <= 12 + xlen {
                let slen = u16_at(p, q + 2)? as usize;
                if p.get(q) == Some(&66) && p.get(q + 1) == Some(&67) { size = u16_at(p, q + 4)? as i64 + 1 }
                q += 4 + slen;
            }
            if size < 0 { return Err("This is not a BAM file (no BGZF block size).".into()) }
            let size = size as usize;
            while self.avail() < size && !self.eof { self.more()? }
            let p = &self.pending[self.off..];
            if p.len() < size { return Err("The BAM file ends in the middle of a block.".into()) }
            if size < 8 || size - 8 < 12 + xlen { return Err(DAMAGED.into()) }
            let mut out = Vec::new();
            let n = DeflateDecoder::new(&p[12 + xlen..size - 8]).take(MAX_BLOCK_OUT as u64 + 1).read_to_end(&mut out)
                .map_err(|_| "This BAM file is damaged (a block could not be decompressed).".to_string())?;
            if n > MAX_BLOCK_OUT { return Err(DAMAGED.into()) }
            self.off += size;
            if !out.is_empty() { return Ok(Some(out)) }
        }
    }
}

/// What a callback says: carry on, or stop reading.
pub type Flow = Result<bool, String>;

/// Reads records from the decompressed stream. `on_header(refs)` is called once; `on_record(rec)` for each record. Return `Ok(false)` to stop early.
pub fn scan(path: &Path, on_header: &mut dyn FnMut(&[Reference]) -> Flow, on_record: &mut dyn FnMut(&Record) -> Flow) -> Result<(), String> {
    scan_cancellable(path, &AtomicBool::new(false), on_header, on_record)
}

pub fn scan_cancellable(path: &Path, cancel: &AtomicBool, on_header: &mut dyn FnMut(&[Reference]) -> Flow, on_record: &mut dyn FnMut(&Record) -> Flow) -> Result<(), String> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    let mut blocks = Blocks::new(f);
    let mut data: Vec<u8> = Vec::new();
    let mut off = 0usize;
    let mut have_header = false;
    while let Some(block) = blocks.next_block()? {
        if cancel.load(Ordering::Relaxed) { return Err("Cancelled.".into()) }
        if off < data.len() { data.drain(..off); data.extend_from_slice(&block); } else { data = block; }
        off = 0;
        loop {
            if !have_header {
                if data.len() - off < 12 { break }
                if &data[off..off + 4] != b"BAM\x01" { return Err("This is not a BAM file.".into()) }
                let l_text = i32_at(&data, off + 4)? as i64;
                if !(0..=MAX_RECORD).contains(&l_text) { return Err("This BAM file is damaged (the header is an impossible size).".into()) }
                if ((data.len() - off) as i64) < 12 + l_text { break }
                let mut p = off + 8 + l_text as usize;
                let n_ref = i32_at(&data, p)? as i64; p += 4;
                if !(0..=1_000_000).contains(&n_ref) { return Err("This BAM file is damaged (too many reference sequences).".into()) }
                let mut refs = Vec::new();
                let mut ok = true;
                for _ in 0..n_ref {
                    if data.len() - p < 4 { ok = false; break }
                    let ln = i32_at(&data, p)? as i64;
                    if !(1..=65536).contains(&ln) { return Err("This BAM file is damaged (a reference name has an impossible length).".into()) }
                    let ln = ln as usize;
                    if data.len() - p < 8 + ln { ok = false; break }
                    refs.push(Reference { name: latin1(&data[p + 4..p + 4 + ln - 1]), length: i32_at(&data, p + 4 + ln)? });
                    p += 8 + ln;
                }
                if !ok { break }
                off = p; have_header = true;
                if !on_header(&refs)? { return Ok(()) }
            } else {
                if data.len() - off < 4 { break }
                let size = i32_at(&data, off)? as i64;
                if !(33..=MAX_RECORD).contains(&size) { return Err("This BAM file is damaged (a read has an impossible size).".into()) }
                if ((data.len() - off) as i64) < 4 + size { break }
                let size = size as usize;
                let b = off + 4;
                let l_name = data[b + 8] as usize;
                let n_cig = u16_at(&data, b + 12)? as usize;
                let l_seq = i32_at(&data, b + 16)? as i64;
                if l_seq < 0 || (32 + l_name + n_cig * 4) as i64 + ((l_seq + 1) >> 1) + l_seq > size as i64 { return Err("This BAM file is damaged (a read is longer than its record).".into()) }
                let l_seq = l_seq as usize;
                let mut p = b + 32 + l_name;
                let mut cigar = Vec::with_capacity(n_cig);
                for _ in 0..n_cig { let v = u32_at(&data, p)?; cigar.push((v >> 4, (v & 15) as u8)); p += 4; }
                let mut seq = Vec::with_capacity(l_seq);
                for i in 0..l_seq {
                    let c = data[p + (i >> 1)];
                    seq.push(SEQ_CODES[(if i & 1 == 1 { c & 15 } else { c >> 4 }) as usize]);
                }
                p += (l_seq + 1) >> 1;
                let qual = data[p..p + l_seq].to_vec();
                let name = if l_name == 0 { String::new() } else { latin1(&data[b + 32..b + 32 + l_name - 1]) };
                let rec = Record { ref_id: i32_at(&data, b)?, pos: i32_at(&data, b + 4)?, mapq: data[b + 9], flag: u16_at(&data, b + 14)?, cigar, seq, qual, name };
                off += 4 + size;
                if !on_record(&rec)? { return Ok(()) }
            }
        }
    }
    if !have_header { return Err("This is not a BAM file.".into()) }
    Ok(())
}

pub fn header(path: &Path) -> Result<Vec<Reference>, String> {
    let mut references = None;
    scan(path, &mut |refs| { references = Some(refs.to_vec()); Ok(false) }, &mut |_| Ok(false))?;
    Ok(references.unwrap_or_default())
}

/// A small deterministic generator, so the same file always gives the same sample of reads.
struct Rng(u32);
impl Rng { fn next(&mut self) -> f64 { self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223); self.0 as f64 / 4294967296.0 } }

#[derive(Debug, Clone)]
pub struct Options {
    pub ref_seq: Option<String>,
    pub ref_index: Option<i64>,
    pub ref_name: Option<String>,
    pub min_bq: f64,
    pub max_reads: usize,
    pub min_var_freq: f64,
    pub min_var_reads: f64,
    pub min_var_depth: f64,
}

impl Default for Options {
    fn default() -> Self { Options { ref_seq: None, ref_index: None, ref_name: None, min_bq: 20.0, max_reads: 6000, min_var_freq: 0.05, min_var_reads: 2.0, min_var_depth: 10.0 } }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SampledRead { pub pos: i32, pub end: i64, pub reverse: bool, pub mapq: u8, pub cigar: String, pub mismatches: Vec<(i64, char)>, pub insertions: Vec<i64> }

#[derive(Debug, Clone, PartialEq)]
pub struct Variant { pub pos: usize, pub kind: &'static str, pub ref_base: Option<char>, pub alt: &'static str, pub count: i32, pub depth: i32, pub frequency: f64 }

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub references: Vec<Reference>,
    pub ref_index: usize,
    pub name: String,
    pub length: usize,
    pub reads: u64,
    pub used: u64,
    pub coverage: Vec<i32>,
    pub variants: Vec<Variant>,
    pub sample: Vec<SampledRead>,
}

impl Analysis {
    /// The JSON shape the JS returned (coverage as an array).
    pub fn to_json(&self) -> Value {
        let refs: Vec<Value> = self.references.iter().map(|r| json!({ "name": r.name, "length": r.length })).collect();
        let variants: Vec<Value> = self.variants.iter().map(|v| {
            let mut m = serde_json::Map::new();
            m.insert("pos".into(), json!(v.pos)); m.insert("type".into(), json!(v.kind));
            match v.ref_base { Some(c) => { m.insert("ref".into(), json!(c.to_string())); } None => { if v.kind != "SNV" { m.insert("ref".into(), json!("")); } } }
            m.insert("alt".into(), json!(v.alt)); m.insert("count".into(), json!(v.count)); m.insert("depth".into(), json!(v.depth)); m.insert("frequency".into(), json!(v.frequency));
            Value::Object(m)
        }).collect();
        let sample: Vec<Value> = self.sample.iter().map(|s| json!({
            "pos": s.pos, "end": s.end, "reverse": s.reverse, "mapq": s.mapq, "cigar": s.cigar,
            "mismatches": s.mismatches.iter().map(|(p, c)| json!([p, c.to_string()])).collect::<Vec<_>>(), "insertions": s.insertions,
        })).collect();
        json!({ "references": refs, "refIndex": self.ref_index, "name": self.name, "length": self.length, "reads": self.reads, "used": self.used, "coverage": self.coverage, "variants": variants, "sample": sample })
    }
}

fn en_us(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(',') } out.push(c); }
    if n < 0 { format!("-{out}") } else { out }
}

pub fn analyze(path: &Path, opts: &Options) -> Result<Analysis, String> { analyze_cancellable(path, opts, &AtomicBool::new(false)) }

#[derive(Default)]
struct State {
    references: Vec<Reference>,
    target: i64,
    length: usize,
    coverage: Vec<i32>, counts: Vec<i32>, dels: Vec<i32>, inss: Vec<i32>,
    reads: u64, used: u64, kept: u64,
    sample: Vec<SampledRead>,
}

pub fn analyze_cancellable(path: &Path, o: &Options, cancel: &AtomicBool) -> Result<Analysis, String> {
    let ref_seq: Option<Vec<u8>> = o.ref_seq.as_ref().map(|s| s.to_ascii_uppercase().into_bytes());
    let st = std::cell::RefCell::new(State { target: -1, ..Default::default() });
    let rand = std::cell::RefCell::new(Rng(12345));
    let base_idx = |c: u8| match c { b'A' => Some(0usize), b'C' => Some(1), b'G' => Some(2), b'T' => Some(3), _ => None };

    scan_cancellable(path, cancel, &mut |refs| {
        let mut s = st.borrow_mut();
        s.references = refs.to_vec();
        if let Some(i) = o.ref_index { if i >= 0 && (i as usize) < refs.len() { s.target = i } }
        if s.target < 0 { if let Some(n) = &o.ref_name { if !n.is_empty() { s.target = refs.iter().position(|r| &r.name == n).map(|i| i as i64).unwrap_or(-1) } } }
        if s.target < 0 { if let Some(q) = &ref_seq { s.target = refs.iter().position(|r| r.length as usize == q.len()).map(|i| i as i64).unwrap_or(-1) } }
        if s.target < 0 { s.target = 0 }
        if refs.is_empty() { return Err("This BAM file has no reference sequences.".into()) }
        let r = &refs[s.target as usize];
        s.length = r.length.max(0) as usize;
        if r.length as i64 > MAX_REF {
            return Err(format!("The reference \"{}\" is {} bp. CloneBio's BAM view is made for plasmid-sized references (up to 2 Mbp).", r.name, en_us(r.length as i64)));
        }
        let n = s.length;
        s.coverage = vec![0; n]; s.counts = vec![0; n * 5]; s.dels = vec![0; n]; s.inss = vec![0; n + 1];
        Ok(true)
    }, &mut |rec| {
        let mut sb = st.borrow_mut();
        let s = &mut *sb;
        if rec.ref_id as i64 != s.target { return Ok(true) }
        s.reads += 1;
        if rec.flag & SKIP_FLAGS != 0 { return Ok(true) }
        s.used += 1;
        let len_i = s.length as i64;
        let (mut rf, mut q) = (rec.pos as i64, 0usize);
        let mut mismatches: Vec<(i64, char)> = vec![];
        let mut insertions: Vec<i64> = vec![];
        for &(l, op) in &rec.cigar {
            let l = l as i64;
            let c = CIGAR_OPS.get(op as usize).copied().unwrap_or(0);
            match c {
                b'M' | b'=' | b'X' => {
                    for i in 0..l {
                        let rp = rf + i;
                        if rp < 0 || rp >= len_i { continue }
                        let rp = rp as usize;
                        s.coverage[rp] += 1;
                        let qi = q + i as usize;
                        let base = rec.seq.get(qi).copied();
                        if rec.qual.get(qi).map(|&x| x as f64 >= o.min_bq).unwrap_or(false) {
                            let k = base.and_then(base_idx);
                            s.counts[rp * 5 + k.unwrap_or(4)] += 1;
                            if let (Some(rs), Some(_), Some(b)) = (&ref_seq, k, base) {
                                let r = rs.get(rp).copied();
                                if r != Some(b) && r != Some(b'N') { mismatches.push((rp as i64, b as char)) }
                            }
                        }
                    }
                    rf += l; q += l as usize;
                }
                b'I' => { insertions.push(rf); if rf >= 0 && rf <= len_i { s.inss[rf as usize] += 1 } q += l as usize; }
                b'S' => q += l as usize,
                b'D' => { for i in 0..l { if rf + i >= 0 && rf + i < len_i { s.dels[(rf + i) as usize] += 1 } } rf += l; }
                b'N' => rf += l,
                _ => {}
            }
        }
        // keep a fair sample of at most max_reads reads (reservoir sampling)
        let entry = || SampledRead {
            pos: rec.pos, end: rf, reverse: rec.flag & 16 != 0, mapq: rec.mapq,
            cigar: rec.cigar.iter().map(|&(l, op)| format!("{l}{}", CIGAR_OPS.get(op as usize).map(|&c| c as char).unwrap_or('?'))).collect(),
            mismatches: mismatches.clone(), insertions: insertions.clone(),
        };
        s.kept += 1;
        if s.sample.len() < o.max_reads { s.sample.push(entry()) } else {
            let j = (rand.borrow_mut().next() * s.kept as f64).floor() as usize;
            if j < o.max_reads { s.sample[j] = entry() }
        }
        Ok(true)
    })?;
    let State { references, target, length, coverage, counts, dels, inss, reads, used, sample, .. } = st.into_inner();

    let mut variants: Vec<Variant> = vec![];
    for p in 0..length {
        let depth = coverage[p];
        if (depth as f64) < o.min_var_depth { continue }
        let total: i32 = counts[p * 5..p * 5 + 4].iter().sum();
        if let (Some(rs), true) = (&ref_seq, total != 0) {
            for k in 0..4 {
                let base = b"ACGT"[k];
                let c = counts[p * 5 + k];
                if Some(base) != rs.get(p).copied() && c as f64 >= o.min_var_reads && c as f64 / total as f64 >= o.min_var_freq {
                    variants.push(Variant { pos: p, kind: "SNV", ref_base: rs.get(p).map(|&b| b as char), alt: ["A", "C", "G", "T"][k], count: c, depth: total, frequency: c as f64 / total as f64 });
                }
            }
        }
        if dels[p] as f64 >= o.min_var_reads && dels[p] as f64 / (depth + dels[p]) as f64 >= o.min_var_freq {
            variants.push(Variant { pos: p, kind: "deletion", ref_base: ref_seq.as_ref().and_then(|r| r.get(p)).map(|&b| b as char), alt: "-", count: dels[p], depth: depth + dels[p], frequency: dels[p] as f64 / (depth + dels[p]) as f64 });
        }
    }
    // insertions: extra bases between position p - 1 and p, in enough of the reads covering that place
    for p in 1..length {
        let depth = coverage[p - 1].max(coverage[p]);
        if depth as f64 >= o.min_var_depth && inss[p] as f64 >= o.min_var_reads && inss[p] as f64 / depth as f64 >= o.min_var_freq {
            variants.push(Variant { pos: p, kind: "insertion", ref_base: None, alt: "+", count: inss[p], depth, frequency: inss[p] as f64 / depth as f64 });
        }
    }
    variants.sort_by_key(|v| v.pos);
    let name = references[target as usize].name.clone();
    Ok(Analysis { references, ref_index: target as usize, name, length, reads, used, coverage, variants, sample })
}

/// The BAM bin of the interval [beg, end) (0-based, half open): the smallest bin of the binning scheme that holds it.
/// Source: SAM/BAM Format Specification Working Group, "Sequence Alignment/Map Format Specification", section 5.3 (reg2bin); Li H et al. (2009) Bioinformatics 25:2078-2079.
pub fn reg2bin(beg: i32, end: i32) -> i32 {
    let end = end - 1;
    if beg >> 14 == end >> 14 { return ((1 << 15) - 1) / 7 + (beg >> 14) }
    if beg >> 17 == end >> 17 { return ((1 << 12) - 1) / 7 + (beg >> 17) }
    if beg >> 20 == end >> 20 { return ((1 << 9) - 1) / 7 + (beg >> 20) }
    if beg >> 23 == end >> 23 { return ((1 << 6) - 1) / 7 + (beg >> 23) }
    if beg >> 26 == end >> 26 { return 1 /* ((1 << 3) - 1) / 7 */ + (beg >> 26) }
    0
}

// --- the worker: reading off the calling thread, with a time limit (bam-worker.js plus the timer in main.js) ---

#[derive(Debug, Clone)]
pub enum Job { Header, Analyze(Options) }

#[derive(Debug, Clone, PartialEq)]
pub enum Work { Header(Vec<Reference>), Analysis(Box<Analysis>) }

/// Runs a header read or an analysis on its own thread. If it takes longer than `limit` the read is told to stop and an error comes back.
pub fn work(path: &Path, job: Job, limit: std::time::Duration) -> Result<Work, String> {
    use std::sync::{mpsc, Arc};
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let (p, c) = (path.to_path_buf(), cancel.clone());
    std::thread::spawn(move || {
        let r = match job {
            Job::Header => header(&p).map(Work::Header),
            Job::Analyze(o) => analyze_cancellable(&p, &o, &c).map(|a| Work::Analysis(Box::new(a))),
        };
        let _ = tx.send(r);
    });
    match rx.recv_timeout(limit) {
        Ok(r) => r,
        Err(mpsc::RecvTimeoutError::Timeout) => { cancel.store(true, Ordering::Relaxed); Err("Reading the BAM file took too long and was stopped.".into()) }
        Err(_) => Err("Reading the BAM file stopped unexpectedly.".into()),
    }
}
