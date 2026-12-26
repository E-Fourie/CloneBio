//! The design tools inside the Cloning wizards: Domesticate (silent), Codon optimiser, Synthesis check, and the overhang preset and
//! ligase fidelity panel of the Golden Gate form. They share the wizard's sequence list and result blocks.

use super::heatmap;
use crate::theme::{self, pal};
use crate::views::tools::{cloning::{Block, GgPartS, Outcome, Src}, kit::{self, Cell}};
use crate::widgets::{self, TextInput};
use clonebio_core::{codon, codonopt, domesticate, enzymelists, fidelity, formats::{self, Doc}, ggpresets, synthscreen};
use eframe::egui::{vec2, Ui};
use std::sync::Mutex;

/// The design cards shown under the method cards: `(id, label, about)`.
pub const DESIGN: [(&str, &str, &str); 3] = [
    ("domesticate", "Domesticate silently", "Remove enzyme sites inside genes without changing the protein"),
    ("codonopt", "Codon optimiser", "Re-code a protein or gene for a host"),
    ("synth", "Synthesis check", "Will a vendor accept this sequence?"),
];
pub fn is_design(id: &str) -> bool { DESIGN.iter().any(|d| d.0 == id) }
pub fn steps(id: &str) -> Vec<String> {
    match id { "domesticate" => vec!["Choose the sequence".into(), "Choose the enzymes".into(), "See the changes".into()],
        "codonopt" => vec!["Choose the protein or gene".into(), "Choose the host and limits".into(), "See the DNA".into()],
        _ => vec!["Choose the sequence".into(), "Choose the vendor".into(), "See the findings".into()] }
}

static PENDING: Mutex<Option<(Doc, Vec<String>)>> = Mutex::new(None);
/// The linter's fix button: open the domestication wizard on this record with these enzymes.
pub fn request_domestication(doc: Doc, enzymes: Vec<String>) { *PENDING.lock().unwrap() = Some((doc, enzymes)); }

pub struct DesignState {
    pub src: String, pub enzymes: String, pub noncoding: bool, pub host: String,
    pub region: String,
    pub typed: String, pub strategy: String, pub source_host: String, pub avoid: String,
    pub homo: String, pub gc_on: bool, pub gc_win: String, pub gc_min: String, pub gc_max: String, pub repeat: String,
    pub vendor: String, pub syn_enzymes: String, pub program_checks: bool,
    pub preset: String, pub msg: String,
}
impl Default for DesignState {
    fn default() -> Self {
        DesignState { src: String::new(), enzymes: "BsaI BsmBI".into(), noncoding: false, host: "e_coli".into(), region: String::new(),
            typed: String::new(), strategy: "max".into(), source_host: "e_coli".into(), avoid: "BsaI BsmBI".into(),
            homo: "6".into(), gc_on: true, gc_win: "50".into(), gc_min: "30".into(), gc_max: "70".into(), repeat: String::new(),
            vendor: "idt_gblocks".into(), syn_enzymes: "BsaI BsmBI".into(), program_checks: true, preset: String::new(), msg: String::new() }
    }
}

fn host_opts() -> Vec<(String, String)> { codon::list().into_iter().map(|o| (o.id, o.name)).collect() }
fn dna_sources(all: &[Src]) -> Vec<(String, String)> {
    let mut o: Vec<(String, String)> = all.iter().filter(|s| !s.protein()).map(|s| (s.id.clone(), format!("{} · {} bp {}", s.name, kit::num(s.doc.seq.len() as f64), if s.doc.circular { "(circular)" } else { "(linear)" }))).collect();
    if o.is_empty() { o.push((String::new(), "(no sequences open)".into())); }
    o
}
fn find<'a>(all: &'a [Src], id: &str) -> Option<&'a Src> { all.iter().find(|s| s.id == id) }

impl DesignState {
    /// A request from the linter bar: adds the record as a file source and selects it. True when there was one.
    pub fn take_request(&mut self, files: &mut Vec<Src>) -> bool {
        let Some((doc, enz)) = PENDING.lock().unwrap().take() else { return false };
        let id = format!("f{}", files.len() + 1);
        files.push(Src { id: id.clone(), name: doc.name.clone(), doc, file: true });
        self.src = id;
        self.enzymes = enz.join(" ");
        true
    }
    pub fn fix_defaults(&mut self, all: &[Src]) {
        if find(all, &self.src).is_none_or(|s| s.protein()) { self.src = all.iter().find(|s| !s.protein()).map(|s| s.id.clone()).unwrap_or_default(); }
    }

