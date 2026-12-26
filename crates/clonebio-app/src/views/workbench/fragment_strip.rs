//! `fragment-strip.js`: a picture of a sequence being cut: a bar for the whole sequence, the pieces the enzymes leave, the piece that is kept
//! in colour, dashed lines at the cuts, and the enzyme names above them. The geometry is in [`plan`] (no drawing, tested); [`show`] paints it.
use crate::{theme::{self, pal}, widgets};
use eframe::egui::{pos2, vec2, Color32, CornerRadius, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

/// A piece runs from `from` to `to` on the top strand; `to` < `from` means it runs over the end of a circular sequence.
/// `left` and `right` are the enzymes that made its two ends.
#[derive(Clone, Debug, Default)]
pub struct Piece { pub from: i64, pub to: i64, pub used: bool, pub left: Vec<String>, pub right: Vec<String> }
impl Piece { pub fn length(&self, n: i64) -> i64 { if self.to > self.from { self.to - self.from } else { n - self.from + self.to } } }

pub struct Spec { pub name: String, pub length: i64, pub circular: bool, pub pieces: Vec<Piece>, pub color: Color32 }

pub const W: f32 = 640.0;
const X0: f32 = 20.0;
const SPAN: f32 = W - 40.0;
const BAR_Y: f32 = 52.0;
const BAR_H: f32 = 22.0;

/// A piece (or half of one that crosses the end) as a rectangle on the bar.
#[derive(Debug, PartialEq)]
pub struct Rect1 { pub x: f32, pub w: f32, pub piece: usize }
/// A named cut: its x, the tier it is stacked on (0 is lowest) and its label.
#[derive(Debug, PartialEq)]
pub struct Cut1 { pub x: f32, pub tier: usize, pub y: f32, pub name: String }
pub struct Plan { pub rects: Vec<Rect1>, pub cuts: Vec<Cut1>, /** extra height above the viewBox top */ pub top: f32, pub height: f32 }

pub fn plan(spec: &Spec) -> Plan {
    let n = spec.length.max(1) as f32;
    let x_of = |p: f32| X0 + p / n * SPAN;
    let mut rects = vec![];
    for (i, p) in spec.pieces.iter().enumerate() {
        let (a, b) = (p.from as f32, p.to as f32);
        let mut push = |a: f32, b: f32| rects.push(Rect1 { x: x_of(a), w: (x_of(b) - x_of(a)).max(1.5), piece: i });
        if p.from < p.to { push(a, b) } else { push(a, n); push(0.0, b); }
    }
    let mut cuts: Vec<(i64, String)> = vec![];
    let mut set = |pos: i64, name: String| { if let Some(c) = cuts.iter_mut().find(|c| c.0 == pos) { c.1 = name } else { cuts.push((pos, name)) } };
    for p in &spec.pieces {
        if !p.left.is_empty() { set(p.from, p.left.join(" / ")); }
        if !p.right.is_empty() { set(p.to % spec.length.max(1), p.right.join(" / ")); }
    }
    cuts.sort_by_key(|c| c.0);
    let mut tiers: Vec<f32> = vec![];
    let mut out = vec![];
    for (pos, name) in cuts {
        let x = x_of(pos as f32);
        let w = name.chars().count() as f32 * 7.0 + 10.0;
        let mut t = 0;
        while t < tiers.len() && x - w / 2.0 < tiers[t] + 4.0 { t += 1; }
        if t == tiers.len() { tiers.push(0.0); }
        tiers[t] = x + w / 2.0;
        out.push(Cut1 { x, tier: t, y: BAR_Y - 10.0 - t as f32 * 16.0, name });
    }
    let top = tiers.len().saturating_sub(1) as f32 * 16.0;
    Plan { rects, cuts: out, top, height: BAR_Y + BAR_H + 30.0 }
}

/// Paint the strip at the width available (at most 760 px, as `.fs { max-width: 760px }`). Returns the size used.
pub fn show(ui: &mut Ui, spec: &Spec) -> eframe::egui::Response {
    let p = pal(ui.ctx());
    let plan = plan(spec);
    let width = ui.available_width().min(760.0);
    let k = width / W;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, (plan.height + plan.top) * k), Sense::hover());
    let o = rect.min;
    let at = |x: f32, y: f32| pos2(o.x + x * k, o.y + (y + plan.top) * k);
    let n = spec.length;
    let dash = |a: eframe::egui::Pos2, b: eframe::egui::Pos2| { for s in Shape::dashed_line(&[a, b], Stroke::new(1.0_f32, p.map_text), 3.0 * k, 2.0 * k) { ui.painter().add(s); } };
    ui.painter().rect_filled(Rect::from_min_size(at(X0, BAR_Y + BAR_H / 2.0 - 1.0), vec2(SPAN * k, 2.0 * k)), 0.0, p.map_text);
    for r in &plan.rects {
        let pc = &spec.pieces[r.piece];
        let rr = Rect::from_min_size(at(r.x, BAR_Y), vec2(r.w * k, BAR_H * k));
        if pc.used {
            ui.painter().rect(rr, CornerRadius::same((4.0 * k) as u8), spec.color, Stroke::new(1.0_f32, p.map_stroke), StrokeKind::Inside);
            if r.w > 64.0 {
                let g = widgets::text_galley(ui.painter(), &format!("{} bp", crate::fmt_int(pc.length(n).max(0) as usize)), theme::semibold(11.0 * k), Color32::from_rgb(0x26, 0x30, 0x3c));
                ui.painter().galley(rr.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
            }
        } else {
            ui.painter().rect_filled(rr, CornerRadius::same((4.0 * k) as u8), p.map_track);
            let (a, b, c, d) = (rr.left_top(), rr.right_top(), rr.right_bottom(), rr.left_bottom());
            dash(a, b); dash(b, c); dash(c, d); dash(d, a);
        }
        if resp.hover_pos().is_some_and(|h| rr.contains(h)) { resp.clone().on_hover_text(format!("{} bp{}", crate::fmt_int(pc.length(n).max(0) as usize), if pc.used { " (kept)" } else { " (not used)" })); }
    }
    for c in &plan.cuts {
        dash(at(c.x, c.y + 3.0), at(c.x, BAR_Y + BAR_H + 6.0));
        let g = widgets::text_galley(ui.painter(), &c.name, theme::semibold(11.5 * k), p.map_text);
        let pt = at(c.x, c.y);
        ui.painter().galley(pos2(pt.x - g.size().x / 2.0, pt.y - g.size().y * 0.78), g, Color32::PLACEHOLDER);
    }
    let base = plan.height - 6.0;
    let left = widgets::text_galley(ui.painter(), "1", theme::font(11.0 * k), p.muted);
    let lp = at(X0, base);
    ui.painter().galley(pos2(lp.x, lp.y - left.size().y * 0.78), left, Color32::PLACEHOLDER);
    let right = widgets::text_galley(ui.painter(), &format!("{} bp{}", crate::fmt_int(n.max(0) as usize), if spec.circular { ", circular (cut open)" } else { "" }), theme::font(11.0 * k), p.muted);
    let rp = at(X0 + SPAN, base);
    ui.painter().galley(pos2(rp.x - right.size().x, rp.y - right.size().y * 0.78), right, Color32::PLACEHOLDER);
    resp
}
