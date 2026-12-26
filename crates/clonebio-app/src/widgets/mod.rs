//! Reusable controls that reproduce the CSS look (`main:app/css/app.css`, `views.css`). Use these, not egui's own `ui.button()`, so every
//! screen has the same buttons, chips, tabs and inputs.
//!
//! | CSS | here |
//! |---|---|
//! | `button`, `button.primary`, `.danger`, `.link` | [`Btn`] |
//! | `.icon-btn` (30x30) | [`icon_button`] |
//! | `.wb-chip` (outlined pill, "Find") | [`pill_button`] |
//! | `.chip` (enzyme chip with an x) | [`chip`] |
//! | `.wb-tab` (dock tabs) | [`dock_tab`] |
//! | `.sb-item`, `.sb-tool`, `.sb-pin`, `.sb-dot` | [`sidebar_item`], [`sidebar_tool`], [`pinned_tile`], [`bench_dot`] |
//! | `.sb-label`, `.cmd-group` | [`section_label`] |
//! | `kbd` | [`kbd`] |
//! | `.wb-seg` | [`segmented`] |
//! | checkbox, radio | [`checkbox`], [`radio`] |
//! | text field | [`TextInput`] (input.rs) |
//! | `select` / `.dd` dropdown | [`dropdown`] (input.rs) |
//! | `.ctx-menu` | [`ctx_menu`], [`ctx_item`], [`ctx_sep`] (input.rs) |
//! | `dialog` | [`Dialog`] (overlay.rs) |
//! | toast | [`Toasts`] (overlay.rs) |
//! | `.wb-table` | [`table_header`], [`table_row`] (overlay.rs) |
//! | thin scroll bars | [`scroll_area`] (overlay.rs) |
mod input;
mod overlay;
pub use input::*;
pub use overlay::*;

