//! A figure as a list of drawing items, written out as SVG or as PDF. Port of `main:app/js/core/scene.js`.
//!
//! Text stays text in both formats: SVG `<text>`, and PDF text in the standard Helvetica and Courier faces (no font is embedded and nothing is
//! turned into outlines). The PDF writer is a few dozen lines of the published PDF 1.4 syntax and the Helvetica widths are the published Adobe
//! core-14 metrics. Units are CSS pixels (SVG user units; PDF points = pixels * 0.75).
//!
//! The output must be byte-identical to the JavaScript, so this module also holds the small set of "how JavaScript writes a number" helpers
//! the figure modules share: `js_num` (`String(x)`), `js_round` (`Math.round`), `to_fixed`, `to_precision`, `to_exponential`, `locale_en`
//! (`toLocaleString('en-US')`), and the NaN-aware `js_min` / `js_max`.

use serde::de::{self, Deserializer};
use serde::ser::{SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// The maths functions as V8 gives them (V8 uses ports of fdlibm; `libm` is the same family, closer than the platform's own library).
/// Some results can still differ from V8 in the last digit, so figures that depend on them are compared with that in mind (see the tests).
pub trait JsMath {
    fn js_sin(self) -> f64;
    fn js_cos(self) -> f64;
    fn js_tan(self) -> f64;
    fn js_exp(self) -> f64;
    fn js_ln(self) -> f64;
    fn js_log10(self) -> f64;
    fn js_tanh(self) -> f64;
    fn js_cbrt(self) -> f64;
    fn js_pow(self, y: f64) -> f64;
}

impl JsMath for f64 {
    fn js_sin(self) -> f64 { libm::sin(self) }
    fn js_cos(self) -> f64 { libm::cos(self) }
    fn js_tan(self) -> f64 { libm::tan(self) }
    fn js_exp(self) -> f64 { libm::exp(self) }
    fn js_ln(self) -> f64 { libm::log(self) }
    fn js_log10(self) -> f64 { libm::log10(self) }
    fn js_tanh(self) -> f64 { libm::tanh(self) }
    fn js_cbrt(self) -> f64 { libm::cbrt(self) }
    fn js_pow(self, y: f64) -> f64 { libm::pow(self, y) }
}

// ── how JavaScript writes numbers ───────────────────────────────────────────────

pub use crate::numfmt::{is_js_space, js_max, js_min, js_num, js_round, js_trim, locale_en, to_exponential, to_fixed, to_precision};

/// `String(Math.round(v * 100) / 100)`: a number to two decimals, written the way JavaScript writes it.
pub fn r2(v: f64) -> String { js_num(js_round(v * 100.0) / 100.0) }

/// A comparator result as JavaScript's `sort` reads it: below zero, above zero, or (zero or NaN) equal.
pub fn num_ord(x: f64) -> Ordering {
    if x < 0.0 { Ordering::Less } else if x > 0.0 { Ordering::Greater } else { Ordering::Equal }
}

/// A stable sort with a JavaScript-style number comparator. Never panics, whatever the comparator returns.
pub fn js_sort<T: Clone>(v: &mut Vec<T>, cmp: impl Fn(&T, &T) -> f64) {
    fn merge<T: Clone>(v: &[T], cmp: &dyn Fn(&T, &T) -> f64) -> Vec<T> {
        if v.len() <= 1 { return v.to_vec() }
        let mid = v.len() / 2;
        let (l, r) = (merge(&v[..mid], cmp), merge(&v[mid..], cmp));
        let mut out = Vec::with_capacity(v.len());
        let (mut i, mut j) = (0, 0);
        while i < l.len() && j < r.len() {
            // take from the right only when it is strictly smaller, which keeps equal items in their order
            if cmp(&l[i], &r[j]) > 0.0 { out.push(r[j].clone()); j += 1 } else { out.push(l[i].clone()); i += 1 }
        }
        out.extend_from_slice(&l[i..]);
        out.extend_from_slice(&r[j..]);
        out
    }
    *v = merge(v, &cmp);
}

// ── the scene ───────────────────────────────────────────────────────────────────

/// One step of a path: `['M', x, y]`, `['L', x, y]`, `['C', x1, y1, x2, y2, x, y]` or `['Z']`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cmd {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Z,
}

