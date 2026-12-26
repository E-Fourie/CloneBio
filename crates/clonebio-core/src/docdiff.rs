//! A feature-aware comparison of two versions of a sequence document. Port of `main:app/js/core/docdiff.js`.
//!
//! [`diff`] gives `{ same, document, sequence, features, primers, counts, lines }`. Features have no stable identity
//! across versions (an identifier is only a counter inside one document), so they are paired by what they are: type and
//! name first, with the sequence edits used to carry the old positions into the new coordinates. A feature whose position
//! only follows the bases around it is "unchanged"; one that sits somewhere else relative to the sequence is "moved"; one
//! whose parts, strand or notes differ is "changed". Features over the origin are compared by their numbers as written.

use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

use crate::edit::{Document, Feature, Primer};

const MAX_EDITS: usize = 500;
const SCAN: usize = 64;
const KMER: usize = 8;

/// One change to the sequence: at `at` (a count of bases in the first sequence) `del` was taken out and `ins` put in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeqEdit { pub at: usize, pub del: String, pub ins: String }

/// The edits of [`seq_edits`]. `coarse` is set when the sequences were too different to follow and one block is reported.
#[derive(Debug, Clone, PartialEq)]
pub struct SeqEdits { pub edits: Vec<SeqEdit>, pub truncated: bool, pub coarse: bool }

fn s16(v: &[u16]) -> String { String::from_utf16_lossy(v) }

/// Edits in the order of `a`. Greedy, with a bounded search for where the two sequences meet again; if the sequences are
/// too different to follow, one block (the part between the common start and the common end) is reported instead.
pub fn seq_edits(a: &str, b: &str) -> SeqEdits {
    if a == b { return SeqEdits { edits: vec![], truncated: false, coarse: false } }
    let (a, b): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    let block = || {
        let max = a.len().min(b.len());
        let mut p = 0;
        while p < max && a[p] == b[p] { p += 1 }
        let mut s = 0;
        while s < max - p && a[a.len() - 1 - s] == b[b.len() - 1 - s] { s += 1 }
        vec![SeqEdit { at: p, del: s16(&a[p..a.len() - s]), ins: s16(&b[p..b.len() - s]) }]
    };
    let coarse = || SeqEdits { edits: block(), truncated: false, coarse: true };
    let mut edits: Vec<(usize, Vec<u16>, Vec<u16>)> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let same = |x: usize, y: usize, k: usize| (0..k).all(|q| a.get(x + q).is_some() && a.get(x + q) == b.get(y + q));
    let meets = |x: usize, y: usize| {
        let (ra, rb) = (a.len() as i64 - x as i64, b.len() as i64 - y as i64);
        if ra >= KMER as i64 && rb >= KMER as i64 { same(x, y, KMER) } else { ra == rb && same(x, y, ra.max(0) as usize) }
    };
    while i < a.len() && j < b.len() {
        if a[i] == b[j] { i += 1; j += 1; continue }
        // find the smallest change after which the sequences agree again (KMER bases, or to the end): a substitution run, a deletion or an insertion
        let mut found: Option<(usize, usize)> = None;
        let mut d = 0;
        while d <= SCAN && found.is_none() {
            if i + d < a.len() && j + d < b.len() && meets(i + d + 1, j + d + 1) { found = Some((d + 1, d + 1)) }
            else if d > 0 && i + d <= a.len() && meets(i + d, j) { found = Some((d, 0)) }
            else if d > 0 && j + d <= b.len() && meets(i, j + d) { found = Some((0, d)) }
            d += 1;
        }
        let Some((del, ins)) = found else { return coarse() };
        edits.push((i, a[i..(i + del).min(a.len())].to_vec(), b[j..(j + ins).min(b.len())].to_vec()));
        i += del;
        j += ins;
        if edits.len() > MAX_EDITS { return coarse() }
    }
    if i < a.len() || j < b.len() { edits.push((i, a[i.min(a.len())..].to_vec(), b[j.min(b.len())..].to_vec())) }
    // trim substitutions that kept equal bases at their edges so the report is as small as it can be
    for e in edits.iter_mut() {
        while !e.1.is_empty() && !e.2.is_empty() && e.1[0] == e.2[0] { e.1.remove(0); e.2.remove(0); e.0 += 1 }
        while !e.1.is_empty() && !e.2.is_empty() && e.1[e.1.len() - 1] == e.2[e.2.len() - 1] { e.1.pop(); e.2.pop(); }
    }
    SeqEdits {
        edits: edits.into_iter().filter(|e| !e.1.is_empty() || !e.2.is_empty()).map(|e| SeqEdit { at: e.0, del: s16(&e.1), ins: s16(&e.2) }).collect(),
        truncated: false, coarse: false,
    }
}

