//! The Gateway card of the Cloning wizards: BP (attB DNA + donor, giving an entry clone) and LR (entry clone + destination,
//! giving an expression clone). The simulation is `clonebio_core::gateway`; this file is the form and the result blocks.
use super::cloning::{Block, Outcome, Src};
use super::kit::{self, Cell};
use clonebio_core::gateway::{self as gw, AttSite};
use eframe::egui::Ui;

pub struct GatewayState { pub reaction: String, pub vector: String, pub insert: String, pub name: String }
impl Default for GatewayState { fn default() -> Self { GatewayState { reaction: "BP".into(), vector: String::new(), insert: String::new(), name: String::new() } } }

fn find<'a>(all: &'a [Src], id: &str) -> Option<&'a Src> { all.iter().find(|s| s.id == id) }
fn site_text(sites: &[AttSite]) -> String {
    if sites.is_empty() { return "no att sites".into() }
    sites.iter().map(|s| format!("{} ({}){}", s.name, if s.strand == 1 { "→" } else { "←" }, if s.edits > 0 { format!(" variant, {} edit", s.edits) } else { String::new() })).collect::<Vec<_>>().join(", ")
}
fn site_rows(sites: &[AttSite]) -> Vec<Vec<Cell>> {
    sites.iter().map(|s| vec![Cell::bold(s.name.clone()), Cell::t(if s.strand == 1 { "top strand" } else { "bottom strand" }),
        Cell::t(format!("{}..{}", s.start + 1, if s.end == 0 { 0 } else { s.end })), Cell::t(format!("{} bp", if s.end >= s.start { s.end - s.start } else { 0 })),
        if s.edits == 0 { Cell::muted("matches the reference") } else { Cell::t(format!("{} edit{} from the reference arm", s.edits, if s.edits == 1 { "" } else { "s" })) }]).collect()
}
fn heads(h: &[&str]) -> Vec<String> { h.iter().map(|s| s.to_string()).collect() }

impl GatewayState {
    /// (vector class, insert class) for the reaction: BP donor attP + attB DNA; LR destination attR + entry clone attL.
    fn classes(&self) -> (char, char) { if self.reaction == "LR" { ('R', 'L') } else { ('P', 'B') } }
    fn options(&self, all: &[Src], class: char) -> Vec<(String, String)> {
        let mut o: Vec<(String, String)> = all.iter().filter(|s| !s.protein()).map(|s| {
            let n = gw::detect_sites(&s.doc.seq, s.doc.circular).sites.iter().filter(|x| x.class == class).count();
            (s.id.clone(), format!("{} · {} bp {}{}", s.name, kit::num(s.doc.seq.len() as f64), if s.doc.circular { "(circular)" } else { "(linear)" }, if n >= 2 { format!(" · has att{class}") } else { String::new() }))
        }).collect();
        if o.is_empty() { o.push((String::new(), "(no DNA sequences open)".into())) }
        o
    }
    fn fix(&mut self, all: &[Src]) {
        let (vc, ic) = self.classes();
        let pick = |cur: &str, class: char, not: &str| -> String {
            if find(all, cur).is_some_and(|s| !s.protein()) { return cur.to_string() }
            let has = |s: &&Src| !s.protein() && s.id != not && gw::detect_sites(&s.doc.seq, s.doc.circular).sites.iter().filter(|x| x.class == class).count() >= 2;
            all.iter().find(has).or_else(|| all.iter().find(|s| !s.protein() && s.id != not)).map(|s| s.id.clone()).unwrap_or_default()
        };
        self.vector = pick(&self.vector, vc, "");
        self.insert = pick(&self.insert, ic, &self.vector);
    }

