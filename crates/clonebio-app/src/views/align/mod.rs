//! The alignment group: the Alignment tab (pairwise, multiple and reads-as-lines, plus the BAM mode), the Sanger reads tab, the trace
//! viewer and the BAM view. Ports of `app/js/views/{alignment-tab,sanger-tab,trace-view,bam-view}.js` and `main:app/css/align-extra.css`.
//!
//! * `alignment`: [`alignment::AlignmentTab`] (registered for `ViewKind::Align`)
//! * `trace`:     [`trace::TraceView`] (registered for `ViewKind::Trace`; opened with a trace by [`trace::TraceView::new`])
//! * `sanger`:    [`sanger::SangerTab`] (the app has no `ViewKind` for it yet; build it with `SangerTab::new()`)
//! * `bam`:       [`bam::BamView`] (shown inside the alignment tab; reading runs on a background thread through `clonebio_net::bam::work`)
//!
//! Logic (model) and drawing are kept apart in each file so the model can be tested without a window.
use crate::{theme::{self, pal, Palette}, widgets};
use clonebio_core::scene::{Cmd, Item, Scene};
use eframe::egui::{self, pos2, text::{LayoutJob, TextFormat}, vec2, Align2, Color32, CornerRadius, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui};
use std::sync::{Arc, Mutex};

pub mod alignment;
pub mod bam;
pub mod demo;
pub mod plasmidcheck;
pub mod sanger;
pub mod trace;

use crate::{state::AppCtx, view::ViewKind};

/// Plug the views of this group into the app.
pub fn register(ctx: &mut AppCtx) {
    ctx.register_view(ViewKind::Align, |_| Box::new(alignment::AlignmentTab::new()));
    ctx.register_view(ViewKind::Sanger, |_| Box::new(sanger::SangerTab::new()));
    ctx.register_view(ViewKind::Bam, |_| Box::new(alignment::AlignmentTab::new()));
    ctx.register_view(ViewKind::Trace, |_| Box::new(trace::TraceView::empty()));
}

// ---------------------------------------------------------------- numbers and text

/// `1234` -> `"1,234"` (`CloneBio.numfmt.format`).
pub fn n(v: usize) -> String { crate::fmt_int(v) }
/// Same for a signed count.
pub fn ni(v: i64) -> String { if v < 0 { format!("-{}", crate::fmt_int((-v) as usize)) } else { crate::fmt_int(v as usize) } }
/// `Math.round(x * 10) / 10` printed like JS (no trailing zero).
pub fn round1(x: f64) -> String { clonebio_core::numfmt::js_num((x * 10.0).round() / 10.0) }
/// `x.toFixed(d)`.
pub fn fixed(x: f64, d: usize) -> String { clonebio_core::numfmt::to_fixed(x, d) }
/// `"1 base"`, `"2 bases"`.
pub fn plural(count: usize, one: &str, many: &str) -> String { format!("{} {}", n(count), if count == 1 { one } else { many }) }

// ---------------------------------------------------------------- drawing helpers

/// One styled span of a paragraph.
#[derive(Clone)]
pub struct Span { pub text: String, pub bold: bool, pub mono: bool, pub color: Option<Color32> }
impl Span {
    pub fn t(s: impl Into<String>) -> Span { Span { text: s.into(), bold: false, mono: false, color: None } }
    pub fn b(s: impl Into<String>) -> Span { Span { text: s.into(), bold: true, mono: false, color: None } }
    pub fn m(s: impl Into<String>) -> Span { Span { text: s.into(), bold: false, mono: true, color: None } }
    pub fn col(mut self, c: Color32) -> Span { self.color = Some(c); self }
}

/// A wrapped paragraph of mixed spans at `size` px with line height `lh` px, in colour `color`. Returns the rect used.
pub fn rich(ui: &mut Ui, spans: &[Span], size: f32, lh: f32, color: Color32) -> Rect {
    let mut job = LayoutJob::default();
    for s in spans {
        let font = if s.mono { theme::mono(size - 1.0) } else if s.bold { theme::semibold(size) } else { theme::font(size) };
        job.append(&s.text, 0.0, TextFormat { font_id: font, color: s.color.unwrap_or(color), line_height: Some(lh), ..Default::default() });
    }
    job.wrap.max_width = ui.available_width();
    let g = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
    ui.painter().galley(rect.min, g, Color32::PLACEHOLDER);
    rect
}
/// A plain paragraph.
pub fn para(ui: &mut Ui, text: &str, size: f32, lh: f32, color: Color32) -> Rect { rich(ui, &[Span::t(text)], size, lh, color) }
/// Semibold heading line (`h3`).
pub fn heading(ui: &mut Ui, text: &str, size: f32) -> Rect {
    let p = pal(ui.ctx());
    rich(ui, &[Span::b(text)], size, size * 1.3, p.ink)
}

