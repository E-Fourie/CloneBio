//! The Sanger reads tab: put several sequencing reads together, check them against the sequence you expect, and plan primers for what is
//! left. Port of `main:app/js/views/sanger-tab.js`.
//!
//! 1. tick the open traces (or add .ab1 files); each read is trimmed and its dye blobs are hidden (the window is set in the trace's tab)
//! 2. Assemble: a contig with a quality-weighted consensus and a list of places where reads disagree
//! 3. Check against a sequence: a verdict (match, mismatch, review, incomplete) with the evidence, depth, thresholds, uncovered regions
//! 4. Plan primers: for each uncovered stretch, primers to walk across it
//!
//! A read file (FASTQ) can be summarised too; that runs on a background thread so the window stays smooth.
use super::{card, data_table, fixed, heading, item_frame, n, num_field, open_traces, para, qc_trace, rich, Request, Span};
use crate::{icons::Icon, state::AppCtx, theme::{self, pal}, view::View, widgets::{self, Btn}};
use clonebio_core::{tracefiles, contig::{self, AssembleOpts, Assembly, GapPlan, PlanOpts, ReadIn, Report, Required, VerifyOpts}, fastqreport::{self, BarcodeOpts, BarcodeReport, ReadSummary}, formats::{make_doc, Doc, DocParts}, trace_qc::{self as qc, TrimOpts}};
use eframe::egui::{self, pos2, vec2, Rect, Sense, Ui};
use std::collections::BTreeSet;
use std::sync::{mpsc::{channel, Receiver}, Arc};

/// A read in the list: from an open trace tab or added here.
#[derive(Clone)]
pub struct ReadRef { pub key: String, pub name: String, pub trace: Arc<qc::Trace>, pub window: Option<(f64, f64)> }

/// A read in the form the assembler takes, plus the window used.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared { pub name: String, pub bases: String, pub quality: Vec<f64>, pub masked: usize, pub from: f64, pub to: f64 }

/// The state of the tab apart from drawing.
pub struct SangerModel {
    pub picked: BTreeSet<String>,
    pub added: Vec<ReadRef>,
    pub ref_tab: Option<u64>,
    pub min_q: f64,
    pub min_depth: f64,
    pub both: bool,
    pub region_text: String,
    pub assembly: Option<Assembly>,
    pub report: Option<Report>,
    pub plan: Option<Vec<GapPlan>>,
    pub ref_seq: String,
    pub note: String,
}

impl Default for SangerModel {
    fn default() -> Self {
        SangerModel { picked: BTreeSet::new(), added: vec![], ref_tab: None, min_q: 20.0, min_depth: 1.0, both: false, region_text: String::new(), assembly: None, report: None, plan: None, ref_seq: String::new(), note: String::new() }
    }
}

