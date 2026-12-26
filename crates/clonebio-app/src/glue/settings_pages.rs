//! The Settings pages other than General, Primers, BLAST's address and About's head: the default choices every tool starts with
//! (`defaults.js`), the enzyme page (methylation, lists), the privacy statement, how to cite, and Revert. The keys and the stored forms are
//! the JS ones, in `settings.json` under `settings`, so a settings file moves between the two apps.
use super::{dialogs::SettingsState, Cmd};
use crate::{state::AppCtx, theme::{self, Palette}, widgets::{self, checkbox, Btn, TextInput}};
use clonebio_core::{codon, enzymelists, gel};
use eframe::egui::{vec2, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Ui};
use serde_json::{json, Value};

#[derive(Clone, Copy)]
pub enum K { Sel(fn() -> Vec<(String, String)>), YesNo, Num { min: Option<f64>, max: Option<f64> }, Enz, Text }
pub struct Def { pub key: &'static str, pub group: &'static str, pub label: &'static str, pub kind: K, pub help: &'static str }

fn opts(v: &[(&str, &str)]) -> Vec<(String, String)> { v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }
fn hosts() -> Vec<(String, String)> { codon::list().into_iter().map(|t| (t.id, t.name)).collect() }
fn modes() -> Vec<(String, String)> { opts(&[("most", "Always the favourite codon"), ("weighted", "Mixed in proportion to host use")]) }
fn lists() -> Vec<(String, String)> { enzymelists::BUILTIN.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect() }
fn ladders() -> Vec<(String, String)> { gel::ladders().iter().map(|l| (l.id.clone(), l.name.clone())).collect() }
fn gels() -> Vec<(String, String)> { gel::GELS.iter().map(|g| (g.percent.to_string(), format!("{}%", g.percent))).collect() }
fn stains() -> Vec<(String, String)> { opts(&[("white", "White bands on dark"), ("orange", "Orange bands on dark"), ("ink", "Dark bands on light")]) }
fn polarity() -> Vec<(String, String)> { opts(&[("auto", "Worked out from the picture"), ("dark", "Dark on light"), ("bright", "Light on dark")]) }
fn angles() -> Vec<(String, String)> { opts(&[("0", "Flat (0°)"), ("45", "Slanted (45°)"), ("90", "Upright (90°)")]) }
fn save_as() -> Vec<(String, String)> { opts(&[("tiff", "TIFF"), ("png", "PNG"), ("jpeg", "JPEG")]) }
fn tiff() -> Vec<(String, String)> { opts(&[("rgb8", "8-bit colour, as shown"), ("g16v", "16-bit grey, as shown (no markup)"), ("g16r", "16-bit grey, the raw data")]) }
fn gg() -> Vec<(String, String)> { enzymelists::GG.iter().map(|n| (n.to_string(), n.to_string())).collect() }
fn blast_prog() -> Vec<(String, String)> { opts(&[("megablast", "Megablast (very similar sequences)"), ("blastn", "blastn (somewhat similar sequences)")]) }
fn blast_nt() -> Vec<(String, String)> { opts(&[("core_nt", "Core nucleotide (core_nt)"), ("refseq_select", "RefSeq Select")]) }
fn blast_aa() -> Vec<(String, String)> { opts(&[("nr", "nr (all non-redundant proteins)"), ("swissprot", "Swiss-Prot (curated)")]) }

const fn num(min: f64, max: f64) -> K { K::Num { min: Some(min), max: Some(max) } }
const ANY: K = K::Num { min: None, max: None };

