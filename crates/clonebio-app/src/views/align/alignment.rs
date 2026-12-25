//! The Alignment tab: line up sequences and see where they match and differ. Port of `main:app/js/views/alignment-tab.js`,
//! `main:app/css/align-extra.css` and the `.al-*` rules of `views.css`.
//!
//! * reads   align each sequence to a reference (end gaps are free, reads are turned round if they fit the other way)
//! * global  align whole sequences end to end
//! * local   the best matching stretch of two sequences
//! * bam     the reads of a BAM file shown against a reference, with coverage and variants (the [`BamView`](super::bam::BamView))
//!
//! The left side sets the alignment up; the right shows the result: a summary card for each sequence, the alignment in wrapped blocks
//! with differences marked, a conservation bar, and a list of differences you can click to jump to. The alignment runs on a background
//! thread (the JS let the page paint "Aligning..." first).
use super::{bam::{self, BamFile, BamView, RefDoc}, data_table, error_banner, heading, item_frame, n, note_box, num_field, paint_scene, para, pill, rich, round1, slider, Request, Span};
use crate::{icons::{self, Icon}, state::AppCtx, theme::{self, mix, pal}, view::{View, ViewKind}, widgets::{self, Btn}};
use clonebio_core::{align::{self, Mode as AMode, Molecule, Options}, codonalign, dna, formats::{self, Doc, DocParts}, gencode, logo, phylo, scene::{self, Scene}};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui};
use std::sync::{mpsc::{channel, Receiver}, Arc, Mutex};

// ---------------------------------------------------------------- the model

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Reads, Global, Local, Bam }

/// The modes of the "How to line them up" list.
pub const MODES: [(Mode, &str, &str); 3] = [
    (Mode::Reads, "reads", "Against one reference (reads)"),
    (Mode::Global, "global", "Whole sequences, end to end"),
    (Mode::Local, "local", "Best matching part of two"),
];

