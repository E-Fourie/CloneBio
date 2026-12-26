//! The BAM view: reads from a BAM file shown against a reference sequence. Coverage on top, then variant calls, the reference bases
//! (when zoomed in), and the reads stacked below with their differences coloured. Port of `main:app/js/views/bam-view.js` (+ `.bv-*` CSS).
//!
//! The reading runs on a background thread through `clonebio_net::bam::work` (the JS did it in a worker in the main process); the view
//! shows "Reading the BAM file…" until the answer arrives and ignores an answer that a newer reading has made out of date.
//! Differences are only coloured for bases of at least the chosen quality. Duplicate, secondary and supplementary reads are left out.
//! Positions are shown from 1.
use super::{data_table, fixed, n, ni, rich, Request, Span};
use crate::{theme::{self, pal}, widgets::{self, Btn}};
use clonebio_net::bam::{self, Analysis, Job, Options, Reference, SampledRead, Work};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, Ui};
use std::collections::BinaryHeap;
use std::cmp::Reverse;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

pub const RULER: f32 = 24.0;
pub const COVER: f32 = 72.0;
pub const VARS: f32 = 16.0;
pub const REFROW: f32 = 18.0;
pub const ROW: f32 = 7.0;
/// Every read is drawn up to this many; beyond it a fair sample is shown and the heading says so.
pub const MAX_DRAWN: usize = 150_000;
/// What counts as the consensus differing from the reference: most of the reads at a place agree on the change.
pub const CONSENSUS_FREQ: f64 = 0.5;
pub const CONSENSUS_READS: f64 = 3.0;
pub const CONSENSUS_DEPTH: f64 = 5.0;
/// How long a reading may take before it is stopped.
pub const READ_LIMIT: Duration = Duration::from_secs(120);

pub fn base_color(b: char) -> Color32 {
    match b { 'A' => Color32::from_rgb(0x5f, 0xb8, 0x78), 'C' => Color32::from_rgb(0x6c, 0x9b, 0xd8), 'G' => Color32::from_rgb(0xe0, 0xb0, 0x50), 'T' => Color32::from_rgb(0xe0, 0x7a, 0x73), _ => Color32::from_rgb(0x99, 0x99, 0x99) }
}

/// A BAM file that has been opened (its header read): what `bam.choose()` returns in the JS.
#[derive(Clone, Debug)]
pub struct BamFile { pub path: PathBuf, pub name: String, pub references: Vec<Reference> }

/// Read a BAM header on a background thread; poll the receiver. The error text is the message to show.
pub fn open_header(path: PathBuf) -> Receiver<Result<BamFile, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let r = match bam::work(&path, Job::Header, READ_LIMIT) {
            Ok(Work::Header(refs)) => Ok(BamFile { path: path.clone(), name, references: refs }),
            Ok(_) => Err("That BAM file could not be read.".to_string()),
            Err(e) => Err(e),
        };
        let _ = tx.send(r);
    });
    rx
}

/// The sequence the reads are shown against.
#[derive(Clone, Debug)]
pub struct RefDoc { pub name: String, pub seq: String }

/// A difference between the consensus of the reads and the reference, with neighbouring deleted bases joined into one.
#[derive(Clone, Debug, PartialEq)]
pub struct Region { pub kind: String, pub from: usize, pub to: usize, pub ref_: String, pub alt: String, pub count: i32, pub depth: i32, pub frequency: f64 }

/// The consensus differences as regions: neighbouring deleted bases are one deletion, and so on.
pub fn regions(a: &Analysis) -> Vec<Region> {
    let mut out: Vec<Region> = vec![];
    for v in &a.variants {
        let ref_ = v.ref_base.map(|c| c.to_string()).unwrap_or_default();
        if let Some(last) = out.last_mut() {
            if v.kind == "deletion" && last.kind == "deletion" && v.pos == last.to {
                last.to = v.pos + 1; last.count = last.count.min(v.count); last.depth = last.depth.max(v.depth); last.frequency = last.frequency.min(v.frequency);
                continue;
            }
        }
        out.push(Region { kind: v.kind.to_string(), from: v.pos, to: v.pos + 1, ref_, alt: v.alt.to_string(), count: v.count, depth: v.depth, frequency: v.frequency });
    }
    out
}
pub fn region_text(r: &Region) -> String {
    match r.kind.as_str() {
        "SNV" => format!("Substitution {} \u{2192} {}", r.ref_, r.alt),
        "deletion" => format!("Deletion of {} bp", n(r.to - r.from)),
        _ => format!("Insertion between {} and {}", n(r.from), n(r.from + 1)),
    }
}
pub fn region_place(r: &Region) -> String {
    if r.kind == "insertion" { format!("{}\u{2013}{}", n(r.from), n(r.from + 1)) }
    else if r.to - r.from > 1 { format!("{}\u{2013}{}", n(r.from + 1), n(r.to)) } else { n(r.from + 1) }
}

