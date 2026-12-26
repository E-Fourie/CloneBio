//! The one place that evaluates a melting temperature (Tm). Port of `main:app/js/core/thermo.js`.
//!
//! Model: unified nearest-neighbour parameters of SantaLucia (1998), two-state Tm equation, the salt correction of
//! that paper applied to an effective monovalent concentration that counts magnesium after the dNTPs have bound
//! their share (von Ahsen, Wittwer and Schutz 2001), or the Owczarzy et al. (2004, 2008) corrections. The numbers
//! and their verification notes live in the JS file; they are copied here unchanged, in the same order of
//! arithmetic, so the results match the JavaScript bit for bit wherever the maths library agrees (see the tolerance
//! note in `tests/parity_primers.rs`).
//!
//! Conditions are loosely typed in the JS (any older or partial object is accepted), so the entry points that take
//! conditions take a `serde_json::Value` (`Value::Null` for "defaults") and normalise it exactly as JS does.
//!
//! This module also holds the small JavaScript-compatibility helpers (`js_round`, `js_num_str`, `js_to_fixed`, ...)
//! that the other primer modules share.

pub use crate::numfmt::{is_js_space as js_is_space, js_num as js_num_str, js_round, to_fixed as js_to_fixed, to_precision as js_to_precision};
/// `Math.max(a, b)`.
pub fn js_max(a: f64, b: f64) -> f64 { crate::numfmt::js_max(&[a, b]) }
/// `Math.min(a, b)`.
pub fn js_min(a: f64, b: f64) -> f64 { crate::numfmt::js_min(&[a, b]) }

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;

// ── JavaScript compatibility helpers ─────────────────────────────────────────




/// Length of a string in UTF-16 units, as JavaScript's `.length`.
pub fn utf16_len(s: &str) -> usize { s.encode_utf16().count() }

/// `s.slice(from, to)` for non-negative `from`/`to` (clamped), counted in UTF-16 units.
pub fn u16_slice(s: &str, from: usize, to: Option<usize>) -> String {
    if s.is_ascii() {
        let n = s.len();
        let (a, b) = (from.min(n), to.map_or(n, |t| t.min(n)));
        return if a >= b { String::new() } else { s[a..b].to_string() };
    }
    let u: Vec<u16> = s.encode_utf16().collect();
    let (a, b) = (from.min(u.len()), to.map_or(u.len(), |t| t.min(u.len())));
    if a >= b { String::new() } else { String::from_utf16_lossy(&u[a..b]) }
}




/// JavaScript `Number(v)` for a JSON value (arrays and objects are not needed by any caller: they give NaN).
pub fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Null => 0.0,
        Value::Bool(b) => if *b { 1.0 } else { 0.0 },
        Value::String(s) => js_string_to_number(s),
        Value::Array(a) if a.is_empty() => 0.0,
        Value::Array(a) if a.len() == 1 => match &a[0] { Value::Null => 0.0, x => js_number(&Value::String(js_value_str(x))) },
        _ => f64::NAN,
    }
}

fn js_value_str(v: &Value) -> String {
    match v { Value::String(s) => s.clone(), Value::Number(n) => js_num_str(n.as_f64().unwrap_or(f64::NAN)), Value::Bool(b) => b.to_string(), _ => String::new() }
}

/// `Number(string)`.
pub fn js_string_to_number(s: &str) -> f64 {
    let t = s.trim_matches(js_is_space);
    if t.is_empty() { return 0.0 }
    let b = t.as_bytes();
    if b.len() > 2 && b[0] == b'0' {
        let radix = match b[1] { b'x' | b'X' => 16, b'o' | b'O' => 8, b'b' | b'B' => 2, _ => 0 };
        if radix != 0 {
            let mut v = 0f64;
            for &c in &b[2..] {
                match (c as char).to_digit(radix) { Some(d) => v = v * radix as f64 + d as f64, None => return f64::NAN }
            }
            return v;
        }
    }
    match t { "Infinity" | "+Infinity" => return f64::INFINITY, "-Infinity" => return f64::NEG_INFINITY, _ => {} }
    // [+-] (digits [. digits] | . digits) [eE [+-] digits]
    let mut i = 0;
    if matches!(b[i], b'+' | b'-') { i += 1 }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() { i += 1 }
    let int_digits = i - ds;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let fs = i;
        while i < b.len() && b[i].is_ascii_digit() { i += 1 }
        frac_digits = i - fs;
    }
    if int_digits + frac_digits == 0 { return f64::NAN }
    if i < b.len() && matches!(b[i], b'e' | b'E') {
        i += 1;
        if i < b.len() && matches!(b[i], b'+' | b'-') { i += 1 }
        let es = i;
        while i < b.len() && b[i].is_ascii_digit() { i += 1 }
        if i == es { return f64::NAN }
    }
    if i != b.len() { return f64::NAN }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

// ── constants ────────────────────────────────────────────────────────────────

/// Gas constant, cal / (K mol).
pub const R: f64 = 1.9872;

/// Nearest-neighbour enthalpy (kcal/mol) and entropy (cal/K/mol) of a stacked pair, read 5' to 3' on one strand
/// (SantaLucia 1998, table 1).
pub const NN: [(&str, f64, f64); 16] = [
    ("AA", -7.9, -22.2), ("TT", -7.9, -22.2), ("AT", -7.2, -20.4), ("TA", -7.2, -21.3),
    ("CA", -8.5, -22.7), ("TG", -8.5, -22.7), ("GT", -8.4, -22.4), ("AC", -8.4, -22.4),
    ("CT", -7.8, -21.0), ("AG", -7.8, -21.0), ("GA", -8.2, -22.2), ("TC", -8.2, -22.2),
    ("CG", -10.6, -27.2), ("GC", -9.8, -24.4), ("GG", -8.0, -19.9), ("CC", -8.0, -19.9),
];
const INIT_GC: (f64, f64) = (0.1, -2.8);
const INIT_AT: (f64, f64) = (2.3, 4.1);
const SYMMETRY_DS: f64 = -1.4;

