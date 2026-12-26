//! The state and logic of the Simulate Gel tab (port of the state half of `main:app/js/views/gel-tab.js`): lanes, what each lane turns
//! into (bands and a note about any problem with it), importing the open sequences, digests sent from other tools, and the scene for saving.
//! No drawing here; everything is plain data so it can be tested.
use clonebio_core::{
    digest::{self, DigestOpts}, enzymes, figures, formats::Doc, gel::{self, BandItem},
    numfmt::js_num,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaneType { Ladder, Digest, Sizes }
impl LaneType {
    /// The small capitals after the number: "Ladder", "DNA", "Typed sizes".
    pub fn title(self) -> &'static str { match self { LaneType::Ladder => "Ladder", LaneType::Digest => "DNA", LaneType::Sizes => "Typed sizes" } }
}

/// One lane of the gel as the user set it up.
#[derive(Clone, Debug)]
pub struct Lane {
    pub id: u32,
    pub ty: LaneType,
    pub label: String,
    /// A ladder id of `gel::ladders()` or "custom".
    pub ladder: String,
    pub custom_sizes: String,
    pub tab_id: Option<u64>,
    /// Enzyme names separated by spaces.
    pub enzymes: String,
    pub partial: bool,
    pub sizes: String,
    /// Which tool sent this lane (so sending again updates it in place), and which of its lanes.
    pub src: Option<String>,
    pub slot: usize,
}

/// A band ready to draw: size, number of fragments and brightness 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band { pub size: f64, pub count: f64, pub intensity: f64 }

/// What a lane turns into.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved { pub label: String, pub ladder: bool, pub bands: Vec<Band>, pub problem: String }

/// An open DNA sequence the gel can read.
#[derive(Clone, Copy)]
pub struct SeqRef<'a> { pub tab_id: u64, pub name: &'a str, pub doc: &'a Doc }

pub const STAINS: [&str; 3] = ["white", "orange", "ink"];
pub const STAIN_LABELS: [&str; 3] = ["White on dark", "Orange on dark", "Dark on light"];

/// The enzyme names of a text ("EcoRI, hindiii+BamHI"): the catalogue spelling of those it knows, and the words it does not.
pub fn parse_enzymes(text: &str) -> (Vec<String>, Vec<String>) {
    static LOOKUP: OnceLock<HashMap<String, String>> = OnceLock::new();
    let lookup = LOOKUP.get_or_init(|| enzymes::catalog().iter().map(|e| (e.name.to_lowercase(), e.name.clone())).collect());
    let (mut names, mut bad) = (vec![], vec![]);
    for tok in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '+')).filter(|t| !t.is_empty()) {
        match lookup.get(&tok.to_lowercase()) { Some(n) => names.push(n.clone()), None => bad.push(tok.to_string()) }
    }
    (names, bad)
}

/// A digest handed over by another tool.
#[derive(Clone, Debug, Default)]
pub struct DigestSetup { pub tab_id: u64, pub enzymes: Vec<String>, pub partial: bool, pub src: Option<String>, pub label: String }

pub struct GelModel {
    pub lanes: Vec<Lane>,
    pub percent: f64,
    /// Index into [`STAINS`].
    pub stain: usize,
    pub ladder_labels: bool,
    pub spread: f64,
    pub exposure: f64,
    /// The bar "Enzymes for every DNA lane".
    pub all_enzymes: String,
    /// The last custom ladder typed (the app keeps it as a setting and it starts the next one).
    pub last_custom: String,
    pub default_ladder: String,
    /// Settings > Enzymes: how the DNA was made (Dam, Dcm) and whether blocked sites are treated as not cut
    pub dam: bool, pub dcm: bool, pub skip_blocked: bool,
    next_id: u32,
    seen: HashSet<u64>,
}

impl Default for GelModel {
    fn default() -> Self {
        GelModel { lanes: vec![], percent: 1.0, stain: 0, ladder_labels: true, spread: 1.0, exposure: 1.0, all_enzymes: String::new(),
            last_custom: String::new(), default_ladder: "invitrogen-1kb-plus".into(), dam: true, dcm: true, skip_blocked: true, next_id: 1, seen: HashSet::new() }
    }
}

impl GelModel {
    /// The tab as it starts: one ladder, then a digest lane for every open DNA sequence.
    pub fn start(seqs: &[SeqRef]) -> Self {
        let mut m = GelModel::default();
        m.add(LaneType::Ladder, seqs);
        m.import_new(seqs);
        m
    }

