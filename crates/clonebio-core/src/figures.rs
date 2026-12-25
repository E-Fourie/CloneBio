//! Figures for saving and printing: the map, the rows and the gel as scenes (see `scene`), ready to be written as SVG or PDF.
//! Port of `main:app/js/core/figures.js`.
//!
//! These are drawn from the document's numbers, not from the screen, so a figure comes out the same size whatever the window is, and every
//! name, number and label is real text. Nothing here touches the page.
//!
//! The JS leans on two modules, `rows` (the rows view as numbers, used here) and `gel` (how far a band runs, see below).

use crate::a11y;
use crate::charts::{self, CurvePlotSpec, DotPlotSpec};
use crate::layout::{self, LaneItem, Span};
use crate::scene::{JsMath, self, arc, js_max, js_min, js_num, js_round, js_sort, locale_en, safe_colour, text_width, Cmd, Item, PathItem, Rect, Scene, Text};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const TAU: f64 = std::f64::consts::PI * 2.0;
const INK: &str = "#1c2430";
const MUTED: &str = "#5d6877";
const LINE: &str = "#98a2b0";
const OUTLINE: &str = "#4a5565";
const PRIMER: &str = "#3f7d3a";

// ── the document, as far as figures read it ─────────────────────────────────────

fn undefined() -> String { "undefined".to_string() }

/// One part of an annotation's location: `from` to `to`, 0-based and half-open; `from > to` runs over the origin of a circular sequence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loc {
    pub from: i64,
    pub to: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Loc {
    pub fn new(from: i64, to: i64) -> Loc { Loc { from, to, extra: Map::new() } }
}

/// An annotation. Anything else in the JS object (qualifiers other than codon_start, notes, ...) is carried in `extra` untouched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(default = "undefined")]
    pub name: String,
    #[serde(rename = "type", default = "undefined")]
    pub ftype: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strand: Option<f64>,
    #[serde(default)]
    pub locations: Vec<Loc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qualifiers: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A sequence document, as far as figures read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    #[serde(default = "undefined")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub molecule: Option<String>,
    #[serde(default)]
    pub seq: String,
    #[serde(default)]
    pub circular: bool,
    #[serde(default)]
    pub features: Vec<Feature>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Feature {
    fn strand_nonzero(&self) -> bool { self.strand != Some(0.0) }
    fn strand_pos(&self) -> bool { self.strand.is_some_and(|s| s > 0.0) }
    fn strand_neg(&self) -> bool { self.strand.is_some_and(|s| s < 0.0) }
}

fn seq_len(doc: &Doc) -> usize { doc.seq.encode_utf16().count() }

/// `clip`: cut text to `k` UTF-16 units with an ellipsis when it is longer.
fn clip(s: &str, k: f64) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    if (u.len() as f64) > k { format!("{}…", String::from_utf16_lossy(&u[..(js_max(&[1.0, k - 1.0]) as usize).min(u.len())])) } else { s.to_string() }
}

fn fmt(v: f64) -> String { locale_en(v) }
fn unit(doc: &Doc) -> &'static str { if doc.molecule.as_deref() == Some("protein") { "aa" } else { "bp" } }

fn feat_fill(f: &Feature, palette: &str) -> String {
    let c = a11y::palette_colour(palette, &f.ftype).map(|s| s.to_string()).or_else(|| f.color.clone().filter(|c| !c.is_empty()));
    safe_colour(c.as_deref(), Some("#b8bec6"))
}

fn tip_text(f: &Feature, n: usize) -> String { a11y::describe_feature(f, n as i64, None) }
fn listed(doc: &Doc) -> Vec<&Feature> { doc.features.iter().filter(|f| f.ftype != "source" && !f.locations.is_empty()).collect() }

#[derive(Clone, Copy)]
struct Part { from: f64, to: f64, whole: usize }

fn parts_of(f: &Feature, n: usize) -> Vec<Part> {
    let mut out = vec![];
    for (li, l) in f.locations.iter().enumerate() {
        for iv in layout::intervals(Span { from: l.from as f64, to: l.to as f64 }, n as f64) { out.push(Part { from: iv[0], to: js_max(&[iv[1], iv[0] + 1.0]), whole: li }) }
    }
    out
}

fn widest(parts: &[Part]) -> Part {
    let mut b = parts[0];
    for q in parts { if q.to - q.from > b.to - b.from { b = *q } }
    b
}

fn desc_of(doc: &Doc, extra: &str) -> String {
    let protein = doc.molecule.as_deref() == Some("protein");
    format!("Map of {}, {} {}{}, {} annotations{}.", doc.name, fmt(seq_len(doc) as f64), unit(doc),
        if protein { String::new() } else { format!(", {}", if doc.circular { "circular" } else { "linear" }) }, listed(doc).len(), extra)
}

// ── the map ─────────────────────────────────────────────────────────────────────

/// An annular sector from angle a0 to a1 (radians, clockwise from the top) between radii r0 and r1, with an arrow head at one end when `tip`
/// is "end" or "start".
pub fn sector(cx: f64, cy: f64, r0: f64, r1: f64, a0: f64, a1: f64, tip: Option<&str>, head: f64) -> Vec<Cmd> {
    let p = |r: f64, a: f64| (cx + r * a.js_sin(), cy - r * a.js_cos());
    let rm = (r0 + r1) / 2.0;
    let mut d = vec![];
    let e0 = if tip == Some("start") { a0 + head } else { a0 };
    let e1 = if tip == Some("end") { a1 - head } else { a1 };
    let m = |q: (f64, f64)| Cmd::M(q.0, q.1);
    let l = |q: (f64, f64)| Cmd::L(q.0, q.1);
    d.push(m(p(r1, e0)));
    d.extend(arc(cx, cy, r1, e0, e1));
    if tip == Some("end") { d.push(l(p(rm, a1))); d.push(l(p(r0, e1))) } else { d.push(l(p(r0, e1))) }
    // back along the inner edge
    d.extend(arc(cx, cy, r0, e1, e0));
    if tip == Some("start") { d.push(l(p(rm, a0))); d.push(l(p(r1, e0))) }
    d.push(Cmd::Z);
    d
}

