//! Putting an identifier into a file that is otherwise unchanged, by adding or replacing only the lines it needs.
//! Port of `main:app/js/core/idpatch.js`.
//!
//! Every other byte of the file (byte-order mark, encoding, line ends, header layout, unknown blocks) stays exactly as it was.
//!
//! GenBank and DDBJ: qualifier lines at the end of the first source feature (the feature is made, spanning the whole sequence,
//! when there is none). EMBL: the same on the FT source feature. GFF3: a `# clonebio_id=` comment line after the version line,
//! and the same name as an attribute on the region line. An identifier that is already there with the same value changes
//! nothing (the same bytes come back).
//!
//! [`patch_record_text`] gives `None` when the file cannot be patched safely (several records, no feature table, a quoted
//! value over several lines in the way, text that the file's own encoding could not hold); the caller then writes the whole
//! file with the ordinary writer.
//!
//! The file is read as the JS reads it: one character per byte (a "binary string"), with the patterns of the JS regular
//! expressions written out by hand.

const ID_KEY: &str = "clonebio_id";
const PARENT_KEY: &str = "clonebio_parent";
const HISTORY_KEY: &str = "clonebio_history";

/// A line to add to the record of what was done.
#[derive(Debug, Clone)]
pub struct HistoryLine { pub at: String, pub label: String }

/// What to put in the file: the identifier, the identifier of the sequence this one was copied from, and history lines.
#[derive(Debug, Clone, Default)]
pub struct Want { pub id: String, pub parent: Option<String>, pub history: Vec<HistoryLine> }

// ── small pattern helpers on bytes ──

/// JS `\s` for one byte of a binary string.
fn ws(b: u8) -> bool { matches!(b, 9..=13 | 32 | 0xa0) }
fn word(b: u8) -> bool { b.is_ascii_alphanumeric() || b == b'_' }
fn starts(s: &[u8], at: usize, lit: &str) -> bool { s.len() >= at + lit.len() && &s[at..at + lit.len()] == lit.as_bytes() }
/// literal at `at`, then a word boundary (the literal ends in a word character)
fn starts_b(s: &[u8], at: usize, lit: &str) -> bool { starts(s, at, lit) && !s.get(at + lit.len()).is_some_and(|&b| word(b)) }
/// A binary-string byte as the character the JS sees.
fn latin1(b: &[u8]) -> String { b.iter().map(|&c| c as char).collect() }
fn spaces(n: usize) -> String { " ".repeat(n) }

/// The line that starts at `pos`: `s` start, `e` end of its text, `n` start of the next line, and its terminator.
#[derive(Debug, Clone, Copy)]
struct Line { s: usize, e: usize, n: usize, eol: &'static str }

fn line_at(s: &[u8], pos: usize) -> Option<Line> {
    if pos >= s.len() { return None }
    match s[pos..].iter().position(|&b| b == b'\r' || b == b'\n') {
        Some(i) => {
            let e = pos + i;
            let (eol, len) = if s[e] == b'\r' && s.get(e + 1) == Some(&b'\n') { ("\r\n", 2) } else if s[e] == b'\n' { ("\n", 1) } else { ("\r", 1) };
            Some(Line { s: pos, e, n: e + len, eol })
        }
        None => Some(Line { s: pos, e: s.len(), n: s.len(), eol: "" }),
    }
}

/// Starts of lines, for a JS `^` in multiline mode.
fn line_starts(s: &[u8]) -> Vec<usize> {
    let mut v = vec![0];
    for (i, &b) in s.iter().enumerate() { if b == b'\n' || b == b'\r' { v.push(i + 1) } }
    v
}

fn count_starting(s: &[u8], pat: &dyn Fn(&[u8], usize) -> bool) -> usize { line_starts(s).into_iter().filter(|&p| pat(s, p)).count() }

fn is_ascii_text(t: &str) -> bool { t.is_ascii() }

/// The value of a qualifier that sits on one line as `/name="text"`, or `None` when it does not (an escaped quote, a value over several lines).
fn oneline_value<'a>(text: &'a [u8], key: &str) -> Option<&'a [u8]> {
    // text.replace(/^(?:FT)?\s+/, '')
    let mut i = 0;
    if starts(text, 0, "FT") && text.get(2).is_some_and(|&b| ws(b)) { i = 2 }
    if text.get(i).is_some_and(|&b| ws(b)) { while text.get(i).is_some_and(|&b| ws(b)) { i += 1 } } else { i = 0 }
    let lead = format!("/{key}=\"");
    if !starts(text, i, &lead) { return None }
    let v0 = i + lead.len();
    let close = text[v0..].iter().position(|&b| b == b'"')? + v0;
    if !text[close + 1..].iter().all(|&b| ws(b)) { return None }
    Some(&text[v0..close])
}

