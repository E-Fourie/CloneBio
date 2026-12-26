//! The rows view as numbers: a sequence cut into lines of a number of bases the person chooses, with a lane for every
//! annotation and for the amino acids under every coding annotation. Port of `main:app/js/core/rows.js`.
//!
//! Nothing here draws or touches the page, so the same model feeds the scrolling view, the print pages and the SVG and PDF
//! files, and is tested without a window.
//!
//!   - [`build_model`] gives a [`Model`]; `model.row(i)` is one line: its bases, the annotations clipped to it (`c0` and `c1`
//!     are columns inside the row, `c1` exclusive; `starts_here` / `ends_here` say whether the real start / end of the part is in
//!     this row) and the amino acids under the coding annotations.
//!   - [`clamp_per_row`] is the bases per line the view allows (10 to 500), 60 when it is not a number.
//!   - [`heights`] is the top of every row for the given line heights (virtual scrolling); [`window_rows`] the rows that have to
//!     exist for a scroll position; [`pages`] rows grouped into pages for printing (a row never splits across pages).
//!   - [`codons_of`] is the amino acids of a coding annotation, each with its middle base.

use crate::layout::{self, LaneItem, Span};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

use crate::dna;
use crate::edit::{Document, Feature, Location};

pub const MIN_PER_ROW: f64 = 10.0;
pub const MAX_PER_ROW: f64 = 500.0;
pub const DEFAULT_PER_ROW: f64 = 60.0;

/// `Math.round(Number(v))` clamped to the lines the view allows; 60 when `v` is not a finite number.
pub fn clamp_per_row(v: f64) -> f64 {
    let x = (v + 0.5).floor();
    if !x.is_finite() { return DEFAULT_PER_ROW }
    x.clamp(MIN_PER_ROW, MAX_PER_ROW)
}

/// A part's plain intervals (one that runs over the origin gives two), through `layout::intervals`.
fn intervals(from: i64, to: i64, n: i64) -> Vec<(i64, i64)> {
    layout::intervals(Span { from: from as f64, to: to as f64 }, n as f64).iter().map(|iv| (iv[0] as i64, iv[1] as i64)).collect()
}

/// Gives each item a lane (0, 1, 2 ...) so that items sharing a lane never overlap: `layout::assign_lanes`.
fn assign_lanes(items: &[&[Location]], n: i64) -> Vec<usize> {
    let lane_items: Vec<LaneItem> = items.iter().map(|parts| LaneItem { parts: parts.iter().map(|p| Span { from: p.from as f64, to: p.to as f64 }).collect() }).collect();
    layout::assign_lanes(&lane_items, n as f64)
}

/// One amino acid of a coding annotation: `pos` is its middle base, `lo..=hi` the span of its bases.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Codon { pub pos: i64, pub lo: i64, pub hi: i64, pub aa: String, pub index: usize }

/// `parseInt(text, 10)`: the leading integer of the text, or `None` for NaN.
fn parse_int(v: Option<&Value>) -> Option<i64> {
    let s = match v? { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => return None };
    let t = s.trim_start_matches(crate::edit::js_is_whitespace);
    let (neg, t) = match t.strip_prefix('-') { Some(r) => (true, r), None => (false, t.strip_prefix('+').unwrap_or(t)) };
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { return None }
    let x: i64 = digits.parse().ok()?;
    Some(if neg { -x } else { x })
}

