//! CRISPR guide design: find guides for a nuclease on both strands (circular sequences wrap), filter them, score specificity and
//! make cloning oligos. Written from the papers named in `data/crispr-SOURCES.txt`; nothing here is copied from another tool.
//!
//!   - [`find_guides`]: every protospacer next to a PAM, with GC, poly-T and hairpin filters reported as `issues`.
//!   - [`mit_hit_score`] / [`mit_guide_score`]: the Hsu 2013 / MIT web-tool off-target score.
//!   - [`cfd_score`]: the Doench 2016 CFD score, from the authors' own tables (`data/crispr-cfd.json`).
//!   - [`scan_sequence`]: the off-target sites of a guide in a sequence you have (the open plasmid, a gene).
//!   - [`oligos`]: the two oligos that clone a guide into a common guide vector.
//!   - [`editing_window`]: which bases a base editor can change in a guide.
//!
//! Coordinates are 0-based and half open on the top strand; a site that crosses the origin of a circular sequence has `from > to`
//! (the same convention as `dna::Range`). Spacers are written 5' to 3' in the direction of the guide, as you would order them.

use crate::dna::{self, Range};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

pub mod genome;
pub mod common;
pub mod cas13;
pub mod prime;
pub mod ice;
pub mod amplicon;

// ───────────────────────── nucleases ─────────────────────────

/// A nuclease: where its PAM sits, what it is, how long the spacer is and where it cuts.
#[derive(Debug, Clone, PartialEq)]
pub struct Nuclease {
    pub id: &'static str,
    pub name: &'static str,
    /// The PAM in IUPAC letters, 5' to 3' on the strand that carries the protospacer.
    pub pam: &'static str,
    /// True when the PAM is 5' of the protospacer (Cas12a); false when it is 3' (Cas9).
    pub pam_five_prime: bool,
    pub spacer_len: usize,
    /// How far from the PAM the cut falls, in bases into the protospacer (3 for Cas9, 18 for Cas12a, which cuts the other strand at 23).
    pub cut_from_pam: usize,
    pub source: &'static str,
    /// True when the PAM (and, where it matters, spacer length) was read in the paper's own text or abstract on 2026-12-24; false when it
    /// was entered from memory and could not be re-read. The app and the MCP server say "unverified" for those. See `data/crispr-SOURCES.txt`.
    pub verified: bool,
}

impl Nuclease {
    /// The name with "unverified" appended when the PAM entry has not been checked against its paper.
    pub fn label(&self) -> String { if self.verified { self.name.to_string() } else { format!("{} [unverified PAM]", self.name) } }
}

const NUCLEASES: [Nuclease; 15] = [
    Nuclease { id: "spcas9", name: "SpCas9", pam: "NGG", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "Jinek 2012; Hsu 2013", verified: true },
    Nuclease { id: "sacas9", name: "SaCas9", pam: "NNGRRT", pam_five_prime: false, spacer_len: 21, cut_from_pam: 3, source: "Ran 2015", verified: true },
    Nuclease { id: "cas12a", name: "Cas12a (AsCas12a, LbCas12a)", pam: "TTTV", pam_five_prime: true, spacer_len: 23, cut_from_pam: 18, source: "Zetsche 2015", verified: true },
    Nuclease { id: "spcas9-ng", name: "SpCas9-NG", pam: "NG", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "Nishimasu 2018", verified: true },
    Nuclease { id: "spg", name: "SpG", pam: "NGN", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "Walton 2020", verified: true },
    Nuclease { id: "spry", name: "SpRY (almost any PAM)", pam: "NNN", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "Walton 2020", verified: true },
    Nuclease { id: "spcas9-vqr", name: "SpCas9-VQR", pam: "NGAN", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "Kleinstiver 2015, Nature 523:481 (PAM from the text; guide length and cut are SpCas9's)", verified: true },
    Nuclease { id: "spcas9-vrer", name: "SpCas9-VRER", pam: "NGCG", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "Kleinstiver 2015, Nature 523:481 (PAM from the text; guide length and cut are SpCas9's)", verified: true },
    Nuclease { id: "spcas9-eqr", name: "SpCas9-EQR", pam: "NGAG", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "Kleinstiver 2015, Nature 523:481 (PAM from the text; guide length and cut are SpCas9's)", verified: true },
    Nuclease { id: "sacas9-kkh", name: "SaCas9-KKH", pam: "NNNRRT", pam_five_prime: false, spacer_len: 21, cut_from_pam: 3, source: "Kleinstiver 2015", verified: true },
    Nuclease { id: "cjcas9", name: "CjCas9", pam: "NNNNRYAC", pam_five_prime: false, spacer_len: 22, cut_from_pam: 3, source: "Kim 2017 (PAM NNNNRYAC, 22-nt target)", verified: true },
    Nuclease { id: "st1cas9", name: "St1Cas9", pam: "NNAGAAW", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "PAM NNAGAAW as stated in Esvelt 2013 (PMC3844869); spacer length and cut position not checked against a primary study", verified: false },
    Nuclease { id: "cas12a-rr", name: "AsCas12a RR (TYCV)", pam: "TYCV", pam_five_prime: true, spacer_len: 23, cut_from_pam: 18, source: "Gao 2017", verified: true },
    Nuclease { id: "cas12a-rvr", name: "AsCas12a RVR (TATV)", pam: "TATV", pam_five_prime: true, spacer_len: 23, cut_from_pam: 18, source: "Gao 2017", verified: true },
    Nuclease { id: "spcas9-nag", name: "SpCas9 weak PAM (NAG)", pam: "NAG", pam_five_prime: false, spacer_len: 20, cut_from_pam: 3, source: "Hsu 2013", verified: true },
];

