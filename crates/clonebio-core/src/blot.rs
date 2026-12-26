//! Blot and gel measurement that can be defended. Pure functions, no clock. Port of `main:app/js/core/blot.js`.
//!
//!   `provenance(bytes, meta)`      the original file, identified by SHA-256
//!   `EditLog`                      append-only list of what was done to the picture; refuses edits that would falsify a measurement
//!   `quantify(raw, w, h, rect, o)` signal in a rectangle of the STORED pixel values, with a chosen, recorded background
//!   `saturation`, `linear_range`, `flag_bands`, `sensitivity`, `normalise`, `calibrate`, `integrity`, ...
//!
//! A rectangle is `{ x0, y0, x1, y1 }`, ends exclusive, in the stored picture's pixels. `raw` is the stored array (one value
//! per pixel, grey). Display settings (black point, white point, gamma, invert) never reach a measurement: `quantify`
//! refuses them by name. In the options structs, anything not a known field lands in `extra`, which is how a display
//! setting that was passed is noticed.
//!
//! A function that throws in the JS returns `Err(message)`. All the sums are done in the same order as the JS, so the
//! numbers are identical.

use crate::sha256::sha256_hex;
use crate::thermo::js_max;
use crate::gel::{js_num_str, js_round};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::cmp::Ordering;


// ── JavaScript helpers ───────────────────────────────────────

/// `String(value)` for ids that are numbers, strings or missing.
fn js_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => js_num_str(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        Some(other) => other.to_string(),
    }
}


/// `toFixed(0)` for a non-negative number.
fn to_fixed0(x: f64) -> String { format!("{}", x.round() as i64) }

fn median(a: &[f64]) -> f64 {
    let mut t = a.to_vec();
    t.sort_by(|x, y| x.total_cmp(y));
    let n = t.len();
    if n % 2 == 1 { t[n >> 1] } else { (t[n / 2 - 1] + t[n / 2]) / 2.0 }
}

// ── B1: the original and the edit log ────────────────────────

/// What the person says about the file: name, size, depth.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvMeta {
    #[serde(default)] pub name: Option<String>,
    #[serde(default)] pub width: Option<f64>,
    #[serde(default)] pub height: Option<f64>,
    #[serde(default)] pub bit_depth: Option<f64>,
    #[serde(default)] pub channels: Option<f64>,
}

/// The original file, identified by its SHA-256.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance { pub name: String, pub bytes: usize, pub sha256: String, pub width: f64, pub height: f64, pub bit_depth: f64, pub channels: f64 }

pub fn provenance(bytes: &[u8], meta: &ProvMeta) -> Provenance {
    let z = |v: Option<f64>| v.filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
    Provenance { name: meta.name.clone().unwrap_or_default(), bytes: bytes.len(), sha256: sha256_hex(bytes), width: z(meta.width), height: z(meta.height), bit_depth: z(meta.bit_depth), channels: z(meta.channels) }
}

/// Is `bytes` the file `prov` describes?
pub fn verify_original(prov: Option<&Provenance>, bytes: &[u8]) -> bool {
    match prov { Some(p) if !p.sha256.is_empty() => bytes.len() == p.bytes && sha256_hex(bytes) == p.sha256, _ => false }
}

/// What an operation does to the numbers. Anything not listed is refused: a new operation has to be classed before it can be logged.
pub const OPERATIONS: [(&str, &[&str]); 5] = [
    ("display", &["black", "white", "gamma", "invert", "levels-auto", "levels-reset", "zoom", "colour-map", "show-saturation"]),
    ("geometry", &["crop", "rotate90", "flip"]),
    ("resample", &["straighten", "resize"]),
    ("analysis", &["detect-lanes", "detect-bands", "move-lane", "move-band", "add-lane", "add-band", "delete-lane", "delete-band", "background", "normalise", "calibrate", "size-model", "revert", "total-protein-picture", "total-protein-clear", "load-series", "linear-range-auto"]),
    ("forbidden", &["clone", "erase", "paint", "local-brightness", "local-contrast", "blur", "sharpen", "edit-region", "edit-measured-region", "replace-pixels"]),
];

/// The class of an operation (display, geometry, resample, analysis or forbidden), or None when it has none.
pub fn op_class(op: &str) -> Option<&'static str> {
    OPERATIONS.iter().rev().find(|(_, ops)| ops.contains(&op)).map(|(c, _)| *c)
}

/// One line of the edit log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditEntry { pub n: usize, pub op: String, pub cls: String, pub params: Value, pub at: Value }

/// Append-only list of what was done to the picture. `at` is the time stamp, given by the caller (this module reads no clock).
#[derive(Debug, Clone, Default)]
pub struct EditLog { items: Vec<EditEntry> }

impl EditLog {
    pub fn new() -> EditLog { EditLog::default() }
    pub fn append(&mut self, op: &str, params: Option<Value>, at: Option<Value>) -> Result<EditEntry, String> {
        let Some(cls) = op_class(op) else {
            return Err(format!("Unknown operation \"{op}\": it has to be classed (display, geometry, resample or analysis) before it can be logged."));
        };
        if cls == "forbidden" {
            return Err(format!("\"{op}\" is not allowed: it would change values in the picture selectively, so any measurement afterwards could not be trusted."));
        }
        let e = EditEntry { n: self.items.len() + 1, op: op.into(), cls: cls.into(), params: params.unwrap_or(Value::Null), at: at.unwrap_or(Value::Null) };
        self.items.push(e.clone());
        Ok(e)
    }
    pub fn len(&self) -> usize { self.items.len() }
    pub fn is_empty(&self) -> bool { self.items.is_empty() }
    pub fn entries(&self) -> Vec<EditEntry> { self.items.clone() }
}

