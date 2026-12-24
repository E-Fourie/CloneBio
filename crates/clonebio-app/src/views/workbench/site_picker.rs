//! `site-picker.js`: click-to-choose enzyme sites. Shows the enzymes that cut a sequence once or twice (6+ bp sites, one name per group of identical
//! enzymes, none that need methylated DNA); a click on a site picks that enzyme (click again to drop it). At most `max` enzymes are held; a
//! further click drops the oldest. The JS draws these on a small map; the map is a view of another group, so [`SitePicker::sites`] gives the
//! labelled positions for it (`map.setSites`, `map.setMarked` with [`SitePicker::marked`]) and [`show`](SitePicker::show) is a plain
//! list of the same sites until that map exists.
use super::model::proto_names;
use crate::{theme::{self, pal}, widgets};
use clonebio_core::{enzymes, formats::Doc};
use eframe::egui::{pos2, vec2, Color32, CornerRadius, Sense, Ui};

#[derive(Clone, Debug, PartialEq)]
pub struct PickSite { pub enzyme: String, pub pos: i64, pub count: usize }

pub struct SitePicker { pub sites: Vec<PickSite>, pub chosen: Vec<String>, pub max: usize }

impl SitePicker {
    pub fn new(doc: &Doc, selected: &[String], max: Option<usize>) -> SitePicker {
        let max = max.unwrap_or(2);
        let mut sites = vec![];
        for e in enzymes::catalog().iter().filter(|e| proto_names().contains(&e.name) && !enzymes::is_mod_dependent(&e.name) && e.site.len() >= 6) {
            let found = enzymes::find_sites(&doc.seq, doc.circular, e);
            if !found.is_empty() && found.len() <= 2 { for s in &found { sites.push(PickSite { enzyme: e.name.clone(), pos: s.cut_top, count: found.len() }); } }
        }
        sites.sort_by_key(|s| s.pos);
        let skip = selected.len().saturating_sub(max);
        SitePicker { sites, chosen: selected.iter().skip(skip).cloned().collect(), max }
    }
    /// A click on a site: pick the enzyme, or drop it when it is already picked. Returns the new list.
    pub fn toggle(&mut self, name: &str) -> Vec<String> {
        if self.chosen.iter().any(|n| n == name) { self.chosen.retain(|n| n != name); }
        else { self.chosen.push(name.to_string()); let k = self.chosen.len().saturating_sub(self.max); self.chosen.drain(..k); }
        self.chosen.clone()
    }
    /// The labels the map shows: only the enzymes picked, so the map stays clear.
    pub fn labelled(&self) -> Vec<&PickSite> { self.sites.iter().filter(|s| self.chosen.contains(&s.enzyme)).collect() }
    /// Positions drawn bold on the map.
    pub fn marked(&self) -> Vec<i64> { self.labelled().iter().map(|s| s.pos).collect() }

    /// A list of every site as a button; returns the new picks when one was clicked.
    pub fn show(&mut self, ui: &mut Ui) -> Option<Vec<String>> {
        let p = pal(ui.ctx());
        let mut changed = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let list: Vec<PickSite> = self.sites.clone();
            for s in &list {
                let on = self.chosen.contains(&s.enzyme);
                let text = format!("{} ({})", s.enzyme, crate::fmt_int(s.pos as usize));
                let g = widgets::text_galley(ui.painter(), &text, if on { theme::semibold(12.5) } else { theme::font(12.5) }, p.ink);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 12.5 * 1.5 + 4.0), Sense::click());
                let bg = if on { p.accent_a(30.0) } else if resp.hovered() { p.ink_a(7.0) } else { Color32::TRANSPARENT };
                ui.painter().rect_filled(r, CornerRadius::same(255), bg);
                ui.painter().galley(pos2(r.min.x + 10.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                if resp.clicked() { changed = Some(self.toggle(&s.enzyme)); }
            }
        });
        changed
    }
}
