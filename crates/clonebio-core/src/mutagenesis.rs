//! Site-directed mutagenesis: which method suits a change, the primers for each method, and a saturation wizard.
//! Port of `main:app/js/core/mutagenesis.js`.
//!
//! A change is one of (all coordinates 0-based, half-open as everywhere in CloneBio):
//!   substitution  `{ from, to, replacement }`  bases `[from, to)` become `replacement` (may contain IUPAC codes)
//!   deletion      `{ from, to }`               bases `[from, to)` are removed
//!   insertion     `{ at, insert }`             `insert` goes in before base `at`
//!
//! Methods (geometry): `overlapping` (a pair of complementary primers, each carrying the change between two
//! annealing flanks), `back-to-back` (two primers side by side pointing away from the change; the ends of the
//! product are joined by ligation), `inverse` (the same geometry; for an insertion of 15 or more bases both 5' tails
//! carry the whole insertion so the ends join by their overlap, without a ligase), `single-primer` (one primer copied
//! around the plasmid; yield builds up linearly). The method scores are rules of thumb; they rank, they do not promise.
//!
//! Sequences are ASCII, so positions are byte positions.

use crate::degenerate;
use crate::dna;
use crate::thermo::{self, js_min, js_round, js_to_fixed, TmOpts};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const METHODS: [&str; 4] = ["overlapping", "back-to-back", "inverse", "single-primer"];
pub const TAIL_MAX: i64 = 30;
pub const OVERLAP_TAIL_MIN: i64 = 15;
pub const MIN_FLANK: i64 = 12;
pub const LONG_PRIMER: i64 = 60;
pub const TARGET_TM: f64 = 60.0;
pub const MIN_LEN: i64 = 18;
pub const MAX_LEN: i64 = 35;

pub fn label(method: &str) -> &'static str {
    match method {
        "overlapping" => "Overlapping (complementary pair)",
        "back-to-back" => "Back-to-back",
        "inverse" => "Inverse PCR",
        "single-primer" => "Single primer",
        _ => "",
    }
}

fn clean_rep(s: &str) -> String { s.to_uppercase().chars().filter(|c| "ACGTRYSWKMBDHVN".contains(*c)).collect() }
fn rc(s: &str) -> String { dna::reverse_complement(s) }

/// A change as the screens give it. Missing numbers behave like JS `undefined` (the checks then fail).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Change {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub replacement: Option<String>,
    pub at: Option<i64>,
    pub insert: Option<String>,
}

/// A change in the one shape the rest of the module uses.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Normalised {
    #[serde(rename = "type")]
    pub kind: String,
    pub from: i64,
    pub to: i64,
    pub rep: String,
}

/// Normalises any of the change shapes to `{ type, from, to, rep }`. `n` is the sequence length when known.
pub fn normalise(change: &Change, n: Option<usize>) -> Result<Normalised, String> {
    let kind = change.kind.as_deref().filter(|k| !k.is_empty());
    let (from, to, rep): (Option<i64>, Option<i64>, String);
    if kind == Some("insertion") {
        from = change.at;
        to = change.at;
        rep = clean_rep(change.insert.as_deref().unwrap_or(""));
        if rep.is_empty() { return Err("Enter the bases to insert.".into()) }
    } else if kind == Some("deletion") {
        from = change.from;
        to = change.to;
        rep = String::new();
        if !matches!((from, to), (Some(a), Some(b)) if b > a) { return Err("Choose the bases to delete.".into()) }
    } else {
        from = change.from;
        to = change.to;
        rep = clean_rep(change.replacement.as_deref().unwrap_or(""));
        if !matches!((from, to), (Some(a), Some(b)) if b > a) && rep.is_empty() { return Err("Choose the bases to change.".into()) }
    }
    let ok = match (from, to) { (Some(a), Some(b)) => a >= 0 && b >= a && n.is_none_or(|n| b <= n as i64), _ => false };
    if !ok { return Err("Choose the bases to change inside the sequence.".into()) }
    let (from, to) = (from.unwrap(), to.unwrap());
    let kind = match kind {
        Some(k) => k.to_string(),
        None => (if rep.is_empty() { "deletion" } else if to == from { "insertion" } else { "substitution" }).to_string(),
    };
    Ok(Normalised { kind, from, to, rep })
}

