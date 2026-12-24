//! Sanger edit inference pane (ICE / TIDE style): control and edited .ab1 plus the guide; the logic is `clonebio_core::crispr::ice`.
use super::shared::*;
use crate::{theme::{self, pal}, views::tools::{kit, PaneHost}, widgets::scroll_area};
use clonebio_core::crispr::ice::{self, IceFilesRequest, IceOptions, IceResult};
use eframe::egui::{self, Ui};

#[derive(Default)]
pub struct IcePane { control: String, edited: String, guide: String, donor: String, res: Option<Result<IceResult, String>> }

impl IcePane {
    /// Screenshots and layout checks: a finished analysis (made-up numbers in the shape of a real result).
    pub fn demo(&mut self) {
        use clonebio_core::crispr::ice::Contribution;
        let c = |l: &str, size: i32, percent: f64, oof: bool| Contribution { label: l.into(), size, percent, out_of_frame: oof };
        self.control = "control.ab1".into(); self.edited = "edited.ab1".into(); self.guide = "GTCCTATGGCTCAACGGAAT".into();
        self.res = Some(Ok(IceResult { indel_percent: 52.4, knockout_score: 44.1, knockin_percent: 0.0, wild_type_percent: 47.6, r_squared: 0.962, guide_strand: 1, cut_control: 117, cut_edited: 117, window_used: 80,
            contributions: vec![c("0", 0, 47.6, false), c("-2", -2, 21.3, true), c("+1", 1, 14.8, true), c("-3", -3, 8.3, false), c("-7", -7, 5.9, true), c("-12", -12, 2.1, false)],
            warnings: vec!["The edited trace has a noisier tail than the control: the last 12 bases of the window were down-weighted.".into()] }));
    }
    pub fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        scroll_area(ui, "ice-scroll", true, false, |ui| pad(ui, |ui| {
            let sel = host.selection().filter(|(a, b)| (17..=30).contains(&(b - a)) && *b <= host.doc().seq.len());
            let ready = !self.control.trim().is_empty() && !self.edited.trim().is_empty() && !self.guide.trim().is_empty();
            let (mut go, mut use_sel) = (false, false);
            form(ui, |f| {
                f.path("Control .ab1", &mut self.control, "Trace files", &["ab1", "abi"]);
                f.path("Edited .ab1", &mut self.edited, "Trace files", &["ab1", "abi"]);
                f.mono("Guide spacer", &mut self.guide, 300.0, "20 bases, 5′→3′, without the PAM");
                if sel.is_some() { use_sel = f.button("Use selection", false, true); }
                f.wide("Knock-in sequence (optional)", &mut self.donor, 560.0, "expected edited sequence spanning the cut", true);
                f.end_row();
                go = f.button("Infer edits", true, ready);
            });
            if use_sel { if let Some((a, b)) = sel { self.guide = host.doc().seq[a..b].to_string(); } }
            if go {
                self.res = Some(ice::analyze_files(&IceFilesRequest { control_path: self.control.trim().into(), edited_path: self.edited.trim().into(), options: IceOptions { guide: self.guide.clone(), donor: if self.donor.trim().is_empty() { None } else { Some(self.donor.clone()) }, ..Default::default() } }));
            }
            ui.add_space(8.0);
            kit::para(ui, "Decomposes the edited trace into the control trace shifted by each indel (deletions to 30, insertions to 10 bases; 80-base window), by non-negative least squares, as ICE and TIDE do. Knockout score is the share of out-of-frame or 21+ base indels. Below about 5% is noise; a low R² means do not trust the numbers.", theme::font(12.0), p.muted, 18.0);
            match &self.res {
                None => {}
                Some(Err(e)) => kit::error(ui, e),
                Some(Ok(r)) => result(ui, r),
            }
        }));
    }
}
fn result(ui: &mut Ui, r: &IceResult) {
    let p = pal(ui.ctx());
    ui.add_space(8.0);
    let mut stats = vec![("Indel %".to_string(), format!("{:.1}", r.indel_percent)), ("Knockout score".into(), format!("{:.1}", r.knockout_score)), ("R²".into(), format!("{:.3}", r.r_squared))];
    if r.knockin_percent > 0.0 { stats.push(("Knock-in %".into(), format!("{:.1}", r.knockin_percent))) }
    kit::stat_grid(ui, &stats);
    ui.add_space(8.0);
    kit::h3(ui, "Alleles", 13.0, 0.0, 4.0);
    for c in &r.contributions {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(56.0, 18.0), egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(&c.label).font(theme::mono(12.5)).color(p.ink)));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(260.0, 12.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 3.0, p.panel);
            let w = (rect.width() * (c.percent / 100.0) as f32).clamp(0.0, rect.width());
            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())), 3.0, if c.size == 0 { p.muted } else if c.out_of_frame { p.accent } else { p.accent_a(120.0) });
            ui.label(egui::RichText::new(format!("{:.1}%{}", c.percent, if c.size != 0 && c.out_of_frame { "  out of frame" } else { "" })).font(theme::font(12.0)).color(p.muted));
        });
    }
    kit::help(ui, &format!("Cut after control base {} (guide on the {} strand of the read). {} bases fitted.", r.cut_control, if r.guide_strand > 0 { "forward" } else { "reverse" }, r.window_used));
    kit::warn_list(ui, &r.warnings);
}