/// `.al-note`: a soft accent box with text (align-extra.css).
pub fn note_box(ui: &mut Ui, text: &str) {
    let p = pal(ui.ctx());
    let w = ui.available_width();
    let g = widgets::wrapped(ui.painter(), text, theme::font(12.5), p.ink, w - 24.0, 12.5 * 1.5);
    let (rect, _) = ui.allocate_exact_size(vec2(w, g.size().y + 16.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(8), p.accent_on_panel(14.0));
    ui.painter().galley(rect.min + vec2(12.0, 8.0), g, Color32::PLACEHOLDER);
    ui.add_space(10.0);
}
/// `.al-banner.error`.
pub fn error_banner(ui: &mut Ui, text: &str) {
    let p = pal(ui.ctx());
    let w = ui.available_width();
    let g = widgets::wrapped(ui.painter(), text, theme::font(14.0), p.error, w - 28.0, 21.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, g.size().y + 24.0), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(10), theme::mix(p.error, 10.0, p.panel), Stroke::new(1.0_f32, theme::mix(p.error, 60.0, Color32::TRANSPARENT)), StrokeKind::Inside);
    ui.painter().galley(rect.min + vec2(14.0, 12.0), g, Color32::PLACEHOLDER);
}
/// A small pill with a border (`.al-tag`, `.al-pill`).
pub fn pill(painter: &egui::Painter, p: &Palette, pos: egui::Pos2, text: &str, fill: Option<Color32>) -> f32 {
    let g = painter.layout_no_wrap(text.to_owned(), theme::font(11.0), p.ink);
    let r = Rect::from_min_size(pos, vec2(g.size().x + 16.0, 18.0));
    painter.rect(r, CornerRadius::same(255), fill.unwrap_or(Color32::TRANSPARENT), Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
    painter.galley(pos2(r.min.x + 8.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    r.width()
}

/// A numeric text field (`input.wb-search[type=number]`): shows `value` and returns `Some(new)` when it parses and changed.
pub fn num_field(ui: &mut Ui, id: egui::Id, value: f64, width: f32) -> Option<f64> {
    let key = id.with("txt");
    let mut text: String = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or_else(|| clonebio_core::numfmt::js_num(value));
    let r = widgets::TextInput::new(&mut text).width(width).id(id).show(ui);
    let mut out = None;
    if r.changed() {
        let v = clonebio_core::numfmt::num(&text);
        if v.is_finite() && v != value { out = Some(v); }
    }
    if r.has_focus() { ui.data_mut(|d| d.insert_temp(key, text)); } else { ui.data_mut(|d| d.remove_temp::<String>(key)); }
    out
}

/// A table of text cells with the header, rows that only get laid out when visible, and a click per row. Returns the row clicked.
/// `max_h` makes it scroll inside a bordered box (`.al-tablewrap`), otherwise it is as tall as its rows.
pub fn data_table(ui: &mut Ui, id: &str, widths: &[f32], headers: &[&str], rows: &[Vec<String>], max_h: Option<f32>, selected: Option<usize>) -> Option<usize> {
    let p = pal(ui.ctx());
    let mut clicked = None;
    let w = ui.available_width();
    let outer_top = ui.cursor().min;
    let mut inner = |ui: &mut Ui| {
        // A CSS table has no gap between its rows; egui's item spacing made each row 8px taller than the estimate below and clipped the last one.
        ui.spacing_mut().item_spacing.y = 0.0;
        widgets::table_header(ui, widths, headers);
        let clip = ui.clip_rect();
        for (i, r) in rows.iter().enumerate() {
            let h = 13.0 * 1.5 + 10.0 + 1.0;
            let y = ui.cursor().min.y;
            if y + h < clip.min.y - 2.0 || y > clip.max.y + 2.0 { ui.allocate_space(vec2(ui.available_width(), h)); continue; }
            let cells: Vec<&str> = r.iter().map(|s| s.as_str()).collect();
            if widgets::table_row(ui, widths, selected == Some(i), &cells).clicked() { clicked = Some(i); }
        }
    };
    match max_h {
        Some(h) => {
            let est = (rows.len() as f32 * 30.5 + 32.5 + 2.0).min(h);
            let (rect, _) = ui.allocate_exact_size(vec2(w, est), Sense::hover());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            widgets::scroll_area(&mut child, id, true, false, |ui| inner(ui));
            widgets::bordered(ui, rect, 12, Color32::TRANSPARENT, p.line);
        }
        None => {
            inner(ui);
            let used = Rect::from_min_max(outer_top, pos2(outer_top.x + w, ui.cursor().min.y));
            widgets::bordered(ui, used, 12, Color32::TRANSPARENT, p.line);
        }
    }
    clicked
}

/// `label` over a control, the way `.cl-grid label` and `.al-score label` stack them (12px muted label, 4px gap).
pub fn labelled<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(egui::RichText::new(label).font(theme::font(12.0)).color(p.muted));
        add(ui)
    }).inner
}

