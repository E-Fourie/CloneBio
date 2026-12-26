//! The calculators at the foot of the Protein tab (`main:app/js/views/protein-tools.js`): concentration from absorbance, charge against pH
//! and pI range, helical wheel and moment, protease digest, intact mass with modifications, a gel size estimate, rule-of-thumb stretches,
//! and importing a protein by accession. Every figure that rests on a published method names it.
use super::{kit::{self, Cell}, PaneHost};
use crate::{theme::{self, pal}, widgets::{self, Btn, Dialog}};
use clonebio_core::{gelmw, protein_calc as pc, protein_charge as pch, protein_heuristics as heur, protein_import as imp, proteolysis as prot};
use clonebio_net::{protein_fetch, transport::UreqTransport};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Stroke, Ui};
use std::sync::{Arc, Mutex};

/// `parseMods`: `"phospho:2, acetyl"` into known modifications and the words that are not.
pub fn parse_mods(text: &str) -> (Vec<(String, f64)>, Vec<String>) {
    let known = prot::modifications();
    let (mut out, mut bad) = (vec![], vec![]);
    for part in text.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()) {
        // ^([a-z0-9-]+)\s*(?:[:x×]\s*(\d+))?$  (case-insensitive)
        let id_len = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').count();
        let (id, rest) = part.split_at(part.char_indices().nth(id_len).map(|x| x.0).unwrap_or(part.len()));
        let rest = rest.trim_start();
        let count = if rest.is_empty() { Some(1.0) } else {
            let r = rest.strip_prefix(':').or_else(|| rest.strip_prefix('x')).or_else(|| rest.strip_prefix('X')).or_else(|| rest.strip_prefix('×')).map(str::trim_start);
            r.filter(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit())).and_then(|d| d.parse::<f64>().ok())
        };
        let lid = id.to_lowercase();
        match count { Some(c) if !id.is_empty() && known.iter().any(|m| m.id == lid) => out.push((lid, c)), _ => bad.push(part.to_string()) }
    }
    (out, bad)
}

/// `YYYY-MM-DD` of today (UTC), without a date library.
pub fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

type Fetch = Arc<Mutex<Option<Result<protein_fetch::Fetched, String>>>>;

pub struct ProteinTools {
    pub ss: String, pub ss_n: String, pub a: String, pub path: String, pub dil: String, pub base: String, pub ph: String,
    pub angle: String, pub scale: String, pub win: String, pub protease: String, pub missed: String, pub min_len: String, pub alk: bool,
    pub mods: String, pub bonds: String, pub rm_met: bool, pub amide: bool, pub glycan: String, pub reduced: bool,
    pub acc: String, pub paste: String, pub msg: String, pub err: bool, pub busy: bool,
    confirm: bool, fetch: Option<Fetch>,
}
impl Default for ProteinTools {
    fn default() -> Self {
        ProteinTools { ss: "none".into(), ss_n: "1".into(), a: String::new(), path: "1".into(), dil: "1".into(), base: "0".into(), ph: "7".into(), angle: "100".into(), scale: "kd".into(), win: "11".into(),
            protease: "trypsin".into(), missed: "0".into(), min_len: "4".into(), alk: false, mods: String::new(), bonds: "0".into(), rm_met: false, amide: false, glycan: "2500".into(), reduced: true,
            acc: String::new(), paste: String::new(), msg: String::new(), err: false, busy: false, confirm: false, fetch: None }
    }
}

fn nf(s: &str, d: f64) -> f64 { kit::parse_f(s).unwrap_or(d) }
fn fx(n: f64, d: usize) -> String { kit::fixed(n, d) }
fn int(n: f64) -> String { kit::fixed(n, 0) }

impl ProteinTools {
    fn ss_opt(&self) -> pc::Disulfides { match self.ss.as_str() { "all" => pc::Disulfides::All, "n" => pc::Disulfides::Count(nf(&self.ss_n, 0.0)), _ => pc::Disulfides::None } }

    /// A labelled one-line number/text field in a grid cell.
    fn field(ui: &mut Ui, label: &str, v: &mut String) { kit::labeled(ui, label, |ui| { kit::text_field(ui, v, ""); }); }

