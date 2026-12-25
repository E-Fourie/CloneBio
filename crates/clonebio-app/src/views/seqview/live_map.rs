//! The map as the running app draws it (`drawCircular` and `drawLinear` of `main:app/js/views/map-view.js`), as a [`Scene`].
//! `clonebio_core::figures::map_scene` is the print-figure layout (title block, plain feature names, light grey leaders); the live map has its
//! own: no title, the sequence's name in the ring, enzyme names, annotation pills and primer callouts in two label columns, bold unique cutters.
//! Colours are the figure tokens `scene_paint::colour` maps to the live theme, so the scene paints in light and dark alike.
use clonebio_core::a11y;
use clonebio_core::figures::{sector, Doc, Feature};
use clonebio_core::layout::{self, LaneItem, Span};
use clonebio_core::scene::{self, arc, text_width, Cmd, Item, Line, PathItem, Rect, Scene, Text};

/// Round the corners of a closed outline (the Electron map's arrows read as soft shapes): every vertex that turns by more than ~25 degrees is
/// replaced by a curve that starts and ends `r` (or half the shorter neighbouring edge) away. Curves in the input are flattened first.
/// Open paths and anything that is not one outline are returned unchanged.
pub(crate) fn round_path(d: &[Cmd], r: f64) -> Vec<Cmd> {
    let polys = crate::views::seqview::scene_paint::flatten(d);
    if polys.len() != 1 || !polys[0].1 { return d.to_vec() }
    let mut pts = polys[0].0.clone();
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    if pts.len() > 1 && pts[0] == pts[pts.len() - 1] { pts.pop(); }
    let n = pts.len();
    if n < 3 { return d.to_vec() }
    let unit = |a: (f64, f64), b: (f64, f64)| { let (dx, dy) = (b.0 - a.0, b.1 - a.1); let l = dx.hypot(dy); (l, (dx / l, dy / l)) };
    let mut out = vec![];
    for i in 0..n {
        let (p, a, b) = (pts[i], pts[(i + n - 1) % n], pts[(i + 1) % n]);
        let (la, ua) = unit(p, a); let (lb, ub) = unit(p, b);
        let sharp = la > 1e-9 && lb > 1e-9 && (-(ua.0 * ub.0 + ua.1 * ub.1)) < 0.906;   // turn of more than 25 degrees
        if !sharp { out.push(if out.is_empty() { Cmd::M(p.0, p.1) } else { Cmd::L(p.0, p.1) }); continue }
        let (d1, d2) = (r.min(la / 2.0), r.min(lb / 2.0));
        let (s, e) = ((p.0 + ua.0 * d1, p.1 + ua.1 * d1), (p.0 + ub.0 * d2, p.1 + ub.1 * d2));
        out.push(if out.is_empty() { Cmd::M(s.0, s.1) } else { Cmd::L(s.0, s.1) });
        out.push(Cmd::C(s.0 + (p.0 - s.0) * 2.0 / 3.0, s.1 + (p.1 - s.1) * 2.0 / 3.0, e.0 + (p.0 - e.0) * 2.0 / 3.0, e.1 + (p.1 - e.1) * 2.0 / 3.0, e.0, e.1));
    }
    out.push(Cmd::Z);
    out
}

const TAU: f64 = std::f64::consts::PI * 2.0;
const INK: &str = "#1c2430";      // --map-text
const MUTED: &str = "#5d6877";    // --muted
const LINE: &str = "#98a2b0";     // --map-line
const STROKE: &str = "#4a5565";   // --map-stroke
const SITE: &str = "#1d5fa8";     // --site
const PRIMER: &str = "#3f7d3a";   // --primer
const PILL_INK: &str = "#26303c";

/// An enzyme site as the map labels it: the enzyme, other names for the same site, where it cuts, how many sites the enzyme has.
#[derive(Clone, Debug)]
pub struct LiveSite { pub name: String, pub others: Vec<String>, pub pos: f64, pub count: usize }

/// What was drawn where, so a click can be turned into an annotation or a site (scene units).
#[derive(Clone, Debug)]
pub struct LiveHit { pub feature: Option<i64>, pub site: Option<usize>, pub rect: (f64, f64, f64, f64) }

/// The drawing's own measurements, as `state.geo` of map-view.js: what a pointer position means, and where the selection goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LiveGeo {
    /// `{ kind: 'circular', cx, cy, R, n }`
    Ring { cx: f64, cy: f64, r: f64, n: f64, reach: f64 },
    /// `{ kind: 'linear', M, span, n, base, H }`
    Bar { m: f64, span: f64, n: f64, base: f64, h: f64 },
    None,
}

pub struct Live { pub scene: Scene, pub hits: Vec<LiveHit>, pub circular: bool, pub geo: LiveGeo }