/// `CloneBio.defaults.list()`.
pub fn defs() -> Vec<Def> {
    use K::*;
    let d = |key, group, label, kind, help| Def { key, group, label, kind, help };
    vec![
        d("codonHost", "Codons and proteins", "Host for codon choice", Sel(hosts), "Used when a protein is turned into DNA, when codon adaptation is shown, and in the cloning wizards."),
        d("codonMode", "Codons and proteins", "Codon choice", Sel(modes), ""),
        d("codonSeed", "Codons and proteins", "Seed for mixed codon choice", Num { min: Some(1.0), max: None }, "The same seed gives the same DNA every time."),
        d("codonAvoid", "Codons and proteins", "Enzyme sites to avoid by default", Enz, "The cloning wizards add the enzymes they use."),
        d("hydropathyWindow", "Codons and proteins", "Hydropathy window (residues)", num(3.0, 41.0), ""),
        d("enzymeFilter", "Enzymes", "Enzymes shown on a new map", Sel(lists), ""),
        d("gelLadder", "Simulate Gel", "Gel ladder", Sel(ladders), ""),
        d("gelPercent", "Simulate Gel", "Agarose", Sel(gels), ""),
        d("gelStain", "Simulate Gel", "Gel picture", Sel(stains), ""),
        d("gelImgPolarity", "Gel images", "The bands are", Sel(polarity), "Auto looks at the picture itself. Pick one only if it keeps guessing wrong for your pictures."),
        d("gelImgSensitivity", "Gel images", "Band detection sensitivity (0 to 100)", num(0.0, 100.0), "Higher finds fainter bands, and more false ones."),
        d("gelImgBackground", "Gel images", "Background window (% of the lane)", num(2.0, 40.0), ""),
        d("gelImgSubtract", "Gel images", "Take away the background before finding bands", YesNo, ""),
        d("gelImgLabelAngle", "Gel images", "Lane labels are written at", Sel(angles), ""),
        d("gelImgSaveAs", "Gel images", "Save as", Sel(save_as), "What the first Save offers. The file type you pick in the Save window wins."),
        d("gelImgTiff", "Gel images", "TIFF type", Sel(tiff), ""),
        d("gelImgDpi", "Gel images", "Resolution written into the file (DPI)", num(36.0, 2400.0), ""),
        d("gelImgMarkup", "Gel images", "Saved pictures include annotations and lane labels", YesNo, ""),
        d("gelImgOutlines", "Gel images", "Saved pictures include lane outlines and band boxes", YesNo, ""),
        d("ggEnzyme", "Cloning", "Golden Gate enzyme", Sel(gg), "Only Type IIS enzymes, which cut outside their own site, can be used."),
        d("overlapBases", "Cloning", "Overlap assembly: overlap at each joint (bases)", num(10.0, 80.0), ""),
        d("overlapMin", "Cloning", "Smallest overlap to accept (bases)", num(8.0, 60.0), ""),
        d("blastProgram", "BLAST", "DNA search type", Sel(blast_prog), ""),
        d("blastNucleotideDb", "BLAST", "DNA database", Sel(blast_nt), ""),
        d("blastProteinDb", "BLAST", "Protein database", Sel(blast_aa), ""),
        d("alignMatch", "Alignment", "DNA match score", ANY, ""),
        d("alignMismatch", "Alignment", "DNA mismatch score", ANY, ""),
        d("alignGapOpen", "Alignment", "Gap opening cost", ANY, ""),
        d("alignGapExtend", "Alignment", "Gap extension cost", ANY, ""),
    ]
}

/// `DEFAULTS` of `defaults.js`.
pub fn default_of(key: &str) -> Value {
    match key {
        "codonHost" => json!("e_coli"), "codonMode" => json!("most"), "codonSeed" => json!(1), "codonAvoid" => json!(""),
        "enzymeFilter" => json!("unique6"), "gelLadder" => json!("invitrogen-1kb-plus"), "gelPercent" => json!(1), "gelStain" => json!("white"),
        "gelImgPolarity" => json!("auto"), "gelImgSensitivity" => json!(50), "gelImgBackground" => json!(8), "gelImgSubtract" => json!(true), "gelImgLabelAngle" => json!(45),
        "gelImgSaveAs" => json!("tiff"), "gelImgTiff" => json!("rgb8"), "gelImgDpi" => json!(300), "gelImgMarkup" => json!(true), "gelImgOutlines" => json!(false),
        "ggEnzyme" => json!("BsaI"), "overlapBases" => json!(25), "overlapMin" => json!(15),
        "blastProgram" => json!("megablast"), "blastNucleotideDb" => json!("core_nt"), "blastProteinDb" => json!("nr"),
        "alignMatch" => json!(5), "alignMismatch" => json!(-4), "alignGapOpen" => json!(10), "alignGapExtend" => json!(0.5),
        "hydropathyWindow" => json!(9),
        _ => Value::Null,
    }
}
pub const KEYS: [&str; 28] = ["codonHost", "codonMode", "codonSeed", "codonAvoid", "enzymeFilter", "gelLadder", "gelPercent", "gelStain", "gelImgPolarity", "gelImgSensitivity", "gelImgBackground", "gelImgSubtract", "gelImgLabelAngle", "gelImgSaveAs", "gelImgTiff", "gelImgDpi", "gelImgMarkup", "gelImgOutlines", "ggEnzyme", "overlapBases", "overlapMin", "blastProgram", "blastNucleotideDb", "blastProteinDb", "alignMatch", "alignMismatch", "alignGapOpen", "alignGapExtend"];