fn nn(a: u8, b: u8) -> (f64, f64) {
    let key = [a, b];
    for (k, h, s) in NN.iter() { if k.as_bytes() == key { return (*h, *s) } }
    panic!("no nearest-neighbour value for {}{}", a as char, b as char) // the JS throws a TypeError here
}

/// The four numbers the app has always stored (mM, mM, mM total, nM each primer).
pub const DEFAULT_MONO: f64 = 50.0;
pub const DEFAULT_MG: f64 = 1.5;
pub const DEFAULT_DNTP: f64 = 0.8;
pub const DEFAULT_CONC: f64 = 500.0;

pub const SALT_MODELS: [&str; 3] = ["sl98-vonahsen", "sl98-mono-only", "owczarzy"];
pub const STRAND_MODELS: [&str; 3] = ["ct4", "primerExcess", "equimolar"];
pub const MODEL_IDS: [&str; 3] = ["sl98+vonahsen", "sl98+mono-only", "sl98+owczarzy"];
/// The Owczarzy salt corrections are switched on (2026-11-18, see the JS). Set false and a request for the model
/// falls back to the default with a warning.
pub const EXPERIMENTAL_OWCZARZY: bool = true;
/// Advisory additive shifts, degrees C per 1 percent (v/v).
pub const ADDITIVE_DMSO: f64 = -0.6;
pub const ADDITIVE_FORMAMIDE: f64 = -0.65;
/// The published ranges the defaults were checked against: `(lo, hi)` per additive.
pub const ADDITIVE_RANGE_DMSO: (f64, f64) = (-0.75, -0.5);
pub const ADDITIVE_RANGE_FORMAMIDE: (f64, f64) = (-0.73, -0.60);
/// Mg2+ / dNTP association constant, per molar, for the optional equilibrium free-Mg model.
pub const MG_DNTP_K: f64 = 3e4;
pub const MG_DNTP_K_RANGE: (f64, f64) = (2.2e4, 3.5e4);
/// Extension temperature the proofreading annealing rule is capped against.
pub const EXTENSION_C: f64 = 72.0;

/// A named set of buffer numbers (`data/thermo-presets.json`, exported from the JS table).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub label: String,
    #[serde(rename = "mono_mM", default, skip_serializing_if = "Option::is_none")]
    pub mono_mm: Option<f64>,
    #[serde(rename = "mg_mM", default, skip_serializing_if = "Option::is_none")]
    pub mg_mm: Option<f64>,
    #[serde(rename = "dntp_mM", default, skip_serializing_if = "Option::is_none")]
    pub dntp_mm: Option<f64>,
    #[serde(rename = "primer_nM", default, skip_serializing_if = "Option::is_none")]
    pub primer_nm: Option<f64>,
    #[serde(rename = "annealRule")]
    pub anneal_rule: String,
    pub approximation: bool,
    pub note: String,
}

/// Preset ids in the order `presetOf` tries them (custom is the fall-back).
const PRESET_ORDER: [&str; 4] = ["generic-taq", "generic-taq-highmg", "generic-proofreading", "reference-1M"];

/// All presets by id, including `custom`.
pub fn presets() -> &'static BTreeMap<String, Preset> {
    static P: OnceLock<BTreeMap<String, Preset>> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(include_str!("../data/thermo-presets.json")).expect("thermo-presets.json is valid"))
}

fn preset(id: &str) -> &'static Preset { presets().get(id).unwrap_or(&presets()["custom"]) }

// ── conditions, schema 2 ─────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Additives {
    pub dmso_pct: f64,
    pub formamide_pct: f64,
    #[serde(rename = "customShiftPerPct")]
    pub custom_shift_per_pct: Option<f64>,
}

/// The complete schema-2 conditions object. NaN fields (from non-numeric input) serialize as null, as in JS.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Conditions {
    pub schema: u32,
    pub preset: String,
    pub nn: String,
    #[serde(rename = "saltModel")]
    pub salt_model: String,
    #[serde(rename = "freeMg")]
    pub free_mg: String,
    #[serde(rename = "mono_mM")]
    pub mono_mm: f64,
    #[serde(rename = "tris_mM")]
    pub tris_mm: f64,
    #[serde(rename = "mg_mM")]
    pub mg_mm: f64,
    #[serde(rename = "dntp_mM")]
    pub dntp_mm: f64,
    #[serde(rename = "primer_nM")]
    pub primer_nm: f64,
    #[serde(rename = "template_nM")]
    pub template_nm: f64,
    #[serde(rename = "strandModel")]
    pub strand_model: String,
    #[serde(rename = "overlapConc_nM")]
    pub overlap_conc_nm: Option<f64>,
    #[serde(rename = "mgDntpK_perM")]
    pub mg_dntp_k_per_m: f64,
    pub additives: Additives,
}

fn num(v: Option<&Value>, def: f64) -> f64 { match v { None => def, Some(v) => js_number(v) } }

fn preset_of(c: &Conditions) -> String {
    for id in PRESET_ORDER {
        let p = preset(id);
        let same = Some(c.mono_mm) == p.mono_mm && Some(c.mg_mm) == p.mg_mm && Some(c.dntp_mm) == p.dntp_mm && Some(c.primer_nm) == p.primer_nm;
        if same && c.tris_mm == 0.0 { return id.to_string() }
    }
    "custom".into()
}

