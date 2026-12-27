//! The Primers pane (`main:app/js/views/primers-pane.js`): the primers on a sequence, a check-and-add form, PCR simulation, primer design for a
//! region, and mutagenesis primers. The pop-up "New primer" / "Edit primer" / primer view is an in-window dialog.
use super::{kit::{self, Cell, Tone}, Pane, PaneHost};
use crate::{theme::{self, mix, pal}, widgets::{self, Btn, Dialog}};
use clonebio_core::{degenerate, edit, layout, mutagenesis as mu, pcr, primeralign, primerdesign as pd, primerlist as pl, primers as pr, primerspec as ps, thermo};
use clonebio_core::formats::{Doc, Feature};
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sub { List, Pcr, Design, Mut }

/// One primer in the PCR list: on the sequence, or typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry { pub key: String, pub name: String, pub seq: String, pub on_sequence: bool, pub strand: i64, pub tail: usize }

pub struct DesignForm { pub target_tm: String, pub min_len: String, pub max_len: String, pub fwd_tail: String, pub rev_tail: String, pub exact: bool, pub pmin: String, pub pmax: String, pub masks: String, pub variants: String }
impl Default for DesignForm { fn default() -> Self { DesignForm { target_tm: "60".into(), min_len: "18".into(), max_len: "30".into(), fwd_tail: String::new(), rev_tail: String::new(), exact: false, pmin: String::new(), pmax: String::new(), masks: String::new(), variants: String::new() } } }

/// A designed pair as the table shows it (from either designer).
#[derive(Clone, Debug)]
pub struct PairView { pub size: usize, pub tm_diff: f64, pub notes: Vec<String>, pub fwd_full: String, pub fwd_tail: usize, pub fwd_tm: f64, pub rev_full: String, pub rev_tail: usize, pub rev_tm: f64 }

pub enum Pairs { None, Msg(String), List(Vec<PairView>) }
pub enum MutOut { None, Msg(String), Change { rank: Vec<mu::MethodScore>, design: mu::Design, from: i64, to: i64, rep: String }, Sat(mu::Saturation) }

pub struct MutForm { pub replacement: String, pub method: String, pub sat: bool, pub scheme: String }

#[derive(Default)]
pub struct SpecState { pub text: String, pub include_this: bool, pub result: Option<ps::CheckReport>, pub error: String }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DlgMode { New, Edit, View }
pub struct Dlg { pub mode: DlgMode, pub name: String, pub seq: String, pub dir_rev: bool, pub sel: Option<(usize, String)>, pub checked: BTreeSet<usize>, pub sites: Vec<pcr::BindingSite>, pub annotated: Vec<bool>, pub existing: Option<pl::PrimerEntry>, pub cur_seq: String, pub focused_once: bool }

pub struct PrimersPane {
    pub sub: Sub,
    pub chosen: Option<BTreeSet<String>>,
    pub extra: Vec<Entry>,
    pub min_exact: String, pub max_product: String,
    pub pairs: Pairs,
    pub design: DesignForm, pub mut_form: MutForm, pub mut_out: MutOut,
    pub add_name: String, pub add_seq: String,
    pub spec: SpecState,
    pub dlg: Option<Dlg>,
    products: Vec<pcr::Product>,
    pub open_more: bool,
}
impl Default for PrimersPane {
    fn default() -> Self {
        PrimersPane { sub: Sub::List, chosen: None, extra: vec![], min_exact: "12".into(), max_product: "20000".into(), pairs: Pairs::None, design: DesignForm::default(),
            mut_form: MutForm { replacement: String::new(), method: String::new(), sat: false, scheme: "NNK".into() }, mut_out: MutOut::None, add_name: String::new(), add_seq: String::new(),
            spec: SpecState { include_this: true, ..Default::default() }, dlg: None, products: vec![], open_more: false }
    }
}

const SUBS: [(Sub, &str); 4] = [(Sub::List, "Primers"), (Sub::Pcr, "PCR"), (Sub::Design, "Design"), (Sub::Mut, "Mutagenesis")];

/// Tm for a site: an imperfect site's Tm is an upper bound.
pub fn deg_site(s: &pcr::BindingSite) -> String { format!("{}{}", if s.upper_bound == Some(true) && s.tm.is_finite() { "up to " } else { "" }, kit::deg(s.tm)) }
fn range_of(doc: &Doc, a: usize, b: usize) -> String { layout::range_text(a as i64, b as i64, doc.seq.len() as i64) }
fn ranges_of(text: &str) -> Vec<pd::Range> {
    text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|s| !s.is_empty()).filter_map(|x| {
        let (a, b) = match x.split_once('-') { Some((a, b)) => (a, Some(b)), None => (x, None) };
        let a: i64 = a.parse().ok()?;
        let b: i64 = match b { Some(b) => b.parse().ok()?, None => a };
        Some(pd::Range { from: Some(a - 1), to: Some(b) })
    }).collect()
}
/// `PL.primersOf` over a document.
pub fn primers_of(doc: &Doc) -> Vec<pl::PrimerEntry> { pl::primers_of(&kit::to_value(doc)) }
pub fn feature_from(v: Value) -> Option<Feature> { serde_json::from_value(v).ok() }
fn feature_id(v: &Value) -> Value { v.clone() }

/// The Tm note under every table that shows a Tm (the wording of `thermo.noteHtml`).
pub fn tm_note(ui: &mut Ui, cond: &Value, role: &str) {
    let p = pal(ui.ctx());
    let d = thermo::describe_conditions(cond, None, Some(role));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        kit::para(ui, &d.footer, theme::font(12.0), p.muted, 18.0);
        let r = ui.label(egui::RichText::new("(i)").font(theme::font(12.0)).color(p.muted)).on_hover_text(format!("How this Tm was calculated\n{}", d.lines.join("\n")));
        let _ = r;
    });
    ui.add_space(6.0);
}

impl PrimersPane {
    // ---------------------------------------------------------------- shared
    pub fn entries(&self, doc: &Doc) -> Vec<(Entry, Option<(usize, usize)>)> {
        let mut out: Vec<(Entry, Option<(usize, usize)>)> = primers_of(doc).into_iter().filter(|p| p.bound).map(|p| (Entry { key: format!("s:{}", p.key), name: p.name.clone().unwrap_or_default(), seq: p.seq.clone().unwrap_or_default(), on_sequence: true, strand: p.strand, tail: p.tail.max(0) as usize }, Some((p.from.unwrap_or(0) as usize, p.to.unwrap_or(0) as usize)))).collect();
        out.extend(self.extra.iter().cloned().map(|e| (e, None)));
        out
    }
    pub fn chosen_keys(&self, entries: &[Entry]) -> BTreeSet<String> {
        if let Some(c) = &self.chosen { return c.clone(); }
        let own: Vec<&Entry> = entries.iter().filter(|e| e.on_sequence).collect();
        let f = own.iter().find(|e| e.strand > 0);
        let r = own.iter().find(|e| e.strand < 0);
        [f, r].into_iter().flatten().map(|e| e.key.clone()).collect()
    }
    /// `addToSequence`: add a primer at every place it binds. Returns whether it bound.
    pub fn add_to_sequence(host: &mut dyn PaneHost, name: &str, seq: &str) -> bool {
        let doc = host.doc().clone();
        let sites = pcr::binding_sites(&doc.seq, doc.circular, seq, &pcr::SiteOpts { min_exact: Some(12), conditions: host.conditions(), gapped: true });
        if sites.is_empty() { host.notify(&format!("\"{name}\" does not bind this sequence: it needs at least 12 matching bases at its 3′ end.")); return false; }
        let feats: Vec<Feature> = sites.iter().filter_map(|s| feature_from(pl::primer_feature(name, seq, &pl::Site { from: s.from as i64, to: s.to as i64, strand: s.strand as i64 }))).collect();
        host.add_features(feats);
        host.notify(&format!("Added {} at {} site{}.", name, sites.len(), if sites.len() == 1 { "" } else { "s" }));
        true
    }