use crate::icons::{self, Icon};
use crate::theme::{self, mix, pal, px, Palette};
use eframe::egui::{
    self, pos2, text::{LayoutJob, TextFormat}, vec2, Align2, Color32, CornerRadius, FontId, Galley, Painter, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::sync::Arc;

/// The bundled Inter subset has no U+2032 (prime); show the typographic apostrophe in its place.
pub fn glyphs(t: &str) -> String { t.replace('\u{2032}', "\u{2019}").replace('\u{207a}', "+").replace('\u{207b}', "-") }
/// Lay out one line of text, cut to `max_w` with an ellipsis (`text-overflow: ellipsis`).
pub fn ellipsis(painter: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(glyphs(text), font, color);
    job.wrap.max_width = max_w.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    painter.layout_job(job)
}
/// Wrapped text with a CSS-style line height in px (`line-height: 1.5` on 14px text is 21.0).
pub fn wrapped(painter: &Painter, text: &str, font: FontId, color: Color32, width: f32, line_height: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(&glyphs(text), 0.0, TextFormat { font_id: font, color, line_height: Some(line_height), ..Default::default() });
    job.wrap.max_width = width;
    painter.layout_job(job)
}
/// Text without wrapping.
pub fn text_galley(painter: &Painter, text: &str, font: FontId, color: Color32) -> Arc<Galley> { painter.layout_no_wrap(glyphs(text), font, color) }

/// Draw a galley vertically centred on `cy`, starting at `x`.
fn put(painter: &Painter, x: f32, cy: f32, g: Arc<Galley>) { painter.galley(pos2(x, cy - g.size().y / 2.0), g, Color32::PLACEHOLDER); }

/// The `:focus-visible` outline: 2px accent ring.
pub fn focus_ring(ui: &Ui, rect: Rect, radius: u8, inset: f32) {
    let p = pal(ui.ctx());
    ui.painter().rect_stroke(rect.shrink(inset), CornerRadius::same(radius), Stroke::new(2.0_f32, p.accent_strong_or_accent()), StrokeKind::Inside);
}
impl Palette {
    /// `var(--accent-strong, var(--accent))`, used for focus outlines of rows.
    pub fn accent_strong_or_accent(&self) -> Color32 { self.accent_strong }
}
fn fade(c: Color32, enabled: bool, a: f32) -> Color32 { if enabled { c } else { c.gamma_multiply(a) } }

// ---------------------------------------------------------------- buttons

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BtnKind { Secondary, Primary, Danger, Link }

/// `button` of app.css: padding 6px 12px, 1px border, radius 6, font 14/1.5 (so 35 px tall).
/// ```ignore
/// if Btn::new("Or choose files…").primary().show(ui).clicked() { ... }
/// if Btn::new("Copy").small().show(ui).clicked() { ... }   // 12px, padding 3px 8px, as `.wb-actions button`
/// ```
pub struct Btn<'a> { text: &'a str, kind: BtnKind, icon: Option<Icon>, font: f32, padx: f32, pady: f32, enabled: bool, min_w: f32, on: bool }
impl<'a> Btn<'a> {
    pub fn new(text: &'a str) -> Self { Btn { text, kind: BtnKind::Secondary, icon: None, font: px::FONT_BASE, padx: 12.0, pady: 6.0, enabled: true, min_w: 0.0, on: false } }
    pub fn primary(mut self) -> Self { self.kind = BtnKind::Primary; self }
    pub fn danger(mut self) -> Self { self.kind = BtnKind::Danger; self }
    pub fn link(mut self) -> Self { self.kind = BtnKind::Link; self }
    pub fn icon(mut self, i: Icon) -> Self { self.icon = Some(i); self }
    /// Smaller text and padding (`font`, `padx`, `pady` in px).
    pub fn size(mut self, font: f32, padx: f32, pady: f32) -> Self { self.font = font; self.padx = padx; self.pady = pady; self }
    pub fn small(self) -> Self { self.size(12.0, 8.0, 3.0) }
    pub fn enabled(mut self, e: bool) -> Self { self.enabled = e; self }
    pub fn min_width(mut self, w: f32) -> Self { self.min_w = w; self }
    /// Drawn as pressed/on (accent fill): for toggle buttons.
    pub fn on(mut self, on: bool) -> Self { self.on = on; self }
    pub fn show(self, ui: &mut Ui) -> Response {
        let p = pal(ui.ctx());
        let g = text_galley(ui.painter(), self.text, theme::font(self.font), p.ink);
        let icon_w = if self.icon.is_some() { self.font + 6.0 } else { 0.0 };
        let size = vec2((g.size().x + icon_w + 2.0 * self.padx + 2.0).max(self.min_w), self.font * px::LINE_HEIGHT + 2.0 * self.pady + 2.0);
        let (rect, resp) = ui.allocate_exact_size(size, if self.enabled { Sense::click() } else { Sense::hover() });
        if ui.is_rect_visible(rect) {
            let hover = resp.hovered() && self.enabled;
            let (mut fill, mut border, mut fg) = match self.kind {
                BtnKind::Secondary => (p.panel, p.line, p.ink),
                BtnKind::Primary => (p.accent, p.accent, p.accent_ink),
                BtnKind::Danger => (p.panel, mix(p.error, 40.0, p.line), p.error),
                BtnKind::Link => (Color32::TRANSPARENT, Color32::TRANSPARENT, p.muted),
            };
            if hover && self.kind != BtnKind::Link { border = p.accent; }
            if self.on { fill = p.accent; border = p.accent; fg = p.accent_ink; }
            // (no `button:active` rule in app.css: a press looks like a hover)
            let (fill, border, fg) = (fade(fill, self.enabled, 0.5), fade(border, self.enabled, 0.5), fade(fg, self.enabled, 0.5));
            ui.painter().rect(rect, CornerRadius::same(px::R_BUTTON), fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
            let mut x = rect.center().x - (g.size().x + icon_w) / 2.0;
            if let Some(i) = self.icon { icons::paint(ui.painter(), Rect::from_min_size(pos2(x, rect.center().y - self.font / 2.0), vec2(self.font, self.font)), i, fg); x += icon_w; }
            let g = text_galley(ui.painter(), self.text, theme::font(self.font), fg);
            put(ui.painter(), x, rect.center().y, g);
            if resp.has_focus() { focus_ring(ui, rect, px::R_BUTTON, -1.0); }
        }
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, self.enabled, self.text));
        resp
    }
}
/// Shorthand for a plain secondary button.
pub fn button(ui: &mut Ui, text: &str) -> Response { Btn::new(text).show(ui) }

