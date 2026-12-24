//! DNA Strider / Serial Cloner files (`.xdna` for nucleic acids, `.xprt` for proteins), read and written (`write`, at the end).
//! Layout from Damien Goutte-Gattat, "Binary Sequence Formats" (https://incenp.org/dvlpt/docs/binary-sequence-formats/, CC BY-SA 3.0)
//! and checked against the three Biopython sample files (`tests/fixtures/xdna`, SOURCES.md there):
//! a 112-byte header (byte 1 the sequence type: 1 DNA, 2 degenerate DNA, 3 RNA, 4 protein; byte 2 topology, 1 = circular; the
//! big-endian lengths of the sequence at 28 and of the comment at 96; byte 111 is 0xFF), the sequence, the comment, then an
//! annotation section: one byte of unknown meaning, the left and right overhangs (text in length-prefixed strings), a feature
//! count byte, and per feature: name, description, type, start and end (all length-prefixed text, 1-based inclusive), four flag
//! bytes (the first is the strand: 1 forward, 0 reverse) and a colour string. A feature that starts after it ends is read as
//! reverse. Description lines of the form `/key=value` are qualifiers; other lines are the note.

use crate::formats::{make_doc, Doc, DocParts, Feature, Meta, Part, Quals};
use crate::{coords, dna};

const BAD: &str = "This file is incomplete or damaged.";

/// Does this look like an .xdna or .xprt file (header only)?
pub fn is_xdna(b: &[u8]) -> bool {
    b.len() >= 112 && b[0] == 0 && (1..=4).contains(&b[1]) && b[2] <= 1 && b[111] == 0xFF
}

struct Cur<'a> { b: &'a [u8], p: usize }
impl Cur<'_> {
    fn byte(&mut self) -> Result<u8, String> { let v = *self.b.get(self.p).ok_or(BAD)?; self.p += 1; Ok(v) }
    fn pascal(&mut self) -> Result<String, String> {
        let n = self.byte()? as usize;
        let s = self.b.get(self.p..self.p + n).ok_or(BAD)?;
        self.p += n;
        Ok(String::from_utf8_lossy(s).into_owned())
    }
}

