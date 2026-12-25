//! First-run help: sample benches made from the project's own example plasmid, a short checklist that ticks itself off as things are done, and
//! worked explanations whose numbers are checked by tests against the code. Pure; the page decides where the checklist is kept and what
//! happens when a bench is opened. Port of `main:app/js/core/onboarding.js`.
//!
//! The example plasmid is the document `formats::parse` makes of `examples::PLASMID_GB`. Documents are JSON values shaped like the `formats` documents.

use crate::figures::{self, Doc};
use serde::Serialize;
use serde_json::{json, Value};

const BENCHES: [(&str, &str, &str, &[&str]); 2] = [
    ("digest", "Example: cut and run a gel", "A small plasmid, a digest and a simulated gel.", &[
        "Open the Digest tab under the map.",
        "Type EcoRI and HindIII in the enzyme box.",
        "The plasmid is 2,657 bp and has one site for each, 51 bases apart: the digest makes a 51 bp fragment and a 2,606 bp fragment.",
        "Press Show on gel to see both bands next to a ladder in Simulate Gel.",
    ]),
    ("transfer", "Example: carry annotations across", "A copy with a shortened origin and one changed codon, to carry the annotations onto.", &[
        "Open plasmid-variant and its Features tab.",
        "Open \"Carry annotations from another sequence\", below the list of annotations, choose example-plasmid and press Compare.",
        "The multiple cloning site arrives whole; the resistance gene arrives with changes (one base differs, and the protein is one amino acid different); the origin arrives cut short, with 40 bases missing at its 5′ end.",
        "Tick what you want and press Add.",
    ]),
];

const STEPS: [(&str, &str); 6] = [
    ("open", "Open a sequence, or open an example bench from the Help menu."),
    ("map", "Click an annotation on the map and see its bases selected in the sequence."),
    ("digest", "Choose enzymes in the Cuts or Digest tab and look at the fragments."),
    ("gel", "Simulate a gel from a digest."),
    ("save", "Save a sequence as a GenBank file. Your files are your library."),
    ("note", "Add a note to a sequence that has been saved."),
];

/// A step of the first-run checklist.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step { pub id: &'static str, pub text: &'static str }

/// The first-run checklist.
pub fn steps() -> Vec<Step> { STEPS.iter().map(|&(id, text)| Step { id, text }).collect() }

/// What was kept of the checklist: the ids of the steps that are done.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress { pub done: Vec<String> }

fn known(id: &str) -> bool { STEPS.iter().any(|s| s.0 == id) }

/// Reads whatever was kept, ignoring anything it does not know (an id twice counts once, in the order first seen).
pub fn progress(stored: &Value) -> Progress {
    let mut done: Vec<String> = vec![];
    if let Some(a) = stored.get("done").and_then(|d| d.as_array()) {
        for x in a {
            if let Some(s) = x.as_str() { if known(s) && !done.iter().any(|d| d == s) { done.push(s.to_string()) } }
        }
    }
    Progress { done }
}

/// A step is done (a new value; the old one is untouched). An unknown step, or one already done, changes nothing.
pub fn mark(stored: &Value, id: &str) -> Progress {
    let mut p = progress(stored);
    if known(id) && !p.done.iter().any(|d| d == id) { p.done.push(id.to_string()) }
    p
}

/// The steps not yet done.
pub fn remaining(stored: &Value) -> Vec<Step> {
    let d = progress(stored).done;
    steps().into_iter().filter(|s| !d.iter().any(|x| x == s.id)).collect()
}

pub fn finished(stored: &Value) -> bool { remaining(stored).is_empty() }

/// The example plasmid (a new value each time).
pub fn plasmid() -> Doc {
    let parsed = crate::formats::parse("example-plasmid.gb", crate::examples::PLASMID_GB.as_bytes(), None).expect("the example plasmid reads");
    serde_json::from_value(serde_json::to_value(&parsed.docs[0]).expect("a document is plain data")).expect("a document has the shape figures reads")
}

/// A document the way `formats.makeDoc` makes one with no features, primers or notes.
fn make_doc(name: &str, seq: &str, circular: bool) -> Value {
    json!({ "name": name, "molecule": "DNA", "seq": seq, "circular": circular, "features": [], "primers": [], "meta": {} })
}

/// The example plasmid made into a variant, and what changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Variant { pub doc: Value, pub change: String }

/// The example plasmid, without annotations, with the first 40 bases of the origin gone and one codon of the resistance gene changed to another amino acid.
pub fn variant(src: &Doc) -> Variant {
    let ori = src.features.iter().find(|f| f.ftype == "rep_origin");
    let cds = src.features.iter().find(|f| f.ftype == "CDS");
    let mut seq: Vec<u8> = src.seq.as_bytes().to_vec();
    if let Some(cds) = cds {
        let cods = figures::codons_of(src, cds);
        if !cods.is_empty() {
            let mid = &cods[cods.len() / 2];
            'outer: for pos in mid.lo..=mid.hi {
                for b in *b"ACGT" {
                    if seq.get(pos as usize) == Some(&b) { continue }
                    let mut s = seq.clone();
                    if (pos as usize) < s.len() { s[pos as usize] = b } else { s.push(b) }
                    let d = Doc { seq: String::from_utf8_lossy(&s).into_owned(), ..src.clone() };
                    let c = figures::codons_of(&d, cds);
                    let ok = c.len() == cods.len() && c.iter().enumerate().all(|(i, x)| if i == mid.index { x.aa != mid.aa && x.aa != "*" } else { x.aa == cods[i].aa });
                    if ok { seq = s; break 'outer }
                }
            }
        }
    }
    let cut = ori.and_then(|o| o.locations.first()).map_or(0, |l| l.from.max(0) as usize);
    let removed = 40usize;
    let out: Vec<u8> = if ori.is_some() { let a = cut.min(seq.len()); let b = (cut + removed).min(seq.len()); [&seq[..a], &seq[b..]].concat() } else { seq };
    Variant { doc: make_doc("plasmid-variant", &String::from_utf8_lossy(&out), true), change: format!("{removed} bases removed at the start of the origin, and one codon of the resistance gene changed") }
}

/// A document in a bench, with the name it is opened under.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BenchItem { pub name: String, pub doc: Value }

/// A sample bench: a name, a blurb, the steps to follow and the documents to open.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bench { pub id: &'static str, pub name: &'static str, pub blurb: &'static str, pub steps: Vec<&'static str>, pub items: Vec<BenchItem> }

/// The sample benches, built from the example plasmid; the documents are new each time.
pub fn benches() -> Vec<Bench> {
    let base = serde_json::to_value(plasmid()).unwrap();
    let v = variant(&plasmid());
    let vname = v.doc["name"].as_str().unwrap_or("").to_string();
    BENCHES.iter().map(|&(id, name, blurb, steps)| {
        let items = if id == "digest" { vec![BenchItem { name: "example-plasmid".into(), doc: base.clone() }] }
            else { vec![BenchItem { name: "example-plasmid".into(), doc: base.clone() }, BenchItem { name: vname.clone(), doc: v.doc.clone() }] };
        Bench { id, name, blurb, steps: steps.to_vec(), items }
    }).collect()
}