/// An enzyme site to mark on the map: its name, where it cuts, and how many sites the enzyme has.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SiteMark {
    pub name: String,
    pub pos: Option<f64>,
    pub count: Option<f64>,
}

/// Options of `map_scene`: enzyme sites to mark, the palette ("standard" or "safe"), whether to show primers, and a width for a linear map (0 for the default).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct MapOpts {
    pub sites: Vec<SiteMark>,
    pub palette: String,
    pub primers: bool,
    pub width: f64,
}

impl Default for MapOpts {
    fn default() -> Self { MapOpts { sites: vec![], palette: "standard".into(), primers: true, width: 0.0 } }
}

fn txt(x: f64, y: f64, s: &str, size: f64, anchor: Option<&str>, fill: &str, bold: Option<bool>, title: Option<String>) -> Item {
    Item::Text(Text { x, y, s: s.to_string(), size: Some(size), anchor: anchor.map(|a| a.to_string()), fill: Some(fill.to_string()), bold, title, ..Default::default() })
}

fn path_item(d: Vec<Cmd>, fill: &str, stroke: &str, sw: f64, title: Option<String>) -> Item {
    Item::Path(PathItem { d, fill: Some(fill.to_string()), stroke: Some(stroke.to_string()), sw: Some(sw), title, ..Default::default() })
}