/// Where a position of `a` lands in `b`, by the same rule an edit uses: bases typed exactly at the start or the end of a
/// feature do not join it.
pub fn map_pos(p: i64, is_end: bool, edits: &[SeqEdit]) -> i64 {
    let mut delta = 0i64;
    for e in edits {
        let (dl, il) = (crate::edit::u16_len(&e.del) as i64, crate::edit::u16_len(&e.ins) as i64);
        let at = e.at as i64;
        if dl == 0 {
            if if is_end { p > at } else { p >= at } { delta += il } else { break }
            continue;
        }
        if p <= at { break }
        if p >= at + dl { delta += il - dl; continue }
        return at + delta + if is_end { il } else { 0 };
    }
    p + delta
}

// ── features ──

#[derive(Clone, PartialEq)]
struct P { from: i64, to: i64, strand: i64 }

fn parts(f: &Feature) -> Vec<P> { f.locations.iter().map(|l| P { from: l.from, to: l.to, strand: l.strand0() }).collect() }
fn sig(ps: &[P]) -> String { ps.iter().map(|l| format!("{}..{}:{}", l.from, l.to, l.strand)).collect::<Vec<_>>().join(",") }

fn name_of(f: &Feature) -> String {
    if let Some(n) = f.name.as_deref().filter(|n| !n.is_empty()) { return n.to_string() }
    match f.qualifiers.get("label").and_then(|v| v.get(0)) {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(Value::Number(n)) if n.as_f64() != Some(0.0) => n.to_string(),
        Some(Value::Bool(true)) => "true".to_string(),
        _ => String::new(),
    }
}

fn undef(s: &Option<String>) -> String { s.clone().unwrap_or_else(|| "undefined".to_string()) }

fn feature_changes(fa: &Feature, fb: &Feature) -> Vec<String> {
    let mut out = Vec::new();
    if fa.type0() != fb.type0() { out.push(format!("type {} to {}", undef(&fa.type_), undef(&fb.type_))) }
    if name_of(fa) != name_of(fb) { out.push(format!("name {} to {}", name_of(fa), name_of(fb))) }
    if fa.strand0() != fb.strand0() { out.push(format!("strand {} to {}", fa.strand0(), fb.strand0())) }
    let mut keys: Vec<&String> = fa.qualifiers.keys().collect();
    for k in fb.qualifiers.keys() { if !fa.qualifiers.contains_key(k) { keys.push(k) } }
    for k in keys {
        if k == "translation" { continue }     // a translation follows the bases; it is not a change someone made
        let (x, y) = (fa.qualifiers.get(k), fb.qualifiers.get(k));
        if x != y { out.push(if k == "label" { "label".to_string() } else { format!("note {k}") }) }
    }
    out
}

/// One line of the feature comparison.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FeatureDiff {
    pub kind: String,
    pub a: Option<Feature>,
    pub b: Option<Feature>,
    pub changes: Vec<String>,
    /// Set on an unchanged feature that only moved because bases changed before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shifted: Option<bool>,
    /// How far a moved feature moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<i64>,
}

struct A<'a> { f: &'a Feature, used: bool, mapped: Vec<P> }
struct B<'a> { f: &'a Feature, used: bool, ps: Vec<P> }

