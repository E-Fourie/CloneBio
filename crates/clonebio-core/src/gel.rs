//! The numbers behind a simulated agarose gel: standard ladders, how far a fragment of a given size runs in a
//! given gel, and how bright its band is. Port of `main:app/js/core/gel.js`. Drawing is done elsewhere.
//!
//! A band's position is a fraction of the gel's length: 0 at the well, 1 at the front. Real gels depend on
//! voltage, buffer and stain, so this is a guide to what to expect, not a measurement.
//!
//! This file also holds the small JavaScript-behaviour helpers the cloning-group modules share (`Number()`,
//! `Math.round`, `String.prototype.slice`, `\s`, number to text), because the ports must read text and print
//! numbers the way the JS does.
// The fdlibm constants below are written out in full on purpose: they must be the exact values V8 uses, not Rust's own
// approximations of log10(e) and log2(e), or the results differ in the last bit. Negated float comparisons are likewise
// deliberate (they keep the JS meaning when a value is NaN).
#![allow(clippy::approx_constant, clippy::excessive_precision, clippy::neg_cmp_op_on_partial_ord)]

pub use crate::numfmt::{is_js_space, js_num as js_num_str, js_round, js_trim};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::OnceLock;

// ── JavaScript behaviours ─────────────────────────────────────




/// `text.split(/[\s,;]+/).filter(Boolean)` with `extra` as further separator characters.
pub fn split_tokens(text: &str, extra: &[char]) -> Vec<String> {
    text.split(|c: char| is_js_space(c) || extra.contains(&c)).filter(|t| !t.is_empty()).map(String::from).collect()
}

/// JavaScript's `Number(text)` for a string: decimal, `Infinity`, `0x` / `0o` / `0b`, and NaN for anything else.
pub fn js_number(text: &str) -> f64 {
    let t = js_trim(text);
    if t.is_empty() { return 0.0 }
    let radix_digits = |digits: &str, radix: u32| -> f64 {
        if digits.is_empty() { return f64::NAN }
        let mut v = 0f64;
        for ch in digits.chars() {
            match ch.to_digit(radix) { Some(d) if ch.is_ascii() => v = v * radix as f64 + d as f64, _ => return f64::NAN }
        }
        v
    };
    let b = t.as_bytes();
    if b.len() > 2 && b[0] == b'0' {
        match b[1] { b'x' | b'X' => return radix_digits(&t[2..], 16), b'o' | b'O' => return radix_digits(&t[2..], 8), b'b' | b'B' => return radix_digits(&t[2..], 2), _ => {} }
    }
    let (neg, body) = match t.as_bytes()[0] { b'-' => (true, &t[1..]), b'+' => (false, &t[1..]), _ => (false, t) };
    if body == "Infinity" { return if neg { f64::NEG_INFINITY } else { f64::INFINITY } }
    // StrDecimalLiteral: digits [. digits] or . digits, then an optional exponent
    let bytes = body.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| { let s = *i; while *i < bytes.len() && bytes[*i].is_ascii_digit() { *i += 1 } *i - s };
    let int = digits(&mut i);
    let mut frac = 0;
    if i < bytes.len() && bytes[i] == b'.' { i += 1; frac = digits(&mut i) }
    if int == 0 && frac == 0 { return f64::NAN }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        i += 1;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') { i += 1 }
        if digits(&mut i) == 0 { return f64::NAN }
    }
    if i != bytes.len() { return f64::NAN }
    let v: f64 = body.parse().unwrap_or(f64::NAN);
    if neg { -v } else { v }
}


/// `s.slice(a, b)` on a string of ASCII (sequence) text: negative positions count from the end, out of range is clamped.
pub fn js_slice(s: &str, a: i64, b: i64) -> &str {
    let n = s.len() as i64;
    let fix = |p: i64| if p < 0 { (n + p).max(0) } else { p.min(n) };
    let (a, b) = (fix(a), fix(b));
    if a >= b { "" } else { &s[a as usize..b as usize] }
}

