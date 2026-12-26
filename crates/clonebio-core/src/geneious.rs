//! Geneious documents: a `.geneious` archive (a ZIP holding one XML document per sequence) or a single XML document.
//!
//! Read only, and read as pStash's `parseGeneious` reads it (MIT, see NOTICE.md): the document's direct children `name`, `description`,
//! `charSequence` and `isCircular`; `sequenceAnnotations/annotation` with `name`, `type`, `interval`s (`minimumIndex` and
//! `maximumIndex`, counted from 1 and inclusive, and a `direction`) and `qualifier`s (`name`, `value`; a `.color` or `color` one is
//! the colour). A primer annotation also becomes a primer, its 5' extension (`5' extension`) put in front of the bound sequence.
//!
//! CAUTION: no real Geneious file was available to check these element names against (Geneious's own format is not published, and
//! pStash's tests are hand-made); the reader is tested on hand-made documents only. Writing `.geneious` is not offered for the same
//! reason: Geneious opens GenBank and FASTA.

use crate::archive;
use crate::formats::{make_doc, Binding, Doc, DocParts, Feature, Meta, Part, Primer, Quals};
use crate::xmlmini::{self, Node};
use crate::{dna, so};
use serde_json::json;

pub fn looks_like_geneious_xml(text: &str) -> bool { let h: String = text.chars().take(2048).collect(); h.contains("<geneiousDocument") || h.contains("<charSequence") }

fn one_doc(root: &Node, entry: &str) -> Option<Doc> {
    let letters = root.child_text("charSequence").or_else(|| root.find("charSequence").map(|n| n.text.trim().to_string()))?;
    let seq = dna::clean_dna(&letters.replace(['U', 'u'], "T")).seq;
    if seq.is_empty() { return None }
    let stem = entry.rsplit('/').next().unwrap_or(entry);
    let stem = stem.rsplit_once('.').map_or(stem, |x| x.0);
    let name = root.child_text("name").filter(|n| !n.is_empty()).unwrap_or_else(|| if stem.is_empty() { "Geneious sequence".into() } else { stem.to_string() });
    let circular = root.child_text("isCircular").is_some_and(|t| t.eq_ignore_ascii_case("true"));
    let n = seq.len() as i64;
    let mut features = vec![];
    let mut primers = vec![];
    let mut anns = vec![];
    if let Some(sa) = root.find("sequenceAnnotations") { sa.find_all("annotation", &mut anns) } else { root.find_all("annotation", &mut anns) }
    for a in anns {
        let aname = a.child_text("name").filter(|x| !x.is_empty()).unwrap_or_default();
        let raw_type = a.child_text("type").filter(|x| !x.is_empty()).unwrap_or_else(|| "misc_feature".into());
        let key = so::key_for_term(&raw_type);
        let ty = if raw_type.to_ascii_lowercase().contains("primer") { "primer_bind".to_string() } else { key };
        let mut parts = vec![];
        let mut strand = 1;
        let mut ivs = vec![];
        a.find_all("interval", &mut ivs);
        for iv in ivs {
            let dir = iv.child_text("direction").unwrap_or_default().to_ascii_lowercase();
            if matches!(dir.as_str(), "righttoleft" | "reverse" | "-1") { strand = -1 } else if matches!(dir.as_str(), "none" | "0") { strand = 0 }
            let (Some(lo), Some(hi)) = (iv.child_text("minimumIndex").and_then(|t| t.parse::<i64>().ok()), iv.child_text("maximumIndex").and_then(|t| t.parse::<i64>().ok())) else { continue };
            if lo >= 1 && hi >= lo && hi <= n { parts.push(Part::new(lo - 1, hi, strand)) }
        }
        if parts.is_empty() { continue }
        for p in &mut parts { p.strand = strand }
        let mut q = Quals::new();
        let mut colour = a.child_text("color").filter(|c| !c.is_empty());
        let mut qn = vec![];
        a.find_all("qualifier", &mut qn);
        for qq in qn {
            let (Some(k), Some(v)) = (qq.child_text("name"), qq.child("value").map(|v| v.text.trim().to_string())) else { continue };
            let k: String = k.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
            if k.is_empty() || k.starts_with('_') { continue }
            if k == ".color" || k == "color" { colour = Some(v); continue }
            q.push(&k, v);
        }
        if !aname.is_empty() { q.set("label", vec![aname.clone()]) }
        let mut f = Feature::new(&ty, &aname, strand, parts.clone(), q.clone());
        f.color = colour.as_deref().and_then(crate::ape::resolve_colour);
        if ty == "primer_bind" {
            let ext5 = q.first("5' extension").unwrap_or("").chars().filter(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_uppercase();
            let bound = q.first("binding region").map(|s| s.chars().filter(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_uppercase()).filter(|s| !s.is_empty()).unwrap_or_else(|| {
                let (a0, b0) = (parts[0].from as usize, parts.last().unwrap().to as usize);
                let s = &seq[a0..b0];
                if strand < 0 { dna::reverse_complement(s) } else { s.to_string() }
            });
            primers.push(Primer { name: aname.clone(), seq: format!("{ext5}{bound}"), binding: vec![Binding { from: parts[0].from, to: parts.last().unwrap().to - 1, strand: if strand < 0 { -1 } else { 1 } }] });
        }
        features.push(f);
    }
    let mut meta = Meta::default();
    meta.definition = root.child_text("description").filter(|d| !d.is_empty());
    let mut d = make_doc(DocParts { name: Some(name), molecule: Some("DNA".into()), seq: Some(seq), circular, features, primers, meta });
    d.other.insert("geneious".into(), json!({ "entry": entry, "folder": entry.rsplit_once('/').map_or("", |x| x.0) }));
    Some(d)
}

/// Reads one XML document.
pub fn read_xml(text: &str, entry: &str) -> Result<Vec<Doc>, String> {
    let root = xmlmini::parse(text)?;
    Ok(one_doc(&root, entry).into_iter().collect())
}

/// Reads a `.geneious` archive (or a bare XML document). Entries that are not sequence documents are skipped.
pub fn read(bytes: &[u8]) -> Result<Vec<Doc>, String> {
    let mut docs = vec![];
    if archive::is_zip(bytes) {
        let z = archive::read_zip(bytes)?;
        for e in z.entries {
            let lower = e.path.to_ascii_lowercase();
            if !(lower.ends_with(".geneious") || lower.ends_with(".xml")) { continue }
            let text = String::from_utf8_lossy(&e.data).into_owned();
            if let Ok(mut d) = read_xml(&text, &e.path) { docs.append(&mut d) }
        }
    } else {
        docs = read_xml(&String::from_utf8_lossy(bytes), "document.geneious")?;
    }
    if docs.is_empty() { return Err("No Geneious sequence document was found in this file.".into()) }
    Ok(docs)
}
