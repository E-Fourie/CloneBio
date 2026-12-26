//! Charts for papers: a dot plot that draws every individual point with the mean and an interval, and a curve plot that draws every point with a
//! fitted curve. Both are scenes (see `scene`), so SVG and PDF come from the same drawing and every label is real text. Port of `main:app/js/core/charts.js`.
//!
//! There is no bar-of-the-mean chart here on purpose: a bar hides how many points there are and how they spread. Every value given is drawn as a
//! circle. Points that would overlap are spread sideways in a fixed pattern (no random numbers), so the same data always give the same figure.
//! The interval is the confidence interval of the mean from Student's t, the standard deviation or the standard error.

use crate::scene::{JsMath, js_max, js_min, js_num, js_round, js_str, js_sort, line_item, text_item, to_exponential, to_precision, Circle, Cmd, Item, PathItem, Scene};
use serde::Deserialize;
use serde_json::Value;

const INK: &str = "#1c2430";
const MUTED: &str = "#5d6877";
const ACCENT: &str = "#b5482a";
const DOT: &str = "#2f6fb0";
const PALETTE: [&str; 6] = ["#2f6fb0", "#b5482a", "#3f7d3a", "#7a4fa0", "#a07a1c", "#2a8a8a"];

// ── the summary of a group of values: `repstats::summarise` ──

use crate::repstats::Summary;

fn summarise(x: &[f64], level: f64) -> Result<Summary, String> {
    let values = Value::Array(x.iter().map(|v| Value::from(*v)).collect());
    crate::repstats::summarise(&values, Some(level))
}

// ── ticks ───────────────────────────────────────────────────────────────────────

/// The text of a tick (always a decimal point, so a figure reads the same on every computer).
pub fn tick_label(v: f64) -> String {
    if v == 0.0 { return "0".into() }
    let a = v.abs();
    if a >= 1e6 || a < 1e-3 {
        let rounded: f64 = to_precision(v, 3).parse().unwrap();
        to_exponential(rounded, None).replace("e+", "e")
    } else {
        js_num(to_precision(v, 6).parse::<f64>().unwrap())
    }
}

/// "Nice" tick positions: steps of 1, 2 or 5 times a power of ten.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Ticks { pub ticks: Vec<f64>, pub min: f64, pub max: f64, pub step: f64 }

/// Round tick positions for a range, with `count` as the rough number of ticks (5 when 0).
pub fn nice_ticks(min: f64, max: f64, count: f64) -> Ticks {
    let count = if count == 0.0 || count.is_nan() { 5.0 } else { count };
    let (mut min, mut max) = (min, max);
    if !(max > min) {
        let c = if min == 0.0 || min.is_nan() { 1.0 } else { min };
        min = c - c.abs() * 0.5;
        max = c + c.abs() * 0.5;
        if min == max { min -= 1.0; max += 1.0 }
    }
    let raw = (max - min) / count;
    let pow = 10f64.js_pow(raw.js_log10().floor());
    let f = raw / pow;
    let step = (if f <= 1.0 { 1.0 } else if f <= 2.0 { 2.0 } else if f <= 5.0 { 5.0 } else { 10.0 }) * pow;
    let lo = (min / step + 1e-9).floor() * step;
    let hi = (max / step - 1e-9).ceil() * step;
    let mut ticks = vec![];
    let mut v = lo;
    while v <= hi + step * 1e-9 && ticks.len() < 100_000 {
        ticks.push(to_precision(v, 12).parse::<f64>().unwrap());
        v += step;
    }
    let (first, last) = (ticks.first().copied().unwrap_or(f64::NAN), ticks.last().copied().unwrap_or(f64::NAN));
    Ticks { ticks, min: first, max: last, step }
}

struct Frame { w: f64, h: f64, px0: f64, px1: f64, py0: f64, py1: f64, ymin: f64, ymax: f64 }
impl Frame {
    fn y(&self, v: f64) -> f64 { self.py0 - (v - self.ymin) / (self.ymax - self.ymin) * (self.py0 - self.py1) }
}

