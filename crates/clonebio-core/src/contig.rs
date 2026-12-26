//! Sanger reads put together: a contig with a quality-weighted consensus, a verdict on whether reads match an expected plasmid,
//! and a plan for primers that close the gaps. Port of `main:app/js/core/contig.js`.
//!
//! Positions are 0-based; ranges are half-open; on a circular reference a range with `from > to` runs over the origin.
//! The column rule uses `ln`, `exp`, `powf` and `log10`, which may differ from the JS engine in the last digit; the parity test
//! allows a relative difference of 1e-9 on those numbers and nothing else.

use crate::align::{self, jsnum, Options};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const QCAP: f64 = 60.0;

fn modn(a: i64, n: i64) -> i64 { ((a % n) + n) % n }
fn is_base(c: char) -> bool { matches!(c, 'A' | 'C' | 'G' | 'T') }
fn rc(s: &str) -> String { crate::dna::reverse_complement(s) }

// ── one column ──

/// One read's call in a column.
#[derive(Clone, Copy, Debug)]
pub struct Call { pub base: char, pub q: f64 }

/// The consensus of one column: the base, its quality, and the posterior of every possible truth.
#[derive(Clone, Debug)]
pub struct Cons { pub base: char, pub q: f64, pub posterior: Vec<(char, f64)> }

pub fn consensus_call(calls: &[Call]) -> Cons {
    let usable: Vec<&Call> = calls.iter().filter(|c| (is_base(c.base) || c.base == '-') && c.q >= 0.0).collect();
    if usable.is_empty() { return Cons { base: 'N', q: 0.0, posterior: Vec::new() } }
    let mut symbols: Vec<char> = vec!['A', 'C', 'G', 'T'];
    if usable.iter().any(|c| c.base == '-') { symbols.push('-') }
    let alt = (symbols.len() - 1) as f64;
    let mut log_l: Vec<f64> = Vec::new();
    for &t in &symbols {
        let mut l = 0.0;
        for c in &usable {
            let e = f64::max(1e-6, 10f64.powf(-c.q / 10.0));
            l += (if c.base == t { 1.0 - e } else { e / alt }).ln();
        }
        log_l.push(l);
    }
    let top = log_l.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let mut sum = 0.0;
    let mut p: Vec<f64> = Vec::new();
    for l in &log_l { let v = (l - top).exp(); sum += v; p.push(v) }
    let mut best = 0usize;
    for i in 0..symbols.len() {
        p[i] /= sum;
        if p[i] > p[best] + 1e-12 { best = i }
    }
    let err = f64::max(1.0 - p[best], 10f64.powf(-QCAP / 10.0));
    Cons { base: symbols[best], q: f64::min(QCAP, -10.0 * err.log10()), posterior: symbols.into_iter().zip(p).collect() }
}

// ── placing a read on a string, either strand ──

/// A read as the caller gives it.
#[derive(Clone, Debug, Default)]
pub struct ReadIn { pub name: Option<String>, pub bases: Option<String>, pub quality: Vec<f64> }

pub struct Placed {
    pub reversed: bool,
    pub bases: Vec<char>,
    pub quality: Vec<f64>,
    pub map: Vec<i64>,
    pub deletions: Vec<i64>,
    pub insertions: Vec<(usize, i64)>,
    pub aligned: usize,
    pub matches: usize,
    pub identity: f64,
    pub score: f64,
    a: Vec<u8>,
    b: Vec<u8>,
}

/// Cleans a read's bases the way the JS does: upper case, and anything but A, C, G, T, N becomes N (once per UTF-16 unit).
fn clean_bases(s: &str) -> Vec<char> {
    let mut out = Vec::new();
    for ch in s.to_uppercase().chars() {
        if matches!(ch, 'A' | 'C' | 'G' | 'T' | 'N') { out.push(ch) } else { for _ in 0..ch.len_utf16() { out.push('N') } }
    }
    out
}

fn padded(q: &[f64], n: usize) -> Vec<f64> {
    let mut q = q.to_vec();
    while q.len() < n { q.push(0.0) }
    q.truncate(n);
    q
}

