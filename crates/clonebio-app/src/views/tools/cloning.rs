//! The Cloning wizards (`main:app/js/views/cloning-tab.js`, `clone-extra.css`): restriction cloning, Golden Gate, overlap assembly, TA / blunt
//! insertion, the ligation calculator and the degenerate library calculator. Nothing here changes an open sequence: each product is
//! offered as a new, unsaved sequence.
use super::{figs, kit::{self, Cell}};
use crate::views::workbench::fragment_strip;
use crate::{icons::Icon, state::AppCtx, theme::{self, mix, pal}, view::{View, ViewKind}, widgets::{self, Btn}};
use clonebio_core::{assembly as a, cloning as c, codon, degenerate as dg, diagnostic, digest, enzymelists, enzymes, formats::Doc, methylation, overlapdesign as od, thermo};
// Kept at the original rounded values so the drawn rings stay pixel-identical.
#[allow(clippy::approx_constant)]
const TAU_ISH: f32 = 6.283;
#[allow(clippy::approx_constant)]
const TAU_ISH2: f32 = 6.2832;
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Sense, Stroke, Ui};
use serde_json::{json, Value};

pub const METHODS: [(&str, &str, &str); 7] = [
    ("restriction", "Restriction cloning", "Cut with enzymes and join the ends that match"),
    ("golden", "Golden Gate", "Several parts joined through their overhangs"),
    ("overlap", "Overlap assembly", "Pieces that share matching ends"),
    ("ends", "TA / blunt", "Put an insert into one opened place"),
    ("gateway", "Gateway (BP / LR)", "Entry and expression clones by recombination"),
    ("ligation", "Ligation calculator", "How much insert to add"),
    ("library", "Degenerate library", "Degenerate codons and how many clones to pick"),
];
pub fn steps(method: &str, inserts: usize) -> Vec<String> {
    if crate::views::design::wizard::is_design(method) { return crate::views::design::wizard::steps(method); }
    let v: &[&str] = match method {
        "restriction" | "ends" => &["Choose the vector", "Choose the insert", "See the product"],
        "golden" => &["Choose the vector", "Choose the parts", "See the product"],
        "overlap" => &["Choose the pieces", "Set the overlaps", "See the product"],
        "gateway" => &["Choose the reaction", "Choose the DNA", "See the clones"],
        "ligation" => &["Enter the numbers"],
        _ => &["Choose the codon"],
    };
    v.iter().map(|t| if method == "restriction" && inserts > 1 { t.replace("the insert", "the inserts") } else { t.to_string() }).collect()
}

/// A sequence the wizards can use: an open tab or a file brought in here.
#[derive(Clone, Debug)]
pub struct Src { pub id: String, pub name: String, pub doc: Doc, pub file: bool }
impl Src { pub fn protein(&self) -> bool { self.doc.molecule == "protein" } }

#[derive(Clone, Debug)]
pub struct Ins { pub tab: String, pub enz: String, pub pick: Option<usize> }
#[derive(Clone, Debug, Default)]
pub struct GgPartS { pub tab: String, pub enzyme: String, pub left: String, pub right: String }
#[derive(Clone, Debug)]
pub struct OvPiece { pub tab: String, pub from: String, pub to: String, pub flip: bool, pub mode: String, pub enzymes: String }
impl OvPiece { fn new() -> Self { OvPiece { tab: String::new(), from: String::new(), to: String::new(), flip: false, mode: "pcr".into(), enzymes: String::new() } } }

pub struct CloningView {
    pub method: String,
    pub vector: String, pub v_enz: String, pub v_pick: Option<usize>, pub inserts: Vec<Ins>,
    pub gg_enzyme: String, pub gg_parts: Vec<GgPartS>,
    pub preset: String, pub overlap: String, pub min_overlap: String, pub pieces: Vec<OvPiece>,
    pub e_vector: String, pub e_insert: String, pub e_mode: String, pub e_pos: String, pub e_remove: String, pub e_enzyme: String,
    pub lig: [String; 4],
    pub scheme: String, pub custom: String, pub sites: String, pub coverage: String, pub want: String,
    pub host: String, pub mode: String, pub seed: String, pub avoid: String,
    pub files: Vec<Src>,
    /// The design tools (domesticate, codon optimiser, synthesis check, overhang presets).
    pub design: crate::views::design::DesignState,
    pub gateway: super::gateway::GatewayState,
    pub result: Option<Outcome>,
    pub focus_insert: bool,
    pub conditions: Value,
    pub meth: methylation::Methylation,
    pub status: String,
    /// screenshot helpers: scroll the page to this offset; run the wizard once ("1" / "assemble" / "primers")
    pub demo_scroll: Option<f32>, pub demo_run: Option<String>,
    /// "Record this run" (false) or a product taken forward (true: quiet), to be answered with the app
    pub record_req: Vec<bool>,
    /// "Add files…" was pressed; the app answers with a file panel and calls [`CloningView::add_files`]
    pub add_files_req: bool,
}
impl Default for CloningView {
    fn default() -> Self {
        CloningView { method: "restriction".into(), vector: String::new(), v_enz: String::new(), v_pick: None, inserts: vec![Ins { tab: String::new(), enz: String::new(), pick: None }],
            gg_enzyme: "BsaI".into(), gg_parts: vec![GgPartS::default(), GgPartS::default()],
            preset: String::new(), overlap: "25".into(), min_overlap: "15".into(), pieces: vec![OvPiece::new(), OvPiece::new()],
            e_vector: String::new(), e_insert: String::new(), e_mode: "ta".into(), e_pos: "1".into(), e_remove: "0".into(), e_enzyme: String::new(),
            lig: ["3000".into(), "50".into(), "1000".into(), "3".into()],
            scheme: "NNK".into(), custom: String::new(), sites: "1".into(), coverage: "95".into(), want: String::new(),
            host: "e_coli".into(), mode: "most".into(), seed: "1".into(), avoid: String::new(), files: vec![], design: Default::default(), gateway: Default::default(), result: None, focus_insert: false,
            conditions: serde_json::to_value(thermo::load_conditions(None)).unwrap_or(Value::Null), meth: methylation::Methylation { dam: true, dcm: true }, status: String::new(), demo_scroll: None, demo_run: None, record_req: vec![], add_files_req: false }
    }
}

// ---------------------------------------------------------------- results
pub enum Block {
    Notes(Vec<String>), None(String), H3(String), Plain(String), Bold(String, String),
    Table { headers: Vec<String>, rows: Vec<Vec<Cell>>, pick: Option<usize> },
    Product { title: String, notes: Vec<String>, idx: usize },
    Joints(Vec<(bool, String, String)>), Risks(Vec<(String, String)>),
    /// `.cl-strips`: a name and the strip of the sequence being cut
    Strips(Vec<(String, fragment_strip::Spec)>),
}
#[derive(Default)]
pub struct Outcome { pub blocks: Vec<Block>, pub products: Vec<Doc>, pub diagrams: Vec<Option<(Doc, Vec<figs::Site>)>>, pub spec: Option<RunSpec> }

/// What was run, for the run record (`spec` of cloning-tab.js): the method, the sequences it used (with their roles) and the settings that point at them by position.
#[derive(Clone, Debug)]
pub struct RunSpec { pub method: &'static str, pub inputs: Vec<(String, Doc)>, pub settings: Value, /// the tab of the first sequence, where the record is kept
    pub tab: String }
impl RunSpec {
    /// The run record (`provenance.makeRun`), made by running the method again through the core.
    pub fn make_run(&self) -> Option<Value> {
        let docs: Vec<clonebio_core::edit::Document> = self.inputs.iter().map(|(_, d)| kit::to_document(d)).collect();
        let ins: Vec<clonebio_core::provenance::SpecInput> = self.inputs.iter().zip(&docs).map(|((r, _), d)| clonebio_core::provenance::SpecInput { role: Some(r.as_str()), doc: d }).collect();
        clonebio_core::provenance::make_run(self.method, &ins, &self.settings, Some(env!("CARGO_PKG_VERSION"))).ok()
    }
}

/// Bases `from..to` of a circular sequence, running over the origin when `to <= from`.
fn ring_slice(seq: &str, from: i64, to: i64) -> String {
    let n = seq.len() as i64;
    if n == 0 { return String::new(); }
    let len = if to > from { to - from } else { to + n - from };
    (0..len).map(|i| seq.as_bytes()[((from + i) % n) as usize] as char).collect()
}
fn adoc(d: &Doc) -> a::Doc { serde_json::from_value(kit::to_value(d)).unwrap_or_default() }
fn fdoc<T: serde::Serialize>(d: &T) -> Option<Doc> { kit::from_value(kit::to_value_of(d)) }
fn end_text(e: &a::End) -> String { if e.kind == "blunt" { "blunt".into() } else { format!("{}\u{2019} {}", e.kind, e.seq) } }

fn frag_rows(frags: &[a::Fragment], pick: Option<usize>) -> Vec<Vec<Cell>> {
    frags.iter().enumerate().map(|(k, f)| vec![Cell::radio(Some(k) == pick), Cell::t(format!("{} bp", kit::num(f.top.len() as f64))), Cell::mono(end_text(&a::end_info(f, true))), Cell::mono(end_text(&a::end_info(f, false)))]).collect()
}
const FRAG_HEAD: [&str; 4] = ["Use", "Length", "Left end", "Right end"];
fn head(h: &[&str]) -> Vec<String> { h.iter().map(|s| s.to_string()).collect() }

/// The enzymes in a text, and the words that are not enzymes.
pub fn enz_names(text: &str) -> (Vec<String>, Vec<String>) { kit::enzyme_names(text) }

