//! Golden Gate silent domestication: remove internal recognition sites of Type IIS (or any) enzymes from a sequence by
//! synonymous codon changes, so every protein stays exactly the same.
//!
//! How it works. Every site of the chosen enzymes (found with `enzymes::find_sites`, both strands, over the origin of a circle)
//! is looked at in turn. A site inside a coding region can be broken by re-coding one codon that overlaps it (or, when no single
//! codon does it, two). A candidate is accepted only if the amino acid of each changed codon is unchanged under the genetic
//! code of the region, the site is gone, and no site of any listed enzyme appears anywhere else. Among the candidates the one
//! with the fewest changed bases wins; ties go to the codon the host uses most (the usage table is CloneBio's own, `codon.rs`).
//! A site that lies outside every coding region is never changed unless `edit_noncoding` is set (a non-coding base may matter:
//! a promoter, an overhang, a terminator); it is then reported as left in place. A site that no allowed change can remove
//! (a Met or Trp codon, no host table, ...) is reported with the reason.
//!
//! The report has the sites before and after (counted twice: by `find_sites` and by CloneBio's digest, so the check is the
//! same code the Digest tab runs), every edit with its old and new codon, and a protein-identity check per region.
//!
//! Coordinates: 0-based, half-open, top strand; a region with `from > to` runs over the origin of a circular sequence.

use crate::codon;
use crate::dna;
use crate::enzymes::{self, Site};
use crate::gencode;
use crate::digest::{self, DigestOpts};
use serde::Serialize;
use std::collections::HashSet;

/// A coding region: where it lies on the top strand and which strand it reads from.
#[derive(Debug, Clone, PartialEq)]
pub struct CdsRegion { pub name: String, pub from: i64, pub to: i64, pub strand: i64, pub table: i64 }

impl CdsRegion {
    pub fn new(name: &str, from: i64, to: i64, strand: i64) -> Self { CdsRegion { name: name.into(), from, to, strand, table: 1 } }
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Enzymes whose sites must go (names in the enzyme catalogue).
    pub enzymes: Vec<String>,
    /// Host usage table id (`e_coli` ...), used to prefer common codons; None: prefer the fewest base changes only.
    pub host: Option<String>,
    pub circular: bool,
    pub regions: Vec<CdsRegion>,
    /// Allow one-base changes to sites outside every coding region (off by default).
    pub edit_noncoding: bool,
}

/// A recognition site as shown in the report (1-based start for people, `from` 0-based for code).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SiteHit { pub enzyme: String, pub from: i64, pub to: i64, pub strand: i32 }

/// One re-coded codon.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Edit {
    pub region: String,
    /// Codon number inside the region, counting from 1 along the reading direction.
    pub codon: usize,
    pub aa: char,
    pub old: String,
    pub new: String,
    /// Top-strand positions (0-based) of the bases that changed, with old and new base on the top strand.
    pub bases: Vec<(i64, char, char)>,
    /// The site this edit removed.
    pub removed: SiteHit,
    /// The host's use of the new codon as a share of its amino acid's codons (None without a host table).
    pub usage: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unresolved { pub site: SiteHit, pub reason: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegionCheck { pub region: String, pub protein_before: String, pub protein_after: String, pub identical: bool }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Counts { pub enzyme: String, pub before: usize, pub after: usize, pub after_digest: usize }

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub seq: String,
    pub before: Vec<SiteHit>,
    pub after: Vec<SiteHit>,
    pub edits: Vec<Edit>,
    pub unresolved: Vec<Unresolved>,
    pub regions: Vec<RegionCheck>,
    pub counts: Vec<Counts>,
    pub bases_changed: usize,
    pub notes: Vec<String>,
}

fn hit(s: &Site) -> SiteHit { SiteHit { enzyme: s.enzyme.clone(), from: s.from, to: s.to, strand: s.strand } }

fn all_sites(seq: &str, circular: bool, encs: &[&enzymes::Enzyme]) -> Vec<Site> {
    let mut v = Vec::new();
    for e in encs { v.extend(enzymes::find_sites(seq, circular, e)) }
    v.sort_by(|a, b| a.from.cmp(&b.from).then(a.enzyme.cmp(&b.enzyme)).then(b.strand.cmp(&a.strand)));
    v
}

/// Top-strand positions of the footprint of a site (`to` may have wrapped).
fn footprint(s: &Site, n: i64) -> Vec<i64> {
    let len = if s.to > s.from { s.to - s.from } else { s.to + n - s.from };
    (0..len).map(|k| (s.from + k).rem_euclid(n)).collect()
}

