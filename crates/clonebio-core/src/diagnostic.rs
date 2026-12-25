//! A "what could go wrong" list for an assembly. Port of `main:app/js/core/diagnostic.js`.
//!
//! `assembly_risks` reads a finished design and lists, in plain words, what might go wrong at the bench. The thresholds are in `LIMITS`, are rules of
//! thumb, and are open to change by the owner (spec 04 section 8).
//!
//! The design is a JSON value, as the JS reads it: `{ method: "golden" | "overlap" | "restriction" | "ends", product: { seq, circular, name },
//! parts: [{ name, seq, pcr }], enzyme / enzymes, overhangs: [four-base overhangs of a golden gate set], overlaps: [{ overlap, tm, error }],
//! endKinds: ["blunt", ...], singleEnzyme: bool }`.

use crate::dna;
use crate::enzymes;
use crate::scene::{js_str, locale_en, to_fixed};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// The thresholds (rules of thumb).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Limits {
    #[serde(rename = "bandRatio")] pub band_ratio: f64,
    #[serde(rename = "minFragment")] pub min_fragment: f64,
    #[serde(rename = "maxFragment")] pub max_fragment: f64,
    #[serde(rename = "maxFragments")] pub max_fragments: f64,
    #[serde(rename = "maxSitesPerEnzyme")] pub max_sites_per_enzyme: f64,
    #[serde(rename = "repeatLength")] pub repeat_length: usize,
    #[serde(rename = "gcWindow")] pub gc_window: usize,
    #[serde(rename = "gcLow")] pub gc_low: f64,
    #[serde(rename = "gcHigh")] pub gc_high: f64,
    #[serde(rename = "smallPiece")] pub small_piece: usize,
    #[serde(rename = "manyParts")] pub many_parts: usize,
    #[serde(rename = "bigProduct")] pub big_product: usize,
    #[serde(rename = "weakOverlapTm")] pub weak_overlap_tm: f64,
    #[serde(rename = "shortOverlap")] pub short_overlap: usize,
}

pub const LIMITS: Limits = Limits { band_ratio: 0.1, min_fragment: 100.0, max_fragment: 12000.0, max_fragments: 6.0, max_sites_per_enzyme: 4.0, repeat_length: 20, gc_window: 100, gc_low: 25.0, gc_high: 75.0, small_piece: 100, many_parts: 6, big_product: 15000, weak_overlap_tm: 45.0, short_overlap: 15 };

/// Enzymes most benches own; used unless the caller gives a list.
pub const COMMON: [&str; 40] = ["EcoRI", "BamHI", "HindIII", "XhoI", "XbaI", "SalI", "PstI", "KpnI", "SacI", "NcoI", "NdeI", "NotI", "SpeI", "EcoRV", "SmaI", "ApaI", "BglII", "ClaI", "MluI", "NheI", "AvrII", "PvuI", "PvuII", "ScaI", "SphI", "XmaI", "AflII", "AgeI", "DraI", "BstBI", "SacII", "StuI", "NruI", "HpaI", "BspHI", "AseI", "NsiI", "BsrGI", "PciI", "AatII"];

/// A repeated stretch: where its two copies start (0-based), how long it is and whether the second is the reverse complement of the first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Repeat { pub a: usize, pub b: usize, pub length: usize, pub inverted: bool }

fn utf16_upper(s: &str) -> Vec<u16> { s.to_uppercase().encode_utf16().collect() }

fn is_acgt(c: u16) -> bool { matches!(c, 65 | 67 | 71 | 84) }