fn diff_features(fa: &[Feature], fb: &[Feature], edits: &[SeqEdit]) -> (Vec<FeatureDiff>, usize) {
    let mut a: Vec<A> = fa.iter().map(|f| A { f, used: false, mapped: parts(f).into_iter().map(|l| P { from: map_pos(l.from, false, edits), to: map_pos(l.to, true, edits), strand: l.strand }).collect() }).collect();
    let mut b: Vec<B> = fb.iter().map(|f| B { f, used: false, ps: parts(f) }).collect();
    // (index in a, index in b, kind)
    let mut pairs: Vec<(usize, usize, &'static str)> = Vec::new();
    let same_type = |x: &A, y: &B| x.f.type0() == y.f.type0();
    let same_name = |x: &A, y: &B| name_of(x.f) == name_of(y.f);
    let place = |x: &A, y: &B| sig(&x.mapped) == sig(&y.ps);
    // 1. the same thing, in the place the edits carry it to
    // 2. the same place and type under another name, or the same name and place with the type changed
    for pass in 0..2 {
        for xi in 0..a.len() {
            if a[xi].used { continue }
            let found = (0..b.len()).find(|&yi| !b[yi].used && if pass == 0 { same_type(&a[xi], &b[yi]) && same_name(&a[xi], &b[yi]) && place(&a[xi], &b[yi]) } else { place(&a[xi], &b[yi]) && (same_type(&a[xi], &b[yi]) || same_name(&a[xi], &b[yi])) });
            if let Some(yi) = found { a[xi].used = true; b[yi].used = true; pairs.push((xi, yi, if pass == 0 { "unchanged" } else { "changed" })) }
        }
    }
    // 3. the same type and name elsewhere: nearest first (a feature of the same length is moved, another is resized or has its parts changed)
    let dist = |x: &A, y: &B| ((x.mapped.first().map_or(0, |p| p.from)) - (y.ps.first().map_or(0, |p| p.from))).abs();
    for xi in 0..a.len() {
        if a[xi].used { continue }
        let mut cands: Vec<usize> = (0..b.len()).filter(|&c| !b[c].used && same_type(&a[xi], &b[c]) && same_name(&a[xi], &b[c]) && !name_of(a[xi].f).is_empty()).collect();
        cands.sort_by_key(|&c| dist(&a[xi], &b[c]));
        if let Some(&c) = cands.first() { a[xi].used = true; b[c].used = true; pairs.push((xi, c, "moved")) }
    }
    // features with no name are paired only by place; what is left is added or removed
    let mut out: Vec<FeatureDiff> = Vec::new();
    let mut shifted = 0;
    let fd = |kind: &str, x: &Feature, y: &Feature, changes: Vec<String>| FeatureDiff { kind: kind.to_string(), a: Some(x.clone()), b: Some(y.clone()), changes, shifted: None, by: None };
    for &(xi, yi, kind) in &pairs {
        let (x, y) = (&a[xi], &b[yi]);
        let size_same = x.mapped.len() == y.ps.len() && x.mapped.iter().zip(&y.ps).all(|(l, p)| l.to - l.from == p.to - p.from);
        let changes = feature_changes(x.f, y.f);
        match kind {
            "unchanged" => {
                let moved = sig(&parts(x.f)) != sig(&y.ps);
                if changes.is_empty() {
                    if moved { shifted += 1 }
                    let mut e = fd("unchanged", x.f, y.f, vec![]);
                    e.shifted = if moved { Some(true) } else { None };
                    out.push(e);
                } else { out.push(fd("changed", x.f, y.f, changes)) }
            }
            "moved" => {
                let by = y.ps.first().map_or(0, |p| p.from) - x.mapped.first().map_or(0, |p| p.from);
                let strand_same = x.f.strand0() == y.f.strand0();
                if size_same && strand_same && x.mapped.len() == y.ps.len() {
                    let mut e = fd("moved", x.f, y.f, changes);
                    e.by = Some(by);
                    out.push(e);
                } else {
                    let mut ch = vec!["position or size".to_string()];
                    ch.extend(changes);
                    let mut e = fd("changed", x.f, y.f, ch);
                    e.by = Some(by);
                    out.push(e);
                }
            }
            _ => out.push(fd("changed", x.f, y.f, if changes.is_empty() { vec!["annotation".to_string()] } else { changes })),
        }
    }
    for x in &a { if !x.used { out.push(FeatureDiff { kind: "removed".into(), a: Some(x.f.clone()), b: None, changes: vec![], shifted: None, by: None }) } }
    for y in &b { if !y.used { out.push(FeatureDiff { kind: "added".into(), a: None, b: Some(y.f.clone()), changes: vec![], shifted: None, by: None }) } }
    let at = |e: &FeatureDiff| -> i64 {
        if let Some(l) = e.b.as_ref().and_then(|f| f.locations.first()) { l.from }
        else if let Some(l) = e.a.as_ref().and_then(|f| f.locations.first()) { l.from } else { 0 }
    };
    out.sort_by_key(at);
    (out, shifted)
}

// ── primers: paired by name; a primer whose name is shared but whose bases or binding differ is changed ──

/// One line of the primer comparison.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrimerDiff { pub kind: String, pub a: Option<Primer>, pub b: Option<Primer> }

fn diff_primers(pa: &[Primer], pb: &[Primer]) -> Vec<PrimerDiff> {
    let mut out = Vec::new();
    let mut used = BTreeSet::new();
    for p in pa {
        let j = pb.iter().enumerate().position(|(k, q)| !used.contains(&k) && q.name == p.name);
        let Some(j) = j else { out.push(PrimerDiff { kind: "removed".into(), a: Some(p.clone()), b: None }); continue };
        used.insert(j);
        let q = &pb[j];
        out.push(PrimerDiff { kind: if p.seq == q.seq { "unchanged" } else { "changed" }.into(), a: Some(p.clone()), b: Some(q.clone()) });
    }
    for (k, q) in pb.iter().enumerate() { if !used.contains(&k) { out.push(PrimerDiff { kind: "added".into(), a: None, b: Some(q.clone()) }) } }
    out
}

/// A changed document-level field (`name`, `circular` or `molecule`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FieldChange {
    pub field: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Value>,
}

