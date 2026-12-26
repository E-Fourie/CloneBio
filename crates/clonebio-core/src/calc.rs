//! Unit-aware bench calculators and a seeding and passaging planner. Port of `main:app/js/core/calc.js`.
//! Pure functions; every unit is checked, none is guessed.
//!
//! Dimensions and base units: volume L, mass g, amount mol, time s, molarity mol/L, mass concentration g/L, cell
//! concentration cells/mL, cells (a plain count). Micro is written the Greek mu, the micro sign or u. Compound
//! units are numerator/denominator: mg/mL, ng/uL, nmol/mL, cells/mL.

use crate::thermo::{js_is_space, js_num_str, js_string_to_number, js_to_precision};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Mass of a base pair of double-stranded DNA, g/mol. 650 is the usual rule of thumb (an approximation: it depends
/// on the base composition); change it if you know better.
pub const BP_MASS: f64 = 650.0;

const PREFIXES: [(&str, f64); 7] = [("", 1.0), ("m", 1e-3), ("u", 1e-6), ("n", 1e-9), ("p", 1e-12), ("f", 1e-15), ("k", 1e3)];

/// The simple units: dimension and factor to the dimension's base unit.
fn simple_table() -> &'static HashMap<String, (&'static str, f64)> {
    static T: OnceLock<HashMap<String, (&'static str, f64)>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::new();
        for (p, f) in PREFIXES {
            if p != "k" && p != "f" { m.insert(format!("{p}L"), ("volume", f)); }
            if p != "f" { m.insert(format!("{p}g"), ("mass", f)); }
            m.insert(format!("{p}mol"), ("amount", f));
        }
        m.insert("pg".into(), ("mass", 1e-12));
        m.insert("fmol".into(), ("amount", 1e-15));
        m.insert("l".into(), ("volume", 1.0));
        m.insert("kg".into(), ("mass", 1000.0));
        for (u, d, f) in [("s", "time", 1.0), ("min", "time", 60.0), ("h", "time", 3600.0), ("d", "time", 86400.0), ("cells", "count", 1.0)] { m.insert(u.into(), (d, f)); }
        m
    })
}

fn molar(u: &str) -> Option<f64> {
    match u { "M" => Some(1.0), "mM" => Some(1e-3), "uM" => Some(1e-6), "nM" => Some(1e-9), "pM" => Some(1e-12), _ => None }
}

/// `String(s).trim().replace(/[µμ]/g, 'u')`.
fn norm(s: &str) -> String { s.trim_matches(js_is_space).replace(['µ', 'μ'], "u") }

struct Unit { dim: &'static str, factor: f64, unit: String }

fn parse_unit(u: &str) -> Result<Unit, String> {
    let u = norm(u);
    if let Some(f) = molar(&u) { return Ok(Unit { dim: "molarity", factor: f, unit: u }) }
    if let Some((d, f)) = simple_table().get(&u) { return Ok(Unit { dim: d, factor: *f, unit: u.clone() }) }
    if let Some((a, b)) = u.split_once('/') {
        let letters = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphabetic());
        if letters(a) && letters(b) {
            if let (Some(n), Some(d)) = (simple_table().get(a), simple_table().get(b)) {
                if d.0 == "volume" {
                    let f = n.1 / d.1;
                    match n.0 {
                        "mass" => return Ok(Unit { dim: "massconc", factor: f, unit: u.clone() }), // base g/L
                        "amount" => return Ok(Unit { dim: "molarity", factor: f, unit: u.clone() }), // base mol/L
                        "count" => return Ok(Unit { dim: "cellconc", factor: f, unit: u.clone() }), // base cells/L
                        _ => {}
                    }
                }
            }
        }
    }
    Err(format!("Unknown unit \"{u}\". Use units such as mL, uL, mg, ng, nmol, mM, mg/mL, ng/uL or cells/mL."))
}

/// A number with a unit, and its value in the dimension's base unit.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Quantity {
    pub value: f64,
    pub unit: String,
    pub dim: String,
    pub base: f64,
}

