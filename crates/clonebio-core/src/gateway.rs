//! Gateway cloning: finding att sites in a record, and simulating the BP and LR reactions.
//!
//! BP:  attB1-attB2 (a PCR product or a plasmid)  x  attP1-attP2 (a donor vector)  gives  attL1-attL2 (the entry clone)
//!      and attR1-attR2 (the by-product, which carries the donor's ccdB / chloramphenicol-resistance cassette).
//! LR:  attL1-attL2 (an entry clone)  x  attR1-attR2 (a destination vector)  gives  attB1-attB2 (the expression clone)
//!      and attP1-attP2 (the by-product, which carries the destination's ccdB cassette).
//!
//! How the reaction is done. Each att site is `left arm - core - right arm`. The 15-base core (O) is the same in the two
//! partners and is where the strands cross; the arms stay on their own side. So a product is written by joining pieces of
//! the two molecules at their cores, and the new att sites are whatever the pieces make: no att sequence is ever typed
//! into a product. (This is why the one-base disagreement in some att reference copies cannot reach a product.)
//!
//! ```text
//! attB = B  O  B'      attP = P  O  P'      attL = P  O  B'      attR = B  O  P'
//! ```
//!
//! Sites are numbered by their core: core 1 (TTTGTACAAAAAAGC) pairs only with core 1, core 2 (TTTGTACAAGAAAGC) only
//! with core 2. Both molecules must hold their two sites facing each other (site 1 on the top strand, site 2 on the
//! bottom, as in every donor, entry and destination vector); a molecule with them facing the same way would invert or
//! delete the DNA between them, which this module reports and does not simulate.
//!
//! Detection recognises a site by its exact core and then by how well the arms match the reference arms below (edits,
//! so a single changed or missing base is accepted and reported as a variant). See [`references`] for where each
//! reference sequence came from and what was compared; `docs/GATEWAY.md` has the full account.
//!
//! The request and result types are plain serde structs (`GwRequest`, `GwResult`, `DetectRequest`, `DetectResult`).
//! Coordinates in them are 0-based, half-open, on the top strand.

use crate::dna;
use crate::formats::{make_doc, Doc, DocParts, Feature, Meta, Quals};
use crate::location::Part;
use serde::{Deserialize, Serialize};

// ── the reference sequences ─────────────────────────────────

/// The two 15-base cores.
pub const CORE: [&str; 2] = ["TTTGTACAAAAAAGC", "TTTGTACAAGAAAGC"];
/// The 5 bases left of the core in attB and attR.
pub const B_LEFT: [&str; 2] = ["ACAAG", "ACCAC"];
/// The 5 bases right of the core in attB and attL.
pub const B_RIGHT: [&str; 2] = ["AGGCT", "TGGGT"];
/// The 80 bases left of the core in attP and attL (differ between site 1 and 2 at three bases).
pub const P_LEFT: [&str; 2] = [
    "CAAATAATGATTTTATTTTGACTGATAGTGACCTGTTCGTTGCAACAAATTGATGAGCAATGCTTTTTTATAATGCCAAC",
    "CAAATAATGATTTTATTTTGACTGATAGTGACCTGTTCGTTGCAACAAATTGATAAGCAATGCTTTCTTATAATGCCAAC",
];
/// The 105 bases right of the core in attP and attR (the same for sites 1 and 2).
pub const P_RIGHT: &str = "TGAACGAGAAACGTAAAATGATATAAATATCAATATATTAAATTAGATTTTGCATAAAAAACAGACTACATAATACTGTAAAACACAACATATCCAGTCACTATG";

/// One reference att site, with what it was built from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttReference {
    pub name: String,
    pub seq: String,
    pub length: usize,
    /// True when CloneBio writes this sequence into something it produces (only attB1 and attB2, in attB primers).
    pub written_to_products: bool,
    pub provenance: String,
}

fn site_seq(class: char, n: usize) -> String {
    let i = n - 1;
    let (l, r): (&str, &str) = match class {
        'B' => (B_LEFT[i], B_RIGHT[i]),
        'P' => (P_LEFT[i], P_RIGHT),
        'L' => (P_LEFT[i], B_RIGHT[i]),
        _ => (B_LEFT[i], P_RIGHT),
    };
    format!("{l}{}{r}", CORE[i])
}

/// The eight reference sites (attB, attP, attL, attR for 1 and 2) and where they came from.
pub fn references() -> Vec<AttReference> {
    let mut v = vec![];
    for (class, what) in [
        ('B', "attB1 and attB2: Hartley, Temple and Brasch 2000 (Genome Res 10:1788-1795) primer tails, and the Invitrogen MultiSite Gateway manual 25-0541 primer table (see data/recombinase.json). Also seen as the B arm, core and B' arm of every attL and attR below."),
        ('L', "attL1: NCBI LC090755 attL1 (569..668) reads exactly this 100 bases; the same 100 bases are in many other Gateway entry-vector records. attL2: LC090755 attL2 (1339..1438, reverse strand) reads exactly this. Compared 2026-12-23."),
        ('R', "attR1: NCBI MG188316 (3844..3968), MH048881 (1067..1191), LC498629 (305..429) and OR217441 (8306..8430) all read exactly this 125 bases. attR2 has the same right arm after its own core (checked in the same records, where the site is annotated on the other strand). Compared 2026-12-23."),
        ('P', "attP1 and attP2: NCBI EU360963 (pDONR-A-Hyg, attP1 335..566, attP2 2516..2747 reverse strand) and GQ231553 (pDONRamp). CloneBio checks the 200 bases of the left arm, core and the first 105 bases of the right arm; the records annotate 232. Compared 2026-12-23."),
    ] {
        for n in 1..=2usize {
            let seq = site_seq(class, n);
            let mut provenance = what.to_string();
            if (class == 'L' || class == 'P')
                && n == 1 { provenance.push_str(" ONE-BASE VARIANT: in the left arm of site 1 (the bases CAACAAATTG) 43 of the 46 distinct NCBI records scanned read CAACAAATTG, and 3 read CAACACATTG (LC217877, GQ231553 attP1, JA808045), all of the pDONR lineage; in the site 2 arm all 80 records read CAACAAATTG, and phage lambda J02459 reads it too. The reference uses the common form; detection accepts both and says which it saw. Nothing is written from either form.") }
            v.push(AttReference { name: format!("att{class}{n}"), length: seq.len(), written_to_products: class == 'B', seq, provenance });
        }
    }
    v
}