/// Which of the JS `o.x || default` values are used: zero, NaN and missing all give the default.
fn or(v: Option<f64>, d: f64) -> f64 { match v { Some(x) if x != 0.0 && !x.is_nan() => x, _ => d } }
fn has(s: &Option<String>) -> Option<&str> { s.as_deref().filter(|t| !t.is_empty()) }

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DotGroup {
    pub name: Value,
    #[serde(default)]
    pub values: Vec<Value>,
}

/// What a dot plot needs. `interval` is "ci", "sd", "sem" or "none" (ci when not given).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DotPlotSpec {
    pub title: Option<String>,
    #[serde(rename = "yLabel")]
    pub y_label: Option<String>,
    #[serde(default)]
    pub groups: Vec<DotGroup>,
    pub interval: Option<String>,
    pub level: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

fn frame(title: &Option<String>, y_label: &Option<String>, width: Option<f64>, height: Option<f64>, items: &mut Vec<Item>, ymin: f64, ymax: f64) -> Frame {
    let (w, h) = (or(width, 480.0), or(height, 340.0));
    let (l, r, t, b) = (64.0, 22.0, if has(title).is_some() { 40.0 } else { 20.0 }, 62.0);
    let yt = nice_ticks(ymin, ymax, 5.0);
    let fr = Frame { w, h, px0: l, px1: w - r, py0: h - b, py1: t, ymin: yt.min, ymax: yt.max };
    if let Some(t) = has(title) { items.push(Item::Text(crate::scene::Text { x: w / 2.0, y: 22.0, s: t.to_string(), size: Some(14.0), bold: Some(true), anchor: Some("middle".into()), fill: Some(INK.into()), ..Default::default() })) }
    items.push(line_item(fr.px0, fr.py1, fr.px0, fr.py0, INK, 1.0));
    items.push(line_item(fr.px0, fr.py0, fr.px1, fr.py0, INK, 1.0));
    for v in &yt.ticks {
        items.push(line_item(fr.px0 - 4.0, fr.y(*v), fr.px0, fr.y(*v), INK, 1.0));
        items.push(line_item(fr.px0, fr.y(*v), fr.px1, fr.y(*v), "#e3e7ec", 0.6));
        items.push(text_item(fr.px0 - 8.0, fr.y(*v) + 4.0, &tick_label(*v), 11.0, Some("end"), INK));
    }
    if let Some(yl) = has(y_label) {
        items.push(Item::Text(crate::scene::Text { x: 16.0, y: (fr.py0 + fr.py1) / 2.0, s: yl.to_string(), size: Some(12.0), anchor: Some("middle".into()), fill: Some(INK.into()), rotate: Some(-90.0), ..Default::default() }));
    }
    fr
}

fn extent(vals: &[f64]) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &v in vals { if v < lo { lo = v } if v > hi { hi = v } }
    (lo, hi)
}

fn empty_scene(o_title: &Option<String>, fallback: &str, width: Option<f64>, height: Option<f64>, description: &str, text: &str) -> Scene {
    Scene {
        width: or(width, 480.0), height: or(height, 340.0), title: Some(has(o_title).unwrap_or(fallback).to_string()), description: Some(description.into()),
        items: vec![text_item(20.0, 40.0, text, 13.0, None, INK)],
    }
}

