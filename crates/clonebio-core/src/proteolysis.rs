//! Protease digests, peptide masses, cleavage-site finding and intact mass with modifications. Port of `main:app/js/core/proteolysis.js`.
//!
//! Masses come from element counts: the sum of the residue formulae plus one water per chain, plus the change for each modification.
//! Monoisotopic and average masses use the element masses in `data/mass-data.json` (cited there). m/z for charge z is
//! (M + z x proton) / z using monoisotopic M. Cleavage rules are listed with their source and status (the texts are in
//! `data/protein-texts.json`, written from the JavaScript). Real enzymes cut some sites partly or not at all; a site list is where
//! cutting is expected, not a promise.
//!
//! A formula is the six element counts in the order C, H, N, O, S, P, as in the JavaScript (the order the masses are summed in).

use crate::protein::{self as p, js, texts};
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const ELEMENTS: [&str; 6] = ["C", "H", "N", "O", "S", "P"];

/// Counts of C, H, N, O, S and P (a mass change can be negative).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Formula(pub [f64; 6]);

impl Formula {
    fn from_map(m: &BTreeMap<String, f64>) -> Formula {
        let mut f = [0.0; 6];
        for (i, e) in ELEMENTS.iter().enumerate() { if let Some(v) = m.get(*e) { f[i] = *v } }
        Formula(f)
    }
    /// The count of one element by symbol.
    pub fn get(&self, el: &str) -> f64 { ELEMENTS.iter().position(|e| *e == el).map(|i| self.0[i]).unwrap_or(0.0) }
}
impl Serialize for Formula {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(6))?;
        for (i, e) in ELEMENTS.iter().enumerate() { m.serialize_entry(e, &self.0[i])? }
        m.end()
    }
}
impl<'de> Deserialize<'de> for Formula {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> { Ok(Formula::from_map(&BTreeMap::<String, f64>::deserialize(d)?)) }
}

#[derive(Deserialize)]
struct RawMod { id: String, name: String, delta: BTreeMap<String, f64>, on: String, note: String }
#[derive(Deserialize)]
struct RawMass {
    mono: BTreeMap<String, f64>,
    average: BTreeMap<String, f64>,
    proton: f64,
    residues: BTreeMap<String, BTreeMap<String, f64>>,
    water: BTreeMap<String, f64>,
    modifications: Vec<RawMod>,
    disulfide: BTreeMap<String, f64>,
    #[serde(rename = "homoserineLactone")]
    homoserine_lactone: BTreeMap<String, f64>,
}

struct Mod { id: String, name: String, delta: Formula, on: String, note: String }
struct Mass { mono: Formula, average: Formula, proton: f64, residues: BTreeMap<char, Formula>, water: Formula, mods: Vec<Mod>, disulfide: Formula, homoserine_lactone: Formula }

fn mass_data() -> &'static Mass {
    static M: OnceLock<Mass> = OnceLock::new();
    M.get_or_init(|| {
        let r: RawMass = serde_json::from_str(include_str!("../data/mass-data.json")).expect("mass-data.json is valid");
        Mass {
            mono: Formula::from_map(&r.mono), average: Formula::from_map(&r.average), proton: r.proton,
            residues: r.residues.iter().map(|(k, v)| (k.chars().next().unwrap(), Formula::from_map(v))).collect(),
            water: Formula::from_map(&r.water),
            mods: r.modifications.into_iter().map(|m| Mod { id: m.id, name: m.name, delta: Formula::from_map(&m.delta), on: m.on, note: m.note }).collect(),
            disulfide: Formula::from_map(&r.disulfide), homoserine_lactone: Formula::from_map(&r.homoserine_lactone),
        }
    })
}

/// A cleavage rule as listed to the person: its text, source and whether the rule was checked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Protease {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub rule: String,
    pub source: String,
    pub status: String,
    #[serde(rename = "checkedOn")]
    pub checked_on: Option<String>,
}

/// Every protease, with its rule text, source and check status.
pub fn proteases() -> &'static [Protease] {
    static P: OnceLock<Vec<Protease>> = OnceLock::new();
    P.get_or_init(|| serde_json::from_value(texts()["proteases"].clone()).expect("protease texts are valid"))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModInfo { pub id: String, pub name: String, pub on: String, pub note: String }

/// The modifications that can be applied, and the residues each sits on.
pub fn modifications() -> Vec<ModInfo> {
    mass_data().mods.iter().map(|m| ModInfo { id: m.id.clone(), name: m.name.clone(), on: m.on.clone(), note: m.note.clone() }).collect()
}

