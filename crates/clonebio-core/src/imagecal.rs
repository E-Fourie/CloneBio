//! Picture scale, scale bars, z-projection and regions of interest. Port of `main:app/js/core/imagecal.js`.
//! Pure functions on bytes and numbers.
//!
//! What is read, from the published format descriptions: PNG `pHYs` (pixels per unit in X and Y, unit 1 = metre);
//! TIFF 6.0 tags XResolution (282), YResolution (283) and ResolutionUnit (296: 1 none, 2 inch, 3 centimetre) in the
//! first image directory, either byte order; JPEG JFIF 1.02 APP0 density (units 0 none, 1 dots per inch, 2 dots per
//! centimetre). A file with no unit gives an aspect ratio only, never a size, so nothing is guessed.
//!
//! Floating point: the arithmetic is the JS's, in the same order, so results agree to the last digit; the parity test
//! still allows a relative 1e-12 on non-integers (the platform `log10` and `pow` are not promised to be bit-identical).

use crate::cellstats::js_num_to_string;
use serde::Serialize;

/// What `read_calibration` found: a scale, or the reason there is none (`source` and `um_per_pixel` are then null).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Calibration {
    pub source: Option<&'static str>,
    #[serde(rename = "pixelsPerUnit", skip_serializing_if = "Option::is_none")]
    pub pixels_per_unit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<&'static str>,
    #[serde(rename = "umPerPixel")]
    pub um_per_pixel: Option<f64>,
    #[serde(rename = "umPerPixelY", skip_serializing_if = "Option::is_none")]
    pub um_per_pixel_y: Option<Option<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

fn none(reason: &'static str) -> Calibration {
    Calibration { source: None, pixels_per_unit: None, unit: None, um_per_pixel: None, um_per_pixel_y: None, reason: Some(reason) }
}
const UM_PER_INCH: f64 = 25400.0;
const UM_PER_CM: f64 = 10000.0;
const UM_PER_METRE: f64 = 1e6;
const ENDED: &str = "The file ended before its scale could be read.";