impl SangerModel {
    /// Every read that can be ticked: the open traces, then the ones added here.
    pub fn reads(&self) -> Vec<ReadRef> {
        let mut v: Vec<ReadRef> = open_traces().into_iter().map(|t| ReadRef { key: format!("t{}", t.id), name: t.name.clone(), trace: t.trace.clone(), window: *t.window.lock().unwrap() }).collect();
        v.extend(self.added.iter().cloned());
        v
    }
    pub fn trim_of(&self, r: &ReadRef) -> qc::Trim {
        qc::trim(&r.trace, &TrimOpts { min_q: Some(self.min_q), from: r.window.map(|w| w.0), to: r.window.map(|w| w.1), ..Default::default() })
    }
    /// Each ticked read as trimmed text: the trimmed window with blobs hidden.
    pub fn prepared(&self) -> Vec<Prepared> {
        self.reads().iter().filter(|r| self.picked.contains(&r.key)).map(|r| {
            let tr = self.trim_of(r);
            let cut = qc::apply_trim(&r.trace, &tr);
            Prepared { name: r.name.clone(), bases: cut.bases, quality: cut.quality, masked: cut.masked, from: tr.from, to: tr.to }
        }).filter(|r| !r.bases.is_empty()).collect()
    }
    fn inputs(&self) -> Vec<ReadIn> { self.prepared().into_iter().map(|p| ReadIn { name: Some(p.name), bases: Some(p.bases), quality: p.quality }).collect() }
    /// "120-980" as the one region to check (1-based, inclusive); anything else is all of it.
    pub fn regions(&self, len: usize) -> Vec<Required> {
        let t = self.region_text.trim();
        let (a, b) = match t.split_once(['-', '\u{2013}']) { Some(x) => x, None => return vec![] };
        let (a, b) = (a.trim(), b.trim());
        if a.is_empty() || b.is_empty() || !a.bytes().all(|c| c.is_ascii_digit()) || !b.bytes().all(|c| c.is_ascii_digit()) { return vec![]; }
        let (a, b): (i64, i64) = (a.parse().unwrap_or(0), b.parse().unwrap_or(0));
        vec![Required { from: (a - 1).max(0), to: b.min(len as i64), label: Some(format!("region {a}-{b}")) }]
    }
    pub fn pick(&mut self, key: &str, on: bool) { if on { self.picked.insert(key.to_string()); } else { self.picked.remove(key); } self.assembly = None; self.report = None; self.plan = None; }
    pub fn tick_all(&mut self) { for r in self.reads() { self.picked.insert(r.key); } }
    /// Add .ab1 files: each that reads is ticked, each that does not leaves a note.
    pub fn add_trace_files(&mut self, files: &[(String, Vec<u8>)]) {
        for (name, bytes) in files {
            match tracefiles::parse_any(bytes) {
                Ok(t) => { let key = format!("f{}{}", self.added.len(), name); self.added.push(ReadRef { key: key.clone(), name: if t.name.is_empty() { name.clone() } else { t.name.clone() }, trace: Arc::new(qc_trace(&t)), window: None }); self.picked.insert(key); }
                Err(e) => self.note = format!("{name}: {e}"),
            }
        }
    }
    pub fn assemble(&mut self) { self.assembly = Some(contig::assemble(&self.inputs(), &AssembleOpts::default())); }
    pub fn verify(&mut self, reference: &Doc) {
        let opts = VerifyOpts { circular: reference.circular, min_q: self.min_q, min_depth: self.min_depth, both_strands: self.both, required: self.regions(reference.seq.len()), ..Default::default() };
        self.report = Some(contig::verify(&reference.seq, &self.inputs(), &opts));
        self.plan = None;
        self.ref_seq = reference.seq.clone();
    }
    pub fn plan_primers(&mut self) { if let Some(r) = &self.report { self.plan = Some(contig::plan_gaps(&self.ref_seq, r, &PlanOpts::default())); } }
    /// The consensus of a contig as a document (the JS `openDoc`).
    pub fn contig_doc(&self, i: usize) -> Option<Doc> {
        let c = self.assembly.as_ref()?.contigs.get(i)?;
        Some(make_doc(DocParts { name: Some(format!("Sanger consensus {}", i + 1)), molecule: Some("DNA".into()), seq: Some(c.consensus.clone()), circular: false, ..Default::default() }))
    }
    /// The line under each read in the list.
    pub fn read_meta(&self, r: &ReadRef) -> String {
        let tr = self.trim_of(r);
        let nb = r.trace.bases.chars().count();
        format!("{} bases, reliable {}{}", n(nb), if tr.to > tr.from { format!("{}\u{2013}{}", tr.from as usize + 1, tr.to as usize) } else { "none".into() }, if tr.blobs.is_empty() { String::new() } else { format!(", {} dye blob{} hidden", tr.blobs.len(), if tr.blobs.len() == 1 { "" } else { "s" }) })
    }
}

/// The read-file panel.
#[derive(Default)]
pub struct Fastq {
    pub name: String,
    pub text: Option<Arc<String>>,
    pub summary: Option<ReadSummary>,
    pub barcodes: String,
    pub at_end: usize,
    pub mm: i32,
    pub report: Option<BarcodeReport>,
    pub error: String,
    pub busy: bool,
    rx: Option<Receiver<FqMsg>>,
}
enum FqMsg { Summary(Result<(Arc<String>, ReadSummary), String>), Barcodes(Result<BarcodeReport, String>) }

fn err_text(e: &fastqreport::FastqError) -> String { e.message.clone() }

