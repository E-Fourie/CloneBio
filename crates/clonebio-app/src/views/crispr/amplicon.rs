//! Amplicon NGS pane: editing outcomes from FASTQ; the logic is `clonebio_core::crispr::amplicon`.
use super::shared::*;
use crate::{theme::{self, pal}, views::{tools::{kit, PaneHost}, workbench::tables::{self, Cell, Col}}, widgets::{scroll_area, Btn}};
use clonebio_core::crispr::amplicon::{self, AmpliconRequest, AmpliconResult};
use eframe::egui::Ui;
use std::sync::mpsc;

enum Job { Idle, Running(mpsc::Receiver<Result<AmpliconResult, String>>), Done(Box<AmpliconResult>), Failed(String) }
pub struct AmpliconPane { r1: String, r2: String, reference: String, use_doc: bool, guide: String, cut: String, donor: String, window: String, min_q: String, job: Job }
impl Default for AmpliconPane { fn default() -> Self { AmpliconPane { r1: String::new(), r2: String::new(), reference: String::new(), use_doc: true, guide: String::new(), cut: String::new(), donor: String::new(), window: "3".into(), min_q: "0".into(), job: Job::Idle } } }

impl AmpliconPane {
    /// Screenshots and layout checks: analyse a small made-up read set against the plasmid's first 160 bases.
    pub fn demo(&mut self) {
        use clonebio_core::crispr::amplicon::Fq;
        let docs = clonebio_core::formats::parse_genbank(clonebio_core::examples::PLASMID_GB);
        let reference: String = docs[0].seq.chars().take(160).collect();
        let cut = 80;
        let fq = |s: String| Fq { qual: vec![b'I'; s.len()], seq: s.into_bytes() };
        let mut reads = vec![];
        for i in 0..400 {
            let r = &reference;
            let s = match i % 20 { 0..=10 => r.clone(), 11..=14 => format!("{}{}", &r[..cut - 1], &r[cut + 1..]), 15..=16 => format!("{}A{}", &r[..cut], &r[cut..]), 17 => format!("{}{}", &r[..cut - 3], &r[cut + 4..]), 18 => format!("{}T{}", &r[..cut - 8], &r[cut - 7..]), _ => format!("{}{}", &r[..cut], &r[cut + 12..]) };
            reads.push(fq(s));
        }
        let req = AmpliconRequest { reference: reference.clone(), cut_site: Some(cut), ..Default::default() };
        self.job = match amplicon::analyze_reads(&req, &reads, 0, 0) { Ok(r) => Job::Done(Box::new(r)), Err(e) => Job::Failed(e) };
        self.r1 = "reads_R1.fastq.gz".into();
    }
    fn start(&mut self, host: &dyn PaneHost, ctx: &eframe::egui::Context) {
        let d = host.doc();
        let reference = if self.use_doc { match host.selection().filter(|(a, b)| b > a && *b <= d.seq.len()) { Some((a, b)) => d.seq[a..b].to_string(), None => d.seq.clone() } } else { self.reference.clone() };
        let req = AmpliconRequest {
            reference, guide: if self.guide.trim().is_empty() { None } else { Some(self.guide.clone()) }, cut_site: if self.cut.trim().is_empty() { None } else { self.cut.trim().parse().ok() },
            donor: if self.donor.trim().is_empty() { None } else { Some(self.donor.clone()) }, window: parse_usize(&self.window, 3), min_avg_quality: parse_f(&self.min_q, 0.0),
            fastq1: self.r1.trim().into(), fastq2: if self.r2.trim().is_empty() { None } else { Some(self.r2.trim().into()) }, ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || { let _ = tx.send(amplicon::analyze_files(&req)); repaint.request_repaint(); });
        self.job = Job::Running(rx);
    }
    pub fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        if let Job::Running(rx) = &self.job { if let Ok(r) = rx.try_recv() { self.job = match r { Ok(a) => Job::Done(Box::new(a)), Err(e) => Job::Failed(e) } } else { ui.ctx().request_repaint_after(std::time::Duration::from_millis(150)); } }
        scroll_area(ui, "amp-scroll", true, false, |ui| pad(ui, |ui| {
            let busy = matches!(self.job, Job::Running(_));
            let ready = !busy && !self.r1.trim().is_empty();
            let mut go = false;
            form(ui, |f| {
                f.path("Reads (R1)", &mut self.r1, "FASTQ", &["fastq", "fq", "gz"]);
                f.path("Mate (R2, optional)", &mut self.r2, "FASTQ", &["fastq", "fq", "gz"]);
                f.check("The amplicon is the open sequence (or the selection)", &mut self.use_doc);
                if !self.use_doc { f.wide("Amplicon", &mut self.reference, 560.0, "reference amplicon sequence", true); }
                f.end_row();
                f.text("Guide", &mut self.guide, 260.0, "spacer, or give a cut site");
                f.text("Cut site", &mut self.cut, 80.0, "base");
                f.text("Window ±", &mut self.window, 70.0, "");
                f.text("Min avg Q", &mut self.min_q, 70.0, "");
                f.wide("HDR donor amplicon (optional)", &mut self.donor, 560.0, "the amplicon as it is after HDR", true);
                f.end_row();
                go = f.button(if busy { "Analysing…" } else { "Analyse reads" }, true, ready);
            });
            if go { self.start(&*host, ui.ctx()); }
            ui.add_space(8.0);
            kit::para(ui, "Aligns each distinct read into the amplicon, counts changes that touch the window around the cut, and calls unmodified, indel, substitution-only, HDR and mixed reads. Pairs are merged over their overlap. With no cut site given, the guide is found in the amplicon on either strand.", theme::font(12.0), p.muted, 18.0);
            match &self.job {
                Job::Failed(e) => kit::error(ui, e),
                Job::Done(r) => show(ui, r),
                _ => {}
            }
        }));
    }
}
fn show(ui: &mut Ui, r: &AmpliconResult) {
    ui.add_space(8.0);
    let mut stats = vec![("Reads quantified".to_string(), format!("{} of {}", r.quantified, r.reads_in)), ("Unmodified %".into(), format!("{:.2}", r.unmodified_pct)), ("Indel %".into(), format!("{:.2}", r.indel_pct)), ("Frameshift % of indels".into(), format!("{:.1}", r.frameshift_pct_of_indels)), ("Substitution only %".into(), format!("{:.2}", r.substitution_only_pct))];
    if r.counts.hdr + r.counts.mixed_hdr_nhej > 0 || r.hdr_pct > 0.0 { stats.push(("HDR %".into(), format!("{:.2}", r.hdr_pct))); stats.push(("Mixed HDR+NHEJ %".into(), format!("{:.2}", r.mixed_pct))); }
    kit::stat_grid(ui, &stats);
    kit::help(ui, &format!("Cut between bases {} and {}; window {}..{}. {} did not align, {} did not span the window.", r.cut_site, r.cut_site + 1, r.window.0 + 1, r.window.1, r.unaligned, r.not_spanning_window));
    kit::h3(ui, "Top alleles (window around the cut; - deleted, lower case inserted)", 13.0, 6.0, 2.0);
    let cols = [Col::new("Class", 120.0), Col::new("Window", 220.0), Col::new("Reads", 70.0), Col::new("%", 60.0), Col::new("Events", 0.0)];
    tables::header(ui, &cols);
    for a in r.alleles.iter().take(15) { let _ = tables::row(ui, &cols, false, [Cell::text(&a.class), Cell::text(&a.window_sequence).mono(), Cell::text(&a.reads.to_string()), Cell::text(&format!("{:.2}", a.percent)), Cell::text(&a.events).small()]); }
    ui.add_space(6.0);
    #[cfg(any(target_os = "macos", windows))]
    if Btn::new("Save CSV and summary…").show(ui).clicked() {
        if let Some(f) = rfd::FileDialog::new().set_file_name("amplicon_editing").save_file() {
            let base = f.with_extension("").display().to_string();
            for (s, t) in [("alleles.csv", amplicon::alleles_csv(r)), ("positions.csv", amplicon::positions_csv(r)), ("indel_sizes.csv", amplicon::indel_sizes_csv(r)), ("summary.txt", amplicon::summary_text(r))] { let _ = std::fs::write(format!("{base}_{s}"), t); }
        }
    }
    if Btn::new("Copy summary").show(ui).clicked() { ui.ctx().copy_text(amplicon::summary_text(r)); }
    kit::warn_list(ui, &r.warnings);
}
