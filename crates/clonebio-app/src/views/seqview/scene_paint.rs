//! Paints a `clonebio_core::scene::Scene` with egui: rectangles, lines, circles, curved paths and text, in the order the scene lists them.
//! The core already decided where everything goes (`figures::map_scene`); this only maps scene units to screen points and scene colours to
//! the live theme (the figure's ink, grey and green become the map colours of the current light or dark palette).
use crate::theme::{self, Palette};
use clonebio_core::scene::{self, Cmd, Item, Scene};
use eframe::egui::{epaint::PathStroke, pos2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

/// Where the scene sits on screen: scene point `(x, y)` is at `origin + (x, y) * scale`.
#[derive(Clone, Copy, Debug)]
pub struct Xform { pub origin: Pos2, pub scale: f32 }
impl Xform {
    pub fn pt(&self, x: f64, y: f64) -> Pos2 { pos2(self.origin.x + x as f32 * self.scale, self.origin.y + y as f32 * self.scale) }
    pub fn inv(&self, p: Pos2) -> (f64, f64) { (((p.x - self.origin.x) / self.scale) as f64, ((p.y - self.origin.y) / self.scale) as f64) }
}

/// Fit the drawing's own box `bb` (`x0, y0, x1, y1` in scene units) into `area` with `pad` round it, centred. The JS crops the viewBox to
/// what is drawn (`fit()` in map-view.js) so the map fills the window.
pub fn fit(area: Rect, bb: (f64, f64, f64, f64), pad: f32, zoom: f32) -> Xform {
    let (w, h) = ((bb.2 - bb.0).max(1.0) as f32, (bb.3 - bb.1).max(1.0) as f32);
    let (aw, ah) = ((area.width() - 2.0 * pad).max(10.0), (area.height() - 2.0 * pad).max(10.0));
    let s = (aw / w).min(ah / h) * zoom;
    let cx = (bb.0 + bb.2) as f32 / 2.0;
    let cy = (bb.1 + bb.3) as f32 / 2.0;
    Xform { origin: pos2(area.center().x - cx * s, area.center().y - cy * s), scale: s }
}

/// The box of everything a scene draws: `(x0, y0, x1, y1)`; `skip_title` leaves out the figure heading (the live map has none on the ring).
pub fn bounds(s: &Scene, skip_title: bool) -> (f64, f64, f64, f64) {
    let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut add = |x: f64, y: f64| { b.0 = b.0.min(x); b.1 = b.1.min(y); b.2 = b.2.max(x); b.3 = b.3.max(y); };
    let mut texts = 0;
    for it in &s.items {
        match it {
            Item::Rect(r) => { add(r.x, r.y); add(r.x + r.w, r.y + r.h) }
            Item::Line(l) => { add(l.x1, l.y1); add(l.x2, l.y2) }
            Item::Circle(c) => { add(c.cx - c.r, c.cy - c.r); add(c.cx + c.r, c.cy + c.r) }
            Item::Path(p) => for (poly, _) in flatten(&p.d) { for q in poly { add(q.0, q.1) } },
            Item::Text(t) => { texts += 1; if skip_title && texts <= 2 { continue } let x = text_box(t); add(x.0, x.1); add(x.2, x.3) }
        }
    }
    if b.0 > b.2 { (0.0, 0.0, s.width, s.height) } else { b }
}

/// A figure colour as the live map shows it: the fixed figure colours become the theme's map colours.
pub fn colour(c: &str, p: &Palette) -> Color32 {
    match c.to_ascii_lowercase().as_str() {
        "none" | "transparent" | "" => Color32::TRANSPARENT,
        "#1c2430" => p.map_text,
        "ink" => p.ink,
        "panel" => p.panel,
        "#5d6877" => p.muted,
        "#98a2b0" => p.map_line,
        "#4a5565" => p.map_stroke,
        "#3f7d3a" => p.primer,
        "#1d5fa8" => p.site,
        s => parse_hex(s).or_else(|| named(s)).unwrap_or(Color32::from_rgb(0xb8, 0xbe, 0xc6)),
    }
}
fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    let v = |i: usize, n: usize| u8::from_str_radix(h.get(i..i + n)?, 16).ok();
    match h.len() {
        3 => Some(Color32::from_rgb(v(0, 1)? * 17, v(1, 1)? * 17, v(2, 1)? * 17)),
        6 => Some(Color32::from_rgb(v(0, 2)?, v(2, 2)?, v(4, 2)?)),
        8 => Some(Color32::from_rgba_unmultiplied(v(0, 2)?, v(2, 2)?, v(4, 2)?, v(6, 2)?)),
        _ => None,
    }
}
fn named(s: &str) -> Option<Color32> {
    Some(match s { "white" => Color32::WHITE, "black" => Color32::BLACK, "red" => Color32::RED, "green" => Color32::from_rgb(0, 128, 0), "blue" => Color32::BLUE,
        "gray" | "grey" => Color32::GRAY, "orange" => Color32::from_rgb(255, 165, 0), "yellow" => Color32::YELLOW, "purple" => Color32::from_rgb(128, 0, 128), _ => return None })
}