impl Serialize for Cmd {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let (tag, nums): (&str, Vec<f64>) = match *self {
            Cmd::M(x, y) => ("M", vec![x, y]),
            Cmd::L(x, y) => ("L", vec![x, y]),
            Cmd::C(a, b, c, d, e, f) => ("C", vec![a, b, c, d, e, f]),
            Cmd::Z => ("Z", vec![]),
        };
        let mut seq = s.serialize_seq(Some(1 + nums.len()))?;
        seq.serialize_element(tag)?;
        for v in nums { seq.serialize_element(&v)? }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for Cmd {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Vec::<serde_json::Value>::deserialize(d)?;
        let tag = v.first().and_then(|t| t.as_str()).ok_or_else(|| de::Error::custom("a path step starts with its letter"))?;
        let n = |i: usize| v.get(i).and_then(|x| x.as_f64()).ok_or_else(|| de::Error::custom("a path step needs numbers"));
        Ok(match tag {
            "M" => Cmd::M(n(1)?, n(2)?),
            "L" => Cmd::L(n(1)?, n(2)?),
            "C" => Cmd::C(n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?),
            "Z" => Cmd::Z,
            other => return Err(de::Error::custom(format!("unknown path step {other}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64, pub y: f64, pub w: f64, pub h: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sw: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub rx: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dash: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Line {
    pub x1: f64, pub y1: f64, pub x2: f64, pub y2: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sw: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dash: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PathItem {
    pub d: Vec<Cmd>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sw: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dash: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Circle {
    pub cx: f64, pub cy: f64, pub r: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sw: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub dash: Option<Vec<f64>>,
}

/// Text: `anchor` is "start", "middle" or "end"; `font` is "sans" or "mono"; `sx` stretches it sideways (sequence logos).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Text {
    pub x: f64, pub y: f64, pub s: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub rotate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub sx: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub title: Option<String>,
}

/// One drawing item; written as `{ "t": "rect", ... }` and so on, like the JS items.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Item {
    Rect(Rect),
    Line(Line),
    Path(PathItem),
    Circle(Circle),
    Text(Text),
}

/// A whole figure: its size in pixels, a title and description for screen readers, and the items in drawing order.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene {
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub description: Option<String>,
    pub items: Vec<Item>,
}

// ── text width and colours ──────────────────────────────────────────────────────

/// Helvetica advance widths for ASCII 32..126, per 1000 em (Adobe core-14 metrics).
const HELV: [u16; 95] = [278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584];

/// The width of text in pixels, as used for placing it (the same in SVG and PDF). Counts UTF-16 units like the JS. Bold is set about 6% wider.
pub fn text_width(s: &str, size: f64, font: Option<&str>, bold: bool) -> f64 {
    if font == Some("mono") { return s.encode_utf16().count() as f64 * 0.6 * size }
    let mut w = 0u32;
    for c in s.encode_utf16() { w += if (32..=126).contains(&c) { HELV[(c - 32) as usize] as u32 } else { 556 } }
    (w as f64 / 1000.0) * size * if bold { 1.06 } else { 1.0 }
}

fn named_colour(s: &str) -> Option<&'static str> {
    Some(match s {
        "white" => "#ffffff", "black" => "#000000", "none" => "none", "transparent" => "none",
        "gray" | "grey" => "#808080", "red" => "#ff0000", "green" => "#008000", "blue" => "#0000ff",
        _ => return None,
    })
}

/// Any colour a figure may be given, as `#rrggbb` or `none`; what cannot be read becomes `fallback` (grey when none is given).
pub fn safe_colour(c: Option<&str>, fallback: Option<&str>) -> String {
    let lowered = js_trim(c.unwrap_or("")).to_lowercase();
    let s = lowered.as_str();
    if let Some(n) = named_colour(s) { return n.to_string() }
    let hex = |t: &str| t.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if let Some(h) = s.strip_prefix('#') {
        if h.len() == 3 && hex(h) { return format!("#{}", h.chars().flat_map(|c| [c, c]).collect::<String>()) }
        if (h.len() == 6 || h.len() == 8) && hex(h) { return format!("#{}", &h[..6]) }
    }
    match fallback { Some(f) if !f.is_empty() => f.to_string(), _ => "#b8bec6".to_string() }
}

fn rgb(c: Option<&str>) -> Option<[f64; 3]> {
    let h = safe_colour(c, None);
    if h == "none" { return None }
    let p = |i: usize| i64::from_str_radix(&h[i..i + 2], 16).unwrap() as f64 / 255.0;
    Some([p(1), p(3), p(5)])
}

/// Escapes text for XML and drops the control characters XML cannot hold.
pub fn esc_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            _ => out.push(c),
        }
    }
    out
}

/// A circular arc as cubic curves (at most a quarter turn each); angles in radians, 0 at 12 o'clock, growing clockwise.
pub fn arc(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> Vec<Cmd> {
    let pt = |a: f64| (cx + r * a.js_sin(), cy - r * a.js_cos());
    let segs = js_max(&[1.0, ((a1 - a0).abs() / (std::f64::consts::PI / 2.0) - 1e-9).ceil()]);
    if !segs.is_finite() { return vec![] }
    let step = (a1 - a0) / segs;
    let k = (4.0 / 3.0) * (step / 4.0).js_tan() * r;
    let mut out = vec![];
    for i in 0..segs as usize {
        let s = a0 + i as f64 * step;
        let e = s + step;
        let (p, q) = (pt(s), pt(e));
        out.push(Cmd::C(p.0 + k * s.js_cos(), p.1 + k * s.js_sin(), q.0 - k * e.js_cos(), q.1 - k * e.js_sin(), q.0, q.1));
    }
    out
}

// ── SVG ─────────────────────────────────────────────────────────────────────────

fn font_family(font: Option<&str>) -> &'static str {
    if font == Some("mono") { "\"Courier New\", Courier, monospace" } else { "Helvetica, Arial, sans-serif" }
}

/// Some only when the string is non-empty (JavaScript truthiness of a string).
fn truthy(o: &Option<String>) -> Option<&str> { o.as_deref().filter(|s| !s.is_empty()) }

/// JS truthiness of a number (zero and NaN are false).
fn num_truthy(o: Option<f64>) -> Option<f64> { o.filter(|v| *v != 0.0 && !v.is_nan()) }

fn d_of(d: &[Cmd]) -> String {
    let mut out = String::new();
    for c in d {
        match *c {
            Cmd::M(x, y) => { out.push('M'); out.push_str(&r2(x)); out.push(' '); out.push_str(&r2(y)) }
            Cmd::L(x, y) => { out.push('L'); out.push_str(&r2(x)); out.push(' '); out.push_str(&r2(y)) }
            Cmd::C(a, b, c2, d2, e, f) => { out.push('C'); out.push_str(&[a, b, c2, d2, e, f].iter().map(|v| r2(*v)).collect::<Vec<_>>().join(" ")) }
            Cmd::Z => out.push('Z'),
        }
    }
    out
}

struct Paint<'a> { fill: &'a Option<String>, stroke: &'a Option<String>, sw: Option<f64>, dash: &'a Option<Vec<f64>>, opacity: Option<f64> }

