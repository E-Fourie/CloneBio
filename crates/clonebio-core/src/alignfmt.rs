//! Alignment files: Clustal (`.aln`), Stockholm (`.sto`, `.sth`) and PHYLIP (`.phy`), read and written.
//!
//! Layouts follow what the files themselves show (the Biopython test samples named in `tests/fixtures/alignments/SOURCES.md`) and
//! what Biopython 1.89 reads and writes (the oracle in `scripts/fixtures/alignments_check.py`); pStash's `parseClustal` (MIT, see
//! NOTICE.md) was the starting point for the Clustal reader. MEGA is not here: its layout could not be checked against a source
//! that could be reached.
//!
//! * Clustal: a first line starting `CLUSTAL`; then blocks of `name  residues [count]` lines, each block followed by an optional
//!   consensus line that starts with a blank. A name's pieces are joined in the order the blocks come.
//! * Stockholm: `# STOCKHOLM 1.0`, then `name residues` lines (interleaved blocks are joined by name), `#=GF/GS/GR/GC` annotation
//!   lines (read past, not kept), and `//` ending the alignment. A file may hold several alignments; the first is read.
//! * PHYLIP: a header `ntax nchar`, then names and residues, sequential or interleaved, with the name in the first ten columns
//!   (strict) or ended by white space (relaxed). Which of the four layouts a file is in is settled by trying each and keeping the
//!   one under which every sequence is exactly `nchar` long.
//!
//! In every layout a `.` or `~` gap is turned into `-`.

use crate::formats::{parse_fasta, Doc};
use serde_json::Value;

/// An alignment: one gapped row per sequence.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Alignment { pub names: Vec<String>, pub rows: Vec<String> }

impl Alignment {
    pub fn width(&self) -> usize { self.rows.first().map_or(0, |r| r.chars().count()) }
    pub fn is_flush(&self) -> bool { let w = self.width(); self.rows.iter().all(|r| r.chars().count() == w) }
}

pub const FORMATS: &[(&str, &str, &[&str])] = &[
    ("clustal", "Clustal alignment", &["aln", "clustal"]),
    ("stockholm", "Stockholm alignment", &["sto", "sth", "stockholm"]),
    ("phylip", "PHYLIP alignment (names cut to 10 letters)", &["phy", "phylip"]),
    ("phylip-relaxed", "PHYLIP alignment (relaxed names)", &["phyr"]),
];

fn is_residue(c: char) -> bool { c.is_ascii_alphabetic() || matches!(c, '-' | '.' | '*' | '~' | '?') }
fn norm_gap(c: char) -> char { if matches!(c, '.' | '~') { '-' } else { c.to_ascii_uppercase() } }
fn clean(chunk: &str) -> String { chunk.chars().filter(|c| !c.is_whitespace()).map(norm_gap).collect() }

/// Names that never repeat and hold no white space: what every alignment format needs.
fn unique_names(names: &[String], width: Option<usize>) -> (Vec<String>, bool) {
    let mut out: Vec<String> = vec![];
    let mut changed = false;
    for n in names {
        let mut b: String = n.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect();
        if b.is_empty() { b = "seq".into() }
        if let Some(w) = width { if b.chars().count() > w { b = b.chars().take(w).collect(); changed = true } }
        let mut cand = b.clone();
        let mut k = 2;
        while out.contains(&cand) {
            let suffix = format!("_{k}");
            let keep = width.map_or(b.chars().count(), |w| w.saturating_sub(suffix.len()));
            cand = format!("{}{suffix}", b.chars().take(keep).collect::<String>());
            k += 1;
            changed = true;
        }
        if &cand != n { changed = true }
        out.push(cand);
    }
    (out, changed)
}

// ───────────────────────── Clustal ─────────────────────────

pub fn looks_like_clustal(text: &str) -> bool { text.trim_start().starts_with("CLUSTAL") || text.trim_start().starts_with("MUSCLE") }

pub fn read_clustal(text: &str) -> Result<Alignment, String> {
    let mut a = Alignment::default();
    let mut lines = text.lines();
    let first = lines.by_ref().find(|l| !l.trim().is_empty()).unwrap_or("");
    if !(first.starts_with("CLUSTAL") || first.starts_with("MUSCLE")) { return Err("This is not a Clustal file (it does not start with CLUSTAL).".into()) }
    for line in lines {
        if line.trim().is_empty() || line.starts_with(|c: char| c.is_whitespace()) { continue }
        let mut it = line.split_whitespace();
        let (Some(name), Some(chunk)) = (it.next(), it.next()) else { continue };
        if !chunk.chars().all(is_residue) { continue }
        let chunk = clean(chunk);
        match a.names.iter().position(|n| n == name) {
            Some(i) => a.rows[i].push_str(&chunk),
            None => { a.names.push(name.to_string()); a.rows.push(chunk) }
        }
    }
    if a.names.is_empty() { return Err("No aligned sequences were found in this Clustal file.".into()) }
    if !a.is_flush() { return Err("The rows of this Clustal file are not all the same length.".into()) }
    Ok(a)
}

