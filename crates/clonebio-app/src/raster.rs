//! A small anti-aliased rasteriser for a core [`Scene`], so a figure can be saved as a PNG (the map, in the workbench). Scanline fill with
//! 4 sub-scanlines and exact horizontal coverage, strokes as joined quads, dashes, and text drawn from the app's own fonts (`ab_glyph` outlines,
//! so rotation and stretch work). Everything is drawn on white, as the SVG and PDF are.
use ab_glyph::{Font, FontRef, OutlineCurve};
use clonebio_core::scene::{safe_colour, text_width, Cmd, Item, Scene};

type P = (f64, f64);
const SS: usize = 4;

struct Canvas { w: usize, h: usize, px: Vec<[f32; 3]> }

fn colour(c: &Option<String>) -> Option<[f32; 3]> {
    let h = safe_colour(c.as_deref(), Some("none"));
    if h == "none" || h.len() < 7 { return None }
    let p = |i: usize| i64::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
    Some([p(1), p(3), p(5)])
}

fn area(p: &[P]) -> f64 { let n = p.len(); (0..n).map(|i| { let (a, b) = (p[i], p[(i + 1) % n]); a.0 * b.1 - b.0 * a.1 }).sum::<f64>() / 2.0 }
fn upright(mut p: Vec<P>) -> Vec<P> { if area(&p) < 0.0 { p.reverse() } p }

impl Canvas {
    fn fill(&mut self, polys: &[Vec<P>], col: [f32; 3], alpha: f32) {
        let mut edges: Vec<(P, P)> = vec![];
        let (mut y0, mut y1) = (f64::MAX, f64::MIN);
        for p in polys {
            if p.len() < 3 { continue }
            for i in 0..p.len() { let (a, b) = (p[i], p[(i + 1) % p.len()]); if (a.1 - b.1).abs() > 1e-9 { edges.push((a, b)); } y0 = y0.min(a.1); y1 = y1.max(a.1); }
        }
        if edges.is_empty() { return }
        let (ra, rb) = (y0.floor().max(0.0) as usize, (y1.ceil().max(0.0) as usize).min(self.h));
        for y in ra..rb {
            let mut cov = vec![0f32; self.w];
            let mut any = false;
            for s in 0..SS {
                let sy = y as f64 + (s as f64 + 0.5) / SS as f64;
                let mut xs: Vec<(f64, i32)> = vec![];
                for (a, b) in &edges {
                    let (lo, hi, dir) = if a.1 < b.1 { (a, b, 1) } else { (b, a, -1) };
                    if sy >= lo.1 && sy < hi.1 { xs.push((lo.0 + (sy - lo.1) / (hi.1 - lo.1) * (hi.0 - lo.0), dir)); }
                }
                xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                let mut wind = 0;
                for k in 0..xs.len() {
                    wind += xs[k].1;
                    if wind != 0 && k + 1 < xs.len() {
                        let (a, b) = (xs[k].0.max(0.0), xs[k + 1].0.min(self.w as f64));
                        if b <= a { continue }
                        any = true;
                        let (ia, ib) = (a.floor() as usize, (b.ceil() as usize).min(self.w));
                        for x in ia..ib { let l = a.max(x as f64); let r = b.min(x as f64 + 1.0); if r > l { cov[x] += ((r - l) / SS as f64) as f32; } }
                    }
                }
            }
            if !any { continue }
            for x in 0..self.w { let a = (cov[x].min(1.0)) * alpha; if a > 0.0 { let d = &mut self.px[y * self.w + x]; for c in 0..3 { d[c] = d[c] * (1.0 - a) + col[c] * a; } } }
        }
    }
}

fn bezier(p0: P, c1: P, c2: P, p: P, out: &mut Vec<P>) {
    for i in 1..=16 { let t = i as f64 / 16.0; let u = 1.0 - t; out.push((u * u * u * p0.0 + 3.0 * u * u * t * c1.0 + 3.0 * u * t * t * c2.0 + t * t * t * p.0, u * u * u * p0.1 + 3.0 * u * u * t * c1.1 + 3.0 * u * t * t * c2.1 + t * t * t * p.1)); }
}

/// A path as polylines, each with whether it is closed; coordinates multiplied by `k`.
fn flatten(d: &[Cmd], k: f64) -> Vec<(Vec<P>, bool)> {
    let mut out: Vec<(Vec<P>, bool)> = vec![];
    let mut cur: Vec<P> = vec![];
    for c in d {
        match *c {
            Cmd::M(x, y) => { if cur.len() > 1 { out.push((std::mem::take(&mut cur), false)); } cur = vec![(x * k, y * k)]; }
            Cmd::L(x, y) => cur.push((x * k, y * k)),
            Cmd::C(a, b, c2, d2, x, y) => { let s = cur.last().copied().unwrap_or((x * k, y * k)); bezier(s, (a * k, b * k), (c2 * k, d2 * k), (x * k, y * k), &mut cur); }
            Cmd::Z => { if cur.len() > 1 { out.push((std::mem::take(&mut cur), true)); } }
        }
    }
    if cur.len() > 1 { out.push((cur, false)); }
    out
}