    pub fn new_lane(&mut self, ty: LaneType, seqs: &[SeqRef]) -> Lane {
        let id = self.next_id; self.next_id += 1;
        Lane { id, ty, label: String::new(), ladder: self.default_ladder.clone(), custom_sizes: self.last_custom.clone(), tab_id: seqs.first().map(|s| s.tab_id),
            enzymes: String::new(), partial: false, sizes: String::new(), src: None, slot: 0 }
    }
    pub fn add(&mut self, ty: LaneType, seqs: &[SeqRef]) { let l = self.new_lane(ty, seqs); self.lanes.push(l); }
    pub fn index_of(&self, id: u32) -> Option<usize> { self.lanes.iter().position(|l| l.id == id) }
    pub fn remove(&mut self, id: u32) { if let Some(i) = self.index_of(id) { self.lanes.remove(i); } }
    /// The left arrow: one place to the left (nothing for the first lane).
    pub fn move_left(&mut self, id: u32) { if let Some(i) = self.index_of(id) { if i > 0 { self.lanes.swap(i - 1, i); } } }
    pub fn move_right(&mut self, id: u32) { if let Some(i) = self.index_of(id) { if i + 1 < self.lanes.len() { self.lanes.swap(i + 1, i); } } }
    /// "Clear lanes": back to a single ladder.
    pub fn clear(&mut self, seqs: &[SeqRef]) { let l = self.new_lane(LaneType::Ladder, seqs); self.lanes = vec![l]; }

    /// Every DNA sequence open gets a digest lane the first time the gel sees it (removing the lane keeps it off). True if lanes were added.
    pub fn import_new(&mut self, seqs: &[SeqRef]) -> bool {
        let mut any = false;
        for s in seqs {
            if !self.seen.insert(s.tab_id) { continue; }
            let mut l = self.new_lane(LaneType::Digest, seqs);
            l.tab_id = Some(s.tab_id);
            self.lanes.push(l);
            any = true;
        }
        any
    }

