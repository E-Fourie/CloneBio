//! The Transfer pane (`main:app/js/views/transfer-pane.js`): carry annotations from another open sequence onto this one by alignment, and read
//! annotations from a GTF, BED or VCF file. Nothing is added until the person ticks and presses the button.
use super::{kit::{self, Cell}, Pane, PaneHost};
use crate::{theme::{self, pal}, widgets::{self, Btn}};
use clonebio_core::{formats::Feature, readers, transfer};
use eframe::egui::{self, Color32, Ui};
use std::collections::BTreeSet;

/// The sign and word of each result (`SIGN` of the JS).
pub fn sign(status: &str) -> (&'static str, &'static str) {
    match status { "identical" => ("✓", "Whole"), "mutated" => ("≠", "Changed"), "truncated" => ("…", "Cut short"), _ => ("×", "Not found") }
}

/// The head line over the result table.
pub fn head_text(r: &transfer::TransferResult) -> String {
    format!("{}Identity {:.1}% over {} bases. {}{} whole, {} changed, {} cut short, {} not found.",
        if r.orientation == "reverse" { "The other sequence lines up as its reverse complement, so strands are flipped. " } else { "" },
        r.identity * 100.0, kit::num(r.aligned), if r.weak { "! These two sequences are not very alike; check the results carefully. " } else { "" },
        r.counts.identical, r.counts.mutated, r.counts.truncated, r.counts.lost)
}

/// What reading an annotation file gave: the features that fit and the message to show.
pub struct FileRead { pub features: Vec<Feature>, pub message: String, pub can_add: bool }

/// Read GTF, BED or VCF text for the document `doc_name` of `seq_len` bases (the `change` handler of the JS).
pub fn read_annotations(text: &str, file_name: &str, doc_name: &str, seq_len: usize) -> Result<FileRead, String> {
    let ext = file_name.rsplit('.').next().unwrap_or("").to_lowercase();
    let kind = if ext == "bed" { "bed" } else if ext == "vcf" { "vcf" } else if text.starts_with("##fileformat=VCF") { "vcf" } else { "gtf" };
    let o = readers::ReadOpts::default();
    let err = |e: readers::ReadError| e.message;
    let (names, count, truncated): (Vec<String>, usize, bool);
    let (mut g, mut b, mut v) = (None, None, None);
    match kind {
        "bed" => { let r = readers::parse_bed(text, o).map_err(err)?; names = uniq(r.records.iter().map(|x| x.chrom.clone())); count = r.records.len(); truncated = r.truncated; b = Some(r); }
        "vcf" => { let r = readers::parse_vcf(text, o).map_err(err)?; names = uniq(r.records.iter().map(|x| x.chrom.clone())); count = r.records.len(); truncated = r.truncated; v = Some(r); }
        _ => { let r = readers::parse_gtf(text, o).map_err(err)?; names = uniq(r.records.iter().map(|x| x.seqid.clone())); count = r.records.len(); truncated = r.truncated; g = Some(r); }
    }
    let mine = if names.iter().any(|n| n == doc_name) { Some(doc_name.to_string()) } else if names.len() == 1 { Some(names[0].clone()) } else { None };
    let Some(mine) = mine else {
        return Err(if !names.is_empty() {
            format!("The file is about {} sequences ({}{}) and none is named \"{}\". Rename this sequence to match, or use a file for one sequence.", names.len(), names.iter().take(4).cloned().collect::<Vec<_>>().join(", "), if names.len() > 4 { "…" } else { "" }, doc_name)
        } else { "The file has no lines.".into() });
    };
    let mut counter = 0u64;
    let n = Some(seq_len as u64);
    let (feats, skipped): (Vec<Feature>, usize) = if let Some(r) = g { let c = readers::gtf_to_features(&r.records, &mine, n, &mut counter); (c.features.into_iter().map(Into::into).collect(), c.skipped.len()) }
        else if let Some(r) = b { let c = readers::bed_to_features(&r.records, &mine, n, &mut counter); (c.features.into_iter().map(Into::into).collect(), c.skipped.len()) }
        else { let r = v.unwrap(); let c = readers::vcf_to_features(&r.records, &mine, n, &mut counter); (c.features.into_iter().map(Into::into).collect(), c.skipped.len()) };
    let k = feats.len();
    let msg = format!("{} lines read{}; {} annotation{} fit this sequence{}{}",
        kit::num(count as f64), if truncated { format!(" (the first {} only)", kit::num(count as f64)) } else { String::new() }, k, if k == 1 { "" } else { "s" },
        if skipped > 0 { format!(", {} left out (outside the sequence{})", skipped, if kind == "vcf" { " or not a plain base change" } else { "" }) } else { String::new() },
        if mine != doc_name { format!(". The file calls the sequence \"{mine}\".") } else { ".".into() });
    Ok(FileRead { features: feats, message: msg, can_add: k > 0 })
}
fn uniq(it: impl Iterator<Item = String>) -> Vec<String> { let mut out: Vec<String> = vec![]; for s in it { if !out.contains(&s) { out.push(s); } } out }