/// `CloneBio.defaults.get`: the saved value, or the built-in one.
pub fn get(app: &AppCtx, key: &str) -> Value {
    match app.glue.settings["settings"].get(key) { Some(v) if !v.is_null() => v.clone(), _ => default_of(key) }
}
pub fn get_f64(app: &AppCtx, key: &str) -> f64 { let v = get(app, key); v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).or_else(|| default_of(key).as_f64()).unwrap_or(0.0) }
pub fn get_str(app: &AppCtx, key: &str) -> String { let v = get(app, key); v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string().trim_matches('"').to_string()) }
pub fn get_bool(app: &AppCtx, key: &str) -> bool { let v = get(app, key); v.as_bool().or_else(|| v.as_str().map(|s| s == "true")).unwrap_or(false) }

fn set(app: &mut AppCtx, key: &str, v: Value) { app.glue.settings["settings"][key] = v; super::apply_settings(app); }
fn flag(app: &AppCtx, key: &str) -> bool { app.glue.settings["settings"].get(key).and_then(Value::as_bool).unwrap_or(true) }
fn help(ui: &mut Ui, p: &Palette, t: &str) { if !t.is_empty() { ui.label(RichText::new(t).font(theme::font(12.0)).color(p.muted)); } }

/// A page's default choices, then Revert Settings.
pub fn defaults_group(ui: &mut Ui, app: &mut AppCtx, st: &mut SettingsState, group: &str, p: &Palette) {
    ui.spacing_mut().item_spacing.y = 10.0;
    for d in defs().into_iter().filter(|d| d.group == group) {
        ui.label(RichText::new(d.label).font(theme::font(13.0)).color(p.ink));
        match d.kind {
            K::Sel(f) => {
                let o = f();
                let cur = get_str(app, d.key);
                let mut i = o.iter().position(|(v, _)| *v == cur).or_else(|| o.iter().position(|(v, _)| v.parse::<f64>().ok().zip(cur.parse::<f64>().ok()).is_some_and(|(a, b)| a == b))).unwrap_or(0);
                let labels: Vec<&str> = o.iter().map(|(_, l)| l.as_str()).collect();
                if widgets::dropdown_w(ui, ("def", d.key), &mut i, &labels, Some(320.0)) { set(app, d.key, json!(o[i].0)); }
            }
            K::YesNo => {
                let cur = get_bool(app, d.key);
                let mut i = if cur { 0 } else { 1 };
                if widgets::dropdown_w(ui, ("def", d.key), &mut i, &["Yes", "No"], Some(120.0)) { set(app, d.key, json!(i == 0)); }
            }
            K::Num { min, max } => {
                let f = st.fields.entry(d.key).or_insert_with(|| clonebio_core::numfmt::js_number_to_string(get_f64(app, d.key)));
                let r = TextInput::new(f).width(120.0).show(ui);
                if r.changed() {
                    if let Ok(mut v) = f.trim().parse::<f64>() {
                        if let Some(m) = min { v = v.max(m); } if let Some(m) = max { v = v.min(m); }
                        if d.key == "overlapMin" { v = v.min(get_f64(app, "overlapBases")); }
                        if d.key == "overlapBases" { v = v.max(get_f64(app, "overlapMin")); }
                        set(app, d.key, json!(v));
                    }
                }
                if r.lost_focus() { *f = clonebio_core::numfmt::js_number_to_string(get_f64(app, d.key)); if f.trim().parse::<f64>().is_err() { set(app, d.key, default_of(d.key)); } }
            }
            K::Enz | K::Text => {
                let f = st.fields.entry(d.key).or_insert_with(|| get_str(app, d.key));
                if TextInput::new(f).width(320.0).hint("EcoRI, BamHI").show(ui).changed() {
                    let parsed = enzymelists::parse(Some(f));
                    set(app, d.key, json!(parsed.names.join(", ")));
                }
                let parsed = enzymelists::parse(Some(f));
                if !parsed.unknown.is_empty() { help(ui, p, &format!("Not recognised: {}", parsed.unknown.join(", "))); }
            }
        }
        help(ui, p, d.help);
    }
    if Btn::new("Revert Settings").show(ui).clicked() {
        for d in defs().into_iter().filter(|d| d.group == group) { set(app, d.key, default_of(d.key)); st.fields.remove(d.key); }
    }
}

