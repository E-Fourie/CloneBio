//! What a copy carries. Port of `main:app/js/core/clip.js`.
//!
//! On the clipboard the text is only DNA letters, so it pastes anywhere. Alongside it CloneBio keeps the annotations that
//! lay inside the copied stretch, positioned relative to its start, so that pasting into another sequence brings them too.
//! A reverse complement copy turns the annotations round with it.

use serde::Serialize;
use serde_json::Value;

use crate::dna::Range;
use crate::edit::{cut_part, flip_part, is_site, physical_parts, shift_part, u16_slice, Document, Feature, Location};

/// The clipboard type CloneBio's own copy goes under.
pub const MIME: &str = "application/x-clonebio-dna";

/// A copy: the bases (`text`) and the annotations inside them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Clipping {
    pub v: i64,
    pub text: String,
    pub features: Vec<Feature>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub reverse: bool,
}

fn intervals(r: &Range, n: i64) -> Vec<(i64, i64)> { if r.from > r.to { vec![(r.from, n), (0, r.to)] } else { vec![(r.from, r.to)] } }

struct Found { f: usize, locs: Vec<Location>, covered: i64, whole: i64, first: usize }

/// Copy bases `range` (`from > to` runs over the origin) of `doc`; `reverse` copies the reverse complement.
/// A feature keeps its parts in the order it reads them; a part cut by the edge of the copy becomes a partial end.
pub fn extract(doc: &Document, range: Range, reverse: bool) -> Clipping {
    let n = crate::edit::u16_len(&doc.seq) as i64;
    let pieces = intervals(&range, n);
    let mut offsets = Vec::new();
    let mut total = 0i64;
    for (a, b) in &pieces { offsets.push(total); total += b - a }
    let mut found: Vec<Found> = Vec::new();
    for (fi, f) in doc.features.iter().enumerate() {
        let mut locs: Vec<Location> = Vec::new();
        let (mut covered, mut whole) = (0i64, 0i64);
        let mut first = usize::MAX;
        for part in &f.locations {
            if is_site(part) {
                // a site is kept when it lies between the first and last base of the copy, ends included
                let cands: Vec<i64> = if doc.is_circular() && part.from == 0 { vec![0, n] } else if doc.is_circular() && part.from == n { vec![n, 0] } else { vec![part.from] };
                let mut hit: Option<(usize, i64)> = None;
                for b in cands {
                    if let Some(k) = pieces.iter().position(|&(x, y)| x <= b && b <= y) { hit = Some((k, offsets[k] + (b - pieces[k].0))); break }
                }
                if let Some((k, at)) = hit {
                    let mut p = part.clone();
                    p.from = at; p.to = at; p.site = Some(true);
                    locs.push(p);
                    first = first.min(k);
                }
                continue;
            }
            whole += if part.from > part.to { n - part.from + part.to } else { part.to - part.from };
            for ph in physical_parts(std::slice::from_ref(part), n) {
                struct H { lo: i64, hi: i64, k: usize, at: i64 }
                let mut hits: Vec<H> = Vec::new();
                for (k, &(a, b)) in pieces.iter().enumerate() {
                    let (lo, hi) = (ph.from.max(a), ph.to.min(b));
                    if hi > lo { hits.push(H { lo, hi, k, at: offsets[k] + (lo - a) }) }
                }
                // the pieces of one part come in the order the feature reads them
                if part.strand0() < 0 { hits.sort_by(|p, q| q.lo.cmp(&p.lo)) } else { hits.sort_by_key(|p| p.lo) }
                for h in hits { locs.push(cut_part(&ph, h.lo, h.hi, h.at)); covered += h.hi - h.lo; first = first.min(h.k) }
            }
        }
        if !locs.is_empty() { found.push(Found { f: fi, locs, covered, whole, first }) }
    }
    // features are listed by where in the copy they first appear
    found.sort_by(|p, q| p.first.cmp(&q.first).then(p.f.cmp(&q.f)));
    let features = found.into_iter().map(|Found { f, locs, covered, whole, .. }| {
        let f = &doc.features[f];
        let locations: Vec<Location> = if reverse { locs.iter().map(|l| flip_part(l, total)).collect() } else { locs };
        let mut qualifiers = f.qualifiers.clone();
        if covered < whole {
            let mut note = match qualifiers.get("note") { Some(Value::Array(a)) => a.clone(), _ => vec![] };
            note.push(Value::String("partial: the original annotation continues beyond the copied stretch".into()));
            qualifiers.insert("note".into(), Value::Array(note));
        }
        Feature {
            id: None, type_: f.type_.clone(), name: f.name.clone(),
            strand: if reverse { Some(if f.strand0() != 0 { -f.strand0() } else { 0 }) } else { f.strand },
            locations, qualifiers, color: f.color.clone(), loc_op: f.loc_op.clone(), q_order: f.q_order.clone(), remote: None, extra: Default::default(),
        }
    }).collect();
    let raw = if range.from > range.to {
        format!("{}{}", u16_slice(&doc.seq, range.from.max(0) as usize, usize::MAX), u16_slice(&doc.seq, 0, range.to.max(0) as usize))
    } else { u16_slice(&doc.seq, range.from.max(0) as usize, range.to.max(0) as usize) };
    let text = if reverse && doc.molecule.as_deref() == Some("DNA") { crate::dna::reverse_complement(&raw) } else { raw };
    Clipping { v: 1, text, features, name: doc.name.clone(), reverse }
}

/// The annotations of a copy placed `offset` bases along a document, ready to add to its feature list.
pub fn place(features: &[Feature], offset: i64) -> Vec<Feature> {
    features.iter().map(|f| {
        let mut g = f.clone();
        g.id = None;
        g.locations = f.locations.iter().map(|l| shift_part(l, offset)).collect();
        g
    }).collect()
}