/// The nucleases the finder knows. The entries marked `verified` were re-read against the papers named in `source`; the rest are marked unverified; see `data/crispr-SOURCES.txt`.
pub fn nucleases() -> &'static [Nuclease] { &NUCLEASES }
pub fn nuclease(id: &str) -> Option<&'static Nuclease> { NUCLEASES.iter().find(|n| n.id == id) }

/// A nuclease of your own: a PAM in IUPAC letters, its side, the spacer length and the cut position.
pub fn custom_nuclease(pam: &str, pam_five_prime: bool, spacer_len: usize, cut_from_pam: usize) -> Result<Nuclease, String> {
    let pam = pam.trim().to_uppercase();
    if pam.is_empty() || pam.len() > 12 || !pam.bytes().all(|b| mask(b) != 0) { return Err("A PAM is one to twelve IUPAC letters, such as NGG or TTTV.".into()) }
    if !(8..=32).contains(&spacer_len) { return Err("The spacer must be 8 to 32 bases long.".into()) }
    // leak: a handful of these exist per session, and the struct is `'static` so the lists above can be constants
    let pam: &'static str = Box::leak(pam.into_boxed_str());
    Ok(Nuclease { id: "custom", name: "Custom", pam, pam_five_prime, spacer_len, cut_from_pam: cut_from_pam.min(spacer_len), source: "your settings", verified: false })
}

/// The bases an IUPAC letter stands for, as bits A=1 C=2 G=4 T=8 (0 for anything else).
fn mask(c: u8) -> u8 {
    match c.to_ascii_uppercase() {
        b'A' => 1, b'C' => 2, b'G' => 4, b'T' | b'U' => 8,
        b'R' => 5, b'Y' => 10, b'S' => 6, b'W' => 9, b'K' => 12, b'M' => 3,
        b'B' => 14, b'D' => 13, b'H' => 11, b'V' => 7, b'N' => 15,
        _ => 0,
    }
}
fn base_bits(c: u8) -> u8 { match c { b'A' => 1, b'C' => 2, b'G' => 4, b'T' => 8, _ => 0 } }
fn comp(b: u8) -> u8 { match b { b'A' => b'T', b'T' => b'A', b'C' => b'G', b'G' => b'C', x => x } }

// ───────────────────────── enumerating sites ─────────────────────────

/// One protospacer with its PAM, as found on either strand.
#[derive(Debug, Clone)]
pub struct Site {
    /// -1 or 1: the strand the protospacer and PAM are read on.
    pub strand: i8,
    /// Top-strand start of the protospacer and of the PAM (0-based, already wrapped into the sequence).
    pub proto_start: usize,
    pub pam_start: usize,
    pub spacer: Vec<u8>,
    pub pam: Vec<u8>,
}