impl CloningView {
    // ------------------------------------------------------------ sources
    pub fn everything(&self, tabs: &[Src]) -> Vec<Src> { tabs.iter().cloned().chain(self.files.iter().cloned()).collect() }
    fn find<'a>(all: &'a [Src], id: &str) -> Option<&'a Src> { all.iter().find(|s| s.id == id) }
    fn valid(all: &[Src], id: &str, fallback: usize) -> String {
        if Self::find(all, id).is_some() { return id.to_string(); }
        let dna: Vec<&Src> = all.iter().filter(|s| !s.protein()).collect();
        dna.get(fallback).or(dna.first()).map(|s| s.id.clone()).unwrap_or_default()
    }
    pub fn fix_defaults(&mut self, all: &[Src]) {
        self.vector = Self::valid(all, &self.vector, 0);
        for (k, i) in self.inserts.iter_mut().enumerate() { i.tab = Self::valid(all, &i.tab, 1 + k); }
        for (i, p) in self.gg_parts.iter_mut().enumerate() { p.tab = Self::valid(all, &p.tab, i); }
        for (i, p) in self.pieces.iter_mut().enumerate() { p.tab = Self::valid(all, &p.tab, i); }
        self.e_vector = Self::valid(all, &self.e_vector, 0);
        self.e_insert = Self::valid(all, &self.e_insert, 1);
        if enzymes::by_name(&self.gg_enzyme).is_none_or(|e| !enzymes::is_type_iis(e)) { self.gg_enzyme = "BsaI".into(); }
    }
    /// Files picked with "Add files…" (or dropped): every sequence in them becomes a source, as `addFiles` does.
    pub fn add_files(&mut self, files: &[(String, Vec<u8>)]) -> usize {
        let mut added = 0;
        for (name, bytes) in files {
            match clonebio_core::formats::parse(name, bytes, None) {
                Ok(r) => for d in r.docs.into_iter().filter(|d| !d.seq.is_empty()) {
                    let id = format!("f{}", self.files.len() + 1);
                    self.files.push(Src { id, name: if d.name.is_empty() { name.clone() } else { d.name.clone() }, doc: d, file: true });
                    added += 1;
                },
                Err(e) => self.status = format!("{name}: {e}"),
            }
        }
        added
    }
    pub fn set_method(&mut self, id: &str) { if METHODS.iter().any(|m| m.0 == id) || crate::views::design::wizard::is_design(id) { self.method = id.into(); self.result = None; } }
    /// `usePreset`: sequences and enzymes already chosen (files are added for sequences that are not open).
    pub fn use_preset(&mut self, all: &[Src], vector: Option<(Doc, Vec<String>)>, insert: Option<(Doc, Vec<String>)>) {
        let mut all = all.to_vec();
        let mut take = |d: &Doc, files: &mut Vec<Src>| -> String {
            if let Some(h) = all.iter().find(|s| s.doc.seq == d.seq) { return h.id.clone(); }
            let id = format!("f{}", files.len() + 1);
            let s = Src { id: id.clone(), name: d.name.clone(), doc: d.clone(), file: true };
            files.push(s.clone()); all.push(s); id
        };
        self.method = "restriction".into(); self.result = None;
        if let Some((d, e)) = vector { let mut f = std::mem::take(&mut self.files); self.vector = take(&d, &mut f); self.files = f; self.v_enz = e.join(" "); }
        if let Some((d, e)) = insert { let mut f = std::mem::take(&mut self.files); let id = take(&d, &mut f); self.files = f; self.inserts[0].tab = id; self.inserts[0].enz = e.join(" "); }
    }
    fn avoid_names(&self, extra: &[String]) -> Vec<String> {
        let mut v = enz_names(&self.avoid).0;
        for e in extra { if !v.contains(e) { v.push(e.clone()); } }
        v
    }
    /// A protein turned into DNA (`derive`): the document, with notes about what was done.
    pub fn derive(&self, src: &Src, wrap: Option<&dyn Fn(&str) -> Result<(String, Vec<String>), String>>, avoid: &[String], notes: &mut Vec<String>) -> Option<Src> {
        let opts = codon::BackOpts { table: Some(self.host.clone()), mode: Some(self.mode.clone()), seed: Some(kit::parse_f(&self.seed).unwrap_or(1.0)), avoid: self.avoid_names(avoid), stop: Some(true), ..Default::default() };
        let r = match codon::back_translate(&src.doc.seq, &opts) { Ok(r) => r, Err(e) => { notes.push(format!("{}: {e}", src.name)); return None } };
        let (dna, warns) = match wrap { Some(w) => match w(&r.dna) { Ok(x) => x, Err(e) => { notes.push(format!("{}: {e}", src.name)); return None } }, None => (r.dna.clone(), vec![]) };
        let tname = codon::table(&self.host).map(|t| t.name.clone()).unwrap_or_default();
        let short: Vec<&str> = tname.split(' ').take(2).collect();
        let at = dna.find(&r.dna).unwrap_or(0);
        let name = format!("{} ({} codons)", src.name, short.join(" "));
        let d = json!({ "name": name, "molecule": "DNA", "circular": false, "seq": dna, "primers": [], "meta": {}, "features": [{ "id": 1, "type": "CDS", "name": src.name, "strand": 1, "locations": [{ "from": at, "to": at + r.dna.len(), "strand": 1 }], "qualifiers": {} }] });
        notes.push(format!("{}: protein turned into {} bp of DNA for {} (codon adaptation {:.2}, GC {:.1}%{}).", src.name, kit::num(r.dna.len() as f64), tname, r.cai, r.gc, if r.changed > 0 { format!(", {} codon{} changed to avoid sites", r.changed, if r.changed == 1 { "" } else { "s" }) } else { String::new() }));
        for x in &r.remaining { notes.push(format!("{}: could not avoid a {} site at {}.", src.name, x.enzyme, x.from + 1)); }
        for w in warns { notes.push(format!("{}: {w}", src.name)); }
        Some(Src { id: src.id.clone(), name, doc: kit::from_value(d)?, file: false })
    }
    fn by_tab(&self, all: &[Src], id: &str, wrap: Option<&dyn Fn(&str) -> Result<(String, Vec<String>), String>>, avoid: &[String], notes: &mut Vec<String>) -> Option<Src> {
        let raw = Self::find(all, id)?;
        if raw.protein() { self.derive(raw, wrap, avoid, notes) } else { Some(raw.clone()) }
    }
    fn meth_warnings(&self, doc: &Doc, names: &[String], label: &str) -> Vec<String> {
        let marks = methylation::methylated(&doc.seq, doc.circular);
        let mut out = vec![];
        for nm in names {
            let Some(e) = enzymes::by_name(nm) else { continue };
            let sites = enzymes::find_sites(&doc.seq, doc.circular, e);
            let mut kinds: Vec<&str> = vec![]; let mut n = 0;
            for s in &sites { let b = methylation::blocked(doc.seq.len(), s, nm, self.meth, &marks); if !b.is_empty() { n += 1; for k in b { if !kinds.contains(&k) { kinds.push(k); } } } }
            if n > 0 { out.push(format!("{nm} is blocked by {} methylation at {n} site{} in {label} if that DNA came from a dam+ / dcm+ strain.", kinds.join("/"), if n == 1 { "" } else { "s" })); }
        }
        out
    }
    #[allow(dead_code)] // not called today; kept as part of the module's helper set
    fn product_blocks(out: &mut Outcome, list: Vec<(Option<Doc>, String, usize, Vec<String>, Option<String>)>) { let n = list.len(); Self::product_blocks_d(out, list, vec![None; n]) }
    /// `diagramDoc`: the product as a ring of pastel pieces, one per fragment, with a marked joint between each pair.
    fn diagram(ring: &a::Ring, name: &str, seq: &str, restriction: bool, inserts: usize) -> Option<(Doc, Vec<figs::Site>)> {
        if ring.frags.is_empty() { return None; }
        let n = seq.len() as i64;
        let (mut at, mut features, mut sites) = (0i64, vec![], vec![]);
        for (k, f) in ring.frags.iter().enumerate() {
            let o = ring.order.get(k)?;
            let len = f.top.len() as i64;
            let label = if restriction { if o.index == 0 { "Vector backbone".to_string() } else if inserts > 1 { format!("Insert {}", o.index) } else { "Insert".to_string() } } else if o.index == 0 { "Vector".to_string() } else { format!("Part {}", o.index) };
            features.push(json!({ "id": k + 1, "type": "misc_feature", "name": format!("{label}{}", if o.flipped { " (turned round)" } else { "" }), "strand": 0, "color": figs::PASTEL[o.index % 6], "locations": [{ "from": at, "to": at + len, "strand": 0 }], "qualifiers": {} }));
            at += len;
            if let Some(j) = ring.junctions.get(k) { sites.push((if j.kind == "blunt" { "blunt joint".to_string() } else { format!("{} joint", j.overhang) }, at % n.max(1), 1usize)); }
        }
        let doc: Doc = serde_json::from_value(json!({ "name": name, "molecule": "DNA", "circular": true, "seq": seq, "features": features, "primers": [], "meta": {} })).ok()?;
        Some((doc, sites))
    }
    fn product_blocks_d(out: &mut Outcome, list: Vec<(Option<Doc>, String, usize, Vec<String>, Option<String>)>, diagrams: Vec<Option<(Doc, Vec<figs::Site>)>>) {
        if list.is_empty() { out.blocks.push(Block::None("No product forms.".into())); return; }
        for ((doc, name, len, notes, orient), dg) in list.into_iter().zip(diagrams) {
            let idx = out.products.len();
            if let Some(d) = doc { out.products.push(d); out.diagrams.push(dg); }
            out.blocks.push(Block::Product { title: format!("{} · {} bp · circular{}", name, kit::num(len as f64), orient.map(|o| format!(" · {o}")).unwrap_or_default()), notes, idx });
        }
    }
    fn risks(v: Value) -> Block { Block::Risks(diagnostic::assembly_risks(&v).into_iter().map(|r| (r.severity.to_string(), r.message)).collect()) }

    // ------------------------------------------------------------ running
    /// `run(kind)`: `kind` is `"primers"` for the overlap primer design, anything else assembles.
    pub fn run(&mut self, all: &[Src], kind: &str) {
        self.result = Some(self.compute(all, kind));
    }
    pub fn compute(&mut self, all: &[Src], kind: &str) -> Outcome {
        let mut out = Outcome::default();
        let mut derived: Vec<String> = vec![];
        match self.method.as_str() {
            "restriction" => self.run_restriction(all, &mut out, &mut derived),
            "golden" => self.run_golden(all, &mut out, &mut derived),
            m if crate::views::design::wizard::is_design(m) => out = self.design.compute(m, all),
            "overlap" => self.run_overlap(all, kind == "primers", &mut out, &mut derived),
            "ends" => self.run_ends(all, &mut out, &mut derived),
            "gateway" => out = self.gateway.compute(all),
            _ => {}
        }
        out
    }
    fn run_restriction(&mut self, all: &[Src], out: &mut Outcome, derived: &mut Vec<String>) {
        let ve = enz_names(&self.v_enz);
        let ies: Vec<(Vec<String>, Vec<String>)> = self.inserts.iter().map(|i| enz_names(&i.enz)).collect();
        let n = self.inserts.len();
        let Some(v) = self.by_tab(all, &self.vector, None, &[], derived) else { out.blocks.push(Block::None(format!("Choose a vector and {}.", if n > 1 { "every insert" } else { "an insert" }))); return };
        let mut ins: Vec<Src> = vec![];
        for (k, i) in self.inserts.iter().enumerate() {
            let names = ies[k].0.clone();
            let wrap = |cds: &str| c::restriction_insert(&c::InsertSpec { enzymes: names.clone(), cds: cds.to_string(), clamp: None }).map(|m| (m.dna, m.warnings));
            let got = self.by_tab(all, &i.tab, if names.is_empty() { None } else { Some(&wrap) }, &names, derived);
            match got { Some(s) => ins.push(s), None => { out.blocks.push(Block::None(format!("Choose a vector and {}.", if n > 1 { "every insert" } else { "an insert" }))); return } }
        }
        let bad: Vec<String> = ve.1.iter().chain(ies.iter().flat_map(|x| x.1.iter())).cloned().collect();
        let mut problems: Vec<String> = vec![];
        if !bad.is_empty() { problems.push(format!("Not an enzyme: {}", bad.join(", "))); }
        if ve.0.is_empty() { problems.push("Enter at least one enzyme for the vector.".into()); }
        for (k, ie) in ies.iter().enumerate() { if ie.0.is_empty() { problems.push(format!("Enter at least one enzyme for {}.", if n > 1 { format!("insert {}", k + 1) } else { "the insert".into() })); } }
        if !problems.is_empty() { out.blocks.push(Block::Notes(problems)); return; }
        let mut docs = vec![adoc(&v.doc)];
        docs.extend(ins.iter().map(|x| adoc(&x.doc)));
        let side = |doc: usize, e: &[String], pick: Option<usize>, name: &str| c::Side { doc, enzymes: e.to_vec(), pick, name: Some(name.to_string()) };
        let spec = if n == 1 { c::CloneSpec { vector: side(0, &ve.0, self.v_pick, &v.name), insert: Some(side(1, &ies[0].0, self.inserts[0].pick, &ins[0].name)), inserts: None } }
            else { c::CloneSpec { vector: side(0, &ve.0, self.v_pick, &v.name), insert: None, inserts: Some(ins.iter().enumerate().map(|(k, x)| side(k + 1, &ies[k].0, self.inserts[k].pick, &x.name)).collect()) } };
        let r = match c::restriction_clone(&docs, &spec) { Ok(r) => r, Err(e) => { out.blocks.push(Block::None(e)); return } };
        self.v_pick = r.vector_pick;
        if n == 1 { self.inserts[0].pick = r.insert_pick; } else if let Some(sets) = &r.insert_sets { for (k, s) in sets.iter().enumerate() { if k < n { self.inserts[k].pick = s.pick; } } }
        let mut notes = derived.clone();
        notes.extend(r.notes.iter().cloned());
        notes.extend(self.meth_warnings(&v.doc, &ve.0, &v.name));
        for (k, x) in ins.iter().enumerate() { notes.extend(self.meth_warnings(&x.doc, &ies[k].0, &x.name)); }
        if !notes.is_empty() { out.blocks.push(Block::Notes(notes)); }
        if let Some(j) = &r.junctions { if !j.is_empty() { out.blocks.push(Block::H3("Joints".into())); out.blocks.push(Block::Joints(j.iter().enumerate().map(|(i, j)| (j.ok, format!("{} Joint {} · {}", if j.ok { "✓" } else { "×" }, i + 1, j.label), j.text.clone())).collect())); } }
        {
            // `stripsHtml`: the sequences being cut, the kept piece in colour
            let strip = |name: String, frags: &[a::Fragment], pick: Option<usize>, k: usize| -> Option<(String, fragment_strip::Spec)> {
                let o0 = frags.first()?.origin.as_ref()?;
                let d = docs.get(o0.doc)?;
                let pieces = frags.iter().enumerate().filter_map(|(i, f)| { let o = f.origin.as_ref()?; Some(fragment_strip::Piece { from: o.from, to: o.to, used: Some(i) == pick, left: o.left.clone().flatten().unwrap_or_default(), right: o.right.clone().flatten().unwrap_or_default() }) }).collect();
                Some((name.clone(), fragment_strip::Spec { name, length: d.seq.len() as i64, circular: d.circular, pieces, color: figs::hex(figs::PASTEL[k % 6]) }))
            };
            let mut items = vec![strip(v.name.clone(), &r.vector_fragments, r.vector_pick, 0)];
            if n == 1 { items.push(strip(ins[0].name.clone(), &r.insert_fragments, r.insert_pick, 1)); }
            else if let Some(sets) = &r.insert_sets { for (k, s) in sets.iter().enumerate() { items.push(strip(format!("Insert {}: {}", k + 1, ins[k].name), &s.fragments, s.pick, k + 1)); } }
            let items: Vec<_> = items.into_iter().flatten().collect();
            if !items.is_empty() { out.blocks.push(Block::H3("Cutting".into())); out.blocks.push(Block::Strips(items)); }
        }
        if !r.vector_fragments.is_empty() { out.blocks.push(Block::H3("Vector pieces".into())); out.blocks.push(Block::Table { headers: head(&FRAG_HEAD), rows: frag_rows(&r.vector_fragments, r.vector_pick), pick: Some(0) }); }
        if n == 1 { if !r.insert_fragments.is_empty() { out.blocks.push(Block::H3("Insert pieces".into())); out.blocks.push(Block::Table { headers: head(&FRAG_HEAD), rows: frag_rows(&r.insert_fragments, r.insert_pick), pick: Some(1) }); } }
        else if let Some(sets) = &r.insert_sets { for (k, s) in sets.iter().enumerate() { if !s.fragments.is_empty() { out.blocks.push(Block::H3(format!("Insert {} pieces", k + 1))); out.blocks.push(Block::Table { headers: head(&FRAG_HEAD), rows: frag_rows(&s.fragments, s.pick), pick: Some(k + 1) }); } } }
        {
            let pk = |p: Option<usize>| p.map_or(Value::Null, |k| json!(k));
            let mut inputs = vec![("vector".to_string(), v.doc.clone())];
            let mut inserts = vec![];
            for (k, x) in ins.iter().enumerate() {
                inputs.push((if n == 1 { "insert".to_string() } else { format!("insert {}", k + 1) }, x.doc.clone()));
                let pick = if n == 1 { r.insert_pick } else { r.insert_sets.as_ref().and_then(|s| s.get(k)).and_then(|s| s.pick) };
                inserts.push(json!({ "input": k + 1, "enzymes": ies[k].0, "pick": pk(pick) }));
            }
            out.spec = Some(RunSpec { method: "restriction", inputs, settings: json!({ "vector": { "input": 0, "enzymes": ve.0, "pick": pk(r.vector_pick) }, "inserts": inserts }), tab: v.id.clone() });
        }
        out.blocks.push(Block::H3("Products".into()));
        let dg: Vec<_> = r.products.iter().map(|p| Self::diagram(&p.ring, &p.doc.name, &p.seq, true, n)).collect();
        Self::product_blocks_d(out, r.products.iter().map(|p| (fdoc(&p.doc), p.doc.name.clone(), p.seq.len(), p.notes.clone(), p.orientation_text.clone().or_else(|| if p.orientation.is_empty() { None } else { Some(format!("insert {}", p.orientation)) }))).collect(), dg);
    }
    fn run_golden(&mut self, all: &[Src], out: &mut Outcome, derived: &mut Vec<String>) {
        let (names, _) = enz_names(&self.gg_enzyme);
        if names.is_empty() { out.blocks.push(Block::Notes(vec!["Choose a Type IIS enzyme such as BsaI, BsmBI, BbsI or SapI.".into()])); return; }
        let mut docs: Vec<a::Doc> = vec![]; let mut specs: Vec<c::GgPartSpec> = vec![];
        let mut used: Vec<Src> = vec![];
        for (i, p) in self.gg_parts.iter().enumerate() {
            let enzyme = if p.enzyme.is_empty() { names[0].clone() } else { p.enzyme.clone() };
            let wrap = |cds: &str| c::golden_gate_part(&c::PartSpec { enzyme: enzyme.clone(), cds: cds.to_string(), left: Some(p.left.clone()), right: Some(p.right.clone()), clamp: None }).map(|m| (m.dna, m.warnings));
            let mut avoid = names.clone(); if !p.enzyme.is_empty() { avoid.push(p.enzyme.clone()); }
            let Some(d) = self.by_tab(all, &p.tab, if i == 0 { None } else { Some(&wrap) }, &avoid, derived) else { continue };
            specs.push(c::GgPartSpec { doc: docs.len(), name: Some(d.name.clone()), pick: None, enzyme: if p.enzyme.is_empty() { None } else { Some(p.enzyme.clone()) } });
            docs.push(adoc(&d.doc));
            used.push(d);
        }
        if specs.len() < 2 { out.blocks.push(Block::Notes(vec!["Choose a vector and at least one part.".into()])); return; }
        let r = match c::golden_gate(&docs, &c::GgSpec { enzyme: names[0].clone(), parts: specs.clone() }) { Ok(r) => r, Err(e) => { out.blocks.push(Block::None(e)); return } };
        let mut notes = derived.clone(); notes.extend(r.errors.iter().cloned()); notes.extend(r.notes.iter().cloned());
        if !notes.is_empty() { out.blocks.push(Block::Notes(notes)); }
        if let Some(f) = &r.fidelity { if !f.junctions.is_empty() {
            let weak = f.weakest.as_ref().map(|w| format!(" (weakest overhang {}, {:.0}%)", w.overhang, 100.0 * w.fidelity)).unwrap_or_default();
            out.blocks.push(Block::Bold(format!("Overhang fidelity: about {:.0}%", 100.0 * f.fidelity), format!("{weak}. {}", f.basis_text)));
        } }
        if !r.parts.is_empty() {
            out.blocks.push(Block::H3("Pieces used".into()));
            let rows = r.parts.iter().enumerate().map(|(i, p)| {
                let e = |side: &str| -> Cell { match r.ends.iter().find(|x| x.part == i && x.side == side) { None => Cell::t(""), Some(x) if x.kind == "blunt" => Cell::t("blunt"), Some(x) => Cell::mono(format!("{}{}", x.seq, if x.partners.is_empty() { "  no match" } else { "" })) } };
                vec![Cell::t(if i == 0 { "Vector".to_string() } else { format!("Part {i}") }), Cell::t(p.name.clone()), Cell::t(p.sites.map(|s| format!("{s} site{}", if s == 1 { "" } else { "s" })).unwrap_or_default()),
                    Cell::t(match p.pick { Some(k) => format!("{} bp", kit::num(p.fragments[k].top.len() as f64)), None => p.problem.clone() }), e("left"), e("right")]
            }).collect();
            out.blocks.push(Block::Table { headers: head(&["", "Sequence", "Cuts", "Piece kept", "Left overhang", "Right overhang"]), rows, pick: None });
        }
        out.spec = Some(RunSpec { method: "golden", inputs: used.iter().enumerate().map(|(k, d)| (if k == 0 { "vector".to_string() } else { format!("part {k}") }, d.doc.clone())).collect(),
            settings: json!({ "enzyme": names[0], "parts": specs.iter().enumerate().map(|(k, sp)| json!({ "input": k, "pick": r.parts.get(k).and_then(|x| x.pick).or(sp.pick).map_or(Value::Null, |x| json!(x)), "enzyme": sp.enzyme })).collect::<Vec<_>>() }),
            tab: used[0].id.clone() });
        out.blocks.push(Block::H3("Products".into()));
        let dg: Vec<_> = r.products.iter().map(|p| Self::diagram(&p.ring, &p.doc.name, &p.seq, false, 0)).collect();
        Self::product_blocks_d(out, r.products.iter().map(|p| (fdoc(&p.doc), p.doc.name.clone(), p.seq.len(), vec![], None)).collect(), dg);
        out.blocks.push(Self::risks(json!({ "method": "golden", "enzyme": names[0], "product": r.products.first().map(|p| json!({ "seq": p.seq, "circular": true })), "parts": [] })));
    }
    fn run_overlap(&mut self, all: &[Src], primers: bool, out: &mut Outcome, derived: &mut Vec<String>) {
        struct P { doc: Doc, from: i64, to: i64, flip: bool, mode: String, ring: bool, name: String }
        let mut dnotes: Vec<String> = vec![];
        let mut pieces: Vec<Option<P>> = vec![];
        for (i, p) in self.pieces.iter().enumerate() {
            let Some(d) = self.by_tab(all, &p.tab, None, &[], derived) else { pieces.push(None); continue };
            if p.mode == "digest" {
                let e = enz_names(&p.enzymes);
                if e.0.is_empty() || !e.1.is_empty() { dnotes.push(format!("Piece {}: choose the enzymes to cut with.", i + 1)); pieces.push(None); continue; }
                let r = digest::digest(&d.doc.seq, d.doc.circular, &e.0, digest::DigestOpts::default());
                let frags: Vec<&digest::Fragment> = r.fragments.iter().filter(|f| f.uncut != Some(true)).collect();
                if frags.is_empty() { dnotes.push(format!("Piece {}: {} does not cut {}.", i + 1, e.0.join(" + "), d.name)); pieces.push(None); continue; }
                let big = frags.iter().fold(frags[0], |b, f| if f.length > b.length { f } else { b });
                if frags.len() > 1 { dnotes.push(format!("Piece {}: {} fragments result from the digest; the largest ({} bp) is used.", i + 1, frags.len(), kit::num(big.length as f64))); }
                pieces.push(Some(P { doc: d.doc.clone(), from: big.from, to: big.to, flip: p.flip, mode: "fixed".into(), ring: true, name: format!("{} ({} fragment)", d.name, e.0.join(" + ")) }));
                continue;
            }
            let n = d.doc.seq.len() as i64;
            let from = if p.from.is_empty() { 0 } else { (kit::parse_f(&p.from).unwrap_or(1.0) as i64 - 1).max(0) };
            let to = if p.to.is_empty() { n } else { (kit::parse_f(&p.to).unwrap_or(n as f64) as i64).min(n) };
            let name = format!("{}{}", d.name, if !p.from.is_empty() || !p.to.is_empty() { format!(" {}..{}", from + 1, to) } else { String::new() });
            pieces.push(Some(P { doc: d.doc.clone(), from, to, flip: p.flip, mode: p.mode.clone(), ring: false, name }));
        }
        if !dnotes.is_empty() && pieces.iter().any(|p| p.is_none()) { out.blocks.push(Block::Notes(dnotes)); return; }
        if pieces.iter().any(|p| p.as_ref().is_none_or(|p| !(p.ring || p.to > p.from))) { out.blocks.push(Block::Notes(vec!["Check the piece ranges: each needs a start before its end.".into()])); return; }
        let pieces: Vec<P> = pieces.into_iter().flatten().collect();
        let docs: Vec<a::Doc> = pieces.iter().map(|p| adoc(&p.doc)).collect();
        let overlap_n = kit::parse_f(&self.overlap).unwrap_or(30.0) as i64;
        if primers {
            let ps: Vec<c::OverlapPiece> = pieces.iter().enumerate().map(|(k, p)| c::OverlapPiece { doc: k, from: p.from, to: p.to, flip: p.flip, mode: p.mode.clone(), name: Some(p.name.clone()) }).collect();
            let r = c::design_overlap_primers(&docs, &ps, &c::PrimerOpts { overlap: overlap_n, conditions: Some(self.conditions.clone()), ..Default::default() });
            let mut notes = derived.clone(); notes.extend(dnotes); notes.extend(r.notes.iter().cloned());
            if !notes.is_empty() { out.blocks.push(Block::Notes(notes)); }
            out.blocks.push(Block::H3("Primers".into()));
            let mut rows = vec![];
            for p in &r.pieces {
                match (&p.fwd, &p.rev) {
                    (Some(f), Some(rv)) => for x in [f, rv] { rows.push(vec![Cell::t(p.name.clone()), Cell::t(x.name.clone()), Cell::mono(x.seq.clone()), Cell::accent(x.tail.clone()), Cell::mono(x.binding.clone()), Cell::t(if x.tm.is_finite() { format!("{:.1} °C", x.tm) } else { String::new() })]); },
                    _ => rows.push(vec![Cell::t(p.name.clone()), Cell::t(if p.mode == "fixed" { "used as it is, no primers" } else { "no primers could be made" }), Cell::t(""), Cell::t(""), Cell::t(""), Cell::t("")]),
                }
            }
            out.blocks.push(Block::Table { headers: head(&["Piece", "Primer", "Sequence (5′ → 3′)", "Tail", "Binds", "Tm (pairing part)"]), rows, pick: None });
            out.blocks.push(Block::Plain(thermo::describe_conditions(&self.conditions, None, Some("binding")).footer));
            out.blocks.push(Block::H3("Joints".into()));
            let rows = r.junctions.iter().map(|j| vec![Cell::t(format!("{} → {}", j.between[0] + 1, j.between[1] + 1)), Cell::mono(format!("{}{}", j.overlap, if j.note.is_empty() { String::new() } else { format!("  {}", j.note) })), Cell::t(if j.tm.is_finite() { format!("{:.1} °C", j.tm) } else { String::new() })]).collect();
            out.blocks.push(Block::Table { headers: head(&["Between", "Shared overlap", "Tm (shared overlap)"]), rows, pick: None });
            out.blocks.push(Block::Plain(thermo::describe_conditions(&self.conditions, None, Some("overlap")).footer));
            if !self.preset.is_empty() {
                let sq: Vec<od::PieceIn> = pieces.iter().map(|p| {
                    let x = if p.ring { ring_slice(&p.doc.seq, p.from, p.to) } else { p.doc.seq[p.from as usize..p.to as usize].to_string() };
                    od::PieceIn { name: Some(p.name.clone()), mode: Some(p.mode.clone()), seq: if p.flip { clonebio_core::dna::reverse_complement(&x) } else { x } }
                }).collect();
                if let Ok(plan) = od::plan_assembly(&sq, &od::PresetRef::Id(&self.preset), &od::PlanOpts { linear: false, conditions: self.conditions.clone() }) {
                    out.blocks.push(Block::H3(format!("Optimised overlaps · {}", plan.preset.label.clone().unwrap_or_default())));
                    if !plan.notes.is_empty() { out.blocks.push(Block::Notes(plan.notes.clone())); }
                    let rows = plan.junctions.iter().map(|j| { let b = format!("{} → {}", j.between[0] + 1, j.between[1] + 1); match &j.error { Some(e) => vec![Cell::t(b), Cell::t(e.clone()), Cell::t(""), Cell::t(""), Cell::t(""), Cell::t("")], None => vec![Cell::t(b), Cell::mono(j.overlap.clone().unwrap_or_default()), Cell::t(j.length.unwrap_or(0).to_string()), Cell::t(format!("{} + {}", j.a.unwrap_or(0), j.b.unwrap_or(0))), Cell::t(format!("{:.1} °C", j.tm.unwrap_or(0.0))), Cell::t(j.notes.clone().unwrap_or_default().join("; "))] } }).collect();
                    out.blocks.push(Block::Table { headers: head(&["Between", "Overlap", "Length", "From each side", "Tm (pairing part)", "Notes"]), rows, pick: None });
                    out.blocks.push(Block::H3("Primers with the optimised tails".into()));
                    let mut rows = vec![];
                    for p in &plan.pieces { match (&p.fwd, &p.rev) { (Some(f), Some(rv)) => for x in [f, rv] { rows.push(vec![Cell::t(p.name.clone()), Cell::t(x.name.clone()), Cell::mono(x.seq.clone()), Cell::accent(x.tail.clone()), Cell::mono(x.binding.clone()), Cell::t(format!("{:.1} °C", x.tm))]); }, _ => rows.push(vec![Cell::t(p.name.clone()), Cell::t("used as it is, no primers"), Cell::t(""), Cell::t(""), Cell::t(""), Cell::t("")]) } }
                    out.blocks.push(Block::Table { headers: head(&["Piece", "Primer", "Sequence (5′ → 3′)", "Tail", "Binds", "Tm (pairing part)"]), rows, pick: None });
                    out.blocks.push(Self::risks(json!({ "method": "overlap", "overlaps": plan.junctions.iter().map(|j| json!({ "overlap": j.overlap, "tm": j.tm, "error": j.error })).collect::<Vec<_>>(), "parts": sq.iter().map(|x| json!({ "name": x.name, "seq": x.seq, "pcr": x.mode.as_deref() == Some("pcr") })).collect::<Vec<_>>() })));
                }
            }
        } else {
            let frags: Vec<a::Fragment> = pieces.iter().enumerate().map(|(k, p)| { let f = a::blunt_fragment(k, &docs[k], p.from, p.to, Some(&p.name)); if p.flip { a::flip(&f) } else { f } }).collect();
            let min = kit::parse_f(&self.min_overlap).unwrap_or(15.0) as i64;
            let rings = c::overlap_assemble(&frags, &c::OverlapOpts { min_overlap: min, limit: 200, budget: 300000 });
            let mut notes = derived.clone(); notes.extend(dnotes);
            if !notes.is_empty() { out.blocks.push(Block::Notes(notes)); }
            if rings.is_empty() { out.blocks.push(Block::Notes(vec![format!("These pieces do not form a ring: each needs an end of at least {min} bases matching the start of the next. Use Design primers to add the overlaps.")])); }
            out.spec = Some(RunSpec { method: "overlap-assemble", inputs: pieces.iter().enumerate().map(|(k, p)| (format!("piece {}", k + 1), p.doc.clone())).collect(),
                settings: json!({ "minOverlap": min, "pieces": pieces.iter().enumerate().map(|(k, p)| json!({ "input": k, "from": p.from, "to": p.to, "flip": p.flip, "name": p.name })).collect::<Vec<_>>() }),
                tab: self.pieces.first().map(|p| p.tab.clone()).unwrap_or_default() });
            out.blocks.push(Block::H3("Products".into()));
            let mut dg = vec![];
            let list = rings.iter().enumerate().map(|(i, r)| {
                let ring = a::Ring { order: r.order.clone(), frags: r.frags.clone(), seq: r.seq.clone(), junctions: vec![] };
                let d = a::build_doc(&ring, Some(&format!("Overlap assembly{}", if rings.len() > 1 { format!(" {}", i + 1) } else { String::new() })), &docs);
                dg.push(Self::diagram(&ring, &d.name, &r.seq, false, 0));
                (fdoc(&d), d.name.clone(), r.seq.len(), vec![format!("Overlaps (bases): {}", r.overlaps.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "))], None)
            }).collect();
            Self::product_blocks_d(out, list, dg);
            if let Some(r) = rings.first() { out.blocks.push(Self::risks(json!({ "method": "overlap", "product": { "seq": r.seq, "circular": true } }))); }
        }
    }
    fn run_ends(&mut self, all: &[Src], out: &mut Outcome, derived: &mut Vec<String>) {
        let v = self.by_tab(all, &self.e_vector, None, &[], derived);
        let ins = self.by_tab(all, &self.e_insert, None, &[], derived);
        let (Some(v), Some(ins)) = (v, ins) else { out.blocks.push(Block::None("Choose a vector and an insert.".into())); return };
        let n = v.doc.seq.len() as i64;
        let mut pos = (kit::parse_f(&self.e_pos).unwrap_or(0.0) as i64).clamp(0, n);
        let mut rem = (kit::parse_f(&self.e_remove).unwrap_or(0.0) as i64).clamp(0, (n - 1).max(0));
        let mut end_notes: Vec<String> = vec![];
        let (names, _) = enz_names(&self.e_enzyme);
        if !names.is_empty() {
            let r0 = digest::digest(&v.doc.seq, v.doc.circular, &names, digest::DigestOpts::default());
            if r0.cuts.len() != 1 { out.blocks.push(Block::Notes(vec![format!("Opening the vector needs an enzyme that cuts it exactly once; {} cuts {} times.", names.join(" + "), r0.cuts.len())])); return; }
            pos = r0.cuts[0].pos % n; rem = 0;
            if r0.fragments.first().and_then(|f| f.left_end.as_ref()).is_some_and(|e| e.kind != "blunt") { end_notes.push(format!("{} leaves sticky ends; the vector is opened at its cut site and treated as {}-ended. Choose a blunt cutter for a true blunt-end clone.", names.join(" + "), if self.e_mode == "blunt" { "blunt" } else { "TA" })); }
        }
        let docs = vec![adoc(&v.doc), adoc(&ins.doc)];
        let r = c::end_clone(&docs, &c::EndSpec { vector: c::OpenVector { doc: 0, from: pos, to: (pos + rem) % n.max(1) }, insert: c::Whole { doc: 1 }, mode: Some(self.e_mode.clone()) });
        let mut notes = derived.clone(); notes.extend(end_notes); notes.extend(r.notes.iter().cloned());
        if !notes.is_empty() { out.blocks.push(Block::Notes(notes)); }
        out.spec = Some(RunSpec { method: "ends", inputs: vec![("vector".into(), v.doc.clone()), ("insert".into(), ins.doc.clone())],
            settings: json!({ "vector": { "input": 0, "from": pos, "to": (pos + rem) % n.max(1) }, "insert": { "input": 1 }, "mode": self.e_mode }), tab: v.id.clone() });
        out.blocks.push(Block::H3("Products".into()));
        let dg: Vec<_> = r.products.iter().map(|p| Self::diagram(&p.ring, &p.doc.name, &p.seq, false, 0)).collect();
        Self::product_blocks_d(out, r.products.iter().map(|p| (fdoc(&p.doc), p.doc.name.clone(), p.seq.len(), vec![], Some(format!("insert {}", p.orientation)))).collect(), dg);
    }

    // ------------------------------------------------------------ ui
    fn seq_select(&self, ui: &mut Ui, id: impl std::hash::Hash, value: &mut String, all: &[Src], no_protein: bool) -> bool {
        let mut o: Vec<(String, String)> = all.iter().filter(|s| !s.protein()).map(|s| (s.id.clone(), format!("{} · {} bp {}", s.name, kit::num(s.doc.seq.len() as f64), if s.doc.circular { "(circular)" } else { "(linear)" }))).collect();
        if !no_protein { o.extend(all.iter().filter(|s| s.protein()).map(|s| (s.id.clone(), format!("{} · {} aa", s.name, kit::num(s.doc.seq.len() as f64))))); }
        if o.is_empty() { o.push((String::new(), "(no sequences open)".into())); }
        kit::select(ui, id, value, &o)
    }
    /// `.cl-picker`: the map of the chosen sequence with the sites of the enzymes typed below it (none for a protein).
    fn picker(ui: &mut Ui, id: impl std::hash::Hash + Copy, all: &[Src], tab: &str, enz: &str) {
        let Some(s) = Self::find(all, tab) else { return };
        if s.protein() { return; }
        let names = enz_names(enz).0;
        let key = ui.id().with(id).with("sites");
        let sites: std::sync::Arc<(String, Vec<figs::Site>)> = match ui.ctx().data(|d| d.get_temp::<std::sync::Arc<(String, Vec<figs::Site>)>>(key)) {
            Some(c) if c.0 == format!("{}|{}|{}", s.id, s.doc.seq.len(), names.join(" ")) => c,
            _ => {
                let sp = crate::views::workbench::site_picker::SitePicker::new(&s.doc, &names, Some(2));
                let list = sp.labelled().iter().map(|x| (x.enzyme.clone(), x.pos, x.count)).collect();
                let c = std::sync::Arc::new((format!("{}|{}|{}", s.id, s.doc.seq.len(), names.join(" ")), list));
                ui.ctx().data_mut(|d| d.insert_temp(key, c.clone()));
                c
            }
        };
        figs::map_box(ui, id, &s.doc, &sites.1);
    }
    fn is_protein(all: &[Src], id: &str) -> bool { Self::find(all, id).is_some_and(|s| s.protein()) }
    pub fn uses_protein(&self, all: &[Src]) -> bool {
        match self.method.as_str() {
            "restriction" => self.inserts.iter().any(|i| Self::is_protein(all, &i.tab)),
            "golden" => self.gg_parts.iter().enumerate().any(|(i, p)| i > 0 && Self::is_protein(all, &p.tab)),
            "overlap" => self.pieces.iter().any(|p| Self::is_protein(all, &p.tab)),
            "ends" => Self::is_protein(all, &self.e_insert),
            _ => false,
        }
    }
    fn pane_box(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
        let p = pal(ui.ctx());
        kit::boxed(ui, p.bg, 12, egui::Margin::same(12), |ui| { ui.spacing_mut().item_spacing.y = 10.0; add(ui); });
    }
    fn form(&mut self, ui: &mut Ui, all: &[Src]) -> Option<&'static str> {
        let p = pal(ui.ctx());
        let mut run: Option<&'static str> = None;
        let none = !all.iter().any(|_| true);
        match self.method.as_str() {
            m if crate::views::design::wizard::is_design(m) => { run = self.design.form(ui, m, all); }
            "gateway" => { run = self.gateway.form(ui, all); }
            "ligation" => {
                kit::help(ui, "How much insert to add to a ligation for the molar ratio you want (1 bp of double-stranded DNA is taken as 650 g/mol).");
                ui.add_space(12.0);
                let mut l = self.lig.clone();
                kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0usize, 1, 2, 3], |ui, i| {
                    let lab = ["Vector length (bp)", "Vector amount (ng)", "Insert length (bp)", "Insert : vector molar ratio"][*i];
                    kit::labeled(ui, lab, |ui| { kit::text_field(ui, &mut l[*i], ""); });
                });
                self.lig = l;
                let f = |i: usize| kit::parse_f(&self.lig[i]).unwrap_or(f64::NAN);
                let r = c::ligation(f(0), f(1), f(2), f(3));
                ui.add_space(12.0);
                kit::product(ui, |ui| match r {
                    Some(r) => kit::runs(ui, &[(&format!("Insert needed: {} ng", if r.insert_ng < 10.0 { format!("{:.2}", r.insert_ng) } else { format!("{:.1}", r.insert_ng) }), true), (&format!(" ({:.3} pmol) with {:.3} pmol of vector.", r.insert_pmol, r.vector_pmol), false)], 14.0, p.ink, 21.0),
                    None => { kit::body(ui, "Enter all four numbers."); }
                });
            }
            "library" => self.library_form(ui),
            _ if none => { kit::para(ui, "Open the sequences you want to join (as tabs) and come back here.", theme::font(13.0), p.muted, 19.5); }
            "restriction" => {
                kit::help(ui, "Click up to two enzyme sites on each map (or type enzymes below), then find the products: each sequence is cut and the pieces whose ends match are joined. Add more inserts to join several pieces in one ligation: they go in between the vector's ends in the order shown (use the arrows to change it), each with its own enzymes. Dam/Dcm methylation is not applied to the cutting here; any enzyme that would be blocked is flagged in the result.");
                ui.add_space(8.0);
                let many = self.inserts.len() > 1;
                let n = self.inserts.len();
                let cols = if many { kit::cols_for(ui.available_width(), 300.0, 16.0).min(n + 1) } else { 2 };
                let mut ids: Vec<usize> = (0..=n).collect();
                let mut action: Option<(usize, i32)> = None;
                let mut reset = false;
                let mut vector = self.vector.clone(); let mut v_enz = self.v_enz.clone();
                let mut ins = self.inserts.clone();
                let min = (ui.available_width() - 16.0) / cols as f32;
                let mut role: Option<bool> = None;
                kit::grid_rows(ui, min.max(240.0), 16.0, 16.0, &mut ids, |ui, k| {
                    Self::pane_box(ui, |ui| {
                        // touching the vector or an insert moves the highlight in the step bar and the diagram to it (`focusRole`)
                        if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(ui.max_rect()) { role = Some(*k != 0); }
                        if *k == 0 {
                            kit::para(ui, "Vector", theme::semibold(12.5), p.muted, 18.0);
                            if self.seq_select(ui, "cl-vec", &mut vector, all, true) { reset = true; }
                            Self::picker(ui, ("cl-pk-v", 0), all, &vector, &v_enz);
                            if kit::enzyme_chips(ui, "cl-venz", &mut v_enz) { reset = true; }
                        } else {
                            let i = *k - 1;
                            ui.horizontal(|ui| {
                                kit::para(ui, &if many { format!("Insert {}", i + 1) } else { "Insert".to_string() }, theme::semibold(12.5), p.muted, 18.0);
                                if many { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    if i > 0 && Btn::new("×").small().show(ui).clicked() { action = Some((i, 2)); }
                                    if Btn::new("↓").small().enabled(i + 1 < n).show(ui).clicked() { action = Some((i, 1)); }
                                    if Btn::new("↑").small().enabled(i > 0).show(ui).clicked() { action = Some((i, -1)); }
                                }); }
                            });
                            let mut t = ins[i].tab.clone();
                            if self.seq_select(ui, ("cl-ins", i), &mut t, all, false) { ins[i].tab = t; reset = true; }
                            if Self::is_protein(all, &ins[i].tab) { kit::help(ui, "This protein is turned into DNA with the enzyme sites added at its ends."); }
                            Self::picker(ui, ("cl-pk-i", i), all, &ins[i].tab, &ins[i].enz);
                            if kit::enzyme_chips(ui, ("cl-ienz", i), &mut ins[i].enz) { reset = true; }
                        }
                    });
                });
                self.vector = vector; self.v_enz = v_enz; self.inserts = ins;
                if let Some(r) = role { self.focus_insert = r; }
                if let Some((i, d)) = action { match d { 2 => { self.inserts.remove(i); } d => { let j = (i as i32 + d) as usize; if j < self.inserts.len() { self.inserts.swap(i, j); } } } reset = true; }
                if reset { self.v_pick = None; for i in self.inserts.iter_mut() { i.pick = None; } }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if kit::btn_enabled(ui, "+ Add another insert", self.inserts.len() < 6) { self.inserts.push(Ins { tab: String::new(), enz: String::new(), pick: None }); self.v_pick = None; }
                    if kit::primary_btn(ui, "Find products") { run = Some("assemble"); }
                });
            }
            "golden" => {
                kit::help(ui, "Each sequence is cut with a Type IIS enzyme: the shared one below, or its own if you choose one for that row (for example when the vector needs a different enzyme from the parts). The piece that has lost every site is kept, and pieces join through their matching overhangs. The first sequence is the destination vector; the others are parts.");
                ui.add_space(12.0);
                kit::labeled(ui, "Enzyme", |ui| {
                    let mut o: Vec<(String, String)> = enzymelists::GG.iter().filter(|n| enzymes::by_name(n).is_some()).map(|n| (n.to_string(), n.to_string())).collect();
                    let mut rest: Vec<String> = enzymes::catalog().iter().filter(|e| enzymes::is_type_iis(e) && !enzymelists::GG.contains(&e.name.as_str())).map(|e| e.name.clone()).collect();
                    rest.sort(); o.extend(rest.into_iter().map(|n| (n.clone(), n)));
                    ui.allocate_ui(vec2(260.0, 32.0), |ui| { kit::select(ui, "cl-gg-enz", &mut self.gg_enzyme, &o); });
                });
                ui.add_space(10.0);
                let n = self.gg_parts.len();
                let mut del: Option<usize> = None;
                for i in 0..n {
                    kit::boxed(ui, p.bg, 10, egui::Margin::symmetric(10, 8), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                            ui.allocate_ui(vec2(56.0, 32.0), |ui| { kit::para(ui, &if i == 0 { "Vector".to_string() } else { format!("Part {i}") }, theme::semibold(12.0), p.muted, 32.0); });
                            let mut t = self.gg_parts[i].tab.clone();
                            ui.allocate_ui(vec2(320.0, 32.0), |ui| { self.seq_select(ui, ("cl-gg", i), &mut t, all, i == 0); });
                            self.gg_parts[i].tab = t;
                            kit::para(ui, "enzyme", theme::font(12.0), p.muted, 32.0);
                            let mut o = vec![(String::new(), "same as above".to_string())];
                            o.extend(enzymelists::GG.iter().map(|n| (n.to_string(), n.to_string())));
                            let mut e = self.gg_parts[i].enzyme.clone();
                            ui.allocate_ui(vec2(150.0, 32.0), |ui| { kit::select(ui, ("cl-gg-e", i), &mut e, &o); });
                            self.gg_parts[i].enzyme = e;
                            if i > 0 && Self::is_protein(all, &self.gg_parts[i].tab) {
                                kit::para(ui, "left overhang", theme::font(12.0), p.muted, 32.0);
                                if kit::field_w(ui, &mut self.gg_parts[i].left, "4 bases", 84.0) { self.gg_parts[i].left = self.gg_parts[i].left.to_uppercase().chars().take(4).collect(); }
                                kit::para(ui, "right overhang", theme::font(12.0), p.muted, 32.0);
                                if kit::field_w(ui, &mut self.gg_parts[i].right, "4 bases", 84.0) { self.gg_parts[i].right = self.gg_parts[i].right.to_uppercase().chars().take(4).collect(); }
                            }
                            if n > 2 && Btn::new("×").small().show(ui).clicked() { del = Some(i); }
                        });
                    });
                    ui.add_space(8.0);
                }
                if let Some(i) = del { self.gg_parts.remove(i); }
                ui.add_space(6.0);
                self.design.gg_panel(ui, &mut self.gg_enzyme, &mut self.gg_parts);
                ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 10.0;
                    if kit::btn(ui, "+ Add a part") { self.gg_parts.push(GgPartS::default()); }
                    if kit::primary_btn(ui, "Assemble") { run = Some("assemble"); } });
            }
            "overlap" => {
                kit::para(ui, "", theme::font(1.0), p.muted, 1.0);
                kit::runs(ui, &[("List the pieces in the order they should join around the circle. ", false), ("Assemble", true), (" joins pieces that already share a matching end. ", false), ("Design primers", true), (" adds the overlapping tails needed to make pieces amplified by PCR join their neighbours. A piece can also be cut out of a plasmid with enzymes: the largest piece that results is used as it is.", false)], 13.0, p.muted, 19.5);
                ui.add_space(12.0);
                let mut vals = [self.preset.clone(), self.overlap.clone(), self.min_overlap.clone()];
                kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0usize, 1, 2], |ui, i| match *i {
                    0 => kit::labeled(ui, "Kit preset (generic values)", |ui| {
                        let mut o = vec![(String::new(), "None: the overlap length below".to_string())];
                        for (id, x) in od::presets() { o.push((id.clone(), format!("{} ({}–{} bases)", x.label.clone().unwrap_or_default(), x.min_overlap, x.max_overlap))); }
                        kit::select(ui, "cl-preset", &mut vals[0], &o);
                    }),
                    1 => kit::labeled(ui, "Overlap at each joint (bases)", |ui| { kit::text_field(ui, &mut vals[1], ""); }),
                    _ => kit::labeled(ui, "Smallest overlap to accept (bases)", |ui| { kit::text_field(ui, &mut vals[2], ""); }),
                });
                let [a1, b1, c1] = vals; self.preset = a1; self.overlap = b1; self.min_overlap = c1;
                let n = self.pieces.len();
                let mut del: Option<usize> = None;
                for i in 0..n {
                    kit::boxed(ui, p.bg, 10, egui::Margin::symmetric(10, 8), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(10.0, 8.0);
                            ui.allocate_ui(vec2(56.0, 32.0), |ui| { kit::para(ui, &(i + 1).to_string(), theme::semibold(12.0), p.muted, 32.0); });
                            let mut t = self.pieces[i].tab.clone();
                            ui.allocate_ui(vec2(300.0, 32.0), |ui| { self.seq_select(ui, ("cl-pc", i), &mut t, all, false); });
                            self.pieces[i].tab = t;
                            kit::para(ui, "from", theme::font(12.0), p.muted, 32.0); kit::field_w(ui, &mut self.pieces[i].from, "1", 70.0);
                            kit::para(ui, "to", theme::font(12.0), p.muted, 32.0); kit::field_w(ui, &mut self.pieces[i].to, "end", 70.0);
                            widgets::checkbox(ui, &mut self.pieces[i].flip, "reverse");
                            let o = kit::opts(&[("pcr", "amplify by PCR"), ("fixed", "use as it is"), ("digest", "cut with enzymes")]);
                            let mut m = self.pieces[i].mode.clone();
                            ui.allocate_ui(vec2(170.0, 32.0), |ui| { kit::select(ui, ("cl-pm", i), &mut m, &o); });
                            self.pieces[i].mode = m;
                            if self.pieces[i].mode == "digest" { kit::para(ui, "cut with", theme::font(12.0), p.muted, 32.0); kit::enzyme_chips(ui, ("cl-pe", i), &mut self.pieces[i].enzymes); }
                            if n > 2 && Btn::new("×").small().show(ui).clicked() { del = Some(i); }
                        });
                    });
                    ui.add_space(8.0);
                }
                if let Some(i) = del { self.pieces.remove(i); }
                ui.add_space(6.0);
                ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 10.0;
                    if kit::btn(ui, "+ Add a piece") { self.pieces.push(OvPiece::new()); }
                    if kit::btn(ui, "Assemble") { run = Some("assemble"); }
                    if kit::primary_btn(ui, "Design primers") { run = Some("primers"); } });
            }
            _ => {
                kit::help(ui, "Open the vector at one place (optionally removing some bases) and put the insert in. TA cloning needs a single 3′ A on the insert (as Taq makes) and 3′ T ends on the vector.");
                ui.add_space(12.0);
                let mut s = [self.e_vector.clone(), self.e_insert.clone(), self.e_pos.clone(), self.e_remove.clone(), self.e_enzyme.clone(), self.e_mode.clone()];
                kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0usize, 1, 2, 3, 4, 5], |ui, i| match *i {
                    0 => kit::labeled(ui, "Vector", |ui| { self.seq_select(ui, "cl-ev", &mut s[0], all, true); }),
                    1 => kit::labeled(ui, "Insert", |ui| { self.seq_select(ui, "cl-ei", &mut s[1], all, false); }),
                    2 => kit::labeled(ui, "Open the vector after base", |ui| { kit::text_field(ui, &mut s[2], ""); }),
                    3 => kit::labeled(ui, "Bases to remove there", |ui| { kit::text_field(ui, &mut s[3], ""); }),
                    4 => kit::labeled(ui, "Or open the vector with an enzyme", |ui| { kit::enzyme_chips(ui, "cl-ee", &mut s[4]); }),
                    _ => kit::labeled(ui, "Ends", |ui| { kit::select(ui, "cl-em", &mut s[5], &kit::opts(&[("ta", "TA (single A / T overhang)"), ("blunt", "Blunt")])); }),
                });
                let [a1, b1, c1, d1, e1, f1] = s; self.e_vector = a1; self.e_insert = b1; self.e_pos = c1; self.e_remove = d1; self.e_enzyme = e1; self.e_mode = f1;
                ui.add_space(14.0);
                if kit::primary_btn(ui, "Find products") { run = Some("assemble"); }
            }
        }
        run
    }
    fn library_form(&mut self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        kit::help(ui, "What a degenerate codon encodes, and how many clones to pick so that a given variant is likely to be in the library. Clones needed = ln(1 − P) / ln(1 − 1/N) for N equally likely variants (Bosley and Ostermeier 2005).");
        ui.add_space(12.0);
        let mut v = [self.scheme.clone(), self.custom.clone(), self.sites.clone(), self.coverage.clone()];
        let before = v.clone();
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut [0usize, 1, 2, 3], |ui, i| match *i {
            0 => kit::labeled(ui, "Scheme", |ui| { let o: Vec<(String, String)> = dg::schemes().keys().map(|k| (k.clone(), k.clone())).collect(); kit::select(ui, "cl-scheme", &mut v[0], &o); }),
            1 => kit::labeled(ui, "Or a codon (IUPAC)", |ui| { kit::text_field(ui, &mut v[1], "e.g. NNK"); }),
            2 => kit::labeled(ui, "Sites randomised", |ui| { kit::text_field(ui, &mut v[2], ""); }),
            _ => kit::labeled(ui, "Chance a variant is present (%)", |ui| { kit::text_field(ui, &mut v[3], ""); }),
        });
        if v[0] != before[0] { v[1].clear(); }
        if v[1] != before[1] { v[1] = v[1].to_uppercase().chars().take(3).collect(); if v[1].len() == 3 && v[1].chars().all(|c| "ACGTRYSWKMBDHVN".contains(c)) { v[0] = v[1].clone(); } }
        let [s0, s1, s2, s3] = v; self.scheme = s0; self.custom = s1; self.sites = s2; self.coverage = s3;
        let Ok(info) = dg::analyse(&self.scheme) else { return };
        let nsites = kit::parse_f(&self.sites).unwrap_or(1.0).clamp(1.0, 8.0) as usize;
        let cov = kit::parse_f(&self.coverage).filter(|c| *c != 0.0).unwrap_or(95.0);
        let Ok(ms) = dg::multi_site(&vec![self.scheme.clone(); nsites], Some(cov / 100.0)) else { return };
        let stops = if info.stops > 0 { format!(", {} stop{}", info.stops, if info.stops == 1 { "" } else { "s" }) } else { ", no stop".to_string() };
        kit::product(ui, |ui| kit::runs(ui, &[(&info.name, true), (&format!(": {} codons, {} amino acids{}. {}", info.codons, info.n_aa, stops, info.about), false)], 14.0, p.ink, 21.0));
        let mut rows: Vec<Vec<Cell>> = info.aas.iter().map(|a| vec![Cell::t(a.clone()), Cell::t(info.per_aa.get(a).copied().unwrap_or(0).to_string()), Cell::t(format!("{:.1}%", 100.0 * info.freq.get(a).copied().unwrap_or(0.0)))]).collect();
        if info.stops > 0 { rows.push(vec![Cell::t("stop"), Cell::t(info.stops.to_string()), Cell::t(format!("{:.1}%", 100.0 * info.p_stop))]); }
        ui.add_space(8.0);
        kit::framed_table(ui, "cl-lib", &["Amino acid", "Codons", "Share of clones"], &rows, 300.0);
        kit::product(ui, |ui| kit::runs(ui, &[(&format!("{} site{}:", ms.sites, if ms.sites == 1 { "" } else { "s" }), true),
            (&format!(" {} DNA variants, {} protein variants. Pick about ", kit::num(ms.variants_dna), kit::num(ms.variants_protein)), false), (&kit::num(ms.clones_dna), true),
            (&format!(" clones to cover each DNA variant with {}% probability ({} for the protein variants, if all were equally likely). Chance a clone has a stop codon at some site: {:.1}%.", self.coverage, kit::num(ms.clones_protein), 100.0 * ms.p_stop), false)], 14.0, p.ink, 21.0));
        ui.add_space(8.0);
        kit::labeled(ui, "Find a codon for these amino acids", |ui| { kit::field_w(ui, &mut self.want, "e.g. ADEG", 240.0); });
        if !self.want.is_empty() {
            match dg::find_codon(&dg::FindOpts { want: self.want.clone(), ..Default::default() }) {
                Some(f) => kit::product(ui, |ui| kit::runs(ui, &[(&f.codon, true), (&format!(" encodes {} ({} codons, {} extra amino acid{}).", f.aas.join(" "), f.codons, f.extra, if f.extra == 1 { "" } else { "s" }), false)], 14.0, p.ink, 21.0)),
                None => { kit::para(ui, "No degenerate codon covers exactly those without a stop.", theme::font(14.0), p.muted, 21.0); }
            }
        }
    }
    fn codon_panel(&mut self, ui: &mut Ui) {
        let p = pal(ui.ctx());
        kit::h3(ui, "Codon choice for the protein", 15.0, 18.0, 6.0);
        let mut t = String::from("A protein is turned into DNA for the host below. Sites of the enzymes this method uses are avoided automatically, and you can add more.");
        if self.method == "golden" { t.push_str(" Each protein part gets the enzyme's sites and the two overhangs you type, so cutting releases it ready to join."); }
        if self.method == "restriction" { t.push_str(" The insert gets the first insert enzyme's site at its start and the second's at its end."); }
        kit::help(ui, &t);
        ui.add_space(10.0);
        let weighted = self.mode == "weighted";
        let mut ids: Vec<usize> = (0..if weighted { 4 } else { 3 }).collect();
        let (mut host, mut mode, mut seed, mut avoid) = (self.host.clone(), self.mode.clone(), self.seed.clone(), self.avoid.clone());
        kit::grid_rows(ui, 240.0, 18.0, 12.0, &mut ids, |ui, i| match (*i, weighted) {
            (0, _) => kit::labeled(ui, "Host", |ui| { let o: Vec<(String, String)> = codon::list().into_iter().map(|t| (t.id, t.name)).collect(); kit::select(ui, "cl-host", &mut host, &o); }),
            (1, _) => kit::labeled(ui, "Codon choice", |ui| { kit::select(ui, "cl-cmode", &mut mode, &kit::opts(&[("most", "Always the favourite codon"), ("weighted", "Mixed in proportion to host use")])); }),
            (2, true) => kit::labeled(ui, "Seed", |ui| { kit::text_field(ui, &mut seed, ""); }),
            _ => kit::labeled(ui, "Also avoid sites of", |ui| { kit::enzyme_chips(ui, "cl-avoid", &mut avoid); }),
        });
        self.host = host; self.mode = mode; self.seed = seed; self.avoid = avoid;
        let _ = p;
    }
    fn render_result(&self, ui: &mut Ui, ctx_open: &mut Vec<Doc>, pick: &mut Option<(usize, usize)>, rec: &mut Vec<bool>) {
        let p = pal(ui.ctx());
        let Some(r) = &self.result else { return };
        for (bi, b) in r.blocks.iter().enumerate() {
            match b {
                Block::None(t) => { ui.add_space(8.0); kit::para(ui, t, theme::font(14.0), p.muted, 21.0); }
                Block::Notes(l) => { ui.add_space(10.0); kit::notes(ui, l); ui.add_space(10.0); }
                Block::H3(t) => kit::h3(ui, t, 15.0, 22.0, 8.0),
                Block::Plain(t) => { kit::product(ui, |ui| { kit::para(ui, t, theme::font(13.0), p.ink, 19.5); }); }
                Block::Bold(a, b) => { kit::product(ui, |ui| kit::runs(ui, &[(a, true), (b, false)], 14.0, p.ink, 21.0)); }
                Block::Table { headers, rows, pick: pk } => {
                    let h: Vec<&str> = headers.iter().map(|s| s.as_str()).collect();
                    if let Some((ri, ci, _)) = kit::framed_table(ui, ("cl-t", bi), &h, rows, 360.0) { if let (Some(f), 0) = (pk, ci) { *pick = Some((*f, ri)); } }
                }
                Block::Joints(j) => { ui.add_space(10.0); kit::boxed(ui, p.accent_a(12.0), 10, egui::Margin::symmetric(14, 10), |ui| { for (ok, a, b) in j { kit::runs(ui, &[(a, true), (&format!(" {b}"), false)], 13.0, if *ok { mix(Color32::from_rgb(0x3b, 0x9a, 0x6a), 85.0, p.ink) } else { p.error }, 19.5); } }); }
                Block::Risks(l) => if !l.is_empty() { kit::h3(ui, "What could go wrong", 15.0, 22.0, 8.0); ui.add_space(2.0); kit::boxed(ui, p.accent_a(12.0), 10, egui::Margin::symmetric(14, 10), |ui| { for (s, m) in l { kit::runs(ui, &[(s, true), (&format!(" · {m}"), false)], 13.0, p.ink, 19.5); } }); },
                Block::Strips(items) => { for (name, spec) in items { ui.add_space(14.0); kit::para(ui, name, theme::semibold(13.0), p.ink, 19.5); ui.add_space(2.0); fragment_strip::show(ui, spec); } }
                Block::Product { title, notes, idx } => {
                    kit::product(ui, |ui| {
                        kit::para(ui, title, theme::semibold(14.5), p.ink, 21.0);
                        if !notes.is_empty() { kit::notes(ui, notes); }
                        if let Some(Some((d, sites))) = r.diagrams.get(*idx) { figs::map_box_d(ui, ("cl-dg", *idx), d, sites, true); }
                        if kit::btn(ui, "Open as a new sequence") { if let Some(d) = r.products.get(*idx) { ctx_open.push(d.clone()); rec.push(true); } }
                    });
                }
            }
        }
        if r.spec.is_some() && !r.products.is_empty() {
            ui.add_space(8.0);
            if kit::btn(ui, "Record this run") { rec.push(false); }
        }
    }
    /// `.cl-method { padding: 12px 14px }` plus the 40px `.cl-m-icon` and its 10px gap: what a card's text may not exceed.
    const CARD_TEXT_INSET: f32 = 14.0 + 40.0 + 10.0 + 14.0;

    /// One card of the wizard grid (`.cl-method`): the icon tile, a bold label and a muted line about it, all inside `w` x `h`.
    /// Every card in the view is given the same `w` and `h`, as a CSS grid row would.
    fn wizard_card(ui: &mut Ui, w: f32, h: f32, card: (&str, &str, &str), on: bool) -> egui::Response {
        let p = pal(ui.ctx());
        let (id, label, about) = card;
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
        ui.painter().rect_filled(rect, CornerRadius::same(14), if on { mix(p.accent, 18.0, p.panel) } else { p.panel });
        let line = if on { p.accent } else if resp.hovered() { mix(p.accent, 70.0, p.line) } else { p.line };
        ui.painter().rect_stroke(rect, CornerRadius::same(14), Stroke::new(if on { 2.0 } else { 1.0_f32 }, line), egui::StrokeKind::Inside);
        let ib = egui::Rect::from_min_size(pos2(rect.min.x + 14.0, rect.center().y - 20.0), vec2(40.0, 40.0));
        ui.painter().rect_filled(ib, CornerRadius::same(11), p.accent_a(24.0));
        Self::method_icon(ui, egui::Rect::from_center_size(ib.center(), vec2(26.0, 26.0)), id, p.ink);
        let tw = w - Self::CARD_TEXT_INSET;
        let g = widgets::wrapped(ui.painter(), label, theme::bold(13.5), p.ink, tw, 18.0);
        let g2 = widgets::wrapped(ui.painter(), about, theme::font(11.5), p.muted, tw, 15.0);
        let th = g.size().y + 2.0 + g2.size().y;
        let y = rect.center().y - th / 2.0;
        ui.painter().galley(pos2(ib.max.x + 10.0, y), g.clone(), Color32::PLACEHOLDER);
        ui.painter().galley(pos2(ib.max.x + 10.0, y + g.size().y + 2.0), g2, Color32::PLACEHOLDER);
        resp
    }

    fn method_icon(ui: &mut Ui, rect: egui::Rect, id: &str, color: Color32) {
        let s = Stroke::new(1.7_f32, color);
        let k = rect.width() / 24.0;
        let pt = |x: f32, y: f32| pos2(rect.min.x + x * k, rect.min.y + y * k);
        let pa = ui.painter();
        let rr = |x: f32, y: f32, w: f32, h: f32, r: f32| pa.rect_stroke(egui::Rect::from_min_size(pt(x, y), vec2(w * k, h * k)), CornerRadius::same((r * k) as u8), s, egui::StrokeKind::Middle);
        match id {
            "restriction" => { for y in [8.0, 16.0] { crate::icons::round_segment(pa, pt(3.0, y), pt(10.0, y), s); crate::icons::round_segment(pa, pt(14.0, y), pt(21.0, y), s); } let mut y = 4.0; while y < 20.0 { crate::icons::round_segment(pa, pt(12.0, y), pt(12.0, y + 2.0), s); y += 4.4; } }
            "golden" => { rr(2.5, 8.0, 5.5, 8.0, 1.5); rr(9.25, 8.0, 5.5, 8.0, 1.5); rr(16.0, 8.0, 5.5, 8.0, 1.5); }
            "overlap" => { rr(2.5, 5.5, 13.0, 5.5, 2.5); rr(8.5, 13.0, 13.0, 5.5, 2.5); }
            "ends" => { let pts: Vec<egui::Pos2> = (0..=24).map(|i| { let t = 0.55 + 5.2 * i as f32 / 24.0; pt(12.0 + 8.0 * (t).cos(), 12.0 + 8.0 * (t).sin()) }).collect(); crate::icons::round_polyline(pa, &pts, s); rr(9.5, 2.5, 5.0, 5.0, 1.2); }
            "gateway" => { crate::icons::round_segment(pa, pt(4.0, 5.0), pt(20.0, 19.0), s); crate::icons::round_segment(pa, pt(20.0, 5.0), pt(4.0, 19.0), s); rr(2.5, 3.0, 5.0, 4.0, 1.0); rr(16.5, 3.0, 5.0, 4.0, 1.0); rr(2.5, 17.0, 5.0, 4.0, 1.0); rr(16.5, 17.0, 5.0, 4.0, 1.0); }
            "ligation" => { rr(5.0, 3.0, 14.0, 18.0, 2.0); crate::icons::round_segment(pa, pt(8.0, 7.0), pt(16.0, 7.0), s); for (x, y) in [(8.0, 12.0), (12.0, 12.0), (8.0, 16.0), (12.0, 16.0)] { crate::icons::round_segment(pa, pt(x, y), pt(x + 2.0, y), s); } }
            // the design tools, in the same hand as the wizards above: a site struck out, a recoded block, a checked sheet
            "domesticate" => { for y in [8.0, 16.0] { crate::icons::round_segment(pa, pt(3.0, y), pt(21.0, y), s); } crate::icons::round_segment(pa, pt(8.0, 19.0), pt(16.0, 5.0), s); }
            "codonopt" => { rr(2.5, 8.0, 7.0, 8.0, 1.5); rr(14.5, 8.0, 7.0, 8.0, 1.5); crate::icons::round_segment(pa, pt(10.0, 12.0), pt(14.0, 12.0), s); for d in [-2.0, 2.0] { crate::icons::round_segment(pa, pt(14.0, 12.0), pt(12.0, 12.0 + d), s); } }
            "synth" => { rr(4.5, 3.0, 15.0, 18.0, 2.0); crate::icons::round_segment(pa, pt(8.5, 12.0), pt(11.0, 14.5), s); crate::icons::round_segment(pa, pt(11.0, 14.5), pt(15.5, 9.0), s); crate::icons::round_segment(pa, pt(8.5, 7.5), pt(15.5, 7.5), s); }
            _ => { for (x, y) in [(5.0, 10.0), (10.0, 5.0), (15.0, 13.0), (20.0, 8.0)] { crate::icons::round_segment(pa, pt(x, 20.0), pt(x, y), s); } }
        }
    }
    /// The whole wizard; `all` are the sequences open as tabs.
    pub fn show(&mut self, ui: &mut Ui, tabs: &[Src], open: &mut Vec<Doc>) {
        let p = pal(ui.ctx());
        if self.design.take_request(&mut self.files) { self.set_method("domesticate"); }
        let all = self.everything(tabs);
        self.fix_defaults(&all);
        if let Some(k) = self.demo_run.take() { self.run(&all, &k); }
        kit::page_bg(ui);
        let done = self.result.as_ref().is_some_and(|r| !r.products.is_empty());
        // footer first so the scroll area takes what is left
        let foot = self.method != "ligation" && self.method != "library" && self.method != "gateway" && !crate::views::design::wizard::is_design(&self.method);
        if foot {
            egui::TopBottomPanel::bottom(egui::Id::new("cl-foot")).frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin { left: 28, right: 28, top: 10, bottom: 12 })).show_separator_line(true).exact_height(98.0).show_inside(ui, |ui| { self.schematic(ui, done); });
        }
        egui::TopBottomPanel::top(egui::Id::new("cl-top")).frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin { left: 28, right: 28, top: 20, bottom: 14 })).show_separator_line(true).show_inside(ui, |ui| {
            kit::para(ui, "Cloning wizards", theme::semibold(20.0), p.ink, 26.0);
            ui.add_space(4.0);
            kit::para(ui, "Plan a construct on screen: pick the sequences, choose how to join them, and see the pieces and the result.", theme::font(13.5), p.muted, 20.0);
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| {
            let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if let Some(y) = self.demo_scroll { sa = sa.vertical_scroll_offset(y); }
            widgets::scroll_with(ui, sa, |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin { left: 28, right: 28, top: 16, bottom: 28 }).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 16.0;
                    // The wizard cards: one uniform grid. `.cl-methods { display: grid; grid-template-columns:
                    // repeat(auto-fit, minmax(165px, 1fr)); gap: 10px }` with `.cl-method { padding: 12px 14px; border-radius:
                    // 14px }`; a CSS grid stretches every card of a row to the tallest, and here every card of BOTH grids gets
                    // the one height, so the design tools below match the wizards above exactly.
                    let avail = ui.available_width();
                    let cols = kit::cols_for(avail, 165.0, 10.0).min(6);
                    let w = (avail - 10.0 * (cols as f32 - 1.0)) / cols as f32;
                    let tw = w - Self::CARD_TEXT_INSET;
                    let card_h = METHODS.iter().chain(crate::views::design::wizard::DESIGN.iter())
                        .map(|(_, label, about)| {
                            let g = widgets::wrapped(ui.painter(), label, theme::bold(13.5), p.ink, tw, 18.0);
                            let g2 = widgets::wrapped(ui.painter(), about, theme::font(11.5), p.muted, tw, 15.0);
                            g.size().y + 2.0 + g2.size().y
                        })
                        .fold(42.0f32, f32::max) + 24.0;
                    let grid = |ui: &mut Ui, cards: &[(&'static str, &'static str, &'static str)], method: &str| -> Option<&'static str> {
                        let mut hit = None;
                        ui.scope(|ui| {
                            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                            for row in cards.chunks(cols) {
                                ui.horizontal_top(|ui| { for c in row { if Self::wizard_card(ui, w, card_h, *c, method == c.0).clicked() { hit = Some(c.0) } } });
                            }
                        });
                        hit
                    };
                    let next = grid(ui, &METHODS, &self.method);
                    if let Some(id) = next { self.set_method(id); }
                    kit::para(ui, "Design tools", theme::semibold(12.5), p.muted, 18.0);
                    let dnext = grid(ui, &crate::views::design::wizard::DESIGN, &self.method);
                    if let Some(id) = dnext { self.set_method(id); }
                    // steps
                    let st = steps(&self.method, self.inserts.len());
                    let at = if done { st.len() - 1 } else if self.method == "ligation" || self.method == "library" { 0 } else if self.focus_insert && st.len() > 2 { 1 } else { 0 };
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for (i, t) in st.iter().enumerate() {
                            let on = i == at;
                            let g = widgets::wrapped(ui.painter(), t, if on { theme::semibold(13.0) } else { theme::font(13.0) }, if i <= at { p.ink } else { p.muted }, 400.0, 19.0);
                            let (rect, _) = ui.allocate_exact_size(vec2(6.0 + 22.0 + 8.0 + g.size().x + 14.0, 32.0), Sense::hover());
                            ui.painter().rect_filled(rect, CornerRadius::same(16), if on { p.accent_a(22.0) } else { p.bg });
                            ui.painter().rect_stroke(rect, CornerRadius::same(16), Stroke::new(1.0_f32, if on { p.accent } else { p.line }), egui::StrokeKind::Inside);
                            let c = pos2(rect.min.x + 6.0 + 11.0, rect.center().y);
                            ui.painter().circle_filled(c, 11.0, if on { p.accent } else { p.ink_a(10.0) });
                            ui.painter().text(c, egui::Align2::CENTER_CENTER, if i < at { "✓".to_string() } else { (i + 1).to_string() }, theme::bold(12.0), if on { p.accent_ink } else { p.ink });
                            ui.painter().galley(pos2(c.x + 11.0 + 8.0, rect.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                        }
                    });
                    // sources
                    kit::card(ui, |ui| {
                        // `.cl-src-head`: the title and its hint on the left, "Add files…" at the right end
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::Btn::new("Add files\u{2026}").show(ui).clicked() { self.add_files_req = true; }
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    kit::para(ui, "Sequences", theme::bold(14.0), p.ink, 21.0);
                                    kit::para(ui, "Open tabs and added files are all available below.", theme::font(12.5), p.muted, 19.0);
                                });
                            });
                        });
                        ui.add_space(10.0);
                        if all.is_empty() { kit::runs(ui, &[("No sequences yet. Open sequences as tabs, or press ", false), ("Add files…", true), (" (or drop files here) to bring in GenBank, FASTA, protein or .dna files.", false)], 13.0, p.muted, 19.5); }
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            let mut del: Option<String> = None;
                            for s in &all {
                                let meta = if s.protein() { format!("{} aa", kit::num(s.doc.seq.len() as f64)) } else { format!("{} bp · {}", kit::num(s.doc.seq.len() as f64), if s.doc.circular { "circular" } else { "linear" }) };
                                let gn = widgets::ellipsis(ui.painter(), &s.name, theme::semibold(12.5), p.ink, 220.0);
                                let gm = ui.painter().layout_no_wrap(meta, theme::font(12.5), p.muted);
                                let tag = ui.painter().layout_no_wrap(if s.file { "×".into() } else { "tab".to_string() }, theme::font(10.5), p.muted);
                                let w = 10.0 + gn.size().x + 8.0 + gm.size().x + 8.0 + tag.size().x + if s.file { 6.0 } else { 12.0 } + 10.0;
                                let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
                                ui.painter().rect_filled(rect, CornerRadius::same(16), p.bg);
                                if s.protein() { kit::dashed_round(ui, rect, p.line); } else { ui.painter().rect_stroke(rect, CornerRadius::same(16), Stroke::new(1.0_f32, p.line), egui::StrokeKind::Inside); }
                                let mut x = rect.min.x + 10.0;
                                ui.painter().galley(pos2(x, rect.center().y - gn.size().y / 2.0), gn.clone(), Color32::PLACEHOLDER); x += gn.size().x + 8.0;
                                ui.painter().galley(pos2(x, rect.center().y - gm.size().y / 2.0), gm.clone(), Color32::PLACEHOLDER); x += gm.size().x + 8.0;
                                ui.painter().galley(pos2(x, rect.center().y - tag.size().y / 2.0), tag, Color32::PLACEHOLDER);
                                if s.file && resp.clicked() { del = Some(s.id.clone()); }
                            }
                            if let Some(id) = del { self.files.retain(|f| f.id != id); }
                        });
                    });
                    // form
                    let mut run = None;
                    kit::card(ui, |ui| {
                        run = self.form(ui, &all);
                        if self.uses_protein(&all) { self.codon_panel(ui); }
                    });
                    let mut pick = None;
                    if let Some(k) = run { self.run(&all, k); }
                    let mut rec: Vec<bool> = vec![];
                    self.render_result(ui, open, &mut pick, &mut rec);
                    self.record_req.extend(rec);
                    if let Some((which, row)) = pick {
                        if which == 0 { self.v_pick = Some(row); } else if let Some(i) = self.inserts.get_mut(which - 1) { i.pick = Some(row); }
                        self.run(&all, "assemble");
                    }
                });
            });
        });
    }
    /// The little picture of what is being built (the `.cl-foot` svg).
    fn schematic(&self, ui: &mut Ui, done: bool) {
        let p = pal(ui.ctx());
        let m = self.method.as_str();
        let n = match m { "restriction" => self.inserts.len(), "golden" => self.gg_parts.len().saturating_sub(1).max(2), "overlap" => self.pieces.len().max(2), _ => 1 };
        let focus_v = !done && !self.focus_insert;
        let on_c = p.accent; let off_stroke = p.ink_a(38.0); let off_fill = p.ink_a(16.0);
        let frag_on = Color32::from_rgb(0xe5, 0x78, 0x4f); let frag_off = Color32::from_rgb(0xf0, 0xa8, 0x8e);
        let (vw, px) = if m == "overlap" { (560.0, 0.0) } else { let px = 190.0 + n as f32 * 62.0 + 70.0; (px + 130.0, px) };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 76.0), Sense::hover());
        let sc = 1.0f32.min(rect.width() / vw);
        let ox = rect.center().x - vw * sc / 2.0;
        let pt = |x: f32, y: f32| pos2(ox + x * sc, rect.min.y + (y - 8.0) * sc);
        let pa = ui.painter();
        let dim = |c: Color32, d: bool| if d { c.gamma_multiply(0.55) } else { c };
        let ring = |cx: f32, on: bool, d: bool, gap: bool| {
            let (c, w) = (if on { on_c } else { p.ink_a(45.0) }, 9.0 * sc);
            let c = dim(c, d);
            let pts: Vec<egui::Pos2> = if gap { (0..=36).map(|i| { let t = 0.35 + (TAU_ISH - 0.7) * i as f32 / 36.0; pt(cx + 22.0 * t.cos(), 38.0 + 22.0 * t.sin()) }).collect() } else { (0..=48).map(|i| { let t = TAU_ISH2 * i as f32 / 48.0; pt(cx + 22.0 * t.cos(), 38.0 + 22.0 * t.sin()) }).collect() };
            pa.add(egui::Shape::line(pts, Stroke::new(w, c)));
        };
        let txt = |x: f32, y: f32, t: &str, f: egui::FontId, al: egui::Align2| { pa.text(pt(x, y), al, t, f, p.muted); };
        if m == "overlap" {
            for i in 0..n { let r = egui::Rect::from_min_size(pt(30.0 + i as f32 * 52.0, 30.0), vec2(44.0 * sc, 16.0 * sc)); pa.rect_filled(r, CornerRadius::same((8.0 * sc) as u8), if done { off_fill } else { frag_on }); }
            txt(36.0 + n as f32 * 52.0, 46.0, "→", theme::semibold(20.0), egui::Align2::LEFT_BOTTOM);
            let cx = (100.0 + n as f32 * 52.0 + 90.0).max(200.0);
            ring(cx, done, !done, false);
            txt(cx, 80.0, "Product", theme::semibold(11.5), egui::Align2::CENTER_BOTTOM);
        } else {
            ring(70.0, focus_v, !focus_v && !done, true);
            txt(70.0, 80.0, "Vector", theme::semibold(11.5), egui::Align2::CENTER_BOTTOM);
            txt(140.0, 46.0, "+", theme::semibold(20.0), egui::Align2::LEFT_BOTTOM);
            let f_on = !done && self.focus_insert;
            for i in 0..n { let r = egui::Rect::from_min_size(pt(190.0 + i as f32 * 62.0, 31.0), vec2(52.0 * sc, 14.0 * sc)); pa.rect_filled(r, CornerRadius::same((5.0 * sc) as u8), dim(if f_on { frag_on } else { frag_off }, !f_on && !done)); }
            txt(190.0 + n as f32 * 62.0 / 2.0 - 4.0, 80.0, if m == "golden" { "Parts" } else { "Fragment" }, theme::semibold(11.5), egui::Align2::CENTER_BOTTOM);
            txt(px - 38.0, 46.0, "→", theme::semibold(20.0), egui::Align2::LEFT_BOTTOM);
            ring(px + 20.0, done, !done, false);
            let arc: Vec<egui::Pos2> = (0..=10).map(|i| { let t = -2.1 + (2.1 - 1.04) * i as f32 / 10.0 * 0.0 + (1.04 + 2.1 - 2.0 * 1.04 * 0.0) * 0.0; let a = -2.1 + 1.06 * i as f32 / 10.0; let _ = t; pt(px + 20.0 + 22.0 * a.cos(), 38.0 + 22.0 * a.sin()) }).collect();
            pa.add(egui::Shape::line(arc, Stroke::new(9.0 * sc, dim(if done { frag_on } else { frag_off }, !done))));
            txt(px + 20.0, 80.0, "Product", theme::semibold(11.5), egui::Align2::CENTER_BOTTOM);
        }
        let _ = (off_stroke, ui);
    }
}

