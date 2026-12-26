//! Assay design: qPCR (dye or hydrolysis probe), LAMP primer sets, and RNA folding (Turner 2004 minimum free energy),
//! all in one tool tab. The designs run in `clonebio_core::{qpcr, lamp, rnafold}`; this is the form and the results.
//! They run on a background thread so a long template does not freeze the window.
use super::kit::{self, Cell};
use crate::{icons::Icon, state::AppCtx, theme::{self, pal}, view::{View, ViewKind}, widgets};
use clonebio_core::{assay::{NamedSeq, Span}, lamp, qpcr, rnafold};
use eframe::egui::{self, pos2, vec2, Align2, Shape, Stroke, Ui};
use std::sync::{Arc, Mutex};

const MODES: [&str; 3] = ["qPCR", "LAMP", "RNA folding"];

type Slot<T> = Arc<Mutex<Option<Result<T, String>>>>;

#[derive(Default)]
pub struct AssayView {
    mode: usize,
    /// "paste", or the id of an open tab.
    src: String,
    paste: String,
    // shared
    region_from: String, region_to: String,
    others: String, inclusive: String,
    max_results: String,
    // qPCR
    chem: usize, amp_min: String, amp_max: String, tm: String, tm_diff: String, offset: String, cover_from: String, cover_to: String, junction: String, junction_mode: usize,
    // LAMP
    loops: Option<bool>, spacer: String, lamp_tm: String,
    // RNA
    structure: String,
    // results
    qpcr_res: Option<qpcr::QpcrResult>, lamp_res: Option<lamp::LampResult>, rna_res: Option<rnafold::FoldResult>,
    err: String, busy: bool, demo_scroll: Option<f32>,
    q_slot: Option<Slot<qpcr::QpcrResult>>, l_slot: Option<Slot<lamp::LampResult>>, r_slot: Option<Slot<rnafold::FoldResult>>,
}

impl AssayView {
    pub fn set_mode(&mut self, m: usize) { self.mode = m.min(2); }
    fn sources(ctx: &AppCtx) -> Vec<(String, String, String)> {
        ctx.tabs.iter().filter(|t| t.kind == ViewKind::Sequence).filter_map(|t| {
            let d = t.view.as_ref()?.doc()?;
            if d.molecule == "protein" || d.seq.is_empty() { return None }
            Some((t.id.to_string(), if d.name.is_empty() { t.title.clone() } else { d.name.clone() }, d.seq.clone()))
        }).collect()
    }
    fn template(&self, srcs: &[(String, String, String)]) -> String {
        if self.src == "paste" || self.src.is_empty() { return self.paste.clone() }
        srcs.iter().find(|s| s.0 == self.src).map(|s| s.2.clone()).unwrap_or_default()
    }
    fn span(from: &str, to: &str, n: usize) -> Result<Option<Span>, String> {
        let (f, t) = (from.trim(), to.trim());
        if f.is_empty() && t.is_empty() { return Ok(None) }
        let a = if f.is_empty() { 1 } else { f.replace(',', "").parse::<usize>().map_err(|_| format!("\"{f}\" is not a position."))? };
        let b = if t.is_empty() { n } else { t.replace(',', "").parse::<usize>().map_err(|_| format!("\"{t}\" is not a position."))? };
        if a < 1 || b < a || b > n { return Err(format!("The range {a} to {b} is not inside the {n}-base sequence.")) }
        Ok(Some(Span { from: a - 1, to: b }))
    }
    fn named(text: &str, label: &str) -> Vec<NamedSeq> {
        let t = text.trim();
        if t.is_empty() { return vec![] }
        match clonebio_core::formats::parse("other.fa", t.as_bytes(), None) {
            Ok(r) if !r.docs.is_empty() => r.docs.into_iter().enumerate().map(|(i, d)| NamedSeq { name: if d.name.is_empty() { format!("{label} {}", i + 1) } else { d.name }, seq: d.seq }).collect(),
            _ => vec![NamedSeq { name: label.into(), seq: t.to_string() }],
        }
    }

