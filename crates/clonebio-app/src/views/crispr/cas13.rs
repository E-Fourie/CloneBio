//! Cas13 guide design pane (LwaCas13a, RfxCas13d): the logic is `clonebio_core::crispr::cas13`.
use super::shared::*;
use crate::{theme::{self, pal}, views::{tools::{kit, PaneHost}, workbench::tables::{self, Cell, Col}}, widgets::scroll_area};
use clonebio_core::crispr::cas13::{self, Cas13Guide, Cas13Request, Cas13Result};
use eframe::egui::Ui;

pub struct Cas13Pane { enzyme: usize, spacer: String, min_gc: String, max_gc: String, pfs: bool, dr: String, res: Option<Result<Cas13Result, String>>, picked: Option<usize>, made_for: Option<(usize, String)> }
impl Default for Cas13Pane { fn default() -> Self { Cas13Pane { enzyme: 1, spacer: String::new(), min_gc: "30".into(), max_gc: "70".into(), pfs: false, dr: String::new(), res: None, picked: None, made_for: None } } }

impl Cas13Pane {
    pub fn demo_pick(&mut self, i: usize) { self.picked = Some(i); }
    pub fn demo_run(&mut self, host: &dyn PaneHost) { self.run(host) }
    fn run(&mut self, host: &dyn PaneHost) {
        let d = host.doc();
        let sel = host.selection().filter(|(a, b)| b > a && *b <= d.seq.len());
        let target = match sel { Some((a, b)) => d.seq[a..b].to_string(), None => d.seq.clone() };
        let mut req = Cas13Request { target, enzyme: if self.enzyme == 0 { "lwacas13a" } else { "rfxcas13d" }.into(), require_pfs: self.pfs, min_gc: parse_f(&self.min_gc, 30.0) / 100.0, max_gc: parse_f(&self.max_gc, 70.0) / 100.0, top: 400, ..Default::default() };
        if !self.spacer.trim().is_empty() { req.spacer_len = Some(parse_usize(&self.spacer, 0)) }
        if !self.dr.trim().is_empty() { req.direct_repeat = Some(self.dr.clone()) }
        // the sequence is read as the cDNA of the target RNA; a selection narrows it
        self.res = Some(if req.target.len() > 30_000 { Err("That is too long for this pane (30,000 bases): select the transcript region you want.".into()) } else { cas13::design(&req) });
        self.picked = None;
        self.made_for = Some((d.seq.len(), d.name.clone()));
    }
    pub fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        pad(ui, |ui| {
            let mut go = false;
            form(ui, |f| {
                f.drop("Enzyme", "cas13-enz", &mut self.enzyme, &["LwaCas13a (28 nt)", "RfxCas13d / CasRx (30 nt)"]);
                f.text("Spacer nt", &mut self.spacer, 76.0, "auto");
                f.range("GC %", &mut self.min_gc, &mut self.max_gc);
                f.check("Require 3′ PFS = H", &mut self.pfs);
                f.text("Direct repeat", &mut self.dr, 260.0, "optional: your enzyme's DR");
                go = f.button("Design guides", true, true);
            });
            if go { self.run(&*host); }
            ui.add_space(8.0);
            kit::para(ui, "Targets the open sequence (read as the cDNA of the RNA), or the selection. Spacers are the reverse complement of the target site. GC, poly-U, accessibility and the rank are heuristics, not predicted knockdown; the Wessels 2020 model is not included. PFS is a soft preference except where you require it.", theme::font(12.0), p.muted, 18.0);
        });
        let Some(res) = &self.res else { return empty(ui, "Press Design guides.") };
        let r = match res { Ok(r) => r, Err(e) => return kit::error(ui, e) };
        let cols = [Col::new("Site", 92.0), Col::new("Spacer 5′→3′", 240.0), Col::new("GC", 48.0), Col::new("Access.", 74.0), Col::new("Score", 62.0), Col::new("Notes", 0.0)];
        let (left, right) = split(ui, 640.0);
        let mut pick = None;
        ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(left), |ui| {
            help(ui, &format!("{}: {} sites, {} pass the filters. Best first.", r.enzyme, r.candidates, r.passing));
            tables::header(ui, &cols);
            rows_area(ui, "cas13-table", |ui| {
                for (i, g) in r.guides.iter().enumerate() {
                    let dim = if g.issues.is_empty() { None } else { Some(p.muted) };
                    let cells = [Cell::text(&format!("{}..{}", g.start, g.end)).color(dim), Cell::text(&g.spacer).mono().color(dim), Cell::text(&format!("{:.0}%", g.gc * 100.0)).color(dim), Cell::text(&format!("{:.2}", g.accessibility)).color(dim), Cell::text(&format!("{:.0}", g.score)).color(dim), Cell::text(&g.issues.join("; ")).small().color(Some(p.muted))];
                    let o = tables::row(ui, &cols, self.picked == Some(i), cells);
                    if o.resp.clicked() { pick = Some(i); }
                }
            });
        });
        if let Some(i) = pick { self.picked = Some(i); if let Some(g) = r.guides.get(i) { let off = self.offset(&*host); host.select(off + g.start - 1, off + g.end); } }
        let Some(g) = self.picked.and_then(|i| r.guides.get(i)).cloned() else { return ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(right), |ui| empty(ui, "Click a guide to see its oligos. It is selected on the map.")).inner };
        ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(right), |ui| scroll_area(ui, "cas13-detail", true, false, |ui| pad(ui, |ui| detail(ui, &g, r.notes.as_slice()))));
    }
    fn offset(&self, host: &dyn PaneHost) -> usize { host.selection().filter(|(a, b)| b > a).map_or(0, |(a, _)| a) }
}
fn detail(ui: &mut Ui, g: &Cas13Guide, notes: &[String]) {
    kit::h3(ui, &g.spacer, 14.0, 2.0, 4.0);
    kit::help(ui, &format!("{} Accessibility {:.2} (heuristic: share of the site outside a stem found by a greedy stem finder).", g.pfs_note, g.accessibility));
    copy_row(ui, "Spacer (RNA)", &g.spacer);
    copy_row(ui, "Spacer (DNA)", &g.spacer_dna);
    copy_row(ui, "Oligo top", &g.oligo_top);
    copy_row(ui, "Oligo bottom", &g.oligo_bottom);
    if let Some(f) = &g.full_crrna { copy_row(ui, "Full crRNA", f); }
    if g.off_target_count > 0 { kit::help(ui, &format!("{} other site(s) within the mismatch limit in the transcripts you gave.", g.off_target_count)); }
    for n in notes { kit::help(ui, n); }
}