/// A quantity from a number and a unit.
pub fn quantity(value: f64, unit: &str) -> Result<Quantity, String> {
    if !value.is_finite() { return Err(format!("\"{}\" is not a number.", js_num_str(value))) }
    let u = parse_unit(unit)?;
    Ok(Quantity { value, unit: u.unit, dim: u.dim.into(), base: value * u.factor })
}

fn is_line_term(c: char) -> bool { matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') }

/// The end positions the number part of `^\s*([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)` can take from `start`,
/// in the order the regex engine tries them (longest first, then backing off).
fn number_ends(c: &[char], start: usize) -> Vec<usize> {
    let digits = |from: usize| c[from.min(c.len())..].iter().take_while(|x| x.is_ascii_digit()).count();
    let mut ends: Vec<usize> = Vec::new();
    let emit_exp = |end: usize, ends: &mut Vec<usize>| {
        if end < c.len() && (c[end] == 'e' || c[end] == 'E') {
            let ep = end + 1;
            let sp = if ep < c.len() && (c[ep] == '+' || c[ep] == '-') { ep + 1 } else { ep };
            let e_max = digits(sp);
            for e in (1..=e_max).rev() { if !ends.contains(&(sp + e)) { ends.push(sp + e) } }
        }
        if !ends.contains(&end) { ends.push(end) }
    };
    let mut p = start;
    if p < c.len() && (c[p] == '+' || c[p] == '-') { p += 1 }
    let d_int = digits(p);
    if d_int > 0 {
        for idig in (1..=d_int).rev() {
            let q = p + idig;
            if q < c.len() && c[q] == '.' {
                let q1 = q + 1;
                for f in (0..=digits(q1)).rev() { emit_exp(q1 + f, &mut ends) }
                emit_exp(q, &mut ends);
            } else {
                for f in (0..=digits(q)).rev() { emit_exp(q + f, &mut ends) }
            }
        }
    } else if p < c.len() && c[p] == '.' && digits(p + 1) > 0 {
        for f in (1..=digits(p + 1)).rev() { emit_exp(p + 1 + f, &mut ends) }
    }
    ends
}

/// The unit group of `\s*(.+?)\s*$` after the number, with the engine's backtracking (white space can be given
/// back to the unit, and `.` does not match a line break).
fn unit_after(c: &[char], end: usize) -> Option<String> {
    let r = &c[end..];
    let lead = r.iter().take_while(|x| js_is_space(**x)).count();
    for k in (0..=lead).rev() {
        let rest = &r[k..];
        if rest.is_empty() { continue }
        let trailing = rest.iter().rev().take_while(|x| js_is_space(**x)).count();
        let m = (rest.len() - trailing).max(1);
        if rest[..m].iter().any(|x| is_line_term(*x)) { continue }
        return Some(rest[..m].iter().collect());
    }
    None
}

/// Reads "5 mg/mL" into a quantity.
pub fn parse(text: &str) -> Result<Quantity, String> {
    let c: Vec<char> = text.chars().collect();
    let start = c.iter().take_while(|x| js_is_space(**x)).count();
    for end in number_ends(&c, start) {
        if let Some(unit) = unit_after(&c, end) {
            let num: String = c[start..end].iter().collect();
            return quantity(js_string_to_number(&num), &unit);
        }
    }
    Err(format!("Could not read \"{text}\": write a number and a unit, such as 5 mg/mL."))
}

/// What the functions that take a quantity accept: text ("5 mg/mL") or an object with `dim` and a finite `base`.
struct Q { dim: String, base: f64, unit: Option<String> }

fn as_q(v: &Value) -> Result<Q, String> {
    if let Value::String(s) = v {
        let q = parse(s)?;
        return Ok(Q { dim: q.dim, base: q.base, unit: Some(q.unit) });
    }
    if let Value::Object(m) = v {
        let dim = m.get("dim").and_then(|d| d.as_str()).filter(|d| !d.is_empty());
        let base = m.get("base").and_then(|b| b.as_f64()).filter(|b| b.is_finite());
        if let (Some(dim), Some(base)) = (dim, base) {
            return Ok(Q { dim: dim.into(), base, unit: m.get("unit").and_then(|u| u.as_str()).map(|u| u.to_string()) });
        }
    }
    Err("Expected a quantity such as \"5 mg/mL\".".into())
}

/// A converted value.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Converted {
    pub value: f64,
    pub unit: String,
}