/// How the picture is shown (for the figure note): black and white points, gamma, inversion.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Display {
    #[serde(default)] pub black: Option<f64>,
    #[serde(default)] pub white: Option<f64>,
    #[serde(default)] pub gamma: Option<f64>,
    #[serde(default)] pub invert: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    pub resampled: usize,
    pub geometric: usize,
    pub display: usize,
    pub forbidden_in_log: usize,
    pub notes: Vec<String>,
    pub figure_note: String,
    pub nonlinear_display: bool,
}

/// Plain findings for a person about to publish.
pub fn integrity(log: &[EditEntry], display: Option<&Display>) -> Integrity {
    let d = display.cloned().unwrap_or_default();
    let mut notes = Vec::new();
    let resamples: Vec<&EditEntry> = log.iter().filter(|e| e.cls == "resample").collect();
    if !resamples.is_empty() {
        notes.push(format!("The picture was resampled {}{} ({}): pixel values were recomputed by interpolation. Measure on the original where you can.",
            resamples.len(), if resamples.len() == 1 { " time" } else { " times" }, resamples.iter().map(|e| e.op.as_str()).collect::<Vec<_>>().join(", ")));
    }
    let geo = log.iter().filter(|e| e.cls == "geometry").count();
    if geo > 0 { notes.push(format!("{geo} geometric step{} (crop, 90 degree turn or flip) moved pixels without changing any value.", if geo == 1 { "" } else { "s" })) }
    let disp = log.iter().filter(|e| e.cls == "display").count();
    if disp > 0 { notes.push(format!("{disp} display change{} (black point, white point, gamma, invert) changed only how the picture looks; they are not in any measurement.", if disp == 1 { "" } else { "s" })) }
    let mut figure = Vec::new();
    if d.black.is_some_and(|b| b > 0.0) || d.white.is_some_and(|w| w < 1.0) {
        figure.push(format!("black point {}%, white point {}%", js_num_str(js_round(d.black.filter(|b| *b != 0.0 && !b.is_nan()).unwrap_or(0.0) * 100.0)), js_num_str(js_round(d.white.unwrap_or(1.0) * 100.0))));
    }
    let nonlinear = d.gamma.is_some_and(|g| (g - 1.0).abs() > 1e-9);
    if nonlinear { figure.push(format!("gamma {} (a nonlinear change: intensities on screen are not proportional to the measured values)", js_num_str(d.gamma.unwrap()))) }
    let invert = match &d.invert { None | Some(Value::Null) | Some(Value::Bool(false)) => false, Some(Value::Number(n)) => n.as_f64() != Some(0.0), Some(Value::String(s)) => !s.is_empty(), Some(_) => true };
    if invert { figure.push("inverted".into()) }
    let figure_note = if figure.is_empty() { "Display not adjusted.".to_string() } else { format!("Display adjusted for the figure: {}. Applied to the whole picture; measurements were made on the stored values.", figure.join("; ")) };
    Integrity { resampled: resamples.len(), geometric: geo, display: disp, forbidden_in_log: log.iter().filter(|e| e.cls == "forbidden").count(), notes, figure_note, nonlinear_display: nonlinear }
}

// ── helpers over the stored pixels ───────────────────────────

/// A rectangle in pixels, ends exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect { pub x0: i64, pub y0: i64, pub x1: i64, pub y1: i64 }

const DISPLAY_KEYS: [&str; 8] = ["black", "white", "gamma", "invert", "levels", "display", "blackPoint", "whitePoint"];

fn refuse_display(extra: &Map<String, Value>) -> Result<(), String> {
    for k in DISPLAY_KEYS {
        if extra.contains_key(k) { return Err(format!("\"{k}\" is a display setting and is not accepted by a measurement: quantification reads the stored pixel values only.")) }
    }
    Ok(())
}

fn check_rect(r: Option<&Rect>, w: i64, h: i64) -> Result<Rect, String> {
    match r {
        Some(r) if r.x1 > r.x0 && r.y1 > r.y0 && r.x0 >= 0 && r.y0 >= 0 && r.x1 <= w && r.y1 <= h => Ok(*r),
        _ => Err("The rectangle is empty or outside the picture.".into()),
    }
}

fn in_rect(x: i64, y: i64, r: &Rect) -> bool { x >= r.x0 && x < r.x1 && y >= r.y0 && y < r.y1 }

/// The top of the data range: the bit depth given, else 255 for data that never exceeds 255 and 65535 otherwise.
fn range_top(raw: &[f64], bit_depth: Option<f64>) -> f64 {
    if let Some(b) = bit_depth { if b > 0.0 { return 2f64.powf(b) - 1.0 } }
    let m = raw.iter().fold(0.0f64, |m, &v| if v > m { v } else { m });
    if m <= 255.0 { 255.0 } else { 65535.0 }
}