/// The map of a sequence as a scene: a ring for a circular sequence, a bar for a linear one, with annotations in lanes, a ruler and enzyme sites.
pub fn map_scene<'a>(doc: &'a Doc, opts: &MapOpts) -> Scene {
    let n = seq_len(doc);
    let nf = n as f64;
    let mut items: Vec<Item> = vec![];
    let feats: Vec<&Feature> = listed(doc).into_iter().filter(|f| opts.primers || f.ftype != "primer_bind").collect();
    let protein = doc.molecule.as_deref() == Some("protein");
    let title = |items: &mut Vec<Item>, y: f64| {
        items.push(txt(24.0, y, &clip(&doc.name, 60.0), 18.0, None, INK, Some(true), None));
        items.push(txt(24.0, y + 20.0, &format!("{} {}{}", fmt(nf), unit(doc), if protein { String::new() } else { format!(" · {}", if doc.circular { "circular" } else { "linear" }) }), 12.0, None, MUTED, None, None));
    };
    if n == 0 {
        return Scene { width: 400.0, height: 120.0, title: Some(doc.name.clone()), description: Some(desc_of(doc, "")), items: vec![txt(24.0, 40.0, &format!("{} has no sequence yet.", doc.name), 14.0, None, INK, None, None)] };
    }
    let sites: Vec<(&SiteMark, f64)> = opts.sites.iter().filter_map(|s| s.pos.filter(|p| p.is_finite()).map(|p| (s, p))).collect();
    let site_text = |s: &(&SiteMark, f64)| format!("{} ({})", s.0.name, fmt(s.1));
    let extra = if sites.is_empty() { String::new() } else { format!(", {} enzyme sites", sites.len()) };

    if doc.circular {
        let lanes = if feats.is_empty() { vec![] } else { layout::assign_lanes(&feats.iter().map(|f| LaneItem { parts: f.locations.iter().map(|l| Span { from: l.from as f64, to: l.to as f64 }).collect() }).collect::<Vec<_>>(), nf) };
        let lane_count = if lanes.is_empty() { 1 } else { lanes.iter().max().unwrap() + 1 };
        let (r, band, lane_w, label_pad) = (190.0, 20.0, 26.0, 150.0);
        let outer = r + (lane_count as f64 - 1.0) * lane_w + band / 2.0 + 14.0;
        let w = js_round(2.0 * (outer + label_pad));
        let h = js_round(2.0 * outer + 150.0);
        let (cx, cy) = (w / 2.0, 70.0 + outer + 20.0);
        let p = |r: f64, a: f64| (cx + r * a.js_sin(), cy - r * a.js_cos());
        let ang = |pos: f64| (pos / nf) * TAU;
        title(&mut items, 30.0);
        items.push(Item::Circle(scene::Circle { cx, cy, r, fill: Some("none".into()), stroke: Some(INK.into()), sw: Some(3.0), ..Default::default() }));
        // ruler inside the ring
        let step = layout::tick_step(nf, Some(12.0));
        let mut pos = 0.0;
        while pos < nf {
            let a = ang(pos);
            let (p0, p1) = (p(r - 14.0, a), p(r - 8.0, a));
            items.push(scene::line_item(p0.0, p0.1, p1.0, p1.1, LINE, 1.0));
            if pos > 0.0 { let q = p(r - 26.0, a); items.push(scene::text_item(q.0, q.1 + 3.5, &fmt(pos), 9.5, Some("middle"), MUTED)) }
            pos += step;
        }
        items.push(txt(cx, cy - 4.0, &clip(&doc.name, 28.0), 15.0, Some("middle"), INK, Some(true), None));
        items.push(scene::text_item(cx, cy + 16.0, &format!("{} {}", fmt(nf), unit(doc)), 12.0, Some("middle"), MUTED));
        // annotations in lanes outside the ring, then their names in columns on each side
        struct Label { a: f64, r1: f64, text: String, title: String, site: bool }
        let mut labels: Vec<(usize, f64, f64)> = vec![];
        for (i, f) in feats.iter().enumerate() {
            let rr = r + lanes[i] as f64 * lane_w;
            let (r0, r1) = (rr - band / 2.0, rr + band / 2.0);
            let parts = parts_of(f, n);
            let tip_part = f.locations.len() - 1;
            let fill = if f.ftype == "primer_bind" { PRIMER.to_string() } else { feat_fill(f, &opts.palette) };
            for q in &parts {
                let (a0, mut a1) = (ang(q.from), ang(q.to));
                if a1 - a0 < 0.004 { a1 = a0 + 0.004 }
                if a1 - a0 > TAU - 0.004 { a1 = a0 + TAU - 0.004 }
                let is_tip = f.strand_nonzero() && q.whole == tip_part;
                let tip = if is_tip { Some(if f.strand_pos() { "end" } else { "start" }) } else { None };
                items.push(path_item(sector(cx, cy, r0, r1, a0, a1, tip, js_min(&[18.0 / rr, (a1 - a0) * 0.7])), &fill, OUTLINE, 0.8, Some(tip_text(f, n))));
            }
            let wd = widest(&parts);
            labels.push((i, ang((wd.from + wd.to) / 2.0), r1));
        }
        let side_x = outer + 24.0;
        let place = |list: Vec<&Label>, side: f64, items: &mut Vec<Item>| {
            let mut sorted: Vec<&Label> = list;
            js_sort(&mut sorted, |a, b| (cy - 1.0 * a.a.js_cos()) - (cy - 1.0 * b.a.js_cos()));
            let ys = layout::pack_column(&sorted.iter().map(|l| cy - l.a.js_cos() * (outer * 0.8)).collect::<Vec<_>>(), 15.0);
            for (k, l) in sorted.iter().enumerate() {
                let from = p(if l.r1 != 0.0 { l.r1 } else { r }, l.a);
                let (x, y) = (cx + side * side_x, ys[k]);
                items.push(scene::line_item(from.0, from.1, x - side * 4.0, y - 3.0, LINE, 0.7));
                items.push(txt(x, y, &l.text, 11.0, Some(if side > 0.0 { "start" } else { "end" }), if l.site { "#1d5fa8" } else { INK }, Some(l.site), Some(l.title.clone())));
            }
        };
        let mut all: Vec<Label> = labels.iter().map(|(i, a, r1)| Label { a: *a, r1: r1 + band / 2.0, text: clip(&feats[*i].name, 26.0), title: tip_text(feats[*i], n), site: false }).collect();
        for s in &sites { all.push(Label { a: ang(s.1), r1: r + 3.0, text: site_text(s), site: true, title: format!("{} cuts after base {}", s.0.name, fmt(s.1)) }) }
        place(all.iter().filter(|l| l.a.js_sin() >= 0.0).collect(), 1.0, &mut items);
        place(all.iter().filter(|l| l.a.js_sin() < 0.0).collect(), -1.0, &mut items);
        return Scene { width: w, height: h, title: Some(format!("{} map", doc.name)), description: Some(desc_of(doc, &extra)), items };
    }

    // linear
    let w = js_max(&[640.0, if opts.width != 0.0 && !opts.width.is_nan() { opts.width } else { 1000.0 }]);
    let (m, bar_h, lane, row_h) = (56.0, 20.0, 28.0, 16.0);
    let span = w - 2.0 * m;
    let x = |p: f64| m + (p / nf) * span;
    let bp_of = |px: f64| (px * nf) / span;
    let tw = |t: &str, k: f64| text_width(t, k, Some("sans"), false);
    // enzyme labels on the lowest row where they do not touch
    struct Ord<'a> { s: &'a SiteMark, pos: f64, x: f64, w: f64, row: usize }
    let mut order: Vec<Ord> = sites.iter().map(|s| Ord { s: s.0, pos: s.1, x: x(s.1), w: tw(&site_text(s), 11.0) + 8.0, row: 0 }).collect();
    js_sort_ord(&mut order, |a, b| a.x - b.x);
    let mut row_end: Vec<f64> = vec![];
    for q in order.iter_mut() {
        let mut r = 0;
        while r < row_end.len() && row_end[r] > q.x - 4.0 { r += 1 }
        q.row = r;
        if r == row_end.len() { row_end.push(q.x + q.w) } else { row_end[r] = q.x + q.w }
    }
    let site_rows = row_end.len();
    let base = 70.0 + site_rows as f64 * row_h + 24.0;
    let fl: Vec<&Feature> = feats.iter().copied().filter(|f| f.ftype != "primer_bind").collect();
    let pl: Vec<&Feature> = feats.iter().copied().filter(|f| f.ftype == "primer_bind").collect();
    struct Info<'a> { f: &'a Feature, parts: Vec<Part>, w: Part, fits: bool, label: String, lw: f64, flip: bool, extent: Vec<Span> }
    let info = |f: &'a Feature| -> Info<'a> {
        let parts = parts_of(f, n);
        let wd = widest(&parts);
        let width = x(wd.to) - x(wd.from);
        let label = clip(&f.name, 30.0);
        let lw = tw(&label, 11.0) + 10.0;
        let fits = width > lw + 8.0;
        let flip = x(wd.to) + lw > w - 6.0;
        let extent = if fits { vec![] } else if flip { vec![Span { from: js_max(&[0.0, wd.from - bp_of(lw)]), to: wd.from }] } else { vec![Span { from: wd.to, to: js_min(&[nf, wd.to + bp_of(lw)]) }] };
        Info { f, parts, w: wd, fits, label, lw, flip, extent }
    };
    let fi: Vec<Info> = fl.iter().map(|f| info(f)).collect();
    let pi: Vec<Info> = pl.iter().map(|f| info(f)).collect();
    let spans = |q: &Info| -> Vec<Span> { q.parts.iter().map(|p| Span { from: p.from, to: p.to }).collect() };
    let f_lane = if fi.is_empty() { vec![] } else { layout::assign_lanes(&fi.iter().map(|q| { let mut v = spans(q); v.extend(q.extent.clone()); LaneItem { parts: v } }).collect::<Vec<_>>(), nf) };
    let p_lane = if pi.is_empty() { vec![] } else {
        layout::assign_lanes(&pi.iter().map(|q| {
            let mut v = spans(q);
            if !q.extent.is_empty() { v.extend(q.extent.clone()) } else { v.push(Span { from: q.w.to, to: js_min(&[nf, q.w.to + bp_of(q.lw)]) }) }
            LaneItem { parts: v }
        }).collect::<Vec<_>>(), nf)
    };
    let p_rows = if pi.is_empty() { 0 } else { p_lane.iter().max().unwrap() + 1 };
    let f_rows = if fi.is_empty() { 0 } else { f_lane.iter().max().unwrap() + 1 };
    let primer_top = base + 34.0;
    let feat_top = primer_top + p_rows as f64 * 16.0 + if p_rows > 0 { 12.0 } else { 4.0 };
    let h = feat_top + f_rows as f64 * lane + 40.0;
    title(&mut items, 30.0);
    items.push(scene::line_item(m, base, w - m, base, INK, 3.0));
    let step = layout::tick_step(nf, Some(12.0));
    let mut pos = 0.0;
    while pos <= nf {
        items.push(scene::line_item(x(pos), base + 2.0, x(pos), base + 8.0, LINE, 1.0));
        items.push(scene::text_item(x(pos), base + 21.0, &fmt(pos), 9.5, Some("middle"), MUTED));
        pos += step;
    }
    for q in &order {
        let y = base - 14.0 - q.row as f64 * row_h;
        items.push(scene::line_item(q.x, base - 2.0, q.x, y + 2.0, LINE, 0.8));
        items.push(txt(q.x + 3.0, y + 3.0, &site_text(&(q.s, q.pos)), 11.0, None, "#1d5fa8", Some(q.s.count == Some(1.0)), Some(q.s.name.clone())));
    }
    let bar = |items: &mut Vec<Item>, q: &Info, y: f64, fill: &str, h: f64, thin: bool| {
        let tip_part = q.f.locations.len() - 1;
        for p in &q.parts {
            let x1 = x(p.from);
            let x2 = js_max(&[x(p.to), x1 + 2.0]);
            let is_tip = q.f.strand_nonzero() && p.whole == tip_part;
            let head = js_min(&[if thin { 7.0 } else { 12.0 }, (x2 - x1) * 0.6]);
            let mid = y + h / 2.0;
            let d = if is_tip && q.f.strand_pos() { vec![Cmd::M(x1, y), Cmd::L(x2 - head, y), Cmd::L(x2, mid), Cmd::L(x2 - head, y + h), Cmd::L(x1, y + h), Cmd::Z] }
                else if is_tip && q.f.strand_neg() { vec![Cmd::M(x2, y), Cmd::L(x1 + head, y), Cmd::L(x1, mid), Cmd::L(x1 + head, y + h), Cmd::L(x2, y + h), Cmd::Z] }
                else { vec![Cmd::M(x1, y), Cmd::L(x2, y), Cmd::L(x2, y + h), Cmd::L(x1, y + h), Cmd::Z] };
            items.push(path_item(d, fill, OUTLINE, 0.8, Some(tip_text(q.f, n))));
        }
    };
    for (i, q) in pi.iter().enumerate() {
        let y = primer_top + p_lane[i] as f64 * 16.0;
        bar(&mut items, q, y + 3.0, PRIMER, 6.0, true);
        items.push(scene::text_item(if q.flip { x(q.w.from) - 6.0 } else { x(q.w.to) + 6.0 }, y + 10.0, &q.label, 10.0, Some(if q.flip { "end" } else { "start" }), PRIMER));
    }
    for (i, q) in fi.iter().enumerate() {
        let y = feat_top + f_lane[i] as f64 * lane;
        let fill = feat_fill(q.f, &opts.palette);
        bar(&mut items, q, y, &fill, bar_h, false);
        if q.fits { items.push(scene::text_item((x(q.w.from) + x(q.w.to)) / 2.0, y + bar_h / 2.0 + 4.0, &q.label, 11.0, Some("middle"), a11y::ink_on(&fill))) }
        else { items.push(scene::text_item(if q.flip { x(q.w.from) - 6.0 } else { x(q.w.to) + 6.0 }, y + bar_h / 2.0 + 4.0, &q.label, 11.0, Some(if q.flip { "end" } else { "start" }), INK)) }
    }
    Scene { width: w, height: h, title: Some(format!("{} map", doc.name)), description: Some(desc_of(doc, &extra)), items }
}

