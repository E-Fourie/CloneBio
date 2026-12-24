//! SnapGene files (`.dna`, `.rna`, `.prot`, `.ftrs`), read and written (see [`write`]). A file is a run of packets: a type byte, a big-endian 4-byte length and
//! the data. The first packet (type 9) is the "cookie": the text "SnapGene" and three 16-bit numbers. Packet types read here:
//! 0x00 DNA, 0x20 RNA, 0x15 protein (a flags byte, then letters), 0x0A features (XML), 0x05 primers (XML), 0x06 notes (XML).
//! Source of the layout: Damien Goutte-Gattat, "Binary Sequence Formats" (https://incenp.org/dvlpt/docs/binary-sequence-formats/,
//! CC BY-SA 3.0), checked against the Biopython test files in `tests/fixtures/snapgene` (SOURCES.md there). Block numbers 0x20 (RNA) and
//! 0x15 (protein) are not in that document; they are what the `.rna`/`.prot` files of the community readers use and no `.rna` sample
//! was available to check them against, so RNA reading is covered by a hand-made file only.
//!
//! The flags byte of a sequence packet: bit 0 circular (documented), bit 1 double-stranded, bits 2, 3, 4 Dam, Dcm and EcoKI
//! methylation. Bits 1 to 4 are not in the document above; the fixtures show 0x02/0x03 (no methylation) and 0x1E/0x1F (all three on).
//!
//! `.ftrs` (SnapGene's own feature-library file) is, by SnapGene's support documentation, a `.dna`-format file whose sequence is the
//! feature regions joined together, so it opens like a `.dna` file; [`library_entries`] turns it into feature-library parts.
//! The sequence, features and primers come from the existing reader (`formats::read_legacy_dna`), so they match what it gave before.

use crate::featuredetect::LibraryEntry;
use crate::formats::{self, Doc, Feature, Primer, Reference, Organism, Quals, WriteOpts};
use crate::location::Part;
use serde_json::{json, Map, Value};

/// The three numbers of the cookie packet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cookie { pub kind: u16, pub export_version: u16, pub import_version: u16 }

/// The cookie, when the bytes start with a real SnapGene cookie packet.
pub fn cookie(b: &[u8]) -> Option<Cookie> {
    if b.len() < 19 || b[0] != 9 || b[1..5] != [0, 0, 0, 14] || &b[5..13] != b"SnapGene" { return None }
    let u = |i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
    Some(Cookie { kind: u(13), export_version: u(15), import_version: u(17) })
}

fn packets(b: &[u8]) -> Result<Vec<(u8, usize, usize)>, String> {
    let (mut p, mut out) = (0usize, vec![]);
    while p < b.len() {
        if p + 5 > b.len() { return Err("This file is incomplete or damaged.".into()) }
        let len = u32::from_be_bytes([b[p + 1], b[p + 2], b[p + 3], b[p + 4]]) as usize;
        let end = p.checked_add(5).and_then(|x| x.checked_add(len)).filter(|&e| e <= b.len()).ok_or("This file is incomplete or damaged.")?;
        out.push((b[p], p + 5, end));
        p = end;
    }
    Ok(out)
}

fn text(b: &[u8], a: usize, e: usize) -> String { formats::decode_utf8(&b[a..e]) }
fn tag(xml: &str, name: &str) -> Option<String> {
    let (_, body) = formats::xml_elements(xml, name).into_iter().next()?;
    let v = formats::plain_text(&formats::unxml(&body).ok()?);
    if v.is_empty() { None } else { Some(v) }
}

/// The attribute text of every `<name .../>` or `<name ...>` start tag. A `>` inside a quoted value does not end the tag (SnapGene
/// writes rich text into attributes with only `<` escaped).
fn start_tags(xml: &str, name: &str) -> Vec<String> {
    let pat = format!("<{name} ");
    let (mut out, mut from) = (vec![], 0);
    while let Some(i) = xml[from..].find(&pat).map(|x| x + from) {
        let (mut q, mut end) = (None::<char>, None);
        for (k, c) in xml[i + pat.len()..].char_indices() {
            match q { Some(m) if c == m => q = None, Some(_) => {}, None if c == '"' || c == '\'' => q = Some(c), None if c == '>' => { end = Some(i + pat.len() + k); break }, None => {} }
        }
        let Some(e) = end else { break };
        out.push(xml[i + pat.len() - 1..e].trim_end_matches('/').to_string());
        from = e + 1;
    }
    out
}

/// Reads a SnapGene file as a document: sequence, features and primers as the `.dna` reader gives them, plus the notes (description,
/// comments, organism, accession, references) and the sequence flags (kept under `meta.snapgene`).
pub fn read(bytes: &[u8]) -> Result<Doc, String> {
    if cookie(bytes).is_none() { return Err("This is not a SnapGene file.".into()) }
    let pk = packets(bytes)?;
    // an RNA file keeps its sequence in packet 0x20; read it as the DNA packet with U as T, and say it was RNA
    let has_dna = pk.iter().any(|p| p.0 == 0x00 || p.0 == 0x15);
    let rna = !has_dna && pk.iter().any(|p| p.0 == 0x20);
    let mut work = bytes.to_vec();
    if rna {
        for &(t, a, e) in &pk {
            if t == 0x20 { work[a - 5] = 0; for x in &mut work[(a + 1).min(e)..e] { if *x == b'U' { *x = b'T' } else if *x == b'u' { *x = b't' } } }
        }
    }
    let mut doc = formats::read_legacy_dna_opts(&work, true)?;
    if rna { doc.meta.rna = Some(true) }
    let mut sg = Map::new();
    let flags = pk.iter().find(|p| matches!(p.0, 0x00 | 0x20) && p.2 > p.1).map(|p| bytes[p.1]);
    if let Some(f) = flags {
        sg.insert("doubleStranded".into(), json!(f & 2 != 0));
        sg.insert("dam".into(), json!(f & 4 != 0));
        sg.insert("dcm".into(), json!(f & 8 != 0));
        sg.insert("ecoKI".into(), json!(f & 16 != 0));
    }
    for &(t, a, e) in &pk {
        if t != 0x06 { continue }
        let xml = text(bytes, a, e);
        doc.meta.definition = tag(&xml, "Description").or(doc.meta.definition.take());
        doc.meta.comment = tag(&xml, "Comments").or(doc.meta.comment.take());
        if let Some(o) = tag(&xml, "Organism") { doc.meta.organism = Some(Organism { name: Some(o), ..Default::default() }) }
        if let Some(a) = tag(&xml, "AccessionNumber") { doc.meta.accession = Some(a) }
        for (k, key) in [("Type", "type"), ("Created", "created"), ("LastModified", "lastModified"), ("CreatedBy", "createdBy"), ("UUID", "uuid"), ("CustomMapLabel", "mapLabel")] {
            if let Some(v) = tag(&xml, k) { sg.insert(key.into(), json!(v)); }
        }
        let mut refs = vec![];
        for at in start_tags(&xml, "Reference") {
            let a = formats::xml_attrs(&at)?;
            let g = |k: &str| formats::attr_truthy(&a, k).map(formats::plain_text);
            refs.push(Reference { n: Some(refs.len() as i64 + 1), title: g("title"), authors: g("authors"), journal: g("journal"), pubmed: g("pubMedID"), ..Default::default() });
        }
        if !refs.is_empty() { doc.meta.references = Some(refs) }
    }
    if !sg.is_empty() {
        doc.meta.other.insert("snapgene".into(), Value::Object(sg));
        keep_packets(&mut doc, bytes, &pk);
    }
    Ok(doc)
}

