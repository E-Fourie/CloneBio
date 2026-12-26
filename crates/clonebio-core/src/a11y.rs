//! Accessibility helpers that need no window: a colour palette that stays readable for the common kinds of colour-blindness, the order in which
//! the keyboard walks through annotations, and a sentence that says what an annotation is, so that nothing is told by colour alone.
//! Port of `main:app/js/core/a11y.js`.

use crate::enzymes::locale_compare;
use crate::figures::{Doc, Feature};
use crate::scene::{JsMath, js_max, js_min, js_sort, locale_en};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PaletteInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub note: &'static str,
}

pub const PALETTES: [PaletteInfo; 2] = [
    PaletteInfo { id: "standard", name: "Standard", note: "The colours stored in the file, or the usual colour for each kind of annotation." },
    PaletteInfo { id: "safe", name: "Colour-blind safe", note: "Eight colours chosen so that they stay apart for red-green and blue-yellow colour blindness. Names and arrows still say what each annotation is." },
];

// The Okabe-Ito set (Okabe M, Ito K. 2002, "Color Universal Design"), the usual reference palette for colour-blind-safe figures.
const ORANGE: &str = "#e69f00";
const SKY: &str = "#56b4e9";
const GREEN: &str = "#009e73";
const YELLOW: &str = "#f0e442";
const BLUE: &str = "#0072b2";
const VERMILION: &str = "#d55e00";
const PURPLE: &str = "#cc79a7";
const GREY: &str = "#bbbbbb";

/// The eight colour-blind-safe colours, in the order of the JS object.
pub const SAFE_COLOURS: [&str; 8] = [ORANGE, SKY, GREEN, YELLOW, BLUE, VERMILION, PURPLE, GREY];

/// The fill for an annotation type, or `None` to keep the file's own colour (always `None` unless the palette is "safe").
pub fn palette_colour(id: &str, ftype: &str) -> Option<&'static str> {
    if id != "safe" { return None }
    Some(match ftype {
        "CDS" => SKY, "gene" => GREEN, "promoter" => ORANGE, "terminator" => VERMILION, "rep_origin" => BLUE, "primer_bind" => YELLOW,
        "regulatory" | "protein_bind" => PURPLE, "RBS" => YELLOW, "polyA_signal" => VERMILION, "sig_peptide" => GREEN, "misc_recomb" => BLUE,
        "enhancer" => ORANGE, "mRNA" => GREEN, "tag" => PURPLE, "misc_feature" => GREY,
        _ => GREY,
    })
}

/// A copy of the document for drawing in the chosen palette; the document itself is never changed.
pub fn recolour(doc: &Doc, id: &str) -> Doc {
    if id != "safe" { return doc.clone() }
    let mut out = doc.clone();
    for f in out.features.iter_mut() { f.color = palette_colour(id, &f.ftype).map(|s| s.to_string()) }
    out
}

fn hex(h: &str) -> Result<[f64; 3], String> {
    let b = h.as_bytes();
    if b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit()) {
        let v = u32::from_str_radix(&h[1..], 16).unwrap();
        Ok([(v >> 16) as f64, ((v >> 8) & 255) as f64, (v & 255) as f64])
    } else { Err(format!("Not a colour: {h}")) }
}

fn to_hex(rgb: [f64; 3]) -> String {
    let p = |x: f64| format!("{:02x}", js_max(&[0.0, js_min(&[255.0, crate::scene::js_round(x)])]) as u32);
    format!("#{}{}{}", p(rgb[0]), p(rgb[1]), p(rgb[2]))
}

fn lin(c: f64) -> f64 { let c = c / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).js_pow(2.4) } }
fn delin(c: f64) -> f64 { 255.0 * if c <= 0.0031308 { 12.92 * c } else { 1.055 * js_max(&[0.0, c]).js_pow(1.0 / 2.4) - 0.055 } }
fn luminance(h: &str) -> Result<f64, String> { let [r, g, b] = hex(h)?; Ok(0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)) }