// ---------------------------------------------------------------- scenes (tree and logo figures)

/// `#rgb` / `#rrggbb`; anything else (`none`, a name) is transparent.
pub fn hex_colour(s: Option<&str>) -> Color32 {
    let Some(s) = s else { return Color32::TRANSPARENT };
    let h = s.trim_start_matches('#');
    let v = |i: usize, w: usize| u8::from_str_radix(&h[i..i + w], 16).ok();
    if !s.starts_with('#') { return Color32::TRANSPARENT; }
    match h.len() {
        6 => match (v(0, 2), v(2, 2), v(4, 2)) { (Some(r), Some(g), Some(b)) => Color32::from_rgb(r, g, b), _ => Color32::TRANSPARENT },
        3 => match (v(0, 1), v(1, 1), v(2, 1)) { (Some(r), Some(g), Some(b)) => Color32::from_rgb(r * 17, g * 17, b * 17), _ => Color32::TRANSPARENT },
        _ => Color32::TRANSPARENT,
    }
}

/// Draw a figure scene (the tree and the logo) at its own size on a white card (`.al-figure`: white, 8px padding, 6px radius).
pub fn paint_scene(ui: &mut Ui, scene: &Scene) -> Response {
    let (outer, resp) = ui.allocate_exact_size(vec2(ui.available_width(), scene.height as f32 + 16.0), Sense::hover());
    ui.painter().rect_filled(outer, CornerRadius::same(6), Color32::WHITE);
    let origin = outer.min + vec2(8.0, 8.0);
    let painter = ui.painter().with_clip_rect(outer.intersect(ui.clip_rect()));
    let pt = |x: f64, y: f64| origin + vec2(x as f32, y as f32);
    for item in &scene.items {
        match item {
            Item::Rect(r) => {
                let rect = Rect::from_min_size(pt(r.x, r.y), vec2(r.w as f32, r.h as f32));
                let a = r.opacity.unwrap_or(1.0) as f32;
                if let Some(f) = r.fill.as_deref() { painter.rect_filled(rect, CornerRadius::same(r.rx.unwrap_or(0.0) as u8), hex_colour(Some(f)).gamma_multiply(a)); }
                if let Some(s) = r.stroke.as_deref() { painter.rect_stroke(rect, CornerRadius::same(r.rx.unwrap_or(0.0) as u8), Stroke::new(r.sw.unwrap_or(1.0) as f32, hex_colour(Some(s))), StrokeKind::Middle); }
            }
            Item::Line(l) => {
                painter.line_segment([pt(l.x1, l.y1), pt(l.x2, l.y2)], Stroke::new(l.sw.unwrap_or(1.0) as f32, hex_colour(l.stroke.as_deref()).gamma_multiply(l.opacity.unwrap_or(1.0) as f32)));
            }
            Item::Circle(c) => {
                if let Some(f) = c.fill.as_deref() { painter.circle_filled(pt(c.cx, c.cy), c.r as f32, hex_colour(Some(f))); }
                if let Some(s) = c.stroke.as_deref() { painter.circle_stroke(pt(c.cx, c.cy), c.r as f32, Stroke::new(c.sw.unwrap_or(1.0) as f32, hex_colour(Some(s)))); }
            }
            Item::Path(d) => {
                let mut pts: Vec<egui::Pos2> = vec![];
                let mut closed = false;
                for c in &d.d {
                    match *c {
                        Cmd::M(x, y) | Cmd::L(x, y) => pts.push(pt(x, y)),
                        Cmd::C(x1, y1, x2, y2, x, y) => {
                            let a = *pts.last().unwrap_or(&pt(x1, y1));
                            let (b, c2, e) = (pt(x1, y1), pt(x2, y2), pt(x, y));
                            for k in 1..=8 { let t = k as f32 / 8.0; let u = 1.0 - t; pts.push((a.to_vec2() * (u * u * u) + b.to_vec2() * (3.0 * u * u * t) + c2.to_vec2() * (3.0 * u * t * t) + e.to_vec2() * (t * t * t)).to_pos2()); }
                        }
                        Cmd::Z => closed = true,
                    }
                }
                if pts.len() >= 2 {
                    let fill = d.fill.as_deref().map(|f| hex_colour(Some(f))).unwrap_or(Color32::TRANSPARENT);
                    let stroke = d.stroke.as_deref().map(|s| Stroke::new(d.sw.unwrap_or(1.0) as f32, hex_colour(Some(s)))).unwrap_or(Stroke::NONE);
                    painter.add(Shape::Path(egui::epaint::PathShape { points: pts, closed, fill, stroke: stroke.into() }));
                }
            }
            Item::Text(t) => {
                let size = t.size.unwrap_or(12.0) as f32;
                let font = if t.font.as_deref() == Some("mono") { theme::mono(size) } else if t.bold == Some(true) { theme::semibold(size) } else { theme::font(size) };
                let color = hex_colour(t.fill.as_deref().or(Some("#000000"))).gamma_multiply(t.opacity.unwrap_or(1.0) as f32);
                let g = painter.layout_no_wrap(t.s.clone(), font, color);
                let (w, h) = (g.size().x, g.size().y);
                let sx = t.sx.unwrap_or(1.0) as f32;
                let dx = match t.anchor.as_deref() { Some("middle") => -w * sx / 2.0, Some("end") => -w * sx, _ => 0.0 };
                let anchor = pt(t.x, t.y);
                // SVG places text by its baseline: lift by about 0.8 of the line height
                let pos = anchor + vec2(dx, -h * 0.8);
                let mut ts = egui::epaint::TextShape::new(pos, g, color);
                if let Some(rot) = t.rotate { ts = ts.with_angle_and_anchor((rot as f32).to_radians(), Align2::LEFT_TOP); }
                painter.add(ts);
            }
        }
    }
    resp
}