/// Flatten a path into polylines; the flag says the sub-path was closed (`Z`).
pub fn flatten(d: &[Cmd]) -> Vec<(Vec<(f64, f64)>, bool)> {
    let mut out: Vec<(Vec<(f64, f64)>, bool)> = vec![];
    let mut cur: Vec<(f64, f64)> = vec![];
    let flush = |cur: &mut Vec<(f64, f64)>, closed: bool, out: &mut Vec<(Vec<(f64, f64)>, bool)>| { if cur.len() > 1 { out.push((std::mem::take(cur), closed)) } else { cur.clear() } };
    for c in d {
        match *c {
            Cmd::M(x, y) => { flush(&mut cur, false, &mut out); cur.push((x, y)) }
            Cmd::L(x, y) => cur.push((x, y)),
            Cmd::C(x1, y1, x2, y2, x, y) => {
                let (x0, y0) = cur.last().copied().unwrap_or((x1, y1));
                for i in 1..=32 {
                    let t = i as f64 / 32.0; let u = 1.0 - t;
                    cur.push((u * u * u * x0 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x, u * u * u * y0 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y));
                }
            }
            Cmd::Z => flush(&mut cur, true, &mut out),
        }
    }
    flush(&mut cur, false, &mut out);
    out
}

/// Is `(x, y)` inside the closed polygon (even-odd)?
pub fn inside(poly: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut c = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 { c = !c }
        j = i;
    }
    c
}

/// Triangles of a simple polygon by ear clipping (egui cannot fill a concave outline directly).
fn triangulate(pts: &[Pos2]) -> Vec<[u32; 3]> {
    let n = pts.len();
    if n < 3 { return vec![] }
    let area: f32 = (0..n).map(|i| { let (a, b) = (pts[i], pts[(i + 1) % n]); a.x * b.y - b.x * a.y }).sum();
    let mut idx: Vec<usize> = if area >= 0.0 { (0..n).collect() } else { (0..n).rev().collect() };
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let mut tris = vec![];
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let m = idx.len();
        let mut cut = false;
        for k in 0..m {
            let (i0, i1, i2) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[i0], pts[i1], pts[i2]);
            if cross(a, b, c) <= 1e-6 { continue }
            let blocked = idx.iter().any(|&j| j != i0 && j != i1 && j != i2 && { let p = pts[j]; cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0 });
            if blocked { continue }
            tris.push([i0 as u32, i1 as u32, i2 as u32]);
            idx.remove(k);
            cut = true;
            break;
        }
        if !cut { break }
    }
    if idx.len() == 3 { tris.push([idx[0] as u32, idx[1] as u32, idx[2] as u32]) }
    tris
}

