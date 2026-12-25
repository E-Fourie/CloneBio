//! The gel picture (port of `main:app/js/views/gel-view.js`): numbers first ([`compute`], testable), then painting with egui's painter.
//! The same numbers drive the saved SVG/PDF through `clonebio_core::figures::gel_scene`.
use super::model::{Band, Resolved};
use crate::theme;
use clonebio_core::gel::{self, PlacedBand};
use clonebio_core::numfmt::{js_num, locale_en};
use eframe::egui::{epaint::Mesh, pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape};
use serde_json::Map;

pub const LANE_W: f32 = 60.0;
pub const PAD_L: f32 = 76.0;
pub const PAD_R: f32 = 76.0;
pub const PAD_T: f32 = 54.0;
pub const GEL_H: f32 = 400.0;
pub const MIN_W: f32 = 380.0;
pub const KEY_LINE: f32 = 17.0;
pub const KEY_GAP: f32 = 26.0;
/// A gel always shows at least this many wells.
pub const MIN_LANES: usize = 6;

/// `STAINS` of gel-view.js: slab gradient, well colour, band colour, glow.
///
/// "White on dark" keeps gel-view.js's band and glow, but its slab is neutral grey here, not the stylesheet's
/// `['#14171c', '#0b0d10']`: those are 8 steps bluer in B than in R and the slab read navy on screen. theme.css asks for the
/// opposite ("red, green and blue within two steps of each other, so the interface reads as black and grey rather than navy"),
/// so the two ends keep their luminance (Rec. 709: 22.7 and 12.8) and lose the cast. The orange and ink stains are unchanged.
pub struct Stain { pub bg: [Color32; 2], pub well: Color32, pub band: [u8; 3], pub glow: bool }
pub fn stain(i: usize) -> Stain {
    let h = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    match i {
        1 => Stain { bg: [h(0x17110d), h(0x0c0806)], well: h(0x050303), band: [255, 156, 84], glow: true },
        2 => Stain { bg: [h(0xf2f2ee), h(0xe4e4de)], well: h(0xc9c9c2), band: [28, 32, 40], glow: false },
        _ => Stain { bg: [h(0x171717), h(0x0d0d0d)], well: h(0x060606), band: [236, 240, 245], glow: true },
    }
}

#[derive(Clone, Debug)]
pub struct LaneL { pub head: String, pub ladder: bool, pub empty: bool, pub bands: Vec<(Band, f32)> }

#[derive(Clone, Debug)]
pub struct Layout {
    pub w: f32, pub h: f32, pub slab_x: f32,
    pub x0: f32, pub x1: f32, pub y0: f32, pub y1: f32,
    pub gel_top: f32, pub key_top: f32,
    pub lanes: Vec<LaneL>,
    /// One entry per lane that is not padding: heading and the wrapped label lines.
    pub key: Vec<(String, Vec<String>)>,
    pub caption: String,
    pub first: Option<usize>, pub last: Option<usize>,
}

/// Splits text into lines no wider than `max_w`, breaking at spaces (and inside a word only if it is too long).
pub fn wrap(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    let mut line = String::new();
    for w in text.split_whitespace() {
        let try_line = if line.is_empty() { w.to_string() } else { format!("{line} {w}") };
        if measure(&try_line) <= max_w { line = try_line; continue; }
        if !line.is_empty() { lines.push(std::mem::take(&mut line)); }
        let mut rest: Vec<char> = w.chars().collect();
        while measure(&rest.iter().collect::<String>()) > max_w && rest.len() > 1 {
            let mut k = rest.len() - 1;
            while k > 1 && measure(&rest[..k].iter().collect::<String>()) > max_w { k -= 1; }
            lines.push(rest[..k].iter().collect());
            rest = rest[k..].to_vec();
        }
        line = rest.into_iter().collect();
    }
    if !line.is_empty() { lines.push(line); }
    if lines.is_empty() { lines.push(String::new()); }
    lines
}