impl Fastq {
    pub fn new() -> Self { Fastq { mm: 1, ..Default::default() } }
    /// Read and summarise a read file on a background thread.
    pub fn open_path(&mut self, path: std::path::PathBuf) {
        self.error.clear(); self.summary = None; self.report = None; self.busy = true;
        self.name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let name = self.name.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let r = std::fs::read_to_string(&path).map_err(|_| format!("{name} could not be read.")).and_then(|t| fastqreport::summarise(&t, None).map(|s| (Arc::new(t), s)).map_err(|e| format!("{name}: {}{}", e.message, if e.line > 0 { format!(" (line {})", e.line) } else { String::new() })));
            let _ = tx.send(FqMsg::Summary(r));
        });
    }
    /// Summarise text already in hand (synchronously; for tests and small files).
    pub fn open_text(&mut self, name: &str, text: String) {
        self.name = name.to_string(); self.report = None; self.error.clear();
        match fastqreport::summarise(&text, None) { Ok(s) => { self.summary = Some(s); self.text = Some(Arc::new(text)); } Err(e) => { self.summary = None; self.error = format!("{name}: {}{}", err_text(&e), if e.line > 0 { format!(" (line {})", e.line) } else { String::new() }); } }
    }
    /// Count reads for each barcode (background).
    pub fn count(&mut self) {
        let Some(text) = self.text.clone() else { return };
        let list = match fastqreport::parse_barcodes(&self.barcodes) { Ok(l) => l, Err(e) => { self.error = err_text(&e); self.report = None; return; } };
        self.error.clear(); self.busy = true;
        let o = BarcodeOpts { max_mismatch: Some(self.mm as f64), at_end: self.at_end == 1, max_records: None };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(FqMsg::Barcodes(fastqreport::barcode_report(&text, &list, &o).map_err(|e| err_text(&e)))); });
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let Ok(m) = rx.try_recv() else { return false };
        self.rx = None; self.busy = false;
        match m {
            FqMsg::Summary(Ok((t, s))) => { self.text = Some(t); self.summary = Some(s); }
            FqMsg::Summary(Err(e)) => self.error = e,
            FqMsg::Barcodes(Ok(r)) => self.report = Some(r),
            FqMsg::Barcodes(Err(e)) => { self.report = None; self.error = e; }
        }
        true
    }
}

fn pct(v: Option<f64>) -> String { match v { None => "\u{2013}".into(), Some(v) => format!("{}%", fixed(100.0 * v, 1)) } }

/// The tab.
pub struct SangerTab { pub m: SangerModel, pub fq: Fastq, pub pc: super::plasmidcheck::PlasmidPane, pub scroll_once: Option<(f32, u8)>, pub requests: Vec<Request> }

impl SangerTab {
    pub fn new() -> Self { SangerTab { m: SangerModel::default(), fq: Fastq::new(), pc: super::plasmidcheck::PlasmidPane::new(), scroll_once: None, requests: vec![] } }
    pub fn take_requests(&mut self) -> Vec<Request> { std::mem::take(&mut self.requests) }
}
impl Default for SangerTab { fn default() -> Self { Self::new() } }

fn plain_table(ui: &mut Ui, widths: &[f32], rows: &[Vec<String>]) {
    let p = pal(ui.ctx());
    let top = ui.cursor().min;
    for r in rows { let cells: Vec<&str> = r.iter().map(|s| s.as_str()).collect(); widgets::table_row(ui, widths, false, &cells); }
    widgets::bordered(ui, Rect::from_min_max(top, pos2(top.x + ui.available_width(), ui.cursor().min.y)), 12, egui::Color32::TRANSPARENT, p.line);
}

fn help(ui: &mut Ui, t: &str) { let p = pal(ui.ctx()); para(ui, t, 13.0, 19.5, p.muted); }
fn h3(ui: &mut Ui, t: &str) { ui.add_space(12.0); heading(ui, t, 14.0); }
fn actions<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R { ui.add_space(4.0); ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(10.0, 8.0); add(ui) }).inner }

