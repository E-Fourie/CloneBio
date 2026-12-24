//! Smaller sequence file formats: GCG (Wisconsin) sequence files, FASTQ as documents, a GTF writer, and CSV tables (a feature table
//! for any document, and a table of sequences with a `name` and a `sequence` column).
//!
//! * GCG (`.gcg`, GCG 8 style): any heading, then the line that ends in `..` (`name  Length: n  Type: N  Check: c  ..`), then the
//!   sequence in numbered lines. EMBOSS's format list says only that "anything up to the first line containing `..` is considered as
//!   heading"; pStash's `parseGcg` (MIT, see NOTICE.md) reads the same way. The `Check` number is the GCG checksum (the sum, over
//!   the bases, of position-in-lines-of-57 times the upper-case letter's code, modulo 10000), checked against Biopython's
//!   `Bio.SeqUtils.CheckSum.gcg` in the tests. The writer's layout (ten-letter blocks, fifty to a line, numbered) was not checked
//!   against a GCG program.
//! * FASTQ: each read becomes a document; its quality string is kept in the document's `quality` field so it can be written back.
//!   At most 20,000 reads are opened, and the rest are counted in a warning.
//! * GTF (Ensembl flavour, nine tab-separated columns, `gene_id` and `transcript_id` on every line): one line per part of a feature,
//!   read back by `readers::parse_gtf`.
//! * CSV: RFC 4180 quoting; cells that would be read as a formula by a spreadsheet are prefixed with an apostrophe.

use crate::formats::{make_doc, parse_fasta, Doc, DocParts, Feature, Meta, Part, Quals};
use crate::readers::{self, ReadOpts};
use serde_json::Value;

// ───────────────────────── GCG ─────────────────────────

/// The GCG checksum of a sequence.
pub fn gcg_checksum(seq: &str) -> u32 {
    let (mut idx, mut sum) = (0u64, 0u64);
    for b in seq.bytes() { idx += 1; sum += idx * b.to_ascii_uppercase() as u64; if idx == 57 { idx = 0 } }
    (sum % 10000) as u32
}

pub fn looks_like_gcg(text: &str) -> bool {
    let head: String = text.chars().take(4000).collect();
    head.lines().any(|l| { let t = l.trim_end(); t.ends_with("..") && t.contains("Length:") })
}

pub fn read_gcg(text: &str) -> Result<(Doc, Vec<String>), String> {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|l| l.trim_end().ends_with("..")).ok_or("This is not a GCG file (no line ending in \"..\").")?;
    let head = lines[at];
    let name = head.split_whitespace().next().filter(|n| *n != ".." && !n.starts_with('!')).unwrap_or("GCG sequence").to_string();
    let mut meta = Meta::default();
    let desc: Vec<&str> = lines[..at].iter().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with("!!")).collect();
    if !desc.is_empty() { meta.definition = Some(desc.join(" ")) }
    let body: String = lines[at + 1..].join("\n");
    let letters: String = body.chars().filter(|c| c.is_ascii_alphabetic() || *c == '*').collect();
    if letters.is_empty() { return Err("This GCG file has no sequence after its \"..\" line.".into()) }
    let mut warnings = vec![];
    // Check: the number in the header, against the letters read
    if let Some(i) = head.find("Check:") {
        if let Some(c) = head[i + 6..].split_whitespace().next().and_then(|x| x.parse::<u32>().ok()) {
            let got = gcg_checksum(&letters);
            if got != c { warnings.push(format!("The checksum in the GCG header ({c}) does not match the sequence ({got}); the file may have been changed.")) }
        }
    }
    let protein = head.contains("Type: P") || lines[..at].iter().any(|l| l.starts_with("!!AA_SEQUENCE"));
    let mut doc = parse_fasta(&format!(">{}\n{letters}\n", name.replace(char::is_whitespace, "_")), if protein { Some("protein") } else { Some("DNA") }).into_iter().next().ok_or("This GCG file has no sequence.")?;
    doc.name = name;
    doc.meta.definition = meta.definition;
    Ok((doc, warnings))
}

