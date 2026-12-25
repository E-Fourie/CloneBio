//! Trace quality work on a Sanger read: the trimming window, dye blobs, mixed peaks, and an editor for base calls that keeps a
//! change log. Port of `main:app/js/core/trace-qc.js`.
//!
//! A trace is what the ABIF reader returns: bases, quality, peaks (one scan position per base) and the four channels of
//! fluorescence. Positions are 0-based base indexes; a range is half-open. Screens show 1-based numbers.
//!
//! Every threshold here is a CloneBio default chosen to be useful on ordinary capillary reads and is shown in the report;
//! none of them is a published constant. They are adjustable by the caller.
//!
//! A trace with no channel data is treated as having empty channels (the JS would throw a TypeError there).

pub use crate::abif::good_region;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::align::jsnum;

const CH: [char; 4] = ['A', 'C', 'G', 'T'];

/// The four channels of fluorescence, one value per scan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Traces {
    #[serde(rename = "A", default)]
    pub a: Vec<f64>,
    #[serde(rename = "C", default)]
    pub c: Vec<f64>,
    #[serde(rename = "G", default)]
    pub g: Vec<f64>,
    #[serde(rename = "T", default)]
    pub t: Vec<f64>,
}

impl Traces {
    fn of(&self, ch: char) -> &[f64] { match ch { 'A' => &self.a, 'C' => &self.c, 'G' => &self.g, _ => &self.t } }
}

/// A trace as the ABIF reader gives it (only the parts this module reads).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    #[serde(default)]
    pub bases: String,
    #[serde(default)]
    pub quality: Vec<f64>,
    #[serde(default)]
    pub peaks: Vec<f64>,
    #[serde(default)]
    pub traces: Traces,
    /// The number of scans, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
}

/// The IUPAC nucleotide code for a set of bases (IUPAC-IUB 1970 nomenclature); the key is the bases in alphabetical order.
pub fn code_of(key: &str) -> Option<char> {
    Some(match key {
        "A" => 'A', "C" => 'C', "G" => 'G', "T" => 'T', "AG" => 'R', "CT" => 'Y', "CG" => 'S', "AT" => 'W', "GT" => 'K', "AC" => 'M',
        "CGT" => 'B', "AGT" => 'D', "ACT" => 'H', "ACG" => 'V', "ACGT" => 'N', _ => return None,
    })
}

/// The ambiguity code for a set of bases (any order, repeats allowed); N when there is no such code.
pub fn code_for(set: &[char]) -> char {
    let mut v: Vec<char> = set.to_vec();
    v.sort();
    v.dedup();
    code_of(&v.iter().collect::<String>()).unwrap_or('N')
}

fn median(a: &[f64]) -> f64 {
    if a.is_empty() { return 0.0 }
    let mut s = a.to_vec();
    s.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let m = s.len() >> 1;
    if s.len() % 2 == 1 { s[m] } else { (s[m - 1] + s[m]) / 2.0 }
}

/// Typical distance in scan points between neighbouring base calls (10 when there is none).
pub fn spacing_of(peaks: &[f64]) -> f64 {
    let d: Vec<f64> = (1..peaks.len()).filter(|&i| peaks[i] > peaks[i - 1]).map(|i| peaks[i] - peaks[i - 1]).collect();
    if d.is_empty() { 10.0 } else { median(&d) }
}


/// A half-open range of base positions.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span { pub from: usize, pub to: usize }

/// The window chosen for a read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Trim {
    #[serde(default)]
    pub auto: Option<Span>,
    pub from: f64,
    pub to: f64,
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub blobs: Vec<Span>,
    #[serde(default, rename = "minQ")]
    pub min_q: f64,
    #[serde(default)]
    pub window: f64,
}