    /// `newPrimer(cfg)`: open the New primer dialog, optionally with a name, a sequence or a selection to make one from.
    pub fn new_primer(&mut self, host: &dyn PaneHost, name: Option<String>, seq: Option<String>, selection: Option<(usize, String)>) {
        self.sub = Sub::List;
        let mut d = Dlg { mode: DlgMode::New, name: name.unwrap_or_default(), seq: seq.unwrap_or_default(), dir_rev: false, sel: selection, checked: BTreeSet::new(), sites: vec![], annotated: vec![], existing: None, cur_seq: String::new() , focused_once: false };
        if let Some((from, s)) = d.sel.clone() { d.seq = pl::clean_seq(&s); d.name = Self::name_from_selection(host.doc(), false, from, d.seq.len()); }
        self.dlg = Some(d);
        self.analyse_dialog(host);
        if let Some(d) = self.dlg.as_mut() { d.checked = (0..d.sites.len()).collect(); }
    }
    fn name_from_selection(doc: &Doc, rev: bool, from: usize, len: usize) -> String {
        let nm: String = doc.name.split_whitespace().collect::<Vec<_>>().join("_").chars().take(20).collect();
        format!("{}_{}_{}_{}", if nm.is_empty() { "primer".to_string() } else { nm }, if rev { "R" } else { "F" }, from + 1, from + len)
    }
    /// `editPrimer(featureId)`: double-click on a primer.
    pub fn edit_primer(&mut self, host: &dyn PaneHost, feature_id: &Value) -> bool {
        let Some(p) = primers_of(host.doc()).into_iter().find(|x| &x.feature_id == feature_id) else { return false };
        self.sub = Sub::List;
        self.dlg = Some(Dlg { mode: DlgMode::Edit, name: p.name.clone().unwrap_or_default(), seq: p.seq.clone().unwrap_or_default(), dir_rev: false, sel: None, checked: BTreeSet::new(), sites: vec![], annotated: vec![], existing: Some(p), cur_seq: String::new() , focused_once: false });
        self.analyse_dialog(host);
        if let Some(d) = self.dlg.as_mut() {
            // tick the site closest to where the primer was
            let ex = d.existing.clone().unwrap();
            let mut best: Option<(usize, i64)> = None;
            for (i, x) in d.sites.iter().enumerate() { let dist = (x.from as i64 - ex.from.unwrap_or(0)).abs() + if x.strand as i64 == ex.strand { 0 } else { 1_000_000 }; if best.is_none_or(|b| dist < b.1) { best = Some((i, dist)); } }
            d.checked = best.map(|b| b.0).into_iter().collect();
        }
        true
    }
    fn view_primer(&mut self, host: &dyn PaneHost, p: pl::PrimerEntry) {
        self.dlg = Some(Dlg { mode: DlgMode::View, name: p.name.clone().unwrap_or_default(), seq: p.seq.clone().unwrap_or_default(), dir_rev: false, sel: None, checked: BTreeSet::new(), sites: vec![], annotated: vec![], existing: Some(p), cur_seq: String::new() , focused_once: false });
        self.analyse_dialog(host);
    }
    /// Find where the dialog's primer binds (`analyse`).
    pub fn analyse_dialog(&mut self, host: &dyn PaneHost) {
        let doc = host.doc();
        let cond = host.conditions();
        let Some(d) = self.dlg.as_mut() else { return };
        let is_new = d.mode != DlgMode::View;
        let raw = if is_new { d.seq.clone() } else { d.existing.as_ref().and_then(|e| e.seq.clone()).unwrap_or_default() };
        let seq = pl::clean_seq(&raw);
        let mut sites = if seq.len() >= 12 { pcr::binding_sites(&doc.seq, doc.circular, &seq, &pcr::SiteOpts { min_exact: Some(12), conditions: cond, gapped: true }) } else { vec![] };
        let mut annotated = vec![false; sites.len()];
        if !is_new || d.mode == DlgMode::Edit { /* annotated flags only matter for View */ }
        if d.mode == DlgMode::View {
            let here: Vec<pl::PrimerEntry> = primers_of(doc).into_iter().filter(|p| p.bound && p.seq.as_deref() == Some(seq.as_str())).collect();
            for (i, x) in sites.iter().enumerate() { annotated[i] = here.iter().any(|p| p.from == Some(x.from as i64) && p.to == Some(x.to as i64) && p.strand == x.strand as i64); }
        }
        sites.truncate(sites.len());
        d.cur_seq = seq; d.sites = sites; d.annotated = annotated;
    }

