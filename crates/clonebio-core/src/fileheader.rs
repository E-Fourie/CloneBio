//! Reading only the start of a sequence file, enough to list it: its name, length, kind of molecule, shape, definition line and,
//! when the file carries them, its identifier and the identifier of the file it was copied from. Port of `main:app/js/core/fileheader.js`.
//!
//! Nothing past the first record's header is parsed, so a folder of tens of thousands of files can be listed without opening each in
//! full. The JS uses multi-line regular expressions; they are written out here by hand, keeping their rules exactly: a line starts at
//! the start of the text and after `\n`, `\r`, U+2028 and U+2029; `\s` is JS white space; `\d` and `\w` are ASCII.

use crate::readers::{is_js_ws, js_trim, slice_u16};
use serde::Serialize;

pub const ID_KEY: &str = "clonebio_id";
pub const PARENT_KEY: &str = "clonebio_parent";

/// What `scan_head` found. `format` is `genbank`, `embl`, `fasta`, `gff3`, `dna`, `trace` or `unknown`; `length` is `None` when it
/// cannot be known from the start alone.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Head {
    pub format: String,
    pub name: String,
    pub length: Option<f64>,
    pub topology: Option<String>,
    pub molecule: Option<String>,
    pub definition: String,
    pub id: Option<String>,
    pub parent: Option<String>,
    pub truncated: bool,
}
impl Head {
    fn base(truncated: bool) -> Head {
        Head { format: "unknown".into(), name: String::new(), length: None, topology: None, molecule: None, definition: String::new(), id: None, parent: None, truncated }
    }
}

/// `TextDecoder('utf-8')` after the code strips a leading byte order mark: bad bytes become U+FFFD and a second mark is dropped too.
fn decode(bytes: &[u8]) -> String {
    let b = if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF { &bytes[3..] } else { bytes };
    let s = String::from_utf8_lossy(b);
    s.strip_prefix('\u{feff}').unwrap_or(&s).to_string()
}

/// Offsets where a JS multi-line `^` matches.
fn line_starts(t: &str) -> Vec<usize> {
    let mut v = vec![0];
    for (i, c) in t.char_indices() {
        if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') { v.push(i + c.len_utf8()); }
    }
    v
}
fn is_word(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }
fn skip_ws(t: &str, mut p: usize) -> usize {
    for c in t[p..].chars() { if is_js_ws(c) { p += c.len_utf8(); } else { break; } }
    p
}
fn skip_digits(t: &str, mut p: usize) -> usize {
    while p < t.len() && t.as_bytes()[p].is_ascii_digit() { p += 1; }
    p
}
/// `\b` after a word character at `p`: true when the next character is not a word character (or the text ends).
fn boundary_after_word(t: &str, p: usize) -> bool { t[p..].chars().next().is_none_or(|c| !is_word(c)) }
fn line_end(t: &str, p: usize) -> usize { t[p..].find('\n').map_or(t.len(), |i| p + i) }

/// `/\bword\b/i` for an ASCII word.
fn has_word_ci(s: &str, w: &str) -> bool {
    let l = s.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = l[from..].find(w) {
        let a = from + i;
        let b = a + w.len();
        let before = l[..a].chars().next_back().is_none_or(|c| !is_word(c));
        if before && boundary_after_word(&l, b) { return true; }
        from = a + 1;
    }
    false
}

/// `/\/KEY="([^"\n]*)"/`
fn qual(text: &str, key: &str) -> Option<String> {
    let needle = format!("/{key}=\"");
    let mut from = 0;
    while let Some(i) = text[from..].find(&needle) {
        let a = from + i + needle.len();
        let rest = &text[a..];
        if let Some(e) = rest.find(['"', '\n']) {
            if rest.as_bytes()[e] == b'"' { return Some(rest[..e].to_string()); }
        }
        from = from + i + 1;
    }
    None
}

/// JS `.replace(/\r\n?/g, '\n')`.
fn norm_newlines(t: &str) -> String { t.replace("\r\n", "\n").replace('\r', "\n") }

/// `/\s*\n\s*/g` replaced by one space: every run of white space that holds a newline.
fn collapse_newline_runs(s: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.contains('\n') { out.push(' '); } else { out.push_str(run); }
        run.clear();
    };
    for c in s.chars() {
        if is_js_ws(c) { run.push(c); } else { flush(&mut run, &mut out); out.push(c); }
    }
    flush(&mut run, &mut out);
    out
}

