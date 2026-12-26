//! Counting statistics for the Cell Counter: an exact interval on a count, the chamber rules, cells per mL with
//! every input required, and a flag when the counts of several squares scatter more than counting alone explains.
//! Port of `main:app/js/core/cellstats.js`.
//!
//! The interval is the one of Garwood (1936): the lower limit is the mean for which a count of k or more has
//! probability alpha/2, the upper limit the mean for which a count of k or fewer has probability alpha/2. It is
//! found by solving those tail equations (regularised incomplete gamma, bisection), not by a normal approximation.
//! It covers the randomness of counting cells only: dilution, pipetting, mixing and the person counting are not in it.
//!
//! Floating point: the maths uses `exp`, `ln` and `sin` from the platform maths library, which may differ from the
//! JavaScript engine's in the last binary digit. The parity test therefore allows a relative difference of 1e-9 on
//! every non-integer number; counts, flags, field names and every message are compared exactly.

pub use crate::numfmt::{is_js_space, js_num as js_num_to_string, js_round, to_fixed as js_to_fixed, to_precision as js_to_precision};
/// `x.toExponential(f)`.
pub fn js_to_exponential(x: f64, f: usize) -> String { crate::numfmt::to_exponential(x, Some(f)) }

use serde::Serialize;

/// An error the JS either returned as `{ error, field }` or threw as an `Error` (`thrown`, not serialised).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatError {
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip)]
    pub thrown: bool,
}
fn fail(field: &str, msg: &str) -> StatError { StatError { error: msg.to_string(), field: Some(field.to_string()), thrown: false } }
fn thrown(msg: &str) -> StatError { StatError { error: msg.to_string(), field: None, thrown: true } }
fn plain(msg: &str) -> StatError { StatError { error: msg.to_string(), field: None, thrown: false } }


/* ---- JavaScript number formatting (the notes embed numbers the way JS prints them) ---- */








/// `Number(text)`: whitespace is trimmed, empty is 0, anything unreadable is NaN.
pub fn js_number(text: &str) -> f64 {
    let t = text.trim_matches(is_js_space);
    if t.is_empty() { return 0.0 }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (p, radix) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
        if let Some(rest) = t.strip_prefix(p) {
            if rest.is_empty() { return f64::NAN }
            let mut v = 0f64;
            for c in rest.chars() { match c.to_digit(radix) { Some(dg) => v = v * radix as f64 + dg as f64, None => return f64::NAN } }
            return v;
        }
    }
    if !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E')) { return f64::NAN }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/* ---- regularised incomplete gamma: the series for x < a + 1, the continued fraction otherwise ---- */

/// ln of the gamma function (Lanczos approximation, g = 7, n = 9).
pub fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [0.999_999_999_999_809_9, 676.5203681218851, -1259.1392167224028, 771.323_428_777_653_1, -176.615_029_162_140_6, 12.507343278686905, -0.13857109526572012, 9.984_369_578_019_572e-6, 1.5056327351493116e-7];
    if x < 0.5 { return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - ln_gamma(1.0 - x) }
    let x = x - 1.0;
    let mut a = G[0];
    let t = x + 7.5;
    for i in 1..9 { a += G[i] / (x + i as f64) }
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// P(a, x), the lower regularised incomplete gamma function.
pub fn gamma_p(a: f64, x: f64) -> f64 {
    if x <= 0.0 { return 0.0 }
    if x < a + 1.0 {
        let mut ap = a;
        let mut sum = 1.0 / a;
        let mut del = sum;
        for _ in 0..1000 {
            ap += 1.0;
            del *= x / ap;
            sum += del;
            if del.abs() < sum.abs() * 1e-16 { break }
        }
        return sum * (-x + a * x.ln() - ln_gamma(a)).exp();
    }
    1.0 - gamma_q_cf(a, x)
}