/// A stable sort of a list with a JS-style number comparator (a thin name for `scene::js_sort` for lists that cannot be cloned cheaply).
fn js_sort_ord<T>(v: &mut Vec<T>, cmp: impl Fn(&T, &T) -> f64) {
    // insertion sort: stable, never panics, and the lists here (enzyme sites) are short
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && cmp(&v[j - 1], &v[j]) > 0.0 { v.swap(j - 1, j); j -= 1 }
    }
}

// ── the rows model: `rows` ─────────────────────────────────────────────────────

pub use crate::rows::{clamp_per_row, Codon, DEFAULT_PER_ROW, MAX_PER_ROW, MIN_PER_ROW};

/// The sign of a strand number, as the rows model keeps it (only the sign is ever read).
fn strand_sign(s: f64) -> i64 { if s > 0.0 { 1 } else if s < 0.0 { -1 } else { 0 } }

/// A figures feature as the document model of `edit` that `rows` reads.
fn edit_feature(f: &Feature) -> crate::edit::Feature {
    crate::edit::Feature {
        id: f.id.clone(), type_: Some(f.ftype.clone()), name: Some(f.name.clone()), color: f.color.clone(), strand: f.strand.map(strand_sign),
        locations: f.locations.iter().map(|l| crate::edit::Location { from: l.from, to: l.to, ..Default::default() }).collect(),
        qualifiers: match &f.qualifiers { Some(Value::Object(m)) => m.clone(), _ => Map::new() },
        ..Default::default()
    }
}