/// Dye-blob settings: `wide` is the width at half height as a multiple of the base spacing; `max_q` the quality below which a
/// wide peak counts; `gap` how close runs may be and still join; `pad` bases added on each side.
#[derive(Clone, Copy, Debug)]
pub struct BlobOpts { pub wide: f64, pub max_q: f64, pub gap: f64, pub pad: f64 }

impl Default for BlobOpts { fn default() -> Self { BlobOpts { wide: 1.6, max_q: 25.0, gap: 2.0, pad: 1.0 } } }

/// The options of `trim`. `None` means "not given".
#[derive(Clone, Debug)]
pub struct TrimOpts {
    pub min_q: Option<f64>,
    pub window: Option<f64>,
    /// A window of your own (either end, or both); it is clamped to the read.
    pub from: Option<f64>,
    pub to: Option<f64>,
    /// `false` leaves dye blobs unmasked (`maskBlobs: false`).
    pub mask_blobs: bool,
    pub blob: BlobOpts,
}

impl Default for TrimOpts { fn default() -> Self { TrimOpts { min_q: None, window: None, from: None, to: None, mask_blobs: true, blob: BlobOpts::default() } } }

/// The reliable stretch chosen automatically unless the caller gives its own window; a window is clamped to the read.
pub fn trim(trace: &Trace, o: &TrimOpts) -> Trim {
    let n = trace.bases.chars().count();
    let min_q = o.min_q.unwrap_or(20.0);
    let window = o.window.unwrap_or(10.0);
    let auto = good_region(&trace.quality, Some(min_q), Some(window));
    let (mut from, mut to) = (auto.0 as f64, auto.1 as f64);
    let mut manual = false;
    let finite = |x: Option<f64>| x.filter(|v| v.is_finite());
    if finite(o.from).is_some() || finite(o.to).is_some() {
        manual = true;
        from = finite(o.from).unwrap_or(auto.0 as f64);
        to = finite(o.to).unwrap_or(auto.1 as f64);
        from = 0f64.max((n as f64).min(jsnum::round(from)));
        to = 0f64.max((n as f64).min(jsnum::round(to)));
        if to < from { to = from }
    }
    let blobs = if o.mask_blobs { find_blobs(trace, &o.blob) } else { vec![] };
    Trim { auto: Some(Span { from: auto.0, to: auto.1 }), from, to, manual, blobs, min_q, window }
}

/// The bases of the window as applied.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Applied {
    pub bases: String,
    pub quality: Vec<f64>,
    pub peaks: Vec<f64>,
    pub from: f64,
    pub to: f64,
    pub masked: usize,
}

/// Bases and quality of the window, with blob bases hidden as N (quality 0) so they cannot vote or be reported as variants.
/// A position outside the read gives no base and a quality and peak of NaN (the JS gives `undefined`).
pub fn apply_trim(trace: &Trace, t: &Trim) -> Applied {
    let chars: Vec<char> = trace.bases.chars().collect();
    let (mut bases, mut quality, mut peaks) = (String::new(), Vec::new(), Vec::new());
    let mut masked = 0;
    let mut i = t.from;
    let at = |v: &[f64], i: f64| -> f64 { if i >= 0.0 && i.fract() == 0.0 { v.get(i as usize).copied().unwrap_or(f64::NAN) } else { f64::NAN } };
    while i < t.to {
        let blob = t.blobs.iter().any(|b| i >= b.from as f64 && i < b.to as f64);
        if blob { bases.push('N') } else if i >= 0.0 && i.fract() == 0.0 { if let Some(c) = chars.get(i as usize) { bases.push(*c) } }
        quality.push(if blob { 0.0 } else { at(&trace.quality, i) });
        peaks.push(at(&trace.peaks, i));
        if blob { masked += 1 }
        i += 1.0;
    }
    Applied { bases, quality, peaks, from: t.from, to: t.to, masked }
}

