//! Port of `main:app/js/core/cloning.js`: cloning methods built on the assembly engine (`assembly.rs`): what each one needs, what it makes,
//! and what to look out for.
//!
//!   `restriction_clone`      cut a vector and one or more inserts with enzymes and ligate
//!   `golden_gate`            Type IIS assembly of several parts
//!   `overlap_assemble`       homology-based (overlap) assembly
//!   `design_overlap_primers` primers with overlapping tails for such an assembly
//!   `end_clone`              TA or blunt insertion into a vector at a chosen place
//! Every method returns products as a document, its sequence and notes, ready to open as a new sequence.
//!
//! Documents are kept by the caller in a slice; specs and fragments name them by index (see `assembly.rs`).
//! `design_overlap_primers` calls `pcr` (primer penalty, binding sites) and `thermo` (overlap Tm) directly.

use crate::assembly::{self as a, Doc, End, Fragment, FragmentParts, Ring, Segment};
use crate::dna;
use crate::enzymes::{self, Enzyme};
use crate::fidelity;
use crate::gel::js_slice;
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn rc(s: &str) -> String { dna::reverse_complement(s) }
fn len(s: &str) -> i64 { s.len() as i64 }

/// `n.toLocaleString('en-US')` for a whole number: digits in groups of three.
fn group_thousands(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(','); }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

// ── shared pieces ──

/// Product positions where one fragment ends and the next begins (the ring's own start included).
fn junction_positions(product: &Ring) -> Vec<i64> {
    let mut at = 0;
    product.frags.iter().map(|f| { let p = at; at += len(&f.top); p }).collect()
}

/// Which of the enzymes cut within a few bases of each junction of a product (so a joint is a recognisable site).
pub fn sites_at_junctions(product: &Ring, names: &[String]) -> Vec<Vec<String>> {
    let n = len(&product.seq);
    let es: Vec<&Enzyme> = names.iter().filter_map(|x| enzymes::by_name(x)).collect();
    junction_positions(product).into_iter().map(|p| {
        let mut hits: Vec<String> = Vec::new();
        for e in &es {
            for s in enzymes::find_sites(&product.seq, true, e) {
                let (lo, hi) = (s.from, s.from + len(&e.site));
                if [p, p + n].iter().any(|&q| lo < q + 2 && hi > q - 2) || (s.to < s.from && (p < 6 || p > n - 6)) { hits.push(e.name.clone()); }
            }
        }
        let mut seen: Vec<String> = Vec::new();
        for h in hits { if !seen.contains(&h) { seen.push(h); } }
        seen
    }).collect()
}

fn frag_label(f: &Fragment) -> String { format!("{}, {} bp", f.name, group_thousands(len(&f.top))) }

fn describe_end(e: &End) -> String {
    if e.kind == "blunt" { "a blunt end".into() } else { format!("a {}\u{2032} overhang {}", e.kind, e.seq) }
}

fn unique(v: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in v { if !out.contains(&s) { out.push(s); } }
    out
}

// ── restriction cloning ──

/// One side of a restriction clone: the document (an index), its enzymes, which of its pieces to use (the largest vector piece and the
/// smallest insert piece cut at both ends when not given) and an optional name.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Side {
    pub doc: usize,
    #[serde(default)]
    pub enzymes: Vec<String>,
    #[serde(default)]
    pub pick: Option<usize>,
    #[serde(default)]
    pub name: Option<String>,
}

/// `{ vector, insert }` or `{ vector, inserts }`. Several inserts are joined in the order given.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CloneSpec {
    pub vector: Side,
    #[serde(default)]
    pub insert: Option<Side>,
    #[serde(default)]
    pub inserts: Option<Vec<Side>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneProduct {
    pub doc: Doc,
    pub seq: String,
    pub orientation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation_text: Option<String>,
    pub notes: Vec<String>,
    pub ring: Ring,
}

#[derive(Debug, Clone, Serialize)]
pub struct InsertSet { pub fragments: Vec<Fragment>, pub pick: Option<usize> }

/// A fit of two neighbouring pieces: which direction of each (`""` for the vector, which is not turned) makes the joint work.
#[derive(Debug, Clone, Serialize)]
pub struct Fit { pub a: String, pub b: String }

#[derive(Debug, Clone, Serialize)]
pub struct Joint { pub from: usize, pub to: usize, pub label: String, pub ok: bool, pub fits: Vec<Fit>, pub text: String }

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneResult {
    pub vector_fragments: Vec<Fragment>,
    pub insert_fragments: Vec<Fragment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert_sets: Option<Vec<InsertSet>>,
    pub products: Vec<CloneProduct>,
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub junctions: Option<Vec<Joint>>,
    pub unknown: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vector_pick: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert_pick: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_ligation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directional: Option<bool>,
}

fn largest(frags: &[Fragment]) -> usize {
    frags.iter().enumerate().fold(0, |b, (k, f)| if f.top.len() > frags[b].top.len() { k } else { b })
}

/// The default insert: the smallest piece cut at both ends (not a piece running to the end of the molecule).
fn smallest_cut(frags: &[Fragment]) -> usize {
    let both: Vec<usize> = (0..frags.len()).filter(|&k| frags[k].origin.as_ref().is_some_and(|o| matches!(&o.left, Some(Some(_))) && matches!(&o.right, Some(Some(_))))).collect();
    let pool: Vec<usize> = if both.is_empty() { (0..frags.len()).collect() } else { both };
    pool.iter().skip(1).fold(pool[0], |b, &k| if frags[k].top.len() < frags[b].top.len() { k } else { b })
}

