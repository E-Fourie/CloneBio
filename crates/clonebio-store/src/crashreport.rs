//! The text of a local crash report: what went wrong and on what kind of computer, and nothing about the person's work.
//! Port of `main:app/js/store/crashreport.js`. Facts in, text out; nothing is written or sent here.
//!
//! The JS scrubs with regular expressions; each is written out by hand here (no regex crate), with the pattern beside it.
//! Text is handled as characters; a character outside the Basic Multilingual Plane is one character here and two units in JS, which
//! changes nothing the patterns can see except the 500/300 cut lengths, which are counted in UTF-16 units as in JS.

use crate::js::{is_line_term, is_ws, slice16, trim, utf16_len};
use crate::time;
use serde::Deserialize;

pub const KINDS: [&str; 5] = ["uncaught-exception", "unhandled-rejection", "page-error", "renderer-gone", "child-gone"];
pub const MAX_MESSAGE: usize = 500;
pub const MAX_LINES: usize = 40;
pub const MAX_LINE: usize = 300;
pub const OMITTED: &str = "<sequence omitted>";

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ScrubOpts {
    #[serde(default, rename = "appRoot")]
    pub app_root: Option<String>,
    #[serde(default)]
    pub home: Option<String>,
}

fn norm_slashes(s: &str) -> String { s.replace('\\', "/") }

fn scrub_path(p: &str, o: &ScrubOpts) -> String {
    let n = norm_slashes(p);
    let app_root = match o.app_root.as_deref().filter(|s| !s.is_empty()) { Some(r) => norm_slashes(r).trim_end_matches('/').to_string(), None => String::new() };
    if !app_root.is_empty() && (n == app_root || n.starts_with(&format!("{app_root}/"))) {
        let rest = n[app_root.len()..].trim_start_matches('/');
        return format!("app/{rest}");
    }
    // /\.([A-Za-z0-9]{1,8})$/
    if let Some(dot) = n.rfind('.') {
        let ext = &n[dot + 1..];
        if (1..=8).contains(&ext.len()) && ext.bytes().all(|c| c.is_ascii_alphanumeric()) { return format!("<path>.{ext}") }
    }
    "<path>".into()
}

fn is_word(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }

/// Replace every match of `f` (it gives the end of a match starting at the position, or None), scanning left to right.
fn replace_all<F: FnMut(&[char], usize) -> Option<(usize, String)>>(t: &[char], mut f: F) -> Vec<char> {
    let mut out = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        match f(t, i) {
            Some((end, rep)) if end > i => { out.extend(rep.chars()); i = end }
            _ => { out.push(t[i]); i += 1 }
        }
    }
    out
}

// /^[ \t]*\d+(?:[ \t]+[A-Za-z]{1,10}){2,}[ \t]*$/gm  : a numbered sequence line
fn numbered_line(line: &[char]) -> bool {
    let sp = |c: char| c == ' ' || c == '\t';
    let mut i = 0;
    while i < line.len() && sp(line[i]) { i += 1 }
    let d = i;
    while i < line.len() && line[i].is_ascii_digit() { i += 1 }
    if i == d { return false }
    let mut groups = 0;
    loop {
        let s = i;
        while i < line.len() && sp(line[i]) { i += 1 }
        if i == s { break }
        let w = i;
        while i < line.len() && line[i].is_ascii_alphabetic() { i += 1 }
        let len = i - w;
        if len == 0 || len > 10 {
            // trailing blanks (then the end) are the other way out of the loop
            if len == 0 && line[s..].iter().all(|c| sp(*c)) { return groups >= 2 }
            return false;
        }
        groups += 1;
    }
    groups >= 2 && i == line.len()
}

fn scrub_numbered_lines(t: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(t.len());
    let mut start = 0;
    let mut i = 0;
    while i <= t.len() {
        if i == t.len() || is_line_term(t[i]) {
            let line = &t[start..i];
            if numbered_line(line) { out.extend(OMITTED.chars()) } else { out.extend_from_slice(line) }
            if i < t.len() { out.push(t[i]) }
            start = i + 1;
        }
        i += 1;
    }
    out
}