/// `.icon-btn`: 30x30, radius 7, muted icon, grey wash on hover. `label` is the tooltip and the accessible name.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response { icon_button_ex(ui, icon, label, true, 18.0) }
pub fn icon_button_ex(ui: &mut Ui, icon: Icon, label: &str, enabled: bool, icon_size: f32) -> Response {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(px::ICON_BTN, px::ICON_BTN), if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let hover = resp.hovered() && enabled;
        if hover { ui.painter().rect_filled(rect, CornerRadius::same(px::R_ICON_BTN), p.icon_hover()); }
        let c = fade(if hover { p.ink } else { p.muted }, enabled, 0.35);
        icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(icon_size, icon_size)), icon, c);
        if resp.has_focus() { focus_ring(ui, rect, px::R_ICON_BTN, 1.0); }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    resp.on_hover_text(label)
}

/// `.wb-chip`: outlined pill button ("Find", "Display v"). `open` gives it the accent ring (`aria-expanded`).
pub fn pill_button(ui: &mut Ui, text: &str, icon: Option<Icon>, caret: bool, open: bool) -> Response {
    let p = pal(ui.ctx());
    let g = text_galley(ui.painter(), text, theme::font(12.5), p.ink);
    let extra = (if icon.is_some() { 14.0 + 6.0 } else { 0.0 }) + (if caret { 11.0 + 6.0 } else { 0.0 });
    let size = vec2(g.size().x + extra + 24.0 + 2.0, 12.5 * 1.5 + 8.0 + 2.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        if open { ui.painter().rect_stroke(rect.expand(3.0), CornerRadius::same(255), Stroke::new(3.0_f32, p.accent_a(30.0)), StrokeKind::Inside); }
        let border = if open || resp.hovered() { p.accent } else { p.ctl_line };
        ui.painter().rect(rect, CornerRadius::same(255), p.panel, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        let mut x = rect.min.x + 13.0;
        if let Some(i) = icon { icons::paint(ui.painter(), Rect::from_min_size(pos2(x, rect.center().y - 7.0), vec2(14.0, 14.0)), i, p.ink); x += 20.0; }
        put(ui.painter(), x, rect.center().y, g.clone());
        if caret { icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.max.x - 13.0 - 5.5, rect.center().y), vec2(11.0, 11.0)), Icon::ChevronDown, p.ink); }
        if resp.has_focus() { focus_ring(ui, rect, 255, 1.0); }
    }
    resp
}

