//! What the workbench knows about one document, with no drawing: the selection, the enzyme lists and what is shown, the scan of every enzyme,
//! the digest set-up, find, and the history. Port of the state and logic in `main:app/js/views/workbench.js`. The tests in `tests/workbench.rs`
//! drive this directly.
use clonebio_core::{
    digest::{self, DigestOpts, DigestResult},
    dna,
    edit::Document,
    enzymelists::{self, CustomList},
    enzymes::{self, Enzyme, Site},
    find::{self, FindOpts},
    formats::{Doc, Feature},
    layout, methylation::{self, Marks, Methylation}, primers,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

pub type Range = (i64, i64);

/// A group of identical enzymes shown as one (`enzymes.prototypes` in the JS): the representative and the other names for the same site.
pub struct Proto { pub name: String, pub others: Vec<String> }

pub fn prototypes() -> &'static [Proto] {
    static P: OnceLock<Vec<Proto>> = OnceLock::new();
    P.get_or_init(|| {
        let mut groups: Vec<(String, Vec<&'static Enzyme>)> = vec![];
        let mut at: HashMap<String, usize> = HashMap::new();
        for e in enzymes::catalog() {
            let rc = dna::reverse_complement(&e.site);
            let l = e.site.len() as i64;
            let key = if e.site <= rc { format!("{}|{}|{}", e.site, e.top, e.bottom) } else { format!("{}|{}|{}", rc, l - e.bottom, l - e.top) };
            let i = *at.entry(key.clone()).or_insert_with(|| { groups.push((key, vec![])); groups.len() - 1 });
            groups[i].1.push(e);
        }
        let rank = |e: &Enzyme| if e.suppliers.contains('N') { 0 } else { 1 };
        groups.into_iter().map(|(_, mut g)| {
            g.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.name.len().cmp(&b.name.len())).then_with(|| enzymes::locale_compare(&a.name, &b.name)));
            Proto { name: g[0].name.clone(), others: g[1..].iter().map(|e| e.name.clone()).collect() }
        }).collect()
    })
}
pub fn proto_names() -> &'static HashSet<String> {
    static P: OnceLock<HashSet<String>> = OnceLock::new();
    P.get_or_init(|| prototypes().iter().map(|p| p.name.clone()).collect())
}
fn proto_others(name: &str) -> &'static [String] {
    static M: OnceLock<HashMap<&'static str, &'static [String]>> = OnceLock::new();
    M.get_or_init(|| prototypes().iter().map(|p| (p.name.as_str(), p.others.as_slice())).collect()).get(name).copied().unwrap_or(&[])
}