// /\b[ACGTUNacgtun]{6,10}(?: [ACGTUNacgtun]{6,10}){2,}\b/g : groups of letters laid out the way sequence is
fn spaced_groups(t: &[char], p: usize) -> Option<usize> {
    let s = |c: char| "ACGTUNacgtun".contains(c);
    if !s(t[p]) || (p > 0 && is_word(t[p - 1])) { return None }
    let run = |at: usize| t[at..].iter().take_while(|c| s(**c)).count();
    let r = run(p);
    if !(6..=10).contains(&r) || t.get(p + r) != Some(&' ') { return None }
    let mut pos = p + r;
    let (mut blocks, mut end) = (0, p + r);
    while t.get(pos) == Some(&' ') {
        let at = pos + 1;
        if at >= t.len() { break }
        let r = run(at);
        if !(6..=10).contains(&r) { break }
        let after = t.get(at + r);
        if after.is_some_and(|c| is_word(*c)) { break }      // the \b at the end of this block would fail
        blocks += 1;
        end = at + r;
        pos = at + r;
    }
    if blocks >= 2 { Some(end) } else { None }
}

fn run_end(t: &[char], p: usize, set: &str, min: usize) -> Option<usize> {
    let n = t[p..].iter().take_while(|c| set.contains(**c)).count();
    if n >= min { Some(p + n) } else { None }
}

// the quoted path: /(['"`])((?:[A-Za-z]:[\\/]|\\\\|\/)[^'"`\n]*)\1/g
fn quoted_path(t: &[char], p: usize) -> Option<(usize, char, String)> {
    let q = t[p];
    if !matches!(q, '\'' | '"' | '`') { return None }
    let a = p + 1;
    let prefix = if a + 2 < t.len() && t[a].is_ascii_alphabetic() && t[a + 1] == ':' && (t[a + 2] == '\\' || t[a + 2] == '/') { 3 }
        else if a + 1 < t.len() && t[a] == '\\' && t[a + 1] == '\\' { 2 }
        else if a < t.len() && t[a] == '/' { 1 } else { return None };
    let mut e = a + prefix;
    while e < t.len() && !matches!(t[e], '\'' | '"' | '`' | '\n') { e += 1 }
    if e < t.len() && t[e] == q { Some((e + 1, q, t[a..e].iter().collect())) } else { None }
}

// PATH_RE: (?:[A-Za-z]:[\\/]|\\\\[^\\/\s'"]+[\\/])[^\s'"`<>|?*():]*(?:\.[A-Za-z0-9]+)?
//        | (?<![\w:.\-/])\/(?:[^\s'"`<>|?*():/]+\/)+[^\s'"`<>|?*():/]*
fn path_match(t: &[char], p: usize) -> Option<usize> {
    let tail_ok = |c: char, slash_ok: bool| !is_ws(c) && !matches!(c, '\'' | '"' | '`' | '<' | '>' | '|' | '?' | '*' | '(' | ')' | ':') && (slash_ok || c != '/');
    let c = t[p];
    // alternative 1
    let mut start = None;
    if c.is_ascii_alphabetic() && t.get(p + 1) == Some(&':') && matches!(t.get(p + 2), Some('\\') | Some('/')) { start = Some(p + 3) }
    else if c == '\\' && t.get(p + 1) == Some(&'\\') {
        let mut e = p + 2;
        while e < t.len() && !matches!(t[e], '\\' | '/' | '\'' | '"') && !is_ws(t[e]) { e += 1 }
        if e > p + 2 && matches!(t.get(e), Some('\\') | Some('/')) { start = Some(e + 1) }
    }
    if let Some(mut e) = start {
        while e < t.len() && tail_ok(t[e], true) { e += 1 }
        return Some(e);
    }
    // alternative 2
    if c == '/' {
        if p > 0 && (is_word(t[p - 1]) || matches!(t[p - 1], ':' | '.' | '-' | '/')) { return None }
        let mut e = p + 1;
        let mut groups = 0;
        loop {
            let s = e;
            while e < t.len() && tail_ok(t[e], false) { e += 1 }
            if e > s && t.get(e) == Some(&'/') { groups += 1; e += 1 } else { break }
        }
        return if groups >= 1 { Some(e) } else { None };
    }
    None
}

