//! The ligase fidelity heatmap of an overhang set (`clonebio_core::ggpresets::heatmap`): rows are the overhangs and their reverse
//! complements, a cell is the share of the row overhang's ligation signal that goes to the column overhang (measured counts,
//! Pryor et al. 2020). The cognate pairs are outlined in the accent colour; every other cell is cross-talk, shaded from clear to red,
//! with a red outline where one cell alone is 10% or more of a row (enough to push that junction under 90%).

use crate::theme::{self, mix, pal};
use crate::widgets;
use clonebio_core::ggpresets::Heatmap;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui};

pub fn show(ui: &mut Ui, h: &Heatmap) {
    let p = pal(ui.ctx());
    let n = h.labels.len();
    if n == 0 { return; }
    let label_w = 44.0;
    let cell = ((ui.available_width() - label_w - 8.0) / n as f32).clamp(18.0, 40.0);
    let size = vec2(label_w + cell * n as f32 + 8.0, 22.0 + cell * n as f32 + 4.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    let origin = pos2(rect.min.x + label_w, rect.min.y + 22.0);
    let red = Color32::from_rgb(0xd0, 0x4a, 0x3c);
    for (j, l) in h.labels.iter().enumerate() {
        let g = widgets::text_galley(painter, l, theme::mono(if cell < 26.0 { 8.5 } else { 10.0 }), p.muted);
        // column labels sit above, rotated would cost an egui shape: shown small and centred on the cell
        painter.galley(pos2(origin.x + cell * j as f32 + cell / 2.0 - g.size().x / 2.0, rect.min.y + 4.0), g, Color32::PLACEHOLDER);
    }
    for (i, l) in h.labels.iter().enumerate() {
        let g = widgets::text_galley(painter, l, theme::mono(10.0), p.muted);
        painter.galley(pos2(origin.x - 6.0 - g.size().x, origin.y + cell * i as f32 + cell / 2.0 - g.size().y / 2.0), g, Color32::PLACEHOLDER);
        for j in 0..n {
            let r = Rect::from_min_size(pos2(origin.x + cell * j as f32, origin.y + cell * i as f32), vec2(cell, cell)).shrink(1.0);
            let s = h.share[i][j] as f32;
            let cog = h.cognate.contains(&(i, j));
            // square-root shading so small cross-talk is still visible
            let a = s.sqrt().clamp(0.0, 1.0);
            let fill = if cog { mix(p.accent_strong, 25.0 + 70.0 * a, p.panel) } else { mix(red, 90.0 * a, p.panel) };
            painter.rect_filled(r, CornerRadius::same(3), fill);
            if cog { painter.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.5_f32, p.accent_strong), StrokeKind::Inside); }
            if h.high.contains(&(i, j)) { painter.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.5_f32, red), StrokeKind::Inside); }
            if cell >= 30.0 && s >= 0.005 { painter.text(r.center(), Align2::CENTER_CENTER, format!("{:.0}", s * 100.0), theme::font(9.5), if a > 0.55 { Color32::WHITE } else { p.ink }); }
        }
    }
    // tooltip with the numbers of the cell under the pointer
    if let Some(pt) = ui.input(|i| i.pointer.hover_pos()) {
        if rect.contains(pt) && pt.x >= origin.x && pt.y >= origin.y {
            let (j, i) = (((pt.x - origin.x) / cell) as usize, ((pt.y - origin.y) / cell) as usize);
            if i < n && j < n {
                let kind = if h.cognate.contains(&(i, j)) { "its own partner" } else { "cross-talk" };
                #[allow(deprecated)] // egui::Tooltip is the replacement; migrating it would change tooltip placement
                egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new("hm-tip"), |ui: &mut Ui| { ui.label(format!("{} with {}: {:.1}% of {}'s signal ({kind})", h.labels[i], h.labels[j], h.share[i][j] * 100.0, h.labels[i])); });
            }
        }
    }
}
