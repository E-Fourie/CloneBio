//! Golden Gate overhang fidelity: how well a set of four-base overhangs keeps each part joining only its true neighbour,
//! and the design of a good set. Port of `main:app/js/core/fidelity.js`, with the measured ligation counts of
//! `main:app/js/data/ligation-data.js` as `data/ligation.json`.
//!
//! Formula (Potapov et al. 2018, ACS Synth Biol 7:2665, doi:10.1021/acssynbio.8b00333): the fidelity of one overhang is
//! the share of its ligation events that pair with its true partner, correct / (correct + all incorrect), where
//! "incorrect" counts every pairing with the other overhangs of the set and their reverse complements; the fidelity of a
//! whole assembly is the product over its junctions.
//!
//! DATA: the affinity of two overhangs comes from the measured counts of Pryor et al. 2020 (T4 DNA ligase in a cycled
//! Golden Gate reaction, one table per enzyme) and says so (`basis: "measured"`). If a table has no counts the module
//! falls back to a structural model and every result says so (`basis: "placeholder"`).
//!
//! Conventions: an overhang is four bases, written 5' to 3' on the top strand of the joint. Its true partner is its
//! reverse complement. The pair weight of overhang x against overhang y is the product over positions k of w(x[k], y[3-k]).

use crate::dna;
use crate::gel::js_or_cmp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// Set fidelity below these is reported as a risk (a rule of thumb).
pub const LIMIT_MEDIUM: f64 = 0.9;
pub const LIMIT_HIGH: f64 = 0.8;

/// The weights of one base pairing in the fallback model (not measured).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Model { pub wc: f64, pub wobble: f64, pub mismatch: f64 }

/// What a table says about itself. `enzyme` and `condition` are `None` when empty.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Meta { pub verified: bool, pub enzyme: Option<String>, pub condition: Option<String>, pub citation: Option<String> }

/// Ligation counts: a full 256 x 256 matrix (the measured tables) or a sparse map (a table made by hand).
#[derive(Debug, Clone)]
pub enum Counts {
    Matrix { index: Arc<HashMap<String, usize>>, cells: Arc<Vec<f64>> },
    Map(HashMap<String, HashMap<String, f64>>),
}

impl Counts {
    /// The count of overhang `x` with `y`, or None when the table has no such cell.
    pub fn get(&self, x: &str, y: &str) -> Option<f64> {
        match self {
            Counts::Matrix { index, cells } => { let (i, j) = (*index.get(x)?, *index.get(y)?); Some(cells[i * index.len() + j]) }
            Counts::Map(m) => m.get(x)?.get(y).copied(),
        }
    }
}

/// A table of ligation counts for one enzyme (or a hand-made one) with its fallback model.
#[derive(Debug, Clone)]
pub struct Table { pub meta: Option<Meta>, pub model: Option<Model>, pub counts: Option<Counts> }

impl Table {
    /// Reads a table written as the JS has it: `{ meta: { verified, enzyme, condition, source: { citation } }, model, counts: { x: { y: n } } }`.
    pub fn from_json(v: &Value) -> Table {
        let text = |x: Option<&Value>| x.and_then(|s| s.as_str()).filter(|s| !s.is_empty()).map(String::from);
        let meta = v.get("meta").filter(|m| m.is_object()).map(|m| Meta {
            verified: match m.get("verified") { Some(Value::Bool(b)) => *b, Some(Value::Null) | None => false, Some(Value::String(s)) => !s.is_empty(), Some(Value::Number(n)) => n.as_f64() != Some(0.0), Some(_) => true },
            enzyme: text(m.get("enzyme")),
            condition: text(m.get("condition")),
            citation: text(m.get("source").and_then(|s| s.get("citation"))),
        });
        let model = v.get("model").and_then(|m| serde_json::from_value(m.clone()).ok());
        let counts = v.get("counts").and_then(|c| c.as_object()).map(|rows| {
            Counts::Map(rows.iter().map(|(x, r)| (x.clone(), r.as_object().map(|r| r.iter().filter_map(|(y, n)| n.as_f64().map(|n| (y.clone(), n))).collect()).unwrap_or_default())).collect())
        });
        Table { meta, model, counts }
    }
}

/// One entry of the table list: which enzyme names pick it.
#[derive(Deserialize)]
struct SetInfo { id: String, names: Vec<String> }

#[derive(Deserialize)]
struct SetData { meta: SetMeta, matrix: Vec<Vec<f64>> }

#[derive(Deserialize)]
struct SetMeta { enzyme: String, condition: String, source: SetSource }