fn edit_doc(doc: &Doc) -> crate::edit::Document {
    crate::edit::Document { name: Some(doc.name.clone()), molecule: doc.molecule.clone(), seq: doc.seq.clone(), features: doc.features.iter().map(edit_feature).collect(), ..Default::default() }
}

/// Amino acids of a coding feature, each with the position of its middle base (`rows::codons_of`).
pub fn codons_of(doc: &Doc, f: &Feature) -> Vec<Codon> { crate::rows::codons_of(&doc.seq, &edit_feature(f)) }

// ── the rows as pages ───────────────────────────────────────────────────────────

/// Options of `rows_pages`. `fit` makes one tall page (for SVG); otherwise the rows are split over pages of `page_height`.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RowsOpts {
    pub per_row: f64,
    pub group: f64,
    pub translations: bool,
    pub complement: bool,
    pub palette: String,
    pub page_width: f64,
    pub page_height: f64,
    pub margin: f64,
    pub fit: bool,
}

impl Default for RowsOpts {
    fn default() -> Self { RowsOpts { per_row: DEFAULT_PER_ROW, group: 10.0, translations: true, complement: false, palette: "standard".into(), page_width: 794.0, page_height: 1123.0, margin: 48.0, fit: false } }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowsInfo {
    pub rows: usize,
    #[serde(rename = "perRow")]
    pub per_row: usize,
    #[serde(rename = "fontSize")]
    pub font_size: f64,
    pub scaled: bool,
    pub pages: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowsPages { pub pages: Vec<Scene>, pub info: RowsInfo }

/// A sequence in lines of bases, with annotation lanes above and amino acids below each line, as one or more scenes.
pub fn rows_pages(doc: &Doc, o: &RowsOpts) -> RowsPages {
    let model = crate::rows::build_model(&edit_doc(doc), Some(crate::rows::Opts { per_row: o.per_row, group: o.group, translations: o.translations, complement: o.complement, max_lanes: 40 }));
    let per_row = model.per_row as f64;
    let groups = if o.group > 0.0 { ((per_row - 1.0) / o.group).floor() } else { 0.0 };
    let n_str = js_num(js_max(&[1.0, model.n as f64]));
    let digits = n_str.len() as f64 + if model.n >= 1000 { ((js_num(model.n as f64).len() as f64 - 1.0) / 3.0).floor() } else { 0.0 };
    // the font is as large as 11 px, and smaller when the line would not fit the page
    let avail = o.page_width - 2.0 * o.margin;
    let mut font_size = 11.0;
    let need = |fs: f64| (digits + 2.0) * 0.6 * fs + (per_row + groups) * 0.6 * fs;
    if need(font_size) > avail { font_size = js_max(&[3.0, ((avail / need(1.0)) * 10.0).floor() / 10.0]) }
    let cw = 0.6 * font_size;
    let gutter = (digits + 2.0) * cw;
    let x0 = o.margin + gutter;
    let col_x = |c: f64| x0 + (c + if o.group > 0.0 { (c / o.group).floor() } else { 0.0 }) * cw;
    let k = font_size / 11.0;
    let sizes = crate::rows::Sizes { base: 18.0 * k, comp: 16.0 * k, feature_lane: 15.0 * k, trans_lane: 15.0 * k, gap: 10.0 * k };
    let head_h = 44.0;
    let page_h = o.page_height - 2.0 * o.margin - head_h;
    let page_list = if model.row_count > 0 { crate::rows::pages(&model, Some(sizes), if o.fit { 1e9 } else { page_h }).iter().map(|p| (p.first as usize, p.last as usize)).collect::<Vec<_>>() } else { vec![] };
    let unit = unit(doc);
    let spaced = |s: &str| -> String {
        if o.group > 0.0 && o.group.fract() == 0.0 {
            let g = o.group as usize;
            let chars: Vec<char> = s.chars().collect();
            let mut out = String::new();
            let mut i = 0;
            while i < chars.len() {
                if i + g < chars.len() { out.extend(&chars[i..i + g]); out.push(' '); i += g } else { out.extend(&chars[i..]); break }
            }
            out
        } else { s.to_string() }
    };
    let make = |p: Option<(usize, usize)>, index: usize, count: usize| -> Scene {
        let mut items: Vec<Item> = vec![];
        items.push(txt(o.margin, o.margin + 14.0, &clip(&doc.name, 70.0), 14.0, None, INK, Some(true), None));
        items.push(scene::text_item(o.margin, o.margin + 32.0, &format!("{} {} · {} per line{}", fmt(model.n as f64), unit, js_num(per_row), if count > 1 { format!(" · page {} of {}", index + 1, count) } else { String::new() }), 10.0, None, MUTED));
        let mut y = o.margin + head_h;
        if let Some((first, last)) = p {
            for i in first..=last {
                let r = model.row(i as i64).unwrap();
                // annotation lanes first, then the bases, then the amino acids
                let f_top = y;
                for f in &r.features {
                    let bx = col_x(f.c0 as f64);
                    let bw = col_x(f.c1 as f64 - 1.0) + cw - bx;
                    let by = f_top + f.lane as f64 * sizes.feature_lane;
                    let h = sizes.feature_lane - 3.0 * k;
                    let fill = {
                        let fe = Feature { id: None, name: String::new(), ftype: f.type_.clone().unwrap_or_default(), color: f.color.clone(), strand: None, locations: vec![], qualifiers: None, extra: Map::new() };
                        feat_fill(&fe, &o.palette)
                    };
                    let head = js_min(&[6.0 * k, bw * 0.5]);
                    let tip_on = f.strand.is_some_and(|s| s > 0) && f.ends_here;
                    let tip_back = f.strand.is_some_and(|s| s < 0) && f.starts_here;
                    let d = if tip_on { vec![Cmd::M(bx, by), Cmd::L(bx + bw - head, by), Cmd::L(bx + bw, by + h / 2.0), Cmd::L(bx + bw - head, by + h), Cmd::L(bx, by + h), Cmd::Z] }
                        else if tip_back { vec![Cmd::M(bx + bw, by), Cmd::L(bx + head, by), Cmd::L(bx, by + h / 2.0), Cmd::L(bx + head, by + h), Cmd::L(bx + bw, by + h), Cmd::Z] }
                        else { vec![Cmd::M(bx, by), Cmd::L(bx + bw, by), Cmd::L(bx + bw, by + h), Cmd::L(bx, by + h), Cmd::Z] };
                    items.push(path_item(d, &fill, OUTLINE, 0.6, Some(format!("{} {}", f.type_.clone().unwrap_or_default(), f.name.clone().unwrap_or_default()))));
                    let label = format!("{}{}", if f.starts_here { "" } else { "< " }, f.name.clone().unwrap_or_default());
                    let fit = ((bw - 4.0) / (0.6 * js_max(&[5.0, font_size - 1.0]))).floor();
                    if fit >= 2.0 { items.push(scene::text_item(bx + 2.0, by + h - 2.5 * k, &clip(&label, fit), js_max(&[4.0, font_size - 1.5]), None, a11y::ink_on(&fill))) }
                }
                y = f_top + r.feature_lanes as f64 * sizes.feature_lane;
                let base_y = y + 13.0 * k;
                items.push(Item::Text(Text { x: o.margin + gutter - cw * 1.5, y: base_y, s: fmt(r.from as f64 + 1.0), size: Some(font_size), anchor: Some("end".into()), fill: Some(MUTED.into()), font: Some("mono".into()), ..Default::default() }));
                items.push(Item::Text(Text { x: x0, y: base_y, s: spaced(&r.seq), size: Some(font_size), font: Some("mono".into()), fill: Some(INK.into()), ..Default::default() }));
                y += sizes.base;
                if model.complement {
                    items.push(Item::Text(Text { x: x0, y: y + 11.0 * k, s: spaced(&r.comp), size: Some(font_size), font: Some("mono".into()), fill: Some(MUTED.into()), ..Default::default() }));
                    y += sizes.comp;
                }
                for t in &r.translations {
                    let ty = y + t.lane as f64 * sizes.trans_lane + 11.0 * k;
                    for c in &t.codons {
                        items.push(Item::Text(Text { x: col_x(c.col as f64) + cw / 2.0, y: ty, s: c.aa.clone(), size: Some(font_size), font: Some("mono".into()), anchor: Some("middle".into()), fill: Some(if c.aa == "*" { "#a12c2c" } else { INK }.into()), ..Default::default() }));
                    }
                }
                y += r.translation_lanes as f64 * sizes.trans_lane + sizes.gap;
            }
        }
        Scene {
            width: o.page_width, height: if o.fit { js_max(&[120.0, y + o.margin]) } else { o.page_height },
            title: Some(format!("{} rows{}", doc.name, if count > 1 { format!(", page {}", index + 1) } else { String::new() })),
            description: Some(format!("Rows of {}, {} {} per line.", doc.name, js_num(per_row), unit)), items,
        }
    };
    let mut pages = vec![];
    if page_list.is_empty() { pages.push(make(None, 0, 1)) }
    for (i, p) in page_list.iter().enumerate() { pages.push(make(Some(*p), i, page_list.len())) }
    let count = pages.len();
    RowsPages { pages, info: RowsInfo { rows: model.row_count as usize, per_row: model.per_row as usize, font_size, scaled: font_size < 11.0, pages: count } }
}

// ── the gel ─────────────────────────────────────────────────────────────────────

use crate::gel::{migration, LEAD};

/// A band in a gel lane: its size in bp, how many fragments share it, and its brightness (0 to 1; 0.75 when not given).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GelBand {
    pub size: f64,
    pub count: Option<f64>,
    pub intensity: Option<f64>,
}

/// A lane of a gel: a label, the kind ("ladder" or "sample"), the bands, and whether it is an empty padding lane.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GelLane {
    #[serde(default)]
    pub label: Option<Value>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub bands: Vec<GelBand>,
    #[serde(default)]
    pub empty: bool,
}