/// Highest fluorescence of a channel within `hw` scan points of `p`, and where.
fn max_near(d: &[f64], p: f64, hw: f64) -> (f64, f64) {
    let (mut best, mut at) = (f64::NEG_INFINITY, p);
    let mut i = 0f64.max(p - hw);
    let end = (d.len() as f64 - 1.0).min(p + hw);
    while i <= end { let v = d[i as usize]; if v > best { best = v; at = i } i += 1.0 }
    (if best == f64::NEG_INFINITY { 0.0 } else { best }, at)
}

/// Width of the peak at half its height, in scan points, looking no further than `limit` either way.
fn half_width(d: &[f64], at: usize, limit: f64) -> usize {
    let half = d[at] / 2.0;
    let (mut l, mut r) = (at, at);
    while l > 0 && ((at - l) as f64) < limit && d[l - 1] >= half { l -= 1 }
    while r < d.len() - 1 && ((r - at) as f64) < limit && d[r + 1] >= half { r += 1 }
    r - l + 1
}

/// Dye blobs: a run of base calls whose peaks are much broader than the read's usual peak spacing and whose quality is low.
/// Half-open base ranges.
pub fn find_blobs(trace: &Trace, o: &BlobOpts) -> Vec<Span> {
    let sp = spacing_of(&trace.peaks);
    let hw = 1f64.max((sp / 4.0).floor());
    let limit = (sp * 4.0).ceil();
    let bases: Vec<char> = trace.bases.chars().collect();
    let n = bases.len();
    let mut hit = vec![false; n];
    for k in 0..n {
        let p = trace.peaks.get(k).copied().unwrap_or(f64::NAN);
        let ch = if CH.contains(&bases[k]) { Some(bases[k]) } else { None };
        let mut best: Option<(char, f64, f64)> = None;
        let chans: Vec<char> = match ch { Some(c) => vec![c], None => CH.to_vec() };
        for c in chans {
            let (h, at) = max_near(trace.traces.of(c), p, hw);
            if best.is_none_or(|b| h > b.1) { best = Some((c, h, at)) }
        }
        let Some((c, h, at)) = best else { continue };
        if h <= 0.0 { continue }
        let w = half_width(trace.traces.of(c), at as usize, limit);
        let q = trace.quality.get(k).copied().filter(|q| *q != 0.0 && !q.is_nan()).unwrap_or(0.0);
        if w as f64 > o.wide * sp && q < o.max_q { hit[k] = true }
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for k in 0..n {
        if !hit[k] { continue }
        match runs.last_mut() {
            Some(last) if (k as f64 - last.1 as f64) <= o.gap => last.1 = k + 1,
            _ => runs.push((k, k + 1)),
        }
    }
    runs.iter().map(|r| Span { from: (r.0 as f64 - o.pad).max(0.0) as usize, to: ((r.1 as f64 + o.pad).min(n as f64)) as usize }).collect()
}

/// True when channel data `d` at `at` is not lower than anything within `r` scan points: a real peak, not the side of a neighbour.
fn is_peak(d: &[f64], at: f64, r: f64) -> bool {
    let a = d[at as usize];
    let mut j = 0f64.max(at - r);
    let end = (d.len() as f64 - 1.0).min(at + r);
    while j <= end { if d[j as usize] > a { return false } j += 1.0 }
    true
}

/// The thresholds for mixed peaks: a channel reaches `ratio` of the tallest and at least `min_height`; `region_count` mixed
/// positions in `region_window` bases make a region.
#[derive(Clone, Copy, Debug)]
pub struct MixedOpts { pub ratio: f64, pub min_height: f64, pub region_window: usize, pub region_count: usize }

impl Default for MixedOpts { fn default() -> Self { MixedOpts { ratio: 0.25, min_height: 50.0, region_window: 10, region_count: 5 } } }

/// The height of each channel at a base.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heights { #[serde(rename = "A")] pub a: f64, #[serde(rename = "C")] pub c: f64, #[serde(rename = "G")] pub g: f64, #[serde(rename = "T")] pub t: f64 }

/// One mixed position.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixedCall {
    pub index: usize,
    pub scan: f64,
    pub called: Option<String>,
    pub set: Vec<String>,
    pub code: String,
    pub ratio: f64,
    pub heights: Heights,
    pub quality: f64,
}