/// Calls `f` for every window where the PAM matches and the protospacer is plain A, C, G, T. `seq` is upper case ASCII.
pub fn for_each_site(seq: &[u8], circular: bool, pam: &str, pam_five_prime: bool, spacer_len: usize, mut f: impl FnMut(&Site)) {
    let n = seq.len();
    let pam_m: Vec<u8> = pam.bytes().map(mask).collect();
    let (l, p) = (spacer_len, pam_m.len());
    let w = l + p;
    if n < w || l == 0 || p == 0 { return }
    let starts = if circular { n } else { n - w + 1 };
    let mut win = vec![0u8; w];
    let mut rcw = vec![0u8; w];
    for s in 0..starts {
        for k in 0..w { win[k] = seq[(s + k) % n] }
        for k in 0..w { rcw[k] = comp(win[w - 1 - k]) }
        for (strand, oriented) in [(1i8, &win), (-1i8, &rcw)] {
            let (sp, pm) = if pam_five_prime { (&oriented[p..], &oriented[..p]) } else { (&oriented[..l], &oriented[l..]) };
            if !pm.iter().zip(&pam_m).all(|(b, m)| base_bits(*b) & m != 0) { continue }
            if !sp.iter().all(|b| base_bits(*b) != 0) { continue }
            // where the protospacer and the PAM sit on the top strand
            let (proto, pamp) = match (strand, pam_five_prime) {
                (1, false) => (s, s + l),
                (1, true) => (s + p, s),
                (_, false) => (s + p, s),
                (_, true) => (s, s + l),
            };
            f(&Site { strand, proto_start: proto % n, pam_start: pamp % n, spacer: sp.to_vec(), pam: pm.to_vec() });
        }
    }
}

// ───────────────────────── the guide finder ─────────────────────────

/// What to keep. Defaults are the usual conventions and are yours to change: GC between 40% and 70%, no run of four T (the Pol III
/// terminator), and no stem of five or more bases inside the spacer.
#[derive(Debug, Clone)]
pub struct FinderOpts {
    pub circular: bool,
    pub min_gc: f64,
    pub max_gc: f64,
    pub forbid_poly_t: bool,
    /// A stem longer than this inside the spacer is reported (0 turns the check off).
    pub max_stem: usize,
    /// Only protospacers that lie wholly inside this top-strand range (`from > to` wraps), if given.
    pub region: Option<Range>,
}
impl Default for FinderOpts {
    fn default() -> Self { FinderOpts { circular: false, min_gc: 0.40, max_gc: 0.70, forbid_poly_t: true, max_stem: 4, region: None } }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    pub strand: i8,
    /// The protospacer on the top strand (wraps when `from > to`).
    pub range: Range,
    pub pam_range: Range,
    pub spacer: String,
    pub pam: String,
    /// The cut position on the top strand (between base `cut - 1` and `cut`).
    pub cut: usize,
    pub gc: f64,
    /// The longest stem (reverse-complementary pair of segments, loop of at least 3) inside the spacer.
    pub stem: usize,
    /// Human-readable reasons the guide fails the filters; empty when it passes.
    pub issues: Vec<String>,
}
impl Guide { pub fn passes(&self) -> bool { self.issues.is_empty() } }

/// The longest stem in `s`: two segments of equal length, one the reverse complement of the other, with at least three bases between.
pub fn longest_stem(s: &[u8]) -> usize {
    let n = s.len();
    let mut best = 0;
    for i in 0..n {
        for j in i + 1..n {
            // pair s[i + m] with s[j - m] while at least three bases remain between the pairs
            let mut m = 0;
            while j >= m && j - m > i + m + 3 && comp(s[i + m]) == s[j - m] { m += 1 }
            best = best.max(m);
        }
    }
    best
}

