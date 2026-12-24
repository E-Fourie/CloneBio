//! Small helpers that give JavaScript's answers about dynamic values (the store modules take whatever was parsed from a file).

use serde_json::Value;

/// JS truthiness of a parsed JSON value.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_none_or(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
/// Truthiness of a possibly missing member.
pub fn truthy_opt(v: Option<&Value>) -> bool { v.is_some_and(truthy) }

/// JS `Number.isInteger` on a parsed value.
pub fn is_integer(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.is_i64() || n.is_u64() || n.as_f64().is_some_and(|f| f.is_finite() && f.fract() == 0.0),
        _ => false,
    }
}
pub fn is_integer_opt(v: Option<&Value>) -> bool { v.is_some_and(is_integer) }
/// JS `Number.isFinite` (no coercion).
pub fn is_finite(v: &Value) -> bool { matches!(v, Value::Number(n) if n.as_f64().is_some_and(f64::is_finite)) }
pub fn is_finite_opt(v: Option<&Value>) -> bool { v.is_some_and(is_finite) }

/// JS number to text (the common cases: whole numbers without a point, shortest round-trip otherwise).
pub fn num_str(f: f64) -> String {
    if f.is_nan() { return "NaN".into() }
    if f.is_infinite() { return if f > 0.0 { "Infinity".into() } else { "-Infinity".into() } }
    if f == 0.0 { return "0".into() }
    if f.fract() == 0.0 && f.abs() < 1e21 { return format!("{}", f as i128) }
    format!("{f}")
}

/// JS `String(v)` for parsed JSON.
pub fn to_s(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => if n.is_i64() || n.is_u64() { n.to_string() } else { num_str(n.as_f64().unwrap_or(f64::NAN)) },
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { to_s(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}
/// What `Array.join` makes of one element (null and undefined are empty).
pub fn join_s(v: Option<&Value>) -> String { match v { None | Some(Value::Null) => String::new(), Some(x) => to_s(x) } }

pub fn utf16_len(s: &str) -> usize { s.encode_utf16().count() }

/// JS `String.prototype.trim` white space.
pub fn is_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
pub fn trim(s: &str) -> &str { s.trim_matches(is_ws) }
pub fn is_line_term(c: char) -> bool { matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') }

/// `s.slice(from, to)` in UTF-16 units (a cut inside a surrogate pair is repaired with U+FFFD, which JS would keep as a lone half).
pub fn slice16(s: &str, from: usize, to: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    let to = to.min(u.len());
    let from = from.min(to);
    String::from_utf16_lossy(&u[from..to])
}

/// JS `Number(text)` when it is finite, else None (hex, octal and binary included).
pub fn number_of(s: &str) -> Option<f64> {
    let t = trim(s);
    if t.is_empty() { return Some(0.0) }
    for (p, r) in [("0x", 16u32), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
        if let Some(rest) = t.strip_prefix(p) {
            if rest.is_empty() || !rest.chars().all(|c| c.is_digit(r)) { return None }
            return Some(rest.chars().fold(0f64, |a, c| a * r as f64 + c.to_digit(r).unwrap() as f64));
        }
    }
    if !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E')) { return None }
    t.parse::<f64>().ok().filter(|f| f.is_finite())
}

/// A whole number without a decimal point when it is one.
pub fn num_value(f: f64) -> Value {
    if f.fract() == 0.0 && f.abs() < 9e15 { Value::from(f as i64) } else { Value::from(f) }
}

/// Timers are the host's: the pure schedulers ask for one and are told when it fires.
pub trait Timers {
    /// Ask for a call after `ms`; the returned number names the timer.
    fn set(&mut self, ms: f64) -> u64;
    /// JS `clearTimeout(id)`; `None` is what a never-set timer is (JS passes null).
    fn clear(&mut self, id: Option<u64>);
}
