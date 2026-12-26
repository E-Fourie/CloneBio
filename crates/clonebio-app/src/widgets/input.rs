//! Inputs, dropdowns, context menus, tooltips.
use super::{ellipsis, focus_ring, put, text_galley};
use crate::icons::{self, Icon};
use crate::theme::{self, pal, px};
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Frame, Id, Margin, Popup, PopupCloseBehavior, Rect, Response, RectAlign, Sense, Stroke, StrokeKind, TextEdit, Ui};

/// Text field: `input[type=text]`: panel background, `--ctl-line` border, radius 8, padding 5px 10px; accent border on hover,
/// accent border plus a 3px soft glow on focus.
/// ```ignore
/// let r = TextInput::new(&mut self.query).hint("Find enzymes").width(220.0).show(ui);
/// ```
pub struct TextInput<'a> { text: &'a mut String, hint: &'a str, width: Option<f32>, multiline: Option<usize>, mono: bool, font: f32, borderless: bool, id: Option<Id>, pad: (i8, i8) }
impl<'a> TextInput<'a> {
    pub fn new(text: &'a mut String) -> Self { TextInput { text, hint: "", width: None, multiline: None, mono: false, font: px::FONT_BASE, borderless: false, id: None, pad: (10, 5) } }
    pub fn hint(mut self, h: &'a str) -> Self { self.hint = h; self }
    pub fn width(mut self, w: f32) -> Self { self.width = Some(w); self }
    /// Multi-line (`textarea`) with this many rows.
    pub fn rows(mut self, r: usize) -> Self { self.multiline = Some(r); self }
    /// Monospace (`.mono` / `.st-text`).
    pub fn mono(mut self) -> Self { self.mono = true; self.font = 12.0; self }
    pub fn font_size(mut self, f: f32) -> Self { self.font = f; self }
    /// No frame at all (the command box input).
    pub fn borderless(mut self) -> Self { self.borderless = true; self }
    pub fn id(mut self, id: Id) -> Self { self.id = Some(id); self }
    /// Padding in px (default 10 x 5, the app's `input`); a view's own CSS can ask for less.
    pub fn pad(mut self, x: i8, y: i8) -> Self { self.pad = (x, y); self }
    pub fn show(self, ui: &mut Ui) -> Response {
        let p = pal(ui.ctx());
        let font = if self.mono { theme::mono(self.font) } else { theme::font(self.font) };
        // In a wrapping row egui is told no size until the box is drawn, so it never wraps one: start a new line when a fixed-width box would
        // not fit (it ran out of the pane at narrow widths).
        if let Some(fw) = self.width { if ui.layout().is_horizontal() && ui.layout().main_wrap() && ui.max_rect().right() - ui.cursor().min.x < fw { ui.end_row(); } }
        let w = self.width.unwrap_or_else(|| ui.available_width());
        let id = self.id.unwrap_or_else(|| ui.next_auto_id());
        let focused = ui.memory(|m| m.has_focus(id));
        let hovered = ui.rect_contains_pointer(Rect::from_min_size(ui.cursor().min, vec2(w, 30.0)));
        let frame = if self.borderless { Frame::NONE } else {
            // the stroke is part of the frame from `begin`, which reserves its width: set only afterwards, the content would start 1px too far
            // left/up and the frame would be painted 1px outside the cursor (so it ended 1px short of a select of the same width)
            Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.ctl_line)).corner_radius(CornerRadius::same(px::R_INPUT)).inner_margin(Margin::symmetric(self.pad.0, self.pad.1))
        };
        let mut prep = frame.begin(ui);
        prep.content_ui.set_width((w - if self.borderless { 0.0 } else { 2.0 * self.pad.0 as f32 + 2.0 }).max(10.0));
        let mut edit = match self.multiline { Some(r) => TextEdit::multiline(self.text).desired_rows(r), None => TextEdit::singleline(self.text) }
            .id(id).frame(false).font(font.clone()).text_color(p.ink).hint_text(egui::RichText::new(crate::widgets::glyphs(self.hint)).font(font).color(p.muted.gamma_multiply(0.8))).desired_width(f32::INFINITY);
        if self.multiline.is_some() { edit = edit.margin(Margin::ZERO); } else { let m = if self.borderless { 0 } else { ((self.font * 1.5 - self.font * 1.21) / 2.0).round() as i8 }; edit = edit.margin(Margin::symmetric(0, m)); } // `font: inherit` gives inputs a 1.5 line: 21px + 10 padding + 2 border = 33px
        let resp = prep.content_ui.add(edit);
        let rect = prep.frame.widget_rect(prep.content_ui.min_rect());
        if !self.borderless {
            let focused = focused || resp.has_focus();
            let border = if focused || hovered || resp.hovered() { p.accent } else { p.ctl_line };
            prep.frame = prep.frame.stroke(Stroke::new(1.0_f32, border));
            if focused { ui.painter().rect_stroke(rect.expand(3.0), CornerRadius::same(px::R_INPUT + 3), Stroke::new(3.0_f32, p.focus_ring()), StrokeKind::Inside); }
        }
        let _ = prep.end(ui);
        resp
    }
}

