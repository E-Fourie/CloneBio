//! Replicate statistics with a biological-versus-technical question. Port of `main:app/js/core/repstats.js`.
//!
//! Student's t distribution function is the regularised incomplete beta function: for t > 0,
//! F(t) = 1 - I_x(df/2, 1/2) / 2 with x = df / (df + t^2). The incomplete beta is evaluated by the continued fraction of Lentz's
//! method. Quantiles are found by bisection on the distribution function, so nothing here is a table lookup. Welch's test: Welch
//! (1947), Biometrika 34:28-35, with the Satterthwaite degrees of freedom. A confidence interval of a mean is
//! mean +/- t(1 - alpha/2, n - 1) * SEM. The statistics assume independent replicates; the prompt in `replicates` exists
//! because technical repeats of one sample are not independent.
//!
//! Values come in as JSON, because the JS takes whatever a spreadsheet paste gives it: numbers, numeric text, blanks and junk.
//! The functions that use `exp`, `ln` and `sin` can differ from the JS engine in the last digit (see the parity test).

use crate::numfmt::is_js_space as js_space;
use crate::cellstats::ln_gamma;
use serde::Serialize;
use serde_json::{json, Map, Value};


fn betacf(a: f64, b: f64, x: f64) -> f64 {
    let tiny = 1e-300;
    let mut c = 1.0;
    let mut d = 1.0 - (a + b) * x / (a + 1.0);
    if d.abs() < tiny { d = tiny }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=500 {
        let m = m as f64;
        let m2 = 2.0 * m;
        let mut aa = m * (b - m) * x / ((a + m2 - 1.0) * (a + m2));
        d = 1.0 + aa * d; if d.abs() < tiny { d = tiny }
        c = 1.0 + aa / c; if c.abs() < tiny { c = tiny }
        d = 1.0 / d; h *= d * c;
        aa = -(a + m) * (a + b + m) * x / ((a + m2) * (a + m2 + 1.0));
        d = 1.0 + aa * d; if d.abs() < tiny { d = tiny }
        c = 1.0 + aa / c; if c.abs() < tiny { c = tiny }
        d = 1.0 / d;
        let del = d * c; h *= del;
        if (del - 1.0).abs() < 1e-15 { break }
    }
    h
}

/// Regularised incomplete beta function I_x(a, b).
pub fn betai(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 { return 0.0 }
    if x >= 1.0 { return 1.0 }
    let bt = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) { bt * betacf(a, b, x) / a } else { 1.0 - bt * betacf(b, a, 1.0 - x) / b }
}

/// Student's t distribution function.
pub fn t_cdf(t: f64, df: f64) -> Result<f64, String> {
    if !(df > 0.0) { return Err("Degrees of freedom must be positive.".into()) }
    if t == 0.0 { return Ok(0.5) }
    let tail = 0.5 * betai(df / 2.0, 0.5, df / (df + t * t));
    Ok(if t > 0.0 { 1.0 - tail } else { tail })
}

/// The p quantile of Student's t distribution.
pub fn t_quantile(p: f64, df: f64) -> Result<f64, String> {
    if !(p > 0.0 && p < 1.0) { return Err("A quantile needs a probability between 0 and 1.".into()) }
    if p == 0.5 { return Ok(0.0) }
    if p < 0.5 { return Ok(-t_quantile(1.0 - p, df)?) }
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    while t_cdf(hi, df)? < p { hi *= 2.0; if hi > 1e12 { break } }
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if t_cdf(mid, df)? < p { lo = mid } else { hi = mid }
    }
    Ok((lo + hi) / 2.0)
}


/// JavaScript's `Number(text)`.
fn js_number(text: &str) -> f64 {
    let s = text.trim_matches(js_space);
    if s.is_empty() { return 0.0 }
    let radix = |digits: &str, r: u32| -> f64 {
        if digits.is_empty() { return f64::NAN }
        let mut v = 0.0f64;
        for c in digits.chars() { match c.to_digit(r) { Some(d) => v = v * r as f64 + d as f64, None => return f64::NAN } }
        v
    };
    if let Some(r) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) { return radix(r, 16) }
    if let Some(r) = s.strip_prefix("0b").or_else(|| s.strip_prefix("0B")) { return radix(r, 2) }
    if let Some(r) = s.strip_prefix("0o").or_else(|| s.strip_prefix("0O")) { return radix(r, 8) }
    match s { "Infinity" | "+Infinity" => return f64::INFINITY, "-Infinity" => return f64::NEG_INFINITY, _ => {} }
    // Rust also reads "inf", "nan" and "infinity"; JS does not, and neither kind is a usable value, so reject them up front
    if s.chars().any(|c| c.is_ascii_alphabetic() && c != 'e' && c != 'E') { return f64::NAN }
    s.parse::<f64>().unwrap_or(f64::NAN)
}