/// A dot plot: every value as a dot, the mean as a line and an interval of the mean as a bar. Errors only for a confidence level outside 0 to 1.
pub fn dot_plot(o: &DotPlotSpec) -> Result<Scene, String> {
    struct G { name: String, values: Vec<f64> }
    let groups: Vec<G> = o.groups.iter().map(|g| G { name: js_str(&g.name), values: g.values.iter().filter_map(|v| if let Value::Number(n) = v { n.as_f64().filter(|x| x.is_finite()) } else { None }).collect() }).collect();
    let kind = has(&o.interval.clone()).unwrap_or("ci").to_string();
    let level = or(o.level, 0.95);
    let mut items: Vec<Item> = vec![];
    let mut stats: Vec<(Summary, Option<f64>)> = vec![];
    for g in &groups {
        let s = summarise(&g.values, level)?;
        let mut half = None;
        if s.n >= 2 && kind != "none" {
            half = if kind == "sd" { s.sd } else if kind == "sem" { s.sem } else { s.ci.as_ref().map(|c| (c.hi - c.lo) / 2.0) };
        }
        stats.push((s, half));
    }
    let mut all: Vec<f64> = vec![];
    for (i, g) in groups.iter().enumerate() {
        all.extend(&g.values);
        let st = &stats[i];
        if let Some(h) = st.1 { let m = st.0.mean.unwrap(); all.push(m - h); all.push(m + h) }
    }
    if all.is_empty() { return Ok(empty_scene(&o.title, "Dot plot", o.width, o.height, "A dot plot with no values.", "No values to plot.")) }
    let (lo, hi) = extent(&all);
    let spread = { let d = hi - lo; if d != 0.0 && !d.is_nan() { d } else if hi.abs() != 0.0 && !hi.abs().is_nan() { hi.abs() } else { 1.0 } };
    let pad = spread * 0.08;
    let ng = groups.len();
    let fr = frame(&o.title, &o.y_label, o.width, o.height, &mut items, lo - pad, hi + pad);
    let slot = (fr.px1 - fr.px0) / js_max(&[1.0, ng as f64]);
    let (r, step) = (4.5, 2.0 * 4.5 + 1.5);
    for (gi, g) in groups.iter().enumerate() {
        let cx = fr.px0 + slot * (gi as f64 + 0.5);
        let col = PALETTE[gi % PALETTE.len()];
        // spread points that fall in the same pixel row of height 2r sideways, in a fixed order
        let mut sorted = g.values.clone();
        js_sort(&mut sorted, |a, b| a - b);
        let mut rows_of: Vec<(f64, Vec<f64>)> = vec![];
        for v in sorted {
            let k = js_round(fr.y(v) / (2.0 * r)) + 0.0;
            match rows_of.iter_mut().find(|(rk, _)| *rk == k) { Some((_, vs)) => vs.push(v), None => rows_of.push((k, vec![v])) }
        }
        for (_, vs) in &rows_of {
            for (j, v) in vs.iter().enumerate() {
                let off = (j as f64 - (vs.len() as f64 - 1.0) / 2.0) * step;
                items.push(Item::Circle(Circle { cx: cx - slot * 0.18 + off, cy: fr.y(*v), r, fill: Some(col.into()), stroke: Some("#ffffff".into()), sw: Some(0.8), opacity: Some(0.9), ..Default::default() }));
            }
        }
        let st = &stats[gi];
        if let Some(mean) = st.0.mean {
            let mx = cx + slot * 0.18;
            let m = fr.y(mean);
            items.push(line_item(mx - 14.0, m, mx + 14.0, m, INK, 2.0));
            if let Some(h) = st.1 {
                let a = fr.y(mean - h);
                let b = fr.y(mean + h);
                items.push(line_item(mx, a, mx, b, INK, 1.4));
                items.push(line_item(mx - 7.0, a, mx + 7.0, a, INK, 1.4));
                items.push(line_item(mx - 7.0, b, mx + 7.0, b, INK, 1.4));
            }
        }
        items.push(text_item(cx, fr.py0 + 18.0, &g.name, 12.0, Some("middle"), INK));
        items.push(text_item(cx, fr.py0 + 32.0, &format!("n = {}", g.values.len()), 10.5, Some("middle"), MUTED));
    }
    let what = match kind.as_str() {
        "none" => "no interval".to_string(),
        "sd" => "the standard deviation".to_string(),
        "sem" => "the standard error of the mean".to_string(),
        _ => format!("the {}% confidence interval of the mean (Student t)", js_num(js_round(level * 100.0))),
    };
    let legend = format!("Every value is a dot. Line: mean. Bar: {}{}.", what, if stats.iter().any(|x| x.0.n == 1) { "; a group of one has none" } else { "" });
    items.push(text_item(fr.px0, fr.h - 8.0, &legend, 10.0, None, MUTED));
    let total: usize = groups.iter().map(|g| g.values.len()).sum();
    Ok(Scene {
        width: fr.w, height: fr.h, title: Some(has(&o.title).unwrap_or("Dot plot").to_string()),
        description: Some(format!("Dot plot of {} values in {} group{} with the mean and {}: {}.", total, ng, if ng == 1 { "" } else { "s" }, what,
            groups.iter().map(|g| format!("{} (n = {})", g.name, g.values.len())).collect::<Vec<_>>().join(", "))),
        items,
    })
}