/// One enzyme and where it cuts this sequence (no sites: it does not cut).
#[derive(Clone)]
pub struct Row { pub enzyme: &'static Enzyme, pub sites: Vec<Site> }

/// A site with the methylation that blocks it.
#[derive(Clone)]
pub struct Annotated { pub site: Site, pub blocked: Vec<&'static str> }

/// A label on the map and in the sequence: enzymes that cut in the same place share one.
#[derive(Clone, Debug, PartialEq)]
pub struct MapSite { pub name: String, pub others: Vec<String>, pub pos: i64, pub cut_bottom: i64, pub from: i64, pub to: i64, pub count: usize }

/// What the selection stands for (`info` in the JS): a feature, or a restriction site.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Info { pub feature: Option<i64>, pub site: Option<(String, i64)>, pub enzyme: Option<String> }

pub struct CutRow { pub name: String, pub site: String, pub cuts: String, pub positions: String, pub star: bool, pub ends: String, pub sold: String, pub others: String, pub shown: bool, pub no_cut: bool }

pub struct FeatureRow { pub id: i64, pub name: String, pub kind: String, pub colour: Option<String>, pub location: String, pub length: String, pub direction: &'static str }

pub struct HistEntry { pub label: String, pub at: u64, pub doc: Doc, pub selection: Option<Range> }

#[derive(Default)]
pub struct DigestSetup { pub enzymes: Vec<String>, pub partial: bool, pub singles: bool }

#[derive(Default)]
pub struct FindState { pub query: String, pub both: bool, pub mismatches: String, pub hits: Vec<find::Hit>, pub at: Option<usize>, pub count: String, pub open: bool }

pub const BLOCK_TIP: &str = "Blocked by Dam/Dcm methylation if this DNA came from a dam+ / dcm+ strain";

pub fn feature_id(f: &Feature) -> i64 { f.id.as_ref().and_then(|v| v.as_i64()).unwrap_or(0) }
pub fn range_length(from: i64, to: i64, n: i64) -> i64 { if from <= to { to - from } else { n - from + to } }
/// The range a feature covers: its one location, or from the first start to the last end.
pub fn feature_range(f: &Feature) -> Range {
    match f.locations.as_slice() {
        [l] => (l.from, l.to),
        ls => (ls.iter().map(|l| l.from).min().unwrap_or(0), ls.iter().map(|l| l.to).max().unwrap_or(0)),
    }
}
pub fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

pub struct Model {
    pub doc: Doc,
    pub selection: Option<Range>,
    pub info: Info,
    pub filter: String,
    pub extra: BTreeSet<String>,
    pub hide: BTreeSet<String>,
    pub show_enzymes: bool,
    pub show_alts: bool,
    pub hidden_lists: Vec<String>,
    pub custom_lists: Vec<(CustomList, Vec<String>)>,
    pub digest: DigestSetup,
    pub find: FindState,
    pub history: Vec<HistEntry>,
    pub hist_at: usize,
    saved_at: Option<usize>,
    pub site_cursor: HashMap<String, usize>,
    /// "Top 50 sites shown ..." from the map, when there is one.
    pub cap_note: String,
    /// Counts every time the document is replaced (an edit, undo, history jump), so the stage panes know to rebuild.
    pub rev: u64,
    /// Reads lined up under this sequence (`state.tracks`), and the sequence they were aligned to.
    pub reads: Vec<ReadRow>,
    pub reads_for: String,
    pub reads_gen: u64,
    /// A message for the status bar for a while (`notify`): the text and whether it is a warning.
    pub notice: Option<(String, bool)>,
    scanned: Option<Vec<Row>>,
    marks: Option<Marks>,
}

impl Model {
    pub fn new(doc: Doc, start_dirty: bool) -> Model {
        let first = HistEntry { label: "Opened".into(), at: now_secs(), doc: doc.clone(), selection: None };
        Model {
            doc, selection: None, info: Info::default(), filter: "unique6".into(), extra: BTreeSet::new(), hide: BTreeSet::new(),
            show_enzymes: true, show_alts: false, hidden_lists: vec![], custom_lists: vec![], digest: DigestSetup::default(),
            find: FindState { both: true, mismatches: "0".into(), ..Default::default() }, history: vec![first], hist_at: 0,
            saved_at: if start_dirty { None } else { Some(0) }, site_cursor: HashMap::new(), cap_note: String::new(), rev: 0, reads: vec![], reads_for: String::new(), reads_gen: 0, notice: None, scanned: None, marks: None,
        }
    }
    pub fn n(&self) -> i64 { self.doc.seq.len() as i64 }
    pub fn is_dna(&self) -> bool { self.doc.molecule == "DNA" }
    pub fn is_protein(&self) -> bool { self.doc.molecule == "protein" }
    pub fn unit(&self) -> &'static str { if self.is_protein() { "aa" } else { "bp" } }
    pub fn dirty(&self) -> bool { self.saved_at != Some(self.hist_at) }
    /// Rename the sequence (its own name, kept in the file); the tab then has something to save.
    pub fn rename(&mut self, name: &str) { if self.doc.name != name { self.doc.name = name.to_string(); self.saved_at = None; self.rev += 1; } }
    pub fn mark_saved(&mut self) { self.saved_at = Some(self.hist_at); }
    pub fn notify(&mut self, msg: impl Into<String>, calm: bool) { self.notice = Some((msg.into(), !calm)); }