/// Dam, Dcm, the lists and the person's own lists.
pub fn enzymes_page(ui: &mut Ui, app: &mut AppCtx, st: &mut SettingsState, p: &Palette) {
    ui.label(RichText::new("New maps").font(theme::semibold(14.0)).color(p.ink));
    defaults_group(ui, app, st, "Enzymes", p);
    ui.add_space(14.0);
    ui.label(RichText::new("DNA methylation").font(theme::semibold(14.0)).color(p.ink));
    help(ui, p, "Many restriction enzymes will not cut a site that overlaps a methylated base. Tell CloneBio how your DNA was made, and sites that would be blocked are marked.");
    for (k, label) in [("dam", "Dam methylation (the A in GATC)"), ("dcm", "Dcm methylation (the second C in CCAGG and CCTGG)"), ("skipBlocked", "Treat blocked sites as not cut in digests and gels")] {
        let mut on = flag(app, k);
        if checkbox(ui, &mut on, label).changed() { set(app, k, json!(on)); }
    }
    ui.add_space(14.0);
    ui.label(RichText::new("Enzyme lists").font(theme::semibold(14.0)).color(p.ink));
    help(ui, p, "Choose which lists appear in the enzyme menus, and make your own.");
    let mut hidden: Vec<String> = app.glue.settings["settings"]["hiddenLists"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = eframe::egui::vec2(22.0, 10.0);   // `.st-row { gap: 10px 22px }`
        for (v, label) in enzymelists::BUILTIN {
            let mut on = !hidden.iter().any(|h| h == v);
            if checkbox(ui, &mut on, label).changed() { if on { hidden.retain(|h| h != v); } else { hidden.push(v.to_string()); } set(app, "hiddenLists", json!(hidden.clone())); }
        }
    });
    let mut custom: Vec<Value> = app.glue.settings["settings"]["enzymeLists"].as_array().cloned().unwrap_or_default();
    let (mut changed, mut del) = (false, None);
    for (i, l) in custom.iter_mut().enumerate() {
        ui.add_space(6.0);
        let mut name = l["name"].as_str().unwrap_or("").to_string();
        let mut text = l["text"].as_str().map(str::to_string).unwrap_or_else(|| l["enzymes"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default());
        ui.horizontal(|ui| {
            if TextInput::new(&mut name).width(220.0).hint("List name").show(ui).changed() { l["name"] = json!(name.clone()); changed = true; }
            if Btn::new("Delete").show(ui).clicked() { del = Some(i); }
        });
        if TextInput::new(&mut text).width(420.0).hint("Enzyme names, e.g. EcoRI, BamHI, HindIII").show(ui).changed() { let pr = enzymelists::parse(Some(&text)); l["text"] = json!(text.clone()); l["enzymes"] = json!(pr.names); changed = true; }
        let pr = enzymelists::parse(Some(&text));
        help(ui, p, &format!("{} enzyme{}{}", pr.names.len(), if pr.names.len() == 1 { "" } else { "s" }, if pr.unknown.is_empty() { String::new() } else { format!(". Not recognised: {}", pr.unknown.join(", ")) }));
    }
    if let Some(i) = del { custom.remove(i); changed = true; }
    if Btn::new("+ Make a list").show(ui).clicked() {
        let id = app.glue.native.as_ref().map(|n| format!("l{}", n.platform.now_ms() as i64)).unwrap_or_else(|| "l1".into());
        custom.push(json!({ "id": id, "name": "My list", "text": "", "enzymes": [] })); changed = true;
    }
    if changed { set(app, "enzymeLists", Value::Array(custom)); }
}

/// What `app.js` builds for How to cite.
pub fn cite(app: &AppCtx) -> String {
    let year = app.glue.native.as_ref().map(|n| n.platform.now_iso()[..4].to_string()).unwrap_or_else(|| "2026".into());
    format!("Fourie E ({year}). CloneBio (version {}) [Computer software]. https://github.com/E-Fourie/CloneBio", super::dialogs::VERSION)
}