impl View for SangerTab {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
    fn title(&self) -> String { "Sanger reads".into() }
    fn meta(&self) -> String { "sanger reads".into() }
    fn icon(&self) -> Icon { Icon::Trace }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, 0.0, p.bg);
        if self.pc.poll() || self.pc.busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(60)); }
        if self.fq.poll() || self.fq.busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(60)); }
        let refs: Vec<(u64, String)> = ctx.tabs.iter().filter_map(|t| t.view.as_ref().and_then(|v| v.doc()).filter(|d| d.molecule != "protein").map(|d| (t.id, d.name.clone()))).collect();
        let doc_of = |id: u64| ctx.tabs.iter().find(|t| t.id == id).and_then(|t| t.view.as_ref()).and_then(|v| v.doc()).cloned();
        let mut open: Option<Doc> = None;
        let ref_doc: Option<Doc> = self.m.ref_tab.and_then(doc_of);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(vec2(20.0, 16.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        let ui = &mut child;
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let mut sa = egui::ScrollArea::vertical().id_salt("pp-sanger").auto_shrink([false, false]);
        if let Some((y, left)) = self.scroll_once { sa = sa.vertical_scroll_offset(y); self.scroll_once = if left > 1 { Some((y, left - 1)) } else { None }; ui.ctx().request_repaint(); }
        widgets::scroll_with(ui, sa, |ui| {
            ui.set_max_width(860.0_f32.min(ui.available_width()));
            heading(ui, "Sanger reads", 18.0);
            help(ui, "Tick the traces to use. Each read is cut to its reliable part (the window set in its trace tab, automatic until you change it there) and dye blobs are hidden before anything is counted.");
            let list = self.m.reads();
            let keys: Vec<String> = self.m.picked.iter().cloned().collect();
            for k in keys { if !list.iter().any(|r| r.key == k) { self.m.picked.remove(&k); } }
            if list.is_empty() { help(ui, "No traces are open. Open .ab1 files, or add them here."); }
            for r in &list {
                let on = self.m.picked.contains(&r.key);
                let meta = self.m.read_meta(r);
                item_frame(ui, on, false, |ui| {
                    ui.horizontal(|ui| {
                        let mut v = on;
                        let name = r.name.clone();
                        if widgets::checkbox(ui, &mut v, &name).changed() { self.m.pick(&r.key, v); }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(egui::RichText::new(meta).font(theme::font(12.0)).color(p.muted)); });
                    });
                });
            }
            actions(ui, |ui| {
                if Btn::new("Add trace files\u{2026}").show(ui).clicked() { self.requests.push(Request::ImportFiles); }
                if Btn::new("Tick all").show(ui).clicked() { self.m.tick_all(); }
            });
            // thresholds
            ui.add_space(4.0);
            // `.cl-grid`: repeat(auto-fit, minmax(240px, 1fr)), gap 12px 18px; the check label is a grid too (box over caption)
            let gw = ui.available_width();
            let ncol = (((gw + 18.0) / 258.0).floor() as usize).max(1);
            let cw = (gw - 18.0 * (ncol as f32 - 1.0)) / ncol as f32;
            egui::Grid::new("sg-grid").num_columns(ncol).spacing(vec2(18.0, 12.0)).min_col_width(cw).max_col_width(cw).show(ui, |ui| {
                let mut cell = 0usize;
                macro_rules! next { () => { cell += 1; if cell % ncol == 0 { ui.end_row(); } } }
                super::labelled(ui, "Quality at least", |ui| { if let Some(v) = num_field(ui, egui::Id::new("sg-minq"), self.m.min_q, cw) { self.m.min_q = v.max(1.0); self.m.report = None; self.m.plan = None; self.m.assembly = None; } });
                next!();
                super::labelled(ui, "Depth at least", |ui| { if let Some(v) = num_field(ui, egui::Id::new("sg-mind"), self.m.min_depth, cw) { self.m.min_depth = v.max(1.0); self.m.report = None; self.m.plan = None; } });
                next!();
                let mut both = self.m.both;
                ui.vertical(|ui| { ui.spacing_mut().item_spacing.y = 4.0; if widgets::checkbox(ui, &mut both, "").changed() { self.m.both = both; self.m.report = None; self.m.plan = None; }
                    if ui.add(egui::Label::new(egui::RichText::new("Need both strands").font(theme::font(13.0)).color(p.ink)).sense(Sense::click())).clicked() { self.m.both = !both; self.m.report = None; self.m.plan = None; } });
                next!();
                super::labelled(ui, "Expected sequence", |ui| {
                    let mut opts: Vec<String> = vec!["none (assemble only)".into()];
                    opts.extend(refs.iter().map(|r| r.1.clone()));
                    let o: Vec<&str> = opts.iter().map(|s| s.as_str()).collect();
                    let mut sel = self.m.ref_tab.and_then(|id| refs.iter().position(|r| r.0 == id)).map(|i| i + 1).unwrap_or(0);
                    if widgets::dropdown_w(ui, "sg-ref", &mut sel, &o, Some(cw)) { self.m.ref_tab = if sel == 0 { None } else { Some(refs[sel - 1].0) }; self.m.report = None; self.m.plan = None; }
                });
                next!();
                super::labelled(ui, "Only check bases", |ui| {
                    let mut t = self.m.region_text.clone();
                    if widgets::TextInput::new(&mut t).hint("all, or e.g. 120-980").width(cw).show(ui).changed() { self.m.region_text = t; self.m.report = None; self.m.plan = None; }
                });
                next!();
            });
            actions(ui, |ui| {
                if Btn::new("Assemble").primary().enabled(!self.m.picked.is_empty()).size(14.0, 18.0, 8.0).show(ui).clicked() { self.m.note.clear(); self.m.assemble(); }
                if Btn::new("Check against the expected sequence").enabled(!self.m.picked.is_empty() && self.m.ref_tab.is_some()).show(ui).clicked() {
                    self.m.note.clear();
                    match self.m.ref_tab.and_then(doc_of) { Some(d) => self.m.verify(&d), None => self.m.note = "Choose the expected sequence first.".into() }
                }
            });
            if !self.m.note.is_empty() { let t = self.m.note.clone(); para(ui, &t, 14.0, 21.0, p.error); }
            if let Some(a) = &self.m.assembly {
                h3(ui, "Assembly");
                help(ui, &format!("{} contig{}{}. The consensus weighs every read by its quality; a place where confident reads disagree is listed, never settled silently.", a.contigs.len(), if a.contigs.len() == 1 { "" } else { "s" }, if a.unplaced.is_empty() { String::new() } else { format!("; not joined to anything: {}", a.unplaced.join(", ")) }));
                for (i, c) in a.contigs.iter().enumerate() {
                    let high = c.flags.iter().filter(|f| f.severity == "high").count();
                    card(ui, |ui| {
                        rich(ui, &[Span::b(format!("Contig {}", i + 1)), Span::t(format!(" \u{b7} {} bp \u{b7} {} read{} \u{b7} {} place{} to check{}", n(c.consensus.len()), c.reads.len(), if c.reads.len() == 1 { "" } else { "s" }, c.flags.len(), if c.flags.len() == 1 { "" } else { "s" }, if high > 0 { format!(" ({high} with confident disagreement)") } else { String::new() }))], 14.5, 21.75, p.ink);
                        help(ui, &c.reads.iter().map(|r| format!("{} ({} strand, {}\u{2013}{})", r.name, r.strand, r.from + 1, r.to)).collect::<Vec<_>>().join("; "));
                        if !c.flags.is_empty() {
                            let rows: Vec<Vec<String>> = c.flags.iter().take(200).map(|f| vec![(f.pos + 1).to_string(), f.consensus.clone(), fixed(f.quality, 0), f.calls.iter().map(|x| format!("{}: {} Q{}", x.read, x.base, clonebio_core::numfmt::js_num(x.q))).collect::<Vec<_>>().join("; "), if f.kind == "weak" { "weak consensus".into() } else { format!("{} disagreement", f.severity) }]).collect();
                            data_table(ui, &format!("sg-flags-{i}"), &[90.0, 100.0, 80.0, 0.0, 190.0], &["Position", "Consensus", "Quality", "Calls", "Kind"], &rows, None, None);
                        }
                        let wrapped: String = c.consensus.chars().collect::<Vec<_>>().chunks(60).map(|l| l.iter().collect::<String>()).collect::<Vec<_>>().join("\n");
                        widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt(("sg-cons", i)).max_height(240.0), |ui| { rich(ui, &[Span::m(wrapped)], 13.0, 16.8, p.ink); });
                        if Btn::new("Open consensus as a new sequence").show(ui).clicked() { open = self.m.contig_doc(i); }
                    });
                }
            }
            if let Some(r) = self.m.report.clone() {
                h3(ui, "Check against the expected sequence");
                card(ui, |ui| {
                    let vc = if r.verdict == "MATCH" { p.accent } else { p.ink };
                    rich(ui, &[Span::b(r.verdict.clone()).col(vc), Span::t(format!(" \u{b7} {}", r.why))], 14.5, 21.75, p.ink);
                    help(ui, &format!("Quality at least {}, depth at least {}{}. {}% of the bases to check are covered.{}", clonebio_core::numfmt::js_num(r.thresholds.min_q), clonebio_core::numfmt::js_num(r.thresholds.min_depth), if r.thresholds.both_strands { " on both strands" } else { "" }, fixed(r.fraction_covered * 100.0, 1),
                        if r.uncovered.is_empty() { String::new() } else { format!(" Not covered: {}.", r.uncovered.iter().map(|g| format!("{}\u{2013}{}", g.from + 1, if g.to != 0 { g.to } else { r.reference.length as i64 })).collect::<Vec<_>>().join(", ")) }));
                    if !r.differences.is_empty() {
                        let rows: Vec<Vec<String>> = r.differences.iter().map(|d| vec![(d.pos + 1).to_string(), match d.kind.as_str() { "substitution" => format!("{} \u{2192} {}", d.ref_, d.alt), "deletion" => format!("missing {}", d.ref_), _ => format!("extra {}", d.alt) }, format!("{}{}", d.status, if d.in_required { "" } else { " (outside)" }), format!("{} / {}", d.good_support, d.low_support), d.agreeing.to_string()]).collect();
                        data_table(ui, "sg-diffs", &[90.0, 0.0, 160.0, 170.0, 130.0], &["Position", "Change", "Status", "Reads (good / low)", "Agreeing reads"], &rows, None, None);
                    }
                    if !r.unplaced.is_empty() { help(ui, &format!("Not used: {}.", r.unplaced.iter().map(|u| format!("{} ({})", u.name, u.reason)).collect::<Vec<_>>().join("; "))); }
                    actions(ui, |ui| {
                        if Btn::new("Copy the report").show(ui).clicked() { ui.ctx().copy_text(contig::report_text(&r)); }
                        if !r.uncovered.is_empty() && Btn::new("Plan primers for the gaps").show(ui).clicked() { self.m.plan_primers(); }
                    });
                });
            }
            if let Some(plan) = &self.m.plan {
                h3(ui, "Primers for the gaps");
                let d = PlanOpts::default();
                help(ui, &format!("Each primer is cut from the expected sequence. A read is poor for its first {} bases and reliable for about {}, so primers sit back from the gap. Check every primer yourself before ordering; the notes list what is not ideal.", d.skip, d.read_len));
                for (gi, g) in plan.iter().enumerate() {
                    card(ui, |ui| {
                        rich(ui, &[Span::b(format!("{}\u{2013}{}", g.gap.from + 1, if g.gap.to != 0 { g.gap.to.to_string() } else { String::new() })), Span::t(format!(" \u{b7} {} bp", n(g.gap.length as usize)))], 14.5, 21.75, p.ink);
                        for (oi, o) in g.options.iter().enumerate() {
                            help(ui, &format!("{} primers{}", o.direction, if o.complete { String::new() } else { format!(" (does not reach all the way: {})", o.note) }));
                            if !o.steps.is_empty() {
                                let rows: Vec<Vec<String>> = o.steps.iter().enumerate().map(|(i, s)| vec![(i + 1).to_string(), s.primer.seq.clone(), fixed(s.primer.tm, 1), format!("{}%", fixed(s.primer.gc, 0)), if s.primer.notes.is_empty() { "none".into() } else { s.primer.notes.join("; ") }]).collect();
                                data_table(ui, &format!("sg-plan-{gi}-{oi}"), &[70.0, 260.0, 150.0, 70.0, 0.0], &["Step", "Primer (5\u{2019}\u{2192}3\u{2019})", "Tm (whole primer)", "GC", "Notes"], &rows, None, None);
                            }
                        }
                    });
                }
            }
            self.fastq_ui(ui);
            if let Some(d) = self.plasmid_ui(ui, ref_doc.as_ref()) { open = Some(d); }
        });
        if let Some(d) = open { ctx.open_doc(d); }
    }
}

