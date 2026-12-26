//! Virtual restriction digests. Port of `main:app/js/core/digest.js`.
//!
//! A fragment's length is counted along the top strand between cuts, the way sizes are read from a gel.

use crate::enzymes::{self, Site};
use crate::methylation::{self, Methylation};
use serde::Serialize;

pub const MAX_PARTIAL_CUTS: usize = 14;

#[derive(Debug, Clone, Copy)]
pub struct DigestOpts { pub partial: bool, pub dam: bool, pub dcm: bool, pub skip_blocked: bool }
impl Default for DigestOpts {
    fn default() -> Self { Self { partial: false, dam: true, dcm: true, skip_blocked: false } }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct End { pub kind: &'static str, pub nt: i64, pub bases: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fragment {
    pub from: i64,
    pub to: i64,
    pub length: i64,
    #[serde(rename = "leftEnzyme")]
    pub left_enzyme: Option<String>,
    #[serde(rename = "rightEnzyme")]
    pub right_enzyme: Option<String>,
    #[serde(rename = "leftEnd")]
    pub left_end: Option<End>,
    #[serde(rename = "rightEnd")]
    pub right_end: Option<End>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncut: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linearised: Option<bool>,
    pub id: usize,
}

/// One cut position along the top strand; several enzymes cutting in the same place count once.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cut { pub pos: i64, pub enzymes: Vec<String>, pub site: Site, pub flags: Vec<String> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PerEnzyme {
    pub name: String,
    pub sites: usize,
    pub site: String,
    #[serde(rename = "modDependent")]
    pub mod_dependent: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DigestResult {
    pub fragments: Vec<Fragment>,
    pub cuts: Vec<Cut>,
    #[serde(rename = "perEnzyme")]
    pub per_enzyme: Vec<PerEnzyme>,
    pub unknown: Vec<String>,
    pub notes: Vec<String>,
    pub circular: bool,
    pub partial: bool,
}

/// Positions where `motif` (an IUPAC pattern) starts in seq, counting across the origin when circular.
pub fn motif_starts(seq: &str, circular: bool, motif: &str) -> Vec<usize> {
    let (s, m) = (seq.as_bytes(), motif.as_bytes());
    let (n, l) = (s.len(), m.len());
    let last = if circular { n } else { (n + 1).saturating_sub(l) };
    (0..last).filter(|&i| (0..l).all(|k| crate::dna::matches_code(s[(i + k) % n], m[k]))).collect()
}

fn end_of(seq: &str, site: &Site, enzyme: &enzymes::Enzyme) -> End {
    let o = enzymes::overhang_of(enzyme);
    if o == 0 { return End { kind: "blunt", nt: 0, bases: String::new() } }
    End { kind: if o > 0 { "5'" } else { "3'" }, nt: o.abs(), bases: enzymes::overhang_sequence(seq, site) }
}

pub fn digest(seq: &str, circular: bool, names: &[String], opts: DigestOpts) -> DigestResult {
    let n = seq.len() as i64;
    let meth = Methylation { dam: opts.dam, dcm: opts.dcm };
    let marks = methylation::methylated(seq, circular);
    let mut per_enzyme: Vec<PerEnzyme> = Vec::new();
    let (mut unknown, mut notes) = (Vec::<String>::new(), Vec::<String>::new());
    struct RawCut { pos: i64, enzyme: String, site: Site, flags: Vec<String> }
    let mut cuts: Vec<RawCut> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for name in names {
        if !seen.insert(name.as_str()) { continue }
        let Some(e) = enzymes::by_name(name) else { unknown.push(name.clone()); continue };
        let sites = enzymes::find_sites(seq, circular, e);
        per_enzyme.push(PerEnzyme { name: name.clone(), sites: sites.len(), site: e.site.clone(), mod_dependent: enzymes::is_mod_dependent(name), blocked: None });
        if enzymes::is_mod_dependent(name) {
            notes.push(format!("{name} cuts only methylated DNA, so it may not cut DNA that is not methylated (for example a PCR product)."));
        }
        let mut skipped = 0usize;
        for s in sites {
            let flags: Vec<String> = methylation::blocked(seq.len(), &s, name, meth, &marks).into_iter().map(String::from).collect();
            if !flags.is_empty() && opts.skip_blocked { skipped += 1; continue }
            cuts.push(RawCut { pos: s.cut_top, enzyme: name.clone(), site: s, flags });
        }
        if skipped > 0 {
            per_enzyme.last_mut().unwrap().blocked = Some(skipped);
            notes.push(format!("{name} is blocked by Dam/Dcm methylation at {skipped} site{}, which are left uncut here. Switch this off in Settings to cut them (for example for DNA from a dam- / dcm- strain or a PCR product).", if skipped == 1 { "" } else { "s" }));
        }
    }
    if cuts.iter().any(|c| !c.flags.is_empty()) {
        notes.push("Sites marked with Dam or Dcm are blocked by that methylation in DNA from a dam+ / dcm+ strain, but are cut here. Check the supplier's notes.".into());
    }

    cuts.sort_by(|a, b| a.pos.cmp(&b.pos).then_with(|| enzymes::locale_compare(&a.enzyme, &b.enzyme)));
    let mut points: Vec<Cut> = Vec::new();
    for c in cuts {
        match points.last_mut() {
            Some(prev) if prev.pos == c.pos => {
                prev.enzymes.push(c.enzyme);
                for f in c.flags { if !prev.flags.contains(&f) { prev.flags.push(f) } }
            }
            _ => points.push(Cut { pos: c.pos, enzymes: vec![c.enzyme], site: c.site, flags: dedup(c.flags) }),
        }
    }

    let label = |p: &Cut| p.enzymes.join(" / ");
    let end_at = |p: &Cut| end_of(seq, &p.site, enzymes::by_name(&p.enzymes[0]).expect("known enzyme"));
    let frag = |a: i64, b: i64, left: Option<&Cut>, right: Option<&Cut>| Fragment {
        from: a, to: b, length: if b > a { b - a } else { n - a + b },
        left_enzyme: left.map(label), right_enzyme: right.map(label),
        left_end: left.map(end_at), right_end: right.map(end_at),
        uncut: None, linearised: None, id: 0,
    };

    let mut partial = opts.partial;
    if partial && points.len() > MAX_PARTIAL_CUTS {
        notes.push(format!("A partial digest with more than {MAX_PARTIAL_CUTS} cuts has too many possible fragments to list; showing the complete digest instead."));
        partial = false;
    }
    let mut fragments: Vec<Fragment> = Vec::new();
    if points.is_empty() {
        fragments.push(Fragment { from: 0, to: n, length: n, left_enzyme: None, right_enzyme: None, left_end: None, right_end: None, uncut: Some(true), linearised: None, id: 0 });
    } else {
        let (first, last) = (&points[0], &points[points.len() - 1]);
        if !partial {
            for w in points.windows(2) { fragments.push(frag(w[0].pos, w[1].pos, Some(&w[0]), Some(&w[1]))) }
            if circular {
                let mut f = frag(last.pos, first.pos, Some(last), Some(first));
                if points.len() == 1 { f.length = n }
                fragments.push(f);
            } else {
                if first.pos > 0 { fragments.insert(0, frag(0, first.pos, None, Some(first))) }
                if last.pos < n { fragments.push(frag(last.pos, n, Some(last), None)) }
            }
        } else if circular {
            // every arc between two different cuts, and the whole circle opened at any one cut
            for (i, a) in points.iter().enumerate() { for (j, b) in points.iter().enumerate() {
                if i != j { fragments.push(frag(a.pos, b.pos, Some(a), Some(b))) }
            } }
            let mut f = frag(first.pos, first.pos, Some(first), Some(first));
            f.length = n;
            f.linearised = Some(true);
            fragments.push(f);
        } else {
            // every piece between two cuts or the molecule's own ends, except the whole uncut molecule
            let mut ends: Vec<(i64, Option<&Cut>)> = vec![(0, None)];
            ends.extend(points.iter().map(|p| (p.pos, Some(p))));
            ends.push((n, None));
            for i in 0..ends.len() { for j in i + 1..ends.len() {
                if i == 0 && j == ends.len() - 1 { continue }
                let (a, b) = (&ends[i], &ends[j]);
                if b.0 <= a.0 { continue }
                fragments.push(frag(a.0, b.0, a.1, b.1));
            } }
        }
    }
    if partial { notes.push("Partial digest: every piece that can form if some of the sites are left uncut.".into()) }
    for (i, f) in fragments.iter_mut().enumerate() { f.id = i + 1 }
    DigestResult { fragments, cuts: points, per_enzyme, unknown, notes, circular, partial }
}

fn dedup(v: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in v { if !out.contains(&s) { out.push(s) } }
    out
}