/// The thresholds that were used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixedThresholds {
    pub ratio: f64,
    #[serde(rename = "minHeight")]
    pub min_height: f64,
    #[serde(rename = "regionWindow")]
    pub region_window: usize,
    #[serde(rename = "regionCount")]
    pub region_count: usize,
}

/// What `mixed_peaks` finds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mixed { pub calls: Vec<MixedCall>, pub regions: Vec<Span>, pub spacing: f64, pub thresholds: MixedThresholds }

/// Mixed peaks: at each base the height of every channel near the peak position is read. A channel that has its own peak there
/// and reaches `ratio` of the tallest one, and at least `min_height`, is part of the call; two or more channels make a mixed
/// position and the IUPAC code of those bases is given. `region_window` / `region_count` join mixed positions into stretches.
pub fn mixed_peaks(trace: &Trace, o: &MixedOpts) -> Mixed {
    let sp = spacing_of(&trace.peaks);
    let hw = 1f64.max((sp / 4.0).floor());
    let wide = 2f64.max((sp / 2.0).floor());
    let bases: Vec<char> = trace.bases.chars().collect();
    let n = bases.len();
    let mut calls = Vec::new();
    let mut flagged = vec![false; n];
    for k in 0..n {
        let p = trace.peaks.get(k).copied().unwrap_or(f64::NAN);
        let mut heights = [0f64; 4];
        let mut at = [0f64; 4];
        for (ci, c) in CH.iter().enumerate() { let m = max_near(trace.traces.of(*c), p, hw); heights[ci] = m.0; at[ci] = m.1 }
        let top = heights.iter().cloned().fold(f64::NEG_INFINITY, |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) });
        if !(top >= o.min_height) { continue }
        let set: Vec<usize> = (0..4).filter(|&ci| heights[ci] >= o.ratio * top && heights[ci] >= o.min_height && is_peak(trace.traces.of(CH[ci]), at[ci], wide)).collect();
        if set.len() < 2 { continue }
        let mut order = set.clone();
        order.sort_by(|&a, &b| heights[b].partial_cmp(&heights[a]).unwrap_or(std::cmp::Ordering::Equal));
        flagged[k] = true;
        let chars: Vec<char> = order.iter().map(|&ci| CH[ci]).collect();
        calls.push(MixedCall {
            index: k, scan: p, called: Some(bases[k].to_string()), set: chars.iter().map(|c| c.to_string()).collect(), code: code_for(&chars).to_string(),
            ratio: heights[order[1]] / heights[order[0]], heights: Heights { a: heights[0], c: heights[1], g: heights[2], t: heights[3] },
            quality: trace.quality.get(k).copied().filter(|q| *q != 0.0 && !q.is_nan()).unwrap_or(0.0),
        });
    }
    let w = o.region_window;
    let mut in_region = vec![false; n];
    let mut i = 0;
    while i + w <= n {
        let c = (i..i + w).filter(|&j| flagged[j]).count();
        if c >= o.region_count { for j in i..i + w { in_region[j] = true } }
        i += 1;
    }
    let mut regions: Vec<Span> = Vec::new();
    for k in 0..n {
        if in_region[k] {
            match regions.last_mut() { Some(l) if l.to == k => l.to = k + 1, _ => regions.push(Span { from: k, to: k + 1 }) }
        }
    }
    Mixed { calls, regions, spacing: sp, thresholds: MixedThresholds { ratio: o.ratio, min_height: o.min_height, region_window: w, region_count: o.region_count } }
}