/// Any older or partial conditions object ({ mono, mg, dntp, conc } or schema-2 fields, any mix) to the complete
/// schema-2 object. Per field the schema-2 name wins, then the old name, then the default.
pub fn normalise_conditions(input: &Value) -> Conditions {
    let empty = serde_json::Map::new();
    let i = input.as_object().unwrap_or(&empty);
    let pick = |nk: &str, lk: Option<&str>, def: f64| -> f64 {
        if let Some(v) = i.get(nk) { js_number(v) } else if let Some(v) = lk.and_then(|k| i.get(k)) { js_number(v) } else { def }
    };
    let add_empty = serde_json::Map::new();
    let add = match i.get("additives") {
        Some(Value::Object(m)) => m,
        _ => &add_empty,
    };
    let or0 = |x: f64| if x.is_nan() || x == 0.0 { 0.0 } else { x };
    let opt_num = |v: Option<&Value>| match v { None | Some(Value::Null) => None, Some(v) => Some(js_number(v)) };
    let str_in = |k: &str, list: &[&str]| i.get(k).and_then(|v| v.as_str()).filter(|s| list.contains(s)).map(|s| s.to_string());
    let mut c = Conditions {
        schema: 2,
        preset: "custom".into(),
        nn: "sl98".into(),
        salt_model: str_in("saltModel", &SALT_MODELS).unwrap_or_else(|| if EXPERIMENTAL_OWCZARZY { "owczarzy".into() } else { "sl98-vonahsen".into() }),
        free_mg: if i.get("freeMg").and_then(|v| v.as_str()) == Some("equilibrium") { "equilibrium".into() } else { "subtract".into() },
        mono_mm: pick("mono_mM", Some("mono"), DEFAULT_MONO),
        tris_mm: pick("tris_mM", None, 0.0),
        mg_mm: pick("mg_mM", Some("mg"), DEFAULT_MG),
        dntp_mm: pick("dntp_mM", Some("dntp"), DEFAULT_DNTP),
        primer_nm: pick("primer_nM", Some("conc"), DEFAULT_CONC),
        template_nm: pick("template_nM", None, 0.0),
        strand_model: str_in("strandModel", &STRAND_MODELS).unwrap_or_else(|| "ct4".into()),
        overlap_conc_nm: opt_num(i.get("overlapConc_nM")),
        mg_dntp_k_per_m: num(i.get("mgDntpK_perM"), MG_DNTP_K),
        additives: Additives {
            dmso_pct: or0(num(add.get("dmso_pct"), 0.0)),
            formamide_pct: or0(num(add.get("formamide_pct"), 0.0)),
            custom_shift_per_pct: opt_num(add.get("customShiftPerPct")),
        },
    };
    // a named preset only stands while the numbers still equal it
    let named = i.get("preset").and_then(|v| v.as_str()).filter(|p| *p != "custom" && presets().contains_key(*p));
    let found = preset_of(&c);
    c.preset = match named { Some(n) if n == found => n.to_string(), _ => found };
    c
}

/// The same object plus the four old fields, so an older version of the app reading the stored settings still
/// finds mono, mg, dntp and conc.
pub fn to_stored(cond: &Value) -> Value {
    let n = normalise_conditions(cond);
    let mut v = serde_json::to_value(&n).unwrap();
    let m = v.as_object_mut().unwrap();
    for (k, x) in [("mono", n.mono_mm), ("mg", n.mg_mm), ("dntp", n.dntp_mm), ("conc", n.primer_nm)] { m.insert(k.into(), serde_json::to_value(x).unwrap()); }
    v
}

/// Old name of `normalise_conditions`.
pub fn conditions(input: &Value) -> Conditions { normalise_conditions(input) }

/// Applies a change to a conditions object: `{ preset }` writes the preset's numbers; a numeric field edit (or a
/// model choice) leaves or sets the preset to custom when the numbers no longer equal it.
pub fn apply_change(current: &Value, patch: &Value) -> Conditions {
    let c = normalise_conditions(current);
    let empty = serde_json::Map::new();
    let p = patch.as_object().unwrap_or(&empty);
    let mut cv = serde_json::to_value(&c).unwrap();
    // JSON cannot hold NaN or Infinity (they would come back as null, which means "absent"): carry them as strings,
    // which Number() turns back into the same values, as the JS merge keeps the numbers themselves.
    let carry = |x: f64| -> Option<Value> { if x.is_finite() { None } else { Some(Value::String(if x.is_nan() { "NaN" } else if x > 0.0 { "Infinity" } else { "-Infinity" }.into())) } };
    {
        let m = cv.as_object_mut().unwrap();
        for (k, x) in [("mono_mM", c.mono_mm), ("tris_mM", c.tris_mm), ("mg_mM", c.mg_mm), ("dntp_mM", c.dntp_mm), ("primer_nM", c.primer_nm), ("template_nM", c.template_nm), ("mgDntpK_perM", c.mg_dntp_k_per_m)] {
            if let Some(s) = carry(x) { m.insert(k.into(), s); }
        }
        if let Some(s) = c.overlap_conc_nm.and_then(carry) { m.insert("overlapConc_nM".into(), s); }
    }
    if let Some(id) = p.get("preset").and_then(|v| v.as_str()).filter(|id| *id != "custom" && presets().contains_key(*id)) {
        let pr = preset(id);
        let m = cv.as_object_mut().unwrap();
        m.insert("preset".into(), Value::String(id.into()));
        for (k, v) in [("mono_mM", pr.mono_mm), ("mg_mM", pr.mg_mm), ("dntp_mM", pr.dntp_mm), ("primer_nM", pr.primer_nm)] {
            m.insert(k.into(), serde_json::to_value(v).unwrap());
        }
        return normalise_conditions(&cv);
    }
    let m = cv.as_object_mut().unwrap();
    for (k, v) in p { m.insert(k.clone(), v.clone()); }
    if let Some(Value::Object(pa)) = p.get("additives") {
        let mut merged = serde_json::to_value(&c.additives).unwrap().as_object().unwrap().clone();
        if let Some(s) = c.additives.custom_shift_per_pct.and_then(carry) { merged.insert("customShiftPerPct".into(), s); }
        for (k, v) in pa { merged.insert(k.clone(), v.clone()); }
        m.insert("additives".into(), Value::Object(merged));
    }
    m.remove("preset");
    normalise_conditions(&cv)
}

