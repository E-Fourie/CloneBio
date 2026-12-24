//! The saved gel picture, drawn offscreen at its own resolution (the JS `toPng`: twice the size, on white). The picture is made from the
//! same [`Layout`] the screen uses, with a small software raster, so the file does not depend on the window, its scale or what covers it.
use super::canvas::{stain, Layout, GEL_H, LANE_W};
use crate::views::gelimage::export::{fonts, Canvas, HA};
use clonebio_core::numfmt::locale_en;

const INK: [f32; 3] = [30.0, 41.0, 59.0];
const MUTED: [f32; 3] = [100.0, 116.0, 139.0];

/// Coverage (0..1) of a rounded rectangle at a point, and the signed distance outside it (negative inside).
fn sdf(x: f64, y: f64, r: (f64, f64, f64, f64), rad: f64) -> f64 {
    let (cx, cy, hx, hy) = ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0, (r.2 - r.0) / 2.0, (r.3 - r.1) / 2.0);
    let rad = rad.min(hx).min(hy); let (qx, qy) = ((x - cx).abs() - (hx - rad), (y - cy).abs() - (hy - rad));
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}
fn fill_rr(c: &mut Canvas, r: (f64, f64, f64, f64), rad: f64, col: impl Fn(f64) -> ([f32; 3], f32)) {
    for y in (r.1.floor() as i64 - 1).max(0)..=(r.3.ceil() as i64 + 1).min(c.h as i64 - 1) { for x in (r.0.floor() as i64 - 1).max(0)..=(r.2.ceil() as i64 + 1).min(c.w as i64 - 1) {
        let cov = (0.5 - sdf(x as f64 + 0.5, y as f64 + 0.5, r, rad)).clamp(0.0, 1.0); if cov > 0.0 { let (k, a) = col(y as f64 + 0.5); c.blend(x, y, k, a * cov as f32); }
    } }
}
#[allow(dead_code)] // not called today; kept as part of the module's helper set
fn hex(v: u32) -> [f32; 3] { [(v >> 16) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32] }

/// The picture as PNG bytes. `sc` is the scale (the JS saves at 2).
pub fn render_png(lay: &Layout, stain_i: usize, exposure: f32, ladder_labels: bool, sc: f64) -> Vec<u8> {
    let (w, h) = ((lay.w as f64 * sc).ceil() as usize, (lay.h as f64 * sc).ceil() as usize);
    let mut c = Canvas { w, h, px: vec![[255.0, 255.0, 255.0, 1.0]; w * h] };
    let s = stain(stain_i); let f = fonts();
    let col = |k: eframe::egui::Color32| [k.r() as f32, k.g() as f32, k.b() as f32];
    let (b0, b1) = (col(s.bg[0]), col(s.bg[1])); let well = col(s.well); let band = [s.band[0] as f32, s.band[1] as f32, s.band[2] as f32];
    let (x0, y0, x1, y1) = (lay.x0 as f64 * sc, lay.y0 as f64 * sc, lay.x1 as f64 * sc, lay.y1 as f64 * sc);
    fill_rr(&mut c, (x0, y0, x1, y1), 8.0 * sc, |y| { let t = ((y - y0) / (y1 - y0)).clamp(0.0, 1.0) as f32; ([b0[0] + (b1[0] - b0[0]) * t, b0[1] + (b1[1] - b0[1]) * t, b0[2] + (b1[2] - b0[2]) * t], 1.0) });
    for (i, lane) in lay.lanes.iter().enumerate() {
        let lx = (lay.slab_x + i as f32 * LANE_W) as f64;
        c.text_on_baseline(&f.bold, 13.0 * sc, &lane.head, (lx + LANE_W as f64 / 2.0) * sc, (lay.y0 as f64 - 8.0) * sc, HA::Center, INK);
        fill_rr(&mut c, ((lx + 6.0) * sc, (lay.gel_top as f64 - 20.0) * sc, (lx + LANE_W as f64 - 6.0) * sc, (lay.gel_top as f64 - 6.0) * sc), 3.0 * sc, |_| (well, 1.0));
        for (b, by) in &lane.bands {
            let y = lay.gel_top as f64 + *by as f64 * GEL_H as f64;
            let inten = (b.intensity as f32 * exposure).clamp(0.0, 1.0);
            let t = 2.0 + 3.2 * b.intensity.clamp(0.0, 1.0); let alpha = (0.25 + 0.75 * inten.powf(0.8)).min(1.0);
            let r = ((lx + 8.0) * sc, (y - t / 2.0) * sc, (lx + LANE_W as f64 - 8.0) * sc, (y + t / 2.0) * sc);
            if s.glow {
                let sigma = (5.0 + 9.0 * b.intensity.clamp(0.0, 1.0)) / 2.0 * 0.8 * sc;
                let peak = ((0.55 * alpha as f64 * t / ((sigma / sc / 0.8) * 2.5066)).min(0.55 * alpha as f64) * 0.8) as f32;
                let reach = 3.5 * sigma;
                for py in (r.1 - reach).floor().max(0.0) as i64..=((r.3 + reach).ceil() as i64).min(h as i64 - 1) { for px in (r.0 - reach).floor().max(0.0) as i64..=((r.2 + reach).ceil() as i64).min(w as i64 - 1) {
                    let d = sdf(px as f64 + 0.5, py as f64 + 0.5, r, (r.3 - r.1) / 2.0); if d > 0.0 && d < reach { c.blend(px, py, band, peak * (-d * d / (2.0 * sigma * sigma)).exp() as f32); }
                } }
            }
            fill_rr(&mut c, r, t / 2.0 * sc, |_| (band, alpha));
        }
        if ladder_labels && lane.ladder && (Some(i) == lay.first || Some(i) == lay.last) {
            let left = Some(i) == lay.first; let mut last_y = -99.0f64;
            for (b, by) in &lane.bands {
                let y = lay.gel_top as f64 + *by as f64 * GEL_H as f64; if y - last_y < 11.0 { continue; } last_y = y;
                c.text_on_baseline(&f.sans, 10.5 * sc, &locale_en(b.size), (if left { lay.x0 as f64 - 6.0 } else { lay.x1 as f64 + 6.0 }) * sc, (y + 3.5) * sc, if left { HA::Right } else { HA::Left }, MUTED);
            }
        }
    }
    let mut ky = lay.key_top as f64;
    for (head, lines) in &lay.key {
        c.text_on_baseline(&f.bold, 12.0 * sc, head, 18.0 * sc, ky * sc, HA::Left, INK);
        for line in lines { c.text_on_baseline(&f.sans, 12.0 * sc, line, 48.0 * sc, ky * sc, HA::Left, INK); ky += super::canvas::KEY_LINE as f64; }
    }
    c.text_on_baseline(&f.sans, 11.0 * sc, &lay.caption, 18.0 * sc, (lay.h as f64 - 12.0) * sc, HA::Left, MUTED);
    let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0].round().clamp(0.0, 255.0) as u8, p[1].round().clamp(0.0, 255.0) as u8, p[2].round().clamp(0.0, 255.0) as u8, 255]).collect();
    super::png::encode_rgba(w as u32, h as u32, &rgba)
}
