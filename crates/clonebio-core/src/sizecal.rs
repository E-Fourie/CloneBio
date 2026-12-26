//! Size calibration for gels and blots: a choice of model, the residuals, and a warning when a band lies outside
//! the markers. Port of `main:app/js/core/sizecal.js`.
//!
//! `fit(markers, model, degree)` gives a [`Fit`] with `predict(rfs)`, residuals, a leave-one-out check and warnings, or an
//! error. `rf` is how far down the lane a band ran (0 to 1); `size` is bp or kDa, larger at the top. All models work on the
//! natural log of the size.
//!
//! Residual percent = (fitted size / true size - 1) x 100. An interpolating model (piecewise) matches its own markers exactly,
//! so its residuals are zero by construction and say nothing about accuracy; `loo` leaves each marker out in turn and predicts
//! it from the rest, which is the honest figure for any model.
//!
//! Floating point: the sums are done in the same order as the JS, so only `ln` / `exp` can differ (in the last digit).

use crate::gel::{js_exp, js_ln};
use serde::Serialize;
use std::cmp::Ordering;

/// A calibration model on offer: its id, its label and how many markers it needs.
pub struct Model { pub id: &'static str, pub label: &'static str }

pub const MODELS: [Model; 3] = [
    Model { id: "piecewise", label: "Piecewise log-linear (between neighbouring markers)" },
    Model { id: "loglinear", label: "One log-linear line (least squares)" },
    Model { id: "polynomial", label: "Polynomial of log size (degree 2 or 3)" },
];

/// How many markers a model needs; the polynomial needs its degree plus two (4 when no degree is given).
pub fn min_markers(model: &str, degree: Option<u32>) -> u32 {
    match model { "polynomial" => degree.filter(|d| *d != 0).unwrap_or(2) + 2, _ => 2 }
}

/// The warnings a fit can carry, as the text shown to the person.
pub fn warning_text(id: &str) -> Option<&'static str> {
    Some(match id {
        "not-monotonic" => "The polynomial turns round inside the marker range, so sizes past that point are not reliable. Use fewer terms or another model.",
        "wrong-direction" => "The fitted line says bigger pieces run further: check which end of the lane is the top and the order of the marker sizes.",
        "poor-fit" => "The markers sit more than 10% from the fitted curve on average: another model may suit this gel better, or a marker band is mislabelled.",
        _ => return None,
    })
}

/// A marker band: how far it ran and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker { pub rf: f64, pub size: f64 }

#[derive(Debug, Clone, Copy)]
struct M { rf: f64, size: f64, ls: f64 }

/// Where a band is read off: a size, and whether it lies outside the markers (or past a turn of the polynomial).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Prediction { pub size: f64, pub outside: bool }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Residual { pub rf: f64, pub size: f64, pub fitted: f64, pub percent: f64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Loo { pub rf: f64, pub size: f64, pub predicted: Option<f64>, pub percent: Option<f64> }

/// A polynomial of the scaled position, found by least squares.
#[derive(Debug, Clone)]
struct Poly { mid: f64, half: f64, co: Vec<f64> }

impl Poly {
    fn eval(&self, x: f64) -> f64 {
        let u = (x - self.mid) / self.half;
        let mut v = 0.0;
        for i in (0..self.co.len()).rev() { v = v * u + self.co[i] }
        v
    }
    fn deriv(&self, x: f64) -> f64 {
        let u = (x - self.mid) / self.half;
        let mut v = 0.0;
        for i in (1..self.co.len()).rev() { v = v * u + i as f64 * self.co[i] }
        v / self.half
    }
}

