//! Recombinase-type cloning planners: Cre-lox and FLP-FRT (the products are written out), Gateway-style att
//! recombination (a plan of which sites react and what each product holds, never the att site sequences that
//! recombination forms) and topoisomerase-type ends (TA, blunt, directional). Port of `main:app/js/core/recombinase.js`,
//! with the recognition sequences of `main:app/js/data/recombinase-data.js` as `data/recombinase.json`.
//!
//! (The Gateway reactions themselves, with att site detection and the BP and LR products, are in `gateway.rs`; this module keeps
//! the plan-only planner that the JavaScript parity tests pin.)
//!
//! Sources: Cre and loxP: Hoess et al. 1982; Flp and FRT: Senecoff et al. 1985; Gateway: Hartley et al. 2000;
//! topoisomerase cloning: Shuman 1991 (the data file says what was read and when).
//!
//! What recombination does, from the general mechanism: two sites in the same direction on one molecule excise what
//! lies between them (a circle with one site is made, one site stays behind); two sites in opposite directions invert
//! what lies between them; a circle with one site joins a molecule with one site into a single molecule that holds a
//! site at each end of the joined circle (cointegrate). Sites with different spacers do not recombine. Gateway-style
//! sites react only with the same number (1 with 1, 2 with 2). The sequence formed at an att junction is NOT written.
//! Everything is deterministic. A site that spans the origin of a circular sequence is reported and not used.
//!
//! Notes: a function that throws in the JS returns `Err(message)` here; one that returns `{ error }` returns the
//! `Planned::Failed` case. `check_data` reads the keys of the `topo` table in sorted order (the JS in insertion order);
//! the two tables in use list them the same way.

use crate::dna;
use crate::gel::{is_js_space, js_slice, js_trim};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn rc(s: &str) -> String { dna::reverse_complement(s) }

// ── the data ─────────────────────────────────────────────────

/// A recognition site (or att site) with what it was checked against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteDef {
    pub id: String,
    pub system: String,
    pub seq: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arm: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacer: Option<i64>,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<i64>,
    pub verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_against: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_checked: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A topoisomerase-cloning fact (the CACC overhang, the CCCTT site).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopoEntry {
    pub id: String,
    pub seq: String,
    #[serde(rename = "where")]
    pub place: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairs_with: Option<String>,
    pub verified: bool,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub checked_against: Option<String>,
    #[serde(default)]
    pub date_checked: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Topo {
    #[serde(rename = "directionalOverhang")]
    pub directional_overhang: TopoEntry,
    #[serde(rename = "topoisomeraseSite")]
    pub topoisomerase_site: TopoEntry,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Reaction { pub donors: Vec<String>, pub makes: Vec<String>, pub note: String }

#[derive(Debug, Clone, Deserialize)]
pub struct GatewayData { pub reactions: BTreeMap<String, Reaction>, pub numbers: Vec<i64>, pub note: String }

#[derive(Debug, Clone, Deserialize)]
pub struct Data { pub sites: Vec<SiteDef>, pub topo: Topo, pub gateway: GatewayData }

pub fn data() -> &'static Data {
    static D: OnceLock<Data> = OnceLock::new();
    D.get_or_init(|| serde_json::from_str(include_str!("../data/recombinase.json")).expect("recombinase.json is valid"))
}

/// The recognition sequences, with `verified` and the source.
pub fn sites() -> &'static [SiteDef] { &data().sites }
pub fn topo() -> &'static Topo { &data().topo }

/// Whether a site was compared with a source, and what the program says about it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteStatus {
    pub id: String,
    pub verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_against: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_checked: Option<String>,
    pub label: String,
}