fn mod_by_id(id: &str) -> Option<&'static Mod> { mass_data().mods.iter().find(|m| m.id == id) }

/// The residue `i` places along, or 0 where there is none (JavaScript's `undefined`: it equals no letter).
fn g(s: &[u8], i: isize) -> u8 { if i >= 0 && (i as usize) < s.len() { s[i as usize] } else { 0 } }
fn ends_with_at(s: &[u8], i: usize, motif: &[u8]) -> bool { i + 1 >= motif.len() && &s[i + 1 - motif.len()..=i] == motif }

/// True when the protease cuts between residue `i` and `i + 1` of `s` (which both exist).
fn cuts(id: &str, s: &[u8], i: usize, ignore_pro: bool) -> bool {
    let ii = i as isize;
    let (a, b) = (g(s, ii), g(s, ii + 1));
    match id {
        "trypsin" => {
            let (p1, p2, q) = (a, g(s, ii - 1), b);
            if p1 != b'K' && p1 != b'R' { return false }
            if q == b'P' && !ignore_pro && !((p1 == b'K' && p2 == b'W') || (p1 == b'R' && p2 == b'M')) { return false }
            if p1 == b'K' && (((p2 == b'C' || p2 == b'D') && q == b'D') || (p2 == b'C' && (q == b'H' || q == b'Y'))) { return false }
            if p1 == b'R' && ((p2 == b'C' && q == b'K') || (p2 == b'R' && (q == b'H' || q == b'R'))) { return false }
            true
        }
        "lysc" => a == b'K',
        "argc" => a == b'R',
        "gluc" => a == b'E' && (ignore_pro || b != b'P'),
        "gluc-phos" => (a == b'E' || a == b'D') && (ignore_pro || b != b'P'),
        "aspn" => b == b'D',
        "chymo-high" => { if b == b'P' && !ignore_pro { return false } a == b'F' || a == b'Y' || (a == b'W' && b != b'M') }
        "chymo-low" => {
            if b == b'P' && !ignore_pro { return false }
            a == b'F' || a == b'L' || a == b'Y' || (a == b'W' && b != b'M') || (a == b'M' && b != b'Y') || (a == b'H' && !b"DMW".contains(&b))
        }
        "cnbr" => a == b'M',
        "tev" => ends_with_at(s, i, b"ENLYFQ") && (b == b'G' || b == b'S'),
        "thrombin" => ends_with_at(s, i, b"LVPR") && b == b'G',
        "factorxa" => i >= 3 && g(s, ii - 3) == b'I' && (g(s, ii - 2) == b'E' || g(s, ii - 2) == b'D') && g(s, ii - 1) == b'G' && a == b'R',
        "enterokinase" => ends_with_at(s, i, b"DDDDK"),
        "prescission" => ends_with_at(s, i, b"LEVLFQ") && b == b'G' && g(s, ii + 2) == b'P',
        _ => false,
    }
}

/// Does this protease turn the C-terminal Met of a peptide into homoserine lactone?
fn has_c_term_delta(id: &str) -> bool { id == "cnbr" }

fn protease_exists(id: &str) -> bool { proteases().iter().any(|p| p.id == id) }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Site {
    pub after: usize,
    pub p1: String,
    pub p1prime: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<bool>,
}

/// Cut positions: `after` is the 0-based index of the last residue before the cut. A site that the not-before-Pro exception blocks
/// is listed with `blocked: true` so the person can see where a cut was expected but is not made.
pub fn sites(text: &str, id: &str, ignore_proline: bool) -> Result<Vec<Site>, String> {
    if !protease_exists(id) { return Err(format!("Unknown protease: {id}")) }
    let s = p::clean(text).seq;
    let b = s.as_bytes();
    let mut out = Vec::new();
    for i in 0..b.len().saturating_sub(1) {
        if cuts(id, b, i, ignore_proline) {
            out.push(Site { after: i, p1: (b[i] as char).to_string(), p1prime: (b[i + 1] as char).to_string(), blocked: None });
        } else if !ignore_proline && b[i + 1] == b'P' && cuts(id, b, i, true) {
            out.push(Site { after: i, p1: (b[i] as char).to_string(), p1prime: "P".to_string(), blocked: Some(true) });
        }
    }
    Ok(out)
}