/// `select` / `.dd`: a button showing the current option with a chevron, opening a list of options.
/// `options` are labels; `selected` is the index. Returns true when the user picked a different one.
/// ```ignore
/// if dropdown(ui, "enzyme-set", &mut self.set, &["Commercial", "All", "Unique cutters"]) { ... }
/// ```
pub fn dropdown(ui: &mut Ui, id_source: impl std::hash::Hash, selected: &mut usize, options: &[&str]) -> bool { dropdown_w(ui, id_source, selected, options, None) }
pub fn dropdown_w(ui: &mut Ui, id_source: impl std::hash::Hash, selected: &mut usize, options: &[&str], width: Option<f32>) -> bool { dropdown_sz(ui, id_source, selected, options, width, 14.0) }
/// `dropdown_w` with the button's font size (`.dd-btn` is `font: inherit`, so inside a 12px label it is 12px).
pub fn dropdown_sz(ui: &mut Ui, id_source: impl std::hash::Hash, selected: &mut usize, options: &[&str], width: Option<f32>, fs: f32) -> bool { dropdown_szh(ui, id_source, selected, options, width, fs, fs * 1.5 + 10.0 + 2.0) }
/// `dropdown_w` with an explicit height (the Cell Counter's picture-bar select is `height: 30px`).
pub fn dropdown_wh(ui: &mut Ui, id_source: impl std::hash::Hash, selected: &mut usize, options: &[&str], width: Option<f32>, height: f32) -> bool { dropdown_szh(ui, id_source, selected, options, width, 14.0, height) }
pub fn dropdown_szh(ui: &mut Ui, id_source: impl std::hash::Hash, selected: &mut usize, options: &[&str], width: Option<f32>, fs: f32, height: f32) -> bool {
    let p = pal(ui.ctx());
    let id = ui.make_persistent_id(id_source);
    let label = options.get(*selected).copied().unwrap_or("");
    let widest = options.iter().map(|o| text_galley(ui.painter(), o, theme::font(fs), p.ink).size().x).fold(0.0, f32::max);
    let w = width.unwrap_or_else(|| (widest + 12.0 + 10.0 + 10.0 + 11.0 + 2.0).min(ui.available_width()));
    let (rect, resp) = ui.allocate_exact_size(vec2(w, height), Sense::click());
    let open = Popup::is_id_open(ui.ctx(), id);
    if ui.is_rect_visible(rect) {
        if open || resp.has_focus() { ui.painter().rect_stroke(rect.expand(3.0), CornerRadius::same(px::R_INPUT + 3), Stroke::new(3.0_f32, p.focus_ring()), StrokeKind::Inside); }
        let border = if open || resp.hovered() || resp.has_focus() { p.accent } else { p.ctl_line };
        ui.painter().rect(rect, CornerRadius::same(px::R_INPUT), p.panel, Stroke::new(1.0_f32, border), StrokeKind::Inside);
        let g = ellipsis(ui.painter(), label, theme::font(fs), if label.is_empty() { p.muted } else { p.ink }, w - 12.0 - 10.0 - 11.0 - 10.0 - 2.0);
        put(ui.painter(), rect.min.x + 13.0, rect.center().y, g);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.max.x - 10.0 - 5.5, rect.center().y), vec2(11.0, 11.0)), Icon::ChevronDown, p.muted);
    }
    dropdown_list(&resp, id, selected, options)
}