/// How the sequence changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeqDiff {
    #[serde(rename = "lengthA")] pub length_a: usize,
    #[serde(rename = "lengthB")] pub length_b: usize,
    pub identical: bool,
    pub changed: bool,
    pub coarse: bool,
    pub edits: Vec<EditOut>,
    pub truncated: bool,
}

/// An edit with its text cut to `max_text` (the real size is in `delLength` and `insLength`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EditOut { pub at: usize, pub del: String, pub ins: String, #[serde(rename = "delLength")] pub del_length: usize, #[serde(rename = "insLength")] pub ins_length: usize }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Counts {
    pub added: usize, pub removed: usize, pub moved: usize, pub changed: usize, pub unchanged: usize, pub shifted: usize,
    #[serde(rename = "primersAdded")] pub primers_added: usize,
    #[serde(rename = "primersRemoved")] pub primers_removed: usize,
    #[serde(rename = "primersChanged")] pub primers_changed: usize,
}

/// The result of [`diff`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocDiff {
    pub same: bool,
    pub document: Vec<FieldChange>,
    pub sequence: SeqDiff,
    pub features: Vec<FeatureDiff>,
    pub primers: Vec<PrimerDiff>,
    pub counts: Counts,
    pub lines: Vec<String>,
}

fn trunc(t: &str, n: usize) -> String { if crate::edit::u16_len(t) > n { crate::edit::u16_slice(t, 0, n) } else { t.to_string() } }

/// `(x || false)` for a document field, as a comparable value.
fn or_false(v: &Option<Value>) -> Value {
    match v {
        Some(Value::Bool(false)) | Some(Value::Null) | None => Value::Bool(false),
        Some(Value::String(s)) if s.is_empty() => Value::Bool(false),
        Some(x) => x.clone(),
    }
}

fn show(v: &Option<Value>) -> String {
    match v { None => "undefined".to_string(), Some(Value::String(s)) => s.clone(), Some(Value::Null) => "null".to_string(), Some(x) => x.to_string() }
}