    // ---- the enzyme scan ----
    pub fn scan(&mut self) -> &Vec<Row> {
        if self.scanned.is_none() {
            let rows = if self.is_dna() {
                enzymes::catalog().iter().map(|e| Row { enzyme: e, sites: enzymes::find_sites(&self.doc.seq, self.doc.circular, e) }).filter(|r| !r.sites.is_empty()).collect()
            } else { vec![] };
            self.scanned = Some(rows);
        }
        self.scanned.as_ref().unwrap()
    }
    fn marks(&mut self) -> &Marks {
        if self.marks.is_none() { self.marks = Some(methylation::methylated(&self.doc.seq, self.doc.circular)); }
        self.marks.as_ref().unwrap()
    }
    /// Sites with the methylation that blocks them (Dam and Dcm both on, as the default setting).
    pub fn annotated(&mut self, x: &Row) -> Vec<Annotated> {
        let (n, name) = (self.doc.seq.len(), x.enzyme.name.clone());
        let marks = self.marks();
        x.sites.iter().map(|s| Annotated { site: s.clone(), blocked: methylation::blocked(n, s, &name, Methylation::default(), marks) }).collect()
    }
    pub fn offered(&self) -> Vec<(String, String)> { enzymelists::options(&self.hidden_lists, &self.custom_lists.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>()) }
    fn named(&mut self, names: &[String]) -> Vec<Row> {
        let all = self.scan().clone();
        names.iter().filter_map(|nm| enzymes::by_name(nm)).map(|e| all.iter().find(|x| x.enzyme.name == e.name).cloned().unwrap_or(Row { enzyme: e, sites: vec![] })).collect()
    }
    /// The enzymes a list holds (those that cut, except for the Golden Gate list, where "does not cut" is the useful answer).
    pub fn base_enzymes(&mut self) -> Vec<Row> {
        let all = self.scan().clone();
        let one: Vec<Row> = all.iter().filter(|x| proto_names().contains(&x.enzyme.name) && !enzymes::is_mod_dependent(&x.enzyme.name)).cloned().collect();
        match self.filter.as_str() {
            "unique6" => one.into_iter().filter(|x| x.sites.len() == 1 && x.enzyme.site.len() >= 6).collect(),
            "unique" => one.into_iter().filter(|x| x.sites.len() == 1).collect(),
            "dual" => one.into_iter().filter(|x| x.sites.len() <= 2).collect(),
            "preset" => {
                let set: HashSet<&String> = enzymelists::enzyme_sets().iter().find(|s| s.id == "common-lab").map(|s| s.enzymes.iter().collect()).unwrap_or_default();
                all.into_iter().filter(|x| set.contains(&x.enzyme.name)).collect()
            }
            "neb" => all.into_iter().filter(|x| x.enzyme.suppliers.contains('N')).collect(),
            "gg" => { let names: Vec<String> = enzymelists::GG.iter().map(|s| s.to_string()).collect(); self.named(&names) }
            f => {
                let list = self.custom_lists.iter().find(|(c, _)| format!("list:{}", c.id) == f).map(|(_, l)| l.clone());
                match list { Some(l) => self.named(&l), None => vec![] }
            }
        }
    }
    /// What is shown: the list, plus enzymes ticked that are not in it, minus ones unticked.
    pub fn visible_enzymes(&mut self) -> Vec<Row> {
        let hide = self.hide.clone();
        let mut base: Vec<Row> = self.base_enzymes().into_iter().filter(|x| !x.sites.is_empty() && !hide.contains(&x.enzyme.name)).collect();
        let have: HashSet<String> = base.iter().map(|x| x.enzyme.name.clone()).collect();
        let extra = self.extra.clone();
        let more: Vec<Row> = self.scan().iter().filter(|x| extra.contains(&x.enzyme.name) && !have.contains(&x.enzyme.name)).cloned().collect();
        base.extend(more);
        base
    }
    pub fn set_filter(&mut self, f: &str) { self.filter = f.to_string(); self.extra.clear(); self.hide.clear(); }
    /// Ticking or unticking changes only that enzyme; the list itself stays as chosen.
    pub fn tick_enzyme(&mut self, name: &str, on: bool) {
        let in_list = self.base_enzymes().iter().any(|x| x.enzyme.name == name);
        if on { if in_list { self.hide.remove(name); } else { self.extra.insert(name.to_string()); } }
        else if in_list { self.hide.insert(name.to_string()); } else { self.extra.remove(name); }
    }
    pub fn hide_enzyme(&mut self, name: &str) { self.hide.insert(name.to_string()); self.extra.remove(name); }