/// Qualifier text split into lines of at most 80 columns, broken at spaces.
fn qualifier_lines(key: &str, value: &str, indent: &str) -> Vec<String> {
    let mut cleaned = String::new();
    let mut prev_break = false;
    for c in value.replace('"', "\"\"").chars() {
        if c == '\r' || c == '\n' { if !prev_break { cleaned.push(' ') } prev_break = true } else { cleaned.push(c); prev_break = false }
    }
    let text = format!("/{key}=\"{cleaned}\"");
    let room = 80usize.saturating_sub(indent.encode_utf16().count());
    let mut rest: Vec<u16> = text.encode_utf16().collect();
    let mut out = Vec::new();
    while rest.len() > room {
        let from = room.min(rest.len() - 1);
        let mut cut = rest[..=from].iter().rposition(|&c| c == 32).map_or(-1, |p| p as i64);
        if cut <= 0 { cut = room as i64 }
        let cut = cut as usize;
        out.push(String::from_utf16_lossy(&rest[..cut]));
        rest = rest[cut..].to_vec();
        if rest.first() == Some(&32) { rest.remove(0); }
    }
    out.push(String::from_utf16_lossy(&rest));
    out.into_iter().map(|l| format!("{indent}{l}")).collect()
}

#[derive(Debug, Clone)]
struct Edit { at: usize, to: usize, text: String }

/// `/^LOCUS\s+\S+\s+(\d+)\s+(?:bp|aa)\b/`
fn gb_length(t: &[u8]) -> Option<f64> {
    if !starts(t, 0, "LOCUS") { return None }
    let mut i = 5;
    let skip_ws = |i: &mut usize| { let st = *i; while t.get(*i).is_some_and(|&b| ws(b)) { *i += 1 } *i > st };
    if !skip_ws(&mut i) { return None }
    let st = i;
    while t.get(i).is_some_and(|&b| !ws(b)) { i += 1 }
    if i == st || !skip_ws(&mut i) { return None }
    let d0 = i;
    while t.get(i).is_some_and(|b| b.is_ascii_digit()) { i += 1 }
    if i == d0 { return None }
    let digits = &t[d0..i];
    if !skip_ws(&mut i) { return None }
    if (starts(t, i, "bp") || starts(t, i, "aa")) && !t.get(i + 2).is_some_and(|&b| word(b)) { latin1(digits).parse().ok() } else { None }
}

/// `/^ID\s.*?(\d+)\s+BP\b/`
fn embl_length(t: &[u8]) -> Option<f64> {
    if !(starts(t, 0, "ID") && t.get(2).is_some_and(|&b| ws(b))) { return None }
    let mut k = 3;
    while k < t.len() {
        if t[k].is_ascii_digit() {
            let mut m = k;
            while t.get(m).is_some_and(|b| b.is_ascii_digit()) { m += 1 }
            let mut j = m;
            while t.get(j).is_some_and(|&b| ws(b)) { j += 1 }
            if j > m && starts_b(t, j, "BP") { return latin1(&t[k..m]).parse().ok() }
            k = m;
        } else { k += 1 }
    }
    None
}

fn find_sub(h: &[u8], n: &[u8]) -> Option<usize> { if n.is_empty() { return Some(0) } h.windows(n.len()).position(|w| w == n) }

// ── GenBank / DDBJ and EMBL: the feature table ──