/// The sequence after the change.
pub fn apply(seq: &str, change: &Change) -> Result<String, String> {
    let c = normalise(change, Some(seq.len()))?;
    Ok(format!("{}{}{}", &seq[..c.from as usize], c.rep, &seq[c.to as usize..]))
}

// ── choosing a method ────────────────────────────────────────────────────────

/// One method ranked for a change.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MethodScore {
    pub method: String,
    pub label: String,
    pub score: f64,
    pub reasons: Vec<String>,
    pub cautions: Vec<String>,
}

/// Ranks the methods for a change on a template (`circular`: false only when the template is known to be linear),
/// best first.
pub fn choose_method(change: &Change, circular: Option<bool>) -> Result<Vec<MethodScore>, String> {
    let c = normalise(change, None)?;
    let circular = circular != Some(false);
    let ins = c.rep.len() as i64;
    let del = c.to - c.from;
    let size = ins.max(del);
    let mut out: Vec<MethodScore> = METHODS.iter().map(|m| MethodScore { method: (*m).into(), label: label(m).into(), score: 0.0, reasons: vec![], cautions: vec![] }).collect();
    let mut add = |m: &str, score: f64, why: &str, caution: &str| {
        let o = out.iter_mut().find(|x| x.method == m).unwrap();
        o.score = score;
        if !why.is_empty() { o.reasons.push(why.to_string()) }
        if !caution.is_empty() { o.cautions.push(caution.to_string()) }
    };
    let long = LONG_PRIMER;
    // overlapping
    if c.kind == "substitution" {
        add("overlapping", if size <= 6 { 85.0 } else if size <= 20 { 65.0 } else { 30.0 },
            if size <= 6 { "A short substitution sits in the middle of two complementary primers, with no ligation step." } else { "The change makes the primers long." },
            &if size > 20 { format!("The primers would be longer than {} bases; consider back-to-back.", long - 10) } else { String::new() });
    } else if c.kind == "insertion" {
        add("overlapping", if ins <= 15 { 75.0 } else if ins <= 30 { 50.0 } else { 15.0 },
            if ins <= 15 { "A short insertion fits inside a complementary pair." } else { "The insertion is carried by both primers in full, so they get long." },
            &if ins > 30 { format!("Primers over {long} bases are costly and error-prone; split the insertion with back-to-back or inverse.") } else { String::new() });
    } else {
        add("overlapping", 70.0, "A complementary pair whose two flanks meet joins the ends across the deletion.",
            &if del > 100 { format!("Both flanks must bridge a {del} bp gap by annealing to the template far apart; the first rounds copy only the flanks.") } else { String::new() });
    }
    // back-to-back
    if c.kind == "deletion" {
        add("back-to-back", 90.0, "The two primers sit on either side of the deleted bases and point away from them; any size of deletion is the same job.", "The linear product needs its ends joined (phosphorylated primers or treated ends, then ligation).");
    } else if c.kind == "insertion" {
        add("back-to-back", if ins <= 2 * TAIL_MAX { 85.0 } else { 40.0 }, "The insertion sits in the 5′ tails of the primers (split between the two when it is long).", "The linear product needs its ends joined by ligation.");
    } else {
        add("back-to-back", if size <= 3 { 70.0 } else { 75.0 }, "The new bases ride on the 5′ end of one primer; the two annealing parts do not overlap, so they cannot form a primer dimer.", "The linear product needs its ends joined by ligation.");
    }
    // inverse
    if ins >= OVERLAP_TAIL_MIN {
        add("inverse", if ins <= 120 { 80.0 } else { 60.0 }, &format!("An insertion of {ins} bases is carried whole by both tails, so the ends of the product join by their overlap with no ligase."),
            if ins > 120 { "Tails longer than 120 bases need long, purified primers; consider assembling the insert as a separate piece." } else { "" });
    } else {
        add("inverse", if c.kind == "deletion" { 70.0 } else { 50.0 }, "Same geometry as back-to-back with the ends joined afterwards.", "The product must be circularised before transformation.");
    }
    // single primer
    add("single-primer", if c.kind == "substitution" && size <= 3 { 30.0 } else { 10.0 }, "Only one primer is needed.", "Yield builds up linearly, not exponentially, so few colonies are expected; use it only when a second primer is unwanted.");

    if !circular {
        for o in out.iter_mut() {
            if o.method != "overlapping" {
                o.score = js_round(o.score * 0.2);
                o.cautions.push("These primers amplify around a circle; this template is linear.".into());
            }
        }
        out.iter_mut().find(|o| o.method == "overlapping").unwrap().reasons.push("On a linear template the complementary pair can be used in two overlapping PCR products that are then joined.".into());
    }
    let pos = |m: &str| METHODS.iter().position(|x| *x == m).unwrap();
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal).then(pos(&a.method).cmp(&pos(&b.method))));
    Ok(out)
}