fn usable(v: &Value) -> Option<f64> { v.as_f64().filter(|x| x.is_finite()) }

/// A value that was left out, with where it was.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LeftOut { pub index: usize, pub value: Value }

/// A confidence interval of a mean.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ci { pub lo: f64, pub hi: f64, pub level: f64, pub df: usize, pub t: f64 }

/// What `summarise` returns. Fields the data cannot give are null.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub n: usize,
    pub mean: Option<f64>,
    pub sd: Option<f64>,
    pub sem: Option<f64>,
    pub cv: Option<f64>,
    pub ci: Option<Ci>,
    #[serde(rename = "leftOut")]
    pub left_out: Vec<LeftOut>,
    pub reason: Option<String>,
}

/// Mean, SD, SEM, CV and a confidence interval (default 95%) of a list of values. Text that reads as a number is used;
/// anything else is left out and listed, never turned into zero.
pub fn summarise(values: &Value, level: Option<f64>) -> Result<Summary, String> {
    let level = level.unwrap_or(0.95);
    if !(level > 0.0 && level < 1.0) { return Err("The confidence level is between 0 and 1.".into()) }
    let empty = Vec::new();
    let list = values.as_array().unwrap_or(&empty);
    let (mut x, mut left_out) = (Vec::new(), Vec::new());
    for (i, v) in list.iter().enumerate() {
        let n = match v { Value::String(s) if !s.trim_matches(js_space).is_empty() => Some(js_number(s)).filter(|x| x.is_finite()), v => usable(v) };
        match n { Some(n) => x.push(n), None => left_out.push(LeftOut { index: i, value: v.clone() }) }
    }
    let n = x.len();
    if n == 0 { return Ok(Summary { n, mean: None, sd: None, sem: None, cv: None, ci: None, left_out, reason: Some("There are no usable values.".into()) }) }
    let m = x.iter().fold(0.0, |a, b| a + b) / n as f64;
    if n < 2 {
        return Ok(Summary { n, mean: Some(m), sd: None, sem: None, cv: None, ci: None, left_out, reason: Some("One value gives no spread: the SD, SEM and interval need at least two.".into()) });
    }
    let ss = x.iter().fold(0.0, |a, b| a + (b - m) * (b - m));
    let sd = (ss / (n as f64 - 1.0)).sqrt();
    let sem = sd / (n as f64).sqrt();
    let t = t_quantile(1.0 - (1.0 - level) / 2.0, n as f64 - 1.0)?;
    Ok(Summary { n, mean: Some(m), sd: Some(sd), sem: Some(sem), cv: if m == 0.0 { None } else { Some(sd / m.abs()) }, ci: Some(Ci { lo: m - t * sem, hi: m + t * sem, level, df: n - 1, t }), left_out, reason: None })
}

/// The question to put to the person before the replicates are summarised.
pub const PROMPT: &str = "Are these replicates biological (separate animals, cultures or preparations, each one independent) or technical (the same sample measured again)? The statistics, and what n means, depend on the answer.";

fn truthy(v: &Value) -> bool {
    match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(n) => n.as_f64().is_none_or(|x| x != 0.0 && !x.is_nan()), Value::String(s) => !s.is_empty(), _ => true }
}

/// Merges a summary into the group's entry (`Object.assign`).
fn merge(map: &mut Map<String, Value>, s: &Summary) {
    if let Value::Object(o) = serde_json::to_value(s).unwrap() { for (k, v) in o { map.insert(k, v); } }
}

