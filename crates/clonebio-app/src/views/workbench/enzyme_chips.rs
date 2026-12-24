//! `enzyme-chips.js`: a chip-based enzyme picker. Type to filter the enzyme names, click (or press Enter) to add a chip, click its x to remove it.
//! The chosen names are `names`; `show` returns true when they changed. CSS: `.chips`, `.chip`, `.chip-x`, `.chip-menu`, `.chip-opt`, `.chip-none`.
use crate::{icons::{self, Icon}, theme::{self, pal}, widgets::{self, TextInput}};
use clonebio_core::enzymes;
use eframe::egui::{self, pos2, vec2, Area, Color32, CornerRadius, Frame, Id, Key, Margin, Modifiers, Order, Rect, Sense, Stroke, StrokeKind, Ui};
use std::collections::HashMap;

/// Names the catalogue knows, from text split on white space, commas, semicolons and plus signs; case is ignored, no repeats.
pub fn names_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '+')).filter(|t| !t.is_empty()) {
        if let Some(e) = enzymes::catalog().iter().find(|e| e.name.eq_ignore_ascii_case(t)) { if !out.contains(&e.name) { out.push(e.name.clone()); } }
    }
    out
}

/// The menu under the box: up to 8 names that contain what was typed, those that start with it first.
pub fn suggestions(typed: &str, have: &[String]) -> Vec<String> {
    let q = typed.trim().to_lowercase();
    if q.is_empty() { return vec![]; }
    let mut hits: Vec<String> = enzymes::catalog().iter().map(|e| e.name.clone()).filter(|n| !have.contains(n) && n.to_lowercase().contains(&q)).collect();
    hits.sort_by(|a, b| (!a.to_lowercase().starts_with(&q)).cmp(&!b.to_lowercase().starts_with(&q)).then_with(|| enzymes::locale_compare(a, b)));
    hits.truncate(8);
    hits
}

#[derive(Default)]
pub struct EnzymeChips {
    pub names: Vec<String>,
    /// The typing box.
    pub input: String,
    /// Small text after a name, and whether it is a warning ("1 site", "no sites").
    pub labels: HashMap<String, (String, bool)>,
}

impl EnzymeChips {
    pub fn with(names: &[String]) -> Self { EnzymeChips { names: names_in(&names.join(" ")), ..Default::default() } }
    /// Add the names in `text`; the typing box is emptied.
    pub fn add(&mut self, text: &str) -> bool {
        let before = self.names.len();
        for n in names_in(text) { if !self.names.contains(&n) { self.names.push(n); } }
        self.input.clear();
        self.names.len() != before
    }
    pub fn remove(&mut self, name: &str) -> bool { let b = self.names.len(); self.names.retain(|n| n != name); self.names.len() != b }
    /// Enter or comma: an exact name is taken as typed, otherwise the first suggestion.
    pub fn enter(&mut self) -> bool {
        let typed = self.input.trim().to_string();
        let exact = names_in(&typed).first().cloned();
        let pick = if typed.is_empty() { None } else { exact.filter(|e| e.eq_ignore_ascii_case(&typed)).or_else(|| suggestions(&typed, &self.names).first().cloned()).or(Some(typed)) };
        match pick { Some(p) => self.add(&p), None => false }
    }
    /// Backspace in an empty box removes the last chip.
    pub fn backspace(&mut self) -> bool { if self.input.is_empty() && !self.names.is_empty() { self.names.pop(); true } else { false } }