/// Compares two versions of a document. `max_text` (default 60) cuts the bases shown in each sequence edit.
pub fn diff(a: &Document, b: &Document, max_text: Option<usize>) -> DocDiff {
    let max_text = match max_text { Some(n) if n > 0 => n, _ => 60 };
    let (sa, sb) = (a.seq.as_str(), b.seq.as_str());
    let se = seq_edits(sa, sb);
    let mut document = Vec::new();
    let fields: [(&str, Option<Value>, Option<Value>); 3] = [
        ("name", a.name.clone().map(Value::String), b.name.clone().map(Value::String)),
        ("circular", a.circular.map(Value::Bool), b.circular.map(Value::Bool)),
        ("molecule", a.molecule.clone().map(Value::String), b.molecule.clone().map(Value::String)),
    ];
    for (field, x, y) in fields {
        let falsy = |v: &Option<Value>| or_false(v) == Value::Bool(false);
        if or_false(&x) != or_false(&y) && !(field == "name" && falsy(&x) && falsy(&y)) { document.push(FieldChange { field: field.to_string(), from: x, to: y }) }
    }
    let (flist, shifted) = diff_features(&a.features, &b.features, &se.edits);
    let pr = diff_primers(a.primers.as_deref().unwrap_or(&[]), b.primers.as_deref().unwrap_or(&[]));
    let mut counts = Counts { added: 0, removed: 0, moved: 0, changed: 0, unchanged: 0, shifted, primers_added: 0, primers_removed: 0, primers_changed: 0 };
    for f in &flist {
        match f.kind.as_str() { "added" => counts.added += 1, "removed" => counts.removed += 1, "moved" => counts.moved += 1, "changed" => counts.changed += 1, _ => counts.unchanged += 1 }
    }
    for p in &pr { match p.kind.as_str() { "added" => counts.primers_added += 1, "removed" => counts.primers_removed += 1, "changed" => counts.primers_changed += 1, _ => {} } }
    let (la, lb) = (crate::edit::u16_len(sa), crate::edit::u16_len(sb));
    let sequence = SeqDiff {
        length_a: la, length_b: lb, identical: sa == sb, changed: sa != sb, coarse: se.coarse,
        edits: se.edits.iter().take(MAX_EDITS).map(|e| EditOut { at: e.at, del: trunc(&e.del, max_text), ins: trunc(&e.ins, max_text), del_length: crate::edit::u16_len(&e.del), ins_length: crate::edit::u16_len(&e.ins) }).collect(),
        truncated: se.edits.len() > MAX_EDITS,
    };
    let mut lines = Vec::new();
    let u = if a.is_protein() { "aa" } else { "bp" };
    for d in &document {
        lines.push(match d.field.as_str() {
            "circular" => if or_false(&d.to) != Value::Bool(false) { "Made circular".to_string() } else { "Made linear".to_string() },
            "name" => format!("Renamed from {} to {}", show(&d.from), show(&d.to)),
            f => format!("{f} changed from {} to {}", show(&d.from), show(&d.to)),
        });
    }
    if sequence.changed {
        let ins: usize = se.edits.iter().map(|e| crate::edit::u16_len(&e.ins)).sum();
        let del: usize = se.edits.iter().map(|e| crate::edit::u16_len(&e.del)).sum();
        let n = se.edits.len();
        lines.push(format!("Sequence {la} to {lb} {u}: {n}{}, {ins} inserted, {del} removed{}", if n == 1 { " change" } else { " changes" }, if se.coarse { " (the sequences differ too much to line up base by base; shown as one block)" } else { "" }));
    } else { lines.push("The sequence is the same.".to_string()) }
    let mut bits = Vec::new();
    if counts.added > 0 { bits.push(format!("{} added", counts.added)) }
    if counts.removed > 0 { bits.push(format!("{} removed", counts.removed)) }
    if counts.moved > 0 { bits.push(format!("{} moved", counts.moved)) }
    if counts.changed > 0 { bits.push(format!("{} changed", counts.changed)) }
    lines.push(if !bits.is_empty() {
        format!("Annotations: {}{}", bits.join(", "), if counts.unchanged > 0 { format!("; {} unchanged", counts.unchanged) } else { String::new() })
    } else {
        format!("Annotations are the same{}", if counts.shifted > 0 { format!(" ({} moved along with the bases)", counts.shifted) } else { String::new() })
    });
    if counts.primers_added > 0 || counts.primers_removed > 0 || counts.primers_changed > 0 {
        lines.push(format!("Primers: {} added, {} removed, {} changed", counts.primers_added, counts.primers_removed, counts.primers_changed));
    }
    let same = document.is_empty() && !sequence.changed && counts.added == 0 && counts.removed == 0 && counts.moved == 0 && counts.changed == 0
        && counts.primers_added == 0 && counts.primers_removed == 0 && counts.primers_changed == 0;
    DocDiff { same, document, sequence, features: flist, primers: pr.into_iter().filter(|p| p.kind != "unchanged").collect(), counts, lines }
}