fn px(raw: &[f64], i: i64) -> f64 { if i < 0 { f64::NAN } else { raw.get(i as usize).copied().unwrap_or(f64::NAN) } }

/// Signal at a pixel: bright bands as stored; dark bands on a light field turned round by the top of the range.
fn sig_at(raw: &[f64], i: i64, dark: bool, top: f64) -> f64 { if dark { top - px(raw, i) } else { px(raw, i) } }

// ── B3: background methods ───────────────────────────────────

pub const BACKGROUNDS: [(&str, &str); 5] = [
    ("none", "None"),
    ("constant", "A fixed value"),
    ("ring-median", "Median of a frame round the band"),
    ("lane-percentile", "Low percentile of the lane outside the bands"),
    ("edge-line", "Line between the strips above and below"),
];

/// A background method with its settings. Settings that do not belong to the method are ignored; anything unknown is kept in `extra`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Background {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub percentile: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub lane: Option<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub strip: Option<f64>,
    #[serde(flatten)] pub extra: Map<String, Value>,
}

/// A log reduced to what a measurement records of it: its length.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct LogLen { pub length: usize }

/// The file a measurement was made on: its SHA-256.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ProvRef { pub sha256: String }

/// Options for `quantify` and `total_protein`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuantOpts {
    #[serde(default)] pub polarity: Option<String>,
    #[serde(default)] pub bit_depth: Option<f64>,
    #[serde(default)] pub background: Option<Background>,
    #[serde(default)] pub others: Option<Vec<Rect>>,
    #[serde(default)] pub lane: Option<Rect>,
    #[serde(default)] pub provenance: Option<ProvRef>,
    #[serde(default)] pub log: Option<LogLen>,
    /// Everything else that was passed: a display setting here makes the measurement refuse.
    #[serde(flatten)] pub extra: Map<String, Value>,
}

enum Bg { At(f64), Line { a: f64, b: f64, ca: f64, cb: f64 } }

impl Bg {
    fn at(&self, y: i64) -> f64 {
        match self {
            Bg::At(v) => *v,
            Bg::Line { a, b, ca, cb } => if cb > ca { a + (b - a) * ((y as f64 + 0.5 - ca) / (cb - ca)) } else { *a },
        }
    }
}

fn background_fn(raw: &[f64], w: i64, h: i64, rect: &Rect, bg: Option<&Background>, dark: bool, top: f64, others: &[Rect], lane: Option<&Rect>) -> Result<(Bg, Value), String> {
    let none = Background { method: Some("none".into()), ..Default::default() };
    let bg = bg.unwrap_or(&none);
    let sig = |i: i64| sig_at(raw, i, dark, top);
    match bg.method.as_deref() {
        Some("none") => Ok((Bg::At(0.0), json!({}))),
        Some("constant") => match bg.value {
            Some(v) if v.is_finite() => Ok((Bg::At(v), json!({ "value": v }))),
            _ => Err("A fixed background needs a value.".into()),
        },
        Some("ring-median") => {
            let r = js_max(1.0, js_round(bg.width.filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(3.0))) as i64;
            let big = Rect { x0: (rect.x0 - r).max(0), y0: (rect.y0 - r).max(0), x1: w.min(rect.x1 + r), y1: h.min(rect.y1 + r) };
            let mut v = Vec::new();
            for y in big.y0..big.y1 { for x in big.x0..big.x1 {
                if in_rect(x, y, rect) || others.iter().any(|q| in_rect(x, y, q)) { continue }
                v.push(sig(y * w + x));
            } }
            if v.is_empty() { return Err("There is no room round the band for a background frame.".into()) }
            let m = median(&v);
            Ok((Bg::At(m), json!({ "width": r, "pixels": v.len() })))
        }
        Some("lane-percentile") => {
            let lane = bg.lane.or(lane.copied()).unwrap_or(Rect { x0: rect.x0, x1: rect.x1, y0: 0, y1: h });
            let q = bg.percentile.unwrap_or(10.0);
            let mut v = Vec::new();
            for y in lane.y0.max(0)..h.min(lane.y1) { for x in lane.x0.max(0)..w.min(lane.x1) {
                if in_rect(x, y, rect) || others.iter().any(|p| in_rect(x, y, p)) { continue }
                v.push(sig(y * w + x));
            } }
            if v.is_empty() { return Err("There is no lane left outside the bands to take a background from.".into()) }
            v.sort_by(|a, b| a.total_cmp(b));
            let idx = ((q / 100.0 * (v.len() - 1) as f64).floor().max(0.0)).min((v.len() - 1) as f64) as usize;
            Ok((Bg::At(v[idx]), json!({ "percentile": q, "pixels": v.len() })))
        }
        Some("edge-line") => {
            let s = js_max(1.0, js_round(bg.strip.filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(3.0))) as i64;
            let mean = |ya: i64, yb: i64| -> f64 {
                let (mut t, mut n) = (0.0, 0u64);
                for y in ya.max(0)..h.min(yb) { for x in rect.x0..rect.x1 { t += sig(y * w + x); n += 1 } }
                if n > 0 { t / n as f64 } else { f64::NAN }
            };
            let (mut a, mut b) = (mean(rect.y0 - s, rect.y0), mean(rect.y1, rect.y1 + s));
            if a.is_nan() && b.is_nan() { return Err("There is no room above or below the band for edge strips.".into()) }
            if a.is_nan() { a = b }
            if b.is_nan() { b = a }
            let ca = ((rect.y0 - s).max(0) + rect.y0) as f64 / 2.0;
            let cb = (rect.y1 + h.min(rect.y1 + s)) as f64 / 2.0;
            Ok((Bg::Line { a, b, ca, cb }, json!({ "strip": s, "above": a, "below": b })))
        }
        other => Err(format!("Unknown background method \"{}\".", other.unwrap_or("undefined"))),
    }
}