/// Returns the read as aligned (turned round when it fits the other strand) with, for each of its bases, the position it sits on
/// in the reference (-1 where it has no partner). On a circular reference the reference is extended past its end by the read's
/// length so a read can run over the origin. `None` when the read cannot be aligned.
pub fn place(ref_: &str, bases_in: &[char], quality_in: &[f64], circular: bool) -> Option<Placed> {
    let n = ref_.len() as i64;
    let read_s: String = bases_in.iter().collect();
    let target = if circular { format!("{}{}", ref_, &ref_[..std::cmp::min(ref_.len(), bases_in.len())]) } else { ref_.to_string() };
    let al = align::read_against_reference(&target, &read_s, &Options::overlap()).ok()?;
    let reversed = al.reversed == Some(true);
    let bases: Vec<char> = if reversed { rc(&read_s).chars().collect() } else { bases_in.to_vec() };
    let quality: Vec<f64> = if reversed { quality_in.iter().rev().cloned().collect() } else { quality_in.to_vec() };
    let (a, b) = (al.a.as_bytes().to_vec(), al.b.as_bytes().to_vec());
    let mut map = vec![-1i64; bases.len()];
    let (mut ri, mut ti) = (0usize, 0i64);
    let (mut first, mut last) = (-1i64, -1i64);
    let mut cols = 0usize;
    for i in 0..a.len() {
        let (x, y) = (a[i], b[i]);
        if x != b'-' && y != b'-' {
            if ri < map.len() { map[ri] = if circular { ti % n } else { ti } }
            if first < 0 { first = i as i64 }
            last = i as i64; cols += 1; ri += 1; ti += 1;
        } else if x == b'-' { ri += 1 } else { ti += 1 }
    }
    ri = 0; ti = 0;
    let (mut deletions, mut insertions) = (Vec::new(), Vec::new());
    for i in 0..a.len() {
        let (x, y) = (a[i], b[i]);
        let inside = (i as i64) > first && (i as i64) < last;
        if x != b'-' && y != b'-' { ri += 1; ti += 1 }
        else if x == b'-' {
            if inside { insertions.push((ri, if circular { modn(ti - 1, n) } else { ti - 1 })) }
            ri += 1;
        } else {
            if inside { deletions.push(if circular { ti % n } else { ti }) }
            ti += 1;
        }
    }
    let aligned = if al.aligned != 0 { al.aligned } else { cols };
    let identity = if aligned != 0 { al.matches as f64 / aligned as f64 } else { 0.0 };
    Some(Placed { reversed, bases, quality, map, deletions, insertions, aligned, matches: al.matches, identity, score: al.score, a, b })
}

// ── assembly ──

#[derive(Clone, Copy, Debug)]
pub struct AssembleOpts { pub min_overlap: f64, pub min_identity: f64, pub flag_q: f64, pub high_q: f64, pub weak_q: f64 }
impl Default for AssembleOpts {
    fn default() -> Self { AssembleOpts { min_overlap: 20.0, min_identity: 0.85, flag_q: 20.0, high_q: 30.0, weak_q: 20.0 } }
}

#[derive(Clone, Debug)]
struct Member { name: String, strand: char, length: usize }
#[derive(Clone, Copy, Debug)]
struct ColCall { read: usize, base: char, q: f64 }
#[derive(Clone, Debug, Default)]
struct Column { calls: Vec<ColCall> }
struct Ct { cols: Vec<Column>, members: Vec<Member> }
struct CleanRead { name: String, bases: Vec<char>, quality: Vec<f64>, index: usize }

#[derive(Clone, Debug, Serialize)]
pub struct FlagCall { pub read: String, pub base: String, pub q: f64 }