fn paint(p: &Paint) -> String {
    let mut a = format!(" fill=\"{}\"", safe_colour(p.fill.as_deref(), Some("none")));
    if let Some(st) = truthy(p.stroke) {
        if safe_colour(Some(st), None) != "none" {
            a.push_str(&format!(" stroke=\"{}\" stroke-width=\"{}\"", safe_colour(Some(st), None), r2(p.sw.unwrap_or(1.0))));
            if let Some(d) = p.dash { a.push_str(&format!(" stroke-dasharray=\"{}\"", esc_xml(&d.iter().map(|v| js_num(*v)).collect::<Vec<_>>().join(" ")))) }
            a.push_str(" stroke-linejoin=\"round\"");
        }
    }
    if let Some(o) = p.opacity { if o < 1.0 { a.push_str(&format!(" opacity=\"{}\"", r2(o))) } }
    a
}

fn with_title(open: String, title: &Option<String>, close: &str) -> String {
    match truthy(title) { Some(t) => format!("{open}><title>{}</title>{close}", esc_xml(t)), None => format!("{open}/>") }
}

fn svg_item(it: &Item) -> String {
    match it {
        Item::Rect(r) => {
            let open = format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{}{}", r2(r.x), r2(r.y), r2(r.w), r2(r.h),
                num_truthy(r.rx).map(|v| format!(" rx=\"{}\"", r2(v))).unwrap_or_default(),
                paint(&Paint { fill: &r.fill, stroke: &r.stroke, sw: r.sw, dash: &r.dash, opacity: r.opacity }));
            with_title(open, &r.title, "</rect>")
        }
        Item::Line(l) => {
            let fill = Some(l.fill.clone().unwrap_or_else(|| "none".to_string()));
            format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{}/>", r2(l.x1), r2(l.y1), r2(l.x2), r2(l.y2),
                paint(&Paint { fill: &fill, stroke: &l.stroke, sw: l.sw, dash: &l.dash, opacity: l.opacity }))
        }
        Item::Path(p) => {
            let open = format!("<path d=\"{}\"{}", d_of(&p.d), paint(&Paint { fill: &p.fill, stroke: &p.stroke, sw: p.sw, dash: &p.dash, opacity: p.opacity }));
            with_title(open, &p.title, "</path>")
        }
        Item::Circle(c) => format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\"{}/>", r2(c.cx), r2(c.cy), r2(c.r),
            paint(&Paint { fill: &c.fill, stroke: &c.stroke, sw: c.sw, dash: &c.dash, opacity: c.opacity })),
        Item::Text(t) => {
            let anchor = match t.anchor.as_deref() { Some("middle") => "middle", Some("end") => "end", _ => "start" };
            let size = num_truthy(t.size).unwrap_or(12.0);
            let transform = if let Some(rot) = num_truthy(t.rotate) {
                format!(" transform=\"rotate({} {} {})\"", r2(rot), r2(t.x), r2(t.y))
            } else if let Some(sx) = num_truthy(t.sx).filter(|v| *v != 1.0) {
                format!(" transform=\"translate({} {}) scale({} 1) translate({} {})\"", r2(t.x), r2(t.y), r2(sx), r2(-t.x), r2(-t.y))
            } else { String::new() };
            let mut open = format!("<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\"", r2(t.x), r2(t.y), esc_xml(font_family(t.font.as_deref())), r2(size));
            if t.bold == Some(true) { open.push_str(" font-weight=\"bold\"") }
            if anchor != "start" { open.push_str(&format!(" text-anchor=\"{anchor}\"")) }
            open.push_str(&format!(" fill=\"{}\"", safe_colour(t.fill.as_deref(), Some("#000000"))));
            open.push_str(&transform);
            if t.font.as_deref() == Some("mono") { open.push_str(" xml:space=\"preserve\"") }
            open.push('>');
            if let Some(ti) = truthy(&t.title) { open.push_str(&format!("<title>{}</title>", esc_xml(ti))) }
            open.push_str(&esc_xml(&t.s));
            open.push_str("</text>");
            open
        }
    }
}