#[allow(dead_code)] // not called today; kept as part of the module's helper set
fn f1(v: f64) -> f64 { (v * 10.0).round() / 10.0 }
fn clip(s: &str, k: usize) -> String { let c: Vec<char> = s.chars().collect(); if c.len() > k { format!("{}…", c[..k.saturating_sub(1)].iter().collect::<String>()) } else { s.to_string() } }
fn fmt_num(n: f64) -> String { clonebio_core::scene::locale_en(n) }
fn pill_w(text: &str, k: f64) -> f64 { (text.chars().count() as f64 * k + 14.0).round() }
fn fid(f: &Feature) -> Option<i64> { f.id.as_ref().and_then(|v| v.as_i64()) }
fn describe(f: &Feature, n: usize, doc: &Doc) -> String { a11y::describe_feature(f, n as i64, doc.molecule.as_deref()) }

fn ink_on(c: &str) -> &'static str {
    let h = c.strip_prefix('#').filter(|h| h.len() == 6);
    let Some(v) = h.and_then(|h| u32::from_str_radix(h, 16).ok()) else { return PILL_INK };
    let l = (0.299 * (v >> 16) as f64 + 0.587 * ((v >> 8) & 255) as f64 + 0.114 * (v & 255) as f64) / 255.0;
    if l < 0.55 { "#ffffff" } else { PILL_INK }
}

#[derive(Clone, Copy)]
struct Part { from: f64, to: f64, whole: usize }
fn parts_of(f: &Feature, n: f64) -> Vec<Part> {
    let mut out = vec![];
    for (li, l) in f.locations.iter().enumerate() {
        for iv in layout::intervals(Span { from: l.from as f64, to: l.to as f64 }, n) { out.push(Part { from: iv[0], to: iv[1], whole: li }) }
    }
    out
}
fn widest(parts: &[Part]) -> Part { let mut b = parts[0]; for q in parts { if q.to - q.from > b.to - b.from { b = *q } } b }
fn fill_of(f: &Feature, palette: &str) -> String {
    let c = a11y::palette_colour(palette, &f.ftype).map(|s| s.to_string()).or_else(|| f.color.clone().filter(|c| !c.is_empty()));
    scene::safe_colour(c.as_deref(), Some("#b8bec6"))
}
fn primer_text(f: &Feature, n: f64) -> String {
    format!("{} ({})", f.name, f.locations.iter().map(|l| format!("{} .. {}", l.from + 1, if l.to == 0 { scene::js_num(n) } else { l.to.to_string() })).collect::<Vec<_>>().join(", "))
}

struct B { items: Vec<Item>, hits: Vec<LiveHit> }
impl B {
    fn line(&mut self, a: (f64, f64), b: (f64, f64), stroke: &str, sw: f64) { self.items.push(Item::Line(Line { x1: a.0, y1: a.1, x2: b.0, y2: b.1, stroke: Some(stroke.into()), sw: Some(sw), ..Default::default() })) }
    fn poly(&mut self, pts: &[(f64, f64)], stroke: &str, sw: f64) { for w in pts.windows(2) { self.line(w[0], w[1], stroke, sw) } }
    fn text(&mut self, x: f64, y: f64, s: &str, size: f64, anchor: &str, fill: &str, bold: bool) {
        self.items.push(Item::Text(Text { x, y, s: s.into(), size: Some(size), anchor: Some(anchor.into()), fill: Some(fill.into()), bold: Some(bold), ..Default::default() }))
    }
    #[allow(dead_code)] // not called today; kept as part of the module's helper set
    fn path(&mut self, d: Vec<Cmd>, fill: Option<&str>, stroke: Option<&str>, sw: f64, title: Option<String>) {
        self.items.push(Item::Path(PathItem { d, fill: fill.map(|s| s.into()), stroke: stroke.map(|s| s.into()), sw: Some(sw), title, ..Default::default() }))
    }
    fn pill(&mut self, x: f64, y: f64, w: f64, fill: &str, stroke: &str, sw: f64) {
        self.items.push(Item::Rect(Rect { x, y, w, h: 18.0, fill: Some(fill.into()), stroke: Some(stroke.into()), sw: Some(sw), rx: Some(9.0), ..Default::default() }))
    }
    /// An enzyme label: the name (bold for a unique cutter), other names for the site in grey, then the position. Returns its width.
    fn site_label(&mut self, s: &LiveSite, x: f64, y: f64, right: bool) -> f64 {
        let main = s.name.clone();
        let alts = if s.others.is_empty() { String::new() } else { format!(" {}", s.others.join(" ")) };
        let pos = format!(" ({})", scene::js_num(s.pos));
        let bold = s.count == 1;
        let w_main = text_width(&main, 13.0, Some("sans"), bold);
        let w_alt = if alts.is_empty() { 0.0 } else { text_width(&alts, 13.0, Some("sans"), false) };
        let w_pos = text_width(&pos, 13.0, Some("sans"), false);
        let total = w_main + w_alt + w_pos;
        let x0 = if right { x } else { x - total };
        let by = y + 0.35 * 13.0;
        self.text(x0, by, &main, 13.0, "start", SITE, bold);
        if !alts.is_empty() { self.text(x0 + w_main, by, &alts, 13.0, "start", MUTED, false) }
        self.text(x0 + w_main + w_alt, by, &pos, 13.0, "start", SITE, false);
        total
    }
}

