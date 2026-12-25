//! Port of `main:app/js/core/assembly.js`: modelling DNA pieces with their real ends and joining them, for restriction cloning,
//! Golden Gate, TA / blunt cloning and homology (overlap) assembly.
//!
//! A fragment is double-stranded DNA with explicit single-stranded ends:
//!   `top`, `bot`   the two strands as strings, with the position of the first base of each along a shared line
//!   `top_from`, `bot_from`   those positions (the smaller is 0)
//!   `segments`, `bot_segments`   where each base of each strand came from, in order, so features can follow
//! `top` is the top strand 5'->3' left to right; `bot` holds, for each position where the bottom strand has a base, that base, also
//! left to right (so the bottom strand reads 5'->3' from right to left). Where both strands are present the bases are complementary.
//! An end is blunt when both strands stop together, or has a 5' or 3' overhang.
//!
//! Two fragments can be joined end to end when their ends match: both blunt, or overhangs of the same kind where the right
//! fragment's overhang is the reverse complement of the left one's. A product is a ring of fragments.
//!
//! The JS lets a segment point at its source document object. Here documents are kept by the caller in a slice and a segment holds
//! the index (`doc`) into it; `build_doc` takes that slice.
//!
//! Sequences are ASCII, so strands are handled as bytes (the JS `split('')` reverse is the same on ASCII).

use crate::dna;
use crate::digest::{self, DigestOpts};
use crate::gel::js_slice;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

fn modulo(a: i64, n: i64) -> i64 { ((a % n) + n) % n }
fn rev(s: &str) -> String { s.chars().rev().collect() }
fn comp(s: &str) -> String { dna::complement(s) }
fn rc(s: &str) -> String { dna::reverse_complement(s) }
fn len(s: &str) -> i64 { s.len() as i64 }

// ── documents (the parts of a document that assembly reads and writes) ──
// These are assembly's own JSON-shaped view of a record (unknown keys are kept as they came, as the JS plain objects do); the part helpers are `location`'s.