/// Something that can be aligned: an open sequence, or one pasted or imported.
#[derive(Clone, Debug)]
pub struct Seq { pub key: String, pub name: String, pub seq: String, pub protein: bool, pub pasted: bool, pub source: &'static str }
impl Seq { pub fn unit(&self) -> &'static str { if self.protein { " aa" } else { " bp" } } }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scoring { pub match_: f64, pub mismatch: f64, pub gap_open: f64, pub gap_extend: f64 }
impl Default for Scoring { fn default() -> Self { Scoring { match_: 5.0, mismatch: -4.0, gap_open: 10.0, gap_extend: 0.5 } } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Reads, Global, Local }

/// An alignment result.
#[derive(Clone, Debug)]
pub struct AlignResult {
    pub kind: Kind,
    pub names: Vec<String>,
    pub rows: Vec<String>,
    pub turned: Vec<bool>,
    pub protein: bool,
    pub ref_key: Option<String>,
    pub reads: Vec<(String, String)>,
    pub keys: Vec<String>,
    pub score: Option<f64>,
    pub star: bool,
    pub codon: bool,
    pub notes: Vec<String>,
    pub offsets: Option<[usize; 2]>,
}

/// What a run needs, owned so it can go to a thread.
#[derive(Clone, Debug)]
pub struct Job { pub picked: Vec<Seq>, pub mode: Mode, pub ref_key: Option<String>, pub scoring: Scoring, pub codon: bool, pub table: i64 }

pub fn options(protein: bool, s: &Scoring, mode: AMode) -> Options {
    Options { mode, molecule: if protein { Molecule::Protein } else { Molecule::Dna }, match_score: s.match_, mismatch: s.mismatch, gap_open: s.gap_open, gap_extend: s.gap_extend, ..Default::default() }
}

/// Align as the tab does. `progress` gets "Aligning 2 of 5..." lines.
pub fn compute(job: &Job, progress: &dyn Fn(&str)) -> Result<AlignResult, String> {
    let picked = &job.picked;
    if picked.len() < 2 { return Err("Choose at least two sequences.".into()); }
    let protein = picked[0].protein;
    if picked.iter().any(|s| s.protein != protein) { return Err("DNA and protein sequences cannot be aligned to each other. Choose sequences of one kind.".into()); }
    let sc = &job.scoring;
    let global = options(protein, sc, AMode::Global);
    let pair = |a: &str, b: &str, o: &Options| align::pairwise(a, b, o).map(|r| (vec![r.a.clone(), r.b.clone()], r.score));
    match job.mode {
        Mode::Reads | Mode::Bam => {
            let ref_idx = job.ref_key.as_ref().and_then(|k| picked.iter().position(|s| &s.key == k)).unwrap_or(0);
            let reference = &picked[ref_idx];
            let reads: Vec<&Seq> = picked.iter().enumerate().filter(|(i, _)| *i != ref_idx).map(|(_, s)| s).collect();
            let overlap = options(protein, sc, AMode::Overlap);
            let (mut turned, mut seqs) = (vec![], vec![reference.seq.clone()]);
            for (i, r) in reads.iter().enumerate() {
                if reads.len() > 1 { progress(&format!("Aligning {} of {}\u{2026}", i + 1, reads.len())); }
                let p = align::read_against_reference(&reference.seq, &r.seq, &overlap)?;
                let rev = p.reversed == Some(true);
                turned.push(rev);
                seqs.push(if rev { dna::reverse_complement(&r.seq) } else { r.seq.clone() });
            }
            let (rows, score) = if reads.len() == 1 { pair(&reference.seq, &seqs[1], &global)? } else { (align::multiple(&seqs, &Options { center: Some(0), mode: AMode::Overlap, ..global.clone() })?.rows, f64::NAN) };
            let mut names = vec![reference.name.clone()];
            names.extend(reads.iter().map(|r| r.name.clone()));
            let mut t = vec![false]; t.extend(turned);
            Ok(AlignResult { kind: Kind::Reads, names, rows, turned: t, protein, ref_key: Some(reference.key.clone()), reads: reads.iter().map(|r| (r.name.clone(), r.seq.clone())).collect(), keys: vec![], score: if score.is_nan() { None } else { Some(score) }, star: false, codon: false, notes: vec![], offsets: None })
        }
        Mode::Global => {
            if picked.len() > 2 { progress(&format!("Aligning {} sequences\u{2026}", picked.len())); }
            let seqs: Vec<String> = picked.iter().map(|s| s.seq.clone()).collect();
            let codon = job.codon && !protein;
            let (rows, score, star, notes) = if codon {
                let c = codonalign::codon_align(&seqs, &codonalign::CodonAlignOpts { table: Some(job.table), gap_open: Some(sc.gap_open), gap_extend: Some(sc.gap_extend), ..Default::default() })?;
                (c.rows, None, false, c.notes)
            } else if picked.len() == 2 { let (r, s) = pair(&seqs[0], &seqs[1], &global)?; (r, Some(s), false, vec![]) }
            else { let p = align::progressive(&seqs, &global)?; (p.rows, None, p.star == Some(true), vec![]) };
            Ok(AlignResult { kind: Kind::Global, names: picked.iter().map(|s| s.name.clone()).collect(), rows, turned: vec![], protein, ref_key: None, reads: vec![], keys: picked.iter().map(|s| s.key.clone()).collect(), score, star, codon, notes, offsets: None })
        }
        Mode::Local => {
            if picked.len() != 2 { return Err("A local alignment compares exactly two sequences. Tick two.".into()); }
            let r = align::pairwise(&picked[0].seq, &picked[1].seq, &options(protein, sc, AMode::Local))?;
            Ok(AlignResult { kind: Kind::Local, names: picked.iter().map(|s| s.name.clone()).collect(), rows: vec![r.a.clone(), r.b.clone()], turned: vec![], protein, ref_key: None, reads: vec![], keys: vec![], score: Some(r.score), star: false, codon: false, notes: vec![], offsets: Some([r.a_from, r.b_from]) })
        }
    }
}

/// Counts of a row against the reference: (aligned both, same, gaps, substitutions).
pub fn stats(ref_: &str, row: &str) -> (usize, usize, usize, usize) {
    let (mut both, mut same, mut gaps, mut sub) = (0, 0, 0, 0);
    for (x, y) in ref_.chars().zip(row.chars()) {
        if x != '-' && y != '-' { both += 1; if x == y { same += 1 } else { sub += 1 } } else if (x == '-') != (y == '-') { gaps += 1 }
    }
    (both, same, gaps, sub)
}
/// "good", "ok" or "low" for a percentage identical.
pub fn grade(pct: f64) -> &'static str { if pct >= 98.0 { "good" } else if pct >= 90.0 { "ok" } else { "low" } }

/// How a cell of the alignment is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell { Plain, Colour(char), Gap, Ins, Diff, Match }
/// The class and character of the cell at column `k` of row `i` (row 0 is the reference).
pub fn cell(c: char, i: usize, k: usize, ref_row: &[char], dots: bool, colour_on: bool) -> (Cell, char) {
    if c == '-' { return (Cell::Gap, '\u{2013}'); }
    if i > 0 && ref_row[k] == '-' { return (Cell::Ins, c); }
    if i > 0 && c != ref_row[k] { return (Cell::Diff, c); }
    if i > 0 && dots { return (Cell::Match, '\u{b7}'); }
    (if colour_on { Cell::Colour(c) } else { Cell::Plain }, c)
}
/// The ruler of a block: each 10th column's number, padded to the width of its 10 columns.
pub fn ruler(s: usize, e: usize) -> String {
    let mut out = String::new();
    let mut k = s;
    while k < e { let w = 10.min(e - k); out += &format!("{:<w$}", k + 1, w = w); k += 10; }
    out
}
/// How many columns fit in a line: whole tens.
pub fn columns_that_fit(main_w: f32, name_w: usize, size: f32, cw: f32) -> usize {
    let avail = main_w - 48.0 - name_w as f32 * (size * 0.62) - 84.0;
    (((avail / cw / 10.0).floor() as i64) * 10).max(20) as usize
}
/// Pasted text: bases or amino acids, or FASTA. `None` if there is nothing in it.
pub fn parse_paste(name: &str, text: &str, key: String, count: usize) -> Option<Seq> {
    let t = text.trim();
    if t.is_empty() { return None; }
    let (mut nm, mut body) = (name.to_string(), t.to_string());
    if t.starts_with('>') {
        let lines: Vec<&str> = t.lines().collect();
        if nm.is_empty() { nm = lines[0][1..].split_whitespace().next().unwrap_or("").to_string(); }
        body = lines[1..].concat();
    }
    let letters: String = body.chars().filter(|c| c.is_ascii_alphabetic() || *c == '*').collect::<String>().to_uppercase();
    if letters.is_empty() { return None; }
    let is_dna = letters.chars().all(|c| "ACGTRYSWKMBDHVNU".contains(c));
    Some(Seq { key, name: if nm.is_empty() { format!("Pasted {}", count + 1) } else { nm }, seq: if is_dna { letters.replace('U', "T") } else { letters }, protein: !is_dna, pasted: true, source: "pasted" })
}
/// The FASTA text of the result (`Save as FASTA`).
pub fn fasta_text(r: &AlignResult) -> String {
    let mut out = String::new();
    for (i, row) in r.rows.iter().enumerate() {
        let name: String = r.names[i].split_whitespace().collect::<Vec<_>>().join("_");
        out += &format!(">{}\n", name);
        let chars: Vec<char> = row.chars().collect();
        out += &chars.chunks(60).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("\n");
        out += "\n";
    }
    out
}
/// The text `Copy` puts on the clipboard: names padded to the longest, two spaces, the row.
pub fn copy_text(r: &AlignResult) -> String {
    let w = r.names.iter().map(|x| x.chars().count()).max().unwrap_or(0);
    r.rows.iter().enumerate().map(|(i, row)| format!("{:<w$}  {}", r.names[i], row, w = w)).collect::<Vec<_>>().join("\n")
}
/// The rows of the differences table: (sequence, type, where, change, column).
pub fn difference_rows(r: &AlignResult) -> Vec<(Vec<String>, usize)> {
    let mut out = vec![];
    for (i, row) in r.rows.iter().enumerate().skip(1) {
        for v in align::variants(&r.rows[0], row) {
            let change = match v.kind.as_str() { "substitution" => format!("{} \u{2192} {}", v.ref_, v.alt), "insertion" => format!("extra {}", v.alt), _ => format!("missing {}", v.ref_) };
            let at = if v.kind == "insertion" { format!("after {}", v.ref_pos) } else if v.kind == "deletion" && v.ref_.chars().count() > 1 { format!("{}\u{2013}{}", v.ref_pos, v.ref_pos + v.ref_.chars().count() - 1) } else { v.ref_pos.to_string() };
            out.push((vec![r.names[i].clone(), v.kind.clone(), at, change], v.column));
        }
    }
    out
}

/// A tree or logo figure with what goes with it.
pub struct Figure { pub scene: Scene, pub name: &'static str, pub newick: Option<String>, pub note: String }

/// The comparison of two documents' features.
pub struct Compared { pub identity: f64, pub lines: Vec<String>, pub features: Vec<String> }

pub struct AlignmentModel {
    pub msg: String,
    pub codon: bool,
    pub table: i64,
    pub figure: Option<Figure>,
    pub jc: bool,
    pub cmp: Option<Compared>,
    pub mode: Mode,
    pub seq_mode: Mode,
    pub picked: Vec<String>,
    pub ref_key: Option<String>,
    pub pasted: Vec<Seq>,
    pub dots: bool,
    pub colour: bool,
    pub size: f32,
    pub paste_open: bool,
    pub scoring: Scoring,
    pub result: Option<AlignResult>,
    pub error: String,
    pub busy: bool,
    pub per: usize,
    next_paste: usize,
}

impl Default for AlignmentModel {
    fn default() -> Self {
        AlignmentModel { msg: String::new(), codon: false, table: 1, figure: None, jc: false, cmp: None, mode: Mode::Reads, seq_mode: Mode::Reads, picked: vec![], ref_key: None, pasted: vec![], dots: true, colour: false, size: 13.0, paste_open: false, scoring: Scoring::default(), result: None, error: String::new(), busy: false, per: 60, next_paste: 1 }
    }
}

impl AlignmentModel {
    pub fn is_picked(&self, k: &str) -> bool { self.picked.iter().any(|p| p == k) }
    pub fn pick(&mut self, k: &str, on: bool) { if on { if !self.is_picked(k) { self.picked.push(k.to_string()); } } else { self.picked.retain(|p| p != k); } }
    /// Drop what refers to sequences that are gone, and keep the reference among the ticked ones (`drawForm`).
    pub fn tidy(&mut self, available: &[String]) {
        self.picked.retain(|k| available.contains(k));
        if let Some(r) = &self.ref_key { if !available.contains(r) { self.ref_key = None; } }
        let bam = self.mode == Mode::Bam;
        if !bam { if let Some(r) = self.ref_key.clone() { if !self.is_picked(&r) { self.ref_key = None; } } }
        if self.ref_key.is_none() && !bam { self.ref_key = self.picked.first().cloned(); }
    }
    pub fn make_ref(&mut self, k: &str) { self.ref_key = Some(k.to_string()); self.pick(k, true); }
    pub fn remove_pasted(&mut self, k: &str) { self.pasted.retain(|p| p.key != k); self.picked.retain(|p| p != k); }
    pub fn add_paste(&mut self, name: &str, text: &str) -> bool {
        let key = format!("p{}", self.next_paste);
        match parse_paste(name, text, key, self.pasted.len()) {
            Some(s) => { self.next_paste += 1; self.picked.push(s.key.clone()); self.pasted.push(s); self.paste_open = false; true }
            None => false,
        }
    }
    /// Sequences from files (FASTA, GenBank, ...) go in the list, ticked. Returns how many were added.
    pub fn add_sequence_files(&mut self, files: &[(String, Vec<u8>)]) -> usize {
        let mut added = 0;
        for (name, bytes) in files {
            match formats::parse(name, bytes, None) {
                Ok(r) => for d in r.docs.iter().filter(|d| !d.seq.is_empty()) {
                    let key = format!("p{}", self.next_paste); self.next_paste += 1;
                    let protein = d.molecule == "protein";
                    self.pasted.push(Seq { key: key.clone(), name: if d.name.is_empty() { name.clone() } else { d.name.clone() }, seq: d.seq.clone(), protein, pasted: true, source: "imported" });
                    self.picked.push(key.clone());
                    added += 1;
                    if self.mode == Mode::Bam && self.ref_key.is_none() && !protein { self.ref_key = Some(key); }
                },
                Err(e) => self.error = format!("{name}: {e}"),
            }
        }
        if added == 0 && self.error.is_empty() { self.error = "No sequences were found in that file.".into(); }
        added
    }
    /// The sequence the person had open becomes the reference, and reads against it is the default way to align.
    pub fn use_reference(&mut self, tab: Option<u64>, mode: Option<Mode>) {
        if let Some(t) = tab { let k = format!("t{t}"); self.pick(&k, true); self.ref_key = Some(k); }
        match mode { Some(m) => { self.mode = m; if m != Mode::Bam { self.seq_mode = m; } } None => if tab.is_some() { self.mode = Mode::Reads; self.seq_mode = Mode::Reads; } }
        self.result = None; self.error.clear();
    }
    pub fn set_how(&mut self, m: Mode) { self.mode = m; self.seq_mode = m; self.result = None; self.error.clear(); }
    pub fn set_top(&mut self, bam: bool) { self.mode = if bam { Mode::Bam } else { self.seq_mode }; self.error.clear(); }
    pub fn hint(&self, have_bam: bool, have_ref: bool) -> String {
        if self.mode == Mode::Bam { return if !have_bam { "Choose a BAM file to see its reads." } else if !have_ref { "Choose the reference sequence." } else { "Showing the reads. Duplicate, secondary and supplementary reads are left out." }.into(); }
        if self.picked.len() < 2 { "Tick at least two sequences.".into() } else if self.mode == Mode::Local && self.picked.len() != 2 { "A best-matching-part alignment compares exactly two sequences.".into() } else { String::new() }
    }
    /// Make the tree or logo of the current global result.
    pub fn make_figure(&mut self, kind: &str) -> Result<(), String> {
        let r = self.result.as_ref().ok_or("Nothing aligned yet.")?;
        let rows: Vec<String> = r.rows.iter().map(|x| x.to_uppercase()).collect();
        if kind == "tree" {
            let d = phylo::distances(&rows, &phylo::DistOpts { jc: self.jc, protein: r.protein })?;
            let tree = phylo::neighbour_joining(&d.matrix, &r.names)?;
            let sc: Scene = serde_json::from_value(phylo::tree_scene(&tree, &phylo::SceneOpts::default())).map_err(|e| e.to_string())?;
            self.figure = Some(Figure { scene: sc, name: "tree", newick: Some(phylo::newick(&tree, None) + "\n"), note: format!("Neighbour-joining (Saitou and Nei 1987) on {} distances; the tree has no root of its own and is drawn from the middle of its longest path. Columns with a gap in either sequence are skipped for that pair. A tree from a few short sequences is a quick look, not evidence of ancestry.", if self.jc { "corrected" } else { "plain proportion" }) });
        } else {
            let o = logo::LogoOpts { columns: logo::ColumnOpts { protein: r.protein, ..Default::default() }, ..Default::default() };
            let sc: Scene = serde_json::from_value(logo::logo_scene(&rows, &o)?).map_err(|e| e.to_string())?;
            self.figure = Some(Figure { scene: sc, name: "logo", newick: None, note: "Information content in bits per column (Schneider and Stephens 1990), with the correction for few sequences. Gaps lower a column's height. With only a few sequences the heights are rough.".into() });
        }
        Ok(())
    }
    /// Add the other ticked sequences of the same kind to a global alignment.
    pub fn add_more(&mut self, all: &[Seq]) -> Result<(), String> {
        let r = self.result.as_ref().ok_or("Nothing aligned yet.")?.clone();
        let extra: Vec<&Seq> = all.iter().filter(|x| self.is_picked(&x.key) && !r.keys.contains(&x.key) && x.protein == r.protein).collect();
        let m = align::add_to_alignment(&r.rows, &extra.iter().map(|x| x.seq.clone()).collect::<Vec<_>>(), &options(r.protein, &self.scoring, AMode::Global))?;
        let mut nr = r.clone();
        nr.rows = m.rows; nr.names.extend(extra.iter().map(|x| x.name.clone())); nr.keys.extend(extra.iter().map(|x| x.key.clone())); nr.codon = false;
        self.result = Some(nr); self.figure = None; self.cmp = None; self.msg.clear();
        Ok(())
    }
    pub fn compare_docs(a: &Doc, b: &Doc) -> Result<Compared, String> {
        let r = clonebio_core::compare::compare(&serde_json::to_value(a).map_err(|e| e.to_string())?, &serde_json::to_value(b).map_err(|e| e.to_string())?, None);
        Ok(Compared {
            identity: r["identity"].as_f64().unwrap_or(0.0),
            lines: r["diff"]["lines"].as_array().map(|l| l.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
            features: r["features"].as_array().map(|l| l.iter().filter_map(|x| x["text"].as_str().map(String::from)).collect()).unwrap_or_default(),
        })
    }
}

// ---------------------------------------------------------------- the view

/// The Alignment tab.
pub struct AlignmentTab {
    pub m: AlignmentModel,
    pub bam: Option<BamFile>,
    pub bam_view: Option<BamView>,
    bam_key: Option<(std::path::PathBuf, String)>,
    bam_rx: Option<Receiver<Result<BamFile, String>>>,
    run_rx: Option<Receiver<Result<AlignResult, String>>>,
    progress: Arc<Mutex<String>>,
    paste_name: String,
    paste_text: String,
    display_open: bool,
    show_display: bool,
    jump: Option<(usize, f64)>,
    pub requests: Vec<Request>,
}

impl AlignmentTab {
    pub fn new() -> Self {
        AlignmentTab { m: AlignmentModel::default(), bam: None, bam_view: None, bam_key: None, bam_rx: None, run_rx: None, progress: Arc::new(Mutex::new(String::new())), paste_name: String::new(), paste_text: String::new(), display_open: false, show_display: false, jump: None, requests: vec![] }
    }
    /// Put a ready BAM view in the tab (screenshots and tests): `key` is `<reference key>:<length>`.
    pub fn set_bam_view_for_demo(&mut self, v: BamView, key: String) { let f = v.file.clone(); self.bam_key = Some((f.path.clone(), key)); self.bam = Some(f); self.bam_view = Some(v); }
    pub fn take_requests(&mut self) -> Vec<Request> { std::mem::take(&mut self.requests) }
    /// A BAM file chosen or dropped: read its header in the background; the tab shows it when it comes.
    pub fn open_bam_path(&mut self, path: std::path::PathBuf) { self.m.error.clear(); self.bam_rx = Some(bam::open_header(path)); }
    /// Start the alignment on a thread.
    pub fn run(&mut self, all: &[Seq]) {
        let picked: Vec<Seq> = all.iter().filter(|s| self.m.is_picked(&s.key)).cloned().collect();
        self.m.error.clear(); self.m.msg.clear(); self.m.result = None; self.m.figure = None; self.m.cmp = None;
        if picked.len() < 2 { self.m.error = "Choose at least two sequences.".into(); return; }
        let job = Job { picked, mode: self.m.mode, ref_key: self.m.ref_key.clone(), scoring: self.m.scoring, codon: self.m.codon, table: self.m.table };
        self.m.busy = true; self.bam_view = None; self.bam_key = None;
        *self.progress.lock().unwrap() = "Aligning\u{2026}".into();
        let (tx, rx) = channel();
        let prog = self.progress.clone();
        self.run_rx = Some(rx);
        std::thread::spawn(move || { let r = compute(&job, &|t| *prog.lock().unwrap() = t.to_string()); let _ = tx.send(r); });
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.run_rx {
            if let Ok(r) = rx.try_recv() { self.run_rx = None; self.m.busy = false; match r { Ok(a) => self.m.result = Some(a), Err(e) => self.m.error = e } } else { ctx.request_repaint_after(std::time::Duration::from_millis(60)); }
        }
        if let Some(rx) = &self.bam_rx {
            if let Ok(r) = rx.try_recv() { self.bam_rx = None; match r { Ok(f) => { self.bam = Some(f); self.m.error.clear(); self.m.mode = Mode::Bam; } Err(e) => self.m.error = e } } else { ctx.request_repaint_after(std::time::Duration::from_millis(60)); }
        }
    }
    /// Files dropped on the tab: a .bam shows its reads, anything else is read as sequences.
    fn dropped(&mut self, ctx: &egui::Context, first_dna: Option<String>) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        if files.is_empty() { return; }
        self.m.error.clear();
        let (mut seqs, mut bams) = (vec![], vec![]);
        for f in files {
            let name = f.path.as_ref().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or(f.name.clone());
            if name.to_lowercase().ends_with(".bam") { if let Some(p) = f.path { bams.push(p); } else { self.m.error = "That BAM file could not be read.".into(); } }
            else if let Some(b) = f.bytes.as_ref().map(|b| b.to_vec()).or_else(|| f.path.as_ref().and_then(|p| std::fs::read(p).ok())) { seqs.push((name, b)); }
            else { self.m.error = format!("{name} could not be read."); }
        }
        if let Some(b) = bams.first() { self.open_bam_path(b.clone()); if bams.len() > 1 { self.m.error = format!("One BAM file is shown at a time: showing {}.", b.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()); } }
        if !seqs.is_empty() { let had = std::mem::take(&mut self.m.error); self.m.add_sequence_files(&seqs); if self.m.error.is_empty() { self.m.error = had; } }
        if self.m.mode == Mode::Bam && self.m.ref_key.is_none() { self.m.ref_key = first_dna; }
    }
}

impl Default for AlignmentTab { fn default() -> Self { Self::new() } }

fn open_list(ctx: &AppCtx) -> Vec<(u64, String, usize, bool)> {
    ctx.tabs.iter().filter_map(|t| t.view.as_ref().and_then(|v| v.doc()).map(|d| (t.id, d.name.clone(), d.seq.len(), d.molecule == "protein"))).collect()
}

impl View for AlignmentTab {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
    fn title(&self) -> String { "Alignment".into() }
    fn icon(&self) -> Icon { ViewKind::Align.icon() }
    fn meta(&self) -> String { "alignment".into() }
    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, p.bg);
        self.poll(ui.ctx());
        // everything that can be aligned, cheaply: open tabs (no sequence copied yet), then pasted and imported
        let open = open_list(ctx);
        let bam_mode = self.m.mode == Mode::Bam;
        let mut infos: Vec<(String, String, usize, bool, bool)> = open.iter().map(|(id, name, len, prot)| (format!("t{id}"), name.clone(), *len, *prot, false)).collect();
        infos.extend(self.m.pasted.iter().map(|s| (s.key.clone(), s.name.clone(), s.seq.len(), s.protein, true)));
        let avail: Vec<String> = infos.iter().map(|i| i.0.clone()).collect();
        self.m.tidy(&avail);
        let first_dna = infos.iter().find(|i| !i.3).map(|i| i.0.clone());
        self.dropped(ui.ctx(), first_dna);
        let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
        // the sequences as owned values, on demand
        let gather = |ctx: &AppCtx, m: &AlignmentModel| -> Vec<Seq> {
            let mut v: Vec<Seq> = ctx.tabs.iter().filter_map(|t| t.view.as_ref().and_then(|v| v.doc()).map(|d| Seq { key: format!("t{}", t.id), name: d.name.clone(), seq: d.seq.clone(), protein: d.molecule == "protein", pasted: false, source: "open" })).collect();
            v.extend(m.pasted.iter().cloned());
            v
        };
        let mut run_now = false;
        let mut choose_bam = false;
        if ui.ctx().content_rect().width() <= 960.0 {
            // `@media (max-width: 960px) { .al { grid-template-columns: 1fr; height: auto; overflow: auto } .al-side { border-right: 0;
            // border-bottom: 1px solid var(--line) } }`: the set-up on top, the result under it, the whole page scrolls.
            let mut page = ui.new_child(egui::UiBuilder::new().max_rect(full).layout(egui::Layout::top_down(Align::Min)));
            page.set_clip_rect(full.intersect(ui.clip_rect()));
            widgets::scroll_with(&mut page, egui::ScrollArea::vertical().id_salt("al-page").auto_shrink([false, false]), |ui| {
                let w = ui.available_width();
                let slot = ui.painter().add(egui::Shape::Noop);
                let top = ui.cursor().min;
                let mut s = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(top + vec2(18.0, 18.0), vec2((w - 36.0).max(100.0), 100000.0))).layout(egui::Layout::top_down(Align::Min)));
                s.spacing_mut().item_spacing = vec2(8.0, 12.0);
                self.form(&mut s, &infos, bam_mode, &mut run_now, &mut choose_bam);
                let bottom = s.min_rect().max.y + 28.0;
                let side = Rect::from_min_max(top, pos2(top.x + w, bottom));
                ui.painter().set(slot, egui::Shape::rect_filled(side, 0.0, p.panel));
                ui.painter().line_segment([pos2(side.min.x, side.max.y - 0.5), pos2(side.max.x, side.max.y - 0.5)], Stroke::new(1.0_f32, p.line));
                ui.allocate_rect(side, Sense::hover());
                if choose_bam { self.requests.push(Request::ChooseBam); choose_bam = false; }
                if run_now { let all = gather(ctx, &self.m); self.run(&all); run_now = false; }
                let all_for_more = if self.m.result.as_ref().is_some_and(|r| r.kind == Kind::Global) { gather(ctx, &self.m) } else { vec![] };
                let mtop = ui.cursor().min;
                let mut m = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(mtop + vec2(24.0, 18.0), vec2((w - 48.0).max(100.0), 100000.0))).layout(egui::Layout::top_down(Align::Min)));
                self.main_side(&mut m, w - 48.0, &all_for_more, ctx);
                let end = m.min_rect().max.y + 40.0;
                ui.allocate_rect(Rect::from_min_max(mtop, pos2(mtop.x + w, end)), Sense::hover());
            });
        } else {
            let side = Rect::from_min_max(full.min, pos2((full.min.x + 340.0).min(full.max.x), full.max.y));
            let main = Rect::from_min_max(pos2(side.max.x, full.min.y), full.max);
            // ── the set-up side ──
            ui.painter().rect_filled(side, 0.0, p.panel);
            ui.painter().line_segment([pos2(side.max.x - 0.5, side.min.y), pos2(side.max.x - 0.5, side.max.y)], Stroke::new(1.0_f32, p.line));
            {
                let mut s = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink2(vec2(18.0, 18.0))).layout(egui::Layout::top_down(Align::Min)));
                s.set_clip_rect(side.intersect(ui.clip_rect()));
                s.spacing_mut().item_spacing = vec2(8.0, 12.0);
                let ui2 = &mut s;
                widgets::scroll_with(ui2, egui::ScrollArea::vertical().id_salt("al-side").auto_shrink([false, false]), |ui| {
                    ui.set_width(304.0);
                    self.form(ui, &infos, bam_mode, &mut run_now, &mut choose_bam);
                });
            }
            if choose_bam { self.requests.push(Request::ChooseBam); }
            if run_now { let all = gather(ctx, &self.m); self.run(&all); }
            // ── the result side ──
            let mut m = ui.new_child(egui::UiBuilder::new().max_rect(main.shrink2(vec2(24.0, 18.0))).layout(egui::Layout::top_down(Align::Min)));
            m.set_clip_rect(main.intersect(ui.clip_rect()));
            let all_for_more = if self.m.result.as_ref().is_some_and(|r| r.kind == Kind::Global) { gather(ctx, &self.m) } else { vec![] };
            let width = main.width() - 48.0;
            self.main_side(&mut m, width, &all_for_more, ctx);
        }
        if hovering {
            let r = full.shrink(8.0);
            ui.painter().rect(r, CornerRadius::same(14), mix(p.accent, 16.0, p.panel), Stroke::new(2.0_f32, p.accent), StrokeKind::Inside);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "Drop a BAM file or sequence files (FASTA, GenBank) here", theme::semibold(15.0), p.ink);
        }
    }
}