fn dashed(p: &[P], closed: bool, dash: &[f64]) -> Vec<Vec<P>> {
    let mut pts = p.to_vec();
    if closed { pts.push(p[0]); }
    let total: f64 = dash.iter().sum();
    if dash.is_empty() || total <= 0.0 { return vec![pts] }
    let (mut out, mut cur, mut idx, mut left, mut on) = (vec![], vec![pts[0]], 0usize, dash[0], true);
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let mut pos = 0.0;
        while len - pos > left {
            pos += left;
            let q = (a.0 + (b.0 - a.0) * pos / len, a.1 + (b.1 - a.1) * pos / len);
            if on { cur.push(q); out.push(std::mem::take(&mut cur)); } else { cur = vec![q]; }
            on = !on; idx = (idx + 1) % dash.len(); left = dash[idx].max(0.01);
        }
        left -= len - pos;
        if on { cur.push(b); }
    }
    if on && cur.len() > 1 { out.push(cur); }
    out
}

fn stroke_polys(line: &[P], closed: bool, sw: f64, dash: Option<&Vec<f64>>) -> Vec<Vec<P>> {
    let parts = match dash { Some(d) if !d.is_empty() => dashed(line, closed, d), _ => { let mut v = line.to_vec(); if closed { v.push(line[0]); } vec![v] } };
    let h = sw / 2.0;
    let mut out = vec![];
    for part in parts {
        for w in part.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = (dx * dx + dy * dy).sqrt();
            if l < 1e-9 { continue }
            let (nx, ny) = (-dy / l * h, dx / l * h);
            out.push(upright(vec![(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]));
        }
        if h > 0.8 { for p in &part { out.push(upright((0..10).map(|i| { let t = i as f64 / 10.0 * std::f64::consts::TAU; (p.0 + h * t.cos(), p.1 + h * t.sin()) }).collect())); } }
    }
    out
}

fn rect_poly(x: f64, y: f64, w: f64, h: f64, rx: f64) -> Vec<P> {
    let r = rx.min(w / 2.0).min(h / 2.0).max(0.0);
    if r < 0.5 { return vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)] }
    let mut p = vec![];
    for (cx, cy, a0) in [(x + w - r, y + r, -90.0f64), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0), (x + r, y + r, 180.0)] {
        for i in 0..=6 { let a = (a0 + 90.0 * i as f64 / 6.0).to_radians(); p.push((cx + r * a.cos(), cy + r * a.sin())); }
    }
    p
}

fn font(mono: bool, bold: bool) -> Option<FontRef<'static>> {
    let bytes: &'static [u8] = if mono { include_bytes!("../assets/fonts/Hack-Regular.ttf") } else if bold { include_bytes!("../assets/fonts/Inter-700.ttf") } else { include_bytes!("../assets/fonts/Inter-400.ttf") };
    FontRef::try_from_slice(bytes).ok()
}

fn text_polys(t: &clonebio_core::scene::Text, k: f64) -> Vec<Vec<P>> {
    let size = t.size.filter(|s| *s != 0.0).unwrap_or(12.0);
    let (mono, bold) = (t.font.as_deref() == Some("mono"), t.bold == Some(true));
    let Some(f) = font(mono, bold) else { return vec![] };
    let upm = f.units_per_em().unwrap_or(1000.0) as f64;
    let sc = size / upm;
    let width = text_width(&t.s, size, t.font.as_deref(), bold);
    let start = match t.anchor.as_deref() { Some("middle") => -width / 2.0, Some("end") => -width, _ => 0.0 };
    let sx = t.sx.filter(|v| *v != 0.0).unwrap_or(1.0);
    let rot = t.rotate.unwrap_or(0.0).to_radians();
    let (cs, sn) = (rot.cos(), rot.sin());
    let mut pen = start;
    let mut polys = vec![];
    for ch in t.s.chars() {
        let id = f.glyph_id(ch);
        let place = |gx: f32, gy: f32| -> P {
            let (lx, ly) = ((pen + gx as f64 * sc) * if t.rotate.is_some() { 1.0 } else { sx }, -gy as f64 * sc);
            ((t.x + lx * cs - ly * sn) * k, (t.y + lx * sn + ly * cs) * k)
        };
        if let Some(o) = f.outline(id) {
            let mut cur: Vec<P> = vec![];
            let mut last: Option<(f32, f32)> = None;
            for c in &o.curves {
                let (s, pts): ((f32, f32), Vec<(f32, f32)>) = match *c {
                    OutlineCurve::Line(a, b) => ((a.x, a.y), vec![(b.x, b.y)]),
                    OutlineCurve::Quad(a, b, c2) => ((a.x, a.y), (1..=6).map(|i| { let t = i as f32 / 6.0; let u = 1.0 - t; (u * u * a.x + 2.0 * u * t * b.x + t * t * c2.x, u * u * a.y + 2.0 * u * t * b.y + t * t * c2.y) }).collect()),
                    OutlineCurve::Cubic(a, b, c2, d) => ((a.x, a.y), (1..=8).map(|i| { let t = i as f32 / 8.0; let u = 1.0 - t; (u * u * u * a.x + 3.0 * u * u * t * b.x + 3.0 * u * t * t * c2.x + t * t * t * d.x, u * u * u * a.y + 3.0 * u * u * t * b.y + 3.0 * u * t * t * c2.y + t * t * t * d.y) }).collect()),
                };
                if last != Some(s) { if cur.len() > 2 { polys.push(std::mem::take(&mut cur)); } cur = vec![place(s.0, s.1)]; }
                for p in &pts { cur.push(place(p.0, p.1)); }
                last = pts.last().copied();
            }
            if cur.len() > 2 { polys.push(cur); }
        }
        pen += f.h_advance_unscaled(id) as f64 * sc;
    }
    polys
}

