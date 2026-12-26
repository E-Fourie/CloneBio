//! Prime-editing pane: pegRNA and nicking guides (PE2 / PE3 / PE3b) for the selected edit; the logic is `clonebio_core::crispr::prime`.
use super::shared::*;
use crate::{theme::{self, pal}, views::{tools::{kit, PaneHost}, workbench::tables::{self, Cell, Col}}, widgets::scroll_area};
use clonebio_core::crispr::{self, prime::{self, Pegrna, PrimeRequest, PrimeResult}};
use eframe::egui::Ui;

pub struct PrimePane { new_seq: String, pam: usize, pbs: String, homology: String, motif: String, vector: usize, res: Option<Result<PrimeResult, String>>, picked: Option<usize> }
impl Default for PrimePane { fn default() -> Self { PrimePane { new_seq: String::new(), pam: 0, pbs: String::new(), homology: "10".into(), motif: String::new(), vector: 0, res: None, picked: None } } }
const PAMS: [&str; 3] = ["NGG", "NG", "NRN"];

impl PrimePane {
    pub fn demo_pick(&mut self, i: usize) { self.picked = Some(i); }
    pub fn demo_run(&mut self, host: &dyn PaneHost) { self.run(host) }
    fn run(&mut self, host: &dyn PaneHost) {
        let d = host.doc();
        let Some((a, b)) = host.selection().filter(|(a, b)| *b <= d.seq.len() && *a <= *b) else { self.res = Some(Err("Select the bases to change on the map (or put the cursor where a insertion goes) first.".into())); return };
        let mut req = PrimeRequest { target: d.seq.clone(), edit_start: a, ref_len: b - a, new_seq: self.new_seq.clone(), pam: PAMS[self.pam].into(), rtt_homology: parse_usize(&self.homology, 10), vector: crispr::vectors()[self.vector].id.into(), ..Default::default() };
        if !self.pbs.trim().is_empty() { req.pbs_len = Some(parse_usize(&self.pbs, 13)) }
        if !self.motif.trim().is_empty() { req.motif = Some(self.motif.clone()) }
        // the designer wants a window of sequence around the edit, not a whole genome
        let (lo, hi) = (a.saturating_sub(300), (b + 300).min(d.seq.len()));
        if d.circular && (lo > 0 || hi < d.seq.len()) { /* a window of a circle is treated as linear */ }
        req.target = d.seq[lo..hi].to_string(); req.edit_start = a - lo;
        self.res = Some(prime::design(&req));
        self.picked = None;
    }
    pub fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        pad(ui, |ui| {
            let mut go = false;
            let sel = host.selection().filter(|(a, b)| b >= a);
            let edit = match sel { Some((a, b)) if b > a => format!("Replace bases {}..{} with", a + 1, b), Some((a, _)) => format!("Insert after base {}", a), None => "Select the edit on the map".into() };
            let vn: Vec<&str> = crispr::vectors().iter().filter(|v| v.id != "custom").map(|v| v.name).collect();
            form(ui, |f| {
                f.mono(&edit, &mut self.new_seq, 220.0, "new bases (empty = delete)");
                f.drop("PAM", "pe-pam", &mut self.pam, &["NGG (SpCas9)", "NG (SpCas9-NG)", "NRN (SpRY)"]);
                f.text("PBS nt", &mut self.pbs, 70.0, "auto");
                f.text("RT homology", &mut self.homology, 90.0, "");
                f.drop("Clone into", "pe-vec", &mut self.vector, &vn);
                f.text("3′ motif", &mut self.motif, 220.0, "optional epegRNA motif");
                go = f.button("Design pegRNAs", true, true);
            });
            if go { self.run(&*host); }
            ui.add_space(8.0);
            kit::para(ui, "PE2 pegRNA with PE3 and PE3b nicking guides (rules from Anzalone 2019). PBS Tm is a DNA/DNA proxy; the rank is a heuristic, not an efficiency prediction. Use a dedicated predictor (PRIDICT, DeepPrime) to choose among finalists.", theme::font(12.0), p.muted, 18.0);
        });
        let Some(res) = &self.res else { return empty(ui, "Select the bases to change on the map, type what they become, then press Design pegRNAs.") };
        let r = match res { Ok(r) => r, Err(e) => return kit::error(ui, e) };
        let cols = [Col::new("±", 26.0), Col::new("Spacer", 170.0), Col::new("PAM", 64.0), Col::new("Nick→edit", 88.0), Col::new("PBS", 90.0), Col::new("RTT", 56.0), Col::new("PE3", 56.0), Col::new("Score", 0.0)];
        let (left, right) = split(ui, 640.0);
        let mut pick = None;
        ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(left), |ui| {
            help(ui, &format!("Edit {} — {} design{}.", r.edited_window, r.designs.len(), if r.designs.len() == 1 { "" } else { "s" }));
            tables::header(ui, &cols);
            rows_area(ui, "pe-table", |ui| {
                for (i, g) in r.designs.iter().enumerate() {
                    let pe3 = if g.ngrnas.iter().any(|n| n.kind == "PE3b") { "PE3b" } else if g.ngrnas.is_empty() { "—" } else { "PE3" };
                    let cells = [Cell::text(if g.strand > 0 { "+" } else { "−" }), Cell::text(&g.spacer).mono(), Cell::text(&g.pam).mono(), Cell::text(&format!("{}", g.nick_to_edit)), Cell::text(&format!("{} nt, {:.0}°C", g.pbs_len, g.pbs_tm)), Cell::text(&format!("{}", g.rtt_len)), Cell::text(pe3), Cell::text(&format!("{:.0}", g.score))];
                    if tables::row(ui, &cols, self.picked == Some(i), cells).resp.clicked() { pick = Some(i); }
                }
            });
        });
        if let Some(i) = pick { self.picked = Some(i); }
        let Some(g) = self.picked.and_then(|i| r.designs.get(i)).cloned() else { return ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(right), |ui| empty(ui, "Click a design to see the pegRNA, its oligos and the nicking guides.")).inner };
        ui.scope_builder(eframe::egui::UiBuilder::new().max_rect(right), |ui| scroll_area(ui, "pe-detail", true, false, |ui| pad(ui, |ui| detail(ui, &g, &r.notes))));
    }
}
fn detail(ui: &mut Ui, g: &Pegrna, notes: &[String]) {
    kit::h3(ui, "pegRNA", 14.0, 2.0, 4.0);
    kit::help(ui, &format!("Nick after base {} on the {} strand; the edit starts {} base(s) after it. {}", g.nick_after, if g.strand > 0 { "top" } else { "bottom" }, g.nick_to_edit, if g.edit_blocks_renicking { "The edit blocks re-nicking." } else { "The edited allele can be nicked again." }));
    copy_row(ui, "pegRNA (RNA)", &g.pegrna_rna);
    copy_row(ui, "pegRNA (DNA)", &g.pegrna_dna);
    copy_row(ui, "Spacer top", &g.spacer_oligo_top); copy_row(ui, "Spacer bottom", &g.spacer_oligo_bottom);
    copy_row(ui, "Ext. top", &g.extension_oligo_top); copy_row(ui, "Ext. bottom", &g.extension_oligo_bottom);
    for w in &g.warnings { kit::help(ui, w); }
    for n in notes { kit::help(ui, n); }
    if !g.ngrnas.is_empty() { kit::h3(ui, "Nicking guides (ngRNA)", 13.0, 8.0, 2.0); }
    for n in &g.ngrnas {
        kit::body(ui, &format!("{} · {} {} · nicks {} nt from the pegRNA nick", n.kind, n.spacer, n.pam, n.distance));
        copy_row(ui, "ngRNA top", &n.oligo_top); copy_row(ui, "ngRNA bottom", &n.oligo_bottom);
    }
    if ui.button("Copy every oligo as a table").clicked() {
        let mut t = format!("pegRNA_spacer_top\t{}\npegRNA_spacer_bottom\t{}\npegRNA_ext_top\t{}\npegRNA_ext_bottom\t{}\n", g.spacer_oligo_top, g.spacer_oligo_bottom, g.extension_oligo_top, g.extension_oligo_bottom);
        for (i, n) in g.ngrnas.iter().enumerate() { t += &format!("ngRNA{0}_{1}_top\t{2}\nngRNA{0}_{1}_bottom\t{3}\n", i + 1, n.kind, n.oligo_top, n.oligo_bottom) }
        ui.ctx().copy_text(t);
    }
}