/// Amino acids of a coding feature, each with the position of its middle base. Every base of the feature in sequence order,
/// part after part; a feature on the other strand is read from its far end back, so the frame carries on across the gaps between parts.
pub fn codons_of(seq: &str, f: &Feature) -> Vec<Codon> {
    let n = seq.len() as i64;
    let sb = seq.as_bytes();
    let mut tp: Vec<i64> = Vec::new();
    for l in &f.locations {
        if l.from > l.to { for i in l.from..n { tp.push(i) } for i in 0..l.to { tp.push(i) } } else { for i in l.from..l.to { tp.push(i) } }
    }
    let minus = f.strand.is_some_and(|s| s < 0);
    if minus { tp.reverse() }
    // parseInt(((f.qualifiers && f.qualifiers.codon_start) || ['1'])[0], 10): a falsy value gives the default, a list gives its first
    // item (an empty list reads as NaN), a text gives its first character, and a number has no [0]
    let cs = match f.qualifiers.get("codon_start") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => Some(1),
        Some(Value::String(s)) if s.is_empty() => Some(1),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Some(1),
        Some(Value::Array(a)) => parse_int(a.first()),
        Some(Value::String(s)) => s.chars().next().and_then(|c| parse_int(Some(&Value::String(c.to_string())))),
        _ => None,
    };
    if cs == Some(2) || cs == Some(3) { tp = tp[(cs.unwrap() as usize - 1).min(tp.len())..].to_vec() }
    let mut out = Vec::new();
    let mut j = 0;
    while j + 3 <= tp.len() {
        let mut codon = Vec::with_capacity(3);
        let mut bad = false;
        for k in 0..3 {
            match sb.get(tp[j + k] as usize).filter(|_| tp[j + k] >= 0) { Some(&b) => codon.push(if minus { dna::complement_base(b) } else { b }), None => { bad = true; codon.push(b'N') } }
        }
        let (a, b, c) = (tp[j], tp[j + 1], tp[j + 2]);
        let (mut lo, mut hi) = (a.min(b).min(c), a.max(b).max(c));
        if hi - lo != 2 { lo = b; hi = b }
        let aa = if bad { b'X' } else { dna::codon_to_aa(&codon) };
        out.push(Codon { pos: b, lo, hi, aa: (aa as char).to_string(), index: j / 3 });
        j += 3;
    }
    out
}

/// Options for [`build_model`] (defaults: 60 per row, groups of 10, translations on, complement off, 40 lanes).
#[derive(Debug, Clone)]
pub struct Opts { pub per_row: f64, pub group: f64, pub translations: bool, pub complement: bool, pub max_lanes: usize }

impl Default for Opts {
    fn default() -> Self { Opts { per_row: DEFAULT_PER_ROW, group: 10.0, translations: true, complement: false, max_lanes: 40 } }
}

/// An annotation clipped to one row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowFeature {
    #[serde(skip_serializing_if = "Option::is_none")] pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")] pub name: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")] pub type_: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub strand: Option<i64>,
    pub lane: usize,
    pub c0: i64,
    pub c1: i64,
    #[serde(rename = "startsHere")] pub starts_here: bool,
    #[serde(rename = "endsHere")] pub ends_here: bool,
}

/// An amino acid under a row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowCodon { pub col: i64, pub aa: String, pub index: usize }

/// The amino acids of one coding annotation in one row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowTranslation {
    #[serde(skip_serializing_if = "Option::is_none")] pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")] pub name: Option<String>,
    pub lane: usize,
    pub codons: Vec<RowCodon>,
}

/// One line of the view.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub index: i64,
    pub from: i64,
    pub to: i64,
    pub seq: String,
    pub comp: String,
    pub features: Vec<RowFeature>,
    pub translations: Vec<RowTranslation>,
    #[serde(rename = "featureLanes")] pub feature_lanes: usize,
    #[serde(rename = "translationLanes")] pub translation_lanes: usize,
}

struct Entry { fi: usize, a: i64, b: i64 }

/// The rows of a sequence, built without drawing anything. Ask for a row with [`Model::row`].
pub struct Model {
    pub n: i64,
    pub per_row: i64,
    pub group: f64,
    pub row_count: i64,
    pub feature_lanes: usize,
    pub translation_lanes: usize,
    pub translations: bool,
    pub complement: bool,
    seq: String,
    is_dna: bool,
    max_lanes: usize,
    list: Vec<Feature>,
    lane_of: Vec<usize>,
    by_row: HashMap<i64, Vec<Entry>>,
    t_by_row: HashMap<i64, Vec<(usize, Codon)>>,
    t_lane_of: HashMap<usize, usize>,
}

