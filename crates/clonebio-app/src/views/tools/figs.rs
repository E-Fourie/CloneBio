//! The pictures of the Cloning wizards: the map in the site pickers (`.cl-picker`), the map of each product with its pieces and joints (`.cl-diagram`)
//! and the strips of the sequences being cut (`.cl-strips`). All three are painted from the core scenes (`figures::map_scene`) the sequence map uses.
use crate::{theme::pal, views::seqview::scene_paint::{self, fit, paint_scene}};
use clonebio_core::{figures::{self, MapOpts, SiteMark}, formats::Doc, scene::Scene};
use eframe::egui::{vec2, Color32, CornerRadius, Sense, Stroke, StrokeKind, Ui};
use std::sync::Arc;

pub const PASTEL: [&str; 6] = ["#cfe3f5", "#f5d9c4", "#d6efd4", "#ead6f2", "#fbeec0", "#f7d4dc"];
pub fn hex(c: &str) -> Color32 {
    let v = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0xcccccc);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// A named site to draw on a map: `(enzyme, cut position, how many sites it has)`.
pub type Site = (String, i64, usize);

/// `.cl-picker` / `.cl-diagram`: a 340px box (1px line, radius 10, panel fill) holding the map of `doc` with the given sites labelled.
pub fn map_box(ui: &mut Ui, id: impl std::hash::Hash, doc: &Doc, sites: &[Site]) { map_box_d(ui, id, doc, sites, false) }
/// `shrink`: the `.cl-diagram` of a product is as wide as its picture (a flex box around an svg), not the whole column.
pub fn map_box_d(ui: &mut Ui, id: impl std::hash::Hash, doc: &Doc, sites: &[Site], shrink: bool) {
    let p = pal(ui.ctx());
    let full = ui.available_width();
    let key = ui.id().with(id);
    let stamp = { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); doc.name.hash(&mut h); doc.seq.hash(&mut h); doc.features.len().hash(&mut h); sites.hash(&mut h); (full as i32 / 8).hash(&mut h); h.finish() };
    type Cached = Arc<(u64, Scene, (f64, f64, f64, f64))>;
    let cached: Option<Cached> = ui.ctx().data(|d| d.get_temp(key));
    let c = match cached { Some(c) if c.0 == stamp => c, _ => {
        let Ok(fd) = serde_json::from_value::<figures::Doc>(serde_json::to_value(doc).unwrap_or_default()) else { return };
        let marks: Vec<SiteMark> = sites.iter().map(|s| SiteMark { name: s.0.clone(), pos: Some(s.1 as f64), count: Some(s.2 as f64) }).collect();
        let mut scene = figures::map_scene(&fd, &MapOpts { sites: marks, palette: "standard".into(), primers: true, width: (full - 2.0) as f64 });
        // the app's map writes a site's position plainly, "(2658)"; the exported scene groups the digits
        for (name, pos, _) in sites {
            let (from, to) = (format!("{name} ({})", clonebio_core::scene::locale_en(*pos as f64)), format!("{name} ({pos})"));
            for it in scene.items.iter_mut() { if let clonebio_core::scene::Item::Text(t) = it { if t.s == from { t.s = to.clone(); } } }
        }
        let bb = scene_paint::bounds(&scene, doc.circular);
        let c: Cached = Arc::new((stamp, scene, bb));
        ui.ctx().data_mut(|d| d.insert_temp(key, c.clone()));
        c
    } };
    // the picture is fitted into 338px of height; a product's box is only as wide as that picture
    let aspect = ((c.2 .2 - c.2 .0) / (c.2 .3 - c.2 .1).max(1.0)) as f32;
    let w = if shrink { (aspect * 338.0 + 34.0 + 2.0).min(full) } else { full };
    let (rect, _) = ui.allocate_exact_size(vec2(w, 340.0), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(10), p.panel, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
    let inner = rect.shrink(1.0);
    let xf = fit(inner, c.2, 16.0, 1.0);
    paint_scene(&ui.painter_at(inner), xf, &c.1, p, doc.circular);
}