/// kind gb: feature lines start with five spaces, qualifier lines with 21; embl: `FT   ` and `FT` + 19 spaces.
fn patch_table(s: &[u8], gb: bool, want: &Want) -> Option<(Vec<Edit>, String)> {
    let is_feature_start = |t: &[u8]| if gb { starts(t, 0, "     ") && t.get(5).is_some_and(|&b| !ws(b)) } else { starts(t, 0, "FT   ") && t.get(5).is_some_and(|&b| !ws(b)) };
    let is_qual = |t: &[u8]| if gb { starts(t, 0, &spaces(21)) && t.get(21).is_some_and(|&b| !ws(b)) } else { starts(t, 0, &format!("FT{}", spaces(19))) && t.get(21).is_some_and(|&b| !ws(b)) };
    let lead = if gb { spaces(21) } else { format!("FT{}", spaces(19)) };
    let source_lead = if gb { "     source          " } else { "FT   source          " };
    // find the table
    let mut pos = 0;
    let mut table_start: i64 = -1;
    let mut table_first: Option<Line> = None;
    let mut length: Option<f64> = None;
    let mut last_fh: Option<Line> = None;
    let mut eol = "\n".to_string();
    while let Some(line) = line_at(s, pos) {
        let text = &s[line.s..line.e];
        if !line.eol.is_empty() && eol == "\n" && pos == 0 { eol = line.eol.to_string() }
        if length.is_none() { length = if gb { gb_length(text) } else { embl_length(text) } }
        if if gb { starts_b(text, 0, "FEATURES") } else { starts(text, 0, "FT   ") && text.get(5).is_some_and(|&b| !ws(b)) } { table_start = line.s as i64; table_first = Some(line); break }
        if !gb && starts_b(text, 0, "FH") { last_fh = Some(line) }
        if if gb { starts_b(text, 0, "ORIGIN") } else { starts_b(text, 0, "SQ") } { break }
        pos = line.n;
    }
    // an EMBL record with a feature table header but no features: the new source goes right after the header lines
    let empty_table = table_start < 0 && !gb && last_fh.is_some();
    if table_start < 0 && !empty_table { return None }
    // the first source feature, and the lines that belong to it
    let (mut src, mut last): (Option<Line>, Option<Line>) = (None, None);
    let mut cur = if empty_table { None } else if gb { line_at(s, table_first.unwrap().n) } else { table_first };
    let mut quals: Vec<(Line, bool)> = Vec::new();
    while let Some(c) = cur {
        let text = &s[c.s..c.e];
        if if gb { !starts(text, 0, " ") && !text.is_empty() } else { !starts(text, 0, "FT") } { break }
        if is_feature_start(text) {
            if src.is_some() { break }
            let is_source = if gb { starts(text, 0, "     source") && text.get(11).is_none_or(|&b| ws(b)) } else { starts(text, 0, "FT   source") && text.get(11).is_none_or(|&b| ws(b)) };
            if is_source { src = Some(c); last = Some(c) }
        } else if src.is_some() && is_qual(text) { last = Some(c); quals.push((c, false)) }
        cur = line_at(s, c.n);
    }
    let mut edits: Vec<Edit> = Vec::new();
    let mut want_lines: Vec<String> = Vec::new();
    let qual_prefix = if gb { spaces(21) } else { format!("FT{}", spaces(19)) };
    let handle = |key: &str, value: &str, quals: &mut Vec<(Line, bool)>, edits: &mut Vec<Edit>, want_lines: &mut Vec<String>| {
        if value.is_empty() { return }
        let (mut have, mut open_value) = (None, false);
        let prefix = format!("{qual_prefix}/{key}=");
        for (qi, (q, _)) in quals.iter().enumerate() {
            let text = &s[q.s..q.e];
            if !starts(text, 0, &prefix) { continue }
            have = Some(qi);
            match oneline_value(text, key) {
                None => open_value = true,
                Some(v) => if latin1(v).to_lowercase() == value.to_lowercase() { return },   // already there
            }
        }
        if let Some(qi) = have {
            if open_value { quals[qi].1 = true; return }
            let lines = qualifier_lines(key, value, &lead);
            edits.push(Edit { at: quals[qi].0.s, to: quals[qi].0.e, text: lines[0].clone() });
            if lines.len() != 1 { quals[qi].1 = true }
            return;
        }
        want_lines.extend(qualifier_lines(key, value, &lead));
    };
    handle(ID_KEY, &want.id, &mut quals, &mut edits, &mut want_lines);
    handle(PARENT_KEY, want.parent.as_deref().unwrap_or(""), &mut quals, &mut edits, &mut want_lines);
    if quals.iter().any(|q| q.1) { return None }
    for h in &want.history { want_lines.extend(qualifier_lines(HISTORY_KEY, &format!("{}|{}", h.at, h.label), &lead)) }
    if edits.is_empty() && want_lines.is_empty() { return Some((edits, eol)) }
    if src.is_some() {
        if !want_lines.is_empty() {
            let last = last.unwrap();
            let need_eol = last.eol.is_empty();
            edits.push(Edit { at: last.n, to: last.n, text: format!("{}{}{}", if need_eol { eol.as_str() } else { "" }, want_lines.join(&eol), if need_eol { "" } else { eol.as_str() }) });
        }
    } else {
        // no source feature: one is made for the whole sequence, at the top of the table
        let length = length?;
        let where_ = if empty_table { last_fh.unwrap().n } else if gb { table_first.unwrap().n } else { table_start as usize };
        edits.push(Edit { at: where_, to: where_, text: format!("{source_lead}1..{length}{eol}{}{eol}", want_lines.join(&eol)) });
    }
    Some((edits, eol))
}