    fn run(&mut self, ctx: &egui::Context, srcs: &[(String, String, String)], cond: serde_json::Value) {
        self.err.clear();
        let template = self.template(srcs);
        let n: usize = template.chars().filter(|c| c.is_ascii_alphabetic()).count();
        if template.trim().is_empty() { self.err = "Choose an open sequence or paste one first.".into(); return }
        let region = match Self::span(&self.region_from, &self.region_to, n) { Ok(r) => r, Err(e) => { self.err = e; return } };
        let max = kit::parse_f(&self.max_results).map(|v| v as usize).filter(|v| *v >= 1).unwrap_or(5);
        let f = |s: &str, d: f64| kit::parse_f(s).unwrap_or(d);
        let repaint = ctx.clone();
        match self.mode {
            0 => {
                let cover = match Self::span(&self.cover_from, &self.cover_to, n) { Ok(r) => r, Err(e) => { self.err = e; return } };
                let junction = kit::parse_f(&self.junction).map(|v| v as usize);
                let tm = f(&self.tm, 60.0);
                let req = qpcr::QpcrRequest {
                    template, chemistry: if self.chem == 0 { "sybr" } else { "taqman" }.into(), region, must_cover: cover,
                    amplicon_min: f(&self.amp_min, 70.0) as usize, amplicon_max: f(&self.amp_max, 150.0) as usize,
                    primer_tm_min: tm - 2.0, primer_tm_opt: tm, primer_tm_max: tm + 2.0, max_tm_diff: f(&self.tm_diff, 2.0),
                    probe_offset_opt: f(&self.offset, 8.0), junction, junction_mode: ["off", "prefer", "primer"][self.junction_mode.min(2)].into(),
                    others: Self::named(&self.others, "other sequence"), inclusive: Self::named(&self.inclusive, "variant"), max_results: max, conditions: cond, ..Default::default()
                };
                let slot: Slot<qpcr::QpcrResult> = Arc::new(Mutex::new(None));
                self.q_slot = Some(slot.clone());
                self.busy = true;
                std::thread::spawn(move || { *slot.lock().unwrap() = Some(qpcr::design_qpcr(&req)); repaint.request_repaint(); });
            }
            1 => {
                let t = f(&self.lamp_tm, 60.0);
                let req = lamp::LampRequest {
                    template, region, loop_primers: self.loops.unwrap_or(true), spacer: self.spacer.trim().to_string(),
                    outer_tm_min: t - 2.0, outer_tm_opt: t, outer_tm_max: t + 2.0, inner_tm_min: t + 3.0, inner_tm_opt: t + 5.0, inner_tm_max: t + 7.0, loop_tm_min: t + 2.0, loop_tm_opt: t + 5.0, loop_tm_max: t + 8.0,
                    others: Self::named(&self.others, "other sequence"), inclusive: Self::named(&self.inclusive, "variant"), max_results: max.min(10), conditions: cond, ..Default::default()
                };
                let slot: Slot<lamp::LampResult> = Arc::new(Mutex::new(None));
                self.l_slot = Some(slot.clone());
                self.busy = true;
                std::thread::spawn(move || { *slot.lock().unwrap() = Some(lamp::design_lamp(&req)); repaint.request_repaint(); });
            }
            _ => {
                let seq: String = match region { Some(r) => template.chars().filter(|c| !c.is_whitespace()).skip(r.from).take(r.to - r.from).collect(), None => template };
                let req = rnafold::FoldRequest { sequence: seq, structure: if self.structure.trim().is_empty() { None } else { Some(self.structure.clone()) } };
                let slot: Slot<rnafold::FoldResult> = Arc::new(Mutex::new(None));
                self.r_slot = Some(slot.clone());
                self.busy = true;
                std::thread::spawn(move || { *slot.lock().unwrap() = Some(rnafold::run_request(&req)); repaint.request_repaint(); });
            }
        }
    }

    fn poll(&mut self) {
        let mut done = false;
        if let Some(s) = &self.q_slot { if let Some(r) = s.lock().unwrap().take() { match r { Ok(v) => self.qpcr_res = Some(v), Err(e) => self.err = e } done = true } }
        if let Some(s) = &self.l_slot { if let Some(r) = s.lock().unwrap().take() { match r { Ok(v) => self.lamp_res = Some(v), Err(e) => self.err = e } done = true } }
        if let Some(s) = &self.r_slot { if let Some(r) = s.lock().unwrap().take() { match r { Ok(v) => self.rna_res = Some(v), Err(e) => self.err = e } done = true } }
        if done { self.busy = false; self.q_slot = None; self.l_slot = None; self.r_slot = None; }
    }