/// One part of a feature's location: `from`..`to` (0-based, half open; `from > to` runs over the origin of a circular record),
/// a strand, and the optional flags of `location.js`. Any other key is kept as it came.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub from: i64,
    pub to: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strand: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_from: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_to: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_max: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_min: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A feature: its parts in reading order, its qualifiers, and whatever else the record carried (id, type, name, strand, qOrder...).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Feature {
    pub locations: Vec<Part>,
    pub qualifiers: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A sequence record as assembly sees it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Doc {
    pub name: String,
    pub seq: String,
    pub circular: bool,
    #[serde(default)]
    pub features: Vec<Feature>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

// The part helpers are `location`'s; these wrappers carry a `Part` (with its unknown keys) through them.
fn to_loc(p: &Part) -> crate::location::Part {
    let truthy = |k: &str| p.extra.get(k).is_some_and(|v| !matches!(v, Value::Null | Value::Bool(false)));
    crate::location::Part {
        from: p.from, to: p.to, strand: p.strand.unwrap_or(0), site: p.site, open_from: p.open_from, open_to: p.open_to,
        from_max: p.from_max, to_min: p.to_min, pick: if truthy("pick") { Some(true) } else { None },
    }
}

fn from_loc(p: &Part, r: crate::location::Part) -> Part {
    let mut q = p.clone();
    q.from = r.from; q.to = r.to; q.site = r.site; q.open_from = r.open_from; q.open_to = r.open_to; q.from_max = r.from_max; q.to_min = r.to_min;
    if !(p.strand.is_none() && r.strand == 0) { q.strand = Some(r.strand) }
    if r.pick.is_none() { q.extra.remove("pick"); }
    q
}

fn is_site(p: &Part) -> bool { crate::location::is_site(&to_loc(p)) }

/// A feature's parts as physical pieces in reading order: a part over the origin becomes its two pieces.
fn physical_parts(locations: &[Part], n: i64) -> Vec<Part> {
    let mut out = Vec::new();
    for p in locations {
        for r in crate::location::physical_parts(std::slice::from_ref(&to_loc(p)), n) { out.push(from_loc(p, r)) }
    }
    out
}

/// The same part, mirrored in a sequence of `total` bases.
fn flip_part(p: &Part, total: i64) -> Part {
    let mut q = from_loc(p, crate::location::flip_part(&to_loc(p), total));
    q.strand = Some(q.strand.unwrap_or(0));
    q
}

/// The same part, moved `d` bases along.
fn shift_part(p: &Part, d: i64) -> Part { from_loc(p, crate::location::shift_part(&to_loc(p), d)) }

/// Keeps bases `lo..hi` of a part that does not run over the origin and puts them at `new_from`.
fn cut_part(ph: &Part, lo: i64, hi: i64, new_from: i64) -> Part { from_loc(ph, crate::location::cut_part(&to_loc(ph), lo, hi, new_from)) }

// ── fragments ──

/// Where a stretch of a strand came from: `doc` is an index into the caller's documents (None for bases not from a document).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment { pub doc: Option<usize>, pub from: i64, pub to: i64, pub reversed: bool }

fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error> where D: serde::Deserializer<'de>, T: Deserialize<'de> {
    Ok(Some(Option::deserialize(d)?))
}

/// The piece of a document a fragment was cut from. `left` / `right` (the enzymes at each end) are present only for digest pieces:
/// `Some(None)` is the JS `null` (a molecule end), absent is no key at all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub doc: usize,
    pub from: i64,
    pub to: i64,
    #[serde(default, deserialize_with = "double_option", skip_serializing_if = "Option::is_none")]
    pub left: Option<Option<Vec<String>>>,
    #[serde(default, deserialize_with = "double_option", skip_serializing_if = "Option::is_none")]
    pub right: Option<Option<Vec<String>>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fragment {
    pub name: String,
    pub top: String,
    pub bot: String,
    pub top_from: i64,
    pub bot_from: i64,
    pub segments: Vec<Segment>,
    pub bot_segments: Vec<Segment>,
    pub origin: Option<Origin>,
}

/// What `make_fragment` takes. `name` empty or missing gives "fragment"; missing segments cover the whole strand with no source.
#[derive(Debug, Clone, Default)]
pub struct FragmentParts {
    pub name: Option<String>,
    pub top: String,
    pub bot: String,
    pub top_from: i64,
    pub bot_from: i64,
    pub segments: Option<Vec<Segment>>,
    pub bot_segments: Option<Vec<Segment>>,
    pub origin: Option<Origin>,
}

/// Bases `start..end` of the sequence laid out as a line: on a circular sequence positions outside `0..n` wrap round.
fn unrolled(seq: &str, start: i64, end: i64, circular: bool) -> String {
    if !circular { return js_slice(seq, start, end).to_string() }
    let n = len(seq);
    let b = seq.as_bytes();
    (start..end).map(|i| b[modulo(i, n) as usize] as char).collect()
}

pub fn make_fragment(p: FragmentParts) -> Fragment {
    let shift = p.top_from.min(p.bot_from);
    let segments = p.segments.clone().unwrap_or_else(|| vec![Segment { doc: None, from: 0, to: len(&p.top), reversed: false }]);
    let bot_segments = p.bot_segments.or(p.segments).unwrap_or_else(|| vec![Segment { doc: None, from: 0, to: len(&p.bot), reversed: false }]);
    Fragment {
        name: p.name.filter(|n| !n.is_empty()).unwrap_or_else(|| "fragment".into()), top: p.top, bot: p.bot,
        top_from: p.top_from - shift, bot_from: p.bot_from - shift, segments, bot_segments, origin: p.origin,
    }
}

/// One end of a fragment: blunt, or an overhang read 5'->3' on the strand that carries it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct End { pub kind: String, pub seq: String }
impl End {
    pub fn blunt() -> End { End { kind: "blunt".into(), seq: String::new() } }
    pub fn five(seq: &str) -> End { End { kind: "5".into(), seq: seq.into() } }
    pub fn three(seq: &str) -> End { End { kind: "3".into(), seq: seq.into() } }
}

/// A fragment from a fully paired stretch `ds` plus its two ends (a missing end is blunt).
pub fn fragment_with_ends(ds: &str, left: Option<&End>, right: Option<&End>, extra: Option<FragmentParts>) -> Fragment {
    let blunt = End::blunt();
    let (l, r) = (left.unwrap_or(&blunt), right.unwrap_or(&blunt));
    let (mut top, mut bot, mut top_from, mut bot_from) = (ds.to_string(), comp(ds), 0i64, 0i64);
    if l.kind == "5" { top = format!("{}{}", l.seq, top); bot_from = len(&l.seq); }
    else if l.kind == "3" { bot = format!("{}{}", rev(&l.seq), bot); top_from = len(&l.seq); }
    if r.kind == "3" { top = format!("{}{}", top, r.seq); }
    else if r.kind == "5" { bot = format!("{}{}", bot, rev(&r.seq)); }
    // `Object.assign({top, bot, topFrom, botFrom}, extra)`: the extra can override any of them
    let mut p = FragmentParts { name: None, top, bot, top_from, bot_from, segments: None, bot_segments: None, origin: None };
    if let Some(x) = extra {
        p.name = x.name;
        p.segments = x.segments;
        p.bot_segments = x.bot_segments;
        p.origin = x.origin;
    }
    make_fragment(p)
}

/// A blunt double-stranded piece of `doc` (index `doc_index`), remembering which part it is (for carrying features).
pub fn blunt_fragment(doc_index: usize, doc: &Doc, from: i64, to: i64, name: Option<&str>) -> Fragment {
    // from === to on a circular sequence is the whole circle opened at that one place
    let whole = from == to && doc.circular;
    let n = len(&doc.seq);
    let seq = if whole { format!("{}{}", js_slice(&doc.seq, from, n), js_slice(&doc.seq, 0, from)) }
        else if from > to { format!("{}{}", js_slice(&doc.seq, from, n), js_slice(&doc.seq, 0, to)) }
        else { js_slice(&doc.seq, from, to).to_string() };
    let mut segments = Vec::new();
    if from < to { segments.push(Segment { doc: Some(doc_index), from, to, reversed: false }); }
    else {
        segments.push(Segment { doc: Some(doc_index), from, to: n, reversed: false });
        if to > 0 { segments.push(Segment { doc: Some(doc_index), from: 0, to, reversed: false }); }
    }
    make_fragment(FragmentParts {
        name: Some(name.filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| doc.name.clone())), bot: comp(&seq), top: seq, top_from: 0, bot_from: 0,
        bot_segments: Some(segments.clone()), segments: Some(segments), origin: Some(Origin { doc: doc_index, from, to, left: None, right: None }),
    })
}

/// What `fragments_from_digest` returns.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DigestPieces { pub fragments: Vec<Fragment>, pub unknown: Vec<String>, pub notes: Vec<String> }

struct CutPoint { top: i64, delta: i64, enzymes: Option<Vec<String>> }

/// Cuts the pieces out of `doc` with the named enzymes, keeping each piece's real ends. A circular sequence cut once gives one
/// linear piece; an uncut one gives none.
pub fn fragments_from_digest(doc_index: usize, doc: &Doc, names: &[String]) -> DigestPieces {
    let r = digest::digest(&doc.seq, doc.circular, names, DigestOpts::default());
    let n = len(&doc.seq);
    let (circular, seq) = (doc.circular, doc.seq.as_str());
    let mut notes = r.notes.clone();
    if r.cuts.is_empty() {
        notes.push(format!("No enzyme cuts {}.", doc.name));
        return DigestPieces { fragments: vec![], unknown: r.unknown, notes };
    }
    let half = n / 2;
    let cuts: Vec<CutPoint> = r.cuts.iter().map(|p| CutPoint { top: p.pos, delta: modulo(p.site.cut_bottom - p.site.cut_top + half, n) - half, enzymes: Some(p.enzymes.clone()) }).collect();
    let mut out: Vec<Fragment> = Vec::new();
    let mut piece = |a: &CutPoint, b: &CutPoint, top_end: i64, name_bits: String, notes: &mut Vec<String>| {
        let (top_start, length) = (a.top, top_end - a.top);
        let (bot_start, bot_end) = (top_start + a.delta, top_end + b.delta);
        if length <= 0 || bot_end - bot_start <= 0 { notes.push(format!("Two cuts are too close together to leave a fragment ({name_bits}).")); return }
        let top = unrolled(seq, top_start, top_end, circular);
        let bot = comp(&unrolled(seq, bot_start, bot_end, circular));
        let l = top_start.min(bot_start);
        let pieces = |begin: i64, count: i64| {
            let mut segs = Vec::new();
            let (mut at, mut remaining) = (modulo(begin, n), count);
            while remaining > 0 { let chunk = remaining.min(n - at); segs.push(Segment { doc: Some(doc_index), from: at, to: at + chunk, reversed: false }); remaining -= chunk; at = 0; }
            segs
        };
        out.push(make_fragment(FragmentParts {
            name: Some(format!("{} ({}..{})", doc.name, modulo(top_start, n) + 1, modulo(top_end - 1, n) + 1)), top, bot, top_from: top_start - l, bot_from: bot_start - l,
            segments: Some(pieces(top_start, length)), bot_segments: Some(pieces(bot_start, bot_end - bot_start)),
            origin: Some(Origin { doc: doc_index, from: modulo(top_start, n), to: modulo(top_end, n), left: Some(a.enzymes.clone()), right: Some(b.enzymes.clone()) }),
        }));
    };
    let join_names = |c: &CutPoint| c.enzymes.as_ref().map(|e| e.join("/")).unwrap_or_default();
    if circular {
        for i in 0..cuts.len() {
            let (a, b) = (&cuts[i], &cuts[(i + 1) % cuts.len()]);
            let top_end = if cuts.len() == 1 { a.top + n } else if b.top > a.top { b.top } else { b.top + n };
            piece(a, b, top_end, format!("{} to {}", join_names(a), join_names(b)), &mut notes);
        }
    } else {
        let mut pts = vec![CutPoint { top: 0, delta: 0, enzymes: None }];
        pts.extend(cuts);
        pts.push(CutPoint { top: n, delta: 0, enzymes: None });
        for i in 0..pts.len() - 1 { piece(&pts[i], &pts[i + 1], pts[i + 1].top, format!("piece {}", i + 1), &mut notes); }
    }
    DigestPieces { fragments: out, unknown: r.unknown, notes }
}

// ── ends and joining ──

/// What an end looks like: blunt, or a 5' or 3' overhang with its sequence.
pub fn end_info(f: &Fragment, left_side: bool) -> End {
    let (top_end, bot_end) = (f.top_from + len(&f.top), f.bot_from + len(&f.bot));
    if left_side {
        if f.top_from == f.bot_from { return End::blunt() }
        if f.top_from < f.bot_from { return End::five(js_slice(&f.top, 0, f.bot_from - f.top_from)) }
        return End::three(&rev(js_slice(&f.bot, 0, f.top_from - f.bot_from)))
    }
    if top_end == bot_end { return End::blunt() }
    if top_end > bot_end { return End::three(js_slice(&f.top, len(&f.top) - (top_end - bot_end), len(&f.top))) }
    End::five(&rev(js_slice(&f.bot, len(&f.bot) - (bot_end - top_end), len(&f.bot))))
}

/// The same molecule turned end for end.
pub fn flip(f: &Fragment) -> Fragment {
    let (top_end, bot_end) = (f.top_from + len(&f.top), f.bot_from + len(&f.bot));
    let w = top_end.max(bot_end);
    let turn = |v: &[Segment]| -> Vec<Segment> { v.iter().rev().map(|s| Segment { reversed: !s.reversed, ..s.clone() }).collect() };
    make_fragment(FragmentParts {
        name: Some(f.name.clone()), top: rev(&f.bot), bot: rev(&f.top), top_from: w - bot_end, bot_from: w - top_end,
        // the new top strand is the old bottom strand, read the other way, and vice versa
        segments: Some(turn(&f.bot_segments)), bot_segments: Some(turn(&f.segments)), origin: f.origin.clone(),
    })
}

/// Can the right end of `a` be joined to the left end of `b`?
pub fn can_join(a: &Fragment, b: &Fragment) -> bool {
    let (x, y) = (end_info(a, false), end_info(b, true));
    if x.kind != y.kind { return false }
    x.kind == "blunt" || y.seq == rc(&x.seq)
}

/// `a` followed by `b`, with no check that their ends match (the origin is not kept).
pub fn join(a: &Fragment, b: &Fragment) -> Fragment {
    make_fragment(FragmentParts {
        name: Some(format!("{} + {}", a.name, b.name)), top: format!("{}{}", a.top, b.top), bot: format!("{}{}", a.bot, b.bot), top_from: a.top_from, bot_from: a.bot_from,
        segments: Some(a.segments.iter().chain(b.segments.iter()).cloned().collect()), bot_segments: Some(a.bot_segments.iter().chain(b.bot_segments.iter()).cloned().collect()), origin: None,
    })
}

/// The complement of a base as the JS `COMPLEMENT` table has it (none for anything outside it).
fn strict_complement(b: u8) -> Option<u8> {
    match b { b'A' | b'C' | b'G' | b'T' | b'R' | b'Y' | b'S' | b'W' | b'K' | b'M' | b'B' | b'D' | b'H' | b'V' | b'N' => Some(dna::complement_base(b)), _ => None }
}

/// Checks that wherever both strands are present they pair. Used to test the model.
pub fn is_paired(f: &Fragment) -> bool {
    let (t, b) = (f.top.as_bytes(), f.bot.as_bytes());
    for (i, &c) in t.iter().enumerate() {
        let j = f.top_from + i as i64 - f.bot_from;
        if j >= 0 && (j as usize) < b.len() && strict_complement(c) != Some(b[j as usize]) { return false }
    }
    true
}

// ── rings of fragments ──

/// One piece in a ring: which input fragment, and whether it went in turned over.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Placed { pub index: usize, pub flipped: bool }

/// The overhang at the join after piece `from`, going to piece `to`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Junction { pub from: usize, pub to: usize, pub kind: String, pub overhang: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ring { pub order: Vec<Placed>, pub frags: Vec<Fragment>, pub seq: String, pub junctions: Vec<Junction> }

/// Options for [`assemble_circular`]: the most products to list (default 200), the search budget (default 300000 steps) and the test
/// for whether two ends join (default [`can_join`]).
pub struct RingOpts<'a> { pub limit: usize, pub budget: usize, pub join: &'a dyn Fn(&Fragment, &Fragment) -> bool }
impl Default for RingOpts<'_> { fn default() -> Self { RingOpts { limit: 200, budget: 300000, join: &can_join } } }