/// Cut a vector and an insert (or several, in order) with enzymes and ligate.
pub fn restriction_clone(docs: &[Doc], spec: &CloneSpec) -> Result<CloneResult, String> {
    if spec.inserts.as_ref().is_some_and(|i| i.len() > 1) { return restriction_clone_multi(docs, spec) }
    let insert = match (&spec.insert, &spec.inserts) {
        (None, Some(i)) if i.len() == 1 => i[0].clone(),
        (Some(i), _) => i.clone(),
        _ => return Err("A restriction clone needs an insert.".into()),
    };
    let (vd, id) = (&docs[spec.vector.doc], &docs[insert.doc]);
    let v = a::fragments_from_digest(spec.vector.doc, vd, &spec.vector.enzymes);
    let i = a::fragments_from_digest(insert.doc, id, &insert.enzymes);
    let mut notes: Vec<String> = v.notes.iter().chain(i.notes.iter()).cloned().collect();
    let mut out = CloneResult {
        vector_fragments: v.fragments.clone(), insert_fragments: i.fragments.clone(), insert_sets: None, products: vec![], notes: vec![], junctions: None,
        unknown: v.unknown.iter().chain(i.unknown.iter()).cloned().collect(), vector_pick: None, insert_pick: None, self_ligation: None, directional: None,
    };
    if v.fragments.is_empty() || i.fragments.is_empty() { out.notes = notes; return Ok(out) }
    let pick_v = spec.vector.pick.unwrap_or_else(|| largest(&v.fragments));
    let pick_i = insert.pick.unwrap_or_else(|| smallest_cut(&i.fragments));
    out.vector_pick = Some(pick_v);
    out.insert_pick = Some(pick_i);
    let (vf, inf) = (v.fragments.get(pick_v).ok_or("The chosen vector piece does not exist.")?, i.fragments.get(pick_i).ok_or("The chosen insert piece does not exist.")?);
    let names = unique(spec.vector.enzymes.iter().chain(insert.enzymes.iter()).cloned());
    let rings = a::assemble_circular(&[vf.clone(), inf.clone()], &a::RingOpts::default());
    // the same ends on both sides of the vector let it close on itself without the insert
    let self_ligation = a::can_join(vf, vf);
    out.self_ligation = Some(self_ligation);
    out.directional = Some(rings.len() == 1);
    for p in &rings {
        let flipped = p.order[1].flipped;
        let sites = sites_at_junctions(p, &names);
        let mut product_notes = Vec::new();
        // sites[0] is where the ring starts (the insert -> vector joint) and sites[1] where the insert begins (vector -> insert)
        for k in [1usize, 0] {
            let hits = &sites[k];
            product_notes.push(format!("{}: {}", if k == 1 { "Joint 1 (vector \u{2192} insert)" } else { "Joint 2 (insert \u{2192} vector)" },
                if hits.is_empty() { "no site made again, so this joint is not cut by these enzymes".to_string() } else { format!("{} site made again", hits.join(", ")) }));
        }
        let name = format!("{} + {}{}", vd.name, id.name, if flipped { " (insert reversed)" } else { "" });
        out.products.push(CloneProduct { doc: a::build_doc(p, Some(&name), docs), seq: p.seq.clone(), orientation: if flipped { "reverse" } else { "forward" }.into(), orientation_text: None, notes: product_notes, ring: p.clone() });
    }
    if rings.is_empty() {
        notes.push(format!("These two pieces cannot be joined: their ends do not match. {} ends with {} and {}; {} has {} and {}.",
            frag_label(vf), describe_end(&a::end_info(vf, true)), describe_end(&a::end_info(vf, false)), frag_label(inf), describe_end(&a::end_info(inf, true)), describe_end(&a::end_info(inf, false))));
    }
    if self_ligation && !rings.is_empty() { notes.push("The vector's two ends match each other, so it can close up again without the insert. Dephosphorylating the vector (phosphatase) before ligation reduces this.".into()); }
    if rings.len() > 1 { notes.push("The insert can go in either direction (both ends match the vector the same way), so expect both products.".into()); }
    else if rings.len() == 1 && !self_ligation { notes.push("Only one orientation fits, so the insert goes in one direction.".into()); }
    out.notes = notes;
    Ok(out)
}

