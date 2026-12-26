//! The small controls of `main:app/css/gel-image.css` that the shared widgets do not have: `.card`, `h4`, `.note`, `.val`, the range slider,
//! `details`, the buttons of the panel (`.btn`, `.btn.sm`, `.btn.dark`, `.btn.on`), the segmented `.seg`, the swatches, number boxes.
use super::gi_icons::{self, G};
use crate::theme::{self, mix, pal, Palette};
use crate::widgets;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum K { Normal, Primary, Danger, Dark }

/// `.gi .btn`: padding 5px 10px (3px 8px when `small`), 12.5px (12px) text, icon 16px, gap 6, stretches to its column unless `fit`.
pub struct B<'a> { pub text: &'a str, pub icon: Option<G>, pub kind: K, pub small: bool, pub enabled: bool, pub on: bool, pub fit: bool, pub tip: &'a str }
impl<'a> B<'a> {
    pub fn new(text: &'a str) -> Self { B { text, icon: None, kind: K::Normal, small: false, enabled: true, on: false, fit: false, tip: "" } }
    pub fn icon(mut self, g: G) -> Self { self.icon = Some(g); self }
    pub fn kind(mut self, k: K) -> Self { self.kind = k; self }
    pub fn small(mut self) -> Self { self.small = true; self }
    pub fn fit(mut self) -> Self { self.fit = true; self }
    pub fn enabled(mut self, e: bool) -> Self { self.enabled = e; self }
    pub fn on(mut self, o: bool) -> Self { self.on = o; self }
    pub fn tip(mut self, t: &'a str) -> Self { self.tip = t; self }
    pub fn show(self, ui: &mut Ui) -> Response {
        let p = pal(ui.ctx());
        let (font, px, py) = if self.small { (12.0, 8.0, 3.0) } else { (12.5, 10.0, 5.0) };
        let g = ui.painter().layout_no_wrap(self.text.to_owned(), theme::font(font), p.ink);
        let iw = if self.icon.is_some() { 16.0 + if self.text.is_empty() { 0.0 } else { 6.0 } } else { 0.0 };
        let content = g.size().x + iw + 2.0 * px + 2.0;
        let w = if self.fit { content } else { ui.available_width().max(content.min(ui.available_width().max(10.0))) };
        let line = if self.text.is_empty() && self.icon.is_some() { 16.0 } else { font * 1.5 }; // an icon-only button is as tall as its 16px icon
        let h = line + 2.0 * py + 2.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), if self.enabled { Sense::click() } else { Sense::hover() });
        if ui.is_rect_visible(rect) {
            let hover = resp.hovered() && self.enabled;
            let (mut fill, mut border, mut fg) = match self.kind {
                K::Normal => (p.panel, p.line, p.ink), K::Primary => (p.accent, p.accent, p.accent_ink),
                K::Danger => (p.panel, mix(p.error, 40.0, p.line), p.error), K::Dark => (p.ink, p.ink, p.panel),
            };
            if hover { border = p.accent; }
            if self.on { fill = mix(p.accent, 30.0, p.panel); border = p.accent; }
            if resp.is_pointer_button_down_on() && self.enabled && self.kind == K::Normal { fill = p.accent_on_panel(28.0); }
            if !self.enabled { fill = fill.gamma_multiply(0.45); border = border.gamma_multiply(0.45); fg = fg.gamma_multiply(0.45); }
            ui.painter().rect(rect, CornerRadius::same(6), fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
            let mut x = rect.center().x - (g.size().x + iw) / 2.0;
            if let Some(ic) = self.icon { gi_icons::paint(ui.painter(), Rect::from_min_size(pos2(x, rect.center().y - 8.0), vec2(16.0, 16.0)), ic, fg); x += iw; }
            if !self.text.is_empty() {
                let g = ui.painter().layout_no_wrap(self.text.to_owned(), theme::font(font), fg);
                ui.painter().galley(pos2(x, rect.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
            }
            if resp.has_focus() { widgets::focus_ring(ui, rect, 6, -1.0); }
        }
        let tip = self.tip; let text = self.text;
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
        if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
    }
}
pub fn btn(ui: &mut Ui, text: &str, icon: Option<G>) -> bool { let mut b = B::new(text); if let Some(i) = icon { b = b.icon(i); } b.show(ui).clicked() }

/// `.card`: 14px above and below, 9px between rows, a 1px line under it (not under the last).
pub fn card<R>(ui: &mut Ui, last: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    // the panel's 9px item spacing must not be added around the card's own padding (it made every card 18px too tall)
    let gap = ui.spacing().item_spacing.y; ui.spacing_mut().item_spacing.y = 0.0;
    ui.add_space(14.0);
    let r = ui.scope(|ui| { ui.spacing_mut().item_spacing = vec2(6.0, 9.0); add(ui) }).inner; // (the parent's spacing is 0 here, so none follows the scope)
    ui.add_space(14.0);
    if !last { let y = ui.cursor().min.y; let x0 = ui.min_rect().min.x; ui.painter().hline(x0..=x0 + ui.available_width(), y, Stroke::new(1.0_f32, p.line)); }
    ui.add_space(1.0);
    ui.spacing_mut().item_spacing.y = gap;
    r
}

/// `.card h4`: 12px semibold capitals, muted, letter-spacing .05em; `right` draws what follows at the right end (buttons, a count).
pub fn h4(ui: &mut Ui, text: &str, right: impl FnOnce(&mut Ui)) { h4c(ui, text, None, right) }
/// `h4` with the little count box after the title (`Lanes 12`).
pub fn h4c(ui: &mut Ui, text: &str, count: Option<usize>, right: impl FnOnce(&mut Ui)) {
    let p = pal(ui.ctx());
    let isz = ui.spacing().interact_size.y; ui.spacing_mut().interact_size.y = 18.0; // the title's own line (12px x 1.5); a button on the right makes the row taller (egui reads this before the row opens)
    let mut title: Option<(egui::Rect, std::sync::Arc<egui::Galley>)> = None;
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let g = widgets::tracked(ui.painter(), &text.to_uppercase(), theme::semibold(12.0), p.muted, 0.6);
        let (r, _) = ui.allocate_exact_size(vec2(g.size().x, 18.0), Sense::hover());
        title = Some((r, g));
        if let Some(n) = count { val_box(ui, &n.to_string(), 44.0); }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.spacing_mut().item_spacing.x = 6.0; right(ui) });
    });
    // the title is centred in the row, which a button on the right can make taller
    if let Some((r, g)) = title { ui.painter().galley(pos2(r.min.x, row.response.rect.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER); }
    ui.spacing_mut().interact_size.y = isz;
}

