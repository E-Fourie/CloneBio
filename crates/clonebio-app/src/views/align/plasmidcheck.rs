//! Whole-plasmid check from reads, as a card of the Sanger reads tab: "does this FASTQ run match my plasmid?". The reads are the
//! FASTQ opened in the card above it; the plasmid is the tab's "Expected sequence". The work (aligning every read) runs on a
//! background thread through `clonebio_core::plasmidcheck`; this file holds the state and the thread, `sanger.rs` draws it.
use clonebio_core::{formats::{make_doc, Doc, DocParts}, plasmidcheck::{self, CheckOpts, CheckReport}};
use std::sync::{mpsc::{channel, Receiver}, Arc};

#[derive(Default)]
pub struct PlasmidPane {
    pub report: Option<CheckReport>,
    pub name: String,
    pub error: String,
    pub busy: bool,
    pub min_depth: f64,
    rx: Option<Receiver<Result<(String, CheckReport), String>>>,
}

fn check_text(name: &str, reference: &Doc, text: &str, min_depth: f64) -> Result<(String, CheckReport), String> {
    let reads = plasmidcheck::reads_from_fastq(text, 5_000_000)?;
    if reads.is_empty() { return Err("The read file has no reads.".into()) }
    let o = CheckOpts { circular: reference.circular, min_depth: min_depth.max(1.0) as usize, ..Default::default() };
    Ok((format!("{name} against {}", reference.name), plasmidcheck::check(&reference.seq, &reads, &o)))
}

impl PlasmidPane {
    pub fn new() -> Self { PlasmidPane { min_depth: 5.0, ..Default::default() } }
    pub fn forget(&mut self) { self.report = None; self.error.clear(); }
    /// Start the check on a background thread.
    pub fn run(&mut self, name: &str, reference: &Doc, text: Arc<String>) {
        self.forget();
        self.busy = true;
        let (name, reference, depth) = (name.to_string(), reference.clone(), self.min_depth);
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || { let _ = tx.send(check_text(&name, &reference, &text, depth)); });
    }
    /// The same, here and now (tests and demo scenes).
    pub fn run_blocking(&mut self, name: &str, reference: &Doc, text: &str) {
        self.forget();
        match check_text(name, reference, text, self.min_depth) { Ok((n, r)) => { self.name = n; self.report = Some(r) } Err(e) => self.error = e }
    }
    /// Pick up a finished check; true when something changed.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let Ok(m) = rx.try_recv() else { return false };
        self.rx = None; self.busy = false;
        match m { Ok((n, r)) => { self.name = n; self.report = Some(r) } Err(e) => self.error = e }
        true
    }
    /// The consensus as a new sequence.
    pub fn consensus_doc(&self, circular: bool) -> Option<Doc> {
        let r = self.report.as_ref()?;
        Some(make_doc(DocParts { name: Some("Plasmid consensus from reads".into()), molecule: Some("DNA".into()), seq: Some(r.consensus.clone()), circular, ..Default::default() }))
    }
}