    /// The labels for the map and the sequence: enzymes that cut in the same place share one, with the other names for the site optionally after.
    pub fn map_sites(&mut self) -> Vec<MapSite> {
        let shown = if self.show_enzymes { self.visible_enzymes() } else { vec![] };
        struct G { pos: i64, bottom: i64, from: i64, to: i64, names: Vec<String>, others: BTreeSet<String>, count: usize }
        let mut groups: Vec<((i64, i64), G)> = vec![];
        for x in &shown {
            for a in self.annotated(x) {
                let key = (a.site.cut_top, a.site.cut_bottom);
                let i = match groups.iter().position(|(k, _)| *k == key) {
                    Some(i) => i,
                    None => { groups.push((key, G { pos: a.site.cut_top, bottom: a.site.cut_bottom, from: a.site.from, to: a.site.to, names: vec![], others: BTreeSet::new(), count: x.sites.len() })); groups.len() - 1 }
                };
                groups[i].1.names.push(format!("{}{}", x.enzyme.name, if a.blocked.is_empty() { "" } else { "*" }));
                if self.show_alts { for o in proto_others(&x.enzyme.name) { groups[i].1.others.insert(o.clone()); } }
            }
        }
        let mut out: Vec<MapSite> = groups.into_iter().map(|(_, g)| {
            let mut names = g.names.clone(); names.sort(); names.dedup();
            let plain: HashSet<String> = names.iter().map(|n| n.replacen('*', "", 1)).collect();
            let others = g.others.iter().filter(|o| !plain.contains(*o)).take(4).cloned().collect();
            MapSite { name: names.join(" · "), others, pos: g.pos, cut_bottom: g.bottom, from: g.from, to: g.to, count: g.count }
        }).collect();
        out.sort_by_key(|s| s.pos);
        out
    }

    /// The rows of the Cuts tab; `search` is lower-case, from the box.
    pub fn cut_rows(&mut self, search: &str) -> Vec<CutRow> {
        let shown: HashSet<String> = self.visible_enzymes().iter().map(|x| x.enzyme.name.clone()).collect();
        let scanned = self.scan().clone();
        let mut list: Vec<Row> = if !search.is_empty() {
            scanned.iter().filter(|x| x.enzyme.name.to_lowercase().contains(search) || x.enzyme.site.to_lowercase().contains(search)).cloned().collect()
        } else {
            let mut by: Vec<Row> = self.base_enzymes();
            let have: HashSet<String> = by.iter().map(|x| x.enzyme.name.clone()).collect();
            for x in &scanned { if self.extra.contains(&x.enzyme.name) && !have.contains(&x.enzyme.name) { by.push(x.clone()); } }
            by
        };
        let k = |x: &Row| if x.sites.is_empty() { 99 } else { x.sites.len() };
        list.sort_by(|a, b| k(a).cmp(&k(b)).then_with(|| enzymes::locale_compare(&a.enzyme.name, &b.enzyme.name)));
        let mut rows = vec![];
        for x in &list {
            let mut ann = self.annotated(x);
            ann.sort_by_key(|a| a.site.cut_top);
            let pos: Vec<String> = ann.iter().map(|a| format!("{}{}", a.site.cut_top, if a.blocked.is_empty() { "" } else { "*" })).collect();
            rows.push(CutRow {
                name: x.enzyme.name.clone(), site: x.enzyme.site.clone(),
                cuts: if x.sites.is_empty() { "0 (does not cut)".into() } else { x.sites.len().to_string() },
                positions: format!("{}{}", pos.iter().take(12).cloned().collect::<Vec<_>>().join(", "), if pos.len() > 12 { ", …" } else { "" }),
                star: ann.iter().any(|a| !a.blocked.is_empty()), ends: end_text(x.enzyme),
                sold: x.enzyme.suppliers.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" "),
                others: proto_others(&x.enzyme.name).iter().take(6).cloned().collect::<Vec<_>>().join(", "),
                shown: shown.contains(&x.enzyme.name), no_cut: x.sites.is_empty(),
            });
        }
        if !search.is_empty() {
            let cut: HashSet<&str> = scanned.iter().map(|x| x.enzyme.name.as_str()).collect();
            for e in enzymes::catalog() {
                if (e.name.to_lowercase().contains(search) || e.site.to_lowercase().contains(search)) && !cut.contains(e.name.as_str()) {
                    rows.push(CutRow { name: e.name.clone(), site: e.site.clone(), cuts: "0 (does not cut)".into(), positions: String::new(), star: false, ends: enzymes::overhang_kind(e).to_string(), sold: e.suppliers.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" "), others: String::new(), shown: false, no_cut: true });
                }
            }
        }
        rows
    }