impl B {
    /// The same label turned to run upward (`rotate(-90)`), its baseline at `x`, starting at `y`. Returns its length.
    fn site_label_up(&mut self, s: &LiveSite, x: f64, y: f64) -> f64 {
        let alts = if s.others.is_empty() { String::new() } else { format!(" {}", s.others.join(" ")) };
        let pos = format!(" ({})", scene::js_num(s.pos));
        let bold = s.count == 1;
        let runs = [(s.name.clone(), SITE, bold), (alts, MUTED, false), (pos, SITE, false)];
        let mut at = y;
        for (t, col, bd) in runs {
            if t.is_empty() { continue }
            let w = text_width(&t, 13.0, Some("sans"), bd);
            self.items.push(Item::Text(Text { x, y: at, s: t, size: Some(13.0), anchor: Some("start".into()), fill: Some(col.into()), bold: Some(bd), rotate: Some(-90.0), ..Default::default() }));
            at -= w;
        }
        y - at
    }
}

/// Quadratic curve as a cubic.
fn quad(p0: (f64, f64), c: (f64, f64), p1: (f64, f64)) -> Cmd {
    Cmd::C(p0.0 + 2.0 / 3.0 * (c.0 - p0.0), p0.1 + 2.0 / 3.0 * (c.1 - p0.1), p1.0 + 2.0 / 3.0 * (c.0 - p1.0), p1.1 + 2.0 / 3.0 * (c.1 - p1.1), p1.0, p1.1)
}

pub fn live_scene(doc: &Doc, sites: &[LiveSite], palette: &str, width: f64) -> Live { live_scene_with(doc, sites, palette, width, &[]) }

pub fn live_scene_with(doc: &Doc, sites: &[LiveSite], palette: &str, width: f64, tracks: &[super::ReadTrack]) -> Live {
    let n = doc.seq.encode_utf16().count() as f64;
    let feats: Vec<&Feature> = doc.features.iter().filter(|f| f.ftype != "source" && !f.locations.is_empty()).collect();
    let mut b = B { items: vec![], hits: vec![] };
    if n == 0.0 { return Live { scene: Scene { width: 10.0, height: 10.0, ..Default::default() }, hits: vec![], circular: doc.circular, geo: LiveGeo::None } }
    let geo = if doc.circular { circular(doc, &feats, sites, palette, n, tracks, &mut b) } else { linear(doc, &feats, sites, palette, n, width, &mut b) };
    // the drawing is as tall as it needs to be (`H` of drawLinear); a ring is always 700 by 700
    let (w, h) = if doc.circular { (700.0, 700.0) } else { (width.max(640.0), if let LiveGeo::Bar { h, .. } = geo { h } else { 700.0 }) };
    Live { scene: Scene { width: w, height: h, title: None, description: None, items: b.items }, hits: b.hits, circular: doc.circular, geo }
}