/// How many pixels sit at the end of the range, and whether that is too many.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saturation {
    pub end: &'static str,
    pub level: f64,
    pub saturated_pixels: u64,
    pub pixels: u64,
    pub fraction: f64,
    pub saturated: bool,
    pub near_saturation: bool,
    pub extreme: f64,
}

/// Options for `saturation`: the picture's size and the settings that decide what counts as saturated.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SatOpts {
    pub width: i64,
    pub height: i64,
    #[serde(default)] pub polarity: Option<String>,
    #[serde(default)] pub bit_depth: Option<f64>,
    #[serde(default)] pub level: Option<f64>,
    #[serde(default)] pub fraction: Option<f64>,
    #[serde(flatten)] pub extra: Map<String, Value>,
}

pub fn saturation(raw: &[f64], rect: Option<&Rect>, o: &SatOpts) -> Result<Saturation, String> {
    refuse_display(&o.extra)?;
    let rect = check_rect(rect, o.width, o.height)?;
    let dark = o.polarity.as_deref() == Some("dark");
    let top = o.level.unwrap_or_else(|| range_top(raw, o.bit_depth));
    let frac = o.fraction.unwrap_or(0.005);
    let (mut n, mut cnt, mut ext) = (0u64, 0u64, if dark { f64::INFINITY } else { f64::NEG_INFINITY });
    for y in rect.y0..rect.y1 { for x in rect.x0..rect.x1 {
        let v = px(raw, y * o.width + x);
        cnt += 1;
        if dark { if v <= 0.0 { n += 1 } if v < ext { ext = v } } else { if v >= top { n += 1 } if v > ext { ext = v } }
    } }
    let fraction = n as f64 / cnt as f64;
    let near = if dark { ext <= 0.05 * top } else { ext >= 0.95 * top };
    Ok(Saturation { end: if dark { "bottom" } else { "top" }, level: if dark { 0.0 } else { top }, saturated_pixels: n, pixels: cnt, fraction, saturated: fraction >= frac && n > 0, near_saturation: near, extreme: ext })
}

/// The number a band is worth, measured on the stored values.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quantified {
    pub raw_sum: f64,
    pub net_sum: f64,
    pub pixels: u64,
    pub mean_background: f64,
    pub negative_pixels: u64,
    pub saturation: Saturation,
    pub flags: Vec<String>,
    pub method: String,
    pub method_params: Value,
    pub polarity: &'static str,
    pub range_top: f64,
    pub original_sha256: Option<String>,
    pub log_length: Option<usize>,
}

pub fn quantify(raw: &[f64], w: i64, h: i64, rect: Option<&Rect>, o: &QuantOpts) -> Result<Quantified, String> {
    refuse_display(&o.extra)?;
    let rect = check_rect(rect, w, h)?;
    let dark = o.polarity.as_deref() == Some("dark");
    let top = range_top(raw, o.bit_depth);
    let (bg, params) = background_fn(raw, w, h, &rect, o.background.as_ref(), dark, top, o.others.as_deref().unwrap_or(&[]), o.lane.as_ref())?;
    let (mut raw_sum, mut bg_sum, mut n, mut neg, mut net_sum) = (0.0, 0.0, 0u64, 0u64, 0.0);
    for y in rect.y0..rect.y1 {
        let b = bg.at(y);
        for x in rect.x0..rect.x1 {
            let s = sig_at(raw, y * w + x, dark, top);
            raw_sum += s; bg_sum += b; n += 1;
            if s - b < 0.0 { neg += 1 }
            net_sum += s - b;
        }
    }
    let sat = saturation(raw, Some(&rect), &SatOpts { width: w, height: h, polarity: Some(if dark { "dark" } else { "bright" }.into()), bit_depth: o.bit_depth, level: if dark { None } else { Some(top) }, ..Default::default() })?;
    let mut flags = Vec::new();
    if sat.saturated { flags.push("saturated".to_string()) } else if sat.near_saturation { flags.push("near-saturation".to_string()) }
    if neg > 0 { flags.push("negative-pixels".to_string()) }
    Ok(Quantified {
        raw_sum, net_sum, pixels: n, mean_background: bg_sum / n as f64, negative_pixels: neg, saturation: sat, flags,
        method: o.background.as_ref().and_then(|b| b.method.clone()).filter(|m| !m.is_empty()).unwrap_or_else(|| "none".into()), method_params: params,
        polarity: if dark { "dark" } else { "bright" }, range_top: top,
        original_sha256: o.provenance.as_ref().map(|p| p.sha256.clone()), log_length: o.log.map(|l| l.length),
    })
}