/// The `.dd-menu` on its own, for a caller that draws its own button (the Gel Image bar's borderless 28px `.gi-sel`): the same list,
/// the same width, height, placement and rows as [`dropdown_szh`]. `resp` is the button, which must be `Sense::click()`.
/// Returns true when the user picked a different option.
pub fn dropdown_list(resp: &Response, id: Id, selected: &mut usize, options: &[&str]) -> bool {
    // A view that measures its own layout first draws everything twice: once in a disabled, invisible Ui off screen, then for real.
    // A popup is a layer of its own, so it would not notice and would paint a second, stray list at the corner of the window with the
    // same widget ids as the real one ("First use of widget ID ..." over the Gel Image bar). A list that is not there to be used is
    // not shown at all -- which is also what `.dd-btn:disabled` wants.
    if !resp.enabled() { return false }
    let p = pal(&resp.ctx);
    harness_open(&resp.ctx, id);
    let open = Popup::is_id_open(&resp.ctx, id);
    let m = Menu::plan(widest_option(&resp.ctx.layer_painter(resp.layer_id), options), options.len(), resp.rect, resp.ctx.content_rect());
    // `Popup::menu` toggles itself on a click of `resp`; toggling here too (or forcing `.open(..)`) opens and shuts it in one go.
    let mut changed = false;
    let frame = Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(px::R_DROPDOWN_MENU)).inner_margin(Margin::same(dd::PAD as i8)).shadow(theme::shadow_dropdown());
    let align = m.align();
    Popup::menu(resp).id(id).frame(frame).width(m.w).align(align).align_alternatives(std::slice::from_ref(&align)).gap(dd::OFFSET)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.set_width(m.w - 2.0 * dd::PAD);
            let mut rows = |ui: &mut Ui, changed: &mut bool| {
                for (i, o) in options.iter().enumerate() {
                    let r = dd_option(ui, o, i == *selected);
                    // `scrollIntoView({ block: 'nearest' })` on the row the list opens on
                    if i == *selected && m.scrolls && !open { r.scroll_to_me(Some(egui::Align::Center)); }
                    if r.clicked() { if i != *selected { *selected = i; *changed = true; } Popup::close_id(ui.ctx(), id); }
                }
            };
            if m.scrolls {
                let area = egui::ScrollArea::vertical().id_salt((id, "dd-rows")).max_height(m.body_h).min_scrolled_height(m.body_h).auto_shrink([false, true]);
                super::scroll_with(ui, area, |ui| rows(ui, &mut changed));
            } else { rows(ui, &mut changed) }
        });
    changed
}

/// `CLONEBIO_OPEN_DROPDOWN=n` opens the nth dropdown of the frame (counting from 0, in the order they are drawn), so the screenshot
/// harness can take a picture of an open list. Does nothing in the app: the harness is a feature of its own, never shipped.
#[cfg(feature = "screenshots")]
fn harness_open(ctx: &egui::Context, id: egui::Id) {
    use std::cell::Cell;
    thread_local! { static SEEN: Cell<(u64, usize)> = const { Cell::new((u64::MAX, 0)) }; }
    let Some(want) = std::env::var("CLONEBIO_OPEN_DROPDOWN").ok().and_then(|v| v.parse::<usize>().ok()) else { return };
    let pass = ctx.cumulative_pass_nr();
    let n = SEEN.with(|s| { let (p, n) = s.get(); let n = if p == pass { n } else { 0 }; s.set((pass, n + 1)); n });
    if n == want { Popup::open_id(ctx, id); }
}
#[cfg(not(feature = "screenshots"))]
fn harness_open(_: &egui::Context, _: egui::Id) {}

