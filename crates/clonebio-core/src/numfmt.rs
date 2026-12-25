//! Numbers typed by a person and numbers shown to a person. Port of `main:app/js/core/numfmt.js`.
//!
//! One place decides what "1,5", "1.5", "1 234,5" and "1,234.5" mean (the rules are written at the top of the JS file and
//! pinned by the parity fixtures). `parse` reads typed text; `Numfmt::format` writes text for display.
//!
//! The JS uses the platform's `Intl.NumberFormat` for display. Here the layout is done by hand: shortest-digits rounding with
//! halves going away from zero (what ICU does), the grouping and decimal marks of a table of locales
//! (`data/numfmt_locales.json`; the third column, minimum grouping digits, is not used: the JS always forces grouping on or off; written from Node's ICU by `d415f88:scripts/parity/formats-misc.js`). A locale that is not in the table
//! falls back to its language, then to en-US (as Node does with no default locale set). Lakh grouping (en-IN) and non-Latin
//! digits are not done.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The result of reading typed text. `value` is NaN (JSON null) unless `ok`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parsed {
    pub ok: bool,
    pub value: f64,
    pub ambiguous: bool,
    pub reason: Option<String>,
}

fn bad(reason: &str, ambiguous: bool) -> Parsed {
    Parsed { ok: false, value: f64::NAN, ambiguous, reason: Some(reason.to_string()) }
}


fn all_digits(s: &str) -> bool { s.bytes().all(|b| b.is_ascii_digit()) }
fn digits_1_to_3(s: &str) -> bool { (1..=3).contains(&s.len()) && all_digits(s) }

fn grouped(s: &str, sep: char) -> bool {
    let mut parts = s.split(sep);
    let first = parts.next().unwrap_or("");
    digits_1_to_3(first) && parts.all(|p| p.len() == 3 && all_digits(p))
}

/// Reads a number a person typed. `decimal` ('.' or ',') only settles a single separator that could be either.
pub fn parse(text: &str, decimal: Option<char>) -> Parsed {
    let t: String = text.trim_matches(is_js_space).replace('\u{2212}', "-");
    if t.is_empty() { return bad("empty", false); }
    // spaces, no-break spaces, thin spaces and apostrophes between two digits are grouping marks
    let cs: Vec<char> = t.chars().collect();
    let mut t2 = String::new();
    for (i, &c) in cs.iter().enumerate() {
        let mark = matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}' | '\'' | '\u{2019}');
        if mark && i > 0 && i + 1 < cs.len() && cs[i - 1].is_ascii_digit() && cs[i + 1].is_ascii_digit() { continue; }
        t2.push(c);
    }
    // ^([+-]?)([0-9.,]+)(?:[eE]([+-]?\d{1,4}))?$
    let b = t2.as_bytes();
    let mut i = 0;
    let mut sign = 1.0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') { if b[i] == b'-' { sign = -1.0; } i += 1; }
    let body_start = i;
    while i < b.len() && matches!(b[i], b'0'..=b'9' | b'.' | b',') { i += 1; }
    if i == body_start { return bad("not a number", false); }
    let body = &t2[body_start..i];
    let mut exp: f64 = 0.0;
    let mut exp_text = String::new();
    if i < b.len() {
        if b[i] != b'e' && b[i] != b'E' { return bad("not a number", false); }
        i += 1;
        let es = i;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') { i += 1; }
        let ds = i;
        while i < b.len() && b[i].is_ascii_digit() { i += 1; }
        if i != b.len() || !(1..=4).contains(&(i - ds)) { return bad("not a number", false); }
        exp_text = t2[es..i].to_string();
        exp = exp_text.parse::<f64>().unwrap_or(0.0);
    }
    let _ = exp;
    let commas = body.matches(',').count();
    let dots = body.matches('.').count();
    let int_part: String;
    let mut frac = String::new();
    if commas > 0 && dots > 0 {
        let last_comma = body.rfind(',').unwrap();
        let last_dot = body.rfind('.').unwrap();
        let (dec, grp) = if last_comma > last_dot { (',', '.') } else { ('.', ',') };
        let at = body.rfind(dec).unwrap();
        if (if dec == ',' { commas } else { dots }) != 1 { return bad("the decimal mark appears twice", false); }
        let left = &body[..at];
        if !grouped(left, grp) { return bad("the grouping marks are not in threes", false); }
        int_part = left.split(grp).collect();
        frac = body[at + 1..].to_string();
    } else if commas > 0 || dots > 0 {
        let sep = if commas > 0 { ',' } else { '.' };
        let k = commas.max(dots);
        if k > 1 {
            if !grouped(body, sep) { return bad("the repeated mark does not group digits in threes", false); }
            int_part = body.split(sep).collect();
        } else {
            let at = body.find(sep).unwrap();
            let (a, bb) = (&body[..at], &body[at + 1..]);
            let could_group = digits_1_to_3(a) && a != "0" && bb.len() == 3 && all_digits(bb);
            if could_group {
                match decimal {
                    Some(d) if d == '.' || d == ',' => {
                        if d == sep { int_part = a.to_string(); frac = bb.to_string(); } else { int_part = format!("{a}{bb}"); }
                    }
                    _ => return bad(&format!("\"{}\" could be a thousand or a decimal; say which mark is the decimal", text.trim_matches(is_js_space)), true),
                }
            } else {
                int_part = a.to_string();
                frac = bb.to_string();
            }
        }
    } else {
        int_part = body.to_string();
    }
    if int_part.is_empty() && frac.is_empty() { return bad("no digits", false); }
    if !all_digits(&int_part) || !all_digits(&frac) { return bad("not a number", false); }
    let s = format!("{}.{}e{}", if int_part.is_empty() { "0" } else { &int_part }, if frac.is_empty() { "0" } else { &frac }, if exp_text.is_empty() { "0" } else { &exp_text });
    let v = sign * s.parse::<f64>().unwrap_or(f64::NAN);
    if v.is_finite() { Parsed { ok: true, value: v, ambiguous: false, reason: None } } else { bad("too large", false) }
}