fn gamma_q_cf(a: f64, x: f64) -> f64 {
    let tiny = 1e-300;
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / tiny;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..1000 {
        let i = i as f64;
        let an = -i * (i - a);
        b += 2.0;
        d = an * d + b;
        if d.abs() < tiny { d = tiny }
        c = b + an / c;
        if c.abs() < tiny { c = tiny }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < 1e-16 { break }
    }
    (-x + a * x.ln() - ln_gamma(a)).exp() * h
}

/// Q(a, x), the upper regularised incomplete gamma function.
pub fn gamma_q(a: f64, x: f64) -> f64 {
    if x <= 0.0 { return 1.0 }
    if x < a + 1.0 { 1.0 - gamma_p(a, x) } else { gamma_q_cf(a, x) }
}

/// P(X <= k) for a Poisson variable of mean m.
pub fn poisson_cdf(k: f64, m: f64) -> f64 { if k < 0.0 { 0.0 } else { gamma_q(k + 1.0, m) } }
/// P(X >= k) for a Poisson variable of mean m.
pub fn poisson_upper(k: f64, m: f64) -> f64 { if k <= 0.0 { 1.0 } else { gamma_p(k, m) } }
/// P(chi-square with `df` degrees of freedom >= x).
pub fn chi2_upper(x: f64, df: f64) -> f64 { gamma_q(df / 2.0, x / 2.0) }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PoissonInterval { pub lo: f64, pub hi: f64, pub level: f64 }

fn is_integer(v: f64) -> bool { v.is_finite() && v.trunc() == v }

/// The exact two-sided interval for the mean of a Poisson count (`level` defaults to 0.95). Errors are the JS's thrown ones.
pub fn poisson_interval(k: f64, level: Option<f64>) -> Result<PoissonInterval, StatError> {
    let level = level.unwrap_or(0.95);
    if !(is_integer(k) && k >= 0.0) { return Err(thrown("A count is a whole number of cells, zero or more.")) }
    if !(level > 0.0 && level < 1.0) { return Err(thrown("The confidence level is between 0 and 1.")) }
    let t = (1.0 - level) / 2.0;
    let solve = |f: &dyn Fn(f64) -> f64, mut lo: f64, mut hi: f64| {
        for _ in 0..300 {
            let mid = (lo + hi) / 2.0;
            if f(mid) < 0.0 { lo = mid } else { hi = mid }
        }
        (lo + hi) / 2.0
    };
    // lower: P(X >= k | m) rises with m; find where it equals t.  upper: P(X <= k | m) falls with m; find where it equals t.
    let lo = if k == 0.0 { 0.0 } else { solve(&|m| poisson_upper(k, m) - t, 0.0, k + 1.0) };
    let mut hi = k + 10.0;
    while poisson_cdf(k, hi) > t { hi *= 2.0 }
    let up = solve(&|m| t - poisson_cdf(k, m), 0.0, hi);
    Ok(PoissonInterval { lo, hi: up, level })
}

/* ---- counting chambers ---- */

const RULE: &str = "Count a cell if more than 25% of it lies inside the square (cells on a line included); leave out a cell with 25% or less inside.";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Chamber {
    pub id: &'static str,
    pub label: &'static str,
    #[serde(rename = "sideMm")]
    pub side_mm: Option<f64>,
    #[serde(rename = "depthMm")]
    pub depth_mm: Option<f64>,
    pub rule: &'static str,
}

/// The chamber list the interface reads. Square side and depth in millimetres; a square holds side x side x depth microlitres.
/// The boundary rule is the owner's own convention (a cell on a line counts when more than 25% of it is inside).
pub fn chambers() -> Vec<Chamber> {
    vec![
        Chamber { id: "neubauer", label: "Neubauer, large square (1 mm × 1 mm × 0.1 mm)", side_mm: Some(1.0), depth_mm: Some(0.1), rule: RULE },
        Chamber { id: "neubauer-s", label: "Neubauer, small square (0.25 mm × 0.25 mm × 0.1 mm; 16 make a large one)", side_mm: Some(0.25), depth_mm: Some(0.1), rule: RULE },
        Chamber { id: "fuchs", label: "Fuchs-Rosenthal, square (1 mm × 1 mm × 0.2 mm)", side_mm: Some(1.0), depth_mm: Some(0.2), rule: RULE },
        Chamber { id: "custom", label: "Another chamber (set the side and depth below)", side_mm: None, depth_mm: None, rule: RULE },
    ]
}
pub fn chamber(id: &str) -> Option<Chamber> { chambers().into_iter().find(|c| c.id == id) }
pub fn square_volume_ul(side_mm: f64, depth_mm: f64) -> f64 { side_mm * side_mm * depth_mm }