/// Each read goes in the first row where it does not touch the one before it. Returns the reads sorted left to right
/// (indices into `reads`), the row of each, and the number of rows. Two heaps keep this quick with many thousands of reads.
pub fn layout_rows(reads: &[SampledRead]) -> (Vec<usize>, Vec<usize>, usize) {
    let mut order: Vec<usize> = (0..reads.len()).collect();
    order.sort_by(|&a, &b| (reads[a].pos, reads[a].end).cmp(&(reads[b].pos, reads[b].end)));
    let mut busy: BinaryHeap<Reverse<(i64, usize)>> = BinaryHeap::new();
    let mut free: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
    let mut rows = 0usize;
    let mut row_of = vec![0usize; reads.len()];
    for &i in &order {
        let r = &reads[i];
        while let Some(&Reverse((end, row))) = busy.peek() {
            if end + 2 <= r.pos as i64 { busy.pop(); free.push(Reverse(row)); } else { break; }
        }
        let k = match free.pop() { Some(Reverse(k)) => k, None => { rows += 1; rows - 1 } };
        busy.push(Reverse((r.end, k)));
        row_of[i] = k;
    }
    (order, row_of, rows)
}

/// The reference of the BAM that suits the sequence best: same length, else same name, else the first.
pub fn pick_ref(refs: &[Reference], doc: &RefDoc) -> usize {
    refs.iter().position(|r| r.length as usize == doc.seq.len()).or_else(|| refs.iter().position(|r| r.name == doc.name)).unwrap_or(0)
}

/// Said about the consensus of all the reads at a place, not about one read.
pub fn info_text(a: &Analysis, doc: &RefDoc, regs: &[Region], p: Option<usize>) -> String {
    let Some(p) = p.filter(|&p| p < a.length) else { return String::new() };
    let base = doc.seq.chars().nth(p).map(|c| c.to_ascii_uppercase().to_string()).unwrap_or_default();
    let hit = regs.iter().find(|x| if x.kind == "insertion" { p == x.from || p + 1 == x.from } else { p >= x.from && p < x.to });
    let Some(r) = hit else { return format!("Position {} \u{b7} {} \u{b7} depth {} \u{b7} the consensus of the reads matches the reference here", n(p + 1), base, n(a.coverage.get(p).copied().unwrap_or(0).max(0) as usize)) };
    let share = format!("{} of {} reads ({}%)", r.count, r.depth, fixed(r.frequency * 100.0, 0));
    match r.kind.as_str() {
        "SNV" => format!("Substitution at {}: the reference has {}, the consensus has {} \u{b7} {}", n(r.from + 1), r.ref_, r.alt, share),
        "deletion" => format!("Deletion of {} bp ({}): the reference has these bases, the consensus does not \u{b7} {}", n(r.to - r.from), region_place(r), share),
        _ => format!("Insertion between {} and {}: the consensus has extra bases that the reference lacks \u{b7} {}", n(r.from), n(r.from + 1), share),
    }
}

/// The state of the view apart from drawing, so it can be tested.
pub struct BamModel {
    pub data: Option<Analysis>,
    pub regions: Vec<Region>,
    pub order: Vec<usize>,
    pub row_of: Vec<usize>,
    pub by_row: Vec<Vec<usize>>,
    pub row_count: usize,
    /// pixels per base
    pub px: f32,
    pub fit: f32,
    pub ref_index: usize,
    pub min_bq: f64,
    pub pinned: Option<usize>,
    pub show_all: bool,
    pub hover: Option<usize>,
    pub busy: bool,
    pub error: String,
    pub w: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub info: String,
}

impl Default for BamModel {
    fn default() -> Self {
        BamModel { data: None, regions: vec![], order: vec![], row_of: vec![], by_row: vec![], row_count: 0, px: 0.0, fit: 1.0, ref_index: 0, min_bq: 20.0, pinned: None, show_all: false, hover: None, busy: false, error: String::new(), w: 800.0, scroll_x: 0.0, scroll_y: 0.0, info: String::new() }
    }
}