pub fn site_status(id: &str) -> Option<SiteStatus> {
    let s = sites().iter().find(|x| x.id == id)?;
    let label = if s.verified {
        format!("checked against {} on {}", s.checked_against.as_deref().unwrap_or("undefined"), s.date_checked.as_deref().unwrap_or("undefined"))
    } else { "not checked against a source".into() };
    Some(SiteStatus { id: id.into(), verified: s.verified, source: s.source.clone(), checked_against: s.checked_against.clone(), date_checked: s.date_checked.clone(), label })
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_none_or(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Problems in a data table: a site marked verified needs a source, what it was compared with and a date (the test uses
/// this on a tampered copy too).
pub fn check_data(d: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let date_ok = |s: &str| { let b = s.as_bytes(); b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() }) };
    let mut need = |what: &str, e: &Value| {
        let verified = e.get("verified");
        if verified == Some(&Value::Bool(true)) {
            let date = e.get("dateChecked").filter(|v| truthy(Some(v))).and_then(|v| v.as_str()).unwrap_or("");
            if !(truthy(e.get("source")) && truthy(e.get("checkedAgainst")) && date_ok(date)) {
                problems.push(format!("{what} is marked verified without a source, what it was checked against and a date"));
            }
        }
        if verified != Some(&Value::Bool(true)) && verified != Some(&Value::Bool(false)) { problems.push(format!("{what} does not say whether it is verified")) }
    };
    for s in d.get("sites").and_then(|s| s.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
        need(s.get("id").and_then(|i| i.as_str()).unwrap_or("undefined"), s);
    }
    if let Some(t) = d.get("topo").and_then(|t| t.as_object()) { for (k, e) in t { need(k, e) } }
    problems
}

fn site_def(id: &str) -> Result<&'static SiteDef, String> {
    sites().iter().find(|x| x.id == id).ok_or_else(|| format!("Unknown site {id}"))
}

/// A planner's answer: what it made, or `{ error }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Planned<T> { Failed { error: String }, Done(T) }

// ── finding sites ────────────────────────────────────────────

/// One site found: its place (`to` is `n` rather than 0 at the very end), the strand it reads on, the bases there, and
/// whether it runs over the origin of a circle.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found { pub site: String, pub from: i64, pub to: i64, pub strand: i32, pub text: String, pub wraps: bool }

/// Every `site_id` in `seq`, on either strand (strand 1 when it reads as defined on the top strand). A circular
/// sequence is also searched across its origin. Errs with the JS message for a site that is not in the table.
pub fn find_sites(seq: &str, site_id: &str, circular: bool) -> Result<Vec<Found>, String> {
    let def = site_def(site_id)?;
    let s = seq.to_uppercase();
    let (n, l) = (s.len(), def.seq.len());
    let text = if circular { format!("{s}{}", js_slice(&s, 0, l as i64 - 1)) } else { s.clone() };
    let (fwd, rev) = (def.seq.as_str(), rc(&def.seq));
    let palin = fwd == rev;
    let mut out = Vec::new();
    let mut i = 0;
    while i + l <= text.len() && i < n {
        let w = &text[i..i + l];
        let wraps = i + l > n;
        let strand = if w == fwd { Some(1) } else if !palin && w == rev { Some(-1) } else { None };
        if let Some(strand) = strand {
            let to = (i + l) % n;
            out.push(Found { site: site_id.into(), from: i as i64, to: if to == 0 { n as i64 } else { to as i64 }, strand, text: w.into(), wraps });
        }
        i += 1;
    }
    Ok(out)
}

fn system_site(system: Option<&str>) -> Result<(&'static str, &'static str, &'static str), String> {
    match system.filter(|s| !s.is_empty()).unwrap_or("cre") {
        "cre" => Ok(("cre", "loxP", "Cre")),
        "flp" => Ok(("flp", "FRT", "Flp")),
        _ => Err("The system is cre or flp.".into()),
    }
}

fn unverified_note(id: &str) -> Option<String> {
    let s = sites().iter().find(|x| x.id == id)?;
    if s.verified { None } else { Some(format!("{id} has not been checked: its sequence was written from memory and not compared with its source.")) }
}

// ── Cre-lox and FLP-FRT ──────────────────────────────────────

/// A molecule a planner works on.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Molecule { pub seq: String, #[serde(default)] pub circular: bool }

/// A product of a recombination: its name, sequence, whether it is a circle, and a note.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Product { pub name: String, pub seq: String, pub circular: bool, #[serde(skip_serializing_if = "Option::is_none")] pub note: Option<String> }

/// What can happen between two sites of one molecule: an excision or an inversion.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub a: usize,
    pub b: usize,
    pub products: Vec<Product>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan { pub system: String, pub site: String, pub sites: Vec<Found>, pub events: Vec<Event>, pub notes: Vec<String> }