pub const LOW_COUNT_HALF_WIDTH: f64 = 0.20;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Convention { pub key: &'static str, pub value: f64, pub text: &'static str }
/// The default limits are conventions of this program, not published standards.
pub fn conventions() -> Vec<Convention> {
    vec![
        Convention { key: "lowCountHalfWidth", value: 0.20, text: "A count is called low when its interval is wider than 20% of the count either side. This limit is a convention of this program, not a published standard." },
        Convention { key: "dispersionAlpha", value: 0.05, text: "Scatter between squares is called more than counting explains when the chance of it is under 5%. This level is a convention of this program, not a published standard." },
    ]
}

/// What a typed-in field holds. `None` is "not given" (JS undefined, null or the empty string); `Some(NaN)` is unreadable.
pub type Field = Option<f64>;

/// The inputs of `concentration`. Nothing is assumed: a missing field is an error naming the field.
#[derive(Debug, Clone, Default)]
pub struct ConcInput {
    pub count: Field,
    pub squares: Field,
    pub dilution: Field,
    pub chamber: Option<String>,
    pub depth_mm: Field,
    pub side_mm: Field,
    pub level: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Concentration {
    #[serde(rename = "perMl")]
    pub per_ml: f64,
    #[serde(rename = "loPerMl")]
    pub lo_per_ml: f64,
    #[serde(rename = "hiPerMl")]
    pub hi_per_ml: f64,
    pub count: f64,
    pub squares: f64,
    pub dilution: f64,
    #[serde(rename = "depthMm")]
    pub depth_mm: f64,
    #[serde(rename = "sideMm")]
    pub side_mm: f64,
    #[serde(rename = "volumeUl")]
    pub volume_ul: f64,
    pub level: f64,
    pub interval: PoissonInterval,
    #[serde(rename = "relHalfWidth")]
    pub rel_half_width: f64,
    #[serde(rename = "lowCount")]
    pub low_count: bool,
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pictures: Option<usize>,
    #[serde(rename = "squaresPerPicture", skip_serializing_if = "Option::is_none")]
    pub squares_per_picture: Option<f64>,
    #[serde(rename = "meanCount", skip_serializing_if = "Option::is_none")]
    pub mean_count: Option<f64>,
}

fn num(v: Field) -> f64 { v.unwrap_or(f64::NAN) }

/// Cells per mL, with the interval on the count and notes on what it does and does not cover.
pub fn concentration(inp: &ConcInput) -> Result<Concentration, StatError> {
    let (count, squares, dilution) = (num(inp.count), num(inp.squares), num(inp.dilution));
    if !is_integer(count) || count < 0.0 { return Err(fail("count", "The count must be a whole number of cells, zero or more.")) }
    if !(squares > 0.0) { return Err(fail("squares", "Enter how many squares were counted.")) }
    if !(dilution >= 1.0) { return Err(fail("dilution", "Enter the dilution factor (1 if the sample was not diluted, 2 for a 1:1 mix with trypan blue). It is never assumed.")) }
    let ch = match inp.chamber.as_deref().and_then(chamber) { Some(c) => c, None => return Err(fail("chamber", "Choose a counting chamber.")) };
    let depth = match inp.depth_mm { Some(d) => d, None => ch.depth_mm.unwrap_or(f64::NAN) };
    if ch.id == "custom" && !(depth > 0.0) { return Err(fail("depthMm", "A chamber that is not on the list needs its depth in millimetres.")) }
    if !(depth > 0.0) { return Err(fail("depthMm", "Enter the depth of the chamber in millimetres.")) }
    let side = if ch.id == "custom" { num(inp.side_mm) } else { match inp.side_mm { Some(s) => s, None => ch.side_mm.unwrap_or(f64::NAN) } };
    if !(side > 0.0) { return Err(fail("sideMm", "A chamber that is not on the list needs the side of its counting square in millimetres.")) }
    let volume_ul = squares * square_volume_ul(side, depth);
    let level = inp.level.unwrap_or(0.95);
    let iv = poisson_interval(count, Some(level))?;
    let f = 1000.0 * dilution / volume_ul;                       // cells per mL: count / volume (µL) x 1000 µL per mL x dilution
    let (per_ml, lo_per_ml, hi_per_ml) = (count * f, iv.lo * f, iv.hi * f);
    let rel = if count > 0.0 { (iv.hi - iv.lo) / 2.0 / count } else { f64::INFINITY };
    let mut notes = Vec::new();
    let low_count = rel > LOW_COUNT_HALF_WIDTH;
    if low_count {
        notes.push(if count == 0.0 {
            format!("No cells were counted: the interval says only that the concentration is below {} per mL (at {}%).", js_to_exponential(hi_per_ml, 2), js_num_to_string(js_round(level * 100.0)))
        } else {
            format!("Only {} cells were counted, so the interval is about ±{}% of the count: count more squares for a tighter figure. The 20% limit for \"low\" is a convention of this program, not a published standard.", js_num_to_string(count), js_num_to_string(js_round(rel * 100.0)))
        });
    }
    notes.push("The interval covers counting only, not dilution, pipetting or mixing.".to_string());
    Ok(Concentration { per_ml, lo_per_ml, hi_per_ml, count, squares, dilution, depth_mm: depth, side_mm: side, volume_ul, level, interval: iv, rel_half_width: rel, low_count, notes, pictures: None, squares_per_picture: None, mean_count: None })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dispersion {
    pub n: usize,
    pub mean: f64,
    pub variance: f64,
    pub index: Option<f64>,
    pub chi2: Option<f64>,
    pub df: usize,
    pub p: Option<f64>,
    pub overdispersed: bool,
    pub note: Option<String>,
}

/// Counts of several squares of the same sample: more scatter than a Poisson count explains points to uneven mixing,
/// clumping or counting differences. `alpha` defaults to 0.05. Values that are not finite or are negative are dropped.
pub fn dispersion(counts: &[f64], alpha: Option<f64>) -> Result<Dispersion, StatError> {
    let alpha = alpha.unwrap_or(0.05);
    let c: Vec<f64> = counts.iter().copied().filter(|v| v.is_finite() && *v >= 0.0).collect();
    let n = c.len();
    if n < 2 { return Err(plain("Two or more squares are needed to judge scatter.")) }
    let nf = n as f64;
    let mean = c.iter().fold(0.0, |a, b| a + b) / nf;
    if mean == 0.0 {
        return Ok(Dispersion { n, mean, variance: 0.0, index: None, chi2: None, df: n - 1, p: None, overdispersed: false, note: Some("All counts are zero: no scatter to judge.".into()) });
    }
    let ss = c.iter().fold(0.0, |a, b| a + (b - mean) * (b - mean));
    let variance = ss / (nf - 1.0);
    let chi2 = ss / mean;
    let p = chi2_upper(chi2, nf - 1.0);
    let over = p < alpha;
    let note = if over { Some(format!("The counts differ more than counting chance explains (index of dispersion {}, p = {}): mix the sample again, or count more squares, before trusting the interval. The 5% level is a convention of this program, not a published standard.", js_to_fixed(variance / mean, 2), js_to_precision(p, 2))) } else { None };
    Ok(Dispersion { n, mean, variance, index: Some(variance / mean), chi2: Some(chi2), df: n - 1, p: Some(p), overdispersed: over, note })
}

/// One picture's count for `aggregate`. `count` is `None` for a picture not counted yet (or not a number).
#[derive(Debug, Clone, Default)]
pub struct AggItem { pub name: Option<String>, pub count: Option<f64>, pub stale: bool }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Aggregate {
    pub n: usize,
    pub mean: Option<f64>,
    pub sd: Option<f64>,
    pub sem: Option<f64>,
    pub total: f64,
    pub counts: Vec<f64>,
    pub excluded: Vec<String>,
    pub stale: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The mean of the counts of several pictures. A picture whose count is missing or not a number is left out of the mean
/// (and named in `excluded`); one counted with settings that have since changed stays in and is named in `stale`.
/// A count of zero is a count. `sd` is the sample standard deviation (n - 1), null for one picture; sem = sd / sqrt(n).
/// A `None` item stands for a null entry in the list.
pub fn aggregate(items: &[Option<AggItem>]) -> Aggregate {
    let used = |it: &Option<AggItem>| matches!(it, Some(AggItem { count: Some(c), .. }) if c.is_finite() && *c >= 0.0);
    let excluded: Vec<String> = items.iter().filter(|it| !used(it)).map(|it| it.as_ref().and_then(|i| i.name.clone()).unwrap_or_default()).collect();
    let usedv: Vec<&AggItem> = items.iter().filter(|it| used(it)).map(|it| it.as_ref().unwrap()).collect();
    let stale: Vec<String> = usedv.iter().filter(|it| it.stale).map(|it| it.name.clone().unwrap_or_default()).collect();
    let counts: Vec<f64> = usedv.iter().map(|it| it.count.unwrap()).collect();
    let n = counts.len();
    let total = counts.iter().fold(0.0, |a, b| a + b);
    if n == 0 { return Aggregate { n: 0, mean: None, sd: None, sem: None, total: 0.0, counts, excluded, stale, error: Some("No picture has been counted yet.".into()) } }
    let nf = n as f64;
    let mean = total / nf;
    let sd = if n > 1 { Some((counts.iter().fold(0.0, |a, b| a + (b - mean) * (b - mean)) / (nf - 1.0)).sqrt()) } else { None };
    Aggregate { n, mean: Some(mean), sd, sem: sd.map(|s| s / nf.sqrt()), total, counts, excluded, stale, error: None }
}

/// Cells per mL from the mean count of n pictures, each of the same `squares` counted. The interval is the exact one for
/// the summed count over n times the squares (counting scatter only; the scatter between pictures is the sd).
pub fn concentration_of_mean(agg: &Aggregate, inp: &ConcInput) -> Result<Concentration, StatError> {
    if agg.n == 0 { return Err(fail("count", "No picture has been counted yet.")) }
    let sq = num(inp.squares);
    if !is_integer(agg.total) { return Err(fail("count", "The counts must be whole numbers of cells.")) }
    let mut next = inp.clone();
    next.count = Some(agg.total);
    next.squares = Some(sq * agg.n as f64);
    let mut r = concentration(&next)?;
    r.pictures = Some(agg.n);
    r.squares_per_picture = Some(sq);
    r.mean_count = agg.mean;
    r.notes.insert(0, format!("Mean of {} picture{}, each taken as {} square{}.", agg.n, if agg.n == 1 { "" } else { "s" }, js_num_to_string(sq), if sq == 1.0 { "" } else { "s" }));
    Ok(r)
}

/* ---- viability, colony counting, confluence, size distribution ---- */

pub const METHOD_WILSON: &str = "Wilson EB (1927) Probable inference, the law of succession, and statistical inference. J Am Stat Assoc 22:209-212 (score interval for a proportion).";
pub const METHOD_GARWOOD: &str = "Garwood F (1936) Fiducial limits for the Poisson distribution. Biometrika 28:437-442 (exact interval for a count).";
pub const METHOD_TRYPAN: &str = "Trypan blue exclusion: cells with an intact membrane stay unstained and are counted live; stained cells (membrane compromised) are counted dead. Viability is live over live plus dead.";
pub const METHOD_CFU: &str = "Colony-forming units per mL: colonies counted, divided by the volume plated, times the dilution factor of the plated dilution (FDA Bacteriological Analytical Manual, chapter 3, January 2026). The countable range is a convention that differs between bodies: 30 to 300 per plate (USDA, AOAC, used here), 25 to 250 (APHA) or 15 to 300 (ISO), as listed in that chapter.";
pub const METHOD_CONFLUENCE: &str = "Confluence here is the share of the picture covered by the objects found; it is not a segmentation of a cell layer.";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OtherRange { pub lo: f64, pub hi: f64, pub by: &'static str }
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CountableRange { pub lo: f64, pub hi: f64, pub status: &'static str, pub source: &'static str, pub checked: &'static str, pub others: Vec<OtherRange> }
/// The default countable range of colonies per plate (30 to 300), with the other published conventions.
pub fn countable_range() -> CountableRange {
    CountableRange { lo: 30.0, hi: 300.0, status: "VERIFIED", source: "FDA BAM chapter 3 (January 2026): 30-300 per plate is the USDA and AOAC convention", checked: "2026-11-18",
        others: vec![OtherRange { lo: 25.0, hi: 250.0, by: "APHA" }, OtherRange { lo: 15.0, hi: 300.0, by: "ISO (also adopted by the BAM since March 2025)" }] }
}

/// The standard normal quantile, found by bisection on the incomplete gamma function (no table).
pub fn normal_quantile(p: f64) -> f64 {
    let cdf = |z: f64| 0.5 + (if z >= 0.0 { 1.0 } else { -1.0 }) * gamma_p(0.5, z * z / 2.0) / 2.0;
    let (mut lo, mut hi) = (-10.0, 10.0);
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if cdf(mid) < p { lo = mid } else { hi = mid }
    }
    (lo + hi) / 2.0
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Wilson { pub p: f64, pub lo: f64, pub hi: f64, pub level: f64, pub z: f64 }

/// The Wilson score interval for k of n (`level` defaults to 0.95).
pub fn wilson(k: f64, n: f64, level: Option<f64>) -> Result<Wilson, StatError> {
    let level = level.unwrap_or(0.95);
    if !(is_integer(k) && is_integer(n) && k >= 0.0 && n > 0.0 && k <= n) { return Err(thrown("Wilson interval: k and n must be whole numbers with 0 <= k <= n and n > 0.")) }
    let z = normal_quantile(1.0 - (1.0 - level) / 2.0);
    let (p, d) = (k / n, 1.0 + z * z / n);
    let centre = (p + z * z / (2.0 * n)) / d;
    let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / d;
    Ok(Wilson { p, lo: if k == 0.0 { 0.0 } else { f64::max(0.0, centre - half) }, hi: if k == n { 1.0 } else { f64::min(1.0, centre + half) }, level, z })
}

/// The inputs of `viability`: counts as `Number(...)` of what was typed (NaN when missing), plus the optional chamber fields.
#[derive(Debug, Clone)]
pub struct ViabilityInput { pub live: f64, pub dead: f64, pub chamber: Option<String>, pub squares: Field, pub dilution: Field, pub depth_mm: Field, pub side_mm: Field, pub level: Option<f64> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FieldError { pub error: String, pub field: Option<String> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Viability {
    pub live: f64,
    pub dead: f64,
    pub total: f64,
    pub viability: f64,
    pub lo: f64,
    pub hi: f64,
    pub level: f64,
    #[serde(rename = "liveConc")]
    pub live_conc: Option<Concentration>,
    #[serde(rename = "totalConc")]
    pub total_conc: Option<Concentration>,
    #[serde(rename = "concentrationError")]
    pub concentration_error: Option<FieldError>,
    pub citation: String,
    pub notes: Vec<String>,
}

/// Trypan-blue viability from typed counts. With a chamber (and squares and dilution) the cells per mL are given too.
pub fn viability(inp: &ViabilityInput) -> Result<Viability, StatError> {
    let (live, dead) = (inp.live, inp.dead);
    if !is_integer(live) || live < 0.0 { return Err(fail("live", "The live count must be a whole number, zero or more.")) }
    if !is_integer(dead) || dead < 0.0 { return Err(fail("dead", "The dead count must be a whole number, zero or more.")) }
    let total = live + dead;
    if total == 0.0 { return Err(fail("live", "No cells were counted, so there is no viability to give.")) }
    let w = wilson(live, total, inp.level)?;
    let mut out = Viability { live, dead, total, viability: w.p, lo: w.lo, hi: w.hi, level: w.level, live_conc: None, total_conc: None, concentration_error: None,
        citation: format!("{} {}", METHOD_WILSON, METHOD_TRYPAN), notes: vec!["The interval covers counting only; staining time and the person counting move viability too.".to_string()] };
    if let Some(ch) = inp.chamber.as_ref().filter(|c| !c.is_empty()) {
        let base = ConcInput { count: None, squares: inp.squares, dilution: inp.dilution, chamber: Some(ch.clone()), depth_mm: inp.depth_mm, side_mm: inp.side_mm, level: inp.level };
        match concentration(&ConcInput { count: Some(live), ..base.clone() }) {
            Err(e) if !e.thrown => out.concentration_error = Some(FieldError { error: e.error, field: e.field }),   // the proportion stands; the cells per mL are refused with the reason
            Err(e) => return Err(e),
            Ok(a) => { out.live_conc = Some(a); out.total_conc = Some(concentration(&ConcInput { count: Some(total), ..base })?); }
        }
    }
    Ok(out)
}

/// The inputs of `cfu`. `colonies` is one count per plate (already `Number`-converted); `range` replaces the default countable range.
#[derive(Debug, Clone)]
pub struct CfuInput { pub colonies: Vec<f64>, pub volume_plated_ml: f64, pub dilution_factor: f64, pub range: Option<(f64, f64)>, pub level: Option<f64> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cfu {
    #[serde(rename = "cfuPerMl")]
    pub cfu_per_ml: f64,
    #[serde(rename = "loPerMl")]
    pub lo_per_ml: f64,
    #[serde(rename = "hiPerMl")]
    pub hi_per_ml: f64,
    pub total: f64,
    pub plates: usize,
    #[serde(rename = "volumeMl")]
    pub volume_ml: f64,
    #[serde(rename = "dilutionFactor")]
    pub dilution_factor: f64,
    #[serde(rename = "upperLimitOnly")]
    pub upper_limit_only: bool,
    pub level: f64,
    #[serde(rename = "outsideRange")]
    pub outside_range: Vec<usize>,
    pub notes: Vec<String>,
    pub citation: String,
}

/// Colony-forming units per mL from plate counts, with the exact interval on the total.
pub fn cfu(inp: &CfuInput) -> Result<Cfu, StatError> {
    let plates = &inp.colonies;
    if plates.is_empty() || plates.iter().any(|c| !is_integer(*c) || *c < 0.0) { return Err(fail("colonies", "Enter the colonies counted on each plate as whole numbers (zero or more).")) }
    let (vol, dil) = (inp.volume_plated_ml, inp.dilution_factor);
    if !(vol > 0.0) { return Err(fail("volumePlatedMl", "Enter the volume plated on each plate, in mL.")) }
    if !(dil >= 1.0) { return Err(fail("dilutionFactor", "Enter the dilution factor of the plated dilution (1 for undiluted, 10000 for a 10^-4 dilution). It is never assumed.")) }
    let (rlo, rhi) = inp.range.unwrap_or((30.0, 300.0));
    let total = plates.iter().fold(0.0, |a, b| a + b);
    let volume = vol * plates.len() as f64;
    let f = dil / volume;
    let iv = poisson_interval(total, inp.level)?;
    let mut notes = Vec::new();
    for (i, c) in plates.iter().enumerate() {
        if *c < rlo || *c > rhi {
            notes.push(format!("Plate {} has {} colonies, outside the usual countable range of {} to {}{}", i + 1, js_num_to_string(*c), js_num_to_string(rlo), js_num_to_string(rhi), if *c == 0.0 { "; zero colonies gives only an upper limit." } else { "." }));
        }
    }
    notes.push("The interval covers counting only, not the dilution series or the volume pipetted.".to_string());
    Ok(Cfu { cfu_per_ml: total * f, lo_per_ml: iv.lo * f, hi_per_ml: iv.hi * f, total, plates: plates.len(), volume_ml: volume, dilution_factor: dil, upper_limit_only: total == 0.0, level: iv.level,
        outside_range: plates.iter().enumerate().filter(|(_, c)| **c < rlo || **c > rhi).map(|(i, _)| i).collect(), notes, citation: format!("{} {}", METHOD_CFU, METHOD_GARWOOD) })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Confluence {
    pub percent: f64,
    #[serde(rename = "coveredPixels")]
    pub covered_pixels: f64,
    #[serde(rename = "totalPixels")]
    pub total_pixels: f64,
    pub description: &'static str,
}

/// The share of the picture covered, from the covered and total pixel counts (`Number`-converted; NaN when missing).
pub fn confluence(covered_pixels: f64, total_pixels: f64) -> Result<Confluence, StatError> {
    let (cov, tot) = (covered_pixels, total_pixels);
    if !(tot > 0.0) { return Err(fail("totalPixels", "The picture area must be more than zero.")) }
    if !(cov >= 0.0) || cov > tot { return Err(fail("coveredPixels", "The covered area must be between zero and the picture area.")) }
    Ok(Confluence { percent: 100.0 * cov / tot, covered_pixels: cov, total_pixels: tot, description: METHOD_CONFLUENCE })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bin { pub from: f64, pub to: f64, pub count: usize }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SizeDistribution {
    pub n: usize,
    pub unit: &'static str,
    pub mean: f64,
    pub median: f64,
    pub sd: Option<f64>,
    pub min: f64,
    pub max: f64,
    #[serde(rename = "binWidth")]
    pub bin_width: f64,
    pub bins: Vec<Bin>,
    pub calibrated: bool,
}

/// Sizes of the counted objects. Bins are half open, [k w, (k + 1) w), starting at 0; counts add up to n. Sizes that are
/// not finite or not above zero are dropped. `um_per_pixel` above zero gives micrometres, otherwise pixels.
pub fn size_distribution(diameters_px: &[f64], um_per_pixel: Option<f64>, bin_width: Option<f64>) -> Result<SizeDistribution, StatError> {
    let d: Vec<f64> = diameters_px.iter().copied().filter(|v| v.is_finite() && *v > 0.0).collect();
    if d.is_empty() { return Err(plain("There are no sizes to describe.")) }
    let cal = um_per_pixel.is_some_and(|u| u > 0.0);
    let scale = if cal { um_per_pixel.unwrap() } else { 1.0 };
    let mut v: Vec<f64> = d.iter().map(|x| x * scale).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    let nf = n as f64;
    let mean = v.iter().fold(0.0, |a, b| a + b) / nf;
    let sd = if n > 1 { Some((v.iter().fold(0.0, |a, b| a + (b - mean) * (b - mean)) / (nf - 1.0)).sqrt()) } else { None };
    let median = if n % 2 == 1 { v[n >> 1] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
    let mut w = bin_width.unwrap_or(f64::NAN);
    if !(w > 0.0) {
        let last = v[n - 1];
        let raw = (if last != 0.0 { last } else { 1.0 }) / 10.0;
        let p = 10f64.powf(raw.log10().floor());
        let m = raw / p;
        w = (if m <= 1.0 { 1.0 } else if m <= 2.0 { 2.0 } else if m <= 5.0 { 5.0 } else { 10.0 }) * p;
    }
    let nb = (v[n - 1] / w).floor() as usize + 1;
    let mut bins: Vec<Bin> = (0..nb).map(|k| Bin { from: k as f64 * w, to: (k as f64 + 1.0) * w, count: 0 }).collect();
    for x in &v { bins[(x / w).floor() as usize].count += 1 }
    Ok(SizeDistribution { n, unit: if cal { "um" } else { "px" }, mean, median, sd, min: v[0], max: v[n - 1], bin_width: w, bins, calibrated: cal })
}