    /// The form of a design method. Returns "run" when its button was pressed.
    pub fn form(&mut self, ui: &mut Ui, method: &str, all: &[Src]) -> Option<&'static str> {
        let p = pal(ui.ctx());
        let mut run = None;
        self.fix_defaults(all);
        match method {
            "domesticate" => {
                kit::help(ui, "Finds every site of the enzymes you list and removes it by changing a codon to a synonymous one (the protein stays exactly the same), choosing the fewest base changes and then the codon the host uses most. Sites that cannot be removed this way are listed with the reason. Only coding sequences are changed.");
                ui.add_space(12.0);
                kit::grid_rows(ui, 280.0, 18.0, 12.0, &mut [0usize, 1, 2], |ui, i| match *i {
                    0 => kit::labeled(ui, "Sequence", |ui| { kit::select(ui, "ds-src", &mut self.src, &dna_sources(all)); }),
                    1 => kit::labeled(ui, "Host (to prefer common codons)", |ui| { let mut o = vec![(String::new(), "None: fewest base changes only".to_string())]; o.extend(host_opts()); kit::select(ui, "ds-host", &mut self.host, &o); }),
                    _ => kit::labeled(ui, "Enzymes whose sites to remove", |ui| { kit::enzyme_chips(ui, "ds-enz", &mut self.enzymes); }),
                });
                ui.add_space(8.0);
                widgets::checkbox(ui, &mut self.noncoding, "Also change one base in sites outside genes (off: they are only reported)");
                kit::actions(ui, |ui| { if kit::primary_btn(ui, "Domesticate") { run = Some("run"); } });
            }
            "codonopt" => {
                kit::help(ui, "Turns a protein into DNA for a host, or re-codes a gene. Every codon placed is a synonymous codon from the host's usage table, so the protein cannot change; the result is translated and checked. The limits below are your own settings: leave a box empty for no limit.");
                ui.add_space(12.0);
                kit::grid_rows(ui, 280.0, 18.0, 12.0, &mut [0usize, 1, 2, 3, 4], |ui, i| match *i {
                    0 => kit::labeled(ui, "Protein or gene from a sequence", |ui| {
                        let mut o = dna_sources(all);
                        o.extend(all.iter().filter(|s| s.protein()).map(|s| (s.id.clone(), format!("{} · {} aa", s.name, kit::num(s.doc.seq.len() as f64)))));
                        kit::select(ui, "co-src", &mut self.src, &o);
                    }),
                    1 => kit::labeled(ui, "Host", |ui| { kit::select(ui, "co-host", &mut self.host, &host_opts()); }),
                    2 => kit::labeled(ui, "Strategy", |ui| { kit::select(ui, "co-strat", &mut self.strategy, &kit::opts(&[("max", "Most-used codon every time"), ("weighted", "Random in proportion to host use"), ("harmonise", "Harmonise (keep the source gene's rhythm)")])); }),
                    3 => kit::labeled(ui, "Avoid sites of", |ui| { kit::enzyme_chips(ui, "co-avoid", &mut self.avoid); }),
                    _ => kit::labeled(ui, "Longest single-base run (bases)", |ui| { kit::text_field(ui, &mut self.homo, "no limit"); }),
                });
                if self.strategy == "harmonise" { ui.add_space(8.0); kit::labeled(ui, "Host the gene came from", |ui| { ui.allocate_ui(vec2(280.0, 32.0), |ui| { kit::select(ui, "co-shost", &mut self.source_host, &host_opts()); }); }); }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                    widgets::checkbox(ui, &mut self.gc_on, "Keep GC between");
                    kit::field_w(ui, &mut self.gc_min, "30", 56.0); kit::para(ui, "and", theme::font(12.0), p.muted, 24.0); kit::field_w(ui, &mut self.gc_max, "70", 56.0);
                    kit::para(ui, "% in every window of", theme::font(12.0), p.muted, 24.0); kit::field_w(ui, &mut self.gc_win, "50", 56.0); kit::para(ui, "bases", theme::font(12.0), p.muted, 24.0);
                    kit::para(ui, "·  no repeat of", theme::font(12.0), p.muted, 24.0); kit::field_w(ui, &mut self.repeat, "off", 56.0); kit::para(ui, "bases", theme::font(12.0), p.muted, 24.0);
                });
                ui.add_space(8.0);
                kit::labeled(ui, "Or type a protein (letters) or a gene (A, C, G, T)", |ui| { TextInput::new(&mut self.typed).hint("Leave empty to use the sequence above").rows(3).mono().width(ui.available_width()).show(ui); });
                kit::actions(ui, |ui| { if kit::primary_btn(ui, "Optimise") { run = Some("run"); } });
            }
            _ => {
                kit::help(ui, "Checks a sequence against the rules each vendor states on its own pages (length, letters, global GC, homopolymers). Where a vendor only describes a risk in words (repeats, local GC) the check says so and uses CloneBio's own rule of thumb, labelled as such. Passing is not a promise of acceptance.");
                ui.add_space(12.0);
                kit::grid_rows(ui, 280.0, 18.0, 12.0, &mut [0usize, 1, 2], |ui, i| match *i {
                    0 => kit::labeled(ui, "Sequence", |ui| { kit::select(ui, "sy-src", &mut self.src, &dna_sources(all)); }),
                    1 => kit::labeled(ui, "Vendor", |ui| { let o: Vec<(String, String)> = synthscreen::vendors().iter().map(|v| (v.id.clone(), v.name.clone())).collect(); kit::select(ui, "sy-vendor", &mut self.vendor, &o); }),
                    _ => kit::labeled(ui, "Enzyme sites that must not be inside", |ui| { kit::enzyme_chips(ui, "sy-enz", &mut self.syn_enzymes); }),
                });
                ui.add_space(8.0);
                widgets::checkbox(ui, &mut self.program_checks, "Also show CloneBio's own checks (repeats, local GC)");
                if let Some(v) = synthscreen::vendor(&self.vendor) { for s in &v.sources { kit::hint(ui, &format!("Rules read from {} on {}.", s.url, s.read)); } }
                kit::actions(ui, |ui| { if kit::primary_btn(ui, "Check") { run = Some("run"); } });
            }
        }
        run
    }

    pub fn compute(&mut self, method: &str, all: &[Src]) -> Outcome {
        let mut out = Outcome::default();
        self.fix_defaults(all);
        match method {
            "domesticate" => self.run_domesticate(all, &mut out),
            "codonopt" => self.run_codonopt(all, &mut out),
            _ => self.run_synth(all, &mut out),
        }
        out
    }

    fn run_domesticate(&self, all: &[Src], out: &mut Outcome) {
        let Some(s) = find(all, &self.src) else { out.blocks.push(Block::None("Choose a sequence first.".into())); return };
        let (names, bad) = kit::enzyme_names(&self.enzymes);
        if names.is_empty() { out.blocks.push(Block::None("Choose at least one enzyme.".into())); return }
        let (regions, skipped) = domesticate::regions_of(&s.doc.features);
        let r = domesticate::domesticate(&s.doc.seq, &domesticate::Options { enzymes: names.clone(), host: if self.host.is_empty() { None } else { Some(self.host.clone()) }, circular: s.doc.circular, regions: regions.clone(), edit_noncoding: self.noncoding });
        let removed = r.before.len() - r.after.len().min(r.before.len());
        let ok = r.regions.iter().all(|c| c.identical);
        out.blocks.push(Block::Bold(format!("{removed} of {} sites removed", r.before.len()), format!(" with {} base change{}; the protein is unchanged in {} of {} coding regions{}.", r.bases_changed, if r.bases_changed == 1 { "" } else { "s" }, r.regions.iter().filter(|c| c.identical).count(), r.regions.len(), if ok { "" } else { " (check below)" })));
        let mut notes: Vec<String> = r.notes.clone();
        for b in &bad { notes.push(format!("Not an enzyme: {b}")) }
        if regions.is_empty() { notes.push("This record has no single-part CDS feature, so nothing can be changed silently. Annotate the gene as a CDS first.".into()) }
        for sk in skipped { notes.push(format!("{sk} has more than one part (spliced) and was not used.")) }
        if !notes.is_empty() { out.blocks.push(Block::Notes(notes)) }
        out.blocks.push(Block::H3("Sites before and after".into()));
        out.blocks.push(Block::Table { headers: ["Enzyme", "Before", "After", "After (Digest tab count)"].iter().map(|s| s.to_string()).collect(),
            rows: r.counts.iter().map(|c| vec![Cell::bold(c.enzyme.clone()), Cell::t(c.before.to_string()), Cell::t(c.after.to_string()), Cell::t(c.after_digest.to_string())]).collect(), pick: None });
        if !r.edits.is_empty() {
            out.blocks.push(Block::H3("Changes".into()));
            out.blocks.push(Block::Table { headers: ["Where", "Codon", "Amino acid", "Old", "New", "Base", "Host use", "Removed"].iter().map(|s| s.to_string()).collect(),
                rows: r.edits.iter().map(|e| vec![Cell::t(e.region.clone()), Cell::t(if e.codon == 0 { "-".into() } else { e.codon.to_string() }), Cell::t(e.aa.to_string()), Cell::mono(e.old.clone()), Cell::mono(e.new.clone()),
                    Cell::t(e.bases.iter().map(|(p, a, b)| format!("{}: {a}>{b}", p + 1)).collect::<Vec<_>>().join(", ")), Cell::t(e.usage.map(|u| format!("{:.0}%", u * 100.0)).unwrap_or_else(|| "-".into())), Cell::t(format!("{} at {}", e.removed.enzyme, e.removed.from + 1))]).collect(), pick: None });
        }
        if !r.unresolved.is_empty() {
            out.blocks.push(Block::H3("Left in place".into()));
            out.blocks.push(Block::Table { headers: ["Enzyme", "At base", "Why"].iter().map(|s| s.to_string()).collect(), rows: r.unresolved.iter().map(|u| vec![Cell::bold(u.site.enzyme.clone()), Cell::t((u.site.from + 1).to_string()), Cell::t(u.reason.clone())]).collect(), pick: None });
        }
        if !r.regions.is_empty() {
            out.blocks.push(Block::H3("Protein check".into()));
            out.blocks.push(Block::Table { headers: ["Coding region", "Residues", "Same protein"].iter().map(|s| s.to_string()).collect(), rows: r.regions.iter().map(|c| vec![Cell::bold(c.region.clone()), Cell::t(c.protein_after.len().to_string()), Cell::flag(if c.identical { "yes" } else { "NO" })]).collect(), pick: None });
        }
        if r.bases_changed > 0 {
            let mut d = s.doc.clone();
            d.seq = r.seq.clone();
            d.name = format!("{}-domesticated", s.doc.name);
            out.products.push(d);
            out.diagrams.push(None);
            out.blocks.push(Block::Product { title: format!("{} with {} change{}", s.doc.name, r.bases_changed, if r.bases_changed == 1 { "" } else { "s" }), notes: vec!["Annotations are unchanged: only bases were replaced, none added or removed.".into()], idx: 0 });
        }
    }

    fn run_codonopt(&self, all: &[Src], out: &mut Outcome) {
        let (dna_in, name): (Option<String>, String) = if !self.typed.trim().is_empty() {
            let t: String = self.typed.chars().filter(|c| c.is_ascii_alphabetic()).collect::<String>().to_uppercase();
            if t.len().is_multiple_of(3) && t.len() >= 3 && t.chars().all(|c| "ACGT".contains(c)) { (Some(t), "typed gene".into()) } else { (None, "typed protein".into()) }
        } else if let Some(s) = find(all, &self.src) { if s.protein() { (None, s.name.clone()) } else { (Some(s.doc.seq.clone()), s.name.clone()) } } else { out.blocks.push(Block::None("Choose a sequence or type one.".into())); return };
        let mut o = codonopt::Options::new(&self.host);
        o.strategy = match self.strategy.as_str() { "weighted" => codonopt::Strategy::Weighted, "harmonise" => codonopt::Strategy::Harmonise, _ => codonopt::Strategy::Max };
        if o.strategy == codonopt::Strategy::Harmonise { o.source_host = Some(self.source_host.clone()); }
        o.avoid_enzymes = kit::enzyme_names(&self.avoid).0;
        o.max_homopolymer = kit::parse_f(&self.homo).map(|v| v.max(1.0) as usize);
        if self.gc_on { if let (Some(a), Some(b), Some(w)) = (kit::parse_f(&self.gc_min), kit::parse_f(&self.gc_max), kit::parse_f(&self.gc_win)) { o.gc = Some((w.max(10.0) as usize, a, b)); } }
        o.repeat_len = kit::parse_f(&self.repeat).map(|v| v.max(8.0) as usize);
        let res = match dna_in {
            Some(d) => {
                // a whole record: use the coding part from the first base to the last whole codon; the region is taken from the first CDS when there is one
                let src = find(all, &self.src);
                let cds = if self.typed.trim().is_empty() { src.and_then(|s| { let (r, _) = domesticate::regions_of(&s.doc.features); r.into_iter().find(|r| r.strand == 1 && r.to > r.from).map(|r| d[r.from as usize..r.to as usize].to_string()) }) } else { None };
                codonopt::optimise_dna(&cds.clone().unwrap_or(d.clone()), &o).map(|r| (r, cds.is_some()))
            }
            None => {
                let prot = if self.typed.trim().is_empty() { find(all, &self.src).map(|s| s.doc.seq.clone()).unwrap_or_default() } else { self.typed.clone() };
                codonopt::optimise_protein(&prot, &o).map(|r| (r, false))
            }
        };
        let (r, from_cds) = match res { Ok(x) => x, Err(e) => { out.blocks.push(Block::None(e)); return } };
        out.blocks.push(Block::Bold(format!("{} bases for {}", r.dna.len(), codon::table(&self.host).map(|t| t.name.clone()).unwrap_or_default()), format!(": CAI {:.3}, GC {:.1}%, protein {}.", r.cai, r.gc, if r.protein_identical { "identical (checked by translating the result)" } else { "CHANGED - this is a bug, do not use" })));
        let mut notes = r.notes.clone();
        if from_cds { notes.push("The first coding sequence of the record was re-coded.".into()) }
        notes.push(format!("{} codon{} changed from the first choice to meet a limit.", r.repaired, if r.repaired == 1 { "" } else { "s" }));
        out.blocks.push(Block::Notes(notes));
        if !r.remaining.is_empty() {
            out.blocks.push(Block::H3("Limits that could not be met".into()));
            out.blocks.push(Block::Table { headers: ["Kind", "At base", "Detail"].iter().map(|s| s.to_string()).collect(), rows: r.remaining.iter().take(50).map(|x| vec![Cell::bold(x.kind.clone()), Cell::t((x.at + 1).to_string()), Cell::t(x.detail.clone())]).collect(), pick: None });
        }
        let mut d = formats::make_doc(formats::DocParts { name: Some(format!("{name}-{}", self.host)), seq: Some(r.dna.clone()), circular: false, ..Default::default() });
        d.features.push(formats::Feature::new("CDS", "CDS", 1, vec![clonebio_core::location::Part::new(0, r.dna.len() as i64, 1)], formats::Quals::new()));
        out.products.push(d);
        out.diagrams.push(None);
        out.blocks.push(Block::Product { title: format!("{} codon-optimised ({} bases)", name, r.dna.len()), notes: vec![], idx: 0 });
    }

    fn run_synth(&self, all: &[Src], out: &mut Outcome) {
        let Some(s) = find(all, &self.src) else { out.blocks.push(Block::None("Choose a sequence first.".into())); return };
        let r = match synthscreen::screen(&s.doc.seq, &self.vendor, &synthscreen::Options { enzymes: kit::enzyme_names(&self.syn_enzymes).0, program_checks: self.program_checks }) { Ok(r) => r, Err(e) => { out.blocks.push(Block::None(e)); return } };
        out.blocks.push(Block::Bold(if r.within_stated_rules { "No stated rule is broken".to_string() } else { "A stated rule is broken".to_string() }, format!(" for {} ({} bases, GC {:.1}%).", r.vendor, r.length, r.gc_percent)));
        if r.findings.is_empty() { out.blocks.push(Block::Plain("Nothing found.".into())) } else {
            out.blocks.push(Block::Table { headers: ["Source", "Level", "Rule", "At base", "Length", "What"].iter().map(|s| s.to_string()).collect(),
                rows: r.findings.iter().map(|f| vec![Cell::t(if f.origin == "vendor" { "vendor's rule" } else { "CloneBio's own" }), if f.level == "fail" { Cell::flag("fail") } else { Cell::muted(f.level) }, Cell::mono(f.code.clone()), Cell::t(if f.len == 0 { "-".into() } else { (f.at + 1).to_string() }), Cell::t(if f.len == 0 { "-".into() } else { f.len.to_string() }), Cell::t(f.message.clone())]).collect(), pick: None });
        }
        let mut notes = r.not_checked.clone();
        notes.push(r.source_note.clone());
        out.blocks.push(Block::Notes(notes));
    }

    /// The overhang preset chooser and the ligase fidelity heatmap of the Golden Gate form.
    pub fn gg_panel(&mut self, ui: &mut Ui, enzyme: &mut String, parts: &mut Vec<GgPartS>) {
        let p = pal(ui.ctx());
        kit::h3(ui, "Overhang sets and ligase fidelity", 14.0, 6.0, 4.0);
        let mut o = vec![(String::new(), "The overhangs typed above".to_string())];
        for pr in ggpresets::presets() { o.push((pr.id.clone(), format!("{} ({}{})", pr.label, pr.enzyme, if pr.three_base { ", 3-base" } else { "" }))); }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
            ui.allocate_ui(vec2(420.0, 32.0), |ui| { kit::select(ui, "gg-preset", &mut self.preset, &o); });
            if !self.preset.is_empty() && kit::btn(ui, "Use these overhangs") {
                if let Some(pr) = ggpresets::preset(&self.preset) {
                    let n = parts.len().saturating_sub(1).max(1);
                    match pr.overhangs(n) {
                        Some(set) if set.len() > n => {
                            for k in 0..n { if let Some(part) = parts.get_mut(k + 1) { part.left = set[k].clone(); part.right = set[k + 1].clone(); } }
                            if pr.enzyme != *enzyme && enzymelists::GG.contains(&pr.enzyme.as_str()) { *enzyme = pr.enzyme.clone(); }
                            self.msg = format!("Applied {} to {} part{}.", pr.label, n, if n == 1 { "" } else { "s" });
                        }
                        _ => self.msg = format!("{} gives {} junctions at most; this assembly has {} parts.", pr.label, pr.overhangs(1).map(|_| pr.junctions.len().max(pr.chain.len())).unwrap_or(0), n),
                    }
                }
            }
        });
        if let Some(pr) = ggpresets::preset(&self.preset) { kit::hint(ui, &format!("{} Source: {} (read {}).", pr.note, pr.source, pr.read)); }
        if !self.msg.is_empty() { kit::hint(ui, &self.msg.clone()); }
        // the set in use: the typed overhangs of the parts
        let mut set: Vec<String> = Vec::new();
        for part in parts.iter().skip(1) { for x in [&part.left, &part.right] { let x = x.trim().to_uppercase(); if x.len() == 4 && !set.contains(&x) { set.push(x); } } }
        if set.len() < 2 { kit::hint(ui, "Type or choose the overhangs of at least two junctions to see how well the ligase keeps them apart."); }
        else {
            let opts = fidelity::Opts { data: None, enzyme: Some(enzyme.as_str()) };
            let h = ggpresets::heatmap(&set, &opts);
            let f = &h.fidelity;
            let pct = f.fidelity * 100.0;
            let risk = fidelity::risk(f.fidelity);
            kit::product(ui, |ui| {
                kit::runs(ui, &[(&format!("Predicted fidelity {:.1}%", pct), true), (&format!(" for {} overhangs ({} risk). ", set.len(), risk), false), (&f.basis_text, false)], 13.0, p.ink, 19.5);
                if let Some(w) = &f.weakest { kit::para(ui, &format!("Weakest junction: {} at {:.1}%.", w.overhang, w.fidelity * 100.0), theme::font(12.5), p.muted, 19.0); }
                for pb in &f.problems { kit::para(ui, &pb.message, theme::font(12.5), p.error, 19.0); }
            });
            ui.add_space(6.0);
            heatmap::show(ui, &h);
            kit::hint(ui, "Each row is an overhang (or its reverse complement); each cell is the share of that row's ligation that goes to the column. Outlined in green: the true partner. Red cells are cross-talk; a red outline is 10% or more of a row.");
        }
    }
}