/// What Cre (or Flp) can do to `seq`: for every pair of sites, an excision (same direction) or an inversion (opposite).
pub fn recombine_plan(seq: &str, system: Option<&str>, circular: bool) -> Result<Plan, String> {
    let (system, id, name) = system_site(system)?;
    let s = seq.to_uppercase();
    let all = find_sites(&s, id, circular)?;
    let mut notes: Vec<String> = Vec::new();
    let found: Vec<Found> = all.iter().filter(|x| !x.wraps).cloned().collect();
    if let Some(u) = unverified_note(id) { notes.push(u) }
    if all.len() != found.len() {
        notes.push(format!("{} {id} site(s) span the origin and are not used: rotate the sequence so that no site crosses the start.", all.len() - found.len()));
    }
    let mut events = Vec::new();
    for i in 0..found.len() {
        for j in i + 1..found.len() {
            let (a, b) = (&found[i], &found[j]);
            let site = js_slice(&s, a.from, a.to);
            if a.strand == b.strand {
                let between = format!("{}{site}", js_slice(&s, a.to, b.from));
                let kept = if circular { format!("{}{}{site}", js_slice(&s, b.to, i64::MAX), js_slice(&s, 0, a.from)) }
                    else { format!("{}{site}{}", js_slice(&s, 0, a.from), js_slice(&s, b.to, i64::MAX)) };
                events.push(Event { kind: "excision", a: i, b: j, products: vec![
                    Product { name: "excised circle".into(), seq: between, circular: true, note: Some(format!("what lay between the two sites, closed on one {id} site")) },
                    Product { name: if circular { "remaining circle".into() } else { "remaining molecule".into() }, seq: kept, circular, note: Some(format!("one {id} site is left where the two were")) },
                ] });
            } else {
                let inverted = format!("{}{}{}{}{}", js_slice(&s, 0, a.from), js_slice(&s, a.from, a.to), rc(js_slice(&s, a.to, b.from)), js_slice(&s, b.from, b.to), js_slice(&s, b.to, i64::MAX));
                events.push(Event { kind: "inversion", a: i, b: j, products: vec![Product { name: "inverted".into(), seq: inverted, circular, note: Some("the stretch between the two sites is reversed (and complemented); both sites stay".into()) }] });
                if circular { notes.push("On a circle with two opposite sites the stretch between them and the stretch outside are both inverted by the same event; the product shown inverts the one between.".into()) }
            }
        }
    }
    if found.is_empty() { notes.push(format!("No {id} site was found on either strand.")) }
    else if found.len() == 1 { notes.push(format!("One {id} site: {name} alone does nothing to it; with a second molecule that has a site, use integrate.")) }
    if found.len() > 2 { notes.push(format!("{} sites give {} possible events; the enzyme can do any of them and the ones between closer sites are usually favoured (a general observation, not a rule).", found.len(), events.len())) }
    notes.push("Excision and inversion are reversible in the cell: the reaction can run back, so a mixture is expected unless the sites differ.".into());
    Ok(Plan { system: system.into(), site: id.into(), sites: found, events, notes })
}

/// The products of an integration or an exchange.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Products { pub products: Vec<Product>, pub notes: Vec<String> }

/// A circle with one site joins a molecule with one site into a cointegrate with a site at each end of the joined circle.
pub fn integrate(target: &Molecule, donor: &Molecule, system: Option<&str>) -> Result<Planned<Products>, String> {
    let (_, id, _) = system_site(system)?;
    let mut notes = Vec::new();
    let t: Vec<Found> = find_sites(&target.seq, id, target.circular)?.into_iter().filter(|x| !x.wraps).collect();
    let d: Vec<Found> = find_sites(&donor.seq, id, true)?.into_iter().filter(|x| !x.wraps).collect();
    if t.len() != 1 || d.len() != 1 {
        return Ok(Planned::Failed { error: format!("Integration needs exactly one {id} site in the target (found {}) and exactly one in the donor circle (found {}).", t.len(), d.len()) });
    }
    let (ts, ds) = (target.seq.to_uppercase(), donor.seq.to_uppercase());
    let (a, c) = (&t[0], &d[0]);
    let site = js_slice(&ts, a.from, a.to);
    let mut body = format!("{}{}", js_slice(&ds, c.to, i64::MAX), js_slice(&ds, 0, c.from));
    let same = a.strand == c.strand;
    if !same { body = rc(&body) }
    let seq = if target.circular { format!("{site}{body}{site}{}{}", js_slice(&ts, a.to, i64::MAX), js_slice(&ts, 0, a.from)) }
        else { format!("{}{site}{body}{site}{}", js_slice(&ts, 0, a.from), js_slice(&ts, a.to, i64::MAX)) };
    if let Some(u) = unverified_note(id) { notes.push(u) }
    notes.push(if same { "The two sites point the same way, so the donor enters in the direction it is written.".into() } else { "The sites point opposite ways, so the donor enters reversed (reverse complement).".into() });
    notes.push("The product has a site at each end of the inserted circle, so the same enzyme can take it out again; integration is the unfavoured direction unless the sites are changed or the enzyme is removed.".into());
    Ok(Planned::Done(Products { products: vec![Product { name: "cointegrate".into(), seq, circular: target.circular, note: None }], notes }))
}

