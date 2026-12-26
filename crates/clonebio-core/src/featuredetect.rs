//! Finds known features (promoters, origins, resistance genes, ...) in a sequence by matching a library of feature
//! sequences. Port of `main:app/js/core/featuredetect.js`.
//!
//!   - [`detect`]: a library entry is `{ name, type, seq, source? }`, its sequence written in the feature's own direction. A
//!     match is the whole entry found on either strand with a few substitutions (no insertions or deletions), at or above
//!     `min_identity`. `from`/`to` are 0-based and half-open like the rest of CloneBio (`from > to` when a circular match
//!     crosses the origin) and `strand` is 1 when the entry matches the top strand as written, -1 when its reverse complement does.
//!     `existing` is true when the sequence already carries a feature of the same type over the same place.
//!   - [`detect_proteins`]: coding sequences found by their protein, whatever codons they use.
//!   - [`detect_tags`]: short peptide tags and protease sites in any of the six frames.
//!   - [`learn`]: library entries made from the annotations of sequences you already have. [`merge`]: two libraries as one.
//!
//! The built-in tables ([`feature_library`], [`protein_features`], [`protein_tags`]) are the JSON files in `data/`, made from
//! `app/js/data` by `d415f88:scripts/parity/docmodel.js`. Sequences are ASCII, as everywhere in the core.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::dna::{self, reverse_complement as rc};
use crate::edit::{u16_slice, Document};

const SKIP_TYPES: [&str; 12] = ["source", "gene", "misc_binding", "old_sequence", "misc_difference", "variation", "primer_bind", "mat_peptide", "prim_transcript", "mRNA", "exon", "intron"];
const KMER: usize = 4;

/// A feature of the library: its own-direction sequence, with the plasmids it was seen in (`support`) kept in `extra`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub seq: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The active-site residues of a nuclease: if they are changed (for example D10A and H840A in Cas9) the protein is named as
/// the dead or nicking version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalytic {
    /// `(position starting at 1, wild-type residue)`
    pub sites: Vec<(i64, String)>,
    pub dead: String,
    pub nickase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// A reference protein.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProteinEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accession: Option<String>,
    pub seq: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalytic: Option<Catalytic>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A short peptide tag or protease site (`cut` is where a protease cuts, counted in residues from the start of the site).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TagEntry {
    pub name: String,
    pub seq: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<i64>,
}

fn table<T: serde::de::DeserializeOwned>(cell: &'static OnceLock<Vec<T>>, text: &str) -> &'static [T] {
    cell.get_or_init(|| serde_json::from_str(text).expect("the built-in table is valid JSON"))
}

/// The built-in library of common plasmid features (`main:app/js/data/feature-library.js`).
pub fn feature_library() -> &'static [LibraryEntry] {
    static C: OnceLock<Vec<LibraryEntry>> = OnceLock::new();
    table(&C, include_str!("../data/feature-library.json"))
}

/// The built-in reference proteins (`main:app/js/data/protein-features.js`).
pub fn protein_features() -> &'static [ProteinEntry] {
    static C: OnceLock<Vec<ProteinEntry>> = OnceLock::new();
    table(&C, include_str!("../data/protein-features.json"))
}

/// The built-in peptide tags and protease sites (`main:app/js/data/protein-tags.js`).
pub fn protein_tags() -> &'static [TagEntry] {
    static C: OnceLock<Vec<TagEntry>> = OnceLock::new();
    table(&C, include_str!("../data/protein-tags.json"))
}

/// One feature found in a sequence.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detected {
    pub name: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub from: i64,
    pub to: i64,
    pub strand: i64,
    pub length: i64,
    pub mismatches: i64,
    pub identity: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Set on a hit found by its protein or as a peptide tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protein: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accession: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<bool>,
    pub existing: bool,
}

/// Every start where `pattern` matches `text` with at most `max_mis` substitutions, with its mismatch count, in the order found
/// (by looking for exact copies of the pieces the pattern splits into: if there are at most k mismatches, one of k + 1 pieces
/// must match exactly).
pub fn approximate(text: &str, pattern: &str, max_mis: usize) -> Vec<(usize, usize)> {
    let (t, p) = (text.as_bytes(), pattern.as_bytes());
    let l = p.len();
    let pieces = max_mis + 1;
    let size = l / pieces;
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    for k in 0..pieces {
        let a = k * size;
        let b = if k == pieces - 1 { l } else { a + size };
        let piece = &p[a..b];
        let mut from = 0;
        while let Some(i) = find_from(t, piece, from) {
            from = i + 1;
            if i < a { continue }
            let start = i - a;
            if start + l > t.len() || seen.contains(&start) { continue }
            let mut mis = 0;
            let mut j = 0;
            while j < l && mis <= max_mis { if t[start + j] != p[j] { mis += 1 } j += 1 }
            if mis <= max_mis { seen.insert(start); found.push((start, mis)) }
        }
    }
    found
}