/// `parse` for a number that is already a number: it passes through if finite.
pub fn parse_f64(x: f64) -> Parsed {
    if x.is_finite() { Parsed { ok: true, value: x, ambiguous: false, reason: None } } else { bad("not a finite number", false) }
}

/// `parse` for any JSON value as the JS accepts it: a number, a string, or anything else ("no text").
pub fn parse_value(v: &Value, decimal: Option<char>) -> Parsed {
    match v {
        Value::Number(n) => parse_f64(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => parse(s, decimal),
        _ => bad("no text", false),
    }
}

/// The number, or NaN (never 0) when the text is not one.
pub fn parse_number(text: &str, decimal: Option<char>) -> f64 {
    let r = parse(text, decimal);
    if r.ok { r.value } else { f64::NAN }
}

fn is_integer(v: f64) -> bool { v.is_finite() && v.fract() == 0.0 }

/// An integer, or NaN ("1.5" is NaN, "1e3" is 1000).
pub fn parse_integer(text: &str, decimal: Option<char>) -> f64 {
    let v = parse_number(text, decimal);
    if is_integer(v) { v } else { f64::NAN }
}

/// `parse_number` for a stored or typed string, a lone ambiguous mark read as a decimal point.
pub fn num(text: &str) -> f64 { parse_number(text, Some('.')) }
/// `parse_integer` with the same reading.
pub fn int(text: &str) -> f64 { parse_integer(text, Some('.')) }

/// JS `String(n)` for a number.
pub fn js_number_to_string(v: f64) -> String {
    if v.is_nan() { return "NaN".into(); }
    if v.is_infinite() { return if v < 0.0 { "-Infinity".into() } else { "Infinity".into() }; }
    if v == 0.0 { return "0".into(); }
    let (neg, digits, n) = shortest_digits(v);
    let k = digits.len() as i32;
    let mut out = String::new();
    if neg { out.push('-'); }
    if k <= n && n <= 21 {
        out.push_str(&digits);
        out.push_str(&"0".repeat((n - k) as usize));
    } else if 0 < n && n <= 21 {
        out.push_str(&digits[..n as usize]);
        out.push('.');
        out.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        out.push_str(&"0".repeat((-n) as usize));
        out.push_str(&digits);
    } else {
        let e = n - 1;
        out.push_str(&digits[..1]);
        if k > 1 { out.push('.'); out.push_str(&digits[1..]); }
        out.push('e');
        out.push(if e < 0 { '-' } else { '+' });
        out.push_str(&e.abs().to_string());
    }
    out
}

// Shortest digits that read back as the same double: (negative, digits, n) with value = 0.digits * 10^n.
fn shortest_digits(v: f64) -> (bool, String, i32) {
    let s = format!("{:e}", v.abs());
    let (m, e) = s.split_once('e').unwrap();
    let digits: String = m.chars().filter(|c| *c != '.').collect();
    (v.is_sign_negative(), digits, e.parse::<i32>().unwrap() + 1)
}

/// The text for an `<input type="number">`, which always wants a dot; empty for NaN and infinity.
pub fn to_input_string(n: f64) -> String {
    if n.is_finite() { js_number_to_string(n) } else { String::new() }
}

// ── how JavaScript writes numbers (Number.prototype.toFixed and friends), shared by every figure and report module ──

/// The decimal digits of |x| (x finite and non-zero) as written exactly, with `n` such that the value is `0.d1d2d3... * 10^n`.
fn exact_digits(a: f64) -> (Vec<u8>, i32) {
    let s = format!("{:.120e}", a);
    let (mant, exp) = s.split_once('e').unwrap();
    let digits: Vec<u8> = mant.bytes().filter(|b| *b != b'.').map(|b| b - b'0').collect();
    (digits, exp.parse::<i32>().unwrap() + 1)
}

/// The shortest digits that read back as `a` (x finite and non-zero), as `(digits, n)` with the value `0.d1d2... * 10^n`.
fn shortest_digits_u8(a: f64) -> (Vec<u8>, i32) {
    let s = format!("{:e}", a);
    let (mant, exp) = s.split_once('e').unwrap();
    let digits: Vec<u8> = mant.bytes().filter(|b| *b != b'.').map(|b| b - b'0').collect();
    (digits, exp.parse::<i32>().unwrap() + 1)
}

/// Keeps `keep` leading digits, rounding half up on the digits given. Returns the kept digits (as many as `keep`, or none when the
/// value rounds to zero) and the new `n`.
fn round_at(digits: &[u8], n: i32, keep: i32) -> (Vec<u8>, i32) {
    if keep < 0 { return (vec![], n) }
    if keep == 0 {
        return if digits.first().copied().unwrap_or(0) >= 5 { (vec![1], n + 1) } else { (vec![], n) };
    }
    let k = keep as usize;
    let mut out: Vec<u8> = (0..k).map(|i| digits.get(i).copied().unwrap_or(0)).collect();
    let mut n = n;
    if digits.get(k).copied().unwrap_or(0) >= 5 {
        let mut i = k;
        loop {
            if i == 0 { out.insert(0, 1); out.pop(); n += 1; break }
            i -= 1;
            if out[i] == 9 { out[i] = 0 } else { out[i] += 1; break }
        }
    }
    (out, n)
}

fn digit_at(digits: &[u8], idx: i32) -> char {
    if idx < 0 { return '0' }
    (b'0' + digits.get(idx as usize).copied().unwrap_or(0)) as char
}

/// `String(x)` for a JavaScript number.
pub fn js_num(x: f64) -> String { js_number_to_string(x) }

/// `Math.round(x)`: halves go up (towards +infinity), unlike Rust's `round`.
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() { return x }
    let f = x.floor();
    let r = if x - f >= 0.5 { f + 1.0 } else { f };
    // a result of zero from a negative number is -0, as in JS
    if r == 0.0 && x.is_sign_negative() { -0.0 } else { r }
}