/// A titled card on the About page: the cream `--row` wash, a hairline and radius 10 like the rest of the app's cards.
fn card(ui: &mut Ui, p: &Palette, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(12.0);
    Frame::NONE.fill(if p.dark { p.row } else { Color32::from_rgb(0xf8, 0xf8, 0xf6) }).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(RichText::new(title).font(theme::semibold(14.0)).color(p.ink));
        add(ui);
    });
}

/// The General page, top to bottom: Appearance; one CloneBio card (what it is, which version, whether it is up to date, how it updates,
/// where to find the licence and the code); licence, credits and how to cite in one card; Revert at the foot.
/// `to_about` scrolls to the CloneBio card (the Help menu's "About CloneBio" opens Settings there).
pub fn general_page(ui: &mut Ui, app: &mut AppCtx, p: &Palette, to_about: bool) {
    let url = |app: &AppCtx, u: &str| { if let Some(n) = app.glue.native.clone() { n.dialogs.open_external(u); } };
    ui.add_space(2.0);
    card(ui, p, "Appearance", |ui| {
        let mut mode = match app.glue.settings["ui"]["theme"].as_str() { Some("light") => 1usize, Some("dark") => 2, _ => 0 };
        let before = mode;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 22.0;
            widgets::radio(ui, &mut mode, 0, "Follow my computer");
            widgets::radio(ui, &mut mode, 1, "Light");
            widgets::radio(ui, &mut mode, 2, "Dark");
        });
        if mode != before { app.glue.settings["ui"]["theme"] = json!(["system", "light", "dark"][mode]); super::apply_settings(app); }
    });

    // The CloneBio card: no title row of its own, the name is the title.
    ui.add_space(12.0);
    Frame::NONE.fill(if p.dark { p.row } else { Color32::from_rgb(0xf8, 0xf8, 0xf6) }).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if to_about { ui.scroll_to_cursor(Some(eframe::egui::Align::TOP)); }
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::hover());
            crate::icons::paint_logo(ui.painter(), r);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(RichText::new("CloneBio").font(theme::semibold(22.0)).color(p.ink));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new(format!("Version {}", super::dialogs::VERSION)).font(theme::font(13.0)).color(p.muted));
                    ui.label(RichText::new("·").font(theme::font(13.0)).color(p.muted));
                    ui.label(RichText::new("Freeware, free forever").font(theme::semibold(13.0)).color(p.accent_strong));
                });
                ui.label(RichText::new("Design, simulate and check DNA cloning on your computer.").font(theme::font(13.0)).color(p.ink));
            });
        });
        widgets::hairline(ui, p.line);
        // updates
        if Btn::new("Check for updates").primary().show(ui).clicked() { app.glue.queue.push(Cmd::CheckUpdates); }
        help(ui, p, "Asks GitHub for the latest release. Nothing about you or your files is sent.");
        let mut on = app.glue.settings["settings"]["checkUpdates"].as_bool().unwrap_or(true);
        if checkbox(ui, &mut on, "Also check when CloneBio starts (about once a day)").changed() { set(app, "checkUpdates", json!(on)); }
        help(ui, p, "On the Mac and in the installed Windows app, Update now downloads the new version, checks it and installs it. The portable Windows file offers the download instead.");
        widgets::hairline(ui, p.line);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if Btn::new("Source code on GitHub").show(ui).clicked() { url(app, "https://github.com/E-Fourie/CloneBio"); }
            if Btn::new("Licence").show(ui).clicked() { app.glue.queue.push(Cmd::License); }
            if Btn::new("Third-party notices").show(ui).clicked() { url(app, "https://github.com/E-Fourie/CloneBio/blob/main/NOTICE.md"); }
            if let Some(n) = app.glue.native.clone() { if Btn::new("Open the data folder").show(ui).clicked() { n.dialogs.open_path(n.platform.user_data()); } }
        });
    });

    card(ui, p, "Licence, credits and how to cite", |ui| {
        help(ui, p, "CloneBio is free software under the Apache licence 2.0, copyright 2026 Elliott Fourie.");
        help(ui, p, "Fonts: Inter and Hack (SIL Open Font Licence), with two glyphs from Google's Noto Emoji (OFL) in the fallback font. Enzymes: REBASE. Melting temperatures: SantaLucia 1998.");
        help(ui, p, "RNA folding uses the Turner 2004 energy parameters as distributed with the Vienna RNA Package 2.7.0 (Lorenz et al., Algorithms Mol Biol 6:26, 2011; Institute for Theoretical Chemistry, University of Vienna). They are used under that package's licence, which allows free use with credit but not redistribution for a fee; the licence text ships with CloneBio.");
        help(ui, p, "Guide off-target scores use the CFD tables published with Doench et al. 2016 (Nat Biotechnol 34:184) and the MIT specificity formula of Hsu et al. 2013 (Nat Biotechnol 31:827).");
        ui.add_space(4.0);
        widgets::hairline(ui, p.line);
        help(ui, p, "If you use CloneBio in work you publish or present, please cite it:");
        let c = cite(app);
        ui.label(RichText::new(&c).font(theme::font(13.0)).color(p.ink));
        if Btn::new("Copy the citation").show(ui).clicked() { ui.ctx().copy_text(c); app.toast("Copied."); }
        help(ui, p, "Please also cite the sources behind what you used: REBASE (enzymes), SantaLucia 1998 (melting temperatures), and NCBI BLAST if you used it.");
    });

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if Btn::new("Revert all settings").show(ui).clicked() { for k in KEYS { set(app, k, default_of(k)); } app.toast("Settings are back to how CloneBio ships."); }
    });
    help(ui, p, "Puts every default choice, on every page, back to how CloneBio ships. Your enzyme lists, primers and files are not touched.");
    ui.add_space(8.0);
}