// ── Math.log, Math.exp, Math.log10 as V8 computes them ───────
// V8 uses the fdlibm routines, and the system maths library can differ from them in the last digit. Near-exact fits (a
// residual of 1e-15 against exactly 0) decide sort orders, so these three are ported to give the same bits.

fn hi_word(x: f64) -> i32 { (x.to_bits() >> 32) as u32 as i32 }
fn lo_word(x: f64) -> u32 { x.to_bits() as u32 }
fn with_hi(x: f64, hi: i32) -> f64 { f64::from_bits(((hi as u32 as u64) << 32) | (x.to_bits() & 0xffff_ffff)) }

/// `Math.log` (fdlibm `__ieee754_log`).
pub fn js_ln(x: f64) -> f64 {
    const LN2_HI: f64 = 6.931_471_803_691_238_164_90e-01;
    const LN2_LO: f64 = 1.908_214_929_270_587_700_02e-10;
    const TWO54: f64 = 1.801_439_850_948_198_400_00e16;
    const LG1: f64 = 6.666666666666735130e-01;
    const LG2: f64 = 3.999999999940941908e-01;
    const LG3: f64 = 2.857142874366239149e-01;
    const LG4: f64 = 2.222219843214978396e-01;
    const LG5: f64 = 1.818357216161805012e-01;
    const LG6: f64 = 1.531383769920937332e-01;
    const LG7: f64 = 1.479819860511658591e-01;
    let mut x = x;
    let mut hx = hi_word(x);
    let lx = lo_word(x);
    let mut k: i32 = 0;
    if hx < 0x0010_0000 {
        if ((hx & 0x7fff_ffff) as u32 | lx) == 0 { return f64::NEG_INFINITY }
        if hx < 0 { return f64::NAN }
        k -= 54;
        x *= TWO54;
        hx = hi_word(x);
    }
    if hx >= 0x7ff0_0000 { return x + x }
    k += (hx >> 20) - 1023;
    hx &= 0x000f_ffff;
    let mut i = (hx + 0x95f64) & 0x10_0000;
    x = with_hi(x, hx | (i ^ 0x3ff0_0000));
    k += i >> 20;
    let f = x - 1.0;
    // The products are fused with the add or subtract beside them (`mul_add`) because that is what V8's build does:
    // with plain operations the last digit differs for about 1 input in 3000.
    if (0x000f_ffff & (2 + hx)) < 3 {
        if f == 0.0 {
            if k == 0 { return 0.0 }
            let dk = k as f64;
            return dk.mul_add(LN2_HI, dk * LN2_LO);
        }
        let r = f * f * (-0.333_333_333_333_333_33f64).mul_add(f, 0.5);
        if k == 0 { return f - r }
        let dk = k as f64;
        return dk.mul_add(LN2_HI, -((r - dk * LN2_LO) - f));
    }
    let s = f / (2.0 + f);
    let dk = k as f64;
    let z = s * s;
    i = hx - 0x6147a;
    let w = z * z;
    let j = 0x6b851 - hx;
    let t1 = w * (LG2 + w * (LG4 + w * LG6));
    let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
    i |= j;
    let r = t2 + t1;
    if i > 0 {
        let hfsq = 0.5 * f * f;
        if k == 0 { f - (-s).mul_add(hfsq + r, hfsq) } else { dk.mul_add(LN2_HI, -((hfsq - s.mul_add(hfsq + r, dk * LN2_LO)) - f)) }
    } else if k == 0 {
        (-s).mul_add(f - r, f)
    } else {
        dk.mul_add(LN2_HI, -(s.mul_add(f - r, -(dk * LN2_LO)) - f))
    }
}