pub fn write_clustal(a: &Alignment) -> Result<String, String> {
    check(a)?;
    let (names, _) = unique_names(&a.names, None);
    let w = names.iter().map(|n| n.chars().count()).max().unwrap_or(0).max(10) + 6;
    let mut out = String::from("CLUSTAL W (1.81) multiple sequence alignment\n\n");
    let rows: Vec<Vec<char>> = a.rows.iter().map(|r| r.chars().collect()).collect();
    let n = a.width();
    let mut at = 0;
    while at < n {
        out.push('\n');
        for (name, r) in names.iter().zip(&rows) {
            let chunk: String = r[at..(at + 60).min(n)].iter().collect();
            out.push_str(&format!("{name:<w$}{chunk}\n"));
        }
        at += 60;
    }
    Ok(out)
}

// ───────────────────────── Stockholm ─────────────────────────

pub fn looks_like_stockholm(text: &str) -> bool { text.trim_start().starts_with("# STOCKHOLM") }

pub fn read_stockholm(text: &str) -> Result<Alignment, String> {
    let mut a = Alignment::default();
    let mut lines = text.lines();
    let first = lines.by_ref().find(|l| !l.trim().is_empty()).unwrap_or("");
    if !first.starts_with("# STOCKHOLM") { return Err("This is not a Stockholm file (it does not start with # STOCKHOLM).".into()) }
    for line in lines {
        let t = line.trim();
        if t == "//" { break }
        if t.is_empty() || t.starts_with('#') { continue }
        let mut it = t.split_whitespace();
        let (Some(name), Some(chunk)) = (it.next(), it.next()) else { continue };
        if !chunk.chars().all(is_residue) { continue }
        let chunk = clean(chunk);
        match a.names.iter().position(|n| n == name) {
            Some(i) => a.rows[i].push_str(&chunk),
            None => { a.names.push(name.to_string()); a.rows.push(chunk) }
        }
    }
    if a.names.is_empty() { return Err("No aligned sequences were found in this Stockholm file.".into()) }
    if !a.is_flush() { return Err("The rows of this Stockholm file are not all the same length.".into()) }
    Ok(a)
}

pub fn write_stockholm(a: &Alignment) -> Result<String, String> {
    check(a)?;
    let (names, _) = unique_names(&a.names, None);
    let w = names.iter().map(|n| n.chars().count()).max().unwrap_or(0) + 1;
    let mut out = String::from("# STOCKHOLM 1.0\n");
    for (n, r) in names.iter().zip(&a.rows) { out.push_str(&format!("{n:<w$}{r}\n")) }
    out.push_str("//\n");
    Ok(out)
}

// ───────────────────────── PHYLIP ─────────────────────────

pub fn looks_like_phylip(text: &str) -> bool {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut it = first.split_whitespace();
    matches!((it.next().and_then(|x| x.parse::<usize>().ok()), it.next().and_then(|x| x.parse::<usize>().ok()), it.next()), (Some(n), Some(m), None) if n > 0 && m > 0)
}

/// The chunks of residues of a line, ignoring blanks between blocks of ten.
fn residues_only(s: &str) -> Option<String> { let c = clean(s); if c.chars().all(is_residue) { Some(c) } else { None } }

fn split_name(line: &str, strict: bool) -> Option<(String, String)> {
    if strict {
        if line.chars().count() < 10 { return None }
        let name: String = line.chars().take(10).collect();
        let rest: String = line.chars().skip(10).collect();
        Some((name.trim().to_string(), rest))
    } else {
        let t = line.trim_start();
        let i = t.find(char::is_whitespace)?;
        Some((t[..i].to_string(), t[i..].to_string()))
    }
}

fn try_phylip(lines: &[&str], ntax: usize, nchar: usize, strict: bool, interleaved: bool) -> Option<Alignment> {
    let mut a = Alignment::default();
    if interleaved {
        for l in lines.iter().take(ntax) {
            let (n, rest) = split_name(l, strict)?;
            a.names.push(n);
            a.rows.push(residues_only(&rest)?);
        }
        if a.names.len() != ntax { return None }
        let mut k = 0;
        for l in lines.iter().skip(ntax) {
            let r = residues_only(l)?;
            a.rows[k % ntax].push_str(&r);
            k += 1;
        }
        if k % ntax != 0 { return None }
    } else {
        let mut i = 0;
        for _ in 0..ntax {
            let (n, rest) = split_name(lines.get(i)?, strict)?;
            i += 1;
            let mut row = residues_only(&rest)?;
            while row.chars().count() < nchar { row.push_str(&residues_only(lines.get(i)?)?); i += 1 }
            a.names.push(n);
            a.rows.push(row);
        }
        if i != lines.len() { return None }
    }
    if a.rows.iter().all(|r| r.chars().count() == nchar) { Some(a) } else { None }
}

