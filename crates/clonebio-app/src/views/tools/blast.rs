//! The BLAST pane (`main:app/js/views/blast-pane.js`): search NCBI's public database with the whole sequence or the selected part.
//! Pressing "Send to NCBI and search" is the only thing that sends anything. The search runs through `clonebio_net::blast` on a
//! background thread; this view only shows its stages and its results.
use super::{kit::{self, Cell, Detail}, pane_page, Pane, PaneHost};
use crate::{theme::{self, pal}, widgets::Btn};
use clonebio_net::{blast::{Client, Outcome, Query, SystemClock}, transport::UreqTransport};
use eframe::egui::{self, Ui};
use serde_json::Value;
use std::{collections::HashSet, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex}};

/// What is searched: `getQuery()` of the JS.
#[derive(Clone, Debug, PartialEq)]
pub struct BlastQuery { pub seq: String, pub label: String, pub protein: bool }

/// The query of a host: the selected bases when there are any, else the whole sequence.
pub fn query_of(host: &dyn PaneHost) -> BlastQuery {
    let d = host.doc();
    let seq: String = match host.selection() { Some((a, b)) if b > a && b <= d.seq.len() => d.seq[a..b].to_string(), _ => d.seq.clone() };
    BlastQuery { seq, label: d.name.clone(), protein: d.molecule == "protein" }
}

