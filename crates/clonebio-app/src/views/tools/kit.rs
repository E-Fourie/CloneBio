//! Drawing helpers shared by the tools views: the paragraph, heading, form-field, card, chip, note and table shapes of `views.css`
//! (`.cl-*`, `.pp-*`, `.bl-*`, `.wb-table`). Everything is painted to the CSS numbers (px = points).
use crate::theme::{self, mix, pal, px, Palette};
use crate::widgets::{self, Btn, TextInput};
use clonebio_core::formats::Doc;
use eframe::egui::{self, pos2, text::{LayoutJob, TextFormat}, vec2, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, Response, Sense, Stroke, StrokeKind, Ui};

// ---------------------------------------------------------------- document conversions (the core uses three shapes)

pub fn to_value(d: &Doc) -> serde_json::Value { serde_json::to_value(d).unwrap_or(serde_json::Value::Null) }
pub fn to_document(d: &Doc) -> clonebio_core::edit::Document { serde_json::from_value(to_value(d)).unwrap_or_default() }
pub fn from_value(v: serde_json::Value) -> Option<Doc> { serde_json::from_value(v).ok() }

/// `1234567` -> `"1,234,567"` (`CloneBio.numfmt.format` for whole numbers).
pub fn num(n: impl Into<f64>) -> String {
    let n: f64 = n.into();
    if !n.is_finite() { return "–".into(); }
    let neg = n < 0.0;
    let s = format!("{:.0}", n.abs());
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { out.push(','); } out.push(c); }
    if neg { format!("-{out}") } else { out }
}
/// `numfmt.format(n, { maximumFractionDigits: d, minimumFractionDigits: d })`; a dash when not finite.
pub fn fixed(n: f64, d: usize) -> String {
    if !n.is_finite() { return "–".into(); }
    let s = format!("{:.*}", d, n.abs());
    let (int, frac) = match s.split_once('.') { Some((a, b)) => (a.to_string(), Some(b.to_string())), None => (s.clone(), None) };
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() { if i > 0 && (int.len() - i) % 3 == 0 { out.push(','); } out.push(c); }
    if let Some(f) = frac { out.push('.'); out.push_str(&f); }
    if n < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') { format!("-{out}") } else { out }
}
/// `"12.3 °C"` or an em dash.
pub fn deg(v: f64) -> String { if v.is_finite() { format!("{v:.1} °C") } else { "—".into() } }
pub fn parse_f(s: &str) -> Option<f64> { let t = s.trim().replace(',', ""); if t.is_empty() { None } else { t.parse::<f64>().ok().filter(|v| v.is_finite()) } }
pub fn plural(n: usize, one: &str, many: &str) -> String { format!("{n} {}", if n == 1 { one } else { many }) }

// ---------------------------------------------------------------- text

/// Wrapped text, `line` px tall rows, allocated to the available width.
pub fn para(ui: &mut Ui, text: &str, font: FontId, color: Color32, line: f32) -> Response {
    let w = ui.available_width();
    let g = widgets::wrapped(ui.painter(), text, font, color, w, line);
    let (rect, resp) = ui.allocate_exact_size(vec2(w.min(g.size().x.max(1.0)).max(1.0), g.size().y), Sense::hover());
    ui.painter().galley(rect.min, g, Color32::PLACEHOLDER);
    resp
}
/// Rich runs `(text, bold)` in one wrapped paragraph.
pub fn runs(ui: &mut Ui, parts: &[(&str, bool)], size: f32, color: Color32, line: f32) {
    let w = ui.available_width();
    let mut job = LayoutJob::default();
    job.wrap.max_width = w;
    for (t, b) in parts {
        job.append(&widgets::glyphs(t), 0.0, TextFormat { font_id: if *b { theme::semibold(size) } else { theme::font(size) }, color, line_height: Some(line), ..Default::default() });
    }
    let g = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(g.size().max(vec2(1.0, 1.0)), Sense::hover());
    ui.painter().galley(rect.min, g, Color32::PLACEHOLDER);
}
/// `.cl-help` / `.cl-note`: muted 13px, line height 1.5.
pub fn help(ui: &mut Ui, text: &str) { let p = pal(ui.ctx()); para(ui, text, theme::font(13.0), p.muted, 19.5); }
/// `.pp-hint`: muted 12px, margin 6px 0.
pub fn hint(ui: &mut Ui, text: &str) { let p = pal(ui.ctx()); ui.add_space(6.0); para(ui, text, theme::font(12.0), p.muted, 18.0); ui.add_space(6.0); }
/// `.bl-error` / `.wb-flag`: the error colour.
pub fn error(ui: &mut Ui, text: &str) { let p = pal(ui.ctx()); para(ui, text, theme::font(14.0), p.error, 21.0); }
/// Body text, 13px.
pub fn body(ui: &mut Ui, text: &str) { let p = pal(ui.ctx()); para(ui, text, theme::font(13.0), p.ink, 19.5); }
/// `h2`: `size` px, weight 600.
pub fn h2(ui: &mut Ui, text: &str, size: f32) { let p = pal(ui.ctx()); para(ui, text, theme::semibold(size), p.ink, size * 1.3); }
/// `h3` with the CSS top margin.
pub fn h3(ui: &mut Ui, text: &str, size: f32, top: f32, bottom: f32) { let p = pal(ui.ctx()); ui.add_space(top); para(ui, text, theme::semibold(size), p.ink, size * 1.3); ui.add_space(bottom); }
/// Monospace wrapped text (breaks anywhere), with the first `tail` characters dimmed (`.pp-tail`, opacity .55).
pub fn seq_text(ui: &mut Ui, seq: &str, tail: usize, size: f32, color: Option<Color32>) {
    let p = pal(ui.ctx());
    let col = color.unwrap_or(p.ink);
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    job.wrap.break_anywhere = true;
    let tail = tail.min(seq.chars().count());
    let head: String = seq.chars().take(tail).collect();
    let rest: String = seq.chars().skip(tail).collect();
    if !head.is_empty() { job.append(&head, 0.0, TextFormat { font_id: theme::mono(size), color: col.gamma_multiply(0.55), line_height: Some(size * 1.5), ..Default::default() }); }
    job.append(&rest, 0.0, TextFormat { font_id: theme::mono(size), color: col, line_height: Some(size * 1.5), ..Default::default() });
    let g = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(g.size().max(vec2(1.0, 1.0)), Sense::hover());
    ui.painter().galley(rect.min, g, Color32::PLACEHOLDER);
}