/// The elements of a (cleaned) peptide: residues plus one water.
pub fn composition(text: &str) -> Formula {
    let d = mass_data();
    let s = p::clean(text).seq;
    let mut c = [0.0f64; 6];
    for a in s.chars() { for k in 0..6 { c[k] += d.residues[&a].0[k] } }
    // the JavaScript adds the water counts only to the elements that have one, and 0 when empty
    for k in 0..6 { if d.water.0[k] != 0.0 { c[k] += if !s.is_empty() { d.water.0[k] } else { 0.0 } } }
    Formula(c)
}

fn add(c: &mut Formula, delta: &Formula, delta_keys: &Formula, times: f64) {
    for k in 0..6 { if delta_keys.0[k] != 0.0 { c.0[k] += delta.0[k] * times } }
}
fn add_delta(c: &mut Formula, delta: &Formula, times: f64) { add(c, delta, delta, times) }

/// The mass of a formula: `kind` is `"average"` or anything else for monoisotopic.
pub fn mass(f: &Formula, kind: &str) -> f64 {
    let d = mass_data();
    let t = if kind == "average" { &d.average } else { &d.mono };
    let mut m = 0.0;
    for k in 0..6 { m += f.0[k] * t.0[k] }
    m
}

/// m/z for charge `z` from a monoisotopic mass.
pub fn mz(mono: f64, z: f64) -> f64 { (mono + z * mass_data().proton) / z }

/// A formula as text, in the order C H N O P S (a count of 1 has no number).
pub fn formula_text(f: &Formula) -> String {
    ["C", "H", "N", "O", "P", "S"].iter().filter_map(|k| {
        let v = f.get(k);
        if v == 0.0 || v.is_nan() { None } else { Some(format!("{k}{}", if v == 1.0 { String::new() } else { js::num(v) })) }
    }).collect()
}

fn letters_of(on: &str) -> String { on.replace("N-term", "").replace("C-term", "").chars().filter(|c| !js::is_space(*c)).collect() }

fn peptide_formula(seq: &str, fixed: &[String], is_protein_c: bool, protease: &str) -> Result<Formula, String> {
    let mut c = composition(seq);
    for id in fixed {
        let m = mod_by_id(id).ok_or_else(|| format!("Unknown modification: {id}"))?;
        let letters = letters_of(&m.on);
        let n = seq.chars().filter(|a| letters.contains(*a)).count();
        add_delta(&mut c, &m.delta, n as f64);
    }
    if !is_protein_c && has_c_term_delta(protease) && seq.ends_with('M') {
        let d = &mass_data().homoserine_lactone;
        add_delta(&mut c, d, 1.0);
    }
    Ok(c)
}

/// Options of [`digest`]. `missed` is the number of missed cleavages allowed (0), `min_length` 1, `max_length` no limit, `fixed` the
/// ids of modifications applied to every site that can take them, `charges` the charges to give m/z for (1, 2, 3 when absent).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DigestOpts {
    pub missed: Option<u32>,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    pub fixed: Vec<String>,
    pub charges: Option<Vec<f64>>,
    pub ignore_proline: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Peptide {
    pub from: usize,
    pub to: usize,
    pub seq: String,
    pub missed: u32,
    pub formula: String,
    pub mono: f64,
    pub average: f64,
    /// m/z by charge, keyed by the charge as text.
    pub mz: BTreeMap<String, f64>,
}

/// Peptides from a complete digest, allowing missed cleavages. The protein's own ends need no cut.
pub fn digest(text: &str, id: &str, o: &DigestOpts) -> Result<Vec<Peptide>, String> {
    if !protease_exists(id) { return Err(format!("Unknown protease: {id}")) }
    let s = p::clean(text).seq;
    let cuts_at: Vec<usize> = sites(&s, id, o.ignore_proline)?.into_iter().filter(|x| x.blocked.is_none()).map(|x| x.after + 1).collect();
    let mut bounds = vec![0usize];
    bounds.extend(cuts_at);
    bounds.push(s.len());
    let missed = o.missed.unwrap_or(0) as usize;
    let min_len = o.min_length.unwrap_or(1);
    let charges = o.charges.clone().unwrap_or_else(|| vec![1.0, 2.0, 3.0]);
    let mut out = Vec::new();
    for a in 0..bounds.len() - 1 {
        for m in 0..=missed {
            if a + 1 + m >= bounds.len() { break }
            let (from, to) = (bounds[a], bounds[a + 1 + m]);
            let seq = &s[from..to];
            if seq.len() < min_len || o.max_length.is_some_and(|x| seq.len() > x) || seq.is_empty() { continue }
            let f = peptide_formula(seq, &o.fixed, to == s.len(), id)?;
            let mono = mass(&f, "mono");
            out.push(Peptide {
                from, to, seq: seq.to_string(), missed: m as u32, formula: formula_text(&f), mono, average: mass(&f, "average"),
                mz: charges.iter().map(|&z| (js::num(z), mz(mono, z))).collect(),
            });
        }
    }
    out.sort_by(|x, y| x.from.cmp(&y.from).then(x.to.cmp(&y.to)));
    Ok(out)
}