/// Swaps the cassette between two sites of the target with the one between two sites of the donor.
pub fn exchange(target: &Molecule, donor: &Molecule, system: Option<&str>) -> Result<Planned<Products>, String> {
    let (_, id, _) = system_site(system)?;
    let mut notes = Vec::new();
    let t: Vec<Found> = find_sites(&target.seq, id, target.circular)?.into_iter().filter(|x| !x.wraps).collect();
    let d: Vec<Found> = find_sites(&donor.seq, id, donor.circular)?.into_iter().filter(|x| !x.wraps).collect();
    if t.len() != 2 || d.len() != 2 {
        return Ok(Planned::Failed { error: format!("An exchange needs exactly two {id} sites in each molecule (target {}, donor {}).", t.len(), d.len()) });
    }
    if t[0].strand != t[1].strand || d[0].strand != d[1].strand {
        return Ok(Planned::Failed { error: "The two sites of a molecule must point the same way for an exchange; opposite sites would invert the cassette instead.".into() });
    }
    let (ts, ds) = (target.seq.to_uppercase(), donor.seq.to_uppercase());
    let mut mid = js_slice(&ds, d[0].to, d[1].from).to_string();
    if t[0].strand != d[0].strand { mid = rc(&mid) }
    let (s1, s2) = (js_slice(&ts, t[0].from, t[0].to), js_slice(&ts, t[1].from, t[1].to));
    let seq = format!("{}{s1}{mid}{s2}{}", js_slice(&ts, 0, t[0].from), js_slice(&ts, t[1].to, i64::MAX));
    let mut mid2 = js_slice(&ts, t[0].to, t[1].from).to_string();
    if t[0].strand != d[0].strand { mid2 = rc(&mid2) }
    let (e1, e2) = (js_slice(&ds, d[0].from, d[0].to), js_slice(&ds, d[1].from, d[1].to));
    let seq2 = format!("{}{e1}{mid2}{e2}{}", js_slice(&ds, 0, d[0].from), js_slice(&ds, d[1].to, i64::MAX));
    notes.push("Both molecules carry the same site twice, so an exchange competes with excision of each cassette. In practice the two sites of a molecule are made different (variants with a different spacer, which do not react with each other); this planner assumes that has been done and does not check it.".into());
    if let Some(u) = unverified_note(id) { notes.push(u) }
    Ok(Planned::Done(Products { products: vec![
        Product { name: "target with the donor cassette".into(), seq, circular: target.circular, note: None },
        Product { name: "donor with the target cassette".into(), seq: seq2, circular: donor.circular, note: None },
    ], notes }))
}

// ── Gateway-style ────────────────────────────────────────────

/// An att site placed on a molecule by name (attB1, attP2, attL1, attR2, ...).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GwSite { pub name: String, pub from: i64, pub to: i64 }

/// A molecule for a Gateway plan: its name, sequence and the att sites on it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GwMolecule {
    pub name: String,
    #[serde(default)]
    pub seq: Option<String>,
    #[serde(default)]
    pub circular: bool,
    #[serde(default)]
    pub sites: Vec<GwSite>,
}

/// `{ cls: 'B' | 'P' | 'L' | 'R', number }` for a name that is exactly `att` + class + digits.
fn att_info(name: &str) -> Option<(char, u64)> {
    let rest = name.strip_prefix("att")?;
    let mut ch = rest.chars();
    let cls = ch.next().filter(|c| matches!(c, 'B' | 'P' | 'L' | 'R'))?;
    let digits = ch.as_str();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return None }
    Some((cls, digits.parse().ok()?))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GatewayPlan {
    pub ok: bool,
    pub errors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction: Option<String>,
    pub products: Vec<Value>,
    pub notes: Vec<String>,
}