/// What the settings store hands back (`None` when it has nothing or failed), as complete conditions. The store
/// itself is the caller's business; this is the pure part of `loadConditions`.
pub fn load_conditions(stored: Option<&Value>) -> Conditions { normalise_conditions(stored.unwrap_or(&Value::Null)) }
/// What to hand the settings store: the pure part of `saveConditions`.
pub fn save_conditions(c: &Value) -> Value { to_stored(c) }

// ── free magnesium and the sodium equivalent ─────────────────────────────────

/// Free Mg2+ in mM after the dNTPs have taken theirs: the 1:1 subtraction, or the equilibrium solution.
pub fn free_mg_c(c: &Conditions) -> f64 {
    if c.free_mg == "equilibrium" && c.mg_dntp_k_per_m > 0.0 && c.mg_mm > 0.0 && c.dntp_mm > 0.0 {
        let k = c.mg_dntp_k_per_m;
        let (m, d) = (c.mg_mm / 1000.0, c.dntp_mm / 1000.0);
        let b = k * (m + d) + 1.0;
        let x = (b - (b * b - 4.0 * k * k * m * d).sqrt()) / (2.0 * k); // bound Mg-dNTP, molar
        return js_max(0.0, (m - x) * 1000.0);
    }
    let free = c.mg_mm - c.dntp_mm;
    if free > 0.0 { free } else { 0.0 }
}
pub fn free_mg(cond: &Value) -> f64 { free_mg_c(&normalise_conditions(cond)) }

/// Sodium equivalent of the salts in the reaction, in mM (von Ahsen et al. 2001 form).
pub fn effective_monovalent_c(c: &Conditions) -> f64 {
    let f = free_mg_c(c);
    c.mono_mm + c.tris_mm / 2.0 + if f > 0.0 { 120.0 * f.sqrt() } else { 0.0 }
}
pub fn effective_monovalent(cond: &Value) -> f64 { effective_monovalent_c(&normalise_conditions(cond)) }

/// The sodium equivalent the chosen salt model uses for its 0.368 term.
fn na_for(c: &Conditions) -> f64 {
    if c.salt_model == "sl98-mono-only" { c.mono_mm + c.tris_mm / 2.0 } else { effective_monovalent_c(c) }
}

// ── the arithmetic ───────────────────────────────────────────────────────────

/// `String(x).toUpperCase().replace(/[^ACGT]/g, '')`.
pub fn clean(s: &str) -> String { s.to_uppercase().chars().filter(|c| matches!(c, 'A' | 'C' | 'G' | 'T')).collect() }

fn sums(s: &[u8]) -> (f64, f64) {
    let (mut dh, mut ds) = (0.0, 0.0);
    for w in s.windows(2) { let p = nn(w[0], w[1]); dh += p.0; ds += p.1 }
    for end in [s[0], s[s.len() - 1]] {
        let t = if end == b'G' || end == b'C' { INIT_GC } else { INIT_AT };
        dh += t.0;
        ds += t.1;
    }
    (dh, ds)
}

/// Free energy (kcal/mol, 37 C) of a perfectly paired stretch: stacks plus initiation.
pub fn duplex_dg(seq: &str) -> f64 {
    let s = clean(seq);
    if s.len() < 2 { return 0.0 }
    let (dh, ds) = sums(s.as_bytes());
    dh - (310.15 * ds) / 1000.0
}

/// Free energy (kcal/mol, 37 C) of the stack of two neighbouring pairs, from the same table. Panics on a letter
/// outside A, C, G, T, where the JS throws.
pub fn stack_dg(a: u8, b: u8) -> f64 { let t = nn(a, b); t.0 - (310.15 * t.1) / 1000.0 }

fn strand_conc(c: &Conditions, self_comp: bool, overlap: bool) -> f64 {
    if overlap {
        return ((c.overlap_conc_nm.unwrap_or(c.primer_nm)) * 1e-9) / if self_comp { 1.0 } else { 4.0 };
    }
    if self_comp { return c.primer_nm * 1e-9 }
    if c.strand_model == "primerExcess" { return (c.primer_nm - c.template_nm / 2.0) * 1e-9 }
    if c.strand_model == "equimolar" { return (2.0 * c.primer_nm * 1e-9) / 4.0 }
    (c.primer_nm * 1e-9) / 4.0
}