/// Several inserts, joined vector -> insert 1 -> insert 2 -> ... -> vector. Each insert is cut with its own enzymes and may go in either
/// direction; only the orders of ends that really match make a ring.
fn restriction_clone_multi(docs: &[Doc], spec: &CloneSpec) -> Result<CloneResult, String> {
    let inserts = spec.inserts.as_ref().unwrap();
    let n_ins = inserts.len();
    let vd = &docs[spec.vector.doc];
    let v = a::fragments_from_digest(spec.vector.doc, vd, &spec.vector.enzymes);
    let sets: Vec<a::DigestPieces> = inserts.iter().map(|x| a::fragments_from_digest(x.doc, &docs[x.doc], &x.enzymes)).collect();
    let mut notes: Vec<String> = v.notes.clone();
    for x in &sets { notes.extend(x.notes.iter().cloned()); }
    let mut unknown = v.unknown.clone();
    for x in &sets { unknown.extend(x.unknown.iter().cloned()); }
    let mut out = CloneResult {
        vector_fragments: v.fragments.clone(), insert_fragments: sets[0].fragments.clone(), insert_sets: Some(sets.iter().map(|x| InsertSet { fragments: x.fragments.clone(), pick: None }).collect()),
        products: vec![], notes: vec![], junctions: Some(vec![]), unknown, vector_pick: None, insert_pick: None, self_ligation: None, directional: None,
    };
    if v.fragments.is_empty() || sets.iter().any(|x| x.fragments.is_empty()) { out.notes = notes; return Ok(out) }
    let pick_v = spec.vector.pick.unwrap_or_else(|| largest(&v.fragments));
    out.vector_pick = Some(pick_v);
    let mut chosen: Vec<Fragment> = Vec::new();
    for (k, x) in sets.iter().enumerate() {
        let pick = inserts[k].pick.unwrap_or_else(|| smallest_cut(&x.fragments));
        out.insert_sets.as_mut().unwrap()[k].pick = Some(pick);
        chosen.push(x.fragments.get(pick).ok_or("The chosen insert piece does not exist.")?.clone());
    }
    out.insert_pick = out.insert_sets.as_ref().unwrap()[0].pick;
    let vf = v.fragments.get(pick_v).ok_or("The chosen vector piece does not exist.")?.clone();
    let names = unique(spec.vector.enzymes.iter().cloned().chain(inserts.iter().flat_map(|x| x.enzymes.iter().cloned())));
    let mut parts = vec![vf.clone()];                                   // parts[0] is the vector, parts[k + 1] insert k
    parts.extend(chosen.iter().cloned());
    let pname = |i: usize| if i == 0 { "Vector".to_string() } else { format!("Insert {}", i) };
    // which direction pairs fit at each joint, for the report (a joint is part i -> part i + 1, the last one back to the vector)
    let orient = |f: &Fragment| vec![("forward", f.clone()), ("reversed", a::flip(f))];
    let total = parts.len();
    let mut joints: Vec<Joint> = Vec::new();
    for i in 0..total {
        let j = (i + 1) % total;
        let a0: Vec<(&str, Fragment)> = if i == 0 { vec![("", parts[0].clone())] } else { orient(&parts[i]) };
        let b0: Vec<(&str, Fragment)> = if j == 0 { vec![("", parts[0].clone())] } else { orient(&parts[j]) };
        let mut fits: Vec<Fit> = Vec::new();
        for (la, fa) in &a0 { for (lb, fb) in &b0 { if a::can_join(fa, fb) { fits.push(Fit { a: la.to_string(), b: lb.to_string() }); } } }
        let label = format!("{} \u{2192} {}", pname(i), pname(j));
        let text = if fits.is_empty() {
            format!("does not fit in any direction ({} can end with {}, {} can start with {})", pname(i),
                unique(a0.iter().map(|(_, f)| describe_end(&a::end_info(f, false)))).join(" or "), pname(j), unique(b0.iter().map(|(_, f)| describe_end(&a::end_info(f, true)))).join(" or "))
        } else {
            let bits: Vec<String> = fits.iter().map(|f| {
                let pieces: Vec<String> = [if f.a.is_empty() { None } else { Some(format!("{} {}", pname(i), f.a)) }, if f.b.is_empty() { None } else { Some(format!("{} {}", pname(j), f.b)) }].into_iter().flatten().collect();
                if pieces.is_empty() { "as they are".to_string() } else { pieces.join(" and ") }
            }).collect();
            format!("fits when {}", bits.join(", or "))
        };
        joints.push(Joint { from: i, to: j, label, ok: !fits.is_empty(), fits, text });
    }
    // every ring in the order given: each insert forward or reversed
    let mut rings: Vec<Ring> = Vec::new();
    for mask in 0..(1usize << n_ins) {
        let mut path: Vec<(usize, bool, Fragment)> = vec![(0, false, vf.clone())];
        let mut ok = true;
        let mut k = 0;
        while k < n_ins && ok {
            let flipped = mask & (1 << k) != 0;
            let cand = if flipped { a::flip(&chosen[k]) } else { chosen[k].clone() };
            if !a::can_join(&path[path.len() - 1].2, &cand) { ok = false; } else { path.push((k + 1, flipped, cand)); }
            k += 1;
        }
        if !ok || !a::can_join(&path[path.len() - 1].2, &vf) { continue }
        let junctions = path.iter().enumerate().map(|(i, p)| { let e = a::end_info(&p.2, false); a::Junction { from: p.0, to: path[(i + 1) % path.len()].0, kind: e.kind, overhang: e.seq } }).collect();
        rings.push(Ring { order: path.iter().map(|x| a::Placed { index: x.0, flipped: x.1 }).collect(), frags: path.iter().map(|x| x.2.clone()).collect(), seq: path.iter().map(|x| x.2.top.as_str()).collect::<Vec<_>>().join(""), junctions });
    }
    let self_ligation = a::can_join(&vf, &vf);
    out.self_ligation = Some(self_ligation);
    out.directional = Some(rings.len() == 1);
    let name_of = |x: &Side| x.name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| docs[x.doc].name.clone());
    for p in &rings {
        let sites = sites_at_junctions(p, &names);
        // sites[k] is the joint where piece k begins, so joint k (piece k -> k + 1) is read from sites[k + 1]
        let product_notes: Vec<String> = joints.iter().enumerate().map(|(k, j)| {
            let hits = &sites[(k + 1) % sites.len()];
            format!("Joint {} ({}): {}", k + 1, j.label, if hits.is_empty() { "no site made again, so this joint is not cut by these enzymes".to_string() } else { format!("{} site made again", hits.join(", ")) })
        }).collect();
        let dirs: Vec<String> = p.order.iter().skip(1).map(|o| format!("{} {}", o.index, if o.flipped { "reversed" } else { "forward" })).collect();
        let suffix = if p.order.iter().any(|o| o.flipped) { format!(" ({})", p.order.iter().skip(1).map(|o| format!("{}{}", o.index, if o.flipped { "R" } else { "F" })).collect::<Vec<_>>().join(" ")) } else { String::new() };
        let name = format!("{} + {}{}", name_of(&spec.vector), inserts.iter().map(&name_of).collect::<Vec<_>>().join(" + "), suffix);
        out.products.push(CloneProduct { doc: a::build_doc(p, Some(&name), docs), seq: p.seq.clone(), orientation: String::new(), orientation_text: Some(format!("inserts {}", dirs.join(", "))), notes: product_notes, ring: p.clone() });
    }
    if rings.is_empty() {
        let bad: Vec<(usize, &Joint)> = joints.iter().enumerate().filter(|(_, j)| !j.ok).collect();
        if !bad.is_empty() {
            notes.push(format!("These pieces cannot be joined in this order: {}. Change the order, the enzymes or the pieces used.",
                bad.iter().map(|(k, j)| format!("joint {} ({}) {}", k + 1, j.label, j.text)).collect::<Vec<_>>().join("; ")));
        } else {
            notes.push("Every joint fits on its own, but no choice of directions closes the whole ring: the directions needed at neighbouring joints contradict each other. Try a different order or other enzymes.".into());
        }
    } else {
        if self_ligation { notes.push("The vector's two ends match each other, so it can close up again without the inserts. Dephosphorylating the vector (phosphatase) before ligation reduces this.".into()); }
        if rings.len() > 1 { notes.push(format!("{} products are possible because some inserts can go in more than one direction; the directions are listed on each.", rings.len())); }
        else { notes.push("Only one combination of directions fits, so every insert goes in one way.".into()); }
    }
    out.junctions = Some(joints);
    out.notes = notes;
    Ok(out)
}

// ── Golden Gate ──

