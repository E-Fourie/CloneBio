//! Recognising the extra copies that sync tools leave beside a file. Port of `main:app/js/store/conflictnames.js`.
//! The JS uses regular expressions; they are written out by hand here (no regex crate), each with the JS pattern beside it.

use crate::js::is_line_term;
use clonebio_core::pathrules::nfc;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Class { pub kind: &'static str, pub base: String, pub strong: bool }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Conflict { pub kind: &'static str, pub original: Option<String>, pub strong: bool }

type Cs<'a> = &'a [char];

fn lower_ascii_eq(a: Cs, b: &str) -> bool { a.len() == b.chars().count() && a.iter().zip(b.chars()).all(|(x, y)| x.to_ascii_lowercase() == y) }

/// `(\.[^./\\]+)?$` from here: Some(ext) when the rest is empty or one extension.
fn ext_end(rest: Cs) -> Option<String> {
    if rest.is_empty() { return Some(String::new()) }
    if rest[0] != '.' || rest.len() < 2 { return None }
    if rest[1..].iter().any(|c| matches!(c, '.' | '/' | '\\')) { return None }
    Some(rest.iter().collect())
}

/// `^(.+?)<tail>$` with the tail tried at each length of the base, shortest first. The base cannot hold a line break.
fn lazy<F: Fn(Cs) -> Option<String>>(n: Cs, tail: F) -> Option<(String, String)> {
    for b in 1..=n.len() {
        if is_line_term(n[b - 1]) { return None }
        if let Some(ext) = tail(&n[b..]) { return Some((n[..b].iter().collect(), ext)) }
    }
    None
}

// ^(.+?) \([^()]*conflicted copy[^()]*\)(\.[^./\\]+)?$   (case-insensitive)
fn conflicted_copy(rest: Cs) -> Option<String> {
    if rest.len() < 3 || rest[0] != ' ' || rest[1] != '(' { return None }
    let close = rest[2..].iter().position(|c| *c == '(' || *c == ')')? + 2;
    if rest[close] != ')' { return None }
    let inner = &rest[2..close];
    let needle: Vec<char> = "conflicted copy".chars().collect();
    if inner.len() < needle.len() || !inner.windows(needle.len()).any(|w| lower_ascii_eq(w, "conflicted copy")) { return None }
    ext_end(&rest[close + 1..])
}

// ^(.+?)\.sync-conflict-\d{8}-\d{6}(?:-[A-Z0-9]{7})?(\.[^./\\]+)?$
fn sync_conflict(rest: Cs) -> Option<String> {
    let lit: Vec<char> = ".sync-conflict-".chars().collect();
    if rest.len() < lit.len() || rest[..lit.len()] != lit[..] { return None }
    let r = &rest[lit.len()..];
    let dig = |s: Cs, n: usize| s.len() >= n && s[..n].iter().all(|c| c.is_ascii_digit());
    if !dig(r, 8) || r.get(8) != Some(&'-') || !dig(&r[9..], 6) { return None }
    let r = &r[15..];
    if r.len() >= 8 && r[0] == '-' && r[1..8].iter().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase()) {
        if let Some(e) = ext_end(&r[8..]) { return Some(e) }
    }
    ext_end(r)
}

// ^(.+?)(?: - Copy| copy)(?: \(\d{1,3}\)| \d{1,3})?(\.[^./\\]+)?$   (case-insensitive)
fn copy(rest: Cs) -> Option<String> {
    let after = if rest.len() >= 7 && lower_ascii_eq(&rest[..7], " - copy") { &rest[7..] }
        else if rest.len() >= 5 && lower_ascii_eq(&rest[..5], " copy") { &rest[5..] } else { return None };
    // the optional number: tried longest first, then none
    let digits = |s: Cs| s.iter().take_while(|c| c.is_ascii_digit()).count().min(3);
    if after.first() == Some(&' ') {
        if after.get(1) == Some(&'(') {
            let d = after[2..].iter().take_while(|c| c.is_ascii_digit()).count();
            if (1..=3).contains(&d) && after.get(2 + d) == Some(&')') { if let Some(e) = ext_end(&after[3 + d..]) { return Some(e) } }
        }
        let d = digits(&after[1..]);
        for k in (1..=d).rev() { if let Some(e) = ext_end(&after[1 + k..]) { return Some(e) } }
    }
    ext_end(after)
}

