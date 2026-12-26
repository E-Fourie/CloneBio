//! The CRISPR pane of the Sequence workbench dock: find guides for a nuclease, check them against the open sequence (and a genome you
//! point it at), choose one, and take it away as features, a selection on the map, or cloning oligos. The logic is `clonebio_core::crispr`.
use self::shared::form;
use crate::{theme::{self, pal}, views::{tools::{kit, Pane, PaneHost}, workbench::tables::{self, Cell, Col}}, widgets::{self, dropdown, scroll_area, Btn, TextInput}};
use clonebio_core::{
    crispr::{self, genome, FinderOpts, Guide, Hit},
    formats::{Feature, Quals},
    location::Part,
};
use eframe::egui::{self, Ui};
use std::sync::{mpsc, Arc};

mod amplicon;
mod cas13;
mod ice;
mod prime;
mod shared;

/// The five parts of the CRISPR pane.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode { #[default] Guides, Cas13, Prime, Ice, Amplicon }
impl Mode { pub const ALL: [Mode; 5] = [Mode::Guides, Mode::Cas13, Mode::Prime, Mode::Ice, Mode::Amplicon]; pub const LABELS: [&'static str; 5] = ["Guides", "Cas13", "Prime editing", "Sanger ICE", "Amplicon NGS"]; }

/// What the pane asks of the workbench besides what `PaneHost` offers.
#[derive(Clone, Debug, PartialEq)]
pub enum Out { /** open the Primers pane's New primer form with this name and sequence */ Primer(String, String) }

enum Job { Idle, Running(mpsc::Receiver<Result<Vec<genome::GenomeHit>, String>>), Done(Vec<genome::GenomeHit>), Failed(String) }

pub struct CrisprPane {
    pub mode: Mode,
    cas13: cas13::Cas13Pane,
    prime: prime::PrimePane,
    ice: ice::IcePane,
    amplicon: amplicon::AmpliconPane,
    nuc: usize,
    vector: usize,
    scope_sel: bool,
    min_gc: String,
    max_gc: String,
    poly_t: bool,
    stems: bool,
    show_all: bool,
    guides: Vec<Guide>,
    /// doc length and topology the list was made for (the list is made again when they change)
    made_for: Option<(usize, bool, usize, String)>,
    picked: Option<usize>,
    /// MIT / CFD specificity of the picked guide within the open sequence
    local: Option<(usize, Vec<Hit>)>,
    editor: usize,
    // genome scan
    path: String,
    circular: bool,
    max_mm: String,
    dna_bulge: bool,
    rna_bulge: bool,
    job: Job,
    out: Vec<Out>,
    note: String,
    /// screenshot helper: the guide to pick (and score) once the list exists
    pub demo_pick: Option<usize>,
    /// screenshot helper: run the design of the current mode on the first frame
    pub demo_go: bool,
}

impl Default for CrisprPane {
    fn default() -> Self {
        CrisprPane { mode: Mode::Guides, cas13: Default::default(), prime: Default::default(), ice: Default::default(), amplicon: Default::default(), nuc: 0, vector: 0, scope_sel: false, min_gc: "40".into(), max_gc: "70".into(), poly_t: true, stems: true, show_all: false, guides: vec![], made_for: None, picked: None, local: None, editor: 0,
            path: String::new(), circular: false, max_mm: "4".into(), dna_bulge: false, rna_bulge: false, job: Job::Idle, out: vec![], note: String::new(), demo_pick: None, demo_go: false }
    }
}

fn nuc_names() -> Vec<String> { crispr::nucleases().iter().map(|n| format!("{} ({})", n.label(), n.pam)).collect() }

impl CrisprPane {
    pub fn take_out(&mut self) -> Vec<Out> { std::mem::take(&mut self.out) }

    /// The guides for the document (and, when asked, only inside the selection).
    pub fn find(&mut self, host: &dyn PaneHost) {
        let d = host.doc();
        let nuc = &crispr::nucleases()[self.nuc];
        let region = if self.scope_sel { host.selection().filter(|(a, b)| b > a).map(|(a, b)| clonebio_core::dna::Range { from: a as i64, to: b as i64 }) } else { None };
        let o = FinderOpts {
            circular: d.circular, min_gc: self.min_gc.trim().parse::<f64>().unwrap_or(40.0) / 100.0, max_gc: self.max_gc.trim().parse::<f64>().unwrap_or(70.0) / 100.0,
            forbid_poly_t: self.poly_t, max_stem: if self.stems { 4 } else { 0 }, region,
        };
        self.guides = crispr::find_guides(&d.seq, nuc, &o);
        self.made_for = Some((d.seq.len(), d.circular, self.nuc, d.name.clone()));
        self.picked = None; self.local = None;
        if let Some(i) = self.demo_pick.take() { if let Some(g) = self.guides.iter().position(|g| g.passes()).map(|f| f + i) { self.picked = Some(g); let gd = &self.guides[g]; self.local = Some((g, crispr::scan_sequence(&d.seq, d.circular, &gd.spacer, 4, "NRG", None))); } }
    }

    fn feature_of(&self, g: &Guide, n: usize) -> Feature {
        let nuc = &crispr::nucleases()[self.nuc];
        let mut q = Quals::new();
        q.set("label", vec![format!("gRNA {}", &g.spacer[..g.spacer.len().min(8)])]);
        q.set("note", vec![format!("{} guide {} PAM {}, cut after base {}", nuc.name, g.spacer, g.pam, g.cut)]);
        let st = g.strand as i64;
        let (f, t) = (g.range.from, if g.range.to == 0 { n as i64 } else { g.range.to });
        let parts = if g.range.wraps() { vec![Part::new(f, n as i64, st), Part::new(0, t, st)] } else { vec![Part::new(f, t, st)] };
        let mut ft = Feature::new("misc_feature", &format!("gRNA {}", &g.spacer[..g.spacer.len().min(8)]), st, parts, q);
        if g.range.wraps() { ft.loc_op = Some("join".into()); }
        ft
    }

    fn start_genome(&mut self, guide: &str, nuc_idx: usize, ctx: &egui::Context) {
        let n = &crispr::nucleases()[nuc_idx];
        let (path, circ, g) = (self.path.trim().to_string(), self.circular, guide.to_string());
        let mm = self.max_mm.trim().parse::<usize>().unwrap_or(4).min(5);
        let (r, d) = (usize::from(self.rna_bulge), usize::from(self.dna_bulge));
        let (pam, five, l) = (n.pam, n.pam_five_prime, n.spacer_len);
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        let tx = Arc::new(tx);
        std::thread::spawn(move || {
            let res = (|| {
                let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not read {path}: {e}"))?;
                let recs = genome::parse_fasta(&text, circ);
                if recs.is_empty() { return Err("No FASTA records were found in that file.".to_string()) }
                let ix = genome::Index::build(recs, pam, five, l, mm.max(1))?;
                let mut hits = ix.search(&g, mm)?;
                if r + d > 0 { hits.extend(ix.search_bulges(&g, mm, d, r)?) }
                Ok(hits)
            })();
            let _ = tx.send(res);
            repaint.request_repaint();
        });
        self.job = Job::Running(rx);
    }
}

fn chip_text(ui: &mut Ui, s: &str, color: egui::Color32) { ui.label(egui::RichText::new(s).font(theme::font(12.0)).color(color)); }

impl CrisprPane {
    /// Tests and screenshots: run the design of the current mode (Cas13 and Prime) on the host's sequence and selection.
    pub fn demo_run(&mut self, host: &dyn PaneHost) { match self.mode { Mode::Cas13 => self.cas13.demo_run(host), Mode::Prime => self.prime.demo_run(host), _ => {} } }
    fn guides_ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        let (n, circ, name) = { let d = host.doc(); (d.seq.len(), d.circular, d.name.clone()) };
        if self.made_for.as_ref().is_some_and(|m| m.0 != n || m.1 != circ || m.3 != name) { self.made_for = None; self.guides.clear(); self.picked = None; self.local = None; }
        if self.made_for.is_none() && n > 0 && n <= 2_000_000 && host.doc().molecule == "DNA" { self.find(&*host); }
        // a finished genome job
        if let Job::Running(rx) = &self.job {
            if let Ok(r) = rx.try_recv() { self.job = match r { Ok(h) => Job::Done(h), Err(e) => Job::Failed(e) }; } else { ui.ctx().request_repaint_after(std::time::Duration::from_millis(150)); }
        }
        let mut do_find = false;
        let mut pick: Option<usize> = None;
        let mut add: Vec<usize> = vec![];
        let mut show: Option<usize> = None;
        let mut score = false;
        // controls
        ui.add_space(8.0);
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(14, 0)).show(ui, |ui| {
            let names = nuc_names();
            let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
            form(ui, |f| {
                if f.drop("Nuclease", "crispr-nuc", &mut self.nuc, &refs) { do_find = true; }
                if f.check("Only inside the selection", &mut self.scope_sel) { do_find = true; }
                if f.range("GC %", &mut self.min_gc, &mut self.max_gc) { do_find = true; }
                if f.check("No TTTT", &mut self.poly_t) { do_find = true; }
                if f.check("No hairpin stems", &mut self.stems) { do_find = true; }
                f.check("Show failing guides", &mut self.show_all);
            });
            ui.add_space(8.0);
            let nuc = &crispr::nucleases()[self.nuc];
            let pass = self.guides.iter().filter(|g| g.passes()).count();
            kit::para(ui, &format!("{} guides for {} on both strands{}; {} pass the filters. PAMs and weights are recorded in data/crispr-SOURCES.txt; GC, TTTT and stem limits are common conventions, not rules.", self.guides.len(), nuc.name, if circ { " (circular, guides can cross the origin)" } else { "" }, pass), theme::font(12.0), p.muted, 18.0);
        });
        if do_find { self.find(&*host); }
        ui.add_space(4.0);
        // table (left) and the picked guide (right)
        let visible: Vec<usize> = (0..self.guides.len()).filter(|&i| self.show_all || self.guides[i].passes()).collect();
        let cols = [Col::new("Where", 100.0), Col::new("±", 28.0), Col::new("Spacer 5′→3′", 190.0), Col::new("PAM", 64.0), Col::new("GC", 52.0), Col::new("Notes", 0.0)];
        let (left, right) = shared::split(ui, (ui.available_width() * 0.5).clamp(420.0, 640.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            tables::header(ui, &cols);
            shared::rows_area(ui, "crispr-table", |ui| {
                if visible.is_empty() { ui.add_space(10.0); kit::para(ui, if n == 0 { "Open or paste a sequence first." } else { "No guides pass. Try another nuclease or loosen the filters." }, theme::font(13.0), p.muted, 19.5); }
                for &i in &visible {
                    let g = &self.guides[i];
                    let dim = if g.passes() { None } else { Some(p.muted) };
                    let end = if g.range.to == 0 { n as i64 } else { g.range.to };
                    let where_ = format!("{}..{}", g.range.from + 1, end);
                    let cells = [Cell::text(&where_).color(dim), Cell::text(if g.strand > 0 { "+" } else { "−" }).color(dim), Cell::text(&g.spacer).mono().color(dim), Cell::text(&g.pam).mono().color(dim),
                        Cell::text(&format!("{:.0}%", g.gc * 100.0)).color(dim), Cell::text(&g.issues.join("; ")).small().color(Some(p.muted))];
                    let o = tables::row(ui, &cols, self.picked == Some(i), cells);
                    if o.resp.clicked() { pick = Some(i); }
                    if o.resp.double_clicked() { show = Some(i); }
                }
            });
        });
        if let Some(i) = pick { self.picked = Some(i); self.local = None; if let Some(g) = self.guides.get(i) { host.select(g.range.from as usize, if g.range.wraps() { n } else { g.range.to as usize }); } }
        if let Some(i) = show { if let Some(g) = self.guides.get(i) { host.select(g.range.from as usize, if g.range.wraps() { n } else { g.range.to as usize }); } }
        // detail
        let Some(gi) = self.picked.filter(|&i| i < self.guides.len()) else {
            ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| shared::empty(ui, "Click a guide to see its cloning oligos and off-target sites. Double-click selects it on the map."));
            return
        };
        let g = self.guides[gi].clone();
        let nuc = crispr::nucleases()[self.nuc].clone();
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| scroll_area(ui, "crispr-detail", true, false, |ui| {
            egui::Frame::NONE.inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                kit::h3(ui, &format!("{} {}", g.spacer, g.pam), 15.0, 2.0, 4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if Btn::new("Add as annotation").show(ui).clicked() { add.push(gi); }
                    if Btn::new("Add all that pass").show(ui).clicked() { add = visible.iter().copied().filter(|&i| self.guides[i].passes()).collect(); }
                    if Btn::new("Check against this sequence").show(ui).clicked() { score = true; }
                });
                // oligos
                ui.add_space(6.0);
                let vnames: Vec<&str> = crispr::vectors().iter().map(|v| v.name).collect();
                ui.horizontal(|ui| { chip_text(ui, "Clone into", p.muted); dropdown(ui, "crispr-vec", &mut self.vector, &vnames); });
                let v = &crispr::vectors()[self.vector];
                if v.id == "custom" { kit::help(ui, "Custom overhangs are not entered in this pane yet; use the command line (clonebio crispr-guides) or pick a vector."); }
                else {
                    let o = crispr::oligos(&g.spacer, v, false, None, None);
                    kit::help(ui, &format!("{} digest, 5′→3′. {}{}", v.enzyme, if o.added_g { "A G was added because the spacer does not start with one (U6 transcription). " } else { "" }, if v.source.starts_with("check") { "Check the plasmid map for its overhangs." } else { v.source }));
                    for (lab, seq) in [("Top", &o.top), ("Bottom", &o.bottom)] {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_sized([60.0, 18.0], egui::Label::new(egui::RichText::new(lab).font(theme::semibold(12.0)).color(p.muted)));
                            kit::seq_text(ui, seq, 0, 13.0, None);
                            if Btn::new("Copy").small().show(ui).clicked() { ui.ctx().copy_text(seq.clone()); }
                            if Btn::new("To Primers").small().show(ui).clicked() { self.out.push(Out::Primer(format!("gRNA_{}_{}", &g.spacer[..6.min(g.spacer.len())], lab.to_lowercase()), seq.clone())); }
                        });
                    }
                    if Btn::new("Copy both as a table").small().show(ui).clicked() {
                        ui.ctx().copy_text(format!("gRNA_{0}_top\t{1}\ngRNA_{0}_bottom\t{2}\n", &g.spacer[..6.min(g.spacer.len())], o.top, o.bottom));
                    }
                }
                // base editors (SpCas9, 20 nt)
                if nuc.spacer_len == 20 && !nuc.pam_five_prime {
                    ui.add_space(8.0);
                    let enames: Vec<&str> = crispr::editors().iter().map(|e| e.name).collect();
                    ui.horizontal(|ui| { chip_text(ui, "Base editor", p.muted); dropdown(ui, "crispr-ed", &mut self.editor, &enames); });
                    let e = &crispr::editors()[self.editor];
                    let w = crispr::editing_window(&g.spacer, e);
                    kit::help(ui, &if w.is_empty() { format!("No {} in positions {}-{} of this spacer, so this editor changes nothing here. Window from {}; check it for your editor variant.", e.from as char, e.window.0, e.window.1, e.source) }
                        else { format!("{} at spacer position{} {} ({} to {}){}. Window {}-{} from {}; positions count from the 5′ end of the spacer.", w.len(), if w.len() == 1 { "" } else { "s" }, w.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "), e.from as char, e.to as char, if w.len() > 1 { "; more than one is a bystander edit" } else { "" }, e.window.0, e.window.1, e.source) });
                }
                // local off-targets
                if let Some((i, hits)) = &self.local { if *i == gi {
                    ui.add_space(8.0);
                    let others: Vec<&Hit> = hits.iter().filter(|h| !(h.mismatches.is_empty() && h.range.from == g.range.from && h.strand == g.strand)).collect();
                    let mit_sum: f64 = others.iter().map(|h| h.mit).sum();
                    let cfd_sum: f64 = others.iter().map(|h| h.cfd * 100.0).sum();
                    kit::h3(ui, "In this sequence", 13.0, 0.0, 2.0);
                    kit::help(ui, &format!("{} other site{} within 4 mismatches (NGG or NAG). MIT specificity {:.0} (100 means no other site). CFD specificity {:.0}.", others.len(), if others.len() == 1 { "" } else { "s" }, crispr::mit_guide_score(mit_sum), crispr::mit_guide_score(cfd_sum)));
                    for h in others.iter().take(12) {
                        let mm = h.mismatches.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                        kit::body(ui, &format!("{}..{} {}  {} {}  mismatches at {}  MIT {:.1}  CFD {:.3}", h.range.from + 1, if h.range.to == 0 { n as i64 } else { h.range.to }, if h.strand > 0 { "+" } else { "−" }, h.site, h.pam, if mm.is_empty() { "none".into() } else { mm }, h.mit, h.cfd));
                    }
                } }
                // genome scan
                ui.add_space(10.0);
                kit::h3(ui, "Scan a genome (on this computer)", 13.0, 0.0, 2.0);
                kit::help(ui, "Point at a FASTA file; nothing is sent anywhere. The index is built in memory each time (seconds for a bacterium; a human genome is too large).");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let pw = 360.0_f32.min((ui.available_width() - 4.0).max(120.0));
                    TextInput::new(&mut self.path).hint("Path to a FASTA file").width(pw).show(ui);
                    #[cfg(any(target_os = "macos", windows))]
                    if Btn::new("Choose…").small().show(ui).clicked() { if let Some(f) = rfd::FileDialog::new().add_filter("FASTA", &["fa", "fasta", "fna", "txt"]).pick_file() { self.path = f.display().to_string(); } }
                    widgets::checkbox(ui, &mut self.circular, "Circular records");
                    chip_text(ui, "Mismatches up to", p.muted);
                    TextInput::new(&mut self.max_mm).width(36.0).show(ui);
                    widgets::checkbox(ui, &mut self.dna_bulge, "DNA bulge");
                    widgets::checkbox(ui, &mut self.rna_bulge, "RNA bulge");
                    let busy = matches!(self.job, Job::Running(_));
                    if Btn::new(if busy { "Scanning…" } else { "Scan" }).primary().enabled(!busy && !self.path.trim().is_empty() && g.spacer.len() == nuc.spacer_len).show(ui).clicked() { let sp = g.spacer.clone(); self.start_genome(&sp, self.nuc, ui.ctx()); }
                });
                match &self.job {
                    Job::Failed(e) => kit::error(ui, e),
                    Job::Done(h) => {
                        let exact = h.iter().filter(|x| x.mismatches.is_empty() && x.dna_bulges + x.rna_bulges == 0).count();
                        kit::help(ui, &format!("{} site{} found ({} exact: one is normally the target itself).", h.len(), if h.len() == 1 { "" } else { "s" }, exact));
                        for x in h.iter().take(40) {
                            kit::body(ui, &format!("{} {}..{} {}  {}  {} {}  mm {}{}{}{}", x.record, x.range.from + 1, x.range.to, if x.strand > 0 { "+" } else { "−" }, x.site_row, x.pam, "", x.mismatches.len(),
                                if x.dna_bulges + x.rna_bulges > 0 { format!("  bulges: {} DNA {} RNA, guide {}", x.dna_bulges, x.rna_bulges, x.guide_row) } else { String::new() },
                                x.mit.map_or(String::new(), |m| format!("  MIT {m:.1}")), x.cfd.map_or(String::new(), |c| format!("  CFD {c:.3}"))));
                        }
                        if h.len() > 40 { kit::help(ui, "Showing the first 40, nearest first. The command line (clonebio crispr-genome) lists all."); }
                    }
                    _ => {}
                }
            });
        }));
        if score {
            let d = host.doc();
            let skip = None;
            let hits = crispr::scan_sequence(&d.seq, d.circular, &g.spacer, 4, "NRG", skip);
            self.local = Some((gi, hits));
        }
        if !add.is_empty() {
            let feats: Vec<Feature> = add.iter().map(|&i| self.feature_of(&self.guides[i], n)).collect();
            let k = feats.len();
            host.add_features(feats);
            host.notify(&format!("Added {k} guide annotation{}.", if k == 1 { "" } else { "s" }));
        }
        let _ = &self.note;
    }
}

impl Pane for CrisprPane {
    fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        if std::mem::take(&mut self.demo_go) {
            match self.mode {
                Mode::Prime => { host.select(100, 101); self.prime.demo_run(&*host); self.prime.demo_pick(0); }
                Mode::Cas13 => { self.cas13.demo_run(&*host); self.cas13.demo_pick(0); }
                Mode::Ice => self.ice.demo(),
                Mode::Amplicon => self.amplicon.demo(),
                Mode::Guides => {}
            }
        }
        ui.add_space(8.0);
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(14, 0)).show(ui, |ui| {
            let mut i = Mode::ALL.iter().position(|m| *m == self.mode).unwrap_or(0);
            ui.scope(|ui| { ui.set_max_width(560.0_f32.min(ui.available_width())); if widgets::segmented(ui, &mut i, &Mode::LABELS) { self.mode = Mode::ALL[i]; } });
        });
        match self.mode {
            Mode::Guides => self.guides_ui(ui, host),
            Mode::Cas13 => self.cas13.ui(ui, host),
            Mode::Prime => self.prime.ui(ui, host),
            Mode::Ice => self.ice.ui(ui, host),
            Mode::Amplicon => self.amplicon.ui(ui, host),
        }
    }
}