    pub fn ui(&mut self, ui: &mut Ui, seq: &str, host: &mut dyn PaneHost) {
        if !seq.is_empty() {
            self.concentration(ui, seq);
            self.charge(ui, seq);
            self.wheel(ui, seq);
            self.digest(ui, seq);
            self.intact(ui, seq);
            self.gel(ui, seq);
            self.rules(ui, seq);
        }
        self.importer(ui, host);
    }

    fn concentration(&mut self, ui: &mut Ui, seq: &str) {
        let p = pal(ui.ctx());
        let e = pc::extinction(seq, self.ss_opt());
        kit::h3(ui, "Concentration from absorbance", 14.0, 22.0, 6.0);
        let opts = vec![("none".to_string(), "all free (no disulfides)".to_string()),
            ("all".to_string(), format!("all in disulfides ({} bond{})", int(e.max_cystines), if e.max_cystines == 1.0 { "" } else { "s" })), ("n".to_string(), "a number of disulfides".to_string())];
        ui.add_space(12.0);
        let mut ss = self.ss.clone();
        let mut items: Vec<u8> = vec![0];
        if self.ss == "n" { items.push(1); }
        items.extend([2, 3, 4, 5]);
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut items, |ui, i| match i {
            0 => kit::labeled(ui, "Cysteines", |ui| { kit::select(ui, "pt-ss", &mut ss, &opts); }),
            1 => Self::field(ui, "Disulfide bonds", &mut self.ss_n),
            2 => Self::field(ui, "A280 reading", &mut self.a),
            3 => Self::field(ui, "Path length (cm)", &mut self.path),
            4 => Self::field(ui, "Dilution factor", &mut self.dil),
            _ => Self::field(ui, "Baseline (A340)", &mut self.base),
        });
        self.ss = ss;
        let mut stats = vec![("Extinction at 280 nm".to_string(), format!("{} /(M·cm)", int(e.epsilon))), ("Trp · Tyr · cystines".to_string(), format!("{} · {} · {}", int(e.w), int(e.y), int(e.cystines))), ("A280 of 1 mg/mL".to_string(), fx(e.abs01, 3))];
        if let Some(a) = kit::parse_f(&self.a) {
            let c = pc::concentration(&pc::Reading { absorbance: Some(a), baseline: Some(nf(&self.base, 0.0)), extinction: Some(e.epsilon), path_length: Some(if nf(&self.path, 1.0) != 0.0 { nf(&self.path, 1.0) } else { 1.0 }), dilution: Some(if nf(&self.dil, 1.0) != 0.0 { nf(&self.dil, 1.0) } else { 1.0 }), mass: Some(e.mass), ..Default::default() });
            stats.push(("Concentration".into(), format!("{} mg/mL · {} µM", fx(c.mg_per_ml, 3), fx(c.micromolar.unwrap_or(f64::NAN), 2))));
        }
        kit::stat_grid(ui, &stats);
        kit::para(ui, &format!("{} Method: {}.{}", e.caveat, e.source, if e.notes.is_empty() { String::new() } else { format!(" {}", e.notes.join(" ")) }), theme::font(13.0), p.muted, 19.5);
    }

    fn charge(&mut self, ui: &mut Ui, seq: &str) {
        let p = pal(ui.ctx());
        let bonds = match self.ss.as_str() { "all" => (pc::extinction(seq, pc::Disulfides::None).c / 2.0).floor(), "n" => nf(&self.ss_n, 0.0), _ => 0.0 };
        let r = pch::pi_range(seq, &pch::CurveOpts { disulfides: Some(bonds), ..Default::default() });
        let c = pch::curve(seq, &pch::CurveOpts { step: Some(0.25), disulfides: Some(bonds), ..Default::default() });
        kit::h3(ui, "Charge against pH", 14.0, 22.0, 6.0);
        let pi = if r.min.is_finite() { format!("{}{}", fx(r.min, 2), if r.spread > 0.005 { format!(" to {}", fx(r.max, 2)) } else { String::new() }) } else { "–".into() };
        let spread = if r.spread > 0.005 { format!(" (a spread of {} pH units across the sets below)", fx(r.spread, 2)) } else { String::new() };
        kit::runs(ui, &[("Isoelectric point ", false), (&pi, true), (&spread, false)], 14.0, p.ink, 21.0);
        ui.add_space(4.0);
        let (w, ht, l0, b, t) = (720.0f32, 200.0f32, 40.0f32, 24.0f32, 8.0f32);
        let mut mx = 1.0f64;
        for s in &c.series { for v in &s.charge { mx = mx.max(v.abs()); } }
        let (rect, sc) = kit::plot_box(ui, w, ht, 860.0);
        let x = |ph: f64| rect.min.x + sc * (l0 + (ph as f32 / 14.0) * (w - l0 - 8.0));
        let y = |q: f64| rect.min.y + sc * (t + ((mx - q) as f32 / (2.0 * mx as f32)) * (ht - t - b));
        kit::dashed(ui, pos2(x(0.0), y(0.0)), pos2(rect.min.x + sc * (w - 8.0), y(0.0)), p.map_line, 1.0);
        let tick = theme::font(10.0);
        for ph in (0..=14).step_by(2) { ui.painter().text(pos2(x(ph as f64), rect.min.y + sc * (ht - 8.0)), Align2::CENTER_BOTTOM, ph.to_string(), tick.clone(), p.muted); }
        ui.painter().text(pos2(rect.min.x + sc * (l0 - 6.0), y(0.0) + 0.0), Align2::RIGHT_CENTER, "0", tick.clone(), p.muted);
        ui.painter().text(pos2(rect.min.x + sc * (l0 - 6.0), rect.min.y + sc * (t + 10.0)), Align2::RIGHT_BOTTOM, format!("+{}", mx.round()), tick.clone(), p.muted);
        ui.painter().text(pos2(rect.min.x + sc * (l0 - 6.0), rect.min.y + sc * (ht - b)), Align2::RIGHT_BOTTOM, format!("−{}", mx.round()), tick, p.muted);
        for s in &c.series {
            let pts: Vec<egui::Pos2> = s.charge.iter().enumerate().map(|(i, q)| pos2(x(c.ph[i]), y(*q))).collect();
            let col = if s.status == "verified" { p.accent } else { p.accent.gamma_multiply(0.7) };
            if s.status == "verified" { ui.painter().add(egui::Shape::line(pts, Stroke::new(1.6 * sc, col))); }
            else { for w2 in pts.windows(2).enumerate().filter(|(i, _)| i % 2 == 0) { ui.painter().line_segment([w2.1[0], w2.1[1]], Stroke::new(1.6 * sc, col)); } }
        }
        ui.add_space(12.0);
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8], |ui, _| Self::field(ui, "pH", &mut self.ph));
        let ph = nf(&self.ph, 7.0);
        let rows: Vec<Vec<Cell>> = pch::all_sets().iter().enumerate().map(|(i, s)| vec![
            Cell::t(format!("{}{}", s.name, if s.status == "verified" { "" } else { " not checked" })), Cell::t(fx(r.per_set[i].pi, 2)), Cell::t(fx(pch::charge(seq, ph, s, bonds), 2)), Cell::muted(s.source.clone())]).collect();
        let head = format!("Charge at pH {}", fx(ph, 1));
        kit::table(ui, "pt-charge", &["pK set", "pI", &head, "Source"], &rows, 360.0);
        ui.add_space(6.0);
        kit::para(ui, "Published pK sets disagree, so the pI is shown as a range. A set marked \"not checked\" was not compared with its source. Cysteines in disulfides (chosen above) carry no charge.", theme::font(13.0), p.muted, 19.5);
    }

    fn wheel(&mut self, ui: &mut Ui, seq: &str) {
        let p = pal(ui.ctx());
        let angle = nf(&self.angle, 100.0);
        let win = nf(&self.win, 11.0).max(1.0) as usize;
        let first40: String = seq.chars().take(40).collect();
        let w = pc::wheel(&first40, &pc::MomentOpts { angle: Some(angle), scale: Some(self.scale.clone()), ..Default::default() });
        let m = pc::moment(seq, &pc::MomentOpts { angle: Some(angle), scale: Some(self.scale.clone()), from: Some(0), to: Some(seq.len().min(win) as i64), ..Default::default() });
        let wmin = win.min(seq.len());
        let scan = pc::moment_scan(seq, &pc::MomentOpts { window: Some(wmin as u32), angle: Some(angle), scale: Some(self.scale.clone()), ..Default::default() });
        let best = scan.iter().fold(None::<&pc::ScanPoint>, |b, x| match b { Some(b) if b.per_residue >= x.per_residue || x.per_residue.is_nan() => Some(b), _ => Some(x) });
        let sc = pc::scale(&self.scale);
        kit::h3(ui, "Helical wheel and hydrophobic moment", 14.0, 22.0, 6.0);
        ui.add_space(12.0);
        let angles = vec![("100".to_string(), "100° (alpha helix)".to_string()), ("120".to_string(), "120° (3-10 helix)".to_string()), ("160".to_string(), "160°".to_string()), ("180".to_string(), "180° (beta strand)".to_string())];
        let scales: Vec<(String, String)> = ["kd", "eisenberg"].iter().map(|k| { let s = pc::scale(k); (k.to_string(), format!("{}{}", s.name, if s.status == "verified" { "" } else { " (not checked)" })) }).collect();
        let (mut an, mut scl) = (self.angle.clone(), self.scale.clone());
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8, 1, 2], |ui, i| match i {
            0 => kit::labeled(ui, "Turn per residue", |ui| { kit::select(ui, "pt-angle", &mut an, &angles); }),
            1 => kit::labeled(ui, "Scale", |ui| { kit::select(ui, "pt-scale", &mut scl, &scales); }),
            _ => Self::field(ui, "Window (residues)", &mut self.win),
        });
        self.angle = an; self.scale = scl;
        let avail = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            // the wheel (viewBox 220, shown at most 260 wide)
            let side = 260.0f32.min(avail);
            let (rect, _) = ui.allocate_exact_size(vec2(side, side), egui::Sense::hover());
            ui.painter().rect(rect, egui::CornerRadius::same(8), p.panel, Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside);
            let s = side / 220.0;
            let (cx, cy, r0) = (rect.min.x + 110.0 * s, rect.min.y + 110.0 * s, 82.0f32);
            let dash_circle = |n: usize| { for i in 0..n { let a0 = i as f32 / n as f32 * std::f32::consts::TAU; let a1 = a0 + std::f32::consts::TAU / n as f32 * 0.5; let pts: Vec<egui::Pos2> = (0..=4).map(|k| { let a = a0 + (a1 - a0) * k as f32 / 4.0; pos2(cx + r0 * s * a.sin(), cy - r0 * s * a.cos()) }).collect(); ui.painter().add(egui::Shape::line(pts, Stroke::new(1.0_f32, p.map_line))); } };
            dash_circle(36);
            let na = w.len().min(18);
            for (i, r) in w.iter().take(18).enumerate() {
                let k = 0.55 + 0.45 * (i as f32 / (na.max(2) - 1) as f32);
                let (x, y) = (cx + r0 * s * r.x as f32 * k, cy - r0 * s * r.y as f32 * k);
                if r.h > 0.0 { ui.painter().circle_filled(pos2(x, y), 10.0 * s, p.accent.gamma_multiply(0.35)); }
                ui.painter().circle_stroke(pos2(x, y), 10.0 * s, Stroke::new(1.0_f32, p.muted));
                ui.painter().text(pos2(x, y + 0.5), Align2::CENTER_CENTER, &r.aa, theme::font(10.0 * s), p.ink);
            }
            let a = (m.direction as f32).to_radians();
            ui.painter().line_segment([pos2(cx, cy), pos2(cx + (r0 + 8.0) * s * a.sin(), cy - (r0 + 8.0) * s * a.cos())], Stroke::new(2.0_f32, p.accent));
            ui.vertical(|ui| {
                ui.set_width((avail - side - 16.0).max(200.0));
                kit::para(ui, &format!("First {} residues: moment {} ({} per residue), pointing at {}° on the wheel.", wmin, fx(m.mu, 2), fx(m.per_residue, 2), fx(m.direction, 0)), theme::font(14.0), p.ink, 21.0);
                if let Some(b) = best { ui.add_space(6.0); kit::runs(ui, &[(&format!("Most amphipathic {}-residue stretch: residues ", wmin), false), (&format!("{}–{}", b.start + 1, b.start + wmin), true), (&format!(" ({} per residue).", fx(b.per_residue, 2)), false)], 14.0, p.ink, 21.0); }
                ui.add_space(6.0);
                kit::para(ui, &format!("Filled circles are hydrophobic residues on the chosen scale; the line is the direction of the moment. The wheel shows the first 18 residues. Moment: {}. Scale: {}{}.", m.source, sc.source, if sc.status == "verified" { "" } else { " (not checked)" }), theme::font(13.0), p.muted, 19.5);
            });
        });
    }

    fn digest(&mut self, ui: &mut Ui, seq: &str) {
        let p = pal(ui.ctx());
        let missed = (nf(&self.missed, 0.0).max(0.0).min(5.0)) as u32;
        let minl = nf(&self.min_len, 4.0).max(1.0) as usize;
        let list = prot::digest(seq, &self.protease, &prot::DigestOpts { missed: Some(missed), min_length: Some(minl), fixed: if self.alk { vec!["carbamidomethyl".into()] } else { vec![] }, ..Default::default() }).unwrap_or_default();
        let sites = prot::sites(seq, &self.protease, false).unwrap_or_default();
        let pr = prot::proteases().iter().find(|x| x.id == self.protease).cloned();
        kit::h3(ui, "Digest and peptide masses", 14.0, 22.0, 6.0);
        ui.add_space(12.0);
        let opts: Vec<(String, String)> = prot::proteases().iter().map(|x| (x.id.clone(), x.name.clone())).collect();
        let mut sel = self.protease.clone();
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8, 1, 2, 3], |ui, i| match i {
            0 => kit::labeled(ui, "Protease", |ui| { kit::select(ui, "pt-protease", &mut sel, &opts); }),
            1 => Self::field(ui, "Missed cleavages", &mut self.missed),
            2 => Self::field(ui, "Shortest peptide", &mut self.min_len),
            _ => { ui.add_space(18.0); widgets::checkbox(ui, &mut self.alk, "Cys alkylated (carbamidomethyl)"); }
        });
        self.protease = sel;
        if let Some(x) = pr {
            let open = sites.iter().filter(|s| s.blocked.is_none()).count();
            let blocked = sites.len() - open;
            let st = if x.status == "verified" { "checked against a source" } else { "not checked against a source" };
            kit::para(ui, &format!("{}: {}. {} cut site{}{}. Rule: {} ({}). Masses use element masses from the Audi 2003 and Wieser 2006 tables; m/z is [M+zH]z+ from the monoisotopic mass.", x.name, x.rule, open, if open == 1 { "" } else { "s" }, if blocked > 0 { format!(", {} blocked by a following Pro", blocked) } else { String::new() }, st, x.source), theme::font(13.0), p.muted, 19.5);
        }
        ui.add_space(8.0);
        let rows: Vec<Vec<Cell>> = list.iter().take(400).map(|x| vec![Cell::t(format!("{}–{}", x.from + 1, x.to)), Cell::mono(x.seq.clone()), Cell::t(x.missed.to_string()), Cell::t(fx(x.mono, 4)), Cell::t(fx(x.average, 3)),
            Cell::t(["1", "2", "3"].iter().map(|z| fx(x.mz.get(*z).copied().unwrap_or(f64::NAN), 4)).collect::<Vec<_>>().join(" · "))]).collect();
        widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("pt-digest").max_height(320.0).auto_shrink([false, true]), |ui| { kit::table(ui, "pt-digest-t", &["Residues", "Peptide", "Missed", "Monoisotopic", "Average", "m/z 1+ · 2+ · 3+"], &rows, 380.0); });
        if list.len() > 400 { kit::help(ui, &format!("Showing the first 400 of {} peptides.", list.len())); }
    }

    fn intact(&mut self, ui: &mut Ui, seq: &str) {
        let p = pal(ui.ctx());
        let (mods, bad) = parse_mods(&self.mods);
        let r = prot::intact_mass(seq, &prot::IntactOpts { mods: mods.iter().map(|(id, c)| prot::ModCount { id: id.clone(), count: Some(*c) }).collect(), disulfides: Some(nf(&self.bonds, 0.0)), remove_met: self.rm_met, c_term_amide: self.amide, charges: None });
        kit::h3(ui, "Intact mass with modifications", 14.0, 22.0, 6.0);
        ui.add_space(12.0);
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8, 1, 2, 3], |ui, i| match i {
            0 => kit::labeled(ui, "Modifications", |ui| { kit::text_field(ui, &mut self.mods, "phospho:2, acetyl"); }),
            1 => Self::field(ui, "Disulfide bonds", &mut self.bonds),
            2 => { ui.add_space(18.0); widgets::checkbox(ui, &mut self.rm_met, "Start Met removed"); }
            _ => { ui.add_space(18.0); widgets::checkbox(ui, &mut self.amide, "C-terminal amide"); }
        });
        if !bad.is_empty() { kit::error(ui, &format!("Not a known modification: {}. Names are listed as you type.", bad.join(", "))); }
        kit::stat_grid(ui, &[("Monoisotopic mass".into(), format!("{} Da", fx(r.mono, 4))), ("Average mass".into(), format!("{} Da", fx(r.average, 2))), ("Formula".into(), r.formula_text.clone().unwrap_or_default()),
            ("m/z (monoisotopic)".into(), r.ions.iter().take(4).map(|i| format!("{}+ {}", int(i.z), fx(i.mz, 3))).collect::<Vec<_>>().join(" · "))]);
        if !r.warnings.is_empty() { kit::error(ui, &r.warnings.join(" ")); }
        let ids: Vec<String> = prot::modifications().iter().map(|m| m.id.clone()).collect();
        kit::para(ui, &format!("Computed from element counts: residues plus one water, plus each change. Modifications: {}. These are the plain chain with the changes you list; processing, cleavage and other changes are not guessed.", ids.join(", ")), theme::font(13.0), p.muted, 19.5);
    }

    fn gel(&mut self, ui: &mut Ui, seq: &str) {
        let p = pal(ui.ctx());
        let (mods, _) = parse_mods(&self.mods);
        let r = gelmw::estimate(seq, &gelmw::EstimateOpts { mods: mods.iter().map(|(id, c)| gelmw::Mod { id: id.clone(), count: Some(*c) }).collect(), glycan_mass: if nf(&self.glycan, 2500.0) != 0.0 { nf(&self.glycan, 2500.0) } else { 2500.0 }, reduced: self.reduced, remove_met: Some(self.rm_met) });
        kit::h3(ui, "Size on an SDS gel", 14.0, 22.0, 6.0);
        ui.add_space(12.0);
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8, 1], |ui, i| if *i == 0 { Self::field(ui, "Mass added per glycan (Da)", &mut self.glycan) } else { ui.add_space(18.0); widgets::checkbox(ui, &mut self.reduced, "Sample reduced"); });
        let up = if r.range.high > r.range.low { format!(" (up to {} kDa if all {} possible glycosylation sites carry a glycan)", fx(r.range.high / 1000.0, 2), r.glyco_sites.as_ref().map(|s| s.len()).unwrap_or(0)) } else { String::new() };
        kit::runs(ui, &[("Mass of the chain with the modifications entered above: ", false), (&format!("{} kDa", fx(r.with_mods / 1000.0, 2)), true), (&up, false), (". This is the size the band would have if SDS bound evenly; a band can run elsewhere.", false)], 14.0, p.ink, 21.0);
        ui.add_space(6.0);
        if !r.flags.is_empty() {
            let rows: Vec<Vec<Cell>> = r.flags.iter().map(|f| {
                let d = match f.direction { "slower" => "runs larger", "faster" => "runs smaller", "smear" => "smear or several bands", "either" => "shifts either way", _ => "note" };
                vec![Cell::t(format!("{} ({})", d, f.strength)), Cell::t(f.text.clone()), Cell::muted(f.basis.clone())]
            }).collect();
            kit::table(ui, "pt-gel", &["Expect", "Why", "Rule"], &rows, 420.0);
        } else { kit::help(ui, "No known reason for this protein to run away from its mass."); }
        ui.add_space(6.0);
        kit::para(ui, "The thresholds behind these flags are CloneBio rules of thumb, not published constants. Calibrate against your own markers: log10 size falls along a straight line with distance run (Weber and Osborn 1969).", theme::font(13.0), p.muted, 19.5);
    }

    fn rules(&mut self, ui: &mut Ui, seq: &str) {
        let p = pal(ui.ctx());
        let lc = heur::low_complexity(seq, &Default::default());
        let cc = heur::coiled_coil(seq, &Default::default());
        let dis = heur::disorder(seq, &Default::default());
        let mods = heur::modifications(seq);
        let mut rows: Vec<(usize, usize, String, String, String)> = vec![];
        if let Ok(lc) = &lc { for r in &lc.regions { rows.push((r.from, r.to, "Low complexity".into(), format!("entropy {} bits at its lowest window", fx(r.entropy, 2)), lc.method.clone())); } }
        if let Ok(cc) = &cc { for r in &cc.regions { rows.push((r.from, r.to, "Heptad repeat (coiled-coil-like)".into(), format!("score {}, register {}", fx(r.score, 2), r.register + 1), cc.method.clone())); } }
        if let Ok(d) = &dis { for r in &d.regions { rows.push((r.from, r.to, "Composition like an unfolded chain".into(), "charge-hydropathy rule".into(), d.method.clone())); } }
        for m in mods.motifs.iter().take(200) { rows.push((m.from, m.to, m.name.clone(), format!("{} (site {})", m.matched, m.site + 1), "Residue pattern only; it does not show the site is modified".into())); }
        rows.sort_by_key(|r| r.0);
        kit::h3(ui, "Stretches found by simple rules", 14.0, 22.0, 6.0);
        kit::runs(ui, &[("HEURISTIC.", true), (" These are rules of thumb on the sequence alone, not predictions tested against experiment, and most of their settings are the program's own, not taken from a published source (each entry says which). A hit is a reason to look, never a result.", false)], 13.0, p.muted, 19.5);
        if let Ok(d) = &dis { let w = &d.whole; if w.hydropathy.is_finite() {
            ui.add_space(6.0);
            kit::para(ui, &format!("Whole chain: mean hydropathy {}, mean net charge per residue {}, boundary {}: {} of the charge-hydropathy rule.", fx(w.hydropathy, 3), fx(w.charge, 3), fx(w.boundary, 3), if w.disordered { "on the unfolded side" } else { "on the folded side" }), theme::font(14.0), p.ink, 21.0);
        } }
        ui.add_space(6.0);
        if rows.is_empty() { kit::help(ui, "No stretch matched any rule."); } else {
            let cells: Vec<Vec<Cell>> = rows.iter().map(|r| vec![Cell::t(format!("{}–{}", r.0 + 1, r.1)), Cell::t(r.2.clone()), Cell::t(r.3.clone()), Cell::t(r.4.clone())]).collect();
            widgets::scroll_with(ui, egui::ScrollArea::vertical().id_salt("pt-rules").max_height(320.0).auto_shrink([false, true]), |ui| { kit::table(ui, "pt-rules-t", &["Residues", "Kind", "Detail", "Method"], &cells, 380.0); });
        }
        let cat: Vec<String> = heur::catalogue().iter().map(|c| format!("{} ({})", c.name, c.status)).collect();
        ui.add_space(6.0);
        kit::para(ui, &format!("Consensus patterns used: {}. None of these patterns has been checked against its source.", cat.join("; ")), theme::font(13.0), p.muted, 19.5);
    }

    /// Pick up a finished fetch.
    pub fn poll_fetch(&mut self, host: &mut dyn PaneHost) {
        let Some(f) = self.fetch.clone() else { return };
        let done = f.lock().unwrap().take();
        if let Some(r) = done {
            self.fetch = None; self.busy = false;
            match r {
                Err(e) => { self.err = true; self.msg = e; }
                Ok(got) => self.open_record(&got.text, imp::RecordCtx { accession: Some(got.accession), retrieved: Some(today()), via: Some("efetch".into()), file_name: None }, true, host),
            }
        }
    }
    fn open_record(&mut self, text: &str, ctx: imp::RecordCtx, from_ncbi: bool, host: &mut dyn PaneHost) {
        match imp::parse_record(text, &ctx) {
            Ok(r) => match kit::from_value(r.doc) {
                Some(d) => {
                    let (name, n) = (d.name.clone(), d.seq.len());
                    host.open_doc(d);
                    self.err = false;
                    self.msg = format!("Opened {} ({} aa){}.{}", name, n, if from_ncbi { " from NCBI Protein" } else { "" }, if r.warnings.is_empty() { String::new() } else { format!(" {}", r.warnings.join(" ")) });
                }
                None => { self.err = true; self.msg = "The record could not be read.".into(); }
            },
            Err(e) => { self.err = true; self.msg = e; }
        }
    }
    /// Start the fetch of the accession (after the person agreed).
    pub fn start_fetch(&mut self, chk_accession: String, ctx: &egui::Context) {
        let slot: Fetch = Arc::new(Mutex::new(None));
        let (s, c) = (slot.clone(), ctx.clone());
        std::thread::spawn(move || { let tr = UreqTransport::new(); *s.lock().unwrap() = Some(protein_fetch::fetch_record(&chk_accession, &tr)); c.request_repaint(); });
        self.fetch = Some(slot); self.busy = true;
    }

    fn importer(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        let p = pal(ui.ctx());
        self.poll_fetch(host);
        if self.busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)); }
        kit::h3(ui, "Import a protein", 14.0, 22.0, 6.0);
        kit::runs(ui, &[("Type an accession and press the button. ", false), ("This sends the accession, and nothing else, over the internet to NCBI's protein database.", true), (" You are asked to agree first. Or paste a record (GenPept, FASTA or keyed text) below. The source is kept in the document's comment.", false)], 13.0, p.muted, 19.5);
        ui.add_space(12.0);
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0u8], |ui, _| kit::labeled(ui, "Accession", |ui| { kit::text_field(ui, &mut self.acc, "NP_000509.1"); }));
        let mut fetch_pressed = false;
        kit::actions(ui, |ui| { if Btn::new(if self.busy { "Asking NCBI…" } else { "Fetch from NCBI…" }).enabled(!self.busy).show(ui).clicked() { fetch_pressed = true; } });
        if fetch_pressed {
            self.err = false; self.msg.clear();
            let chk = imp::check_accession(&self.acc);
            if chk.ok { self.confirm = true; } else { self.err = true; self.msg = chk.error.unwrap_or_default(); }
        }
        ui.add_space(8.0);
        kit::labeled(ui, "Pasted record", |ui| { widgets::TextInput::new(&mut self.paste).hint("LOCUS ... or >name ...").rows(4).width(ui.available_width()).show(ui); });
        let mut paste_pressed = false;
        kit::actions(ui, |ui| { if Btn::new("Open the pasted record").show(ui).clicked() { paste_pressed = true; } });
        if paste_pressed { self.err = false; self.msg.clear(); let t = self.paste.clone(); self.open_record(&t, imp::RecordCtx { via: Some("pasted".into()), ..Default::default() }, false, host); }
        if !self.msg.is_empty() { let m = self.msg.clone(); kit::para(ui, &m, theme::font(13.0), if self.err { p.error } else { p.muted }, 19.5); }
        // the agreement the main process used to ask for
        if self.confirm {
            let (mut open, mut cancel) = (true, false);
            let mut go = false;
            Dialog::new("pt-fetch-confirm", "Send to NCBI?").width(460.0).show(ui.ctx(), &mut open, |ui| {
                kit::para(ui, &format!("This sends the accession {} to NCBI's protein database (eutils.ncbi.nlm.nih.gov) and nothing else.", self.acc.trim().to_uppercase()), theme::font(14.0), pal(ui.ctx()).ink, 21.0);
                widgets::dialog_buttons(ui, |ui| { if Btn::new("Send").primary().show(ui).clicked() { go = true; } if Btn::new("Cancel").show(ui).clicked() { cancel = true; } });
            });
            if go { let a = imp::check_accession(&self.acc); if let Some(acc) = a.accession { let c = ui.ctx().clone(); self.start_fetch(acc, &c); } self.confirm = false; }
            else if !open || cancel { self.confirm = false; }
        }
        let _ = (Color32::WHITE, Align2::CENTER_CENTER);
    }
}