/// One summary per group, once the caller has said whether the replicates are biological or technical; until then it asks.
/// A group is `{ name, values }` or `{ name, units: [{ values }] }`.
pub fn replicates(groups: &Value, kind: Option<&str>, level: Option<f64>) -> Result<Value, String> {
    if kind != Some("biological") && kind != Some("technical") { return Ok(json!({ "needsKind": true, "prompt": PROMPT, "groups": null })) }
    let kind = kind.unwrap();
    let mut out: Vec<Value> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let none = Vec::new();
    let list: &Vec<Value> = if truthy(groups) { groups.as_array().ok_or_else(|| "groups is not iterable".to_string())? } else { &none };
    let mut any_left_out = false;
    for g in list {
        let mut entry = Map::new();
        if let Some(units) = g.get("units").and_then(|u| u.as_array()) {
            if let Some(name) = g.get("name") { entry.insert("name".into(), name.clone()); }
            if kind == "technical" {
                let mut all: Vec<Value> = Vec::new();
                for u in units {
                    if u.is_null() { return Err("Cannot read properties of null (reading 'values')".into()) }
                    match u.get("values") { Some(Value::Array(a)) => all.extend(a.iter().cloned()), Some(v) if truthy(v) => all.push(v.clone()), _ => {} }
                }
                entry.insert("nIs".into(), json!("technical values"));
                let s = summarise(&Value::Array(all), level)?;
                any_left_out |= !s.left_out.is_empty();
                merge(&mut entry, &s);
            } else {
                let mut means: Vec<f64> = Vec::new();
                for u in units {
                    if u.is_null() { return Err("Cannot read properties of null (reading 'values')".into()) }
                    let vals = match u.get("values") { Some(v) if truthy(v) => v.clone(), _ => json!([]) };
                    if let Some(m) = summarise(&vals, level)?.mean { if m.is_finite() { means.push(m) } }
                }
                entry.insert("nIs".into(), json!("biological units (technical values within each were averaged first)"));
                entry.insert("unitMeans".into(), json!(means));
                let s = summarise(&json!(means), level)?;
                any_left_out |= !s.left_out.is_empty();
                merge(&mut entry, &s);
            }
        } else {
            // `g && g.name`: a falsy group (null, 0, "") is its own name
            let name = if truthy(g) { g.get("name") } else { Some(g) };
            if let Some(name) = name { entry.insert("name".into(), name.clone()); }
            entry.insert("nIs".into(), json!(if kind == "biological" { "biological units" } else { "technical values" }));
            let s = summarise(g.get("values").unwrap_or(&Value::Null), level)?;
            any_left_out |= !s.left_out.is_empty();
            merge(&mut entry, &s);
        }
        out.push(Value::Object(entry));
    }
    if kind == "technical" { warnings.push("Technical replicates describe the measurement, not the experiment. An interval from them must not be read as an interval for a biological effect.".into()) }
    if any_left_out { warnings.push("Some values were not numbers and were left out, not changed to zero.".into()) }
    Ok(json!({ "needsKind": false, "kind": kind, "groups": out, "warnings": warnings }))
}

/// Welch's t test of two samples (not assumed to have equal variances). Gives `{ error }` when the test is not defined.
pub fn compare(a: &Value, b: &Value) -> Result<Value, String> {
    let (sa, sb) = (summarise(a, None)?, summarise(b, None)?);
    if sa.n < 2 || sb.n < 2 { return Ok(json!({ "error": "Each side needs at least two values." })) }
    let (sda, sdb) = (sa.sd.unwrap(), sb.sd.unwrap());
    let (na, nb) = (sa.n as f64, sb.n as f64);
    let va = sda * sda / na;
    let vb = sdb * sdb / nb;
    let se = (va + vb).sqrt();
    if se == 0.0 { return Ok(json!({ "error": "Both samples have no spread, so the test is not defined." })) }
    let (ma, mb) = (sa.mean.unwrap(), sb.mean.unwrap());
    let t = (ma - mb) / se;
    let df = (va + vb) * (va + vb) / (va * va / (na - 1.0) + vb * vb / (nb - 1.0));
    let p = 2.0 * (1.0 - t_cdf(t.abs(), df)?);
    Ok(json!({
        "t": t, "df": df, "p": p.min(1.0), "meanDiff": ma - mb, "a": sa, "b": sb,
        "note": "The test is only as sound as the independence of the replicates: technical repeats of one sample do not count as separate samples."
    }))
}