/// One background method tried on a band.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SensRow {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    pub params: Background,
    pub net: f64,
    pub flags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sensitivity { pub rows: Vec<SensRow>, pub spread: f64, pub limit: f64, pub unstable: bool, pub positive: bool }

/// How much does the answer move when the method moves? `limit` is the spread above which the number is called unstable (0.10).
pub fn sensitivity(raw: &[f64], w: i64, h: i64, rect: Option<&Rect>, ctx: &QuantOpts, methods: &[Background], limit: Option<f64>) -> Sensitivity {
    let mut rows: Vec<SensRow> = methods.iter().map(|m| {
        let mut o = ctx.clone();
        o.background = Some(m.clone());
        match quantify(raw, w, h, rect, &o) {
            Ok(r) => SensRow { method: m.method.clone(), params: m.clone(), net: r.net_sum, flags: r.flags, error: None, ratio: f64::NAN },
            Err(e) => SensRow { method: m.method.clone(), params: m.clone(), net: f64::NAN, flags: vec![], error: Some(e), ratio: f64::NAN },
        }
    }).collect();
    let ok: Vec<f64> = rows.iter().filter(|r| r.net.is_finite()).map(|r| r.net).collect();
    let med = if ok.is_empty() { f64::NAN } else { median(&ok) };
    for r in rows.iter_mut() { r.ratio = if r.net.is_finite() && med > 0.0 { r.net / med } else { f64::NAN } }
    let pos = ok.iter().filter(|v| **v > 0.0).count();
    let lo = ok.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = ok.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let spread = if ok.len() < 2 { 0.0 } else if lo > 0.0 { hi / lo - 1.0 } else { f64::INFINITY };
    let limit = limit.unwrap_or(0.10);
    Sensitivity { rows, spread, limit, unstable: spread > limit, positive: pos == ok.len() }
}

// ── B2: the range in which signal follows load ───────────────

/// A dilution point: how much was loaded and what signal it gave. Either may be missing (None).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub load: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub signal: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub saturated: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinearRange {
    pub lo: f64, pub hi: f64, pub signal_lo: f64, pub signal_hi: f64, pub slope: f64, pub intercept: f64, pub r2: f64,
    pub points: usize, pub tolerance: f64, pub outside: Vec<f64>,
}

/// The widest run of three or more points that stays within `tolerance` (0.15) of a straight line, or why there is none.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinearRangeResult {
    pub range: Option<LinearRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

struct LineFit { slope: f64, intercept: f64, r2: f64, max_rel: f64 }

fn line(a: &[(f64, f64)]) -> Option<LineFit> {
    let n = a.len() as f64;
    let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
    for &(l, s) in a { sx += l; sy += s; sxx += l * l; sxy += l * s }
    let d = n * sxx - sx * sx;
    if d == 0.0 || d.is_nan() { return None }
    let slope = (n * sxy - sx * sy) / d;
    let intercept = (sy - slope * sx) / n;
    let (mut ssr, mut sst, mut max_rel) = (0.0, 0.0, 0.0f64);
    let ym = sy / n;
    for &(l, s) in a {
        let f = intercept + slope * l;
        ssr += (s - f) * (s - f);
        sst += (s - ym) * (s - ym);
        max_rel = js_max(max_rel, if f > 0.0 { (s - f).abs() / f } else { f64::INFINITY });
    }
    Some(LineFit { slope, intercept, r2: if sst > 0.0 { 1.0 - ssr / sst } else { 1.0 }, max_rel })
}

pub fn linear_range(points: &[Point], tolerance: Option<f64>) -> LinearRangeResult {
    let tol = tolerance.unwrap_or(0.15);
    let mut p: Vec<(f64, f64)> = points.iter().filter_map(|q| match (q.load, q.signal) { (Some(l), Some(s)) if l.is_finite() && s.is_finite() && l > 0.0 => Some((l, s)), _ => None }).collect();
    p.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    if p.len() < 3 { return LinearRangeResult { range: None, reason: Some("Three or more dilution points with a positive load are needed.".into()) } }
    let mut best: Option<(usize, usize, LineFit)> = None;
    let mut len = p.len();
    while len >= 3 && best.is_none() {
        let mut cand: Option<(usize, LineFit)> = None;
        for s in 0..=p.len() - len {
            if let Some(f) = line(&p[s..s + len]) {
                if f.slope > 0.0 && f.max_rel <= tol && cand.as_ref().is_none_or(|c| f.max_rel < c.1.max_rel) { cand = Some((s, f)) }
            }
        }
        if let Some((s, f)) = cand { best = Some((s, len, f)) }
        len -= 1;
    }
    let Some((s, len, f)) = best else {
        return LinearRangeResult { range: None, reason: Some(format!("No run of three or more points stays within {}% of a straight line.", js_num_str(js_round(tol * 100.0)))) };
    };
    let (first, last) = (p[s], p[s + len - 1]);
    LinearRangeResult { range: Some(LinearRange {
        lo: first.0, hi: last.0, signal_lo: first.1, signal_hi: last.1, slope: f.slope, intercept: f.intercept, r2: f.r2, points: len, tolerance: tol,
        outside: p.iter().filter(|q| q.0 < first.0 || q.0 > last.0).map(|q| q.0).collect(),
    }), reason: None }
}