/// The called bases of a window with each mixed position written as its ambiguity code. `from` / `to` default to the whole
/// read; a position outside the read adds the text "undefined", as the JS does.
pub fn with_ambiguity(trace: &Trace, mixed: &Mixed, from: Option<usize>, to: Option<usize>) -> String {
    let chars: Vec<char> = trace.bases.chars().collect();
    let (from, to) = (from.unwrap_or(0), to.unwrap_or(chars.len()));
    let mut s = String::new();
    for i in from..to {
        match mixed.calls.iter().find(|c| c.index == i) {
            Some(c) => s.push_str(&c.code),
            None => match chars.get(i) { Some(c) => s.push(*c), None => s.push_str("undefined") },
        }
    }
    s
}

// ── editing base calls, with every change recorded ──
// The trace that is given is never changed; the editor keeps its own copy of the called bases, their quality and their scan
// positions. The four channels of peaks are not touched, so an edit never claims a peak that is not there: a changed base gets
// quality 0 and is marked as edited, an inserted base is placed between its neighbours. The log is append-only: entries are
// numbered from 1, and undo adds an entry of its own. The time stamp of an entry is given by the caller (this module reads no clock).

/// An editing error: a code (NOT_A_TRACE, BAD_BASE, BAD_INDEX, NO_CHANGE, NOTHING_TO_UNDO) and a message.
#[derive(Clone, Debug, PartialEq)]
pub struct EditError { pub code: &'static str, pub message: String }

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{}", self.message) }
}
impl std::error::Error for EditError {}

fn bad<T>(code: &'static str, msg: String) -> Result<T, EditError> { Err(EditError { code, message: msg }) }

/// One line of the change log.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LogEntry {
    pub n: usize,
    pub op: String,
    pub index: f64,
    pub was: String,
    pub now: String,
    #[serde(rename = "qualityBefore")]
    pub quality_before: f64,
    pub reason: String,
    pub at: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undoes: Option<usize>,
}

/// The working copy of the read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Current {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    pub bases: String,
    pub quality: Vec<f64>,
    pub peaks: Vec<f64>,
    pub edited: Vec<bool>,
    #[serde(rename = "origIndex")]
    pub orig_index: Vec<i64>,
    pub traces: Traces,
}

/// The read as it was called.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Original { pub bases: String, pub quality: Vec<f64>, pub peaks: Vec<f64> }

/// One difference between the original and the edited read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DiffEntry { pub kind: String, pub index: usize, pub was: String, pub now: String }

#[derive(Clone)]
struct Snap { bases: Vec<char>, quality: Vec<f64>, peaks: Vec<f64>, edited: Vec<bool>, from: Vec<i64> }

/// Edits the base calls of a read and records every change.
pub struct Editor {
    trace: Trace,
    orig_bases: Vec<char>,
    orig_quality: Vec<f64>,
    orig_peaks: Vec<f64>,
    st: Snap,
    log: Vec<LogEntry>,
    stack: Vec<(Snap, usize)>,
    sp: f64,
}

fn base1(b: Option<&str>) -> Result<char, EditError> {
    let u = b.unwrap_or("").to_uppercase();
    let mut it = u.chars();
    match (it.next(), it.next()) {
        (Some(c), None) if matches!(c, 'A' | 'C' | 'G' | 'T' | 'N') => Ok(c),
        _ => bad("BAD_BASE", "A base is A, C, G, T or N.".into()),
    }
}

fn at1(i: f64, max: usize) -> Result<usize, EditError> {
    if i.fract() != 0.0 || !i.is_finite() || i < 0.0 || i >= max as f64 {
        return bad("BAD_INDEX", format!("Base {} is not in the read (1 to {}).", jsnum::to_string(i + 1.0), max));
    }
    Ok(i as usize)
}