fn scan_genbank(text: &str) -> Option<Head> {
    // /^LOCUS\s+(\S+)\s+(\d+)\s+(bp|aa)\b([^\n\r]*)/m
    let mut m: Option<(String, String, String, String)> = None;
    for p in line_starts(text) {
        if !text[p..].starts_with("LOCUS") { continue; }
        let a = p + 5;
        let b = skip_ws(text, a);
        if b == a { continue; }
        let mut c = b;
        for ch in text[b..].chars() { if is_js_ws(ch) { break; } c += ch.len_utf8(); }
        if c == b { continue; }
        let d = skip_ws(text, c);
        if d == c { continue; }
        let e = skip_digits(text, d);
        if e == d { continue; }
        let f = skip_ws(text, e);
        if f == e { continue; }
        let unit = &text[f..];
        let u = if unit.starts_with("bp") { "bp" } else if unit.starts_with("aa") { "aa" } else { continue };
        if !boundary_after_word(text, f + 2) { continue; }
        let rest_start = f + 2;
        let rest_end = text[rest_start..].find(['\n', '\r']).map_or(text.len(), |i| rest_start + i);
        m = Some((text[b..c].to_string(), text[d..e].to_string(), u.to_string(), text[rest_start..rest_end].to_string()));
        break;
    }
    let (name, len, unit, rest) = m?;
    let protein = unit == "aa";
    let mut out = Head::base(false);
    out.format = "genbank".into();
    out.name = name;
    out.length = Some(len.parse::<f64>().unwrap());
    out.topology = if protein { None } else { Some(if has_word_ci(&rest, "circular") { "circular" } else { "linear" }.into()) };
    out.molecule = Some(if protein { "protein" } else { "DNA" }.into());
    let norm = norm_newlines(text);
    // /^DEFINITION[ \t]+([^\n]*(?:\n[ \t]+[^\n]*)*)/m
    for p in line_starts(&norm) {
        if !norm[p..].starts_with("DEFINITION") { continue; }
        let a = p + 10;
        let mut b = a;
        while b < norm.len() && (norm.as_bytes()[b] == b' ' || norm.as_bytes()[b] == b'\t') { b += 1; }
        if b == a { continue; }
        let mut e = line_end(&norm, b);
        loop {
            if e < norm.len() && norm.as_bytes()[e] == b'\n' && e + 1 < norm.len() && (norm.as_bytes()[e + 1] == b' ' || norm.as_bytes()[e + 1] == b'\t') {
                e = line_end(&norm, e + 1);
            } else { break; }
        }
        out.definition = js_trim(&collapse_newline_runs(&norm[b..e])).to_string();
        break;
    }
    // /^FEATURES[^\n]*\n/m
    let mut feat_end = None;
    for p in line_starts(&norm) {
        if norm[p..].starts_with("FEATURES") {
            if let Some(i) = norm[p + 8..].find('\n') { feat_end = Some(p + 8 + i + 1); break; }
        }
    }
    if let Some(fe) = feat_end {
        let rest = &norm[fe..];
        // /^ {5}(\S+)[ \t]+[^\n]*\n((?: {21}[^\n]*\n?)*)/m: the first feature; the identifiers are on the source feature, which comes first
        for p in line_starts(rest) {
            let b = rest.as_bytes();
            if !(rest.len() >= p + 5 && b[p..p + 5].iter().all(|&x| x == b' ')) { continue; }
            let a = p + 5;
            let mut c = a;
            for ch in rest[a..].chars() { if is_js_ws(ch) { break; } c += ch.len_utf8(); }
            if c == a { continue; }
            let mut d = c;
            while d < rest.len() && (b[d] == b' ' || b[d] == b'\t') { d += 1; }
            if d == c { continue; }
            let Some(nl) = rest[d..].find('\n') else { continue };
            let mut q = d + nl + 1;
            let g0 = q;
            while rest.len() >= q + 21 && b[q..q + 21].iter().all(|&x| x == b' ') {
                let e = line_end(rest, q + 21);
                q = if e < rest.len() { e + 1 } else { e };
            }
            if &rest[a..c] == "source" {
                let g = &rest[g0..q];
                out.id = qual(g, ID_KEY);
                out.parent = qual(g, PARENT_KEY);
            }
            break;
        }
    }
    Some(out)
}