impl SangerTab {
    fn fastq_ui(&mut self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        h3(ui, "Read file quality (FASTQ)");
        help(ui, "Summarise a read file: counts, lengths and quality by position, and how many reads each barcode of a multiplexed run has. Nothing is mapped and no bases are called. The work runs in the background.");
        actions(ui, |ui| {
            if Btn::new("Open a FASTQ file\u{2026}").show(ui).clicked() { self.requests.push(Request::ChooseFastq); }
            if !self.fq.name.is_empty() { ui.label(egui::RichText::new(self.fq.name.clone()).font(theme::font(13.0)).color(p.muted)); }
        });
        if self.fq.busy { help(ui, "Reading\u{2026}"); }
        if !self.fq.error.is_empty() { let t = self.fq.error.clone(); para(ui, &t, 14.0, 21.0, p.error); }
        let Some(s) = self.fq.summary.clone() else { return };
        let w = [260.0, 150.0, 220.0, 0.0];
        let (mn, mx, mean) = (s.min_length, s.max_length, s.mean_length);
        plain_table(ui, &w, &[
            vec!["Reads".into(), n(s.reads), "Bases".into(), n(s.bases)],
            vec!["Length (min, mean, max)".into(), if s.reads > 0 { format!("{}, {}, {}", mn.unwrap_or(0), fixed(mean.unwrap_or(0.0), 1), mx.unwrap_or(0)) } else { "\u{2013}".into() }, "Mean quality".into(), s.mean_quality.map(|q| fixed(q, 1)).unwrap_or("\u{2013}".into())],
            vec!["Bases at Q20 or more".into(), pct(s.share_q20), "Bases at Q30 or more".into(), pct(s.share_q30)],
            vec!["GC".into(), pct(s.gc), "Reads that are all N".into(), n(s.all_n_reads)],
        ]);
        ui.add_space(6.0);
        let rows: Vec<Vec<String>> = s.length_bins.iter().filter(|b| b.count > 0).map(|b| vec![b.label.clone(), n(b.count)]).collect();
        data_table(ui, "fq-bins", &[0.0, 200.0], &["Read length", "Reads"], &rows, None, None);
        if !s.per_position.is_empty() {
            let step = ((s.per_position.len() as f64 / 12.0).ceil() as usize).max(1);
            let t = s.per_position.iter().enumerate().filter(|(i, _)| i % step == 0).enumerate().map(|(i, (_, v))| format!("base {}: {}", i * step + 1, fixed(*v, 1))).collect::<Vec<_>>().join("; ");
            help(ui, &format!("Mean quality by position: {t}."));
        }
        help(ui, &format!("{}{}", s.notes.join(" "), if s.truncated == Some(true) { " Only the first reads were read: the file is larger than the limit." } else { "" }));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(18.0, 12.0);
            super::labelled(ui, "Barcodes, one per line (name,sequence)", |ui| { widgets::TextInput::new(&mut self.fq.barcodes).rows(4).width(330.0).show(ui); });
            super::labelled(ui, "Found at the", |ui| { widgets::dropdown_w(ui, "fq-where", &mut self.fq.at_end, &["start of the read", "end of the read"], Some(180.0)); });
            super::labelled(ui, "Mismatches allowed", |ui| { if let Some(v) = num_field(ui, egui::Id::new("fq-mm"), self.fq.mm as f64, 100.0) { self.fq.mm = (v.floor() as i32).clamp(0, 3); } });
        });
        actions(ui, |ui| { if Btn::new("Count reads for each barcode").enabled(!self.fq.barcodes.trim().is_empty()).show(ui).clicked() { self.fq.count(); } });
        if let Some(r) = self.fq.report.clone() {
            let mut rows: Vec<Vec<String>> = r.rows.iter().map(|x| vec![x.name.clone(), x.seq.clone(), n(x.reads), pct(Some(x.share)), x.mean_length.map(|v| fixed(v, 1)).unwrap_or("\u{2013}".into()), x.mean_quality.map(|v| fixed(v, 1)).unwrap_or("\u{2013}".into())]).collect();
            let share = |c: usize| pct(Some(if r.total > 0 { c as f64 / r.total as f64 } else { 0.0 }));
            rows.push(vec!["ambiguous".into(), String::new(), n(r.ambiguous), share(r.ambiguous), String::new(), String::new()]);
            rows.push(vec!["unassigned".into(), String::new(), n(r.unassigned), share(r.unassigned), String::new(), String::new()]);
            data_table(ui, "fq-barcodes", &[130.0, 0.0, 100.0, 90.0, 130.0, 130.0], &["Barcode", "Sequence", "Reads", "Share", "Mean length", "Mean quality"], &rows, None, None);
            help(ui, &r.warnings.iter().chain(r.notes.iter()).cloned().collect::<Vec<_>>().join(" "));
            actions(ui, |ui| { if Btn::new("Copy the barcode table as CSV").show(ui).clicked() { ui.ctx().copy_text(fastqreport::barcode_csv(&r)); } });
        }
        let _ = Sense::hover();
    }
}