/// The two edges of an arc band with rounded corners (`.map-selection`: a wedge drawn `IN` smaller and stroked 14 wide with round joins,
/// which is the same shape as the full band with 7-unit corners). Both lists run from `a1` to `a2`, outer first, in scene units.
/// Angles are the map's: 0 at the top, growing clockwise, as `P(r, a) = (cx + r sin a, cy - r cos a)`.
pub fn arc_band(cx: f64, cy: f64, r1: f64, r2: f64, a1: f64, a2: f64, k: f64) -> (Vec<(f64, f64)>, Vec<(f64, f64)>) {
    let pol = |r: f64, a: f64| (cx + r * a.sin(), cy - r * a.cos());
    let (r1, r2) = (r1.min(r2).max(0.1), r1.max(r2));
    let sweep = (a2 - a1).max(0.0);
    // the corner cannot eat more than half the thickness, nor more than half the sweep at either edge
    let k = k.min((r2 - r1) / 2.0).min(sweep * r1 / 2.0).min(sweep * r2 / 2.0).max(0.0);
    let (d1, d2) = (k / r1, k / r2);
    let quad = |p0: (f64, f64), c: (f64, f64), p1: (f64, f64), out: &mut Vec<(f64, f64)>| {
        for i in 1..=6 { let t = i as f64 / 6.0; let u = 1.0 - t;
            out.push((u * u * p0.0 + 2.0 * u * t * c.0 + t * t * p1.0, u * u * p0.1 + 2.0 * u * t * c.1 + t * t * p1.1)); }
    };
    let arc = |r: f64, from: f64, to: f64, out: &mut Vec<(f64, f64)>| {
        let steps = (((to - from).abs() / 0.08).ceil() as usize).clamp(1, 512);
        for i in 0..=steps { out.push(pol(r, from + (to - from) * i as f64 / steps as f64)) }
    };
    let mut outer = vec![pol(r2 - k, a1)];
    quad(pol(r2 - k, a1), pol(r2, a1), pol(r2, a1 + d2), &mut outer);
    arc(r2, a1 + d2, a2 - d2, &mut outer);
    quad(pol(r2, a2 - d2), pol(r2, a2), pol(r2 - k, a2), &mut outer);
    let mut inner = vec![pol(r1 + k, a1)];
    quad(pol(r1 + k, a1), pol(r1, a1), pol(r1, a1 + d1), &mut inner);
    arc(r1, a1 + d1, a2 - d1, &mut inner);
    quad(pol(r1, a2 - d1), pol(r1, a2), pol(r1 + k, a2), &mut inner);
    (outer, inner)
}

/// The one band a selection of the circular map paints: `from..to` of `n` bases (`from > to` runs over the origin) as the outer and inner chains
/// of a single polygon, in scene units. `None` for an empty selection (a caret draws nothing). A selection narrower than a stroke is widened
/// to one, about its middle; one that wraps is a single arc across the origin (not two bands with a seam); the whole sequence is a plain
/// ring with no corners. No point lies outside `r2` or inside `r1`.
pub fn selection_band(cx: f64, cy: f64, r1: f64, r2: f64, from: f64, to: f64, n: f64, k: f64) -> Option<(Vec<(f64, f64)>, Vec<(f64, f64)>)> {
    use std::f64::consts::TAU;
    if !(n > 0.0) || !from.is_finite() || !to.is_finite() || from == to { return None }
    let (from, to) = (from.clamp(0.0, n), to.clamp(0.0, n));
    let mut sweep = (to - from) / n * TAU;
    if sweep < 0.0 { sweep += TAU }                 // over the origin
    if sweep == 0.0 { return None }
    let (r1, r2) = (r1.min(r2).max(0.1), r1.max(r2));
    if sweep >= TAU - 1e-9 {
        // the whole ring: a closed annulus, so no corners to round
        let ring = |r: f64| (0..=360).map(|i| { let a = i as f64 / 360.0 * TAU; (cx + r * a.sin(), cy - r * a.cos()) }).collect::<Vec<_>>();
        return Some((ring(r2), ring(r1)));
    }
    let mid = (r1 + r2) / 2.0;
    let mut a1 = from / n * TAU;
    let narrow = (2.0 * k + 2.0) / mid;
    if sweep < narrow { a1 -= (narrow - sweep) / 2.0; sweep = narrow }
    Some(arc_band(cx, cy, r1, r2, a1, a1 + sweep, k))
}