/// Where everything goes. `measure` gives the width of a 12px label (the key wraps to the picture's width).
pub fn compute(lanes: &[Resolved], percent: f64, spread: f64, measure: &dyn Fn(&str) -> f32) -> Layout {
    // a gel always shows at least MIN_LANES wells; lanes with nothing in them are left empty
    let mut raw: Vec<gel::Lane> = lanes.iter().map(|l| gel::Lane {
        bands: l.bands.iter().map(|b| PlacedBand { size: b.size, y: None, extra: Map::new() }).collect(), extra: Map::new() }).collect();
    let mut meta: Vec<(String, bool, bool)> = lanes.iter().map(|l| (l.label.clone(), l.ladder, false)).collect();
    while raw.len() < MIN_LANES { raw.push(gel::Lane { bands: vec![], extra: Map::new() }); meta.push((String::new(), false, true)); }
    let placed = gel::layout(&raw, percent, Some(spread));
    let mut n = 0;
    let mut out: Vec<LaneL> = vec![];
    for (i, pl) in placed.iter().enumerate() {
        let (_, ladder, empty) = &meta[i];
        let head = if *ladder { "MW".to_string() } else if *empty { String::new() } else { n += 1; n.to_string() };
        let bands = pl.bands.iter().enumerate().map(|(k, b)| {
            let src = if i < lanes.len() { lanes[i].bands[k] } else { Band { size: b.size, count: 1.0, intensity: 0.75 } };
            (src, b.y.unwrap_or(0.0) as f32)
        }).collect();
        out.push(LaneL { head, ladder: *ladder, empty: *empty, bands });
    }
    let nl = out.len() as f32;
    let w = MIN_W.max(PAD_L + nl * LANE_W + PAD_R);
    let slab_x = ((w - nl * LANE_W) / 2.0).round();
    let (key_x_pad, indent) = (18.0, 30.0);
    let key_w = w - 2.0 * key_x_pad;
    let key: Vec<(String, Vec<String>)> = out.iter().enumerate().filter(|(_, l)| !l.empty).map(|(i, l)| {
        let label = if !meta[i].0.is_empty() { meta[i].0.clone() } else if l.ladder { "Ladder".into() } else { "Sample".into() };
        (l.head.clone(), wrap(&label, key_w - indent, measure))
    }).collect();
    let key_lines: usize = key.iter().map(|k| k.1.len()).sum();
    let (gel_top, gel_bottom) = (PAD_T, PAD_T + GEL_H);
    let key_top = gel_bottom + KEY_GAP + 12.0;
    let h = key_top + key_lines as f32 * KEY_LINE + 36.0;
    let first = out.iter().position(|l| l.ladder);
    let last = out.iter().rposition(|l| l.ladder);
    Layout { w, h, slab_x, x0: slab_x - 14.0, x1: slab_x + nl * LANE_W + 14.0, y0: gel_top - 26.0, y1: gel_bottom + 10.0, gel_top, key_top, lanes: out, key,
        caption: format!("{}% agarose · simulated; sizes in bp", js_num(percent)), first, last }
}

/// A band's hit rectangle for the tooltip.
pub struct Hit { pub rect: Rect, pub text: String }

pub struct Colors { pub ink: Color32, pub muted: Color32 }

fn rr(r: f32) -> CornerRadius { CornerRadius::same(r.round().clamp(0.0, 255.0) as u8) }

fn vgrad(painter: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top); m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.right_bottom(), bottom); m.colored_vertex(r.left_bottom(), bottom);
    m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(m));
}

fn text_c(painter: &Painter, p: Pos2, a: Align2, s: &str, font: eframe::egui::FontId, c: Color32) { painter.text(p, a, s, font, c); }

/// Band thickness in px: set by the band's own mass, independent of the brightness slider.
pub fn band_thickness(intensity: f32) -> f32 { 2.0 + 3.2 * intensity.clamp(0.0, 1.0) }

