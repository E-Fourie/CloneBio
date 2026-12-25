//! The Protein pane (`main:app/js/views/protein-pane.js`): what a protein is like (mass, charge, hydropathy, ...) and moving between protein
//! and DNA. In a protein file: properties, hydropathy plot, back-translation to DNA for a chosen host. In a DNA file: pick a coding
//! feature, its protein's properties, how well the codons suit a host, the protein as a new tab, a re-coded DNA, and the effect of a change.
use super::{kit, protein_tools::ProteinTools, pane_page, Pane, PaneHost};
use crate::{theme::{self, pal}, widgets::{self, Btn}};
use clonebio_core::{codon, enzymes, formats::{make_doc, Doc, DocParts, Feature}, gencode, protein as P, variant};
use eframe::egui::{self, pos2, vec2, Align2, Stroke, Ui};
use serde_json::{json, Value};

/// The protein being looked at, with its DNA when it came from a coding feature.
#[derive(Clone, Debug, Default)]
pub struct Source { pub name: String, pub protein: String, pub dna: Option<String>, pub feature: Option<usize>, pub partial: bool, pub table: i64, pub table_name: String, pub split_codons: usize }

pub fn cds_indexes(doc: &Doc) -> Vec<usize> { doc.features.iter().enumerate().filter(|(_, f)| f.r#type == "CDS").map(|(i, _)| i).collect() }
pub fn cds_length(doc: &Doc, f: &Feature) -> i64 { f.locations.iter().map(|l| if l.from <= l.to { l.to - l.from } else { doc.seq.len() as i64 - l.from + l.to }).sum() }

/// `WORDS` of the JS: what each kind of change does, in words.
pub fn words(consequence: &str) -> String {
    match consequence {
        "synonymous_variant" => "Silent: the same amino acid", "missense_variant" => "Missense: a different amino acid", "stop_gained" => "Stop gained: the protein ends early",
        "stop_lost" => "Stop lost: the protein runs on", "start_lost" => "Start lost: the first codon no longer starts translation", "frameshift_variant" => "Frameshift: the reading frame changes",
        "inframe_insertion" => "In-frame insertion", "inframe_deletion" => "In-frame deletion", "inframe_indel" => "In-frame replacement of a different length",
        "intron" => "Between two parts of the feature (an intron)", "spans_junction" => "Touches a join of the feature; not worked out", "outside" => "Outside this feature", o => o,
    }.to_string()
}

pub struct ProteinPane {
    pub vpos: String, pub vlen: String, pub vbases: String,
    pub feature: Option<usize>,
    pub host: String, pub window: String, pub mode: String, pub seed: String, pub avoid: String,
    pub result: Option<codon::BackTranslation>, pub error: String,
    pub tools: ProteinTools,
    last_sel: Option<(usize, usize)>,
}
impl Default for ProteinPane {
    fn default() -> Self {
        ProteinPane { vpos: String::new(), vlen: "1".into(), vbases: String::new(), feature: None, host: "e_coli".into(), window: "9".into(), mode: "most".into(), seed: "1".into(), avoid: String::new(), result: None, error: String::new(), tools: ProteinTools::default(), last_sel: None }
    }
}

impl ProteinPane {
    /// The protein of this document: itself, or the chosen coding feature translated (joins, strands, codon_start and transl_table honoured).
    pub fn source(&mut self, doc: &Doc) -> Option<Source> {
        if doc.molecule == "protein" { return Some(Source { name: doc.name.clone(), protein: doc.seq.clone(), table: 1, ..Default::default() }); }
        let list = cds_indexes(doc);
        if list.is_empty() { return None; }
        let i = if self.feature.is_some_and(|f| list.contains(&f)) { self.feature.unwrap() } else { list[0] };
        self.feature = Some(i);
        let f = &doc.features[i];
        let gf: gencode::Feature = serde_json::from_value(kit::to_value_of(f)).ok()?;
        let t = gencode::translate_cds(&doc.seq, &gf, None).ok()?;
        let name = if f.name.is_empty() { doc.name.clone() } else { f.name.clone() };
        Some(Source { name, protein: t.protein.trim_end_matches('*').to_string(), dna: Some(t.dna.clone()), feature: Some(i), partial: t.partial, table: t.table, table_name: gencode::get(t.table).map(|x| x.name.clone()).unwrap_or_default(), split_codons: t.split_codons.len() })
    }
    /// A selection inside a coding feature picks that feature.
    pub fn set_selection(&mut self, doc: &Doc, sel: Option<(usize, usize)>) {
        let Some((a, b)) = sel else { return };
        if doc.molecule == "protein" { return; }
        let hit = cds_indexes(doc).into_iter().find(|&i| doc.features[i].locations.iter().any(|l| l.from <= a as i64 && (b as i64) <= l.to));
        if let Some(i) = hit { if Some(i) != self.feature { self.feature = Some(i); self.result = None; } }
    }
    pub fn window_n(&self) -> u32 { (kit::parse_f(&self.window).unwrap_or(9.0).round() as i64).clamp(3, 41) as u32 }

    /// The "Re-code" / "Back-translate" button.
    pub fn design(&mut self, src: &Source) {
        self.error.clear(); self.result = None;
        let names: Vec<String> = self.avoid.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|s| !s.is_empty()).map(String::from).collect();
        let bad: Vec<&String> = names.iter().filter(|n| enzymes::by_name(n).is_none()).collect();
        if !bad.is_empty() { self.error = format!("Not an enzyme: {}", bad.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")); return; }
        let o = codon::BackOpts { table: Some(self.host.clone()), mode: Some(self.mode.clone()), seed: Some(kit::parse_f(&self.seed).filter(|x| *x != 0.0).unwrap_or(1.0)), avoid: names, stop: Some(true), min_fraction: None };
        match codon::back_translate(&src.protein, &o) { Ok(r) => self.result = Some(r), Err(e) => self.error = e }
    }

    /// The effect of the typed change on the chosen feature (`variantSection`).
    pub fn variant_effect(&self, doc: &Doc, src: &Source) -> Option<Result<variant::Effect, String>> {
        if self.vpos.is_empty() { return None; }
        let f = &doc.features[src.feature?];
        let pos = kit::parse_f(&self.vpos).unwrap_or(f64::NAN) - 1.0;
        let len = kit::parse_f(&self.vlen).unwrap_or(0.0).max(0.0);
        let (a, b) = (pos.max(0.0) as usize, ((pos + len).max(0.0) as usize).min(doc.seq.len()));
        let rf = if a <= b && a <= doc.seq.len() { doc.seq[a..b].to_uppercase() } else { String::new() };
        let alt: String = self.vbases.to_uppercase().chars().filter(|c| "ACGTN".contains(*c)).collect();
        Some(variant::effect(&kit::to_value(doc), &kit::to_value_of(f), &variant::Change { pos, ref_: Some(rf), alt: Some(alt) }, None))
    }

    /// "Open this protein as a new tab".
    pub fn protein_doc(src: &Source) -> Doc {
        make_doc(DocParts { name: Some(format!("{} protein", src.name)), molecule: Some("protein".into()), seq: Some(src.protein.clone()), circular: false, ..Default::default() })
    }
    /// "Open as a new sequence": the designed DNA with one CDS feature.
    pub fn dna_doc(&self, src: &Source) -> Option<Doc> {
        let r = self.result.as_ref()?;
        let n = r.dna.len();
        let host_name: String = codon::table(&self.host).map(|t| t.name.split(' ').take(2).collect::<Vec<_>>().join(" ")).unwrap_or_default();
        let f: Feature = serde_json::from_value(json!({ "type": "CDS", "name": src.name, "strand": 1, "locations": [{ "from": 0, "to": n, "strand": 1 }], "qualifiers": { "label": [src.name], "translation": [src.protein] } })).ok()?;
        Some(make_doc(DocParts { name: Some(format!("{} ({})", src.name, host_name)), molecule: Some("DNA".into()), seq: Some(r.dna.clone()), circular: false, features: vec![f], ..Default::default() }))
    }

    fn hydropathy_plot(&self, ui: &mut Ui, seq: &str) {
        let p = pal(ui.ctx());
        let w = self.window_n() | 1;
        let w = w.clamp(3, 41);
        let v = P::hydropathy(seq, w);
        let (vw, vh, l, b, t) = (720.0f32, 170.0f32, 36.0f32, 22.0f32, 8.0f32);
        let n = v.len();
        let pts: Vec<(f32, f32)> = v.iter().enumerate().filter_map(|(i, y)| y.filter(|y| y.is_finite()).map(|y| (l + (i as f32 / (n.max(2) - 1) as f32) * (vw - l - 6.0), t + ((4.5 - y as f32) / 9.0) * (vh - t - b)))).collect();
        if pts.len() < 2 { help_p(ui, "The protein is shorter than the window."); return; }
        let (rect, s) = kit::plot_box(ui, vw, vh, 860.0);
        let at = |x: f32, y: f32| pos2(rect.min.x + x * s, rect.min.y + y * s);
        let zero = t + (4.5 / 9.0) * (vh - t - b);
        kit::dashed(ui, at(l, zero), at(vw - 6.0, zero), p.map_line, 1.0);
        let tick = theme::font(10.0);
        for tv in [-4.0f32, -2.0, 2.0, 4.0] { ui.painter().text(at(l - 6.0, t + ((4.5 - tv) / 9.0) * (vh - t - b) + 4.0), Align2::RIGHT_BOTTOM, format!("{}", tv as i32), tick.clone(), p.muted); }
        ui.painter().text(at(l - 6.0, zero + 4.0), Align2::RIGHT_BOTTOM, "0", tick.clone(), p.muted);
        let step = if seq.len() > 600 { 100 } else if seq.len() > 200 { 50 } else { 20 };
        let mut q = step;
        while q < seq.len() { ui.painter().text(at(l + (q as f32 / (seq.len().max(2) - 1) as f32) * (vw - l - 6.0), vh - 6.0), Align2::CENTER_BOTTOM, q.to_string(), tick.clone(), p.muted); q += step; }
        ui.painter().add(egui::Shape::line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), Stroke::new(1.6 * s, p.accent)));
        ui.painter().text(at(vw - 6.0, t + 10.0), Align2::RIGHT_BOTTOM, "hydrophobic ↑", tick, p.muted);
    }

    fn composition(&self, ui: &mut Ui, props: &P::Properties) {
        let p = pal(ui.ctx());
        let (rect, _) = ui.allocate_exact_size(vec2((props.composition.len() as f32 * 22.0).max(10.0), 130.0), egui::Sense::hover());
        for (i, c) in props.composition.iter().enumerate() {
            let x = rect.min.x + i as f32 * 22.0;
            let h = (c.percent * 5.0).min(100.0).round() as f32;
            let bar = egui::Rect::from_min_max(pos2(x + 3.0, rect.max.y - 26.0 - h), pos2(x + 19.0, rect.max.y - 26.0));
            ui.painter().rect_filled(bar, egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, p.accent);
            ui.painter().text(pos2(x + 11.0, rect.max.y - 13.0), Align2::CENTER_BOTTOM, &c.aa, theme::mono(12.0), p.ink);
            ui.painter().text(pos2(x + 11.0, rect.max.y), Align2::CENTER_BOTTOM, kit::fixed(c.percent, 1), theme::font(9.0), p.muted);
            let r = egui::Rect::from_min_max(pos2(x, rect.min.y), pos2(x + 22.0, rect.max.y));
            if ui.rect_contains_pointer(r) { #[allow(deprecated)] // egui::Tooltip is the replacement; kept to leave tooltip behaviour untouched
            egui::show_tooltip_text(ui.ctx(), ui.layer_id(), egui::Id::new(("comp", i)), format!("{}: {}", c.aa, c.count)); }
        }
    }
}

impl Pane for ProteinPane {
    fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let sel = host.selection();
        if sel != self.last_sel { self.last_sel = sel; let d = host.doc().clone(); self.set_selection(&d, sel); }
        let doc = host.doc().clone();
        let src = self.source(&doc);
        let p = pal(ui.ctx());
        let is_protein = doc.molecule == "protein";
        let mut opens: Vec<Doc> = vec![];
        pane_page(ui, "protein", 860.0, |ui| {
            kit::h2(ui, "Protein", 18.0);
            ui.add_space(6.0);
            let Some(src) = src else {
                help_p(ui, "This sequence has no coding feature (CDS) to look at. Add a CDS annotation in the Features tab, or open a protein file.");
                self.tools.ui(ui, "", host);
                return;
            };
            let props = P::properties(&src.protein);
            if !is_protein {
                ui.add_space(12.0);
                let cds: Vec<(String, String)> = cds_indexes(&doc).iter().map(|&i| (i.to_string(), format!("{} · {} bp", doc.features[i].name, kit::num(cds_length(&doc, &doc.features[i]) as f64)))).collect();
                let hosts: Vec<(String, String)> = codon::list().iter().map(|t| (t.id.clone(), t.name.clone())).collect();
                let (mut fsel, mut hsel) = (self.feature.map(|i| i.to_string()).unwrap_or_default(), self.host.clone());
                kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8, 1], |ui, i| if *i == 0 { kit::labeled(ui, "Coding feature", |ui| { kit::select(ui, "pp-feature", &mut fsel, &cds); }) } else { kit::labeled(ui, "Host for codon use", |ui| { kit::select(ui, "pp-host", &mut hsel, &hosts); }) });
                if fsel != self.feature.map(|i| i.to_string()).unwrap_or_default() { self.feature = fsel.parse().ok(); self.result = None; }
                self.host = hsel;
                if src.partial { ui.add_space(14.0); kit::para(ui, &format!("This feature is not a whole number of codons ({} bases), so its last bases are left out of the protein.", src.dna.as_ref().map(|d| d.len()).unwrap_or(0)), theme::font(14.0), p.error, 21.0); ui.add_space(14.0); }
                if src.table != 1 { help_p(ui, &format!("Translated with genetic code table {} ({}).", src.table, src.table_name)); }
                if src.split_codons > 0 { help_p(ui, &format!("{} {} split across a join in this feature and read through it.", src.split_codons, if src.split_codons == 1 { "codon is" } else { "codons are" })); }
                // effect of a change
                kit::h3(ui, "Effect of a change", 14.0, 22.0, 6.0);
                help_p(ui, "Type where a change is and what replaces the bases there; the effect on this protein is worked out by rule. Leave \"Bases replaced\" at 0 to insert.");
                ui.add_space(12.0);
                kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8, 1, 2], |ui, i| match i {
                    0 => kit::labeled(ui, "At base", |ui| { kit::text_field(ui, &mut self.vpos, ""); }),
                    1 => kit::labeled(ui, "Bases replaced", |ui| { kit::text_field(ui, &mut self.vlen, ""); }),
                    _ => kit::labeled(ui, "New bases", |ui| { kit::text_field(ui, &mut self.vbases, "e.g. T, or leave empty to delete"); }),
                });
                match self.variant_effect(&doc, &src) {
                    Some(Ok(e)) => {
                        let mut st = vec![("Effect".to_string(), words(&e.consequence))];
                        if let Some(h) = &e.hgvs { st.push(("Protein change".into(), h.clone())); }
                        if let (Some(a), Some(b)) = (&e.ref_codon, &e.alt_codon) { st.push(("Codon".into(), format!("{a} → {b}"))); }
                        if let Some(s) = &e.so { st.push(("Sequence Ontology term".into(), s.clone())); }
                        kit::stat_grid(ui, &st);
                        if !e.notes.is_empty() { help_p(ui, &e.notes.join(" ")); }
                    }
                    Some(Err(e)) => error_p(ui, &e),
                    None => {}
                }
            }
            let f = |n: f64, d: usize| kit::fixed(n, d);
            kit::stat_grid(ui, &[
                ("Length".into(), format!("{} aa", f(props.length as f64, 0))),
                ("Mass".into(), format!("{} kDa ({} Da)", f(props.mass / 1000.0, 2), f(props.mass, 1))),
                ("Isoelectric point (pI)".into(), f(props.pi, 2)),
                ("Charge at pH 7".into(), f(props.charge7, 1)),
                ("Extinction at 280 nm".into(), format!("{} (all Cys reduced) · {} (all Cys as cystines) /(M·cm)", f(props.extinction_reduced, 0), f(props.extinction_oxidised, 0))),
                ("A280 of 1 mg/mL".into(), if props.mass != 0.0 { format!("{} to {}", f(props.extinction_reduced / props.mass, 2), f(props.extinction_oxidised / props.mass, 2)) } else { "–".into() }),
                ("GRAVY (hydropathy)".into(), f(props.gravy, 3)),
                ("Instability index".into(), format!("{}{}", f(props.instability, 1), if props.instability > 40.0 { " (above 40: predicted unstable)" } else { " (40 or below: predicted stable)" })),
                ("Aliphatic index".into(), f(props.aliphatic, 1)),
            ]);
            if !props.unknown.is_empty() { help_p(ui, &format!("Left out of these figures because they are not the 20 standard amino acids: {}.", props.unknown.join(", "))); }
            help_p(ui, "Figures follow ExPASy ProtParam methods (mass from free amino acids less water; Pace et al. extinction; Kyte–Doolittle hydropathy; Guruprasad instability). They describe the plain chain: tags, cleavage, modifications and folding change real values.");
            kit::h3(ui, "Hydropathy", 14.0, 22.0, 6.0);
            ui.add_space(12.0);
            kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8], |ui, _| kit::labeled(ui, "Window (residues)", |ui| { kit::text_field(ui, &mut self.window, ""); }));
            self.hydropathy_plot(ui, &src.protein);
            kit::h3(ui, "Composition", 14.0, 22.0, 6.0);
            self.composition(ui, &props);
            if !is_protein { kit::actions(ui, |ui| { if kit::btn(ui, "Open this protein as a new tab") { opens.push(Self::protein_doc(&src)); } }); }
            let ids = crate::views::structure::structure_ids(&doc);
            if is_protein && !ids.is_empty() {
                let what = ids.iter().map(|(_, id)| id.clone()).collect::<Vec<_>>().join(", ");
                help_p(ui, &format!("This record names a structure ({what}). The viewer fetches it only after you agree, and links its residues to this sequence."));
                kit::actions(ui, |ui| { if kit::btn(ui, "Show structure") { host.show_structure(doc.clone()); } });
            }
            // codon use and DNA design
            if let Some(dna) = &src.dna {
                if let (Ok(a), Ok(t)) = (codon::cai(dna, &self.host), codon::table(&self.host)) {
                    kit::h3(ui, &format!("Codon use in {}", t.name), 14.0, 22.0, 6.0);
                    kit::runs(ui, &[("Codon adaptation index ", false), (&f(a.cai, 2), true), (&format!(" (1 means every codon is the host's favourite; counted over {} codons) · GC content ", f(a.counted as f64, 0)), false), (&format!("{}%", f(codon::gc(dna), 1)), true)], 14.0, p.ink, 21.0);
                }
            }
            kit::h3(ui, if src.dna.is_some() { "Re-code for a host" } else { "Back-translate to DNA" }, 14.0, 22.0, 6.0);
            help_p(ui, &format!("Makes DNA that codes for this protein using a host's codon preferences{}. Optionally it avoids enzyme sites, so the result can be cut and joined cleanly. The protein stays exactly the same.", if src.dna.is_some() { "" } else { " (choose the host, then press the button)" }));
            ui.add_space(12.0);
            let hosts: Vec<(String, String)> = codon::list().iter().map(|t| (t.id.clone(), t.name.clone())).collect();
            let modes = kit::opts(&[("most", "Always the favourite codon"), ("weighted", "Mixed in proportion to host use")]);
            let mut items: Vec<u8> = vec![];
            if src.dna.is_none() { items.push(0); }
            items.push(1);
            if self.mode == "weighted" { items.push(2); }
            items.push(3);
            let (mut hsel, mut msel) = (self.host.clone(), self.mode.clone());
            let mut avoid = self.avoid.clone();
            kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut items, |ui, i| match i {
                0 => kit::labeled(ui, "Host", |ui| { kit::select(ui, "pp-host2", &mut hsel, &hosts); }),
                1 => kit::labeled(ui, "Codon choice", |ui| { kit::select(ui, "pp-mode", &mut msel, &modes); }),
                2 => kit::labeled(ui, "Seed (same seed, same DNA)", |ui| { kit::text_field(ui, &mut self.seed, ""); }),
                _ => kit::labeled(ui, "Avoid sites of", |ui| { kit::enzyme_chips(ui, "pp-avoid", &mut avoid); }),
            });
            self.host = hsel; self.mode = msel; self.avoid = avoid;
            let mut go = false;
            kit::actions(ui, |ui| { if Btn::new(if src.dna.is_some() { "Re-code the DNA" } else { "Back-translate" }).primary().size(14.0, 18.0, 8.0).show(ui).clicked() { go = true; } });
            if go { self.design(&src); }
            if !self.error.is_empty() { let e = self.error.clone(); error_p(ui, &e); }
            if let Some(r) = self.result.clone() {
                kit::product(ui, |ui| {
                    let mut line = format!("{} bp · CAI {} · GC {}%", f(r.dna.len() as f64, 0), f(r.cai, 2), f(r.gc, 1));
                    if r.changed > 0 { line.push_str(&format!(" · {} codon{} changed to remove sites", r.changed, if r.changed == 1 { "" } else { "s" })); }
                    kit::para(ui, &line, theme::semibold(14.5), p.ink, 21.75);
                    if !r.remaining.is_empty() {
                        let mut seen: Vec<String> = vec![];
                        for x in &r.remaining { let s = format!("{} at {}", x.enzyme, x.from + 1); if !seen.contains(&s) { seen.push(s); } }
                        kit::para(ui, &format!("Could not remove: {}. These need a change to the protein or another seed.", seen.join(", ")), theme::font(14.0), p.error, 21.0);
                    }
                    let wrapped: String = r.dna.as_bytes().chunks(60).map(|c| String::from_utf8_lossy(c).to_string()).collect::<Vec<_>>().join("\n");
                    kit::mono_block(ui, &wrapped, 12.0, 240.0);
                    if kit::btn(ui, "Open as a new sequence") { if let Some(d) = self.dna_doc(&src) { opens.push(d); } }
                });
            }
            self.tools.ui(ui, &src.protein, host);
        });
        for d in opens { host.open_doc(d); }
        let _ = widgets::hairline;
    }
}

#[allow(dead_code)]
fn _unused(_: Value) {}

/// A `<p class="cl-help|cl-note">` inside `.pp`, which is a flex column, so its 1em (13px) margins do not collapse with its neighbours.
fn help_p(ui: &mut eframe::egui::Ui, text: &str) { ui.add_space(13.0); kit::help(ui, text); ui.add_space(13.0); }
/// A `<p class="bl-error">` (14px text, 14px margins).
fn error_p(ui: &mut eframe::egui::Ui, text: &str) { ui.add_space(14.0); kit::error(ui, text); ui.add_space(14.0); }