/// The selection band as ONE closed outline (outer chain forward, inner chain back): what Electron's fill + 14px round-joined stroke
/// traces. `None` when nothing is drawn or for the whole ring (an annulus has two outlines, not one).
pub fn selection_outline(cx: f64, cy: f64, r1: f64, r2: f64, from: f64, to: f64, n: f64, k: f64) -> Option<Vec<(f64, f64)>> {
    let (o, i) = selection_band(cx, cy, r1, r2, from, to, n, k)?;
    let (f, l) = (o.first()?, o.last()?);
    if (f.0 - l.0).hypot(f.1 - l.1) < 0.01 { return None }
    let mut ring = o;
    ring.extend(i.into_iter().rev());
    ring.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 0.01);
    Some(ring)
}

/// Fill the region between two chains that both run the same way round the ring (from [`arc_band`]) and meet at each end.
/// Walking the two in step is enough: every slice of the ring between them is a quadrilateral, so no general triangulation is needed.
pub fn fill_band(painter: &Painter, outer: &[Pos2], inner: &[Pos2], fill: Color32) {
    if fill.a() == 0 || outer.len() < 2 || inner.len() < 2 { return }
    let mut mesh = eframe::egui::epaint::Mesh::default();
    for p in outer { mesh.colored_vertex(*p, fill) }
    let off = outer.len() as u32;
    for p in inner { mesh.colored_vertex(*p, fill) }
    let (mut i, mut j) = (0usize, 0usize);
    while i + 1 < outer.len() || j + 1 < inner.len() {
        // advance whichever chain is behind, in step along their lengths, and close the quad with a triangle
        let take_outer = j + 1 >= inner.len() || (i + 1 < outer.len() && (i + 1) as f32 * inner.len() as f32 <= (j + 1) as f32 * outer.len() as f32);
        if take_outer { mesh.add_triangle(i as u32, off + j as u32, i as u32 + 1); i += 1 }
        else { mesh.add_triangle(i as u32, off + j as u32, off + j as u32 + 1); j += 1 }
    }
    painter.add(Shape::mesh(mesh));
}

pub(crate) fn fill_polygon(painter: &Painter, pts: &[Pos2], fill: Color32) {
    if fill.a() == 0 { return }
    let mut mesh = eframe::egui::epaint::Mesh::default();
    for p in pts { mesh.colored_vertex(*p, fill); }
    for t in triangulate(pts) { mesh.add_triangle(t[0], t[1], t[2]); }
    painter.add(Shape::mesh(mesh));
}

/// The vertices of a stroked path that need a round join: those that turn by more than ~14 degrees (smooth curve vertices need none), and
/// only when the stroke is wide enough (over 1.2 px) for a mitred corner to show. Butt caps stay butt (scene.js sets no `stroke-linecap`).
pub(crate) fn join_points(pts: &[Pos2], closed: bool, width: f32) -> Vec<Pos2> {
    let n = pts.len();
    if width <= 1.2 || n < 3 { return Vec::new(); }
    let range = if closed { 0..n } else { 1..n - 1 };
    range.filter(|&i| {
        let (prev, next) = (pts[(i + n - 1) % n], pts[(i + 1) % n]);
        let (a, b) = (pts[i] - prev, next - pts[i]);
        a.length() > 1e-4 && b.length() > 1e-4 && a.normalized().dot(b.normalized()) < 0.97
    }).map(|i| pts[i]).collect()
}

fn opacity(c: Color32, o: Option<f64>) -> Color32 { match o { Some(o) if o < 1.0 => c.gamma_multiply(o as f32), _ => c } }

/// Where a text item's box is on the scene (for clicking): `(x0, y0, x1, y1)`.
pub fn text_box(t: &scene::Text) -> (f64, f64, f64, f64) {
    let size = t.size.unwrap_or(12.0);
    let w = scene::text_width(&t.s, size, t.font.as_deref(), t.bold == Some(true));
    if t.rotate.is_some_and(|d| d != 0.0) { return (t.x - size * 0.85, t.y - w, t.x + size * 0.25, t.y) }   // standing on end (rotate -90)
    let x0 = match t.anchor.as_deref() { Some("middle") => t.x - w / 2.0, Some("end") => t.x - w, _ => t.x };
    (x0, t.y - size * 0.85, x0 + w, t.y + size * 0.25)
}