/// Paint the picture with its top left corner at `o`. Returns where the band tooltips are.
pub fn paint(painter: &Painter, o: Pos2, lay: &Layout, stain_i: usize, exposure: f32, ladder_labels: bool, col: &Colors) -> Vec<Hit> {
    let s = stain(stain_i);
    let at = |x: f32, y: f32| pos2(o.x + x, o.y + y);
    // the slab: a rounded rectangle with a top-to-bottom gradient (rounded ends in the end colours, gradient between)
    let slab = Rect::from_min_max(at(lay.x0, lay.y0), at(lay.x1, lay.y1));
    painter.rect_filled(slab, rr(8.0), s.bg[0]);
    painter.rect_filled(Rect::from_min_max(pos2(slab.min.x, slab.max.y - 16.0), slab.max), rr(8.0), s.bg[1]);
    vgrad(painter, Rect::from_min_max(pos2(slab.min.x, slab.min.y + 8.0), pos2(slab.max.x, slab.max.y - 8.0)), s.bg[0], s.bg[1]);
    let mut hits = vec![];
    for (i, lane) in lay.lanes.iter().enumerate() {
        let lx = lay.slab_x + i as f32 * LANE_W;
        text_c(painter, at(lx + LANE_W / 2.0, lay.y0 - 5.0), Align2::CENTER_BOTTOM, &lane.head, theme::semibold(13.0), col.ink);
        painter.rect_filled(Rect::from_min_size(at(lx + 6.0, lay.gel_top - 20.0), vec2(LANE_W - 12.0, 14.0)), rr(3.0), s.well);
        for (b, by) in &lane.bands {
            let y = lay.gel_top + by * GEL_H;
            let inten = (b.intensity as f32 * exposure).clamp(0.0, 1.0);
            let t = band_thickness(b.intensity as f32); // brightness never changes the size of a band
            let alpha = (0.25 + 0.75 * inten.powf(0.8)).min(1.0);
            let (bx, bw) = (lx + 8.0, LANE_W - 16.0);
            let rect = Rect::from_min_size(at(bx, y - t / 2.0), vec2(bw, t));
            let c = |a: f32| Color32::from_rgba_unmultiplied(s.band[0], s.band[1], s.band[2], (a * 255.0).round() as u8);
            if s.glow {
                // canvas shadowBlur: a gaussian halo (sigma = blur / 2) of the band's colour at 55% of its alpha. A thin bar blurred this way
                // peaks at 0.55 * alpha * t / (sigma * sqrt(2 pi)) and falls off as exp(-d^2 / 2 sigma^2); drawn as one mesh of rounded rings
                // whose vertex alpha follows that curve (stacked translucent layers lose too much to 8-bit rounding).
                let sigma = (5.0 + 9.0 * (b.intensity as f32).clamp(0.0, 1.0)) / 2.0;
                let peak = (0.55 * alpha * t / (sigma * 2.5066)).min(0.55 * alpha);
                // measured against the browser: the halo reaches about 0.8 of the nominal sigma and its edge value is 0.8 of the formula's
                halo(painter, rect, sigma * 0.8, peak * 0.8, s.band);
            }
            painter.rect_filled(rect, rr(t / 2.0), c(alpha));
            let hh = t.max(8.0);
            let lane_name = if lane.head == "MW" { "ladder".to_string() } else { format!("lane {}", lane.head) };
            let count = if b.count > 1.0 { format!(" (×{})", js_num(b.count)) } else { String::new() };
            hits.push(Hit { rect: Rect::from_min_size(at(bx, y - hh / 2.0), vec2(bw, hh)), text: format!("{} bp{} · {}", locale_en(b.size), count, lane_name) });
        }
        // size labels beside the first and last ladder, outside the slab and level with each band
        if ladder_labels && lane.ladder && (Some(i) == lay.first || Some(i) == lay.last) {
            let left = Some(i) == lay.first;
            let mut last_y = -99.0f32;
            for (b, by) in &lane.bands {
                let y = lay.gel_top + by * GEL_H;
                if y - last_y < 11.0 { continue; }
                last_y = y;
                // canvas draws the text on the alphabetic baseline (y + 3.5); egui centres, and 10.5px text has its middle about 3.5px above it
                text_c(painter, at(if left { lay.x0 - 6.0 } else { lay.x1 + 6.0 }, y), if left { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER },
                    &locale_en(b.size), theme::font(10.5), col.muted);
            }
        }
    }
    // the key: baseline at ky
    let mut ky = lay.key_top;
    for (head, lines) in &lay.key {
        painter.text(at(18.0, ky), Align2::LEFT_BOTTOM, head, theme::semibold(12.0), col.ink);
        for line in lines { painter.text(at(48.0, ky), Align2::LEFT_BOTTOM, line, theme::font(12.0), col.ink); ky += KEY_LINE; }
    }
    painter.text(at(18.0, lay.h - 12.0), Align2::LEFT_BOTTOM, &lay.caption, theme::font(11.0), col.muted);
    hits
}

/// A soft halo around a stadium-shaped bar: rings at growing distance, alpha `peak * exp(-d^2 / 2 sigma^2)`, fading to nothing at 3.5 sigma.
fn halo(painter: &Painter, rect: Rect, sigma: f32, peak: f32, band: [u8; 3]) {
    const RINGS: usize = 12;
    const ARC: usize = 6;
    let r0 = rect.height() / 2.0;
    let ring = |d: f32| -> Vec<Pos2> {
        let r = r0 + d;
        let (l, rt) = (rect.min.x + r0, rect.max.x - r0);
        let cy = rect.center().y;
        let mut v = Vec::with_capacity(2 * (ARC + 1));
        for i in 0..=ARC { let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / ARC as f32; v.push(pos2(rt + r * a.cos(), cy + r * a.sin())); }
        for i in 0..=ARC { let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / ARC as f32; v.push(pos2(l + r * a.cos(), cy + r * a.sin())); }
        v
    };
    let col = |d: f32| { let a = if d >= 3.5 * sigma { 0.0 } else { peak * (-d * d / (2.0 * sigma * sigma)).exp() }; Color32::from_rgba_unmultiplied(band[0], band[1], band[2], (a * 255.0).round() as u8) };
    let mut mesh = Mesh::default();
    let n = 2 * (ARC + 1) as u32;
    for k in 0..=RINGS {
        let d = 3.5 * sigma * k as f32 / RINGS as f32;
        for p in ring(d) { mesh.colored_vertex(p, col(d)); }
    }
    for k in 0..RINGS as u32 {
        for i in 0..n { let (a, b) = (k * n + i, k * n + (i + 1) % n); mesh.add_triangle(a, b, a + n); mesh.add_triangle(b, b + n, a + n); }
    }
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brightness_never_changes_thickness() {
        // thickness depends only on the band, so any exposure gives the same geometry
        assert_eq!(band_thickness(0.5), 3.6);
        assert_eq!(band_thickness(2.0), band_thickness(1.0));
    }
}
