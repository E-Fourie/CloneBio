//! `.wb-table`: header and rows with per-cell colour, a tick box, a colour swatch or a red star. Same metrics as `widgets::table_row`
//! (th: padding 6px 10px, td: 5px 10px, 13px text at line-height 1.5, 1px lines), with the cell kinds the workbench tables need.
use crate::{theme::{self, pal}, widgets};
use eframe::egui::{pos2, vec2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder};

#[derive(Clone, Copy)]
pub struct Col { pub label: &'static str, /** 0 takes the rest */ pub width: f32 }
impl Col { pub const fn new(label: &'static str, width: f32) -> Col { Col { label, width } } }

pub enum Kind<'a> { Text(String), Check(&'a mut bool, bool), Empty }
pub struct Cell<'a> { pub kind: Kind<'a>, pub color: Option<Color32>, pub mono: bool, pub swatch: Option<Color32>, pub star: bool, pub bold: bool, pub small: bool }
impl<'a> Cell<'a> {
    fn of(kind: Kind<'a>) -> Self { Cell { kind, color: None, mono: false, swatch: None, star: false, bold: false, small: false } }
    pub fn text(s: &str) -> Cell<'static> { Cell::of(Kind::Text(s.to_string())) }
    pub fn empty() -> Cell<'static> { Cell::of(Kind::Empty) }
    pub fn check(v: &'a mut bool, enabled: bool) -> Cell<'a> { Cell::of(Kind::Check(v, enabled)) }
    pub fn color(mut self, c: Option<Color32>) -> Self { self.color = c; self }
    pub fn mono(mut self) -> Self { self.mono = true; self }
    pub fn swatch(mut self, c: Color32) -> Self { self.swatch = Some(c); self }
    pub fn star(mut self) -> Self { self.star = true; self }
    pub fn bold(mut self) -> Self { self.bold = true; self }
    /// 12px text (`.wb-others`).
    pub fn small(mut self) -> Self { self.small = true; self }
}

fn flex_cols(cols: &[Col]) -> bool { cols.iter().any(|c| c.width == 0.0) }

pub fn xs(x0: f32, total: f32, cols: &[Col]) -> Vec<f32> {
    let fixed: f32 = cols.iter().map(|c| c.width).sum();
    let flex = cols.iter().filter(|c| c.width == 0.0).count().max(1) as f32;
    // An auto-layout `<table width=100%>` shrinks its columns to fit; fixed widths that add up to more than the pane (a narrow window)
    // are scaled down together instead of running past the right edge.
    let room = total - flex * if flex_cols(cols) { 60.0 } else { 0.0 };
    let k = if fixed > room && fixed > 0.0 { (room / fixed).clamp(0.45, 1.0) } else { 1.0 };
    let mut v = vec![x0];
    for c in cols { let w = if c.width == 0.0 { ((total - fixed * k) / flex).max(60.0) } else { c.width * k }; v.push(v.last().unwrap() + w); }
    v
}

pub fn header(ui: &mut Ui, cols: &[Col]) {
    let p = pal(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0 * 1.5 + 12.0 + 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.panel);
    ui.painter().line_segment([pos2(rect.min.x, rect.max.y - 0.5), pos2(rect.max.x, rect.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
    let x = xs(rect.min.x, rect.width(), cols);
    for (i, c) in cols.iter().enumerate() {
        let g = widgets::ellipsis(ui.painter(), c.label, theme::semibold(13.0), p.muted, x[i + 1] - x[i] - 20.0);
        ui.painter().galley(pos2(x[i] + 10.0, rect.center().y - 0.5 - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    }
}

pub struct RowOut { pub resp: Response, pub changed: bool, /** a tick box was what was clicked */ pub on_check: bool }

pub fn row<'a>(ui: &mut Ui, cols: &[Col], selected: bool, cells: impl IntoIterator<Item = Cell<'a>>) -> RowOut {
    let p = pal(ui.ctx());
    let cells: Vec<Cell<'a>> = cells.into_iter().collect();
    // a row with a tick box is 1.5px taller in the real table (measured on the Cuts tab: 32.5 against 31)
    let tall = cells.iter().any(|c| matches!(c.kind, Kind::Check(..)));
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0 * 1.5 + 10.0 + 1.0 + if tall { 1.5 } else { 0.0 }), Sense::click());
    let bg = if selected { Some(p.row_on) } else if resp.hovered() { Some(p.row) } else { None };
    if let Some(bg) = bg { ui.painter().rect_filled(rect, 0.0, bg); }
    ui.painter().line_segment([pos2(rect.min.x, rect.max.y - 0.5), pos2(rect.max.x, rect.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
    if selected { ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(4.0, rect.height() - 1.0)), 0.0, p.accent); }   // tr.wb-row-on td:first-child
    let x = xs(rect.min.x, rect.width(), cols);
    let (mut changed, mut on_check) = (false, false);
    for (i, c) in cells.into_iter().enumerate() {
        if i + 1 >= x.len() { break; }
        let cell = Rect::from_min_max(pos2(x[i], rect.min.y), pos2(x[i + 1], rect.max.y - 1.0));
        let mut tx = cell.min.x + 10.0;
        match c.kind {
            Kind::Empty => {}
            Kind::Check(v, enabled) => {
                let r = Rect::from_min_size(pos2(tx, cell.center().y - 9.0 - 0.5), vec2(30.0, 18.0));
                let mut b = *v;
                // a child, not a scope, so the row's own cursor is not moved
                let mut child = ui.new_child(UiBuilder::new().max_rect(r));
                let out = child.add_enabled_ui(enabled, |ui| { if !enabled { ui.set_opacity(0.5); } widgets::checkbox(ui, &mut b, "") }).inner;
                if out.clicked() && enabled { *v = b; changed = true; on_check = true; }
            }
            Kind::Text(s) => {
                let col = c.color.unwrap_or(p.ink);
                if let Some(sw) = c.swatch {   // .wb-swatch: 10px, radius 2, 8px gap, 1px map-stroke border
                    let r = Rect::from_min_size(pos2(tx, cell.center().y - 5.0 - 0.5), vec2(10.0, 10.0));
                    ui.painter().rect(r, CornerRadius::same(2), sw, Stroke::new(1.0_f32, p.map_stroke), StrokeKind::Inside);
                    tx += 18.0;
                }
                let font = if c.mono { theme::mono(12.0) } else if c.bold { theme::semibold(13.0) } else if c.small { theme::font(12.0) } else { theme::font(13.0) };
                let star_w = if c.star { 10.0 } else { 0.0 };
                let g = widgets::ellipsis(ui.painter(), &s, font, col, x[i + 1] - tx - 10.0 - star_w);
                let w = g.size().x;
                ui.painter().galley(pos2(tx, cell.center().y - 0.5 - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                if c.star {
                    let sg = widgets::text_galley(ui.painter(), "*", theme::bold(13.0), p.error);
                    ui.painter().galley(pos2(tx + w + 2.0, cell.center().y - 0.5 - sg.size().y / 2.0), sg, Color32::PLACEHOLDER);
                }
            }
        }
    }
    RowOut { resp, changed, on_check }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Fixed columns that add up to more than the pane are scaled to fit, so no column runs past the right edge (the Digest and CRISPR
    /// tables did at 900 px).
    #[test]
    fn columns_never_run_past_the_pane() {
        let cols = [Col::new("#", 44.0), Col::new("Size (bp)", 120.0), Col::new("Position", 205.0), Col::new("Left end", 250.0), Col::new("Right end", 250.0), Col::new("Methylation", 0.0)];
        for total in [300.0f32, 372.0, 500.0, 632.0, 900.0, 1012.0, 1400.0] {
            let x = xs(0.0, total, &cols);
            let right = *x.last().unwrap();
            // the flexible column keeps at least 60 px; below that the table scrolls instead
            assert!(right <= total.max(60.0 + 0.45 * (44.0 + 120.0 + 205.0 + 250.0 + 250.0)) + 0.5, "{total}: {right}");
            if total >= 900.0 { assert!(right <= total + 0.5, "{total}: {right}"); }
            for w in x.windows(2) { assert!(w[1] > w[0]); }
        }
    }
}