/// Owczarzy et al. salt corrections to a Tm at 1 M Na+ (kelvin in, kelvin out). See the JS for what was checked.
fn owczarzy_tm(tm1m: f64, s: &str, c: &Conditions) -> f64 {
    let gc = s.bytes().filter(|b| *b == b'G' || *b == b'C').count() as f64;
    let nbp = s.len() as f64;
    let f_gc = gc / nbp;
    let mon = (c.mono_mm + c.tris_mm / 2.0) / 1000.0;
    let mg = free_mg_c(c) / 1000.0;
    let ln_mon = mon.ln();
    let monovalent = || 1.0 / tm1m + (4.29 * f_gc - 3.95) * 1e-5 * ln_mon + 9.40e-6 * ln_mon * ln_mon;
    if !(mg > 0.0) { return 1.0 / monovalent() }
    let ln_mg = mg.ln();
    let ratio = if mon > 0.0 { mg.sqrt() / mon } else { f64::INFINITY };
    if ratio < 0.22 { return 1.0 / monovalent() }
    let (mut a, mut d, mut g) = (3.92e-5, 1.42e-5, 8.31e-5);
    if ratio < 6.0 {
        a = 3.92e-5 * (0.843 - 0.352 * mon.sqrt() * ln_mon);
        d = 1.42e-5 * (1.279 - 4.03e-3 * ln_mon - 8.03e-3 * ln_mon * ln_mon);
        g = 8.31e-5 * (0.486 - 0.258 * ln_mon + 5.25e-3 * ln_mon * ln_mon * ln_mon);
    }
    let (b, cc, e, f) = (-9.11e-6, 6.26e-5, -4.82e-4, 5.25e-4);
    1.0 / (1.0 / tm1m + a + b * ln_mg + f_gc * (cc + d * ln_mg) + (1.0 / (2.0 * (nbp - 1.0))) * (e + f * ln_mg + g * ln_mg * ln_mg))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Energies {
    #[serde(rename = "dH")]
    pub dh: f64,
    #[serde(rename = "dS")]
    pub ds: f64,
    #[serde(rename = "dG37")]
    pub dg37: f64,
    pub na: f64,
    pub ceff: f64,
}
const NAN_ENERGIES: Energies = Energies { dh: f64::NAN, ds: f64::NAN, dg37: f64::NAN, na: f64::NAN, ceff: f64::NAN };

struct Core { tm: f64, e: Energies }

fn core(s: &str, c: &Conditions, overlap: bool) -> Core {
    if s.len() < 2 { return Core { tm: f64::NAN, e: NAN_ENERGIES } }
    let (dh, mut ds) = sums(s.as_bytes());
    let self_comp = crate::dna::reverse_complement(s) == s;
    if self_comp { ds += SYMMETRY_DS }
    let ceff = strand_conc(c, self_comp, overlap);
    let dg37 = dh - (310.15 * ds) / 1000.0;
    if c.salt_model == "owczarzy" && EXPERIMENTAL_OWCZARZY {
        let t = owczarzy_tm((dh * 1000.0) / (ds + R * ceff.ln()), s, c) - 273.15;
        return Core { tm: t, e: Energies { dh, ds, dg37, na: c.mono_mm + c.tris_mm / 2.0, ceff } };
    }
    let na = na_for(c);
    ds += 0.368 * (s.len() as f64 - 1.0) * (na / 1000.0).ln(); // salt, per phosphate
    let t = (dh * 1000.0) / (ds + R * ceff.ln()) - 273.15;
    Core { tm: t, e: Energies { dh, ds, dg37, na, ceff } }
}

/// The long-DNA formula (Tm = 81.5 + 16.6 log10[Na+] + 0.41 GC% - 675 / length): a rough guide for long duplexes.
pub fn long_dna_tm(gc_percent: f64, length: f64, cond: &Value) -> f64 {
    81.5 + 16.6 * js_max(1e-3, effective_monovalent(cond) / 1000.0).log10() + 0.41 * gc_percent - 675.0 / length
}

// ── labels ───────────────────────────────────────────────────────────────────

fn model_id(c: &Conditions) -> String {
    let salt = if c.salt_model == "owczarzy" && EXPERIMENTAL_OWCZARZY { "owczarzy" } else if c.salt_model == "sl98-mono-only" { "mono-only" } else { "vonahsen" };
    let mut s = format!("sl98+{salt}");
    if c.strand_model != "ct4" { s.push('/'); s.push_str(&c.strand_model) }
    if c.free_mg == "equilibrium" { s.push_str("/mg-equilibrium") }
    s
}

/// `String(Math.round(x * 10^d) / 10^d)`.
pub fn fix(x: f64, d: i32) -> String {
    let p = 10f64.powi(d);
    js_num_str(js_round(x * p) / p)
}

fn salt_label(m: &str) -> &'static str {
    match m {
        "sl98-mono-only" => "monovalent ions only (Mg²⁺ ignored)",
        "owczarzy" => "Owczarzy 2004/2008",
        _ => "salt correction of von Ahsen 2001",
    }
}
fn strand_label(m: &str) -> &'static str {
    match m { "primerExcess" => "primer in excess", "equimolar" => "equimolar strands", _ => "C/4 form" }
}
fn part_label(role: &str) -> &'static str {
    match role {
        "full" => "whole primer",
        "overlap" => "shared overlap",
        _ => "pairing part of each primer (a 5′ tail is not counted)",
    }
}

fn additive_shift_c(c: &Conditions) -> Option<f64> {
    let (d, f) = (c.additives.dmso_pct, c.additives.formamide_pct);
    if !(d > 0.0 || f > 0.0) { return None }
    if let Some(cs) = c.additives.custom_shift_per_pct { if cs.is_finite() { return Some(cs * (d + f)) } }
    Some(ADDITIVE_DMSO * d + ADDITIVE_FORMAMIDE * f)
}
/// Advisory shift, degrees C, from additives; `None` when none is set. Never added to the Tm.
pub fn additive_shift(cond: &Value) -> Option<f64> { additive_shift_c(&normalise_conditions(cond)) }

fn additive_text(c: &Conditions) -> String {
    let a = &c.additives;
    let Some(sh) = additive_shift_c(c) else { return String::new() };
    let mut parts = Vec::new();
    if a.dmso_pct > 0.0 { parts.push(format!("DMSO {}%", fix(a.dmso_pct, 2))) }
    if a.formamide_pct > 0.0 { parts.push(format!("formamide {}%", fix(a.formamide_pct, 2))) }
    format!("; {} (advisory shift about {} °C, not included in the Tm shown)", parts.join(", "), fix(sh, 1))
}