// ---------------------------------------------------------------- containers

/// `.cl-card` / `.pp-card` family: bordered, rounded, filled box.
pub fn boxed<R>(ui: &mut Ui, fill: Color32, radius: u8, pad: Margin, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    Frame::NONE.fill(fill).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(radius)).inner_margin(pad).show(ui, |ui| { ui.set_width(ui.available_width()); add(ui) }).inner
}
/// `.cl-card`: panel fill, radius 14, padding 16px 18px.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R { let p = pal(ui.ctx()); boxed(ui, p.panel, 14, Margin::symmetric(18, 16), add) }
/// `.cl-product`: a result card (panel fill, radius 14, padding 14px 16px, gap 10).
pub fn product<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    ui.add_space(12.0);
    let r = boxed(ui, p.panel, 14, Margin::symmetric(16, 14), |ui| { ui.spacing_mut().item_spacing.y = 10.0; add(ui) });
    ui.add_space(12.0);
    r
}
/// A `ul`: a bullet in a gutter `indent` wide, the text hanging beside it (wrapped lines line up with the first), no space between items.
pub fn bullets(ui: &mut Ui, list: &[String], font: FontId, color: Color32, line: f32, indent: f32) {
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
    for t in list {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (r, _) = ui.allocate_exact_size(vec2(indent, line), Sense::hover());
            ui.painter().text(r.min + vec2(0.0, line / 2.0), egui::Align2::LEFT_CENTER, "•", font.clone(), color);
            para(ui, t, font.clone(), color, line);
        });
    }
    ui.spacing_mut().item_spacing.y = gap;
}
/// `.cl-notes`: the accent-tinted bullet list.
pub fn notes(ui: &mut Ui, list: &[String]) {
    if list.is_empty() { return; }
    let p = pal(ui.ctx());
    ui.add_space(10.0);
    Frame::NONE.fill(mix(p.accent, 12.0, Color32::TRANSPARENT)).corner_radius(CornerRadius::same(10)).inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 10 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        bullets(ui, list, theme::font(13.0), p.ink, 19.5, 18.0);
    });
    ui.add_space(10.0);
}
/// A coloured warning list (`ul.pp-warn`: error colour, 12px, bullets).
pub fn warn_list(ui: &mut Ui, list: &[String]) {
    let p = pal(ui.ctx());
    ui.add_space(6.0);
    bullets(ui, list, theme::font(12.0), p.error, 18.0, 14.0);
    ui.add_space(6.0);
}