/// What `gel_scene` draws: the lanes, the agarose percentage (1 when not given), the stain ("white", "orange" or "ink"), whether to label the ladder
/// bands (on unless false), how far the picture is stretched (`spread`) and the exposure (a multiplier on band brightness).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GelSpec {
    #[serde(default)]
    pub lanes: Vec<GelLane>,
    pub percent: Option<f64>,
    pub stain: Option<String>,
    pub ladder_labels: Option<bool>,
    pub spread: Option<f64>,
    pub exposure: Option<f64>,
}

/// The lane headings: "MW" for a ladder, nothing for an empty lane, otherwise 1, 2, 3 ...
pub fn headings(lanes: &[GelLane]) -> Vec<String> {
    let mut k = 0;
    lanes.iter().map(|l| if l.kind.as_deref() == Some("ladder") { "MW".to_string() } else if l.empty { String::new() } else { k += 1; k.to_string() }).collect()
}

/// Words of `text` as JS `split(/\s+/).filter(Boolean)` gives them.
fn words(text: &str) -> Vec<&str> { text.split(scene::is_js_space).filter(|w| !w.is_empty()).collect() }

fn wrap_text(text: &str, max_w: f64, size: f64) -> Vec<String> {
    let mut out = vec![];
    let mut line = String::new();
    for w in words(text) {
        let t = if line.is_empty() { w.to_string() } else { format!("{line} {w}") };
        if text_width(&t, size, Some("sans"), false) <= max_w { line = t; continue }
        if !line.is_empty() { out.push(line) }
        line = w.to_string();
    }
    if !line.is_empty() { out.push(line) }
    if out.is_empty() { vec![String::new()] } else { out }
}