impl BamModel {
    /// Take an analysis: lay out the rows, fit the whole reference in the width, go back to the left.
    pub fn set_data(&mut self, a: Analysis) {
        let (order, row_of, rows) = layout_rows(&a.sample);
        let mut by_row = vec![vec![]; rows];
        for &i in &order { by_row[row_of[i]].push(i); }
        self.regions = regions(&a);
        self.fit = ((self.w - 2.0) / a.length.max(1) as f32).max(0.05);
        self.px = self.fit;
        self.order = order; self.row_of = row_of; self.by_row = by_row; self.row_count = rows;
        self.data = Some(a);
        self.scroll_x = 0.0; self.scroll_y = 0.0;
    }
    pub fn len(&self) -> usize { self.data.as_ref().map_or(1, |d| d.length) }
    pub fn content_w(&self) -> f32 { (self.len() as f32 * self.px + 2.0).max(self.w) }
    pub fn clamp_scroll(&mut self) { self.scroll_x = self.scroll_x.clamp(0.0, (self.content_w() - self.w).max(0.0)); }
    /// Zoom to `next` px per base keeping the base under `anchor_x` (a distance from the left of the picture) in place.
    pub fn set_px(&mut self, next: f32, anchor_x: f32) {
        if self.data.is_none() { return; }
        let px = next.clamp(self.fit, 40.0);
        let at = (self.scroll_x + anchor_x) / self.px;
        self.px = px;
        self.scroll_x = at * px - anchor_x;
        self.clamp_scroll();
    }
    pub fn zoom_fit(&mut self) { self.px = self.fit; self.scroll_x = 0.0; }
    /// A drag across the picture from `x0` to `x1` (picture pixels) zooms to that stretch (at least 6 px wide to count).
    pub fn drag_zoom(&mut self, x0: f32, x1: f32) -> bool {
        if (x1 - x0).abs() < 6.0 || self.data.is_none() { return false; }
        let a = (self.scroll_x + x0.min(x1)) / self.px;
        let b = (self.scroll_x + x0.max(x1)) / self.px;
        let px = (self.w / (b - a).max(1.0)).clamp(self.fit, 40.0);
        self.px = px;
        self.scroll_x = a * px;
        self.clamp_scroll();
        true
    }
    /// Jump to a position (from the list of differences): at least 12 px per base, the place in the middle, and say what is there.
    pub fn go_to(&mut self, pos: usize, doc: &RefDoc) {
        if self.data.is_none() { return; }
        self.px = self.px.max(12.0);
        self.scroll_x = (pos as f32 * self.px - self.w / 2.0).max(0.0);
        self.clamp_scroll();
        self.hover = Some(pos);
        self.info = self.info_at(Some(pos), doc);
    }
    pub fn info_at(&self, p: Option<usize>, doc: &RefDoc) -> String { self.data.as_ref().map(|a| info_text(a, doc, &self.regions, p)).unwrap_or_default() }
    /// The base under a picture x.
    pub fn pos_at(&self, x: f32) -> usize { ((self.scroll_x + x) / self.px).floor().max(0.0) as usize }
    /// A click keeps what it says on screen until the next click.
    pub fn click(&mut self, x: f32, doc: &RefDoc) {
        if self.data.is_none() { return; }
        let p = self.pos_at(x);
        self.pinned = if self.pinned == Some(p) { None } else { Some(p) };
        self.info = self.info_at(Some(p), doc);
    }
    pub fn hover_at(&mut self, x: Option<f32>, doc: &RefDoc) {
        match x {
            Some(x) if self.data.is_some() => {
                let p = self.pos_at(x);
                if self.hover != Some(p) { self.hover = Some(p); if self.pinned.is_none() { self.info = self.info_at(Some(p), doc); } }
            }
            _ => self.hover = None,
        }
    }
    /// The heading line: spans of (text, bold).
    pub fn head(&self, bam_name: &str, doc: &RefDoc) -> Vec<(String, bool)> {
        let mut h = vec![(bam_name.to_string(), true), (" on ".into(), false), (doc.name.clone(), true)];
        if self.busy { h.push((" \u{b7} reading\u{2026}".into(), false)); }
        else if let Some(d) = &self.data {
            let mut s = format!(" \u{b7} {} reads used of {} on {}", n(d.used as usize), n(d.reads as usize), d.name);
            if d.sample.len() < d.used as usize { s += &format!(" ({} drawn)", n(d.sample.len())); }
            let m = d.coverage.iter().map(|&c| c as f64).sum::<f64>() / d.length.max(1) as f64;
            s += &format!(" \u{b7} mean depth {}\u{d7}", fixed(m, 1));
            h.push((s, false));
        }
        h
    }
    /// The warning when the BAM reference and the sequence differ in length.
    pub fn length_warning(&self, doc: &RefDoc) -> Option<String> {
        let d = self.data.as_ref()?;
        (d.length != doc.seq.len()).then(|| format!("The BAM reference \"{}\" is {} bp but this sequence is {} bp, so positions will not line up.", d.name, n(d.length), n(doc.seq.len())))
    }
}