/// Every ring that uses each fragment once, each in either orientation, where neighbouring ends match. The first fragment is held in
/// its given orientation (the same ring turned over is not listed again).
pub fn assemble_circular(frags: &[Fragment], opts: &RingOpts) -> Vec<Ring> {
    let n = frags.len();
    if n == 0 { return Vec::new() }
    struct State<'a> { frags: &'a [Fragment], o: &'a RingOpts<'a>, used: Vec<bool>, path: Vec<(usize, bool, Fragment)>, results: Vec<Ring>, steps: usize }
    fn record(s: &mut State) {
        let mut junctions = Vec::new();
        for i in 0..s.path.len() {
            let (a, b) = (&s.path[i], &s.path[(i + 1) % s.path.len()]);
            let e = end_info(&a.2, false);
            junctions.push(Junction { from: a.0, to: b.0, kind: e.kind, overhang: e.seq });
        }
        let ring = Ring {
            order: s.path.iter().map(|p| Placed { index: p.0, flipped: p.1 }).collect(), frags: s.path.iter().map(|p| p.2.clone()).collect(),
            seq: s.path.iter().map(|p| p.2.top.as_str()).collect::<Vec<_>>().join(""), junctions,
        };
        s.results.push(ring);
    }
    fn dfs(s: &mut State, count: usize) {
        if s.results.len() >= s.o.limit { return }
        s.steps += 1;
        if s.steps > s.o.budget { return }
        let n = s.frags.len();
        let last = s.path[s.path.len() - 1].2.clone();
        if count == n { if (s.o.join)(&last, &s.path[0].2) { record(s); } return }
        for i in 1..n {
            if s.used[i] { continue }
            for flipped in [false, true] {
                let cand = if flipped { flip(&s.frags[i]) } else { s.frags[i].clone() };
                if !(s.o.join)(&last, &cand) { continue }
                s.used[i] = true;
                s.path.push((i, flipped, cand));
                dfs(s, count + 1);
                s.path.pop();
                s.used[i] = false;
            }
        }
    }
    let mut used = vec![false; n];
    used[0] = true;
    let mut st = State { frags, o: opts, used, path: vec![(0, false, frags[0].clone())], results: Vec::new(), steps: 0 };
    dfs(&mut st, 1);
    st.results
}