    fn form(&mut self, ui: &mut Ui, srcs: &[(String, String, String)]) -> bool {
        let p = pal(ui.ctx());
        if self.src.is_empty() { self.src = srcs.first().map(|s| s.0.clone()).unwrap_or_else(|| "paste".into()); }
        if self.max_results.is_empty() { self.max_results = "5".into(); self.amp_min = "70".into(); self.amp_max = "150".into(); self.tm = "60".into(); self.tm_diff = "2".into(); self.offset = "8".into(); self.spacer = "TTTT".into(); self.lamp_tm = "60".into(); }
        let mut opts: Vec<(String, String)> = srcs.iter().map(|s| (s.0.clone(), format!("{} ({} bp)", s.1, crate::fmt_int(s.2.len())))).collect();
        opts.push(("paste".into(), "Paste a sequence…".into()));
        let mut run = false;
        kit::labeled(ui, if self.mode == 2 { "RNA (or DNA, read as RNA)" } else { "Template (the DNA the assay is designed on)" }, |ui| { kit::select(ui, "as-src", &mut self.src, &opts); });
        if self.src == "paste" { ui.add_space(6.0); widgets::TextInput::new(&mut self.paste).rows(4).mono().hint("Paste bases, or a FASTA record").show(ui); }
        ui.add_space(10.0);
        let mut items: Vec<u8> = vec![0, 1];
        match self.mode {
            0 => items.extend([2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
            1 => items.extend([20, 21, 22]),
            _ => items.extend([30]),
        }
        let chem_opts = kit::opts(&[("0", "SYBR Green (primers only)"), ("1", "Hydrolysis probe (TaqMan type)")]);
        let jm_opts = kit::opts(&[("0", "Ignore"), ("1", "Prefer to span"), ("2", "A primer must span")]);
        let mut chem = self.chem.to_string();
        let mut jm = self.junction_mode.to_string();
        let loops_on = self.loops.unwrap_or(true);
        let mut lp = loops_on;
        kit::grid_rows(ui, 250.0, 14.0, 10.0, &mut items, |ui, i| match *i {
            0 => kit::labeled(ui, "Region from (base)", |ui| { kit::text_field(ui, &mut self.region_from, "start"); }),
            1 => kit::labeled(ui, "Region to (base)", |ui| { kit::text_field(ui, &mut self.region_to, "end"); }),
            2 => kit::labeled(ui, "Chemistry", |ui| { kit::select(ui, "as-chem", &mut chem, &chem_opts); }),
            3 => kit::labeled(ui, "Product size, smallest", |ui| { kit::text_field(ui, &mut self.amp_min, ""); }),
            4 => kit::labeled(ui, "Product size, largest", |ui| { kit::text_field(ui, &mut self.amp_max, ""); }),
            5 => kit::labeled(ui, "Primer Tm (°C)", |ui| { kit::text_field(ui, &mut self.tm, ""); }),
            6 => kit::labeled(ui, "Largest Tm difference (°C)", |ui| { kit::text_field(ui, &mut self.tm_diff, ""); }),
            7 => kit::labeled(ui, "Probe Tm above primers (°C)", |ui| { kit::text_field(ui, &mut self.offset, ""); }),
            8 => kit::labeled(ui, "Product must cover, from", |ui| { kit::text_field(ui, &mut self.cover_from, "optional"); }),
            9 => kit::labeled(ui, "Product must cover, to", |ui| { kit::text_field(ui, &mut self.cover_to, "optional"); }),
            10 => kit::labeled(ui, "Exon junction after base", |ui| { kit::text_field(ui, &mut self.junction, "optional"); }),
            11 => kit::labeled(ui, "Junction", |ui| { kit::select(ui, "as-jm", &mut jm, &jm_opts); }),
            20 => kit::labeled(ui, "Outer primer Tm (°C)", |ui| { kit::text_field(ui, &mut self.lamp_tm, ""); }),
            21 => kit::labeled(ui, "Spacer in FIP and BIP", |ui| { kit::text_field(ui, &mut self.spacer, "TTTT or empty"); }),
            22 => kit::labeled(ui, "Loop primers", |ui| { widgets::checkbox(ui, &mut lp, "Design LF and LB"); }),
            _ => kit::labeled(ui, "Check this structure instead of folding (dot-bracket)", |ui| { kit::mono_field(ui, &mut self.structure, "optional, ( ) and . only"); }),
        });
        self.chem = chem.parse().unwrap_or(0);
        self.junction_mode = jm.parse().unwrap_or(0);
        if lp != loops_on || self.loops.is_none() { self.loops = Some(lp); }
        if self.mode < 2 {
            kit::labeled(ui, "Sequences it must not amplify (FASTA, optional)", |ui| { widgets::TextInput::new(&mut self.others).rows(3).mono().hint("A related gene, the host genome…").show(ui); });
            ui.add_space(10.0);
            kit::labeled(ui, "Sequences it should detect (FASTA, optional; strains or alleles)", |ui| { widgets::TextInput::new(&mut self.inclusive).rows(3).mono().hint("Variants to be reported against").show(ui); });
        }
        kit::actions(ui, |ui| {
            let label = match self.mode { 0 => "Design qPCR assay", 1 => "Design LAMP primers", _ => if self.structure.trim().is_empty() { "Fold" } else { "Evaluate structure" } };
            if widgets::Btn::new(label).primary().size(14.0, 18.0, 8.0).enabled(!self.busy).show(ui).clicked() { run = true; }
            if self.busy { ui.add(egui::Spinner::new().size(16.0)); kit::para(ui, "Working…", theme::font(13.0), p.muted, 19.0); }
        });
        if !self.err.is_empty() { kit::error(ui, &self.err.clone()); }
        run
    }

    // ---------------------------------------------------------------- results

    fn oligo_row(role: &str, o: &clonebio_core::assay::Oligo) -> Vec<Cell> {
        vec![Cell::bold(role), Cell::mono(o.seq.clone()), Cell::t(format!("{}–{}{}", o.from + 1, o.to, if o.strand < 0 { " (−)" } else { "" })), Cell::t(format!("{}", o.len)), Cell::t(format!("{:.1}", o.tm)), Cell::t(format!("{:.0}%", o.gc)),
            Cell::t(format!("{:.1}", o.three_prime_dg)), Cell::t(format!("{:.1} / {:.1}", o.hairpin_dg, o.self_dimer_dg))]
    }

    fn qpcr_results(&self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        let Some(r) = &self.qpcr_res else { return };
        ui.add_space(14.0);
        kit::h3(ui, &format!("{} assay{} · {} forward and {} reverse primers passed the limits", r.assays.len(), if r.assays.len() == 1 { "" } else { "s" }, r.forward_candidates, r.reverse_candidates), 15.0, 8.0, 6.0);
        if r.assays.is_empty() {
            let mut rj: Vec<_> = r.rejected.iter().collect();
            rj.sort_by(|a, b| b.1.cmp(a.1));
            kit::para(ui, &format!("Nothing passed. Primer limits removed: {}. Pairs lost: {}.", rj.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "), r.pairs_rejected.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")), theme::font(13.0), p.muted, 19.5);
        }
        for a in &r.assays {
            kit::product(ui, |ui| {
                kit::para(ui, &format!("Assay {} · penalty {:.1}", a.rank, a.penalty), theme::semibold(14.0), p.ink, 20.0);
                let mut rows = vec![Self::oligo_row("Forward primer", &a.forward), Self::oligo_row("Reverse primer", &a.reverse)];
                if let Some(pr) = &a.probe { rows.push(Self::oligo_row("Probe", pr)) }
                kit::framed_table(ui, ("as-q", a.rank), &["Oligo", "Sequence 5′→3′", "Position", "Length", "Tm °C", "GC", "3′ end ΔG", "Hairpin / self-dimer ΔG"], &rows, 360.0);
                let mut stats = vec![
                    ("Product".to_string(), format!("{} bp, {}–{}, GC {:.0}%", a.amplicon.size, a.amplicon.from + 1, a.amplicon.to, a.amplicon.gc)),
                    ("Primer Tm difference".into(), format!("{:.1} °C", a.tm_diff)),
                    ("Primer-primer dimer".into(), format!("{:.1} kcal/mol", a.cross_dimer_dg)),
                ];
                if r.chemistry == "sybr" { stats.push(("Expected melt peak".into(), format!("about {:.0} °C (a guide: confirm with a melt curve)", a.amplicon.tm))) }
                if let Some(o) = a.probe_offset { stats.push(("Probe Tm above primers".into(), format!("{o:.1} °C"))) }
                if let Some(j) = &a.spans_junction { stats.push(("Spans the exon junction".into(), j.clone())) }
                stats.push(("Specificity".into(), if a.specificity.specific { if self.others_count() == 0 { "one product on the template (no other sequences given to check)".to_string() } else { format!("one product on the template, none on {} other sequence{}", self.others_count(), if self.others_count() == 1 { "" } else { "s" }) } } else { format!("{} weaker off-target product{}", a.specificity.off_targets.len(), if a.specificity.off_targets.len() == 1 { "" } else { "s" }) }));
                kit::stat_grid(ui, &stats);
                for row in &a.specificity.inclusive { kit::para(ui, &format!("{}: forward {} mismatch(es), reverse {}{}{}", row.sequence, row.forward.map_or("no site".into(), |v| v.to_string()), row.reverse.map_or("no site".into(), |v| v.to_string()), row.probe.map_or(String::new(), |v| format!(", probe {v}")), if row.detected { "" } else { " — may not detect" }), theme::font(12.0), p.muted, 18.0); }
                kit::warn_list(ui, &a.warnings);
                kit::actions(ui, |ui| {
                    if kit::small_btn(ui, "Copy the oligos") {
                        let mut t = format!("qPCR assay {}_F\t{}\nqPCR assay {}_R\t{}", a.rank, a.forward.seq, a.rank, a.reverse.seq);
                        if let Some(pr) = &a.probe { t.push_str(&format!("\nqPCR assay {}_probe\t{}", a.rank, pr.seq)) }
                        ui.ctx().copy_text(t);
                    }
                    if kit::small_btn(ui, "Copy the product") { ui.ctx().copy_text(a.amplicon.seq.clone()); }
                });
            });
        }
        kit::notes(ui, &r.notes);
    }
    fn others_count(&self) -> usize { Self::named(&self.others, "x").len() }

    fn lamp_results(&self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        let Some(r) = &self.lamp_res else { return };
        ui.add_space(14.0);
        kit::h3(ui, &format!("{} primer set{}", r.sets.len(), if r.sets.len() == 1 { "" } else { "s" }), 15.0, 8.0, 6.0);
        if r.sets.is_empty() {
            kit::para(ui, &format!("Nothing passed. Candidates by role: {}. Removed: {}.", r.candidates.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "), r.rejected.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")), theme::font(13.0), p.muted, 19.5);
        }
        for s in &r.sets {
            kit::product(ui, |ui| {
                kit::para(ui, &format!("Set {} · penalty {:.1}", s.rank, s.penalty), theme::semibold(14.0), p.ink, 20.0);
                let mut rows: Vec<Vec<Cell>> = vec![];
                for g in &s.regions {
                    let mut row = Self::oligo_row(&g.name, &g.oligo);
                    row[7] = Cell::t(format!("{:.1} / {:.1}", g.oligo.hairpin_dg, g.end_dg));
                    rows.push(row);
                }
                kit::framed_table(ui, ("as-l", s.rank), &["Region", "Sequence 5′→3′", "Position", "Length", "Tm °C", "GC", "3′ end ΔG", "Hairpin / end ΔG"], &rows, 360.0);
                ui.add_space(8.0);
                kit::framed_table(ui, ("as-lp", s.rank), &["Order", "Sequence 5′→3′", "Length"], &[
                    vec![Cell::bold("FIP"), Cell::mono(s.fip.clone()), Cell::t(format!("{}", s.fip.len()))],
                    vec![Cell::bold("BIP"), Cell::mono(s.bip.clone()), Cell::t(format!("{}", s.bip.len()))],
                ], 600.0);
                let g = &s.geometry;
                kit::stat_grid(ui, &[
                    ("Amplified stretch (F2 to B2c)".to_string(), format!("{} bp (guidance: 120–160)", g.amplicon)),
                    ("Loops closed by FIP and BIP".into(), format!("{} and {} bases (guidance: 40–60)", g.forward_loop, g.reverse_loop)),
                    ("F3 to F2, B2 to B3".into(), format!("{} and {} bases (guidance: 0–60)", g.f3_to_f2, g.b2_to_b3)),
                    ("Whole target".into(), format!("{}–{} ({} bp)", g.span.from + 1, g.span.to, g.span.to - g.span.from)),
                    ("Worst primer dimer".into(), format!("{:.1} kcal/mol", s.worst_dimer_dg)),
                ]);
                for row in s.specificity.others.iter().chain(s.specificity.inclusive.iter()) {
                    kit::para(ui, &format!("{}: mismatches {} — {}", row.sequence, row.mismatches.iter().map(|(k, v)| format!("{k} {}", v.map_or("–".into(), |x| x.to_string()))).collect::<Vec<_>>().join(", "), if row.amplifies { "all six regions land" } else { "would not amplify" }), theme::font(12.0), p.muted, 18.0);
                }
                kit::warn_list(ui, &s.warnings);
                kit::actions(ui, |ui| {
                    if kit::small_btn(ui, "Copy the order list") {
                        let mut t = format!("F3\t{}\nB3\t{}\nFIP\t{}\nBIP\t{}", s.regions[0].oligo.seq, s.regions[5].oligo.seq, s.fip, s.bip);
                        for g in s.regions.iter().skip(6) { t.push_str(&format!("\n{}\t{}", g.name, g.oligo.seq)) }
                        ui.ctx().copy_text(t);
                    }
                });
            });
        }
        kit::notes(ui, &r.notes);
    }