/// WCAG 2.x contrast ratio between two `#rrggbb` colours (1 to 21).
pub fn contrast(a: &str, b: &str) -> Result<f64, String> {
    let (x, y) = (luminance(a)?, luminance(b)?);
    Ok((js_max(&[x, y]) + 0.05) / (js_min(&[x, y]) + 0.05))
}

/// A text colour with at least 4.5:1 contrast against the fill: the dark ink, else white or black, whichever reads better.
pub fn ink_on(fill: &str) -> &'static str {
    let Ok(rgb) = hex(fill) else { return "#1b2430" };
    let f = to_hex(rgb);
    if contrast(&f, "#1b2430").unwrap() >= 4.5 { return "#1b2430" }
    if contrast(&f, "#ffffff").unwrap() >= contrast(&f, "#000000").unwrap() { "#ffffff" } else { "#000000" }
}

// Machado GM, Oliveira MM, Fernandes LA (2009), severity 1.0, applied to linear RGB.
const PROTAN: [[f64; 3]; 3] = [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]];
const DEUTAN: [[f64; 3]; 3] = [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]];
const TRITAN: [[f64; 3]; 3] = [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]];

/// The colour as seen with a deficiency: "protan", "deutan" or "tritan" (anything else gives the colour itself).
pub fn simulate(h: &str, kind: &str) -> Result<String, String> {
    let m = match kind { "protan" => PROTAN, "deutan" => DEUTAN, "tritan" => TRITAN, _ => return Ok(to_hex(hex(h)?)) };
    let v = hex(h)?.map(lin);
    let row = |r: &[f64; 3]| delin(js_max(&[0.0, js_min(&[1.0, r[0] * v[0] + r[1] * v[1] + r[2] * v[2]])]));
    Ok(to_hex([row(&m[0]), row(&m[1]), row(&m[2])]))
}

