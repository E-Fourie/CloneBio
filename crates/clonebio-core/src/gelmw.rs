//! Port of `main:app/js/core/gelmw.js`: a size estimate for a protein on an SDS gel that knows about modifications, with flags for
//! sequences known to run at the wrong size.
//!
//! Calibration: SDS-polyacrylamide gels separate by size so that log10(mass) falls roughly linearly with relative mobility
//! (Weber K, Osborn M (1969) J Biol Chem 244:4406-4412; Laemmli UK (1970) Nature 227:680-685 for the gel system).
//! The estimate is the mass of the chain with its modifications. It is NOT a prediction of where the band will run: it is the mass the
//! band would show if SDS bound evenly. The flags name the known reasons a band runs apart from that mass.
//! Flag thresholds are CloneBio's own setting, no source exists for them (UNVERIFIED as thresholds); they are shown with each flag.
//! Qualitative effects: Rath A et al. (2009) Proc Natl Acad Sci USA 106:1760-1765 (membrane proteins bind extra SDS and run faster);
//! Guan Y et al. (2015) Sci Rep 5:13370 (acidic proteins run slower than their mass).
//!
//! `estimate` calls `protein` and `proteolysis` directly.

pub use crate::numfmt::to_fixed as js_to_fixed;

use crate::gel::{js_log10, js_num_str};
use serde::Serialize;
use serde_json::{json, Map, Value};

/// The calls `estimate` makes into the protein and proteolysis modules, by their JS names, with JS-shaped arguments and results:
/// `clean(text) -> {seq, unknown}`, `counts(seq) -> {A..Y: n}`, `gravy(seq)`, `isoelectricPoint(seq)`, `hydropathy(seq, window) ->
/// [number|null]`, `intactMass(seq, opts) -> {average, warnings, ..}`.
struct Native;

impl Native {
    fn call(&self, name: &str, args: &Value) -> Value {
        let text = args[0].as_str().unwrap_or("");
        match name {
            "clean" => serde_json::to_value(crate::protein::clean(text)).unwrap(),
            "counts" => {
                let c = crate::protein::counts(text);
                Value::Object("ACDEFGHIKLMNPQRSTVWY".chars().map(|a| (a.to_string(), json!(c.get(a)))).collect())
            }
            "gravy" => json!(crate::protein::gravy(text)),
            "isoelectricPoint" => json!(crate::protein::isoelectric_point(text)),
            "hydropathy" => serde_json::to_value(crate::protein::hydropathy(text, args[1].as_u64().unwrap_or(19) as u32)).unwrap(),
            "intactMass" => {
                let o: crate::proteolysis::IntactOpts = serde_json::from_value(args[1].clone()).unwrap_or_default();
                serde_json::to_value(crate::proteolysis::intact_mass(text, &o)).unwrap()
            }
            _ => Value::Null,
        }
    }
}

/// The rules of thumb, shown to the person.
pub struct Thresholds { pub acidic: f64, pub basic: f64, pub proline: f64, pub tm_window: usize, pub tm_average: f64, pub small: f64 }
pub const T: Thresholds = Thresholds { acidic: 0.25, basic: 0.2, proline: 0.1, tm_window: 19, tm_average: 1.6, small: 10000.0 };

fn thresholds_json() -> Value {
    json!({ "acidic": T.acidic, "basic": T.basic, "proline": T.proline, "tmWindow": T.tm_window, "tmAverage": T.tm_average, "small": T.small })
}

/// Sites of the form Asn, any residue except Pro, then Ser or Thr (the N-glycosylation sequon), as 0-based positions of the Asn
/// (in UTF-16 units, as JavaScript counts them).
pub fn sequons(s: &str) -> Vec<usize> {
    let u: Vec<u16> = s.encode_utf16().collect();
    let mut at = Vec::new();
    let mut i = 0;
    while i + 2 < u.len() {
        if u[i] == b'N' as u16 && u[i + 1] != b'P' as u16 && (u[i + 2] == b'S' as u16 || u[i + 2] == b'T' as u16) { at.push(i); }
        i += 1;
    }
    at
}


/// One modification asked for: `{ id, count }` (count defaults to 1 inside the mass calculation).
#[derive(Debug, Clone, Default)]
pub struct Mod { pub id: String, pub count: Option<f64> }

