//! Gene-synthesis feasibility screen: will a vendor probably accept this sequence?
//!
//! Two kinds of finding, never mixed up:
//! * **vendor** findings apply a rule the vendor states on its own page (`data/synthesis-rules.json`, with the URL, the date it was
//!   read and what the page says): length range, allowed letters, global GC limits, homopolymer limits. A vendor finding of kind
//!   `fail` means the vendor's stated rule is broken.
//! * **program** findings are CloneBio's own rules of thumb for the things vendors only describe in words (repeats, extreme local GC)
//!   and for sites the user does not want inside the part (the enzymes of a Golden Gate design). They are labelled `program` and use
//!   `diagnostic::LIMITS`; no vendor number is implied.
//! Vendors decide by their own (often machine-learned) scoring, so "no findings" is not a promise of acceptance, and the report says so.
//! The CcdB rule of Twist cannot be checked here (no CcdB sequence is shipped); the report lists it as not checked.

use crate::diagnostic;
use crate::enzymes;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
pub struct Source { pub url: String, pub read: String, pub says: String }

#[derive(Debug, Clone, Deserialize)]
pub struct Homopolymer { #[serde(rename = "AT")] pub at: Option<usize>, #[serde(rename = "GC")] pub gc: Option<usize>, pub any: Option<usize> }

#[derive(Debug, Clone, Deserialize)]
pub struct Vendor {
    pub id: String, pub name: String, pub length: [usize; 2],
    #[serde(rename = "gcGlobalPercent")] pub gc_global: Option<[f64; 2]>,
    pub homopolymer: Homopolymer, pub alphabet: String, pub unquantified: Vec<String>, pub sources: Vec<Source>,
}

#[derive(Deserialize)]
struct File { vendors: Vec<Vendor> }

pub fn vendors() -> &'static [Vendor] {
    static V: OnceLock<Vec<Vendor>> = OnceLock::new();
    V.get_or_init(|| serde_json::from_str::<File>(include_str!("../data/synthesis-rules.json")).expect("synthesis-rules.json is valid").vendors)
}
pub fn vendor(id: &str) -> Option<&'static Vendor> { vendors().iter().find(|v| v.id == id) }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    /// `vendor` or `program`.
    pub origin: &'static str,
    /// `fail`, `warn` or `info`.
    pub level: &'static str,
    pub code: String,
    /// 0-based start and length on the sequence (length 0: the whole sequence).
    pub at: usize,
    pub len: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub vendor: String,
    pub length: usize,
    pub gc_percent: f64,
    pub findings: Vec<Finding>,
    /// True when no vendor rule is broken (program findings may remain).
    pub within_stated_rules: bool,
    pub not_checked: Vec<String>,
    pub source_note: String,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Enzymes whose sites should not be inside the part (program finding).
    pub enzymes: Vec<String>,
    /// Report repeats of the program's length (`diagnostic::LIMITS.repeat_length`) and extreme local GC.
    pub program_checks: bool,
}

fn runs(seq: &[u8]) -> Vec<(usize, usize, u8)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < seq.len() { let mut j = i; while j < seq.len() && seq[j] == seq[i] { j += 1 } out.push((i, j - i, seq[i])); i = j }
    out
}