    // ---------------------------------------------------------------- the pane
    fn card_list(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        let doc = host.doc().clone();
        let cond = host.conditions();
        let list = primers_of(&doc);
        ui.horizontal(|ui| {
            kit::h3(ui, "Primers on this sequence", 14.0, 12.0, 6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let hint = if cfg!(target_os = "macos") { "⌘R" } else { "Ctrl+R" };
                if Btn::new(&format!("New primer…  {hint}")).primary().show(ui).clicked() { self.new_primer(host, None, None, host_selection(host)); }
            });
        });
        if list.is_empty() { ui.add_space(10.0); kit::para(ui, "None yet. Choose New primer to check one and see where it binds, or design a pair on the Design tab.", theme::font(14.0), p.muted, 21.0); return; }
        ui.add_space(8.0);
        let n = doc.seq.len().max(1) as f32;
        let cols = kit::cols_for(ui.available_width(), 330.0, 10.0);
        let mut items: Vec<pl::PrimerEntry> = list;
        let mut act: Option<(String, pl::PrimerEntry)> = None;
        kit::grid_rows_fill(ui, 330.0, 10.0, 10.0, &mut items, |ui, pe| {
            let seq = pe.seq.clone().unwrap_or_default();
            let tail = pe.tail.max(0) as usize;
            let annealed: String = seq.chars().skip(tail).collect();
            let d = pr::describe(&annealed, &cond);
            let sites = if pe.bound { pcr::binding_sites(&doc.seq, doc.circular, &seq, &pcr::SiteOpts { min_exact: Some(12), conditions: Value::Null, gapped: true }) } else { vec![] };
            kit::boxed(ui, p.bg, 14, egui::Margin::symmetric(14, 12), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if kit::link_text(ui, pe.name.as_deref().unwrap_or(""), 14.0, true).on_hover_text("Show where this primer binds").clicked() { act = Some(("view".into(), pe.clone())); }
                    if !d.warnings.is_empty() { kit::pill(ui, &format!("! {}", d.warnings.len()), Tone::Warn).on_hover_text(d.warnings.join(" ")); }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if !pe.feature_id.is_null() && widgets::Btn::new("×").small().show(ui).on_hover_text(format!("Remove {}", pe.name.clone().unwrap_or_default())).clicked() { act = Some(("remove".into(), pe.clone())); }
                        if pe.bound && widgets::Btn::new("Select").small().show(ui).clicked() { act = Some(("select".into(), pe.clone())); }
                    });
                });
                kit::boxed(ui, p.panel, 8, egui::Margin::symmetric(10, 6), |ui| kit::seq_text(ui, &seq, tail, 12.5, None));
                if pe.bound {
                    let (f, t) = (pe.from.unwrap_or(0) as f32, pe.to.unwrap_or(0) as f32);
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                    let sx = rect.width() / 300.0;
                    let (x1, x2) = ((f / n) * 300.0, ((t / n) * 300.0).max((f / n) * 300.0 + 4.0));
                    ui.painter().rect_filled(egui::Rect::from_min_size(pos2(rect.min.x, rect.min.y + 9.0 * 0.9), vec2(rect.width(), 1.8)), 1.0, p.map_line);
                    ui.painter().rect_filled(egui::Rect::from_min_max(pos2(rect.min.x + x1 * sx, rect.min.y + 4.5), pos2(rect.min.x + x2 * sx, rect.min.y + 13.5)), CornerRadius::same(3), p.primer);
                    let y = rect.center().y;
                    let tri = if pe.strand > 0 { vec![pos2(rect.min.x + (x2 - 1.0) * sx, y - 7.0 * 0.9), pos2(rect.min.x + (x2 + 6.0) * sx, y), pos2(rect.min.x + (x2 - 1.0) * sx, y + 7.0 * 0.9)] } else { vec![pos2(rect.min.x + (x1 + 1.0) * sx, y - 7.0 * 0.9), pos2(rect.min.x + (x1 - 6.0) * sx, y), pos2(rect.min.x + (x1 + 1.0) * sx, y + 7.0 * 0.9)] };
                    ui.painter().add(egui::Shape::convex_polygon(tri, p.primer, Stroke::NONE));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    kit::pill(ui, &format!("{} nt", seq.len()), Tone::Plain);
                    kit::pill(ui, &format!("Tm (pairing part) {}", kit::deg(d.tm)), Tone::Plain).on_hover_text(thermo::tip_text(&cond, Some(&d.tm_info)));
                    kit::pill(ui, &format!("GC {:.0}%", d.gc), Tone::Plain);
                    if pe.bound {
                        kit::pill(ui, &format!("{}{}", if pe.strand > 0 { "→ " } else { "← " }, range_of(&doc, pe.from.unwrap_or(0) as usize, pe.to.unwrap_or(0) as usize)), Tone::Primer);
                        if sites.len() > 1 { kit::pill(ui, &format!("+{} more", sites.len() - 1), Tone::Warn).on_hover_text(format!("This primer binds in {} places. Click its name to see them all.", sites.len())); }
                    } else { kit::pill(ui, "not on this sequence", Tone::Muted); }
                });
            });
        });
        let _ = cols;
        kit::hint(ui, "Tm is for the part of the primer that pairs with this sequence (a 5′ tail, shown dimmed, is not counted). ! marks a quality warning. Click a primer's name for all the places it binds.");
        tm_note(ui, &cond, "binding");
        if let Some((a, pe)) = act {
            match a.as_str() {
                "view" => self.view_primer(host, pe),
                "select" => { let v = kit::to_value(&doc); let f = doc.features.iter().find(|x| x.id.as_ref().map(feature_id) == Some(pe.feature_id.clone())); let r = f.and_then(|f| pl::bound_range(&v, &kit::to_value_of(f))); match r { Some(s) => host.select(s.from as usize, s.to as usize), None => host.select(pe.from.unwrap_or(0) as usize, pe.to.unwrap_or(0) as usize) } }
                "remove" => host.remove_feature(&pe.feature_id),
                _ => {}
            }
        }
    }

    pub fn products(&self) -> &[pcr::Product] { &self.products }
    /// The run record of the PCR on show (`recordPcr` of primers-pane.js): the primers, the settings, the version and the products as fingerprints.
    pub fn pcr_run(&self, host: &dyn PaneHost) -> Option<Value> {
        let doc = host.doc();
        let all: Vec<Entry> = self.entries(doc).into_iter().map(|e| e.0).collect();
        let keys = self.chosen_keys(&all);
        let prim: Vec<Value> = all.iter().filter(|e| keys.contains(&e.key)).map(|e| serde_json::json!({ "name": e.name, "seq": e.seq })).collect();
        if prim.is_empty() { return None; }
        let settings = serde_json::json!({ "primers": prim, "minExact": kit::parse_f(&self.min_exact).unwrap_or(12.0), "maxProduct": kit::parse_f(&self.max_product).unwrap_or(20000.0), "conditions": host.conditions() });
        let d = kit::to_document(doc);
        clonebio_core::provenance::make_run("pcr", &[clonebio_core::provenance::SpecInput { role: Some("template"), doc: &d }], &settings, Some(env!("CARGO_PKG_VERSION"))).ok()
    }
    pub fn compute_products(&mut self, host: &dyn PaneHost) {
        let doc = host.doc();
        let all: Vec<Entry> = self.entries(doc).into_iter().map(|e| e.0).collect();
        let keys = self.chosen_keys(&all);
        let use_: Vec<pcr::PrimerIn> = all.iter().filter(|e| keys.contains(&e.key)).map(|e| pcr::PrimerIn { name: Some(e.name.clone()), seq: e.seq.clone() }).collect();
        self.products = if use_.is_empty() { vec![] } else { pcr::pcr(&doc.seq, doc.circular, &use_, &pcr::PcrOpts { min_exact: Some(kit::parse_f(&self.min_exact).unwrap_or(12.0) as usize), max_product: Some(kit::parse_f(&self.max_product).unwrap_or(20000.0)), conditions: host.conditions() }) };
    }

    fn pcr_tab(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        let doc = host.doc().clone();
        let cond = host.conditions();
        let all: Vec<Entry> = self.entries(&doc).into_iter().map(|e| e.0).collect();
        let keys = self.chosen_keys(&all);
        kit::h3(ui, "Primers in the reaction", 14.0, 12.0, 6.0);
        if all.is_empty() { kit::para(ui, "No primers yet. Add primers to this sequence or type one below.", theme::font(14.0), p.muted, 21.0); }
        else {
            let mut keys2 = keys.clone();
            for e in &all {
                let info = thermo::tm(&e.seq.chars().skip(e.tail).collect::<String>(), &cond, &thermo::TmOpts::role("binding"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let mut on = keys.contains(&e.key);
                    if widgets::checkbox(ui, &mut on, "").changed() { if on { keys2.insert(e.key.clone()); } else { keys2.remove(&e.key); } }
                    ui.allocate_ui(vec2(150.0, 20.0), |ui| { kit::para(ui, &e.name, theme::font(13.0), p.ink, 19.5); });
                    ui.allocate_ui(vec2(96.0, 20.0), |ui| { kit::para(ui, if e.on_sequence { "ON SEQUENCE" } else { "TYPED" }, theme::font(11.0), p.muted, 16.0); });
                    let s = if e.seq.len() > 34 { format!("{}…", &e.seq[..32]) } else { e.seq.clone() };
                    ui.allocate_ui(vec2(240.0, 20.0), |ui| { kit::para(ui, &s, theme::mono(12.0), p.ink, 18.0); });
                    ui.label(egui::RichText::new(format!("Tm {}", kit::deg(info.tm))).font(theme::font(13.0)).color(p.muted)).on_hover_text(thermo::tip_text(&cond, Some(&info)));
                });
            }
            if keys2 != keys { self.chosen = Some(keys2); }
            tm_note(ui, &cond, "binding");
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            kit::field_w(ui, &mut self.add_name, "Name", 160.0);
            let w = (ui.available_width() - 140.0).max(200.0);
            widgets::TextInput::new(&mut self.add_seq).hint("Type another primer 5′→3′").mono().width(w).show(ui);
            if kit::btn(ui, "Use this primer") {
                let seq = pl::clean_seq(&self.add_seq);
                if seq.len() < 12 { host.notify("A primer needs at least 12 bases."); }
                else {
                    let e = Entry { key: format!("x:{}", self.extra.len() + 1), name: if self.add_name.trim().is_empty() { format!("typed {}", self.extra.len() + 1) } else { self.add_name.trim().to_string() }, seq, on_sequence: false, strand: 0, tail: 0 };
                    let mut k = self.chosen_keys(&all);
                    k.insert(e.key.clone());
                    self.chosen = Some(k); self.extra.push(e);
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            kit::para(ui, "Pairs at least", theme::font(13.0), p.ink, 19.5);
            kit::field_w(ui, &mut self.min_exact, "", 70.0);
            kit::para(ui, "matching bases at the 3′ end", theme::font(13.0), p.ink, 19.5);
            ui.add_space(12.0);
            kit::para(ui, "Largest product", theme::font(13.0), p.ink, 19.5);
            kit::field_w(ui, &mut self.max_product, "", 80.0);
            kit::para(ui, "bp", theme::font(13.0), p.ink, 19.5);
        });
        kit::h3(ui, "Products", 14.0, 18.0, 6.0);
        self.compute_products(host);
        self.products_ui(ui, host, &all);
        self.spec_ui(ui, host, &all);
    }

    fn products_ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost, all: &[Entry]) {
        let p = pal(ui.ctx());
        let doc = host.doc().clone();
        let cond = host.conditions();
        let keys = self.chosen_keys(all);
        if keys.is_empty() || all.iter().all(|e| !keys.contains(&e.key)) { kit::para(ui, "Tick at least a forward and a reverse primer above.", theme::font(14.0), p.muted, 21.0); return; }
        let min_exact = kit::parse_f(&self.min_exact).unwrap_or(12.0) as usize;
        if self.products.is_empty() {
            let bound = all.iter().filter(|e| keys.contains(&e.key)).map(|e| pcr::binding_sites(&doc.seq, doc.circular, &e.seq, &pcr::SiteOpts { min_exact: Some(min_exact), conditions: Value::Null, gapped: false }).len()).collect::<Vec<_>>();
            kit::para(ui, &format!("No product. {}", if bound.iter().all(|n| *n == 0) { "None of these primers bind this sequence.".to_string() } else { format!("A forward primer and a reverse primer must bind facing each other, within {} bp.", kit::num(kit::parse_f(&self.max_product).unwrap_or(20000.0))) }), theme::font(14.0), p.muted, 21.0);
            return;
        }
        let prods = self.products.clone();
        kit::para(ui, &format!("{} product{}{}", prods.len(), if prods.len() == 1 { "" } else { "s" }, if prods.len() > 1 { " — more than one means some primer binds more than one place, or several pairs are present." } else { "." }), theme::font(13.0), p.ink, 19.5);
        ui.add_space(6.0);
        let rows: Vec<Vec<Cell>> = prods.iter().map(|pr_| {
            let mut notes = vec![];
            if !pr_.tail_f.is_empty() || !pr_.tail_r.is_empty() { notes.push(format!("tails add {} bp", pr_.tail_f.len() + pr_.tail_r.len())); }
            if !pr_.fwd.site.perfect || !pr_.rev.site.perfect { notes.push("5′ tail on a primer".into()); }
            let dim = pr::dimer_estimate(&pr_.fwd.seq, &pr_.rev.seq);
            if dim.dg <= -9.0 || (dim.ends_at3 && dim.dg <= -6.0) { notes.push(format!("primers can pair with each other (about {:.1} kcal/mol)", dim.dg)); }
            vec![Cell::t(pr_.id.to_string()), Cell::bold(format!("{} bp", kit::num(pr_.size as f64))), Cell::t(format!("{} → ← {}", pr_.fwd.name.clone().unwrap_or_default(), pr_.rev.name.clone().unwrap_or_default())), Cell::t(range_of(&doc, pr_.from, pr_.to)),
                Cell::t(format!("{} / {}", deg_site(&pr_.fwd.site), deg_site(&pr_.rev.site))), Cell::muted(notes.join("; ")), Cell::buttons(&["Select", "Open", "Gel", "Record run"])]
        }).collect();
        if let Some((ri, 6, bi)) = kit::table(ui, "pp-products", &["#", "Size", "Primers", "Position on the template", "Tm (pairing part)", "Notes", ""], &rows, 300.0) {
            let pr_ = &prods[ri];
            match bi {
                0 => host.select(pr_.from, pr_.to),
                1 => { if let Some(r) = self.pcr_run(host) { host.record_run(r, true); } if let Ok(v) = pcr::product_doc(&kit::to_value(&doc), pr_, Some(&format!("{} PCR {} bp", doc.name, pr_.size))) { if let Some(d) = kit::from_value(v) { host.open_doc(d); } } }
                2 => { if let Some(r) = self.pcr_run(host) { host.record_run(r, true); } host.send_sizes(format!("{} PCR: {} + {}", doc.name, pr_.fwd.name.clone().unwrap_or_default(), pr_.rev.name.clone().unwrap_or_default()), vec![pr_.size as f64]); }
                _ => { let ok = self.pcr_run(host).is_some_and(|r| host.record_run(r, false)); if !ok { host.notify("The run was not recorded."); } }
            }
        }
        let inputs: Vec<thermo::AnnealInput> = prods.iter().flat_map(|x| [thermo::AnnealInput { tm: x.fwd.site.tm, upper_bound: x.fwd.site.upper_bound == Some(true) }, thermo::AnnealInput { tm: x.rev.site.tm, upper_bound: x.rev.site.upper_bound == Some(true) }]).collect();
        let a = thermo::annealing(&inputs, &cond);
        if !a.text.is_empty() { kit::hint(ui, &a.text); }
        tm_note(ui, &cond, "binding");
    }

    fn spec_ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost, all: &[Entry]) {
        let p = pal(ui.ctx());
        let doc = host.doc().clone();
        kit::h3(ui, "Check specificity", 14.0, 18.0, 6.0);
        kit::para(ui, ps::SCOPE_TEXT, theme::font(12.0), p.muted, 18.0);
        ui.add_space(8.0);
        widgets::checkbox(ui, &mut self.spec.include_this, "Look in this sequence");
        ui.add_space(8.0);
        widgets::TextInput::new(&mut self.spec.text).hint("More sequences to look in (FASTA, or one plain sequence)").mono().rows(4).width(ui.available_width()).show(ui);
        ui.add_space(8.0);
        if kit::primary_btn(ui, "Check the chosen primers") {
            let keys = self.chosen_keys(all);
            let prs: Vec<ps::PrimerIn> = all.iter().filter(|e| keys.contains(&e.key)).map(|e| ps::PrimerIn { name: Some(e.name.clone()), seq: e.seq.clone(), tail: e.tail as f64 }).collect();
            self.spec.error.clear(); self.spec.result = None;
            if prs.is_empty() { self.spec.error = "Choose at least one primer above first.".into(); }
            else {
                match ps::check(&prs, &spec_targets(&self.spec, &doc), &ps::CheckOpts::default()) {
                    Ok(ps::CheckResult::Report(r)) => self.spec.result = Some(*r),
                    Ok(ps::CheckResult::Error { error }) => self.spec.error = error,
                    Err(e) => self.spec.error = e,
                }
            }
        }
        if !self.spec.error.is_empty() { let e = self.spec.error.clone(); ui.add_space(6.0); kit::para(ui, &e, theme::font(12.0), p.error, 18.0); }
        if let Some(r) = self.spec.result.clone() {
            ui.add_space(6.0);
            kit::para(ui, &format!("Looked in {} sequence{}, {} bases, for sites that match the last {} bases of a primer exactly. Not genome-wide.", r.scope.targets, if r.scope.targets == 1 { "" } else { "s" }, kit::num(r.scope.bases as f64), r.scope.k), theme::font(12.0), p.muted, 18.0);
            for pr_ in &r.primers {
                ui.add_space(8.0);
                kit::boxed(ui, p.bg, 14, egui::Margin::symmetric(14, 12), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    kit::para(ui, &pr_.name, theme::bold(14.0), p.ink, 21.0);
                    if let Some(e) = &pr_.error { kit::para(ui, e, theme::font(12.0), p.error, 18.0); return; }
                    kit::para(ui, pr_.verdict.as_deref().unwrap_or(""), theme::font(14.0), p.ink, 21.0);
                    if !pr_.sites.is_empty() {
                        let rows: Vec<Vec<Cell>> = pr_.sites.iter().take(12).map(|x| vec![Cell::t(format!("{} {} {}–{}", x.target, if x.strand > 0 { "+" } else { "−" }, kit::num((x.from + 1) as f64), kit::num(x.to as f64))),
                            Cell::t(format!("{}{}", x.mismatches, if x.mismatch_from3.is_empty() { String::new() } else { format!(" ({} from the 3′ end)", x.mismatch_from3.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", ")) })), Cell::t(x.exact3.to_string()), Cell::t(format!("{}", (x.score * 100.0).round() / 100.0))]).collect();
                        kit::table(ui, ("pp-spec", &pr_.name), &["Where", "Mismatches", "Exact bases at 3′ end", "Score (lower is tighter)"], &rows, 300.0);
                        if pr_.sites.len() > 12 { kit::para(ui, &format!("{} more not shown.", pr_.sites.len() - 12), theme::font(12.0), p.muted, 18.0); }
                    }
                });
            }
            ui.add_space(8.0);
            if r.products.is_empty() { kit::para(ui, &format!("No pair of sites faces each other within {} bases.", kit::num(ps::limits().max_product.value)), theme::font(12.0), p.muted, 18.0); }
            else {
                kit::h3(ui, "Products these primers could make here", 13.0, 8.0, 6.0);
                let rows: Vec<Vec<Cell>> = r.products.iter().take(12).map(|x| vec![Cell::t(format!("{} {}–{}", x.target, kit::num((x.from + 1) as f64), kit::num(x.to as f64))), Cell::t(format!("{} bp", kit::num(x.size as f64))), Cell::t(x.fwd.clone()), Cell::t(x.rev.clone()), Cell::t(if x.intended { "both perfect" } else { "imperfect" })]).collect();
                kit::table(ui, "pp-spec-prod", &["Where", "Size", "Forward", "Reverse", "Intended"], &rows, 300.0);
            }
        }
    }

    // ---------------------------------------------------------------- design
    pub fn region(host: &dyn PaneHost) -> (usize, usize, bool) {
        match host.selection() { Some((a, b)) if a < b => (a, b, false), _ => (0, host.doc().seq.len(), true) }
    }
    pub fn run_design(&mut self, host: &dyn PaneHost) {
        let d = &self.design;
        let (from, to, _) = Self::region(host);
        let doc = host.doc();
        let (tm, min_len, max_len) = (kit::parse_f(&d.target_tm).unwrap_or(60.0), kit::parse_f(&d.min_len).unwrap_or(18.0) as i64, kit::parse_f(&d.max_len).unwrap_or(30.0) as i64);
        if min_len > max_len { self.pairs = Pairs::Msg("The shortest length is larger than the longest.".into()); return; }
        let cond = host.conditions();
        let advanced = !d.pmin.is_empty() || !d.pmax.is_empty() || !d.masks.trim().is_empty() || !d.variants.trim().is_empty();
        if !advanced {
            self.pairs = match pcr::design_pair(&doc.seq, (from as i64, to as i64), &pcr::DesignPairOpts { target_tm: Some(tm), min_len: Some(min_len), max_len: Some(max_len), slide: Some(if d.exact { 0 } else { 40 }), fwd_tail: d.fwd_tail.clone(), rev_tail: d.rev_tail.clone(), conditions: cond, ..Default::default() }) {
                Ok(v) if v.is_empty() => Pairs::List(vec![]),
                Ok(v) => Pairs::List(v.into_iter().map(|x| PairView { size: x.size, tm_diff: x.tm_diff, notes: x.notes.clone(), fwd_tail: x.fwd.full.len() - x.fwd.binding.len(), fwd_full: x.fwd.full, fwd_tm: x.fwd.info.tm, rev_tail: x.rev.full.len() - x.rev.binding.len(), rev_full: x.rev.full, rev_tm: x.rev.info.tm }).collect()),
                Err(e) => Pairs::Msg(e),
            };
        } else {
            let n = doc.seq.len() as i64;
            let o = pd::Opts { target: Some(pd::Range { from: Some(from as i64), to: Some(to as i64) }), product: pd::Limit { min: Some(kit::parse_f(&d.pmin).map(|x| x as i64).unwrap_or((30).max(to as i64 - from as i64))), max: Some(kit::parse_f(&d.pmax).map(|x| x as i64).unwrap_or(n)) },
                tm: pd::TmLimit { min: Some(tm - 3.0), opt: Some(tm), max: Some(tm + 3.0) }, masks: ranges_of(&d.masks), variants: ranges_of(&d.variants).into_iter().map(|r| pd::Variant::Span { from: r.from.unwrap_or(0), to: r.to }).collect(), conditions: cond, ..Default::default() };
            self.pairs = match pd::design_primers(&doc.seq.to_uppercase(), &o) {
                Ok(r) => {
                    let v: Vec<PairView> = r.pairs.iter().map(|x| PairView { size: x.size as usize, tm_diff: (x.fwd.tm - x.rev.tm).abs(),
                        notes: x.fwd.notes.iter().map(|n| format!("forward: {n}")).chain(x.rev.notes.iter().map(|n| format!("reverse: {n}"))).chain(x.notes.iter().cloned()).collect(),
                        fwd_full: format!("{}{}", d.fwd_tail, x.fwd.seq), fwd_tail: d.fwd_tail.len(), fwd_tm: x.fwd.tm, rev_full: format!("{}{}", d.rev_tail, x.rev.seq), rev_tail: d.rev_tail.len(), rev_tm: x.rev.tm }).collect();
                    if v.is_empty() && !r.notes.is_empty() { Pairs::Msg(r.notes.join(" ")) } else { Pairs::List(v) }
                }
                Err(e) => Pairs::Msg(e),
            };
        }
    }

    fn design_tab(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        let doc = host.doc().clone();
        let cond = host.conditions();
        let (from, to, whole) = Self::region(host);
        let step = |ui: &mut Ui, n: &str, add: &mut dyn FnMut(&mut Ui)| {
            kit::boxed(ui, p.bg, 12, egui::Margin::symmetric(14, 12), |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui.painter().circle_filled(r.center() + vec2(0.0, 1.0), 11.0, p.accent);
                    ui.painter().text(r.center() + vec2(0.0, 1.0), egui::Align2::CENTER_CENTER, n, theme::bold(12.0), p.accent_ink);
                    ui.vertical(|ui| { add(ui); });
                });
            });
            ui.add_space(10.0);
        };
        ui.add_space(8.0);
        ui.scope(|ui| { ui.set_max_width(760.0_f32.min(ui.available_width()));
            step(ui, "1", &mut |ui| {
                kit::para(ui, "Region to amplify", theme::semibold(13.0), p.ink, 19.5);
                if whole { kit::para(ui, &format!("The whole sequence ({} bp). Select part of it in the Sequence or Map view to amplify just that.", kit::num((to - from) as f64)), theme::font(13.0), p.muted, 19.5); }
                else { kit::runs(ui, &[(&range_of(&doc, from, to), true), (&format!(" · {} bp, all of it in the product.", kit::num((to - from) as f64)), false)], 13.0, p.muted, 19.5); }
            });
            let mut more_open = self.open_more || !self.design.pmin.is_empty() || !self.design.pmax.is_empty() || !self.design.masks.is_empty() || !self.design.variants.is_empty();
            step(ui, "2", &mut |ui| {
                kit::para(ui, "Primer settings", theme::semibold(13.0), p.ink, 19.5);
                ui.add_space(8.0);
                kit::grid_rows(ui, 210.0, 14.0, 10.0, &mut [0u8, 1], |ui, i| if *i == 0 {
                    kit::labeled(ui, "Melting temperature", |ui| { ui.horizontal(|ui| { kit::field_w(ui, &mut self.design.target_tm, "", 72.0); kit::para(ui, "°C", theme::font(12.0), p.muted, 18.0); }); });
                } else {
                    kit::labeled(ui, "Length", |ui| { ui.horizontal(|ui| { kit::field_w(ui, &mut self.design.min_len, "", 58.0); kit::para(ui, "to", theme::font(12.0), p.muted, 18.0); kit::field_w(ui, &mut self.design.max_len, "", 58.0); kit::para(ui, "bases", theme::font(12.0), p.muted, 18.0); }); });
                });
                ui.add_space(8.0);
                widgets::checkbox(ui, &mut self.design.exact, "Start exactly at the ends of the region");
            });
            step(ui, "3", &mut |ui| {
                ui.horizontal(|ui| { kit::para(ui, "Add to the 5′ end ", theme::semibold(13.0), p.ink, 19.5); kit::para(ui, "(optional)", theme::font(10.8), p.muted, 19.5); });
                ui.add_space(8.0);
                kit::grid_rows(ui, 210.0, 14.0, 10.0, &mut [0u8, 1], |ui, i| if *i == 0 { kit::labeled(ui, "Forward primer", |ui| { if kit::mono_field(ui, &mut self.design.fwd_tail, "e.g. GGTCTC") { self.design.fwd_tail = pl::clean_seq(&self.design.fwd_tail); } }); } else { kit::labeled(ui, "Reverse primer", |ui| { if kit::mono_field(ui, &mut self.design.rev_tail, "e.g. GGTCTC") { self.design.rev_tail = pl::clean_seq(&self.design.rev_tail); } }); });
                ui.add_space(6.0);
                kit::para(ui, "Tails are extra bases that do not pair, such as an enzyme site. The pairing part always ends at the primer's 3′ end.", theme::font(12.0), p.muted, 18.0);
            });
            let r = egui::CollapsingHeader::new(egui::RichText::new("Product size, masked regions and variants").font(theme::font(14.0)).color(p.ink)).default_open(more_open).show(ui, |ui| {
                kit::grid_rows(ui, 210.0, 14.0, 10.0, &mut [0u8, 1, 2], |ui, i| match *i {
                    0 => kit::labeled(ui, "Product size", |ui| { ui.horizontal(|ui| { kit::field_w(ui, &mut self.design.pmin, "any", 72.0); kit::para(ui, "to", theme::font(12.0), p.muted, 18.0); kit::field_w(ui, &mut self.design.pmax, "any", 72.0); kit::para(ui, "bp", theme::font(12.0), p.muted, 18.0); }); }),
                    1 => kit::labeled(ui, "Masked regions", |ui| { kit::text_field(ui, &mut self.design.masks, "e.g. 120-140, 300"); kit::para(ui, "Regions no primer may touch, for example repeats.", theme::font(12.0), p.muted, 18.0); }),
                    _ => kit::labeled(ui, "Variant positions", |ui| { kit::text_field(ui, &mut self.design.variants, "e.g. 215, 400"); kit::para(ui, "Kept out of the last bases of each primer.", theme::font(12.0), p.muted, 18.0); }),
                });
            });
            more_open = r.openness > 0.5; self.open_more = more_open;
            ui.add_space(10.0);
            if Btn::new("Design primers").primary().size(14.0, 22.0, 8.0).show(ui).clicked() { self.run_design(host); }
        });
        ui.add_space(10.0);
        match &self.pairs {
            Pairs::None => {}
            Pairs::Msg(m) => { let m = m.clone(); kit::error(ui, &m); }
            Pairs::List(l) if l.is_empty() => { kit::para(ui, "No suitable pair was found. Try a wider length range, a different Tm, or allow primers to start outside the region.", theme::font(14.0), p.muted, 21.0); }
            Pairs::List(l) => {
                let l = l.clone();
                let mut use_: Option<usize> = None;
                ui.scope(|ui| { ui.set_max_width(760.0_f32.min(ui.available_width()));
                    for (i, pv) in l.iter().enumerate() {
                        kit::boxed(ui, p.bg, 12, egui::Margin::symmetric(14, 12), |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                kit::para(ui, &format!("Pair {}", i + 1), theme::bold(13.0), p.ink, 19.5);
                                kit::para(ui, &format!("{} bp product", kit::num(pv.size as f64)), theme::font(12.0), p.muted, 18.0);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if Btn::new("Add to sequence").primary().size(14.0, 14.0, 3.0).show(ui).clicked() { use_ = Some(i); } });
                            });
                            for (lab, s, t, tm) in [("Forward", &pv.fwd_full, pv.fwd_tail, pv.fwd_tm), ("Reverse", &pv.rev_full, pv.rev_tail, pv.rev_tm)] {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    ui.allocate_ui(vec2(52.0, 18.0), |ui| { kit::para(ui, lab, theme::font(12.0), p.muted, 18.0); });
                                    ui.allocate_ui(vec2((ui.available_width() - 90.0).max(100.0), 18.0), |ui| { kit::seq_text(ui, s, t, 13.0, None); });
                                    ui.label(egui::RichText::new(format!("Tm {}", kit::deg(tm))).font(theme::font(12.0)).color(p.muted));
                                });
                            }
                            let note = if pv.notes.is_empty() { if pv.tm_diff < 1.0 { "Melting temperatures match within 1 °C".to_string() } else { String::new() } } else { pv.notes.join("; ") };
                            if !note.is_empty() { kit::para(ui, &note, theme::font(12.0), p.muted, 18.0); }
                        });
                        ui.add_space(10.0);
                    }
                    kit::hint(ui, "Best first. Each pair was checked for uniqueness, 3′ end strength, runs, hairpins and primer-dimers (estimates). Tm is for the pairing part; dimmed tails are not counted.");
                    tm_note(ui, &cond, "binding");
                });
                if let Some(i) = use_ {
                    let pv = &l[i];
                    let nm: String = doc.name.chars().take(14).collect::<String>().split_whitespace().collect::<Vec<_>>().join("_");
                    let nm = if nm.is_empty() { "seq".to_string() } else { nm };
                    let used: Vec<String> = primers_of(&doc).into_iter().filter_map(|x| x.name).collect();
                    let mut k = 1;
                    while used.contains(&format!("{nm}_F{k}")) { k += 1; }
                    if Self::add_to_sequence(host, &format!("{nm}_F{k}"), &pv.fwd_full) { Self::add_to_sequence(host, &format!("{nm}_R{k}"), &pv.rev_full); }
                }
            }
        }
    }

    /// "Use this pair" on the first designed pair (screenshots and tests).
    pub fn use_first_pair(&mut self, host: &mut dyn PaneHost) {
        let Pairs::List(l) = &self.pairs else { return };
        let Some(pv) = l.first() else { return };
        let (fwd, rev) = (pv.fwd_full.clone(), pv.rev_full.clone());
        let doc = host.doc().clone();
        let nm: String = doc.name.chars().take(14).collect::<String>().split_whitespace().collect::<Vec<_>>().join("_");
        let nm = if nm.is_empty() { "seq".to_string() } else { nm };
        let used: Vec<String> = primers_of(&doc).into_iter().filter_map(|x| x.name).collect();
        let mut k = 1;
        while used.contains(&format!("{nm}_F{k}")) { k += 1; }
        if Self::add_to_sequence(host, &format!("{nm}_F{k}"), &fwd) { Self::add_to_sequence(host, &format!("{nm}_R{k}"), &rev); }
    }

    // ---------------------------------------------------------------- mutagenesis
    fn cds_around(doc: &Doc, a: usize, b: usize) -> Option<usize> {
        doc.features.iter().position(|f| f.r#type == "CDS" && f.locations.len() == 1 && f.locations[0].from <= a as i64 && f.locations[0].to >= b as i64 && (f.locations[0].to - f.locations[0].from) % 3 == 0)
    }
    fn codons_of(f: &Feature, a: usize, b: usize) -> (mu::Cds, Vec<f64>) {
        let l = &f.locations[0];
        let minus = f.strand < 0;
        let mut set = BTreeSet::new();
        for pos in a as i64..(b.max(a + 1)) as i64 { set.insert(if minus { (l.to - 1 - pos).div_euclid(3) + 1 } else { (pos - l.from).div_euclid(3) + 1 }); }
        (mu::Cds { from: l.from, to: l.to, strand: Some(if minus { -1 } else { 1 }) }, set.into_iter().map(|x| x as f64).collect())
    }
    pub fn run_mut(&mut self, host: &dyn PaneHost) {
        let Some((a, b)) = host.selection() else { return };
        let doc = host.doc();
        let cond = host.conditions();
        let tm = kit::parse_f(&self.design.target_tm).unwrap_or(60.0);
        let f = &self.mut_form;
        let o = mu::DesignOpts { target_tm: Some(tm), conditions: cond, ..Default::default() };
        self.mut_out = (|| {
            if a > b { return MutOut::Msg("Choose bases that do not cross the start of the sequence.".into()); }
            if f.sat {
                let Some(i) = Self::cds_around(doc, a, b) else { return MutOut::Msg("Select bases inside one coding feature (CDS) to randomise its codons.".into()) };
                let (cds, codons) = Self::codons_of(&doc.features[i], a, b);
                if codons.len() > 20 { return MutOut::Msg(format!("That covers {} codons; select 20 or fewer.", codons.len())); }
                return match mu::saturation(&doc.seq, doc.circular, &mu::Spec { cds, codons, scheme: Some(f.scheme.clone()), method: Some("overlapping".into()), options: Some(o) }) { Ok(s) => MutOut::Sat(s), Err(e) => MutOut::Msg(e) };
            }
            let rep = pl::clean_seq(&f.replacement);
            if rep.len() != f.replacement.split_whitespace().collect::<String>().len() { return MutOut::Msg("The new bases can only use A, C, G, T and ambiguity codes.".into()); }
            if a == b && rep.is_empty() { return MutOut::Msg("Click between two bases and type the bases to insert.".into()); }
            let ch = if a == b { mu::Change { kind: Some("insertion".into()), at: Some(a as i64), insert: Some(rep.clone()), ..Default::default() } }
                else if !rep.is_empty() { mu::Change { kind: Some("substitution".into()), from: Some(a as i64), to: Some(b as i64), replacement: Some(rep.clone()), ..Default::default() } }
                else { mu::Change { kind: Some("deletion".into()), from: Some(a as i64), to: Some(b as i64), ..Default::default() } };
            let rank = match mu::choose_method(&ch, Some(doc.circular)) { Ok(r) => r, Err(e) => return MutOut::Msg(e) };
            let o2 = mu::DesignOpts { method: if f.method.is_empty() { None } else { Some(f.method.clone()) }, ..o };
            match mu::design(&doc.seq, doc.circular, &ch, &o2) { Ok(design) => MutOut::Change { rank, design, from: a as i64, to: b as i64, rep }, Err(e) => MutOut::Msg(e) }
        })();
    }
    fn mut_table(ui: &mut Ui, id: impl std::hash::Hash, primers: &[(String, &mu::Primer)]) {
        let rows: Vec<Vec<Cell>> = primers.iter().map(|(n, x)| vec![Cell::t(n.clone()), Cell::mono(x.seq.clone()), Cell::t(x.length.to_string()), Cell::t(kit::deg(x.tm)), Cell::t(x.role.clone())]).collect();
        kit::table(ui, id, &["Primer", "Sequence 5′→3′", "Length", "Tm (pairing part)", "Role"], &rows, 380.0);
    }
    fn mut_tab(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        let doc = host.doc().clone();
        let cond = host.conditions();
        let sel = host.selection();
        kit::h3(ui, "Mutagenesis primers", 14.0, 12.0, 6.0);
        let cds = sel.filter(|(a, b)| a < b).and_then(|(a, b)| Self::cds_around(&doc, a, b));
        let n = doc.seq.len() as i64;
        let seltxt = sel.map(|(a, b)| if a == b { format!("Insert at {}", layout::range_text(a as i64, b as i64, n)) } else { format!("{}{} ({} bp)", if self.mut_form.sat { "Randomise codons covering " } else { "Replace " }, range_of(&doc, a, b), b - a) });
        match &seltxt { Some(s) => { kit::runs(ui, &[(s, true), (&format!(".{}", if self.mut_form.sat { "" } else { " Type the new bases below; leave it empty to delete the selection." }), false)], 12.0, p.muted, 18.0); },
            None => { kit::para(ui, &format!("Select the bases to change on the map or in the Sequence view (or click between two bases to insert).{}", if self.mut_form.sat { "" } else { " Type the new bases below; leave it empty to delete the selection." }), theme::font(12.0), p.muted, 18.0); } }
        ui.add_space(8.0);
        let mut go = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if self.mut_form.sat {
                kit::para(ui, "Degenerate codon", theme::font(13.0), p.ink, 19.5);
                let mut s = self.mut_form.scheme.clone();
                let o: Vec<(String, String)> = degenerate::schemes().keys().map(|k| (k.clone(), k.clone())).collect();
                ui.allocate_ui(vec2(150.0, 32.0), |ui| { kit::select(ui, "mut-scheme", &mut s, &o); });
                self.mut_form.scheme = s;
            } else {
                kit::para(ui, "New bases", theme::font(13.0), p.ink, 19.5);
                widgets::TextInput::new(&mut self.mut_form.replacement).hint("e.g. GCC (empty = delete)").mono().width(200.0).show(ui);
            }
            if cds.is_some() || self.mut_form.sat { let mut s = self.mut_form.sat; if widgets::checkbox(ui, &mut s, "Randomise the selected codons (saturation)").changed() { self.mut_form.sat = s; self.mut_out = MutOut::None; } }
            if !self.mut_form.sat {
                kit::para(ui, "Method", theme::font(13.0), p.ink, 19.5);
                let mut m = self.mut_form.method.clone();
                let mut o = vec![(String::new(), "Best for this change".to_string())];
                for k in ["overlapping", "back-to-back", "inverse", "single-primer"] { o.push((k.to_string(), mu::label(k).to_string())); }
                ui.allocate_ui(vec2(260.0, 32.0), |ui| { kit::select(ui, "mut-method", &mut m, &o); });
                self.mut_form.method = m;
            }
            kit::para(ui, "Target Tm", theme::font(13.0), p.ink, 19.5);
            kit::field_w(ui, &mut self.design.target_tm, "", 70.0);
            kit::para(ui, "°C", theme::font(13.0), p.ink, 19.5);
            if Btn::new("Design primers").primary().enabled(sel.is_some()).show(ui).clicked() { go = true; }
        });
        if go { self.run_mut(host); }
        ui.add_space(8.0);
        match &self.mut_out {
            MutOut::None => {}
            MutOut::Msg(m) => { let m = m.clone(); kit::error(ui, &m); }
            MutOut::Sat(r) => {
                let r = r.clone();
                if !r.notes.is_empty() { kit::warn_list(ui, &r.notes); }
                kit::hint(ui, &format!("{}: {} codons, {} amino acids. Pick about {} clones for 95% coverage of each DNA variant.", r.info.name, r.info.codons, r.info.n_aa, kit::num(r.library.clones_dna)));
                for pos in &r.positions { for x in &pos.designs {
                    kit::h3(ui, &format!("Codon {} ({}, {}){}", pos.codon_number, pos.wild_type, pos.wild_type_aa, if pos.designs.len() > 1 { format!(" · {} (ratio {})", x.codon.clone().unwrap_or_default(), x.ratio.unwrap_or(0.0)) } else { String::new() }), 13.0, 14.0, 6.0);
                    let rows: Vec<(String, &mu::Primer)> = x.primers.iter().map(|q| (format!("{}_{}", q.name, pos.codon_number), q)).collect();
                    Self::mut_table(ui, ("mut-sat", pos.codon_number as i64, x.codon.clone()), &rows);
                } }
                tm_note(ui, &cond, "binding");
            }
            MutOut::Change { rank, design, from, to, rep } => {
                let (rank, design, from, to, rep) = (rank.clone(), design.clone(), *from, *to, rep.clone());
                let rows: Vec<Vec<Cell>> = rank.iter().map(|x| vec![Cell::t(format!("{}{}", x.label, if x.method == design.method { " · used" } else { "" })), Cell::t(format!("{}", x.score)), Cell::t(x.reasons.iter().chain(x.cautions.iter()).cloned().collect::<Vec<_>>().join(" "))]).collect();
                kit::table(ui, "mut-rank", &["Method", "Fit (rule of thumb)", "Why"], &rows, 420.0);
                kit::h3(ui, &format!("Primers · {}", design.label), 13.0, 14.0, 6.0);
                let pr_rows: Vec<(String, &mu::Primer)> = design.primers.iter().map(|q| (q.name.clone(), q)).collect();
                Self::mut_table(ui, "mut-primers", &pr_rows);
                tm_note(ui, &cond, "binding");
                let w: Vec<String> = design.warnings.iter().chain(design.notes.iter()).cloned().collect();
                if !w.is_empty() { kit::warn_list(ui, &w); }
                kit::hint(ui, &format!("Product {} bp ({}{}).", kit::num(design.product_length as f64), if design.delta >= 0 { "+" } else { "" }, design.delta));
                if kit::btn(ui, "Open the changed sequence") {
                    if let Ok(m) = edit::replace_range(&kit::to_document(&doc), from, to, &rep) {
                        if let Some(mut d) = kit::from_value(kit::to_value_of(&m)) { d.name = format!("{} mutant", doc.name); d.primers = vec![]; host.open_doc(d); }
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- the dialog
    fn dialog(&mut self, ctx: &egui::Context, host: &mut dyn PaneHost) {
        let Some(mode) = self.dlg.as_ref().map(|d| d.mode) else { return };
        let p = pal(ctx);
        let cond = host.conditions();
        let doc = host.doc().clone();
        let is_new = mode != DlgMode::View;
        let mut open = true;
        let mut reanalyse = false;
        let mut action: Option<&str> = None;
        let title = match mode { DlgMode::Edit => "Edit primer".to_string(), DlgMode::New => "New primer".to_string(), DlgMode::View => self.dlg.as_ref().and_then(|d| d.existing.as_ref()).and_then(|e| e.name.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Primer".into()) };
        let mut shown: Option<usize> = None;
        let mut dlg = self.dlg.take().unwrap();
        let mut cancel = false;
        let mut enter_add = false;
        Dialog::new("pp-primer", &title).width(720.0).show(ctx, &mut open, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if is_new {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (name_id, seq_id) = (egui::Id::new("pp-new-name"), egui::Id::new("pp-new-seq"));
                    let r = widgets::TextInput::new(&mut dlg.name).hint("Name, e.g. M13F").width(200.0).id(name_id).show(ui);
                    // the name box has the keyboard when the window opens; Enter there moves on to the sequence
                    if !dlg.focused_once { dlg.focused_once = true; r.request_focus(); }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { ui.memory_mut(|m| m.request_focus(seq_id)); }
                    let w = (ui.available_width()).max(200.0);
                    let rs = widgets::TextInput::new(&mut dlg.seq).hint("Sequence 5′→3′ (A C G T; ambiguity codes allowed)").mono().width(w).id(seq_id).show(ui);
                    if rs.changed() { reanalyse = true; }
                    if rs.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { enter_add = true; }
                });
                if let Some((from, s)) = dlg.sel.clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        kit::para(ui, &format!("The highlighted {} bases as a", pl::clean_seq(&s).len()), theme::font(13.0), p.ink, 19.5);
                        let mut rev = dlg.dir_rev;
                        let a = widgets::radio(ui, &mut rev, false, "Forward primer (same letters as the DNA)").changed();
                        let b = widgets::radio(ui, &mut rev, true, "Reverse primer (reverse complement)").changed();
                        if a || b {
                            dlg.dir_rev = rev;
                            let c = pl::clean_seq(&s);
                            dlg.seq = if rev { clonebio_core::dna::reverse_complement(&c) } else { c.clone() };
                            dlg.name = Self::name_from_selection(&doc, rev, from, c.len());
                            reanalyse = true; action = Some("reset-ticks");
                        }
                    });
                }
            } else {
                let e = dlg.existing.clone().unwrap();
                kit::boxed(ui, p.bg, 8, egui::Margin::symmetric(10, 8), |ui| kit::seq_text(ui, e.seq.as_deref().unwrap_or(""), e.tail.max(0) as usize, 13.0, None));
            }
            // analysis
            let seq = dlg.cur_seq.clone();
            if seq.len() < 8 { kit::para(ui, "Type or paste the primer to see its melting temperature, quality checks and everywhere it binds.", theme::font(12.0), p.muted, 18.0); }
            else {
                let annealed: String = if let Some(s0) = dlg.sites.first() { seq[seq.len() - s0.matched..].to_string() } else { seq.clone() };
                let d = if annealed.chars().all(|c| "ACGT".contains(c)) { Some(pr::describe(&annealed, &cond)) } else { None };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    kit::runs(ui, &[(&seq.len().to_string(), true), (" bases", false)], 13.0, p.ink, 19.5);
                    if let Some(d) = &d {
                        let up = if dlg.sites.first().is_some_and(|s| s.upper_bound == Some(true)) { "up to " } else { "" };
                        kit::runs(ui, &[("Tm (pairing part) ", false), (&format!("{up}{}", kit::deg(d.tm)), true)], 13.0, p.ink, 19.5);
                        kit::runs(ui, &[("GC ", false), (&format!("{:.0}%", d.gc), true)], 13.0, p.ink, 19.5);
                    } else { kit::para(ui, "Tm needs A, C, G, T only", theme::font(13.0), p.muted, 19.5); }
                });
                if let Some(d) = &d { if !d.warnings.is_empty() { kit::warn_list(ui, &d.warnings); } }
                if dlg.sites.is_empty() { kit::para(ui, "This primer does not bind this sequence: it needs 12 or more matching bases at its 3′ end.", theme::font(12.0), p.muted, 18.0); }
                else {
                    if dlg.sites.len() > 1 {
                        let msg = format!("! This primer binds in {} places. In a PCR it will prime from every one of them. Tick the sites you want to annotate.", dlg.sites.len());
                        kit::boxed(ui, Color32::from_rgba_unmultiplied(220, 38, 38, 26), 8, egui::Margin::symmetric(10, 8), |ui| { kit::para(ui, &msg, theme::font(13.0), p.error, 19.5); });
                    } else { kit::para(ui, "Binds in one place.", theme::font(13.0), p.ink, 19.5); }
                    let rows: Vec<Vec<Cell>> = dlg.sites.iter().enumerate().map(|(i, x)| {
                        let kind = if x.gapped == Some(true) { format!("pairs across {} {}{}", x.edits.unwrap_or(0), if x.edits == Some(1) { "gap or mismatch" } else { "gaps or mismatches" }, if x.tail > 0 { format!(", 5′ tail of {}", x.tail) } else { String::new() }) } else if x.tail > 0 { format!("5′ tail of {} {}", x.tail, if x.tail == 1 { "base" } else { "bases" }) } else { "whole primer pairs".into() };
                        vec![if is_new { Cell::check(dlg.checked.contains(&i)) } else { Cell::t("") }, Cell::t((i + 1).to_string()), Cell::t(format!("{}{}", if x.strand > 0 { "→ " } else { "← " }, range_of(&doc, x.from, x.to))), Cell::t(if x.strand > 0 { "top strand (forward)" } else { "bottom strand (reverse)" }),
                            Cell::t(format!("{} of {} bases", x.matched, x.length)), Cell::t(kind), Cell::t(deg_site(x)), if !is_new && !dlg.annotated.get(i).copied().unwrap_or(false) { Cell::buttons(&["Show", "Annotate"]) } else { Cell::buttons(&["Show"]) }]
                    }).collect();
                    if let Some((ri, ci, bi)) = kit::table(ui, "pd-sites", &["", "#", "Position", "Strand", "Pairs", "Tail", "Tm (pairing part)", ""], &rows, 220.0) {
                        if ci == 0 { if !dlg.checked.remove(&ri) { dlg.checked.insert(ri); } }
                        else if ci == 7 { if bi == 0 { shown = Some(ri); } else { action = Some("annotate"); shown = Some(ri); } }
                    }
                    for (i, x) in dlg.sites.iter().enumerate().take(4) { binding_picture(ui, &doc, x, i, &seq, dlg.sites.len()); }
                }
                if let Some(d) = &d { tm_note(ui, &cond, "binding"); let _ = d; }
            }
            widgets::dialog_buttons(ui, |ui| {
                let can_add = !dlg.sites.is_empty() && (!dlg.checked.is_empty() || !is_new);
                if enter_add && can_add { action = Some("add"); }
                match mode {
                    DlgMode::View => {
                        if Btn::new("Close").primary().show(ui).clicked() { cancel = true; }
                        if dlg.existing.as_ref().is_some_and(|e| !e.feature_id.is_null()) && Btn::new("Remove from sequence").show(ui).clicked() { action = Some("remove"); }
                    }
                    _ => {
                        if Btn::new(if mode == DlgMode::Edit { "Save changes" } else { "Add to this sequence" }).primary().enabled(can_add).show(ui).clicked() { action = Some("add"); }
                        if Btn::new("Cancel").show(ui).clicked() { cancel = true; }
                        if mode == DlgMode::Edit && Btn::new("Remove primer").show(ui).clicked() { action = Some("remove-edit"); }
                    }
                }
            });
        });
        if cancel { open = false; }
        self.dlg = Some(dlg);
        if reanalyse { self.analyse_dialog(host); if action == Some("reset-ticks") { if let Some(d) = self.dlg.as_mut() { d.checked = (0..d.sites.len()).collect(); } } else if let Some(d) = self.dlg.as_mut() { if d.mode == DlgMode::New { d.checked = (0..d.sites.len()).collect(); } } }
        if let Some(i) = shown { let (f, t, s) = { let x = &self.dlg.as_ref().unwrap().sites[i]; (x.from, x.to, x.strand) }; if action != Some("annotate") { host.select(f, t); host.notify(&format!("Showing {} binding site {}.", if s > 0 { "forward" } else { "reverse" }, i + 1)); } }
        match action {
            Some("add") => {
                let d = self.dlg.as_ref().unwrap();
                let name = if d.name.trim().is_empty() { "primer".to_string() } else { d.name.trim().to_string() };
                let seq = d.cur_seq.clone();
                let chosen: Vec<Feature> = d.sites.iter().enumerate().filter(|(i, _)| d.checked.contains(i)).filter_map(|(_, s)| feature_from(pl::primer_feature(&name, &seq, &pl::Site { from: s.from as i64, to: s.to as i64, strand: s.strand as i64 }))).collect();
                if chosen.is_empty() { host.notify("Tick at least one binding site to add."); }
                else {
                    let n = chosen.len();
                    if mode == DlgMode::Edit { if let Some(id) = d.existing.as_ref().map(|e| e.feature_id.clone()) { host.replace_feature(&id, chosen); host.notify(&format!("Saved {name}.")); } }
                    else { host.add_features(chosen); host.notify(&format!("Added {} at {} site{}.", name, n, if n == 1 { "" } else { "s" })); }
                    self.dlg = None;
                }
            }
            Some("remove") | Some("remove-edit") => { if let Some(id) = self.dlg.as_ref().and_then(|d| d.existing.as_ref()).map(|e| e.feature_id.clone()) { host.remove_feature(&id); } self.dlg = None; }
            Some("annotate") => {
                if let (Some(i), Some(d)) = (shown, self.dlg.as_ref()) {
                    let (name, seq) = d.existing.as_ref().map(|e| (e.name.clone().unwrap_or_default(), e.seq.clone().unwrap_or_default())).unwrap_or_default();
                    let s = &d.sites[i];
                    if let Some(f) = feature_from(pl::primer_feature(&name, &seq, &pl::Site { from: s.from as i64, to: s.to as i64, strand: s.strand as i64 })) { host.add_features(vec![f]); }
                    self.dlg = None;
                }
            }
            _ => {}
        }
        if !open { self.dlg = None; }
    }
}