/// Top-strand positions of codon `i` of a region (in reading order: for the minus strand the first position is the one read first).
fn codon_pos(r: &CdsRegion, i: usize, n: i64) -> [i64; 3] {
    let i = i as i64;
    if r.strand == -1 {
        // the region's last base on the top strand is its first coding base
        let end = if r.to == 0 { n } else { r.to };
        [(end - 1 - 3 * i).rem_euclid(n), (end - 2 - 3 * i).rem_euclid(n), (end - 3 - 3 * i).rem_euclid(n)]
    } else {
        [(r.from + 3 * i).rem_euclid(n), (r.from + 3 * i + 1).rem_euclid(n), (r.from + 3 * i + 2).rem_euclid(n)]
    }
}

fn region_len(r: &CdsRegion, n: i64) -> i64 { if r.to > r.from { r.to - r.from } else { r.to + n - r.from } }

fn base_at(seq: &[u8], p: i64, minus: bool) -> u8 { let b = seq[p as usize]; if minus { dna::complement_base(b) } else { b } }

fn codon_of(seq: &[u8], r: &CdsRegion, i: usize, n: i64) -> String {
    let pos = codon_pos(r, i, n);
    pos.iter().map(|&p| base_at(seq, p, r.strand == -1) as char).collect()
}

/// The protein of a region read from `seq` (stop shown as `*`).
pub fn region_protein(seq: &str, r: &CdsRegion) -> String {
    let n = seq.len() as i64;
    let sb = seq.as_bytes();
    let len = region_len(r, n);
    let codons = (len / 3) as usize;
    let mut out = String::new();
    for i in 0..codons {
        let c = codon_of(sb, r, i, n);
        out.push(gencode::codon_aa(&c, r.table).unwrap_or('X'));
    }
    out
}

/// Candidate codon changes for one codon: every synonymous codon other than the current one.
fn synonyms(cur: &str, table: i64) -> Vec<String> {
    let Ok(aa) = gencode::codon_aa(cur, table) else { return vec![] };
    let mut out = Vec::new();
    for a in "TCAG".chars() { for b in "TCAG".chars() { for c in "TCAG".chars() {
        let cand: String = [a, b, c].iter().collect();
        if cand != cur && gencode::codon_aa(&cand, table) == Ok(aa) { out.push(cand) }
    } } }
    out
}

fn differ(a: &str, b: &str) -> usize { a.bytes().zip(b.bytes()).filter(|(x, y)| x != y).count() }

struct Change { region: usize, codon: usize, new: String }

struct Ctx<'a> { encs: Vec<&'a enzymes::Enzyme>, circular: bool, n: i64, host: Option<&'static codon::Table>, regions: &'a [CdsRegion] }

fn apply(seq: &mut Vec<u8>, c: &Ctx, ch: &Change) {
    let r = &c.regions[ch.region];
    let pos = codon_pos(r, ch.codon, c.n);
    for (k, &p) in pos.iter().enumerate() {
        let b = ch.new.as_bytes()[k];
        seq[p as usize] = if r.strand == -1 { dna::complement_base(b) } else { b };
    }
}

fn count_sites(seq: &[u8], c: &Ctx) -> usize { let s = std::str::from_utf8(seq).unwrap_or(""); c.encs.iter().map(|e| enzymes::find_sites(s, c.circular, e).len()).sum() }