/// The view: a model, the reading in progress, and the requests to the app.
pub struct BamView {
    pub doc: RefDoc,
    pub file: BamFile,
    pub m: BamModel,
    load_id: u64,
    rx: Option<(u64, Receiver<Result<Work, String>>)>,
    drag: Option<(f32, f32)>,
    pub requests: Vec<Request>,
}

impl BamView {
    pub fn new(doc: RefDoc, file: BamFile) -> Self {
        let mut m = BamModel::default();
        m.ref_index = pick_ref(&file.references, &doc);
        let mut v = BamView { doc, file, m, load_id: 0, rx: None, drag: None, requests: vec![] };
        v.load();
        v
    }
    /// A view on an analysis that is already in hand (tests, screenshots).
    pub fn with_data(doc: RefDoc, file: BamFile, a: Analysis) -> Self {
        let mut v = BamView { doc, file, m: BamModel::default(), load_id: 0, rx: None, drag: None, requests: vec![] };
        v.m.set_data(a);
        v
    }
    /// Start a (new) reading; an older one still running is ignored when it answers.
    pub fn load(&mut self) {
        self.load_id += 1;
        let id = self.load_id;
        self.m.busy = true; self.m.error.clear();
        let o = Options { ref_seq: Some(self.doc.seq.clone()), ref_index: Some(self.m.ref_index as i64), ref_name: None, min_bq: self.m.min_bq, max_reads: MAX_DRAWN, min_var_freq: CONSENSUS_FREQ, min_var_reads: CONSENSUS_READS, min_var_depth: CONSENSUS_DEPTH };
        let (tx, rx) = channel();
        let path = self.file.path.clone();
        std::thread::spawn(move || { let _ = tx.send(bam::work(&path, Job::Analyze(o), READ_LIMIT)); });
        self.rx = Some((id, rx));
    }
    /// Pick up the answer of the background reading, if it has come. Returns true when something changed.
    pub fn poll(&mut self) -> bool {
        let Some((id, rx)) = &self.rx else { return false };
        let Ok(r) = rx.try_recv() else { return false };
        let mine = *id == self.load_id;
        self.rx = None;
        if !mine { return true; }
        self.m.busy = false;
        match r {
            Ok(Work::Analysis(a)) => { self.m.error.clear(); self.m.set_data(*a); }
            Ok(_) => { self.m.error = "That BAM file could not be read.".into(); self.m.data = None; }
            Err(e) => { self.m.error = e; self.m.data = None; self.m.regions.clear(); }
        }
        true
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        if self.poll() || self.m.busy { ui.ctx().request_repaint_after(Duration::from_millis(50)); }
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, p.bg);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(vec2(16.0, 12.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        let ui = &mut child;
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let avail_w = ui.available_width() - 12.0;
        widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("bv-all").auto_shrink([false, false]), |ui| {
            ui.set_max_width(avail_w);
            // head
            let spans: Vec<Span> = self.m.head(&self.file.name, &self.doc).into_iter().map(|(t, b)| if b { Span::b(t) } else { Span::t(t) }).collect();
            rich(ui, &spans, 13.0, 19.5, p.ink);
            if let Some(w) = self.m.length_warning(&self.doc) { rich(ui, &[Span::t(w)], 13.0, 19.5, p.error); }
            if !self.m.error.is_empty() { let e = self.m.error.clone(); rich(ui, &[Span::t(e)], 13.0, 19.5, p.error); }
            // bar
            let mut reload = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 8.0);
                if self.file.references.len() > 1 {
                    ui.label(egui::RichText::new("Reference").font(theme::font(13.0)).color(p.ink));
                    let names: Vec<String> = self.file.references.iter().map(|r| format!("{} ({} bp)", r.name, n(r.length as usize))).collect();
                    let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                    let mut sel = self.m.ref_index;
                    if widgets::dropdown(ui, "bv-ref", &mut sel, &refs) { self.m.ref_index = sel; reload = true; }
                }
                ui.label(egui::RichText::new("Drag across the picture to zoom in \u{b7} double-click to zoom out").font(theme::font(12.0)).color(p.muted));
                // the zoom buttons are a group egui cannot wrap by itself: start a new line when they would not fit (they ran out of the pane, and
                // widened everything under them, in a narrow window)
                if ui.max_rect().right() - ui.cursor().min.x < 130.0 { ui.end_row(); }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if Btn::new("\u{2212}").show(ui).on_hover_text("Zoom out").clicked() { let w = self.m.w; self.m.set_px(self.m.px / 1.6, w / 2.0); }
                    if Btn::new("Fit").show(ui).clicked() { self.m.zoom_fit(); }
                    if Btn::new("+").show(ui).on_hover_text("Zoom in").clicked() { let w = self.m.w; self.m.set_px(self.m.px * 1.6, w / 2.0); }
                });
                if Btn::new("Save picture").show(ui).clicked() { self.save_picture(); }
            });
            if reload { self.load(); }
            // the picture
            let h = (ui.available_height() * 0.52).max(260.0).min(520.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
            self.canvas(ui, rect, &resp);
            // info
            let info = self.m.info.clone();
            ui.add_space(0.0);
            rich(ui, &[Span::t(if info.is_empty() { " ".to_string() } else { info })], 13.0, 20.0, p.muted);
            self.variants_table(ui);
        });
    }

    fn variants_table(&mut self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        if self.m.data.is_none() { return; }
        if self.m.regions.is_empty() {
            rich(ui, &[Span::t("The reads agree with the reference: no substitution, deletion or insertion is in most of the reads.")], 12.0, 18.0, p.muted);
            return;
        }
        let total = self.m.regions.len();
        let shown = if self.m.show_all { total } else { total.min(300) };
        let rows: Vec<Vec<String>> = self.m.regions[..shown].iter().map(|r| vec![region_place(r), region_text(r), format!("{} of {}", n(r.count as usize), n(r.depth as usize)), format!("{}%", fixed(r.frequency * 100.0, 0))]).collect();
        let clicked = data_table(ui, "bv-vars", &[150.0, 0.0, 150.0, 80.0], &["Position", "Where the consensus differs", "Reads", "Share"], &rows, Some(220.0), None);
        if let Some(i) = clicked { let from = self.m.regions[i].from; let doc = self.doc.clone(); self.m.go_to(from, &doc); }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let t = format!("{} {} between the consensus of the reads and the reference. Click one, or click in the picture, to see what it is.{}", n(total), if total == 1 { "difference" } else { "differences" }, if total > shown { format!(" Showing {shown}.") } else { String::new() });
            ui.label(egui::RichText::new(t).font(theme::font(12.0)).color(p.muted));
            if total > shown && Btn::new("Show all").link().small().show(ui).clicked() { self.m.show_all = true; }
        });
    }

    /// Queue the picture as a PNG (`Save picture`): the visible part of the view, drawn without text.
    fn save_picture(&mut self) {
        let Some(d) = &self.m.data else { return };
        let (w, h) = (self.m.w.round().max(300.0) as usize, 400usize);
        let png = raster_png(&self.m, d, &self.doc, w, h);
        let name = self.file.name.trim_end_matches(".bam").trim_end_matches(".BAM").to_string() + "-reads";
        self.requests.push(Request::Save { name, bytes: png, ext: "png".into() });
    }

    fn canvas(&mut self, ui: &mut Ui, rect: Rect, resp: &egui::Response) {
        let p = pal(ui.ctx());
        let m = &mut self.m;
        m.w = rect.width().max(300.0);
        // keep the whole reference in view at first
        if let Some(d) = &m.data { let fit = ((m.w - 2.0) / d.length.max(1) as f32).max(0.05); if (fit - m.fit).abs() > 1e-6 { let was_fit = (m.px - m.fit).abs() < 1e-6; m.fit = fit; if was_fit || m.px < fit { m.px = fit; } } }
        // input
        let local = |pt: egui::Pos2| pt.x - rect.min.x;
        let doc = self.doc.clone();
        if resp.hovered() {
            let (zoom, scroll, ctrl) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.modifiers.command));
            if zoom != 1.0 || ctrl {
                let f = if zoom != 1.0 { zoom } else if scroll.y > 0.0 { 1.25 } else if scroll.y < 0.0 { 0.8 } else { 1.0 };
                if f != 1.0 { let ax = resp.hover_pos().map(local).unwrap_or(m.w / 2.0); m.set_px(m.px * f, ax); }
            } else {
                m.scroll_x -= scroll.x; m.scroll_y -= scroll.y;
                m.scroll_y = m.scroll_y.clamp(0.0, ((m.row_count as f32 * ROW + REFROW + RULER + COVER + VARS + 12.0) - rect.height()).max(0.0));
                m.clamp_scroll();
            }
            m.hover_at(resp.hover_pos().map(local), &doc);
        } else if self.drag.is_none() { m.hover = None; }
        if resp.drag_started() { if let Some(pt) = resp.interact_pointer_pos() { self.drag = Some((local(pt), local(pt))); } }
        if resp.dragged() { if let (Some(d), Some(pt)) = (self.drag.as_mut(), resp.interact_pointer_pos()) { d.1 = local(pt).clamp(0.0, m.w); } }
        if resp.drag_stopped() { if let Some((a, b)) = self.drag.take() { m.drag_zoom(a, b); } }
        if resp.double_clicked() { m.zoom_fit(); }
        else if resp.clicked() { if let Some(pt) = resp.interact_pointer_pos() { m.click(local(pt), &doc); } }
        if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair); }

        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 8.0, p.panel);
        let Some(d) = &m.data else {
            painter.text(rect.min + vec2(16.0, 28.0), Align2::LEFT_BOTTOM, if m.busy { "Reading the BAM file\u{2026}" } else { "No data" }, theme::font(13.0), p.muted);
            widgets::bordered(ui, rect, 8, Color32::TRANSPARENT, p.line);
            return;
        };
        let (px, x0, y0) = (m.px, m.scroll_x, m.scroll_y);
        let first = ((x0 / px).floor() as i64 - 1).max(0) as usize;
        let last = (((x0 + m.w) / px).ceil() as i64 + 1).min(d.length as i64).max(0) as usize;
        let xs = |pos: f32| rect.min.x + pos * px - x0;
        let ink = p.ink; let muted = p.muted; let line = p.line; let accent = p.accent;
        // ruler
        let nice = [1u64, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000, 100000, 200000, 500000];
        let step = nice.iter().copied().find(|s| *s as f32 * px >= 70.0).unwrap_or(1_000_000) as usize;
        let mut pos = first.div_ceil(step) * step;
        while pos < last {
            let x = xs(pos as f32).round() + 0.5;
            painter.line_segment([pos2(x, rect.min.y + RULER - 6.0), pos2(x, rect.min.y + RULER)], Stroke::new(1.0_f32, line));
            painter.text(pos2(x + 3.0, rect.min.y + RULER - 9.0), Align2::LEFT_BOTTOM, n(pos + 1), theme::font(11.0), muted);
            pos += step;
        }
        // coverage
        let max = d.coverage.iter().copied().max().unwrap_or(1).max(1) as f32;
        let base = rect.min.y + RULER + COVER - 2.0;
        let bin_w = if px < 1.0 { (1.0 / px).ceil() as usize } else { 1 };
        let fill = accent.gamma_multiply(0.85);
        let mut q = first;
        while q < last {
            let top = (q..(q + bin_w).min(last)).map(|k| d.coverage.get(k).copied().unwrap_or(0)).max().unwrap_or(0) as f32;
            let y = base - top / max * (COVER - 8.0);
            let (xa, xb) = (xs(q as f32), xs((q + bin_w) as f32));
            painter.rect_filled(Rect::from_min_max(pos2(xa, y), pos2(xb + 0.5, base)), 0.0, fill);
            q += bin_w;
        }
        painter.text(rect.min + vec2(4.0, RULER + 12.0), Align2::LEFT_CENTER, format!("depth {}", n(max as usize)), theme::font(11.0), muted);
        // variants
        let vy = rect.min.y + RULER + COVER;
        for v in &d.variants {
            if v.pos < first || v.pos >= last { continue; }
            let c = if v.kind == "SNV" { base_color(v.alt.chars().next().unwrap_or('N')) } else { Color32::from_rgb(0x8a, 0x8a, 0x8a) };
            painter.rect_filled(Rect::from_min_size(pos2(xs(v.pos as f32), vy), vec2(px.max(2.0), VARS - 4.0)), 0.0, c);
        }
        // reference bases when zoomed in
        let ry = vy + VARS;
        if px >= 6.0 {
            let refb: Vec<char> = self.doc.seq.to_ascii_uppercase().chars().collect();
            for q in first..last {
                let Some(&b) = refb.get(q) else { break };
                if px >= 9.0 { painter.text(pos2(xs(q as f32) + px / 2.0, ry + 13.0), Align2::CENTER_BOTTOM, b, theme::mono(12.0), if "ACGTN".contains(b) { base_color(b) } else { muted }); }
                else { painter.rect_filled(Rect::from_min_size(pos2(xs(q as f32), ry + 4.0), vec2(px - 1.0, 8.0)), 0.0, if "ACGTN".contains(b) { base_color(b) } else { muted }); }
            }
        }
        // reads, scrolled vertically under the fixed tracks
        let top = ry + REFROW + 4.0;
        let clip = Rect::from_min_max(pos2(rect.min.x, top), rect.max);
        let rp = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
        let (fwd, rev) = (Color32::from_rgb(0xbc, 0xd3, 0xe6), Color32::from_rgb(0xd7, 0xc6, 0xe3));
        let view_h = rect.max.y - top;
        let row_from = ((y0 / ROW).floor() as i64 - 1).max(0) as usize;
        let row_to = (((y0 + view_h) / ROW).ceil() as i64 + 1).min(m.row_count as i64 - 1);
        if row_to >= 0 {
            for k in row_from..=(row_to as usize) {
                let Some(list) = m.by_row.get(k) else { continue };
                let lo = list.partition_point(|&i| (d.sample[i].end) < first as i64);
                for &i in &list[lo..] {
                    let r = &d.sample[i];
                    if r.pos as usize > last { break; }
                    let y = top + k as f32 * ROW - y0;
                    if y < top - ROW || y > rect.max.y { continue; }
                    let a = if r.mapq < 20 { 0.4 } else { 1.0 };
                    let body = Rect::from_min_size(pos2(xs(r.pos as f32), y), vec2(((r.end - r.pos as i64) as f32 * px).max(1.0), ROW - 2.0));
                    rp.rect_filled(body, 0.0, (if r.reverse { rev } else { fwd }).gamma_multiply(a));
                    if r.cigar.contains('D') {
                        let mut ref0 = r.pos as i64;
                        let mut num = 0i64;
                        for ch in r.cigar.chars() {
                            if let Some(dg) = ch.to_digit(10) { num = num * 10 + dg as i64; continue; }
                            if ch == 'D' { rp.rect_filled(Rect::from_min_size(pos2(xs(ref0 as f32), y + (ROW - 2.0) / 2.0 - 0.5), vec2((num as f32 * px).max(1.0), 1.5)), 0.0, ink); }
                            if "MDN=X".contains(ch) { ref0 += num; }
                            num = 0;
                        }
                    }
                    for (pp, b) in &r.mismatches { rp.rect_filled(Rect::from_min_size(pos2(xs(*pp as f32), y), vec2(px.max(1.5), ROW - 2.0)), 0.0, base_color(*b)); }
                    if px >= 3.0 { for pp in &r.insertions { rp.rect_filled(Rect::from_min_size(pos2(xs(*pp as f32) - 1.0, y - 1.0), vec2(2.0, ROW)), 0.0, Color32::from_rgb(0x9a, 0x5f, 0xc0)); } }
                }
            }
        }
        if let Some((a, b)) = self.drag {
            if (b - a).abs() > 2.0 {
                let (xa, xb) = (rect.min.x + a.min(b), rect.min.x + a.max(b));
                painter.rect_filled(Rect::from_min_max(pos2(xa, rect.min.y), pos2(xb, rect.max.y)), 0.0, accent.gamma_multiply(0.28));
                painter.rect_stroke(Rect::from_min_max(pos2(xa + 0.5, rect.min.y + 0.5), pos2(xb, rect.max.y - 0.5)), 0.0, Stroke::new(1.0_f32, ink.gamma_multiply(0.6)), egui::StrokeKind::Middle);
                painter.text(pos2(xa + 6.0, rect.min.y + RULER + 12.0), Align2::LEFT_CENTER, format!("{} bp \u{b7} release to zoom", n(((b - a).abs() / px).round() as usize)), theme::font(11.0), ink);
            }
        }
        if let (Some(h), None) = (m.hover, self.drag) {
            let x = xs(h as f32).round() + 0.5;
            painter.line_segment([pos2(x, rect.min.y + RULER), pos2(x, rect.max.y)], Stroke::new(1.0_f32, ink.gamma_multiply(0.35)));
        }
        widgets::bordered(ui, rect, 8, Color32::TRANSPARENT, line);
        let _ = ni;
    }
}