    pub fn show(&mut self, ui: &mut Ui, id: impl std::hash::Hash, width: f32) -> bool {
        let p = pal(ui.ctx());
        let id = Id::new(id);
        let input_id = id.with("input");
        let mut changed = false;
        let focused = ui.memory(|m| m.has_focus(input_id));
        // keys the box owns, taken before the text edit sees them
        if focused {
            let (enter, comma, esc, back, pasted) = ui.input_mut(|i| {
                let pasted: Option<String> = i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None });
                if pasted.is_some() { i.events.retain(|e| !matches!(e, egui::Event::Paste(_))); }
                (i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Comma), i.consume_key(Modifiers::NONE, Key::Escape), i.key_pressed(Key::Backspace), pasted)
            });
            if enter || comma { changed |= self.enter(); }
            if esc { self.input.clear(); }
            if back { changed |= self.backspace(); }
            if let Some(t) = pasted { changed |= self.add(&t); }
        }
        let mut remove: Option<String> = None;
        let frame = Frame::NONE.fill(p.panel).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(8, 4));
        let focused_now = focused;
        let out = frame.show(ui, |ui| {
            ui.set_width(width - 18.0);
            ui.set_min_height(36.0 - 8.0);
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.horizontal_wrapped(|ui| {
                for n in &self.names {
                    let label = self.labels.get(n);
                    if chip_labeled(ui, n, label.map(|l| l.0.as_str()), label.is_some_and(|l| l.1)) { remove = Some(n.clone()); }
                }
                let w = ui.available_width().clamp(90.0, 400.0);
                let r = TextInput::new(&mut self.input).hint("Type an enzyme name").width(w).borderless().id(input_id).show(ui);
                let _ = r;
            });
        });
        let rect = out.response.rect;
        ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, if focused_now { p.accent } else { p.line }), StrokeKind::Inside);
        if let Some(n) = remove { changed |= self.remove(&n); }
        // the menu
        let hits = suggestions(&self.input, &self.names);
        if ui.memory(|m| m.has_focus(input_id)) && !self.input.trim().is_empty() {
            let mut picked: Option<String> = None;
            Area::new(id.with("menu")).order(Order::Foreground).fixed_pos(pos2(rect.min.x, rect.max.y + 4.0)).show(ui.ctx(), |ui| {
                Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(4)).shadow(theme::shadow_menu()).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if hits.is_empty() {
                        let g = widgets::text_galley(ui.painter(), "No such enzyme", theme::font(12.5), p.muted);
                        let (r, _) = ui.allocate_exact_size(vec2(180.0, 12.5 * 1.5 + 12.0), Sense::hover());
                        ui.painter().galley(pos2(r.min.x + 8.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                    }
                    for (i, h) in hits.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(180.0), 14.0 * 1.5 + 12.0), Sense::click());
                        if i == 0 || resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(6), p.accent_a(30.0)); }
                        let g = widgets::text_galley(ui.painter(), h, theme::font(14.0), p.ink);
                        ui.painter().galley(pos2(r.min.x + 8.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                        if resp.clicked() { picked = Some(h.clone()); }
                    }
                });
            });
            if let Some(h) = picked { changed |= self.add(&h); ui.memory_mut(|m| m.request_focus(input_id)); }
        }
        changed
    }
}

/// `.chip` with its `<small>` text: padding 2px 4px 2px 9px, accent 30%, the small text 11px at 75%.
fn chip_labeled(ui: &mut Ui, name: &str, small: Option<&str>, warn: bool) -> bool {
    let p = pal(ui.ctx());
    let (bg, fg) = if warn { (Color32::from_rgba_unmultiplied(224, 90, 90, 41), p.error) } else { (p.accent_a(30.0), p.ink) };
    let g = widgets::text_galley(ui.painter(), name, theme::font(12.5), fg);
    let sg = small.map(|s| widgets::text_galley(ui.painter(), s, theme::font(11.0), fg.gamma_multiply(0.75)));
    let h = 12.5 * 1.5 + 4.0;
    let w = 9.0 + g.size().x + sg.as_ref().map_or(0.0, |s| 4.0 + 2.0 + s.size().x) + 4.0 + 18.0 + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
    let mut x = rect.min.x + 9.0;
    ui.painter().galley(pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), Color32::PLACEHOLDER);
    x += g.size().x;
    if let Some(s) = sg { x += 6.0; ui.painter().galley(pos2(x, rect.center().y - s.size().y / 2.0 + 0.5), s, Color32::PLACEHOLDER); }
    let xr = Rect::from_center_size(pos2(rect.max.x - 4.0 - 9.0, rect.center().y), vec2(18.0, 18.0));
    let resp = ui.interact(xr, ui.id().with(("chipx", name)), Sense::click());
    if resp.hovered() { ui.painter().circle_filled(xr.center(), 9.0, p.ink_a(15.0)); }
    icons::paint(ui.painter(), Rect::from_center_size(xr.center(), vec2(8.0, 8.0)), Icon::Close, fg);
    resp.clicked()
}