fn host_selection(host: &dyn PaneHost) -> Option<(usize, String)> {
    host.selection().filter(|(a, b)| a < b && *b <= host.doc().seq.len()).map(|(a, b)| (a, host.doc().seq[a..b].to_string()))
}

/// Targets of the specificity check: this sequence (when ticked) and the pasted ones.
pub fn spec_targets(sp: &SpecState, doc: &Doc) -> Vec<ps::Target> {
    let mut out = vec![];
    if sp.include_this && doc.molecule != "protein" { out.push(ps::Target { name: if doc.name.is_empty() { "this sequence".into() } else { doc.name.clone() }, seq: doc.seq.clone(), circular: doc.circular }); }
    let text = sp.text.as_str();
    let blocks: Vec<&str> = if text.contains('>') { text.split('>').filter(|b| !b.trim().is_empty()).collect() } else if text.trim().is_empty() { vec![] } else { vec![text] };
    for (i, b) in blocks.iter().enumerate() {
        let lines: Vec<&str> = b.lines().collect();
        let first = lines.first().copied().unwrap_or("");
        let fasta = text.contains('>') && !first.chars().all(|c| "ACGTNacgtn \t".contains(c));
        let seq: String = lines.iter().skip(if fasta { 1 } else { 0 }).copied().collect::<String>().chars().filter(|c| c.is_ascii_alphabetic()).collect();
        if !seq.is_empty() { out.push(ps::Target { name: if fasta { first.split_whitespace().next().unwrap_or("").to_string() } else { format!("pasted sequence {}", i + 1) }, seq, circular: false }); }
    }
    out
}