/// Converts a quantity (text, or an object from `quantity`) to `unit`. `mw` (g/mol) allows mass <-> amount and mass
/// concentration <-> molarity.
pub fn convert(q: &Value, unit: &str, mw: Option<f64>) -> Result<Converted, String> {
    let q = as_q(q)?;
    let t = parse_unit(unit)?;
    if t.dim == q.dim { return Ok(Converted { value: q.base / t.factor, unit: t.unit }) }
    let need = || -> Result<f64, String> {
        match mw { Some(m) if m > 0.0 => Ok(m), _ => Err(format!("Converting {} to {} needs the molar mass (g/mol).", q.dim, t.dim)) }
    };
    match (q.dim.as_str(), t.dim) {
        ("mass", "amount") | ("massconc", "molarity") => return Ok(Converted { value: q.base / need()? / t.factor, unit: t.unit }),
        ("amount", "mass") | ("molarity", "massconc") => return Ok(Converted { value: q.base * need()? / t.factor, unit: t.unit }),
        _ => {}
    }
    Err(format!("Cannot convert {} ({}) to {} ({}).", q.dim, q.unit.as_deref().unwrap_or("undefined"), t.dim, t.unit))
}

/// A volume in litres written in a sensible unit (mL from half a millilitre up, uL from half a microlitre up).
pub fn auto_volume(litres: f64) -> Converted {
    let a = litres.abs() * (1.0 + 1e-9);
    let (u, f) = if a >= 1.0 { ("L", 1.0) } else if a >= 5e-4 { ("mL", 1e-3) } else if a >= 5e-7 { ("uL", 1e-6) } else { ("nL", 1e-9) };
    Converted { value: litres / f, unit: if u == "uL" { "µL".into() } else { u.into() } }
}

/// What `dilution` takes: C1 V1 = C2 V2 with `c1` the stock, `c2` the wanted concentration, `v2` the final volume.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DilutionIn {
    pub c1: Value,
    pub c2: Value,
    pub v2: Value,
    /// Molar mass (g/mol), to compare a molarity with a mass concentration.
    pub mw: Option<f64>,
    /// Smallest volume worth pipetting, in microlitres (default 1).
    pub min_pipette_ul: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dilution {
    #[serde(rename = "stockL")]
    pub stock_l: f64,
    #[serde(rename = "diluentL")]
    pub diluent_l: f64,
    pub stock: Converted,
    pub diluent: Converted,
    pub factor: f64,
    pub warnings: Vec<String>,
}

/// C1 V1 = C2 V2: the stock volume and diluent volume.
pub fn dilution(inp: &DilutionIn) -> Result<Dilution, String> {
    let (c1, c2, v2) = (as_q(&inp.c1)?, as_q(&inp.c2)?, as_q(&inp.v2)?);
    let mut warnings = Vec::new();
    if v2.dim != "volume" { return Err("The final volume must be a volume (for example 500 uL).".into()) }
    let conc = ["molarity", "massconc", "cellconc"];
    if !conc.contains(&c1.dim.as_str()) || !conc.contains(&c2.dim.as_str()) {
        return Err("Concentrations must be given as a molarity, a mass concentration or cells per volume.".into());
    }
    let mut c2b = c2.base;
    if c1.dim != c2.dim {
        let mw = match inp.mw { Some(m) if m > 0.0 => m, _ => return Err(format!("The stock is {} and the target {}: give the molar mass (g/mol) to compare them.", c1.dim, c2.dim)) };
        let mut pair = [c1.dim.as_str(), c2.dim.as_str()];
        pair.sort();
        if pair.join(",") != "massconc,molarity" { return Err(format!("Cannot compare {} with {}.", c1.dim, c2.dim)) }
        c2b = if c2.dim == "molarity" { c2.base * mw } else { c2.base / mw };
    }
    if !(c2b > 0.0) || !(c1.base > 0.0) { return Err("Concentrations must be above zero.".into()) }
    if c2b > c1.base { return Err("The wanted concentration is higher than the stock: a dilution cannot concentrate.".into()) }
    let v1 = c2b * v2.base / c1.base;
    let diluent = v2.base - v1;
    let min_ul = inp.min_pipette_ul.unwrap_or(1.0);
    if v1 < min_ul * 1e-6 { warnings.push(format!("The stock volume is under {} µL, too small to pipette accurately: make an intermediate dilution first.", js_num_str(min_ul))) }
    Ok(Dilution { stock_l: v1, diluent_l: diluent, stock: auto_volume(v1), diluent: auto_volume(diluent), factor: c1.base / c2b, warnings })
}