    /// The bar "Enzymes for every DNA lane": sets the enzymes of every digest lane. `Err` is the note to show when there are none.
    pub fn set_all_enzymes(&mut self, text: &str) -> Result<(), &'static str> {
        let (names, _) = parse_enzymes(text);
        if !self.lanes.iter().any(|l| l.ty == LaneType::Digest) { return Err("Add a DNA lane first."); }
        for l in self.lanes.iter_mut().filter(|l| l.ty == LaneType::Digest) { l.enzymes = names.join(" "); }
        Ok(())
    }

    /// Fragment sizes sent from another tab, such as the products of a PCR.
    pub fn add_sizes(&mut self, sizes: &[i64], label: &str, seqs: &[SeqRef]) {
        if self.lanes.is_empty() { self.add(LaneType::Ladder, seqs); }
        let mut l = self.new_lane(LaneType::Sizes, seqs);
        l.sizes = sizes.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(" ");
        l.label = label.to_string();
        self.lanes.push(l);
    }

    /// A digest sent from another tool. `singles` also adds a lane for each enzyme alone.
    pub fn add_digest(&mut self, setup: &DigestSetup, singles: bool, seqs: &[SeqRef]) {
        let mut list = vec![setup.clone()];
        if singles && setup.enzymes.len() > 1 {
            for n in &setup.enzymes { list.push(DigestSetup { enzymes: vec![n.clone()], label: String::new(), ..setup.clone() }); }
        }
        self.add_digests(&list, seqs);
    }

    /// Digests sent from another tool; sending again from the same `src` updates its lanes in place instead of piling up copies. A sequence's
    /// own plain lane (no enzymes yet) is used first.
    pub fn add_digests(&mut self, list: &[DigestSetup], seqs: &[SeqRef]) {
        if self.lanes.is_empty() { self.add(LaneType::Ladder, seqs); }
        let srcs: HashSet<String> = list.iter().filter_map(|x| x.src.clone()).collect();
        let mut keep: HashSet<u32> = HashSet::new();
        for (slot, x) in list.iter().enumerate() {
            let found = x.src.as_ref().and_then(|s| self.lanes.iter().position(|l| l.src.as_ref() == Some(s) && l.slot == slot && l.tab_id == Some(x.tab_id)))
                .or_else(|| self.lanes.iter().position(|l| l.ty == LaneType::Digest && l.tab_id == Some(x.tab_id) && l.enzymes.is_empty() && l.src.is_none() && l.label.is_empty()));
            let i = match found { Some(i) => i, None => { let mut l = self.new_lane(LaneType::Digest, seqs); l.tab_id = Some(x.tab_id); self.lanes.push(l); self.lanes.len() - 1 } };
            let l = &mut self.lanes[i];
            l.tab_id = Some(x.tab_id); l.enzymes = x.enzymes.join(" "); l.partial = x.partial; l.label = x.label.clone();
            if x.src.is_some() { l.src = x.src.clone(); l.slot = slot; keep.insert(l.id); }
        }
        self.lanes.retain(|l| !(l.src.as_ref().is_some_and(|s| srcs.contains(s)) && !keep.contains(&l.id)));
    }

    /// Turns a lane setting into what the picture needs, and a note about any problem with it.
    pub fn resolve(&self, l: &Lane, seqs: &[SeqRef]) -> Resolved {
        let label_or = |d: String| if l.label.is_empty() { d } else { l.label.clone() };
        match l.ty {
            LaneType::Ladder if l.ladder == "custom" => {
                let p = gel::parse_sizes(Some(&l.custom_sizes));
                Resolved { label: label_or("Custom ladder".into()), ladder: true,
                    bands: p.sizes.iter().map(|&s| Band { size: s as f64, count: 1.0, intensity: 0.75 }).collect(),
                    problem: if p.rejected.is_empty() { String::new() } else { format!("Not sizes: {}", p.rejected.join(", ")) } }
            }
            LaneType::Ladder => {
                let lad = gel::ladder_by_id(&l.ladder);
                Resolved { label: label_or(format!("{} ladder", lad.name)), ladder: true, bands: lit(&gel::ladder_lane(lad)), problem: String::new() }
            }
            LaneType::Sizes => {
                let p = gel::parse_sizes(Some(&l.sizes));
                let items: Vec<BandItem> = p.sizes.iter().map(|&s| BandItem { size: s as f64, count: None }).collect();
                Resolved { label: label_or("Typed fragment sizes".into()), ladder: false, bands: lit(&gel::with_intensity(&gel::merge_bands(&items), None)),
                    problem: if p.rejected.is_empty() { String::new() } else { format!("Not sizes: {}", p.rejected.join(", ")) } }
            }
            LaneType::Digest => {
                let Some(s) = l.tab_id.and_then(|id| seqs.iter().find(|s| s.tab_id == id)) else {
                    return Resolved { label: label_or("(closed)".into()), ladder: false, bands: vec![], problem: "That sequence is not open any more.".into() };
                };
                let (names, bad) = parse_enzymes(&l.enzymes);
                let r = digest::digest(&s.doc.seq, s.doc.circular, &names, DigestOpts { partial: l.partial, dam: self.dam, dcm: self.dcm, skip_blocked: self.skip_blocked });
                let mut problems = vec![];
                if !bad.is_empty() { problems.push(format!("Not an enzyme: {}", bad.join(", "))); }
                if !names.is_empty() && r.per_enzyme.iter().all(|p| p.sites == 0) { problems.push(format!("These enzymes do not cut {}.", s.name)); }
                let items: Vec<BandItem> = r.fragments.iter().map(|f| BandItem { size: f.length as f64, count: None }).collect();
                Resolved {
                    label: label_or(format!("{} · {}{}", s.name, if names.is_empty() { "no enzyme".to_string() } else { names.join(" + ") }, if l.partial { " (partial)" } else { "" })),
                    ladder: false, bands: lit(&gel::with_intensity(&gel::merge_bands(&items), None)), problem: problems.join(" "),
                }
            }
        }
    }
    pub fn resolve_all(&self, seqs: &[SeqRef]) -> Vec<Resolved> { self.lanes.iter().map(|l| self.resolve(l, seqs)).collect() }

    /// The gel as `figures::gel_scene` wants it (also the numbers the on-screen picture is drawn from).
    pub fn spec(&self, resolved: &[Resolved]) -> figures::GelSpec {
        figures::GelSpec {
            lanes: resolved.iter().map(|r| figures::GelLane {
                label: Some(Value::String(r.label.clone())), kind: Some(if r.ladder { "ladder" } else { "sample" }.into()), empty: false,
                bands: r.bands.iter().map(|b| figures::GelBand { size: b.size, count: Some(b.count), intensity: Some(b.intensity) }).collect(),
            }).collect(),
            percent: Some(self.percent), stain: Some(STAINS[self.stain.min(2)].into()), ladder_labels: Some(self.ladder_labels),
            spread: Some(self.spread), exposure: Some(self.exposure),
        }
    }
    /// The picture as SVG text.
    pub fn svg(&self, resolved: &[Resolved]) -> Vec<u8> { clonebio_core::scene::to_svg(&figures::gel_scene(&self.spec(resolved))).into_bytes() }
    /// The picture as a PDF.
    pub fn pdf(&self, resolved: &[Resolved]) -> Vec<u8> { clonebio_core::scene::to_pdf(&[figures::gel_scene(&self.spec(resolved))]) }
}

fn lit(b: &[gel::LitBand]) -> Vec<Band> { b.iter().map(|x| Band { size: x.size, count: x.count, intensity: x.intensity }).collect() }

/// The labels of the "Gel" menu: "0.5%", "0.7%", "1%", ...
pub fn percent_labels() -> Vec<String> { gel::GELS.iter().map(|g| format!("{}%", js_num(g.percent))).collect() }