// ── GFF3 ──

/// `^#[ \t]*KEY=(\S*)[ \t]*$` on one line: the value, when the line is such a comment.
fn gff_comment_value<'a>(t: &'a [u8], key: &str) -> Option<&'a [u8]> {
    if !starts(t, 0, "#") { return None }
    let mut i = 1;
    while t.get(i).is_some_and(|&b| b == b' ' || b == b'\t') { i += 1 }
    let lit = format!("{key}=");
    if !starts(t, i, &lit) { return None }
    let v0 = i + lit.len();
    let mut v1 = v0;
    while t.get(v1).is_some_and(|&b| !ws(b)) { v1 += 1 }
    let mut k = v1;
    while t.get(k).is_some_and(|&b| b == b' ' || b == b'\t') { k += 1 }
    if k == t.len() { Some(&t[v0..v1]) } else { None }
}

fn patch_gff(s: &[u8], want: &Want) -> Option<(Vec<Edit>, String)> {
    let v = line_at(s, 0);
    let (mut version_line, mut pos) = (None, 0);
    while let Some(line) = line_at(s, pos) {
        if starts_b(&s[line.s..line.e], 0, "##gff-version") { version_line = Some(line); break }
        if line.s > 4096 { return None }
        pos = line.n;
    }
    let version_line = version_line?;
    v?;
    if count_starting(s, &|s, p| s.get(p) == Some(&b'>')) > 1 { return None }   // several sequences
    let eol = if version_line.eol.is_empty() { "\n" } else { version_line.eol };
    let mut edits: Vec<Edit> = Vec::new();
    let comment = |edits: &mut Vec<Edit>, key: &str, value: &str, anchor: Line| -> Line {
        if value.is_empty() { return anchor }
        // an existing comment line, within the header lines only
        let (mut p, mut found): (usize, Option<(Line, &[u8])>) = (0, None);
        while let Some(l) = line_at(s, p) {
            let t = &s[l.s..l.e];
            if !starts(t, 0, "#") { break }
            if let Some(val) = gff_comment_value(t, key) { found = Some((l, val)); break }
            p = l.n;
        }
        if let Some((l, val)) = found {
            if latin1(val).to_lowercase() != value.to_lowercase() { edits.push(Edit { at: l.s, to: l.e, text: format!("# {key}={value}") }) }
            return l;
        }
        edits.push(Edit { at: anchor.n, to: anchor.n, text: format!("# {key}={value}{eol}") });
        anchor
    };
    let mut anchor = version_line;
    anchor = comment(&mut edits, ID_KEY, &want.id, anchor);
    comment(&mut edits, PARENT_KEY, want.parent.as_deref().unwrap_or(""), anchor);
    // the region line also carries the identifier as an attribute
    if !want.id.is_empty() {
        let mut p = version_line.n;
        while let Some(l) = line_at(s, p) {
            let t = &s[l.s..l.e];
            if starts(t, 0, "##FASTA") { break }
            let c: Vec<&[u8]> = t.split(|&b| b == b'\t').collect();
            if !starts(t, 0, "#") && c.len() >= 9 && c[2] == b"region" {
                let c8 = c[8];
                let key = format!("{ID_KEY}=");
                // /(^|;)clonebio_id=([^;]*)/
                let mut m: Option<(usize, usize)> = None;   // (match index, length of the (^|;) group)
                for j in 0..=c8.len() {
                    if j == 0 && starts(c8, 0, &key) { m = Some((0, 0)); break }
                    if c8.get(j) == Some(&b';') && starts(c8, j + 1, &key) { m = Some((j, 1)); break }
                }
                match m {
                    None => edits.push(Edit { at: l.e, to: l.e, text: format!("{}{ID_KEY}={}", if c8.last() == Some(&b';') { "" } else { ";" }, want.id) }),
                    Some((idx, g1)) => {
                        let v0 = idx + g1 + key.len();
                        let v1 = c8[v0..].iter().position(|&b| b == b';').map_or(c8.len(), |i| v0 + i);
                        if latin1(&c8[v0..v1]).to_lowercase() != want.id.to_lowercase() {
                            let at = l.s + find_sub(t, c8).unwrap_or(0) + idx + g1;
                            edits.push(Edit { at, to: at + ID_KEY.len() + 1 + (v1 - v0), text: format!("{ID_KEY}={}", want.id) });
                        }
                    }
                }
                break;
            }
            p = l.n;
        }
    }
    Some((edits, eol.to_string()))
}