/// Plans a BP or LR reaction: which molecule is which, whether the insert goes in reversed, and what each product holds.
/// The att junction sequences are not written.
pub fn gateway_plan(reaction: Option<&str>, a: &GwMolecule, b: &GwMolecule) -> GatewayPlan {
    let mut notes: Vec<String> = Vec::new();
    let Some((rx_name, rx)) = reaction.and_then(|r| data().gateway.reactions.get_key_value(r)) else {
        return GatewayPlan { ok: false, errors: vec!["The reaction is BP or LR.".into()], reaction: None, products: vec![], notes };
    };
    let mut errors: Vec<String> = Vec::new();
    let classes_of = |m: &GwMolecule| { let mut v: Vec<char> = Vec::new(); for x in &m.sites { let c = att_info(&x.name).map_or('?', |i| i.0); if !v.contains(&c) { v.push(c) } } v };
    let need: [char; 2] = if rx_name == "BP" { ['B', 'P'] } else { ['L', 'R'] };
    let (ac, bc) = (classes_of(a), classes_of(b));
    let (mut a, mut b) = (a, b);
    if ac.len() == 1 && ac[0] == need[1] && bc.len() == 1 && bc[0] == need[0] { std::mem::swap(&mut a, &mut b) }
    else {
        let (ca, cb) = (classes_of(a), classes_of(b));
        if !(ca.len() == 1 && ca[0] == need[0] && cb.len() == 1 && cb[0] == need[1]) {
            errors.push(format!("A {rx_name} reaction needs one molecule with only att{} sites and one with only att{} sites.", need[0], need[1]));
        }
    }
    for m in [a, b] { for x in &m.sites { if att_info(&x.name).is_none() { errors.push(format!("\"{}\" is not an att site name (attB1, attP2, attL1, attR2 ...).", x.name)) } } }
    let fail = |errors: Vec<String>, notes: Vec<String>| GatewayPlan { ok: false, errors, reaction: None, products: vec![], notes };
    if !errors.is_empty() { return fail(errors, notes) }
    let num = |m: &GwMolecule| -> Vec<u64> { m.sites.iter().map(|x| att_info(&x.name).unwrap().1).collect() };
    let (na, nb) = (num(a), num(b));
    let distinct = |v: &[u64]| { let mut u = v.to_vec(); u.sort(); u.dedup(); u.len() };
    if na.len() != 2 || nb.len() != 2 {
        errors.push(format!("Each molecule needs two sites (found {} and {}); one-site reactions are not planned here.", na.len(), nb.len()));
    } else {
        if distinct(&na) != 2 || distinct(&nb) != 2 { errors.push("The two sites on a molecule must have different numbers (1 and 2), or the insert cannot be kept in one direction.".into()) }
        if !na.iter().all(|n| nb.contains(n)) {
            let join = |v: &[u64]| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" and ");
            errors.push(format!("Sites react only with the same number: {} has {} but {} has {}.", a.name, join(&na), b.name, join(&nb)));
        }
    }
    if !errors.is_empty() { return fail(errors, notes) }
    let sorted = |m: &GwMolecule| { let mut s = m.sites.clone(); s.sort_by_key(|x| x.from); s };
    let (sa, sb) = (sorted(a), sorted(b));
    let seq_a = a.seq.as_deref().unwrap_or("").to_uppercase();
    let seq_b = b.seq.as_deref().unwrap_or("").to_uppercase();
    let insert = js_slice(&seq_a, sa[0].to, sa[1].from).to_string();
    let insert_name = format!("{} between {} and {}", a.name, sa[0].name, sa[1].name);
    let num_of = |x: &GwSite| att_info(&x.name).unwrap().1;
    let flipped = num_of(&sa[0]) != num_of(&sb[0]);
    let made = &rx.makes;
    let lay = |cls: &str, ss: &[GwSite]| -> Vec<String> { ss.iter().map(|x| format!("{cls}{}", num_of(x))).collect() };
    // the product that carries the insert goes into the backbone of molecule b (BP: the donor vector; LR: the destination vector)
    let keep = js_slice(&seq_b, 0, sb[0].from);
    let keep_end = js_slice(&seq_b, sb[1].to, i64::MAX);
    let dropped = js_slice(&seq_b, sb[0].to, sb[1].from);
    let ins = if flipped { rc(&insert) } else { insert.clone() };
    let layout = ["backbone of ".to_string() + &b.name, format!("{}{}", made[0], num_of(&sb[0])), format!("insert ({insert_name}{})", if flipped { ", reversed" } else { "" }), format!("{}{}", made[0], num_of(&sb[1])), "backbone".to_string()].join(" | ");
    let first = json!({
        "name": if rx_name == "BP" { "entry clone" } else { "expression clone" },
        "layout": layout,
        "parts": { "backbone": { "molecule": b.name, "before": keep, "after": keep_end, "circular": b.circular }, "insert": { "molecule": a.name, "seq": ins, "reversed": flipped, "label": insert_name }, "sites": lay(&made[0], &sb) },
        "sequence": null,
        "note": format!("The sequence at the two {} junctions is formed by the reaction and is not written here; the backbone and the insert are exactly as given.", made[0]),
    });
    let second = json!({
        "name": "by-product",
        "layout": format!("backbone of {} | {}", a.name, lay(&made[1], &sa).join(" | ")),
        "parts": { "removed": { "molecule": b.name, "seq": dropped, "label": format!("the stretch of {} between its sites (for example a counter-selection gene)", b.name) } },
        "sequence": null,
        "note": format!("Carries what lay between the sites of {}; it is lost when the right selection is used.", b.name),
    });
    if flipped { notes.push("The site numbers pair in the opposite order along the two molecules, so the insert enters reversed relative to how it is written.".into()) }
    notes.push(data().gateway.note.clone());
    notes.push(format!("{}.", rx.note));
    notes.push("Site sequences: attB1 and attB2 are in the data file with their source; attP, attL and attR are not stated anywhere in CloneBio (the copies read differed), so no product sequence that contains one is written.".into());
    GatewayPlan { ok: true, errors: vec![], reaction: Some(rx_name.clone()), products: vec![first, second], notes }
}