/// One modification to apply: its id and how many times (once when absent).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ModCount { pub id: String, #[serde(default)] pub count: Option<f64> }

/// Options of [`intact_mass`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IntactOpts {
    pub mods: Vec<ModCount>,
    /// Number of disulfide bonds (each takes two hydrogens off).
    pub disulfides: Option<f64>,
    pub remove_met: bool,
    pub c_term_amide: bool,
    pub charges: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ion { pub z: f64, pub mz: f64 }

fn ser_formula_opt<S: serde::Serializer>(f: &Option<Formula>, s: S) -> Result<S::Ok, S::Error> {
    match f { Some(f) => f.serialize(s), None => s.serialize_map(Some(0))?.end() }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IntactMass {
    /// Empty (`{}`) when there were no residues.
    #[serde(serialize_with = "ser_formula_opt")]
    pub formula: Option<Formula>,
    #[serde(rename = "formulaText", skip_serializing_if = "Option::is_none")]
    pub formula_text: Option<String>,
    pub mono: f64,
    pub average: f64,
    pub ions: Vec<Ion>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknown: Option<Vec<String>>,
}

/// The mass of a whole protein with changes. The program checks that enough eligible residues exist and says so in `warnings`
/// rather than refusing.
pub fn intact_mass(text: &str, o: &IntactOpts) -> IntactMass {
    let cl = p::clean(text);
    let s0 = cl.seq.as_str();
    let mut warnings = Vec::new();
    if s0.is_empty() { return IntactMass { formula: None, formula_text: None, mono: 0.0, average: 0.0, ions: vec![], warnings: vec!["No residues.".into()], unknown: None } }
    let remove_met = o.remove_met && s0.starts_with('M');
    if o.remove_met && !remove_met { warnings.push("The first residue is not Met, so none was removed.".to_string()) }
    let s = if remove_met { &s0[1..] } else { s0 };
    let mut f = composition(s);
    let n = p::counts(s);
    let d = mass_data();
    for m in &o.mods {
        let Some(def) = mod_by_id(&m.id) else { warnings.push(format!("Unknown modification: {}", m.id)); continue };
        let times = m.count.unwrap_or(1.0);
        let side = letters_of(&def.on);
        let ends = def.on.contains("N-term") || def.on.contains("C-term");
        let eligible = side.chars().map(|a| n.f(a)).sum::<f64>() + if def.on.contains("N-term") { 1.0 } else { 0.0 } + if def.on.contains("C-term") { 1.0 } else { 0.0 };
        if !js::trim(&def.on).is_empty() && !(ends && side.is_empty()) && times > eligible {
            warnings.push(format!("{} x{} asked for but only {} eligible site(s).", def.name, js::num(times), js::num(eligible)));
        }
        if def.on == "N-term" && def.id == "pyroglu-q" && !s.starts_with('Q') { warnings.push("Pyroglutamate from Gln needs Gln as the first residue.".into()) }
        if def.on == "N-term" && def.id == "pyroglu-e" && !s.starts_with('E') { warnings.push("Pyroglutamate from Glu needs Glu as the first residue.".into()) }
        add_delta(&mut f, &def.delta, times);
    }
    let bonds = match o.disulfides { Some(x) if x != 0.0 && !x.is_nan() => x.floor().max(0.0), _ => 0.0 };
    if bonds * 2.0 > n.f('C') { warnings.push(format!("Disulfides x{} need {} Cys but there are only {}.", js::num(bonds), js::num(bonds * 2.0), js::num(n.f('C')))) }
    add_delta(&mut f, &d.disulfide, bonds);
    if o.c_term_amide { let am = &mod_by_id("amidation").unwrap().delta; add_delta(&mut f, am, 1.0) }
    let mono = mass(&f, "mono");
    let avg = mass(&f, "average");
    let zs = o.charges.clone().unwrap_or_else(|| vec![1.0, 2.0, 3.0, 5.0, 10.0, 20.0]);
    IntactMass {
        formula_text: Some(formula_text(&f)), formula: Some(f), mono, average: avg,
        ions: zs.iter().map(|&z| Ion { z, mz: mz(mono, z) }).collect(), warnings, unknown: Some(cl.unknown),
    }
}