fn circular(doc: &Doc, feats: &[&Feature], sites: &[LiveSite], palette: &str, n: f64, tracks: &[super::ReadTrack], b: &mut B) -> LiveGeo {
    let (w, h) = (700.0, 700.0);
    let (cx, cy, r, lane_w, band) = (w / 2.0, h / 2.0 + 8.0, 172.0, 27.0, 20.0);
    let p = |rr: f64, a: f64| (cx + rr * a.sin(), cy - rr * a.cos());
    let ang = |pos: f64| pos / n * TAU;
    let shown: Vec<&Feature> = feats.iter().copied().filter(|f| f.ftype != "primer_bind").collect();
    let primers: Vec<&Feature> = feats.iter().copied().filter(|f| f.ftype == "primer_bind").collect();
    let lanes = if shown.is_empty() { vec![] } else { layout::assign_lanes(&shown.iter().map(|f| LaneItem { parts: f.locations.iter().map(|l| Span { from: l.from as f64, to: l.to as f64 }).collect() }).collect::<Vec<_>>(), n) };
    let lane_count = lanes.iter().max().map_or(1, |m| m + 1);
    // the backbone
    b.items.push(Item::Circle(scene::Circle { cx, cy, r, fill: Some("none".into()), stroke: Some(INK.into()), sw: Some(4.0), ..Default::default() }));
    // the features are put in after the labels (drawn over the enzyme lines)
    let mut feat_items: Vec<Item> = vec![];
    struct L { f: usize, mid: f64, r2: f64 }
    let mut labels: Vec<L> = vec![];
    for (i, f) in shown.iter().enumerate() {
        let rr = r + lanes[i] as f64 * lane_w;
        let (r1, r2) = (rr - band / 2.0, rr + band / 2.0);
        let parts = parts_of(f, n);
        let wd = widest(&parts);
        let title = describe(f, n as usize, doc);
        if f.ftype.to_lowercase().contains("intron") {
            let mut d = vec![];
            for q in &parts {
                let a1 = ang(q.from);
                let a2 = ang(q.to).max(a1 + 0.004).min(a1 + TAU - 0.004);
                d.push(Cmd::M(p(rr, a1).0, p(rr, a1).1));
                d.extend(arc(cx, cy, rr, a1, a2));
            }
            feat_items.push(Item::Path(PathItem { d, stroke: Some("ink".into()), sw: Some(4.5), title: Some(title), ..Default::default() }));
            labels.push(L { f: i, mid: ang((wd.from + wd.to) / 2.0), r2 });
            continue;
        }
        let fill = fill_of(f, palette);
        for q in &parts {
            let (a1, mut a2) = (ang(q.from), ang(q.to));
            if a2 - a1 < 0.004 { a2 = a1 + 0.004 }
            if a2 - a1 > TAU - 0.004 { a2 = a1 + TAU - 0.004 }
            let is_tip = f.strand != Some(0.0) && q.whole == f.locations.len() - 1;
            let tip = if is_tip { if f.strand.is_some_and(|s| s > 0.0) { Some("end") } else if f.strand.is_some_and(|s| s < 0.0) { Some("start") } else { None } } else { None };
            let head = (20.0 / rr).min((a2 - a1) * 0.7);
            feat_items.push(Item::Path(PathItem { d: round_path(&sector(cx, cy, r1, r2, a1, a2, tip, head), 4.0), fill: Some(fill.clone()), stroke: Some(STROKE.into()), sw: Some(0.8), title: Some(title.clone()), ..Default::default() }));
        }
        labels.push(L { f: i, mid: ang((wd.from + wd.to) / 2.0), r2 });
    }
    let rp = r - band / 2.0 - 8.0;
    let outer = r + (lane_count as f64 - 1.0) * lane_w + band / 2.0 + 12.0;
    let (label_h, col_x) = (17.0, outer + 46.0);
    #[derive(Clone, Copy, PartialEq)]
    enum K { Site, Feat, Primer }
    struct It { k: K, i: usize, a: f64, lx: f64, ly: f64, side: f64 }
    let mut items: Vec<It> = vec![];
    for (i, s) in sites.iter().enumerate() { items.push(It { k: K::Site, i, a: ang(s.pos), lx: 0.0, ly: 0.0, side: 1.0 }) }
    for (i, l) in labels.iter().enumerate() { items.push(It { k: K::Feat, i, a: l.mid, lx: 0.0, ly: 0.0, side: 1.0 }) }
    let mut p_wide: Vec<Part> = vec![];
    for (i, f) in primers.iter().enumerate() { let ps = parts_of(f, n); let wd = widest(&ps); p_wide.push(wd); items.push(It { k: K::Primer, i, a: ang((wd.from + wd.to) / 2.0), lx: 0.0, ly: 0.0, side: 1.0 }) }
    for side in [1.0, -1.0] {
        let mut idx: Vec<usize> = (0..items.len()).filter(|&j| (items[j].a.sin() >= 0.0) == (side > 0.0)).collect();
        idx.sort_by(|&x, &y| p(outer, items[x].a).1.partial_cmp(&p(outer, items[y].a).1).unwrap_or(std::cmp::Ordering::Equal).then(items[x].i.cmp(&items[y].i)));
        let ys = layout::pack_column(&idx.iter().map(|&j| p(outer, items[j].a).1).collect::<Vec<_>>(), label_h);
        for (k, &j) in idx.iter().enumerate() { items[j].lx = cx + side * col_x; items[j].ly = ys[k]; items[j].side = side; }
    }
    for o in items.iter().filter(|o| o.k == K::Site) {
        let s = &sites[o.i];
        let (p1, p2) = (p(r - 6.0, o.a), p(outer + 6.0, o.a));
        b.poly(&[p1, p2, (o.lx - o.side * 14.0, o.ly), (o.lx - o.side * 4.0, o.ly)], SITE, 1.0);
        let w = b.site_label(s, o.lx, o.ly, o.side > 0.0);
        let x0 = if o.side > 0.0 { o.lx } else { o.lx - w };
        b.hits.push(LiveHit { feature: None, site: Some(o.i), rect: (x0, o.ly - 8.5, x0 + w, o.ly + 8.5) });
    }
    for o in items.iter().filter(|o| o.k == K::Feat) {
        let f = shown[labels[o.i].f];
        let right = o.side > 0.0;
        let text = clip(&f.name, 22);
        let w = pill_w(&text, 7.0);
        let from = p(labels[o.i].r2 + band / 2.0 - 1.0, o.a);
        let el = p(outer + 6.0, o.a);
        b.poly(&[from, el, (o.lx - o.side * 14.0, o.ly), (o.lx - o.side * 4.0, o.ly)], LINE, 0.8);
        let x = if right { o.lx - 6.0 } else { o.lx - w + 6.0 };
        let fill = if f.ftype.to_lowercase().contains("intron") { "panel".to_string() } else { fill_of(f, palette) };
        b.pill(x, o.ly - 9.0, w, &fill, STROKE, 0.8);
        b.text(o.lx, o.ly + 0.35 * 11.5, &text, 11.5, if right { "start" } else { "end" }, PILL_INK, true);
        b.hits.push(LiveHit { feature: fid(f), site: None, rect: (x, o.ly - 9.0, x + w, o.ly + 9.0) });
    }
    for o in items.iter().filter(|o| o.k == K::Primer) {
        let f = primers[o.i];
        let right = o.side > 0.0;
        let mut d = vec![];
        let mut head = vec![];
        for q in parts_of(f, n) {
            let a1 = ang(q.from);
            let a2 = ang(q.to).max(a1 + 0.006);
            d.push(Cmd::M(p(rp, a1).0, p(rp, a1).1));
            d.extend(arc(cx, cy, rp, a1, a2));
            if q.whole == f.locations.len() - 1 && f.strand != Some(0.0) {
                let dir = if f.strand.is_some_and(|s| s < 0.0) { -1.0 } else { 1.0 };
                let at = if dir > 0.0 { a2 } else { a1 };
                let back = at - dir * (0.05f64).min((a2 - a1) * 0.8 + 0.01);
                let (u, tip, v) = (p(rp + 4.5, back), p(rp, at + dir * 0.012), p(rp - 4.5, back));
                head = round_path(&[Cmd::M(u.0, u.1), Cmd::L(tip.0, tip.1), Cmd::L(v.0, v.1), Cmd::Z], 2.0);
            }
        }
        let text = clip(&primer_text(f, n), 34);
        let w = pill_w(&text, 7.0);
        let (ap, el) = (p(rp - 3.0, o.a), p(outer + 6.0, o.a));
        let title = describe(f, n as usize, doc);
        b.items.push(Item::Path(PathItem { d, stroke: Some(PRIMER.into()), sw: Some(3.0), title: Some(title.clone()), ..Default::default() }));
        if !head.is_empty() { b.items.push(Item::Path(PathItem { d: head, fill: Some(PRIMER.into()), title: Some(title), ..Default::default() })) }
        b.poly(&[ap, el, (o.lx - o.side * 14.0, o.ly), (o.lx - o.side * 4.0, o.ly)], PRIMER, 0.9);
        let x = if right { o.lx - 6.0 } else { o.lx - w + 6.0 };
        b.pill(x, o.ly - 9.0, w, "panel", PRIMER, 1.2);
        b.text(o.lx, o.ly + 0.35 * 11.5, &text, 11.5, if right { "start" } else { "end" }, PRIMER, true);
        b.hits.push(LiveHit { feature: fid(f), site: None, rect: (x, o.ly - 9.0, x + w, o.ly + 9.0) });
    }
    b.items.extend(feat_items);
    // aligned reads: a thin ring each just inside the primers, red ticks where the read differs from the sequence
    let refseq: Vec<char> = doc.seq.to_uppercase().chars().collect();
    for (k, tk) in tracks.iter().enumerate() {
        let rt = rp - 13.0 - k as f64 * 10.0;
        let (from, to) = (tk.covered.0 as f64, tk.covered.1 as f64);
        if rt < 40.0 || to <= from { continue }
        let (a1, a2) = (ang(from), ang(to).max(ang(from) + 0.006));
        let mut d = vec![Cmd::M(p(rt, a1).0, p(rt, a1).1)];
        d.extend(arc(cx, cy, rt, a1, a2));
        b.items.push(Item::Path(PathItem { d, stroke: Some("#2f7f7a".into()), sw: Some(5.0), opacity: Some(0.85), title: Some(format!("{} · {}..{}", tk.name, tk.covered.0 + 1, tk.covered.1)), ..Default::default() }));
        let mut ticks = 0;
        for i in tk.covered.0..tk.covered.1.min(tk.cells.len()) {
            let c = tk.cells[i];
            if c != ' ' && refseq.get(i).is_some_and(|r| *r != c) && ticks < 400 {
                let a = ang(i as f64 + 0.5);
                b.line(p(rt - 4.0, a), p(rt + 4.0, a), "#e05a5a", 1.4);
                ticks += 1;
            }
        }
        let lp = p(rt - 9.0, a1);
        b.text(lp.0, lp.1 + 3.3, &clip(&tk.name, 16), 9.5, if a1.sin() >= 0.0 { "start" } else { "end" }, INK, true);
    }
    // the ruler, over the features
    let step = layout::tick_step(n, Some(12.0));
    let mut pos = 0.0;
    while pos < n {
        let a = ang(pos);
        b.line(p(r - 15.0, a), p(r - 11.0, a), LINE, 1.0);
        if pos > 0.0 {
            // the label's box sits a few px inside the tick end, whatever the angle: a fixed radius put the tick through the text at 3 and 9 o'clock
            let txt = fmt_num(pos);
            let (hw, hh) = (txt.chars().count() as f64 * 2.6, 4.0);
            let reach = hw * a.sin().abs() + hh * a.cos().abs();
            let q = p(r - 15.0 - 3.0 - reach, a);
            b.text(q.0, q.1 + 3.0, &txt, 9.0, "middle", MUTED, false)
        }
        pos += step;
    }
    b.text(cx, cy - 4.0, &clip(&doc.name, 22), 16.0, "middle", INK, true);
    b.text(cx, cy + 18.0, &format!("{} bp", fmt_num(n)), 13.0, "middle", MUTED, false);
    LiveGeo::Ring { cx, cy, r, n, reach: r + (lane_count as f64 - 1.0) * lane_w + band / 2.0 }
}