/// A tool reads its starting values from Settings once, when its tab opens (`CloneBio.defaults.get` in each tool).
pub fn apply_new_tabs(app: &mut AppCtx) {
    use crate::{view::ViewKind, views::{align::alignment::AlignmentTab, gel::GelView, tools::cloning::CloningView}};
    let fresh: Vec<(crate::state::TabId, ViewKind)> = app.tabs.iter().filter(|t| !app.glue.x.defaulted.contains(&t.id)).map(|t| (t.id, t.kind)).collect();
    for (id, kind) in fresh {
        app.glue.x.defaulted.insert(id);
        let (host, mode, seed, avoid) = (get_str(app, "codonHost"), get_str(app, "codonMode"), clonebio_core::numfmt::js_number_to_string(get_f64(app, "codonSeed")), get_str(app, "codonAvoid"));
        match kind {
            ViewKind::Gel => {
                let (ladder, pct, stain) = (get_str(app, "gelLadder"), get_f64(app, "gelPercent"), get_str(app, "gelStain"));
                super::with_view::<GelView, _>(app, id, |v| {
                    v.model.default_ladder = ladder.clone();
                    for l in v.model.lanes.iter_mut().filter(|l| l.ladder == "invitrogen-1kb-plus") { l.ladder = ladder.clone(); }
                    v.model.percent = pct;
                    v.model.stain = crate::views::gel::model::STAINS.iter().position(|s| *s == stain).unwrap_or(0);
                });
            }
            ViewKind::Cloning => {
                let (dam, dcm) = (flag(app, "dam"), flag(app, "dcm"));
                let (gg, ob, om) = (get_str(app, "ggEnzyme"), get_f64(app, "overlapBases"), get_f64(app, "overlapMin"));
                super::with_view::<CloningView, _>(app, id, |v| { v.gg_enzyme = gg; v.overlap = clonebio_core::numfmt::js_number_to_string(ob); v.min_overlap = clonebio_core::numfmt::js_number_to_string(om); v.meth = clonebio_core::methylation::Methylation { dam, dcm }; v.host = host; v.mode = mode; v.seed = seed; v.avoid = avoid; });
            }
            ViewKind::Align => {
                let (m, x, go, ge) = (get_f64(app, "alignMatch"), get_f64(app, "alignMismatch"), get_f64(app, "alignGapOpen"), get_f64(app, "alignGapExtend"));
                super::with_view::<AlignmentTab, _>(app, id, |v| { v.m.scoring = crate::views::align::alignment::Scoring { match_: m, mismatch: x, gap_open: go, gap_extend: ge }; });
            }
            ViewKind::Sequence => {
                let win = clonebio_core::numfmt::js_number_to_string(get_f64(app, "hydropathyWindow"));
                super::with_workbench_of(app, id, |w| { w.protein.host = host; w.protein.mode = mode; w.protein.seed = seed; w.protein.avoid = avoid; w.protein.window = win; });
            }
            _ => {}
        }
    }
}
