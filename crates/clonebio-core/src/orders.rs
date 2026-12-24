//! Order sheets for oligo vendors, from the primers on a sequence. Text out only; nothing is sent anywhere.
//!
//! IDT "Bulk Input" (https://www.idtdna.com/site/order/oligoentry, read 2026-12-20): the page takes pasted or uploaded rows with
//! a delimiter chosen as tab/Excel, comma or semicolon, and shows tables of scale codes and purification codes. The page does not
//! print the codes or the column headers in text a program can read, so the layout is the one IDT's own Excel template and the
//! public guides describe (Name, Sequence, Scale, Purification) with the codes of the Stanford Primerize protocol page
//! (https://primerize.stanford.edu/protocol/, read 2026-12-20): scale 25nm, 100nm, 250nm, 1um, 2um, 5um, 10um; purification STD, PAGE,
//! HPLC, IEHPLC. **Check these codes against the template you download from IDT before a large order**; they are third-party and IDT
//! may change them. Twist (https://www.twistbioscience.com/faq/gene-synthesis, read 2026-12-20) accepts "a CSV file with sequence names
//! and the sequences" and finds the columns itself; its template headers are not published as text, so the Twist sheet is `Name,Sequence`.
//! GenScript has no public layout and is not written.

use crate::formats::Doc;

pub const IDT_SCALES: [&str; 7] = ["25nm", "100nm", "250nm", "1um", "2um", "5um", "10um"];
pub const IDT_PURIFICATIONS: [&str; 4] = ["STD", "PAGE", "HPLC", "IEHPLC"];

#[derive(Debug, Clone, PartialEq)]
pub struct Oligo { pub name: String, pub seq: String }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Delimiter { Tab, Comma, Semicolon }
impl Delimiter { fn ch(self) -> char { match self { Delimiter::Tab => '\t', Delimiter::Comma => ',', Delimiter::Semicolon => ';' } } }

#[derive(Debug, Clone)]
pub struct IdtOpts { pub scale: String, pub purification: String, pub delimiter: Delimiter }
impl Default for IdtOpts { fn default() -> Self { IdtOpts { scale: "25nm".into(), purification: "STD".into(), delimiter: Delimiter::Tab } } }

/// The sheet and what was changed to make it valid.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet { pub text: String, pub notes: Vec<String> }

/// The primers of a document, 5' to 3' with their tails (bound primers by their note, others as the file gave them).
pub fn from_doc(doc: &Doc) -> Vec<Oligo> {
    let v = serde_json::to_value(doc).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    crate::primerlist::primers_of(&v).into_iter().filter_map(|p| {
        let seq = p.seq?;
        if seq.is_empty() || !seen.insert((p.name.clone(), seq.clone())) { return None }
        Some(Oligo { name: p.name.unwrap_or_default(), seq })
    }).collect()
}

fn clean_name(n: &str, i: usize, delim: char, notes: &mut Vec<String>) -> String {
    let t: String = n.chars().map(|c| if c.is_control() || c == delim || c == '"' { '_' } else { c }).collect();
    let t = t.trim().to_string();
    if t.is_empty() { notes.push(format!("Oligo {} had no name and was called oligo_{}.", i + 1, i + 1)); return format!("oligo_{}", i + 1) }
    if t != n { notes.push(format!("The name \"{}\" was changed to \"{}\" (a delimiter, quote or control character is not allowed in a name).", n.replace(|c: char| c.is_control(), " "), t)) }
    t
}

fn prepare(oligos: &[Oligo], delim: char, iupac: bool) -> Result<Vec<(String, String)>, String> {
    if oligos.is_empty() { return Err("There are no primers to order.".into()) }
    let ok = if iupac { "ACGTRYSWKMBDHVN" } else { "ACGTN" };
    let (mut out, mut notes_unused, mut names) = (vec![], vec![], std::collections::HashSet::new());
    for (i, o) in oligos.iter().enumerate() {
        let seq: String = o.seq.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_ascii_uppercase()).collect();
        if seq.is_empty() { return Err(format!("\"{}\" has no sequence.", o.name)) }
        if let Some(bad) = seq.chars().find(|c| !ok.contains(*c)) { return Err(format!("\"{}\" has the letter {bad}, which this order sheet does not take.", o.name)) }
        let mut name = clean_name(&o.name, i, delim, &mut notes_unused);
        let base = name.clone();
        let mut k = 2;
        while !names.insert(name.clone()) { name = format!("{base}_{k}"); k += 1 }
        out.push((name, seq));
    }
    Ok(out)
}

fn notes_for(oligos: &[Oligo], rows: &[(String, String)]) -> Vec<String> {
    oligos.iter().zip(rows).filter(|(o, r)| o.name.trim() != r.0).map(|(o, r)| format!("\"{}\" is written as \"{}\" (it was empty, repeated, or held a character the sheet cannot carry).", o.name, r.0)).collect()
}

/// IDT Bulk Input rows: `Name, Sequence, Scale, Purification`, with a header row.
pub fn idt_bulk(oligos: &[Oligo], o: &IdtOpts) -> Result<Sheet, String> {
    if !IDT_SCALES.contains(&o.scale.as_str()) { return Err(format!("\"{}\" is not a scale code (use one of {}).", o.scale, IDT_SCALES.join(", "))) }
    if !IDT_PURIFICATIONS.contains(&o.purification.as_str()) { return Err(format!("\"{}\" is not a purification code (use one of {}).", o.purification, IDT_PURIFICATIONS.join(", "))) }
    let d = o.delimiter.ch();
    let rows = prepare(oligos, d, true)?;
    let mut text = ["Name", "Sequence", "Scale", "Purification"].join(&d.to_string()) + "\r\n";
    for (n, s) in &rows { text.push_str(&format!("{n}{d}{s}{d}{}{d}{}\r\n", o.scale, o.purification)) }
    Ok(Sheet { text, notes: notes_for(oligos, &rows) })
}

/// A Twist upload: `Name,Sequence` as CSV.
pub fn twist_csv(oligos: &[Oligo]) -> Result<Sheet, String> {
    let rows = prepare(oligos, ',', false)?;
    let mut text = String::from("Name,Sequence\r\n");
    for (n, s) in &rows { text.push_str(&format!("{n},{s}\r\n")) }
    Ok(Sheet { text, notes: notes_for(oligos, &rows) })
}