// ── primer design ────────────────────────────────────────────────────────────

/// Options of `design`: `method` (default: the top-ranked), `target_tm` (60), `min_len` (18), `max_len` (35),
/// `tail_max` (30), `circularise` ("ligation" or "overlap"), `conditions`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DesignOpts {
    pub method: Option<String>,
    pub target_tm: Option<f64>,
    pub min_len: Option<i64>,
    pub max_len: Option<i64>,
    pub tail_max: Option<i64>,
    pub circularise: Option<String>,
    pub conditions: Value,
}

/// One primer of a design. Which optional fields are present depends on the method.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Primer {
    pub name: String,
    pub seq: String,
    pub length: usize,
    pub tail: String,
    pub annealed: String,
    pub role: String,
    /// Where the annealing part lies on the template's top strand.
    pub site: [i64; 2],
    pub tm: f64,
    #[serde(rename = "flankTm", skip_serializing_if = "Option::is_none")]
    pub flank_tm: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whole: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phosphorylate: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub degenerate: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Design {
    pub method: String,
    pub label: String,
    pub change: Normalised,
    pub primers: Vec<Primer>,
    pub product: String,
    #[serde(rename = "productLength")]
    pub product_length: usize,
    pub delta: i64,
    pub circularise: String,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
    /// Set by `saturation` on each component design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
}

struct Grown {
    s: String,
    from: i64,
    to: i64,
}

fn has_non_acgt(s: &str) -> bool { s.bytes().any(|b| !matches!(b, b'A' | b'C' | b'G' | b'T')) }