/// `Math.min` over any number of values: NaN if any is NaN, and -0 below +0.
pub fn js_min(vals: &[f64]) -> f64 {
    let mut m = f64::INFINITY;
    for &v in vals {
        if v.is_nan() { return f64::NAN }
        if v < m || (v == 0.0 && m == 0.0 && v.is_sign_negative()) { m = v }
    }
    m
}

/// `Math.max` over any number of values: NaN if any is NaN, and +0 above -0.
pub fn js_max(vals: &[f64]) -> f64 {
    let mut m = f64::NEG_INFINITY;
    for &v in vals {
        if v.is_nan() { return f64::NAN }
        if v > m || (v == 0.0 && m == 0.0 && !v.is_sign_negative()) { m = v }
    }
    m
}

/// `x.toFixed(f)`: round half up on the exact value, with a minus sign for any x below zero (so -0.001 gives "-0.00").
pub fn to_fixed(x: f64, f: usize) -> String {
    if !x.is_finite() || x.abs() >= 1e21 { return js_num(x) }
    let neg = x < 0.0;
    let a = x.abs();
    let (digits, n) = if a == 0.0 { (vec![], 0) } else { exact_digits(a) };
    let (d, n) = if a == 0.0 { (vec![], 0) } else { round_at(&digits, n, n + f as i32) };
    let mut out = String::new();
    if neg { out.push('-') }
    if n <= 0 { out.push('0') } else { for i in 0..n { out.push(digit_at(&d, i)) } }
    if f > 0 {
        out.push('.');
        for i in 0..f as i32 { out.push(digit_at(&d, n + i)) }
    }
    out
}