/// `.chip`: accent-tinted pill with an optional x (`removable`). Returns (chip response, x clicked).
pub fn chip(ui: &mut Ui, text: &str, removable: bool, warn: bool) -> (Response, bool) {
    let p = pal(ui.ctx());
    let (bg, fg) = if warn { (Color32::from_rgba_unmultiplied(224, 90, 90, 41), p.error) } else { (p.accent_a(30.0), p.ink) };
    let g = text_galley(ui.painter(), text, theme::font(12.5), fg);
    let h = 12.5 * 1.5 + 4.0;
    let w = 9.0 + g.size().x + if removable { 4.0 + 18.0 + 4.0 } else { 9.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
    put(ui.painter(), rect.min.x + 9.0, rect.center().y, g);
    let mut x_clicked = false;
    if removable {
        let xr = Rect::from_center_size(pos2(rect.max.x - 4.0 - 9.0, rect.center().y), vec2(18.0, 18.0));
        let xr_resp = ui.interact(xr, resp.id.with("x"), Sense::click());
        if xr_resp.hovered() { ui.painter().circle_filled(xr.center(), 9.0, p.ink_a(15.0)); }
        icons::paint(ui.painter(), Rect::from_center_size(xr.center(), vec2(9.0, 9.0)), Icon::Close, fg);
        x_clicked = xr_resp.clicked();
    }
    (resp, x_clicked)
}

/// `.wb-tab`: a pill in the dock's tab row. Active = accent 30% background and semibold.
pub fn dock_tab(ui: &mut Ui, text: &str, active: bool) -> Response {
    let p = pal(ui.ctx());
    // reserve the semibold width so the row does not jiggle when the active tab changes
    let wide = text_galley(ui.painter(), text, theme::semibold(13.0), p.ink).size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(wide + 26.0 + 2.0, 13.0 * 1.5 + 6.0 + 2.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hover = resp.hovered();
        let (bg, col, f) = if active { (p.accent_a(30.0), p.ink, theme::semibold(13.0)) } else if hover { (p.ink_a(7.0), p.ink, theme::font(13.0)) } else { (Color32::TRANSPARENT, p.muted, theme::font(13.0)) };
        ui.painter().rect_filled(rect, CornerRadius::same(255), bg);
        let g = text_galley(ui.painter(), text, f, col);
        ui.painter().galley(rect.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
        if resp.has_focus() { focus_ring(ui, rect, 255, 1.0); }
    }
    resp
}

/// `kbd`: the little key cap ("Ctrl K"). `font` 11 in the sidebar, 12 in the shortcuts table.
pub fn kbd(ui: &mut Ui, text: &str) -> Response { kbd_sized(ui, text, 11.0, 5.0) }
/// Key-cap text. The key symbols (⌘ ⇧ ⌥ ⌃) are drawn at 80%: the real app gets them from a symbol font whose ⌘ is about as wide as a
/// monospace letter, while Inter's is nearly twice that (a "⌘ K" cap came out 5.6px wider than the real one, measured).
pub fn kbd_galley(painter: &Painter, text: &str, font: f32, color: Color32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    for c in glyphs(text).chars() {
        let size = if matches!(c, '\u{2318}' | '\u{21e7}' | '\u{2325}' | '\u{2303}') { font * 0.8 } else { font };
        job.append(c.encode_utf8(&mut [0; 4]), 0.0, TextFormat { font_id: theme::mono(size), color, valign: egui::Align::Center, ..Default::default() });
    }
    painter.layout_job(job)
}
pub fn kbd_sized(ui: &mut Ui, text: &str, font: f32, radius: f32) -> Response {
    let p = pal(ui.ctx());
    let g = kbd_galley(ui.painter(), text, font, p.muted);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 12.0 + 2.0, font * 1.17 + 2.0), Sense::hover()); // inline: the box is the font's content area, not the line
    ui.painter().rect(rect, CornerRadius::same(radius as u8), p.bg, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
    resp
}

/// Small uppercase letter-spaced heading (`.sb-label`: 11px, 600, .06em, muted). Pass the text in any case.
pub fn section_label(ui: &mut Ui, text: &str) -> Response {
    let p = pal(ui.ctx());
    let g = tracked(ui.painter(), &text.to_uppercase(), theme::semibold(11.0), p.muted, 0.06 * 11.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x.max(ui.available_width().min(g.size().x)), 11.0 * 1.5), Sense::click());
    ui.painter().galley(pos2(rect.min.x, rect.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    resp
}
/// Text with extra letter spacing (CSS `letter-spacing`).
pub fn tracked(painter: &Painter, text: &str, font: FontId, color: Color32, spacing: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() });
    painter.layout_job(job)
}

/// `.wb-seg`: equal-width segments in one rounded box; the selected one is accent coloured. Returns true when the selection changed.
/// Widths of a row of `flex: 1 1 0` buttons that cannot shrink below their content (`min-width: auto`): equal shares of `total`, except that
/// a segment whose content (`mins`) needs more keeps it and the others split what is left.
pub fn flex_widths(total: f32, mins: &[f32]) -> Vec<f32> {
    let n = mins.len();
    let mut fixed = vec![false; n];
    let mut w = vec![0.0f32; n];
    loop {
        let rest = total - (0..n).filter(|&i| fixed[i]).map(|i| mins[i]).sum::<f32>();
        let free = fixed.iter().filter(|f| !**f).count().max(1) as f32;
        let share = rest / free;
        let mut grew = false;
        for i in 0..n { if !fixed[i] && mins[i] > share { fixed[i] = true; grew = true; } }
        if !grew { for i in 0..n { w[i] = if fixed[i] { mins[i] } else { share }; } return w; }
        if fixed.iter().all(|f| *f) { for i in 0..n { w[i] = mins[i]; } return w; }
    }
}