// ^(.+?) \((\d{1,3})\)(\.[^./\\]+)?$
fn numbered(rest: Cs) -> Option<String> {
    if rest.len() < 2 || rest[0] != ' ' || rest[1] != '(' { return None }
    let d = rest[2..].iter().take_while(|c| c.is_ascii_digit()).count();
    if !(1..=3).contains(&d) || rest.get(2 + d) != Some(&')') { return None }
    ext_end(&rest[3 + d..])
}

/// The shape of one name, without looking at neighbours (device suffixes give None).
pub fn classify(name: &str) -> Option<Class> {
    let n: Vec<char> = nfc(name).chars().collect();
    let rules: [(&'static str, bool, fn(Cs) -> Option<String>); 4] = [
        ("conflicted-copy", true, conflicted_copy),
        ("sync-conflict", true, sync_conflict),
        ("copy", false, copy),
        ("numbered", false, numbered),
    ];
    for (kind, strong, f) in rules {
        if let Some((base, ext)) = lazy(&n, f) { return Some(Class { kind, base: base + &ext, strong }) }
    }
    None
}

// the base names a device-suffixed name could be a copy of: with one, two or three trailing capital segments taken off
fn device_bases(name: &str) -> Vec<String> {
    let n: Vec<char> = nfc(name).chars().collect();
    // ^(.+?)(\.[^./\\]+)?$
    let Some((stem, ext)) = lazy(&n, ext_end) else { return vec![] };
    let parts: Vec<&str> = stem.split('-').collect();
    let mut out = vec![];
    for take in 1..=3 {
        if take >= parts.len() { break }
        let tail = parts[parts.len() - take..].join("-");
        let tc: Vec<char> = tail.chars().collect();
        // ^[A-Z0-9][A-Z0-9-]{3,}$ and at least one capital letter
        let ok = tc.len() >= 4 && (tc[0].is_ascii_uppercase() || tc[0].is_ascii_digit()) && tc.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '-') && tc.iter().any(|c| c.is_ascii_uppercase());
        if ok { out.push(parts[..parts.len() - take].join("-") + &ext) }
    }
    out
}

fn fold(s: &str) -> String { nfc(s).to_lowercase() }

/// The findings for the file names of one folder, in the order the names were given (a name listed twice keeps its first place).
pub fn find_conflicts(names: &[String]) -> Vec<(String, Conflict)> {
    let mut have: HashMap<String, &str> = HashMap::new();
    for n in names { have.insert(fold(n), n); }
    let mut out: Vec<(String, Conflict)> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut set = |name: &String, c: Conflict, out: &mut Vec<(String, Conflict)>| match at.get(name.as_str()) {
        Some(&i) => out[i].1 = c,
        None => { at.insert(name.clone(), out.len()); out.push((name.clone(), c)) }
    };
    for name in names {
        if let Some(c) = classify(name) {
            let original = have.get(&fold(&c.base)).map(|s| s.to_string());
            if original.as_deref() == Some(name.as_str()) { continue }
            if c.strong || original.is_some() { set(name, Conflict { kind: c.kind, original, strong: c.strong }, &mut out) }
            continue;
        }
        for base in device_bases(name) {
            if let Some(o) = have.get(&fold(&base)) {
                if *o != name.as_str() { set(name, Conflict { kind: "device-suffix", original: Some(o.to_string()), strong: false }, &mut out); break }
            }
        }
    }
    out
}

/// A plain sentence for a finding.
pub fn describe(kind: &str, original: Option<&str>) -> String {
    let t = match kind {
        "conflicted-copy" | "sync-conflict" => "a sync tool made this copy because two versions of the file were saved at once",
        "device-suffix" => "a sync tool probably made this copy: the name ends with a computer name",
        "numbered" => "this looks like a numbered copy of another file",
        "copy" => "this looks like a copy of another file",
        _ => "this looks like a copy",
    };
    match original.filter(|o| !o.is_empty()) { Some(o) => format!("{t} ({o})"), None => t.to_string() }
}