// ── sites in a record ───────────────────────────────────────

/// An att site found in a sequence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttSite {
    /// `attL1`, `attB2` ...
    pub name: String,
    /// B, P, L or R
    pub class: char,
    pub number: usize,
    /// +1: the site reads along the top strand; -1: it reads along the bottom strand.
    pub strand: i64,
    /// The whole site (arms that were recognised and the core), top-strand coordinates. `start > end` means over the origin.
    pub start: i64,
    pub end: i64,
    pub core_start: i64,
    pub core_end: i64,
    /// Edits (changed, missing or extra bases) against the reference arms; 0 for an exact site.
    pub edits: usize,
    /// True when an arm was cut short by the end of a linear sequence.
    pub partial: bool,
    pub note: Option<String>,
}

/// A core with arms that match no att site (for example an attB cut short, or an att sequence of another system).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LooseCore { pub number: usize, pub strand: i64, pub core_start: i64, pub core_end: i64, pub why: String }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Detection { pub sites: Vec<AttSite>, pub loose_cores: Vec<LooseCore> }

/// Edit distance of the reference `r` against the start of `t` (both read away from the core). Returns (edits, bases of
/// `t` used, whole reference matched). When `t` is shorter than `r` the molecule ended first: all of `t` is used and the
/// reference may stop early.
fn fit(r: &[u8], t: &[u8]) -> (usize, usize, bool) {
    let (m, n) = (r.len(), t.len());
    let mut d = vec![vec![0usize; n + 1]; m + 1];
    for i in 0..=m { d[i][0] = i }
    for j in 0..=n { d[0][j] = j }
    for i in 1..=m { for j in 1..=n {
        let c = usize::from(r[i - 1] != t[j - 1]);
        d[i][j] = (d[i - 1][j - 1] + c).min(d[i - 1][j] + 1).min(d[i][j - 1] + 1);
    } }
    if n >= m {
        let (mut best, mut at) = (usize::MAX, m);
        for j in m.saturating_sub(6)..=n.min(m + 6) { if d[m][j] < best || (d[m][j] == best && j.abs_diff(m) < at.abs_diff(m)) { best = d[m][j]; at = j } }
        (best, at, true)
    } else {
        let mut best = usize::MAX;
        for i in n.saturating_sub(6)..=m.min(n + 6) { best = best.min(d[i][n]) }
        (best, n, false)
    }
}

fn arm_limit(m: usize) -> usize { (m * 8 / 100).min(8) }

struct Arms { class: char, left_used: usize, right_used: usize, edits: usize, partial: bool }

/// The arms of a core hit. `left` is the sequence before the core and `right` the sequence after it, on the strand
/// where the core reads forward.
fn classify(left: &[u8], right: &[u8], number: usize) -> Result<Arms, String> {
    let i = number - 1;
    let b_left = left.len() >= 5 && left[left.len() - 5..] == *B_LEFT[i].as_bytes();
    let b_right = right.len() >= 5 && right[..5] == *B_RIGHT[i].as_bytes();
    let (mut edits, mut partial) = (0usize, false);
    let (lc, lused) = if b_left { ('B', 5) } else {
        let away: Vec<u8> = left.iter().rev().copied().collect();
        let r: Vec<u8> = P_LEFT[i].bytes().rev().collect();
        if away.len() < 30 { return Err(format!("only {} bases before the core (an attB needs {} there; an attL or attP needs at least 30 bases of its arm)", away.len(), B_LEFT[i])) }
        let (e, used, whole) = fit(&r, &away);
        if e > arm_limit(if whole { r.len() } else { away.len() }) { return Err(format!("the bases before the core match neither the attB arm {} nor the attP arm ({e} edits)", B_LEFT[i])) }
        edits += e; partial |= !whole;
        ('P', used)
    };
    let (rcl, rused) = if b_right { ('B', 5) } else {
        let r = P_RIGHT.as_bytes();
        if right.len() < 30 { return Err(format!("only {} bases after the core (an attB needs {} there; an attR or attP needs at least 30 bases of its arm)", right.len(), B_RIGHT[i])) }
        let (e, used, whole) = fit(r, right);
        if e > arm_limit(if whole { r.len() } else { right.len() }) { return Err(format!("the bases after the core match neither the attB arm {} nor the attP arm ({e} edits)", B_RIGHT[i])) }
        edits += e; partial |= !whole;
        ('P', used)
    };
    let class = match (lc, rcl) { ('B', 'B') => 'B', ('P', 'P') => 'P', ('P', 'B') => 'L', _ => 'R' };
    Ok(Arms { class, left_used: lused, right_used: rused, edits, partial })
}