fn hex_of(c: [f64; 3]) -> String { format!("#{}", c.iter().map(|v| format!("{:02x}", js_round(*v) as i64)).collect::<String>()) }

/// The neutral slab and well colours of the white-stain gel (the JS twin has "#10131a" and "#050607": a deliberate, documented divergence).
pub const GEL_BG_NEUTRAL: &str = "#121212";
pub const GEL_WELL_NEUTRAL: &str = "#060606";

/// A simulated agarose gel as a scene: lanes, bands with their sizes as titles, labels for the ladder and a key of what is in each lane.
pub fn gel_scene(g: &GelSpec) -> Scene {
    let (lane_w, pad_l, pad_r, pad_t, gel_h, min_lanes, min_w, key_line) = (60.0, 76.0, 76.0, 54.0, 400.0, 6usize, 380.0, 17.0);
    let (bg, well, band): (&str, &str, [f64; 3]) = match g.stain.as_deref() {
        Some("orange") => ("#120d0a", "#050303", [255.0, 156.0, 84.0]),
        Some("ink") => ("#eeeee9", "#c9c9c2", [28.0, 32.0, 40.0]),
        // Owner decision (Rust only, the JS twin keeps "#10131a"/"#050607"): the white-stain slab is neutral, not blue-tinted, matching the on-screen
        // slab (#171717 to #0d0d0d, well #060606; this flat fill is the middle of that gradient) and pStash's near-neutral gel bed.
        _ => (GEL_BG_NEUTRAL, GEL_WELL_NEUTRAL, [236.0, 240.0, 245.0]),
    };
    let percent = match g.percent { Some(p) if p != 0.0 && !p.is_nan() => p, _ => 1.0 };
    let mut padded: Vec<GelLane> = g.lanes.clone();
    while padded.len() < min_lanes { padded.push(GelLane { label: Some(Value::String(String::new())), kind: Some("sample".into()), bands: vec![], empty: true }) }
    // gel.layout: place every band
    let k = match g.spread { Some(s) if s > 0.0 => s, _ => 1.0 };
    let at = |y: f64| if k == 1.0 { y } else { js_max(&[0.0, js_min(&[0.985, LEAD + (y - LEAD) * k])]) };
    struct L { label: Option<Value>, kind: Option<String>, bands: Vec<(GelBand, f64)>, empty: bool }
    let lanes: Vec<L> = padded.iter().map(|l| L { label: l.label.clone(), kind: l.kind.clone(), empty: l.empty, bands: l.bands.iter().map(|b| (b.clone(), at(migration(b.size, percent)))).collect() }).collect();
    let as_lanes: Vec<GelLane> = padded.clone();
    let heads = headings(&as_lanes);
    let nl = lanes.len() as f64;
    let w = js_max(&[min_w, pad_l + nl * lane_w + pad_r]);
    let slab_x = js_round((w - nl * lane_w) / 2.0);
    let truthy_label = |l: &L| -> Option<String> { l.label.as_ref().filter(|v| !matches!(v, Value::Null | Value::Bool(false)) && !matches!(v, Value::String(s) if s.is_empty()) && !matches!(v, Value::Number(n) if n.as_f64() == Some(0.0))).map(scene::js_str) };
    let key: Vec<(String, Vec<String>)> = lanes.iter().enumerate().filter(|(_, l)| !l.empty).map(|(i, l)| {
        let text = truthy_label(l).unwrap_or_else(|| if l.kind.as_deref() == Some("ladder") { "Ladder".into() } else { "Sample".into() });
        (heads[i].clone(), wrap_text(&text, w - 36.0 - 30.0, 12.0))
    }).collect();
    let key_lines: usize = key.iter().map(|k| k.1.len()).sum();
    let (gel_top, gel_bottom) = (pad_t, pad_t + gel_h);
    let key_top = gel_bottom + 38.0;
    let h = key_top + key_lines as f64 * key_line + 36.0;
    let mut items: Vec<Item> = vec![];
    let (x0, x1, y0, y1) = (slab_x - 14.0, slab_x + nl * lane_w + 14.0, gel_top - 26.0, gel_bottom + 10.0);
    items.push(Item::Rect(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0, rx: Some(8.0), fill: Some(bg.into()), ..Default::default() }));
    let first = lanes.iter().position(|l| l.kind.as_deref() == Some("ladder"));
    let last = lanes.iter().rposition(|l| l.kind.as_deref() == Some("ladder"));
    for (i, lane) in lanes.iter().enumerate() {
        let lx = slab_x + i as f64 * lane_w;
        if !heads[i].is_empty() { items.push(txt(lx + lane_w / 2.0, y0 - 8.0, &heads[i], 13.0, Some("middle"), INK, Some(true), None)) }
        items.push(Item::Rect(Rect { x: lx + 6.0, y: gel_top - 20.0, w: lane_w - 12.0, h: 14.0, rx: Some(3.0), fill: Some(well.into()), ..Default::default() }));
        for (b, by) in &lane.bands {
            let y = gel_top + by * gel_h;
            let exposure = match g.exposure { Some(e) if e != 0.0 && !e.is_nan() => e, _ => 1.0 };
            let inten = js_max(&[0.0, js_min(&[1.0, b.intensity.unwrap_or(0.75) * exposure])]);
            // thickness follows the band's own mass only; brightness (exposure) changes just the opacity
            let t = 2.0 + 3.2 * js_max(&[0.0, js_min(&[1.0, b.intensity.unwrap_or(0.75)])]);
            let alpha = js_min(&[1.0, 0.25 + 0.75 * inten.js_pow(0.8)]);
            let where_ = if heads[i] == "MW" { "ladder".to_string() } else { format!("lane {}", heads[i]) };
            items.push(Item::Rect(Rect { x: lx + 5.0, y: y - t, w: lane_w - 10.0, h: 2.0 * t, rx: Some(t), fill: Some(hex_of(band)), opacity: Some(0.18 * alpha), ..Default::default() }));
            let cnt = match b.count { Some(c) if c != 0.0 && !c.is_nan() => c, _ => 1.0 };
            items.push(Item::Rect(Rect { x: lx + 8.0, y: y - t / 2.0, w: lane_w - 16.0, h: t, rx: Some(t / 2.0), fill: Some(hex_of(band)), opacity: Some(alpha),
                title: Some(format!("{} bp{} · {}", fmt(b.size), if cnt > 1.0 { format!(" (x{})", js_num(b.count.unwrap())) } else { String::new() }, where_)), ..Default::default() }));
        }
        if g.ladder_labels != Some(false) && lane.kind.as_deref() == Some("ladder") && (Some(i) == first || Some(i) == last) {
            let mut last_y = -99.0;
            for (b, by) in &lane.bands {
                let y = gel_top + by * gel_h;
                if y - last_y < 11.0 { continue }
                last_y = y;
                items.push(scene::text_item(if Some(i) == first { x0 - 6.0 } else { x1 + 6.0 }, y + 3.5, &fmt(b.size), 10.5, Some(if Some(i) == first { "end" } else { "start" }), MUTED));
            }
        }
    }
    let mut ky = key_top;
    for (head, lines) in &key {
        items.push(txt(18.0, ky, head, 12.0, None, INK, Some(true), None));
        for line in lines { items.push(scene::text_item(48.0, ky, line, 12.0, None, INK)); ky += key_line }
    }
    items.push(scene::text_item(18.0, h - 12.0, &format!("{}% agarose · simulated; sizes in bp", js_num(percent)), 11.0, None, MUTED));
    let nb: usize = lanes.iter().map(|l| l.bands.len()).sum();
    Scene { width: w, height: h, title: Some(format!("Simulated gel, {}% agarose", js_num(percent))), description: Some(format!("Simulated agarose gel with {} lanes and {} bands.", key.len(), nb)), items }
}