/// The parts of a SnapGene feature file (`.ftrs`): one library entry per feature, with the feature's own-direction sequence.
pub fn library_entries(bytes: &[u8]) -> Result<Vec<LibraryEntry>, String> {
    let d = read(bytes)?;
    let mut out = vec![];
    for f in &d.features {
        if f.r#type == "source" { continue }
        let mut seq = String::new();
        for p in &f.locations {
            if p.from < 0 || p.to as usize > d.seq.len() || p.from >= p.to { seq.clear(); break }
            let part = &d.seq[p.from as usize..p.to as usize];
            seq.push_str(&if p.strand < 0 { crate::dna::reverse_complement(part) } else { part.to_string() });
        }
        if seq.is_empty() { continue }
        out.push(LibraryEntry { name: f.name.clone(), type_: f.r#type.clone(), seq, source: None, extra: Map::new() });
    }
    Ok(out)
}

// ───────────────────────── writing ─────────────────────────
//
// What is written. A new file is: cookie (9), the sequence packet (0x00 DNA, 0x20 RNA, 0x15 protein), features (0x0A), primers (0x05)
// and notes (0x06). A document that was read from a SnapGene file also carries, in `meta.snapgene.file`, every packet of that file as
// it was (base64) except the sequence packet, which is rebuilt from the document when that gives the same bytes. Writing it back:
//  * nothing edited (a fingerprint of everything CloneBio understands matches): every packet is written as it was, in its order, so the
//    file is byte for byte the one that was read;
//  * edited: packets CloneBio does not understand (history, enzyme sets, display settings, properties ...) are kept as they were, in
//    place; the sequence, features, primers and notes are rebuilt, but a feature, primer or notes element that is unchanged keeps its
//    original text, so the extras SnapGene put there survive. The compressed-DNA packet (0x01) is dropped when the sequence changed.
// The layout is Goutte-Gattat's "Binary Sequence Formats" (CC BY-SA 3.0) and what the Biopython sample files show. The rebuild logic
// (which packets are rebuilt and which kept verbatim) follows the approach of pStash (MIT, see NOTICE.md); no code or data is copied.
// Not checked against SnapGene itself: no copy was available. Checked against CloneBio's own reader and the five Biopython files.

/// The kinds of SnapGene file that can be written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind { Dna, Rna, Prot }
impl Kind {
    pub fn from_id(id: &str) -> Option<Kind> { match id { "dna" => Some(Kind::Dna), "rna" => Some(Kind::Rna), "prot" => Some(Kind::Prot), _ => None } }
    fn cookie_kind(self) -> u16 { match self { Kind::Dna => 1, Kind::Prot => 2, Kind::Rna => 3 } }
    fn seq_packet(self) -> u8 { match self { Kind::Dna => 0x00, Kind::Rna => 0x20, Kind::Prot => 0x15 } }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn b64e(b: &[u8]) -> String {
    let mut o = String::with_capacity(b.len() / 3 * 4 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { if i <= c.len() { o.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char) } else { o.push('=') } }
    }
    o
}
fn b64d(s: &str) -> Option<Vec<u8>> {
    let (mut o, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in s.bytes().filter(|&c| c != b'=') {
        acc = acc << 6 | B64.iter().position(|&x| x == c)? as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; o.push((acc >> bits & 255) as u8) }
    }
    Some(o)
}
fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf29ce484222325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100000001b3)) }

fn flag_of(sg: Option<&Value>, k: &str, default: bool) -> bool { sg.and_then(|m| m.get(k)).and_then(Value::as_bool).unwrap_or(default) }
/// The flags byte: circular, double-stranded, Dam, Dcm, EcoKI.
fn flags_byte(doc: &Doc, kind: Kind) -> u8 {
    let sg = doc.meta.other.get("snapgene");
    let mut f = 0u8;
    if doc.circular && kind != Kind::Prot { f |= 1 }
    if kind == Kind::Dna && flag_of(sg, "doubleStranded", true) { f |= 2 }
    if kind == Kind::Dna {
        if flag_of(sg, "dam", false) { f |= 4 }
        if flag_of(sg, "dcm", false) { f |= 8 }
        if flag_of(sg, "ecoKI", false) { f |= 16 }
    }
    f
}
fn seq_letters(doc: &Doc, kind: Kind, lower: bool) -> String {
    let mut s = doc.seq.to_ascii_uppercase();
    if kind == Kind::Rna { s = s.replace('T', "U") }
    if lower { s.to_ascii_lowercase() } else { s }
}
fn seq_payload(doc: &Doc, kind: Kind, lower: bool) -> Vec<u8> {
    let mut v = vec![flags_byte(doc, kind)];
    v.extend(seq_letters(doc, kind, lower).bytes());
    v
}

fn packet(t: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![t];
    v.extend((body.len() as u32).to_be_bytes());
    v.extend(body);
    v
}
fn cookie_packet(kind: Kind, export: u16, import: u16) -> Vec<u8> {
    let mut b = b"SnapGene".to_vec();
    for n in [kind.cookie_kind(), export, import] { b.extend(n.to_be_bytes()) }
    packet(9, &b)
}

/// Everything CloneBio reads from the file, as one number: when it is the same at write time as at read time, nothing was edited.
fn fingerprint(doc: &Doc) -> String {
    let sg = doc.meta.other.get("snapgene").map(|v| { let mut v = v.clone(); if let Some(m) = v.as_object_mut() { m.remove("file"); } v });
    let v = json!({"seq": doc.seq, "circ": doc.circular, "mol": doc.molecule, "rna": doc.meta.rna, "f": doc.features, "p": doc.primers,
        "d": doc.meta.definition, "c": doc.meta.comment, "o": doc.meta.organism, "a": doc.meta.accession, "r": doc.meta.references, "s": doc.meta.source, "sg": sg});
    format!("{:016x}", fnv(v.to_string().as_bytes()))
}