pub fn read_phylip(text: &str) -> Result<Alignment, String> {
    let mut all = text.lines().filter(|l| !l.trim().is_empty());
    let head = all.next().ok_or("The file is empty.")?;
    let mut it = head.split_whitespace();
    let (Some(ntax), Some(nchar)) = (it.next().and_then(|x| x.parse::<usize>().ok()), it.next().and_then(|x| x.parse::<usize>().ok())) else { return Err("This is not a PHYLIP file (its first line is not the number of sequences and the length).".into()) };
    let lines: Vec<&str> = all.collect();
    if ntax == 0 || nchar == 0 || ntax > 1_000_000 || nchar > 1_000_000_000 { return Err("The sizes in the PHYLIP header are not usable.".into()) }
    for strict in [true, false] {
        for interleaved in [true, false] {
            if let Some(a) = try_phylip(&lines, ntax, nchar, strict, interleaved) { return Ok(a) }
        }
    }
    Err(format!("The sequences of this PHYLIP file are not {ntax} sequences of {nchar} letters in a layout CloneBio reads."))
}

/// Writes PHYLIP. Strict names are cut to ten characters (and made unique); a cut is reported in the second value.
pub fn write_phylip(a: &Alignment, relaxed: bool) -> Result<(String, Vec<String>), String> {
    check(a)?;
    let (names, changed) = unique_names(&a.names, if relaxed { None } else { Some(10) });
    let mut notes = vec![];
    if changed { notes.push(if relaxed { "Some names were changed to be unique.".to_string() } else { "Names were cut to 10 letters or made unique, as strict PHYLIP needs.".to_string() }) }
    let w = if relaxed { names.iter().map(|n| n.chars().count()).max().unwrap_or(0) + 2 } else { 10 + 1 };
    let n = a.width();
    let mut out = format!(" {} {}\n", a.names.len(), n);
    let rows: Vec<Vec<char>> = a.rows.iter().map(|r| r.chars().collect()).collect();
    let mut at = 0;
    let mut first = true;
    while at < n {
        if !first { out.push('\n') }
        for (name, r) in names.iter().zip(&rows) {
            let chunk = &r[at..(at + 50).min(n)];
            let blocks: Vec<String> = chunk.chunks(10).map(|c| c.iter().collect()).collect();
            let lead = if first { format!("{name:<w$}") } else { " ".repeat(w) };
            out.push_str(&format!("{lead}{}\n", blocks.join(" ")));
        }
        first = false;
        at += 50;
    }
    Ok((out, notes))
}

fn check(a: &Alignment) -> Result<(), String> {
    if a.names.is_empty() || a.names.len() != a.rows.len() { return Err("There is nothing to write.".into()) }
    if !a.is_flush() { return Err("The sequences are not all the same length, so they are not an alignment. Align them first.".into()) }
    if a.width() == 0 { return Err("The sequences are empty.".into()) }
    Ok(())
}

// ───────────────────────── to and from documents ─────────────────────────

/// What an alignment file is called by its first line, if it is one.
pub fn sniff(text: &str) -> Option<&'static str> {
    if looks_like_stockholm(text) { Some("stockholm") } else if looks_like_clustal(text) { Some("clustal") } else { None }
}

pub fn read(text: &str, format: &str) -> Result<Alignment, String> {
    match format { "clustal" => read_clustal(text), "stockholm" => read_stockholm(text), "phylip" | "phylip-relaxed" => read_phylip(text), _ => Err(format!("Unknown alignment format {format}")) }
}

/// One document per row (gaps taken out); the gapped row is kept in the document's `aligned` field so the alignment can be written back.
pub fn to_docs(a: &Alignment) -> Vec<Doc> {
    let mut docs = vec![];
    for (n, row) in a.names.iter().zip(&a.rows) {
        let letters: String = row.chars().filter(|c| *c != '-').collect();
        let safe: String = n.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect();
        let mut d = parse_fasta(&format!(">{safe}\n{letters}\n"), None).into_iter().next().unwrap_or_else(|| crate::formats::make_doc(Default::default()));
        d.name = n.clone();
        d.other.insert("aligned".into(), Value::String(row.clone()));
        docs.push(d);
    }
    docs
}

/// The alignment a set of documents make: their `aligned` rows when they came from an alignment file, else their sequences when all
/// are the same length.
pub fn from_docs(docs: &[Doc]) -> Result<Alignment, String> {
    let mut a = Alignment::default();
    for d in docs {
        let row = d.other.get("aligned").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| d.seq.clone());
        a.names.push(d.name.clone());
        a.rows.push(row);
    }
    check(&a).map(|_| a)
}