    /// Clicking an enzyme row goes to its next site (the same enzyme again goes on to the one after).
    pub fn visit_next_site(&mut self, name: &str) -> Option<String> {
        let x = self.scan().iter().find(|x| x.enzyme.name == name)?.clone();
        let mut sorted = x.sites.clone();
        sorted.sort_by_key(|s| s.cut_top);
        let k = self.site_cursor.get(name).map(|c| (c + 1) % sorted.len()).unwrap_or(0);
        self.site_cursor.insert(name.to_string(), k);
        let label = format!("{}{}", name, if sorted.len() > 1 { format!(" ({} of {})", k + 1, sorted.len()) } else { String::new() });
        let pos = sorted[k].cut_top;
        self.select(Some((pos, pos)), Info { site: Some((label.clone(), pos)), enzyme: Some(name.to_string()), ..Default::default() });
        self.notify(format!("{} cuts after base {}. Shift-click another site to select and copy between them.", label, crate::fmt_int(pos as usize)), true);
        Some(label)
    }

    // ---- selection ----
    pub fn select(&mut self, range: Option<Range>, info: Info) { self.selection = range; self.info = info; }
    pub fn select_feature(&mut self, id: i64) -> Option<Range> {
        let f = self.doc.features.iter().find(|f| feature_id(f) == id)?.clone();
        let r = feature_range(&f);
        self.select(Some(r), Info { feature: Some(id), ..Default::default() });
        Some(r)
    }
    pub fn select_all(&mut self) { let n = self.n(); self.select(Some((0, n)), Info::default()); }
    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection?;
        if a == b { return None; }
        let s = &self.doc.seq;
        let (a, b) = (a.max(0) as usize, (b.max(0) as usize).min(s.len()));
        Some(if a <= b { s[a..b].to_string() } else { format!("{}{}", &s[a..], &s[..b]) })
    }
    /// Left and Right walk the annotations in order of position (`a11y.neighbour`).
    pub fn step_feature(&mut self, dir: i64) -> Option<Range> {
        let mut list: Vec<(i64, i64)> = self.doc.features.iter().map(|f| (feature_range(f).0, feature_id(f))).collect();
        list.sort();
        if list.is_empty() { return None; }
        let at = self.info.feature.and_then(|id| list.iter().position(|x| x.1 == id));
        let i = match at { Some(i) => (i as i64 + dir).rem_euclid(list.len() as i64) as usize, None => if dir > 0 { 0 } else { list.len() - 1 } };
        self.select_feature(list[i].1)
    }