// ---------------------------------------------------------------- the traces other tabs can see

/// A trace open in a trace tab, as the Sanger tab needs it: the trace, its name, and the window of bases to trust (shared with the
/// trace tab; the JS `trimState`).
#[derive(Clone)]
pub struct OpenTrace {
    pub id: u64,
    pub name: String,
    pub trace: Arc<clonebio_core::trace_qc::Trace>,
    pub window: Arc<Mutex<Option<(f64, f64)>>>,
}

static OPEN_TRACES: Mutex<Vec<OpenTrace>> = Mutex::new(Vec::new());

/// Called by a trace tab when it is made.
pub fn publish_trace(t: OpenTrace) {
    let mut l = OPEN_TRACES.lock().unwrap();
    l.retain(|x| x.id != t.id);
    l.push(t);
}
/// Called by a trace tab when it goes away.
pub fn withdraw_trace(id: u64) { OPEN_TRACES.lock().unwrap().retain(|x| x.id != id); }
/// Every trace open in a trace tab, oldest first (the JS `getTraces`).
pub fn open_traces() -> Vec<OpenTrace> { OPEN_TRACES.lock().unwrap().clone() }

/// `abif::Trace` (the file reader's) as `trace_qc::Trace` (what the quality code reads).
pub fn qc_trace(t: &clonebio_core::abif::Trace) -> clonebio_core::trace_qc::Trace {
    use clonebio_core::trace_qc::{Trace, Traces};
    let ch = |k: &str| t.traces.get(k).map(|s| s.numbers().into_iter().map(|v| v as f64).collect()).unwrap_or_default();
    Trace {
        bases: t.bases.clone(),
        quality: t.quality.iter().map(|&q| q as f64).collect(),
        peaks: t.peaks.iter().map(|&q| q as f64).collect(),
        traces: Traces { a: ch("A"), c: ch("C"), g: ch("G"), t: ch("T") },
        length: Some(t.length as f64),
    }
}