/// Marks each measured result against the signal range of the linear stretch (`rangeFlag`: belowRange, aboveRange, inRange or unknown).
pub fn flag_bands(results: &[Value], range: Option<&LinearRange>) -> Vec<Value> {
    results.iter().map(|r| {
        let raw = r.get("netSum").or_else(|| r.get("signal"));
        let v = match raw { None => f64::NAN, Some(Value::Null) => 0.0, Some(x) => x.as_f64().unwrap_or(f64::NAN) };
        let flag = match range { None => "unknown", Some(g) => if v < g.signal_lo { "belowRange" } else if v > g.signal_hi { "aboveRange" } else { "inRange" } };
        let mut o = r.as_object().cloned().unwrap_or_default();
        o.insert("rangeFlag".into(), json!(flag));
        Value::Object(o)
    }).collect()
}

// ── B4: normalisation and calibrator lanes ───────────────────

/// A lane for normalising: the target band, and the control (a loading control or whole-lane total protein).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormLane {
    #[serde(default)] pub id: Value,
    #[serde(default)] pub target: Option<f64>,
    #[serde(default)] pub control: Option<f64>,
    #[serde(default)] pub control_flags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NormRow {
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")] pub target: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub control: Option<f64>,
    pub normalised: Option<f64>,
    pub relative: Option<f64>,
    pub reason: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Normalised { pub rows: Vec<NormRow>, pub warnings: Vec<String>, pub control_cv: Option<f64>, pub reference: Option<Value> }

/// Divides each lane's target by its control, and gives each relative to the reference lane (the first usable one unless
/// `reference` names one). `cv_limit` (0.30) is the spread of the control above which loading is called uneven.
pub fn normalise(lanes: &[NormLane], reference: Option<&Value>, cv_limit: Option<f64>) -> Normalised {
    let cv_limit = cv_limit.unwrap_or(0.30);
    let mut warnings = Vec::new();
    let mut rows: Vec<NormRow> = lanes.iter().map(|l| {
        let bad = !l.control.is_some_and(|c| c > 0.0) || !l.target.is_some_and(|t| t.is_finite());
        if bad {
            let reason = if !l.control.is_some_and(|c| c > 0.0) { "The control is zero, negative or missing, so there is nothing to divide by." } else { "The target is missing." };
            return NormRow { id: l.id.clone(), target: l.target, control: l.control, normalised: None, relative: None, reason: Some(reason.into()), warnings: vec![] };
        }
        let w = l.control_flags.iter().map(|f| format!("The control in this lane is {f}.")).collect();
        NormRow { id: l.id.clone(), target: l.target, control: l.control, normalised: Some(l.target.unwrap() / l.control.unwrap()), relative: None, reason: None, warnings: w }
    }).collect();
    let ctl: Vec<f64> = lanes.iter().filter_map(|l| l.control).filter(|v| *v > 0.0).collect();
    let mut cv = None;
    if ctl.len() >= 2 {
        let m = ctl.iter().fold(0.0, |a, b| a + b) / ctl.len() as f64;
        let sd = (ctl.iter().fold(0.0, |a, b| a + (b - m) * (b - m)) / (ctl.len() - 1) as f64).sqrt();
        let c = sd / m;
        cv = Some(c);
        if c > cv_limit {
            warnings.push(format!("The control varies by {}% between lanes (limit {}%): loading is uneven, or the control is not a steady reference here.", to_fixed0(c * 100.0), js_num_str(js_round(cv_limit * 100.0))));
        }
    }
    let ref_idx = rows.iter().position(|r| match reference { Some(rf) => js_string(Some(&r.id)) == js_string(Some(rf)), None => r.normalised.is_some() });
    let ref_norm = ref_idx.map(|i| rows[i].normalised);
    match ref_norm {
        None | Some(None) => warnings.push("The reference lane has no usable value, so no relative quantities were calculated.".into()),
        Some(Some(rn)) if rn > 0.0 => { for r in rows.iter_mut() { if let Some(n) = r.normalised { r.relative = Some(n / rn) } } }
        Some(Some(_)) => warnings.push("The reference lane value is zero, so no relative quantities were calculated.".into()),
    }
    let reference = ref_idx.map(|i| rows[i].id.clone());
    Normalised { rows, warnings, control_cv: cv, reference }
}

/// A blot's values and which one is the calibrator lane.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalBlot {
    #[serde(default)] pub id: Value,
    #[serde(default)] pub calibrator_id: Option<Value>,
    #[serde(default)] pub values: Vec<CalValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalValue { #[serde(default)] pub id: Value, #[serde(default)] pub value: Option<f64> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalOut { pub id: Value, pub factor: f64, pub values: Vec<CalValue> }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalLeft { pub id: Value, pub reason: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Calibrated { pub blots: Vec<CalOut>, pub left: Vec<CalLeft>, pub baseline: Option<f64> }