pub fn segmented(ui: &mut Ui, selected: &mut usize, labels: &[&str]) -> bool {
    let p = pal(ui.ctx());
    let w = ui.available_width();
    let h = 12.5 * 1.5 + 6.0 + 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let n = labels.len().max(1) as f32;
    let mins: Vec<f32> = labels.iter().map(|l| text_galley(ui.painter(), l, theme::semibold(12.5), p.ink).size().x + 12.0).collect();
    let ws = flex_widths(w - 2.0, &mins);
    let _ = n;
    let mut changed = false;
    let mut x_at = rect.min.x + 1.0;
    let clip = ui.painter().with_clip_rect(rect);
    clip.rect_filled(rect, CornerRadius::same(px::R_INPUT), p.panel);
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x_at, rect.min.y + 1.0), vec2(ws[i], h - 2.0));
        x_at += ws[i];
        let resp = ui.interact(r, ui.id().with(("seg", i)), Sense::click());
        let on = *selected == i;
        let bg = if on { Some(p.accent) } else if resp.hovered() { Some(p.accent_on_panel(14.0)) } else { None };
        let col = if on { p.accent_ink } else if resp.hovered() { p.ink } else { p.muted };
        let font = if on { theme::semibold(12.5) } else { theme::font(12.5) };
        let g = text_galley(ui.painter(), label, font, col);
        // clip to the rounded box by drawing a full-width fill only for the end segments' outer corners
        if let Some(bg) = bg {
            let cr = CornerRadius { nw: if i == 0 { 7 } else { 0 }, sw: if i == 0 { 7 } else { 0 }, ne: if i + 1 == labels.len() { 7 } else { 0 }, se: if i + 1 == labels.len() { 7 } else { 0 } };
            clip.rect_filled(r, cr, bg);
        }
        clip.galley(r.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
        if i > 0 { clip.line_segment([pos2(r.min.x, rect.min.y), pos2(r.min.x, rect.max.y)], Stroke::new(1.0_f32, p.ctl_line)); }
        if resp.clicked() && !on { *selected = i; changed = true; }
    }
    ui.painter().rect_stroke(rect, CornerRadius::same(px::R_INPUT), Stroke::new(1.0_f32, p.ctl_line), StrokeKind::Inside);
    changed
}

// ---------------------------------------------------------------- tick boxes

