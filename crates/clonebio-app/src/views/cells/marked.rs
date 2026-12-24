//! The saved picture with the cells marked (`paintMarks(x, 1, true)` of cellcount-tab.js drawn onto the picture at its own size),
//! made with a small software raster so it needs no window.
use super::model::{Counter, Show};
use crate::views::gelimage::export::{fonts, Canvas};
use clonebio_core::cellcount::Image;

fn hex(r: u8, g: u8, b: u8) -> [f32; 3] { [r as f32, g as f32, b as f32] }

/// A ring of width `w` at `(cx, cy)`, radius `r`, optionally dashed (`on`, `off` in px along the arc).
fn ring(c: &mut Canvas, cx: f64, cy: f64, r: f64, w: f64, col: [f32; 3], alpha: f32, dash: Option<(f64, f64)>) {
    let reach = r + w / 2.0 + 1.0;
    for y in (cy - reach).floor().max(0.0) as i64..=((cy + reach).ceil() as i64).min(c.h as i64 - 1) {
        for x in (cx - reach).floor().max(0.0) as i64..=((cx + reach).ceil() as i64).min(c.w as i64 - 1) {
            let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
            let d = ((dx * dx + dy * dy).sqrt() - r).abs();
            let cov = (w / 2.0 + 0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 { continue; }
            if let Some((on, off)) = dash { let a = dy.atan2(dx).rem_euclid(std::f64::consts::TAU) * r; if a % (on + off) > on { continue; } }
            c.blend(x, y, col, alpha * cov as f32);
        }
    }
}
fn seg_rect(c: &mut Canvas, x0: f64, y0: f64, x1: f64, y1: f64, w: f64, col: [f32; 3], dash: (f64, f64)) {
    let edges = [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))];
    let mut run = 0.0;
    for ((ax, ay), (bx, by)) in edges {
        let len = (bx - ax).hypot(by - ay); let n = len.ceil() as i64;
        for k in 0..n {
            let t = k as f64 / len; let (px, py) = (ax + (bx - ax) * t, ay + (by - ay) * t);
            if (run + k as f64) % (dash.0 + dash.1) > dash.0 { continue; }
            let h = w / 2.0;
            for yy in (py - h).floor() as i64..=(py + h).ceil() as i64 { for xx in (px - h).floor() as i64..=(px + h).ceil() as i64 { c.blend(xx, yy, col, 1.0); } }
        }
        run += len;
    }
}

impl Counter {
    /// The picture (with the levels applied) and the marks the screen shows now, as RGBA at the picture's own size.
    pub fn marked_image(&self, base: &Image) -> Image {
        let (w, h) = (base.width, base.height);
        let mut c = Canvas { w, h, px: base.data.as_chunks::<4>().0.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32, 1.0]).collect() };
        if let Some(i) = self.cur {
            let f = &self.files[i];
            if let Some(r) = f.roi {
                // dim everything outside the rectangle, then the dashed yellow outline
                for y in 0..h { for x in 0..w { let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5); if fx < r.x0 || fx > r.x1 || fy < r.y0 || fy > r.y1 { c.blend(x as i64, y as i64, [0.0; 3], 0.35); } } }
                seg_rect(&mut c, r.x0, r.y0, r.x1, r.y1, 1.5, hex(0xff, 0xd3, 0x4d), (6.0, 4.0));
            }
            if self.show != Show::None {
                let nums = self.show == Show::Numbers;
                if matches!(self.show, Show::All | Show::Numbers) {
                    for cell in self.left_out(i) { ring(&mut c, cell.x, cell.y, (cell.d / 2.0 + 1.5).max(3.0), 1.5, hex(255, 196, 77), 0.95, Some((4.0, 3.0))); }
                }
                let fo = fonts();
                for (k, cell) in self.final_cells(i).iter().enumerate() {
                    let col = match cell.kind { Some("dead") => hex(0xff, 0x5a, 0x4d), Some("live") => hex(0x37, 0xe0, 0x7a), Some("pale") => hex(0xe0, 0x56, 0xff), _ if cell.manual || cell.accepted => hex(0x4d, 0xd0, 0xff), _ => hex(0xff, 0x4d, 0x4d) };
                    ring(&mut c, cell.x, cell.y, (cell.d / 2.0 + 1.5).max(3.0), 1.8, col, 1.0, None);
                    if nums { c.text(&fo.sans, 15.0, &(k + 1).to_string(), (cell.x, cell.y), (-0.5, 0.0), 0.0, hex(0xff, 0xe0, 0x66), 1.0); }
                }
            }
        }
        let data: Vec<u8> = c.px.iter().flat_map(|p| [p[0].round().clamp(0.0, 255.0) as u8, p[1].round().clamp(0.0, 255.0) as u8, p[2].round().clamp(0.0, 255.0) as u8, 255]).collect();
        Image { width: w, height: h, data }
    }
}