    pub fn form(&mut self, ui: &mut Ui, all: &[Src]) -> Option<&'static str> {
        let mut run = None;
        self.fix(all);
        kit::help(ui, "Gateway cloning by recombination. BP: an attB1-attB2 DNA (a PCR product or a plasmid) and a donor vector (attP1, attP2, ccdB between) give an entry clone (attL1, attL2) and an attR by-product. LR: an entry clone and a destination vector (attR1, attR2, ccdB between) give an expression clone (attB1, attB2) and an attP by-product. Site 1 reacts only with site 1 and site 2 with site 2. The att sites of the products are made by joining the two molecules at their 15-base cores, so they are whatever your starting DNA had on each side.");
        ui.add_space(12.0);
        let (vc, ic) = self.classes();
        let (vl, il) = if self.reaction == "LR" { ("Destination vector (attR1, attR2)", "Entry clone (attL1, attL2)") } else { ("Donor vector (attP1, attP2)", "DNA with attB1 and attB2") };
        let (vo, io) = (self.options(all, vc), self.options(all, ic));
        let rx_opts = kit::opts(&[("BP", "BP reaction: make an entry clone"), ("LR", "LR reaction: make an expression clone")]);
        let before = self.reaction.clone();
        kit::grid_rows(ui, 300.0, 18.0, 12.0, &mut [0usize, 1, 2, 3], |ui, i| match *i {
            0 => kit::labeled(ui, "Reaction", |ui| { kit::select(ui, "gw-rx", &mut self.reaction, &rx_opts); }),
            1 => kit::labeled(ui, vl, |ui| { kit::select(ui, "gw-vec", &mut self.vector, &vo); }),
            2 => kit::labeled(ui, il, |ui| { kit::select(ui, "gw-ins", &mut self.insert, &io); }),
            _ => kit::labeled(ui, "Name of the new clone (optional)", |ui| { kit::text_field(ui, &mut self.name, "named from the inputs"); }),
        });
        if before != self.reaction { self.vector.clear(); self.insert.clear(); self.fix(all); }
        let p = crate::theme::pal(ui.ctx());
        let mut lines = vec![];
        for (what, id) in [(vl, &self.vector), (il, &self.insert)] {
            if let Some(s) = find(all, id) { lines.push(format!("{}: {}.", what.split(" (").next().unwrap_or(what), site_text(&gw::detect_sites(&s.doc.seq, s.doc.circular).sites))); }
        }
        if !lines.is_empty() { ui.add_space(2.0); kit::para(ui, &lines.join("\n"), crate::theme::font(12.0), p.muted, 18.0); }
        kit::actions(ui, |ui| { if kit::primary_btn(ui, if self.reaction == "LR" { "Run LR" } else { "Run BP" }) { run = Some("run"); } });
        run
    }

    pub fn compute(&mut self, all: &[Src]) -> Outcome {
        let mut out = Outcome::default();
        self.fix(all);
        let (Some(v), Some(i)) = (find(all, &self.vector), find(all, &self.insert)) else { out.blocks.push(Block::None("Choose the two sequences.".into())); return out };
        let r = gw::react(&gw::GwRequest { reaction: self.reaction.clone(), vector: v.doc.clone(), insert: i.doc.clone(), name: Some(self.name.clone()) });
        if !r.ok {
            out.blocks.push(Block::None(r.errors.join(" ")));
            if !r.notes.is_empty() { out.blocks.push(Block::Notes(r.notes.clone())) }
            return out;
        }
        let (pname, bname) = if r.reaction == "BP" { ("entry clone", "attR by-product") } else { ("expression clone", "attP by-product") };
        let p = r.product.as_ref().unwrap();
        out.blocks.push(Block::Bold(format!("{} reaction done", r.reaction), format!(": the {pname} is {} bp ({}); the {bname} is {} bp ({}).", p.seq.len(), if p.circular { "circular" } else { "linear" }, r.byproduct.as_ref().map_or(0, |d| d.seq.len()), if r.byproduct.as_ref().is_none_or(|d| d.circular) { "circular" } else { "linear" })));
        let mut warn: Vec<String> = r.warnings.clone();
        warn.extend(r.selection.notes.iter().cloned());
        if !warn.is_empty() { out.blocks.push(Block::Risks(r.warnings.iter().map(|w| ("warn".to_string(), w.clone())).collect())); }
        out.blocks.push(Block::Notes(r.selection.notes.iter().chain(r.notes.iter()).cloned().collect()));
        out.blocks.push(Block::H3("Sites that reacted".into()));
        let h = heads(&["Site", "Strand", "Where", "Length", "Against the reference"]);
        out.blocks.push(Block::Table { headers: h.clone(), rows: r.vector_sites.iter().chain(r.insert_sites.iter()).cloned().collect::<Vec<_>>().iter().map(|s| site_rows(std::slice::from_ref(s)).remove(0)).collect(), pick: None });
        out.blocks.push(Block::H3(format!("Sites in the {pname}")));
        out.blocks.push(Block::Table { headers: h.clone(), rows: site_rows(&r.product_sites), pick: None });
        out.blocks.push(Block::H3(format!("Sites in the {bname}")));
        out.blocks.push(Block::Table { headers: h, rows: site_rows(&r.byproduct_sites), pick: None });
        if let Some(n) = r.insert_length { out.blocks.push(Block::Plain(format!("{n} bases lie between the two cores in the {pname} (the insert and the short arms that stay beside it)."))) }
        for (d, title, notes) in [(r.product.clone(), format!("{} · the {pname}", p.name), vec![]), (r.byproduct.clone(), format!("{} · the {bname} (usually discarded)", r.byproduct.as_ref().map_or(String::new(), |d| d.name.clone())), vec!["Carries the ccdB / chloramphenicol cassette; it does not grow after transformation.".to_string()])] {
            if let Some(d) = d {
                let idx = out.products.len();
                let len = d.seq.len();
                out.products.push(d);
                out.diagrams.push(None);
                out.blocks.push(Block::Product { title: format!("{title} · {} bp", kit::num(len as f64)), notes, idx });
            }
        }
        out
    }
}