/// Builds the rows model of a document.
pub fn build_model(doc: &Document, opts: Option<Opts>) -> Model {
    let o = opts.unwrap_or_default();
    let per_row = clamp_per_row(o.per_row) as i64;
    let seq = doc.seq.clone();
    let n = seq.len() as i64;
    let row_count = if n > 0 { (n + per_row - 1) / per_row } else { 0 };
    let is_dna = !doc.is_protein();
    let list: Vec<Feature> = doc.features.iter().filter(|f| f.type_.as_deref() != Some("source") && !f.locations.is_empty()).cloned().collect();
    // lanes: one assignment for the whole sequence, so a long annotation keeps its lane from row to row
    let lane_of = if list.is_empty() { vec![] } else { assign_lanes(&list.iter().map(|f| f.locations.as_slice()).collect::<Vec<_>>(), n) };
    // which annotations touch which rows
    let mut by_row: HashMap<i64, Vec<Entry>> = HashMap::new();
    for (fi, f) in list.iter().enumerate() {
        for l in &f.locations {
            for (iv0, iv1) in intervals(l.from, l.to, n) {
                let b = iv1.max(iv0 + 1);
                let mut r = iv0.div_euclid(per_row);
                while r <= (b - 1).div_euclid(per_row) && r < row_count { by_row.entry(r).or_default().push(Entry { fi, a: iv0, b: iv1 }); r += 1 }
            }
        }
    }
    // amino acids, worked out once for each coding annotation and filed under the row of each letter
    let mut trans: Vec<usize> = Vec::new();
    let mut t_by_row: HashMap<i64, Vec<(usize, Codon)>> = HashMap::new();
    if o.translations && is_dna {
        for (fi, f) in list.iter().enumerate() {
            if f.type_.as_deref() != Some("CDS") { continue }
            let codons = codons_of(&seq, f);
            if codons.is_empty() { continue }
            trans.push(fi);
            for c in codons {
                let r = (row_count - 1).min(c.pos.div_euclid(per_row));
                t_by_row.entry(r).or_default().push((fi, c));
            }
        }
    }
    // lanes for the amino-acid lines: coding annotations that overlap each other need their own line
    let t_lane = if trans.is_empty() { vec![] } else { assign_lanes(&trans.iter().map(|&fi| list[fi].locations.as_slice()).collect::<Vec<_>>(), n) };
    let t_lane_of: HashMap<usize, usize> = trans.iter().enumerate().map(|(i, &fi)| (fi, t_lane[i])).collect();
    let feature_lanes = if lane_of.is_empty() { 0 } else { o.max_lanes.min(lane_of.iter().max().unwrap() + 1) };
    let translation_lanes = if t_lane.is_empty() { 0 } else { o.max_lanes.min(t_lane.iter().max().unwrap() + 1) };
    Model {
        n, per_row, group: o.group, row_count, feature_lanes, translation_lanes, translations: o.translations && is_dna, complement: o.complement && is_dna,
        seq, is_dna, max_lanes: o.max_lanes, list, lane_of, by_row, t_by_row, t_lane_of,
    }
}

impl Model {
    /// Row `i`. Errors with "There is no row i." outside `0..row_count`.
    pub fn row(&self, i: i64) -> Result<Row, String> {
        if !(i >= 0 && i < self.row_count) { return Err(format!("There is no row {i}.")) }
        let from = i * self.per_row;
        let to = self.n.min(from + self.per_row);
        let mut feats: Vec<RowFeature> = Vec::new();
        for e in self.by_row.get(&i).map(|v| v.as_slice()).unwrap_or(&[]) {
            let f = &self.list[e.fi];
            let lane = self.lane_of[e.fi];
            if lane >= self.max_lanes { continue }
            let a = e.a.max(from);
            let b = e.b.max(e.a + 1).min(to);
            if b <= a { continue }
            feats.push(RowFeature { id: f.id.clone(), name: f.name.clone(), type_: f.type_.clone(), color: f.color.clone(), strand: f.strand, lane, c0: a - from, c1: b - from, starts_here: e.a >= from, ends_here: e.b <= to });
        }
        feats.sort_by(|p, q| p.lane.cmp(&q.lane).then(p.c0.cmp(&q.c0)));
        let mut order: Vec<usize> = Vec::new();
        let mut groups: HashMap<usize, RowTranslation> = HashMap::new();
        for (fi, c) in self.t_by_row.get(&i).map(|v| v.as_slice()).unwrap_or(&[]) {
            let lane = self.t_lane_of[fi];
            if lane >= self.max_lanes { continue }
            let g = groups.entry(*fi).or_insert_with(|| { order.push(*fi); RowTranslation { id: self.list[*fi].id.clone(), name: self.list[*fi].name.clone(), lane, codons: vec![] } });
            g.codons.push(RowCodon { col: c.pos - from, aa: c.aa.clone(), index: c.index });
        }
        let mut ts: Vec<RowTranslation> = order.into_iter().map(|fi| { let mut g = groups.remove(&fi).unwrap(); g.codons.sort_by_key(|c| c.col); g }).collect();
        ts.sort_by_key(|t| t.lane);
        let top = crate::edit::u16_slice(&self.seq, from as usize, to as usize);
        Ok(Row {
            index: i, from, to, comp: if self.complement && self.is_dna { dna::complement(&top) } else { String::new() }, seq: top,
            feature_lanes: feats.iter().map(|x| x.lane + 1).max().unwrap_or(0), translation_lanes: ts.iter().map(|x| x.lane + 1).max().unwrap_or(0),
            features: feats, translations: ts,
        })
    }
}