impl Editor {
    /// Starts an editor on a copy of the trace's called bases. The bases, qualities and peak positions must be the same length.
    pub fn new(trace: &Trace) -> Result<Editor, EditError> {
        let bases: Vec<char> = trace.bases.chars().collect();
        if trace.quality.len() != bases.len() || trace.peaks.len() != bases.len() {
            return bad("NOT_A_TRACE", "The called bases, qualities and peak positions must be the same length.".into());
        }
        let n = bases.len();
        Ok(Editor {
            trace: trace.clone(),
            orig_bases: bases.clone(), orig_quality: trace.quality.clone(), orig_peaks: trace.peaks.clone(),
            st: Snap { bases, quality: trace.quality.clone(), peaks: trace.peaks.clone(), edited: vec![false; n], from: (0..n as i64).collect() },
            log: Vec::new(), stack: Vec::new(), sp: spacing_of(&trace.peaks),
        })
    }

    fn add(&mut self, op: &str, index: usize, was: &str, now: &str, q: f64, reason: Option<&str>, when: Option<&Value>, undoes: Option<usize>) -> LogEntry {
        let e = LogEntry {
            n: self.log.len() + 1, op: op.into(), index: index as f64 + 1.0, was: was.into(), now: now.into(), quality_before: q,
            reason: reason.unwrap_or("").to_string(), at: when.cloned().unwrap_or(Value::Null), undoes,
        };
        self.log.push(e.clone());
        e
    }

    /// Changes one base (the quality becomes 0 and the base is marked as edited). `index` is 0-based; `when` is the caller's time stamp.
    pub fn set(&mut self, index: f64, base: Option<&str>, reason: Option<&str>, when: Option<&Value>) -> Result<LogEntry, EditError> {
        let i = at1(index, self.st.bases.len())?;
        let b = base1(base)?;
        if self.st.bases[i] == b { return bad("NO_CHANGE", format!("Base {} is already {}.", i + 1, b)) }
        self.stack.push((self.st.clone(), self.log.len() + 1));
        let (q, was) = (self.st.quality[i], self.st.bases[i]);
        self.st.bases[i] = b; self.st.quality[i] = 0.0; self.st.edited[i] = true;
        Ok(self.add("set", i, &was.to_string(), &b.to_string(), q, reason, when, None))
    }

    /// Removes one base.
    pub fn remove(&mut self, index: f64, reason: Option<&str>, when: Option<&Value>) -> Result<LogEntry, EditError> {
        let i = at1(index, self.st.bases.len())?;
        self.stack.push((self.st.clone(), self.log.len() + 1));
        let (was, q) = (self.st.bases[i], self.st.quality[i]);
        self.st.bases.remove(i); self.st.quality.remove(i); self.st.peaks.remove(i); self.st.edited.remove(i); self.st.from.remove(i);
        Ok(self.add("remove", i, &was.to_string(), "", q, reason, when, None))
    }

    /// Inserts a base before `index`, placed between its neighbours' scan positions.
    pub fn insert(&mut self, index: f64, base: Option<&str>, reason: Option<&str>, when: Option<&Value>) -> Result<LogEntry, EditError> {
        let len = self.st.bases.len();
        if index.fract() != 0.0 || !index.is_finite() || index < 0.0 || index > len as f64 {
            return bad("BAD_INDEX", format!("There is no place {} to insert before.", jsnum::to_string(index + 1.0)));
        }
        let i = index as usize;
        let b = base1(base)?;
        self.stack.push((self.st.clone(), self.log.len() + 1));
        let left = if i > 0 { Some(self.st.peaks[i - 1]) } else { None };
        let right = if i < len { Some(self.st.peaks[i]) } else { None };
        let pos = match (left, right) {
            (Some(l), Some(r)) => jsnum::round((l + r) / 2.0),
            (Some(l), None) => l + self.sp,
            (None, Some(r)) => 0f64.max(r - self.sp),
            (None, None) => 0.0,
        };
        self.st.bases.insert(i, b); self.st.quality.insert(i, 0.0); self.st.peaks.insert(i, pos); self.st.edited.insert(i, true); self.st.from.insert(i, -1);
        Ok(self.add("insert", i, "", &b.to_string(), 0.0, reason, when, None))
    }