/// `Math.log10` (V8's version of fdlibm `__ieee754_log10`).
pub fn js_log10(x: f64) -> f64 {
    const TWO54: f64 = 1.801_439_850_948_198_400_00e16;
    const IVLN10: f64 = 4.342_944_819_032_518_166_68e-01;
    const LOG10_2HI: f64 = 3.010_299_956_636_117_713_06e-01;
    const LOG10_2LO: f64 = 3.694_239_077_158_930_786_16e-13;
    let mut x = x;
    let mut hx = hi_word(x);
    let lx = lo_word(x);
    let mut k: i32 = 0;
    if hx < 0x0010_0000 {
        if ((hx & 0x7fff_ffff) as u32 | lx) == 0 { return f64::NEG_INFINITY }
        if hx < 0 { return f64::NAN }
        k -= 54;
        x *= TWO54;
        hx = hi_word(x);
    }
    if hx >= 0x7ff0_0000 { return x + x }
    if hx == 0x3ff0_0000 && lo_word(x) == 0 { return 0.0 }
    k += (hx >> 20) - 1023;
    let i = ((k as u32) >> 31) as i32;
    hx = (hx & 0x000f_ffff) | ((0x3ff - i) << 20);
    let y = (k + i) as f64;
    x = with_hi(x, hx);
    let z = y * LOG10_2LO + IVLN10 * js_ln(x);
    z + y * LOG10_2HI
}

/// `Math.exp` (fdlibm `__ieee754_exp`).
pub fn js_exp(x: f64) -> f64 {
    const HUGE: f64 = 1.0e300;
    const TWOM1000: f64 = 9.332_636_185_032_188_789_90e-302;
    const O_THRESHOLD: f64 = 7.097_827_128_933_839_730_96e02;
    const U_THRESHOLD: f64 = -7.451_332_191_019_411_084_20e02;
    const LN2_HI: f64 = 6.931_471_803_691_238_164_90e-01;
    const LN2_LO: f64 = 1.908_214_929_270_587_700_02e-10;
    const INVLN2: f64 = 1.442_695_040_888_963_387_00e00;
    const P1: f64 = 1.666_666_666_666_660_190_37e-01;
    const P2: f64 = -2.777_777_777_701_559_338_42e-03;
    const P3: f64 = 6.613_756_321_437_934_361_17e-05;
    const P4: f64 = -1.653_390_220_546_525_153_90e-06;
    const P5: f64 = 4.138_136_797_057_238_460_39e-08;
    let mut x = x;
    let mut hx = hi_word(x) as u32;
    let xsb = ((hx >> 31) & 1) as usize;
    hx &= 0x7fff_ffff;
    if hx >= 0x4086_2e42 {
        if hx >= 0x7ff0_0000 {
            if (hx & 0xfffff) | lo_word(x) != 0 { return x + x }
            return if xsb == 0 { x } else { 0.0 };
        }
        if x > O_THRESHOLD { return HUGE * HUGE }
        if x < U_THRESHOLD { return TWOM1000 * TWOM1000 }
    }
    let (mut hi, mut lo, mut k) = (0.0f64, 0.0f64, 0i32);
    if hx > 0x3fd6_2e42 {
        if hx < 0x3ff0_a2b2 {
            // V8 special-cases exp(1) because the steps below get its last bit wrong
            if x == 1.0 { return std::f64::consts::E }
            hi = x - if xsb == 0 { LN2_HI } else { -LN2_HI };
            lo = if xsb == 0 { LN2_LO } else { -LN2_LO };
            k = 1 - xsb as i32 - xsb as i32;
        } else {
            k = (INVLN2 * x + if xsb == 0 { 0.5 } else { -0.5 }) as i32;
            let t = k as f64;
            hi = x - t * LN2_HI;
            lo = t * LN2_LO;
        }
        x = hi - lo;
    } else if hx < 0x3e30_0000
        && HUGE + x > 1.0 { return 1.0 + x }
    let t = x * x;
    let poly = P5.mul_add(t, P4).mul_add(t, P3).mul_add(t, P2).mul_add(t, P1);
    let c = (-t).mul_add(poly, x);
    if k == 0 { return 1.0 - ((x * c) / (c - 2.0) - x) }
    let mut y = 1.0 - ((lo - (x * c) / (2.0 - c)) - hi);
    if k >= -1021 {
        y = with_hi(y, hi_word(y).wrapping_add(k << 20));
        y
    } else {
        y = with_hi(y, hi_word(y).wrapping_add((k + 1000) << 20));
        y * TWOM1000
    }
}

