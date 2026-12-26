//! The one place where positions move between conventions. Port of `main:app/js/core/coords.js`.
//!
//! Inside CloneBio a range is `{ from, to }`, 0-based and half open (`from` included, `to` excluded); `from == to` is a site
//! between two bases, and on a circular sequence `from > to` runs over the origin. Files and screens count differently
//! (1-based inclusive, or 0-based inclusive), so every "+ 1" and "- 1" that changes convention lives here.
//!
//! The JS throws `RangeError` for input that does not make sense; here each such function returns `Err(message)` with the
//! byte-identical message. (The JS also checks that its arguments are whole numbers; Rust integers always are, so that
//! check cannot fail here.)

use serde::{Deserialize, Serialize};

/// A range, 0-based and half open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range { pub from: i64, pub to: i64 }

/// A site between two bases (`from == to`); the JS object carries `site: true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteRange { pub from: i64, pub to: i64, pub site: bool }

/// A 1-based inclusive pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OneBased { pub start: i64, pub end: i64 }

/// A caret pair `a^b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caret { pub a: i64, pub b: i64 }

/// A VCF insertion anchor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VcfAnchor { pub pos: i64, pub anchor: String }

type R<T> = Result<T, String>;

/// 1-based inclusive pair to internal range (INSDC text, GFF3 columns 4-5, SAM POS and the screen all count this way).
pub fn from_one_based(start: i64, end: i64) -> R<Range> {
    if start < 1 { return Err(format!("A 1-based inclusive range starts at 1 or later (got {start}).")) }
    if end < start { return Err(format!("A 1-based inclusive range ends at or after its start (got {start}..{end}).")) }
    Ok(Range { from: start - 1, to: end })
}
pub fn to_one_based(r: Range) -> R<OneBased> {
    if r.from >= r.to { return Err("A site or a range over the origin has no single 1-based inclusive pair.".into()) }
    Ok(OneBased { start: r.from + 1, end: r.to })
}
pub fn from_insdc(start: i64, end: i64) -> R<Range> { from_one_based(start, end) }
pub fn to_insdc(r: Range) -> R<OneBased> { to_one_based(r) }
pub fn from_gff(start: i64, end: i64) -> R<Range> { from_one_based(start, end) }
pub fn to_gff(r: Range) -> R<OneBased> { to_one_based(r) }
pub fn from_sam(start: i64, end: i64) -> R<Range> { from_one_based(start, end) }

/// 0-based half open (BED, and BAM positions once the length is known).
pub fn from_zero_based_half_open(a: i64, b: i64) -> R<Range> {
    if !(a >= 0 && b >= a) { return Err(format!("A 0-based half-open range needs 0 <= start <= end (got {a}, {b}).")) }
    Ok(Range { from: a, to: b })
}
pub fn to_zero_based_half_open(r: Range) -> (i64, i64) { (r.from, r.to) }
/// 0-based inclusive (the legacy primer binding sites).
pub fn from_zero_based_inclusive(first: i64, last: i64) -> R<Range> {
    if !(first >= 0 && last >= first) { return Err(format!("A 0-based inclusive range needs 0 <= first <= last (got {first}, {last}).")) }
    Ok(Range { from: first, to: last + 1 })
}
pub fn to_zero_based_inclusive(r: Range) -> R<(i64, i64)> {
    if r.from >= r.to { return Err("A site has no 0-based inclusive pair.".into()) }
    Ok((r.from, r.to - 1))
}

/// `a^b` in INSDC text lies between base a and base b = a + 1; on a circular sequence n^1 is the origin (boundary 0).
/// `n` is `None` when the record length is not known.
pub fn site_from_caret(a: i64, b: i64, n: Option<i64>, circular: bool) -> R<SiteRange> {
    if b == a + 1 && a >= 1 && n.is_none_or(|n| a < n) { return Ok(SiteRange { from: a, to: a, site: true }) }
    if circular && n == Some(a) && b == 1 { return Ok(SiteRange { from: 0, to: 0, site: true }) }
    Err(format!("A site {a}^{b} must lie between two neighbouring bases."))
}
pub fn site_to_caret(boundary: i64, n: i64, circular: bool) -> Option<Caret> {
    if boundary >= 1 && boundary < n { return Some(Caret { a: boundary, b: boundary + 1 }) }
    if (boundary == 0 || boundary == n) && circular && n >= 1 { return Some(Caret { a: n, b: 1 }) }
    None
}
/// GFF3 has no zero-length feature; a site is written as one base at the boundary with an attribute that says it is a site.
pub fn site_to_gff(boundary: i64) -> OneBased {
    if boundary >= 1 { OneBased { start: boundary, end: boundary } } else { OneBased { start: 1, end: 1 } }
}