// ── a report: sections of wrapped text ──────────────────────────────────────────

/// A gel or blot report (see `benchreport::build`) as a scene of wrapped text. The report is the JSON the builder gives: a `title` and `sections`,
/// each with a `heading` and `lines`.
pub fn report_scene(report: &Value) -> Scene {
    let (w, pad, size, line_h) = (680.0, 28.0, 11.5, 16.0);
    let max_w = w - 2.0 * pad;
    let mut items: Vec<Item> = vec![];
    let mut y = pad + 18.0;
    let title = scene::js_str(&report["title"]);
    items.push(txt(pad, y, &clip(&title, 80.0), 18.0, None, INK, Some(true), None));
    y += 26.0;
    let sections = report["sections"].as_array().cloned().unwrap_or_default();
    for sec in &sections {
        y += 8.0;
        items.push(txt(pad, y, &scene::js_str(&sec["heading"]), 13.0, None, INK, Some(true), None));
        y += line_h + 2.0;
        for line in sec["lines"].as_array().cloned().unwrap_or_default() {
            for part in wrap_text(&scene::js_str(&line), max_w, size) { items.push(scene::text_item(pad, y, &part, size, None, INK)); y += line_h }
        }
    }
    Scene { width: w, height: y + pad, title: Some(title), description: Some(format!("Report of a gel or blot measurement with {} sections.", sections.len())), items }
}

/// A dot plot of every value (see `charts::dot_plot`).
pub fn dot_plot_scene(spec: &DotPlotSpec) -> Result<Scene, String> { charts::dot_plot(spec) }

/// A curve plot of every point (see `charts::curve_plot`).
pub fn curve_scene(spec: &CurvePlotSpec) -> Scene { charts::curve_plot(spec) }