/// One piece of a binding picture and how it is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hl { Plain, Bind, Tail, X, Primer }
pub type Runs = Vec<(String, Hl)>;
pub struct Picture { pub head: String, pub rows: Vec<(String, Runs)> }

/// The picture of where a primer sits on the DNA (`bindingPicture`): data first, so it can be tested.
pub fn picture(doc: &Doc, site: &pcr::BindingSite, index: usize, primer: &str, total: usize) -> Picture {
    let seq = doc.seq.as_str();
    let n = seq.len();
    let fwd = site.strand > 0;
    let pre = if total > 1 { format!("Site {} · ", index + 1) } else { String::new() };
    let span = format!("bases {}–{}", site.from + 1, if site.to == 0 { n } else { site.to });
    if site.gapped == Some(true) {
        let mut slice = if site.to > site.from { seq[site.from..site.to].to_string() } else { format!("{}{}", &seq[site.from..], &seq[..site.to]) };
        if !fwd { slice = clonebio_core::dna::reverse_complement(&slice); }
        let a = primeralign::align(primer, &slice);
        let (pc, sc): (Vec<char>, Vec<char>) = (primer.to_uppercase().chars().collect(), slice.to_uppercase().chars().collect());
        let (mut pr1, mut tp): (Runs, Runs) = (vec![], vec![]);
        for o in &a.ops {
            let pch = o.p.map(|i| pc[i]).unwrap_or('-');
            let tch = o.j.map(|j| sc[j]).unwrap_or(if o.t == 't' { ' ' } else { '-' });
            let hl = match o.t { 'x' | 'i' | 'd' => Hl::X, 't' => Hl::Tail, _ => Hl::Plain };
            pr1.push((pch.to_string(), hl));
            tp.push((tch.to_string(), if hl == Hl::X { Hl::X } else { Hl::Plain }));
        }
        let notes: Vec<String> = [if a.mismatches > 0 { format!("{} mismatch{}", a.mismatches, if a.mismatches > 1 { "es" } else { "" }) } else { String::new() }, if a.insertions > 0 { format!("{} extra base{} in the primer", a.insertions, if a.insertions > 1 { "s" } else { "" }) } else { String::new() },
            if a.deletions > 0 { format!("{} base{} missing from the primer", a.deletions, if a.deletions > 1 { "s" } else { "" }) } else { String::new() }, if a.tail > 0 { format!("{}-base tail", a.tail) } else { String::new() }].into_iter().filter(|s| !s.is_empty()).collect();
        return Picture { head: format!("{pre}{} · {span} · {}", if fwd { "forward" } else { "reverse" }, notes.join(", ")), rows: vec![("primer 5′→3′".into(), pr1.into_iter().map(|(s, h)| (s, if h == Hl::Plain { Hl::Primer } else { h })).collect()), (if fwd { "template 5′→3′" } else { "template (bottom strand)" }.into(), tp)] };
    }
    let ctx = 14usize;
    let (k, tail) = (site.matched, site.tail);
    let len = if site.to > site.from { site.to - site.from } else { site.to + n - site.from };
    let (left, right) = if fwd { (ctx.max(tail), ctx) } else { (ctx, ctx.max(tail)) };
    let cols = left + len + right;
    let bytes = seq.as_bytes();
    let at = |i: i64| -> char { if doc.circular { bytes[(((i % n as i64) + n as i64) % n as i64) as usize] as char } else if i >= 0 && (i as usize) < n { bytes[i as usize] as char } else { ' ' } };
    let (mut top, mut bottom) = (String::new(), String::new());
    for i in -(left as i64)..(len + right) as i64 { let b = at(site.from as i64 + i); top.push(b); bottom.push(clonebio_core::dna::complement(&b.to_string()).chars().next().unwrap_or(' ')); }
    let annealed: String = primer.chars().skip(primer.len() - k).collect();
    let tail_seq: String = primer.chars().take(primer.len() - k).collect();
    let line: String = if fwd { format!("{}{}{}", " ".repeat(left - tail), tail_seq, annealed) } else { format!("{}{}{}", " ".repeat(left), annealed.chars().rev().collect::<String>(), tail_seq.chars().rev().collect::<String>()) };
    let mark = |t: &str| -> Runs { let c: Vec<char> = format!("{:<w$}", t, w = cols).chars().collect(); vec![(c[..left].iter().collect(), Hl::Plain), (c[left..left + len].iter().collect(), Hl::Bind), (c[left + len..].iter().collect(), Hl::Plain)] };
    let (t0, t1) = if fwd { (left - tail, left) } else { (left + len, left + len + tail) };
    let lc: Vec<char> = line.chars().collect();
    let prow: Runs = if tail > 0 { vec![(lc[..t0.min(lc.len())].iter().collect(), Hl::Primer), (lc[t0.min(lc.len())..t1.min(lc.len())].iter().collect(), Hl::Tail), (lc[t1.min(lc.len())..].iter().collect(), Hl::Primer)] } else { vec![(line.clone(), Hl::Primer)] };
    let primer_row = (format!("primer {}", if fwd { "5′→3′ →" } else { "3′←5′ ←" }), prow);
    let head = format!("{pre}{} · {span}{}", if fwd { "forward" } else { "reverse" }, if tail > 0 { format!(" · {tail}-base tail") } else { String::new() });
    let mut rows = vec![];
    if fwd { rows.push(primer_row.clone()); }
    rows.push(("top 5′→3′".into(), mark(&top)));
    rows.push(("bottom 3′←5′".into(), mark(&bottom)));
    if !fwd { rows.push(primer_row); }
    Picture { head, rows }
}