pub fn screen(seq: &str, vendor_id: &str, o: &Options) -> Result<Report, String> {
    let v = vendor(vendor_id).ok_or_else(|| format!("Unknown vendor rule set: {vendor_id}"))?;
    let up = seq.to_uppercase();
    let b = up.as_bytes();
    let n = b.len();
    let mut f: Vec<Finding> = Vec::new();
    let fail = |code: &str, at: usize, len: usize, m: String| Finding { origin: "vendor", level: "fail", code: code.into(), at, len, message: m };
    if n < v.length[0] || n > v.length[1] {
        f.push(fail("length", 0, 0, format!("{} bases is outside the {} to {} bp {} accepts.", n, v.length[0], v.length[1], v.name)));
    }
    let bad: Vec<usize> = b.iter().enumerate().filter(|(_, c)| !v.alphabet.as_bytes().contains(c)).map(|(i, _)| i).collect();
    if let Some(&first) = bad.first() { f.push(fail("letters", first, 1, format!("{} letters other than {} (first at base {}); {} takes only {}.", bad.len(), v.alphabet, first + 1, v.name, v.alphabet))) }
    let gc = if n == 0 { 0.0 } else { b.iter().filter(|&&c| c == b'G' || c == b'C').count() as f64 * 100.0 / n as f64 };
    if let (Some([lo, hi]), true) = (v.gc_global, n > 0) {
        if gc < lo || gc > hi { f.push(fail("gc-global", 0, 0, format!("GC is {gc:.1}%; {} names under {lo}% or over {hi}% as extreme.", v.name))) }
    }
    for (at, len, c) in runs(b) {
        let limit = match c { b'A' | b'T' => v.homopolymer.at, b'G' | b'C' => v.homopolymer.gc, _ => None }.or(v.homopolymer.any);
        // the more specific limit wins when both exist
        let limit = match (match c { b'A' | b'T' => v.homopolymer.at, b'G' | b'C' => v.homopolymer.gc, _ => None }, v.homopolymer.any) { (Some(a), Some(b2)) => Some(a.min(b2)), _ => limit };
        if let Some(l) = limit { if len >= l { f.push(fail("homopolymer", at, len, format!("A run of {len} {} at base {}; {} states {l} or more as a problem.", c as char, at + 1, v.name))) } }
    }
    if o.program_checks {
        let pf = |level: &'static str, code: &str, at: usize, len: usize, m: String| Finding { origin: "program", level, code: code.into(), at, len, message: m };
        for r in diagnostic::repeats(&up, false, diagnostic::LIMITS.repeat_length, 5) {
            f.push(pf("warn", "repeat", r.a, r.length, format!("{} bases at {} {} at {}; {} describes repeats as a risk but gives no limit, this is CloneBio's own rule of thumb ({} bases).", r.length, r.a + 1, if r.inverted { "are repeated in reverse complement" } else { "are repeated" }, r.b + 1, v.name, diagnostic::LIMITS.repeat_length)));
        }
        let w = diagnostic::LIMITS.gc_window;
        if n >= w {
            let mut gcn = b[..w].iter().filter(|&&c| c == b'G' || c == b'C').count();
            let mut bad_from: Option<usize> = None;
            for i in 0..=n - w {
                if i > 0 { if matches!(b[i - 1], b'G' | b'C') { gcn -= 1 } if matches!(b[i + w - 1], b'G' | b'C') { gcn += 1 } }
                let p = gcn as f64 * 100.0 / w as f64;
                let out = p < diagnostic::LIMITS.gc_low || p > diagnostic::LIMITS.gc_high;
                if out && bad_from.is_none() { bad_from = Some(i) }
                if !out { if let Some(s) = bad_from.take() { f.push(pf("warn", "gc-local", s, i - 1 - s + w, format!("GC outside {}-{}% in {w}-base windows from base {} (CloneBio's rule of thumb; {} gives no local limit).", diagnostic::LIMITS.gc_low, diagnostic::LIMITS.gc_high, s + 1, v.name))) } }
            }
            if let Some(s) = bad_from { f.push(pf("warn", "gc-local", s, n - s, format!("GC outside {}-{}% in {w}-base windows from base {} (CloneBio's rule of thumb; {} gives no local limit).", diagnostic::LIMITS.gc_low, diagnostic::LIMITS.gc_high, s + 1, v.name))) }
        }
    }
    for name in &o.enzymes {
        let Some(e) = enzymes::by_name(name) else { continue };
        for s in enzymes::find_sites(&up, false, e) {
            f.push(Finding { origin: "program", level: "warn", code: "site".into(), at: s.from as usize, len: e.site.len(), message: format!("{} site at base {} inside the part (it would be cut in a Golden Gate or restriction step).", e.name, s.from + 1) });
        }
    }
    f.sort_by(|a, b| a.at.cmp(&b.at).then(a.code.cmp(&b.code)));
    let within = !f.iter().any(|x| x.origin == "vendor" && x.level == "fail");
    let mut not_checked = vec![format!("What {} does not quantify: {}. Their ordering tool scores the sequence itself.", v.name, v.unquantified.join(", "))];
    if v.id.starts_with("twist") { not_checked.push("Twist's rule against including CcdB is not checked (no CcdB sequence is shipped).".into()) }
    let src = v.sources.iter().map(|s| format!("{} (read {})", s.url, s.read)).collect::<Vec<_>>().join("; ");
    Ok(Report { vendor: v.name.clone(), length: n, gc_percent: gc, findings: f, within_stated_rules: within, not_checked, source_note: format!("Vendor rules from {src}. Passing these is not a promise the order is accepted.") })
}