impl AlignmentTab {
    fn form(&mut self, ui: &mut Ui, infos: &[(String, String, usize, bool, bool)], bam_mode: bool, run_now: &mut bool, choose_bam: &mut bool) {
        let p = pal(ui.ctx());
        let seqs: Vec<&(String, String, usize, bool, bool)> = infos.iter().filter(|s| !bam_mode || !s.3).collect();
        heading(ui, "Alignment", 18.0);
        ui.add_space(-6.0);
        para(ui, if bam_mode { "Show the reads of a BAM file against a reference." } else { "Tick the sequences to compare, then press Align." }, 13.0, 18.85, p.muted);
        let mut top = if bam_mode { 1 } else { 0 };
        if al_seg(ui, &mut top, &["Align sequences", "Show BAM reads"]) { self.m.set_top(top == 1); }
        let ref_info = self.m.ref_key.as_ref().and_then(|k| seqs.iter().find(|s| &s.0 == k)).map(|s| (*s).clone());
        if bam_mode {
            // reference card. `.al-refcard { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 10px 12px;
            // border-radius: 10px }`: the pill keeps its width and what follows it wraps inside the card (`.al-refcard b` is the
            // one thing that ellipsises). Measure first, then allocate, so a long hint or name never spills past the pane edge.
            let w = ui.available_width();
            let bw = pill_badge_w(ui, "REFERENCE");
            let tx = 12.0 + bw + 8.0;
            let tw = (w - tx - 12.0).max(40.0);
            match &ref_info {
                Some(r) => {
                    let meta = format!("{}{}", n(r.2), if r.3 { " aa" } else { " bp" });
                    let gm = widgets::text_galley(ui.painter(), &meta, theme::font(12.0), p.muted);
                    // the name and its size sit on one line while they both fit; otherwise the size wraps under them
                    let one_line = tw - gm.size().x - 8.0 >= 60.0;
                    let name = widgets::ellipsis(ui.painter(), &r.1, theme::semibold(13.5), p.ink, if one_line { tw - gm.size().x - 8.0 } else { tw });
                    let th = if one_line { name.size().y.max(gm.size().y) } else { name.size().y + 2.0 + gm.size().y };
                    let (rect, _) = ui.allocate_exact_size(vec2(w, (th + 20.0).max(44.0)), Sense::hover());
                    ui.painter().rect(rect, CornerRadius::same(10), mix(p.accent, 16.0, Color32::TRANSPARENT), Stroke::new(1.0_f32, mix(p.accent, 70.0, Color32::TRANSPARENT)), StrokeKind::Inside);
                    pill_badge(ui, pos2(rect.min.x + 12.0, rect.min.y + (rect.height() - 18.0) / 2.0), "REFERENCE");
                    let (nx, ty) = (rect.min.x + tx, rect.center().y - th / 2.0);
                    ui.painter().galley(pos2(nx, ty), name.clone(), Color32::PLACEHOLDER);
                    let mp = if one_line { pos2(nx + name.size().x + 8.0, ty + (th - gm.size().y) / 2.0) } else { pos2(nx, ty + name.size().y + 2.0) };
                    ui.painter().galley(mp, gm, Color32::PLACEHOLDER);
                }
                None => {
                    let hint = widgets::wrapped(ui.painter(), "Choose the sequence the reads were aligned to.", theme::font(12.0), p.muted, tw, 18.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(w, (hint.size().y + 20.0).max(44.0)), Sense::hover());
                    widgets::bordered(ui, rect, 10, Color32::TRANSPARENT, p.line);
                    pill_badge(ui, pos2(rect.min.x + 12.0, rect.min.y + (rect.height() - 18.0) / 2.0), "REFERENCE");
                    ui.painter().galley(pos2(rect.min.x + tx, rect.center().y - hint.size().y / 2.0), hint, Color32::PLACEHOLDER);
                }
            }
            label_row(ui, "Reads", None);
            item_frame(ui, false, false, |ui| {
                ui.horizontal(|ui| match &self.bam {
                    Some(b) => { ui.label(egui::RichText::new(&b.name).font(theme::font(13.0)).color(p.ink)); ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| { ui.label(egui::RichText::new(format!("{} reference{}", b.references.len(), if b.references.len() == 1 { "" } else { "s" })).font(theme::font(12.0)).color(p.muted)); }); }
                    None => { ui.label(egui::RichText::new("No BAM file chosen yet.").font(theme::font(12.0)).color(p.muted)); }
                });
            });
            if Btn::new(if self.bam.is_some() { "Choose another BAM file\u{2026}" } else { "Choose a BAM file\u{2026}" }).min_width(ui.available_width()).show(ui).clicked() { *choose_bam = true; }
        }
        label_row(ui, if bam_mode { "Reference sequence" } else { "Sequences" }, if bam_mode { None } else { Some(format!("{} ticked", self.m.picked.len())) });
        if seqs.is_empty() { para(ui, "No sequences yet. Open sequences as tabs, or add one below.", 12.5, 18.1, p.muted); }
        let mut del: Option<String> = None;
        let mut make_ref: Option<String> = None;
        let mut toggles: Vec<(String, bool)> = vec![];
        ui.spacing_mut().item_spacing.y = 6.0;
        for s in &seqs {
            let on = self.m.is_picked(&s.0);
            let is_ref = bam_mode && self.m.ref_key.as_deref() == Some(&s.0);
            item_frame(ui, on || is_ref, is_ref, |ui| {
                ui.spacing_mut().interact_size.y = 13.0 * 1.5;   // the row is as tall as its 13px / 1.5 text, not egui's 18-20 px control
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let avail = ui.available_width() - 90.0;
                    if bam_mode {
                        let g = widgets::ellipsis(ui.painter(), &s.1, theme::font(13.0), p.ink, avail);
                        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x.max(20.0), 18.0), Sense::click());
                        ui.painter().galley(pos2(r.min.x, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
                        if resp.clicked() { make_ref = Some(s.0.clone()); }
                    } else {
                        let mut v = on;
                        let label = if s.1.chars().count() > 26 { format!("{}\u{2026}", s.1.chars().take(25).collect::<String>()) } else { s.1.clone() };
                        if widgets::checkbox(ui, &mut v, &label).changed() { toggles.push((s.0.clone(), v)); }
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if s.4 && ui.add(egui::Label::new(egui::RichText::new("\u{d7}").font(theme::font(16.0)).color(p.muted)).sense(Sense::click())).on_hover_text(format!("Remove {}", s.1)).clicked() { del = Some(s.0.clone()); }
                        ui.label(egui::RichText::new(format!("{}{}", n(s.2), if s.3 { " aa" } else { " bp" })).font(theme::font(12.0)).color(p.muted));
                    });
                });
            });
        }
        ui.spacing_mut().item_spacing.y = 12.0;
        for (k, v) in toggles { self.m.pick(&k, v); }
        if let Some(k) = make_ref { self.m.make_ref(&k); }
        if let Some(k) = del { self.m.remove_pasted(&k); }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let w = (ui.available_width() - 8.0) / 2.0;
            if Btn::new("Open a file\u{2026}").min_width(w).show(ui).clicked() { self.requests.push(Request::ImportFiles); }
            if Btn::new("Paste a sequence").min_width(w).show(ui).clicked() { self.m.paste_open = !self.m.paste_open; }
        });
        if self.m.paste_open {
            widgets::TextInput::new(&mut self.paste_name).hint("Name (optional)").width(ui.available_width()).show(ui);
            widgets::TextInput::new(&mut self.paste_text).hint("Paste bases or amino acids, or FASTA").rows(4).mono().width(ui.available_width()).show(ui);
            if Btn::new("Add to the list").show(ui).clicked() { let (nm, tx) = (self.paste_name.trim().to_string(), self.paste_text.clone()); if self.m.add_paste(&nm, &tx) { self.paste_name.clear(); self.paste_text.clear(); } }
        }
        if !bam_mode {
            let picked: Vec<&&(String, String, usize, bool, bool)> = seqs.iter().filter(|x| self.m.is_picked(&x.0)).collect();
            if self.m.mode == Mode::Reads && picked.len() >= 2 {
                // `.al-refsel`: a grid, gap 4, 12.5px muted caption over a full-width select
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(egui::RichText::new("Compare the others with").font(theme::font(12.5)).color(p.muted));
                    let names: Vec<&str> = picked.iter().map(|x| x.1.as_str()).collect();
                    let mut sel = picked.iter().position(|x| self.m.ref_key.as_deref() == Some(&x.0)).unwrap_or(0);
                    let w = ui.available_width();
                    if widgets::dropdown_w(ui, "al-refsel", &mut sel, &names, Some(w)) { self.m.ref_key = Some(picked[sel].0.clone()); }
                });
            }
            // More options
            let (rr, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
            {
                let c = pos2(rr.min.x + 6.0, rr.center().y);
                let tri = if self.display_open { vec![c + vec2(-4.0, -2.5), c + vec2(4.0, -2.5), c + vec2(0.0, 3.0)] } else { vec![c + vec2(-2.5, -4.0), c + vec2(-2.5, 4.0), c + vec2(3.0, 0.0)] };
                ui.painter().add(egui::Shape::convex_polygon(tri, p.muted, Stroke::NONE));
                ui.painter().text(pos2(rr.min.x + 18.0, rr.center().y), Align2::LEFT_CENTER, "More options", theme::font(13.0), p.muted);
            }
            if r.clicked() { self.display_open = !self.display_open; }
            if self.display_open {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("How to line them up").font(theme::font(13.0)).color(p.muted));
                    let labels: Vec<&str> = MODES.iter().map(|m| m.2).collect();
                    let mut sel = MODES.iter().position(|m| m.0 == self.m.mode).unwrap_or(0);
                    if widgets::dropdown_w(ui, "al-how", &mut sel, &labels, Some(ui.available_width())) { self.m.set_how(MODES[sel].0); }
                    widgets::checkbox(ui, &mut self.m.codon, "Keep codons together (coding DNA, whole sequences)");
                    if self.m.codon {
                        ui.label(egui::RichText::new("Genetic code").font(theme::font(13.0)).color(p.muted));
                        let tables = gencode::list();
                        let names: Vec<String> = tables.iter().map(|t| format!("{} \u{b7} {}", t.id, t.name)).collect();
                        let o: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                        let mut sel = tables.iter().position(|t| t.id == self.m.table).unwrap_or(0);
                        if widgets::dropdown_w(ui, "al-table", &mut sel, &o, Some(ui.available_width())) { self.m.table = tables[sel].id; }
                    }
                    ui.columns(2, |c| {
                        let sc = &mut self.m.scoring;
                        for (i, (label, val)) in [("Match (DNA)", &mut sc.match_), ("Mismatch (DNA)", &mut sc.mismatch), ("Gap open", &mut sc.gap_open), ("Gap extend", &mut sc.gap_extend)].into_iter().enumerate() {
                            super::labelled(&mut c[i % 2], label, |ui| { if let Some(v) = num_field(ui, egui::Id::new(("al-sc", i)), *val, ui.available_width()) { *val = v; } });
                        }
                    });
                    para(ui, "A gap of k bases costs the opening cost plus (k \u{2212} 1) \u{d7} the extension cost. Proteins use BLOSUM62.", 12.5, 18.1, p.muted);
                });
            }
            let can = self.m.picked.len() >= 2 && !self.m.busy;
            if Btn::new(if self.m.busy { "Aligning\u{2026}" } else { "Align" }).primary().size(14.0, 14.0, 10.0).min_width(ui.available_width()).enabled(can).show(ui).clicked() { *run_now = true; }
        }
        let h = self.m.hint(self.bam.is_some(), self.m.ref_key.is_some());
        para(ui, if h.is_empty() { " " } else { &h }, 12.5, 18.1, p.muted);
        let _ = (round1(0.0), slider as fn(_, _, _, _, _, _) -> _);
    }

    fn main_side(&mut self, ui: &mut Ui, width: f32, all: &[Seq], ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        ui.set_width(width);
        if !self.m.error.is_empty() { let e = self.m.error.clone(); error_banner(ui, &e); return; }
        if self.m.mode == Mode::Bam { return self.bam_side(ui, ctx); }
        if self.m.busy {
            let t = self.progress.lock().unwrap().clone();
            ui.add_space(ui.available_height() * 0.12);
            ui.vertical_centered(|ui| { ui.horizontal(|ui| { ui.add_space((width - 140.0) / 2.0); ui.spinner(); ui.label(egui::RichText::new(t).font(theme::font(14.0)).color(p.muted)); }); });
            return;
        }
        let Some(r) = self.m.result.clone() else {
            placeholder(ui, "Nothing aligned yet", "Choose a reference and the sequences to compare on the left, then press Align. The result appears here: how well each sequence matches, the alignment itself with every difference marked, and a list of the differences.");
            return;
        };
        let area = egui::ScrollArea::vertical().id_salt("al-main").auto_shrink([false, false]);
        let mut scroll_to: Option<f32> = None;
        widgets::scroll_with(ui, area, |ui| { scroll_to = self.result_ui(ui, &r, all, ctx); });
        let _ = scroll_to;
    }

    fn bam_side(&mut self, ui: &mut Ui, ctx: &mut AppCtx) {
        let ref_doc = self.m.ref_key.clone().and_then(|k| if let Some(id) = k.strip_prefix('t').and_then(|x| x.parse::<u64>().ok()) { ctx.tabs.iter().find(|t| t.id == id).and_then(|t| t.view.as_ref()).and_then(|v| v.doc()).map(|d| RefDoc { name: d.name.clone(), seq: d.seq.clone() }) } else { self.m.pasted.iter().find(|s| s.key == k).map(|s| RefDoc { name: s.name.clone(), seq: s.seq.clone() }) });
        let (Some(file), Some(doc)) = (self.bam.clone(), ref_doc) else {
            self.bam_view = None; self.bam_key = None;
            placeholder(ui, "Show the reads of a BAM file", "Choose the reference sequence the reads were aligned to, then choose a BAM file. You will see read depth, the variants called from the reads, and every read stacked against the reference with its differences coloured.");
            return;
        };
        let key = (file.path.clone(), format!("{}:{}", self.m.ref_key.clone().unwrap_or_default(), doc.seq.len()));
        if self.bam_key.as_ref() != Some(&key) { self.bam_view = Some(BamView::new(doc, file)); self.bam_key = Some(key); }
        if let Some(v) = &mut self.bam_view {
            // the view pads itself (16 and 12), so it is given a rectangle bigger by that much: its content then sits exactly where the other
            // results sit (24 and 18 from the pane's edge). It used to be widened to the right only, which pushed its right edge 24px past the
            // window and clipped the picture and the table.
            let r = ui.available_rect_before_wrap();
            let wide = r.expand2(vec2(16.0, 12.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(wide).layout(egui::Layout::top_down(Align::Min)));
            v.ui(&mut child);
            self.requests.append(&mut v.requests);
        }
    }

    /// The result. Returns nothing useful (the jump is handled inside).
    fn result_ui(&mut self, ui: &mut Ui, r: &super::alignment::AlignResult, all: &[Seq], ctx: &mut AppCtx) -> Option<f32> {
        let p = pal(ui.ctx());
        let len = r.rows[0].chars().count();
        ui.spacing_mut().item_spacing.y = 8.0;
        // title and tools: `.al-bar` (gap 10px 18px, wraps) holds the title block and `.al-tools` (gap 8px 14px)
        let title = match r.kind { Kind::Reads => format!("Against {}", r.names[0]), Kind::Local => "Best matching part".into(), Kind::Global => "Whole sequences".into() };
        let cols_text = format!("{} columns{}", n(len), r.score.map(|s| format!(" \u{b7} score {}", round1(s))).unwrap_or_default());
        // the title block and the tools block wrap as two units (flex-wrap on `.al-bar`): measure both, put the tools underneath when they do not fit beside the title
        let tw = |t: &str, f: egui::FontId| ui.painter().layout_no_wrap(t.to_string(), f, p.ink).size().x;
        let title_w = tw(&title, theme::semibold(16.0)) + 8.0 + tw(&cols_text, theme::font(12.0));
        let show_under = matches!(r.kind, Kind::Reads) && !r.protein && r.ref_key.as_deref().is_some_and(|k| k.strip_prefix('t').and_then(|x| x.parse::<u64>().ok()).is_some());
        let btn_w = |t: &str| tw(t, theme::font(14.0)) + 2.0 * 14.0 + 2.0;
        let tools_w = (if show_under { btn_w(&format!("Show under {}", r.names[0])) + 14.0 } else { 0.0 }) + btn_w("Save as FASTA") + 14.0 + btn_w("Copy") + 14.0 + tw("Display", theme::font(13.0)) + 20.0;
        let beside = title_w + 18.0 + tools_w <= ui.available_width();
        if !beside { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 8.0; ui.label(egui::RichText::new(&title).font(theme::semibold(16.0)).color(p.ink)); ui.label(egui::RichText::new(&cols_text).font(theme::font(12.0)).color(p.muted)); }); }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(if beside { 8.0 } else { 14.0 }, 10.0);
            if beside {
                ui.label(egui::RichText::new(&title).font(theme::semibold(16.0)).color(p.ink));
                ui.label(egui::RichText::new(&cols_text).font(theme::font(12.0)).color(p.muted));
                ui.add_space(10.0);
            }
            let _legacy = ();
            let tab_ref = r.ref_key.as_deref().and_then(|k| k.strip_prefix('t')).and_then(|x| x.parse::<u64>().ok());
            if let (Kind::Reads, Some(t), false) = (r.kind, tab_ref, r.protein) {
                if Btn::new(&format!("Show under {}", r.names[0])).primary().show(ui).clicked() { self.requests.push(Request::ShowOnReference { tab: t, reads: r.reads.clone() }); }
            }
            if Btn::new("Save as FASTA").show(ui).clicked() { self.requests.push(Request::Save { name: "alignment".into(), bytes: fasta_text(r).into_bytes(), ext: "fa".into() }); }
            if Btn::new("Copy").show(ui).clicked() { ui.ctx().copy_text(copy_text(r)); }
            ui.add_space(6.0);
            // `<details class="al-display"><summary>Display</summary>`: a muted triangle and caption (13px, padding 4px 2px)
            let g = ui.painter().layout_no_wrap("Display".into(), theme::font(13.0), p.muted);
            let (sr, resp) = ui.allocate_exact_size(vec2(2.0 + 14.0 + g.size().x + 2.0, g.size().y + 8.0), Sense::click());
            if resp.clicked() { self.show_display = !self.show_display; }
            let c = pos2(sr.min.x + 2.0 + 4.0, sr.center().y);
            let tri = if self.show_display { vec![c + vec2(-4.0, -2.5), c + vec2(4.0, -2.5), c + vec2(0.0, 3.5)] } else { vec![c + vec2(-2.5, -4.0), c + vec2(-2.5, 4.0), c + vec2(3.5, 0.0)] };
            ui.painter().add(egui::Shape::convex_polygon(tri, p.muted, Stroke::NONE));
            ui.painter().galley(pos2(sr.min.x + 2.0 + 14.0, sr.center().y - g.size().y / 2.0), g, p.muted);
            if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
            if self.show_display {
                // `.al-displaybox`: absolute, right 0, top 100%, padding 10px 12px, radius 10, shadow, min-width 190
                egui::Area::new(egui::Id::new("al-displaybox")).order(egui::Order::Foreground).pivot(egui::Align2::RIGHT_TOP).fixed_pos(sr.right_bottom()).show(ui.ctx(), |ui| {
                    egui::Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(egui::CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(12, 10)).shadow(theme::shadow_card()).show(ui, |ui| {
                        ui.set_min_width(190.0 - 24.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        widgets::checkbox(ui, &mut self.m.dots, "Dots for matches");
                        widgets::checkbox(ui, &mut self.m.colour, "Colour the letters");
                        ui.horizontal(|ui| { ui.label(egui::RichText::new("Text").font(theme::font(13.0)).color(p.muted)); let mut s = self.m.size; if slider(ui, &mut s, 10.0, 18.0, 1.0, 90.0).changed() { self.m.size = s; } });
                    });
                });
            }
        });
        for t in &r.notes { note_box(ui, t); }
        if r.codon { note_box(ui, "Codons were kept whole: each gap is a whole number of codons, and the alignment was found on the translated proteins."); }
        if r.star { note_box(ui, "These sequences are long, so they were lined up in pairs against the most central one (a star alignment) rather than all together. That is quick and fine for sequences that are mostly alike."); }
        // a card for each sequence compared with the first
        self.cards(ui, r);
        // the alignment in wrapped blocks
        let jump = self.alignment_blocks(ui, r);
        let _ = jump;
        // differences
        if r.kind != Kind::Local {
            let rows = difference_rows(r);
            ui.add_space(16.0);
            ui.horizontal(|ui| { heading(ui, &format!("Differences from {}", r.names[0]), 15.0); if !rows.is_empty() { ui.label(egui::RichText::new(n(rows.len())).font(theme::font(12.0)).color(p.muted)); } });
            if rows.is_empty() { note_box(ui, "No differences where the sequences overlap."); }
            else {
                let cells: Vec<Vec<String>> = rows.iter().map(|x| x.0.clone()).collect();
                let heads = ["Sequence", "Type", &format!("Position in {}", r.names[0]), "Change"];
                if let Some(i) = data_table(ui, "al-diffs", &[200.0, 130.0, 180.0, 0.0], &heads, &cells, Some(340.0), None) { self.jump = Some((rows[i].1 / self.m.per.max(1), ui.input(|i| i.time))); }
            }
        }
        if r.kind == Kind::Global { self.more_section(ui, r, all, ctx); }
        None
    }
    fn cards(&self, ui: &mut Ui, r: &AlignResult) {
        let p = pal(ui.ctx());
        let w = ui.available_width();
        let cols = (((w + 12.0) / (220.0 + 12.0)).floor() as usize).max(1);
        let cw = (w - 12.0 * (cols as f32 - 1.0)) / cols as f32;
        let ref_row = &r.rows[0];
        let count = r.rows.len() - 1;
        for chunk in 0..count.div_ceil(cols) {
            let top = ui.cursor().min;
            // `.al-card { display: grid }` grows with its facts line, which wraps in a narrow card: size the row to the tallest card
            let mut h = 108.0f32;
            for c in 0..cols {
                let i = chunk * cols + c;
                if i >= count { break; }
                let (both, _same, gaps, sub) = stats(ref_row, &r.rows[i + 1]);
                if both == 0 { continue; }
                let facts = format!("{} aligned {}   {} {}   {} gap{}", n(both), if r.protein { "residues" } else { "bases" }, n(sub), if sub == 1 { "difference" } else { "differences" }, n(gaps), if gaps == 1 { "" } else { "s" });
                let fh = widgets::wrapped(ui.painter(), &facts, theme::font(12.0), p.muted, cw - 28.0, 18.0).size().y;
                h = h.max(108.0 + (fh - 18.0).max(0.0));
            }
            ui.allocate_space(vec2(w, h));
            for c in 0..cols {
                let i = chunk * cols + c;
                if i >= count { break; }
                let rect = Rect::from_min_size(pos2(top.x + c as f32 * (cw + 12.0), top.y), vec2(cw, h));
                let (both, same, gaps, sub) = stats(ref_row, &r.rows[i + 1]);
                ui.painter().rect(rect, CornerRadius::same(12), p.panel, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
                let name_w = cw - 28.0;
                let mut x = rect.min.x + 14.0;
                let nm = widgets::ellipsis(ui.painter(), &r.names[i + 1], theme::semibold(13.0), p.ink, if r.turned.get(i + 1) == Some(&true) { name_w - 100.0 } else { name_w });
                let nwid = nm.size().x;
                ui.painter().galley(pos2(x, rect.min.y + 12.0), nm, Color32::PLACEHOLDER);
                if r.turned.get(i + 1) == Some(&true) { x += nwid + 6.0; pill(ui.painter(), p, pos2(x, rect.min.y + 11.0), "reverse strand", None); }
                let y0 = rect.min.y + 12.0 + 13.0 * 1.5 + 8.0;
                if both > 0 {
                    let pct = same as f64 / both as f64 * 100.0;
                    let g = grade(pct);
                    let col = match g { "good" => mix(Color32::from_rgb(0x2f, 0x8f, 0x5f), 75.0, p.ink), "ok" => mix(Color32::from_rgb(0xb0, 0x7d, 0x1b), 70.0, p.ink), _ => mix(Color32::from_rgb(0xc2, 0x49, 0x3f), 70.0, p.ink) };
                    let big = ui.painter().layout_no_wrap(round1(pct), theme::bold(30.0), col);
                    let bw = big.size().x;
                    ui.painter().galley(pos2(rect.min.x + 14.0, y0), big, Color32::PLACEHOLDER);
                    ui.painter().text(pos2(rect.min.x + 14.0 + bw + 6.0, y0 + 30.0), Align2::LEFT_BOTTOM, "% identical", theme::font(12.0), p.muted);
                    let my = y0 + 38.0;
                    let track = Rect::from_min_size(pos2(rect.min.x + 14.0, my), vec2(cw - 28.0, 6.0));
                    ui.painter().rect_filled(track, CornerRadius::same(255), p.bg);
                    let fill = match g { "good" => Color32::from_rgb(0x6c, 0xc7, 0x9a), "ok" => Color32::from_rgb(0xe4, 0xbe, 0x62), _ => Color32::from_rgb(0xe5, 0x8a, 0x82) };
                    ui.painter().rect_filled(Rect::from_min_size(track.min, vec2(track.width() * pct as f32 / 100.0, 6.0)), CornerRadius::same(255), fill);
                    let facts = format!("{} aligned {}   {} {}   {} gap{}", n(both), if r.protein { "residues" } else { "bases" }, n(sub), if sub == 1 { "difference" } else { "differences" }, n(gaps), if gaps == 1 { "" } else { "s" });
                    let g = widgets::wrapped(ui.painter(), &facts, theme::font(12.0), p.muted, cw - 28.0, 18.0);
                    ui.painter().galley(pos2(rect.min.x + 14.0, my + 14.0), g, Color32::PLACEHOLDER);
                } else {
                    let low = mix(Color32::from_rgb(0xc2, 0x49, 0x3f), 70.0, p.ink);
                    let big = ui.painter().layout_no_wrap("\u{2013}".into(), theme::bold(30.0), low);
                    let bw = big.size().x;
                    ui.painter().galley(pos2(rect.min.x + 14.0, y0), big, Color32::PLACEHOLDER);
                    ui.painter().text(pos2(rect.min.x + 14.0 + bw + 6.0, y0 + 30.0), Align2::LEFT_BOTTOM, "no overlap", theme::font(12.0), p.muted);
                }
            }
            ui.add_space(0.0); // was -4 + 12 - 8
        }
        ui.add_space(10.0);
    }

    fn alignment_blocks(&mut self, ui: &mut Ui, r: &AlignResult) -> Option<usize> {
        let p = pal(ui.ctx());
        let rows: Vec<Vec<char>> = r.rows.iter().map(|x| x.chars().collect()).collect();
        let len = rows[0].len();
        let size = self.m.size;
        let mono = theme::mono(size);
        let ls = size * 0.02;   // .al-bases { letter-spacing: .02em }
        let cw = ui.painter().layout_no_wrap("ACGTACGTAC".into(), mono.clone(), p.ink).size().x / 10.0 + ls;
        let name_w = r.names.iter().map(|x| x.chars().count()).max().unwrap_or(6).clamp(6, 18);
        let name_px = (name_w as f32 * size * 0.62 + 10.0).max(60.0);
        let outer_w = ui.available_width();
        let per = columns_that_fit(outer_w + 48.0, name_w, size, cw);
        self.m.per = per;
        let cons = align::consensus(&r.rows).map(|c| c.conservation).unwrap_or_default();
        let light = len * rows.len() > 80_000;
        let colour_on = self.m.colour && !light;
        let line_h = size * 1.55;
        let ruler_h = size * 0.8 * 1.2;
        let cons_h = size;
        let block_h = 10.0 + ruler_h + line_h * rows.len() as f32 + cons_h + 8.0 + 1.0;
        let blocks = len.div_ceil(per);
        let total_h = blocks as f32 * block_h + 8.0 + 14.0;
        let (area, _) = ui.allocate_exact_size(vec2(outer_w, total_h), Sense::hover());
        ui.painter().rect(area, CornerRadius::same(12), p.panel, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
        let clip = ui.clip_rect();
        let offs = r.offsets.map(|o| vec![o[0], o[1]]).unwrap_or_else(|| vec![0; rows.len()]);
        let mut pos: Vec<usize> = rows.iter().enumerate().map(|(i, _)| offs.get(i).copied().unwrap_or(0)).collect();
        let now = ui.input(|i| i.time);
        let mut flash = false;
        let ref_row = rows[0].clone();
        for b in 0..blocks {
            let (s, e) = (b * per, ((b + 1) * per).min(len));
            let top = area.min.y + 8.0 + b as f32 * block_h;
            let rect = Rect::from_min_size(pos2(area.min.x + 14.0, top), vec2(outer_w - 28.0, block_h));
            let n_counts: Vec<usize> = rows.iter().map(|row| row[s..e].iter().filter(|c| **c != '-').count()).collect();
            let visible = rect.max.y >= clip.min.y - 4.0 && rect.min.y <= clip.max.y + 4.0;
            if let Some((jb, t0)) = self.jump {
                if jb == b {
                    ui.scroll_to_rect(rect, Some(Align::Center));
                    let el = now - t0;
                    if el < 1.6 {
                        let a = if el < 0.64 { 0.28 } else { 0.28 * (1.0 - (el - 0.64) / 0.96) as f32 };
                        ui.painter().rect_filled(rect, CornerRadius::same(8), mix(p.accent, a * 100.0, Color32::TRANSPARENT));
                        flash = true;
                    }
                }
            }
            if visible {
                let painter = ui.painter().with_clip_rect(rect.intersect(clip));
                let mut y = top + 10.0;
                // ruler
                let rl = ruler(s, e);
                painter.text(pos2(rect.min.x + name_px + 0.0, y), Align2::LEFT_TOP, rl, theme::mono(size * 0.8), p.muted);
                y += ruler_h;
                for (i, row) in rows.iter().enumerate() {
                    let nm = r.names[i].clone();
                    let label = if nm.chars().count() > name_w { format!("{}\u{2026}", nm.chars().take(name_w - 1).collect::<String>()) } else { nm };
                    painter.text(pos2(rect.min.x, y + line_h / 2.0), Align2::LEFT_CENTER, label, if i == 0 { theme::semibold(size * 0.92) } else { theme::font(size * 0.92) }, if i == 0 { p.ink } else { p.muted });
                    // runs of the same class
                    let x0 = rect.min.x + name_px;
                    let mut k = s;
                    while k < e {
                        let (c0, _) = cell(row[k], i, k, &ref_row, self.m.dots, colour_on);
                        let mut j = k; let mut text = String::new();
                        while j < e { let (cj, ch) = cell(row[j], i, j, &ref_row, self.m.dots, colour_on); if cj != c0 { break; } text.push(ch); j += 1; }
                        let rx = x0 + (k - s) as f32 * cw;
                        let rr = Rect::from_min_size(pos2(rx, y + 1.0), vec2((j - k) as f32 * cw, line_h - 2.0));
                        let (bg, fg) = match c0 {
                            Cell::Diff => (Some(Color32::from_rgba_unmultiplied(240, 120, 110, 97)), p.ink),
                            Cell::Ins => (Some(Color32::from_rgba_unmultiplied(170, 120, 215, 97)), p.ink),
                            Cell::Gap | Cell::Match => (None, p.muted.gamma_multiply(0.55)),
                            Cell::Colour(c) => (Some(match c { 'A' => Color32::from_rgba_unmultiplied(95, 184, 120, 71), 'C' => Color32::from_rgba_unmultiplied(108, 155, 216, 71), 'G' => Color32::from_rgba_unmultiplied(224, 176, 80, 71), 'T' | 'U' => Color32::from_rgba_unmultiplied(224, 122, 115, 71), _ => Color32::TRANSPARENT }), p.ink),
                            Cell::Plain => (None, p.ink),
                        };
                        if let Some(bg) = bg { if matches!(c0, Cell::Colour(_)) { for (q, ch) in text.chars().enumerate() { let col = match ch { 'A' => Color32::from_rgba_unmultiplied(95, 184, 120, 71), 'C' => Color32::from_rgba_unmultiplied(108, 155, 216, 71), 'G' => Color32::from_rgba_unmultiplied(224, 176, 80, 71), 'T' | 'U' => Color32::from_rgba_unmultiplied(224, 122, 115, 71), _ => Color32::TRANSPARENT }; painter.rect_filled(Rect::from_min_size(pos2(rx + q as f32 * cw, y + 1.0), vec2(cw, line_h - 2.0)), CornerRadius::same(3), col); } } else { painter.rect_filled(rr, CornerRadius::same(3), bg); } }
                        { let mut job = egui::text::LayoutJob::default(); job.append(&text, 0.0, egui::TextFormat { font_id: mono.clone(), color: fg, extra_letter_spacing: ls, ..Default::default() }); let g = painter.layout_job(job); painter.galley(pos2(rx, y + line_h / 2.0 - g.size().y / 2.0), g, fg); }
                        k = j;
                    }
                    let end = pos[i] + n_counts[i];
                    painter.text(pos2(x0 + per as f32 * cw + 12.0, y + line_h / 2.0), Align2::LEFT_CENTER, end.to_string(), theme::mono(size * 0.85), p.muted);
                    y += line_h;
                }
                // conservation bar
                painter.text(pos2(rect.min.x, y + cons_h / 2.0), Align2::LEFT_CENTER, "match", theme::font(size * 0.8), p.muted);
                let x0 = rect.min.x + name_px;
                for k in s..e {
                    let v = cons.get(k).copied().unwrap_or(0.0);
                    let level = ((v * 7.0).round().clamp(0.0, 7.0) as f32 + 1.0) / 8.0;
                    painter.rect_filled(Rect::from_min_max(pos2(x0 + (k - s) as f32 * cw + 0.5, y + cons_h * (1.0 - level)), pos2(x0 + (k - s + 1) as f32 * cw - 0.5, y + cons_h)), 0.0, p.accent);
                }
                if b + 1 < blocks { dashed(&painter, pos2(rect.min.x, rect.max.y - 1.0), rect.max.x, p.line); }
            }
            for (i, c) in n_counts.iter().enumerate() { pos[i] += c; }
        }
        if let Some((_, t0)) = self.jump { if now - t0 > 1.7 { self.jump = None; } else if flash { ui.ctx().request_repaint(); } }
        None
    }

    fn more_section(&mut self, ui: &mut Ui, r: &AlignResult, all: &[Seq], ctx: &mut AppCtx) {
        let p = pal(ui.ctx());
        ui.add_space(16.0);
        heading(ui, "Add, tree and logo", 15.0);
        if !self.m.msg.is_empty() { let t = self.m.msg.clone(); error_banner(ui, &t); }
        let extra: Vec<&Seq> = all.iter().filter(|x| self.m.is_picked(&x.key) && !r.keys.contains(&x.key) && x.protein == r.protein).collect();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(14.0, 8.0);
            if !extra.is_empty() && Btn::new(&format!("Add {} more ticked {} to this alignment", extra.len(), if extra.len() == 1 { "sequence" } else { "sequences" })).show(ui).clicked() { if let Err(e) = self.m.add_more(all) { self.m.msg = e; } }
            ui.label(egui::RichText::new("Distance").font(theme::font(13.0)).color(p.muted));
            let mut sel = if self.m.jc { 1 } else { 0 };
            if widgets::dropdown(ui, "al-model", &mut sel, &["Proportion different", "Corrected for repeated changes"]) { self.m.jc = sel == 1; self.m.figure = None; }
            if Btn::new("Draw a tree").enabled(r.rows.len() >= 2).show(ui).clicked() { self.m.msg.clear(); if let Err(e) = self.m.make_figure("tree") { self.m.figure = None; self.m.msg = e; } }
            if Btn::new("Draw a logo").show(ui).clicked() { self.m.msg.clear(); if let Err(e) = self.m.make_figure("logo") { self.m.figure = None; self.m.msg = e; } }
            let two: Vec<&Seq> = all.iter().filter(|x| r.keys.contains(&x.key)).collect();
            if two.len() == 2 && two.iter().all(|x| !x.protein && !x.pasted) && Btn::new("Compare features").show(ui).clicked() {
                let doc_of = |k: &str| k.strip_prefix('t').and_then(|x| x.parse::<u64>().ok()).and_then(|id| ctx.tabs.iter().find(|t| t.id == id)).and_then(|t| t.view.as_ref()).and_then(|v| v.doc()).cloned();
                self.m.msg.clear();
                match (doc_of(&two[0].key), doc_of(&two[1].key)) { (Some(a), Some(b)) => match AlignmentModel::compare_docs(&a, &b) { Ok(c) => self.m.cmp = Some(c), Err(e) => self.m.msg = e }, _ => self.m.msg = "Open both sequences to compare their features.".into() }
            }
        });
        if let Some(f) = &self.m.figure {
            paint_scene(ui, &f.scene);
            ui.horizontal_wrapped(|ui| {
                if Btn::new("Save as SVG").show(ui).clicked() { self.requests.push(Request::Save { name: f.name.into(), bytes: scene::to_svg(&f.scene).into_bytes(), ext: "svg".into() }); }
                if Btn::new("Save as PDF").show(ui).clicked() { self.requests.push(Request::Save { name: f.name.into(), bytes: scene::to_pdf(std::slice::from_ref(&f.scene)), ext: "pdf".into() }); }
                if let Some(nw) = &f.newick { if Btn::new("Save tree as Newick text").show(ui).clicked() { self.requests.push(Request::Save { name: "tree".into(), bytes: nw.clone().into_bytes(), ext: "txt".into() }); } }
            });
            if !f.note.is_empty() { note_box(ui, &f.note); }
        }
        if let Some(c) = &self.m.cmp {
            ui.add_space(16.0);
            heading(ui, "Features compared", 15.0);
            note_box(ui, &format!("{} and {}: {}% of the longer sequence is shared in order. {}", r.names[0], r.names[1], round1(c.identity * 100.0), c.lines.join(" ")));
            if c.features.is_empty() { note_box(ui, "No feature differs."); } else {
                let rows: Vec<Vec<String>> = c.features.iter().map(|t| vec![t.clone()]).collect();
                data_table(ui, "al-cmp", &[0.0], &["Difference"], &rows, Some(340.0), None);
            }
        }
        let _ = (rich as fn(_, _, _, _, _) -> _, Span::t(""), DocParts::default());
    }
}