#[derive(Deserialize)]
struct SetSource { citation: String }

#[derive(Deserialize)]
struct LigationFile { order: Vec<String>, model: Model, list: Vec<SetInfo>, sets: HashMap<String, SetData> }

struct Ligation { list: Vec<(SetInfo, Table)> }

fn ligation() -> &'static Ligation {
    static L: OnceLock<Ligation> = OnceLock::new();
    L.get_or_init(|| {
        let f: LigationFile = serde_json::from_str(include_str!("../data/ligation.json")).expect("ligation.json is valid");
        let index: Arc<HashMap<String, usize>> = Arc::new(f.order.iter().enumerate().map(|(i, s)| (s.clone(), i)).collect());
        let mut sets = f.sets;
        let list = f.list.into_iter().map(|info| {
            let d = sets.remove(&info.id).expect("every listed set has data");
            let cells: Vec<f64> = d.matrix.into_iter().flatten().collect();
            let table = Table {
                meta: Some(Meta { verified: true, enzyme: Some(d.meta.enzyme), condition: Some(d.meta.condition), citation: Some(d.meta.source.citation) }),
                model: Some(f.model),
                counts: Some(Counts::Matrix { index: index.clone(), cells: Arc::new(cells) }),
            };
            (info, table)
        }).collect();
        Ligation { list }
    })
}

/// The table most people use (BsaI), which stands in when an enzyme has none of its own.
pub fn default_table() -> &'static Table { &ligation().list[0].1 }

/// The enzyme named in an assembly picks its own table; None when there is none for it.
pub fn for_enzyme(name: &str) -> Option<&'static Table> {
    if name.is_empty() { return Some(default_table()) }
    let norm = |s: &str| -> String { s.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect() };
    let want = norm(name);
    let l = ligation();
    for (info, t) in &l.list { if info.names.iter().any(|n| norm(n) == want) { return Some(t) } }
    for (info, t) in &l.list { if info.names.iter().any(|n| want.starts_with(&norm(n))) { return Some(t) } }
    None
}

/// Which table to use: one given outright, else the enzyme's own, else the usual one (and `substituted` says so).
#[derive(Debug, Clone, Copy, Default)]
pub struct Opts<'a> { pub data: Option<&'a Table>, pub enzyme: Option<&'a str> }

struct Picked<'a> { data: &'a Table, asked: Option<String>, substituted: bool }

fn table_for<'a>(opts: &Opts<'a>) -> Picked<'a> {
    if let Some(d) = opts.data { return Picked { data: d, asked: None, substituted: false } }
    let asked = opts.enzyme.filter(|e| !e.is_empty());
    if let Some(a) = asked {
        if let Some(d) = for_enzyme(a) { return Picked { data: d, asked: Some(a.to_string()), substituted: false } }
    }
    Picked { data: default_table(), asked: asked.map(String::from), substituted: asked.is_some() }
}

/// "measured" when the table has verified counts, otherwise "placeholder" (an estimate from the pairing model).
pub fn basis_of(d: &Table) -> &'static str {
    match &d.meta { Some(m) if m.verified && d.counts.is_some() => "measured", _ => "placeholder" }
}

pub const PLACEHOLDER_TEXT: &str = "An estimate from a simple pairing model, not measured data: no measured table has been entered for this.";

/// The sentence that says where a table's numbers came from.
pub fn basis_text_of(d: &Table) -> String {
    if basis_of(d) != "measured" { return PLACEHOLDER_TEXT.into() }
    let m = d.meta.as_ref().unwrap();
    let mut s = String::from("From measured ligation counts");
    if let Some(c) = &m.condition { s.push_str(&format!(" for {c}")) }
    if let Some(c) = &m.citation { s.push_str(&format!(" ({c})")) }
    s.push('.');
    s
}

/// The text for each basis: `(measured, placeholder)`, the measured one being for the usual table.
pub fn basis_texts() -> (String, &'static str) { (basis_text_of(default_table()), PLACEHOLDER_TEXT) }

/// All 256 four-base overhangs in the order A, C, G, T.
pub fn all() -> &'static [String] {
    static A: OnceLock<Vec<String>> = OnceLock::new();
    A.get_or_init(|| {
        let mut out = Vec::with_capacity(256);
        for a in "ACGT".chars() { for b in "ACGT".chars() { for c in "ACGT".chars() { for d in "ACGT".chars() { out.push(format!("{a}{b}{c}{d}")) } } } }
        out
    })
}