pub fn write_gcg(doc: &Doc) -> String {
    let protein = doc.molecule == "protein";
    let name: String = doc.name.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect();
    let mut out = format!("!!{}_SEQUENCE 1.0\n\n", if protein { "AA" } else { "NA" });
    if let Some(d) = doc.meta.definition.as_deref().filter(|d| !d.is_empty()) { out.push_str(&format!("{}\n\n", d.replace('\n', " "))) }
    out.push_str(&format!("{name}  Length: {}  Type: {}  Check: {}  ..\n\n", doc.seq.len(), if protein { "P" } else { "N" }, gcg_checksum(&doc.seq)));
    let b: Vec<char> = doc.seq.chars().collect();
    for (i, line) in b.chunks(50).enumerate() {
        let blocks: Vec<String> = line.chunks(10).map(|c| c.iter().collect()).collect();
        out.push_str(&format!("{:>8} {}\n", i * 50 + 1, blocks.join(" ")));
    }
    out
}

// ───────────────────────── FASTQ ─────────────────────────

pub const FASTQ_MAX_DOCS: usize = 20_000;

pub fn looks_like_fastq(text: &str) -> bool {
    let mut it = text.lines().skip_while(|l| l.trim().is_empty());
    let (Some(h), Some(s), Some(p), Some(q)) = (it.next(), it.next(), it.next(), it.next()) else { return false };
    h.starts_with('@') && p.starts_with('+') && s.len() == q.len() && s.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-' || b == b'.')
}

pub fn read_fastq(text: &str) -> Result<(Vec<Doc>, Vec<String>), String> {
    let r = readers::parse_fastq(text, ReadOpts { max_records: FASTQ_MAX_DOCS, ..ReadOpts::default() }).map_err(|e| e.message)?;
    let mut docs = vec![];
    for rd in &r.records {
        let header = if rd.description.is_empty() { rd.name.clone() } else { format!("{} {}", rd.name, rd.description) };
        let mut d = parse_fasta(&format!(">{header}\n{}\n", rd.seq), None).into_iter().next().unwrap_or_else(|| make_doc(DocParts::default()));
        d.name = rd.name.clone();
        d.other.insert("quality".into(), Value::String(rd.qual.clone()));
        docs.push(d);
    }
    let mut w = vec![];
    if r.truncated { w.push(format!("Only the first {FASTQ_MAX_DOCS} reads were opened.")) }
    if docs.is_empty() { return Err("No reads were found in this FASTQ file.".into()) }
    Ok((docs, w))
}

/// FASTQ text: each document's own quality string when it has one (it came from a FASTQ file), else a quality of `I` (Phred 40, the
/// highest Sanger-encoded value in common use), because a sequence file has no measured quality; the note says so.
pub fn write_fastq(docs: &[Doc]) -> Result<(String, Vec<String>), String> {
    if docs.is_empty() { return Err("There is nothing to write.".into()) }
    let mut out = String::new();
    let mut made_up = false;
    for d in docs {
        if d.molecule == "protein" { return Err("FASTQ holds nucleotide reads; a protein cannot be written.".into()) }
        let q = match d.other.get("quality").and_then(Value::as_str) { Some(q) if q.len() == d.seq.len() => q.to_string(), _ => { made_up = true; "I".repeat(d.seq.len()) } };
        let name: String = d.name.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect();
        out.push_str(&format!("@{name}\n{}\n+\n{q}\n", d.seq));
    }
    let notes = if made_up { vec!["These sequences have no measured quality, so every base was given the quality I (Phred 40).".to_string()] } else { vec![] };
    Ok((out, notes))
}

// ───────────────────────── GTF ─────────────────────────

fn gtf_text(s: &str) -> String { s.chars().map(|c| if c == '"' { '\'' } else if c.is_control() { ' ' } else { c }).collect() }
fn id_text(s: &str) -> String { let t: String = s.chars().map(|c| if c.is_whitespace() || c == '"' || c == ';' || c.is_control() { '_' } else { c }).collect(); if t.is_empty() { "feature".into() } else { t } }