/// `x.toPrecision(p)` for 1 <= p <= 100.
pub fn to_precision(x: f64, p: usize) -> String {
    if !x.is_finite() { return js_num(x) }
    let neg = x < 0.0;
    let a = x.abs();
    let mut out = String::new();
    if neg { out.push('-') }
    if a == 0.0 {
        out.push('0');
        if p > 1 { out.push('.'); for _ in 1..p { out.push('0') } }
        return out;
    }
    let (digits, n) = exact_digits(a);
    let (d, n) = round_at(&digits, n, p as i32);
    let e = n - 1;
    let ds: String = (0..p as i32).map(|i| digit_at(&d, i)).collect();
    if e < -6 || e >= p as i32 {
        out.push_str(&ds[..1]);
        if p > 1 { out.push('.'); out.push_str(&ds[1..]) }
        out.push('e');
        out.push(if e < 0 { '-' } else { '+' });
        out.push_str(&e.abs().to_string());
    } else if e == p as i32 - 1 {
        out.push_str(&ds);
    } else if e >= 0 {
        out.push_str(&ds[..(e + 1) as usize]);
        out.push('.');
        out.push_str(&ds[(e + 1) as usize..]);
    } else {
        out.push_str("0.");
        for _ in 0..(-(e + 1)) { out.push('0') }
        out.push_str(&ds);
    }
    out
}

/// `x.toExponential(d)`; with `None`, as many digits as it takes to read back (JavaScript's no-argument form).
pub fn to_exponential(x: f64, digits_after_point: Option<usize>) -> String {
    if !x.is_finite() { return js_num(x) }
    let neg = x < 0.0;
    let a = x.abs();
    let mut out = String::new();
    if neg { out.push('-') }
    let (ds, e): (String, i32) = if a == 0.0 {
        ("0".repeat(digits_after_point.unwrap_or(0) + 1), 0)
    } else if let Some(f) = digits_after_point {
        let (digits, n) = exact_digits(a);
        let (d, n) = round_at(&digits, n, f as i32 + 1);
        ((0..=f as i32).map(|i| digit_at(&d, i)).collect(), n - 1)
    } else {
        let (digits, n) = shortest_digits_u8(a);
        (digits.iter().map(|d| (b'0' + d) as char).collect(), n - 1)
    };
    out.push_str(&ds[..1]);
    if ds.len() > 1 { out.push('.'); out.push_str(&ds[1..]) }
    out.push('e');
    out.push(if e < 0 { '-' } else { '+' });
    out.push_str(&e.abs().to_string());
    out
}