/// `.note`: 12px muted, line-height 1.45.
pub fn note(ui: &mut Ui, text: &str) { note_c(ui, text, None) }
pub fn note_c(ui: &mut Ui, text: &str, color: Option<Color32>) {
    let p = pal(ui.ctx());
    let g = widgets::wrapped(ui.painter(), text, theme::font(12.0), color.unwrap_or(p.muted), ui.available_width(), 12.0 * 1.45);
    let (r, _) = ui.allocate_exact_size(g.size().max(vec2(0.0, 1.0)), Sense::hover());
    ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
}
/// A 12.5px label (`.lbl`, `.row > label`).
pub fn lbl(ui: &mut Ui, text: &str) { let p = pal(ui.ctx()); let g = ui.painter().layout_no_wrap(text.to_owned(), theme::font(12.5), p.ink); let (r, _) = ui.allocate_exact_size(vec2(g.size().x, 12.5 * 1.5), Sense::hover()); ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER); }
/// `.val`: the small mono number box.
pub fn val_box(ui: &mut Ui, text: &str, min_w: f32) {
    let p = pal(ui.ctx());
    let g = ui.painter().layout_no_wrap(text.to_owned(), theme::mono(11.5), p.ink);
    let w = (g.size().x + 14.0).max(min_w);
    let (r, _) = ui.allocate_exact_size(vec2(w, 11.5 * 1.5 + 2.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(5), mix(p.ink, 7.0, p.panel));
    ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
}
/// `.row`: label at the left, its value box at the right.
pub fn row_val(ui: &mut Ui, label: &str, val: &str) {
    ui.horizontal(|ui| { lbl(ui, label); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| val_box(ui, val, 44.0)); });
}

/// `input[type=range]` with `accent-color`: 4px track, accent fill, 16px thumb. `v` is in the slider's own units (the JS sliders are integers).
pub fn range(ui: &mut Ui, v: &mut f64, min: f64, max: f64) -> bool {
    let p = pal(ui.ctx());
    let gap = ui.spacing().item_spacing.y; ui.add_space(-gap);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() || resp.clicked() { if let Some(pos) = resp.interact_pointer_pos() { let t = ((pos.x - rect.min.x - 8.0) / (rect.width() - 16.0)).clamp(0.0, 1.0) as f64; let nv = (min + t * (max - min)).round(); if nv != *v { *v = nv; changed = true; } } }
    let t = ((*v - min) / (max - min)).clamp(0.0, 1.0) as f32; let x = rect.min.x + 8.0 + t * (rect.width() - 16.0); let cy = rect.center().y;
    let track = Rect::from_min_max(pos2(rect.min.x + 1.0, cy - 2.0), pos2(rect.max.x - 1.0, cy + 2.0));
    ui.painter().rect_filled(track, CornerRadius::same(2), mix(p.ink, 14.0, p.panel));
    ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(x, track.max.y)), CornerRadius::same(2), p.accent);
    ui.painter().circle_filled(pos2(x, cy), 8.0, p.accent);
    ui.painter().circle_stroke(pos2(x, cy), 8.0, Stroke::new(1.0_f32, mix(p.ink, 20.0, p.accent)));
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    changed
}