/// Called by `read`: remembers the packets of the file on the document.
fn keep_packets(doc: &mut Doc, bytes: &[u8], pk: &[(u8, usize, usize)]) {
    let kind = match (doc.molecule == "protein", doc.meta.rna == Some(true)) { (true, _) => Kind::Prot, (_, true) => Kind::Rna, _ => Kind::Dna };
    let mut list = vec![];
    let mut seen_seq = false;
    for &(t, a, e) in pk {
        let mut entry = Map::new();
        entry.insert("t".into(), json!(t));
        let is_seq = t == kind.seq_packet() && !seen_seq && e > a;
        if is_seq {
            seen_seq = true;
            let body = &bytes[a..e];
            let mut how = None;
            for lower in [false, true] { if seq_payload_like(doc, kind, lower, body[0]) == body { how = Some(if lower { "lower" } else { "upper" }) } }
            match how { Some(h) => { entry.insert("seq".into(), json!(h)); } None => { entry.insert("raw".into(), json!(b64e(body))); } }
        } else { entry.insert("raw".into(), json!(b64e(&bytes[a..e]))); }
        list.push(Value::Object(entry));
    }
    let ck = cookie(bytes).map(|c| json!([c.kind, c.export_version, c.import_version])).unwrap_or(Value::Null);
    let fp = fingerprint(doc);
    let seq_fp = format!("{:016x}", fnv(doc.seq.as_bytes()));
    let sg = doc.meta.other.get_mut("snapgene").and_then(Value::as_object_mut).unwrap();
    sg.insert("file".into(), json!({"cookie": ck, "packets": list, "fp": fp, "sfp": seq_fp}));
}
/// What the sequence packet's body would be with the flags byte the file had.
fn seq_payload_like(doc: &Doc, kind: Kind, lower: bool, flags: u8) -> Vec<u8> {
    let mut v = vec![flags];
    v.extend(seq_letters(doc, kind, lower).bytes());
    v
}

// ---- XML pieces ----

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), '\n' => o.push_str("&#10;"), '\r' => o.push_str("&#13;"), '\t' => o.push_str("&#9;"), c => o.push(c) }
    }
    o
}
/// Text for the body of a notes element; line breaks stay as they are.
fn esc_text(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }
fn html_inner(s: &str) -> String { format!("<html><body>{}</body></html>", esc_text(s)) }
/// The rich text SnapGene keeps in notes elements, escaped for the body of an XML element.
fn html(s: &str) -> String { esc_text(&html_inner(s)) }

fn same_feature(a: &Feature, b: &Feature) -> bool {
    a.r#type == b.r#type && a.name == b.name && a.strand == b.strand && a.locations.iter().map(|p| (p.from, p.to)).eq(b.locations.iter().map(|p| (p.from, p.to))) && a.qualifiers == b.qualifiers
        && a.color.as_deref().unwrap_or("") == b.color.as_deref().unwrap_or("")
}
fn max_recent(xml: &str) -> i64 {
    let (mut m, mut from) = (-1i64, 0);
    while let Some(i) = xml[from..].find("recentID=\"") {
        let s = from + i + 10;
        if let Some(v) = xml[s..].split('"').next().and_then(|x| x.parse::<i64>().ok()) { m = m.max(v) }
        from = s;
    }
    m
}