/// Puts the identifier (and parent, and history lines) into the file's bytes, changing nothing else. `None` when the file
/// cannot be patched safely.
pub fn patch_record_text(bytes: &[u8], want: &Want) -> Option<Vec<u8>> {
    if want.id.is_empty() { return None }
    // text that the file's own encoding might not hold stays out of a patch: it is written by the ordinary writer instead
    if want.history.iter().any(|h| !is_ascii_text(&h.at) || !is_ascii_text(&h.label)) && std::str::from_utf8(bytes).is_err() { return None }
    // a byte-order mark is skipped for the search and left exactly where it is
    let off = if bytes.len() >= 3 && bytes[..3] == [0xEF, 0xBB, 0xBF] { 3 } else { 0 };
    let s = &bytes[off..];
    let head = &s[..s.len().min(4096)];
    let at_locus = |s: &[u8], p: usize| starts_b(s, p, "LOCUS");
    let r = if line_starts(head).into_iter().any(|p| { let mut q = p; while head.get(q).is_some_and(|&b| ws(b)) { q += 1 } at_locus(head, q) }) {
        if count_starting(s, &at_locus) != 1 { return None }
        patch_table(s, true, want)
    } else if line_starts(head).into_iter().any(|p| starts(head, p, "ID   ") && head.get(p + 5).is_some_and(|&b| !ws(b))) {
        if count_starting(s, &|s, p| starts(s, p, "ID   ") && s.get(p + 5).is_some_and(|&b| !ws(b))) != 1 { return None }
        patch_table(s, false, want)
    } else if line_starts(head).into_iter().any(|p| {
        if !starts(head, p, "##gff-version") { return false }
        let mut q = p + 13;
        let st = q;
        while head.get(q).is_some_and(|&b| ws(b)) { q += 1 }
        q > st && head.get(q) == Some(&b'3')
    }) { patch_gff(s, want) } else { None };
    let (edits, _eol) = r?;
    if edits.is_empty() { return Some(bytes.to_vec()) }
    // the pieces of the file between the edits are copied as they are
    let mut edits = edits;
    edits.sort_by_key(|e| e.at);
    let sub = |a: usize, b: usize| -> &[u8] { let (a, b) = (a.min(bytes.len()), b.min(bytes.len())); if a >= b { &[] } else { &bytes[a..b] } };
    let mut out = Vec::with_capacity(bytes.len() + 128);
    let mut from = 0;
    for e in &edits {
        out.extend_from_slice(sub(from, e.at + off));
        out.extend_from_slice(e.text.as_bytes());
        from = e.to + off;
    }
    out.extend_from_slice(sub(from, bytes.len()));
    Some(out)
}