fn tick_box(ui: &mut Ui, checked: bool, label: &str, radio: bool) -> Response {
    let p = pal(ui.ctx());
    let g = text_galley(ui.painter(), label, theme::font(13.0), p.ink);
    let size = px::CHECKBOX;
    let total = vec2(size + 7.0 + g.size().x, size.max(13.0 * 1.5));
    let (rect, resp) = ui.allocate_exact_size(total, Sense::click());
    let b = Rect::from_min_size(pos2(rect.min.x, rect.center().y - size / 2.0), vec2(size, size));
    let hover = resp.hovered();
    let r = CornerRadius::same(if radio { 255 } else { 5 });
    let (fill, border) = if checked && !radio { (p.accent, p.accent) } else if checked { (p.panel, p.accent) } else { (p.panel, if hover { p.accent } else { p.ctl_line }) };
    ui.painter().rect(b, r, fill, Stroke::new(1.5_f32, border), StrokeKind::Inside);
    if checked {
        if radio { ui.painter().circle_filled(b.center(), 4.5, p.accent); }
        else { // `border: solid accent-ink; border-width: 0 2px 2px 0; 4x8; rotate(45deg)`: a check mark
            let c = b.center() + vec2(0.0, -0.5);
            icons::round_polyline(ui.painter(), &[c + vec2(-3.4, 0.2), c + vec2(-1.0, 2.8), c + vec2(3.6, -2.8)], Stroke::new(2.0_f32, p.accent_ink));
        }
    }
    if resp.has_focus() { ui.painter().rect_stroke(b.expand(1.5), r, Stroke::new(3.0_f32, p.accent_a(40.0)), StrokeKind::Outside); }
    ui.painter().galley(pos2(b.max.x + 7.0, rect.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    resp.widget_info(|| egui::WidgetInfo::selected(if radio { egui::WidgetType::RadioButton } else { egui::WidgetType::Checkbox }, true, checked, label));
    resp
}
/// Tick box with its label (`input[type=checkbox]` in a `label.wb-check`).
pub fn checkbox(ui: &mut Ui, value: &mut bool, label: &str) -> Response { let mut r = tick_box(ui, *value, label, false); if r.clicked() { *value = !*value; r.mark_changed(); } r }
/// Radio button; sets `*value = this` when clicked.
pub fn radio<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, this: T, label: &str) -> Response { let mut r = tick_box(ui, *value == this, label, true); if r.clicked() && *value != this { *value = this; r.mark_changed(); } r }

// ---------------------------------------------------------------- sidebar

/// What a sidebar row needs. `space` is the bench colour (`--space-c`) that tints the icon.
pub struct SidebarItem<'a> { pub icon: Icon, pub name: &'a str, pub meta: &'a str, pub active: bool, pub dirty: bool, pub closable: bool, pub picked: bool, pub space: Color32, pub height: f32 }
pub struct ItemResponse { pub response: Response, pub close_clicked: bool }

/// `.sb-item`: icon, name (ellipsis), meta, dirty dot, close x. 31px tall.
pub fn sidebar_item(ui: &mut Ui, it: &SidebarItem) -> ItemResponse {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), it.height), Sense::click_and_drag());
    let mut close_clicked = false;
    if ui.is_rect_visible(rect) {
        let hover = resp.hovered();
        let (bg, border) = if it.picked { { let f = mix(it.space, 26.0, p.panel); (f, mix(it.space, 60.0, f)) } }
            else if it.active { (p.panel, mix(p.ink, 20.0, p.panel)) } else if hover { (p.ink_a(8.0), Color32::TRANSPARENT) } else { (Color32::TRANSPARENT, Color32::TRANSPARENT) };
        ui.painter().rect(rect, CornerRadius::same(px::R_SIDEBAR_ITEM), bg, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        let cy = rect.center().y;
        let mut x = rect.min.x + 1.0 + 9.0;
        icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 9.0, cy), vec2(17.0, 17.0)), it.icon, p.space_ink(it.space));
        x += 18.0 + 8.0;
        let mut right = rect.max.x - 1.0 - 6.0;
        let mut close_rect = None;
        if it.closable { let cr = Rect::from_center_size(pos2(right - 9.0, cy), vec2(18.0, 18.0)); close_rect = Some(cr); right = cr.min.x - 8.0; }
        if it.dirty { ui.painter().circle_filled(pos2(right - 3.0, cy), 3.0, p.ink.gamma_multiply(0.75)); right -= 6.0 + 8.0; }
        if !it.meta.is_empty() {
            let g = text_galley(ui.painter(), it.meta, theme::font(11.0), p.muted);
            put(ui.painter(), right - g.size().x, cy, g.clone()); right -= g.size().x + 8.0;
        }
        let font = if it.active { theme::semibold(13.0) } else { theme::font(13.0) };
        let g = ellipsis(ui.painter(), it.name, font, p.ink, right - x);
        put(ui.painter(), x, cy, g);
        if let Some(cr) = close_rect {
            let cresp = ui.interact(cr, resp.id.with("close"), Sense::click());
            if hover || it.active || resp.has_focus() {
                if cresp.hovered() { ui.painter().rect_filled(cr, CornerRadius::same(4), p.icon_hover_strong()); }
                icons::paint(ui.painter(), Rect::from_center_size(cr.center(), vec2(9.0, 9.0)), Icon::Close, p.ink.gamma_multiply(if cresp.hovered() { 1.0 } else { 0.7 }));
            }
            close_clicked = cresp.clicked();
            // `.sb-item { cursor: default }` but its close box is a `button` (pointer); the theme's blanket pointing hand is for buttons
            if cresp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); } else if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Default); }
        } else if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Default); }
        if resp.has_focus() { focus_ring(ui, rect, px::R_SIDEBAR_ITEM, 2.0); }
    }
    ItemResponse { response: resp, close_clicked }
}