impl SangerTab {
    /// The whole-plasmid check card: the FASTQ above against the expected sequence.
    fn plasmid_ui(&mut self, ui: &mut Ui, reference: Option<&Doc>) -> Option<Doc> {
        let p = pal(ui.ctx());
        let mut open = None;
        h3(ui, "Whole-plasmid check from reads");
        help(ui, "Does this sequencing run match your plasmid? Every read of the FASTQ file above is lined up with the expected sequence (either strand, across the origin of a circle), the consensus of the reads is called, and it is compared with the expected sequence: substitutions, insertions and deletions, coverage, and a verdict. Choose the expected sequence above first. Long reads make homopolymer errors; a difference counts only when most reads at that position agree.");
        let ready = self.fq.text.is_some() && reference.is_some() && !self.pc.busy;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(18.0, 12.0);
            super::labelled(ui, "Reads needed to call a position", |ui| { if let Some(v) = num_field(ui, egui::Id::new("pc-depth"), self.pc.min_depth, 140.0) { self.pc.min_depth = v.clamp(1.0, 1000.0).floor(); self.pc.forget(); } });
        });
        actions(ui, |ui| {
            if Btn::new("Check the plasmid against the reads").primary().enabled(ready).show(ui).clicked() {
                if let (Some(t), Some(r)) = (self.fq.text.clone(), reference) { let n = self.fq.name.clone(); self.pc.run(&n, r, t); }
            }
            if self.fq.text.is_none() { ui.label(egui::RichText::new("Open a FASTQ file above first.").font(theme::font(13.0)).color(p.muted)); }
            else if reference.is_none() { ui.label(egui::RichText::new("Choose the expected sequence above first.").font(theme::font(13.0)).color(p.muted)); }
        });
        if self.pc.busy { help(ui, "Lining up the reads\u{2026} this can take a minute for a large run."); }
        if !self.pc.error.is_empty() { let t = self.pc.error.clone(); para(ui, &t, 14.0, 21.0, p.error); }
        let Some(r) = self.pc.report.clone() else { return None };
        card(ui, |ui| {
            let (word, col) = match r.verdict.as_str() { "match" => ("MATCH", p.accent), "differences" => ("DIFFERENCES", p.error), "incomplete" => ("INCOMPLETE", p.ink), "no_match" => ("NO MATCH", p.error), _ => ("NO READS", p.ink) };
            rich(ui, &[Span::b(word).col(col), Span::t(format!(" \u{b7} {}", r.headline))], 14.5, 21.75, p.ink);
            help(ui, &format!("{} aligned of {} reads ({} forward, {} reverse). Depth: mean {}\u{d7}, lowest {}\u{d7}. {}% of the plasmid has at least {} reads.{}",
                n(r.reads.aligned), n(r.reads.total), n(r.reads.forward), n(r.reads.reverse), fixed(r.coverage.mean, 0), n(r.coverage.min), fixed(100.0 * r.coverage.fraction_called, 1), fixed(self.pc.min_depth, 0),
                if r.circular { format!(" {} read{} run across the origin, which checks the join of the circle.", n(r.origin.spanning_reads), if r.origin.spanning_reads == 1 { "" } else { "s" }) } else { String::new() }));
            if !r.coverage.gaps.is_empty() { help(ui, &format!("Too few reads at {}.", r.coverage.gaps.iter().map(|g| format!("{}\u{2013}{}", n(g.from), n(g.to))).collect::<Vec<_>>().join(", "))); }
            if !r.variants.is_empty() {
                let rows: Vec<Vec<String>> = r.variants.iter().map(|v| vec![n(v.pos), match v.kind.as_str() { "substitution" => format!("{} \u{2192} {}", v.ref_, v.alt), "deletion" => format!("missing {}", v.ref_), _ => format!("extra {}", v.alt) },
                    if v.status == "called" { "in the consensus".into() } else { "mixed: a minority of reads".into() }, format!("{} of {} ({}%)", n(v.support), n(v.depth), fixed(100.0 * v.fraction, 0))]).collect();
                data_table(ui, "pc-vars", &[90.0, 0.0, 200.0, 190.0], &["Position", "Change", "Status", "Reads that show it"], &rows, None, None);
            }
            actions(ui, |ui| {
                if Btn::new("Copy the report").show(ui).clicked() { ui.ctx().copy_text(r.text.clone()); }
                if Btn::new("Open the consensus as a new sequence").show(ui).clicked() { open = self.pc.consensus_doc(r.circular); }
            });
        });
        open
    }
}