/// Options for [`estimate`]: `mods`, `glycanMass` (default 2500 Da per site), `reduced` (default true), `removeMet`.
#[derive(Debug, Clone)]
pub struct EstimateOpts { pub mods: Vec<Mod>, pub glycan_mass: f64, pub reduced: bool, pub remove_met: Option<bool> }
impl Default for EstimateOpts { fn default() -> Self { EstimateOpts { mods: vec![], glycan_mass: 2500.0, reduced: true, remove_met: None } } }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Range { pub low: f64, pub high: f64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Flag { pub id: &'static str, pub direction: &'static str, pub strength: &'static str, pub text: String, pub basis: String }

/// The estimate. For an empty sequence only the first five fields are present (`stats` is empty), as in the JS.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estimate {
    pub theoretical: f64,
    pub with_mods: f64,
    pub range: Range,
    pub flags: Vec<Flag>,
    pub stats: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glyco_sites: Option<Vec<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thresholds: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknown: Option<Value>,
}

fn num(x: f64) -> Value {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9e15 { json!(x as i64) } else { json!(x) }
}

fn f(v: &Value) -> f64 { v.as_f64().unwrap_or(f64::NAN) }

/// A size estimate for a protein, with flags for sequences known to run at the wrong size.
pub fn estimate(text: &str, opts: &EstimateOpts) -> Estimate {
    let tools = Native;
    let o = opts;
    let cl = tools.call("clean", &json!([text]));
    let s = cl["seq"].as_str().unwrap_or("").to_string();
    let n = s.chars().count() as f64;
    if n == 0.0 {
        return Estimate { theoretical: 0.0, with_mods: 0.0, range: Range { low: 0.0, high: 0.0 }, flags: vec![], stats: json!({}), glyco_sites: None, thresholds: None, warnings: None, unknown: None };
    }
    let plain = tools.call("intactMass", &json!([s, {}]));
    let mut mass_opts = Map::new();
    mass_opts.insert("mods".into(), Value::Array(o.mods.iter().map(|m| {
        let mut e = Map::new();
        e.insert("id".into(), json!(m.id));
        if let Some(c) = m.count { e.insert("count".into(), num(c)); }
        Value::Object(e)
    }).collect()));
    if let Some(r) = o.remove_met { mass_opts.insert("removeMet".into(), json!(r)); }
    let with_mods = tools.call("intactMass", &json!([s, Value::Object(mass_opts)]));
    let c = tools.call("counts", &json!([s]));
    let k = |a: &str| f(&c[a]);
    let (acidic, basic, proline) = ((k("D") + k("E")) / n, (k("K") + k("R")) / n, k("P") / n);
    let gravy = f(&tools.call("gravy", &json!([s])));
    let pi = f(&tools.call("isoelectricPoint", &json!([s])));
    let cys = k("C");
    let tm = if n >= T.tm_window as f64 {
        let hp = tools.call("hydropathy", &json!([s, T.tm_window]));
        hp.as_array().map(|a| a.iter().any(|x| !x.is_null() && f(x) >= T.tm_average)).unwrap_or(false)
    } else { false };
    let sites = sequons(&s);
    let phospho = o.mods.iter().find(|m| m.id == "phospho").and_then(|m| m.count).filter(|c| *c != 0.0 && !c.is_nan()).unwrap_or(0.0);
    let lipid = o.mods.iter().filter(|m| ["myristoyl", "palmitoyl", "farnesyl"].contains(&m.id.as_str())).count();
    let avg = f(&with_mods["average"]);
    let mut flags: Vec<Flag> = Vec::new();
    let mut flag = |id, direction, strength, text: String, basis: String| flags.push(Flag { id, direction, strength, text, basis });
    if acidic >= T.acidic || pi < 4.5 {
        flag("acidic", "slower", "likely", format!("Rich in Asp and Glu ({}%, pI {}): acidic proteins bind less SDS and usually run as if larger than their mass.", js_to_fixed(acidic * 100.0, 0), js_to_fixed(pi, 1)), format!("acidic fraction at or above {}% or pI below 4.5; Guan et al. 2015", js_num_str(T.acidic * 100.0)));
    }
    if basic >= T.basic {
        flag("basic", "slower", "possible", format!("Rich in Lys and Arg ({}%): very basic proteins such as histones can run slower than their mass.", js_to_fixed(basic * 100.0, 0)), format!("basic fraction at or above {}%", js_num_str(T.basic * 100.0)));
    }
    if tm {
        flag("membrane", "faster", "likely", "A stretch of 19 residues with average hydropathy at or above 1.6 suggests a membrane-spanning segment. Such proteins bind extra SDS and often run faster than their mass, and may aggregate on boiling.".into(), "Kyte and Doolittle window of 19 averaging at least 1.6; Rath et al. 2009".into());
    } else if gravy >= 0.4 {
        flag("hydrophobic", "faster", "possible", format!("Very hydrophobic overall (GRAVY {}): can bind extra SDS and run faster than its mass.", js_to_fixed(gravy, 2)), "GRAVY at or above 0.4".into());
    }
    if proline >= T.proline {
        flag("proline", "slower", "possible", format!("Proline-rich ({}%): stiff chains often run slower than their mass.", js_to_fixed(proline * 100.0, 0)), format!("proline fraction at or above {}%", js_num_str(T.proline * 100.0)));
    }
    if !sites.is_empty() {
        flag("glyco", "smear", "likely", format!("{} possible N-glycosylation site(s) (Asn, not Pro, then Ser or Thr). A glycosylated protein runs larger than its chain and often as a smear or several bands.", sites.len()), format!("sequon N-X-S/T with X not Pro; at {} Da per occupied site (an assumption you can change)", js_num_str(o.glycan_mass)));
    }
    if phospho != 0.0 {
        flag("phospho", "slower", "possible", "Phosphorylation adds only 80 Da per site to the mass but often shifts a band upward.".into(), "phosphorylation entered".into());
    }
    if lipid > 0 {
        flag("lipid", "faster", "possible", "A fatty-acid or prenyl group can make a protein bind more SDS and run faster.".into(), "lipid modification entered".into());
    }
    if !o.reduced && cys >= 2.0 {
        flag("disulfide", "either", "possible", "Not reduced: disulfide bonds inside the chain make it compact and run faster; bonds between chains join them into larger species.".into(), "two or more Cys and no reducing agent".into());
    }
    if avg < T.small {
        flag("small", "note", "likely", "Under 10 kDa: such small proteins are poorly resolved on ordinary glycine gels. Use a Tricine system or a high-percentage gel.".into(), "mass below 10,000 Da".into());
    }
    let extra = sites.len() as f64 * o.glycan_mass;
    Estimate {
        theoretical: f(&plain["average"]), with_mods: avg,
        range: Range { low: avg, high: avg + if sites.is_empty() { 0.0 } else { extra } },
        glyco_sites: Some(sites.iter().map(|i| i + 1).collect()), flags,
        stats: json!({ "acidic": acidic, "basic": basic, "proline": proline, "gravy": gravy, "pI": pi, "cys": cys }),
        thresholds: Some(thresholds_json()), warnings: Some(with_mods["warnings"].clone()), unknown: Some(cl["unknown"].clone()),
    }
}

/// A straight-line fit of log10(size in kDa) against relative mobility.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Calibration { pub a: f64, pub b: f64, pub r2: f64, pub n: usize }

/// A marker band: its size in kDa and relative mobility.
#[derive(Debug, Clone, Copy)]
pub struct Marker { pub k_da: f64, pub rf: f64 }

/// Least-squares line of log10(kDa) = a + b x rf through the marker bands (bands with no positive size or no finite position are left out).
pub fn calibrate(markers: &[Marker]) -> Result<Calibration, String> {
    let pts: Vec<(f64, f64)> = markers.iter().filter(|m| m.k_da > 0.0 && m.rf.is_finite()).map(|m| (m.rf, js_log10(m.k_da))).collect();
    if pts.len() < 2 { return Err("Two marker bands are needed to calibrate.".into()) }
    let n = pts.len() as f64;
    let mx = pts.iter().fold(0.0, |t, p| t + p.0) / n;
    let my = pts.iter().fold(0.0, |t, p| t + p.1) / n;
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for (x, y) in &pts { sxx += (x - mx) * (x - mx); sxy += (x - mx) * (y - my); syy += (y - my) * (y - my); }
    if sxx == 0.0 || sxx.is_nan() { return Err("The marker bands all have the same position.".into()) }
    let b = sxy / sxx;
    let a = my - b * mx;
    Ok(Calibration { a, b, r2: if syy != 0.0 && !syy.is_nan() { (sxy * sxy) / (sxx * syy) } else { 1.0 }, n: pts.len() })
}

/// The size in kDa at a relative mobility.
pub fn size_at(cal: &Calibration, rf: f64) -> f64 { 10f64.powf(cal.a + cal.b * rf) }

/// The relative mobility of a size in kDa.
pub fn rf_of(cal: &Calibration, k_da: f64) -> f64 { (js_log10(k_da) - cal.a) / cal.b }