/// Every guide for `nuc` in `seq` (upper case, any length), on both strands, with the filters applied as `issues`.
pub fn find_guides(seq: &str, nuc: &Nuclease, opts: &FinderOpts) -> Vec<Guide> {
    let s = seq.to_uppercase();
    let n = s.len();
    let l = nuc.spacer_len;
    let mut out = Vec::new();
    for_each_site(s.as_bytes(), opts.circular, nuc.pam, nuc.pam_five_prime, l, |site| {
        let p = site.pam.len();
        let range = Range { from: site.proto_start as i64, to: ((site.proto_start + l) % n) as i64 };
        if let Some(r) = opts.region {
            let wholly = (0..l).all(|k| r.contains(((site.proto_start + k) % n) as i64));
            if !wholly { return }
        }
        let pam_range = Range { from: site.pam_start as i64, to: ((site.pam_start + p) % n) as i64 };
        let cut = match (site.strand, nuc.pam_five_prime) {
            (1, false) => (site.proto_start + l - nuc.cut_from_pam) % n,
            (_, false) => (site.proto_start + nuc.cut_from_pam) % n,
            (1, true) => (site.proto_start + nuc.cut_from_pam) % n,
            (_, true) => (site.proto_start + l - nuc.cut_from_pam) % n,
        };
        let spacer = String::from_utf8(site.spacer.clone()).unwrap();
        let gc = dna::gc_fraction(&spacer);
        let stem = longest_stem(&site.spacer);
        let mut issues = Vec::new();
        if gc < opts.min_gc { issues.push(format!("GC {:.0}% is below {:.0}%", gc * 100.0, opts.min_gc * 100.0)) }
        if gc > opts.max_gc { issues.push(format!("GC {:.0}% is above {:.0}%", gc * 100.0, opts.max_gc * 100.0)) }
        if opts.forbid_poly_t && spacer.contains("TTTT") { issues.push("contains TTTT, which ends transcription from a U6 promoter".into()) }
        if opts.max_stem > 0 && stem > opts.max_stem { issues.push(format!("a {stem}-base stem inside the spacer")) }
        out.push(Guide { strand: site.strand, range, pam_range, spacer, pam: String::from_utf8(site.pam.clone()).unwrap(), cut, gc, stem, issues });
    });
    // top strand first, then by position
    out.sort_by_key(|g| (g.range.from, -(g.strand as i64)));
    out
}

// ───────────────────────── scores ─────────────────────────

/// The twenty position weights of the MIT off-target score, spacer position 1 (5' end) first. They are not printed in Hsu 2013; see
/// `data/crispr-SOURCES.txt` (taken from pStash, MIT; see NOTICE.md) for where they come from and how far they were checked.
pub const HSU_WEIGHTS: [f64; 20] = [
    0.0, 0.0, 0.014, 0.0, 0.0, 0.395, 0.317, 0.0, 0.389, 0.079, 0.445, 0.508, 0.613, 0.851, 0.732, 0.828, 0.615, 0.804, 0.685, 0.583,
];

/// Positions (0-based) where two equal-length spacers differ.
pub fn mismatch_positions(a: &[u8], b: &[u8]) -> Vec<usize> {
    a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, _)| i).collect()
}

/// The MIT score of one off-target hit: 0 to 100, 100 for an exact copy. `guide` and `site` are 20-base spacers (5' to 3').
/// score = 100 * prod(1 - W[i]) * 1 / (((19 - d) / 19) * 4 + 1) * 1 / n^2, with n the mismatches and d their mean distance apart
/// (the middle factor is 1 below two mismatches).
pub fn mit_hit_score(guide: &str, site: &str) -> f64 {
    let (g, s) = (guide.as_bytes(), site.as_bytes());
    assert!(g.len() == 20 && s.len() == 20, "the MIT score is defined on 20-base spacers");
    let mm = mismatch_positions(g, s);
    let mut prod = 1.0;
    for &i in &mm { prod *= 1.0 - HSU_WEIGHTS[i] }
    let mid = if mm.len() < 2 { 1.0 } else {
        let d = (mm[mm.len() - 1] - mm[0]) as f64 / (mm.len() - 1) as f64;
        1.0 / (((19.0 - d) / 19.0) * 4.0 + 1.0)
    };
    let nn = if mm.is_empty() { 1.0 } else { 1.0 / (mm.len() * mm.len()) as f64 };
    100.0 * prod * mid * nn
}

/// The MIT specificity of a guide from the sum of the hit scores of its off-target sites: 100 / (100 + sum), as a percentage.
pub fn mit_guide_score(sum_of_hit_scores: f64) -> f64 { 100.0 * 100.0 / (100.0 + sum_of_hit_scores) }

