//! Bringing a protein in by accession from the public protein database. Port of `main:app/js/core/protein-import.js`.
//!
//! This file holds only the parts that need no network: checking an accession, describing the request, and reading the records that
//! come back or that a person pastes. The network call itself lives in the app shell and runs only when the person asks.
//! The record's source is kept: it is written into the document's comment, so it travels in the GenPept file the person saves.
//! Formats read: GenPept (GenBank layout for proteins), FASTA, and the keyed text layout (ID, AC, DE, OS, SQ lines).
//!
//! GenPept and FASTA records are read by `formats::parse`; [`parse_record`] works on the document it returns, held as JSON. The keyed text layout is read here.

use crate::protein::js;
use serde::Serialize;
use serde_json::{json, Map, Value};

pub const HOST: &str = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi";

/// The answer of [`check_accession`]: `ok` with the cleaned accession and its kind, or not ok with a message.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Accession {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accession: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `(\.\d+)?$` on what is left of the text.
fn version_ok(rest: &[u8]) -> bool { rest.is_empty() || (rest[0] == b'.' && rest.len() > 1 && rest[1..].iter().all(|b| b.is_ascii_digit())) }

fn digits_run(b: &[u8]) -> usize { b.iter().take_while(|c| c.is_ascii_digit()).count() }

/// `^(NP|XP|YP|WP|AP)_\d{6,9}(\.\d+)?$`
fn is_refseq(b: &[u8]) -> bool {
    if b.len() < 3 || b[2] != b'_' || !matches!(&b[..2], b"NP" | b"XP" | b"YP" | b"WP" | b"AP") { return false }
    let d = digits_run(&b[3..]);
    (6..=9).contains(&d) && version_ok(&b[3 + d..])
}
/// `^[A-Z]{3}\d{5,7}(\.\d+)?$`
fn is_genbank(b: &[u8]) -> bool {
    if b.len() < 3 || !b[..3].iter().all(|c| c.is_ascii_uppercase()) { return false }
    let d = digits_run(&b[3..]);
    (5..=7).contains(&d) && version_ok(&b[3 + d..])
}
/// `^([OPQ][0-9][A-Z0-9]{3}[0-9]|[A-NR-Z][0-9]([A-Z][A-Z0-9]{2}[0-9]){1,2})(\.\d+)?$`
fn is_uniprot(b: &[u8]) -> bool {
    let an = |c: &u8| c.is_ascii_uppercase() || c.is_ascii_digit();
    if b.len() < 6 || !b[1].is_ascii_digit() { return false }
    if matches!(b[0], b'O'..=b'Q') && b[2..5].iter().all(an) && b[5].is_ascii_digit() && version_ok(&b[6..]) { return true }
    if b[0].is_ascii_uppercase() && !matches!(b[0], b'O'..=b'Q') {
        let group = |g: &[u8]| g.len() == 4 && g[0].is_ascii_uppercase() && g[1..3].iter().all(an) && g[3].is_ascii_digit();
        if b.len() >= 10 && group(&b[2..6]) && group(&b[6..10]) && version_ok(&b[10..]) { return true }
        if group(&b[2..6]) && version_ok(&b[6..]) { return true }
    }
    false
}

/// Checks that text looks like a protein accession (RefSeq protein, GenBank protein, or the two-letter-keyed kind).
pub fn check_accession(text: &str) -> Accession {
    let a = js::trim(text).to_uppercase();
    let bad = |e: &str| Accession { ok: false, accession: None, kind: None, error: Some(e.to_string()) };
    if a.is_empty() { return bad("Type an accession, for example NP_000509.1.") }
    if a.chars().any(js::is_space) { return bad("An accession has no spaces. Enter one accession.") }
    let b = a.as_bytes();
    let kind = if is_refseq(b) { Some("RefSeq protein") } else if is_genbank(b) { Some("GenBank protein") } else if is_uniprot(b) { Some("Two-letter-keyed accession") } else { None };
    match kind {
        Some(k) => Accession { ok: true, accession: Some(a), kind: Some(k), error: None },
        None => bad("That does not look like a protein accession (for example NP_000509.1, AAA12345.1 or P68871)."),
    }
}

/// What would be sent: one accession and the tool name, nothing else.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RequestParams { pub db: &'static str, pub id: String, pub rettype: &'static str, pub retmode: &'static str, pub tool: &'static str }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Request { pub host: &'static str, pub params: RequestParams, pub url: String }