/// Repeated stretches of at least `k` bases in a sequence (direct, and inverted): longest first, at most `max` (5 when `max` is 0).
pub fn repeats(seq: &str, circular: bool, k: usize, max: usize) -> Vec<Repeat> {
    let s = utf16_upper(seq);
    let n = s.len();
    let kk = if k == 0 { LIMITS.repeat_length } else { k };
    let mut ext = s.clone();
    if circular { ext.extend_from_slice(&s[..(kk - 1).min(n)]) }
    // windows in the order they first appear, with every place they start
    let mut order: Vec<Vec<u16>> = vec![];
    let mut map: HashMap<Vec<u16>, Vec<usize>> = HashMap::new();
    let mut i = 0;
    while i + kk <= ext.len() && i < n {
        let w = &ext[i..i + kk];
        if w.iter().all(|&c| is_acgt(c)) {
            match map.get_mut(w) { Some(v) => v.push(i), None => { order.push(w.to_vec()); map.insert(w.to_vec(), vec![i]); } }
        }
        i += 1;
    }
    let mut seen: HashSet<(i64, i64)> = HashSet::new();
    let mut seen_inv: HashSet<(usize, usize)> = HashSet::new();
    let mut out: Vec<Repeat> = vec![];
    let el = ext.len();
    for w in &order {
        let all_pos = &map[w];
        // a k-mer that occurs hundreds of times (a tandem repeat) would make the pair loop very slow; the first 60 places are enough to report it
        let pos = if all_pos.len() > 60 { &all_pos[..60] } else { &all_pos[..] };
        for x in 0..pos.len() {
            for y in x + 1..pos.len() {
                let (a, b) = (pos[x], pos[y]);
                if b - a < kk { continue }
                let mut len = kk;
                while len < n && ext[(a + len) % el] == ext[(b + len) % el] && a + len < b { len += 1 }
                if seen.contains(&(a as i64, b as i64)) || seen.contains(&(a as i64 - 1, b as i64 - 1)) { continue }
                seen.insert((a as i64, b as i64));
                out.push(Repeat { a, b, length: len, inverted: false });
            }
        }
        let word: String = w.iter().map(|&c| c as u8 as char).collect();
        let r: Vec<u16> = dna::reverse_complement(&word).encode_utf16().collect();
        if &r != w {
            if let Some(others) = map.get(&r) {
                for &a in pos { for &b in others {
                    if a < b && b - a >= kk && !seen_inv.contains(&(a, b)) { seen_inv.insert((a, b)); out.push(Repeat { a, b, length: kk, inverted: true }) }
                } }
            }
        }
    }
    out.sort_by(|p, q| q.length.cmp(&p.length).then(p.a.cmp(&q.a)));
    out.truncate(if max == 0 { 5 } else { max });
    out
}

/// A risk: how serious (`high`, `medium` or `low`), a short code and a message in plain words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Risk { pub severity: &'static str, pub code: String, pub message: String }

use crate::fidelity::{risk, set_fidelity as fidelity_of, Opts as FidelityOpts};

fn truthy(v: Option<&Value>) -> bool {
    match v { None | Some(Value::Null) => false, Some(Value::Bool(b)) => *b, Some(Value::Number(x)) => x.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()), Some(Value::String(t)) => !t.is_empty(), _ => true }
}

fn utf16_len(s: &str) -> usize { s.encode_utf16().count() }

fn plural_s(k: usize) -> &'static str { if k == 1 { "" } else { "s" } }