    pub fn feature_rows(&self, search: &str) -> Vec<FeatureRow> {
        let n = self.n();
        let mut list: Vec<&Feature> = self.doc.features.iter().filter(|f| search.is_empty() || f.name.to_lowercase().contains(search) || f.r#type.to_lowercase().contains(search)).collect();
        list.sort_by_key(|f| f.locations.iter().map(|l| l.from).min().unwrap_or(0));
        list.into_iter().map(|f| {
            let len: i64 = f.locations.iter().map(|l| range_length(l.from, l.to, n)).sum();
            FeatureRow { id: feature_id(f), name: f.name.clone(), kind: f.r#type.clone(), colour: f.color.clone(),
                location: layout::locations_text(&f.locations.iter().map(|l| (l.from, l.to)).collect::<Vec<_>>(), n),
                length: format!("{} {}", crate::fmt_int(len.max(0) as usize), self.unit()), direction: if f.strand > 0 { "forward" } else if f.strand < 0 { "reverse" } else { "—" } }
        }).collect()
    }
    pub fn feature_count_text(&self) -> String { let k = self.doc.features.len(); format!("{} annotation{}", k, if k == 1 { "" } else { "s" }) }

    // ---- the digest ----
    pub fn digest_result(&self) -> DigestResult {
        digest::digest(&self.doc.seq, self.doc.circular, &self.digest.enzymes, DigestOpts { partial: self.digest.partial, ..Default::default() })
    }
    /// Notes shown above the table, including "None of these enzymes cut this sequence."
    pub fn digest_notes(&self, r: &DigestResult) -> Vec<String> {
        let mut v = r.notes.clone();
        if !self.digest.enzymes.is_empty() && r.per_enzyme.iter().filter(|p| p.sites == 0).count() == self.digest.enzymes.len() { v.push("None of these enzymes cut this sequence.".into()); }
        v
    }
    /// Chip small text: "1 site", "no sites" (warn).
    pub fn digest_chip_label(r: &DigestResult, name: &str) -> Option<(String, bool)> {
        r.per_enzyme.iter().find(|p| p.name == name).map(|p| (if p.sites == 0 { "no sites".to_string() } else { format!("{} site{}", p.sites, if p.sites == 1 { "" } else { "s" }) }, p.sites == 0))
    }
    /// Click a fragment row: select it (a whole-molecule piece selects everything).
    pub fn select_fragment(&mut self, id: usize) -> bool {
        let r = self.digest_result();
        let n = self.n();
        let Some(f) = r.fragments.iter().find(|f| f.id == id) else { return false };
        if f.uncut == Some(true) { return false; }
        let range = if f.from == f.to { (0, n) } else { (f.from, if f.to == 0 { n } else { f.to }) };
        self.select(Some(range), Info::default());
        true
    }
    /// "How this was worked out", fixed-rule sentences; not for a partial digest.
    pub fn explain(&self, r: &DigestResult) -> Option<String> {
        if r.partial || r.fragments.is_empty() { return None; }
        let ctx = serde_json::json!({ "doc": serde_json::to_value(&self.doc).ok()?, "result": serde_json::to_value(r).ok()? });
        let ex = clonebio_core::explain::explain_digest(&ctx).ok()?;
        if ex.sentences.is_empty() { None } else { Some(ex.text) }
    }
    /// What "Show on gel" sends: document name, enzymes, partial, singles; or the message when nothing is chosen.
    pub fn gel_setup(&self) -> Result<(String, Vec<String>, bool, bool), &'static str> {
        if self.digest.enzymes.is_empty() { return Err("Add at least one enzyme first."); }
        Ok((self.doc.name.clone(), self.digest.enzymes.clone(), self.digest.partial, self.digest.singles))
    }

    // ---- the status bar ----
    /// The wording of the melting-temperature method for a selection (the status bar's tooltip), or nothing.
    pub fn status_tip(&self) -> String {
        match (self.selection, self.is_dna(), self.selected_text()) {
            (Some((a, b)), true, Some(s)) if a != b => primers::dna_facts(&s, &primers::conditions(&serde_json::json!({}))).method,
            _ => String::new(),
        }
    }
    pub fn status_text(&self) -> String {
        let n = self.n();
        let fmt = |k: i64| crate::fmt_int(k.max(0) as usize);
        match self.selection {
            None => {
                if self.is_protein() { format!("{} aa", fmt(n)) }
                else if n > 0 { format!("GC {:.1}%{}", dna::gc_fraction(&self.doc.seq) * 100.0, if self.cap_note.is_empty() { String::new() } else { format!(" · * {}", self.cap_note) }) }
                else { String::new() }
            }
            Some((a, b)) if a == b => format!("Cursor {}", layout::range_text(a, b, n)),
            Some((a, b)) => {
                let mut t = format!("Selected {} · {} {}", layout::range_text(a, b, n), fmt(range_length(a, b, n)), self.unit());
                if self.is_dna() {
                    if let Some(s) = self.selected_text() {
                        let f = primers::dna_facts(&s, &primers::conditions(&serde_json::json!({})));
                        t += &format!(" · GC {:.1}%", f.gc);
                        if f.tm.is_finite() { t += &format!(" · Tm {:.1} °C", f.tm); }
                    }
                }
                t
            }
        }
    }