#[derive(Default)]
pub struct TransferPane {
    pub source: Option<u64>,
    pub result: Option<transfer::TransferResult>,
    pub picks: BTreeSet<usize>,
    pub error: String,
    pub path: String,
    pub pending: Option<Vec<Feature>>,
    pub file_msg: String,
    pub file_err: bool,
    pub file_added: bool,
}

impl TransferPane {
    /// Press Compare: align the chosen sequence with this one.
    pub fn compare(&mut self, host: &dyn PaneHost) {
        let list = host.sequences();
        let Some(src) = list.iter().find(|s| Some(s.0) == self.source) else { return };
        self.error.clear();
        match transfer::transfer(&kit::to_document(&src.2), &kit::to_document(host.doc()), None) {
            Ok(r) => { self.picks = r.features.iter().enumerate().filter(|(_, f)| f.target.is_some() && f.status != "lost").map(|(i, _)| i).collect(); self.result = Some(r); }
            Err(e) => { self.result = None; self.error = e; }
        }
    }
    /// Press "Add n selected".
    pub fn add_selected(&mut self, host: &mut dyn PaneHost) {
        let Some(r) = self.result.take() else { return };
        let picks: Vec<usize> = self.picks.iter().copied().collect();
        let list: Vec<Feature> = transfer::features_to_add(&r, Some(&picks)).into_iter().filter_map(|f| serde_json::to_value(f).ok().and_then(|v| serde_json::from_value(v).ok())).collect();
        if !list.is_empty() { host.add_features(list); }
        self.picks.clear();
    }
    /// Read the file at `self.path`.
    pub fn read_file(&mut self, host: &dyn PaneHost) {
        self.pending = None; self.file_msg.clear(); self.file_err = false; self.file_added = false;
        let path = self.path.trim().trim_matches('"').to_string();
        if path.is_empty() { return; }
        let d = host.doc();
        let r = (|| -> Result<FileRead, String> {
            let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
            if meta.len() > 200 * 1024 * 1024 { return Err("This file is over 200 MB; split it first.".into()); }
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let name = std::path::Path::new(&path).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            read_annotations(&text, &name, &d.name, d.seq.len())
        })();
        match r { Ok(f) => { self.file_msg = f.message; if f.can_add { self.pending = Some(f.features); } else { self.pending = Some(vec![]); } } Err(e) => { self.file_err = true; self.file_msg = e; } }
    }