/// Least squares polynomial of degree `d`: y = c0 + c1 u + ... with u = (x - mid) / half, by the normal equations and
/// Gaussian elimination with pivoting. None when the markers do not define it.
fn polyfit(xs: &[f64], ys: &[f64], d: usize) -> Option<Poly> {
    let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mid = (lo + hi) / 2.0;
    let half = { let h = (hi - lo) / 2.0; if h == 0.0 || h.is_nan() { 1.0 } else { h } };
    let n = d + 1;
    let mut a = vec![vec![0.0f64; n + 1]; n];
    for (k, &x) in xs.iter().enumerate() {
        let u = (x - mid) / half;
        let mut pw = vec![1.0f64];
        for i in 1..=2 * d { let p = pw[i - 1] * u; pw.push(p) }
        for i in 0..n {
            for j in 0..n { a[i][j] += pw[i + j] }
            a[i][n] += pw[i] * ys[k];
        }
    }
    for c in 0..n {
        let mut p = c;
        for r in c + 1..n { if a[r][c].abs() > a[p][c].abs() { p = r } }
        if a[p][c].abs() < 1e-12 { return None }
        a.swap(c, p);
        for r in 0..n {
            if r != c {
                let f = a[r][c] / a[c][c];
                for k in c..=n { let t = f * a[c][k]; a[r][k] -= t }
            }
        }
    }
    let co = (0..n).map(|i| a[i][n] / a[i][i]).collect();
    Some(Poly { mid, half, co })
}

/// The markers that can be used: finite position, size above 0, sorted by position, and two at one place cannot define a slope.
fn clean(markers: &[Marker]) -> Vec<M> {
    let mut m: Vec<M> = markers.iter().filter(|x| x.rf.is_finite() && x.size > 0.0).map(|x| M { rf: x.rf, size: x.size, ls: js_ln(x.size) }).collect();
    m.sort_by(|a, b| (a.rf - b.rf).partial_cmp(&0.0).unwrap_or(Ordering::Equal));
    let all = m.clone();
    all.iter().enumerate().filter(|(i, x)| *i == 0 || x.rf - all[i - 1].rf > 1e-6).map(|(_, x)| *x).collect()
}

enum Curve { Piecewise(Vec<M>), Poly(Poly) }

struct Built { curve: Curve, warnings: Vec<String>, turn: Option<f64>, lo: f64, hi: f64 }

impl Built {
    fn log_size(&self, rf: f64) -> f64 {
        match &self.curve {
            Curve::Piecewise(m) => {
                let mut i = 0;
                while i < m.len() - 2 && rf > m[i + 1].rf { i += 1 }
                let (a, b) = (m[i], m[i + 1]);
                a.ls + (rf - a.rf) / (b.rf - a.rf) * (b.ls - a.ls)
            }
            Curve::Poly(p) => p.eval(rf),
        }
    }
}

fn build(m: &[M], model: &str, d: u32) -> Result<Built, String> {
    let (lo, hi) = (m[0].rf, m[m.len() - 1].rf);
    let mut warnings = Vec::new();
    let mut turn = None;
    let curve = match model {
        "piecewise" => Curve::Piecewise(m.to_vec()),
        "loglinear" => {
            let p = polyfit(&m.iter().map(|x| x.rf).collect::<Vec<_>>(), &m.iter().map(|x| x.ls).collect::<Vec<_>>(), 1).ok_or("The markers do not define a line.")?;
            if p.deriv(0.0) >= 0.0 { warnings.push("wrong-direction".to_string()) }
            Curve::Poly(p)
        }
        _ => {
            let p = polyfit(&m.iter().map(|x| x.rf).collect::<Vec<_>>(), &m.iter().map(|x| x.ls).collect::<Vec<_>>(), d as usize)
                .ok_or_else(|| format!("The markers do not define a polynomial of degree {d}."))?;
            // size must fall steadily with distance inside the marker range: find where the slope first changes sign
            if p.deriv(lo) >= 0.0 { warnings.push("wrong-direction".to_string()) } else {
                for k in 1..=400 {
                    let r = lo + (hi - lo) * k as f64 / 400.0;
                    if p.deriv(r) >= 0.0 { turn = Some(r); break }
                }
                if turn.is_some() { warnings.push("not-monotonic".to_string()) }
            }
            Curve::Poly(p)
        }
    };
    Ok(Built { curve, warnings, turn, lo, hi })
}