/// `.sb-tool`: the Tools buttons. Muted until hovered.
pub fn sidebar_tool(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hover = resp.hovered();
        if hover { ui.painter().rect_filled(rect, CornerRadius::same(px::R_SIDEBAR_ITEM), p.ink_a(8.0)); }
        let c = if hover { p.ink } else { p.muted };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.min.x + 1.0 + 9.0 + 8.5, rect.center().y), vec2(17.0, 17.0)), icon, c);
        let g = ellipsis(ui.painter(), label, theme::font(13.0), c, rect.width() - 36.0 - 8.0);
        put(ui.painter(), rect.min.x + 1.0 + 9.0 + 17.0 + 8.0, rect.center().y, g);
        if resp.has_focus() { focus_ring(ui, rect, px::R_SIDEBAR_ITEM, 2.0); }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp
}

/// `.sb-pin`: the pinned tile (icon over name) in a grid of 76px+ columns.
pub fn pinned_tile(ui: &mut Ui, icon: Icon, name: &str, active: bool, dirty: bool, space: Color32, width: f32) -> Response {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 8.0 + 18.0 + 3.0 + 11.0 * 1.5 + 6.0 + 2.0), Sense::click());
    let faint = mix(p.panel, 60.0, p.sidebar_bg(space)); // translucent borders sit over the tile's own fill
    let (bg, border) = if active { (p.panel, p.accent) } else if resp.hovered() { (p.panel, mix(p.ink, 10.0, p.panel)) } else { (faint, mix(p.ink, 10.0, faint)) };
    ui.painter().rect(rect, CornerRadius::same(12), bg, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.center().x, rect.min.y + 9.0 + 9.0), vec2(17.0, 17.0)), icon, p.space_ink(space));
    let g = ellipsis(ui.painter(), name, theme::font(11.0), p.ink, width - 10.0);
    ui.painter().galley(pos2(rect.center().x - g.size().x / 2.0, rect.min.y + 8.0 + 18.0 + 3.0), g, Color32::PLACEHOLDER);
    if dirty { ui.painter().circle_filled(pos2(rect.max.x - 9.0, rect.min.y + 8.0), 3.0, p.accent); }
    if resp.has_focus() { focus_ring(ui, rect, 12, 2.0); } // `.sb-pin:focus-visible { outline: 2px solid var(--accent-strong); outline-offset: -2px }`
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Default); } // `.sb-pin { cursor: default }`
    resp
}

/// `.sb-dot`: the 16px bench colour dot at the bottom of the sidebar. `on` draws the ring (`0 0 0 2px bar, 0 0 0 4px ink`).
pub fn bench_dot(ui: &mut Ui, color: Color32, on: bool, name: &str) -> Response {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
    let r = if resp.hovered() { 8.0 * 1.18 } else { 8.0 };
    // `0 0 0 2px var(--bar), 0 0 0 4px var(--ink)`: the 2px gap is the (untinted) bar colour, then the ink ring
    if on { ui.painter().circle_stroke(rect.center(), 8.0 + 1.0, Stroke::new(2.0_f32, p.bar)); ui.painter().circle_stroke(rect.center(), 8.0 + 3.0, Stroke::new(2.0_f32, p.ink)); }
    ui.painter().circle_filled(rect.center(), r, color);
    ui.painter().circle_stroke(rect.center(), r - 0.5, Stroke::new(1.0_f32, Color32::from_black_alpha(46)));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    resp.on_hover_text(name)
}
/// `.sb-dot.add`: the dashed "+" dot that makes a new bench.
pub fn bench_add_dot(ui: &mut Ui) -> Response {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
    let c = rect.center();
    for k in 0..12 { // dashed circle border
        let a0 = k as f32 / 12.0 * std::f32::consts::TAU; let a1 = a0 + std::f32::consts::TAU / 24.0;
        let pts: Vec<egui::Pos2> = (0..=3).map(|s| { let a = a0 + (a1 - a0) * s as f32 / 3.0; c + vec2(a.cos(), a.sin()) * 7.5 }).collect();
        ui.painter().add(Shape::line(pts, Stroke::new(1.0_f32, p.muted)));
    }
    ui.painter().text(c + vec2(0.0, -0.5), Align2::CENTER_CENTER, "+", theme::font(13.0), p.muted);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "New bench"));
    resp.on_hover_text("New bench")
}

/// A hairline rule across `ui` (`border-top: 1px solid var(--line)` or a translucent ink line).
pub fn hairline(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, color);
}