fn preset_label(c: &Conditions) -> String {
    let p = preset(&c.preset);
    format!("{}{}", p.label, if p.approximation { " (approximation)" } else { "" })
}

/// The words that go with a Tm.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Described {
    pub footer: String,
    pub tooltip: String,
    pub lines: Vec<String>,
}

/// The words that go with a Tm: footer, tooltip and the assumption lines. `result` (a `tm` result, optional) adds
/// the part used to the footer and the number to the tooltip; `role` can be given instead ("binding", "full", "overlap").
pub fn describe_conditions(cond: &Value, result: Option<&TmResult>, role0: Option<&str>) -> Described {
    let c = normalise_conditions(cond);
    let free = free_mg_c(&c);
    let role = role0.filter(|r| !r.is_empty()).map(|r| r.to_string()).unwrap_or_else(|| result.map_or("binding".to_string(), |r| r.parts.role.clone()));
    let no_mg = free == 0.0 && (c.mg_mm > 0.0 || c.dntp_mm > 0.0);
    let overlap = role == "overlap";
    let footer = format!(
        "Tm: nearest-neighbour model (SantaLucia 1998), {}; {} mM Na⁺/K⁺, {} mM Mg²⁺, {} mM dNTP, {} nM {} ({}){}. {}Preset: {}. Part used: {}. Calculated Tm is an estimate; other tools can differ by several °C.",
        salt_label(&c.salt_model), fix(c.mono_mm, 3), fix(c.mg_mm, 3), fix(c.dntp_mm, 3),
        fix(if overlap && c.overlap_conc_nm.is_some() { c.overlap_conc_nm.unwrap() } else { c.primer_nm }, 3),
        if overlap { "strands" } else { "primer" },
        if overlap { "C/4 form" } else { strand_label(&c.strand_model) },
        additive_text(&c),
        if no_mg { "No free Mg²⁺ after dNTP binding. " } else { "" },
        preset_label(&c), part_label(&role)
    );
    let part_word = match role.as_str() { "full" => "the whole primer", "overlap" => "the shared overlap", _ => "the pairing part" };
    let len = result.map_or(String::new(), |r| format!(" ({} bases)", utf16_len(&r.parts.seq)));
    let lead = match result {
        Some(r) if r.tm.is_finite() => format!("{}{} °C. ", if r.upper_bound { "Up to " } else { "Tm " }, js_to_fixed(r.tm, 1)),
        _ => String::new(),
    };
    let tooltip = format!(
        "{}Nearest-neighbour (SantaLucia 1998), {} mM K+/Na+, {} mM Mg2+ ({} mM free after {} mM dNTP), {} nM primer, {}. Of {}{}.{}",
        lead, fix(c.mono_mm, 3), fix(c.mg_mm, 3), fix(free, 2), fix(c.dntp_mm, 3), fix(c.primer_nm, 3),
        if additive_shift_c(&c).is_none() { "no additives" } else { "additives advisory only" },
        part_word, len,
        if result.is_some_and(|r| r.upper_bound) { " The site is imperfect, so the real Tm is lower." } else { "" }
    );
    Described { footer, tooltip, lines: describe_assumptions_c(&c) }
}

fn describe_assumptions_c(c: &Conditions) -> Vec<String> {
    let free = free_mg_c(c);
    let salt = if c.salt_model == "owczarzy" && EXPERIMENTAL_OWCZARZY {
        format!("Monovalent ions {} mM and free Mg2+ {} mM (after dNTP) used directly (Owczarzy 2004/2008)", fix(c.mono_mm + c.tris_mm / 2.0, 3), fix(free, 2))
    } else {
        format!(
            "Na+ equivalent {} mM ({} mM{}{})", fix(na_for(c), 1), fix(c.mono_mm, 3),
            if c.tris_mm != 0.0 && !c.tris_mm.is_nan() { format!(" + Tris/2 {} mM", fix(c.tris_mm / 2.0, 3)) } else { String::new() },
            if c.salt_model == "sl98-mono-only" { ", Mg2+ ignored".to_string() } else { format!(" + Mg2+ {} mM free after dNTP", fix(free, 2)) }
        )
    };
    vec![
        "Nearest-neighbour set: SantaLucia 1998 (unified)".into(),
        salt,
        format!("Strand model: {} ({} nM primer)", strand_label(&c.strand_model), fix(c.primer_nm, 3)),
        "No dangling ends, terminal mismatches or internal mismatches".into(),
    ]
}
pub fn describe_assumptions(cond: &Value) -> Vec<String> { describe_assumptions_c(&normalise_conditions(cond)) }

/// The lines of the details popover: assumptions, warnings, equations with citations, numbers.
pub fn detail_lines(result: Option<&TmResult>, cond: &Value) -> Vec<String> {
    let mut out = match result { Some(r) => r.assumptions.clone(), None => describe_assumptions(cond) };
    if let Some(r) = result { for w in &r.warnings { out.push(format!("Warning: {w}")) } }
    out.push("Tm = 1000 ΔH / (ΔS + 0.368 (n − 1) ln[Na⁺] + R ln C_eff) − 273.15 (SantaLucia 1998; Marky and Breslauer 1987)".into());
    out.push("[Na⁺] equivalent = [monovalent] + 120 √[free Mg²⁺] (von Ahsen et al. 2001)".into());
    if let Some(r) = result {
        let e = &r.energies;
        if e.dh.is_finite() {
            out.push(format!(
                "ΔH {} kcal/mol, ΔS {} cal/K/mol, ΔG37 {} kcal/mol; equivalent monovalent {} mM; strand term {} nM",
                fix(e.dh, 1), fix(e.ds, 1), fix(e.dg37, 2), fix(e.na, 1), fix(e.ceff * 1e9, 3)
            ));
        }
    }
    out.push("Different tools use different nearest-neighbour sets, salt corrections and concentration conventions, so the same primer can show several degrees' difference. What matters is using one model consistently when comparing your own primers.".into());
    out
}

