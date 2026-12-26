//! `feature-detect.js`: "Find known features" in the Features tab. Finds known features, peptide tags and (optionally) open reading frames in the
//! sequence and lets the person add the ones they want. The library is built into the core (`featuredetect`).
use super::tables::{self, Col};
use crate::{theme::{self, pal}, widgets::{self, Btn, TextInput}};
use clonebio_core::{
    edit::Document, featuredetect as fd, formats::{Doc, Feature, Quals}, location::Part, orfs,
};
use eframe::egui::{text::{LayoutJob, TextFormat}, Color32, Ui};
use std::collections::BTreeSet;

/// One row of the result list: a feature of the library, a protein or tag match, or an open reading frame.
#[derive(Clone, Debug)]
pub struct Found { pub name: String, pub kind: String, pub from: i64, pub to: i64, pub strand: i64, pub existing: bool, pub orf: bool, pub protein: bool, pub accession: Option<String> }

pub struct FeatureDetect {
    pub orfs: bool,
    pub min_codons: i64,
    pub min_text: String,
    pub results: Option<Vec<Found>>,
    pub picked: BTreeSet<usize>,
    pub message: String,
}

impl Default for FeatureDetect { fn default() -> Self { FeatureDetect { orfs: false, min_codons: 100, min_text: "100".into(), results: None, picked: BTreeSet::new(), message: String::new() } } }