/// `CLONEBIO_OPEN_CTXMENU=n` does the same for the nth menu of the frame, right-click ([`ctx_menu`]) or button ([`button_menu`]).
#[cfg(feature = "screenshots")]
fn harness_open_ctx(resp: &Response, at_pointer: bool) {
    use std::cell::Cell;
    thread_local! { static SEEN: Cell<(u64, usize)> = const { Cell::new((u64::MAX, 0)) }; }
    let Some(want) = std::env::var("CLONEBIO_OPEN_CTXMENU").ok().and_then(|v| v.parse::<usize>().ok()) else { return };
    let pass = resp.ctx.cumulative_pass_nr();
    let n = SEEN.with(|s| { let (p, n) = s.get(); let n = if p == pass { n } else { 0 }; s.set((pass, n + 1)); n });
    if n != want { return }
    let id = Popup::default_response_id(resp);
    if at_pointer { #[allow(deprecated)] resp.ctx.memory_mut(|m| m.open_popup_at(id, resp.rect.left_bottom())); } else { Popup::open_id(&resp.ctx, id); }
}
#[cfg(not(feature = "screenshots"))]
fn harness_open_ctx(_: &Response, _: bool) {}

/// `.dd-menu` / `.dd-opt` of app.css, in px.
mod dd {
    /// `.dd-menu { padding: 5px }`
    pub const PAD: f32 = 5.0;
    /// `.dd-opt { padding: 7px 10px }` — the side half
    pub const ROW_PAD: f32 = 10.0;
    /// `.dd-tick { width: 14px }`, then `.dd-opt { gap: 8px }`
    pub const TICK: f32 = 14.0;
    pub const GAP: f32 = 8.0;
    /// `.dd-menu { font-size: 13px }`
    pub const FONT: f32 = 13.0;
    /// dropdown.js: `Math.max(120, Math.min(340, room))`, and 12px kept clear of the window edge
    pub const MAX_H: f32 = 340.0;
    pub const MIN_H: f32 = 120.0;
    pub const EDGE: f32 = 12.0;
    /// dropdown.js puts the list 6px below the button (or above it)
    pub const OFFSET: f32 = 6.0;
    /// `.dd-opt`: 13px text on a 1.5 line, 7px above and below
    pub fn row_h() -> f32 { FONT * 1.5 + 14.0 }
    /// Where a row's label starts, measured from the row's left edge
    pub fn text_x() -> f32 { ROW_PAD + TICK + GAP }
}

/// How big the list under a dropdown button is and which way it opens, worked out the way dropdown.js does it: as wide as its widest
/// option but never narrower than the button, at most 340px tall with its own scrollbar, below the button unless it fits better above.
pub(crate) struct Menu { pub w: f32, pub body_h: f32, pub scrolls: bool, pub up: bool }
impl Menu {
    /// The geometry on its own, so it can be checked without a window: `widest` is the widest option drawn semibold.
    pub fn plan(widest: f32, n: usize, button: Rect, screen: Rect) -> Menu {
        let (below, above) = (screen.max.y - button.max.y - dd::EDGE, button.min.y - screen.min.y - dd::EDGE);
        let natural = n as f32 * dd::row_h() + 2.0 * dd::PAD;
        let up = natural > below && above > below;
        let max_h = (if up { above } else { below }).clamp(dd::MIN_H, dd::MAX_H);
        let scrolls = natural > max_h;
        let bar = if scrolls { px::SCROLLBAR } else { 0.0 };
        let w = (widest + dd::text_x() + dd::ROW_PAD + 2.0 * dd::PAD + bar).max(button.width()).min(screen.width() - 2.0 * dd::EDGE);
        Menu { w, body_h: (max_h - 2.0 * dd::PAD).max(dd::row_h()), scrolls, up }
    }
    pub fn align(&self) -> RectAlign { if self.up { RectAlign::TOP_START } else { RectAlign::BOTTOM_START } }
}
/// The widest option as a row draws it. The ticked one is semibold, so measure them all that way or the bold one overflows.
fn widest_option(painter: &egui::Painter, options: &[&str]) -> f32 {
    let p = pal(painter.ctx());
    options.iter().map(|o| text_galley(painter, o, theme::semibold(dd::FONT), p.ink).size().x).fold(0.0, f32::max)
}

/// One `.dd-opt` row: tick column, label; the selected one is semibold with a tick; hover = accent 28%. The label is cut with an
/// ellipsis if it still does not fit — on a narrow window the list is held inside the window rather than running off the side.
fn dd_option(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), dd::row_h()), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(8), p.accent_a(28.0)); }
        if selected { ui.painter().text(pos2(rect.min.x + dd::ROW_PAD + dd::TICK / 2.0, rect.center().y), egui::Align2::CENTER_CENTER, "✓", theme::font(12.0), p.accent_strong); }
        let font = if selected { theme::semibold(dd::FONT) } else { theme::font(dd::FONT) };
        let g = ellipsis(ui.painter(), text, font, p.ink, (rect.width() - dd::text_x() - dd::ROW_PAD).max(8.0));
        put(ui.painter(), rect.min.x + dd::text_x(), rect.center().y, g);
    }
    resp
}