fn esc_html(x: &str) -> String {
    let mut o = String::new();
    for c in x.chars() {
        match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), '\'' => o.push_str("&#39;"), c => o.push(c) }
    }
    o
}

/// The note that goes under every table or panel showing a Tm, as an HTML string: the footer wording, and a small
/// native disclosure with the details. `sample` is an optional `tm` result whose own numbers go in the details.
pub fn note_html(cond: &Value, role: Option<&str>, sample: Option<&TmResult>) -> String {
    let d = describe_conditions(cond, sample, role);
    let lines = detail_lines(sample, cond);
    let items: String = lines.iter().map(|l| format!("<li>{}</li>", esc_html(l))).collect();
    format!(
        "<div class=\"pp-hint pp-tmnote\">{} <details class=\"pp-tmdet\" style=\"display:inline\"><summary style=\"display:inline;cursor:pointer\" title=\"How this Tm was calculated\" aria-label=\"Details of the Tm calculation\">ⓘ</summary><ul>{}</ul></details></div>",
        esc_html(&d.footer), items
    )
}

/// The short tooltip for a Tm result.
pub fn tip_text(cond: &Value, result: Option<&TmResult>) -> String { describe_conditions(cond, result, None).tooltip }

// ── input checks and the public Tm ───────────────────────────────────────────

const RANGE_NOTE: &str = " This is outside the range the published correction was fitted to; treat the number as a rough guide.";

fn check_input(raw: &str, s: &str, c: &Conditions) -> (Vec<String>, Vec<String>) {
    let (mut fatal, mut range) = (Vec::<String>::new(), Vec::<String>::new());
    let compact: usize = raw.to_uppercase().chars().filter(|ch| !js_is_space(*ch)).map(|ch| ch.len_utf16()).sum();
    if s.len() != compact {
        fatal.push("The sequence has letters other than A, C, G and T (such as N or U), so no melting temperature is calculated.".into());
    } else if s.len() < 2 {
        fatal.push("A melting temperature needs at least 2 bases.".into());
    }
    let nums = [c.mono_mm, c.tris_mm, c.mg_mm, c.dntp_mm, c.primer_nm, c.template_nm];
    if nums.iter().any(|x| !x.is_finite()) {
        fatal.push("A salt or concentration setting is not a number.".into());
    } else {
        if c.primer_nm <= 0.0 {
            fatal.push("The primer concentration must be above zero.".into());
        } else if c.strand_model == "primerExcess" && !(c.primer_nm - c.template_nm / 2.0 > 0.0) {
            fatal.push("The template concentration is too high for the primer-in-excess model.".into());
        }
        if let Some(o) = c.overlap_conc_nm { if !(o > 0.0) { fatal.push("The overlap concentration must be above zero.".into()) } }
        if nums.iter().any(|x| *x < 0.0) {
            fatal.push("Salt, dNTP and concentration amounts cannot be negative.".into());
        } else if !(na_for(c) > 0.0) {
            fatal.push("There is no salt (monovalent ions or free Mg2+) in the conditions, so no melting temperature is calculated.".into());
        }
    }
    if fatal.is_empty() {
        let na = na_for(c);
        let free = if c.salt_model == "sl98-mono-only" { 0.0 } else { free_mg_c(c) };
        if na < 50.0 - 1e-9 || na > 1100.0 { range.push(format!("The sodium equivalent ({} mM) is outside 50 to 1100 mM.{}", fix(na, 1), RANGE_NOTE)) }
        if free > 10.0 { range.push(format!("Free Mg2+ above 10 mM.{RANGE_NOTE}")) }
        if free == 0.0 && c.mono_mm < 20.0 { range.push(format!("Very little salt (no free Mg2+ and under 20 mM monovalent).{RANGE_NOTE}")) }
        if s.len() < 8 || s.len() > 60 { range.push(format!("A length of {} bases is outside 8 to 60.{}", s.len(), RANGE_NOTE)) }
        if c.primer_nm < 10.0 || c.primer_nm > 10000.0 { range.push(format!("A primer concentration of {} nM is outside 10 nM to 10 µM.{}", fix(c.primer_nm, 3), RANGE_NOTE)) }
    }
    (fatal, range)
}

/// Which bases a `tm` result is about.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TmParts {
    pub role: String,
    pub seq: String,
    pub from: usize,
    pub to: usize,
}

/// A melting-temperature result: the number (NaN, shown as null, with a warning saying why, for anything that
/// cannot be calculated) and everything needed to explain it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TmResult {
    pub tm: f64,
    pub model: String,
    pub conditions: Conditions,
    pub assumptions: Vec<String>,
    pub warnings: Vec<String>,
    pub parts: TmParts,
    #[serde(rename = "upperBound")]
    pub upper_bound: bool,
    /// Advisory degrees C from additives (null if none); never part of `tm`.
    #[serde(rename = "additiveShift")]
    pub additive_shift: Option<f64>,
    pub energies: Energies,
}

/// Options of `tm`: the role of the sequence ("binding", "full", "overlap"; "full" if none), where it starts in
/// its primer, and whether it is only an upper bound (the real duplex has mismatches).
#[derive(Debug, Clone, Default)]
pub struct TmOpts {
    pub role: Option<String>,
    pub from: usize,
    pub upper_bound: bool,
}
impl TmOpts {
    pub fn role(r: &str) -> Self { Self { role: Some(r.into()), ..Default::default() } }
}