fn find_from(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if n.is_empty() { return if from <= h.len() { Some(from) } else { Some(h.len()) } }
    if from >= h.len() { return None }
    h[from..].windows(n.len()).position(|w| w == n).map(|i| i + from)
}

fn overlap(a1: i64, a2: i64, b1: i64, b2: i64) -> i64 { 0.max(a2.min(b2) - a1.max(b1)) }

fn span(from: i64, to: i64, n: i64) -> Vec<(i64, i64)> { if to > from { vec![(from, to)] } else { vec![(from, n), (0, to)] } }

/// Finds the library's features in `doc`; `min_identity` defaults to 0.95.
pub fn detect(doc: &Document, library: &[LibraryEntry], min_identity: Option<f64>) -> Vec<Detected> {
    let min_identity = min_identity.unwrap_or(0.95);
    let seq = doc.seq.to_uppercase();
    let n = seq.len() as i64;
    let circular = doc.is_circular();
    let mut hits: Vec<Detected> = Vec::new();
    for entry in library {
        let e = entry.seq.to_uppercase();
        let l = e.len() as i64;
        if l < 17 || l > n { continue }
        let max_mis = (((l as f64) * (1.0 - min_identity)).floor().min(12.0)).max(0.0) as usize;
        // on a circular sequence a match may run over the origin, so the start is repeated after the end
        let text = if circular { format!("{seq}{}", &seq[..(l - 1) as usize]) } else { seq.clone() };
        for (strand, pattern) in [(1i64, e.clone()), (-1, rc(&e))] {
            for (start, mis) in approximate(&text, &pattern, max_mis) {
                if start as i64 >= n { continue }
                let end = start as i64 + l;
                hits.push(Detected {
                    name: entry.name.clone(), type_: entry.type_.clone(), from: start as i64, to: if end > n { end - n } else { end }, strand, length: l,
                    mismatches: mis as i64, identity: (l - mis as i64) as f64 / l as f64, source: entry.source.clone(), protein: None, accession: None, tag: None, existing: false,
                });
            }
            if e == rc(&e) { break }
        }
    }
    // when hits overlap, keep the longer entry, then the closer match; a hit lying inside a better one is dropped
    hits.sort_by(|a, b| b.length.cmp(&a.length).then(a.mismatches.cmp(&b.mismatches)));
    let mut kept: Vec<Detected> = Vec::new();
    for h in hits {
        let mine = span(h.from, h.to, n);
        let covered = kept.iter().any(|k| k.type_ == h.type_ && span(k.from, k.to, n).iter().any(|&(k1, k2)| mine.iter().all(|&(m1, m2)| overlap(m1, m2, k1, k2) as f64 >= 0.9 * (m2 - m1) as f64)));
        let same = kept.iter().any(|k| k.name == h.name && k.from == h.from && k.to == h.to);
        if !covered && !same { kept.push(h) }
    }
    // note the ones the sequence already has
    for h in kept.iter_mut() {
        let mine = span(h.from, h.to, n);
        h.existing = doc.features.iter().any(|f| f.type_.as_deref() == Some(h.type_.as_str()) && f.locations.iter().any(|l| {
            let theirs = if l.from <= l.to { vec![(l.from, l.to)] } else { vec![(l.from, n), (0, l.to)] };
            mine.iter().any(|&(m1, m2)| theirs.iter().any(|&(t1, t2)| overlap(m1, m2, t1, t2) as f64 >= 0.8 * h.length as f64))
        }));
    }
    kept.sort_by_key(|h| h.from);
    kept
}

fn is_acgt(s: &str) -> bool { !s.is_empty() && s.bytes().all(|b| b"ACGT".contains(&b)) }

/// The features of the given documents as library entries: each in its own direction, once per distinct sequence.
/// `min_length` defaults to 18 and `max_length` to 6000.
pub fn learn(docs: &[Document], min_length: Option<usize>, max_length: Option<usize>) -> Vec<LibraryEntry> {
    let (min_length, max_length) = (min_length.unwrap_or(18), max_length.unwrap_or(6000));
    let mut out: Vec<(String, LibraryEntry)> = Vec::new();
    for doc in docs {
        if doc.is_protein() { continue }
        for f in &doc.features {
            let ty = f.type_.as_deref();
            if ty.is_some_and(|t| SKIP_TYPES.contains(&t)) { continue }
            let Some(name) = f.name.as_deref().filter(|n| !n.is_empty()) else { continue };
            if Some(name) == ty { continue }
            let mut seq = String::new();
            for l in &f.locations {
                let (a, b) = (l.from.max(0) as usize, l.to.max(0) as usize);
                if l.from <= l.to { seq.push_str(&u16_slice(&doc.seq, a, b)) } else { seq.push_str(&u16_slice(&doc.seq, a, usize::MAX)); seq.push_str(&u16_slice(&doc.seq, 0, b)) }
            }
            if f.strand.is_some_and(|s| s < 0) { seq = rc(&seq) }
            let seq = seq.to_uppercase();
            if seq.len() < min_length || seq.len() > max_length || !is_acgt(&seq) { continue }
            let r = rc(&seq);
            let key = if seq < r { seq.clone() } else { r };
            if !out.iter().any(|(k, _)| *k == key) {
                out.push((key, LibraryEntry { name: u16_slice(name, 0, 60), type_: ty.unwrap_or("undefined").to_string(), seq, source: Some("my sequences".into()), extra: Map::new() }));
            }
        }
    }
    out.into_iter().map(|(_, e)| e).collect()
}