/// `Number(x).toLocaleString('en-US')`: thousands separators, at most three decimals (halves round away from zero).
pub fn locale_en(x: f64) -> String {
    if x.is_nan() { return "NaN".into() }
    if x.is_infinite() { return if x > 0.0 { "∞".into() } else { "-∞".into() } }
    let neg = x < 0.0 || (x == 0.0 && x.is_sign_negative());
    let a = x.abs();
    let (d, n) = if a == 0.0 { (vec![], 0) } else {
        let (digits, n) = shortest_digits_u8(a);
        round_at(&digits, n, n + 3)
    };
    let int: String = if n <= 0 { "0".into() } else { (0..n).map(|i| digit_at(&d, i)).collect() };
    let mut frac: String = (0..3).map(|i| digit_at(&d, n + i)).collect();
    while frac.ends_with('0') { frac.pop(); }
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) { grouped.push(',') }
        grouped.push(c);
    }
    let mut out = String::new();
    if neg { out.push('-') }
    out.push_str(&grouped);
    if !frac.is_empty() { out.push('.'); out.push_str(&frac) }
    out
}

/// Is this a space as JavaScript's `\s` and `trim` count it? (Differs from Rust's at U+0085 and U+FEFF.)
pub fn is_js_space(c: char) -> bool {
    matches!(c, '\u{9}' | '\u{a}' | '\u{b}' | '\u{c}' | '\u{d}' | '\u{20}' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// JavaScript's `String.prototype.trim`.
pub fn js_trim(s: &str) -> &str { s.trim_matches(is_js_space) }


// ── locales ──
#[derive(Debug, Clone)]
struct Row { decimal: char, group: char, minus: String }

fn table() -> &'static HashMap<String, Row> {
    static T: OnceLock<HashMap<String, Row>> = OnceLock::new();
    T.get_or_init(|| {
        let v: HashMap<String, Vec<Value>> = serde_json::from_str(include_str!("../data/numfmt_locales.json")).expect("numfmt_locales.json");
        v.into_iter().map(|(k, r)| {
            let ch = |i: usize| r[i].as_str().unwrap().chars().next().unwrap();
            (k, Row { decimal: ch(0), group: ch(1), minus: r[3].as_str().unwrap().to_string() })
        }).collect()
    })
}

// A tag Intl would accept: a 2-3 or 5-8 letter language, then subtags of 1-8 letters or digits, joined by '-'.
fn valid_tag(tag: &str) -> bool {
    let mut it = tag.split('-');
    let lang = it.next().unwrap_or("");
    let l = lang.len();
    if !((2..=3).contains(&l) || (5..=8).contains(&l)) || !lang.bytes().all(|b| b.is_ascii_alphabetic()) { return false; }
    it.all(|s| (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

// The row for a valid tag: language-REGION if listed, else the language, else en-US.
fn row_for(tag: &str) -> Row {
    let parts: Vec<&str> = tag.split('-').collect();
    let lang = parts[0].to_ascii_lowercase();
    let t = table();
    // a region is the first subtag after an optional 4-letter script
    let region = parts.iter().skip(1).find(|s| (s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic())) || (s.len() == 3 && all_digits(s)));
    if let Some(r) = region {
        if let Some(row) = t.get(&format!("{}-{}", lang, r.to_ascii_uppercase())) { return row.clone(); }
    }
    t.get(&lang).or_else(|| t.get("en-US")).unwrap().clone()
}

/// The module state of the JS (the default locale), and the functions that depend on it.
#[derive(Debug, Clone)]
pub struct Numfmt { locale: String }

impl Default for Numfmt { fn default() -> Self { Numfmt { locale: "en-US".into() } } }

/// Options of `format`. `grouping` defaults to true in the JS (`o.grouping !== false`).
#[derive(Debug, Clone)]
pub struct FormatOpts {
    pub locale: Option<String>,
    pub maximum_fraction_digits: Option<i64>,
    pub minimum_fraction_digits: Option<i64>,
    pub grouping: bool,
}
impl Default for FormatOpts { fn default() -> Self { FormatOpts { locale: None, maximum_fraction_digits: None, minimum_fraction_digits: None, grouping: true } } }

impl Numfmt {
    pub fn new() -> Self { Self::default() }
    /// `N.setLocale`: an empty text means en-US.
    pub fn set_locale(&mut self, l: &str) { self.locale = if l.is_empty() { "en-US".into() } else { l.into() }; }
    pub fn get_locale(&self) -> &str { &self.locale }

    /// '.' or ',' from the locale ('.' when it cannot be told; an empty `l` means the current locale).
    pub fn default_decimal(&self, l: &str) -> char {
        let tag = if l.is_empty() { self.locale.as_str() } else { l };
        if !valid_tag(tag) { return '.'; }
        if row_for(tag).decimal == ',' { ',' } else { '.' }
    }

    /// The number in an input element (`N.fromInput`): a type=number input always holds a dot-decimal string; a text input is read
    /// with this computer's decimal mark. The JS returns NaN for no element; pass nothing to get the same by not calling.
    pub fn from_input(&self, value: &str, is_number_type: bool) -> f64 {
        parse_number(value, Some(if is_number_type { '.' } else { self.default_decimal("") }))
    }
    /// `N.intFromInput`.
    pub fn int_from_input(&self, value: &str, is_number_type: bool) -> f64 {
        parse_integer(value, Some(if is_number_type { '.' } else { self.default_decimal("") }))
    }

    /// Text for display. A number that is not finite is an en dash. Out-of-range digit options make Intl throw; the JS then gives
    /// `String(n)`, and so does this.
    pub fn format(&self, n: f64, o: &FormatOpts) -> String {
        if !n.is_finite() { return "\u{2013}".into(); }
        let mut min = o.minimum_fraction_digits;
        let mut max = o.maximum_fraction_digits;
        if let Some(mn) = min {
            if max.is_none_or(|m| m < mn) { max = Some(mn.max(3)); }
        }
        if min.is_none() && max.is_none() { min = Some(0); max = Some(3); }
        let in_range = |x: i64| (0..=100).contains(&x);
        if min.is_some_and(|x| !in_range(x)) || max.is_some_and(|x| !in_range(x)) { return js_number_to_string(n); }
        let mx = max.unwrap_or(3.max(min.unwrap_or(0)));
        let mn = min.unwrap_or(0.min(mx));
        let tag = match o.locale.as_deref() { Some(l) if !l.is_empty() => l, _ => self.locale.as_str() };
        if !valid_tag(tag) { return js_number_to_string(n); }
        let row = row_for(tag);
        layout(n, mn as usize, mx as usize, o.grouping, &row)
    }
}

fn layout(v: f64, min: usize, max: usize, grouping: bool, row: &Row) -> String {
    let (neg, digits, n) = if v == 0.0 { (v.is_sign_negative(), String::new(), 0) } else { shortest_digits(v) };
    let k = digits.len() as i32;
    let (mut int, mut frac): (String, String) = if v == 0.0 {
        ("0".into(), String::new())
    } else if n <= 0 {
        ("0".into(), format!("{}{}", "0".repeat((-n) as usize), digits))
    } else if n >= k {
        (format!("{}{}", digits, "0".repeat((n - k) as usize)), String::new())
    } else {
        (digits[..n as usize].to_string(), digits[n as usize..].to_string())
    };
    if frac.len() > max {
        let up = frac.as_bytes()[max] >= b'5'; // halves go away from zero, on the shortest decimal digits
        frac.truncate(max);
        if up {
            let mut all: Vec<u8> = format!("{int}{frac}").into_bytes();
            let mut i = all.len();
            loop {
                if i == 0 { all.insert(0, b'1'); break; }
                i -= 1;
                if all[i] == b'9' { all[i] = b'0'; } else { all[i] += 1; break; }
            }
            let s = String::from_utf8(all).unwrap();
            let cut = s.len() - frac.len();
            int = s[..cut].to_string();
            frac = s[cut..].to_string();
        }
    }
    while frac.len() > min && frac.ends_with('0') { frac.pop(); }
    while frac.len() < min { frac.push('0'); }
    // the JS always passes useGrouping as true or false, so the 'minimum grouping digits' of es, pl, pt-PT... never apply
    if grouping && int.len() >= 4 {
        let b = int.as_bytes();
        let mut g = String::new();
        for (i, c) in b.iter().enumerate() {
            if i > 0 && (b.len() - i) % 3 == 0 { g.push(row.group); }
            g.push(*c as char);
        }
        int = g;
    }
    let mut out = String::new();
    if neg { out.push_str(&row.minus); }
    out.push_str(&int);
    if !frac.is_empty() { out.push(row.decimal); out.push_str(&frac); }
    out
}