/// The match of `^ID\s+(\S+?);(?:\s*SV\s+\d+;)?\s*(linear|circular)?[^\n]*?(\d+)\s+BP\b` (or, failing that, without the tail).
struct EmblId {
    name: String,
    topology: Option<&'static str>,
    digits: Option<String>,
}
fn embl_id(text: &str) -> Option<EmblId> {
    let t: Vec<char> = text.chars().collect();
    let n = t.len();
    let ws = |i: usize| i < n && is_js_ws(t[i]);
    let skipws = |mut i: usize| { while ws(i) { i += 1; } i };
    let mut starts = vec![0usize];
    for (i, &c) in t.iter().enumerate() { if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') { starts.push(i + 1); } }
    let lit = |i: usize, s: &str| { let v: Vec<char> = s.chars().collect(); i + v.len() <= n && t[i..i + v.len()] == v[..] };
    // `(?:\s*SV\s+\d+;)?` at k: the end of the group, if it matches
    let sv = |k: usize| -> Option<usize> {
        let a = skipws(k);
        if !lit(a, "SV") { return None; }
        let b = skipws(a + 2);
        if b == a + 2 { return None; }
        let mut c = b;
        while c < n && t[c].is_ascii_digit() { c += 1; }
        if c == b || c >= n || t[c] != ';' { return None; }
        Some(c + 1)
    };
    // `\s*(linear|circular)?` then the lazy search for `(\d+)\s+BP\b`: (topology, digits) when the tail matches
    let tail = |k: usize| -> Option<(Option<&'static str>, String)> {
        let c = skipws(k);
        let (topo, c2) = if lit(c, "linear") { (Some("linear"), c + 6) } else if lit(c, "circular") { (Some("circular"), c + 8) } else { (None, c) };
        let mut m = c2;
        loop {
            let mut d = m;
            while d < n && t[d].is_ascii_digit() { d += 1; }
            if d > m {
                let w = skipws(d);
                if w > d && lit(w, "BP") && (w + 2 >= n || !is_word(t[w + 2])) { return Some((topo, t[m..d].iter().collect())); }
            }
            if m >= n || t[m] == '\n' { return None; }
            m += 1;
        }
    };
    let candidates = |p: usize| -> Vec<(usize, usize)> {
        // (name start, name end) pairs for `^ID\s+(\S+?);` at the line start p, shortest name first
        let mut v = Vec::new();
        if !lit(p, "ID") { return v; }
        let s = skipws(p + 2);
        if s == p + 2 || s >= n || is_js_ws(t[s]) { return v; }
        let mut e = s + 1;
        while e <= n {
            if is_js_ws(t[e - 1]) { break; }
            if e < n && t[e] == ';' { v.push((s, e)); }
            e += 1;
        }
        v
    };
    for &p in &starts {
        for (s, e) in candidates(p) {
            let k = e + 1;
            let mut tries = Vec::new();
            if let Some(k2) = sv(k) { tries.push(k2); }
            tries.push(k);
            for k in tries {
                if let Some((topo, digits)) = tail(k) { return Some(EmblId { name: t[s..e].iter().collect(), topology: topo, digits: Some(digits) }); }
            }
        }
    }
    for &p in &starts {
        if let Some(&(s, e)) = candidates(p).first() {
            let k = e + 1;
            let k = sv(k).unwrap_or(k);
            let c = skipws(k);
            let topo = if lit(c, "linear") { Some("linear") } else if lit(c, "circular") { Some("circular") } else { None };
            return Some(EmblId { name: t[s..e].iter().collect(), topology: topo, digits: None });
        }
    }
    None
}

fn scan_embl(text: &str) -> Option<Head> {
    let id = embl_id(text)?;
    let norm = norm_newlines(text);
    let mut out = Head::base(false);
    out.format = "embl".into();
    out.name = id.name;
    out.length = id.digits.map(|d| d.parse::<f64>().unwrap());
    out.topology = Some(if id.topology == Some("circular") { "circular" } else { "linear" }.into());
    out.molecule = Some("DNA".into());
    // /^DE {3}[^\n]*/gm
    let mut de: Vec<String> = Vec::new();
    let mut pos = 0;
    for p in line_starts(&norm) {
        if p < pos { continue; }
        if norm[p..].starts_with("DE   ") {
            let e = line_end(&norm, p);
            de.push(js_trim(&norm[p + 5..e]).to_string());
            pos = e;
        }
    }
    if !de.is_empty() { out.definition = de.join(" "); }
    // /^FT {3}source[ \t]+[^\n]*\n((?:FT {19}[^\n]*\n?)*)/m
    for p in line_starts(&norm) {
        if !norm[p..].starts_with("FT   source") { continue; }
        let a = p + 11;
        let b = norm.as_bytes();
        let mut c = a;
        while c < norm.len() && (b[c] == b' ' || b[c] == b'\t') { c += 1; }
        if c == a { continue; }
        let Some(nl) = norm[c..].find('\n') else { continue };
        let mut q = c + nl + 1;
        let g0 = q;
        let prefix = format!("FT{}", " ".repeat(19));
        while norm[q..].starts_with(&prefix) {
            let e = line_end(&norm, q + 21);
            q = if e < norm.len() { e + 1 } else { e };
        }
        let g = &norm[g0..q];
        out.id = qual(g, ID_KEY);
        out.parent = qual(g, PARENT_KEY);
        break;
    }
    Some(out)
}

fn scan_fasta(text: &str, truncated: bool) -> Option<Head> {
    let p = line_starts(text).into_iter().find(|&p| text[p..].starts_with('>'))?;
    let hs = p + 1;
    let he = text[hs..].find(['\n', '\r']).map_or(text.len(), |i| hs + i);
    let header = js_trim(&text[hs..he]);
    let body = &text[he..];
    let next = body.find("\n>");
    let sole = next.is_none();
    let part = match next { None => body, Some(i) => &body[..i] };
    let letters: String = part.chars().filter(|c| c.is_ascii_alphabetic() || *c == '*').collect();
    let nuc = letters.bytes().take(200).all(|b| b"ACGTUNRYSWKMBDHV".contains(&b.to_ascii_uppercase()));
    let mut out = Head::base(truncated);
    out.format = "fasta".into();
    out.name = header.split(is_js_ws).next().unwrap_or("").to_string();
    out.length = if !truncated || !sole { Some(letters.len() as f64) } else { None };
    out.topology = if nuc { Some(if has_word_ci(header, "circular") { "circular" } else { "linear" }.into()) } else { None };
    out.molecule = Some(if nuc { "DNA" } else { "protein" }.into());
    out.definition = header.to_string();
    Some(out)
}

fn scan_gff_id(text: &str) -> Option<String> {
    // /^#\s*clonebio_id=(\S+)/m
    for p in line_starts(text) {
        if !text[p..].starts_with('#') { continue; }
        let a = skip_ws(text, p + 1);
        let key = format!("{ID_KEY}=");
        if !text[a..].starts_with(&key) { continue; }
        let b = a + key.len();
        let mut c = b;
        for ch in text[b..].chars() { if is_js_ws(ch) { break; } c += ch.len_utf8(); }
        if c > b { return Some(text[b..c].to_string()); }
    }
    None
}

/// Does `/^PREFIX/m` (a line that starts with `s`) match anywhere in `t`?
fn has_line_starting(t: &str, s: &str) -> bool { line_starts(t).into_iter().any(|p| t[p..].starts_with(s)) }

/// Looks at the first bytes of a file (`size` is the whole file's size, if known) and says what it is.
/// A file whose start cannot be understood gives format `unknown` and is listed by its file name only.
pub fn scan_head(bytes: &[u8], file_name: Option<&str>, size: Option<f64>) -> Head {
    let size = size.filter(|s| s.is_finite());
    let truncated = size.is_some_and(|s| (bytes.len() as f64) < s);
    let mut base = Head::base(truncated);
    // /\.([A-Za-z0-9]+)$/
    let name = file_name.unwrap_or("");
    let run = name.bytes().rev().take_while(|b| b.is_ascii_alphanumeric()).count();
    let ext = if run > 0 && name.len() > run && name.as_bytes()[name.len() - run - 1] == b'.' { name[name.len() - run..].to_ascii_lowercase() } else { String::new() };
    if matches!(ext.as_str(), "dna" | "rna" | "ftrs" | "xdna" | "xprt") { base.format = "dna".into(); return base; }
    if ext == "ab1" || ext == "scf" || ext == "ztr" { base.format = "trace".into(); return base; }
    if matches!(crate::tracefiles::kind(bytes), Some("scf" | "ztr")) { base.format = "trace".into(); return base; }
    let text = decode(bytes);
    let first_non_ws = text.trim_start_matches(is_js_ws).chars().next();
    let head = |n: usize| slice_u16(&text, n);
    let h8000 = head(8000);
    let r: Option<Head> = {
        // /^\s*LOCUS\b/m
        let locus = line_starts(&h8000).into_iter().any(|p| {
            let q = skip_ws(&h8000, p);
            h8000[q..].starts_with("LOCUS") && boundary_after_word(&h8000, q + 5)
        });
        if locus { scan_genbank(&text) }
        else if has_line_starting(&head(2000), "ID   ") && embl_family(&text) { scan_embl(&text) }
        else if first_non_ws == Some('>') { scan_fasta(&text, truncated) }
        else if has_line_starting(&head(200), "##gff-version") {
            let mut h = Head::base(false);
            h.format = "gff3".into();
            h.molecule = Some("DNA".into());
            h.id = scan_gff_id(&text);
            Some(h)
        } else { None }
    };
    match r {
        Some(mut r) => { r.truncated = truncated; r }
        None => base,
    }
}

/// `/^(FH|FT|SQ|DE|AC)\b/m`
fn embl_family(t: &str) -> bool {
    line_starts(t).into_iter().any(|p| ["FH", "FT", "SQ", "DE", "AC"].iter().any(|k| t[p..].starts_with(k) && boundary_after_word(t, p + 2)))
}