/// The set of bases an IUPAC code stands for in the `RegExp` that `hasSite` builds (a code outside the table is dropped from the pattern).
fn code_set(c: u8) -> Option<&'static [u8]> {
    Some(match c {
        b'A' => b"A", b'C' => b"C", b'G' => b"G", b'T' => b"T", b'R' => b"AG", b'Y' => b"CT", b'S' => b"CG", b'W' => b"AT", b'K' => b"GT", b'M' => b"AC",
        b'B' => b"CGT", b'D' => b"AGT", b'H' => b"ACT", b'V' => b"ACG", b'N' => b"ACGT", _ => return None,
    })
}

fn has_in(seq: &str, pattern: &[&'static [u8]]) -> bool {
    let s = seq.as_bytes();
    if pattern.is_empty() { return true }
    if s.len() < pattern.len() { return false }
    (0..=s.len() - pattern.len()).any(|i| pattern.iter().enumerate().all(|(k, set)| set.contains(&s[i + k])))
}

/// Does the fragment still hold a recognition site of the enzyme on either strand?
pub fn has_site(f: &Fragment, e: &Enzyme) -> bool {
    let pattern: Vec<&'static [u8]> = e.site.bytes().filter_map(code_set).collect();
    has_in(&f.top, &pattern) || has_in(&rc(&f.top), &pattern)
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GgPartSpec {
    pub doc: usize,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub pick: Option<usize>,
    #[serde(default)]
    pub enzyme: Option<String>,
}

/// `{ enzyme, parts }`. The first part is the destination vector. Each part is cut with the enzyme and the piece that has lost every
/// recognition site is kept (that is how a Golden Gate part is released).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GgSpec { pub enzyme: String, pub parts: Vec<GgPartSpec> }

#[derive(Debug, Clone, Serialize)]
pub struct GgPart {
    pub name: String,
    pub fragments: Vec<Fragment>,
    pub candidates: Vec<usize>,
    pub pick: Option<usize>,
    pub problem: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enzyme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sites: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GgEnd { pub part: usize, pub side: &'static str, pub kind: String, pub seq: String, pub partners: Vec<String>, pub palindromic: bool }

#[derive(Debug, Clone, Serialize)]
pub struct GgProduct { pub doc: Doc, pub seq: String, pub order: Vec<a::Placed>, pub ring: Ring }

#[derive(Debug, Clone, Serialize)]
pub struct GgResult {
    pub parts: Vec<GgPart>,
    pub products: Vec<GgProduct>,
    pub ends: Vec<GgEnd>,
    pub notes: Vec<String>,
    pub errors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fidelity: Option<fidelity::SetFidelity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen: Option<Vec<Fragment>>,
}

/// Type IIS assembly of several parts. An enzyme that is not in the list, or not Type IIS, is reported in `errors`.
pub fn golden_gate(docs: &[Doc], spec: &GgSpec) -> Result<GgResult, String> {
    let mut out = GgResult { parts: vec![], products: vec![], ends: vec![], notes: vec![], errors: vec![], fidelity: None, chosen: None };
    let Some(e) = enzymes::by_name(&spec.enzyme) else { out.errors.push(format!("{} is not an enzyme in the list.", spec.enzyme)); return Ok(out) };
    if !enzymes::is_type_iis(e) {
        out.errors.push(format!("{} is not a Type IIS enzyme (it cuts inside its own site), so it cannot be used for Golden Gate. Use one such as BsaI, BsmBI, BbsI or SapI.", spec.enzyme));
        return Ok(out);
    }
    let mut chosen: Vec<Fragment> = Vec::new();
    for p in &spec.parts {
        let doc = &docs[p.doc];
        // a part may name its own enzyme (for example a vector cut with a different one from the parts); otherwise the shared one is used
        let pname = p.enzyme.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| spec.enzyme.clone());
        let part_name = p.name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| doc.name.clone());
        let ep = enzymes::by_name(&pname);
        let blank = |problem: String| GgPart { name: part_name.clone(), fragments: vec![], candidates: vec![], pick: None, problem, enzyme: None, sites: None };
        match ep {
            Some(ep) if !enzymes::is_type_iis(ep) => { let msg = format!("{pname} is not a Type IIS enzyme, so it cannot be used for Golden Gate."); out.errors.push(msg.clone()); out.parts.push(blank(msg)); continue }
            None => { let msg = format!("{pname} is not an enzyme in the list."); out.errors.push(msg.clone()); out.parts.push(blank(msg)); continue }
            _ => {}
        }
        let ep = ep.unwrap();
        let r = a::fragments_from_digest(p.doc, doc, std::slice::from_ref(&pname));
        let mut info = GgPart { name: part_name.clone(), fragments: r.fragments.clone(), candidates: vec![], pick: None, problem: String::new(), enzyme: Some(pname.clone()), sites: None };
        for (k, f) in r.fragments.iter().enumerate() { if !has_site(f, ep) { info.candidates.push(k); } }
        let sites = enzymes::find_sites(&doc.seq, doc.circular, ep).len();
        info.sites = Some(sites);
        if sites == 0 { info.problem = format!("{pname} does not cut {}.", info.name); }
        else if info.candidates.is_empty() { info.problem = format!("Every piece of {} still carries a {pname} site, so none can be used.", info.name); }
        else if let Some(k) = p.pick { info.pick = Some(k); }
        else {
            info.pick = Some(if info.candidates.len() == 1 { info.candidates[0] } else {
                info.candidates.iter().skip(1).fold(info.candidates[0], |b, &k| if r.fragments[k].top.len() > r.fragments[b].top.len() { k } else { b })
            });
        }
        if info.candidates.len() > 1 && p.pick.is_none() { out.notes.push(format!("{} gives {} pieces without a site; the largest is used. Choose another if that is wrong.", info.name, info.candidates.len())); }
        if !info.problem.is_empty() { out.errors.push(info.problem.clone()); }
        else { chosen.push(r.fragments.get(info.pick.unwrap()).ok_or("The chosen piece does not exist.")?.clone()); }
        out.parts.push(info);
    }
    if !out.errors.is_empty() || chosen.len() < 2 { return Ok(out) }
    // the ends of every chosen piece, and which other ends they can join
    for (i, f) in chosen.iter().enumerate() {
        for side in ["left", "right"] {
            let end = a::end_info(f, side == "left");
            let mut partners: Vec<String> = Vec::new();
            for (j, g) in chosen.iter().enumerate() {
                for flip in [false, true] {
                    let h = if flip { a::flip(g) } else { g.clone() };
                    let suffix = if flip { " (turned round)" } else { "" };
                    if side == "right" && !(i == j && !flip) && a::can_join(f, &h) { partners.push(format!("{}{}", j + 1, suffix)); }
                    if side == "left" && !(i == j && !flip) && a::can_join(&h, f) { partners.push(format!("{}{}", j + 1, suffix)); }
                }
            }
            let palindromic = end.kind != "blunt" && end.seq == rc(&end.seq);
            out.ends.push(GgEnd { part: i, side, kind: end.kind, seq: end.seq, partners, palindromic });
        }
    }
    let mut notes: Vec<String> = Vec::new();
    for x in &out.ends {
        if x.kind == "blunt" { notes.push(format!("Part {} has a blunt {} end, which cannot be joined by an overhang.", x.part + 1, x.side)); }
        else if x.partners.is_empty() { notes.push(format!("Part {}'s {} overhang ({}) matches no other part, so no complete assembly can form.", x.part + 1, x.side, x.seq)); }
        if x.palindromic { notes.push(format!("Part {}'s {} overhang ({}) reads the same on both strands, so it can join to itself.", x.part + 1, x.side, x.seq)); }
    }
    out.notes.extend(notes);
    // the same overhang at two different joints makes the order ambiguous
    let mut seen: Vec<(String, usize)> = Vec::new();
    for x in out.ends.iter().filter(|y| y.kind != "blunt") {
        let key = if x.side == "left" { x.seq.clone() } else { rc(&x.seq) };
        match seen.iter_mut().find(|(k, _)| *k == key) { Some(s) => s.1 += 1, None => seen.push((key, 1)) }
    }
    for (k, c) in &seen { if *c > 2 { out.notes.push(format!("The overhang {k} is used at more than one joint, so the parts can join in more than one order.")); } }
    // how well the overhangs keep each part to its own neighbour (an estimate unless measured data has been entered); the ligation counts
    // measured with this very enzyme are used when there are some for it
    let lefts: Vec<String> = out.ends.iter().filter(|x| x.side == "left" && x.kind != "blunt" && x.seq.len() == 4).map(|x| x.seq.clone()).collect();
    if lefts.len() == chosen.len() { out.fidelity = Some(fidelity::set_fidelity(&lefts, &fidelity::Opts { data: None, enzyme: Some(&spec.enzyme) })); }
    let rings = a::assemble_circular(&chosen, &a::RingOpts::default());
    for p in &rings {
        let name = format!("Golden Gate assembly{}", if rings.len() > 1 { format!(" {}", out.products.len() + 1) } else { String::new() });
        out.products.push(GgProduct { doc: a::build_doc(p, Some(&name), docs), seq: p.seq.clone(), order: p.order.clone(), ring: p.clone() });
    }
    if rings.is_empty() && out.notes.is_empty() { out.notes.push("No complete assembly forms from these parts.".into()); }
    if rings.len() > 1 { out.notes.push(format!("{} different assemblies are possible, so the overhangs are not unique to one order.", rings.len())); }
    out.chosen = Some(chosen);
    Ok(out)
}

// ── homology (overlap) assembly ──

/// The longest stretch (at least `min`) at the end of `a` that is also the start of `b`; 0 when there is none.
pub fn overlap_length(a: &str, b: &str, min: i64) -> i64 {
    let max = a.len().min(b.len()) as i64;
    let mut k = max;
    while k >= min {
        if a.ends_with(js_slice(b, 0, k)) { return k }
        k -= 1;
    }
    0
}

/// Keeps bases `left..(length - right)` of a fragment's top strand, with the pieces that say where they came from.
pub fn trim_fragment(f: &Fragment, left: i64, right: i64) -> Fragment {
    let mut segs: Vec<Segment> = Vec::new();
    let mut at = 0i64;
    let (lo, hi) = (left, len(&f.top) - right);
    for s in &f.segments {
        let l = s.to - s.from;
        let (x0, x1) = (lo.max(at), hi.min(at + l));
        if x1 > x0 {
            let (x, y) = (x0 - at, x1 - at);
            segs.push(if s.reversed { Segment { from: s.to - y, to: s.to - x, ..s.clone() } } else { Segment { from: s.from + x, to: s.from + y, ..s.clone() } });
        }
        at += l;
    }
    let top = js_slice(&f.top, lo, hi).to_string();
    a::make_fragment(FragmentParts { name: Some(f.name.clone()), bot: dna::complement(&top), top, top_from: 0, bot_from: 0, segments: Some(segs.clone()), bot_segments: Some(segs), origin: f.origin.clone() })
}

/// Options for [`overlap_assemble`]: the shortest shared stretch (15), the most rings (100) and the search budget (200000 steps).
#[derive(Debug, Clone, Copy)]
pub struct OverlapOpts { pub min_overlap: i64, pub limit: usize, pub budget: usize }
impl Default for OverlapOpts { fn default() -> Self { OverlapOpts { min_overlap: 15, limit: 100, budget: 200000 } } }

#[derive(Debug, Clone, Serialize)]
pub struct OverlapRing { pub order: Vec<a::Placed>, pub frags: Vec<Fragment>, pub seq: String, pub overlaps: Vec<i64> }

/// Homology assembly of blunt fragments (`assembly::blunt_fragment`): rings in which neighbouring pieces share at least `min_overlap`
/// bases, each piece used once in either direction, with the overlaps removed once.
pub fn overlap_assemble(frags: &[Fragment], opts: &OverlapOpts) -> Vec<OverlapRing> {
    let n = frags.len();
    if n == 0 { return vec![] }
    struct St<'a> { frags: &'a [Fragment], o: &'a OverlapOpts, used: Vec<bool>, path: Vec<(usize, bool, Fragment)>, out: Vec<OverlapRing>, steps: usize }
    fn dfs(s: &mut St, count: usize) {
        if s.out.len() >= s.o.limit { return }
        s.steps += 1;
        if s.steps > s.o.budget { return }
        let n = s.frags.len();
        let last = s.path[s.path.len() - 1].2.clone();
        if count == n {
            let close = overlap_length(&last.top, &s.frags[0].top, s.o.min_overlap);
            if close == 0 || (n == 1 && close >= len(&last.top)) { return }      // one piece cannot close on itself by its whole length
            // each joint's overlap is counted once: trim it from the start of the piece that follows
            let trimmed: Vec<Fragment> = s.path.iter().enumerate().map(|(k, p)| {
                let ov = if k == 0 { 0 } else { overlap_length(&s.path[k - 1].2.top, &p.2.top, s.o.min_overlap) };
                trim_fragment(&p.2, ov, if k == s.path.len() - 1 { close } else { 0 })
            }).collect();
            let overlaps: Vec<i64> = s.path.iter().enumerate().map(|(k, p)| { let nx = &s.path[(k + 1) % s.path.len()]; overlap_length(&p.2.top, &nx.2.top, s.o.min_overlap) }).collect();
            s.out.push(OverlapRing { order: s.path.iter().map(|p| a::Placed { index: p.0, flipped: p.1 }).collect(), seq: trimmed.iter().map(|t| t.top.as_str()).collect::<Vec<_>>().join(""), frags: trimmed, overlaps });
            return;
        }
        for i in 1..n {
            if s.used[i] { continue }
            for flipped in [false, true] {
                let cand = if flipped { a::flip(&s.frags[i]) } else { s.frags[i].clone() };
                if overlap_length(&last.top, &cand.top, s.o.min_overlap) == 0 { continue }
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
    let mut st = St { frags, o: opts, used, path: vec![(0, false, frags[0].clone())], out: Vec::new(), steps: 0 };
    dfs(&mut st, 1);
    st.out
}

/// One piece of an overlap assembly, in ring order: a region of a document (turned round if `flip`) that is either amplified (`"pcr"`)
/// or used as it is (`"fixed"`).
#[derive(Debug, Clone, Deserialize)]
pub struct OverlapPiece {
    pub doc: usize,
    pub from: i64,
    pub to: i64,
    #[serde(default)]
    pub flip: bool,
    pub mode: String,
    #[serde(default)]
    pub name: Option<String>,
}

/// Options for [`design_overlap_primers`]: total bases shared at each joint (30), target melting temperature (60), primer length range
/// (18 to 30) and the reaction conditions (passed on to the melting-temperature calculation).
#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PrimerOpts { pub overlap: i64, pub target_tm: f64, pub min_len: i64, pub max_len: i64, pub conditions: Option<Value> }
impl Default for PrimerOpts { fn default() -> Self { PrimerOpts { overlap: 30, target_tm: 60.0, min_len: 18, max_len: 30, conditions: None } } }

#[derive(Debug, Clone, Serialize)]
pub struct Primer { pub name: String, pub tail: String, pub binding: String, pub seq: String, pub tm: f64, pub notes: Vec<String> }

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrimedPiece {
    pub name: String,
    pub mode: String,
    pub length: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fwd: Option<Primer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rev: Option<Primer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_length: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverlapJunction { pub between: [usize; 2], pub overlap: String, pub tm: f64, pub note: String }

#[derive(Debug, Clone, Serialize)]
pub struct OverlapPrimers { pub pieces: Vec<PrimedPiece>, pub junctions: Vec<OverlapJunction>, pub notes: Vec<String> }

/// Primers with overlapping tails for an overlap assembly. Each piece's sequence is the region of its document (turned round if `flip`).
pub fn design_overlap_primers(docs: &[Doc], pieces: &[OverlapPiece], opts: &PrimerOpts) -> OverlapPrimers {
    let o = opts;
    let n = pieces.len();
    let s: Vec<String> = pieces.iter().map(|p| {
        let d = &docs[p.doc];
        let n = len(&d.seq);
        let seq = if p.from == p.to && d.circular { format!("{}{}", js_slice(&d.seq, p.from, n), js_slice(&d.seq, 0, p.from)) }
            else if p.from > p.to { format!("{}{}", js_slice(&d.seq, p.from, n), js_slice(&d.seq, 0, p.to)) }
            else { js_slice(&d.seq, p.from, p.to).to_string() };
        if p.flip { rc(&seq) } else { seq }
    }).collect();
    let half = o.overlap.div_euclid(2);
    let mut out = OverlapPrimers { pieces: vec![], junctions: vec![], notes: vec![] };
    // how many bases a primer on each side of a piece must borrow from its neighbour
    let borrow = |me: &OverlapPiece, other: &OverlapPiece| if me.mode == "pcr" { if other.mode == "pcr" { half } else { o.overlap } } else { 0 };
    struct Best { binding: String, pen: f64, notes: Vec<String>, tm: f64 }
    let bind_best = |doc: usize, seq: &str, start: bool| -> Option<Best> {
        let mut best: Option<Best> = None;
        let mut l = o.min_len;
        while l <= o.max_len.min(len(seq)) {
            let b = if start { js_slice(seq, 0, l).to_string() } else { rc(js_slice(seq, len(seq) - l, len(seq))) };
            l += 1;
            if b.bytes().any(|c| !matches!(c, b'A' | b'C' | b'G' | b'T')) { continue }
            let d = &docs[doc];
            let sites = crate::pcr::binding_sites(&d.seq, d.circular, &b, &crate::pcr::SiteOpts { min_exact: Some(b.len().min(14)), ..Default::default() }).len();
            let sc = crate::pcr::primer_penalty(&b, &crate::pcr::PenaltyOpts { target_tm: o.target_tm, conditions: o.conditions.as_ref().unwrap_or(&Value::Null) }, sites);
            if best.as_ref().is_none_or(|x| sc.pen < x.pen) { best = Some(Best { binding: b, pen: sc.pen, notes: sc.notes, tm: sc.info.tm }); }
        }
        best
    };
    for (i, p) in pieces.iter().enumerate() {
        let prev = &pieces[(i + n - 1) % n];
        let next = &pieces[(i + 1) % n];
        let mut info = PrimedPiece { name: p.name.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| docs[p.doc].name.clone()), mode: p.mode.clone(), length: len(&s[i]), fwd: None, rev: None, product_length: None };
        if p.mode == "pcr" {
            let (left, right) = (borrow(p, prev), borrow(p, next));
            let (prev_seq, next_seq) = (&s[(i + n - 1) % n], &s[(i + 1) % n]);
            let (f, r) = (bind_best(p.doc, &s[i], true), bind_best(p.doc, &s[i], false));
            match (f, r) {
                (Some(f), Some(r)) => {
                    let ftail = js_slice(prev_seq, 0i64.max(len(prev_seq) - left), len(prev_seq)).to_string();
                    let rtail = rc(js_slice(next_seq, 0, right));
                    info.fwd = Some(Primer { name: format!("{}_F", info.name), tail: ftail.clone(), binding: f.binding.clone(), seq: format!("{ftail}{}", f.binding), tm: f.tm, notes: f.notes });
                    info.rev = Some(Primer { name: format!("{}_R", info.name), tail: rtail.clone(), binding: r.binding.clone(), seq: format!("{rtail}{}", r.binding), tm: r.tm, notes: r.notes });
                    info.product_length = Some(left + len(&s[i]) + right);
                }
                _ => out.notes.push(format!("{}: no primer with a usable melting temperature could be made from the piece's ends.", info.name)),
            }
        }
        out.pieces.push(info);
    }
    // What each joint shares. Two PCR pieces each carry half of it; next to a piece that is already cut to length, the PCR piece carries
    // all of it, taken from that neighbour's end.
    let l = o.overlap;
    for i in 0..n {
        let (pa, pb, next) = (&pieces[i], &pieces[(i + 1) % n], (i + 1) % n);
        let (overlap, note);
        if pa.mode == "pcr" && pb.mode == "pcr" { overlap = format!("{}{}", js_slice(&s[i], len(&s[i]) - half, len(&s[i])), js_slice(&s[next], 0, l - half)); note = String::new(); }
        else if pa.mode == "fixed" && pb.mode == "pcr" { overlap = js_slice(&s[i], len(&s[i]) - l, len(&s[i])).to_string(); note = String::new(); }
        else if pa.mode == "pcr" && pb.mode == "fixed" { overlap = js_slice(&s[next], 0, l).to_string(); note = String::new(); }
        else {
            let k = overlap_length(&s[i], &s[next], 10);
            overlap = if k != 0 { js_slice(&s[i], len(&s[i]) - k, len(&s[i])).to_string() } else { String::new() };
            note = if k != 0 { "these two pieces already overlap" } else { "these two pieces do not overlap and are not amplified, so they cannot join" }.to_string();
            if k == 0 { out.notes.push(format!("Pieces {} and {} do not overlap and neither is amplified, so no primers can create the overlap.", i + 1, next + 1)); }
        }
        let tm = if overlap.is_empty() { f64::NAN } else { crate::thermo::tm_overlap(&overlap, o.conditions.as_ref().unwrap_or(&Value::Null)).tm };
        out.junctions.push(OverlapJunction { between: [i, next], overlap, tm, note });
    }
    out
}

// ── TA and blunt insertion ──

/// `{ vector: { doc, from, to }, insert: { doc }, mode }`. The vector is opened by removing bases `from..to` (nothing, when `from == to`).
/// For `"ta"` (the default) the vector ends carry a single 3' T and the insert a single 3' A (as a Taq product does); for `"blunt"` neither
/// has an overhang.
#[derive(Debug, Clone, Deserialize)]
pub struct EndSpec { pub vector: OpenVector, pub insert: Whole, #[serde(default)] pub mode: Option<String> }
#[derive(Debug, Clone, Deserialize)]
pub struct OpenVector { pub doc: usize, pub from: i64, pub to: i64 }
#[derive(Debug, Clone, Deserialize)]
pub struct Whole { pub doc: usize }

#[derive(Debug, Clone, Serialize)]
pub struct EndProduct { pub doc: Doc, pub seq: String, pub orientation: String, pub ring: Ring }

#[derive(Debug, Clone, Serialize)]
pub struct EndResult { pub products: Vec<EndProduct>, pub notes: Vec<String>, pub vector: Fragment, pub insert: Fragment }

/// TA or blunt insertion into a vector at a chosen place; both directions.
pub fn end_clone(docs: &[Doc], spec: &EndSpec) -> EndResult {
    let v = &docs[spec.vector.doc];
    let n = len(&v.seq);
    let (from, to) = (spec.vector.from, spec.vector.to);
    let removed = if to >= from { to - from } else { to + n - from };
    let arm_len = n - removed;
    let arm_start = to % n;
    let doubled = format!("{}{}", v.seq, v.seq);
    let arm = js_slice(&doubled, arm_start, arm_start + arm_len).to_string();
    let mut segs: Vec<Segment> = Vec::new();
    let (mut at, mut left) = (arm_start, arm_len);
    while left > 0 { let chunk = left.min(n - at); segs.push(Segment { doc: Some(spec.vector.doc), from: at, to: at + chunk, reversed: false }); left -= chunk; at = 0; }
    let filler = Segment { doc: None, from: 0, to: 1, reversed: false };
    let ta = spec.mode.as_deref() != Some("blunt");
    let vector = if ta {
        a::make_fragment(FragmentParts { name: Some(v.name.clone()), top: format!("{arm}T"), bot: format!("T{}", dna::complement(&arm)), top_from: 1, bot_from: 0,
            segments: Some(segs.iter().cloned().chain([filler.clone()]).collect()), bot_segments: Some([filler.clone()].into_iter().chain(segs.iter().cloned()).collect()), origin: None })
    } else {
        a::make_fragment(FragmentParts { name: Some(v.name.clone()), bot: dna::complement(&arm), top: arm, top_from: 0, bot_from: 0, bot_segments: Some(segs.clone()), segments: Some(segs), origin: None })
    };
    let ins = &docs[spec.insert.doc];
    let isegs = vec![Segment { doc: Some(spec.insert.doc), from: 0, to: len(&ins.seq), reversed: false }];
    let insert = if ta {
        a::make_fragment(FragmentParts { name: Some(ins.name.clone()), top: format!("{}A", ins.seq), bot: format!("A{}", dna::complement(&ins.seq)), top_from: 1, bot_from: 0,
            segments: Some(isegs.iter().cloned().chain([filler.clone()]).collect()), bot_segments: Some([filler.clone()].into_iter().chain(isegs.iter().cloned()).collect()), origin: None })
    } else {
        a::make_fragment(FragmentParts { name: Some(ins.name.clone()), top: ins.seq.clone(), bot: dna::complement(&ins.seq), top_from: 0, bot_from: 0, bot_segments: Some(isegs.clone()), segments: Some(isegs), origin: None })
    };
    let rings = a::assemble_circular(&[vector.clone(), insert.clone()], &a::RingOpts::default());
    let mut notes = Vec::new();
    if ta { notes.push("TA cloning needs the insert to have a single 3\u{2032} A on each end, which Taq-type polymerases add and proofreading polymerases do not. The vector must carry single 3\u{2032} T ends at the chosen place.".to_string()); }
    notes.push("Both directions are possible, so expect a mixture and check the orientation.".into());
    let products = rings.iter().map(|p| {
        let flipped = p.order[1].flipped;
        let name = format!("{} + {}{}", v.name, ins.name, if flipped { " (insert reversed)" } else { "" });
        EndProduct { doc: a::build_doc(p, Some(&name), docs), seq: p.seq.clone(), orientation: if flipped { "reverse" } else { "forward" }.into(), ring: p.clone() }
    }).collect();
    EndResult { products, notes, vector, insert }
}

// ── making an insert from a coding sequence ──

const CLAMP: &str = "TCA";

fn site_count(seq: &str, e: &Enzyme) -> usize { enzymes::find_sites(seq, false, e).len() }

/// A made insert and what to watch for in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MadeInsert { pub dna: String, pub warnings: Vec<String> }

/// What `golden_gate_part` takes: the enzyme, the coding sequence, the overhangs on each side (top-strand letters, each as long as the
/// enzyme's overhang) and the clamp bases in front (default `TCA`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PartSpec { pub enzyme: String, pub cds: String, #[serde(default)] pub left: Option<String>, #[serde(default)] pub right: Option<String>, #[serde(default)] pub clamp: Option<String> }

/// Wraps `cds` so that cutting with a Type IIS enzyme releases it with the overhangs `left` and `right`. Fails with a message that says
/// what to fix.
pub fn golden_gate_part(spec: &PartSpec) -> Result<MadeInsert, String> {
    let e = enzymes::by_name(&spec.enzyme).ok_or_else(|| format!("{} is not an enzyme in the list.", spec.enzyme))?;
    if !enzymes::is_type_iis(e) { return Err(format!("{} is not a Type IIS enzyme, so it cannot be used for Golden Gate.", spec.enzyme)) }
    let ov = enzymes::overhang_of(e).abs();
    let spacer = e.top - len(&e.site);
    if !(spacer >= 0) || ov == 0 { return Err(format!("{} does not cut downstream of its site with an overhang, so it cannot be used to release a part.", spec.enzyme)) }
    let left = spec.left.clone().unwrap_or_default().to_uppercase();
    let right = spec.right.clone().unwrap_or_default().to_uppercase();
    let clamp = spec.clamp.clone().map(|c| c.to_uppercase()).unwrap_or_else(|| CLAMP.to_string());
    for (name, o) in [("left", &left), ("right", &right)] {
        if o.is_empty() || !o.bytes().all(|c| matches!(c, b'A' | b'C' | b'G' | b'T')) || o.encode_utf16().count() as i64 != ov {
            return Err(format!("The {name} overhang must be {ov} bases (A, C, G or T) for {}.", spec.enzyme));
        }
    }
    let pad = "A".repeat(spacer as usize);
    let dna_text = format!("{clamp}{}{pad}{left}{}{right}{}{}{}", e.site, spec.cds, rc(&pad), rc(&e.site), rc(&clamp));
    let mut warnings = Vec::new();
    if site_count(&dna_text, e) != 2 { warnings.push(format!("The finished part has {} {} sites instead of the two that release it.", site_count(&dna_text, e), spec.enzyme)); }
    Ok(MadeInsert { dna: dna_text, warnings })
}

/// What `restriction_insert` takes: the two enzymes (the first at the 5' end, the second at the 3' end), the coding sequence and the clamp.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct InsertSpec { pub enzymes: Vec<String>, pub cds: String, #[serde(default)] pub clamp: Option<String> }

/// Wraps `cds` with the sites of the two enzymes that will cut it.
pub fn restriction_insert(spec: &InsertSpec) -> Result<MadeInsert, String> {
    let names = &spec.enzymes;
    let e5 = names.first().and_then(|n| enzymes::by_name(n));
    let e3 = names.get(1).filter(|n| !n.is_empty()).or(names.first()).and_then(|n| enzymes::by_name(n));
    let (Some(e5), Some(e3)) = (e5, e3) else { return Err("Choose enzymes from the list for the insert.".into()) };
    let clamp = spec.clamp.clone().map(|c| c.to_uppercase()).unwrap_or_else(|| CLAMP.to_string());
    let dna_text = format!("{clamp}{}{}{}{}", e5.site, spec.cds, rc(&e3.site), rc(&clamp));
    let mut warnings = Vec::new();
    for e in [e5, e3] {
        let expected = if std::ptr::eq(e5, e3) { 2 } else { 1 };
        let n = site_count(&dna_text, e);
        if n != expected { warnings.push(format!("The finished insert has {} {} site{}, not {}.", n, e.name, if n == 1 { "" } else { "s" }, expected)); }
    }
    Ok(MadeInsert { dna: dna_text, warnings })
}

/// How much insert gives a chosen insert:vector molar ratio. Moles of double-stranded DNA = mass / (length x 650 g/mol per bp), the usual
/// average for a base pair (the same figure the common ligation calculators use). Masses in ng, amounts in pmol.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LigationAmounts { pub insert_ng: f64, pub vector_pmol: f64, pub insert_pmol: f64 }

const BP_MASS: f64 = 650.0;

/// `None` unless all four numbers are finite and above zero.
pub fn ligation(vector_bp: f64, vector_ng: f64, insert_bp: f64, ratio: f64) -> Option<LigationAmounts> {
    let ok = |v: f64| v.is_finite() && v > 0.0;
    if ![vector_bp, vector_ng, insert_bp, ratio].iter().all(|&v| ok(v)) { return None }
    let pmol = |ng: f64, bp: f64| ng * 1000.0 / (bp * BP_MASS);
    let vector_pmol = pmol(vector_ng, vector_bp);
    let insert_pmol = vector_pmol * ratio;
    Some(LigationAmounts { insert_ng: insert_pmol * insert_bp * BP_MASS / 1000.0, vector_pmol, insert_pmol })
}