#[derive(Deserialize)]
struct CfdFile { mismatch: HashMap<String, f64>, pam: HashMap<String, f64> }
struct Cfd { mm: [[[f64; 20]; 4]; 4], pam: [[f64; 4]; 4] }

fn base_idx(b: u8) -> Option<usize> { match b { b'A' => Some(0), b'C' => Some(1), b'G' => Some(2), b'T' | b'U' => Some(3), _ => None } }

fn cfd_tables() -> &'static Cfd {
    static T: OnceLock<Cfd> = OnceLock::new();
    T.get_or_init(|| {
        let f: CfdFile = serde_json::from_str(include_str!("../data/crispr-cfd.json")).expect("crispr-cfd.json is valid");
        let mut c = Cfd { mm: [[[f64::NAN; 20]; 4]; 4], pam: [[f64::NAN; 4]; 4] };
        for (k, v) in &f.mismatch {
            // "rA:dC,7": guide RNA base A, DNA base C, position 7
            let b = k.as_bytes();
            let g = base_idx(b[1]).unwrap();
            let d = base_idx(b[4]).unwrap();
            let pos: usize = k[6..].parse().unwrap();
            c.mm[g][d][pos - 1] = *v;
        }
        for (k, v) in &f.pam { c.pam[base_idx(k.as_bytes()[0]).unwrap()][base_idx(k.as_bytes()[1]).unwrap()] = *v }
        c
    })
}

/// The CFD score of an off-target site (Doench 2016): the product of the per-position mismatch scores and the PAM score, 0 to 1.
/// `guide` and `site` are 20-base spacers, `pam` is the three bases of the site's PAM (only its last two are used). `None` when a
/// letter is not A, C, G or T.
pub fn cfd_score(guide: &str, site: &str, pam: &str) -> Option<f64> {
    let (g, s, p) = (guide.as_bytes(), site.as_bytes(), pam.as_bytes());
    if g.len() != 20 || s.len() != 20 || p.len() < 2 { return None }
    let t = cfd_tables();
    let mut score = 1.0;
    for i in 0..20 {
        if g[i] == s[i] { continue }
        let gi = base_idx(g[i])?;
        // the table is keyed by the DNA base that pairs with the site's base
        let di = base_idx(comp(s[i]))?;
        score *= t.mm[gi][di][i];
    }
    Some(score * t.pam[base_idx(p[p.len() - 2])?][base_idx(p[p.len() - 1])?])
}

// ───────────────────────── off-targets in a sequence ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub strand: i8,
    pub range: Range,
    pub site: String,
    pub pam: String,
    /// Mismatch positions, 1 to 20 from the 5' end of the spacer.
    pub mismatches: Vec<usize>,
    pub mit: f64,
    pub cfd: f64,
}

/// Every site in `seq` within `max_mm` mismatches of `guide` (20 bases) next to a PAM that matches `pam` (use `NRG` to include NAG),
/// except the one at `skip` (the guide's own place: strand and top-strand start). Scores use the MIT formula only for NGG sites.
pub fn scan_sequence(seq: &str, circular: bool, guide: &str, max_mm: usize, pam: &str, skip: Option<(i8, usize)>) -> Vec<Hit> {
    let s = seq.to_uppercase();
    let n = s.len();
    let mut hits = Vec::new();
    for_each_site(s.as_bytes(), circular, pam, false, 20, |site| {
        if skip == Some((site.strand, site.proto_start)) { return }
        let mm = mismatch_positions(guide.as_bytes(), &site.spacer);
        if mm.len() > max_mm { return }
        let sp = String::from_utf8(site.spacer.clone()).unwrap();
        let pm = String::from_utf8(site.pam.clone()).unwrap();
        let is_ngg = pm.len() >= 3 && &pm[1..3] == "GG";
        hits.push(Hit {
            strand: site.strand,
            range: Range { from: site.proto_start as i64, to: ((site.proto_start + 20) % n) as i64 },
            mit: if is_ngg { mit_hit_score(guide, &sp) } else { 0.0 },
            cfd: cfd_score(guide, &sp, &pm).unwrap_or(0.0),
            mismatches: mm.iter().map(|i| i + 1).collect(),
            site: sp, pam: pm,
        });
    });
    hits.sort_by_key(|h| (h.mismatches.len(), h.range.from));
    hits
}