    pub fn transfer_ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        let list = host.sequences();
        if !list.iter().any(|s| Some(s.0) == self.source) { self.source = list.first().map(|s| s.0); }
        kit::para(ui, "Lines this sequence up with one that is open and copies its annotations across. Each one says whether it arrived whole, with changes, cut short, or not at all.", theme::font(14.0), p.muted, 21.0);
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let w = (ui.available_width() - 8.0 - 84.0).max(120.0);
            ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(w);
                kit::labeled(ui, "Carry from", |ui| {
                    let mut v = self.source.map(|s| s.to_string()).unwrap_or_default();
                    let o: Vec<(String, String)> = if list.is_empty() { vec![(String::new(), "No other sequence is open".into())] } else { list.iter().map(|s| (s.0.to_string(), s.1.clone())).collect() };
                    if kit::select(ui, "tr-source", &mut v, &o) { self.source = v.parse().ok(); }
                });
            });
            ui.add_space(0.0);
            if Btn::new("Compare").enabled(!list.is_empty()).show(ui).clicked() { self.compare(host); }
        });
        if !self.error.is_empty() { let e = self.error.clone(); ui.add_space(6.0); kit::para(ui, &e, theme::font(14.0), p.error, 21.0); }
        if let Some(r) = self.result.clone() {
            ui.add_space(8.0);
            kit::runs(ui, &[(&head_text(&r), false)], 14.0, p.ink, 21.0);
            if r.features.is_empty() { kit::para(ui, "The other sequence has no annotations to carry.", theme::font(14.0), p.muted, 21.0); return; }
            ui.add_space(8.0);
            let green = Color32::from_rgb(0x3b, 0x9a, 0x6a);
            let rows: Vec<Vec<Cell>> = r.features.iter().enumerate().map(|(i, e)| {
                let (sg, word) = sign(&e.status);
                let txt = format!("{sg} {word}");
                vec![if e.target.is_some() { Cell::check(self.picks.contains(&i)) } else { Cell::t("") }, Cell::t(e.source.name.clone().unwrap_or_default()), Cell::t(e.source.type_.clone().unwrap_or_default()),
                    match e.status.as_str() { "lost" => Cell::muted(txt), "truncated" | "mutated" => Cell::bold(txt), "identical" => Cell::sign(txt, mix_green(p.ink, green)), _ => Cell::t(txt) }, Cell::t(e.notes.join(" "))]
            }).collect();
            if let Some((ri, 0, _)) = kit::table(ui, "tr-table", &["", "Name", "Type", "Result", "Details"], &rows, 340.0) { if !self.picks.remove(&ri) { self.picks.insert(ri); } }
            ui.add_space(8.0);
            let n = self.picks.len();
            let label = format!("Add {} selected", if n > 0 { n.to_string() } else { String::new() });
            if Btn::new(&label).primary().enabled(n > 0).show(ui).clicked() { self.add_selected(host); }
        }
    }

    pub fn file_ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        kit::para(ui, "Reads a GTF, BED or VCF file and adds its lines for this sequence as annotations. A line must lie inside the sequence. Positions are read as the format says (GTF and VCF count from 1, BED from 0). Nothing is added until you press the button.", theme::font(14.0), p.muted, 21.0);
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let w = (ui.available_width() - 8.0 - 70.0).max(120.0);
            ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(w);
                kit::labeled(ui, "File", |ui| { kit::text_field(ui, &mut self.path, "Path to a .gtf, .bed or .vcf file"); });
            });
            if Btn::new("Read").show(ui).clicked() { self.read_file(host); }
        });
        if self.file_added { ui.add_space(6.0); kit::para(ui, "Added.", theme::font(14.0), p.ink, 21.0); return; }
        if !self.file_msg.is_empty() {
            ui.add_space(6.0);
            if self.file_err { let m = self.file_msg.clone(); kit::para(ui, &m, theme::font(14.0), p.error, 21.0); }
            else {
                let m = self.file_msg.clone(); kit::para(ui, &m, theme::font(14.0), p.ink, 21.0);
                let n = self.pending.as_ref().map(|x| x.len()).unwrap_or(0);
                ui.add_space(6.0);
                if Btn::new(&format!("Add {} annotation{}", n, if n == 1 { "" } else { "s" })).primary().enabled(n > 0).show(ui).clicked() {
                    if let Some(f) = self.pending.take() { host.add_features(f); self.file_added = true; }
                }
            }
        }
    }
}
fn mix_green(ink: Color32, green: Color32) -> Color32 { theme::mix(green, 85.0, ink) }

impl Pane for TransferPane {
    fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        super::pane_page(ui, "transfer", 860.0, |ui| {
            kit::h2(ui, "Carry annotations from another sequence", 14.0);
            self.transfer_ui(ui, host);
            ui.add_space(14.0);
            kit::h2(ui, "Read annotations from a file", 14.0);
            self.file_ui(ui, host);
        });
        let _ = widgets::hairline;
    }
}