    // ---- find ----
    pub fn run_find(&mut self, from_selection: bool) {
        self.find.hits.clear(); self.find.at = None; self.find.count.clear();
        let q = self.find.query.trim().to_string();
        if q.is_empty() { return; }
        let n = self.n();
        if q.chars().all(|c| c.is_ascii_digit()) {
            let k: i64 = q.parse().unwrap_or(0);
            if k >= 1 && k <= n { self.select(Some((k - 1, k)), Info::default()); self.find.count = format!("base {k}"); } else { self.find.count = format!("outside 1–{n}"); }
            return;
        }
        let Ok(d) = Document::from_formats(&self.doc) else { return };
        let mis: f64 = self.find.mismatches.trim().parse().unwrap_or(0.0);
        self.find.hits = find::find_all(&d, &q, Some(FindOpts { both_strands: self.find.both && self.is_dna(), mismatches: mis }));
        if self.find.hits.is_empty() { self.find.count = "no matches".into(); return; }
        let from = if from_selection { self.selection.map(|s| s.1).unwrap_or(0) } else { 0 };
        self.find.at = Some(self.find.hits.iter().position(|h| h.from >= from).unwrap_or(0));
        self.go_hit(0);
    }
    pub fn go_hit(&mut self, step: i64) -> Option<Range> {
        let len = self.find.hits.len() as i64;
        if len == 0 { return None; }
        let at = (self.find.at.unwrap_or(0) as i64 + step).rem_euclid(len) as usize;
        self.find.at = Some(at);
        let h = self.find.hits[at].clone();
        self.select(Some((h.from, h.to)), Info::default());
        self.find.count = format!("{} of {}{}{}", at + 1, len,
            if self.is_dna() { if h.strand < 0 { " · bottom strand (reverse complement)" } else { " · top strand" } } else { "" },
            if h.mismatches > 0 { format!(" · {} differ", h.mismatches) } else { String::new() });
        Some((h.from, h.to))
    }
    /// Opening Find: a short selection becomes the query.
    pub fn open_find(&mut self) {
        self.find.open = true;
        if let (Some((a, b)), Some(t)) = (self.selection, self.selected_text()) { if a < b && b - a <= 60 { self.find.query = t; } }
        if !self.find.query.is_empty() { self.run_find(false); }
    }