// ───────────────────────── cloning oligos ─────────────────────────

/// A guide vector: the enzyme that opens it and the overhangs its U6 (or other) promoter end and scaffold end leave.
#[derive(Debug, Clone, PartialEq)]
pub struct Vector {
    pub id: &'static str,
    pub name: &'static str,
    pub enzyme: &'static str,
    /// 5' overhang of the top oligo (written 5' to 3').
    pub top: &'static str,
    /// 5' overhang of the bottom oligo.
    pub bottom: &'static str,
    /// True when the promoter wants a 5' G (U6): a G is added when the spacer does not start with one.
    pub wants_g: bool,
    pub source: &'static str,
}

const VECTORS: [Vector; 5] = [
    Vector { id: "px330", name: "pX330 / pX458 / pX459 (SpCas9, U6)", enzyme: "BbsI", top: "CACC", bottom: "AAAC", wants_g: true, source: "Ran 2013, Nat Protoc" },
    Vector { id: "lenticrisprv2", name: "lentiCRISPRv2 / lentiGuide-Puro (BsmBI)", enzyme: "BsmBI", top: "CACC", bottom: "AAAC", wants_g: true, source: "Sanjana 2014, Nat Methods" },
    Vector { id: "px601", name: "pX601 (SaCas9, BsaI)", enzyme: "BsaI", top: "CACC", bottom: "AAAC", wants_g: true, source: "check the plasmid map" },
    Vector { id: "bbsi-nog", name: "Any BbsI U6 vector, no extra G", enzyme: "BbsI", top: "CACC", bottom: "AAAC", wants_g: false, source: "Ran 2013, Nat Protoc" },
    Vector { id: "custom", name: "Custom overhangs", enzyme: "", top: "", bottom: "", wants_g: false, source: "your settings" },
];
pub fn vectors() -> &'static [Vector] { &VECTORS }
pub fn vector(id: &str) -> Option<&'static Vector> { VECTORS.iter().find(|v| v.id == id) }

#[derive(Debug, Clone, PartialEq)]
pub struct Oligos { pub top: String, pub bottom: String, pub added_g: bool }

/// The top and bottom oligos (5' to 3') that clone `spacer` into `vector`. With `force_g` the G is added whatever the spacer starts with.
/// `top`/`bottom` override the vector's overhangs (the custom vector).
pub fn oligos(spacer: &str, vector: &Vector, force_g: bool, top: Option<&str>, bottom: Option<&str>) -> Oligos {
    let sp = spacer.to_uppercase();
    let add_g = vector.wants_g && (force_g || !sp.starts_with('G'));
    let (t, b) = (top.unwrap_or(vector.top).to_uppercase(), bottom.unwrap_or(vector.bottom).to_uppercase());
    let core = if add_g { format!("G{sp}") } else { sp };
    // the bottom oligo is the reverse complement of the core, so a leading G becomes a trailing C
    Oligos { top: format!("{t}{core}"), bottom: format!("{b}{}", dna::reverse_complement(&core)), added_g: add_g }
}

// ───────────────────────── base editors ─────────────────────────

/// A base editor: which base it changes, and the window (spacer positions 1 to 20 from the 5' end) where it does so.
#[derive(Debug, Clone, PartialEq)]
pub struct Editor { pub id: &'static str, pub name: &'static str, pub from: u8, pub to: u8, pub window: (usize, usize), pub source: &'static str }
const EDITORS: [Editor; 2] = [
    Editor { id: "be4", name: "Cytosine base editor (BE4, C to T)", from: b'C', to: b'T', window: (4, 8), source: "Komor 2016" },
    Editor { id: "abe", name: "Adenine base editor (ABE7.10, A to G)", from: b'A', to: b'G', window: (4, 7), source: "Gaudelli 2017" },
];
pub fn editors() -> &'static [Editor] { &EDITORS }

/// The editable bases of a 20-base spacer for `editor`: `(position 1-20, base)` inside the window. More than one means bystander edits.
pub fn editing_window(spacer: &str, editor: &Editor) -> Vec<usize> {
    spacer.bytes().enumerate().filter(|(i, b)| *b == editor.from && (editor.window.0..=editor.window.1).contains(&(i + 1))).map(|(i, _)| i + 1).collect()
}