fn rc(s: &str) -> String { dna::reverse_complement(s) }
fn four(x: &str) -> bool { x.len() == 4 && x.bytes().all(|b| matches!(b, b'A' | b'C' | b'G' | b'T')) }
/// A usable overhang: four bases that do not read the same on both strands.
pub fn usable(x: &str) -> bool { four(x) && x != rc(x) }
fn canonical(x: &str) -> String { let r = rc(x); if x < r.as_str() { x.to_string() } else { r } }

fn is_wobble(a: u8, b: u8) -> bool { (a == b'G' && b == b'T') || (a == b'T' && b == b'G') }

/// The signal of overhang `x` meeting overhang `y` (both 5' to 3'); the pair that belongs together is y = rc(x).
pub fn affinity(x: &str, y: &str, d: Option<&Table>) -> f64 {
    let d = d.unwrap_or_else(|| default_table());
    let measured = d.counts.is_some() && d.meta.as_ref().is_some_and(|m| m.verified);
    if measured {
        return d.counts.as_ref().and_then(|c| c.get(x, y)).unwrap_or(0.0);
    }
    let m = d.model.unwrap_or(Model { wc: 1.0, wobble: 0.15, mismatch: 0.01 });
    let (xb, yb) = (x.as_bytes(), y.as_bytes());
    let mut w = 1.0;
    for k in 0..4 {
        let (a, b) = (xb[k], yb[3 - k]);
        w *= if dna::complement_base(a) == b { m.wc } else if is_wobble(a, b) { m.wobble } else { m.mismatch };
    }
    w
}

/// A problem found in a set of overhangs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem { pub code: &'static str, pub overhang: String, pub message: String }

/// The overhangs upper-cased, and the problems found in them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checked { pub list: Vec<String>, pub problems: Vec<Problem> }

pub fn check(set: &[String]) -> Checked {
    let list: Vec<String> = set.iter().map(|x| x.to_uppercase()).collect();
    let mut problems = Vec::new();
    for (i, x) in list.iter().enumerate() {
        if !four(x) { problems.push(Problem { code: "not-four-bases", overhang: x.clone(), message: format!("The overhang {x} is not four bases of A, C, G and T.") }) }
        else if *x == rc(x) { problems.push(Problem { code: "palindrome", overhang: x.clone(), message: format!("{x} reads the same on both strands, so it can join to itself.") }) }
        for (j, y) in list.iter().enumerate() {
            if j <= i || !four(x) || !four(y) { continue }
            if x == y { problems.push(Problem { code: "repeated", overhang: x.clone(), message: format!("{x} is used at more than one joint.") }) }
            else if *x == rc(y) { problems.push(Problem { code: "reverse-complement", overhang: x.clone(), message: format!("{x} and {y} are reverse complements of each other, so they pair with each other.") }) }
        }
    }
    Checked { list, problems }
}

/// One of the worst pairings of an overhang, and its share of that overhang's signal.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Worst { pub partner: String, pub share: f64 }

/// The fidelity of one overhang in a set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Junction { pub overhang: String, pub fidelity: f64, pub correct: f64, pub wrong: f64, pub worst: Vec<Worst> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetFidelity {
    pub fidelity: f64,
    pub junctions: Vec<Junction>,
    pub problems: Vec<Problem>,
    pub basis: &'static str,
    #[serde(rename = "basisText")]
    pub basis_text: String,
    pub enzyme: Option<String>,
    #[serde(rename = "askedEnzyme")]
    pub asked_enzyme: Option<String>,
    pub substituted: bool,
    pub condition: Option<String>,
    pub weakest: Option<Junction>,
    #[serde(rename = "rawProduct", skip_serializing_if = "Option::is_none")]
    pub raw_product: Option<f64>,
}