fn binding_picture(ui: &mut Ui, doc: &Doc, site: &pcr::BindingSite, index: usize, primer: &str, total: usize) {
    let p = pal(ui.ctx());
    let pic = picture(doc, site, index, primer, total);
    ui.add_space(6.0);
    kit::boxed(ui, p.bg, 8, egui::Margin::symmetric(10, 8), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        kit::para(ui, &pic.head, theme::font(12.0), p.muted, 18.0);
        ui.add_space(4.0);
        widgets::scroll_with(ui, egui::ScrollArea::horizontal().id_salt(("pd-pic", index)).auto_shrink([false, true]), |ui| {
            for (lab, runs) in &pic.rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.allocate_ui(vec2(108.0, 20.0), |ui| { kit::para(ui, lab, theme::font(11.0), p.muted, 20.0); });
                    let mut job = egui::text::LayoutJob::default();
                    for (t, h) in runs {
                        let mut f = egui::text::TextFormat { font_id: theme::mono(13.0), color: p.ink, line_height: Some(19.5), extra_letter_spacing: 0.06 * 13.0, ..Default::default() };
                        match h {
                            Hl::Bind => f.background = mix(p.accent, 45.0, Color32::TRANSPARENT),
                            Hl::Tail => { f.color = p.ink.gamma_multiply(0.55); f.underline = Stroke::new(1.0_f32, p.ink.gamma_multiply(0.55)); }
                            Hl::X => { f.color = p.error; f.background = Color32::from_rgba_unmultiplied(224, 90, 90, 51); }
                            Hl::Primer => { f.color = p.accent_strong; f.font_id = theme::mono(13.0); }
                            Hl::Plain => {}
                        }
                        job.append(t, 0.0, f);
                    }
                    let g = ui.painter().layout_job(job);
                    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(r.min, g, Color32::PLACEHOLDER);
                });
            }
        });
    });
    let _ = StrokeKind::Inside;
}