/// `x || y` for two numbers that came out of a subtraction: `y` when `x` is 0 or NaN.
pub fn js_or_cmp(x: f64) -> Option<std::cmp::Ordering> {
    if x == 0.0 || x.is_nan() { None } else if x < 0.0 { Some(std::cmp::Ordering::Less) } else { Some(std::cmp::Ordering::Greater) }
}

// ── ladders and gels ──────────────────────────────────────────

/// A DNA size ladder as the makers print it. `bright` lists the sizes loaded as brighter reference bands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GelLadder {
    pub id: String,
    pub name: String,
    pub bands: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bright: Option<Vec<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// The built-in DNA ladders, in the order the JS lists them (`data/gel-ladders.json`).
pub fn ladders() -> &'static [GelLadder] {
    static L: OnceLock<Vec<GelLadder>> = OnceLock::new();
    L.get_or_init(|| serde_json::from_str(include_str!("../data/gel-ladders.json")).expect("gel-ladders.json is valid"))
}

/// The ladder with this id, or the first one when there is none by that name.
pub fn ladder_by_id(id: &str) -> &'static GelLadder {
    let l = ladders();
    l.iter().find(|x| x.id == id).unwrap_or(&l[0])
}

/// An agarose percentage with the sizes that run at the top and bottom of its useful range.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GelSpec { pub percent: f64, pub top: f64, pub bottom: f64 }

pub const GELS: [GelSpec; 7] = [
    GelSpec { percent: 0.5, top: 30000.0, bottom: 1000.0 },
    GelSpec { percent: 0.7, top: 12000.0, bottom: 800.0 },
    GelSpec { percent: 1.0, top: 10000.0, bottom: 500.0 },
    GelSpec { percent: 1.2, top: 7000.0, bottom: 400.0 },
    GelSpec { percent: 1.5, top: 3000.0, bottom: 200.0 },
    GelSpec { percent: 2.0, top: 2000.0, bottom: 100.0 },
    GelSpec { percent: 3.0, top: 1000.0, bottom: 50.0 },
];

/// The gel closest to this percentage (1% when the percentage is not a number).
pub fn gel_for(percent: f64) -> GelSpec {
    GELS.iter().fold(GELS[2], |best, g| if (g.percent - percent).abs() < (best.percent - percent).abs() { *g } else { best })
}

/// Where the useful range of a gel starts and ends, as a fraction of its length; the rest is room for bands outside it.
pub const LEAD: f64 = 0.04;
pub const TAIL: f64 = 0.70;
const FRONT: f64 = 0.97;

/// How far a fragment of `size` bp runs, as a fraction of the gel's length (0 well ... 1 front).
/// Strictly increasing as the size falls, continuous, and always within [0, 1].
pub fn migration(size: f64, percent: f64) -> f64 {
    let g = gel_for(percent);
    let (a, b) = (js_log10(g.top), js_log10(g.bottom));
    let clamped = if size.is_nan() { f64::NAN } else { size.max(1.0) };
    let u = (a - js_log10(clamped)) / (a - b);   // 0 at the top of the range, 1 at the bottom
    if u < 0.0 { return LEAD * js_exp(u * 1.5) }   // bigger than the range: bunched near the well
    if u > 1.0 {
        let room = FRONT - TAIL;
        let pace = 0.9 * (TAIL - LEAD);
        return TAIL + room * (pace * (u - 1.0) / room).tanh();   // smaller: on towards the front
    }
    LEAD + (TAIL - LEAD) * u
}

/// One band as an item to merge: a size and how many fragments have it (1 when not given).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct BandItem { pub size: f64, #[serde(default)] pub count: Option<f64> }

/// A merged band: its size, how many fragments, and `mass` (size times count, what a stain responds to).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MergedBand { pub size: f64, pub count: f64, pub mass: f64 }