/// Fidelity of each overhang of `set` and of the whole set. A set with a problem has fidelity 0 (and its raw product is
/// still given); a set with an overhang that is not four bases is not worked out at all.
pub fn set_fidelity(set: &[String], opts: &Opts) -> SetFidelity {
    let picked = table_for(opts);
    let d = picked.data;
    let Checked { list, problems } = check(set);
    let basis = basis_of(d);
    let measured_with = d.meta.as_ref().and_then(|m| m.enzyme.clone());
    let stand_in = if picked.substituted && basis == "measured" {
        format!(" No counts have been measured for {}, so this is the table for {} standing in; treat it as a guide, not a measurement of {}.",
            picked.asked.as_deref().unwrap_or(""), measured_with.as_deref().unwrap_or("null"), picked.asked.as_deref().unwrap_or(""))
    } else { String::new() };
    let mut out = SetFidelity {
        fidelity: 0.0, junctions: Vec::new(), problems: Vec::new(), basis, basis_text: format!("{}{stand_in}", basis_text_of(d)),
        enzyme: measured_with, asked_enzyme: picked.asked.clone(), substituted: !stand_in.is_empty(),
        condition: d.meta.as_ref().and_then(|m| m.condition.clone()), weakest: None, raw_product: None,
    };
    if problems.iter().any(|p| p.code == "not-four-bases") { out.problems = problems; return out }
    let mut ends: Vec<String> = Vec::new();
    for x in list.iter().cloned().chain(list.iter().map(|x| rc(x))) { if !ends.contains(&x) { ends.push(x) } }
    let mut product = 1.0;
    for o in &list {
        let correct = affinity(o, &rc(o), Some(d));
        let wrongs: Vec<(String, f64)> = ends.iter().filter(|y| **y != rc(o)).map(|y| (y.clone(), affinity(o, y, Some(d)))).collect();
        let wrong = wrongs.iter().fold(0.0, |s, x| s + x.1);
        let f = if correct + wrong > 0.0 { correct / (correct + wrong) } else { 0.0 };
        let mut ranked: Vec<&(String, f64)> = wrongs.iter().filter(|x| x.1 > 0.0).collect();
        ranked.sort_by(|a, b| js_or_cmp(b.1 - a.1).unwrap_or_else(|| if a.0 < b.0 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater }));
        let worst = ranked.into_iter().take(3).map(|x| Worst { partner: x.0.clone(), share: x.1 / (correct + wrong) }).collect();
        out.junctions.push(Junction { overhang: o.clone(), fidelity: f, correct, wrong, worst });
        product *= f;
    }
    out.fidelity = if problems.is_empty() { product } else { 0.0 };
    out.raw_product = Some(product);
    let mut weakest: Option<&Junction> = None;
    for j in &out.junctions { if weakest.is_none_or(|b| j.fidelity < b.fidelity) { weakest = Some(j) } }
    out.weakest = weakest.cloned();
    out.problems = problems;
    out
}

/// A plain-language risk level for a set fidelity: "high", "medium" or "low".
pub fn risk(f: f64) -> &'static str { if f < LIMIT_HIGH { "high" } else if f < LIMIT_MEDIUM { "medium" } else { "low" } }

/// Options for `design_set`: overhangs to keep, overhangs to avoid, and how many improvement passes to make (3).
#[derive(Debug, Clone, Default)]
pub struct DesignOpts<'a> { pub fixed: Vec<String>, pub exclude: Vec<String>, pub passes: Option<u32>, pub table: Opts<'a> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Designed { pub set: Vec<String>, pub fidelity: f64, pub result: SetFidelity }

/// Best set of `n` overhangs found by a greedy build then single swaps; deterministic. Fixed overhangs stay.
pub fn design_set(n: usize, opts: &DesignOpts) -> Designed {
    let fixed: Vec<String> = opts.fixed.iter().map(|x| x.to_uppercase()).collect();
    let mut banned: Vec<String> = Vec::new();
    for x in opts.exclude.iter().map(|x| x.to_uppercase()) { banned.push(rc(&x)); banned.push(x) }
    for f in &fixed { banned.push(f.clone()); banned.push(rc(f)) }
    let pool: Vec<&String> = all().iter().filter(|x| usable(x) && **x == canonical(x) && !banned.contains(x)).collect();
    let score = |set: &[String]| { let r = set_fidelity(set, &opts.table); if r.problems.is_empty() { r.raw_product.unwrap_or(f64::NAN) } else { -1.0 } };
    let mut set = fixed.clone();
    if n < fixed.len() {
        let head = &fixed[..n];
        return Designed { set: head.to_vec(), fidelity: score(head), result: set_fidelity(head, &opts.table) };
    }
    let taken = |set: &[String], c: &str| set.iter().any(|s| s == c) || set.iter().any(|s| *s == rc(c));
    while set.len() < n {
        let mut best: Option<(&String, f64)> = None;
        for c in &pool {
            if taken(&set, c) { continue }
            let mut t = set.clone();
            t.push((*c).clone());
            let s = score(&t);
            if best.is_none_or(|b| s > b.1 + 1e-12) { best = Some((c, s)) }
        }
        match best { Some((c, _)) => set.push(c.clone()), None => break }
    }
    for _pass in 0..opts.passes.unwrap_or(3) {
        let mut improved = false;
        for i in fixed.len()..set.len() {
            let mut cur = score(&set);
            for c in &pool {
                if taken(&set, c) { continue }
                let mut t = set.clone();
                t[i] = (*c).clone();
                let s = score(&t);
                if s > cur + 1e-12 { set[i] = (*c).clone(); cur = s; improved = true }
            }
        }
        if !improved { break }
    }
    let result = set_fidelity(&set, &opts.table);
    Designed { fidelity: result.fidelity, set, result }
}