    // ---- history ----
    /// Put a new document in place as one step of the history (an edit, or annotations added).
    pub fn commit(&mut self, next: Doc, label: &str) {
        self.history.truncate(self.hist_at + 1);
        if self.saved_at.is_some_and(|s| s > self.hist_at) { self.saved_at = None; }
        self.history.push(HistEntry { label: label.to_string(), at: now_secs(), doc: next.clone(), selection: self.selection });
        self.hist_at = self.history.len() - 1;
        self.install(next);
    }
    fn install(&mut self, next: Doc) { self.rev += 1; self.doc = next; self.scanned = None; self.marks = None; self.find.hits.clear(); self.find.at = None; self.find.count.clear(); }
    pub fn goto(&mut self, i: usize) -> bool {
        if i >= self.history.len() { return false; }
        self.hist_at = i;
        let (d, s) = (self.history[i].doc.clone(), self.history[i].selection);
        self.install(d); self.selection = s; self.info = Info::default();
        true
    }
    pub fn undo(&mut self) -> bool { self.hist_at > 0 && self.goto(self.hist_at - 1) }
    pub fn redo(&mut self) -> bool { self.hist_at + 1 < self.history.len() && self.goto(self.hist_at + 1) }
    pub fn can_undo(&self) -> bool { self.hist_at > 0 }
    pub fn can_redo(&self) -> bool { self.hist_at + 1 < self.history.len() }
    /// Add annotations found by feature detection (or the like); ids and colours are given as the JS `commitFeatures` does.
    pub fn add_features(&mut self, add: Vec<Feature>, label: &str) {
        let mut doc = self.doc.clone();
        let mut max = doc.features.iter().map(feature_id).max().unwrap_or(0);
        for mut f in add {
            max += 1; f.id = Some(serde_json::Value::from(max));
            if f.color.as_deref().is_none_or(str::is_empty) { f.color = Some(clonebio_core::formats::color_for_type(&f.r#type).to_string()); }
            doc.features.push(f);
        }
        self.commit(doc, label);
    }
    pub fn delete_feature(&mut self, id: i64) {
        let mut doc = self.doc.clone();
        doc.features.retain(|f| feature_id(f) != id);
        self.commit(doc, "Changed annotations");
        self.select(None, Info::default());
    }
    pub fn toggle_topology(&mut self) -> Result<(), &'static str> {
        if self.doc.circular && self.doc.features.iter().any(|f| f.locations.iter().any(|l| l.from > l.to)) { return Err("Some features run over the origin, so this cannot be made linear yet."); }
        let mut d = self.doc.clone(); d.circular = !d.circular;
        let label = if d.circular { "Made circular" } else { "Made linear" };
        self.commit(d, label);
        Ok(())
    }
}

/// "5' 4 nt" / "3' 2 nt" / "blunt" (the Ends column).
pub fn end_text(e: &Enzyme) -> String {
    let o = enzymes::overhang_of(e);
    if o != 0 { format!("{} {} nt", enzymes::overhang_kind(e), o.abs()) } else { enzymes::overhang_kind(e).to_string() }
}

/// "HH:MM:SS" of a time in seconds (UTC: the standard library has no local time zone).
pub fn clock(at: u64) -> String { format!("{:02}:{:02}:{:02}", (at / 3600) % 24, (at / 60) % 60, at % 60) }

/// One aligned read in the Align tab.
#[derive(Clone, Debug)]
pub struct ReadRow { pub id: u64, pub name: String, pub visible: bool, pub reversed: bool, pub track: clonebio_core::tracks::Track }

impl Model {
    /// `addAligned`: line reads up under this sequence (overlap alignment, either strand). Returns how many were added.
    pub fn add_reads(&mut self, list: &[(String, String)]) -> usize {
        let mut added = 0;
        if self.reads_for != self.doc.seq { self.reads.clear(); self.reads_for = self.doc.seq.clone(); }
        for (name, seq) in list {
            let seq: String = seq.to_uppercase().chars().filter(|c| "ACGTRYSWKMBDHVN".contains(*c)).collect();
            if seq.is_empty() { continue }
            match clonebio_core::align::read_against_reference(&self.doc.seq, &seq, &clonebio_core::align::Options::overlap()) {
                Ok(p) => {
                    let id = self.reads.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                    let nm = if name.is_empty() { format!("read {id}") } else { name.clone() };
                    self.reads.push(ReadRow { id, name: nm, visible: true, reversed: p.reversed == Some(true), track: clonebio_core::tracks::from_rows(&p.a, &p.b) });
                    added += 1;
                }
                Err(e) => self.notify(format!("{}: {e}", if name.is_empty() { "A sequence" } else { name }), false),
            }
        }
        self.reads_gen += 1;
        added
    }
    /// The reads that are switched on, as the panes draw them.
    pub fn visible_reads(&self) -> Vec<crate::views::seqview::ReadTrack> {
        self.reads.iter().filter(|r| r.visible).map(|r| crate::views::seqview::ReadTrack { name: r.name.clone(), covered: (r.track.covered[0], r.track.covered[1]), cells: r.track.cells.chars().collect(), ins: r.track.ins.clone() }).collect()
    }
    /// The sequence changed, so the reads no longer line up: they go (`installDoc`).
    pub fn drop_stale_reads(&mut self) -> bool {
        if !self.reads.is_empty() && self.reads_for != self.doc.seq { self.reads.clear(); self.reads_gen += 1; self.notify("The sequence changed, so the aligned reads were removed.", false); true } else { false }
    }
}
