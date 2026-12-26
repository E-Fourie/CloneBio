//! The bits of JS `Date` the store modules use: UTC fields of a time value, and reading an ISO 8601 string.
//! (Only ISO forms are read; JS's older free-form date reader is not reproduced. A time with no offset is taken as UTC.)

use serde_json::Value;

pub const MAX_TIME: f64 = 8.64e15;

pub struct Fields { pub year: i64, pub month: i64, pub day: i64, pub hour: i64, pub min: i64, pub sec: i64, pub ms: i64 }

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// UTC fields of a (valid) time value in ms.
pub fn fields(t: f64) -> Fields {
    let t = t as i64;
    let days = t.div_euclid(86_400_000);
    let rem = t.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    Fields { year, month, day, hour: rem / 3_600_000, min: rem / 60_000 % 60, sec: rem / 1000 % 60, ms: rem % 1000 }
}


/// ISO 8601 as JS `Date.parse` reads it, as ms since the epoch; None when it is not one (or not a valid time).
pub fn parse_iso(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = 0;
    let num = |i: &mut usize, n: usize| -> Option<i64> {
        if *i + n > b.len() || !b[*i..*i + n].iter().all(u8::is_ascii_digit) { return None }
        let v = s[*i..*i + n].parse().ok();
        *i += n;
        v
    };
    let year = if b.first().is_some_and(|c| *c == b'+' || *c == b'-') {
        let neg = b[0] == b'-';
        i = 1;
        let y = num(&mut i, 6)?;
        if neg && y == 0 { return None }
        if neg { -y } else { y }
    } else { num(&mut i, 4)? };
    let (mut month, mut day) = (1, 1);
    if i < b.len() && b[i] == b'-' { i += 1; month = num(&mut i, 2)?; if i < b.len() && b[i] == b'-' { i += 1; day = num(&mut i, 2)? } }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) { return None }
    let (mut h, mut mi, mut sec, mut ms, mut off) = (0, 0, 0, 0, 0i64);
    if i < b.len() {
        if b[i] != b'T' && b[i] != b't' { return None }
        i += 1;
        h = num(&mut i, 2)?;
        if i >= b.len() || b[i] != b':' { return None }
        i += 1;
        mi = num(&mut i, 2)?;
        if i < b.len() && b[i] == b':' {
            i += 1;
            sec = num(&mut i, 2)?;
            if i < b.len() && b[i] == b'.' {
                i += 1;
                let st = i;
                while i < b.len() && b[i].is_ascii_digit() { i += 1 }
                if i == st { return None }
                let frac = &s[st..i];
                let three: String = frac.chars().chain("00".chars()).take(3).collect();
                ms = three.parse().ok()?;
            }
        }
        if i < b.len() {
            match b[i] {
                b'Z' | b'z' => i += 1,
                b'+' | b'-' => {
                    let sign = if b[i] == b'-' { -1 } else { 1 };
                    i += 1;
                    let oh = num(&mut i, 2)?;
                    if i < b.len() && b[i] == b':' { i += 1 }
                    let om = num(&mut i, 2)?;
                    if oh > 23 || om > 59 { return None }
                    off = sign * (oh * 60 + om);
                }
                _ => return None,
            }
        }
        if i != b.len() { return None }
        if h > 24 || mi > 59 || sec > 59 || (h == 24 && (mi != 0 || sec != 0 || ms != 0)) { return None }
    }
    let t = (days_from_civil(year, month, day) * 86_400_000 + h * 3_600_000 + mi * 60_000 + sec * 1000 + ms - off * 60_000) as f64;
    if t.abs() > MAX_TIME { None } else { Some(t) }
}

/// `new Date(v).getTime()` for a number or a string; None for an invalid date.
pub fn time_value(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => { let f = n.as_f64()?; if f.is_finite() && f.abs() <= MAX_TIME { Some(f.trunc() + 0.0) } else { None } }
        Value::String(s) => parse_iso(s),
        Value::Null => Some(0.0),
        _ => None,
    }
}