/// Designs the primers for a method on a template (`seq` is upper-cased first).
pub fn design(seq: &str, circular: bool, change: &Change, o: &DesignOpts) -> Result<Design, String> {
    let seq = seq.to_uppercase();
    let n = seq.len() as i64;
    let c = normalise(change, Some(seq.len()))?;
    let target_tm = o.target_tm.unwrap_or(TARGET_TM);
    let (min_len, max_len) = (o.min_len.unwrap_or(MIN_LEN), o.max_len.unwrap_or(MAX_LEN));
    let tail_max = o.tail_max.unwrap_or(TAIL_MAX);
    // the JS passes the normalised change back through `normalise` (reading `replacement` and `insert`, which it does not have)
    let method = match o.method.as_deref().filter(|m| !m.is_empty()) {
        Some(m) => m.to_string(),
        None => choose_method(&Change { kind: Some(c.kind.clone()), from: Some(c.from), to: Some(c.to), ..Default::default() }, Some(circular))?[0].method.clone(),
    };
    if !METHODS.contains(&method.as_str()) { return Err(format!("Unknown mutagenesis method: {method}")) }
    let (mut warnings, mut notes): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let tm_of = |s: &str| thermo::tm(s, &o.conditions, &TmOpts::default()).tm;
    // the shortest stretch from `at` going right (dir 1) or left (dir -1) whose Tm reaches the target
    let grow = |at: i64, dir: i64, min_len: i64| -> Result<Grown, String> {
        let mut last: Option<Grown> = None;
        let mut len = min_len;
        while len <= max_len {
            let (from, to) = if dir > 0 { (at, at + len) } else { (at - len, at) };
            
            let s: String = if circular {
                let mut t = String::new();
                for k in from..to { if n == 0 { t.push_str("undefined") } else { t.push(seq.as_bytes()[(((k % n) + n) % n) as usize] as char) } }
                t
            } else {
                if from < 0 || to > n { break }
                seq[from as usize..to as usize].to_string()
            };
            let skip = has_non_acgt(&s);
            let hit = !skip && tm_of(&s) >= target_tm;
            last = Some(Grown { s, from, to });
            if hit { return Ok(last.unwrap()) }
            len += 1;
        }
        last.ok_or_else(|| "The change is too close to the end of the sequence to design primers on a linear template.".to_string())
    };
    let rep = c.rep.clone();
    let mut primers: Vec<Primer> = Vec::new();
    let circularise: String;
    let mk = |name: &str, tail: &str, annealed: &str, role: String, site: [i64; 2], phosphorylate: Option<bool>| Primer {
        name: name.into(), seq: format!("{tail}{annealed}"), length: tail.len() + annealed.len(), tail: tail.into(), annealed: annealed.into(), role, site,
        tm: tm_of(annealed), flank_tm: None, whole: None, left: None, right: None, phosphorylate, degenerate: None,
    };

    if method == "overlapping" || method == "single-primer" {
        let left = grow(c.from, -1, MIN_FLANK)?;
        let right = grow(c.to, 1, MIN_FLANK)?;
        let fwd = format!("{}{}{}", left.s, rep, right.s);
        let (tm_l, tm_r) = (tm_of(&left.s), tm_of(&right.s));
        let tm = js_min(tm_l, tm_r);
        let site = [left.from, right.to];
        let mut p = mk("mut-fwd", "", &fwd, "forward, carries the change between two annealing flanks".into(), site, None);
        p.flank_tm = Some([tm_l, tm_r]);
        p.tm = tm;
        p.whole = Some(fwd.clone());
        p.annealed = format!("{}|{}", left.s, right.s);
        p.left = Some(left.s.clone());
        p.right = Some(right.s.clone());
        p.tail = rep.clone();
        primers.push(p);
        if method == "overlapping" {
            let mut p = mk("mut-rev", "", &rc(&fwd), "reverse, complementary to the forward primer".into(), site, None);
            p.flank_tm = Some([tm_l, tm_r]);
            p.tm = tm;
            p.whole = Some(fwd.clone());
            p.annealed = format!("{}|{}", rc(&right.s), rc(&left.s));
            p.left = Some(rc(&right.s));
            p.right = Some(rc(&left.s));
            p.tail = rc(&rep);
            primers.push(p);
        } else {
            notes.push("Only one primer is used. The product builds up linearly; digest the template (DpnI is the usual choice for plasmid from a dam+ strain) and expect fewer colonies than with a pair.".into());
        }
        if fwd.len() as i64 > LONG_PRIMER { warnings.push(format!("The primers are {} bases long; very long primers may need PAGE purification and have more synthesis errors.", fwd.len())) }
        if (tm_l - tm_r).abs() > 3.0 { warnings.push(format!("The two flanks differ by more than 3 °C ({} and {}).", js_to_fixed(tm_l, 1), js_to_fixed(tm_r, 1))) }
        if c.kind == "deletion" { notes.push("The primer joins the two sides of the deletion; each flank must pair with the template while the other hangs off.".into()) }
        circularise = "none".into();
    } else {
        // back-to-back or inverse
        let down = grow(c.to, 1, min_len)?;
        let up = grow(c.from, -1, min_len)?;
        let mut want = match o.circularise.as_deref().filter(|w| !w.is_empty()) {
            Some(w) => w.to_string(),
            None => if method == "inverse" && rep.len() as i64 >= OVERLAP_TAIL_MIN { "overlap".into() } else { "ligation".into() },
        };
        if want == "overlap" && (rep.len() as i64) < OVERLAP_TAIL_MIN {
            warnings.push(format!("An insertion under {OVERLAP_TAIL_MIN} bases is too short to join the ends by overlap; they are joined by ligation instead."));
            want = "ligation".into();
        }
        let (f_tail, r_tail): (String, String);
        if want == "overlap" {
            f_tail = rep.clone();
            r_tail = rc(&rep);
            notes.push(format!("Both primers carry the whole insertion, so the two ends of the product share {} bases and join by their overlap (for example in an assembly reaction).", rep.len()));
        } else if rep.len() as i64 <= tail_max {
            f_tail = rep.clone();
            r_tail = String::new();
        } else {
            let k = rep.len().div_ceil(2);
            f_tail = rep[k..].to_string();
            r_tail = rc(&rep[..k]);
            notes.push(format!("The {} new bases are split between the two 5′ tails ({} on the forward primer, {} on the reverse), so after ligation the whole insertion reads in order.", rep.len(), rep.len() - k, k));
        }
        let phos = Some(want == "ligation");
        primers.push(mk("mut-fwd", &f_tail, &down.s, format!("forward: {}{} bases that anneal just after the change", if f_tail.is_empty() { String::new() } else { format!("{} new bases, then ", f_tail.len()) }, down.s.len()), [down.from, down.to], phos));
        primers.push(mk("mut-rev", &r_tail, &rc(&up.s), format!("reverse: {}{} bases that anneal just before the change", if r_tail.is_empty() { String::new() } else { format!("{} new bases, then ", r_tail.len()) }, up.s.len()), [up.from, up.to], phos));
        circularise = want.clone();
        if want == "ligation" { notes.push("The product is linear with ends that abut: have the primers 5′ phosphorylated (or treat the product with a kinase), cut the template (DpnI is the usual choice) and ligate before transforming.".into()) }
        if (primers[0].tm - primers[1].tm).abs() > 3.0 { warnings.push("The two annealing parts differ by more than 3 °C.".into()) }
        if primers.iter().any(|p| p.length as i64 > LONG_PRIMER) { warnings.push(format!("A primer is over {LONG_PRIMER} bases; very long primers may need PAGE purification.")) }
    }
    for p in primers.iter_mut() { if p.seq.chars().any(|ch| "RYSWKMBDHVN".contains(ch)) { p.degenerate = Some(true) } }
    if primers.iter().any(|p| p.degenerate == Some(true)) {
        let mut most = f64::NEG_INFINITY;
        for p in &primers { most = most.max(if p.degenerate == Some(true) { degenerate::expand_primer_count(&p.seq, Some(1e9))? } else { 1.0 }) }
        notes.push(format!("The primers carry degenerate bases, so each is a mixture of {} real sequences; the melting temperature is for the annealing flanks only.", crate::thermo::js_num_str(most)));
    }
    let product = format!("{}{}{}", &seq[..c.from as usize], rep, &seq[c.to as usize..]);
    Ok(Design {
        method: method.clone(), label: label(&method).into(), delta: rep.len() as i64 - (c.to - c.from), change: c, primers,
        product_length: product.len(), product, circularise, notes, warnings, codon: None, ratio: None,
    })
}