/// A factor per blot that makes its calibrator lane equal that of the first usable blot.
pub fn calibrate(blots: &[CalBlot]) -> Calibrated {
    let (mut left, mut out, mut base): (Vec<CalLeft>, Vec<CalOut>, Option<f64>) = (vec![], vec![], None);
    for b in blots {
        let want = js_string(b.calibrator_id.as_ref());
        let c = b.values.iter().find(|v| js_string(Some(&v.id)) == want);
        let usable = c.and_then(|c| c.value).filter(|v| *v > 0.0);
        let Some(cv) = usable else {
            left.push(CalLeft { id: b.id.clone(), reason: if c.is_none() { "The calibrator lane is not in this blot." } else { "The calibrator value is zero or negative." }.into() });
            continue;
        };
        if base.is_none() { base = Some(cv) }
        let f = base.unwrap() / cv;
        out.push(CalOut { id: b.id.clone(), factor: f, values: b.values.iter().map(|v| CalValue { id: v.id.clone(), value: v.value.map(|x| x * f) }).collect() });
    }
    Calibrated { blots: out, left, baseline: base }
}

// ── defaults that are conventions, not published standards ───

/// A default that is this program's own convention.
pub struct Convention { pub key: &'static str, pub value: f64, pub text: &'static str }

pub const CONVENTIONS: [Convention; 4] = [
    Convention { key: "linearTolerance", value: 0.15, text: "A point may sit up to 15% from the straight line of the load series. This is a convention of this program, not a published standard." },
    Convention { key: "backgroundSpread", value: 0.10, text: "A band number is called unstable when the background methods differ by more than 10%. This is a convention of this program, not a published standard." },
    Convention { key: "saturatedFraction", value: 0.005, text: "A band is called saturated when at least 0.5% of its pixels sit at the end of the range. This is a convention of this program, not a published standard." },
    Convention { key: "controlCv", value: 0.30, text: "A control that varies by more than 30% between lanes is flagged. This is a convention of this program, not a published standard." },
];

pub fn convention_note(key: &str) -> &'static str { CONVENTIONS.iter().find(|c| c.key == key).map_or("", |c| c.text) }

// ── total protein on its own picture ─────────────────────────

/// A lane on a picture.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LaneRect { #[serde(default)] pub id: Value, pub x0: f64, pub x1: f64, pub y0: f64, pub y1: f64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MappedLane { pub id: Value, pub x0: f64, pub x1: f64, pub y0: f64, pub y1: f64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dropped { pub id: Value, pub reason: String }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mapped { pub lanes: Vec<MappedLane>, pub dropped: Vec<Dropped>, pub warnings: Vec<String> }

/// A picture's size.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Size { pub w: f64, pub h: f64 }