fn dashed(painter: &egui::Painter, from: egui::Pos2, to_x: f32, color: Color32) {
    let mut x = from.x;
    while x < to_x { painter.line_segment([pos2(x, from.y), pos2((x + 4.0).min(to_x), from.y)], Stroke::new(1.0_f32, color)); x += 7.0; }
}
/// `.al-badge`: accent pill with small capitals. Returns its width.
/// The width [`pill_badge`] will take, without painting it (so a row can be measured before it is allocated).
fn pill_badge_w(ui: &Ui, text: &str) -> f32 {
    widgets::tracked(ui.painter(), text, theme::bold(10.5), Color32::WHITE, 0.5).size().x + 14.0
}
fn pill_badge(ui: &Ui, at: egui::Pos2, text: &str) -> f32 {
    let p = pal(ui.ctx());
    let g = widgets::tracked(ui.painter(), text, theme::bold(10.5), Color32::from_rgb(0x17, 0x30, 0x2f), 0.5);
    let r = Rect::from_min_size(at, vec2(g.size().x + 14.0, 18.0));
    ui.painter().rect_filled(r, CornerRadius::same(255), p.accent);
    ui.painter().galley(pos2(r.min.x + 7.0, r.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    r.width()
}
/// `.al-label`: 11px semibold capitals, muted, with an optional count on the right.
fn label_row(ui: &mut Ui, text: &str, count: Option<String>) {
    let p = pal(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let g = widgets::tracked(ui.painter(), &text.to_uppercase(), theme::semibold(11.0), p.muted, 0.55);
    ui.painter().galley(pos2(rect.min.x, rect.center().y - g.size().y / 2.0), g, Color32::PLACEHOLDER);
    if let Some(c) = count { ui.painter().text(pos2(rect.max.x, rect.center().y), Align2::RIGHT_CENTER, c, theme::font(11.0), p.muted); }
}
/// `.al-placeholder`: an icon in a rounded tile, a heading and a paragraph, centred.
fn placeholder(ui: &mut Ui, title: &str, text: &str) {
    let p = pal(ui.ctx());
    let w = ui.available_width().min(460.0);
    let h = ui.available_height();
    ui.add_space(h * 0.12);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(54.0, 54.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(16), mix(p.accent, 25.0, Color32::TRANSPARENT));
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(26.0, 26.0)), Icon::Align, p.ink);
        ui.add_space(6.0);
        ui.label(egui::RichText::new(title).font(theme::semibold(17.0)).color(p.ink));
        ui.add_space(6.0);
        let g = widgets::wrapped(ui.painter(), text, theme::font(13.5), p.muted, w, 13.5 * 1.55);
        let (rr, _) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
        let mut g2 = g;
        let _ = &mut g2;
        ui.painter().galley(pos2(ui.max_rect().center().x - w / 2.0, rr.min.y), g2, Color32::PLACEHOLDER);
    });
}