/// The documents open in other tabs (`getSequences`): tab id, name and the document.
pub fn open_sequences(ctx: &AppCtx) -> Vec<(u64, String, clonebio_core::formats::Doc)> {
    ctx.tabs.iter().filter_map(|t| t.view.as_ref().and_then(|v| v.doc()).map(|d| (t.id, d.name.clone(), d.clone()))).collect()
}

/// A request a view makes of the app glue (file dialogs and saving are built later; the views only ask).
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Show a file picker and hand the bytes to the view (`add_sequence_files`, `add_trace_files`).
    ImportFiles,
    /// Show a BAM file picker and call `open_bam_path`.
    ChooseBam,
    /// Show a FASTQ picker and call `Fastq::open_path`.
    ChooseFastq,
    /// Save bytes as `name.ext` (the JS `saveFile(name, bytes, ext)`).
    Save { name: String, bytes: Vec<u8>, ext: String },
    /// Open a document as a new sequence tab.
    OpenDoc(clonebio_core::formats::Doc),
    /// "Show under <reference>": the reads of an alignment on the sequence tab with this id.
    ShowOnReference { tab: u64, reads: Vec<(String, String)> },
    /// "Compare with a sequence…" of a trace: the Alignment tool opens with the called bases ready to be aligned against a sequence.
    CompareWith { name: String, seq: String },
}

// ---------------------------------------------------------------- slider (`input[type=range]`)

/// The range input of `app.css`: a 4px track (`--ctl-line`), a 16px accent thumb with a 2px panel ring. Returns true when the value changed.
pub fn slider(ui: &mut Ui, value: &mut f32, min: f32, max: f32, step: f32, width: f32) -> Response {
    let p = pal(ui.ctx());
    let (rect, mut resp) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let span = (width - 16.0).max(1.0);
    if resp.dragged() || resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let t = ((pt.x - rect.min.x - 8.0) / span).clamp(0.0, 1.0);
            let v = (min + t * (max - min)) / step;
            let v = v.round() * step;
            let v = v.clamp(min, max);
            if (v - *value).abs() > f32::EPSILON { *value = v; resp.mark_changed(); }
        }
    }
    let y = rect.center().y;
    ui.painter().rect_filled(Rect::from_min_max(pos2(rect.min.x, y - 2.0), pos2(rect.max.x, y + 2.0)), CornerRadius::same(2), p.ctl_line);
    let x = rect.min.x + 8.0 + (*value - min) / (max - min).max(f32::EPSILON) * span;
    ui.painter().circle_filled(pos2(x, y), 9.0, p.ctl_line);
    ui.painter().circle_filled(pos2(x, y), 8.0, p.panel);
    ui.painter().circle_filled(pos2(x, y), 6.0, p.accent);
    resp
}

// ---------------------------------------------------------------- frames

/// `.al-item`: a bordered row (10px radius, 8px 10px padding). `on` tints it with the accent; `reference` adds the 3px accent bar.
pub fn item_frame<R>(ui: &mut Ui, on: bool, reference: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    let (fill, stroke) = if on { (theme::mix(p.accent, 10.0, p.bg), theme::mix(p.accent, 65.0, Color32::TRANSPARENT)) } else { (p.bg, p.line) };
    let out = egui::Frame::NONE.fill(fill).stroke(Stroke::new(1.0_f32, stroke)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| { ui.set_width(ui.available_width()); add(ui) });
    if reference {
        let r = out.response.rect;
        ui.painter().rect_filled(Rect::from_min_max(pos2(r.min.x + 1.0, r.min.y + 5.0), pos2(r.min.x + 4.0, r.max.y - 5.0)), CornerRadius::same(2), p.accent);
    }
    out.inner
}

/// `.cl-product`: a card (14px radius, 14px 16px padding, panel background, line border).
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui.ctx());
    egui::Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| { ui.set_width(ui.available_width()); ui.spacing_mut().item_spacing.y = 10.0; add(ui) }).inner
}