/// Removes the sites of `opts.enzymes` from `seq` by synonymous codon changes. Never returns an error: what could not be done
/// is in `unresolved` and `notes`.
pub fn domesticate(seq: &str, opts: &Options) -> Report {
    let seq_up = seq.to_uppercase().replace('U', "T");
    let n = seq_up.len() as i64;
    let mut notes = Vec::new();
    let encs: Vec<&enzymes::Enzyme> = opts.enzymes.iter().filter_map(|nm| { let e = enzymes::by_name(nm); if e.is_none() { notes.push(format!("Unknown enzyme: {nm}")) } e }).collect();
    let host = opts.host.as_deref().and_then(|h| codon::table(h).ok());
    let before_sites = all_sites(&seq_up, opts.circular, &encs);
    let before: Vec<SiteHit> = before_sites.iter().map(hit).collect();
    // regions that can be used: whole codons, on the sequence
    let mut regions: Vec<CdsRegion> = Vec::new();
    for r in &opts.regions {
        let len = region_len(r, n);
        if n == 0 || r.from < 0 || r.to < 0 || r.from > n || r.to > n { notes.push(format!("{}: the region lies outside the sequence and was skipped.", r.name)); continue }
        if r.from > r.to && !opts.circular { notes.push(format!("{}: the region runs over the origin of a linear sequence and was skipped.", r.name)); continue }
        if len % 3 != 0 { notes.push(format!("{}: its length ({len}) is not a whole number of codons; the last {} bases are left alone.", r.name, len % 3)) }
        regions.push(r.clone());
    }
    let c = Ctx { encs, circular: opts.circular, n, host, regions: &regions };
    let mut work: Vec<u8> = seq_up.clone().into_bytes();
    let proteins_before: Vec<String> = regions.iter().map(|r| region_protein(&seq_up, r)).collect();
    let mut edits: Vec<Edit> = Vec::new();
    let mut unresolved: Vec<Unresolved> = Vec::new();
    let mut skip: HashSet<(String, i64, i32)> = HashSet::new();
    let mut bases_changed = 0usize;

    let mut guard = 0;
    loop {
        guard += 1;
        if guard > 10_000 { notes.push("Stopped after 10,000 changes.".into()); break }
        let cur = std::str::from_utf8(&work).unwrap().to_string();
        let sites = all_sites(&cur, opts.circular, &c.encs);
        let Some(site) = sites.iter().find(|s| !skip.contains(&(s.enzyme.clone(), s.from, s.strand))) else { break };
        let fp = footprint(site, n);
        let fp_set: HashSet<i64> = fp.iter().copied().collect();
        let base_count = sites.len();
        // codons overlapping the footprint
        let mut cands: Vec<(usize, usize)> = Vec::new(); // (region, codon)
        for (ri, r) in regions.iter().enumerate() {
            let codons = (region_len(r, n) / 3) as usize;
            for i in 0..codons {
                if codon_pos(r, i, n).iter().any(|p| fp_set.contains(p)) { cands.push((ri, i)) }
            }
        }
        let mut best: Option<(Vec<Change>, usize, f64)> = None; // changes, bases changed, usage sum
        let usage_of = |ch: &Change| -> f64 { c.host.and_then(|t| t.fraction.get(&ch.new).copied()).unwrap_or(0.0) };
        let better = |bases: usize, usage: f64, best: &Option<(Vec<Change>, usize, f64)>| match best { None => true, Some((_, b, u)) => bases < *b || (bases == *b && usage > *u + 1e-12) };
        // single codon changes
        let mut singles: Vec<Change> = Vec::new();
        for &(ri, i) in &cands {
            let cur_codon = codon_of(&work, &regions[ri], i, n);
            for alt in synonyms(&cur_codon, regions[ri].table) { singles.push(Change { region: ri, codon: i, new: alt }) }
        }
        for ch in &singles {
            let old = work.clone();
            apply(&mut work, &c, ch);
            let cnt = count_sites(&work, &c);
            let removed = !enzymes::find_sites(std::str::from_utf8(&work).unwrap(), opts.circular, enzymes::by_name(&site.enzyme).unwrap()).iter().any(|s| s.from == site.from && s.strand == site.strand);
            work = old;
            if removed && cnt < base_count {
                let bases = differ(&codon_of(&work, &regions[ch.region], ch.codon, n), &ch.new);
                let u = usage_of(ch);
                if better(bases, u, &best) { best = Some((vec![Change { region: ch.region, codon: ch.codon, new: ch.new.clone() }], bases, u)) }
            }
        }
        // two codons, only when no single change works
        if best.is_none() {
            for x in 0..singles.len() { for y in x + 1..singles.len() {
                let (a, b) = (&singles[x], &singles[y]);
                if a.region == b.region && a.codon == b.codon { continue }
                let old = work.clone();
                apply(&mut work, &c, a); apply(&mut work, &c, b);
                let cnt = count_sites(&work, &c);
                let removed = !enzymes::find_sites(std::str::from_utf8(&work).unwrap(), opts.circular, enzymes::by_name(&site.enzyme).unwrap()).iter().any(|s| s.from == site.from && s.strand == site.strand);
                work = old;
                if removed && cnt < base_count {
                    let bases = differ(&codon_of(&work, &regions[a.region], a.codon, n), &a.new) + differ(&codon_of(&work, &regions[b.region], b.codon, n), &b.new);
                    let u = usage_of(a) + usage_of(b);
                    if better(bases, u, &best) { best = Some((vec![Change { region: a.region, codon: a.codon, new: a.new.clone() }, Change { region: b.region, codon: b.codon, new: b.new.clone() }], bases, u)) }
                }
            } }
        }
        match best {
            Some((changes, bases, _)) => {
                for ch in &changes {
                    let r = &regions[ch.region];
                    let old_codon = codon_of(&work, r, ch.codon, n);
                    let pos = codon_pos(r, ch.codon, n);
                    let mut bs = Vec::new();
                    for (k, &p) in pos.iter().enumerate() {
                        let (ob, nb) = (old_codon.as_bytes()[k], ch.new.as_bytes()[k]);
                        if ob != nb {
                            let (t_old, t_new) = if r.strand == -1 { (dna::complement_base(ob), dna::complement_base(nb)) } else { (ob, nb) };
                            bs.push((p, t_old as char, t_new as char));
                        }
                    }
                    bs.sort();
                    edits.push(Edit { region: r.name.clone(), codon: ch.codon + 1, aa: gencode::codon_aa(&old_codon, r.table).unwrap_or('X'), old: old_codon, new: ch.new.clone(), bases: bs, removed: hit(site), usage: c.host.and_then(|t| t.fraction.get(&ch.new).copied()) });
                    apply(&mut work, &c, ch);
                }
                bases_changed += bases;
            }
            None => {
                let reason = if cands.is_empty() {
                    if opts.edit_noncoding {
                        // a one-base change outside coding sequence
                        let mut done = false;
                        'outer: for &p in &fp { for b in b"ACGT" {
                            if work[p as usize] == *b { continue }
                            let old = work.clone();
                            work[p as usize] = *b;
                            let ok = count_sites(&work, &c) < base_count && !enzymes::find_sites(std::str::from_utf8(&work).unwrap(), opts.circular, enzymes::by_name(&site.enzyme).unwrap()).iter().any(|s| s.from == site.from && s.strand == site.strand);
                            if ok {
                                // a base inside a coding region is never touched here, so the proteins cannot change
                                if regions.iter().any(|r| (0..(region_len(r, n) / 3) as usize).any(|i| codon_pos(r, i, n).contains(&p))) { work = old; continue }
                                edits.push(Edit { region: "(non-coding)".into(), codon: 0, aa: '-', old: (old[p as usize] as char).to_string(), new: (*b as char).to_string(), bases: vec![(p, old[p as usize] as char, *b as char)], removed: hit(site), usage: None });
                                bases_changed += 1; done = true; break 'outer;
                            }
                            work = old;
                        } }
                        if done { continue }
                        "No single base change outside coding sequence removes it without making another site.".to_string()
                    } else {
                        "The site lies outside every coding region, so it is left as it is (changing a non-coding base could matter; switch on non-coding edits to allow one).".to_string()
                    }
                } else if c.host.is_none() && opts.host.is_some() {
                    "The host table was not found, and no synonymous change removes the site.".to_string()
                } else {
                    "No synonymous change of one or two codons removes it without making another site (for example the codons are Met or Trp, which have no synonym).".to_string()
                };
                skip.insert((site.enzyme.clone(), site.from, site.strand));
                unresolved.push(Unresolved { site: hit(site), reason });
            }
        }
    }

    let out = String::from_utf8(work).unwrap();
    let after_sites = all_sites(&out, opts.circular, &c.encs);
    let names: Vec<String> = c.encs.iter().map(|e| e.name.clone()).collect();
    let dig = digest::digest(&out, opts.circular, &names, DigestOpts { dam: false, dcm: false, ..Default::default() });
    let dig_before = digest::digest(&seq_up, opts.circular, &names, DigestOpts { dam: false, dcm: false, ..Default::default() });
    let counts: Vec<Counts> = names.iter().map(|nm| Counts {
        enzyme: nm.clone(),
        before: dig_before.per_enzyme.iter().find(|p| &p.name == nm).map_or(0, |p| p.sites),
        after: after_sites.iter().filter(|s| &s.enzyme == nm).count(),
        after_digest: dig.per_enzyme.iter().find(|p| &p.name == nm).map_or(0, |p| p.sites),
    }).collect();
    let checks: Vec<RegionCheck> = regions.iter().zip(proteins_before).map(|(r, pb)| {
        let pa = region_protein(&out, r);
        RegionCheck { region: r.name.clone(), identical: pa == pb, protein_before: pb, protein_after: pa }
    }).collect();
    Report { seq: out, before, after: after_sites.iter().map(hit).collect(), edits, unresolved, regions: checks, counts, bases_changed, notes }
}

/// The coding regions of a record's CDS features that have one part (spliced and multi-part features are not used; `skipped` names them).
pub fn regions_of(features: &[crate::formats::Feature]) -> (Vec<CdsRegion>, Vec<String>) {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    for f in features.iter().filter(|f| f.r#type == "CDS") {
        let label = if f.name.is_empty() { "CDS".to_string() } else { f.name.clone() };
        if f.locations.len() != 1 { skipped.push(label); continue }
        let l = &f.locations[0];
        let strand = if (if l.strand != 0 { l.strand } else { f.strand }) == -1 { -1 } else { 1 };
        let table = f.qualifiers.get("transl_table").and_then(|v| v.first()).and_then(|s| s.trim().parse::<i64>().ok()).filter(|t| gencode::get(*t).is_ok()).unwrap_or(1);
        out.push(CdsRegion { name: label, from: l.from, to: l.to, strand, table });
    }
    (out, skipped)
}
