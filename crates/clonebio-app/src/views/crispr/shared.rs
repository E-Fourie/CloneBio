//! Bits the four genome-editing design panes (Cas13, Prime editing, Sanger ICE, Amplicon NGS) share.
use crate::{theme::{self, pal}, views::tools::kit, widgets::{self, dropdown_w, Btn, TextInput}};
use eframe::egui::{self, Ui};

/// The list and the detail of the picked row: side by side with a vertical hairline when the pane is wide, one above the other with a
/// horizontal one when it is not (a table of six or eight columns does not fit in 370px).
/// The least height the list gets when the pane is narrow and stacks list over detail.
pub const LIST_MIN_H: f32 = 260.0;
/// ... and the picked row's detail keeps at least this much (it scrolls).
const DETAIL_MIN_H: f32 = 100.0;
/// Height of one body row (`13 * 1.5 + 10 + 1`), as `workbench::tables::row` lays it out.
const ROW_H: f32 = 30.5;
/// Height for a list of rows that fits `avail` as a whole number of rows, so the lower edge never cuts one. It never exceeds `avail`
/// (it used to be at least five rows, which ran the list into the picked row's detail when the dock was short).
pub fn snap_rows_h(avail: f32) -> f32 { let n = (avail / ROW_H).floor(); if n >= 1.0 { n * ROW_H } else { avail.max(0.0) } }

#[cfg(test)]
mod snap_room_tests {
    use super::*;
    #[test]
    fn list_height_never_exceeds_the_room_and_is_whole_rows() {
        for k in 0..2000 { let avail = k as f32 * 0.37; let h = snap_rows_h(avail); assert!(h <= avail + 1e-3, "{h} > {avail}"); if avail >= ROW_H { assert!(((h / ROW_H) - (h / ROW_H).round()).abs() < 1e-3, "{h} is not whole rows"); assert!(avail - h < ROW_H); } }
        assert_eq!(snap_rows_h(139.0), 4.0 * ROW_H);
    }
}
/// The scrolling body of a results table (call right after `tables::header`): its height is snapped to whole rows.
pub fn rows_area<R>(ui: &mut Ui, id: impl std::hash::Hash, add: impl FnOnce(&mut Ui) -> R) -> R {
    let h = snap_rows_h(ui.available_height());
    widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).max_height(h).min_scrolled_height(h), add)
}
pub fn split(ui: &mut Ui, left_w: f32) -> (egui::Rect, egui::Rect) {
    let p = pal(ui.ctx());
    let full = ui.available_rect_before_wrap();
    let stroke = egui::Stroke::new(1.0_f32, p.line);
    if full.width() < 820.0 {
        // the list is what the person came for: at least 260px of it (and 60% of what is left), the picked row's detail gets the rest
        let top_h = (full.height() * 0.6).max(LIST_MIN_H).min(full.height() - DETAIL_MIN_H).max(190.0).min(full.height());
        let top = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), top_h));
        let bottom = egui::Rect::from_min_max(egui::pos2(full.min.x, (full.min.y + top_h + 4.0).min(full.max.y)), full.max);
        ui.painter().line_segment([egui::pos2(full.min.x, bottom.min.y - 2.0), egui::pos2(full.max.x, bottom.min.y - 2.0)], stroke);
        return (top, bottom);
    }
    let split = left_w.min(full.width() - 260.0).max(300.0).min(full.width());
    let left = egui::Rect::from_min_size(full.min, egui::vec2(split, full.height()));
    let right = egui::Rect::from_min_max(egui::pos2((full.min.x + split + 1.0).min(full.max.x), full.min.y), full.max);
    ui.painter().line_segment([egui::pos2(right.min.x - 0.5, full.min.y), egui::pos2(right.min.x - 0.5, full.max.y)], stroke);
    (left, right)
}
#[allow(dead_code)] // not called today; kept as part of the module's helper set
pub fn label(ui: &mut Ui, s: &str) { let p = pal(ui.ctx()); ui.label(egui::RichText::new(s).font(theme::font(12.0)).color(p.muted)); }
/// Width of `s` set in the app font at `size`.
pub fn text_w(ui: &Ui, s: &str, size: f32) -> f32 { ui.painter().layout_no_wrap(s.to_string(), theme::font(size), egui::Color32::WHITE).size().x }