/// Two libraries as one, without duplicates (the same sequence on either strand counts once; the first entry wins).
pub fn merge(a: &[LibraryEntry], b: &[LibraryEntry]) -> Vec<LibraryEntry> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for e in a.iter().chain(b) {
        let s = e.seq.to_uppercase();
        let r = rc(&s);
        let key = if s < r { s } else { r };
        if seen.insert(key) { out.push(e.clone()) }
    }
    out
}

// ── by protein ──

/// Every reading frame on both strands is translated and compared with reference proteins, so a coding sequence is found
/// whether it uses the original codons or those of another organism. Short exact pieces (4 amino acids) of the reference find
/// the places to look, then the whole reference is compared along that line, letter against letter; a match must cover most of
/// the reference and be mostly identical. Insertions or deletions inside the protein, and genes that run over the origin of a
/// circular sequence, are not followed. `min_identity` defaults to 0.8 and `min_coverage` to 0.7.
pub fn detect_proteins(doc: &Document, proteins: &[ProteinEntry], min_identity: Option<f64>, min_coverage: Option<f64>) -> Vec<Detected> {
    let (min_identity, min_coverage) = (min_identity.unwrap_or(0.8), min_coverage.unwrap_or(0.7));
    let seq = doc.seq.to_uppercase();
    let n = seq.len() as i64;
    struct Frame { strand: i64, frame: i64, aa: Vec<u8> }
    let mut frames: Vec<Frame> = Vec::new();
    for strand in [1i64, -1] {
        let s = if strand > 0 { seq.clone() } else { rc(&seq) };
        for f in 0..3 { frames.push(Frame { strand, frame: f, aa: dna::translate(&s, f as usize).into_bytes() }) }
    }
    let mut hits: Vec<Detected> = Vec::new();
    for pr in proteins {
        let ps = pr.seq.as_bytes();
        let l = ps.len() as i64;
        let mut seeds: HashMap<&[u8], Vec<i64>> = HashMap::new();
        let mut p = 0;
        while p + KMER <= ps.len() { seeds.entry(&ps[p..p + KMER]).or_default().push(p as i64); p += 1 }
        for fr in &frames {
            let t = &fr.aa;
            let (mut order, mut votes): (Vec<i64>, HashMap<i64, u32>) = (Vec::new(), HashMap::new());
            let mut j = 0;
            while j + KMER <= t.len() {
                if let Some(at) = seeds.get(&t[j..j + KMER]) {
                    for &p in at {
                        let d = j as i64 - p;
                        let e = votes.entry(d).or_insert_with(|| { order.push(d); 0 });
                        *e += 1;
                    }
                }
                j += 1;
            }
            struct Best { diag: i64, from: i64, to: i64, same: i64, identity: f64 }
            let mut best: Option<Best> = None;
            for diag in order {
                let v = votes[&diag];
                if v < 5 { continue }
                let from = 0.max(-diag);
                let to = l.min(t.len() as i64 - diag);
                if ((to - from) as f64) < min_coverage * l as f64 { continue }
                let (mut same, mut stops) = (0i64, 0i64);
                for p in from..to {
                    let c = t[(p + diag) as usize];
                    if c == ps[p as usize] { same += 1 } else if c == b'*' { stops += 1 }
                }
                let identity = same as f64 / (to - from) as f64;
                if identity < min_identity || stops as f64 > 0.02 * (to - from) as f64 { continue }
                if best.as_ref().is_none_or(|b| same > b.same) { best = Some(Best { diag, from, to, same, identity }) }
            }
            let Some(best) = best else { continue };
            // where it is on the top strand
            // a stop codon straight after the end of the protein belongs to the coding sequence
            let stop = if best.to == l && t.get((best.to + best.diag) as usize) == Some(&b'*') { 3 } else { 0 };
            let i0 = fr.frame + 3 * (best.from + best.diag);
            let i1 = fr.frame + 3 * (best.to + best.diag) + stop;
            let (start, end) = if fr.strand > 0 { (i0, i1) } else { (n - i1, n - i0) };
            // the active-site residues of a nuclease decide whether it is the working, nicking or dead version
            let mut name = pr.name.clone();
            if let Some(c) = &pr.catalytic {
                let mut changes: Vec<String> = Vec::new();
                for (pos, wt) in &c.sites {
                    let p = pos - 1;
                    if p >= best.from && p < best.to {
                        let got = t[(p + best.diag) as usize] as char;
                        if got.to_string() != *wt { changes.push(format!("{wt}{pos}{got}")) }
                    }
                }
                name = if !changes.is_empty() {
                    format!("{} ({})", if changes.len() == c.sites.len() { &c.dead } else { &c.nickase }, changes.join(", "))
                } else { c.label.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| pr.name.clone()) };
            }
            hits.push(Detected {
                name, type_: "CDS".into(), from: start, to: end, strand: fr.strand, length: end - start, mismatches: (best.to - best.from) - best.same,
                identity: best.identity, source: None, protein: Some(true), accession: pr.accession.clone(), tag: None, existing: false,
            });
        }
    }
    // a protein that is found in one frame only is kept once; the commoner reading wins when two overlap
    hits.sort_by(|a, b| b.identity.partial_cmp(&a.identity).unwrap_or(std::cmp::Ordering::Equal));
    let mut kept: Vec<Detected> = Vec::new();
    for (i, h) in hits.iter().enumerate() {
        if !hits[..i].iter().any(|k| k.name == h.name && (k.to.min(h.to) - k.from.max(h.from)) as f64 > 0.5 * h.length as f64) { kept.push(h.clone()) }
    }
    for h in kept.iter_mut() {
        h.existing = doc.features.iter().any(|f| f.type_.as_deref() == Some("CDS") && f.locations.iter().any(|l| l.from <= l.to && overlap(h.from, h.to, l.from, l.to) as f64 >= 0.8 * h.length as f64));
    }
    kept.sort_by_key(|h| h.from);
    kept
}