/// Gene-specific primers with attB tails.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AttbPrimers {
    pub fwd: String,
    pub rev: String,
    #[serde(rename = "fwdTail")]
    pub fwd_tail: String,
    #[serde(rename = "revTail")]
    pub rev_tail: String,
    pub junction: Value,
    pub notes: Vec<String>,
}

fn acgt_only(s: Option<&str>) -> String { s.unwrap_or("").to_uppercase().chars().filter(|c| matches!(c, 'A' | 'C' | 'G' | 'T')).collect() }

/// attB primers: each gene-specific primer gets the tail of attB1 (forward) and attB2 (reverse), or the site numbers
/// given in `sites`. Errs for a site that is not in the table.
pub fn attb_primers(fwd: Option<&str>, rev: Option<&str>, sites_used: Option<[i64; 2]>) -> Result<Planned<AttbPrimers>, String> {
    let (f, r) = (acgt_only(fwd), acgt_only(rev));
    let nums = sites_used.unwrap_or([1, 2]);
    let b1 = site_def(&format!("attB{}", nums[0]))?;
    let b2 = site_def(&format!("attB{}", nums[1]))?;
    if f.is_empty() || r.is_empty() { return Ok(Planned::Failed { error: "Give the gene-specific forward and reverse primer sequences.".into() }) }
    let mut notes = Vec::new();
    for b in [b1, b2] {
        notes.push(if b.verified {
            format!("{} was compared with {} and the supplier primer table on {}.", b.id, b.source.as_deref().unwrap_or("undefined"), b.date_checked.as_deref().unwrap_or("undefined"))
        } else { format!("{} has not been checked against its source.", b.id) });
    }
    notes.push("The reading frame across an attB junction is not worked out here: count the bases between the site and the start codon and check the frame yourself.".into());
    Ok(Planned::Done(AttbPrimers {
        fwd: format!("{}{f}", b1.seq), rev: format!("{}{r}", b2.seq), fwd_tail: b1.seq.clone(), rev_tail: b2.seq.clone(),
        junction: json!({ "fwdTailLengthMod3": b1.seq.len() % 3, "revTailLengthMod3": b2.seq.len() % 3 }), notes,
    }))
}

// ── topoisomerase-type ends ──────────────────────────────────

/// The primers a topoisomerase plan ends up with.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TopoPrimers { pub fwd: String, pub rev: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TopoPlan {
    pub ok: bool,
    pub kind: String,
    pub polymerase: String,
    pub steps: Vec<String>,
    pub warnings: Vec<String>,
    #[serde(rename = "insertForward")]
    pub insert_forward: String,
    #[serde(rename = "insertReverse")]
    pub insert_reverse: String,
    pub primers: TopoPrimers,
    pub sites: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum TopoOutcome { Plan(TopoPlan), Failed { ok: bool, error: String } }