fn lab(h: &str) -> Result<[f64; 3], String> {
    let [r, g, b] = hex(h)?.map(lin);
    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = 0.2126729 * r + 0.7151522 * g + 0.072175 * b;
    let z = (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883;
    let f = |t: f64| if t > 216.0 / 24389.0 { t.js_cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    Ok([116.0 * f(y) - 16.0, 500.0 * (f(x) - f(y)), 200.0 * (f(y) - f(z))])
}

/// `Math.hypot` for three numbers, the way V8 computes it (scaled by the largest, with compensated summation).
fn hypot3(v: [f64; 3]) -> f64 {
    let max = js_max(&v.map(|x| x.abs()));
    if max == 0.0 { return 0.0 }
    let (mut sum, mut comp) = (0.0f64, 0.0f64);
    for x in v {
        let n = x.abs() / max;
        let summand = n * n - comp;
        let prelim = sum + summand;
        comp = (prelim - sum) - summand;
        sum = prelim;
    }
    sum.sqrt() * max
}

/// CIE76 colour distance between two `#rrggbb` colours.
pub fn delta_e(a: &str, b: &str) -> Result<f64, String> {
    let (p, q) = (lab(a)?, lab(b)?);
    Ok(hypot3([p[0] - q[0], p[1] - q[1], p[2] - q[2]]))
}

/// The smallest distance between any two of the colours as seen with the deficiency ("none" or empty for normal sight); infinity for fewer than two.
pub fn min_separation(colours: &[&str], kind: &str) -> Result<f64, String> {
    let mut seen = vec![];
    for c in colours { seen.push(if !kind.is_empty() && kind != "none" { simulate(c, kind)? } else { to_hex(hex(c)?) }) }
    let mut min = f64::INFINITY;
    for i in 0..seen.len() { for j in i + 1..seen.len() { min = js_min(&[min, delta_e(&seen[i], &seen[j])?]) } }
    Ok(min)
}

fn start_of(f: &Feature) -> f64 { js_min(&f.locations.iter().map(|l| l.from as f64).collect::<Vec<_>>()) }
fn end_of(f: &Feature) -> f64 { js_max(&f.locations.iter().map(|l| if l.to == 0 { f64::INFINITY } else { l.to as f64 }).collect::<Vec<_>>()) }

/// Reading order for the keyboard: by first base, then last base, then name.
pub fn order_features(doc: &Doc) -> Vec<Feature> {
    #[derive(Clone)]
    struct E { f: Feature, i: usize, s: f64, e: f64 }
    let mut list: Vec<E> = doc.features.iter().filter(|f| f.ftype != "source" && !f.locations.is_empty()).enumerate()
        .map(|(i, f)| E { f: f.clone(), i, s: start_of(f), e: end_of(f) }).collect();
    let truthy = |d: f64| d != 0.0 && !d.is_nan();
    js_sort(&mut list, |a, b| {
        let d = a.s - b.s;
        if truthy(d) { return d }
        let d = a.e - b.e;
        if truthy(d) { return d }
        let c = match locale_compare(&a.f.name, &b.f.name) { std::cmp::Ordering::Less => -1.0, std::cmp::Ordering::Greater => 1.0, _ => 0.0 };
        if c != 0.0 { return c }
        a.i as f64 - b.i as f64
    });
    list.into_iter().map(|e| e.f).collect()
}

/// The next (`dir` above 0) or previous annotation in reading order; it wraps round; the first (or last) when `id` is not found. `None` for no annotations.
pub fn neighbour(doc: &Doc, id: &serde_json::Value, dir: i64) -> Option<Feature> {
    let list = order_features(doc);
    if list.is_empty() { return None }
    let at = list.iter().position(|f| f.id.as_ref() == Some(id));
    match at {
        None => Some(if dir < 0 { list[list.len() - 1].clone() } else { list[0].clone() }),
        Some(at) => { let n = list.len() as i64; Some(list[(((at as i64 + if dir < 0 { -1 } else { 1 }) + n) % n) as usize].clone()) }
    }
}

/// Arrow keys, Home, End, PageUp and PageDown for a list: the new index, kept inside the list; -1 for an empty list.
pub fn move_index(index: i64, key: &str, count: i64, page: i64) -> i64 {
    if !(count > 0) { return -1 }
    let step = if page > 0 { page } else { 10 };
    let to = match key {
        "ArrowDown" | "ArrowRight" => index + 1,
        "ArrowUp" | "ArrowLeft" => index - 1,
        "Home" => 0,
        "End" => count - 1,
        "PageDown" => index + step,
        "PageUp" => index - step,
        _ => index,
    };
    to.min(count - 1).max(0)
}

/// A sentence saying what an annotation is: "gene lacZ, CDS, bases 1,001 to 1,500, forward strand, 500 bases".
pub fn describe_feature(f: &Feature, n: i64, molecule: Option<&str>) -> String {
    let unit = if molecule == Some("protein") { "residues" } else { "bases" };
    let num = |v: i64| locale_en(v as f64);
    let parts: Vec<String> = f.locations.iter().map(|l| {
        if l.from > l.to { format!("{} to {} and 1 to {}", num(l.from + 1), num(n), num(l.to)) } else { format!("{} to {}", num(l.from + 1), num(if l.to == 0 { n } else { l.to })) }
    }).collect();
    let len: i64 = f.locations.iter().map(|l| if l.from > l.to { n - l.from + l.to } else { l.to - l.from }).sum();
    let strand = match f.strand { Some(s) if s > 0.0 => "forward strand", Some(s) if s < 0.0 => "reverse strand", _ => "no direction" };
    [format!("{} {}", f.ftype, f.name), format!("{} {}", unit, parts.join(", ")), strand.to_string(), format!("{} {}", num(len), unit)].join(", ")
}
