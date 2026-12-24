//! What the workbench says about the open sequence: the linter bar (problems worth a look, with a fix when there is one) and the
//! selection HUD (length, GC, Tm and translation of the selected bases).
//!
//! The linter reports facts it can prove from the record (a site found, a stop codon found), never guesses. Its Golden Gate
//! check looks at the enzymes of `enzymelists::GG` that most people use (BsaI, BsmBI, BbsI, SapI) inside coding sequences, which is
//! where silent domestication applies (`domesticate.rs`).

use crate::domesticate;
use crate::dna;
use crate::enzymes;
use crate::formats::Doc;
use crate::gencode;
use crate::thermo;
use serde::Serialize;
use serde_json::Value;

/// How loudly the bar shows a problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Severity { High, Medium, Low }

/// What the fix button does.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Fix { Domesticate { enzymes: Vec<String> } }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem { pub severity: Severity, pub code: &'static str, pub message: String, pub fix: Option<Fix>, /// 0-based range to show when the problem is clicked.
    pub at: Option<(usize, usize)> }

pub const LINT_ENZYMES: [&str; 4] = ["BsaI", "BsmBI", "BbsI", "SapI"];

fn s(n: usize) -> &'static str { if n == 1 { "" } else { "s" } }

/// The problems of a DNA record, most serious first.
pub fn lint(doc: &Doc) -> Vec<Problem> {
    let mut out = Vec::new();
    if doc.molecule == "protein" || doc.seq.is_empty() { return out }
    let n = doc.seq.len() as i64;
    let up = doc.seq.to_uppercase();
    // coding sequences: integrity
    for f in doc.features.iter().filter(|f| f.r#type == "CDS") {
        let label = if f.name.is_empty() { "A CDS".to_string() } else { format!("CDS {}", f.name) };
        let Ok(gf) = serde_json::from_value::<gencode::Feature>(serde_json::to_value(f).unwrap_or(Value::Null)) else { continue };
        let Ok(t) = gencode::translate_cds(&doc.seq, &gf, None) else { continue };
        let at = f.locations.first().map(|l| (l.from.max(0) as usize, l.to.max(0) as usize));
        if t.stop_inside { out.push(Problem { severity: Severity::High, code: "stop-inside", message: format!("{label} has a stop codon before its end."), fix: None, at }) }
        if t.partial { out.push(Problem { severity: Severity::Medium, code: "partial-codon", message: format!("{label} is not a whole number of codons."), fix: None, at }) }
        else if !t.start_ok && !f.locations.iter().any(|l| l.open_from == Some(true) || l.open_to == Some(true)) { out.push(Problem { severity: Severity::Low, code: "no-start", message: format!("{label} does not begin with a start codon."), fix: None, at }) }
    }
    // Golden Gate enzymes inside coding sequences
    let (regions, _) = domesticate::regions_of(&doc.features);
    if !regions.is_empty() {
        let mut inside: Vec<(String, usize)> = Vec::new();
        let mut first_at: Option<(usize, usize)> = None;
        for name in LINT_ENZYMES {
            let Some(e) = enzymes::by_name(name) else { continue };
            let mut count = 0;
            for site in enzymes::find_sites(&up, doc.circular, e) {
                let len = e.site.len() as i64;
                let hit = regions.iter().any(|r| {
                    let rr = dna::Range { from: r.from, to: r.to };
                    (0..len).any(|k| rr.contains((site.from + k).rem_euclid(n)))
                });
                if hit { count += 1; first_at.get_or_insert((site.from as usize, (site.from + len) as usize % doc.seq.len().max(1))); }
            }
            if count > 0 { inside.push((name.to_string(), count)) }
        }
        if !inside.is_empty() {
            let list = inside.iter().map(|(nm, c)| format!("{c} internal {nm} site{}", s(*c))).collect::<Vec<_>>().join(", ");
            out.push(Problem { severity: Severity::Medium, code: "internal-site", message: format!("{list} in a coding sequence."), fix: Some(Fix::Domesticate { enzymes: inside.iter().map(|x| x.0.clone()).collect() }), at: first_at });
        }
    }
    let amb = up.bytes().filter(|b| !b"ACGT".contains(b)).count();
    if amb > 0 { out.push(Problem { severity: Severity::Low, code: "ambiguous", message: format!("{amb} base{} that {} not A, C, G or T.", s(amb), if amb == 1 { "is" } else { "are" }), fix: None, at: None }) }
    out.sort_by_key(|p| match p.severity { Severity::High => 0, Severity::Medium => 1, Severity::Low => 2 });
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Selection {
    pub from: usize, pub to: usize, pub length: usize,
    pub gc_percent: f64,
    /// Melting temperature in C and how it was got: `nn` (nearest neighbour, 8 to 60 bases) or `long` (the long-DNA rule of thumb, over 60).
    pub tm: Option<f64>, pub tm_kind: &'static str,
    /// The selection read from its first base in the standard code (stop as `*`); empty under three bases.
    pub translation: String,
}

/// The HUD numbers for the range `from..to` (half open; `from > to` runs over the origin of a circular record). `cond` are the Tm conditions.
pub fn selection_summary(doc: &Doc, from: usize, to: usize, cond: &Value) -> Selection {
    let n = doc.seq.len();
    let text: String = if from <= to { doc.seq.get(from..to.min(n)).unwrap_or("").to_string() } else { format!("{}{}", doc.seq.get(from..).unwrap_or(""), doc.seq.get(..to.min(n)).unwrap_or("")) }.to_uppercase();
    let len = text.len();
    let gc = if len == 0 { 0.0 } else { text.bytes().filter(|&b| b == b'G' || b == b'C').count() as f64 * 100.0 / len as f64 };
    let pure = len > 0 && text.bytes().all(|b| b"ACGT".contains(&b));
    let (tm, kind) = if !pure { (None, "") } else if (8..=60).contains(&len) {
        let t = thermo::tm(&text, cond, &thermo::TmOpts::default()).tm;
        (if t.is_finite() { Some(t) } else { None }, "nn")
    } else if len > 60 { (Some(thermo::long_dna_tm(gc, len as f64, cond)), "long") } else { (None, "") };
    let translation = if len >= 3 { gencode::translate(&text, &gencode::TranslateOpts { table: 1, frame: 0, to_stop: false }).unwrap_or_default() } else { String::new() };
    Selection { from, to, length: len, gc_percent: gc, tm, tm_kind: kind, translation }
}