/// Plans TA, blunt or directional (CACC) topoisomerase cloning of a PCR product. `kind` is `ta`, `blunt` or `directional`;
/// `polymerase` is `proofreading` or anything else for a non-proofreading one.
pub fn topo_plan(kind: Option<&str>, seq: Option<&str>, fwd: Option<&str>, rev: Option<&str>, polymerase: Option<&str>) -> TopoOutcome {
    let failed = |e: &str| TopoOutcome::Failed { ok: false, error: e.into() };
    let seq = acgt_only(seq);
    let kind = match kind { Some(k @ ("ta" | "blunt" | "directional")) => k, _ => return failed("The kind is ta, blunt or directional.") };
    if seq.is_empty() { return failed("Give the insert (PCR product) sequence.") }
    let proofreading = polymerase == Some("proofreading");
    let (fwd, rev) = (acgt_only(fwd), acgt_only(rev));
    let ov = &topo().directional_overhang;
    let mut primers = TopoPrimers { fwd: fwd.clone(), rev: rev.clone() };
    let (mut steps, mut warnings) = (Vec::<String>::new(), Vec::<String>::new());
    if kind == "ta" {
        if proofreading { warnings.push("A proofreading polymerase leaves blunt ends, which a TA vector cannot take. Add a single A to the 3′ ends first (a short incubation with a non-proofreading polymerase and dATP), or use a blunt vector.".into()) }
        else { steps.push("A non-proofreading polymerase usually leaves a single A at each 3′ end, which pairs with the T overhang of a TA vector. Use the product soon after the reaction: the A is lost with time and with some purification steps.".into()) }
        steps.push("The product can enter in either direction. Screen the clones by PCR with one vector primer and one insert primer, or by a digest, to find the direction you want.".into());
    } else if kind == "blunt" {
        if !proofreading { warnings.push("A non-proofreading polymerase adds a 3′ A to many ends; a blunt vector wants blunt ends. Use a proofreading polymerase or trim the A.".into()) }
        else { steps.push("A proofreading polymerase leaves blunt ends, which is what a blunt vector takes.".into()) }
        steps.push("Blunt ends enter in either direction; screen for direction as above. Primers need no 5′ phosphate for a topoisomerase vector.".into());
    } else {
        if !proofreading { warnings.push("Directional cloning wants blunt ends: use a proofreading polymerase.".into()) }
        if fwd.is_empty() { warnings.push("No forward primer was given, so the CACC overhang cannot be checked.".into()) }
        else if fwd.starts_with(&ov.seq) { steps.push(format!("The forward primer already starts with {}.", ov.seq)) }
        else {
            primers.fwd = format!("{}{fwd}", ov.seq);
            steps.push(format!("Add {} to the 5′ end of the forward primer: {}. {} pairs with the vector overhang {}.", ov.seq, primers.fwd, ov.id, ov.pairs_with.as_deref().unwrap_or("undefined")));
        }
        if !rev.is_empty() && rev.starts_with(&ov.seq) { warnings.push(format!("The reverse primer starts with {} too, which would let the insert enter backwards.", ov.seq)) }
        let l = ov.seq.len() as i64;
        if js_slice(&seq, -l, i64::MAX) == ov.seq || js_slice(&rc(&seq), -l, i64::MAX) == ov.seq {
            warnings.push(format!("The insert ends in {} at its 3′ end, which can also pair with the vector overhang and let it enter backwards.", ov.seq));
        }
        steps.push(if ov.verified {
            format!("The overhang {} is the one in the supplier manual (checked {}); confirm it against the documentation of the vector you use.", ov.seq, ov.date_checked.as_deref().unwrap_or("undefined"))
        } else { format!("The overhang {} has not been checked against a source; confirm it against the vector's own documentation.", ov.seq) });
    }
    let insert_forward = if kind == "directional" && !seq.starts_with(&ov.seq) { format!("{}{seq}", ov.seq) } else { seq.clone() };
    let t = &topo().topoisomerase_site;
    TopoOutcome::Plan(TopoPlan {
        ok: true, kind: kind.into(), polymerase: if proofreading { "proofreading".into() } else { "taq".into() }, steps, warnings,
        insert_forward, insert_reverse: rc(&seq), primers,
        sites: json!({ "topoisomerase": format!("{}{}", t.seq, if t.verified { "" } else { " (not checked against a source)" }) }),
    })
}

// ── sites taken from feature annotations ─────────────────────

/// A feature as the document holds it: a name (or label) and a plain range.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FeatureIn {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub from: Option<f64>,
    #[serde(default)]
    pub to: Option<f64>,
    #[serde(default)]
    pub strand: Option<i64>,
}

/// A document as the site finder reads it.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DocIn {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub seq: Option<String>,
    #[serde(default)]
    pub circular: bool,
    #[serde(default)]
    pub features: Vec<FeatureIn>,
}

/// A recombination site found among the features.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FeatureSite { pub name: String, pub from: i64, pub to: i64, pub strand: i32, pub matches: Option<bool> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FeatureSites { pub att: Vec<FeatureSite>, pub lox: Vec<FeatureSite>, pub frt: Vec<FeatureSite>, pub skipped: Vec<String>, pub notes: Vec<String> }