fn u16_at(b: &[u8], p: usize, le: bool) -> Option<u32> {
    let s = b.get(p..p.checked_add(2)?)?;
    Some(if le { u16::from_le_bytes([s[0], s[1]]) } else { u16::from_be_bytes([s[0], s[1]]) } as u32)
}
fn u32_at(b: &[u8], p: usize, le: bool) -> Option<u32> {
    let s = b.get(p..p.checked_add(4)?)?;
    let a = [s[0], s[1], s[2], s[3]];
    Some(if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
}

fn png(b: &[u8]) -> Option<Calibration> {
    let mut p = 8usize;
    while p + 12 <= b.len() {
        let len = u32_at(b, p, false)? as usize;
        let ty = &b[p + 4..p + 8];
        if ty == b"IDAT" || ty == b"IEND" { break }
        if ty == b"pHYs" {
            if len < 9 || p + 8 + 9 > b.len() { return Some(none("The PNG resolution chunk is cut short.")) }
            let (x, y, unit) = (u32_at(b, p + 8, false)?, u32_at(b, p + 12, false)?, *b.get(p + 16)?);
            if unit != 1 { return Some(none("The PNG records only the shape of a pixel, not a size (no unit).")) }
            if x == 0 || y == 0 { return Some(none("The PNG resolution is zero.")) }
            return Some(Calibration { source: Some("png"), pixels_per_unit: Some(x as f64), unit: Some("metre"), um_per_pixel: Some(UM_PER_METRE / x as f64), um_per_pixel_y: Some(Some(UM_PER_METRE / y as f64)), reason: None });
        }
        p += 12 + len;
    }
    Some(none("The PNG has no resolution chunk."))
}

fn jpeg(b: &[u8]) -> Option<Calibration> {
    let mut p = 2usize;
    while p + 4 <= b.len() && b[p] == 0xff {
        let marker = b[p + 1];
        let len = ((b[p + 2] as usize) << 8) | b[p + 3] as usize;
        if marker == 0xda { break }
        if marker == 0xe0 && len >= 16 && p + 4 + 12 <= b.len() && b[p + 4] == 0x4a && b[p + 5] == 0x46 && b[p + 6] == 0x49 && b[p + 7] == 0x46 && b[p + 8] == 0 {
            let units = b[p + 11];
            let x = ((b[p + 12] as u32) << 8) | b[p + 13] as u32;
            let y = ((b[p + 14] as u32) << 8) | b[p + 15] as u32;
            if units != 1 && units != 2 { return Some(none("The JPEG records only the shape of a pixel, not a size (no unit).")) }
            if x == 0 || y == 0 { return Some(none("The JPEG resolution is zero.")) }
            let k = if units == 1 { UM_PER_INCH } else { UM_PER_CM };
            return Some(Calibration { source: Some("jpeg"), pixels_per_unit: Some(x as f64), unit: Some(if units == 1 { "inch" } else { "cm" }), um_per_pixel: Some(k / x as f64), um_per_pixel_y: Some(Some(k / y as f64)), reason: None });
        }
        p += 2 + len;
    }
    Some(none("The JPEG has no JFIF resolution."))
}

fn tiff(b: &[u8]) -> Option<Calibration> {
    let le = b[0] == 0x49;
    if u16_at(b, 2, le)? != 42 { return Some(none("Not a TIFF file.")) }
    let ifd = u32_at(b, 4, le)? as usize;
    if ifd + 2 > b.len() { return Some(none("The TIFF directory is outside the file.")) }
    let n = u16_at(b, ifd, le)? as usize;
    let (mut x_res, mut y_res, mut unit_tag): (Option<f64>, Option<f64>, Option<u32>) = (None, None, None);
    for i in 0..n {
        let e = ifd + 2 + i * 12;
        if e + 12 > b.len() { return Some(none("The TIFF directory is cut short.")) }
        let tag = u16_at(b, e, le)?;
        let ty = u16_at(b, e + 2, le)?;
        if tag == 282 || tag == 283 {
            if ty != 5 { continue }
            let off = u32_at(b, e + 8, le)? as usize;
            if off + 8 > b.len() { return Some(none("The TIFF resolution value is outside the file.")) }
            let (num, den) = (u32_at(b, off, le)?, u32_at(b, off + 4, le)?);
            if den != 0 { let v = num as f64 / den as f64; if tag == 282 { x_res = Some(v) } else { y_res = Some(v) } }
        } else if tag == 296 && ty == 3 { unit_tag = Some(u16_at(b, e + 8, le)?) }
    }
    let unit = unit_tag.unwrap_or(2);          // TIFF 6.0 says the default unit is inch when the tag is absent
    if unit == 1 { return Some(none("The TIFF records only the shape of a pixel, not a size (no unit).")) }
    if unit != 2 && unit != 3 { return Some(none("The TIFF resolution unit is not one this reader knows.")) }
    let x = match x_res { Some(v) if v > 0.0 => v, _ => return Some(none("The TIFF has no resolution.")) };
    let k = if unit == 2 { UM_PER_INCH } else { UM_PER_CM };
    Some(Calibration { source: Some("tiff"), pixels_per_unit: Some(x), unit: Some(if unit == 2 { "inch" } else { "cm" }), um_per_pixel: Some(k / x), um_per_pixel_y: Some(match y_res { Some(v) if v > 0.0 => Some(k / v), _ => None }), reason: None })
}

/// The picture's own scale, from its PNG, TIFF or JPEG header. Never guesses: a file with no unit or no scale says why.
pub fn read_calibration(b: &[u8]) -> Calibration {
    let r = if b.len() >= 16 && b[0] == 0x89 && b[1] == 0x50 && b[2] == 0x4e && b[3] == 0x47 { png(b) }
        else if b.len() >= 4 && b[0] == 0xff && b[1] == 0xd8 { jpeg(b) }
        else if b.len() >= 8 && ((b[0] == 0x49 && b[1] == 0x49) || (b[0] == 0x4d && b[1] == 0x4d)) { tiff(b) }
        else { Some(none("The picture format has no scale this reader knows.")) };
    r.unwrap_or_else(|| none(ENDED))
}

/// The scale from a distance measured in pixels against a known length in `unit` (nm, um, mm, cm or m): micrometres per pixel.
pub fn from_known_length(pixels: f64, length: f64, unit: &str) -> Result<f64, String> {
    if !(pixels > 0.0) { return Err("The measured distance in pixels must be more than zero.".into()) }
    if !(length > 0.0) { return Err("The known length must be more than zero.".into()) }
    let k = match unit { "nm" => 1e-3, "um" => 1.0, "mm" => 1e3, "cm" => 1e4, "m" => 1e6, _ => return Err("The unit must be one of nm, um, mm, cm or m.".into()) };
    Ok(length * k / pixels)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScaleBar {
    #[serde(rename = "lengthUm")]
    pub length_um: f64,
    #[serde(rename = "widthPx")]
    pub width_px: f64,
    pub label: String,
}

/// V8's `Math.pow(10, k)`. For these exponents it is one ulp away from the correctly rounded power of ten (and from Rust's `powf`),
/// which shows in labels such as "0.19999999999999998 nm", so the JS values are kept here. Elsewhere V8 and the exact power agree.
fn pow10(k: i64) -> f64 {
    match k {
        -29 => 1.0000000000000001e-29, -24 => 1.0000000000000001e-24, -23 => 1.0000000000000001e-23,
        -21 => 1.0000000000000001e-21, -20 => 1.0000000000000001e-20, -17 => 9.999999999999999e-18,
        -5 => 0.000009999999999999999, -4 => 0.00009999999999999999,
        26 => 9.999999999999999e+25, 29 => 1.0000000000000001e+29,
        _ => format!("1e{k}").parse().unwrap_or(f64::NAN),
    }
}

/// The longest round bar (1, 2 or 5 times a power of ten) that fits in `max_width_px`.
pub fn scale_bar(um_per_pixel: f64, max_width_px: f64) -> Result<ScaleBar, String> {
    if !(um_per_pixel > 0.0) || !(max_width_px > 0.0) { return Err("A scale bar needs a scale and a width.".into()) }
    let max_um = max_width_px * um_per_pixel * (1.0 + 1e-9);
    let mut best = 0.0;
    let top = max_um.log10().floor() as i64 + 1;
    let bottom = max_um.log10().floor() as i64 - 2;
    let mut k = top;
    while k >= bottom {
        for m in [5.0, 2.0, 1.0] {
            let l = m * pow10(k);
            if l <= max_um && l > best { best = l }
        }
        k -= 1;
    }
    if best == 0.0 { return Err("The bar would be too small to draw.".into()) }
    let label = if best < 1.0 { format!("{} nm", js_num_to_string(best * 1000.0)) } else if best < 1000.0 { format!("{} µm", js_num_to_string(best)) } else { format!("{} mm", js_num_to_string(best / 1000.0)) };
    Ok(ScaleBar { length_um: best, width_px: best / um_per_pixel, label })
}

/// An error with the JS's `code` as well as its message.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImageError { pub code: &'static str, pub message: String }
fn err(code: &'static str, message: impl Into<String>) -> ImageError { ImageError { code, message: message.into() } }

/// Collapses equal-size planes to one: `mode` is `max`, `mean` or `sum`.
pub fn z_project(planes: &[Vec<f64>], mode: &str) -> Result<Vec<f64>, ImageError> {
    if planes.is_empty() { return Err(err("NO_PLANES", "A z-projection needs at least one plane.")) }
    if mode != "max" && mode != "mean" && mode != "sum" { return Err(err("BAD_MODE", "The projection is max, mean or sum.")) }
    let n = planes[0].len();
    if planes.iter().any(|p| p.len() != n) { return Err(err("UNEQUAL_PLANES", "All planes must be the same size.")) }
    let mut out = vec![0.0; n];
    for i in 0..n {
        let mut v = if mode == "max" { f64::NEG_INFINITY } else { 0.0 };
        for p in planes { if mode == "max" { if p[i] > v { v = p[i] } } else { v += p[i] } }
        out[i] = if mode == "mean" { v / planes.len() as f64 } else { v };
    }
    Ok(out)
}

/// One region of interest. `kind` is `"rect"` (uses x0, y0, x1, y1) or `"ellipse"` (cx, cy, rx, ry); a missing number is NaN.
#[derive(Debug, Clone)]
pub struct Roi { pub kind: String, pub x0: f64, pub y0: f64, pub x1: f64, pub y1: f64, pub cx: f64, pub cy: f64, pub rx: f64, pub ry: f64, pub name: Option<String> }
impl Default for Roi {
    fn default() -> Self { Roi { kind: String::new(), x0: f64::NAN, y0: f64::NAN, x1: f64::NAN, y1: f64::NAN, cx: f64::NAN, cy: f64::NAN, rx: f64::NAN, ry: f64::NAN, name: None } }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoiStat {
    pub index: usize,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub area: f64,
    pub sum: f64,
    pub mean: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub clipped: bool,
}

/// Area, sum, mean, min and max of the pixels inside each rectangle or ellipse (cut to the picture; `clipped` says if it was).
pub fn roi_stats(raw: &[f64], w: usize, h: usize, rois: &[Roi]) -> Result<Vec<RoiStat>, ImageError> {
    if !(w > 0 && h > 0) || raw.len() < w * h { return Err(err("BAD_SIZE", "The picture size does not match its pixels.")) }
    let (wf, hf) = (w as f64, h as f64);
    let mut out = Vec::new();
    for (index, r) in rois.iter().enumerate() {
        let (x0, y0, x1, y1);
        if r.kind == "rect" { x0 = r.x0; y0 = r.y0; x1 = r.x1; y1 = r.y1 }
        else if r.kind == "ellipse" && r.rx > 0.0 && r.ry > 0.0 { x0 = (r.cx - r.rx).floor(); x1 = (r.cx + r.rx).ceil(); y0 = (r.cy - r.ry).floor(); y1 = (r.cy + r.ry).ceil() }
        else { return Err(err("BAD_ROI", format!("Region {} is not a rectangle or an ellipse.", index + 1))) }
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) || x1 <= x0 || y1 <= y0 { return Err(err("BAD_ROI", format!("Region {} has no area.", index + 1))) }
        let (cx0, cy0, cx1, cy1) = (f64::max(0.0, x0), f64::max(0.0, y0), f64::min(wf, x1), f64::min(hf, y1));
        if cx1 <= cx0 || cy1 <= cy0 { return Err(err("ROI_OUTSIDE", format!("Region {} is outside the picture.", index + 1))) }
        let (mut area, mut sum, mut min, mut max) = (0.0f64, 0.0f64, f64::INFINITY, f64::NEG_INFINITY);
        // The JS walks the rectangle in whole steps from its (possibly fractional) corner; a position that is not a pixel reads as undefined, so NaN.
        let mut y = cy0;
        while y < cy1 {
            let mut x = cx0;
            while x < cx1 {
                let inside = if r.kind == "ellipse" { let dx = (x + 0.5 - r.cx) / r.rx; let dy = (y + 0.5 - r.cy) / r.ry; dx * dx + dy * dy <= 1.0 } else { true };
                if inside {
                    let idx = y * wf + x;
                    let v = if idx.fract() == 0.0 && idx >= 0.0 && (idx as usize) < raw.len() { raw[idx as usize] } else { f64::NAN };
                    area += 1.0; sum += v;
                    if v < min { min = v }
                    if v > max { max = v }
                }
                x += 1.0;
            }
            y += 1.0;
        }
        out.push(RoiStat {
            index, kind: r.kind.clone(),
            name: match &r.name { Some(n) if !n.is_empty() => n.clone(), _ => format!("Region {}", index + 1) },
            area, sum, mean: if area != 0.0 { Some(sum / area) } else { None }, min: if area != 0.0 { Some(min) } else { None }, max: if area != 0.0 { Some(max) } else { None },
            clipped: cx0 != x0 || cy0 != y0 || cx1 != x1 || cy1 != y1,
        });
    }
    Ok(out)
}