    fn rna_results(&self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        let Some(r) = &self.rna_res else { return };
        ui.add_space(14.0);
        let n = r.sequence.len();
        kit::stat_grid(ui, &[
            ("Free energy".to_string(), format!("{:.2} kcal/mol at 37 °C", r.mfe_kcal_mol)),
            ("Base pairs".into(), format!("{} ({:.0}% of bases paired)", r.pairs.len(), r.paired_fraction * 100.0)),
            ("Longest stem".into(), format!("{} stacked pairs", r.longest_stem)),
            ("Model".into(), "Turner 2004, no pseudoknots".into()),
        ]);
        // arc diagram
        let w = ui.available_width();
        let h = 130.0;
        let (rect, _) = ui.allocate_exact_size(vec2(w, h + 14.0), egui::Sense::hover());
        let base_y = rect.max.y - 10.0;
        let dx = (w - 20.0) / n.max(1) as f32;
        let x = |i: usize| rect.min.x + 10.0 + (i as f32 - 0.5) * dx;
        ui.painter().line_segment([pos2(x(1), base_y), pos2(x(n), base_y)], Stroke::new(1.0_f32, p.line));
        for pr in &r.pairs {
            let (a, b) = (x(pr[0]), x(pr[1]));
            let hh = (h * ((pr[1] - pr[0]) as f32 / n.max(1) as f32).sqrt()).min(h);
            let pts: Vec<_> = (0..=24).map(|k| { let t = k as f32 / 24.0 * std::f32::consts::PI; pos2((a + b) / 2.0 - (b - a) / 2.0 * t.cos(), base_y - hh * t.sin()) }).collect();
            ui.painter().add(Shape::line(pts, Stroke::new(1.2_f32, p.accent.gamma_multiply(0.75))));
        }
        ui.painter().text(pos2(rect.min.x + 10.0, rect.max.y), Align2::LEFT_BOTTOM, "5′", theme::font(11.0), p.muted);
        ui.painter().text(pos2(rect.max.x - 10.0, rect.max.y), Align2::RIGHT_BOTTOM, "3′", theme::font(11.0), p.muted);
        // sequence over structure, wrapped at 60 columns with the position
        let mut text = String::new();
        let (s, d) = (r.sequence.as_bytes(), r.dot_bracket.as_bytes());
        for start in (0..n).step_by(60) {
            let end = (start + 60).min(n);
            text.push_str(&format!("{:>5}  {}\n       {}\n\n", start + 1, &r.sequence[start..end], std::str::from_utf8(&d[start..end]).unwrap_or("")));
        }
        let _ = s;
        ui.add_space(8.0);
        kit::mono_block(ui, text.trim_end(), 12.0, 260.0);
        let rows: Vec<Vec<Cell>> = r.loops.iter().map(|l| vec![Cell::bold(l.kind.clone()), Cell::t(if l.i == 0 { "–".to_string() } else { format!("{}–{}", l.i, l.j) }), Cell::t(format!("{:+.2}", l.kcal))]).collect();
        ui.add_space(8.0);
        kit::framed_table(ui, "as-loops", &["Loop", "Closed by pair", "kcal/mol"], &rows, 300.0);
        kit::actions(ui, |ui| {
            if kit::small_btn(ui, "Copy dot-bracket") { ui.ctx().copy_text(format!("{}\n{}", r.sequence, r.dot_bracket)); }
        });
        kit::notes(ui, &["This is the single lowest-energy structure under the Turner 2004 nearest-neighbour model (the same energy terms as ViennaRNA's RNAfold default; tested against RNAfold 2.7.0). It is a prediction, not a measurement: it has no pseudoknots, no base-pair probabilities, and holds for 37 °C only.".to_string()]);
    }
}