/// Where a joint's four bases start, the overhang read there, and the split point it was chosen for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice { pub position: i64, pub overhang: String, pub target: i64 }

/// Options for `design_junctions`: how far a joint may move (8), overhangs already in use, the beam width (24).
#[derive(Debug, Clone, Default)]
pub struct JunctionOpts<'a> { pub window: Option<i64>, pub fixed: Vec<String>, pub beam: Option<usize>, pub table: Opts<'a> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Junctions { pub choices: Vec<Choice>, pub fidelity: f64, pub result: SetFidelity }

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum JunctionsOutcome { Ok(Junctions), Err { error: String } }

/// Chooses the overhang for each requested split point of a sequence. `positions` are 0-based indexes where a joint's four
/// bases start (the top-strand overhang is `seq[p..p + 4]`); each may move by up to `window` bases either way. The overhang
/// is read from the sequence so no base changes. Returns the choices and the set's fidelity, or an error.
pub fn design_junctions(seq: &str, positions: &[i64], opts: &JunctionOpts) -> JunctionsOutcome {
    let window = opts.window.unwrap_or(8);
    let beam_width = opts.beam.unwrap_or(24);
    let s = seq.to_uppercase();
    let fixed: Vec<String> = opts.fixed.iter().map(|x| x.to_uppercase()).collect();
    let len = s.len() as i64;
    let mut cands: Vec<Vec<Choice>> = Vec::new();
    for &p in positions {
        let mut list = Vec::new();
        let mut q = (p - window).max(0);
        while q <= (len - 4).min(p + window) {
            let oh = s.get(q as usize..q as usize + 4).unwrap_or("");
            if usable(oh) && !fixed.iter().any(|f| f == oh) && !fixed.iter().any(|f| *f == rc(oh)) { list.push(Choice { position: q, overhang: oh.to_string(), target: p }) }
            q += 1;
        }
        list.sort_by(|a, b| (a.position - a.target).abs().cmp(&(b.position - b.target).abs()).then(a.position.cmp(&b.position)));
        cands.push(list);
    }
    if cands.iter().any(|c| c.is_empty()) { return JunctionsOutcome::Err { error: format!("No usable four-base overhang lies within {window} bases of one of the split points.") } }
    struct Beam { picks: Vec<Choice>, score: f64 }
    let mut beam = vec![Beam { picks: vec![], score: 1.0 }];
    for list in &cands {
        let mut next: Vec<Beam> = Vec::new();
        for b in &beam {
            for c in list {
                let taken: Vec<&String> = b.picks.iter().map(|x| &x.overhang).collect();
                if taken.iter().any(|t| **t == c.overhang) || taken.iter().any(|t| **t == rc(&c.overhang)) { continue }
                // joints must also be in order and apart: the next joint starts at least 4 bases after the previous one
                if let Some(prev) = b.picks.last() { if c.position < prev.position + 4 { continue } }
                let mut picks = b.picks.clone();
                picks.push(c.clone());
                let all_set: Vec<String> = fixed.iter().cloned().chain(picks.iter().map(|x| x.overhang.clone())).collect();
                let r = set_fidelity(&all_set, &opts.table);
                next.push(Beam { picks, score: r.raw_product.unwrap_or(f64::NAN) });
            }
        }
        let key = |b: &Beam| b.picks.iter().map(|x| (1_000_000 + x.position).to_string()).collect::<Vec<_>>().join(",");
        next.sort_by(|a, b| js_or_cmp(b.score - a.score).unwrap_or_else(|| key(a).cmp(&key(b))));
        next.truncate(beam_width);
        beam = next;
        if beam.is_empty() { return JunctionsOutcome::Err { error: "The split points are too close together or too few distinct overhangs exist among them.".into() } }
    }
    let best = &beam[0];
    let all_set: Vec<String> = fixed.iter().cloned().chain(best.picks.iter().map(|x| x.overhang.clone())).collect();
    let result = set_fidelity(&all_set, &opts.table);
    JunctionsOutcome::Ok(Junctions { choices: best.picks.clone(), fidelity: result.fidelity, result })
}