/// The scene as an SVG document (text, with a title and description for screen readers).
pub fn to_svg(scene: &Scene) -> String {
    let (w, h) = (r2(scene.width), r2(scene.height));
    let title = esc_xml(truthy(&scene.title).unwrap_or("Figure"));
    let mut out = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"{title}\">\n<title>{title}</title>\n");
    if let Some(d) = truthy(&scene.description) { out.push_str(&format!("<desc>{}</desc>\n", esc_xml(d))) }
    out.push_str(&format!("<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n"));
    let items: Vec<String> = scene.items.iter().map(svg_item).filter(|s| !s.is_empty()).collect();
    out.push_str(&items.join("\n"));
    out.push_str("\n</svg>\n");
    out
}

// ── PDF ─────────────────────────────────────────────────────────────────────────

fn win_map(ch: char) -> Option<&'static str> {
    Some(match ch {
        '′' => "'", '″' => "\"", '‘' => "'", '’' => "'", '“' => "\"", '”' => "\"", '–' => "-", '—' => "-", '…' => "...",
        '→' => "->", '←' => "<-", '≥' => ">=", '≤' => "<=", '−' => "-", '\u{a0}' => " ",
        _ => return None,
    })
}

/// Text as a PDF string body: only ASCII, with the characters of WinAnsi above 126 written as octal escapes and the rest dropped to `?`.
pub fn pdf_text(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let c = ch as u32;
        let mapped: String = match win_map(ch) { Some(m) => m.to_string(), None => if c < 32 { " ".into() } else if c < 256 { ch.to_string() } else { "?".into() } };
        for x in mapped.chars() {
            let k = x as u32;
            if x == '(' || x == ')' || x == '\\' { out.push('\\'); out.push(x) }
            else if k > 126 { out.push('\\'); out.push_str(&format!("{:03o}", k)) }
            else { out.push(x) }
        }
    }
    out
}