/// A wrapping form: every control is a cell with its label *above* it (12px muted, 4px gap, as `kit::labeled` and the Electron `.field`),
/// cells run left to right and a cell that does not fit moves to the next row whole, so nothing is squeezed or truncated. Rows are
/// top-aligned; a cell with an empty label (a checkbox, a button) keeps the label's height so it lines up with the boxes beside it.
pub struct Flow<'a> { ui: &'a mut Ui, origin: egui::Pos2, avail: f32, x: f32, y: f32, row_h: f32 }
const GAP_X: f32 = 12.0;
const GAP_Y: f32 = 8.0;
const LABEL_H: f32 = 18.0;
const CTL_H: f32 = 32.0;
pub fn form(ui: &mut Ui, add: impl FnOnce(&mut Flow)) {
    let origin = ui.cursor().min;
    let avail = ui.available_width();
    let mut f = Flow { ui, origin, avail, x: 0.0, y: 0.0, row_h: 0.0 };
    add(&mut f);
    let h = f.y + f.row_h;
    f.ui.allocate_space(egui::vec2(avail, h));
}
impl<'a> Flow<'a> {
    /// Width left on this row for a cell that would start now (a whole-row cell starts a new one).
    #[allow(dead_code)] // not called today; kept as part of the module's helper set
    pub fn avail(&self) -> f32 { self.avail }
    /// Start a new row.
    pub fn end_row(&mut self) { if self.x > 0.0 { self.y += self.row_h + GAP_Y; self.x = 0.0; self.row_h = 0.0; } }
    /// One cell `w` wide (grown to fit its label): the label above, `add` below it.
    pub fn cell<R>(&mut self, label: &str, w: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
        let p = pal(self.ui.ctx());
        let w = w.max(if label.is_empty() { 0.0 } else { text_w(self.ui, label, 12.0).ceil() + 1.0 }).min(self.avail);
        if self.x > 0.0 && self.x + w > self.avail + 0.5 { self.end_row(); }
        let rect = egui::Rect::from_min_size(self.origin + egui::vec2(self.x, self.y), egui::vec2(w, 400.0));
        let mut c = self.ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        c.spacing_mut().item_spacing.y = 4.0;
        if label.is_empty() { if self.x > 0.0 { c.add_space(LABEL_H + 4.0); } } else { kit::para(&mut c, label, theme::font(12.0), p.muted, LABEL_H); }
        let r = add(&mut c);
        self.row_h = self.row_h.max(c.min_rect().height());
        self.x += w + GAP_X;
        r
    }
    pub fn text(&mut self, label: &str, text: &mut String, w: f32, hint: &str) -> bool { self.cell(label, w, |ui| TextInput::new(text).width(w).hint(hint).show(ui).changed()) }
    pub fn mono(&mut self, label: &str, text: &mut String, w: f32, hint: &str) -> bool { self.cell(label, w, |ui| TextInput::new(text).width(w).hint(hint).mono().pad(10, 7).show(ui).changed()) }
    /// A text box that takes the whole row (up to `max`).
    pub fn wide(&mut self, label: &str, text: &mut String, max: f32, hint: &str, mono: bool) -> bool {
        self.end_row();
        let w = self.avail.min(max);
        self.cell(label, w, |ui| { let t = TextInput::new(text).width(w).hint(hint); (if mono { t.mono().pad(10, 7) } else { t }).show(ui).changed() })
    }
    pub fn drop(&mut self, label: &str, id: &str, sel: &mut usize, opts: &[&str]) -> bool {
        let w = opts.iter().map(|o| text_w(self.ui, o, 14.0)).fold(0.0, f32::max).ceil() + 52.0;
        self.cell(label, w, |ui| dropdown_w(ui, id, sel, opts, Some(w)))
    }
    pub fn check(&mut self, label: &str, on: &mut bool) -> bool {
        let w = text_w(self.ui, label, 14.0).ceil() + 34.0;
        self.cell("", w, |ui| ui.allocate_ui_with_layout(egui::vec2(w, CTL_H), egui::Layout::left_to_right(egui::Align::Center), |ui| widgets::checkbox(ui, on, label).clicked()).inner)
    }
    /// A min–max pair under one label: `GC %  [40] to [70]`.
    pub fn range(&mut self, label: &str, lo: &mut String, hi: &mut String) -> bool {
        let p = pal(self.ui.ctx());
        let w = 46.0 * 2.0 + 8.0 * 2.0 + text_w(self.ui, "to", 12.0).ceil();
        self.cell(label, w, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let a = TextInput::new(lo).width(46.0).show(ui).changed();
            ui.label(egui::RichText::new("to").font(theme::font(12.0)).color(p.muted));
            let b = TextInput::new(hi).width(46.0).show(ui).changed();
            a || b
        }).inner)
    }
    pub fn button(&mut self, text: &str, primary: bool, enabled: bool) -> bool {
        let w = text_w(self.ui, text, 14.0).ceil() + 36.0;
        self.cell("", w, |ui| { let b = Btn::new(text).enabled(enabled); (if primary { b.primary() } else { b }).show(ui).clicked() })
    }
    /// A path box with a Choose… button under one label.
    pub fn path(&mut self, label: &str, path: &mut String, filter: &str, exts: &[&str]) {
        let w = if self.avail >= 2.0 * 340.0 + GAP_X { ((self.avail - GAP_X) / 2.0).min(460.0) } else { self.avail.min(560.0) };
        self.cell(label, w, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            #[cfg(any(target_os = "macos", windows))]
            let bw = w - 92.0;
            #[cfg(not(any(target_os = "macos", windows)))]
            let bw = w;
            TextInput::new(path).hint("Path to a file").width(bw).show(ui);
            #[cfg(any(target_os = "macos", windows))]
            if Btn::new("Choose…").small().show(ui).clicked() { if let Some(f) = rfd::FileDialog::new().add_filter(filter, exts).pick_file() { *path = f.display().to_string(); } }
            #[cfg(not(any(target_os = "macos", windows)))]
            { let _ = (filter, exts); }
        }));
    }
}
/// The pane's small print under the controls, at the pane's content padding.
#[allow(dead_code)] // not called today; kept as part of the module's helper set
pub fn note(ui: &mut Ui, text: &str) { let p = pal(ui.ctx()); pad(ui, |ui| { kit::para(ui, text, theme::font(12.0), p.muted, 18.0); }); }
/// The empty state of a results area ("Press Design guides."), at the same padding as everything else.
pub fn empty(ui: &mut Ui, text: &str) { pad(ui, |ui| kit::hint(ui, text)); }
/// A named sequence: the name (12px muted) with its Copy button on one line, the sequence below it at the full width of the pane.
pub fn copy_row(ui: &mut Ui, name: &str, seq: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(egui::RichText::new(name).font(theme::semibold(12.0)).color(pal(ui.ctx()).muted));
        if Btn::new("Copy").small().show(ui).clicked() { ui.ctx().copy_text(seq.to_string()); }
    });
    ui.add_space(2.0);
    kit::seq_text(ui, seq, 0, 12.5, None);
}
/// A line of help at the pane's content padding (for text above a table that otherwise runs edge to edge).
pub fn help(ui: &mut Ui, text: &str) { pad(ui, |ui| kit::help(ui, text)); }
pub fn parse_usize(s: &str, d: usize) -> usize { s.trim().parse().unwrap_or(d) }
pub fn parse_f(s: &str, d: f64) -> f64 { s.trim().parse().unwrap_or(d) }
pub fn pad(ui: &mut Ui, add: impl FnOnce(&mut Ui)) { egui::Frame::NONE.inner_margin(egui::Margin::symmetric(14, 8)).show(ui, add); }

#[cfg(test)]
mod snap_tests {
    use super::*;
    #[test]
    fn list_height_is_whole_rows() {
        for h in [150.0, 260.0, 300.5, 421.0, 520.0] {
            let rows = snap_rows_h(h) / ROW_H;
            assert!((rows - rows.round()).abs() < 1e-4 && rows >= 1.0, "{h}");
        }
    }
}