/// Picomoles in `ng` nanograms of double-stranded DNA of `bp` base pairs (`mass_per_bp` defaults to 650).
pub fn ds_dna_pmol(ng: f64, bp: f64, mass_per_bp: Option<f64>) -> Result<f64, String> {
    if !(bp > 0.0) { return Err("The length in base pairs must be above zero.".into()) }
    let m = match mass_per_bp { Some(m) if m != 0.0 && !m.is_nan() => m, _ => BP_MASS };
    Ok(ng * 1e-9 / (bp * m) * 1e12)
}
/// Nanograms in `pmol` picomoles of double-stranded DNA of `bp` base pairs.
pub fn ds_dna_ng(pmol: f64, bp: f64, mass_per_bp: Option<f64>) -> Result<f64, String> {
    if !(bp > 0.0) { return Err("The length in base pairs must be above zero.".into()) }
    let m = match mass_per_bp { Some(m) if m != 0.0 && !m.is_nan() => m, _ => BP_MASS };
    Ok(pmol * 1e-12 * bp * m * 1e9)
}

// ── cell culture planner. Vessel areas are entered, never looked up. ────────

/// Area in cm2 of a round well of the given diameter in mm.
pub fn well_area(diameter_mm: f64) -> Result<f64, String> {
    if !(diameter_mm > 0.0) { return Err("The diameter must be above zero.".into()) }
    Ok(std::f64::consts::PI * diameter_mm * diameter_mm / 4.0 / 100.0)
}

/// What `seeding` takes. `stock` is cells per mL as a number or as text ("2e6 cells/mL"); `viability_pct`, when
/// given, makes only live cells count as seeded.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SeedingIn {
    pub area_cm2: Option<f64>,
    pub density_per_cm2: Option<f64>,
    pub final_volume_ml: Option<f64>,
    pub stock: Value,
    pub viability_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Seeding {
    pub cells: f64,
    #[serde(rename = "stockMl")]
    pub stock_ml: f64,
    #[serde(rename = "mediumMl")]
    pub medium_ml: f64,
    #[serde(rename = "finalVolumeMl")]
    pub final_volume_ml: f64,
    #[serde(rename = "liveBasis")]
    pub live_basis: bool,
    pub warnings: Vec<String>,
}

fn per_ml(stock: &Value) -> Result<f64, String> {
    if let Value::Number(n) = stock { return Ok(n.as_f64().unwrap_or(f64::NAN)) }
    let q = as_q(stock)?;
    if q.dim != "cellconc" { return Err("The stock concentration must be cells per volume, such as 1e6 cells/mL.".into()) }
    Ok(q.base / 1000.0) // cells/L to cells/mL
}