/// The scene as a PNG, `scale` pixels per scene unit.
pub fn scene_to_png(scene: &Scene, scale: f64) -> Result<Vec<u8>, String> {
    let (w, h) = (((scene.width * scale).ceil() as usize).clamp(1, 12000), ((scene.height * scale).ceil() as usize).clamp(1, 12000));
    let mut cv = Canvas { w, h, px: vec![[1.0; 3]; w * h] };
    let k = scale;
    let stroke = |cv: &mut Canvas, lines: &[(Vec<P>, bool)], col: &Option<String>, sw: Option<f64>, dash: &Option<Vec<f64>>, a: f32| {
        if let Some(c) = colour(col) { for (l, closed) in lines { if l.len() > 1 { let polys = stroke_polys(l, *closed, sw.unwrap_or(1.0) * k, dash.as_ref().map(|d| d.iter().map(|v| v * k).collect()).as_ref()); cv.fill(&polys, c, a); } } }
    };
    for it in &scene.items {
        match it {
            Item::Rect(r) => {
                let a = r.opacity.unwrap_or(1.0) as f32;
                let poly = rect_poly(r.x * k, r.y * k, r.w * k, r.h * k, r.rx.unwrap_or(0.0) * k);
                if let Some(c) = colour(&r.fill) { cv.fill(std::slice::from_ref(&poly), c, a); }
                stroke(&mut cv, &[(poly, true)], &r.stroke, r.sw, &r.dash, a);
            }
            Item::Line(l) => stroke(&mut cv, &[(vec![(l.x1 * k, l.y1 * k), (l.x2 * k, l.y2 * k)], false)], &l.stroke, l.sw, &l.dash, l.opacity.unwrap_or(1.0) as f32),
            Item::Path(p) => {
                let a = p.opacity.unwrap_or(1.0) as f32;
                let lines = flatten(&p.d, k);
                if let Some(c) = colour(&p.fill) { let polys: Vec<Vec<P>> = lines.iter().map(|(l, _)| l.clone()).collect(); cv.fill(&polys, c, a); }
                stroke(&mut cv, &lines, &p.stroke, p.sw, &p.dash, a);
            }
            Item::Circle(c) => {
                let a = c.opacity.unwrap_or(1.0) as f32;
                let poly: Vec<P> = (0..48).map(|i| { let t = i as f64 / 48.0 * std::f64::consts::TAU; ((c.cx + c.r * t.cos()) * k, (c.cy + c.r * t.sin()) * k) }).collect();
                if let Some(col) = colour(&c.fill) { cv.fill(std::slice::from_ref(&poly), col, a); }
                stroke(&mut cv, &[(poly, true)], &c.stroke, c.sw, &c.dash, a);
            }
            Item::Text(t) => { let col = colour(&t.fill).unwrap_or([0.0; 3]); let polys = text_polys(t, k); cv.fill(&polys, col, t.opacity.unwrap_or(1.0) as f32); }
        }
    }
    let mut img = image::RgbImage::new(w as u32, h as u32);
    for (i, p) in cv.px.iter().enumerate() { img.put_pixel((i % w) as u32, (i / w) as u32, image::Rgb([(p[0] * 255.0 + 0.5) as u8, (p[1] * 255.0 + 0.5) as u8, (p[2] * 255.0 + 0.5) as u8])); }
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}