#[derive(Clone, Debug, Serialize)]
pub struct Flag {
    #[serde(rename = "type")]
    pub kind: String,
    pub severity: String,
    pub pos: usize,
    pub consensus: String,
    pub quality: f64,
    pub calls: Vec<FlagCall>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ContigRead { pub name: String, pub strand: String, pub length: usize, pub from: usize, pub to: usize }

#[derive(Clone, Debug, Serialize)]
pub struct Contig {
    pub consensus: String,
    pub quality: Vec<f64>,
    pub depth: Vec<usize>,
    pub strands: Vec<u8>,
    pub flags: Vec<Flag>,
    pub reads: Vec<ContigRead>,
    pub columns: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Assembly { pub contigs: Vec<Contig>, pub unplaced: Vec<String> }

fn add_read(ct: &mut Ct, r: &CleanRead) {
    ct.members.push(Member { name: r.name.clone(), strand: '+', length: r.bases.len() });
    let id = ct.members.len() - 1;
    for i in 0..r.bases.len() { ct.cols.push(Column { calls: vec![ColCall { read: id, base: r.bases[i], q: r.quality[i] }] }) }
}

/// The consensus as a plain string, and which column each of its letters sits in.
fn consensus_string(ct: &Ct) -> (String, Vec<usize>) {
    let (mut s, mut col_of) = (String::new(), Vec::new());
    for (i, c) in ct.cols.iter().enumerate() {
        let calls: Vec<Call> = c.calls.iter().map(|k| Call { base: k.base, q: k.q }).collect();
        let k = consensus_call(&calls);
        if k.base != '-' { s.push(k.base); col_of.push(i) }
    }
    (s, col_of)
}

fn merge_read(ct: &mut Ct, col_of: &[usize], r: &CleanRead, p: &Placed) {
    ct.members.push(Member { name: r.name.clone(), strand: if p.reversed { '-' } else { '+' }, length: r.bases.len() });
    let id = ct.members.len() - 1;
    let mut old: Vec<Column> = std::mem::take(&mut ct.cols);
    let mut out: Vec<Column> = Vec::new();
    let (mut old_ptr, mut ci, mut ri) = (0usize, 0usize, 0usize);
    let old_len = old.len();
    macro_rules! flush_to { ($k:expr) => { let k = $k; while old_ptr < k { out.push(std::mem::take(&mut old[old_ptr])); old_ptr += 1 } } }
    for i in 0..p.a.len() {
        let (x, y) = (p.a[i], p.b[i]);
        if x != b'-' && y != b'-' {
            let col = col_of[ci];
            flush_to!(col);
            let mut c = std::mem::take(&mut old[col]);
            c.calls.push(ColCall { read: id, base: p.bases[ri], q: p.quality[ri] });
            out.push(c); old_ptr = col + 1; ci += 1; ri += 1;
        } else if x == b'-' {
            flush_to!(if ci < col_of.len() { col_of[ci] } else { old_len });
            out.push(Column { calls: vec![ColCall { read: id, base: p.bases[ri], q: p.quality[ri] }] });
            ri += 1;
        } else { ci += 1 }
    }
    flush_to!(old_len);
    ct.cols = out;
}

/// Fills the gaps inside each read's span, takes the consensus of every column, and lists what a person should look at.
fn finish(mut ct: Ct, o: &AssembleOpts) -> Contig {
    let m = ct.members.len();
    let mut span: Vec<(i64, i64)> = vec![(i64::MAX, -1); m];
    for (i, c) in ct.cols.iter().enumerate() {
        for k in &c.calls { let s = &mut span[k.read]; s.0 = s.0.min(i as i64); s.1 = s.1.max(i as i64) }
    }
    for i in 0..ct.cols.len() {
        let have: BTreeSet<usize> = ct.cols[i].calls.iter().map(|k| k.read).collect();
        let mut add = Vec::new();
        for id in 0..m {
            let s = span[id];
            if have.contains(&id) || (i as i64) < s.0 || (i as i64) > s.1 { continue }
            let (mut before, mut after) = (0.0, 0.0);
            let mut j = i as i64 - 1;
            while j >= s.0 { if let Some(k) = ct.cols[j as usize].calls.iter().find(|x| x.read == id) { before = k.q; break } j -= 1 }
            let mut j = i as i64 + 1;
            while j <= s.1 { if let Some(k) = ct.cols[j as usize].calls.iter().find(|x| x.read == id) { after = k.q; break } j += 1 }
            add.push(ColCall { read: id, base: '-', q: f64::min(before, after) });
        }
        ct.cols[i].calls.extend(add);
    }
    let mut consensus = String::new();
    let (mut quality, mut depth, mut strands, mut flags) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut col_index: Vec<usize> = Vec::new();
    for (i, c) in ct.cols.iter().enumerate() {
        let calls: Vec<Call> = c.calls.iter().map(|k| Call { base: k.base, q: k.q }).collect();
        let k = consensus_call(&calls);
        if k.base == '-' { continue }
        let real: Vec<&ColCall> = c.calls.iter().filter(|x| is_base(x.base)).collect();
        let pos = consensus.chars().count();
        consensus.push(k.base); quality.push(k.q); depth.push(real.len()); col_index.push(i);
        strands.push((if real.iter().any(|x| ct.members[x.read].strand == '+') { 1 } else { 0 }) | (if real.iter().any(|x| ct.members[x.read].strand == '-') { 2 } else { 0 }));
        let all_calls = || c.calls.iter().map(|x| FlagCall { read: ct.members[x.read].name.clone(), base: x.base.to_string(), q: x.q }).collect::<Vec<_>>();
        let dissent: Vec<&ColCall> = c.calls.iter().filter(|x| x.base != k.base && x.q >= o.flag_q).collect();
        if !dissent.is_empty() {
            let agree = c.calls.iter().filter(|x| x.base == k.base && x.q >= o.high_q).count();
            let strong = dissent.iter().any(|x| x.q >= o.high_q) && agree > 0;
            flags.push(Flag { kind: "disagreement".into(), severity: if strong { "high" } else { "medium" }.into(), pos, consensus: k.base.to_string(), quality: k.q, calls: all_calls() });
        } else if k.q < o.weak_q {
            flags.push(Flag { kind: "weak".into(), severity: "low".into(), pos, consensus: k.base.to_string(), quality: k.q, calls: all_calls() });
        }
    }
    // convert column spans to positions in the consensus (nearest consensus letter at or after the column)
    let clen = consensus.chars().count();
    let mut pos_of_col = vec![0usize; ct.cols.len()];
    let mut nxt = clen;
    let mut at_of: HashMap<usize, usize> = HashMap::new();
    for (k, &c) in col_index.iter().enumerate() { at_of.insert(c, k); }
    for i in (0..ct.cols.len()).rev() {
        if let Some(&at) = at_of.get(&i) { nxt = at }
        pos_of_col[i] = nxt;
    }
    let reads = ct.members.iter().enumerate().map(|(id, mb)| ContigRead {
        name: mb.name.clone(), strand: mb.strand.to_string(), length: mb.length,
        from: pos_of_col[span[id].0 as usize], to: std::cmp::min(clen, pos_of_col[span[id].1 as usize] + 1),
    }).collect();
    Contig { consensus, quality, depth, strands, flags, reads, columns: ct.cols.len() }
}

pub fn assemble(reads: &[ReadIn], opts: &AssembleOpts) -> Assembly {
    let mut clean: Vec<CleanRead> = Vec::new();
    for (i, r) in reads.iter().enumerate() {
        let bases = clean_bases(r.bases.as_deref().unwrap_or(""));
        let name = match r.name.as_deref() { Some(n) if !n.is_empty() => n.to_string(), _ => format!("read {}", i + 1) };
        if bases.is_empty() { continue }
        let quality = padded(&r.quality, bases.len());
        clean.push(CleanRead { name, bases, quality, index: i });
    }
    let mut left: BTreeSet<usize> = clean.iter().map(|r| r.index).collect();
    let by_index: HashMap<usize, &CleanRead> = clean.iter().map(|r| (r.index, r)).collect();
    let weight = |r: &CleanRead| r.quality.iter().fold(0.0, |s, x| s + x);
    let mut contigs: Vec<Contig> = Vec::new();
    while !left.is_empty() {
        // the heaviest read, the lowest index among equals
        let mut seed = by_index[left.iter().next().unwrap()];
        for i in &left { let r = by_index[i]; if weight(r) > weight(seed) { seed = r } }
        left.remove(&seed.index);
        let mut ct = Ct { cols: Vec::new(), members: Vec::new() };
        add_read(&mut ct, seed);
        loop {
            let (cons, col_of) = consensus_string(&ct);
            let mut best: Option<(usize, Placed)> = None;
            for &i in &left {
                let r = by_index[&i];
                let Some(p) = place(&cons, &r.bases, &r.quality, false) else { continue };
                if (p.aligned as f64) < opts.min_overlap || p.identity < opts.min_identity { continue }
                if best.as_ref().is_none_or(|b| p.score > b.1.score) { best = Some((i, p)) }
            }
            let Some((i, p)) = best else { break };
            left.remove(&i);
            merge_read(&mut ct, &col_of, by_index[&i], &p);
        }
        contigs.push(finish(ct, opts));
    }
    let unplaced = contigs.iter().filter(|c| c.reads.len() == 1).map(|c| c.reads[0].name.clone()).collect();
    contigs.sort_by(|a, b| b.consensus.len().cmp(&a.consensus.len()));
    Assembly { contigs, unplaced }
}

// ── verification against an expected sequence ──

#[derive(Clone, Debug)]
pub struct Required { pub from: i64, pub to: i64, pub label: Option<String> }

#[derive(Clone, Debug)]
pub struct VerifyOpts {
    pub circular: bool,
    pub min_q: f64,
    pub min_depth: f64,
    pub both_strands: bool,
    pub min_identity: f64,
    pub min_aligned: f64,
    pub required: Vec<Required>,
}
impl Default for VerifyOpts {
    fn default() -> Self { VerifyOpts { circular: true, min_q: 20.0, min_depth: 1.0, both_strands: false, min_identity: 0.8, min_aligned: 30.0, required: Vec::new() } }
}

#[derive(Clone, Debug, Serialize)]
pub struct Range { pub from: i64, pub to: i64 }

#[derive(Clone, Debug, Serialize)]
pub struct Evidence { pub read: String, pub strand: String, pub q: f64 }

#[derive(Clone, Debug, Serialize)]
pub struct Difference {
    #[serde(rename = "type")]
    pub kind: String,
    pub pos: i64,
    #[serde(rename = "ref")]
    pub ref_: String,
    pub alt: String,
    pub status: String,
    pub reads: Vec<Evidence>,
    #[serde(rename = "goodSupport")]
    pub good_support: usize,
    #[serde(rename = "lowSupport")]
    pub low_support: usize,
    pub agreeing: i64,
    pub depth: i64,
    #[serde(rename = "inRequired")]
    pub in_required: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReadInfo { pub name: String, pub strand: String, pub from: i64, pub to: i64, pub aligned: usize, pub identity: f64, #[serde(rename = "goodBases")] pub good_bases: usize }

#[derive(Clone, Debug, Serialize)]
pub struct Unplaced { pub name: String, pub reason: String }

#[derive(Clone, Debug, Serialize)]
pub struct Region {
    pub label: String,
    pub from: i64,
    pub to: i64,
    pub length: usize,
    pub covered: usize,
    pub fraction: f64,
    #[serde(rename = "minDepth")]
    pub min_depth: i64,
    pub uncovered: Vec<Range>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RefInfo { pub length: usize, pub circular: bool }

#[derive(Clone, Debug, Serialize)]
pub struct Thresholds {
    #[serde(rename = "minQ")]
    pub min_q: f64,
    #[serde(rename = "minDepth")]
    pub min_depth: f64,
    #[serde(rename = "bothStrands")]
    pub both_strands: bool,
    #[serde(rename = "minIdentity")]
    pub min_identity: f64,
    #[serde(rename = "minAligned")]
    pub min_aligned: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub verdict: String,
    pub why: String,
    pub reference: RefInfo,
    pub thresholds: Thresholds,
    pub reads: Vec<ReadInfo>,
    pub unplaced: Vec<Unplaced>,
    pub depth: Vec<i64>,
    pub covered: Vec<bool>,
    pub regions: Vec<Region>,
    pub uncovered: Vec<Range>,
    #[serde(rename = "uncoveredAll")]
    pub uncovered_all: Vec<Range>,
    pub differences: Vec<Difference>,
    #[serde(rename = "fractionCovered")]
    pub fraction_covered: f64,
}

/// Runs of positions where `flags[i] == value`; on a circular sequence a run touching both ends is one range over the origin.
pub fn ranges_of(flags: &[bool], value: bool, circular: bool) -> Vec<Range> {
    let n = flags.len();
    let mut out: Vec<Range> = Vec::new();
    let mut start: i64 = -1;
    for i in 0..=n {
        let hit = i < n && flags[i] == value;
        if hit && start < 0 { start = i as i64 }
        if !hit && start >= 0 { out.push(Range { from: start, to: i as i64 }); start = -1 }
    }
    if circular && out.len() > 1 && out[0].from == 0 && out[out.len() - 1].to == n as i64 {
        let last = out.pop().unwrap();
        out[0] = Range { from: last.from, to: out[0].to };
    }
    out
}

#[derive(Default)]
struct Support { good: Vec<Evidence>, low: Vec<Evidence> }

fn verdict_of(good: usize, agree: i64) -> &'static str {
    if good > 0 && agree == 0 { "confirmed" } else if good > 0 { "conflict" } else { "unconfirmed" }
}

pub fn verify(reference: &str, reads: &[ReadIn], opts: &VerifyOpts) -> Report {
    let o = opts;
    // the reference keeps its letters; anything that is not an IUPAC code becomes N (once per UTF-16 unit)
    let mut refv: Vec<char> = Vec::new();
    for ch in reference.to_uppercase().chars() {
        if "ACGTRYSWKMBDHVN".contains(ch) { refv.push(ch) } else { for _ in 0..ch.len_utf16() { refv.push('N') } }
    }
    let ref_s: String = refv.iter().collect();
    let n = refv.len() as i64;
    let nn = if n == 0 { 1 } else { n };
    let required: Vec<(String, i64, i64)> = (if o.required.is_empty() { vec![Required { from: 0, to: n, label: Some("whole sequence".into()) }] } else { o.required.clone() })
        .iter().map(|r| (match r.label.as_deref() { Some(l) if !l.is_empty() => l.to_string(), _ => "region".into() }, modn(r.from, nn), if r.to == n { n } else { modn(r.to, nn) })).collect();
    let nu = n as usize;
    let (mut good, mut fwd, mut rev, mut agree) = (vec![0i64; nu], vec![0i64; nu], vec![0i64; nu], vec![0i64; nu]);
    let mut alt: Vec<Option<BTreeMap<char, Support>>> = (0..nu).map(|_| None).collect();
    let mut del: Vec<Option<Support>> = (0..nu).map(|_| None).collect();
    // insertions in the order first seen
    let mut ins_keys: HashMap<String, usize> = HashMap::new();
    let mut ins: Vec<(i64, char, Support)> = Vec::new();
    let mut junction = vec![0i64; nu];
    let (mut read_info, mut unplaced): (Vec<ReadInfo>, Vec<Unplaced>) = (Vec::new(), Vec::new());
    for raw in reads {
        let name = match raw.name.as_deref() { Some(s) if !s.is_empty() => s.to_string(), _ => "read".into() };
        let bases = clean_bases(raw.bases.as_deref().unwrap_or(""));
        let quality = { let mut q = raw.quality.clone(); while q.len() < bases.len() { q.push(0.0) } q };
        let p = if (bases.len() as f64) >= o.min_aligned { place(&ref_s, &bases, &quality, o.circular) } else { None };
        let p = match p {
            Some(p) if !((p.aligned as f64) < o.min_aligned || p.identity < o.min_identity) => p,
            other => {
                let reason = match other {
                    None => "too short or no alignment".to_string(),
                    Some(p) => format!("matches the reference too poorly ({}% over {} bases)", jsnum::to_string(jsnum::round(p.identity * 100.0)), p.aligned),
                };
                unplaced.push(Unplaced { name, reason });
                continue;
            }
        };
        let strand = if p.reversed { "-" } else { "+" };
        let (mut from, mut to, mut good_bases) = (-1i64, -1i64, 0usize);
        for i in 0..p.bases.len() {
            let rp = p.map[i];
            if rp < 0 { continue }
            if from < 0 { from = rp }
            to = rp + 1;
            let (q, b) = (p.quality[i], p.bases[i]);
            if b == 'N' { continue }
            let ok = q >= o.min_q;
            let rpu = rp as usize;
            if ok && i + 1 < p.bases.len() && p.map[i + 1] == (rp + 1) % n && p.quality[i + 1] >= o.min_q { junction[rpu] += 1 }
            if ok { good[rpu] += 1; if strand == "+" { fwd[rpu] += 1 } else { rev[rpu] += 1 } good_bases += 1 }
            let rc_ = refv[rpu];
            let same = rc_ == b || crate::dna::iupac(rc_ as u8).is_some_and(|set| set.len() > 1 && set.contains(b));
            if same { if ok { agree[rpu] += 1 } }
            else {
                let e = alt[rpu].get_or_insert_with(BTreeMap::new).entry(b).or_default();
                let ev = Evidence { read: name.clone(), strand: strand.into(), q };
                if ok { e.good.push(ev) } else { e.low.push(ev) }
            }
        }
        for &rp in &p.deletions { del[rp as usize].get_or_insert_with(Support::default).good.push(Evidence { read: name.clone(), strand: strand.into(), q: 0.0 }) }
        for &(read_index, after) in &p.insertions {
            let (q, b) = (p.quality[read_index], p.bases[read_index]);
            let key = format!("{}:{}", after, b);
            let idx = *ins_keys.entry(key).or_insert_with(|| { ins.push((after, b, Support::default())); ins.len() - 1 });
            let ev = Evidence { read: name.clone(), strand: strand.into(), q };
            if q >= o.min_q { ins[idx].2.good.push(ev) } else { ins[idx].2.low.push(ev) }
        }
        read_info.push(ReadInfo { name, strand: strand.into(), from, to, aligned: p.aligned, identity: p.identity, good_bases });
    }
    // coverage
    let covered: Vec<bool> = (0..nu).map(|i| good[i] as f64 >= o.min_depth && (!o.both_strands || (fwd[i] > 0 && rev[i] > 0))).collect();
    let in_range = |i: i64, from: i64, to: i64| if from <= to { i >= from && i < to } else { i >= from || i < to };
    let in_required = |i: i64| required.iter().any(|r| in_range(i, r.1, r.2));
    let missing: Vec<bool> = (0..nu).map(|i| in_required(i as i64) && !covered[i]).collect();
    let uncovered_all = ranges_of(&covered.iter().map(|x| !x).collect::<Vec<_>>(), true, o.circular);
    let uncovered = ranges_of(&missing, true, o.circular);
    let regions: Vec<Region> = required.iter().map(|r| {
        let (mut len, mut cov, mut min_d) = (0usize, 0usize, i64::MAX);
        let mut miss = vec![false; nu];
        for i in 0..nu {
            if !in_range(i as i64, r.1, r.2) { continue }
            len += 1; miss[i] = !covered[i]; if covered[i] { cov += 1 }
            min_d = min_d.min(good[i]);
        }
        Region { label: r.0.clone(), from: r.1, to: r.2, length: len, covered: cov, fraction: if len > 0 { cov as f64 / len as f64 } else { 1.0 }, min_depth: if len > 0 { min_d } else { 0 }, uncovered: ranges_of(&miss, true, o.circular) }
    }).collect();
    // differences
    let mut differences: Vec<Difference> = Vec::new();
    for i in 0..nu {
        if let Some(m) = &alt[i] {
            for (b, g) in m {
                differences.push(Difference {
                    kind: "substitution".into(), pos: i as i64, ref_: refv[i].to_string(), alt: b.to_string(), status: verdict_of(g.good.len(), agree[i]).into(),
                    reads: g.good.iter().chain(&g.low).cloned().collect(), good_support: g.good.len(), low_support: g.low.len(), agreeing: agree[i], depth: good[i], in_required: in_required(i as i64),
                });
            }
        }
        if let Some(d) = &del[i] {
            differences.push(Difference {
                kind: "deletion".into(), pos: i as i64, ref_: refv[i].to_string(), alt: String::new(), status: verdict_of(d.good.len(), agree[i]).into(),
                reads: d.good.clone(), good_support: d.good.len(), low_support: 0, agreeing: agree[i], depth: good[i], in_required: in_required(i as i64),
            });
        }
    }
    for (after, base, e) in &ins {
        let at = modn(*after, nn);
        let agree_n = junction.get(at as usize).copied().unwrap_or(0);
        differences.push(Difference {
            kind: "insertion".into(), pos: *after, ref_: String::new(), alt: base.to_string(), status: verdict_of(e.good.len(), agree_n).into(),
            reads: e.good.iter().chain(&e.low).cloned().collect(), good_support: e.good.len(), low_support: e.low.len(), agreeing: agree_n,
            depth: good.get(at as usize).copied().unwrap_or(0), in_required: in_required(at),
        });
    }
    differences.sort_by_key(|d| d.pos);
    let live: Vec<&Difference> = differences.iter().filter(|d| d.in_required).collect();
    let count = |s: &str| live.iter().filter(|d| d.status == s).count();
    let (verdict, why) = if count("confirmed") > 0 { ("MISMATCH", format!("{} confirmed difference(s) from the reference", count("confirmed"))) }
        else if count("conflict") > 0 { ("REVIEW", format!("reads disagree with each other at {} position(s)", count("conflict"))) }
        else if read_info.is_empty() { ("INCOMPLETE", "no read matched the reference".to_string()) }
        else if !uncovered.is_empty() { ("INCOMPLETE", "part of the sequence to check is not covered to the required depth".to_string()) }
        else { ("MATCH", "every position to check is covered to the required depth and no confirmed difference was found".to_string()) };
    let req_len: usize = regions.iter().map(|r| r.length).sum();
    let req_cov: usize = regions.iter().map(|r| r.covered).sum();
    Report {
        verdict: verdict.into(), why, reference: RefInfo { length: nu, circular: o.circular },
        thresholds: Thresholds { min_q: o.min_q, min_depth: o.min_depth, both_strands: o.both_strands, min_identity: o.min_identity, min_aligned: o.min_aligned },
        reads: read_info, unplaced, depth: good, covered, regions, uncovered, uncovered_all, differences,
        fraction_covered: if req_len > 0 { req_cov as f64 / req_len as f64 } else { 1.0 },
    }
}

fn len_of(r: &Range, n: i64) -> i64 { if r.from < r.to { r.to - r.from } else { n - r.from + r.to } }
fn show(r: &Range) -> String { format!("{}-{}", jsnum::group(r.from + 1), jsnum::group(if r.to == 0 { 0 } else { r.to })) }

pub fn report_text(rep: &Report) -> String {
    let n = rep.reference.length as i64;
    let t = &rep.thresholds;
    let mut l: Vec<String> = Vec::new();
    l.push(format!("Verdict: {}. {}.", rep.verdict, rep.why));
    l.push(format!("Reference: {} bp, {}.", jsnum::group(n), if rep.reference.circular { "circular" } else { "linear" }));
    l.push(format!("Thresholds: base quality at least {}, depth at least {}{}; a read must match over at least {} bases at {}% or better.",
        jsnum::to_string(t.min_q), jsnum::to_string(t.min_depth), if t.both_strands { " with both strands" } else { "" }, jsnum::to_string(t.min_aligned), jsnum::to_string(jsnum::round(t.min_identity * 100.0))));
    l.push(format!("Covered: {}% of the sequence to check.", jsnum::to_fixed(rep.fraction_covered * 100.0, 1)));
    for r in &rep.reads {
        l.push(format!("Read {}: {} strand, reference {}-{}, identity {}%, {} bases at or above the quality threshold.", r.name, r.strand, r.from + 1, r.to, jsnum::to_fixed(r.identity * 100.0, 1), r.good_bases));
    }
    for u in &rep.unplaced { l.push(format!("Not used: {} ({}).", u.name, u.reason)) }
    if !rep.uncovered.is_empty() {
        l.push(format!("Not covered: {}.", rep.uncovered.iter().map(|r| format!("{} ({} bp)", show(r), len_of(r, n))).collect::<Vec<_>>().join(", ")));
    }
    for d in &rep.differences {
        let what = match d.kind.as_str() {
            "substitution" => format!("{}{}{}", d.ref_, d.pos + 1, d.alt),
            "deletion" => format!("deletion of {} at {}", d.ref_, d.pos + 1),
            _ => format!("insertion of {} after {}", d.alt, d.pos + 1),
        };
        l.push(format!("Difference: {} [{}], supported by {} read(s) at quality {} or more{}; {} good read(s) agree with the reference; depth {}{}.",
            what, d.status, d.good_support, jsnum::to_string(t.min_q), if d.low_support > 0 { format!(" and {} below it", d.low_support) } else { String::new() }, d.agreeing, d.depth,
            if d.in_required { "" } else { "; outside the sequence to check" }));
    }
    l.join("\n")
}

// ── primer walking ──

#[derive(Clone, Copy, Debug)]
pub struct PlanOpts {
    pub skip: i64, pub read_len: i64, pub margin: i64, pub primer_len: i64, pub window: i64,
    pub tm_min: f64, pub tm_max: f64, pub gc_min: f64, pub gc_max: f64, pub max_steps: i64,
}
impl Default for PlanOpts {
    fn default() -> Self { PlanOpts { skip: 40, read_len: 700, margin: 20, primer_len: 20, window: 12, tm_min: 52.0, tm_max: 64.0, gc_min: 40.0, gc_max: 60.0, max_steps: 20 } }
}

/// Length, GC percent and Tm of a piece of A, C, G, T under the default conditions (what `primers.dnaFacts(seq, null)` gives).
fn dna_facts(seq: &str) -> (f64, f64) {
    let f = crate::primers::dna_facts(seq, &serde_json::Value::Null);
    (f.tm, f.gc)
}

fn count_occurrences(ref_: &str, seq: &str, circular: bool) -> usize {
    let hay = if circular { format!("{}{}", ref_, &ref_[..std::cmp::min(ref_.len(), seq.len().saturating_sub(1))]) } else { ref_.to_string() };
    let (h, s) = (hay.as_bytes(), seq.as_bytes());
    if s.len() > h.len() { return 0 }
    (0..=h.len() - s.len()).filter(|&i| &h[i..i + s.len()] == s).count()
}

struct Judged { penalty: f64, notes: Vec<String>, tm: f64, gc: f64 }

/// Scores a candidate primer; lower is better. Everything that counts against it is listed in `notes`.
fn judge(ref_: &str, seq: &str, o: &PlanOpts, circular: bool) -> Judged {
    let mut notes: Vec<String> = Vec::new();
    let mut pen = 0.0;
    if seq.bytes().any(|c| !matches!(c, b'A' | b'C' | b'G' | b'T')) {
        return Judged { penalty: f64::INFINITY, notes: vec!["contains an ambiguous base".into()], tm: f64::NAN, gc: f64::NAN };
    }
    let (tm, gc) = dna_facts(seq);
    if tm < o.tm_min || tm > o.tm_max {
        pen += 2.0 * f64::min((tm - o.tm_min).abs(), (tm - o.tm_max).abs());
        notes.push(format!("Tm {} outside {}-{}", jsnum::to_fixed(tm, 1), jsnum::to_string(o.tm_min), jsnum::to_string(o.tm_max)));
    }
    if gc < o.gc_min || gc > o.gc_max {
        pen += f64::min((gc - o.gc_min).abs(), (gc - o.gc_max).abs()) / 5.0;
        notes.push(format!("GC {}% outside {}-{}", jsnum::to_fixed(gc, 0), jsnum::to_string(o.gc_min), jsnum::to_string(o.gc_max)));
    }
    let b = seq.as_bytes();
    if !matches!(b.last(), Some(b'G') | Some(b'C')) { pen += 1.0; notes.push("3\u{2032} end is not G or C".into()) }
    // a run of four or more of one base
    let mut run = 0usize;
    let mut long_run = false;
    for i in 0..b.len() { run = if i > 0 && b[i] == b[i - 1] { run + 1 } else { 1 }; if run >= 4 { long_run = true } }
    if long_run { pen += 3.0; notes.push("run of four or more of one base".into()) }
    let tail = &b[b.len().saturating_sub(5)..];
    if tail.iter().filter(|c| **c == b'G' || **c == b'C').count() > 3 { pen += 1.0; notes.push("more than three G or C in the last five bases".into()) }
    let occ = count_occurrences(ref_, seq, circular) + count_occurrences(ref_, &rc(seq), circular);
    if occ > 1 { pen += 10.0; notes.push(format!("binds {} places in the reference", occ)) }
    Judged { penalty: pen, notes, tm, gc }
}

#[derive(Clone, Debug, Serialize)]
pub struct Primer {
    pub seq: String,
    pub from: i64,
    pub to: i64,
    pub end3: i64,
    pub strand: String,
    pub tm: f64,
    pub gc: f64,
    pub penalty: f64,
    pub notes: Vec<String>,
}

/// Best primer whose 3' end is at `p` or within the search window of it. `dir` 1: primer on the top strand ends at `p`.
/// `dir` -1: primer on the bottom strand, 3' end at `p`.
fn pick_primer(ref_: &[char], p: i64, dir: i64, o: &PlanOpts, circular: bool) -> Option<Primer> {
    let n = ref_.len() as i64;
    let ref_s: String = ref_.iter().collect();
    let mut best: Option<Primer> = None;
    for d in 0..=o.window {
        let sgns: &[i64] = if d != 0 { &[-1, 1] } else { &[1] };
        for &sgn in sgns {
            let e = p + sgn * d;
            let lo = if dir > 0 { e - o.primer_len + 1 } else { e };
            let hi = if dir > 0 { e + 1 } else { e + o.primer_len };
            if !circular && (lo < 0 || hi > n) { continue }
            let top: String = (lo..hi).map(|i| ref_[modn(i, n) as usize]).collect();
            let seq = if dir > 0 { top } else { rc(&top) };
            let j = judge(&ref_s, &seq, o, circular);
            let pen = j.penalty + d as f64 * 0.05 + if dir > 0 { if sgn > 0 { 0.5 } else { 0.0 } } else if sgn < 0 { 0.5 } else { 0.0 };
            if !pen.is_finite() { continue }
            if best.as_ref().is_none_or(|b| pen < b.penalty) {
                best = Some(Primer { seq, from: lo, to: hi, end3: e, strand: if dir > 0 { "+" } else { "-" }.into(), tm: j.tm, gc: j.gc, penalty: pen, notes: j.notes });
            }
        }
    }
    best
}

#[derive(Clone, Debug, Serialize)]
pub struct Covers { pub from: i64, pub to: i64, pub length: i64 }

#[derive(Clone, Debug, Serialize)]
pub struct Step { pub primer: Primer, pub covers: Covers }

#[derive(Clone, Debug, Serialize)]
pub struct PlanOption { pub direction: String, pub steps: Vec<Step>, pub complete: bool, pub note: String, pub penalty: f64 }

#[derive(Clone, Debug, Serialize)]
pub struct Gap { pub from: i64, pub to: i64, pub length: i64 }

#[derive(Clone, Debug, Serialize)]
pub struct GapPlan { pub gap: Gap, pub options: Vec<PlanOption>, pub best: PlanOption }

pub fn plan_gaps(reference: &str, report: &Report, opts: &PlanOpts) -> Vec<GapPlan> {
    let o = opts;
    let ref_v: Vec<char> = reference.to_uppercase().chars().collect();
    let n = ref_v.len() as i64;
    let circular = report.reference.circular;
    let mut out = Vec::new();
    for g in &report.uncovered {
        let len = len_of(g, n);
        let (start, end) = (g.from, g.from + len);
        let mut options: Vec<PlanOption> = Vec::new();
        for dir in [1i64, -1] {
            let mut steps: Vec<Step> = Vec::new();
            let mut frontier = if dir > 0 { start } else { end };
            let (mut complete, mut note) = (false, String::new());
            for _ in 0..o.max_steps {
                let p = if dir > 0 { frontier - 1 - o.skip - o.margin } else { frontier + o.skip + o.margin };
                let Some(pr) = pick_primer(&ref_v, p, dir, o, circular) else {
                    note = format!("No primer can be placed near {}{}.", modn(p, n) + 1, if circular { "" } else { " (the end of the sequence)" });
                    break;
                };
                let cover = if dir > 0 { (pr.end3 + 1 + o.skip, pr.end3 + 1 + o.read_len) } else { (pr.end3 - o.read_len, pr.end3 - o.skip) };
                steps.push(Step { primer: pr, covers: Covers { from: modn(cover.0, n), to: modn(cover.1, n), length: cover.1 - cover.0 } });
                if if dir > 0 { cover.1 >= end + o.margin } else { cover.0 <= start - o.margin } { complete = true; break }
                let next = if dir > 0 { cover.1 } else { cover.0 };
                if if dir > 0 { next <= frontier } else { next >= frontier } { note = "The read length leaves no room to move on.".into(); break }
                frontier = next;
            }
            let penalty = steps.iter().fold(0.0, |t, x| t + x.primer.penalty);
            options.push(PlanOption { direction: if dir > 0 { "forward" } else { "reverse" }.into(), steps, complete, note, penalty });
        }
        options.sort_by(|a, b| {
            (b.complete as i32 - a.complete as i32).cmp(&0)
                .then(a.steps.len().cmp(&b.steps.len()))
                .then(a.penalty.partial_cmp(&b.penalty).unwrap_or(std::cmp::Ordering::Equal))
        });
        let best = options[0].clone();
        out.push(GapPlan { gap: Gap { from: g.from, to: g.to, length: len }, options, best });
    }
    out
}