/// The line heights used by [`heights`]: base line, strand line, each feature lane, each amino-acid lane, and the gap after the row.
#[derive(Debug, Clone, Copy)]
pub struct Sizes { pub base: f64, pub comp: f64, pub feature_lane: f64, pub trans_lane: f64, pub gap: f64 }

impl Default for Sizes {
    fn default() -> Self { Sizes { base: 18.0, comp: 16.0, feature_lane: 16.0, trans_lane: 16.0, gap: 10.0 } }
}

/// The top of every row, and the total height.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Heights { pub tops: Vec<f64>, pub total: f64 }

/// The top of every row for given heights. Rows with fewer lanes are shorter, which keeps long sequences compact.
pub fn heights(m: &Model, sizes: Option<Sizes>) -> Heights {
    let s = sizes.unwrap_or_default();
    let mut tops = vec![0.0f64; m.row_count as usize + 1];
    for i in 0..m.row_count as usize {
        let r = m.row(i as i64).unwrap();
        tops[i + 1] = tops[i] + s.base + if m.complement { s.comp } else { 0.0 } + r.feature_lanes as f64 * s.feature_lane + r.translation_lanes as f64 * s.trans_lane + s.gap;
    }
    let total = tops[m.row_count as usize];
    Heights { tops, total }
}

/// The rows to build for a scroll position: `first` to `last` inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RowSpan { pub first: i64, pub last: i64 }

/// The rows that have to exist for a scroll position (binary search; last is inclusive), plus `overscan` (default 2) above and below.
pub fn window_rows(tops: &[f64], scroll_top: f64, view_height: f64, overscan: Option<i64>) -> RowSpan {
    let count = tops.len() as i64 - 1;
    let extra = overscan.unwrap_or(2);
    if count <= 0 { return RowSpan { first: 0, last: -1 } }
    let at = |y: f64| -> i64 {
        let (mut lo, mut hi) = (0i64, count - 1);
        while lo < hi { let mid = (lo + hi + 1) >> 1; if tops[mid as usize] <= y { lo = mid } else { hi = mid - 1 } }
        lo
    };
    RowSpan { first: (at(scroll_top.max(0.0)) - extra).max(0), last: (count - 1).min(at((scroll_top + view_height).max(0.0)) + extra) }
}

/// Rows grouped into pages of at most `page_height`; a row taller than a page gets a page of its own.
pub fn pages(m: &Model, sizes: Option<Sizes>, page_height: f64) -> Vec<RowSpan> {
    let tops = heights(m, sizes).tops;
    let mut out = Vec::new();
    let mut first = 0usize;
    for i in 0..m.row_count as usize {
        if i > first && tops[i + 1] - tops[first] > page_height { out.push(RowSpan { first: first as i64, last: i as i64 - 1 }); first = i }
    }
    if m.row_count > 0 { out.push(RowSpan { first: first as i64, last: m.row_count - 1 }) }
    out
}