/// Groups equal sizes into one band. Sizes are rounded; sizes that are not above 0 are dropped. Biggest first.
pub fn merge_bands(items: &[BandItem]) -> Vec<MergedBand> {
    let mut by_size: Vec<(f64, f64)> = Vec::new();
    for it in items {
        let size = js_round(it.size);
        if !(size > 0.0) { continue }
        let c = match it.count { Some(c) if c != 0.0 && !c.is_nan() => c, _ => 1.0 };
        match by_size.iter_mut().find(|(s, _)| *s == size) { Some(e) => e.1 += c, None => by_size.push((size, c)) }
    }
    let mut out: Vec<MergedBand> = by_size.into_iter().map(|(size, count)| MergedBand { size, count, mass: size * count }).collect();
    out.sort_by(|a, b| b.size.partial_cmp(&a.size).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// A band with its brightness (0..1) worked out.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LitBand { pub size: f64, pub count: f64, pub mass: f64, pub intensity: f64 }

/// Brightness 0..1 of each band in a lane. A stain binds DNA by mass, so for equal amounts of every
/// fragment a longer one is brighter; the brightest band is 1 and none falls below `floor` (0.12 when not given).
pub fn with_intensity(bands: &[MergedBand], floor: Option<f64>) -> Vec<LitBand> {
    let f = floor.unwrap_or(0.12);
    let max = bands.iter().fold(1.0f64, |m, b| if b.mass > m { b.mass } else { m });
    bands.iter().map(|b| LitBand { size: b.size, count: b.count, mass: b.mass, intensity: f.max((b.mass / max).min(1.0)) }).collect()
}

/// Ladder lane: bands at fixed brightness, since each ladder is loaded by mass.
pub fn ladder_lane(ladder: &GelLadder) -> Vec<LitBand> {
    let bright: &[i64] = ladder.bright.as_deref().unwrap_or(&[]);
    ladder.bands.iter().map(|&size| LitBand {
        size: size as f64, count: 1.0, mass: size as f64,
        intensity: if !bright.is_empty() { if bright.contains(&size) { 1.0 } else { 0.62 } } else { 0.75 },
    }).collect()
}

/// A band in a lane to be placed: whatever it carries is kept, and `y` is added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedBand {
    pub size: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A lane to be placed: its label and kind (kept as they came) and its bands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub bands: Vec<PlacedBand>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Everything a drawing needs: every band of every lane gets a `y` in a gel of `percent`.
/// `spread` (1 = as the gel runs) stretches the picture away from the wells (more than 1) or squeezes it towards them
/// (less than 1), the way a longer or shorter run would; bands never run off the front.
pub fn layout(lanes: &[Lane], percent: f64, spread: Option<f64>) -> Vec<Lane> {
    let k = match spread { Some(s) if s > 0.0 => s, _ => 1.0 };
    let at = |y: f64| if k == 1.0 { y } else { (LEAD + (y - LEAD) * k).min(0.985).max(0.0) };
    lanes.iter().map(|l| Lane {
        bands: l.bands.iter().map(|b| PlacedBand { size: b.size, y: Some(at(migration(b.size, percent))), extra: b.extra.clone() }).collect(),
        extra: l.extra.clone(),
    }).collect()
}

/// What `parse_sizes` read: the sizes it took and the words it did not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParsedSizes { pub sizes: Vec<i64>, pub rejected: Vec<String> }

/// Reads "1000, 500; 250 100" (and "1k", "2.5K") into sizes in bp. A size must be above 0 and at most ten million.
pub fn parse_sizes(text: Option<&str>) -> ParsedSizes {
    let (mut sizes, mut rejected) = (Vec::new(), Vec::new());
    for tok in split_tokens(text.unwrap_or(""), &[',', ';']) {
        let k = tok.ends_with('k') || tok.ends_with('K');
        let stem = if k { &tok[..tok.len() - 1] } else { &tok[..] };
        let v = js_number(stem) * if k { 1000.0 } else { 1.0 };
        if v.is_finite() && v > 0.0 && v <= 1e7 { sizes.push(js_round(v) as i64) } else { rejected.push(tok) }
    }
    ParsedSizes { sizes, rejected }
}