/// One `.pp-stat`: label over bold value, bordered panel tile. Returns after laying out a grid of them.
pub fn stat_grid(ui: &mut Ui, items: &[(String, String)]) {
    let p = pal(ui.ctx());
    ui.add_space(12.0);
    let avail = ui.available_width().min(860.0);
    let gap = 8.0;
    let cols = (((avail + gap) / (260.0 + gap)).floor() as usize).max(1);
    let w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
    for row in items.chunks(cols) {
        // the cards of a row are stretched to the tallest; the two rows inside each card share the extra height (`display: grid` on `.pp-stat`)
        let inner = w - 26.0;
        let vh: Vec<f32> = row.iter().map(|(_, v)| widgets::wrapped(ui.painter(), v, theme::semibold(13.0), p.ink, inner, 19.5).size().y).collect();
        let tallest = vh.iter().cloned().fold(0.0, f32::max);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for ((k, v), h) in row.iter().zip(&vh) {
                ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
                    Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(inner);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        para(ui, k, theme::font(12.0), p.muted, 18.0);
                        ui.add_space((tallest - h) / 2.0);
                        para(ui, v, theme::semibold(13.0), p.ink, 19.5);
                        ui.add_space((tallest - h) / 2.0);
                    });
                });
            }
        });
        ui.add_space(gap);
    }
}

/// A small outlined pill (`.pp-chips span`, `.cl-chip-tag`): 11.5px text, optional dashed border, optional warning tint.
pub fn pill(ui: &mut Ui, text: &str, tone: Tone) -> Response {
    let p = pal(ui.ctx());
    let g = widgets::text_galley(ui.painter(), text, theme::font(11.5), match tone { Tone::Primer => p.primer, Tone::Muted => p.muted, _ => p.ink });
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 11.5 * 1.5 + 2.0 + 2.0), Sense::hover());
    let (fill, border) = match tone {
        Tone::Warn => (Color32::from_rgba_unmultiplied(228, 190, 98, 64), Color32::from_rgba_unmultiplied(228, 190, 98, 153)),
        Tone::Primer => (p.panel, mix(p.primer, 50.0, p.line)),
        _ => (p.panel, p.line),
    };
    ui.painter().rect(rect, CornerRadius::same(255), fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
    resp
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone { Plain, Muted, Primer, Warn }

// ---------------------------------------------------------------- fields and grids

/// `label` over a control: 12px muted text, 4px gap (`.cl-grid label`, `.pp-field`).
pub fn labeled<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        para(ui, label, theme::font(12.0), p.muted, 18.0);
        add(ui)
    }).inner
}
/// A text field (`input.wb-search`), full width of its cell. Returns true when the text changed.
pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str) -> bool { TextInput::new(text).hint(hint).font_size(12.0).width(ui.available_width()).show(ui).changed() }
pub fn mono_field(ui: &mut Ui, text: &mut String, hint: &str) -> bool { TextInput::new(text).hint(hint).mono().width(ui.available_width()).show(ui).changed() }
/// A field of fixed width.
pub fn field_w(ui: &mut Ui, text: &mut String, hint: &str, w: f32) -> bool {
    TextInput::new(text).hint(hint).width(w).show(ui).changed()
}

/// A select over `(value, label)` pairs, bound to a string value. True when it changed.
pub fn select(ui: &mut Ui, id: impl std::hash::Hash, value: &mut String, options: &[(String, String)]) -> bool { select_sz(ui, id, value, options, 12.0) }
/// `select` with the font size the surrounding label gives the `.dd-btn` (12 in `.cl-grid label`, 13 in `.cl-pane label`).
pub fn select_sz(ui: &mut Ui, id: impl std::hash::Hash, value: &mut String, options: &[(String, String)], fs: f32) -> bool {
    let mut idx = options.iter().position(|o| &o.0 == value).unwrap_or(0);
    let labels: Vec<&str> = options.iter().map(|o| o.1.as_str()).collect();
    let w = ui.available_width();
    if labels.is_empty() { let mut i = 0; widgets::dropdown_sz(ui, id, &mut i, &["(none)"], Some(w), fs); return false; }
    let changed = widgets::dropdown_sz(ui, id, &mut idx, &labels, Some(w), fs);
    if changed { *value = options[idx].0.clone(); }
    changed
}
pub fn opts(list: &[(&str, &str)]) -> Vec<(String, String)> { list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }

/// Lay out `items` in rows of `cols` equal cells (`cl-grid`): each item draws itself into its cell.
/// Empty tracks collapse (`repeat(auto-fit, minmax(min, 1fr))`), so two items in a wide grid share the width.
pub fn grid_rows<T>(ui: &mut Ui, min: f32, gx: f32, gy: f32, items: &mut [T], draw: impl FnMut(&mut Ui, &mut T)) { grid_rows_d(ui, min, gx, gy, items, true, draw) }
/// The `auto-fill` variant: empty tracks keep their width (`.pp-cards`).
pub fn grid_rows_fill<T>(ui: &mut Ui, min: f32, gx: f32, gy: f32, items: &mut [T], draw: impl FnMut(&mut Ui, &mut T)) { grid_rows_d(ui, min, gx, gy, items, false, draw) }
fn grid_rows_d<T>(ui: &mut Ui, min: f32, gx: f32, gy: f32, items: &mut [T], fit: bool, mut draw: impl FnMut(&mut Ui, &mut T)) {
    let avail = ui.available_width();
    let mut cols = (((avail + gx) / (min + gx)).floor() as usize).max(1);
    if fit { cols = cols.min(items.len().max(1)); }
    let w = (avail - gx * (cols as f32 - 1.0)) / cols as f32;
    let n = items.len();
    let mut i = 0;
    while i < n {
        let end = (i + cols).min(n);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gx;
            for it in &mut items[i..end] {
                ui.allocate_ui_with_layout(vec2(w, 0.0), Layout::top_down(Align::Min), |ui| { ui.set_width(w); draw(ui, it); });
            }
        });
        ui.add_space(gy);
        i = end;
    }
}
pub fn cols_for(avail: f32, min: f32, gap: f32) -> usize { (((avail + gap) / (min + gap)).floor() as usize).max(1) }

/// A row of buttons with 10px gaps (`.cl-actions`), wrapping.
pub fn actions<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(14.0);
    let r = ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(10.0, 8.0); add(ui) }).inner;
    ui.add_space(2.0);
    r
}
pub fn primary_btn(ui: &mut Ui, text: &str) -> bool { Btn::new(text).primary().size(14.0, 18.0, 8.0).show(ui).clicked() }
pub fn btn(ui: &mut Ui, text: &str) -> bool { Btn::new(text).show(ui).clicked() }
pub fn small_btn(ui: &mut Ui, text: &str) -> bool { Btn::new(text).small().show(ui).clicked() }

/// A thin rule.
pub fn rule(ui: &mut Ui) { let p = pal(ui.ctx()); widgets::hairline(ui, p.line); }

// ---------------------------------------------------------------- tables

#[derive(Clone, Debug, PartialEq)]
pub enum CellKind { Text, Mono, Bold, Muted, Accent, Flag, Check(bool), Radio(bool), Button(Vec<String>), Sign(Color32) }
#[derive(Clone, Debug)]
pub struct Cell { pub text: String, pub kind: CellKind }
impl Cell {
    pub fn t(s: impl Into<String>) -> Cell { Cell { text: s.into(), kind: CellKind::Text } }
    pub fn mono(s: impl Into<String>) -> Cell { Cell { text: s.into(), kind: CellKind::Mono } }
    pub fn bold(s: impl Into<String>) -> Cell { Cell { text: s.into(), kind: CellKind::Bold } }
    pub fn muted(s: impl Into<String>) -> Cell { Cell { text: s.into(), kind: CellKind::Muted } }
    pub fn accent(s: impl Into<String>) -> Cell { Cell { text: s.into(), kind: CellKind::Accent } }
    pub fn flag(s: impl Into<String>) -> Cell { Cell { text: s.into(), kind: CellKind::Flag } }
    pub fn check(on: bool) -> Cell { Cell { text: String::new(), kind: CellKind::Check(on) } }
    pub fn radio(on: bool) -> Cell { Cell { text: String::new(), kind: CellKind::Radio(on) } }
    pub fn buttons(b: &[&str]) -> Cell { Cell { text: String::new(), kind: CellKind::Button(b.iter().map(|s| s.to_string()).collect()) } }
    pub fn sign(text: impl Into<String>, c: Color32) -> Cell { Cell { text: text.into(), kind: CellKind::Sign(c) } }
}
impl From<&str> for Cell { fn from(s: &str) -> Cell { Cell::t(s) } }
impl From<String> for Cell { fn from(s: String) -> Cell { Cell::t(s) } }

/// What the user did in a table: `(row, column, button index)` of the clicked interactive cell.
pub type Hit = Option<(usize, usize, usize)>;

fn cell_font(k: &CellKind) -> FontId {
    match k { CellKind::Mono => theme::mono(12.0), CellKind::Bold => theme::semibold(13.0), _ => theme::font(13.0) }
}
fn cell_color(p: &Palette, k: &CellKind) -> Color32 {
    match k { CellKind::Muted => p.muted, CellKind::Accent => p.accent_strong, CellKind::Flag => p.error, CellKind::Sign(c) => *c, _ => p.ink }
}

/// `.wb-table`: header row (muted, 600, bottom line), body rows with 5px 10px cells and bottom lines, hover tint. `max_col` limits
/// a column's natural width so long text wraps. Returns the interactive cell that was clicked.
pub fn table(ui: &mut Ui, id: impl std::hash::Hash, headers: &[&str], rows: &[Vec<Cell>], max_col: f32) -> Hit { table_d(ui, id, headers, rows, max_col, &[]) }