/// The frame of a right-click menu (`.ctx-menu`): panel, `--ctl-line` border, radius 10, padding 5, soft shadow. [`ctx_menu`] and
/// [`button_menu`] already use it; take it when you have to drive a `Popup` yourself.
pub fn menu_frame(ui: &Ui) -> Frame { menu_frame_from_ctx(ui.ctx()) }
/// Attach a right-click menu to `resp`. Fill it with [`ctx_item`] and [`ctx_sep`]; call `ui.close()` happens automatically on a click.
/// ```ignore
/// ctx_menu(&row, |ui| { if ctx_item(ui, "Rename…", "", true) { ... } ctx_sep(ui); if ctx_item(ui, "Save", "⌘ ⌥ S", true) { ... } });
/// ```
pub fn ctx_menu(resp: &Response, add: impl FnOnce(&mut Ui)) {
    if !resp.enabled() { return }
    let frame = menu_frame_from_ctx(&resp.ctx);
    // `.ctx-menu { min-width: 220px }`, but the items are what decide: a menu holding "Mutagenesis primers for selection…" needs ~250px,
    // and at a flat 220 its label ran out of the box. Each item says how much room it wants ([`ctx_item`]); this picks it up from the
    // frame before (the one frame a fresh menu is 220 wide goes by before anyone sees it).
    harness_open_ctx(resp, true);
    let rows = menu_width(&resp.ctx, Popup::default_response_id(resp));
    Popup::context_menu(resp).frame(frame).width(rows + 2.0 * MENU_PAD).close_behavior(PopupCloseBehavior::CloseOnClick)
        .show(|ui| { ui.spacing_mut().item_spacing = vec2(0.0, 0.0); ui.set_width(rows); add(ui) });
}
/// A menu dropped from a button the caller drew, in the same `.ctx-menu` look and width as [`ctx_menu`] (which is for right-clicks).
/// Fill it with [`ctx_item`] and [`ctx_sep`].
pub fn button_menu(resp: &Response, add: impl FnOnce(&mut Ui)) {
    if !resp.enabled() { return }
    harness_open_ctx(resp, false);
    let frame = menu_frame_from_ctx(&resp.ctx);
    let rows = menu_width(&resp.ctx, Popup::default_response_id(resp));
    Popup::menu(resp).frame(frame).width(rows + 2.0 * MENU_PAD).gap(6.0).close_behavior(PopupCloseBehavior::CloseOnClick)
        .show(|ui| { ui.spacing_mut().item_spacing = vec2(0.0, 0.0); ui.set_width(rows); add(ui) });
}
/// `.ctx-menu { padding: 5px }`
const MENU_PAD: f32 = 5.0;
/// How wide the rows of the menu with this popup id asked to be last frame, inside its padding; at least `.ctx-menu`'s 220px
/// border-box minimum, at most the window less 12px each side. Resets the tally for this frame.
fn menu_width(ctx: &egui::Context, popup: Id) -> f32 {
    let key = Id::new(("ctx-menu-width", popup));
    let w = ctx.data_mut(|d| { let w = d.get_temp::<f32>(key); d.remove::<f32>(key); w }).unwrap_or(0.0);
    w.max(220.0 - 2.0 * MENU_PAD).min(ctx.content_rect().width() - 24.0 - 2.0 * MENU_PAD)
}
/// An item telling the menu around it how wide a row it would like.
fn want_width(ui: &Ui, w: f32) {
    let key = Id::new(("ctx-menu-width", ui.layer_id().id));
    ui.ctx().data_mut(|d| { let cur = d.get_temp::<f32>(key).unwrap_or(0.0); d.insert_temp(key, cur.max(w)); });
}
fn menu_frame_from_ctx(ctx: &egui::Context) -> Frame {
    let p = pal(ctx);
    Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.ctl_line)).corner_radius(CornerRadius::same(px::R_MENU)).inner_margin(Margin::same(5)).shadow(theme::shadow_menu())
}
/// `.ctx-item`: label on the left, shortcut hint on the right, `gap: 24px` between them. Returns true when clicked (and enabled).
/// Tells the menu around it how wide it needs to be, and cuts its label with an ellipsis rather than writing over the hint if the menu
/// it ends up in is narrower than that.
pub fn ctx_item(ui: &mut Ui, label: &str, hint: &str, enabled: bool) -> bool {
    let p = pal(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0 * 1.5 + 12.0), if enabled { Sense::click() } else { Sense::hover() });
    let col = if enabled { p.ink } else { p.muted.gamma_multiply(0.55) };
    let hint_g = (!hint.is_empty()).then(|| text_galley(ui.painter(), hint, theme::font(11.0), p.muted));
    let hint_w = hint_g.as_ref().map_or(0.0, |g| g.size().x + 24.0);
    want_width(ui, 10.0 + text_galley(ui.painter(), label, theme::font(13.0), col).size().x + hint_w + 10.0);
    if ui.is_rect_visible(rect) {
        if resp.hovered() && enabled { ui.painter().rect_filled(rect, CornerRadius::same(6), p.accent_a(28.0)); }
        let g = ellipsis(ui.painter(), label, theme::font(13.0), col, (rect.width() - 20.0 - hint_w).max(8.0));
        put(ui.painter(), rect.min.x + 10.0, rect.center().y, g);
        if let Some(g) = hint_g { put(ui.painter(), rect.max.x - 10.0 - g.size().x, rect.center().y, g); }
    }
    if resp.has_focus() { focus_ring(ui, rect, 6, 0.0); }
    resp.clicked() && enabled
}
/// `.ctx-sep`
pub fn ctx_sep(ui: &mut Ui) {
    let p = pal(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 11.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_min_size(rect.min + vec2(4.0, 5.0), vec2(rect.width() - 8.0, 1.0)), 0.0, p.line);
}