/// Every att site of a sequence (both strands). A circular sequence is read round the origin.
pub fn detect_sites(seq: &str, circular: bool) -> Detection {
    let s: Vec<u8> = seq.bytes().map(|b| b.to_ascii_uppercase()).collect();
    let n = s.len() as i64;
    let mut out = Detection::default();
    if s.len() < 15 { return out }
    for strand in [1i64, -1] {
        let t: Vec<u8> = if strand == 1 { s.clone() } else { dna::reverse_complement(&String::from_utf8_lossy(&s)).into_bytes() };
        // t index -> top-strand coordinate of the base
        let top = |i: i64| -> i64 { let m = i.rem_euclid(n); if strand == 1 { m } else { n - 1 - m } };
        let get = |i: i64| -> Option<u8> { if circular { Some(t[i.rem_euclid(n) as usize]) } else if i >= 0 && i < n { Some(t[i as usize]) } else { None } };
        let limit = if circular { n } else { n - 14 };
        for (k, core) in CORE.iter().enumerate() {
            let cb = core.as_bytes();
            for a in 0..limit {
                if !(0..15).all(|j| get(a + j) == Some(cb[j as usize])) { continue }
                let read_left = |len: usize| -> Vec<u8> {
                    let mut v = vec![]; let mut i = a - 1;
                    while v.len() < len.min(if circular { (n - 15).max(0) as usize } else { usize::MAX }) { match get(i) { Some(b) => v.push(b), None => break } i -= 1 }
                    v.reverse(); v
                };
                let read_right = |len: usize| -> Vec<u8> {
                    let mut v = vec![]; let mut i = a + 15;
                    while v.len() < len.min(if circular { (n - 15).max(0) as usize } else { usize::MAX }) { match get(i) { Some(b) => v.push(b), None => break } i += 1 }
                    v
                };
                let (cs, ce) = if strand == 1 { (top(a), top(a + 14) + 1) } else { (top(a + 14), top(a) + 1) };
                match classify(&read_left(P_LEFT[0].len() + 6), &read_right(P_RIGHT.len() + 6), k + 1) {
                    Ok(Arms { class, left_used: lused, right_used: rused, edits, partial }) => {
                        let (first, last) = (a - lused as i64, a + 14 + rused as i64);
                        let (start, end) = if strand == 1 { (top(first), top(last) + 1) } else { (top(last), top(first) + 1) };
                        let (start, end) = if circular && last - first + 1 >= n { (0, n) } else { (start, end) };
                        let name = format!("att{class}{}", k + 1);
                        let note = if edits > 0 { Some(format!("{edits} base{} differ{} from the reference arm; the core is exact", if edits == 1 { "" } else { "s" }, if edits == 1 { "s" } else { "" })) } else { None };
                        out.sites.push(AttSite { name, class, number: k + 1, strand, start, end, core_start: cs, core_end: ce, edits, partial, note });
                    }
                    Err(why) => out.loose_cores.push(LooseCore { number: k + 1, strand, core_start: cs, core_end: ce, why }),
                }
            }
        }
    }
    out.sites.sort_by_key(|x| (x.core_start, x.strand));
    out.loose_cores.sort_by_key(|x| (x.core_start, x.strand));
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectRequest { pub doc: Doc }
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectResult { pub name: String, pub length: usize, pub circular: bool, pub sites: Vec<AttSite>, pub loose_cores: Vec<LooseCore>, pub notes: Vec<String> }

/// Finds the att sites of a record and says what each is.
pub fn detect(req: &DetectRequest) -> DetectResult {
    let d = &req.doc;
    let det = detect_sites(&d.seq, d.circular);
    let mut notes = vec![];
    if d.molecule == "protein" { notes.push("A protein has no att sites.".into()) }
    if det.sites.is_empty() { notes.push("No att site found. A site needs its 15-base core and the arms next to it (attB: 5 bases each side; attL, attR, attP: the long arm).".into()) }
    for s in &det.sites { if s.edits > 0 { notes.push(format!("{} differs from the reference arm by {} edit{}: {}.", s.name, s.edits, if s.edits == 1 { "" } else { "s" }, "it is accepted as a variant")) } }
    DetectResult { name: d.name.clone(), length: d.seq.len(), circular: d.circular, sites: det.sites, loose_cores: det.loose_cores, notes }
}

// ── the reaction ────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GwRequest {
    /// `"BP"` or `"LR"`.
    pub reaction: String,
    /// The donor (BP, carries attP1 and attP2) or the destination vector (LR, carries attR1 and attR2).
    pub vector: Doc,
    /// The attB-flanked DNA (BP; a PCR product or a plasmid) or the entry clone (LR, carries attL1 and attL2).
    pub insert: Doc,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check { pub what: String, pub ok: bool }

/// What the selection genes do in the reaction.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    /// ccdB found (annotated, or as the ccdB protein in any reading frame) in the part of the vector that is replaced.
    pub ccdb_in_replaced_region: bool,
    pub cm_in_replaced_region: bool,
    /// ccdB still in the product: the reaction would not give a clean, ccdB-free clone.
    pub ccdb_in_product: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GwResult {
    pub ok: bool,
    pub reaction: String,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    pub vector_sites: Vec<AttSite>,
    pub insert_sites: Vec<AttSite>,
    /// The clone you want: the entry clone (BP) or the expression clone (LR).
    pub product: Option<Doc>,
    /// The other molecule the reaction makes (attR by-product of BP; attP by-product of LR).
    pub byproduct: Option<Doc>,
    pub product_sites: Vec<AttSite>,
    pub byproduct_sites: Vec<AttSite>,
    pub checks: Vec<Check>,
    pub selection: Selection,
    /// Bases between the two cores in the product (the insert, plus the arms that stay beside it).
    pub insert_length: Option<usize>,
}

fn rc(s: &str) -> String { dna::reverse_complement(s) }

fn is_att_name(n: &str) -> bool {
    let b = n.as_bytes();
    b.len() >= 5 && b[..3].eq_ignore_ascii_case(b"att") && matches!(b[3].to_ascii_uppercase(), b'B' | b'P' | b'L' | b'R') && b[4..].iter().all(|c| c.is_ascii_digit())
}

/// The record read on the other strand.
fn flipped(d: &Doc) -> Doc {
    let n = d.seq.len() as i64;
    let mut o = d.clone();
    o.seq = rc(&d.seq);
    for f in o.features.iter_mut() {
        for p in f.locations.iter_mut() { let (a, b) = (p.from, p.to); p.from = n - b; p.to = n - a; p.strand = -p.strand; }
        f.locations.reverse();
        f.strand = -f.strand;
    }
    o.primers.clear();
    o
}

struct Pair { s1: AttSite, s2: AttSite }

/// The one site of the class with each number, or why there is not.
fn pair_of(d: &Doc, class: char, who: &str, errors: &mut Vec<String>) -> (Option<Pair>, Vec<AttSite>) {
    let det = detect_sites(&d.seq, d.circular);
    let all = det.sites.clone();
    let mut got: Vec<Option<AttSite>> = vec![None, None];
    for k in 1..=2usize {
        let m: Vec<&AttSite> = all.iter().filter(|s| s.class == class && s.number == k).collect();
        match m.len() {
            1 => got[k - 1] = Some(m[0].clone()),
            0 => {
                let others: Vec<String> = all.iter().map(|s| s.name.clone()).collect();
                errors.push(format!("{who} has no att{class}{k} site{}.", if others.is_empty() { " (it has no att sites at all)".to_string() } else { format!(" (it has {})", others.join(", ")) }));
            }
            c => errors.push(format!("{who} has {c} att{class}{k} sites; the reaction would be ambiguous. Keep one.")),
        }
    }
    for k in 1..=2usize { if let Some(s) = &got[k - 1] { if s.core_start > s.core_end { errors.push(format!("The core of {} in {who} runs over the origin of the circle. Move the origin (Edit > Set origin) so the site is whole, then try again.", s.name)); } } }
    let g2 = got.pop().unwrap(); let g1 = got.pop().unwrap();
    match (g1, g2) { (Some(s1), Some(s2)) => (Some(Pair { s1, s2 }), all), _ => (None, all) }
}

/// Segments of one molecule kept in a product: `(from, to)` of the source, placed one after another.
fn arc(d: &Doc, from: usize, to: usize) -> Vec<(usize, usize)> {
    // from..to along the molecule; for a circle with from >= to this runs over the origin
    let n = d.seq.len();
    if from <= to { vec![(from, to)] } else { vec![(from, n), (0, to)] }
}

struct Piece<'a> { src: &'a Doc, from: usize, to: usize }