/// A GTF file of the document's features: one line per part (the whole-molecule `source` feature is left out). Every line carries
/// `gene_id` and `transcript_id` (the feature's name, made unique) and `gene_name`; a CDS carries its frame.
pub fn write_gtf(doc: &Doc) -> Result<String, String> {
    let seqid: String = doc.name.chars().map(|c| if c.is_whitespace() || c == ',' || c.is_control() { '_' } else { c }).collect();
    let seqid = if seqid.is_empty() { "sequence".to_string() } else { seqid };
    let mut out = String::from("##gtf-version 2.2\n");
    let mut used = std::collections::HashSet::new();
    let mut any = false;
    for f in doc.features.iter().filter(|f| f.r#type != "source") {
        let base = id_text(if f.name.is_empty() { &f.r#type } else { &f.name });
        let mut id = base.clone();
        let mut k = 2;
        while !used.insert(id.clone()) { id = format!("{base}_{k}"); k += 1 }
        let strand = match f.strand { 1 => '+', -1 => '-', _ => '.' };
        // parts in reading order; the frame of a CDS part counts the bases before it
        let mut phase = f.qualifiers.first("codon_start").and_then(|c| c.parse::<i64>().ok()).map_or(0, |c| (c - 1).clamp(0, 2));
        let n = doc.seq.len() as i64;
        let pieces: Vec<(i64, i64)> = f.locations.iter().flat_map(|p| if p.from > p.to { vec![(p.from, n), (0, p.to)] } else { vec![(p.from, p.to)] }).collect();
        for (a, b) in pieces {
            let p = Part::new(a, b, 0);
            if p.to <= p.from { continue }
            let frame = if f.r#type == "CDS" { phase.to_string() } else { ".".to_string() };
            if f.r#type == "CDS" { phase = (3 - (((p.to - p.from - phase) % 3) + 3) % 3) % 3 }
            out.push_str(&format!("{seqid}\tCloneBio\t{}\t{}\t{}\t.\t{strand}\t{frame}\tgene_id \"{id}\"; transcript_id \"{id}\"; gene_name \"{}\";\n", gtf_text(&f.r#type), p.from + 1, p.to, gtf_text(if f.name.is_empty() { &f.r#type } else { &f.name })));
            any = true;
        }
    }
    if !any { return Err("This sequence has no features to write.".into()) }
    Ok(out)
}

// ───────────────────────── CSV ─────────────────────────

fn safe_cell(s: &str) -> String {
    let t = s.replace(['\r', '\n'], " ");
    if t.starts_with(['=', '+', '-', '@', '\t']) && !t.chars().skip(1).all(|c| c.is_ascii_digit() || c == '.') { format!("'{t}") } else { t }
}
fn csv_cell(s: &str) -> String { let s = safe_cell(s); if s.contains([',', '"']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s } }

/// Splits CSV (or tab-separated) text into rows of cells, RFC 4180 quoting, a delimiter chosen from the header line.
pub fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.lines().next().unwrap_or("");
    let delim = if first.matches('\t').count() > first.matches(',').count() { '\t' } else { ',' };
    let (mut rows, mut row, mut cell, mut q) = (vec![], vec![], String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if q {
            if c == '"' { if it.peek() == Some(&'"') { cell.push('"'); it.next(); } else { q = false } } else { cell.push(c) }
        } else if c == '"' && cell.is_empty() { q = true }
        else if c == delim { row.push(std::mem::take(&mut cell)) }
        else if c == '\n' || c == '\r' { if c == '\r' && it.peek() == Some(&'\n') { it.next(); } row.push(std::mem::take(&mut cell)); if !(row.len() == 1 && row[0].is_empty()) { rows.push(std::mem::take(&mut row)) } else { row.clear() } }
        else { cell.push(c) }
    }
    if !cell.is_empty() || !row.is_empty() { row.push(cell); rows.push(row) }
    rows
}

pub const FEATURE_CSV_HEADER: &str = "Name,Type,Start,End,Strand,Length,Color,Sequence,Notes";

/// The features of a document as CSV: one row per part, 1-based inclusive positions (a part over the origin has Start above End), the
/// part's sequence read 5' to 3' along the feature, and the notes.
pub fn features_csv(doc: &Doc) -> Result<String, String> {
    let mut out = format!("{FEATURE_CSV_HEADER}\n");
    let n = doc.seq.len() as i64;
    let mut any = false;
    for f in doc.features.iter().filter(|f| f.r#type != "source") {
        let notes = f.qualifiers.get("note").map(|v| v.join("; ")).unwrap_or_default();
        for p in &f.locations {
            if p.to == p.from || p.from > n || p.to > n { continue }
            let (s, e) = (p.from + 1, p.to);
            let seq = crate::dna::Range { from: p.from, to: p.to }.slice(&doc.seq);
            let len = seq.len();
            let seq5 = if p.strand < 0 { crate::dna::reverse_complement(&seq) } else { seq };
            let st = match p.strand { 1 => "+", -1 => "-", _ => "." };
            out.push_str(&format!("{},{},{s},{e},{st},{len},{},{},{}\n", csv_cell(&f.name), csv_cell(&f.r#type), csv_cell(f.color.as_deref().unwrap_or("")), seq5, csv_cell(&notes)));
            any = true;
        }
    }
    if !any { return Err("This sequence has no features to write.".into()) }
    Ok(out)
}

fn col(h: &[String], names: &[&str]) -> Option<usize> { h.iter().position(|c| names.contains(&c.trim().to_ascii_lowercase().as_str())) }

/// Features from a table with the columns of `features_csv` (Name, Type, Start, End, and optionally Strand and Color), for a sequence of
/// this length. Rows outside the sequence are skipped and counted.
pub fn read_features_csv(text: &str, seq_len: i64) -> Result<(Vec<Feature>, usize), String> {
    let rows = csv_rows(text);
    let h = rows.first().ok_or("The table is empty.")?;
    let (Some(ci_s), Some(ci_e)) = (col(h, &["start"]), col(h, &["end", "stop"])) else { return Err("A feature table needs Start and End columns.".into()) };
    let (ci_n, ci_t, ci_st, ci_c) = (col(h, &["name", "label"]), col(h, &["type", "feature type"]), col(h, &["strand"]), col(h, &["color", "colour"]));
    let (mut out, mut skipped) = (vec![], 0);
    for r in &rows[1..] {
        let cell = |i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
        let (Ok(s), Ok(e)) = (cell(Some(ci_s)).parse::<i64>(), cell(Some(ci_e)).parse::<i64>()) else { skipped += 1; continue };
        if s < 1 || e < 1 || s > seq_len || e > seq_len { skipped += 1; continue }
        let strand = match cell(ci_st).as_str() { "-" | "-1" | "minus" => -1, "+" | "1" | "plus" => 1, _ => 0 };
        // a Start above the End is a feature over the origin, which the model writes the same way (from above to)
        let parts = vec![Part::new(s - 1, e, strand)];
        let name = cell(ci_n);
        let ty = { let t = cell(ci_t); if t.is_empty() { "misc_feature".into() } else { t } };
        let mut q = Quals::new();
        if !name.is_empty() { q.set("label", vec![name.clone()]) }
        let mut f = Feature::new(&ty, &name, strand, parts, q);
        f.color = crate::ape::resolve_colour(&cell(ci_c));
        out.push(f);
    }
    Ok((out, skipped))
}

/// Does this look like a table of sequences: a header with a name column and a sequence column?
pub fn looks_like_sequence_table(text: &str) -> bool {
    let first = text.strip_prefix('\u{feff}').unwrap_or(text).lines().next().unwrap_or("");
    if !(first.contains(',') || first.contains('\t')) { return false }
    let h = csv_rows(first).into_iter().next().unwrap_or_default();
    col(&h, &["name", "id", "label", "construct", "plasmid"]).is_some() && col(&h, &["sequence", "bases", "dna sequence", "seq"]).is_some()
}

/// A table with a name column and a sequence column (and optionally `topology` or `circular`, `description`) becomes one document per row.
pub fn read_sequence_table(text: &str) -> Result<Vec<Doc>, String> {
    let rows = csv_rows(text);
    let h = rows.first().ok_or("The table is empty.")?;
    let (Some(cn), Some(cs)) = (col(h, &["name", "id", "label", "construct", "plasmid"]), col(h, &["sequence", "bases", "dna sequence", "seq"])) else { return Err("A sequence table needs a name column and a sequence column.".into()) };
    let (ct, cd) = (col(h, &["topology", "circular"]), col(h, &["description", "notes", "comment"]));
    let mut docs = vec![];
    for r in &rows[1..] {
        let seq: String = r.get(cs).map(|s| s.chars().filter(|c| c.is_ascii_alphabetic() || *c == '*').collect()).unwrap_or_default();
        let name = r.get(cn).map(|s| s.trim().to_string()).unwrap_or_default();
        if seq.is_empty() || name.is_empty() { continue }
        let mut d = parse_fasta(&format!(">{}\n{seq}\n", name.replace(char::is_whitespace, "_")), None).into_iter().next().ok_or("A row has no usable sequence.")?;
        d.name = name;
        d.circular = d.molecule == "DNA" && ct.and_then(|i| r.get(i)).is_some_and(|t| matches!(t.trim().to_ascii_lowercase().as_str(), "circular" | "true" | "yes" | "1"));
        if let Some(t) = cd.and_then(|i| r.get(i)).filter(|t| !t.trim().is_empty()) { d.meta.definition = Some(t.trim().to_string()) }
        docs.push(d);
    }
    if docs.is_empty() { return Err("No row of this table has both a name and a sequence.".into()) }
    Ok(docs)
}