/// Removes what could carry the person's work or identity from an error message or a stack.
pub fn scrub(text: &str, opts: &ScrubOpts) -> String {
    let o = opts;
    let mut t: Vec<char> = text.replace("file:///", "").replace("file://", "").chars().collect();
    t = scrub_numbered_lines(&t);
    t = replace_all(&t, |t, p| spaced_groups(t, p).map(|e| (e, OMITTED.to_string())));
    t = replace_all(&t, |t, p| run_end(t, p, "ACGTUNRYKMSWBDHVacgtunrykmswbdhv", 20).map(|e| (e, OMITTED.to_string())));
    t = replace_all(&t, |t, p| {
        let e = run_end(t, p, "ACDEFGHIKLMNPQRSTVWYXacdefghiklmnpqrstvwyx*", 30)?;
        let m = &t[p..e];
        let keep = !(m.iter().all(|c| c.is_ascii_uppercase() || *c == '*') || m.iter().all(|c| c.is_ascii_lowercase() || *c == '*'));
        Some((e, if keep { m.iter().collect() } else { OMITTED.to_string() }))
    });
    t = replace_all(&t, |t, p| quoted_path(t, p).map(|(e, q, path)| (e, format!("{q}{}{q}", scrub_path(&path, o)))));
    t = replace_all(&t, |t, p| path_match(t, p).map(|e| (e, scrub_path(&t[p..e].iter().collect::<String>(), o))));
    let mut t: String = t.into_iter().collect();
    if let Some(home) = o.home.as_deref().filter(|h| !h.is_empty()) {
        let h = norm_slashes(home).trim_end_matches('/').to_string();
        let user = h.split('/').rfind(|s| !s.is_empty()).map(str::to_string);
        if utf16_len(&h) > 1 && !h.is_empty() {
            t = t.split(h.as_str()).collect::<Vec<_>>().join("~");
            let hb = h.replace('/', "\\");
            t = t.split(hb.as_str()).collect::<Vec<_>>().join("~");
        }
        if let Some(u) = user.filter(|u| utf16_len(u) > 2) { t = t.split(u.as_str()).collect::<Vec<_>>().join("<user>") }
    }
    t
}

fn safe(s: Option<&str>) -> String {
    s.unwrap_or("").chars().filter(|c| !matches!(*c as u32, 0..=8 | 0xb | 0xc | 0xe..=0x1f | 0x7f)).collect()
}
fn cut(s: String, n: usize) -> String { if utf16_len(&s) > n { format!("{}…", slice16(&s, 0, n)) } else { s } }
fn pad(n: i64) -> String { format!("{n:02}") }