/// Paint every item of the scene. `skip` lets the caller leave items out (it is told the item index).
pub fn paint_scene(painter: &Painter, xf: Xform, s: &Scene, p: &Palette, skip_title: bool) {
    let mut texts = 0;
    for item in &s.items {
        match item {
            Item::Rect(r) => {
                let rect = Rect::from_min_max(xf.pt(r.x, r.y), xf.pt(r.x + r.w, r.y + r.h));
                let rad = (r.rx.unwrap_or(0.0) as f32 * xf.scale).round().clamp(0.0, 255.0) as u8;
                if let Some(f) = &r.fill { painter.rect_filled(rect, CornerRadius::same(rad), opacity(colour(f, p), r.opacity)); }
                if let Some(st) = &r.stroke { let c = colour(st, p); if c.a() > 0 { painter.rect_stroke(rect, CornerRadius::same(rad), Stroke::new(r.sw.unwrap_or(1.0) as f32 * xf.scale, opacity(c, r.opacity)), StrokeKind::Inside); } }
            }
            Item::Line(l) => {
                let c = colour(l.stroke.as_deref().unwrap_or("#000"), p);
                let st = Stroke::new(l.sw.unwrap_or(1.0) as f32 * xf.scale, opacity(c, l.opacity));
                let (a, b) = (xf.pt(l.x1, l.y1), xf.pt(l.x2, l.y2));
                match &l.dash { Some(d) if d.len() >= 2 => { painter.extend(Shape::dashed_line(&[a, b], st, d[0] as f32 * xf.scale, d[1] as f32 * xf.scale)); } _ => { painter.line_segment([a, b], st); } }
            }
            Item::Circle(c) => {
                let ctr = xf.pt(c.cx, c.cy);
                let fill = c.fill.as_deref().map(|f| colour(f, p)).unwrap_or(Color32::TRANSPARENT);
                let stroke = match c.stroke.as_deref().map(|s| colour(s, p)) { Some(sc) if sc.a() > 0 => Stroke::new(c.sw.unwrap_or(1.0) as f32 * xf.scale, sc), _ => Stroke::NONE };
                painter.circle(ctr, c.r as f32 * xf.scale, fill, stroke);
            }
            Item::Path(pa) => {
                let fill = pa.fill.as_deref().map(|f| opacity(colour(f, p), pa.opacity)).unwrap_or(Color32::TRANSPARENT);
                let sc = pa.stroke.as_deref().map(|s| colour(s, p)).unwrap_or(Color32::TRANSPARENT);
                let w = pa.sw.unwrap_or(1.0) as f32 * xf.scale;
                for (poly, closed) in flatten(&pa.d) {
                    let pts: Vec<Pos2> = poly.iter().map(|q| xf.pt(q.0, q.1)).collect();
                    if closed {
                        fill_polygon(painter, &pts, fill);
                        // the filled mesh has hard, aliased edges: a hairline of the same colour on the outline gets egui's feathering
                        if fill.a() > 0 && sc.a() == 0 { painter.add(Shape::Path(eframe::egui::epaint::PathShape { points: pts.clone(), closed: true, fill: Color32::TRANSPARENT, stroke: PathStroke::new(1.0_f32, fill) })); }
                    }
                    if sc.a() > 0 {
                        let col = opacity(sc, pa.opacity);
                        // `stroke-linejoin="round"` on every stroked scene item (scene.js `paint`): a disc at each real corner
                        if col.a() == 255 { for q in join_points(&pts, closed, w) { painter.circle_filled(q, w / 2.0, col); } }
                        painter.add(Shape::Path(eframe::egui::epaint::PathShape { points: pts, closed, fill: Color32::TRANSPARENT, stroke: PathStroke::new(w, col) }));
                    }
                }
            }
            Item::Text(t) => {
                texts += 1;
                if skip_title && texts <= 2 { continue }
                let size = t.size.unwrap_or(12.0) as f32 * xf.scale;
                let font = if t.font.as_deref() == Some("mono") { theme::mono(size) } else if t.bold == Some(true) { theme::semibold(size) } else { theme::font(size) };
                if let Some(deg) = t.rotate.filter(|d| *d != 0.0) {
                    // turned text (`rotate(-90)`, the enzyme names standing on end): the baseline passes through (x, y), turning about it
                    let g = painter.layout_no_wrap(t.s.clone(), font, colour(t.fill.as_deref().unwrap_or("#000"), p));
                    let th = (deg as f32).to_radians();
                    let a = g.size().y - 0.2 * size;
                    let off = eframe::egui::vec2(a * th.sin(), -a * th.cos());
                    let origin = xf.pt(t.x, t.y) + off;
                    painter.add(Shape::Text(eframe::egui::epaint::TextShape::new(origin, g, Color32::PLACEHOLDER).with_angle(th)));
                    continue;
                }
                let anchor = match t.anchor.as_deref() { Some("middle") => Align2::CENTER_BOTTOM, Some("end") => Align2::RIGHT_BOTTOM, _ => Align2::LEFT_BOTTOM };
                let c = colour(t.fill.as_deref().unwrap_or("#000"), p);
                painter.text(xf.pt(t.x, t.y + t.size.unwrap_or(12.0) * 0.2), anchor, &t.s, font, opacity(c, t.opacity));
            }
        }
    }
}