fn segment(from: i64, to: i64, color: &str, cds: bool) -> String {
    format!("<Segment range=\"{}-{}\" color=\"{}\" type=\"standard\"{}/>", from + 1, to, esc(color), if cds { " translated=\"1\"" } else { "" })
}
/// A feature as SnapGene's XML. A feature over the origin of a circle (the last part ends at the end of the sequence, the next starts
/// at 1) is one segment whose end is before its start, as SnapGene writes it.
fn feature_xml(f: &Feature, id: i64, n: i64, kind: Kind) -> String {
    let color = f.color.clone().filter(|c| !c.is_empty()).unwrap_or_else(|| formats::color_for_type(&f.r#type).to_string());
    let dir = match f.strand { 1 => " directionality=\"1\"", -1 => " directionality=\"2\"", _ => "" };
    let mut x = format!("<Feature recentID=\"{id}\" name=\"{}\" type=\"{}\"{dir} allowSegmentOverlaps=\"0\">", esc(&f.name), esc(&f.r#type));
    let cds = f.r#type == "CDS" && kind != Kind::Prot;
    let mut i = 0;
    while i < f.locations.len() {
        let p = &f.locations[i];
        if p.to == n && i + 1 < f.locations.len() && f.locations[i + 1].from == 0 && f.locations[i + 1].to >= 1 && p.from < n {
            x.push_str(&format!("<Segment range=\"{}-{}\" color=\"{}\" type=\"standard\"{}/>", p.from + 1, f.locations[i + 1].to, esc(&color), if cds { " translated=\"1\"" } else { "" }));
            i += 2;
        } else if p.from > p.to && p.to >= 1 {
            x.push_str(&format!("<Segment range=\"{}-{}\" color=\"{}\" type=\"standard\"{}/>", p.from + 1, p.to, esc(&color), if cds { " translated=\"1\"" } else { "" }));
            i += 1;
        } else { x.push_str(&segment(p.from, p.to.max(p.from + 1), &color, cds)); i += 1; }
    }
    qualifiers_xml(&f.qualifiers, &f.name, &mut x);
    x.push_str("</Feature>");
    x
}
fn qualifiers_xml(q: &Quals, name: &str, x: &mut String) {
    for (k, vals) in q.iter() {
        if k.is_empty() || k.starts_with('_') { continue }
        // the label the reader adds to the source feature is not written back
        let vals: Vec<&String> = vals.iter().filter(|v| !(k == "label" && name == "source" && v.as_str() == "source")).collect();
        if vals.is_empty() && k == "label" { continue }
        x.push_str(&format!("<Q name=\"{}\">", esc(k)));
        for v in &vals {
            if matches!(k, "transl_table" | "codon_start") && !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) { x.push_str(&format!("<V int=\"{v}\"/>")) } else { x.push_str(&format!("<V text=\"{}\"/>", esc(v))) }
        }
        x.push_str("</Q>");
    }
}
fn source_xml(doc: &Doc, id: i64, n: i64) -> Option<String> {
    let s = doc.meta.source.as_ref()?;
    if s.qualifiers.is_empty() || n < 1 { return None }
    let mut x = format!("<Feature recentID=\"{id}\" name=\"source\" type=\"source\" allowSegmentOverlaps=\"0\"><Segment range=\"1-{n}\" color=\"#ffffff\" type=\"standard\"/>");
    qualifiers_xml(&s.qualifiers, "source", &mut x);
    x.push_str("</Feature>");
    Some(x)
}

fn features_packet_xml(doc: &Doc, kind: Kind, orig: Option<&str>) -> String {
    let n = doc.seq.len() as i64;
    // what the original file had, with the text of each element
    let mut old: Vec<(Feature, String)> = vec![];
    let (mut old_src, mut head) = (None::<(Quals, String)>, String::new());
    if let Some(o) = orig {
        head = o.split("<Feature ").next().unwrap_or("").to_string();
        for (attrs, body) in formats::xml_elements(o, "Feature") {
            let raw = format!("<Feature{attrs}>{body}</Feature>");
            if let Ok(v) = formats::parse_dna_features_opts(&raw, n, true) { if let Some(f) = v.into_iter().next() { old.push((f, raw)); continue } }
            // a source feature or one CloneBio cannot place: kept as it was
            if attrs.contains("type=\"source\"") {
                let q = formats::xml_pairs(&body, "Q").into_iter().filter_map(|(qa, qb)| { let name = formats::attr(&formats::xml_attrs(&qa).ok()?, "name")?.to_string(); Some((name, qb)) });
                let mut quals = Quals::new();
                for (qn, qb) in q { for v in formats::xml_empties(&qb, "V") { if let Ok(va) = formats::xml_attrs(&v) { if let Some(t) = formats::attr(&va, "text") { quals.push(&qn, formats::plain_text(t)) } } } }
                old_src = Some((quals, raw));
            }
        }
    }
    let mut next = max_recent(orig.unwrap_or("")) + 1;
    let mut body = String::new();
    if let Some(s) = &doc.meta.source {
        match &old_src { Some((q, raw)) if *q == s.qualifiers => body.push_str(raw), _ => if let Some(x) = source_xml(doc, next, n) { body.push_str(&x); next += 1 } }
    }
    let skip: Vec<(String, i64, i64)> = doc.primers.iter().flat_map(|p| p.binding.iter().map(|b| (p.name.clone(), b.from, b.to))).collect();
    let mut used = vec![false; old.len()];
    for f in &doc.features {
        if f.r#type == "primer_bind" && f.locations.len() == 1 && skip.contains(&(f.name.clone(), f.locations[0].from, f.locations[0].to)) { continue }
        if f.locations.is_empty() || f.locations.iter().any(|p| p.from < 0 || p.to > n) { continue }
        if let Some(i) = (0..old.len()).find(|&i| !used[i] && same_feature(&old[i].0, f)) { used[i] = true; body.push_str(&old[i].1); continue }
        body.push_str(&feature_xml(f, next, n, kind));
        next += 1;
    }
    let head = if head.contains("<Features") { set_attr(&head, "nextValidID", &next.to_string()) } else { format!("<?xml version=\"1.0\"?><Features nextValidID=\"{next}\">") };
    format!("{head}{body}</Features>")
}
fn set_attr(xml: &str, name: &str, value: &str) -> String {
    let pat = format!("{name}=\"");
    match xml.find(&pat) {
        Some(i) => { let s = i + pat.len(); match xml[s..].find('"') { Some(e) => format!("{}{}{}", &xml[..s], value, &xml[s + e..]), None => xml.to_string() } }
        None => xml.to_string(),
    }
}

fn primer_xml(p: &Primer, id: i64) -> String {
    let mut x = format!("<Primer recentID=\"{id}\" name=\"{}\" sequence=\"{}\">", esc(&p.name), esc(&p.seq.to_ascii_lowercase()));
    for b in &p.binding {
        if b.from < 0 || b.to <= b.from { continue }
        let loc = format!("{}-{}", b.from, b.to - 1);
        let bound = if b.strand < 0 { 1 } else { 0 };
        x.push_str(&format!("<BindingSite location=\"{loc}\" boundStrand=\"{bound}\" annealedBases=\"{}\"><Component hybridizedRange=\"{loc}\" bases=\"{}\"/></BindingSite>", esc(&p.seq.to_ascii_lowercase()), esc(&p.seq.to_ascii_lowercase())));
    }
    x.push_str("</Primer>");
    x
}
fn same_primer(a: &Primer, b: &Primer) -> bool { a.name == b.name && a.seq == b.seq && a.binding == b.binding }
fn primers_packet_xml(doc: &Doc, orig: Option<&str>) -> String {
    let n = doc.seq.len() as i64;
    let mut old: Vec<(Primer, String)> = vec![];
    let mut head = String::from("<?xml version=\"1.0\"?><Primers nextValidID=\"0\"><HybridizationParams minContinuousMatchLen=\"10\" allowMismatch=\"1\" minMeltingTemperature=\"40\" showAdditionalFivePrimeMatches=\"1\" minimumFivePrimeAnnealing=\"15\"/>");
    let mut tail = String::new();
    if let Some(o) = orig {
        head = o.split("<Primer ").next().unwrap_or(o).to_string();
        if let Some(i) = head.find("</Primers>") { head.truncate(i) }
        for (attrs, body) in formats::xml_elements(o, "Primer") {
            let raw = format!("<Primer{attrs}>{body}</Primer>");
            if let Ok(v) = formats::parse_dna_primers(&raw, n, &doc.seq) { if let Some(p) = v.into_iter().next() { old.push((p, raw)) } }
        }
        if let Some(i) = o.rfind("</Primers>") { tail = o[i + 10..].to_string() }
    }
    let mut next = max_recent(orig.unwrap_or("")) + 1;
    let mut body = String::new();
    let mut used = vec![false; old.len()];
    for p in &doc.primers {
        if let Some(i) = (0..old.len()).find(|&i| !used[i] && same_primer(&old[i].0, p)) { used[i] = true; body.push_str(&old[i].1); continue }
        body.push_str(&primer_xml(p, next));
        next += 1;
    }
    let head = set_attr(&head, "nextValidID", &next.to_string());
    format!("{head}{body}</Primers>{tail}")
}

// ---- notes ----

/// Replaces (or with `None` removes, or adds before the end) the element `name` of the notes XML.
fn put_element(xml: &str, name: &str, inner: Option<String>) -> String {
    let find_start = |from: usize| -> Option<usize> {
        let mut at = from;
        while let Some(i) = xml[at..].find(&format!("<{name}")).map(|x| x + at) {
            let c = xml.as_bytes().get(i + 1 + name.len()).copied();
            if matches!(c, Some(b'>') | Some(b' ') | Some(b'/')) { return Some(i) }
            at = i + 1;
        }
        None
    };
    let new = inner.map(|v| format!("<{name}>{v}</{name}>\n"));
    if let Some(i) = find_start(0) {
        let gt = xml[i..].find('>').map(|x| x + i).unwrap_or(i);
        let end = if xml.as_bytes()[gt - 1] == b'/' { gt + 1 } else { xml[gt..].find(&format!("</{name}>")).map(|x| x + gt + name.len() + 3).unwrap_or(gt + 1) };
        let end = if xml[end..].starts_with('\n') { end + 1 } else { end };
        return format!("{}{}{}", &xml[..i], new.unwrap_or_default(), &xml[end..]);
    }
    match (new, xml.rfind("</Notes>")) { (Some(n), Some(i)) => format!("{}{}{}", &xml[..i], n, &xml[i..]), _ => xml.to_string() }
}
fn references_xml(refs: &[Reference]) -> String {
    let mut x = String::from("\n");
    for r in refs {
        let mut a = String::new();
        for (k, v) in [("pubMedID", r.pubmed.as_ref()), ("title", r.title.as_ref().map(|t| t)), ("journal", r.journal.as_ref()), ("authors", r.authors.as_ref())] {
            if let Some(v) = v.filter(|v| !v.is_empty()) { let v = if k == "pubMedID" { esc(v) } else { esc(&html_inner(v)) }; a.push_str(&format!(" {k}=\"{v}\"")) }
        }
        x.push_str(&format!("<Reference{a}/>\n"));
    }
    x
}
fn notes_xml(doc: &Doc, opts: &WriteOpts, orig: Option<&str>) -> String {
    let sg = doc.meta.other.get("snapgene");
    let sgs = |k: &str| sg.and_then(|m| m.get(k)).and_then(Value::as_str).map(str::to_string);
    let mut x = match orig {
        Some(o) => o.to_string(),
        None => {
            let h = fnv(format!("{}\u{1}{}", doc.name, doc.seq).as_bytes());
            let h2 = fnv(format!("{}\u{2}{}", doc.seq, doc.name).as_bytes());
            let uuid = sgs("uuid").unwrap_or_else(|| format!("{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}", h >> 32, h >> 16 & 0xffff, h & 0xfff, h2 & 0xfff, h2 >> 16 & 0xffff_ffff_ffff));
            let date = opts.date.map(|(y, m, d)| format!("{y}.{m}.{d}"));
            let mut s = format!("<Notes>\n<UUID>{}</UUID>\n<Type>{}</Type>\n<ConfirmedExperimentally>0</ConfirmedExperimentally>\n", esc_text(&uuid), esc_text(&sgs("type").unwrap_or_else(|| "Synthetic".into())));
            if let Some(d) = sgs("created").or(date.clone()) { s.push_str(&format!("<Created>{}</Created>\n", esc_text(&d))) }
            if let Some(d) = sgs("lastModified").or(date) { s.push_str(&format!("<LastModified>{}</LastModified>\n", esc_text(&d))) }
            s.push_str(&format!("<CustomMapLabel>{}</CustomMapLabel>\n<UseCustomMapLabel>1</UseCustomMapLabel>\n", esc_text(&sgs("mapLabel").unwrap_or_else(|| doc.name.clone()))));
            if let Some(c) = sgs("createdBy") { s.push_str(&format!("<CreatedBy>{}</CreatedBy>\n", esc_text(&c))) }
            s.push_str("<SequenceClass>UNA</SequenceClass>\n<TransformedInto>unspecified</TransformedInto>\n</Notes>\n");
            s
        }
    };
    let want_html = |v: &Option<String>| v.as_deref().filter(|s| !s.is_empty()).map(html);
    if tag(&x, "Description") != doc.meta.definition.clone().filter(|s| !s.is_empty()) { x = put_element(&x, "Description", want_html(&doc.meta.definition)) }
    if tag(&x, "Comments") != doc.meta.comment.clone().filter(|s| !s.is_empty()) { x = put_element(&x, "Comments", want_html(&doc.meta.comment)) }
    let org = doc.meta.organism.as_ref().and_then(|o| o.name.clone()).filter(|s| !s.is_empty());
    if tag(&x, "Organism") != org { x = put_element(&x, "Organism", org.as_deref().map(esc_text)) }
    let acc = doc.meta.accession.clone().filter(|s| !s.is_empty() && s != ".");
    if tag(&x, "AccessionNumber") != acc { x = put_element(&x, "AccessionNumber", acc.as_deref().map(esc_text)) }
    // references: rewritten only when they differ from what the notes hold
    let mut have = vec![];
    for at in start_tags(&x, "Reference") {
        if let Ok(a) = formats::xml_attrs(&at) { let g = |k: &str| formats::attr_truthy(&a, k).map(formats::plain_text); have.push((g("title"), g("authors"), g("journal"), g("pubMedID"))) }
    }
    let want: Vec<_> = doc.meta.references.iter().flatten().map(|r| (r.title.clone().filter(|s| !s.is_empty()), r.authors.clone().filter(|s| !s.is_empty()), r.journal.clone().filter(|s| !s.is_empty()), r.pubmed.clone().filter(|s| !s.is_empty()))).collect();
    if have != want {
        x = put_element(&x, "References", if want.is_empty() { None } else { Some(references_xml(doc.meta.references.as_ref().unwrap())) });
    }
    x
}

/// Writes the document as a SnapGene file of this kind. A protein can only be written as `.prot`, a nucleotide sequence as `.dna` or `.rna`.
pub fn write(doc: &Doc, kind: Kind, opts: &mut WriteOpts) -> Result<Vec<u8>, String> {
    let protein = doc.molecule == "protein";
    if protein && kind != Kind::Prot { return Err("A protein cannot be saved as a SnapGene .dna or .rna file; save it as .prot.".into()) }
    if !protein && kind == Kind::Prot { return Err("A nucleotide sequence cannot be saved as a SnapGene .prot file; save it as .dna or .rna.".into()) }
    // the packets of the file this came from, when it had the same kind of sequence packet
    let file = doc.meta.other.get("snapgene").and_then(|s| s.get("file")).filter(|f| f["packets"].as_array().is_some_and(|l| l.iter().any(|e| e["t"].as_u64() == Some(kind.seq_packet() as u64))));
    let fresh = |doc: &Doc, opts: &WriteOpts| -> Vec<u8> {
        let mut out = cookie_packet(kind, 13, 11);
        out.extend(packet(kind.seq_packet(), &seq_payload(doc, kind, false)));
        if !doc.features.is_empty() || doc.meta.source.is_some() { out.extend(packet(0x0a, features_packet_xml(doc, kind, None).as_bytes())) }
        if !doc.primers.is_empty() && !protein { out.extend(packet(0x05, primers_packet_xml(doc, None).as_bytes())) }
        out.extend(packet(0x06, notes_xml(doc, opts, None).as_bytes()));
        out
    };
    let Some(file) = file else { return Ok(fresh(doc, opts)) };
    let Some(list) = file["packets"].as_array() else { return Ok(fresh(doc, opts)) };
    let unchanged = file["fp"].as_str() == Some(fingerprint(doc).as_str());
    let seq_changed = file["sfp"].as_str() != Some(format!("{:016x}", fnv(doc.seq.as_bytes())).as_str());
    let raw_of = |e: &Value| -> Option<Vec<u8>> { b64d(e["raw"].as_str()?) };
    // the original XML of the packets that are rebuilt
    let orig_xml = |t: u64| -> Option<String> { list.iter().find(|e| e["t"].as_u64() == Some(t)).and_then(&raw_of).map(|b| formats::decode_utf8(&b)) };
    let (mut out, mut did_seq, mut did_feat, mut did_prim, mut did_note) = (vec![], false, false, false, false);
    // the original feature, primer and notes packets, joined as the reader joins several features packets
    let (o_feat, o_prim, o_note) = (orig_xml(0x0a), orig_xml(0x05), orig_xml(0x06));
    for e in list {
        let t = e["t"].as_u64().unwrap_or(0) as u8;
        if t == 9 && !did_seq && out.is_empty() { out.extend(raw_of(e).map(|b| packet(9, &b)).unwrap_or_else(|| cookie_packet(kind, 13, 11))); continue }
        if t == kind.seq_packet() && !did_seq {
            did_seq = true;
            if let Some(how) = e["seq"].as_str() { out.extend(packet(t, &seq_payload(doc, kind, how == "lower"))) }
            else if seq_changed { out.extend(packet(t, &seq_payload(doc, kind, false))) }
            else if let Some(mut b) = raw_of(e) { if let Some(f) = b.first_mut() { *f = (*f & !1) | (doc.circular && kind != Kind::Prot) as u8 } out.extend(packet(t, &b)) }
            continue
        }
        if t == 0x01 && seq_changed { continue }
        if t == kind.seq_packet() || t == 0x00 && kind == Kind::Dna { continue } // a second sequence packet is not kept
        match t {
            0x0a => {
                if did_feat { continue }
                did_feat = true;
                if unchanged { for e2 in list.iter().filter(|x| x["t"].as_u64() == Some(0x0a)) { if let Some(b) = raw_of(e2) { out.extend(packet(0x0a, &b)) } } }
                else if !doc.features.is_empty() || doc.meta.source.is_some() { out.extend(packet(0x0a, features_packet_xml(doc, kind, o_feat.as_deref()).as_bytes())) }
            }
            0x05 => {
                if did_prim { continue }
                did_prim = true;
                if unchanged { for e2 in list.iter().filter(|x| x["t"].as_u64() == Some(0x05)) { if let Some(b) = raw_of(e2) { out.extend(packet(0x05, &b)) } } }
                else { out.extend(packet(0x05, primers_packet_xml(doc, o_prim.as_deref()).as_bytes())) }
            }
            0x06 => {
                if did_note { continue }
                did_note = true;
                if unchanged { if let Some(b) = raw_of(e) { out.extend(packet(0x06, &b)) } }
                else { out.extend(packet(0x06, notes_xml(doc, opts, o_note.as_deref()).as_bytes())) }
            }
            _ => if let Some(b) = raw_of(e) { out.extend(packet(t, &b)) },
        }
    }
    if out.is_empty() { return Ok(fresh(doc, opts)) }
    if !did_seq { return Ok(fresh(doc, opts)) }
    if !did_feat && (!doc.features.is_empty() || doc.meta.source.is_some()) { out.extend(packet(0x0a, features_packet_xml(doc, kind, None).as_bytes())) }
    if !did_prim && !doc.primers.is_empty() && !protein { out.extend(packet(0x05, primers_packet_xml(doc, None).as_bytes())) }
    if !did_note { out.extend(packet(0x06, notes_xml(doc, opts, None).as_bytes())) }
    Ok(out)
}

/// A SnapGene feature library (`.ftrs`) from library parts: a `.dna`-format file whose sequence is the parts one after another, each
/// marked by a feature (a part read on the reverse strand is stored as its reverse complement, marked reverse). Not checked against SnapGene.
pub fn write_ftrs(entries: &[LibraryEntry]) -> Result<Vec<u8>, String> {
    let (mut seq, mut features) = (String::new(), vec![]);
    for e in entries {
        let s: String = e.seq.chars().filter(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_uppercase();
        if s.is_empty() { continue }
        let from = seq.len() as i64;
        seq.push_str(&s);
        let mut f = Feature::new(&e.type_, &e.name, 1, vec![Part::new(from, seq.len() as i64, 1)], Quals::new());
        f.color = Some(formats::color_for_type(&e.type_).to_string());
        features.push(f);
    }
    if seq.is_empty() { return Err("There are no parts to write.".into()) }
    let doc = formats::make_doc(formats::DocParts { name: Some("Custom Common Features".into()), seq: Some(seq), features, ..Default::default() });
    write(&doc, Kind::Dna, &mut WriteOpts::default())
}

// ───────────────────────── history ─────────────────────────
// SnapGene keeps the earlier states of a construct inside the file. What the five Biopython sample files show (only `looped_feature.dna`
// has any history; the other four have no 0x07 or 0x0B packet at all):
//   * packet 0x07 is the history tree: an XZ stream (not zlib) holding `<HistoryTree>` XML. `<Node>` elements nest; the inner nodes are
//     the ones the outer node was made from. Attributes seen: name, type, seqLen, strandedness, ID, circular, operation, upstream and
//     downstream Modification, resurrectable.
//   * packet 0x0B is one history node: u32 node ID (equals the `ID` attribute), then sub-packets of (type byte, u32 length, data).
//     Seen: 0x1D = XZ of a `<Manipulation>` XML (Redo and Undo action lists), 0x1E = XZ of a run of ordinary packets (0x11, 0x08, 0x05,
//     0x06, 0x0E, 0x1C: a mini `.dna` without the cookie).
//   * packet 0x08 is NOT a history node: in every sample it is `<AdditionalSequenceProperties>` XML.
// The task brief said the node content is zlib; the real files use XZ (LZMA2). Not verified anywhere: a node whose 0x1E stream carries a
// sequence packet (0x00). The sample's only node has none, so its earlier sequence is not stored and `doc` is None for it (the
// sequence is not guessed). Reading with a sequence packet is covered by a hand-made file only.

use std::io::Write;

/// An output sink that refuses to grow past a cap, so a damaged or hostile XZ stream cannot use all memory.
struct Capped { v: Vec<u8>, cap: usize }
impl Write for Capped {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.v.len() + b.len() > self.cap { return Err(std::io::Error::other("too large")) }
        self.v.extend_from_slice(b); Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}
const XZ_CAP: usize = 64 << 20;
fn unxz(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Capped { v: vec![], cap: XZ_CAP };
    let mut r = std::io::BufReader::new(b);
    lzma_rs::xz_decompress(&mut r, &mut out).ok()?;
    Some(out.v)
}

/// What the manipulation XML of a node says (verified: the `<Redo>`/`<Undo>` action lists and the `type` of each action).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Manipulation { pub redo: Vec<String>, pub undo: Vec<String> }

/// One node of the SnapGene history, oldest first in [`history`].
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct HistoryNode {
    /// The `ID` attribute of the tree node (verified).
    pub id: i64,
    /// The nodes this one was made from (the nested `<Node>` elements; that nesting means "made from" is inferred, the sample has one chain).
    pub parents: Vec<i64>,
    /// The node made from this one, when there is one.
    pub child: Option<i64>,
    pub name: String,
    /// `type` attribute: DNA, RNA, protein (verified: "DNA").
    pub kind: String,
    /// `operation` attribute (verified: "changeTopology", "invalid"; "invalid" is what the sample's starting node says).
    pub operation: String,
    pub seq_len: Option<usize>,
    pub circular: Option<bool>,
    pub strandedness: String,
    /// Every attribute of the tree node, as written.
    pub attrs: Vec<(String, String)>,
    /// `LastModified` and `Created` of the node's own notes, when it has stored notes (verified as present in the sample).
    pub modified: Option<String>,
    pub created: Option<String>,
    pub comment: Option<String>,
    pub manipulation: Option<Manipulation>,
    /// The raw manipulation XML.
    pub manipulation_xml: Option<String>,
    /// True when a 0x0B packet with this ID was in the file.
    pub has_data: bool,
    /// The earlier state, when the node stores a sequence. `None` when it does not (see the note above).
    #[serde(skip)]
    pub doc: Option<Doc>,
}

impl HistoryNode {
    /// A small JSON view (no sequence): what the CLI prints.
    pub fn summary(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        let d = match &self.doc {
            Some(d) => json!({"sequenceStored": true, "length": d.seq.len(), "circular": d.circular, "features": d.features.len(), "primers": d.primers.len()}),
            None => json!({"sequenceStored": false, "note": "this node does not store a sequence packet, so the earlier sequence is not available"}),
        };
        if let Some(o) = v.as_object_mut() { o.insert("document".into(), d); }
        v
    }
}

struct RawNode { attrs: Vec<(String, String)>, kids: Vec<usize> }

/// The `<Node>` elements of a history tree, in document order, each with the indexes of the nodes nested in it.
fn tree_nodes(xml: &str) -> Vec<RawNode> {
    let b = xml.as_bytes();
    let (mut out, mut stack, mut i) = (Vec::<RawNode>::new(), Vec::<usize>::new(), 0usize);
    while let Some(p) = xml[i..].find('<').map(|x| x + i) {
        let (mut q, mut end) = (0u8, None);
        for k in p + 1..b.len() {
            let c = b[k];
            if q != 0 { if c == q { q = 0 } } else if c == b'"' || c == b'\'' { q = c } else if c == b'>' { end = Some(k); break }
        }
        let Some(e) = end else { break };
        let t = &xml[p + 1..e];
        i = e + 1;
        if t == "/Node" { stack.pop(); continue }
        let Some(rest) = t.strip_prefix("Node") else { continue };
        if !rest.starts_with(|c: char| c.is_whitespace() || c == '/') && !rest.is_empty() { continue }
        let selfclose = rest.ends_with('/');
        let attrs = formats::xml_attrs(rest.trim_end_matches('/')).unwrap_or_default();
        let idx = out.len();
        if idx > 100_000 || stack.len() > 1000 { break }
        out.push(RawNode { attrs, kids: vec![] });
        if let Some(&par) = stack.last() { out[par].kids.push(idx) }
        if !selfclose { stack.push(idx) }
    }
    out
}

fn attr_of<'a>(a: &'a [(String, String)], k: &str) -> Option<&'a str> { formats::attr(a, k) }

/// The sub-packets of a 0x0B node body (after the 4-byte ID): (type, data).
fn sub_packets(b: &[u8]) -> Vec<(u8, &[u8])> {
    let (mut out, mut p) = (vec![], 0usize);
    while p + 5 <= b.len() {
        let len = u32::from_be_bytes([b[p + 1], b[p + 2], b[p + 3], b[p + 4]]) as usize;
        let Some(end) = (p + 5).checked_add(len).filter(|&e| e <= b.len()) else { break };
        out.push((b[p], &b[p + 5..end]));
        p = end;
    }
    out
}

fn actions(xml: &str, section: &str) -> Vec<String> {
    let Some((_, body)) = formats::xml_elements(xml, section).into_iter().next() else { return vec![] };
    start_tags(&body, "Action").iter().filter_map(|t| formats::xml_attrs(t).ok().and_then(|a| attr_of(&a, "type").map(str::to_string))).collect()
}

/// The history of a SnapGene file from its packets: `cookie` is the file's 19-byte cookie packet, `pk` every packet as (type, body).
fn history_from(cookie_bytes: &[u8], pk: &[(u8, &[u8])]) -> Vec<HistoryNode> {
    let Some(tree_xml) = pk.iter().find(|p| p.0 == 0x07).and_then(|p| unxz(p.1)).map(|v| formats::decode_utf8(&v)) else { return vec![] };
    let raw = tree_nodes(&tree_xml);
    // the stored data of each node, by ID
    let mut data: std::collections::HashMap<i64, (Option<String>, Option<Vec<u8>>)> = Default::default();
    for (t, body) in pk {
        if *t != 0x0B || body.len() < 4 { continue }
        let id = u32::from_be_bytes([body[0], body[1], body[2], body[3]]) as i64;
        let (mut man, mut stream) = (None, None);
        for (st, sd) in sub_packets(&body[4..]) {
            match st {
                0x1D => man = unxz(sd).map(|v| formats::decode_utf8(&v)),
                0x1E => stream = unxz(sd),
                _ => {}
            }
        }
        data.insert(id, (man, stream));
    }
    let ids: Vec<i64> = raw.iter().enumerate().map(|(i, n)| attr_of(&n.attrs, "ID").and_then(|s| s.trim().parse().ok()).unwrap_or(-(i as i64) - 1)).collect();
    let mut parent_of = vec![None; raw.len()];
    for (i, n) in raw.iter().enumerate() { for &k in &n.kids { parent_of[k] = Some(i) } }
    // oldest first: a node comes after the nodes it was made from
    let mut order = vec![];
    fn visit(i: usize, raw: &[RawNode], order: &mut Vec<usize>, depth: usize) { if depth > 1100 { return } for &k in &raw[i].kids { visit(k, raw, order, depth + 1) } order.push(i) }
    for i in 0..raw.len() { if parent_of[i].is_none() { visit(i, &raw, &mut order, 0) } }
    let mut out = vec![];
    for i in order {
        let a = &raw[i].attrs;
        let mut n = HistoryNode {
            id: ids[i], parents: raw[i].kids.iter().map(|&k| ids[k]).collect(), child: parent_of[i].map(|p| ids[p]),
            name: attr_of(a, "name").unwrap_or("").into(), kind: attr_of(a, "type").unwrap_or("").into(), operation: attr_of(a, "operation").unwrap_or("").into(),
            seq_len: attr_of(a, "seqLen").and_then(|s| s.parse().ok()), circular: attr_of(a, "circular").map(|s| s == "1" || s == "true"),
            strandedness: attr_of(a, "strandedness").unwrap_or("").into(), attrs: a.clone(), ..Default::default()
        };
        if let Some((man, stream)) = data.get(&ids[i]) {
            n.has_data = true;
            if let Some(m) = man { n.manipulation = Some(Manipulation { redo: actions(m, "Redo"), undo: actions(m, "Undo") }); n.manipulation_xml = Some(m.clone()); }
            if let Some(s) = stream {
                let mut stream_pk = vec![];
                let (mut p, mut ok) = (0usize, true);
                while p + 5 <= s.len() {
                    let len = u32::from_be_bytes([s[p + 1], s[p + 2], s[p + 3], s[p + 4]]) as usize;
                    match (p + 5).checked_add(len).filter(|&e| e <= s.len()) { Some(e) => { stream_pk.push((s[p], p + 5, e)); p = e } None => { ok = false; break } }
                }
                let _ = ok;
                for &(t, a0, e) in &stream_pk {
                    if t == 0x06 {
                        let xml = text(s, a0, e);
                        n.modified = tag(&xml, "LastModified"); n.created = tag(&xml, "Created"); n.comment = tag(&xml, "Comments");
                    }
                }
                if stream_pk.iter().any(|p| matches!(p.0, 0x00 | 0x20 | 0x15)) {
                    let mut file = if cookie_bytes.len() == 19 { cookie_bytes.to_vec() } else { cookie_packet(Kind::Dna, 13, 11) };
                    file.extend_from_slice(&s[..stream_pk.last().map(|p| p.2).unwrap_or(0)]);
                    n.doc = read(&file).ok().map(|mut d| { d.meta.other.remove("snapgene"); d });
                }
            }
        }
        out.push(n);
    }
    out
}

/// The history of a SnapGene file, oldest node first (the file's current state is not a node: the newest entry is the state just before it).
/// Never panics; a file without history gives an empty list; bytes that are not a SnapGene file are an error.
pub fn history(bytes: &[u8]) -> Result<Vec<HistoryNode>, String> {
    if cookie(bytes).is_none() { return Err("This is not a SnapGene file.".into()) }
    let pk = packets(bytes)?;
    let list: Vec<(u8, &[u8])> = pk.iter().map(|&(t, a, e)| (t, &bytes[a..e])).collect();
    Ok(history_from(&bytes[..19], &list))
}

/// The same from a document read from a SnapGene file (it keeps the file's packets in `meta.snapgene.file`); empty for any other document.
pub fn history_of_doc(doc: &Doc) -> Vec<HistoryNode> {
    let Some(f) = doc.meta.other.get("snapgene").and_then(|s| s.get("file")) else { return vec![] };
    let Some(list) = f.get("packets").and_then(Value::as_array) else { return vec![] };
    let owned: Vec<(u8, Vec<u8>)> = list.iter().filter_map(|e| Some((e.get("t")?.as_u64()? as u8, b64d(e.get("raw")?.as_str()?)?))).collect();
    let pk: Vec<(u8, &[u8])> = owned.iter().map(|(t, b)| (*t, b.as_slice())).collect();
    let ck = f.get("cookie").and_then(Value::as_array).filter(|c| c.len() == 3).map(|c| { let g = |i: usize| c[i].as_u64().unwrap_or(0) as u16; (g(0), g(1), g(2)) });
    let cookie_bytes = ck.map(|(k, e, i)| { let mut b = vec![9, 0, 0, 0, 14]; b.extend_from_slice(b"SnapGene"); for x in [k, e, i] { b.extend_from_slice(&x.to_be_bytes()) } b }).unwrap_or_default();
    history_from(&cookie_bytes, &pk)
}

/// A small hand-made SnapGene file with a two-step history whose first node stores its sequence (no real file with that was available).
/// For the screenshot scene and tests only; SnapGene did not write it.
#[doc(hidden)]
pub fn hand_made_history_file() -> Vec<u8> {
    fn pk(t: u8, d: &[u8]) -> Vec<u8> { packet(t, d) }
    fn xz(d: &[u8]) -> Vec<u8> { let mut o = vec![]; let _ = lzma_rs::xz_compress(&mut std::io::BufReader::new(d), &mut o); o }
    let early = "GAATTCGGATCCAAGCTTGCATGCCTGCAGGTCGACTCTAGAGGATCCCCGGGTACCGAGCTCGAATTC";
    let now = format!("{early}GTTTAAACGCGGCCGCTTAATTAA");
    let flags = |circ: bool| if circ { 3u8 } else { 2 };
    let notes = |when: &str, c: &str| format!("<Notes><Created UTC=\"09:00:00\">2026.3.2</Created><LastModified UTC=\"09:30:00\">{when}</LastModified><Comments>{c}</Comments></Notes>");
    let mut s0 = vec![flags(true)]; s0.extend(early.bytes());
    let stream0 = [pk(0, &s0), pk(6, notes("2026.3.2", "pUC-like backbone, before the fragment was added").as_bytes())].concat();
    let node0 = [0u32.to_be_bytes().to_vec(), pk(0x1d, &xz(b"<Manipulation><Redo><Action type=\"INSERT\"/></Redo><Undo><Action type=\"DELETE\"/></Undo></Manipulation>")), pk(0x1e, &xz(&stream0))].concat();
    let mut s1 = vec![flags(false)]; s1.extend(early.bytes());
    let stream1 = [pk(0, &s1), pk(6, notes("2026.3.3", "linearised for the insert").as_bytes())].concat();
    let node1 = [1u32.to_be_bytes().to_vec(), pk(0x1d, &xz(b"<Manipulation><Redo><Action type=\"REPLACE\"/></Redo><Undo/></Manipulation>")), pk(0x1e, &xz(&stream1))].concat();
    let tree = xz(format!("<HistoryTree><Node name=\"pDemo.dna\" type=\"DNA\" seqLen=\"{}\" strandedness=\"double\" ID=\"2\" circular=\"1\" operation=\"insertFragment\"><Node name=\"pDemo.dna\" type=\"DNA\" seqLen=\"{}\" strandedness=\"double\" ID=\"1\" circular=\"0\" operation=\"linearize\"><Node name=\"pDemo.dna\" type=\"DNA\" seqLen=\"{}\" strandedness=\"double\" ID=\"0\" circular=\"1\" operation=\"invalid\"/></Node></Node></HistoryTree>", now.len(), early.len(), early.len()).as_bytes());
    let mut sn = vec![flags(true)]; sn.extend(now.bytes());
    [cookie_packet(Kind::Dna, 13, 11), pk(0, &sn), pk(7, &tree), pk(0x0b, &node0), pk(0x0b, &node1), pk(6, notes("2026.3.4", "current").as_bytes())].concat()
}