/// Describes the request for an accession (an error with the same message as [`check_accession`] when it is not one).
pub fn build_request(accession: &str) -> Result<Request, String> {
    let c = check_accession(accession);
    if !c.ok { return Err(c.error.unwrap_or_default()) }
    let id = c.accession.unwrap();
    let params = RequestParams { db: "protein", id, rettype: "gp", retmode: "text", tool: "CloneBio" };
    // encodeURIComponent: an accession holds only letters, digits, underscore and dot, which it leaves alone
    let url = format!("{HOST}?db={}&id={}&rettype={}&retmode={}&tool={}", params.db, params.id, params.rettype, params.retmode, params.tool);
    Ok(Request { host: HOST, params, url })
}

fn is_line_terminator(c: char) -> bool { matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') }

/// `text.split(/\r?\n/)`.
fn split_lines(text: &str) -> Vec<&str> {
    let parts: Vec<&str> = text.split('\n').collect();
    let n = parts.len();
    parts.into_iter().enumerate().map(|(i, p)| if i + 1 < n { p.strip_suffix('\r').unwrap_or(p) } else { p }).collect()
}

/// `/^ID {3}(\S+)\s+(.*?);?\s*(\d+) AA\.?/` on one line: the name and the declared length (as digits).
fn match_id_line(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("ID   ")?;
    let c: Vec<char> = rest.chars().collect();
    if c.is_empty() || js::is_space(c[0]) { return None }
    let mut i = 0;
    while i < c.len() && !js::is_space(c[i]) { i += 1 }
    let name: String = c[..i].iter().collect();
    let mut p0 = i;
    while p0 < c.len() && js::is_space(c[p0]) { p0 += 1 }
    if p0 == i { return None }
    // the lazy (.*?) grows one character at a time; at each place the rest `;?\s*(\d+) AA` is tried
    let mut q = p0;
    loop {
        let mut r = q;
        if r < c.len() && c[r] == ';' { r += 1 }
        while r < c.len() && js::is_space(c[r]) { r += 1 }
        let d0 = r;
        while r < c.len() && c[r].is_ascii_digit() { r += 1 }
        if r > d0 && c[r..].starts_with(&[' ', 'A', 'A']) { return Some((name, c[d0..r].iter().collect())) }
        if q >= c.len() || is_line_terminator(c[q]) { return None }
        q += 1;
    }
}

/// The first `(?:RecName|AltName|SubName):\s*Full=([^;{]+)` in a line, trimmed.
fn find_full_name(line: &str) -> Option<String> {
    // every character position (a byte position inside a multi-byte character cannot be sliced at)
    for (s, _) in line.char_indices() {
        let t = &line[s..];
        if !(t.starts_with("RecName") || t.starts_with("AltName") || t.starts_with("SubName")) { continue }
        let Some(after) = t[7..].strip_prefix(':') else { continue };
        let after = after.trim_start_matches(js::is_space);
        let Some(cap) = after.strip_prefix("Full=") else { continue };
        let end = cap.find([';', '{']).unwrap_or(cap.len());
        if end == 0 { continue }
        return Some(js::trim(&cap[..end]).to_string());
    }
    None
}

struct Keyed { name: String, accession: String, description: String, organism: String, declared: f64, seq: String }

/// Keyed text layout: ID line (name, status, length), AC line (accessions), DE lines (names), OS (organism), SQ then the sequence
/// lines until `//`.
fn parse_keyed(text: &str) -> Option<Keyed> {
    let lines = split_lines(text);
    let first_id = lines.iter().find(|l| l.starts_with("ID   ")).copied().unwrap_or("");
    let (name, declared) = match_id_line(first_id)?;
    let ac: Vec<String> = lines.iter().filter(|l| l.starts_with("AC   ")).map(|l| &l[5..]).collect::<Vec<_>>().join(" ")
        .split(|c: char| c == ';' || js::is_space(c)).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect();
    let full = lines.iter().filter(|l| l.starts_with("DE   ")).find_map(|l| find_full_name(&l[5..])).unwrap_or_default();
    let os_joined = lines.iter().filter(|l| l.starts_with("OS   ")).map(|l| js::trim(&l[5..]).to_string()).collect::<Vec<_>>().join(" ");
    let os = os_joined.strip_suffix('.').unwrap_or(&os_joined).to_string();
    let sq = lines.iter().position(|l| l.starts_with("SQ   "))?;
    let mut seq = String::new();
    for l in &lines[sq + 1..] {
        if l.starts_with("//") { break }
        seq.extend(l.chars().filter(|c| c.is_ascii_alphabetic()));
    }
    Some(Keyed {
        name, accession: ac.first().cloned().unwrap_or_default(), description: full, organism: os,
        declared: declared.parse::<f64>().unwrap_or(f64::NAN), seq: seq.to_uppercase(),
    })
}

/// `s.slice(0, n)` for the checks that look only at the start of a record.
fn head(s: &str, n: usize) -> String { js::prefix16(s, n) }

/// `/^\s*(Error|ERROR)\b/i`
fn starts_with_error(h: &str) -> bool {
    let t = h.trim_start_matches(js::is_space);
    let b = t.as_bytes();
    b.len() >= 5 && b[..5].eq_ignore_ascii_case(b"error") && !b.get(5).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// `/^\s*(LOCUS|>|ID {3})/m`: some line starts (after white space) with one of these.
fn has_record_start(h: &str) -> bool {
    let c: Vec<char> = h.chars().collect();
    (0..=c.len()).filter(|&p| p == 0 || is_line_terminator(c[p - 1])).any(|p| {
        let mut q = p;
        while q < c.len() && js::is_space(c[q]) { q += 1 }
        let rest: String = c[q..].iter().take(5).collect();
        rest.starts_with("LOCUS") || rest.starts_with('>') || rest.starts_with("ID   ")
    })
}

/// `/^ID {3}\S+.*\d+ AA\./m` on the start of the record.
fn looks_keyed(h: &str) -> bool {
    h.split(is_line_terminator).any(|line| {
        let Some(rest) = line.strip_prefix("ID   ") else { return false };
        let c: Vec<char> = rest.chars().collect();
        if c.is_empty() || js::is_space(c[0]) { return false }
        (2..c.len()).any(|j| c[j - 1].is_ascii_digit() && c[j..].starts_with(&[' ', 'A', 'A', '.']))
    })
}

/// What `formats::parse` gives back for a file: its format name, the documents (as JSON) and any warnings (the reader gives none
/// of its own; they live in each document's `meta`).
#[derive(Debug, Clone, Default)]
pub struct ParsedFile { pub format: String, pub docs: Vec<Value>, pub warnings: Vec<Value> }

/// Reads GenPept and FASTA records with `formats::parse`: file name and bytes in, the parsed file or the error message out.
fn parse_file(file_name: &str, bytes: &[u8]) -> Result<ParsedFile, String> {
    let p = crate::formats::parse(file_name, bytes, None)?;
    let docs = p.docs.iter().map(|d| serde_json::to_value(d).map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
    Ok(ParsedFile { format: p.format, docs, warnings: vec![] })
}

/// Facts about where a record came from. `via` is `efetch` or `pasted`; `retrieved` is `YYYY-MM-DD`.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RecordCtx {
    pub accession: Option<String>,
    pub retrieved: Option<String>,
    pub via: Option<String>,
    pub file_name: Option<String>,
}

/// Where the record came from, as kept with the document.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Source {
    pub db: String,
    pub accession: String,
    pub format: String,
    pub via: String,
    pub retrieved: String,
    pub organism: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParsedRecord { pub doc: Value, pub source: Source, pub warnings: Vec<String> }

/// JavaScript's truthiness of a JSON value.
fn truthy(v: &Value) -> bool {
    match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()), Value::String(s) => !s.is_empty(), _ => true }
}
/// `String(value)`.
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(), Value::Bool(b) => b.to_string(), Value::Number(n) => js::num(n.as_f64().unwrap_or(f64::NAN)), Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_string(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}
/// `String(x).split(/\s+/)[0]`.
fn first_word(s: &str) -> String { s.split(js::is_space).next().unwrap_or("").to_string() }