/// `^att([BPLR])(\d+)$` without regard to case: the canonical name, `att` + upper-case class + digits.
fn att_rule(label: &str) -> Option<String> {
    let b = label.as_bytes();
    if b.len() < 5 || !b[..3].eq_ignore_ascii_case(b"att") { return None }
    let cls = (b[3] as char).to_ascii_uppercase();
    if !matches!(cls, 'B' | 'P' | 'L' | 'R') || !b[4..].iter().all(|c| c.is_ascii_digit()) { return None }
    Some(format!("att{cls}{}", &label[4..]))
}
/// `^lox\s*-?p$` without regard to case.
fn lox_rule(label: &str) -> bool {
    let l = label.to_ascii_lowercase();
    let Some(rest) = l.strip_prefix("lox") else { return false };
    let rest = rest.trim_start_matches(is_js_space);
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    rest == "p"
}

/// att, lox and FRT sites named in the feature annotations of a document. The name (or label) must be the site name on
/// its own (attB1, attL2, loxP, FRT; any case); a feature with a longer name is not read as a site. A site that has a
/// sequence in the data file is compared with the bases under the feature (`matches` true or false, either strand); a
/// feature that disagrees is still returned so the person sees it, and gets a note. A site without a stored sequence
/// (attP, attL, attR) has `matches: None`.
pub fn sites_from_features(doc: Option<&DocIn>) -> FeatureSites {
    let mut out = FeatureSites { att: vec![], lox: vec![], frt: vec![], skipped: vec![], notes: vec![] };
    let Some(doc) = doc else { return out };
    let seq = doc.seq.as_deref().unwrap_or("").to_uppercase();
    let n = seq.len() as f64;
    for f in &doc.features {
        let label = js_trim(f.name.as_deref().filter(|s| !s.is_empty()).or(f.label.as_deref()).unwrap_or("")).to_string();
        // the three rules in order: att, lox, FRT
        let rule: Option<(usize, String)> = if let Some(c) = att_rule(&label) { Some((0, c)) }
            else if lox_rule(&label) { Some((1, "loxP".into())) }
            else if label.eq_ignore_ascii_case("frt") { Some((2, "FRT".into())) } else { None };
        let Some((which, name)) = rule else { continue };
        let ok_int = |v: Option<f64>| v.filter(|x| x.is_finite() && x.fract() == 0.0);
        let (from, to) = (ok_int(f.from), ok_int(f.to));
        let (Some(from), Some(to)) = (from, to) else { out.skipped.push(format!("{label}: its location is not a plain range inside the sequence")); continue };
        if from < 0.0 || to > n || from >= to { out.skipped.push(format!("{label}: its location is not a plain range inside the sequence")); continue }
        let def = sites().iter().find(|x| x.id == name);
        let mut matches = None;
        let mut strand = if f.strand == Some(-1) { -1 } else { 1 };
        if let Some(def) = def {
            let text = js_slice(&seq, from as i64, to as i64);
            let m = text == def.seq || text == rc(&def.seq);
            matches = Some(m);
            if m { strand = if text == def.seq { 1 } else { -1 } }
            else { out.notes.push(format!("{label} ({}..{}) does not read as {} on either strand: the bases under it differ from the stored sequence.", from as i64 + 1, to as i64, def.id)) }
        }
        let site = FeatureSite { name, from: from as i64, to: to as i64, strand, matches };
        match which { 0 => out.att.push(site), 1 => out.lox.push(site), _ => out.frt.push(site) }
    }
    for v in [&mut out.att, &mut out.lox, &mut out.frt] { v.sort_by_key(|x| x.from) }
    out
}

/// A document as a Gateway plan molecule: its att sites come from its feature annotations.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GatewayMolecule { pub name: String, pub seq: String, pub circular: bool, pub sites: Vec<GwSiteOut>, pub notes: Vec<String>, pub skipped: Vec<String> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GwSiteOut { pub name: String, pub from: i64, pub to: i64 }

pub fn gateway_molecule(doc: Option<&DocIn>) -> GatewayMolecule {
    let f = sites_from_features(doc);
    GatewayMolecule {
        name: doc.and_then(|d| d.name.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "molecule".into()),
        seq: doc.and_then(|d| d.seq.clone()).unwrap_or_default(),
        circular: doc.is_some_and(|d| d.circular),
        sites: f.att.iter().map(|x| GwSiteOut { name: x.name.clone(), from: x.from, to: x.to }).collect(),
        notes: f.notes, skipped: f.skipped,
    }
}