/// A block shown under a table row: `(heading, preformatted text)` pairs (the BLAST alignments).
pub type Detail = Vec<(String, String)>;
/// Clicking a row with no interactive cell hit reports `(row, usize::MAX, 0)`. `details[i]`, when present, opens under row `i`.
pub fn table_d(ui: &mut Ui, id: impl std::hash::Hash, headers: &[&str], rows: &[Vec<Cell>], max_col: f32, details: &[Option<Detail>]) -> Hit {
    table_x(ui, id, headers, rows, max_col, details, true)
}
fn table_x(ui: &mut Ui, id: impl std::hash::Hash, headers: &[&str], rows: &[Vec<Cell>], max_col: f32, details: &[Option<Detail>], last_line: bool) -> Hit {
    let p = pal(ui.ctx());
    let id = ui.make_persistent_id(id);
    let avail = ui.available_width();
    let ncol = headers.len();
    // natural widths
    let mut nat = vec![0.0f32; ncol];
    for (c, h) in headers.iter().enumerate() { nat[c] = widgets::text_galley(ui.painter(), h, theme::semibold(13.0), p.muted).size().x + 20.0; }
    for r in rows {
        for (c, cell) in r.iter().enumerate().take(ncol) {
            let w = match &cell.kind {
                CellKind::Check(_) | CellKind::Radio(_) => 17.0 + 20.0,
                CellKind::Button(b) => b.iter().map(|s| widgets::text_galley(ui.painter(), s, theme::font(12.0), p.ink).size().x + 18.0 + 4.0).sum::<f32>() + 20.0,
                k => { let first = cell.text.lines().next().unwrap_or(""); widgets::text_galley(ui.painter(), first, cell_font(k), p.ink).size().x + 20.0 }
            };
            nat[c] = nat[c].max(w);
        }
    }
    for w in nat.iter_mut() { *w = w.min(max_col.max(60.0)); }
    let total: f32 = nat.iter().sum();
    // short columns keep their natural width (a number never wraps mid-digit, a header is never cut); wide ones give way down to 140px, and
    // what still does not fit scrolls sideways
    let widths: Vec<f32> = if total <= avail { let extra = (avail - total) / ncol.max(1) as f32; nat.iter().map(|w| w + extra).collect() } else {
        let fixed: f32 = nat.iter().filter(|w| **w <= 140.0).sum();
        let soft: f32 = nat.iter().filter(|w| **w > 140.0).sum();
        let k = ((avail - fixed) / soft.max(1.0)).clamp(0.0, 1.0);
        nat.iter().map(|w| if *w > 140.0 { (w * k).max(140.0) } else { *w }).collect()
    };
    let need: f32 = widths.iter().sum();
    if need > avail + 0.5 {
        // wider than the page: the table keeps its column widths and slides sideways (wheel, trackpad, or the thumb under it); egui's
        // own horizontal scroll bar sticks to the bottom of the window when its table is long, so the offset and thumb are done here
        let off_id = id.with("hoff");
        let mut off: f32 = ui.data(|d| d.get_temp(off_id)).unwrap_or(0.0);
        off = off.clamp(0.0, need - avail);
        let start = ui.cursor().min;
        let clip = egui::Rect::from_min_size(start, vec2(avail, 100000.0)).intersect(ui.clip_rect());
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(start - vec2(off, 0.0), vec2(need, 100000.0))).layout(Layout::top_down(Align::Min)));
        child.set_clip_rect(clip);
        let hit = table_body(&mut child, id, headers, rows, details, last_line, &widths, need);
        let h = child.min_rect().height();
        let view = egui::Rect::from_min_size(start, vec2(avail, h + 9.0));
        ui.allocate_rect(view, Sense::hover());
        let hov = ui.rect_contains_pointer(view);
        if hov { let d = ui.input(|i| if i.smooth_scroll_delta.x != 0.0 { i.smooth_scroll_delta.x } else if i.modifiers.shift { i.smooth_scroll_delta.y } else { 0.0 }); if d != 0.0 { off = (off - d).clamp(0.0, need - avail); } }
        let tw = (avail * avail / need).max(30.0);
        let tx = view.min.x + off / (need - avail) * (avail - tw);
        let thumb = egui::Rect::from_min_size(pos2(tx, view.max.y - 7.0), vec2(tw, 5.0));
        let r = ui.interact(thumb.expand2(vec2(0.0, 3.0)), id.with("hthumb"), Sense::drag());
        if r.dragged() { off = (off + r.drag_delta().x * (need - avail) / (avail - tw).max(1.0)).clamp(0.0, need - avail); }
        ui.painter().rect_filled(thumb, CornerRadius::same(3), theme::scroll_thumb(p, r.hovered() || r.dragged()));
        ui.data_mut(|d| d.insert_temp(off_id, off));
        return hit;
    }
    table_body(ui, id, headers, rows, details, last_line, &widths, avail)
}
fn table_body(ui: &mut Ui, id: egui::Id, headers: &[&str], rows: &[Vec<Cell>], details: &[Option<Detail>], last_line: bool, widths: &[f32], avail: f32) -> Hit {
    let p = pal(ui.ctx());
    let ncol = headers.len();
    let mut hit: Hit = None;
    // rows touch: the table's own lines separate them, whatever spacing the page around it uses
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
    // header
    let (hr, _) = ui.allocate_exact_size(vec2(avail, 13.0 * 1.5 + 12.0 + 1.0), Sense::hover());
    ui.painter().line_segment([pos2(hr.min.x, hr.max.y - 0.5), pos2(hr.max.x, hr.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
    let mut x = hr.min.x;
    for (c, h) in headers.iter().enumerate() {
        let g = widgets::ellipsis(ui.painter(), h, theme::semibold(13.0), p.muted, widths[c] - 20.0);
        ui.painter().galley(pos2(x + 10.0, hr.center().y - g.size().y / 2.0 - 0.5), g, Color32::PLACEHOLDER);
        x += widths[c];
    }
    for (ri, r) in rows.iter().enumerate() {
        // row height from wrapped cells
        let mut galleys = Vec::new();
        let mut h: f32 = 19.5;
        for (c, cell) in r.iter().enumerate().take(ncol) {
            let g = match &cell.kind {
                CellKind::Check(_) | CellKind::Radio(_) | CellKind::Button(_) => None,
                k => {
                    let mut job = LayoutJob::default();
                    job.wrap.max_width = widths[c] - 20.0;
                    job.wrap.break_anywhere = matches!(k, CellKind::Mono);
                    job.append(&widgets::glyphs(&cell.text), 0.0, TextFormat { font_id: cell_font(k), color: cell_color(p, k), line_height: Some(19.5), ..Default::default() });
                    Some(ui.painter().layout_job(job))
                }
            };
            if let Some(g) = &g { h = h.max(g.size().y); }
            galleys.push(g);
        }
        let (rr, _) = ui.allocate_exact_size(vec2(avail, h + 10.0 + 1.0), Sense::hover());
        let resp = ui.interact(rr, id.with(("row", ri)), Sense::click());
        if resp.hovered() { ui.painter().rect_filled(rr, 0.0, p.row); }
        if resp.clicked() && hit.is_none() { hit = Some((ri, usize::MAX, 0)); }
        if last_line || ri + 1 < rows.len() || details.get(ri).is_some_and(|d| d.is_some()) { ui.painter().line_segment([pos2(rr.min.x, rr.max.y - 0.5), pos2(rr.max.x, rr.max.y - 0.5)], Stroke::new(1.0_f32, p.line)); }
        let mut x = rr.min.x;
        for (c, cell) in r.iter().enumerate().take(ncol) {
            let cx = x + 10.0;
            match &cell.kind {
                CellKind::Check(on) | CellKind::Radio(on) => {
                    let radio = matches!(cell.kind, CellKind::Radio(_));
                    let b = Rect::from_min_size(pos2(cx, rr.min.y + 5.0 + 1.0), vec2(17.0, 17.0));
                    let r_ = ui.interact(b, id.with((ri, c)), Sense::click());
                    let cr = CornerRadius::same(if radio { 255 } else { 5 });
                    let (fill, border) = if *on && !radio { (p.accent, p.accent) } else if *on { (p.panel, p.accent) } else { (p.panel, if r_.hovered() { p.accent } else { p.ctl_line }) };
                    ui.painter().rect(b, cr, fill, Stroke::new(1.5_f32, border), StrokeKind::Inside);
                    if *on {
                        if radio { ui.painter().circle_filled(b.center(), 4.5, p.accent); }
                        else { let m = b.center() + vec2(0.0, -0.5); crate::icons::round_polyline(ui.painter(), &[m + vec2(-3.4, 0.2), m + vec2(-1.0, 2.8), m + vec2(3.6, -2.8)], Stroke::new(2.0_f32, p.accent_ink)); }
                    }
                    if r_.clicked() { hit = Some((ri, c, 0)); }
                }
                CellKind::Button(labels) => {
                    let mut bx = cx;
                    for (bi, l) in labels.iter().enumerate() {
                        let g = widgets::text_galley(ui.painter(), l, theme::font(12.0), p.ink);
                        let br = Rect::from_min_size(pos2(bx, rr.min.y + 3.0), vec2(g.size().x + 18.0, 12.0 * 1.5 + 4.0 + 2.0));
                        let r_ = ui.interact(br, id.with((ri, c, bi)), Sense::click());
                        ui.painter().rect(br, CornerRadius::same(px::R_BUTTON), p.panel, Stroke::new(1.0_f32, if r_.hovered() { p.accent } else { p.line }), StrokeKind::Inside);
                        ui.painter().galley(br.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
                        if r_.clicked() { hit = Some((ri, c, bi)); }
                        bx += br.width() + 4.0;
                    }
                }
                _ => { if let Some(g) = galleys[c].take() { ui.painter().galley(pos2(cx, rr.min.y + 5.0), g, Color32::PLACEHOLDER); } }
            }
            x += widths[c];
        }
        if let Some(Some(d)) = details.get(ri) {
            let w = avail - 20.0;
            let mut gs = Vec::new();
            let mut hh = 8.0;
            for (head, pre) in d {
                let g1 = widgets::wrapped(ui.painter(), head, theme::font(12.0), p.muted, w, 18.0);
                let mut job = LayoutJob::default();
                job.wrap.max_width = w;
                job.append(pre, 0.0, TextFormat { font_id: theme::mono(12.0), color: p.ink, line_height: Some(16.2), ..Default::default() });
                let g2 = ui.painter().layout_job(job);
                hh += g1.size().y + g2.size().y + 14.0;
                gs.push((g1, g2));
            }
            let (dr, _) = ui.allocate_exact_size(vec2(avail, hh + 1.0), Sense::hover());
            ui.painter().line_segment([pos2(dr.min.x, dr.max.y - 0.5), pos2(dr.max.x, dr.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
            let mut y = dr.min.y + 5.0;
            for (g1, g2) in gs { let h1 = g1.size().y; let h2 = g2.size().y; ui.painter().galley(pos2(dr.min.x + 10.0, y), g1, Color32::PLACEHOLDER); y += h1 + 4.0; ui.painter().galley(pos2(dr.min.x + 10.0, y), g2, Color32::PLACEHOLDER); y += h2 + 10.0; }
        }
    }
    ui.spacing_mut().item_spacing.y = gap;
    hit
}

/// A table inside a rounded 1px border (`.cl-result .wb-table`).
pub fn framed_table(ui: &mut Ui, id: impl std::hash::Hash, headers: &[&str], rows: &[Vec<Cell>], max_col: f32) -> Hit {
    let p = pal(ui.ctx());
    let r = Frame::NONE.stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(12)).show(ui, |ui| { ui.set_width(ui.available_width() - 2.0); table_x(ui, id, headers, rows, max_col, &[], false) });
    r.inner
}

/// The title of a primer-style link (`.pp-link`): dotted underline text button. True when clicked.
pub fn link_text(ui: &mut Ui, text: &str, size: f32, bold: bool) -> Response {
    let p = pal(ui.ctx());
    let g = widgets::text_galley(ui.painter(), text, if bold { theme::bold(size) } else { theme::font(size) }, p.ink);
    let (rect, resp) = ui.allocate_exact_size(g.size() + vec2(0.0, 2.0), Sense::click());
    ui.painter().galley(rect.min, g, Color32::PLACEHOLDER);
    let y = rect.max.y - 1.0;
    if resp.hovered() { ui.painter().line_segment([pos2(rect.min.x, y), pos2(rect.max.x, y)], Stroke::new(1.0_f32, p.ink)); }
    else { let mut x = rect.min.x; while x < rect.max.x { ui.painter().line_segment([pos2(x, y), pos2((x + 1.0).min(rect.max.x), y)], Stroke::new(1.0_f32, p.ink.gamma_multiply(0.6))); x += 3.0; } }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn to_value_of<T: serde::Serialize>(v: &T) -> serde_json::Value { serde_json::to_value(v).unwrap_or(serde_json::Value::Null) }

/// `pre` text (`.pp-dna`): monospace, scrolls past `max_h`.
pub fn mono_block(ui: &mut Ui, text: &str, size: f32, max_h: f32) {
    let p = pal(ui.ctx());
    widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt(("mono", text.len())).max_height(max_h).auto_shrink([false, true]), |ui| {
        let mut job = LayoutJob::default();
        job.append(text, 0.0, TextFormat { font_id: theme::mono(size), color: p.ink, line_height: Some(size * 1.4), ..Default::default() });
        let g = ui.painter().layout_job(job);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
        ui.painter().galley(rect.min, g, Color32::PLACEHOLDER);
    });
}

/// Section label for the tools pages: paints the page background, returns the content rect.
pub fn page_bg(ui: &mut Ui) { let p = pal(ui.ctx()); ui.painter().rect_filled(ui.max_rect(), 0.0, p.bg); }

// ---------------------------------------------------------------- enzyme chips (`enzymeChipsHtml`)

/// The catalogue name of an enzyme typed in any case.
pub fn enzyme_lookup(name: &str) -> Option<String> {
    let l = name.to_lowercase();
    clonebio_core::enzymes::catalog().iter().find(|e| e.name.to_lowercase() == l).map(|e| e.name.clone())
}
/// Split typed text into known enzyme names (in catalogue spelling, no repeats) and unknown words.
pub fn enzyme_names(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut names, mut bad) = (Vec::<String>::new(), Vec::<String>::new());
    for w in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|w| !w.is_empty()) {
        match enzyme_lookup(w) { Some(n) => { if !names.contains(&n) { names.push(n); } } None => bad.push(w.to_string()) }
    }
    (names, bad)
}
/// Enzyme names as chips with an x, and a field to add more (Enter, space or comma adds). `value` holds the names separated by spaces.
/// True when the value changed.
pub fn enzyme_chips(ui: &mut Ui, id: impl std::hash::Hash, value: &mut String) -> bool {
    let key = ui.make_persistent_id(id);
    let mut changed = false;
    let (mut names, _) = enzyme_names(value);
    let mut buf: String = ui.memory_mut(|m| m.data.get_temp::<String>(key).unwrap_or_default());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let mut remove = None;
        for (i, n) in names.iter().enumerate() { let (_, x) = widgets::chip(ui, n, true, false); if x { remove = Some(i); } }
        if let Some(i) = remove { names.remove(i); changed = true; }
        let r = TextInput::new(&mut buf).hint(if names.is_empty() { "Type an enzyme" } else { "Add another" }).width(130.0).id(key.with("in")).show(ui);
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let commit = buf.ends_with(' ') || buf.ends_with(',') || enter || r.lost_focus();
        if commit && !buf.trim().is_empty() {
            let w = buf.trim().trim_end_matches(',').trim().to_string();
            if let Some(n) = enzyme_lookup(&w) { if !names.contains(&n) { names.push(n); changed = true; } buf.clear(); }
            else if buf.ends_with(' ') || buf.ends_with(',') { buf = w; }
        }
    });
    ui.memory_mut(|m| m.data.insert_temp(key, buf));
    if changed { *value = names.join(" "); }
    changed
}

// ---------------------------------------------------------------- plots

/// A bordered plot box (`.pp-svg`: panel fill, 1px line, radius 8) of the given viewBox, scaled to the available width (at most `max_w`).
/// Returns the rect and the scale from viewBox units to points.
pub fn plot_box(ui: &mut Ui, vw: f32, vh: f32, max_w: f32) -> (Rect, f32) {
    let p = pal(ui.ctx());
    let w = ui.available_width().min(max_w);
    let s = w / vw;
    let (rect, _) = ui.allocate_exact_size(vec2(w, vh * s), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(8), p.panel, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
    (rect, s)
}
/// Dashed line like `.pp-zero` (stroke `--map-line`, 3 3).
pub fn dashed(ui: &Ui, a: egui::Pos2, b: egui::Pos2, color: Color32, width: f32) {
    let d = b - a;
    let len = d.length();
    if len <= 0.0 { return; }
    let dir = d / len;
    let mut t = 0.0;
    while t < len { let e = (t + 3.0).min(len); ui.painter().line_segment([a + dir * t, a + dir * e], Stroke::new(width, color)); t += 6.0; }
}

pub fn btn_enabled(ui: &mut Ui, text: &str, on: bool) -> bool { Btn::new(text).enabled(on).show(ui).clicked() }
/// A rounded outline drawn dashed (`border-style: dashed`).
pub fn dashed_round(ui: &Ui, rect: Rect, color: Color32) {
    let r = rect.height() / 2.0;
    let mut pts = vec![];
    for (c, a0) in [(rect.right_top() + vec2(-r, r), -90.0f32), (rect.right_bottom() + vec2(-r, -r), 0.0), (rect.left_bottom() + vec2(r, -r), 90.0), (rect.left_top() + vec2(r, r), 180.0)] {
        for i in 0..=8 { let a = (a0 + 90.0 * i as f32 / 8.0).to_radians(); pts.push(c + vec2(a.cos(), a.sin()) * (r - 0.5)); }
    }
    pts.push(pts[0]);
    ui.painter().extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0_f32, color), 3.0, 3.0));
}