    /// Takes back the last change that is still in force; the history keeps both lines.
    pub fn undo(&mut self, when: Option<&Value>) -> Result<LogEntry, EditError> {
        let Some((st, n)) = self.stack.pop() else { return bad("NOTHING_TO_UNDO", "There is no change to undo.".into()) };
        self.st = st;
        Ok(self.add("undo", 0, "", "", 0.0, Some(&format!("undid change {}", n)), when, Some(n)))
    }

    /// The working copy.
    pub fn current(&self) -> Current {
        Current {
            length: self.trace.length, bases: self.st.bases.iter().collect(), quality: self.st.quality.clone(), peaks: self.st.peaks.clone(),
            edited: self.st.edited.clone(), orig_index: self.st.from.clone(), traces: self.trace.traces.clone(),
        }
    }

    /// The read as it was called.
    pub fn original(&self) -> Original { Original { bases: self.orig_bases.iter().collect(), quality: self.orig_quality.clone(), peaks: self.orig_peaks.clone() } }

    /// What differs from the original: inserted, changed and removed bases.
    pub fn diff(&self) -> Vec<DiffEntry> {
        let mut out = Vec::new();
        let seen: std::collections::HashSet<i64> = self.st.from.iter().cloned().filter(|i| *i >= 0).collect();
        for (i, b) in self.st.bases.iter().enumerate() {
            let f = self.st.from[i];
            if f < 0 { out.push(DiffEntry { kind: "inserted".into(), index: i, was: String::new(), now: b.to_string() }) }
            else if *b != self.orig_bases[f as usize] { out.push(DiffEntry { kind: "changed".into(), index: i, was: self.orig_bases[f as usize].to_string(), now: b.to_string() }) }
        }
        for (i, b) in self.orig_bases.iter().enumerate() {
            if !seen.contains(&(i as i64)) { out.push(DiffEntry { kind: "removed".into(), index: i, was: b.to_string(), now: String::new() }) }
        }
        out
    }

    /// The change log so far.
    pub fn log(&self) -> Vec<LogEntry> { self.log.clone() }

    /// Is there a change to undo?
    pub fn can_undo(&self) -> bool { !self.stack.is_empty() }

    /// The log as text: the original length, the changes and the undone ones.
    pub fn log_text(&self) -> String {
        let undone = self.log.iter().filter(|e| e.op == "undo").count();
        let changes = self.log.iter().filter(|e| e.op != "undo").count();
        let mut lines = vec![
            "Change log for the base calls of this read".to_string(),
            format!("Read as called: {} bases. Now: {} bases. Changes recorded: {} ({} undone).", self.orig_bases.len(), self.st.bases.len(), changes, undone),
            "An edited base has quality 0; the four trace channels are the instrument's own and are not changed.".to_string(),
        ];
        let num = |x: f64| jsnum::to_string(x);
        for e in &self.log {
            let mut s = format!("{}. ", e.n);
            s.push_str(&match e.op.as_str() {
                "set" => format!("base {} {} -> {} (quality was {})", num(e.index), e.was, e.now, num(e.quality_before)),
                "remove" => format!("removed base {} ({}, quality {})", num(e.index), e.was, num(e.quality_before)),
                "insert" => format!("inserted {} before base {}", e.now, num(e.index)),
                _ => format!("undo of change {}", e.undoes.unwrap_or(0)),
            });
            if !e.reason.is_empty() && e.op != "undo" { s.push_str(&format!("; reason: {}", e.reason)) }
            let at_truthy = match &e.at { Value::Null => false, Value::Bool(b) => *b, Value::String(t) => !t.is_empty(), Value::Number(n) => n.as_f64() != Some(0.0), _ => true };
            if at_truthy { s.push_str(&format!(" [{}]", match &e.at { Value::String(t) => t.clone(), other => other.to_string() })) }
            lines.push(s);
        }
        lines.join("\n")
    }
}