impl View for AssayView {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
    fn title(&self) -> String { "Assay design".into() }
    fn icon(&self) -> Icon { Icon::Primers }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        self.poll();
        let p = pal(ui.ctx());
        let srcs = Self::sources(ctx);
        let cond = if self.mode < 2 { clonebio_core::assay::conditions(&ctx.tm_conditions, 0.0, 0.0) } else { serde_json::Value::Null };
        // the Tm settings of the app belong to a PCR; a qPCR/LAMP master mix has its own salt, so the defaults of the designer are used unless Settings were changed
        let _ = cond;
        let mut run = false;
        let ectx = ui.ctx().clone();
        super::pane_page_at(ui, "assay", 980.0, self.demo_scroll.take(), |ui| {
            kit::para(ui, "Assay design", theme::semibold(20.0), p.ink, 26.0);
            ui.add_space(4.0);
            kit::para(ui, "Design a qPCR assay (dye or hydrolysis probe), a LAMP primer set, or fold an RNA. Every limit used is shown with its result, and what each limit removed is counted.", theme::font(13.5), p.muted, 20.0);
            ui.add_space(14.0);
            let mut m = self.mode;
            if widgets::segmented(ui, &mut m, &MODES) { self.mode = m; self.err.clear(); }
            ui.add_space(12.0);
            run = self.form(ui, &srcs);
            match self.mode { 0 => self.qpcr_results(ui), 1 => self.lamp_results(ui), _ => self.rna_results(ui) }
        });
        if run {
            // qPCR/LAMP use the designer's own master-mix defaults unless the user has changed the app's Tm conditions away from the stock ones
            let stock = serde_json::to_value(clonebio_core::thermo::load_conditions(None)).unwrap_or_default();
            let cond = if ctx.tm_conditions == stock { serde_json::Value::Null } else { ctx.tm_conditions.clone() };
            self.run(&ectx, &srcs, cond);
        }
        if self.busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); }
    }
}