/// Cells to seed, and the stock and medium volumes that make them.
pub fn seeding(inp: &SeedingIn) -> Result<Seeding, String> {
    let mut warnings = Vec::new();
    let pos = |v: Option<f64>| v.is_some_and(|x| x > 0.0);
    if !pos(inp.area_cm2) || !pos(inp.density_per_cm2) { return Err("Enter the vessel area (cm²) and the seeding density (cells per cm²).".into()) }
    if !pos(inp.final_volume_ml) { return Err("Enter the final volume of medium in the vessel.".into()) }
    let mut conc = per_ml(&inp.stock)?;
    if !(conc > 0.0) { return Err("The stock concentration must be above zero.".into()) }
    if let Some(v) = inp.viability_pct {
        if !(v > 0.0 && v <= 100.0) { return Err("Viability is a percentage above 0 and up to 100.".into()) }
        conc *= v / 100.0;
    }
    let (area, density, fin) = (inp.area_cm2.unwrap(), inp.density_per_cm2.unwrap(), inp.final_volume_ml.unwrap());
    let cells = area * density;
    let stock_ml = cells / conc;
    let medium_ml = fin - stock_ml;
    if medium_ml < 0.0 {
        return Err(format!("The stock volume needed ({} mL) is more than the final volume: spin the cells down and resuspend them more thickly, or use a larger final volume.", js_to_precision(stock_ml, 3)));
    }
    if stock_ml < 0.001 { warnings.push("The stock volume is under 1 µL: dilute the stock first.".into()) }
    Ok(Seeding { cells, stock_ml, medium_ml, final_volume_ml: fin, live_basis: inp.viability_pct.is_some(), warnings })
}

/// What `passage` takes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PassageIn {
    pub harvested: Option<f64>,
    pub viability_pct: Option<f64>,
    pub area_cm2: Option<f64>,
    pub density_per_cm2: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Passage {
    #[serde(rename = "liveCells")]
    pub live_cells: f64,
    #[serde(rename = "cellsPerVessel")]
    pub cells_per_vessel: f64,
    #[serde(rename = "splitRatio")]
    pub split_ratio: f64,
    pub vessels: f64,
    pub leftover: f64,
}

/// How many vessels a harvest seeds, and what is left over.
pub fn passage(inp: &PassageIn) -> Result<Passage, String> {
    let pos = |v: Option<f64>| v.is_some_and(|x| x > 0.0);
    if !pos(inp.harvested) { return Err("Enter how many cells were harvested.".into()) }
    let v = inp.viability_pct.unwrap_or(100.0);
    if !(v > 0.0 && v <= 100.0) { return Err("Viability is a percentage above 0 and up to 100.".into()) }
    if !pos(inp.area_cm2) || !pos(inp.density_per_cm2) { return Err("Enter the vessel area (cm²) and the seeding density (cells per cm²).".into()) }
    let live = inp.harvested.unwrap() * v / 100.0;
    let per_vessel = inp.area_cm2.unwrap() * inp.density_per_cm2.unwrap();
    let ratio = live / per_vessel;
    let vessels = (ratio + 1e-9).floor();
    Ok(Passage { live_cells: live, cells_per_vessel: per_vessel, split_ratio: ratio, vessels, leftover: live - vessels * per_vessel })
}

/// What `growth` takes: give `n1` to get the hours, or `hours` to get the count.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GrowthIn {
    pub n0: Option<f64>,
    pub doubling_hours: Option<f64>,
    pub n1: Option<f64>,
    pub hours: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Growth {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hours: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n1: Option<f64>,
    pub doublings: f64,
}

/// Exponential growth.
pub fn growth(inp: &GrowthIn) -> Result<Growth, String> {
    let pos = |v: Option<f64>| v.is_some_and(|x| x > 0.0);
    if !pos(inp.n0) { return Err("Enter the starting number of cells.".into()) }
    if !pos(inp.doubling_hours) { return Err("Enter the doubling time in hours.".into()) }
    let (n0, dh) = (inp.n0.unwrap(), inp.doubling_hours.unwrap());
    if let Some(n1) = inp.n1 {
        if !(n1 > 0.0) { return Err("The target number must be above zero.".into()) }
        return Ok(Growth { hours: Some(dh * (n1 / n0).log2()), n1: None, doublings: (n1 / n0).log2() });
    }
    if !inp.hours.is_some_and(|h| h >= 0.0) { return Err("Enter the hours of growth.".into()) }
    let h = inp.hours.unwrap();
    Ok(Growth { hours: None, n1: Some(n0 * 2f64.powf(h / dh)), doublings: h / dh })
}