/// Reads a finished design and lists, in plain words, what might go wrong at the bench, most serious first.
pub fn assembly_risks(spec: &Value) -> Vec<Risk> {
    let mut risks: Vec<Risk> = vec![];
    let mut add = |severity: &'static str, code: &str, message: String| risks.push(Risk { severity, code: code.to_string(), message });
    let product = spec.get("product").filter(|p| truthy(Some(p)));
    let empty = vec![];
    let parts: &Vec<Value> = spec.get("parts").and_then(|p| p.as_array()).unwrap_or(&empty);
    let mut names: Vec<Value> = match spec.get("enzymes") { Some(Value::Array(a)) => a.clone(), Some(v) if truthy(Some(v)) => vec![v.clone()], _ => vec![] };
    if truthy(spec.get("enzyme")) { names.push(spec["enzyme"].clone()) }
    let method = spec.get("method").and_then(|m| m.as_str()).unwrap_or("");
    if method == "golden" {
        for nm in &names {
            let nm_s = js_str(nm);
            let e = nm.as_str().and_then(enzymes::by_name);
            if let (Some(e), Some(p)) = (e, product) {
                let k = enzymes::find_sites(p.get("seq").and_then(|s| s.as_str()).unwrap_or(""), truthy(p.get("circular")), e).len();
                if k > 0 { add("high", "recut", format!("The assembled product still has {k} {nm_s} site{}, so the enzyme in the same tube can cut the product again and lower the yield.", plural_s(k))) }
            }
            for p in parts {
                if let (Some(e), Some(seq)) = (e, p.get("seq").and_then(|s| s.as_str()).filter(|s| !s.is_empty())) {
                    let k = enzymes::find_sites(seq, false, e).len();
                    if k > 2 {
                        let who = if truthy(p.get("name")) { js_str(&p["name"]) } else { "A part".to_string() };
                        add("medium", "internal-sites", format!("{who} has {k} {nm_s} sites inside it; a part meant to be released should have only the two at its ends."));
                    }
                }
            }
        }
        if let Some(oh) = spec.get("overhangs").and_then(|o| o.as_array()).filter(|o| !o.is_empty()) {
            let set: Vec<String> = oh.iter().map(js_str).collect();
            let f = fidelity_of(&set, &FidelityOpts::default());
            for p in &f.problems { add("high", &format!("overhang-{}", p.code), p.message.clone()) }
            if f.problems.is_empty() {
                let level = risk(f.fidelity);
                if level != "low" {
                    let weakest = match &f.weakest { Some(w) => format!(" (weakest overhang {}, {}%)", w.overhang, to_fixed(100.0 * w.fidelity, 0)), None => String::new() };
                    add(level, "low-fidelity", format!("The overhang set is estimated to join correctly about {}% of the time{weakest}. Based on measured ligation counts. Change the overhangs with the lowest scores.", to_fixed(100.0 * f.fidelity, 0)));
                }
            }
        }
        if parts.len() > LIMITS.many_parts { add("medium", "many-parts", format!("Joining {} parts in one reaction lowers the number of correct clones; screen more colonies, or build in two steps.", parts.len())) }
    }
    if method == "overlap" {
        for (i, j) in spec.get("overlaps").and_then(|o| o.as_array()).unwrap_or(&empty).iter().enumerate() {
            let at = format!("Joint {}", i + 1);
            if let Some(ov) = j.get("overlap").and_then(|o| o.as_str()).filter(|o| !o.is_empty()) {
                if utf16_len(ov) < LIMITS.short_overlap { add("medium", "short-overlap", format!("{at} shares only {} bases, which is short for a reliable join.", utf16_len(ov))) }
            }
            if let Some(tm) = j.get("tm").and_then(|t| t.as_f64()) {
                if tm.is_finite() && tm < LIMITS.weak_overlap_tm { add("medium", "weak-overlap", format!("{at} has an overlap with a melting temperature of about {} °C, which may anneal weakly.", to_fixed(tm, 0))) }
            }
            if truthy(j.get("error")) { add("high", "no-overlap", format!("{at}: {}", js_str(&j["error"]))) }
        }
    }
    if method == "restriction" || method == "ends" {
        if truthy(spec.get("singleEnzyme")) { add("medium", "single-enzyme", "Both ends are cut with one enzyme, so the vector can close on itself and the insert can go in either direction. Dephosphorylate the vector and check the direction of the clones.".into()) }
        if spec.get("endKinds").and_then(|k| k.as_array()).is_some_and(|k| k.iter().any(|x| x.as_str() == Some("blunt"))) {
            add("low", "blunt", "A blunt end joins either way round and ligates less efficiently than a sticky end; expect to screen more colonies for direction.".into());
        }
    }
    if let Some(p) = product.filter(|p| truthy(p.get("seq"))) {
        let seq_text = js_str(&p["seq"]);
        let s = utf16_upper(&seq_text);
        let rep = repeats(&seq_text.to_uppercase(), truthy(p.get("circular")), LIMITS.repeat_length, 3);
        if !rep.is_empty() {
            add("medium", "repeats", format!("The product contains {}{} repeated stretch{} of {} or more bases (the longest is {} bases{}, at {} and {}). Repeats can recombine in the host or make the joints ambiguous.",
                if rep.len() == 3 { "at least " } else { "" }, rep.len(), if rep.len() == 1 { "" } else { "es" }, LIMITS.repeat_length, rep[0].length, if rep[0].inverted { ", inverted" } else { "" }, rep[0].a + 1, rep[0].b + 1));
        }
        let w = LIMITS.gc_window;
        let (mut low_at, mut high_at): (Option<usize>, Option<usize>) = (None, None);
        let mut i = 0;
        while i + w <= s.len() {
            let gc = s[i..i + w].iter().filter(|&&c| c == 71 || c == 67).count() as f64 * 100.0 / w as f64;
            if gc > LIMITS.gc_high && high_at.is_none() { high_at = Some(i) }
            if gc < LIMITS.gc_low && low_at.is_none() { low_at = Some(i) }
            i += w / 2;
        }
        if let Some(h) = high_at { add("low", "gc-rich", format!("A {w} bp stretch near {} is over {}% GC, which makes PCR and synthesis harder.", h + 1, LIMITS.gc_high)) }
        if let Some(l) = low_at { add("low", "at-rich", format!("A {w} bp stretch near {} is under {}% GC, which can make PCR and sequencing harder.", l + 1, LIMITS.gc_low)) }
        if s.len() > LIMITS.big_product { add("low", "big-product", format!("The product is {} bp; large plasmids transform less efficiently.", locale_en(s.len() as f64))) }
    }
    for p in parts {
        if let Some(seq) = p.get("seq").and_then(|s| s.as_str()).filter(|s| !s.is_empty()) {
            if utf16_len(seq) < LIMITS.small_piece && truthy(p.get("pcr")) {
                let who = if truthy(p.get("name")) { js_str(&p["name"]) } else { "A piece".to_string() };
                add("low", "small-piece", format!("{who} is only {} bp and may be lost in a column clean-up.", utf16_len(seq)));
            }
        }
    }
    let rank = |s: &str| match s { "high" => 0, "medium" => 1, _ => 2 };
    risks.sort_by(|a, b| rank(a.severity).cmp(&rank(b.severity)).then_with(|| a.code.encode_utf16().cmp(b.code.encode_utf16())));
    risks
}