// ── saturation wizard ────────────────────────────────────────────────────────

/// The coding sequence of a saturation run: half-open top-strand coordinates and `strand` (-1, otherwise 1).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Cds {
    pub from: i64,
    pub to: i64,
    pub strand: Option<i64>,
}

/// What `saturation` takes: the coding sequence, 1-based codon numbers, a scheme (default "NNK"), a method
/// (default "overlapping") and design options.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Spec {
    pub cds: Cds,
    pub codons: Vec<f64>,
    pub scheme: Option<String>,
    pub method: Option<String>,
    pub options: Option<DesignOpts>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Position {
    #[serde(rename = "codonNumber")]
    pub codon_number: f64,
    #[serde(rename = "wildType")]
    pub wild_type: String,
    #[serde(rename = "wildTypeAa")]
    pub wild_type_aa: String,
    pub from: i64,
    pub to: i64,
    pub designs: Vec<Design>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Saturation {
    pub scheme: String,
    pub info: degenerate::Analysis,
    pub positions: Vec<Position>,
    pub library: degenerate::Library,
    pub notes: Vec<String>,
}

/// Saturation (or any degenerate-codon) mutagenesis of codons of a coding sequence. The mixture schemes ("22c",
/// "small-intelligent") are several oligos, so they are returned as one design per component codon.
pub fn saturation(seq: &str, circular: bool, spec: &Spec) -> Result<Saturation, String> {
    let seq = seq.to_uppercase();
    let cds = &spec.cds;
    let strand = if cds.strand == Some(-1) { -1 } else { 1 };
    let len = cds.to - cds.from;
    if len % 3 != 0 { return Err(format!("The coding sequence is {len} bases long, which is not a whole number of codons.")) }
    if cds.from < 0 || cds.to > seq.len() as i64 { return Err("The coding sequence runs outside the sequence.".into()) }
    let scheme = spec.scheme.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "NNK".into());
    let info = degenerate::analyse(&scheme)?;
    let parts: Vec<(String, f64)> = degenerate::schemes().get(&scheme).map(|s| s.codons.clone()).unwrap_or_else(|| vec![(scheme.clone(), 1.0)]);
    let total = (len / 3) as f64;
    let mut positions = Vec::new();
    let mut notes = Vec::new();
    for &num in &spec.codons {
        if !(num >= 1.0 && num <= total) { return Err(format!("Codon {} is outside the coding sequence (1 to {}).", thermo::js_num_str(num), thermo::js_num_str(total))) }
        let from = if strand == 1 { cds.from + 3 * (num as i64 - 1) } else { cds.to - 3 * num as i64 };
        let site: String = seq.get(from.max(0) as usize..((from + 3).max(0) as usize).min(seq.len())).unwrap_or("").to_string();
        let wt = if strand == 1 { site.clone() } else { rc(&site) };
        let mut designs = Vec::new();
        for (codon, ratio) in &parts {
            let mut opts = spec.options.clone().unwrap_or_default();
            if opts.method.as_deref().is_none_or(|m| m.is_empty()) { opts.method = Some(spec.method.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| "overlapping".into())) }
            let change = Change { kind: Some("substitution".into()), from: Some(from), to: Some(from + 3), replacement: Some(if strand == 1 { codon.clone() } else { rc(codon) }), ..Default::default() };
            let mut d = design(&seq, circular, &change, &opts)?;
            d.codon = Some(codon.clone());
            d.ratio = Some(*ratio);
            designs.push(d);
        }
        let aa = if wt.len() == 3 && !has_non_acgt(&wt) { dna::codon_to_aa(wt.as_bytes()) as char } else { 'X' };
        positions.push(Position { codon_number: num, wild_type: wt, wild_type_aa: aa.to_string(), from, to: from + 3, designs });
    }
    if parts.len() > 1 {
        notes.push(format!(
            "This scheme is a mixture: order one primer set per component codon and mix the oligos in the ratio {} ({}).",
            parts.iter().map(|p| thermo::js_num_str(p.1)).collect::<Vec<_>>().join(":"), parts.iter().map(|p| p.0.clone()).collect::<Vec<_>>().join(", ")
        ));
    }
    let library = degenerate::multi_site(&positions.iter().map(|_| scheme.clone()).collect::<Vec<_>>(), None)?;
    Ok(Saturation { scheme, info, positions, library, notes })
}