const PT: f64 = 0.75;

fn path_ops(d: &[Cmd]) -> String {
    d.iter().map(|c| match *c {
        Cmd::M(x, y) => format!("{} {} m", r2(x), r2(y)),
        Cmd::L(x, y) => format!("{} {} l", r2(x), r2(y)),
        Cmd::C(a, b, c2, d2, e, f) => format!("{} c", [a, b, c2, d2, e, f].iter().map(|v| r2(*v)).collect::<Vec<_>>().join(" ")),
        Cmd::Z => "h".to_string(),
    }).collect::<Vec<_>>().join(" ")
}

struct PdfStyle<'a> { fill: &'a Option<String>, stroke: &'a Option<String>, sw: Option<f64>, dash: &'a Option<Vec<f64>>, opacity: Option<f64> }

fn gs(op: Option<f64>, alphas: &mut Vec<String>) -> String {
    match op {
        Some(o) if !(o >= 1.0) => {
            let k = r2(o);
            if !alphas.contains(&k) { alphas.push(k.clone()) }
            format!("/GS{} gs ", alphas.iter().position(|a| *a == k).unwrap())
        }
        _ => String::new(),
    }
}

fn col(c: Option<&str>, stroke: bool) -> String {
    match rgb(c) { Some(v) => format!("{}{}", v.iter().map(|x| r2(*x)).collect::<Vec<_>>().join(" "), if stroke { " RG " } else { " rg " }), None => String::new() }
}

fn visible(c: &Option<String>) -> bool { truthy(c).is_some_and(|s| safe_colour(Some(s), None) != "none") }

fn finish(fill: &Option<String>, stroke: &Option<String>) -> &'static str {
    match (visible(fill), visible(stroke)) { (true, true) => "B", (true, false) => "f", (false, true) => "S", _ => "n" }
}

fn style(it: &PdfStyle, alphas: &mut Vec<String>) -> String {
    let mut o = gs(it.opacity, alphas);
    if visible(it.fill) { o.push_str(&col(it.fill.as_deref(), false)) }
    if visible(it.stroke) {
        o.push_str(&col(it.stroke.as_deref(), true));
        o.push_str(&format!("{} w 1 j ", r2(it.sw.unwrap_or(1.0))));
        match it.dash { Some(d) => o.push_str(&format!("[{}] 0 d ", d.iter().map(|v| r2(*v)).collect::<Vec<_>>().join(" "))), None => o.push_str("[] 0 d ") }
    }
    o
}