pub fn make(_: Option<clonebio_core::formats::Doc>) -> Box<dyn View> { Box::new(AssayView::default()) }

/// Demo scenes for the screenshot harness: `assay-qpcr`, `assay-taqman`, `assay-lamp`, `assay-rna`, run at once on the example plasmid.
pub fn demo(name: &str) -> Option<AppCtx> {
    let (name, scroll) = match name.strip_suffix("-r") { Some(n) => (n, Some(std::env::var("ASSAY_SCROLL").ok().and_then(|v| v.parse().ok()).unwrap_or(620.0))), None => (name, None) };
    let mode = match name { "assay-qpcr" | "assay-taqman" => 0, "assay-lamp" => 1, "assay-rna" => 2, _ => return None };
    let mut a = crate::demo::workspace();
    let mut docs = clonebio_core::formats::parse_genbank(clonebio_core::examples::PLASMID_GB);
    let doc = docs.remove(0);
    let seq: String = if mode == 2 { "GCGGAUUUAGCUCAGUUGGGAGAGCGCCAGACUGAAGAUCUGGAGGUCCUGUGUUCGAUCCACAGAAUUCGCACCA".into() } else { doc.seq.chars().take(900).collect() };
    let mut v = AssayView { mode, demo_scroll: scroll, src: "paste".into(), paste: seq.clone(), chem: (name == "assay-taqman") as usize, max_results: "3".into(), amp_min: "70".into(), amp_max: "150".into(), tm: "60".into(), tm_diff: "2".into(), offset: "8".into(), spacer: "TTTT".into(), lamp_tm: "60".into(), ..Default::default() };
    match mode {
        0 => v.qpcr_res = qpcr::design_qpcr(&qpcr::QpcrRequest { template: seq, chemistry: if v.chem == 0 { "sybr" } else { "taqman" }.into(), max_results: 3, ..Default::default() }).ok(),
        1 => v.lamp_res = lamp::design_lamp(&lamp::LampRequest { template: seq, max_results: 2, ..Default::default() }).ok(),
        _ => v.rna_res = rnafold::fold_rna(&seq).ok(),
    }
    a.open_with_view(ViewKind::Assay, Box::new(v));
    Some(a)
}