fn day_of(s: &str) -> String {
    let b: Vec<char> = s.chars().take(10).collect();
    let ok = b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == '-' } else { c.is_ascii_digit() });
    if ok { b.iter().collect() } else { String::new() }
}

/// Reads a record (GenPept, FASTA or the keyed text layout) into a document, with a note of where it came from in the document's
/// comment. Fails with the message the JavaScript gives for an empty record, a web page, a "not found" answer, a nucleotide record or a
/// record with no sequence.
pub fn parse_record(text: &str, ctx: &RecordCtx) -> Result<ParsedRecord, String> {
    let mut warnings: Vec<String> = Vec::new();
    let s = text;
    if js::trim(s).is_empty() { return Err("The record is empty.".into()) }
    let h200 = head(s, 200).to_ascii_lowercase();
    if h200.contains("<?xml") || h200.contains("<html") || h200.contains("<!doctype") { return Err("The server sent a web page or XML instead of a sequence record.".into()) }
    let h300 = head(s, 300);
    let low = h300.to_ascii_lowercase();
    if (starts_with_error(&h300) || low.contains("cannot process id list") || low.contains("nothing has been found")) && !has_record_start(&h300) {
        return Err("The database did not find that record.".into());
    }
    let mut accession = ctx.accession.clone().unwrap_or_default();
    let (mut doc, format, organism, description): (Value, String, String, String);
    if looks_keyed(&head(s, 2000)) {
        let u = match parse_keyed(s) { Some(u) if !u.seq.is_empty() => u, _ => return Err("This keyed-line-style record has no sequence.".into()) };
        let n = js::len16(&u.seq) as f64;
        if u.declared != 0.0 && !u.declared.is_nan() && u.declared != n { warnings.push(format!("The record says {} residues but {} were read.", js::num(u.declared), js::num(n))) }
        doc = json!({ "name": u.name, "molecule": "protein", "seq": u.seq, "circular": false, "features": [], "primers": [], "meta": {} });
        format = "keyed text".into();
        if accession.is_empty() { accession = u.accession }
        organism = u.organism;
        description = u.description;
    } else {
        let file_name = match ctx.file_name.as_deref() { Some(f) if !f.is_empty() => f, _ => "record.txt" };
        let r = parse_file(file_name, s.as_bytes())?;
        if r.docs.is_empty() { return Err("No sequence was found in this record.".into()) }
        if r.docs.len() > 1 { warnings.push(format!("The record holds {} sequences; the first was used.", r.docs.len())) }
        doc = r.docs[0].clone();
        if doc["molecule"].as_str() != Some("protein") { return Err("This record is a nucleotide sequence, not a protein.".into()) }
        format = match r.format.as_str() { "genbank" => "GenPept".to_string(), "fasta" => "FASTA".to_string(), f => f.to_string() };
        let m = doc.get("meta").cloned().unwrap_or(Value::Null);
        if accession.is_empty() {
            let from = |k: &str| -> String { match m.get(k) { Some(v) if truthy(v) => first_word(&js_string(v)), _ => String::new() } };
            let a = from("accession");
            accession = if !a.is_empty() { a } else { from("version") };
        }
        organism = match m.get("organism") {
            Some(o) if truthy(o) => match o.get("name") { Some(n) if truthy(n) => js_string(n), _ => if let Value::String(t) = o { t.clone() } else { String::new() } },
            _ => String::new(),
        };
        description = String::new();
        for w in &r.warnings {
            warnings.push(match w { Value::String(t) => t.clone(), _ => match w.get("message") { Some(m) if truthy(m) => js_string(m), _ => js_string(w) } });
        }
    }
    let via = ctx.via.clone().unwrap_or_default();
    let via_out = if via.is_empty() { "pasted".to_string() } else { via.clone() };
    let source = Source {
        db: if via == "pasted" { "pasted text".into() } else { "NCBI Protein".into() }, accession: accession.clone(), format: format.clone(), via: via_out,
        retrieved: day_of(ctx.retrieved.as_deref().unwrap_or("")), organism, description,
    };
    let mut line = format!("Imported by CloneBio{}", if via == "efetch" { " from NCBI Protein" } else { " from pasted text" });
    if !accession.is_empty() { line.push_str(&format!(", accession {accession}")) }
    if !source.retrieved.is_empty() { line.push_str(&format!(", retrieved {}", source.retrieved)) }
    line.push_str(&format!(" ({format})."));
    if via == "efetch" { line.push_str(&format!(" Source: {HOST}?db=protein&id={accession}")) }
    // doc.meta = Object.assign({}, doc.meta, { comment: [doc.meta && doc.meta.comment, line].filter(Boolean).join('\n') })
    let mut meta: Map<String, Value> = match doc.get("meta") { Some(Value::Object(o)) => o.clone(), _ => Map::new() };
    let old = meta.get("comment").filter(|v| truthy(v)).map(js_string);
    let comment = [old, Some(line)].into_iter().flatten().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    meta.insert("comment".into(), Value::String(comment));
    doc["meta"] = Value::Object(meta);
    let unnamed = match doc.get("name") { None | Some(Value::Null) => true, Some(Value::String(n)) => n.is_empty() || n == "Untitled", Some(v) => !truthy(v) };
    if !accession.is_empty() && unnamed { doc["name"] = Value::String(accession.clone()) }
    Ok(ParsedRecord { doc, source, warnings })
}

#[cfg(test)]
mod multibyte_tests {
    use super::*;
    /// A line with multi-byte characters in front of the name used to panic (a slice inside a character).
    #[test]
    fn full_name_after_multibyte_text() {
        assert_eq!(find_full_name("DE  \u{fffd}\u{fffd}x RecName: Full=Insulin;").as_deref(), Some("Insulin"));
        assert_eq!(find_full_name("\u{fffd}RecName").as_deref(), None);
    }
}