impl FeatureDetect {
    /// Look for the library's features in `doc` (`detect()` in the JS). New library matches are ticked, ORFs are not.
    pub fn detect(&mut self, doc: &Doc) {
        let Ok(d) = Document::from_formats(doc) else { return };
        let n = doc.seq.len() as i64;
        let to_found = |x: fd::Detected| Found { name: x.name, kind: x.type_, from: x.from, to: x.to, strand: x.strand, existing: x.existing, orf: false, protein: x.protein == Some(true), accession: x.accession };
        let mut all: Vec<Found> = fd::detect(&d, fd::feature_library(), Some(0.95)).into_iter().map(to_found).collect();
        all.extend(fd::detect_proteins(&d, fd::protein_features(), None, None).into_iter().map(to_found));
        all.extend(fd::detect_tags(&d, fd::protein_tags()).into_iter().map(to_found));
        all.sort_by_key(|x| x.from);
        if self.orfs {
            let end = |from: i64, to: i64| if to <= from { n } else { to };
            let opts = orfs::OrfOpts { min_codons: self.min_codons.max(0) as usize, circular: doc.circular, ..Default::default() };
            let found = orfs::find_orfs(&doc.seq.to_uppercase(), &opts);
            let mut extra: Vec<Found> = found.iter().map(|o| Found { name: format!("ORF ({} aa)", o.codons.saturating_sub(1)), kind: "CDS".into(), from: o.from, to: o.to, strand: o.strand, existing: false, orf: true, protein: false, accession: None }).collect();
            for x in extra.iter_mut() {
                let len = (x.to - x.from).abs().max(3);
                let covered = all.iter().any(|r| !r.orf && end(r.from, r.to).min(end(x.from, x.to)) - r.from.max(x.from) > len / 2);
                x.existing = covered || doc.features.iter().any(|f| f.r#type == "CDS" && f.strand == x.strand && f.locations.iter().any(|l| l.from == x.from && l.to == x.to));
            }
            all.extend(extra);
            all.sort_by_key(|x| x.from);
        }
        self.picked = all.iter().enumerate().filter(|(_, x)| !x.existing && !x.orf).map(|(i, _)| i).collect();
        self.results = Some(all);
        self.message.clear();
    }
    /// "Select all new".
    pub fn select_all_new(&mut self) { if let Some(r) = &self.results { self.picked = r.iter().enumerate().filter(|(_, x)| !x.existing).map(|(i, _)| i).collect(); } }
    pub fn toggle(&mut self, i: usize, on: bool) { if on { self.picked.insert(i); } else { self.picked.remove(&i); } }
    /// The annotations to add for the ticked rows (`/label` and a note saying how it was found).
    pub fn features_to_add(&self) -> Vec<Feature> {
        let Some(r) = &self.results else { return vec![] };
        self.picked.iter().filter_map(|&i| r.get(i)).map(|x| {
            let mut q = Quals::new();
            q.set("label", vec![x.name.clone()]);
            q.set("note", vec![if x.protein { format!("recognised by its protein ({})", x.accession.clone().unwrap_or_else(|| "reference protein".into())) } else { "found by feature detection".into() }]);
            Feature::new(&x.kind, &x.name, x.strand, vec![Part::new(x.from, x.to, x.strand)], q)
        }).collect()
    }
    /// After adding: "Added 3 annotations."
    pub fn added_message(k: usize) -> String { format!("Added {} annotation{}.", k, if k == 1 { "" } else { "s" }) }
    /// The Where column: `from+1 .. to` (a stretch to the origin ends at the length) and "(reverse)".
    pub fn where_text(x: &Found, n: i64) -> String { format!("{}..{}{}", x.from + 1, if x.to == 0 { n } else { x.to }, if x.strand < 0 { " (reverse)" } else { "" }) }

    /// Draw it; returns the annotations the person asked to add (call `Model::add_features` with them, then `detect` again).
    pub fn show(&mut self, ui: &mut Ui, doc: &Doc) -> Option<Vec<Feature>> {
        let p = pal(ui.ctx());
        let mut add = None;
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut o = self.orfs;
            if widgets::checkbox(ui, &mut o, "Also list open reading frames of at least").clicked() { self.orfs = o; if self.results.is_some() { self.detect(doc); } }
            if TextInput::new(&mut self.min_text).width(64.0).show(ui).changed() {
                let v: i64 = self.min_text.trim().parse().unwrap_or(100);
                self.min_codons = v.max(30);
            }
            ui.label(egui_text("codons", p.ink));
        });
        ui.add_space(4.0);
        let mut job = LayoutJob::default();
        let f = |bold: bool| TextFormat { font_id: if bold { theme::semibold(12.0) } else { theme::font(12.0) }, color: p.muted, line_height: Some(18.0), ..Default::default() };
        job.append("Choose ", 0.0, f(false));
        job.append("Sequence > Find Known Features", 0.0, f(true));
        job.append(&format!(" to look for {} common features, peptide tags and well-known proteins on both strands. A match must be the whole feature, with only a few base changes.", fd::feature_library().len()), 0.0, f(false));
        job.wrap.max_width = ui.available_width();
        ui.label(job);
        if !self.message.is_empty() { ui.add_space(4.0); ui.label(egui_text(&self.message, p.ink)); }
        let n = doc.seq.len() as i64;
        let mut toggles: Vec<(usize, bool)> = vec![];
        if let Some(r) = self.results.clone() {
            if r.is_empty() { ui.add_space(4.0); ui.label(egui_text("No features from the library were found.", p.muted)); }
            else {
                let cols = [Col::new("Add", 60.0), Col::new("Feature", 0.0), Col::new("Type", 140.0), Col::new("Where", 200.0)];
                tables::header(ui, &cols);
                for (i, x) in r.iter().enumerate() {
                    let color = if x.existing { Some(p.muted) } else { None };
                    let name = if x.existing { format!("{}  already annotated", x.name) } else { x.name.clone() };
                    let mut on = self.picked.contains(&i);
                    let cells = [tables::Cell::check(&mut on, !x.existing), tables::Cell::text(&name).color(color), tables::Cell::text(&x.kind).color(color), tables::Cell::text(&Self::where_text(x, n)).color(color)];
                    let resp = tables::row(ui, &cols, false, cells);
                    if resp.changed { toggles.push((i, on)); }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if Btn::new(&format!("Add {} selected", self.picked.len())).primary().enabled(!self.picked.is_empty()).show(ui).clicked() {
                        let feats = self.features_to_add();
                        self.message = Self::added_message(feats.len());
                        add = Some(feats);
                    }
                    if Btn::new("Select all new").show(ui).clicked() { self.select_all_new(); }
                });
            }
        }
        for (i, on) in toggles { self.toggle(i, on); }
        ui.add_space(8.0);
        add
    }
}

fn egui_text(s: &str, c: Color32) -> eframe::egui::RichText { eframe::egui::RichText::new(s).font(theme::font(13.0)).color(c) }