/// JS `Number(text)` for the attribute text of a site: trimmed, empty is 0, decimal with exponent, hex/octal/binary, Infinity.
pub(crate) fn js_number(text: &str) -> f64 {
    let t = text.trim_matches(crate::formats::is_js_ws);
    if t.is_empty() { return 0.0 }
    let b = t.as_bytes();
    if b.len() > 2 && b[0] == b'0' {
        let radix = match b[1] { b'x' | b'X' => 16, b'o' | b'O' => 8, b'b' | b'B' => 2, _ => 0 };
        if radix != 0 {
            let digits = &t[2..];
            if digits.chars().all(|c| c.is_digit(radix)) {
                return digits.chars().fold(0.0, |acc, c| acc * radix as f64 + c.to_digit(radix).unwrap() as f64);
            }
            return f64::NAN;
        }
    }
    let (sign, body) = match b[0] { b'+' => (1.0, &t[1..]), b'-' => (-1.0, &t[1..]), _ => (1.0, t) };
    if body == "Infinity" { return sign * f64::INFINITY }
    let bb = body.as_bytes();
    let mut i = 0;
    let mut digits = 0;
    while i < bb.len() && bb[i].is_ascii_digit() { i += 1; digits += 1 }
    if i < bb.len() && bb[i] == b'.' { i += 1; while i < bb.len() && bb[i].is_ascii_digit() { i += 1; digits += 1 } }
    if digits == 0 { return f64::NAN }
    if i < bb.len() && (bb[i] == b'e' || bb[i] == b'E') {
        i += 1;
        if i < bb.len() && (bb[i] == b'+' || bb[i] == b'-') { i += 1 }
        let st = i;
        while i < bb.len() && bb[i].is_ascii_digit() { i += 1 }
        if i == st { return f64::NAN }
    }
    if i != bb.len() { return f64::NAN }
    sign * body.parse::<f64>().unwrap_or(f64::NAN)
}

/// The boundary a GFF3 site attribute names, or `None` when the attribute is absent or empty.
pub fn site_from_gff(_start: i64, _end: i64, attr: Option<&str>) -> R<Option<i64>> {
    let attr = match attr { None | Some("") => return Ok(None), Some(a) => a };
    let b = js_number(attr);
    if b.is_finite() && b.fract() == 0.0 && (0.0..9.0e15).contains(&b) { Ok(Some(b as i64)) }
    else { Err("The site attribute must be a whole number of 0 or more.".into()) }
}
/// VCF: an insertion is anchored on the base to its left (which is part of REF).
pub fn insertion_to_vcf(boundary: i64) -> VcfAnchor {
    if boundary >= 1 { VcfAnchor { pos: boundary, anchor: "left".into() } } else { VcfAnchor { pos: 1, anchor: "right".into() } }
}
pub fn insertion_from_vcf(pos: i64, anchor: &str) -> i64 { if anchor == "right" { pos - 1 } else { pos } }
pub fn vcf_ref_to_range(pos: i64, ref_length: i64) -> R<Range> {
    if !(pos >= 1 && ref_length >= 0) { return Err("A VCF position starts at 1.".into()) }
    Ok(Range { from: pos - 1, to: pos - 1 + ref_length })
}
pub fn sam_to_range(pos: i64, ref_length: i64) -> R<Range> {
    if !(pos >= 1 && ref_length >= 0) { return Err("A SAM position starts at 1.".into()) }
    Ok(Range { from: pos - 1, to: pos - 1 + ref_length })
}
pub fn bam_to_range(pos: i64, ref_length: i64) -> R<Range> {
    if !(pos >= 0 && ref_length >= 0) { return Err("A BAM position starts at 0.".into()) }
    Ok(Range { from: pos, to: pos + ref_length })
}

/// A range over the origin gives its two pieces in the reading order of `strand` (minus: the piece at the start first).
pub fn split_at_origin(r: Range, n: i64, strand: i64) -> Vec<Range> {
    if r.from <= r.to { return vec![r] }
    let hi = Range { from: r.from, to: n };
    let lo = Range { from: 0, to: r.to };
    if strand < 0 { vec![lo, hi] } else { vec![hi, lo] }
}
/// Exactly `[x..n]` and `[0..y]` (either order) go back to one range over the origin; anything else is `None`.
pub fn join_at_origin(pieces: &[Range], n: i64) -> Option<Range> {
    if pieces.len() != 2 { return None }
    let hi = pieces.iter().position(|p| p.to == n && p.from < n)?;
    let lo = pieces.iter().position(|p| p.from == 0 && p.to > 0)?;
    if hi == lo { return None }
    Some(Range { from: pieces[hi].from, to: pieces[lo].to })
}
/// A range moved onto a sequence of length n: wrapped when circular, clamped when linear.
pub fn normalize(r: Range, n: i64, circular: bool) -> Range {
    if circular {
        if r.to - r.from >= n { return Range { from: 0, to: n } }
        // n == 0 makes the JS give NaN positions, which is not a range; callers never ask
        if n == 0 { return Range { from: 0, to: 0 } }
        let m = |p: i64| ((p % n) + n) % n;
        let a = m(r.from);
        let mut b = m(r.to);
        if b == 0 && r.to > r.from { b = n }
        return Range { from: a, to: b };
    }
    let c = |p: i64| p.max(0).min(n);
    Range { from: c(r.from), to: c(r.to) }
}
pub fn length(r: Range, n: i64) -> i64 { if r.from > r.to { n - r.from + r.to } else { r.to - r.from } }

/// Screen text, 1-based: `101..250`, `2601..3000, 1..50` over the origin, `between 5 and 6` for a site.
pub fn to_ui_text(r: Range, n: i64) -> String {
    if r.from == r.to { return format!("between {} and {}", r.from, r.from + 1) }
    if r.from > r.to { format!("{}..{}, 1..{}", r.from + 1, n, r.to) } else { format!("{}..{}", r.from + 1, r.to) }
}
/// From the two numbers a person types (1-based inclusive). b < a means over the origin, allowed only on a circular sequence.
pub fn from_ui(a: i64, b: i64, n: i64, circular: bool) -> R<Range> {
    if !(a >= 1 && b >= 1 && a <= n && b <= n) { return Err(format!("Positions run from 1 to {n}.")) }
    if b < a && !circular { return Err("Only a circular sequence has a range over the origin.".into()) }
    Ok(Range { from: a - 1, to: b })
}