/// A tooltip like the app's `title=` ones but in the app colours (panel, line border, 12px text). Prefer `resp.on_hover_text`, which the
/// theme already styles; use this when you need to put a short body of text with a keyboard hint.
pub fn tooltip(resp: Response, text: &str) -> Response { resp.on_hover_text(text) }

/// Color for a disabled label.
pub fn disabled_color(c: Color32) -> Color32 { c.gamma_multiply(0.5) }

#[cfg(test)]
mod dropdown_geometry {
    use super::*;
    const SCREEN: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1280.0, 850.0) };
    fn button(x: f32, y: f32, w: f32) -> Rect { Rect::from_min_size(pos2(x, y), vec2(w, 33.0)) }

    #[test]
    fn a_list_is_as_wide_as_its_widest_option_and_never_narrower_than_its_button() {
        // the row the text sits in: 10px of padding, the 14px tick column, an 8px gap, the text, 10px of padding, and the menu's own 5+5
        let m = Menu::plan(300.0, 4, button(100.0, 100.0, 180.0), SCREEN);
        assert_eq!(m.w, 300.0 + dd::text_x() + dd::ROW_PAD + 2.0 * dd::PAD);
        assert!(m.w > 180.0, "wider than the button, so no option is cut off");
        let narrow = Menu::plan(40.0, 4, button(100.0, 100.0, 320.0), SCREEN);
        assert_eq!(narrow.w, 320.0, "`min-width: <button>` of dropdown.js: never narrower than what opened it");
    }

    #[test]
    fn a_list_wider_than_the_window_is_held_inside_it() {
        let m = Menu::plan(2000.0, 3, button(10.0, 100.0, 180.0), SCREEN);
        assert_eq!(m.w, 1280.0 - 2.0 * dd::EDGE, "12px clear of each edge; the rows then ellipsis");
    }

    #[test]
    fn a_long_list_stops_at_340px_and_takes_a_scrollbar() {
        let m = Menu::plan(120.0, 18, button(100.0, 60.0, 180.0), SCREEN);
        assert!(m.scrolls);
        assert_eq!(m.body_h, dd::MAX_H - 2.0 * dd::PAD, "`Math.min(340, room)` of dropdown.js");
        assert!(!m.up, "there is room below for 340px");
        assert_eq!(m.w, 120.0 + dd::text_x() + dd::ROW_PAD + 2.0 * dd::PAD + px::SCROLLBAR, "the bar sits beside the rows");
        let short = Menu::plan(120.0, 4, button(100.0, 60.0, 180.0), SCREEN);
        assert!(!short.scrolls && short.w < m.w, "a list that fits needs no bar and no room for one");
    }

    #[test]
    fn a_list_with_no_room_below_opens_upwards() {
        // 8 rows is 278px; a button 100px from the bottom has nowhere to put it, but 700px above
        let m = Menu::plan(120.0, 8, button(100.0, 717.0, 180.0), SCREEN);
        assert!(m.up && m.align() == RectAlign::TOP_START);
        assert!(!m.scrolls, "it fits above, so it is not cut down");
        // the same list in the middle of the window stays below
        assert!(!Menu::plan(120.0, 8, button(100.0, 300.0, 180.0), SCREEN).up);
    }

    #[test]
    fn a_list_squeezed_both_ways_still_shows_at_least_a_few_rows() {
        let tiny = Rect { min: pos2(0.0, 0.0), max: pos2(600.0, 200.0) };
        let m = Menu::plan(120.0, 18, button(10.0, 90.0, 180.0), tiny);
        assert!(m.scrolls && m.body_h >= dd::MIN_H - 2.0 * dd::PAD, "`Math.max(120, ...)`: never a sliver");
    }

    #[test]
    fn a_row_is_a_13px_line_with_7px_above_and_below() {
        assert_eq!(dd::row_h(), 13.0 * 1.5 + 14.0);
        assert_eq!(dd::text_x(), 32.0, "10px padding + a 14px tick column + an 8px gap");
    }
}