/// Joins pieces, carrying over every feature that lies whole inside one piece (not the att sites: those are found again).
fn join(pieces: &[Piece], name: &str, circular: bool, dropped: &mut Vec<String>) -> Doc {
    let mut seq = String::new();
    let mut feats: Vec<Feature> = vec![];
    for pc in pieces {
        let off = seq.len() as i64;
        seq.push_str(&pc.src.seq[pc.from..pc.to]);
        for f in &pc.src.features {
            if is_att_name(&f.name) { continue }
            let parts: Vec<&Part> = f.locations.iter().filter(|p| p.to > p.from || p.site == Some(true)).collect();
            if parts.is_empty() || parts.len() != f.locations.len() { continue }
            let inside = parts.iter().all(|p| p.from >= pc.from as i64 && p.to <= pc.to as i64);
            if inside {
                let mut g = f.clone();
                g.id = None;
                for p in g.locations.iter_mut() { p.from += off - pc.from as i64; p.to += off - pc.from as i64; }
                feats.push(g);
            } else if parts.iter().any(|p| p.from < pc.to as i64 && p.to > pc.from as i64) && !dropped.contains(&f.name) {
                // cut by a join, or only partly kept: drop it once (the same feature can meet two pieces)
                if !parts.iter().all(|p| p.from >= pc.from as i64 && p.to <= pc.to as i64) { dropped.push(f.name.clone()) }
            }
        }
    }
    // a feature whole in a piece of one molecule is kept; the same feature seen as "cut" by another piece of the same molecule is kept as well
    let kept: std::collections::HashSet<(String, i64)> = feats.iter().map(|f| (f.name.clone(), f.locations.first().map_or(0, |p| p.from))).collect();
    let _ = kept;
    make_doc(DocParts { name: Some(name.to_string()), molecule: Some("DNA".into()), seq: Some(seq), circular, features: feats, primers: vec![], meta: Meta::default() })
}