/// What a curve plot needs. `points` are `{ x, y, group? }` objects; anything that is not a pair of finite numbers is left out and counted.
/// `curve` gives y for an x; `band` gives the low and high edges of a band (or `None` where there is none).
#[derive(Default)]
pub struct CurvePlotSpec<'a> {
    pub title: Option<String>,
    pub x_label: Option<String>,
    pub y_label: Option<String>,
    pub points: Vec<Value>,
    pub curve: Option<&'a dyn Fn(f64) -> f64>,
    pub band: Option<&'a dyn Fn(f64) -> Option<[f64; 2]>>,
    pub log_x: bool,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub notes: Vec<Value>,
}

/// A curve plot: every point drawn, with an optional fitted curve and confidence band.
pub fn curve_plot(o: &CurvePlotSpec) -> Scene {
    struct P { x: f64, y: f64, group: String }
    let num = |p: &Value, k: &str| p.get(k).and_then(|v| if let Value::Number(n) = v { n.as_f64().filter(|x| x.is_finite()) } else { None });
    let pts: Vec<P> = o.points.iter().filter_map(|p| {
        let (x, y) = (num(p, "x")?, num(p, "y")?);
        if o.log_x && !(x > 0.0) { return None }
        Some(P { x, y, group: p.get("group").map(js_str).unwrap_or_default() })
    }).collect();
    let dropped = o.points.len() - pts.len();
    let mut items: Vec<Item> = vec![];
    if pts.is_empty() { return empty_scene(&o.title, "Curve", o.width, o.height, "A curve plot with no points.", "No points to plot.") }
    let xs: Vec<f64> = pts.iter().map(|p| p.x).collect();
    let (xlo, xhi) = extent(&xs);
    const N: usize = 160;
    let xmin = xlo;
    let xmax = if xhi == xlo { xlo + 1.0 } else { xhi };
    let xpad = if o.log_x { 0.0 } else { (xmax - xmin) * 0.04 };
    let lo = if o.log_x { xmin.js_log10() } else { xmin - xpad };
    let hi = if o.log_x { xmax.js_log10() } else { xmax + xpad };
    let cx: Vec<f64> = (0..=N).map(|i| { let u = lo + (hi - lo) * i as f64 / N as f64; if o.log_x { 10f64.js_pow(u) } else { u } }).collect();
    let curve: Vec<(f64, f64)> = match o.curve { Some(f) => cx.iter().map(|x| (*x, f(*x))).filter(|p| p.1.is_finite()).collect(), None => vec![] };
    let band: Vec<(f64, f64, f64)> = match o.band {
        Some(f) => cx.iter().filter_map(|x| f(*x).filter(|b| b[0].is_finite() && b[1].is_finite()).map(|b| (*x, b[0], b[1]))).collect(),
        None => vec![],
    };
    let mut ys: Vec<f64> = pts.iter().map(|p| p.y).collect();
    ys.extend(curve.iter().map(|p| p.1));
    for b in &band { ys.push(b.1); ys.push(b.2) }
    let (elo, ehi) = extent(&ys);
    let ypad = { let d = ehi - elo; if d != 0.0 && !d.is_nan() { d } else { 1.0 } } * 0.06;
    let fr = frame(&o.title, &o.y_label, o.width, o.height, &mut items, elo - ypad, ehi + ypad);
    let (px0, px1, py0) = (fr.px0, fr.px1, fr.py0);
    let log_x = o.log_x;
    let xf = |v: f64| px0 + ((if log_x { v.js_log10() } else { v }) - lo) / (hi - lo) * (px1 - px0);
    let ticks: Vec<f64> = if log_x {
        let mut t = vec![];
        let mut k = (lo - 1e-9).ceil();
        while k <= (hi + 1e-9).floor() && t.len() < 100_000 { t.push(10f64.js_pow(k)); k += 1.0 }
        if t.len() < 2 { t = vec![xmin, xmax] }
        t
    } else {
        nice_ticks(lo, hi, 6.0).ticks.into_iter().filter(|v| *v >= lo - 1e-9 && *v <= hi + 1e-9).collect()
    };
    for v in ticks {
        items.push(line_item(xf(v), py0, xf(v), py0 + 4.0, INK, 1.0));
        items.push(text_item(xf(v), py0 + 17.0, &tick_label(v), 11.0, Some("middle"), INK));
    }
    if let Some(xl) = has(&o.x_label) {
        items.push(text_item((px0 + px1) / 2.0, py0 + 36.0, &format!("{}{}", xl, if log_x { " (log scale)" } else { "" }), 12.0, Some("middle"), INK));
    }
    if !band.is_empty() {
        let mut d = vec![Cmd::M(xf(band[0].0), fr.y(band[0].2))];
        for b in &band { d.push(Cmd::L(xf(b.0), fr.y(b.2))) }
        for b in band.iter().rev() { d.push(Cmd::L(xf(b.0), fr.y(b.1))) }
        d.push(Cmd::Z);
        items.push(Item::Path(PathItem { d, fill: Some(ACCENT.into()), opacity: Some(0.15), stroke: Some("none".into()), title: Some("confidence band".into()), ..Default::default() }));
    }
    if curve.len() > 1 {
        let d = curve.iter().enumerate().map(|(i, p)| if i > 0 { Cmd::L(xf(p.0), fr.y(p.1)) } else { Cmd::M(xf(p.0), fr.y(p.1)) }).collect();
        items.push(Item::Path(PathItem { d, fill: Some("none".into()), stroke: Some(ACCENT.into()), sw: Some(1.8), title: Some("fitted curve".into()), ..Default::default() }));
    }
    let mut seen: Vec<&str> = vec![];
    for p in &pts { if !seen.contains(&p.group.as_str()) { seen.push(p.group.as_str()) } }
    for p in &pts {
        let gi = seen.iter().position(|g| *g == p.group.as_str()).unwrap();
        let fill = PALETTE.get(gi % PALETTE.len()).copied().unwrap_or(DOT);
        items.push(Item::Circle(Circle { cx: xf(p.x), cy: fr.y(p.y), r: 4.0, fill: Some(fill.into()), stroke: Some("#ffffff".into()), sw: Some(0.8), opacity: Some(0.92), ..Default::default() }));
    }
    let mut y = fr.h - 8.0;
    items.push(text_item(px0, y, &format!("Every measured point is drawn{}{}.", if !curve.is_empty() { "; line: the fitted curve" } else { "" }, if !band.is_empty() { "; band: its confidence band" } else { "" }), 10.0, None, MUTED));
    y += 13.0;
    for n in &o.notes { items.push(text_item(px0, y, &js_str(n), 10.0, None, MUTED)); y += 13.0 }
    let _ = js_min(&[0.0]);
    Scene {
        width: fr.w, height: fr.h + 13.0 * o.notes.len() as f64, title: Some(has(&o.title).unwrap_or("Curve").to_string()),
        description: Some(format!("Plot of {} points{}{}{}.", pts.len(),
            if dropped > 0 { format!(" ({} not drawn: not numbers{})", dropped, if log_x { " or not above zero" } else { "" }) } else { String::new() },
            if !curve.is_empty() { " with a fitted curve" } else { "" }, if !band.is_empty() { " and its confidence band" } else { "" })),
        items,
    }
}