/// `details` with its `summary` (chevron that turns when open, 12px semibold muted). Returns what `body` returns when open.
pub fn details(ui: &mut Ui, id: &str, title: &str, open: &mut bool, body: impl FnOnce(&mut Ui)) {
    let p = pal(ui.ctx());
    let _g = ui.painter().layout_no_wrap(title.to_owned(), theme::semibold(12.0), p.muted);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0 * 1.5 + 4.0), Sense::click());
    if resp.clicked() { *open = !*open; }
    let col = if resp.hovered() { p.ink } else { p.muted };
    let c = pos2(rect.min.x + 5.0, rect.center().y);
    let pts = if *open { vec![c + vec2(-3.0, -1.5), c + vec2(0.0, 1.8), c + vec2(3.0, -1.5)] } else { vec![c + vec2(-1.5, -3.0), c + vec2(1.8, 0.0), c + vec2(-1.5, 3.0)] };
    crate::icons::round_polyline(ui.painter(), &pts, Stroke::new(1.6_f32, col));
    let g = ui.painter().layout_no_wrap(title.to_owned(), theme::semibold(12.0), col); let _ = g.size();
    ui.painter().galley(pos2(rect.min.x + 16.0, rect.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    let _ = id;
    if *open { ui.scope(|ui| { ui.spacing_mut().item_spacing = vec2(6.0, 9.0); body(ui) }); }
}

/// `.seg`: joined buttons, one `on`. Returns the index clicked.
pub fn seg(ui: &mut Ui, labels: &[&str], on: Option<usize>) -> Option<usize> { seg_inner(ui, labels, &|i| on == Some(i)) }
/// A `.seg` whose buttons are independent toggles (Bold, Italic).
pub fn seg2(ui: &mut Ui, labels: &[&str], on: &[bool]) -> Option<usize> { seg_inner(ui, labels, &|i| on[i]) }
fn seg_inner(ui: &mut Ui, labels: &[&str], is_on: &dyn Fn(usize) -> bool) -> Option<usize> {
    let p = pal(ui.ctx());
    let h = 12.5 * 1.5 + 8.0 + 2.0; let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let n = labels.len(); let sw = (w - 2.0) / n as f32; let mut hit = None;
    let clip = ui.painter().with_clip_rect(rect);
    clip.rect_filled(rect, CornerRadius::same(8), p.panel);
    for (i, l) in labels.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.min.x + 1.0 + sw * i as f32, rect.min.y + 1.0), vec2(sw, h - 2.0));
        let resp = ui.interact(r, ui.id().with(("seg", labels[0], i)), Sense::click());
        let is_on = is_on(i);
        let cr = CornerRadius { nw: if i == 0 { 7 } else { 0 }, sw: if i == 0 { 7 } else { 0 }, ne: if i + 1 == n { 7 } else { 0 }, se: if i + 1 == n { 7 } else { 0 } };
        if is_on { clip.rect_filled(r, cr, p.accent); } else if resp.hovered() { clip.rect_filled(r, cr, p.accent_on_panel(14.0)); }
        let col = if is_on { p.accent_ink } else if resp.hovered() { p.ink } else { p.muted };
        let f = if is_on { theme::semibold(12.5) } else { theme::font(12.5) };
        let g = ui.painter().layout_no_wrap((*l).to_owned(), f, col);
        clip.galley(r.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
        if i > 0 { clip.line_segment([pos2(r.min.x, rect.min.y), pos2(r.min.x, rect.max.y)], Stroke::new(1.0_f32, p.ctl_line)); }
        if resp.clicked() { hit = Some(i); }
    }
    ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, p.ctl_line), StrokeKind::Inside);
    hit
}

/// The round colour swatches of the Markup panel; returns the one clicked.
pub fn swatches(ui: &mut Ui, cols: &[[u8; 3]], cur: [u8; 3]) -> Option<[u8; 3]> {
    let p = pal(ui.ctx()); let mut hit = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for c in cols {
            let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            ui.painter().circle_filled(r.center(), 11.0, p.panel);
            ui.painter().circle_filled(r.center(), 9.0, col);
            let on = *c == cur;
            ui.painter().circle_stroke(r.center(), if on { 10.5 } else { 10.5 }, Stroke::new(if on { 2.0 } else { 1.0_f32 }, if on { p.ink } else { p.ink_a(30.0) }));
            if resp.clicked() { hit = Some(*c); }
        }
    });
    hit
}

/// `?` help dot (`.gi-tip`) with its tooltip.
pub fn tip(ui: &mut Ui, text: &str) {
    let p = pal(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 7.5, mix(p.ink, 10.0, p.panel));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, "?", theme::semibold(10.0), p.muted);
    resp.on_hover_text(text);
}

/// A number box (`input[type=number]`): returns the parsed value when the text changed to a number.
pub fn num_box(ui: &mut Ui, buf: &mut String, hint: &str, width: Option<f32>) -> Option<f64> {
    let before = buf.clone();
    let mut t = widgets::TextInput::new(buf).hint(hint); if let Some(w) = width { t = t.width(w); }
    t.show(ui);
    if *buf != before { clonebio_core::numfmt::num(buf).is_finite().then(|| clonebio_core::numfmt::num(buf)) } else { None }
}
pub fn fmt_num(v: f64) -> String { clonebio_core::numfmt::js_number_to_string(v) }
pub fn _pal(ui: &Ui) -> &'static Palette { pal(ui.ctx()) }