pub fn read(b: &[u8]) -> Result<Doc, String> {
    if !is_xdna(b) { return Err("This is not a readable .xdna or .xprt file.".into()) }
    let be = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    let (n, cn) = (be(28), be(96));
    let seq_end = 112usize.checked_add(n).ok_or(BAD)?;
    let com_end = seq_end.checked_add(cn).ok_or(BAD)?;
    if com_end > b.len() { return Err(BAD.into()) }
    let letters = String::from_utf8_lossy(&b[112..seq_end]).into_owned();
    let (protein, rna) = (b[1] == 4, b[1] == 3);
    let seq = if protein { dna::clean_protein(&letters) } else { dna::clean_dna(&letters.replace(['U', 'u'], "T")).seq };
    let len = seq.len() as i64;
    let comment = String::from_utf8_lossy(&b[seq_end..com_end]).trim().to_string();
    let circular = b[2] == 1 && !protein;
    let mut meta = Meta::default();
    if !comment.is_empty() { meta.definition = Some(comment.lines().next().unwrap_or("").to_string()); meta.comment = Some(comment) }
    if rna { meta.rna = Some(true) }

    let mut features = vec![];
    let mut lead = None;
    // The annotation section is optional; a file that stops here simply has no features.
    if com_end < b.len() {
        let mut c = Cur { b, p: com_end };
        lead = Some(c.byte()?); c.pascal()?; c.pascal()?;
        let count = c.byte()?;
        for _ in 0..count {
            let (name, desc, ty, s, e) = (c.pascal()?, c.pascal()?, c.pascal()?, c.pascal()?, c.pascal()?);
            let flags = [c.byte()?, c.byte()?, c.byte()?, c.byte()?];
            let colour = c.pascal()?;
            let (Ok(s), Ok(e)) = (s.trim().parse::<i64>(), e.trim().parse::<i64>()) else { continue };
            let (lo, hi) = (s.min(e), s.max(e));
            if lo < 1 || hi > len { continue }
            let strand = if e < s { -1 } else { match flags[0] { 1 => 1, 0 => -1, _ => 0 } };
            let Ok(r) = coords::from_one_based(lo, hi) else { continue };
            let mut q = Quals::new();
            if !name.is_empty() { q.set("label", vec![name.clone()]) }
            let mut note = vec![];
            for line in desc.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty()) {
                // `/key=value` (as CloneBio and GenBank write it) or `key="value"` (as the format description shows it)
                let kv = match line.strip_prefix('/') { Some(l) => l.split_once('='), None => line.split_once('=').filter(|(_, v)| v.trim().starts_with('"') && v.trim().ends_with('"') && v.trim().len() >= 2) };
                match kv {
                    Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => q.push(k, v.trim().trim_matches('"').to_string()),
                    _ => note.push(line.to_string()),
                }
            }
            if !note.is_empty() { q.push("note", note.join(" ")) }
            let ty = if ty.is_empty() { "misc_feature".to_string() } else { ty };
            let mut f = Feature::new(&ty, &name, strand, vec![Part::new(r.from, r.to, strand)], q);
            if let Some(c) = rgb_to_hex(&colour) { f.color = Some(c) }
            features.push(f);
        }
    }
    let mut doc = make_doc(DocParts { seq: Some(seq), molecule: Some(if protein { "protein" } else { "DNA" }.into()), circular, features, meta, ..DocParts::default() });
    // the byte that opens the annotation section means nothing known (3 in one sample, 0 in the others): kept so a file can be written back as it was
    if let Some(l) = lead { doc.other.insert("xdnaLead".into(), serde_json::Value::from(l)); }
    Ok(doc)
}

/// `191,175,22,` (the format's text for a colour: three numbers, each followed by a comma) to `#bfaf16`.
fn rgb_to_hex(t: &str) -> Option<String> {
    let n: Vec<u8> = t.split(',').map(str::trim).filter(|x| !x.is_empty()).map(|x| x.parse::<u8>()).collect::<Result<_, _>>().ok()?;
    if n.len() != 3 { return None }
    Some(format!("#{:02x}{:02x}{:02x}", n[0], n[1], n[2]))
}
fn hex_to_rgb(h: &str) -> Option<String> {
    let h = h.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) { return None }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(format!("{},{},{},", v(0)?, v(2)?, v(4)?))
}

/// What a write kept and what it could not.
#[derive(Debug, Clone, Default)]
pub struct Written { pub bytes: Vec<u8>, pub warnings: Vec<String> }

fn pascal(out: &mut Vec<u8>, s: &str, warnings: &mut Vec<String>) {
    let mut b = s.as_bytes();
    if b.len() > 255 {
        warnings.push("A name, description or type longer than 255 bytes was cut: the format cannot hold more.".into());
        let mut n = 255;
        while !s.is_char_boundary(n) { n -= 1 }
        b = &s.as_bytes()[..n];
    }
    out.push(b.len() as u8);
    out.extend_from_slice(b);
}