fn page_stream(scene: &Scene, alphas: &mut Vec<String>) -> String {
    let h = scene.height;
    let mut out = vec![format!("q {} 0 0 {} 0 {} cm", r2(PT), r2(-PT), r2(h * PT))];
    for it in &scene.items {
        match it {
            Item::Rect(rc) => {
                let (x, y, w, h) = (rc.x, rc.y, rc.w, rc.h);
                let r = js_min(&[rc.rx.filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0), w / 2.0, h / 2.0]);
                let k = r * 0.5523;
                let d = if r > 0.0 {
                    vec![Cmd::M(x + r, y), Cmd::L(x + w - r, y), Cmd::C(x + w - r + k, y, x + w, y + r - k, x + w, y + r), Cmd::L(x + w, y + h - r),
                        Cmd::C(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h), Cmd::L(x + r, y + h), Cmd::C(x + r - k, y + h, x, y + h - r + k, x, y + h - r),
                        Cmd::L(x, y + r), Cmd::C(x, y + r - k, x + r - k, y, x + r, y), Cmd::Z]
                } else { vec![Cmd::M(x, y), Cmd::L(x + w, y), Cmd::L(x + w, y + h), Cmd::L(x, y + h), Cmd::Z] };
                let st = style(&PdfStyle { fill: &rc.fill, stroke: &rc.stroke, sw: rc.sw, dash: &rc.dash, opacity: rc.opacity }, alphas);
                out.push(format!("q {}{} {} Q", st, path_ops(&d), finish(&rc.fill, &rc.stroke)));
            }
            Item::Line(l) => {
                let fill = Some("none".to_string());
                let st = style(&PdfStyle { fill: &fill, stroke: &l.stroke, sw: l.sw, dash: &l.dash, opacity: l.opacity }, alphas);
                out.push(format!("q {}{} {} m {} {} l S Q", st, r2(l.x1), r2(l.y1), r2(l.x2), r2(l.y2)));
            }
            Item::Path(p) => {
                let st = style(&PdfStyle { fill: &p.fill, stroke: &p.stroke, sw: p.sw, dash: &p.dash, opacity: p.opacity }, alphas);
                out.push(format!("q {}{} {} Q", st, path_ops(&p.d), finish(&p.fill, &p.stroke)));
            }
            Item::Circle(c) => {
                let (k, x, y, r) = (c.r * 0.5523, c.cx, c.cy, c.r);
                let d = vec![Cmd::M(x + r, y), Cmd::C(x + r, y + k, x + k, y + r, x, y + r), Cmd::C(x - k, y + r, x - r, y + k, x - r, y),
                    Cmd::C(x - r, y - k, x - k, y - r, x, y - r), Cmd::C(x + k, y - r, x + r, y - k, x + r, y), Cmd::Z];
                let st = style(&PdfStyle { fill: &c.fill, stroke: &c.stroke, sw: c.sw, dash: &c.dash, opacity: c.opacity }, alphas);
                out.push(format!("q {}{} {} Q", st, path_ops(&d), finish(&c.fill, &c.stroke)));
            }
            Item::Text(t) => {
                let size = num_truthy(t.size).unwrap_or(12.0);
                let bold = t.bold == Some(true);
                let mono = t.font.as_deref() == Some("mono");
                let font = if mono { if bold { "/F4" } else { "/F3" } } else if bold { "/F2" } else { "/F1" };
                let sx = match t.sx { Some(v) if v > 0.0 => v, _ => 1.0 };
                let w = text_width(&t.s, size, t.font.as_deref(), bold) * sx;
                let dx = match t.anchor.as_deref() { Some("middle") => -w / 2.0, Some("end") => -w, _ => 0.0 };
                let th = (num_truthy(t.rotate).unwrap_or(0.0) * std::f64::consts::PI) / 180.0;
                let (a, b) = (th.js_cos(), th.js_sin());
                let (tx, ty) = (t.x + dx * a, t.y + dx * b);
                let tm = [a * sx, b * sx, b, -a, tx, ty].iter().map(|v| r2(*v)).collect::<Vec<_>>().join(" ");
                let fill = truthy(&t.fill).unwrap_or("#000000");
                out.push(format!("q {}{}BT {} {} Tf {} Tm ({}) Tj ET Q", gs(t.opacity, alphas), col(Some(fill), false), font, r2(size), tm, pdf_text(&t.s)));
            }
        }
    }
    out.push("Q".to_string());
    out.join("\n")
}