pub fn tab_sources(ctx: &AppCtx) -> Vec<Src> {
    ctx.tabs.iter().filter(|t| t.kind != ViewKind::Cloning).filter_map(|t| t.view.as_ref().and_then(|v| v.doc()).filter(|d| !d.seq.is_empty()).map(|d| Src { id: t.id.to_string(), name: if d.name.is_empty() { t.title.clone() } else { d.name.clone() }, doc: d.clone(), file: false })).collect()
}

impl View for CloningView {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
    fn title(&self) -> String { "Cloning wizards".into() }
    fn icon(&self) -> Icon { Icon::Cloning }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let tabs = tab_sources(ctx);
        let mut open = vec![];
        // files dropped on the wizard become sources (`addFiles`)
        let dropped: Vec<(String, Vec<u8>)> = ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| {
            let name = f.path.as_ref().map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).unwrap_or_else(|| f.name.clone());
            let bytes = match (&f.bytes, &f.path) { (Some(b), _) => Some(b.to_vec()), (None, Some(p)) => std::fs::read(p).ok(), _ => None }?;
            Some((name, bytes))
        }).collect());
        if !dropped.is_empty() { self.add_files(&dropped); }
        self.show(ui, &tabs, &mut open);
        for d in open { ctx.open_doc(d); }
        for quiet in std::mem::take(&mut self.record_req) {
            let Some(sp) = self.result.as_ref().and_then(|r| r.spec.clone()) else { continue };
            let Some(tab) = sp.tab.parse::<u64>().ok() else { continue };
            let ok = sp.make_run().is_some_and(|run| crate::glue::runs::record(ctx, tab, run, quiet).written);
            if !ok && !quiet { ctx.toast("The run was not recorded."); }
        }
    }
}