/// Melting temperature of `seq` paired with its perfect complement. Letters outside A, C, G, T are never dropped.
pub fn tm(seq: &str, cond: &Value, opts: &TmOpts) -> TmResult { tm_c(seq, &normalise_conditions(cond), opts) }

/// `tm` with conditions that are already normalised.
pub fn tm_c(seq: &str, c: &Conditions, o: &TmOpts) -> TmResult {
    let s = clean(seq);
    let (fatal, range) = check_input(seq, &s, c);
    let mut warnings = fatal.clone();
    warnings.extend(range);
    if c.salt_model == "owczarzy" {
        if !EXPERIMENTAL_OWCZARZY {
            warnings.push("The Owczarzy salt model is switched off until its coefficients are verified; the default salt model was used.".into());
        } else if s.len() < 6 || s.len() > 60 {
            warnings.push(format!("The Owczarzy salt correction was tested on duplexes of 6 to 60 base pairs; this one has {}.", s.len()));
        }
    }
    if o.upper_bound { warnings.push("Contains mismatches or gaps; the Tm of a perfect duplex of these bases is an upper bound.".into()) }
    let (tm, energies) = if fatal.is_empty() { let k = core(&s, c, o.role.as_deref() == Some("overlap")); (k.tm, k.e) } else { (f64::NAN, NAN_ENERGIES) };
    TmResult {
        tm, model: model_id(c), conditions: c.clone(), assumptions: describe_assumptions_c(c), warnings,
        parts: TmParts { role: o.role.clone().unwrap_or_else(|| "full".into()), from: o.from, to: o.from + s.len(), seq: s },
        upper_bound: o.upper_bound, additive_shift: additive_shift_c(c), energies,
    }
}

/// Where a primer's 5' tail ends: give `annealed_length` (3' bases that pair) or `tail` (5' bases that do not).
#[derive(Debug, Clone, Default)]
pub struct TailSpec {
    pub annealed_length: Option<usize>,
    pub tail: usize,
    pub upper_bound: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrimerTm {
    pub full: TmResult,
    pub binding: TmResult,
    #[serde(rename = "usedFor")]
    pub used_for: String,
    pub tail: String,
}

/// A primer with a 5' tail: `binding` is the part that pairs with the template, `full` is the whole primer
/// against its perfect complement.
pub fn tm_primer(full_seq: &str, w: &TailSpec, cond: &Value) -> PrimerTm {
    let s: String = full_seq.to_uppercase().chars().filter(|c| !js_is_space(*c)).collect();
    let len = utf16_len(&s);
    let tail = match w.annealed_length { Some(a) => len.saturating_sub(a), None => w.tail };
    PrimerTm {
        full: tm(&s, cond, &TmOpts::role("full")),
        binding: tm(&u16_slice(&s, tail, None), cond, &TmOpts { role: Some("binding".into()), from: tail, upper_bound: w.upper_bound }),
        used_for: "binding".into(),
        tail: u16_slice(&s, 0, Some(tail)),
    }
}

/// The shared overlap of two joined pieces, as a fully complementary duplex at the overlap concentration.
pub fn tm_overlap(overlap_seq: &str, cond: &Value) -> TmResult { tm(overlap_seq, cond, &TmOpts::role("overlap")) }

// ── annealing guidance: advice, separate from Tm ─────────────────────────────

/// One primer's pairing-part result, as `annealing` reads it.
#[derive(Debug, Clone, Copy)]
pub struct AnnealInput { pub tm: f64, pub upper_bound: bool }
impl From<&TmResult> for AnnealInput { fn from(r: &TmResult) -> Self { Self { tm: r.tm, upper_bound: r.upper_bound } } }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Annealing {
    pub suggestion: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<[f64; 2]>,
    pub text: String,
    pub basis: String,
}

/// Starting-point advice for the annealing step from the pairing-part results of a pair's primers and the
/// preset's rule. Not a prediction.
pub fn annealing(results: &[AnnealInput], cond: &Value) -> Annealing {
    let c = normalise_conditions(cond);
    let pr = preset(&c.preset);
    let rule: Option<(f64, f64, Option<f64>)> = match pr.anneal_rule.as_str() {
        "standard" => Some((-5.0, -3.0, None)),
        "proofreading" => Some((0.0, 3.0, Some(EXTENSION_C - 2.0))),
        _ => None,
    };
    let list: Vec<&AnnealInput> = results.iter().filter(|r| r.tm.is_finite()).collect();
    let Some((rf, rt, cap)) = rule else {
        return Annealing { suggestion: f64::NAN, range: None, text: "No annealing advice for this preset; follow your polymerase's own instructions.".into(), basis: format!("preset {}", pr.id) };
    };
    if list.is_empty() { return Annealing { suggestion: f64::NAN, range: None, text: String::new(), basis: "no melting temperature available".into() } }
    let low = list.iter().fold(f64::INFINITY, |a, r| a.min(r.tm));
    let (mut x, mut y) = (low + rf, low + rt);
    if let Some(cap) = cap { y = y.min(cap); x = x.min(y) }
    let text = format!(
        "Starting point for annealing: {} to {} °C. This is advice from a general rule for the chosen preset, based on the lower primer Tm of the pairing parts ({} °C); follow your polymerase's own instructions and optimise with a gradient.{}",
        fix(x, 0), fix(y, 0), fix(low, 1), if list.iter().any(|r| r.upper_bound) { " One primer pairs imperfectly; the real Tm is lower." } else { "" }
    );
    Annealing { suggestion: x, range: Some([x, y]), text, basis: format!("lower pairing-part Tm {} °C, preset {}", fix(low, 1), pr.id) }
}