/// Short peptide tags and protease sites: the exact peptide in any of the six frames (stop codons never match).
pub fn detect_tags(doc: &Document, tags: &[TagEntry]) -> Vec<Detected> {
    let seq = doc.seq.to_uppercase();
    let n = seq.len() as i64;
    let circular = doc.is_circular();
    let mut hits: Vec<Detected> = Vec::new();
    for strand in [1i64, -1] {
        let base = if strand > 0 { seq.clone() } else { rc(&seq) };
        let text = if circular { format!("{base}{}", &base[..base.len().min(90)]) } else { base };
        for f in 0..3i64 {
            let aa = dna::translate(&text, f as usize).into_bytes();
            for t in tags {
                let ts = t.seq.as_bytes();
                if ts.is_empty() { continue }
                let mut from_at = 0;
                while let Some(j) = find_from(&aa, ts, from_at) {
                    from_at = j + 1;
                    let (p0, p1) = (f + 3 * j as i64, f + 3 * j as i64 + 3 * ts.len() as i64);
                    if p0 >= n || p1 > text.len() as i64 { continue }
                    let or_n = |x: i64| if x == 0 { n } else { x };
                    let from = if strand > 0 { p0 } else { (n - p1).rem_euclid(n) };
                    let to = if strand > 0 { or_n(p1 % n) } else { or_n((n - p0).rem_euclid(n)) };
                    hits.push(Detected {
                        name: t.name.clone(), type_: "CDS".into(), from, to: if to == from { n } else { to }, strand, length: 3 * ts.len() as i64, mismatches: 0, identity: 1.0,
                        source: None, protein: Some(true), accession: None, tag: Some(true), existing: false,
                    });
                }
            }
        }
    }
    // an exact duplicate (a palindromic read, or the wrapped copy at the origin) is kept once
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Detected> = hits.into_iter().filter(|h| seen.insert(format!("{}:{}:{}:{}", h.name, h.from, h.to, h.strand))).collect();
    for h in out.iter_mut() {
        h.existing = doc.features.iter().any(|f| f.locations.iter().any(|l| {
            l.from <= l.to && h.from <= h.to && overlap(h.from, h.to, l.from, l.to) as f64 >= 0.8 * h.length as f64 && tag_like(f.name.as_deref().unwrap_or(""))
        }));
    }
    out.sort_by_key(|h| h.from);
    out
}

/// `/tag|site|signal|FLAG|HA|Myc|His/i`
fn tag_like(name: &str) -> bool {
    let l = name.to_lowercase();
    ["tag", "site", "signal", "flag", "ha", "myc", "his"].iter().any(|w| l.contains(w))
}