// ── turning a ring into a sequence with its features ──

struct Hit { pi: usize, key: (usize, i64), piece: Part }
struct Rec { feat: (usize, usize), hits: Vec<Hit>, covered: i64, src_len: i64 }

/// The product as a document: the pieces' top strands joined, with every feature of every source that falls inside a piece, moved to
/// its new place (and turned round for a flipped piece). A feature keeps its parts in the order it reads them; parts are never sorted by
/// position, and only the pieces of one part that meet end to end are joined again. `docs` is the list the fragments' `doc` indexes point into.
pub fn build_doc(product: &Ring, name: Option<&str>, docs: &[Doc]) -> Doc {
    let mut recs: Vec<Rec> = Vec::new();
    let mut at: HashMap<(usize, usize), usize> = HashMap::new();
    let mut offset = 0i64;
    for f in &product.frags {
        let mut seg_offset = offset;
        for seg in &f.segments {
            if let Some(di) = seg.doc {
                let doc = &docs[di];
                let src_len = len(&doc.seq);
                for (fi, feat) in doc.features.iter().enumerate() {
                    for (pi, part) in feat.locations.iter().enumerate() {
                        let mut add = |key: (usize, i64), piece: Part, l: i64| {
                            let idx = *at.entry((di, fi)).or_insert_with(|| { recs.push(Rec { feat: (di, fi), hits: vec![], covered: 0, src_len }); recs.len() - 1 });
                            recs[idx].hits.push(Hit { pi, key, piece });
                            recs[idx].covered += l;
                        };
                        let place = |p: &Part| if seg.reversed { flip_part(p, seg_offset + seg.to) } else { shift_part(p, seg_offset - seg.from) };
                        if is_site(part) {
                            let b = part.from;
                            if b < seg.from || b > seg.to { continue }
                            let mut site = part.clone();
                            site.site = Some(true);
                            add((0, 0), place(&site), 0);
                            continue;
                        }
                        for (k, ph) in physical_parts(std::slice::from_ref(part), src_len).iter().enumerate() {
                            let (lo, hi) = (ph.from.max(seg.from), ph.to.min(seg.to));
                            if hi <= lo { continue }
                            let cp = cut_part(ph, lo, hi, lo);
                            add((k, if part.strand.unwrap_or(0) < 0 { -lo } else { lo }), place(&cp), hi - lo);
                        }
                    }
                }
            }
            seg_offset += seg.to - seg.from;
        }
        offset += len(&f.top);
    }
    let mut features = Vec::new();
    for rec in &recs {
        let feat = &docs[rec.feat.0].features[rec.feat.1];
        // parts in the order the feature reads them; the pieces of one part in the order of the source, then joined where they meet
        let mut hits: Vec<(usize, &Hit)> = rec.hits.iter().enumerate().collect();
        hits.sort_by(|(i, p), (j, q)| p.pi.cmp(&q.pi).then(p.key.0.cmp(&q.key.0)).then(p.key.1.cmp(&q.key.1)).then(i.cmp(j)));
        let mut locations: Vec<Part> = Vec::new();
        let (mut last_part, mut last_key) = (usize::MAX, usize::MAX);
        for (_, h) in hits {
            let s = h.piece.strand.unwrap_or(0);
            let touches = match locations.last() {
                Some(prev) => last_part == h.pi && last_key == h.key.0 && !is_site(&h.piece) && !is_site(prev) && prev.strand.unwrap_or(0) == s
                    && (if s < 0 { prev.from == h.piece.to } else { prev.to == h.piece.from }),
                None => false,
            };
            if touches {
                // the pieces meet: one part again, with the far end's flag
                let prev = locations.last_mut().unwrap();
                if s < 0 { prev.from = h.piece.from; prev.open_from = if h.piece.open_from == Some(true) { Some(true) } else { None }; }
                else { prev.to = h.piece.to; prev.open_to = if h.piece.open_to == Some(true) { Some(true) } else { None }; }
            } else { locations.push(h.piece.clone()); }
            last_part = h.pi;
            last_key = h.key.0;
        }
        let orig_len: i64 = feat.locations.iter().map(|l| if is_site(l) { 0 } else if l.from > l.to { rec.src_len - l.from + l.to } else { l.to - l.from }).sum();
        let partial = rec.covered < orig_len;
        let mut qualifiers = feat.qualifiers.clone();
        if partial {
            let add = Value::String("partial: the original feature continues beyond this piece".into());
            if let Value::Object(q) = &mut qualifiers {
                let note = match q.get("note") {
                    Some(Value::Array(a)) => { let mut a = a.clone(); a.push(add); Value::Array(a) }
                    // `"text".concat([x])` in JS joins as text, so a lone string note stays a string
                    Some(Value::String(s)) if !s.is_empty() => Value::String(format!("{s}{}", add.as_str().unwrap())),
                    _ => Value::Array(vec![add]),
                };
                q.insert("note".into(), note);
            }
        }
        let mut extra = feat.extra.clone();
        extra.remove("id");
        extra.remove("remote");
        extra.remove("strand");
        if let Some(s) = locations[0].strand { extra.insert("strand".into(), Value::from(s)); }
        features.push(Feature { locations, qualifiers, extra });
    }
    let mut extra = Map::new();
    extra.insert("molecule".into(), "DNA".into());
    extra.insert("primers".into(), Value::Array(vec![]));
    extra.insert("meta".into(), Value::Object(Map::new()));
    Doc { name: name.filter(|s| !s.is_empty()).unwrap_or("Assembly").to_string(), seq: product.seq.clone(), circular: true, features, extra }
}