impl Pane for PrimersPane {
    fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        // `.pp` is padded 16px 20px, its children (`.pp-cond`, `.pp-subtabs`, `.pp-body`) are 860px at most. `.pp-cond` is empty here (the
        // `hidden` attribute loses to its `display: flex`) but still draws its padding and bottom rule: 17px.
        ui.painter().rect_filled(ui.max_rect(), 0.0, p.bg);
        let full = ui.max_rect();
        let col = Rect::from_min_max(pos2(full.min.x + 20.0, full.min.y + 16.0), pos2((full.min.x + 20.0 + 860.0).min(full.max.x - 20.0), full.max.y));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(col));
        let ui = &mut inner;
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let w = col.width();
        let y0 = col.min.y;
        ui.painter().hline(col.x_range(), y0 + 16.0 + 0.5, Stroke::new(1.0_f32, p.line));
        ui.add_space(17.0);
        let pills = ui.horizontal(|ui| {
            ui.set_width(w);
            ui.add_space(14.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.vertical(|ui| { ui.add_space(10.0); ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 6.0; for (s, label) in SUBS { if widgets::dock_tab(ui, label, self.sub == s).clicked() { self.sub = s; } } }); ui.add_space(10.0); });
        });
        let ry = pills.response.rect.max.y;
        ui.painter().hline(col.x_range(), ry + 0.5, Stroke::new(1.0_f32, p.line));
        ui.add_space(1.0);
        let body = ui.available_rect_before_wrap();
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(body));
        widgets::scroll_area(&mut bui, "primers", true, false, |ui| {
            egui::Frame::NONE.inner_margin(egui::Margin { left: 14, right: 14, top: 6, bottom: 24 }).show(ui, |ui| {
                ui.set_width((w - 28.0).max(100.0));
                match self.sub {
                    Sub::List => self.card_list(ui, host),
                    Sub::Pcr => self.pcr_tab(ui, host),
                    Sub::Design => self.design_tab(ui, host),
                    Sub::Mut => self.mut_tab(ui, host),
                }
            });
        });
        let ctx = ui.ctx().clone();
        self.dialog(&ctx, host);
    }
}