fn has_ccdb(d: &Doc, from: usize, to: usize) -> bool {
    // by annotation
    let inside = |f: &Feature| f.locations.iter().any(|p| p.from < to as i64 && p.to > from as i64);
    if d.features.iter().any(|f| inside(f) && (f.name.to_lowercase().contains("ccdb") || f.qualifiers.iter().iter().any(|(_, v)| v.iter().any(|x| x.to_lowercase().contains("ccdb"))))) { return true }
    // by the protein: the first 20 residues of ccdB (MQFKVYTYKRESRYRLFVDV) in any of the six frames (NCBI LC217877 ccdB, translation)
    let region = if from <= to { d.seq[from..to].to_string() } else { format!("{}{}", &d.seq[from..], &d.seq[..to]) };
    if region.len() < 60 { return false }
    for s in [region.clone(), rc(&region)] { for f in 0..3 { if dna::translate(&s.to_uppercase(), f).contains("MQFKVYTYKRESRYRLFVDV") { return true } } }
    false
}
fn has_cm(d: &Doc, from: usize, to: usize) -> bool {
    d.features.iter().any(|f| {
        if !f.locations.iter().any(|p| p.from < to as i64 && p.to > from as i64) { return false }
        let t = format!("{} {}", f.name, f.qualifiers.iter().iter().flat_map(|(_, v)| v.iter().cloned()).collect::<Vec<_>>().join(" ")).to_lowercase();
        t.contains("chloramphenicol") || t.contains("cmr") || t.split(|c: char| !c.is_alphanumeric()).any(|w| w == "cat" || w == "cm")
    })
}

fn add_sites(d: &mut Doc, label: &str) -> Vec<AttSite> {
    let det = detect_sites(&d.seq, d.circular);
    for s in &det.sites {
        let mut q = Quals::new();
        q.set("label", vec![s.name.clone()]);
        q.set("note", vec![format!("Gateway {} site, {} strand{}; {}", s.name, if s.strand == 1 { "top" } else { "bottom" }, if s.edits > 0 { format!(", {} edit(s) from the reference arm", s.edits) } else { String::new() }, label)]);
        let parts = if s.start <= s.end { vec![Part::new(s.start, s.end, s.strand)] } else { vec![Part::new(s.start, d.seq.len() as i64, s.strand), Part::new(0, s.end, s.strand)] };
        let mut f = Feature::new("misc_recomb", &s.name, s.strand, parts, q);
        f.color = Some("#EC4899".into());
        d.features.push(f);
    }
    // number the features again
    for (i, f) in d.features.iter_mut().enumerate() { f.id = Some(serde_json::Value::from(i as i64 + 1)) }
    det.sites
}