/// `.al-seg`: a grid of equal buttons in a bordered tray; the chosen one is a raised panel with an accent ring. Returns true on change.
fn al_seg(ui: &mut Ui, sel: &mut usize, labels: &[&str]) -> bool {
    let p = pal(ui.ctx());
    let w = ui.available_width();
    let (tray, _) = ui.allocate_exact_size(vec2(w, 3.0 * 2.0 + 2.0 + 30.0), Sense::hover());
    ui.painter().rect(tray, CornerRadius::same(10), p.bg, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
    let inner = tray.shrink(4.0);
    let bw = (inner.width() - 2.0 * (labels.len() as f32 - 1.0)) / labels.len() as f32;
    let mut changed = false;
    for (i, l) in labels.iter().enumerate() {
        let r = Rect::from_min_size(pos2(inner.min.x + i as f32 * (bw + 2.0), inner.min.y), vec2(bw, inner.height()));
        let resp = ui.interact(r, ui.id().with(("al-seg", i)), Sense::click());
        let on = *sel == i;
        if on {
            ui.painter().rect_filled(r.translate(vec2(0.0, 1.0)), CornerRadius::same(8), Color32::from_black_alpha(26));
            ui.painter().rect(r, CornerRadius::same(8), p.panel, Stroke::new(1.0_f32, mix(p.accent, 60.0, Color32::TRANSPARENT)), StrokeKind::Inside);
        }
        let col = if on || resp.hovered() { p.ink } else { p.muted };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, l, if on { theme::semibold(12.0) } else { theme::font(12.0) }, col);
        if resp.clicked() && !on { *sel = i; changed = true; }
    }
    changed
}