/// A finished calibration.
#[derive(Debug, Serialize)]
pub struct Fit {
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub degree: Option<u32>,
    pub residuals: Vec<Residual>,
    pub rms: f64,
    pub loo: Vec<Loo>,
    #[serde(rename = "looRms")]
    pub loo_rms: Option<f64>,
    pub warnings: Vec<String>,
    pub range: [f64; 2],
    pub turn: Option<f64>,
    pub markers: usize,
    #[serde(skip)]
    built: Built,
}

impl std::fmt::Debug for Built { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Built") } }
impl PartialEq for Fit { fn eq(&self, o: &Self) -> bool { self.model == o.model && self.rms == o.rms && self.residuals == o.residuals && self.loo == o.loo } }

impl Fit {
    /// Sizes for bands that ran to these positions, with a flag for those outside the markers.
    pub fn predict(&self, rfs: &[f64]) -> Vec<Prediction> {
        let b = &self.built;
        rfs.iter().map(|&rf| Prediction {
            size: js_exp(b.log_size(rf)),
            outside: rf < b.lo - 1e-9 || rf > b.hi + 1e-9 || b.turn.is_some_and(|t| rf >= t - 1e-9),
        }).collect()
    }
}

/// The result of `fit`: a calibration or `{ error }`.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Fitted { Ok(Fit), Err { error: String } }

/// Fits the markers with `model` (`piecewise` when empty or not given; `loglinear`; `polynomial` with `degree` 2 or 3).
pub fn fit(markers: &[Marker], model: Option<&str>, degree: Option<u32>) -> Fitted {
    let model = model.filter(|m| !m.is_empty()).unwrap_or("piecewise");
    if !MODELS.iter().any(|x| x.id == model) { return Fitted::Err { error: format!("Unknown calibration model \"{model}\".") } }
    let d = if model == "polynomial" { if degree == Some(3) { 3 } else { 2 } } else { 1 };
    let m = clean(markers);
    let need = min_markers(model, Some(d)) as usize;
    if m.len() < need {
        let deg = if model == "polynomial" { format!(" (degree {d})") } else { String::new() };
        return Fitted::Err { error: format!("The {model}{deg} model needs at least {need} markers at different positions; {} found.", m.len()) };
    }
    let b = match build(&m, model, d) { Ok(b) => b, Err(e) => return Fitted::Err { error: e } };
    let pct = |fitted: f64, size: f64| (fitted / size - 1.0) * 100.0;
    let residuals: Vec<Residual> = m.iter().map(|x| { let fitted = js_exp(b.log_size(x.rf)); Residual { rf: x.rf, size: x.size, fitted, percent: pct(fitted, x.size) } }).collect();
    let rms = (residuals.iter().fold(0.0, |s, r| s + r.percent * r.percent) / residuals.len() as f64).sqrt();
    let mut loo = Vec::new();
    for (i, x) in m.iter().enumerate() {
        let rest: Vec<M> = m.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, y)| *y).collect();
        let none = Loo { rf: x.rf, size: x.size, predicted: None, percent: None };
        if rest.len() < need { loo.push(none); continue }
        match build(&rest, model, d) {
            Err(_) => loo.push(none),
            Ok(bb) => { let p = js_exp(bb.log_size(x.rf)); loo.push(Loo { rf: x.rf, size: x.size, predicted: Some(p), percent: Some(pct(p, x.size)) }) }
        }
    }
    let ok: Vec<f64> = loo.iter().filter_map(|l| l.percent).collect();
    let loo_rms = if ok.is_empty() { None } else { Some((ok.iter().fold(0.0, |s, p| s + p * p) / ok.len() as f64).sqrt()) };
    let mut warnings = b.warnings.clone();
    if model != "piecewise" && rms > 10.0 { warnings.push("poor-fit".into()) }
    Fitted::Ok(Fit {
        model: model.into(), degree: if model == "polynomial" { Some(d) } else { None }, residuals, rms, loo, loo_rms, warnings,
        range: [b.lo, b.hi], turn: b.turn, markers: m.len(), built: b,
    })
}