pub fn programs(protein: bool) -> Vec<(&'static str, &'static str)> {
    if protein { vec![("blastp", "blastp (protein against protein)")] }
    else { vec![("megablast", "Megablast (very similar sequences)"), ("blastn", "blastn (somewhat similar sequences)")] }
}
pub fn databases(protein: bool) -> Vec<(&'static str, &'static str)> {
    if protein { vec![("nr", "nr (all non-redundant proteins)"), ("swissprot", "Swiss-Prot (curated)")] }
    else { vec![("core_nt", "Core nucleotide (core_nt)"), ("refseq_select", "RefSeq Select (refseq_select)")] }
}
/// The progress line for a stage of the search.
pub fn progress_text(stage: &str, rid: Option<&str>, seconds: Option<i64>) -> String {
    match stage {
        "sending" => "Sending to NCBI…".into(),
        "reading" => "Reading the results…".into(),
        _ => format!("Searching at NCBI (search {}, {} s). This usually takes from a few seconds to a few minutes.", rid.unwrap_or(""), seconds.unwrap_or(0)),
    }
}
/// `Number.prototype.toExponential(1)`.
pub fn exp1(v: f64) -> String {
    let s = format!("{:.1e}", v);
    match s.split_once('e') { Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"), _ => s }
}
fn jf(v: &Value, k: &str) -> Option<f64> { v.get(k).and_then(Value::as_f64) }
fn js(v: &Value, k: &str) -> String { match v.get(k) { Some(Value::String(s)) => s.clone(), Some(Value::Null) | None => String::new(), Some(o) => o.to_string() } }
fn n2s(x: Option<f64>) -> String { x.map(|x| if x.fract() == 0.0 { format!("{}", x as i64) } else { x.to_string() }).unwrap_or_default() }
/// `Math.round`.
fn round(x: f64) -> f64 { (x + 0.5).floor() }
/// One row of the hit table: match, organism, cover, identity, E value, score, accession.
pub fn hit_row(h: &Value, qlen: f64) -> [String; 7] {
    let s = h.get("hsps").and_then(|a| a.get(0)).cloned().unwrap_or(Value::Null);
    let qf = jf(&s, "queryFrom").unwrap_or(0.0);
    let cover = if qf != 0.0 { round(((jf(&s, "queryTo").unwrap_or(0.0) - qf + 1.0) / qlen) * 100.0) } else { 0.0 };
    let len = jf(&s, "length").unwrap_or(0.0);
    let ident = if len != 0.0 { round(jf(&s, "identity").unwrap_or(0.0) / len * 1000.0) / 10.0 } else { 0.0 };
    [js(h, "title"), js(h, "organism"), format!("{cover}%"), format!("{ident}%"), jf(&s, "evalue").map(exp1).unwrap_or_default(), jf(&s, "bits").map(|b| format!("{}", round(b))).unwrap_or_default(), js(h, "accession")]
}
/// The heading and text of one alignment (`alnHtml`); `None` when it has no letters.
pub fn aln(s: &Value) -> Option<(String, String)> {
    let q: Vec<char> = js(s, "qseq").chars().collect();
    if q.is_empty() { return None; }
    let m: Vec<char> = js(s, "midline").chars().collect();
    let h: Vec<char> = js(s, "hseq").chars().collect();
    let gaps = jf(s, "gaps").unwrap_or(0.0);
    let head = format!("Query {}–{} · match {}–{}{} · {}/{} identical{}", n2s(jf(s, "queryFrom")), n2s(jf(s, "queryTo")), n2s(jf(s, "hitFrom")), n2s(jf(s, "hitTo")),
        if js(s, "strand") == "-" { " · opposite strand" } else { "" }, n2s(jf(s, "identity")), n2s(jf(s, "length")), if gaps != 0.0 { format!(", {} gaps", n2s(Some(gaps))) } else { String::new() });
    let mut pre = String::new();
    let sl = |v: &Vec<char>, i: usize| -> String { v.iter().skip(i).take(60).collect() };
    let mut i = 0;
    while i < q.len() { pre.push_str(&format!("Query  {}\n       {}\nMatch  {}\n\n", sl(&q, i), sl(&m, i), sl(&h, i))); i += 60; }
    Some((head, pre))
}

#[derive(Default)]
struct Shared { progress: Mutex<String>, done: Mutex<Option<Result<Outcome, String>>>, cancel: AtomicBool }

pub struct BlastPane {
    pub prog: String, pub db: String, pub running: bool, pub result: Option<Outcome>, pub error: String, pub progress: String,
    pub open_hits: HashSet<usize>, shared: Option<Arc<Shared>>, query_len: f64,
}

impl Default for BlastPane {
    fn default() -> Self { BlastPane { prog: "megablast".into(), db: String::new(), running: false, result: None, error: String::new(), progress: String::new(), open_hits: HashSet::new(), shared: None, query_len: 0.0 } }
}

impl BlastPane {
    /// Make the program and database valid for this query (the start of `draw()` in the JS).
    pub fn normalise(&mut self, protein: bool) {
        if !programs(protein).iter().any(|p| p.0 == self.prog) { self.prog = programs(protein)[0].0.into(); }
        let dbs = databases(protein);
        if !dbs.iter().any(|d| d.0 == self.db) { self.db = dbs[0].0.into(); }
    }
    /// The request this pane would send.
    pub fn request(&self, q: &BlastQuery) -> Query {
        Query { seq: q.seq.clone(), program: Some(if q.protein { "blastp".into() } else if self.prog == "megablast" { "blastn".into() } else { self.prog.clone() }), database: Some(self.db.clone()), megablast: Some(self.prog == "megablast"), hits: None }
    }
    /// Start the search on a background thread.
    pub fn run(&mut self, ctx: &egui::Context, q: &BlastQuery, email: String) {
        let shared = Arc::new(Shared::default());
        self.running = true; self.error.clear(); self.result = None; self.open_hits.clear(); self.query_len = q.seq.len() as f64;
        self.progress = progress_text("sending", None, None);
        *shared.progress.lock().unwrap() = self.progress.clone();
        let query = self.request(q);
        let (sh, c) = (shared.clone(), ctx.clone());
        std::thread::spawn(move || {
            let tr = UreqTransport::new();
            let clock = SystemClock;
            let mut client = Client::new(&tr, &clock);
            client.email = email;
            let r = client.run(&query, &mut |p| { *sh.progress.lock().unwrap() = progress_text(p.stage, p.rid.as_deref(), p.seconds); c.request_repaint(); }, &|| sh.cancel.load(Ordering::SeqCst));
            *sh.done.lock().unwrap() = Some(r);
            c.request_repaint();
        });
        self.shared = Some(shared);
    }
    pub fn cancel(&mut self) {
        if let Some(s) = self.shared.take() { s.cancel.store(true, Ordering::SeqCst); }
        self.running = false; self.error = "Cancelled.".into();
    }
    /// Pick up what the thread has reported.
    pub fn poll(&mut self) {
        let Some(s) = self.shared.clone() else { return };
        self.progress = s.progress.lock().unwrap().clone();
        let done = s.done.lock().unwrap().take();
        if let Some(r) = done {
            self.shared = None; self.running = false;
            match r { Ok(o) => self.result = Some(o), Err(e) => self.error = if e.is_empty() { "The search could not be run: unknown error".into() } else { e } }
        }
    }
    /// Install a finished outcome (tests and screenshots).
    pub fn set_outcome(&mut self, o: Outcome, query_len: usize) { self.running = false; self.result = Some(o); self.query_len = query_len as f64; }
}

impl Pane for BlastPane {
    fn ui(&mut self, ui: &mut Ui, host: &mut dyn PaneHost) {
        self.poll();
        if self.running { ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)); }
        let q = query_of(host);
        self.normalise(q.protein);
        let p = pal(ui.ctx());
        let email = host.email();
        let ectx = ui.ctx().clone();
        pane_page(ui, "blast", 1000.0, |ui| {
            kit::h2(ui, "BLAST", 18.0);
            ui.add_space(6.0);
            let nb = format!(" ({} {}) with NCBI's public sequence database. ", kit::num(q.seq.chars().count() as f64), if q.protein { "amino acids" } else { "bases" });
            if q.label.is_empty() {
                kit::runs(ui, &[("Compare this sequence", false), (&nb, false), ("This sends the sequence text over the internet to NCBI (blast.ncbi.nlm.nih.gov), and nothing else.", true), (" Do not use it for sequences that are confidential or must not leave your computer.", false)], 13.0, p.muted, 19.5);
            } else {
                kit::runs(ui, &[("Compare ", false), (&q.label, true), (&nb, false), ("This sends the sequence text over the internet to NCBI (blast.ncbi.nlm.nih.gov), and nothing else.", true), (" Do not use it for sequences that are confidential or must not leave your computer.", false)], 13.0, p.muted, 19.5);
            }
            let progs: Vec<(String, String)> = programs(q.protein).into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            let dbs: Vec<(String, String)> = databases(q.protein).into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            ui.add_space(12.0);
            let (mut prog, mut db) = (self.prog.clone(), self.db.clone());
            let cols = kit::cols_for(ui.available_width(), 240.0, 18.0).min(2);
            let w = (ui.available_width() - 18.0 * (cols as f32 - 1.0)) / cols as f32;
            let cell = |ui: &mut Ui, label: &str, id: &str, val: &mut String, o: &Vec<(String, String)>| {
                ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(w); kit::labeled(ui, label, |ui| { kit::select(ui, id, val, o); }); });
            };
            if cols >= 2 { ui.horizontal_top(|ui| { ui.spacing_mut().item_spacing.x = 18.0; cell(ui, "Program", "bl-prog", &mut prog, &progs); cell(ui, "Database", "bl-db", &mut db, &dbs); }); }
            else { cell(ui, "Program", "bl-prog", &mut prog, &progs); ui.add_space(12.0); cell(ui, "Database", "bl-db", &mut db, &dbs); }
            self.prog = prog; self.db = db;
            ui.add_space(12.0);
            kit::actions(ui, |ui| {
                if self.running { if Btn::new("Cancel").show(ui).clicked() { self.cancel(); } }
                else if Btn::new("Send to NCBI and search").primary().size(14.0, 18.0, 8.0).enabled(q.seq.chars().count() >= 7).show(ui).clicked() { self.run(&ectx, &q, email.clone()); }
            });
            if self.running { ui.add_space(8.0); kit::para(ui, &self.progress, theme::font(14.0), p.muted, 21.0); }
            if !self.error.is_empty() { ui.add_space(8.0); kit::error(ui, &self.error); }
            if let Some(o) = self.result.clone() { self.results(ui, &o); }
        });
    }
}