#[cfg(test)]
mod band_tests {
    use super::*;
    use std::f64::consts::TAU;
    const C: (f64, f64) = (300.0, 300.0);
    fn dist(p: &(f64, f64)) -> f64 { ((p.0 - C.0).powi(2) + (p.1 - C.1).powi(2)).sqrt() }
    fn within(b: &(Vec<(f64, f64)>, Vec<(f64, f64)>), r1: f64, r2: f64) {
        for p in b.0.iter().chain(b.1.iter()) { let d = dist(p); assert!(d <= r2 + 1e-6 && d >= r1 - 1e-6, "{d} outside {r1}..{r2}"); assert!(p.0.is_finite() && p.1.is_finite()) }
    }
    #[test]
    fn no_vertex_beyond_the_radii() {
        for &n in &[200.0, 2657.0, 8000.0, 150_000.0] {
            for &(f, t) in &[(1.0, 2.0), (5.0, 5.5), (n - 1.0, 1.0), (n - 40.0, 60.0), (0.0, n), (n * 0.75, n * 0.25), (100.0, 100.0 + n * 0.5), (n, n - 1.0), (6240.0f64.min(n), 6259.0f64.min(n))] {
                if let Some(b) = selection_band(C.0, C.1, 150.0, 240.0, f, t, n, 7.0) { within(&b, 150.0, 240.0) }
            }
        }
    }
    #[test]
    fn outline_is_one_rounded_polygon_within_bounds() {
        let k = 7.0;
        for &(f, t) in &[(1200.0, 1220.0), (7900.0, 100.0), (1000.0, 3000.0)] {
            let o = selection_outline(C.0, C.1, 150.0, 240.0, f, t, 8000.0, k).unwrap();
            for p in &o { let d = dist(p); assert!((150.0 - 1e-6..=240.0 + 1e-6).contains(&d) && d >= 0.0, "{d}") }
            assert!(o.len() > 20, "corners are curves, not single points");
            // no sharp corner: consecutive edge directions turn by well under 90 degrees everywhere
            let m = o.len();
            for j in 0..m {
                let (a, b, c) = (o[(j + m - 1) % m], o[j], o[(j + 1) % m]);
                let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
                let cos = (u.0 * v.0 + u.1 * v.1) / (u.0.hypot(u.1) * v.0.hypot(v.1)).max(1e-12);
                assert!(cos > 0.0, "sharp corner at {j}: {cos}");
            }
        }
        assert!(selection_outline(C.0, C.1, 150.0, 240.0, 0.0, 8000.0, 8000.0, k).is_none());
    }
    #[test]
    fn empty_selection_draws_nothing() {
        assert!(selection_band(C.0, C.1, 150.0, 240.0, 12.0, 12.0, 8000.0, 7.0).is_none());
        assert!(selection_band(C.0, C.1, 150.0, 240.0, f64::NAN, 12.0, 8000.0, 7.0).is_none());
    }
    #[test]
    fn tiny_selection_is_a_small_bounded_blob() {
        let (o, i) = selection_band(C.0, C.1, 150.0, 240.0, 6240.0, 6241.0, 8000.0, 7.0).unwrap();
        let bb = |v: &[(f64, f64)]| v.iter().fold((f64::MAX, f64::MIN, f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0), a.2.min(p.1), a.3.max(p.1)));
        let (a, b) = (bb(&o), bb(&i));
        assert!(a.1 - a.0 < 20.0 && b.1 - b.0 < 20.0, "{a:?} {b:?}");   // 16 units wide, not a long sliver
        assert!(o.iter().zip(i.iter()).all(|(p, q)| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt() < 100.0));
    }
    #[test]
    fn wrapped_selection_is_one_continuous_band() {
        let n = 8000.0;
        let (o, i) = selection_band(C.0, C.1, 150.0, 240.0, n - 100.0, 100.0, n, 7.0).unwrap();
        // the angle of the outer chain only ever advances (clockwise) across the origin: no second band, no jump back
        let ang = |p: &(f64, f64)| { let a = (p.0 - C.0).atan2(C.1 - p.1); if a < 0.0 { a + TAU } else { a } };
        let mut jumps = 0;
        for w in o.windows(2) { let d = ang(&w[1]) - ang(&w[0]); if d < -1e-9 { jumps += 1; assert!(d < -TAU + 0.1, "chain steps backwards: {d}") } }
        assert_eq!(jumps, 1, "wraps the origin once");
        // sweep is 200 bases of 8000, not the other way round the ring
        let total: f64 = (0..o.len() - 1).map(|k| { let d = ang(&o[k + 1]) - ang(&o[k]); if d < 0.0 { d + TAU } else { d } }).sum();
        assert!((total - 200.0 / n * TAU).abs() < 0.02, "{total}");
        assert_eq!(o.len() > 4, i.len() > 4);
    }
    #[test]
    fn whole_sequence_is_a_plain_ring() {
        let (o, i) = selection_band(C.0, C.1, 150.0, 240.0, 0.0, 8000.0, 8000.0, 7.0).unwrap();
        assert!(o.iter().all(|p| (dist(p) - 240.0).abs() < 1e-6) && i.iter().all(|p| (dist(p) - 150.0).abs() < 1e-6));
    }
    #[test]
    fn rounded_corners_only_at_the_two_real_ends() {
        // outer chain radius is the full r2 along the whole arc and drops only within the corner radius of the two ends
        let (o, _) = selection_band(C.0, C.1, 150.0, 240.0, 7900.0, 100.0, 8000.0, 7.0).unwrap();
        let mid = o.iter().filter(|p| (dist(p) - 240.0).abs() < 1e-6).count();
        assert!(mid > o.len() - 14, "{mid} of {}", o.len());
    }
}

#[cfg(test)]
mod round_join_tests {
    use super::*;
    use eframe::egui::pos2;
    #[test]
    fn a_corner_gets_a_round_join_a_smooth_vertex_and_an_end_do_not() {
        let tri = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(5.0, 8.0)];
        assert_eq!(join_points(&tri, true, 3.0).len(), 3, "all three corners of a closed arrowhead");
        assert_eq!(join_points(&tri, false, 3.0), vec![pos2(10.0, 0.0)], "an open path: the ends keep butt caps");
        assert!(join_points(&tri, true, 0.8).is_empty(), "a hairline needs none");
        let arc: Vec<Pos2> = (0..20).map(|k| { let t = k as f32 * 0.05; pos2(t.cos() * 50.0, t.sin() * 50.0) }).collect();
        assert!(join_points(&arc, false, 3.0).is_empty(), "a flattened curve is smooth");
    }
}