/// The scenes as a PDF 1.4 file, one page each (page size in points = pixels * 0.75).
pub fn to_pdf(scenes: &[Scene]) -> Vec<u8> {
    let mut alphas: Vec<String> = vec![];
    let streams: Vec<String> = scenes.iter().map(|s| page_stream(s, &mut alphas)).collect();
    let mut objs: Vec<String> = vec![String::new(); 8 + scenes.len() * 2];
    objs[1] = "<< /Type /Catalog /Pages 2 0 R >>".into();
    objs[2] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", (0..scenes.len()).map(|i| format!("{} 0 R", 8 + i * 2)).collect::<Vec<_>>().join(" "), scenes.len());
    objs[3] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into();
    objs[4] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into();
    objs[5] = "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".into();
    objs[6] = "<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>".into();
    let title_src = scenes.first().and_then(|s| truthy(&s.title)).unwrap_or("Figure");
    let raw = pdf_text(title_src);
    // the JS then turns every backslash followed by three digits into a question mark
    let rb = raw.as_bytes();
    let mut title = String::new();
    let mut i = 0;
    while i < rb.len() {
        if rb[i] == b'\\' && rb.len() - i >= 4 &&rb[i + 1..i + 4].iter().all(|b| b.is_ascii_digit()) { title.push('?'); i += 4 } else { title.push(rb[i] as char); i += 1 }
    }
    objs[7] = format!("<< /Title ({}) /Producer (CloneBio) >>", title);
    let gs_dict = if alphas.is_empty() { String::new() } else {
        format!(" /ExtGState << {} >>", alphas.iter().enumerate().map(|(i, a)| format!("/GS{i} << /ca {a} /CA {a} >>")).collect::<Vec<_>>().join(" "))
    };
    for (i, s) in scenes.iter().enumerate() {
        objs[8 + i * 2] = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >>{} >> /Contents {} 0 R >>",
            r2(s.width * PT), r2(s.height * PT), gs_dict, 9 + i * 2);
        objs[9 + i * 2] = format!("<< /Length {} >>\nstream\n{}\nendstream", streams[i].len(), streams[i]);
    }
    let mut bytes: Vec<u8> = b"%PDF-1.4\n".to_vec();
    bytes.extend_from_slice(&[b'%', 0xe2, 0xe3, 0xcf, 0xd3, b'\n']);
    let mut offsets = vec![0usize; objs.len()];
    for n in 1..objs.len() {
        offsets[n] = bytes.len();
        bytes.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", n, objs[n]).as_bytes());
    }
    let xref = bytes.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len());
    for o in &offsets[1..] { tail.push_str(&format!("{:010} 00000 n \n", o)) }
    tail.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R /Info 7 0 R >>\nstartxref\n{}\n%%EOF\n", objs.len(), xref));
    bytes.extend_from_slice(tail.as_bytes());
    bytes
}

// ── small builders and JS value helpers the figure modules share ─────────────────

/// A line item with a stroke colour and width.
pub fn line_item(x1: f64, y1: f64, x2: f64, y2: f64, stroke: &str, sw: f64) -> Item {
    Item::Line(Line { x1, y1, x2, y2, stroke: Some(stroke.to_string()), sw: Some(sw), ..Default::default() })
}

/// A text item with a size, an optional anchor ("middle" or "end") and a fill colour.
pub fn text_item(x: f64, y: f64, s: &str, size: f64, anchor: Option<&str>, fill: &str) -> Item {
    Item::Text(Text { x, y, s: s.to_string(), size: Some(size), anchor: anchor.map(|a| a.to_string()), fill: Some(fill.to_string()), ..Default::default() })
}

/// `String(v)` for a JSON value, as JavaScript would write it (null is "null", an array joins its items with commas, an object is "[object Object]").
pub fn js_str(v: &serde_json::Value) -> String {
    use serde_json::Value;
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => js_num(n.as_f64().unwrap_or(f64::NAN)),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_str(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}