fn linear(doc: &Doc, feats: &[&Feature], sites: &[LiveSite], palette: &str, n: f64, width: f64, b: &mut B) -> LiveGeo {
    let w = width.max(640.0).round();
    let (m, bar, lane, row) = (56.0, 20.0, 30.0, 17.0);
    let span = w - 2.0 * m;
    let x = |q: f64| m + q / n * span;
    let bp_of = |px: f64| px * n / span;
    let tw = |t: &str, k: f64| t.chars().count() as f64 * k;
    let name_of = |s: &LiveSite| format!("{}{}", s.name, if s.others.is_empty() { String::new() } else { format!(" {}", s.others.join(" ")) });
    struct S { i: usize, x: f64, w: f64, row: usize }
    let mut order: Vec<S> = sites.iter().enumerate().map(|(i, s)| S { i, x: x(s.pos), w: (name_of(s).chars().count() + scene::js_num(s.pos).len() + 3) as f64 * 7.3, row: 0 }).collect();
    order.sort_by(|a, c| a.x.partial_cmp(&c.x).unwrap_or(std::cmp::Ordering::Equal));
    let mut row_end: Vec<f64> = vec![];
    for o in order.iter_mut() { let mut r = 0; while r < row_end.len() && row_end[r] > o.x - 5.0 { r += 1 } o.row = r; if r == row_end.len() { row_end.push(o.x + o.w) } else { row_end[r] = o.x + o.w } }
    let rotated = row_end.len() > 12;
    let area_h = if sites.is_empty() { 6.0 } else if rotated { order.iter().fold(0.0f64, |m, o| m.max(o.w)) + 14.0 } else { row_end.len() as f64 * row + 8.0 };
    let base = 44.0 + area_h + 14.0;
    let shown: Vec<&Feature> = feats.iter().copied().filter(|f| f.ftype != "primer_bind").collect();
    let primers: Vec<&Feature> = feats.iter().copied().filter(|f| f.ftype == "primer_bind").collect();
    struct F { parts: Vec<Part>, wd: Part, width: f64, fits: bool, extent: Vec<Span> }
    let finfo: Vec<F> = shown.iter().map(|f| {
        let parts = parts_of(f, n);
        let wd = widest(&parts);
        let width = x(wd.to) - x(wd.from);
        let fits = width > tw(&f.name, 6.2) + 14.0;
        let lw = tw(&clip(&f.name, 30), 6.4) + 12.0;
        let flip = x(wd.to) + lw > w - 6.0;
        let extent = if fits { vec![] } else if flip { vec![Span { from: (wd.from - bp_of(lw)).max(0.0), to: wd.from }] } else { vec![Span { from: wd.to.max(0.0), to: n.min(wd.to + bp_of(lw)) }] };
        F { parts, wd, width, fits, extent }
    }).collect();
    let lane_of = if shown.is_empty() { vec![] } else { layout::assign_lanes(&finfo.iter().map(|o| LaneItem { parts: o.parts.iter().map(|q| Span { from: q.from, to: q.to }).chain(o.extent.iter().copied()).collect() }).collect::<Vec<_>>(), n) };
    let lane_count = lane_of.iter().max().map_or(1, |m| m + 1);
    let pl = 16.0;
    struct P { parts: Vec<Part>, wd: Part, text: String, extent: Vec<Span> }
    let pinfo: Vec<P> = primers.iter().map(|f| { let parts = parts_of(f, n); let wd = widest(&parts); let text = clip(&primer_text(f, n), 40); let extent = vec![Span { from: wd.to, to: n.min(wd.to + bp_of(tw(&text, 6.2) + 14.0)) }]; P { parts, wd, text, extent } }).collect();
    let p_lane = if primers.is_empty() { vec![] } else { layout::assign_lanes(&pinfo.iter().map(|o| LaneItem { parts: o.parts.iter().map(|q| Span { from: q.from, to: q.to }).chain(o.extent.iter().copied()).collect() }).collect::<Vec<_>>(), n) };
    let p_rows = p_lane.iter().max().map_or(0, |m| m + 1);
    let primer_top = base + 36.0;
    let feat_top = primer_top + p_rows as f64 * pl + if p_rows > 0 { 12.0 } else { 4.0 };
    let h = feat_top + lane_count as f64 * lane + 28.0;
    b.text(m, 22.0, &clip(&doc.name, 40), 16.0, "start", INK, true);
    b.text(m, 40.0, &format!("{} bp · linear", fmt_num(n)), 13.0, "start", MUTED, false);
    b.line((m, base), (w - m, base), INK, 4.0);
    let step = layout::tick_step(n, Some(12.0));
    let mut pos = 0.0;
    while pos <= n { b.line((x(pos), base + 2.0), (x(pos), base + 8.0), LINE, 1.0); b.text(x(pos), base + 21.0, &fmt_num(pos), 9.0, "middle", MUTED, false); pos += step; }
    if rotated {
        // too many rows: the names stand on end, spread so none touch, each joined to its site
        let spread = layout::pack_column(&order.iter().map(|o| o.x).collect::<Vec<_>>(), 15.0);
        for (k, o) in order.iter().enumerate() {
            let s = &sites[o.i];
            let (lx, by) = (spread[k], base - 14.0);
            b.poly(&[(o.x, base - 2.0), (o.x, base - 10.0), (lx, by + 2.0)], SITE, 1.0);
            let len = b.site_label_up(s, lx + 4.0, by);
            b.hits.push(LiveHit { feature: None, site: Some(o.i), rect: (lx - 8.0, by - len, lx + 8.0, by) });
        }
    } else {
        for o in &order {
            let s = &sites[o.i];
            let y = base - 16.0 - o.row as f64 * row;
            b.poly(&[(o.x, base - 2.0), (o.x, y + 2.0), (o.x + 4.0, y + 2.0)], SITE, 1.0);
            let tw_ = b.site_label(s, o.x + 6.0, y, true);
            b.hits.push(LiveHit { feature: None, site: Some(o.i), rect: (o.x + 6.0, y - 8.5, o.x + 6.0 + tw_, y + 8.5) });
        }
    }
    for (i, f) in primers.iter().enumerate() {
        let o = &pinfo[i];
        let y = primer_top + p_lane[i] as f64 * pl + 6.0;
        let mut d = vec![];
        let mut head = vec![];
        for q in &o.parts {
            let (x1, x2) = (x(q.from), x(q.to).max(x(q.from) + 3.0));
            d.push(Cmd::M(x1, y)); d.push(Cmd::L(x2, y));
            if q.whole == f.locations.len() - 1 && f.strand != Some(0.0) {
                head = round_path(&if f.strand.is_some_and(|s| s > 0.0) { vec![Cmd::M(x2 - 7.0, y - 4.5), Cmd::L(x2 + 2.0, y), Cmd::L(x2 - 7.0, y + 4.5), Cmd::Z] } else { vec![Cmd::M(x1 + 7.0, y - 4.5), Cmd::L(x1 - 2.0, y), Cmd::L(x1 + 7.0, y + 4.5), Cmd::Z] }, 2.0);
            }
        }
        let title = describe(f, n as usize, doc);
        b.items.push(Item::Path(PathItem { d, stroke: Some(PRIMER.into()), sw: Some(3.0), title: Some(title.clone()), ..Default::default() }));
        if !head.is_empty() { b.items.push(Item::Path(PathItem { d: head, fill: Some(PRIMER.into()), title: Some(title), ..Default::default() })) }
        let wx2 = x(o.wd.to);
        let left = wx2 + tw(&o.text, 6.2) + 16.0 > w - 6.0;
        let tx = if left { x(o.wd.from) - 8.0 } else { wx2 + 10.0 };
        b.text(tx, y + 0.35 * 11.5, &o.text, 11.5, if left { "end" } else { "start" }, PRIMER, true);
        let tw_ = text_width(&o.text, 11.5, Some("sans"), true);
        let (rx0, rx1) = if left { (tx - tw_, tx) } else { (tx, tx + tw_) };
        b.hits.push(LiveHit { feature: fid(f), site: None, rect: (rx0.min(x(o.wd.from)), y - 8.0, rx1.max(wx2), y + 8.0) });
    }
    for (i, f) in shown.iter().enumerate() {
        let o = &finfo[i];
        let y = feat_top + lane_of[i] as f64 * lane;
        let title = describe(f, n as usize, doc);
        let mid = y + bar / 2.0;
        let (wx1, wx2) = (x(o.wd.from), x(o.wd.to));
        if f.ftype.to_lowercase().contains("intron") {
            let mut d = vec![];
            for q in &o.parts { d.push(Cmd::M(x(q.from), mid)); d.push(Cmd::L(x(q.to).max(x(q.from) + 2.0), mid)); }
            b.items.push(Item::Path(PathItem { d, stroke: Some("ink".into()), sw: Some(4.5), title: Some(title), ..Default::default() }));
        } else {
            let fill = fill_of(f, palette);
            for q in &o.parts {
                let (x1, x2) = (x(q.from), x(q.to).max(x(q.from) + 2.0));
                let is_tip = f.strand != Some(0.0) && q.whole == f.locations.len() - 1;
                let head = 14.0f64.min((x2 - x1) * 0.6);
                let pos_ = f.strand.is_some_and(|s| s > 0.0);
                let neg_ = f.strand.is_some_and(|s| s < 0.0);
                let d = if is_tip && pos_ {
                    vec![Cmd::M(x1, y), Cmd::L(x2 - head, y), quad((x2 - head, y), (x2 + 2.0, y), (x2, mid)), quad((x2, mid), (x2 + 2.0, y + bar), (x2 - head, y + bar)), Cmd::L(x1, y + bar), Cmd::Z]
                } else if is_tip && neg_ {
                    vec![Cmd::M(x2, y), Cmd::L(x1 + head, y), quad((x1 + head, y), (x1 - 2.0, y), (x1, mid)), quad((x1, mid), (x1 - 2.0, y + bar), (x1 + head, y + bar)), Cmd::L(x2, y + bar), Cmd::Z]
                } else {
                    let rr = 3.0;
                    vec![Cmd::M(x1 + rr, y), Cmd::L(x2 - rr, y), quad((x2 - rr, y), (x2, y), (x2, y + rr)), Cmd::L(x2, y + bar - rr), quad((x2, y + bar - rr), (x2, y + bar), (x2 - rr, y + bar)), Cmd::L(x1 + rr, y + bar),
                        quad((x1 + rr, y + bar), (x1, y + bar), (x1, y + bar - rr)), Cmd::L(x1, y + rr), quad((x1, y + rr), (x1, y), (x1 + rr, y)), Cmd::Z]
                };
                b.items.push(Item::Path(PathItem { d, fill: Some(fill.clone()), stroke: Some(STROKE.into()), sw: Some(0.8), title: Some(title.clone()), ..Default::default() }));
            }
        }
        if o.fits {
            let label = clip(&f.name, (o.width / 6.2).floor().max(1.0) as usize);
            let fill = ink_on(&fill_of(f, palette));
            b.text((wx1 + wx2) / 2.0, mid + 0.35 * 11.5, &label, 11.5, "middle", fill, true);
            b.hits.push(LiveHit { feature: fid(f), site: None, rect: (wx1, y, wx2, y + bar) });
        } else {
            let label = clip(&f.name, 30);
            let left = wx2 + tw(&label, 6.4) + 12.0 > w - 6.0;
            let tx = if left { wx1 - 6.0 } else { wx2 + 6.0 };
            b.text(tx, mid + 0.35 * 11.5, &label, 11.5, if left { "end" } else { "start" }, INK, false);
            let tw_ = text_width(&label, 11.5, Some("sans"), false);
            let (r0, r1) = if left { (tx - tw_, tx) } else { (tx, tx + tw_) };
            b.hits.push(LiveHit { feature: fid(f), site: None, rect: (r0, y, r1, y + bar) });
        }
    }
    LiveGeo::Bar { m, span, n, base, h }
}