impl BlastPane {
    fn results(&mut self, ui: &mut Ui, o: &Outcome) {
        let p = pal(ui.ctx());
        let hits: &[Value] = o.results.as_ref().map(|r| r.hits.as_slice()).unwrap_or(&[]);
        if o.none || hits.is_empty() {
            kit::h3(ui, "Results", 14.0, 22.0, 6.0);
            kit::para(ui, &format!("NCBI found no similar sequences. Search ID {}.", o.rid), theme::font(14.0), p.muted, 21.0);
            return;
        }
        let qlen = o.results.as_ref().and_then(|r| r.query_length.as_f64()).filter(|x| *x != 0.0).unwrap_or(self.query_len);
        kit::h3(ui, "Results", 14.0, 22.0, 6.0);
        kit::help(ui, &format!("{} sequences. Search ID {} (look it up at ncbi.nlm.nih.gov/blast for NCBI's own pages). Check hits yourself before relying on them.", hits.len(), o.rid));
        ui.add_space(8.0);
        let rows: Vec<Vec<Cell>> = hits.iter().map(|h| { let r = hit_row(h, qlen); vec![Cell::t(r[0].clone()), Cell::t(r[1].clone()), Cell::t(r[2].clone()), Cell::t(r[3].clone()), Cell::t(r[4].clone()), Cell::t(r[5].clone()), Cell::mono(r[6].clone())] }).collect();
        let details: Vec<Option<Detail>> = hits.iter().enumerate().map(|(i, h)| if self.open_hits.contains(&i) { Some(h.get("hsps").and_then(Value::as_array).map(|a| a.iter().take(3).filter_map(aln).collect()).unwrap_or_default()) } else { None }).collect();
        if let Some((r, _, _)) = kit::table_d(ui, "bl-table", &["Match", "Organism", "Cover", "Identity", "E value", "Score", "Accession"], &rows, 360.0, &details) {
            if !self.open_hits.remove(&r) { self.open_hits.insert(r); }
        }
    }
}