/// Lays the lanes of the blot onto the stain picture by the ratio of the two picture sizes, then shifts them by (dx, dy).
pub fn map_lanes(lanes: &[LaneRect], from: Option<Size>, to: Option<Size>, dx: Option<f64>, dy: Option<f64>) -> Mapped {
    let (dx, dy) = (dx.unwrap_or(0.0), dy.unwrap_or(0.0));
    let (mut warnings, mut dropped, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let (Some(from), Some(to)) = (from.filter(|f| f.w > 0.0 && f.h > 0.0), to.filter(|t| t.w > 0.0 && t.h > 0.0)) else {
        return Mapped { lanes: vec![], dropped: vec![], warnings: vec!["The picture sizes are missing.".into()] };
    };
    let (sx, sy) = (to.w / from.w, to.h / from.h);
    if (sx / sy - 1.0).abs() > 0.02 {
        warnings.push(format!("The total-protein picture has a different shape from the blot ({} × {} against {} × {}): lanes are stretched to fit, so check they sit on the right lanes, or crop both pictures the same way.", js_num_str(to.w), js_num_str(to.h), js_num_str(from.w), js_num_str(from.h)));
    } else if (sx - 1.0).abs() > 1e-9 {
        warnings.push(format!("The total-protein picture is a different size from the blot, so the lanes are scaled by {}.", js_num_str(js_round(sx * 1000.0) / 1000.0)));
    }
    for l in lanes {
        let (x0, x1) = (js_round(l.x0 * sx + dx), js_round(l.x1 * sx + dx));
        let (y0, y1) = (js_round(l.y0 * sy + dy), js_round(l.y1 * sy + dy));
        let r = MappedLane { id: l.id.clone(), x0: js_max(0.0, x0), x1: to.w.min(x1), y0: js_max(0.0, y0), y1: to.h.min(y1) };
        if !(r.x1 > r.x0) || !(r.y1 > r.y0) { dropped.push(Dropped { id: l.id.clone(), reason: "The lane falls outside the total-protein picture.".into() }); continue }
        if r.x0 != x0 || r.x1 != x1 || r.y0 != y0 || r.y1 != y1 {
            warnings.push(format!("Lane {} runs over the edge of the total-protein picture and was cut at the edge.", js_string(Some(&l.id))));
        }
        out.push(r);
    }
    Mapped { lanes: out, dropped, warnings }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TotalRow {
    pub id: Value,
    pub signal: f64,
    pub raw_sum: f64,
    pub pixels: u64,
    pub negative_pixels: u64,
    pub saturation: Option<Saturation>,
    pub flags: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TotalProtein {
    pub rows: Vec<TotalRow>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    pub polarity: &'static str,
    pub range_top: f64,
    pub original_sha256: Option<String>,
    pub log_length: Option<usize>,
}

/// The whole-lane signal on the stain picture. `lane-percentile` here is a low percentile of the lane's own signal (bands are
/// everywhere in a stain, so none are left out).
pub fn total_protein(raw: &[f64], w: i64, h: i64, lanes: &[LaneRect], o: &QuantOpts) -> Result<TotalProtein, String> {
    refuse_display(&o.extra)?;
    let dark = o.polarity.as_deref() == Some("dark");
    let top = range_top(raw, o.bit_depth);
    let none = Background { method: Some("none".into()), ..Default::default() };
    let bg = o.background.as_ref().unwrap_or(&none);
    let method = bg.method.clone();
    let (mut rows, mut warnings) = (Vec::new(), Vec::new());
    for l in lanes {
        let attempt = (|| -> Result<TotalRow, String> {
            let rect = Rect { x0: l.x0 as i64, x1: l.x1 as i64, y0: l.y0 as i64, y1: l.y1 as i64 };
            let rect = check_rect(Some(&rect), w, h)?;
            let value = match method.as_deref().unwrap_or("undefined") {
                "constant" => match bg.value { Some(v) if v.is_finite() => v, _ => return Err("A fixed background needs a value.".into()) },
                "lane-percentile" => {
                    let q = bg.percentile.unwrap_or(10.0);
                    let mut v = Vec::new();
                    for y in rect.y0..rect.y1 { for x in rect.x0..rect.x1 { v.push(sig_at(raw, y * w + x, dark, top)) } }
                    v.sort_by(|a, b| a.total_cmp(b));
                    let idx = ((q / 100.0 * (v.len() - 1) as f64).floor().max(0.0)).min((v.len() - 1) as f64) as usize;
                    v[idx]
                }
                "none" => 0.0,
                m => return Err(format!("Unknown background method \"{m}\" for a total-protein picture.")),
            };
            let q = QuantOpts { polarity: Some(if dark { "dark" } else { "bright" }.into()), bit_depth: o.bit_depth, background: Some(Background { method: Some("constant".into()), value: Some(value), ..Default::default() }), provenance: o.provenance.clone(), log: o.log, ..Default::default() };
            let r = quantify(raw, w, h, Some(&rect), &q)?;
            Ok(TotalRow { id: l.id.clone(), signal: r.net_sum, raw_sum: r.raw_sum, pixels: r.pixels, negative_pixels: r.negative_pixels, saturation: Some(r.saturation), flags: r.flags, error: None })
        })();
        match attempt {
            Ok(r) => rows.push(r),
            Err(e) => {
                warnings.push(format!("Lane {}: {e}", js_string(Some(&l.id))));
                rows.push(TotalRow { id: l.id.clone(), signal: f64::NAN, raw_sum: f64::NAN, pixels: 0, negative_pixels: 0, saturation: None, flags: vec![], error: Some(e) });
            }
        }
    }
    Ok(TotalProtein { rows, warnings, method, polarity: if dark { "dark" } else { "bright" }, range_top: top, original_sha256: o.provenance.as_ref().map(|p| p.sha256.clone()), log_length: o.log.map(|l| l.length) })
}

// ── B2 (automatic): the linear range from a dilution series ──

/// Loads for lanes in order: first, then each lane times `factor` (2 for a two-fold series, 0.5 to run down).
pub fn series_loads(first: f64, factor: f64, count: f64) -> Result<Vec<f64>, String> {
    if !(first > 0.0) || !(factor > 0.0) || factor == 1.0 || !(count >= 1.0) || count.fract() != 0.0 {
        return Err("A series needs a first load above zero, a step other than 1 and above zero, and a whole number of lanes.".into());
    }
    let mut loads = Vec::new();
    let mut v = first;
    for _ in 0..count as usize { loads.push(v); v *= factor }
    Ok(loads)
}

/// A point set aside, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetAside { #[serde(skip_serializing_if = "Option::is_none")] pub load: Option<f64>, pub reason: &'static str }

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLinear {
    pub range: Option<LinearRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub set_aside: Vec<SetAside>,
    pub tolerance: f64,
    pub note: &'static str,
}

/// Sets aside points on saturated pixels, with no signal or no load (they cannot tell where the response is straight), then
/// takes the widest straight run as in `linear_range`.
pub fn auto_linear_range(points: &[Point], tolerance: Option<f64>) -> AutoLinear {
    let mut set = Vec::new();
    let mut used = Vec::new();
    for p in points {
        if !p.load.is_some_and(|l| l.is_finite() && l > 0.0) { set.push(SetAside { load: p.load, reason: "no usable load" }); continue }
        if !p.signal.is_some_and(|s| s.is_finite()) { set.push(SetAside { load: p.load, reason: "no signal" }); continue }
        if p.saturated == Some(true) { set.push(SetAside { load: p.load, reason: "saturated" }); continue }
        used.push(p.clone());
    }
    let r = linear_range(&used, tolerance);
    AutoLinear { range: r.range, reason: r.reason, set_aside: set, tolerance: tolerance.unwrap_or(0.15), note: convention_note("linearTolerance") }
}

/// One line saying how a measurement was made.
pub fn measurement_note(polarity: &str, method: &str, original_sha256: Option<&str>) -> String {
    let sha = original_sha256.filter(|s| !s.is_empty()).map(|s| format!(", original {}", s.chars().take(12).collect::<String>())).unwrap_or_default();
    format!("Measured on stored pixel values ({polarity} bands), background: {method}{sha}.")
}