/// Writes a DNA Strider / Serial Cloner file (`.xdna`, or `.xprt` for a protein): the header, the sequence in lower case as these
/// programs write it, the comment, and (when there are features) the annotation section. The format keeps one range per feature, so
/// a feature of several parts becomes one feature per part, and one over the origin becomes two; at most 255 features fit.
pub fn write(doc: &Doc) -> Result<Written, String> {
    let protein = doc.molecule == "protein";
    let rna = doc.meta.rna == Some(true);
    let n = doc.seq.len();
    if n == 0 { return Err("There is no sequence to write.".into()) }
    let mut w = Written::default();
    let mut seq = doc.seq.to_ascii_lowercase();
    if rna { seq = seq.replace('t', "u") }
    let kind = if protein { 4 } else if rna { 3 } else if doc.seq.bytes().all(|b| matches!(b, b'A' | b'C' | b'G' | b'T' | b'a' | b'c' | b'g' | b't')) { 1 } else { 2 };
    let comment = doc.meta.comment.clone().or_else(|| doc.meta.definition.clone()).unwrap_or_default();
    let mut out = vec![0u8; 112];
    out[1] = kind;
    out[2] = if doc.circular && !protein { 1 } else { 0 };
    out[28..32].copy_from_slice(&(n as u32).to_be_bytes());
    out[96..100].copy_from_slice(&(comment.len() as u32).to_be_bytes());
    out[111] = 0xFF;
    out.extend_from_slice(seq.as_bytes());
    out.extend_from_slice(comment.as_bytes());
    // features: one range each
    let mut ranges: Vec<(&Feature, i64, i64, i64)> = vec![];       // feature, 1-based first, 1-based last, strand
    let (mut split, mut multi) = (false, false);
    for f in doc.features.iter().filter(|f| f.r#type != "source") {
        if f.locations.len() > 1 { multi = true }
        for p in &f.locations {
            let st = if p.strand != 0 { p.strand } else if f.strand != 0 { f.strand } else { 1 };
            if p.from > p.to && !protein {
                split = true;
                ranges.push((f, p.from + 1, n as i64, st));
                ranges.push((f, 1, p.to, st));
            } else if p.to > p.from { ranges.push((f, p.from + 1, p.to, st)) }
        }
    }
    if multi { w.warnings.push("A feature made of several parts was written as one feature for each part.".into()) }
    if split { w.warnings.push("A feature over the origin was written as two features.".into()) }
    if ranges.len() > 255 { w.warnings.push(format!("The format holds 255 features at most; {} were not written.", ranges.len() - 255)); ranges.truncate(255) }
    if !ranges.is_empty() {
        out.push(doc.other.get("xdnaLead").and_then(|v| v.as_u64()).map_or(0, |v| v as u8));   // the annotation section's first byte: unknown meaning, kept from the file
        pascal(&mut out, "0", &mut w.warnings);        // right and left overhang: none
        pascal(&mut out, "0", &mut w.warnings);
        out.push(ranges.len() as u8);
        for (f, a, b, st) in ranges {
            let name = if !f.name.is_empty() { f.name.clone() } else { f.qualifiers.first("label").unwrap_or("").to_string() };
            let mut lines: Vec<String> = vec![f.qualifiers.first("note").unwrap_or("").to_string()];
            for (k, vals) in f.qualifiers.iter() {
                if matches!(k, "label" | "note" | "translation") || k.starts_with("ApEinfo") { continue }
                for v in vals { lines.push(format!("{k}=\"{}\"", v.replace('"', "'"))) }
            }
            while lines.len() > 1 && lines.last().is_some_and(|l| l.is_empty()) { lines.pop(); }
            let desc = lines.join("\r").replace('\n', " ");
            let ty = if f.r#type.is_empty() { "misc_feature" } else { &f.r#type };
            pascal(&mut out, &name, &mut w.warnings);
            pascal(&mut out, &desc, &mut w.warnings);
            pascal(&mut out, ty, &mut w.warnings);
            let (s, e) = if st < 0 && !protein { (b, a) } else { (a, b) };
            pascal(&mut out, &s.to_string(), &mut w.warnings);
            pascal(&mut out, &e.to_string(), &mut w.warnings);
            out.extend_from_slice(&[if st < 0 && !protein { 0 } else { 1 }, 1, 1, 1]);
            let col = f.color.as_deref().and_then(hex_to_rgb).unwrap_or_else(|| "127,127,127,".into());
            pascal(&mut out, &col, &mut w.warnings);
        }
    }
    if doc.primers.iter().any(|_| true) { w.warnings.push("Primers are not kept in this format.".into()) }
    w.bytes = out;
    Ok(w)
}