#[derive(Debug, Clone, Default, Deserialize)]
pub struct App { #[serde(default)] pub version: Option<String>, #[serde(default)] pub packaged: Option<bool>, #[serde(default)] pub portable: Option<bool> }
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Versions { #[serde(default)] pub electron: Option<String>, #[serde(default)] pub chrome: Option<String>, #[serde(default)] pub node: Option<String> }
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Platform { #[serde(default)] pub os: Option<String>, #[serde(default)] pub arch: Option<String>, #[serde(default)] pub release: Option<String> }

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Query {
    #[serde(default)] pub kind: Option<String>,
    /// ms since the epoch; None is a time JS cannot make a date of
    #[serde(default)] pub time: Option<f64>,
    #[serde(default)] pub message: Option<String>,
    #[serde(default)] pub stack: Option<String>,
    #[serde(default)] pub detail: Option<String>,
    #[serde(default)] pub app: Option<App>,
    #[serde(default)] pub versions: Option<Versions>,
    #[serde(default)] pub platform: Option<Platform>,
    #[serde(default)] pub scrub: Option<ScrubOpts>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Report { pub name: String, pub text: String }

fn iso(f: &time::Fields) -> String {
    let y = if (0..=9999).contains(&f.year) { format!("{:04}", f.year) } else { format!("{}{:06}", if f.year < 0 { '-' } else { '+' }, f.year.abs()) };
    format!("{y}-{}-{}T{}:{}:{}.{:03}Z", pad(f.month), pad(f.day), pad(f.hour), pad(f.min), pad(f.sec), f.ms)
}

/// The report file's name and text. Errs with the JS message when the time is not a time.
pub fn build(q: &Query) -> Result<Report, String> {
    let kind = q.kind.as_deref().filter(|k| KINDS.contains(k)).unwrap_or("uncaught-exception");
    let s = q.scrub.clone().unwrap_or_default();
    let message = cut(scrub(&safe(q.message.as_deref()), &s), MAX_MESSAGE);
    let stack: Vec<String> = safe(q.stack.as_deref()).split('\n').take(MAX_LINES).map(|l| cut(scrub(l, &s), MAX_LINE)).collect();
    let stack = stack.join("\n");
    let detail = cut(scrub(&safe(q.detail.as_deref()), &s), MAX_MESSAGE);
    let (a, v, p) = (q.app.clone().unwrap_or_default(), q.versions.clone().unwrap_or_default(), q.platform.clone().unwrap_or_default());
    let t = q.time.filter(|t| t.is_finite() && t.abs() <= time::MAX_TIME).ok_or("Invalid time value")?;
    let f = time::fields(t.trunc());
    let or = |x: &Option<String>, d: &str| x.clone().filter(|s| !s.is_empty()).unwrap_or(d.to_string());
    let mut lines: Vec<String> = vec![
        "CloneBio crash report".into(),
        "=====================".into(),
        String::new(),
        "This file was written on your computer, in CloneBio's own folder. CloneBio has not sent it anywhere and never will.".into(),
        "It holds no sequences and no file contents. Parts of an error message that looked like sequence letters or file paths were replaced.".into(),
        "If you want help with the problem, you can attach this file to a message yourself. Read it first: it is plain text.".into(),
        String::new(),
        format!("When:      {}", iso(&f)),
        format!("What:      {}", kind.replace('-', " ")),
        format!("CloneBio:  {}{}{}", or(&a.version, "unknown"), if a.portable == Some(true) { " (portable)" } else { "" }, if a.packaged == Some(false) { " (development build)" } else { "" }),
        format!("System:    {}", [&p.os, &p.release, &p.arch].iter().filter_map(|x| x.as_deref().filter(|s| !s.is_empty())).collect::<Vec<_>>().join(" ")),
        format!("Electron:  {}   Chrome: {}   Node: {}", or(&v.electron, "unknown"), or(&v.chrome, "unknown"), or(&v.node, "unknown")),
        String::new(),
        format!("Message:   {}", if message.is_empty() { "(none)" } else { &message }),
    ];
    if !detail.is_empty() { lines.push(format!("Detail:    {detail}")) }
    if !trim(&stack).is_empty() { lines.push(String::new()); lines.push("Stack:".into()); lines.push(stack) }
    lines.push(String::new());
    let name = format!("crash-{}{}{}-{}{}{}-{kind}.txt", f.year, pad(f.month), pad(f.day), pad(f.hour), pad(f.min), pad(f.sec));
    Ok(Report { name, text: lines.join("\n") })
}

/// Does a file name look like one of ours? `^crash-\d{8}-\d{6}-[a-z-]+\.txt$`
pub fn is_report_name(n: &str) -> bool {
    let b = n.as_bytes();
    if !n.starts_with("crash-") || !n.ends_with(".txt") || b.len() < 6 + 8 + 1 + 6 + 1 + 1 + 4 { return false }
    let m = &b[6..b.len() - 4];
    m[..8].iter().all(u8::is_ascii_digit) && m[8] == b'-' && m[9..15].iter().all(u8::is_ascii_digit) && m[15] == b'-' && m.len() > 16 && m[16..].iter().all(|c| c.is_ascii_lowercase() || *c == b'-')
}