// ---------------------------------------------------------------- "Save picture": a PNG of the view, no text

/// A PNG of the reads view (coverage, variants, reference bases as blocks, reads) at the current zoom and position.
pub fn raster_png(m: &BamModel, d: &Analysis, doc: &RefDoc, w: usize, h: usize) -> Vec<u8> {
    let mut img = vec![255u8; w * h * 3];
    let mut fill = |x0: f32, y0: f32, x1: f32, y1: f32, c: [u8; 3]| {
        let (xa, xb) = (x0.max(0.0) as usize, (x1.ceil().max(0.0) as usize).min(w));
        let (ya, yb) = (y0.max(0.0) as usize, (y1.ceil().max(0.0) as usize).min(h));
        for y in ya..yb { for x in xa..xb { let i = (y * w + x) * 3; img[i..i + 3].copy_from_slice(&c); } }
    };
    let rgb = |c: Color32| [c.r(), c.g(), c.b()];
    let px = m.px.max(0.001);
    let xs = |pos: f32| pos * px - m.scroll_x;
    let first = ((m.scroll_x / px).floor() as i64 - 1).max(0) as usize;
    let last = (((m.scroll_x + w as f32) / px).ceil() as i64 + 1).min(d.length as i64).max(0) as usize;
    let max = d.coverage.iter().copied().max().unwrap_or(1).max(1) as f32;
    let base = RULER + COVER - 2.0;
    let bin = if px < 1.0 { (1.0 / px).ceil() as usize } else { 1 };
    let mut q = first;
    while q < last {
        let top = (q..(q + bin).min(last)).map(|k| d.coverage.get(k).copied().unwrap_or(0)).max().unwrap_or(0) as f32;
        fill(xs(q as f32), base - top / max * (COVER - 8.0), xs((q + bin) as f32) + 0.5, base, [0x98, 0xc6, 0xc3]);
        q += bin;
    }
    for v in &d.variants { if v.pos >= first && v.pos < last { fill(xs(v.pos as f32), RULER + COVER, xs(v.pos as f32) + px.max(2.0), RULER + COVER + VARS - 4.0, if v.kind == "SNV" { rgb(base_color(v.alt.chars().next().unwrap_or('N'))) } else { [0x8a, 0x8a, 0x8a] }); } }
    let ry = RULER + COVER + VARS;
    if px >= 6.0 { for (q, b) in doc.seq.to_ascii_uppercase().chars().enumerate().skip(first).take(last.saturating_sub(first)) { fill(xs(q as f32), ry + 4.0, xs(q as f32) + px - 1.0, ry + 12.0, rgb(base_color(b))); } }
    let top = ry + REFROW + 4.0;
    for (k, list) in m.by_row.iter().enumerate() {
        let y = top + k as f32 * ROW - m.scroll_y;
        if y > h as f32 || y < top - ROW { continue; }
        for &i in list {
            let r = &d.sample[i];
            if r.end < first as i64 || r.pos as usize > last { continue; }
            let c = if r.reverse { [0xd7, 0xc6, 0xe3] } else { [0xbc, 0xd3, 0xe6] };
            fill(xs(r.pos as f32).max(0.0), y.max(top), xs(r.end as f32), y + ROW - 2.0, c);
            for (pp, b) in &r.mismatches { fill(xs(*pp as f32), y.max(top), xs(*pp as f32) + px.max(1.5), y + ROW - 2.0, rgb(base_color(*b))); }
        }
    }
    png_rgb(w, h, &img)
}

/// A PNG (RGB, 8 bits) with stored (uncompressed) deflate blocks: no compression dependency needed.
pub fn png_rgb(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; } }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec(); body.extend_from_slice(data);
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h { raw.push(0); raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]); }
    let mut z = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(c) = chunks.next() {
        z.push(if chunks.peek().is_none() { 1 } else { 0 });
        z.extend((c.len() as u16).to_le_bytes()); z.extend((!(c.len() as u16)).to_le_bytes()); z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw { a = (a + x as u32) % 65521; b = (b + a) % 65521; }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = vec![]; ihdr.extend((w as u32).to_be_bytes()); ihdr.extend((h as u32).to_be_bytes()); ihdr.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr); chunk(&mut out, b"IDAT", &z); chunk(&mut out, b"IEND", &[]);
    out
}