/// Runs a BP or LR reaction. Never panics; problems come back in `errors` with `ok: false`.
pub fn react(req: &GwRequest) -> GwResult {
    let mut r = GwResult::default();
    let rx = req.reaction.trim().to_uppercase();
    let (vclass, iclass, vlabel, ilabel, pname, bname) = match rx.as_str() {
        "BP" => ('P', 'B', "the donor vector", "the attB DNA", "entry clone", "attR by-product"),
        "LR" => ('R', 'L', "the destination vector", "the entry clone", "expression clone", "attP by-product"),
        _ => { r.errors.push("The reaction is BP or LR.".into()); return r }
    };
    r.reaction = rx.clone();
    if req.vector.molecule == "protein" || req.insert.molecule == "protein" { r.errors.push("Gateway works on DNA.".into()); return r }
    let mut errs = vec![];
    let (pv, vsites) = pair_of(&req.vector, vclass, &format!("{vlabel} ({})", req.vector.name), &mut errs);
    let (pi, isites) = pair_of(&req.insert, iclass, &format!("{ilabel} ({})", req.insert.name), &mut errs);
    r.vector_sites = vsites; r.insert_sites = isites;
    if !errs.is_empty() {
        r.errors = errs;
        if rx == "BP" { r.notes.push("A BP reaction needs attP1 and attP2 on the donor and attB1 and attB2 on the other DNA.".into()) } else { r.notes.push("An LR reaction needs attL1 and attL2 on the entry clone and attR1 and attR2 on the destination.".into()) }
        return r;
    }
    let (pv, pi) = (pv.unwrap(), pi.unwrap());

    // facing each other: site 1 on the top strand and site 2 on the bottom, or the molecule read the other way
    let orient = |d: &Doc, p: Pair, who: &str, errors: &mut Vec<String>, notes: &mut Vec<String>| -> Option<(Doc, Pair)> {
        if p.s1.strand == p.s2.strand {
            errors.push(format!("In {who} the two sites point the same way. That would invert or delete the DNA between them, not give a clone; CloneBio does not simulate it."));
            return None;
        }
        let (d2, p2) = if p.s1.strand == -1 {
            let f = flipped(d);
            let det = detect_sites(&f.seq, f.circular);
            let find = |k: usize| det.sites.iter().find(|s| s.number == k && s.class == p.s1.class).cloned();
            match (find(1), find(2)) { (Some(a), Some(b)) => { notes.push(format!("{who} was read on its other strand so the sites face each other, 1 then 2.")); (f, Pair { s1: a, s2: b }) } _ => { errors.push(format!("Could not read {who} on its other strand.")); return None } }
        } else { (d.clone(), p) };
        if !d2.circular && p2.s1.core_end > p2.s2.core_start { errors.push(format!("In {who} site {} comes after site {} and they face away from each other, so the DNA between them is outside the sites. Check the orientation of the sites.", p2.s1.name, p2.s2.name)); return None }
        Some((d2, p2))
    };
    let mut errors = vec![]; let mut notes = vec![];
    let v = orient(&req.vector, pv, &format!("{vlabel} ({})", req.vector.name), &mut errors, &mut notes);
    let i = orient(&req.insert, pi, &format!("{ilabel} ({})", req.insert.name), &mut errors, &mut notes);
    r.notes.extend(notes);
    let (Some((vd, vp)), Some((idoc, ip))) = (v, i) else { r.errors = errors; return r };
    if !vd.circular && !idoc.circular { r.warnings.push("Both molecules are linear, so both products are linear (a real BP or LR reaction needs one of them to be a circle).".into()) }

    // the pieces. X(a, b) = a with the DNA between its sites replaced by the DNA between the sites of b
    let inner = |_d: &Doc, p: &Pair| -> (usize, usize) { (p.s1.core_end as usize, p.s2.core_start as usize) };
    let build = |a: &Doc, pa: &Pair, b: &Doc, pb: &Pair, name: &str, dropped: &mut Vec<String>| -> Doc {
        let (be, bs) = inner(b, pb);
        let (ae, as_) = inner(a, pa);
        let binner = arc(b, be, bs);
        let mut pcs: Vec<Piece> = vec![];
        if a.circular && as_ < ae {
            // the DNA being replaced runs over a's origin: start at a's second core and go round to the end of the first
            for (f, t) in arc(a, as_, ae) { pcs.push(Piece { src: a, from: f, to: t }) }
            for (f, t) in binner { pcs.push(Piece { src: b, from: f, to: t }) }
        } else {
            // a's own start stays the start
            pcs.push(Piece { src: a, from: 0, to: ae });
            for (f, t) in binner { pcs.push(Piece { src: b, from: f, to: t }) }
            pcs.push(Piece { src: a, from: as_, to: a.seq.len() });
        }
        join(&pcs, name, a.circular, dropped)
    };
    let pn = req.name.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| if rx == "BP" { format!("{}-entry", req.insert.name) } else { format!("{}-{}", req.insert.name, req.vector.name) });
    let mut dropped: Vec<String> = vec![];
    let mut product = build(&vd, &vp, &idoc, &ip, &pn, &mut dropped);
    let mut bypro = build(&idoc, &ip, &vd, &vp, &format!("{pn}-byproduct"), &mut dropped);
    dropped.sort(); dropped.dedup();
    r.product_sites = add_sites(&mut product, &format!("made by a {rx} reaction of {} and {}", req.vector.name, req.insert.name));
    r.byproduct_sites = add_sites(&mut bypro, &format!("{bname} of a {rx} reaction of {} and {}", req.vector.name, req.insert.name));
    if !dropped.is_empty() {
        let shown: Vec<String> = dropped.iter().take(8).cloned().collect();
        r.warnings.push(format!("{} feature{} lay over a join or were cut and were not carried into the products: {}{}.", dropped.len(), if dropped.len() == 1 { "" } else { "s" }, shown.join(", "), if dropped.len() > 8 { ", ..." } else { "" }));
    }
    r.notes.push("Primers on the starting molecules are not carried into the products.".into());

    // what each product should now hold
    let (pc, bc) = if rx == "BP" { ('L', 'R') } else { ('B', 'P') };
    let has = |s: &[AttSite], c: char, n: usize| s.iter().any(|x| x.class == c && x.number == n);
    for n in 1..=2usize {
        r.checks.push(Check { what: format!("the {pname} holds att{pc}{n}"), ok: has(&r.product_sites, pc, n) });
        r.checks.push(Check { what: format!("the {bname} holds att{bc}{n}"), ok: has(&r.byproduct_sites, bc, n) });
    }
    r.checks.push(Check { what: format!("the {pname} is {}", if product.circular { "a circle" } else { "linear" }), ok: product.circular || !vd.circular });
    for c in &r.checks { if !c.ok { r.warnings.push(format!("Check failed: {}.", c.what)) } }
    for s in r.product_sites.iter().chain(r.byproduct_sites.iter()) { if s.edits > 0 { r.warnings.push(format!("{} carries {} edit(s) from the reference arm (it comes from the starting DNA, so it is written as it was).", s.name, s.edits)) } }

    // selection: where ccdB and the chloramphenicol gene were, and where they went
    let (vs, ve) = inner(&vd, &vp);
    let sel = &mut r.selection;
    let (rf, rt) = if vs <= ve { (vs, ve) } else { (vs, ve) };
    sel.ccdb_in_replaced_region = has_ccdb(&vd, rf, rt.max(rf));
    sel.cm_in_replaced_region = has_cm(&vd, rf, rt.max(rf));
    sel.ccdb_in_product = has_ccdb(&product, 0, product.seq.len());
    if sel.ccdb_in_replaced_region { sel.notes.push(format!("ccdB lies between the sites of the {vlabel}, so it leaves with the by-product: cells that take up uncut vector die, which is what selects the clone.")) }
    else { sel.notes.push(format!("No ccdB found between the sites of the {vlabel}. If the vector is meant to carry one, the reaction as drawn will not remove it.")); r.warnings.push("No ccdB counter-selection gene found between the vector's sites.".into()) }
    if sel.cm_in_replaced_region { sel.notes.push("A chloramphenicol resistance gene lies between the sites too and leaves with the by-product, so the clone is chloramphenicol-sensitive.".into()) }
    if sel.ccdb_in_product { r.warnings.push("ccdB is still in the product (outside the att sites): it would not grow in a normal E. coli.".into()) }
    sel.notes.push("Growth conditions (a ccdB-sensitive strain such as DH5alpha, the vector's own antibiotic) are not simulated.".into());

    // the length of the insert and a reminder about the frame
    let pcores: Vec<&AttSite> = r.product_sites.iter().filter(|s| s.class == pc).collect();
    if let (Some(a), Some(b)) = (pcores.iter().find(|s| s.number == 1), pcores.iter().find(|s| s.number == 2)) {
        if a.core_end <= b.core_start { r.insert_length = Some((b.core_start - a.core_end) as usize) }
    }
    if rx == "LR" || rx == "BP" { r.notes.push("The reading frame across a recombined att site is not worked out here: attB1 is 25 bases and attB2 25 bases, neither a multiple of three, so count the bases from the start codon and check the frame yourself.".into()) }
    r.notes.push("The product's att sites were read back from its own sequence; no att sequence was typed into it.".into());
    r.product = Some(product);
    r.byproduct = Some(bypro);
    r.ok = true;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_lengths() {
        for (c, l) in [('B', 25), ('L', 100), ('R', 125), ('P', 200)] { assert_eq!(site_seq(c, 1).len(), l); assert_eq!(site_seq(c, 2).len(), l) }
        assert_eq!(site_seq('B', 1), "ACAAGTTTGTACAAAAAAGCAGGCT");
        assert_eq!(site_seq('B', 2), "ACCACTTTGTACAAGAAAGCTGGGT");
        // attL1 as printed in LC090755 (569..668)
        assert_eq!(site_seq('L', 1), "CAAATAATGATTTTATTTTGACTGATAGTGACCTGTTCGTTGCAACAAATTGATGAGCAATGCTTTTTTATAATGCCAACTTTGTACAAAAAAGCAGGCT");
        assert_eq!(references().len(), 8);
    }

    fn lin(name: &str, seq: &str) -> Doc { make_doc(DocParts { name: Some(name.into()), seq: Some(seq.into()), ..Default::default() }) }
    fn circ(name: &str, seq: &str) -> Doc { make_doc(DocParts { name: Some(name.into()), seq: Some(seq.into()), circular: true, ..Default::default() }) }

    #[test]
    fn finds_attb_on_both_strands() {
        let amp = format!("GGGG{}ATGAAATAA{}CCCC", site_seq('B', 1), rc(&site_seq('B', 2)));
        let d = detect_sites(&amp, false);
        let names: Vec<(String, i64)> = d.sites.iter().map(|s| (s.name.clone(), s.strand)).collect();
        assert_eq!(names, vec![("attB1".to_string(), 1), ("attB2".to_string(), -1)]);
        assert_eq!((d.sites[0].start, d.sites[0].end), (4, 29));
    }

    #[test]
    fn tolerates_the_one_base_variant() {
        let l = site_seq('L', 1).replace("CAACAAATTG", "CAACACATTG");
        let d = detect_sites(&format!("AAAAAAAAAA{l}CCCCCCCCCC"), false);
        assert_eq!(d.sites.len(), 1);
        assert_eq!((d.sites[0].name.as_str(), d.sites[0].edits), ("attL1", 1));
        // a deleted base is also accepted
        let l2 = site_seq('R', 2).replace("ATATATTAAATT", "ATAATTAAATT");
        let d = detect_sites(&format!("TTTTTTTTTT{l2}GGGGGGGGGG"), false);
        assert_eq!(d.sites.len(), 1, "{:?}", d);
        assert_eq!(d.sites[0].edits, 1);
    }

    #[test]
    fn a_bare_core_is_loose() {
        let d = detect_sites(&format!("AAAAAAAAAAAAAAAAAAAA{}GGGGGGGGGGGGGGGGGGGG", CORE[0]), false);
        assert!(d.sites.is_empty());
        assert_eq!(d.loose_cores.len(), 1);
    }

    /// A donor made of real arms: backbone, attP1, a stuffer, attP2 (reverse), backbone.
    fn donor() -> Doc {
        let stuffer = "ATGCAGTTTAAGGTTTACACCTATAAAAGAGAGAGCCGTTATCGTCTGTTTGTGGATGTACAGAGTGATATTATTGACACGCCCGGGCGACGGATGGTGATCCCCCTGGCCAGTGCACGTCTGCTGTCAGATAAAGTCTCCCGTGAACTTTACCCGGTGGTGCATATCGGGGATGAAAGCTGGCGCATGATGACCACCGATATGGCCAGTGTGCCGGTCTCCGTTATCGGGGAAGAAGTGGCTGATCTCAGCCACCGCGAAAATGACATCAAAAACGCCATTAACCTGATGTTCTGGGGAATATAA";
        let bb1 = "GATCGATCGGCTAGCTAGCTAGGATCCGATCGATTAGCCGATCGATCGGGATC".repeat(3);
        let bb2 = "TTGACCGATGCATCGATCGGATCGATGCTAGCTAGCCGGATAGCGCGATATCG".repeat(3);
        circ("donor", &format!("{bb1}{}{stuffer}{}{bb2}", site_seq('P', 1), rc(&site_seq('P', 2))))
    }
    fn amplicon() -> Doc { lin("amp", &format!("GGGG{}ATGGCTAGCGGATCCTAA{}CCCC", site_seq('B', 1), rc(&site_seq('B', 2)))) }

    #[test]
    fn bp_makes_an_entry_clone_and_an_attr_byproduct() {
        let r = react(&GwRequest { reaction: "BP".into(), vector: donor(), insert: amplicon(), name: None });
        assert!(r.ok, "{:?}", r.errors);
        let p = r.product.as_ref().unwrap();
        let by = r.byproduct.as_ref().unwrap();
        // the entry clone: backbone, attL1, the gene, attL2 (reversed), backbone
        let d = donor();
        let bb1 = &d.seq[..d.seq.find(&site_seq('P', 1)).unwrap()];
        let gene = "ATGGCTAGCGGATCCTAA";
        let want_mid = format!("{}{gene}{}", site_seq('L', 1), rc(&site_seq('L', 2)));
        assert!(p.seq.contains(&want_mid), "attL1 + gene + attL2 not found in the product");
        assert!(p.seq.starts_with(bb1) || p.seq.contains(bb1));
        assert!(p.circular);
        assert!(!p.seq.contains("ATGCAGTTTAAGG"), "ccdB must leave");
        let names: Vec<&str> = r.product_sites.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["attL1", "attL2"]);
        let bn: Vec<&str> = r.byproduct_sites.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(bn, vec!["attR1", "attR2"]);
        assert!(by.seq.contains("ATGCAGTTTAAGG"));
        assert!(!by.circular, "an attB PCR product is linear, so the by-product is linear");
        assert!(r.selection.ccdb_in_replaced_region && !r.selection.ccdb_in_product);
        assert_eq!(r.insert_length, Some(gene.len() + 10), "the gene plus the 5-base B' arms of both sites");
        assert!(r.checks.iter().all(|c| c.ok));
        // the product's att sites are exactly the reference sequences
        assert_eq!(&p.seq[r.product_sites[0].start as usize..r.product_sites[0].end as usize], site_seq('L', 1));
        assert_eq!(rc(&p.seq[r.product_sites[1].start as usize..r.product_sites[1].end as usize]), site_seq('L', 2));
    }

    #[test]
    fn lr_makes_an_expression_clone() {
        let bp = react(&GwRequest { reaction: "BP".into(), vector: donor(), insert: amplicon(), name: Some("entry".into()) });
        let entry = bp.product.unwrap();
        // a destination: attR1, stuffer, attR2 reversed
        let stuffer = "ATGCAGTTTAAGGTTTACACCTATAAAAGAGAGAGCCGTTATCGTCTGTTTGTGGATGTACAGAGTGATATTATTGACACGCCCGGGCGACGGATGGTGATCCCCCTGGCCAGTGCACGTCTGCTG";
        let dest = circ("dest", &format!("{}{}{stuffer}{}{}", "CCGGAATTCC".repeat(8), site_seq('R', 1), rc(&site_seq('R', 2)), "GGCCTTAAGG".repeat(8)));
        let r = react(&GwRequest { reaction: "lr".into(), vector: dest, insert: entry, name: None });
        assert!(r.ok, "{:?}", r.errors);
        let p = r.product.unwrap();
        let want = format!("{}ATGGCTAGCGGATCCTAA{}", site_seq('B', 1), rc(&site_seq('B', 2)));
        assert!(p.seq.contains(&want));
        let names: Vec<&str> = r.product_sites.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["attB1", "attB2"]);
        let bn: Vec<&str> = r.byproduct_sites.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(bn, vec!["attP1", "attP2"]);
        assert!(p.circular && r.byproduct.unwrap().circular);
    }

    #[test]
    fn a_reversed_vector_gives_the_same_product() {
        let d = donor();
        let fwd = react(&GwRequest { reaction: "BP".into(), vector: d.clone(), insert: amplicon(), name: None });
        let rev = react(&GwRequest { reaction: "BP".into(), vector: flipped(&d), insert: amplicon(), name: None });
        assert!(rev.ok, "{:?}", rev.errors);
        // the same circle, possibly read from another place or the other way
        let (a, b) = (fwd.product.unwrap().seq, rev.product.unwrap().seq);
        assert_eq!(a.len(), b.len());
        let aa = format!("{a}{a}"); let rb = rc(&b);
        assert!(aa.contains(&b) || aa.contains(&rb));
    }

    #[test]
    fn errors_are_plain() {
        let r = react(&GwRequest { reaction: "BP".into(), vector: donor(), insert: lin("x", "ATGATGATGATGATG"), name: None });
        assert!(!r.ok && r.errors.iter().any(|e| e.contains("attB1")));
        let same = lin("same", &format!("{}AAAAAAAAAAAA{}", site_seq('B', 1), site_seq('B', 2)));
        let r = react(&GwRequest { reaction: "BP".into(), vector: donor(), insert: same, name: None });
        assert!(!r.ok && r.errors.iter().any(|e| e.contains("same way")), "{:?}", r.errors);
        assert!(!react(&GwRequest { reaction: "XX".into(), vector: donor(), insert: amplicon(), name: None }).ok);
    }

    #[test]
    fn features_travel_and_att_features_are_rebuilt() {
        let mut d = donor();
        let at = d.seq.find("GATCGATCGGCTAGC").unwrap() as i64;
        d.features.push(Feature::new("CDS", "KanR", 1, vec![Part::new(at, at + 30, 1)], Quals::new()));
        let p1 = d.seq.find(&site_seq('P', 1)).unwrap() as i64;
        d.features.push(Feature::new("misc_recomb", "attP1", 1, vec![Part::new(p1, p1 + 200, 1)], Quals::new()));
        let r = react(&GwRequest { reaction: "BP".into(), vector: d, insert: amplicon(), name: None });
        let p = r.product.unwrap();
        assert!(p.features.iter().any(|f| f.name == "KanR"));
        assert!(!p.features.iter().any(|f| f.name == "attP1"));
        assert!(p.features.iter().any(|f| f.name == "attL1" && f.r#type == "misc_recomb"));
    }
}
