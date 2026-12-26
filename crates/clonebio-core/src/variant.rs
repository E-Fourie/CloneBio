//! What a sequence change does to a coding feature. Port of `main:app/js/core/variant.js`.
//!
//! A change is `{ pos, ref, alt }` with `pos` 0-based on the record, `ref` the bases there now and `alt` the bases that replace them
//! (either may be empty). The coding sequence is read through `gencode` (joins, strands, codon_start,
//! transl_table), the change is made on the coding sequence, and the old and new proteins are compared. Records and features are JSON
//! values, like the plain objects the JS reads; sequences are ASCII.

use crate::align::jsnum;
use serde::Serialize;
use serde_json::{json, Value};

pub const SO_STATUS: &str = "verified 2026-11-18 against so-simple.obo (data-version 2026-08-07)";

/// The Sequence Ontology identifier of a consequence name.
pub fn so(name: &str) -> Option<&'static str> {
    Some(match name {
        "synonymous_variant" => "SO:0001819", "missense_variant" => "SO:0001583", "stop_gained" => "SO:0001587", "stop_lost" => "SO:0001578",
        "start_lost" => "SO:0002012", "frameshift_variant" => "SO:0001589", "inframe_insertion" => "SO:0001821", "inframe_deletion" => "SO:0001822",
        "inframe_indel" => "SO:0001820",
        _ => return None,
    })
}

// ── the coding sequence, read through `gencode` ──
// These adapters take the plain JSON the module works on and give `gencode` its typed feature; the sequences stay bytes here.
mod gencode {
    use super::*;
    use crate::gencode as real;

    pub use real::CdsPart;
    pub struct Cds { pub seq: Vec<u8>, pub parts: Vec<CdsPart> }

    /// A table number as `gencode` takes it: a whole number, or the JS error naming the number as given.
    fn id(table: f64) -> Result<i64, String> {
        if table.is_finite() && table.fract() == 0.0 { return Ok(table as i64) }
        Err(format!("There is no genetic code table {} here. Tables 1 to 6, 9 to 16 and 21 to 25 are available.", jsnum::to_string(table)))
    }

    pub fn translate(seq: &[u8], table: f64) -> Result<Vec<u8>, String> {
        real::translate(&String::from_utf8_lossy(seq), &real::TranslateOpts { table: id(table)?, ..Default::default() }).map(String::into_bytes)
    }

    pub fn is_start(codon: &[u8], table: f64) -> Result<bool, String> { real::is_start(&String::from_utf8_lossy(codon), id(table)?) }

    fn int(v: Option<&Value>) -> i64 { v.and_then(|x| x.as_f64()).map_or(0, |x| x as i64) }

    /// A qualifier's first value as the JS reads it: text that is not empty, or a number that is not zero.
    fn qual(f: &Value, k: &str) -> Option<String> {
        let v = f.get("qualifiers")?.get(k)?.get(0)?;
        match v { Value::String(s) if !s.is_empty() => Some(s.clone()), Value::Number(n) if n.as_f64() != Some(0.0) => Some(jsnum::to_string(n.as_f64().unwrap())), _ => None }
    }

    fn feature(f: &Value) -> real::Feature {
        let mut locations = Vec::new();
        if let Some(Value::Array(locs)) = f.get("locations") {
            for p in locs { locations.push(real::Part { from: int(p.get("from")), to: int(p.get("to")), strand: p.get("strand").and_then(|s| s.as_f64()).map(|s| s as i64) }) }
        }
        let mut qualifiers = std::collections::BTreeMap::new();
        for k in ["transl_table", "codon_start"] { if let Some(q) = qual(f, k) { qualifiers.insert(k.to_string(), vec![q]); } }
        real::Feature { strand: f.get("strand").and_then(|s| s.as_f64()).map(|s| s as i64), locations, qualifiers }
    }

    pub struct Translated { pub protein: Vec<u8>, pub dna: Vec<u8>, pub table: f64, pub codon_start: usize, pub start_ok: bool, pub split_codons: Vec<usize>, pub cds: Cds }

    pub fn translate_cds(doc_seq: &[u8], f: &Value, opt_table: Option<f64>) -> Result<Translated, String> {
        let t = real::translate_cds(&String::from_utf8_lossy(doc_seq), &feature(f), match opt_table { Some(t) => Some(id(t)?), None => None })?;
        Ok(Translated {
            protein: t.protein.into_bytes(), dna: t.dna.into_bytes(), table: t.table as f64, codon_start: t.codon_start as usize, start_ok: t.start_ok,
            split_codons: t.split_codons.iter().map(|c| *c as usize).collect(), cds: Cds { seq: t.cds.seq.into_bytes(), parts: t.cds.parts },
        })
    }
}

fn aa3(a: u8) -> String {
    if a == b'*' { return "Ter".into() }
    match crate::dna::AA3.iter().find(|(k, _)| k.as_bytes()[0] == a) { Some((_, v)) => v.to_string(), None => (a as char).to_string() }
}

/// What a change does to one coding feature.
#[derive(Clone, Debug, Serialize)]
pub struct Effect {
    pub consequence: String,
    pub so: Option<String>,
    pub region: String,
    #[serde(rename = "cdsPos")]
    pub cds_pos: Option<i64>,
    #[serde(rename = "aaPos")]
    pub aa_pos: Option<usize>,
    #[serde(rename = "refCodon")]
    pub ref_codon: Option<String>,
    #[serde(rename = "altCodon")]
    pub alt_codon: Option<String>,
    #[serde(rename = "refAa")]
    pub ref_aa: Option<String>,
    #[serde(rename = "altAa")]
    pub alt_aa: Option<String>,
    pub hgvs: Option<String>,
    #[serde(rename = "refMatches")]
    pub ref_matches: bool,
    pub notes: Vec<String>,
    pub protein: String,
    #[serde(rename = "newProtein")]
    pub new_protein: String,
}

/// A change as the caller writes it. `ref_` and `alt` are `None` when the JS object has no such field.
#[derive(Clone, Debug, Default)]
pub struct Change { pub pos: f64, pub ref_: Option<String>, pub alt: Option<String> }

impl Change {
    /// Reads `{ pos, ref, alt }` from a JSON object.
    pub fn from_value(v: &Value) -> Change {
        Change { pos: v.get("pos").and_then(|x| x.as_f64()).unwrap_or(f64::NAN), ref_: v.get("ref").and_then(|x| x.as_str()).map(String::from), alt: v.get("alt").and_then(|x| x.as_str()).map(String::from) }
    }
}

/// Removes the bases the two alleles share at the start, then at the end. Returns `(pos, ref, alt)`, upper case.
pub fn trim(pos: i64, ref_: &str, alt: &str) -> (i64, String, String) {
    let (mut r, mut a): (Vec<char>, Vec<char>) = (ref_.to_uppercase().chars().collect(), alt.to_uppercase().chars().collect());
    let mut pos = pos;
    let mut k = 0;
    while k < r.len() && k < a.len() && r[k] == a[k] { k += 1 }
    r.drain(..k); a.drain(..k); pos += k as i64;
    let mut b = 0;
    while b < r.len() && b < a.len() && r[r.len() - 1 - b] == a[a.len() - 1 - b] { b += 1 }
    if b > 0 { r.truncate(r.len() - b); a.truncate(a.len() - b) }
    (pos, r.into_iter().collect(), a.into_iter().collect())
}

fn rc(s: &[u8]) -> Vec<u8> { crate::dna::reverse_complement(std::str::from_utf8(s).unwrap_or("")).into_bytes() }
fn text(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }
fn all_in(s: &str, set: &str) -> bool { s.chars().all(|c| set.contains(c)) }

/// The effect of `variant` on the coding feature `f` of `doc` (a record with `seq`). `table` overrides the feature's transl_table.
pub fn effect(doc: &Value, f: &Value, variant: &Change, table: Option<f64>) -> Result<Effect, String> {
    let mut notes: Vec<String> = Vec::new();
    let mut base = Effect {
        consequence: String::new(), so: None, region: "cds".into(), cds_pos: None, aa_pos: None, ref_codon: None, alt_codon: None, ref_aa: None, alt_aa: None,
        hgvs: None, ref_matches: true, notes: Vec::new(), protein: String::new(), new_protein: String::new(),
    };
    let ref0 = variant.ref_.clone().unwrap_or_default().to_uppercase();
    let alt0 = variant.alt.clone().unwrap_or_default().to_uppercase();
    let doc_seq: Vec<u8> = doc.get("seq").and_then(|s| s.as_str()).unwrap_or("").bytes().collect();
    if !all_in(&ref0, "ACGTN") || !all_in(&alt0, "ACGTN") { return Err("A change is written with the bases A, C, G, T and N only.".into()) }
    let p = variant.pos;
    if !(p.is_finite() && p.fract() == 0.0) || p < 0.0 || p + ref0.chars().count() as f64 > doc_seq.len() as f64 { return Err("The change lies outside the sequence.".into()) }
    let pos0 = p as i64;
    let actual = text(&doc_seq[pos0 as usize..pos0 as usize + ref0.len()]).to_uppercase();
    if !ref0.is_empty() && actual != ref0 {
        base.ref_matches = false;
        notes.push(format!("The bases written as \"now\" ({ref0}) are not the bases in the sequence at that place ({actual})."));
    }
    let (vpos, vref, valt) = trim(pos0, &ref0, &alt0);
    if vref.is_empty() && valt.is_empty() {
        notes.push("The change leaves the sequence as it was.".into());
        base.notes = notes;
        base.consequence = "synonymous_variant".into(); base.so = so("synonymous_variant").map(String::from); base.region = "none".into();
        return Ok(base);
    }
    let t = gencode::translate_cds(&doc_seq, f, table)?;
    let (cds, cs) = (&t.cds, t.codon_start);
    base.protein = text(&t.protein);
    let len = vref.len() as i64;
    let in_part = cds.parts.iter().find(|q| if len > 0 { vpos >= q.from && vpos + len <= q.to } else { vpos > q.from && vpos < q.to });
    let Some(in_part) = in_part else {
        let overlaps = cds.parts.iter().any(|q| if len > 0 { vpos < q.to && vpos + len > q.from } else { vpos == q.from || vpos == q.to });
        if overlaps {
            notes.push("The change touches the edge of a part of the feature or spans a join, so its effect on the protein is not worked out here.".into());
            base.notes = notes; base.region = "junction".into(); base.consequence = "spans_junction".into();
            return Ok(base);
        }
        let between = !cds.parts.is_empty() && vpos >= cds.parts.iter().map(|q| q.from).min().unwrap() && vpos <= cds.parts.iter().map(|q| q.to).max().unwrap();
        notes.push(if between { "The change lies between two parts of the feature (an intron).".into() } else { "The change lies outside the feature.".into() });
        base.notes = notes;
        let r = if between { "intron" } else { "outside" };
        base.region = r.into(); base.consequence = r.into();
        return Ok(base);
    };
    // the change on the coding strand
    let minus = in_part.strand == -1;
    let at = if minus { in_part.offset as i64 + (in_part.to - (vpos + len)) } else { in_part.offset as i64 + (vpos - in_part.from) };
    let (ref_c, alt_c): (Vec<u8>, Vec<u8>) = if minus { (rc(vref.as_bytes()), rc(valt.as_bytes())) } else { (vref.clone().into_bytes(), valt.clone().into_bytes()) };
    let atu = at as usize;
    let mut edited: Vec<u8> = cds.seq[..atu.min(cds.seq.len())].to_vec();
    edited.extend(&alt_c);
    if atu + ref_c.len() < cds.seq.len() { edited.extend(&cds.seq[atu + ref_c.len()..]) }
    base.cds_pos = Some(at - (cs as i64 - 1) + 1);
    if at < cs as i64 - 1 {
        notes.push("The change is in the bases before codon_start, which are not translated.".into());
        base.notes = notes; base.region = "before_start".into(); base.consequence = "outside".into(); base.cds_pos = None;
        return Ok(base);
    }
    let coding_new: Vec<u8> = edited[cs - 1..].to_vec();
    let coding_old = &t.dna;
    let new_protein = gencode::translate(&coding_new, t.table)?;
    base.new_protein = text(&new_protein);
    let shift = alt_c.len() as i64 - ref_c.len() as i64;
    let codon_index = ((at - (cs as i64 - 1)) as f64 / 3.0).floor() as usize;
    base.aa_pos = Some(codon_index + 1);
    let slice3 = |v: &[u8]| -> Vec<u8> { let a = (codon_index * 3).min(v.len()); v[a..(a + 3).min(v.len())].to_vec() };
    let (old_codon, new_codon) = (slice3(coding_old), slice3(&coding_new));
    base.ref_codon = if old_codon.len() == 3 { Some(text(&old_codon)) } else { None };
    base.alt_codon = if new_codon.len() == 3 { Some(text(&new_codon)) } else { None };
    let old_aa = t.protein.get(codon_index).copied();
    let new_aa = new_protein.get(codon_index).copied();
    base.ref_aa = old_aa.map(|c| (c as char).to_string());
    base.alt_aa = new_aa.map(|c| (c as char).to_string());
    // the first residue that differs, and whether an early stop appears
    let mut first = 0;
    while first < t.protein.len() && first < new_protein.len() && t.protein[first] == new_protein[first] { first += 1 }
    let old_stop = t.protein.iter().position(|c| *c == b'*').map_or(-1, |x| x as i64);
    let new_stop = new_protein.iter().position(|c| *c == b'*').map_or(-1, |x| x as i64);
    // an in-frame insertion or deletion moves the old stop by shift/3 codons; a stop earlier than that place is a new one
    let expected_stop = if old_stop >= 0 && shift % 3 == 0 { old_stop + shift / 3 } else { old_stop };
    let gained_stop = new_stop >= 0 && (expected_stop < 0 || new_stop < expected_stop);
    let start_touched = codon_index == 0 && t.start_ok && !gencode::is_start(&new_codon, t.table)?;
    let c = if start_touched { "start_lost" }
        else if shift % 3 != 0 { "frameshift_variant" }
        else if gained_stop { "stop_gained" }
        else if shift == 0 && old_stop >= 0 && codon_index as i64 == old_stop && new_protein.get(old_stop as usize).copied() != Some(b'*') { "stop_lost" }
        else if shift == 0 { if t.protein == new_protein { "synonymous_variant" } else { "missense_variant" } }
        else if ref_c.is_empty() { "inframe_insertion" } else if alt_c.is_empty() { "inframe_deletion" } else { "inframe_indel" };
    base.consequence = c.into();
    base.so = so(c).map(String::from);
    let q = |o: Option<u8>| aa3(o.unwrap_or(b'?'));
    let p = format!("{}{}", q(old_aa), codon_index + 1);
    let first_aa = q(t.protein.get(first).copied());
    base.hgvs = Some(match c {
        "synonymous_variant" => format!("p.{p}="),
        "missense_variant" => format!("p.{p}{}", q(new_aa)),
        "stop_gained" => if shift == 0 { format!("p.{p}Ter") } else { format!("p.{first_aa}{}fs", first + 1) },
        "start_lost" => "p.Met1?".into(),
        "frameshift_variant" => format!("p.{first_aa}{}fs", first + 1),
        "stop_lost" => format!("p.Ter{}{}ext", codon_index + 1, q(new_aa)),
        _ => format!("p.{first_aa}{}(in-frame change)", first + 1),
    });
    if c == "frameshift_variant" && new_stop >= 0 {
        notes.push(format!("The new reading frame ends at a stop after {} residues (the original protein has {}).", new_stop, if old_stop >= 0 { old_stop } else { t.protein.len() as i64 }));
    }
    if in_part.offset != 0 && t.split_codons.contains(&codon_index) { notes.push("This codon is split across a join in the feature.".into()) }
    base.notes = notes;
    Ok(base)
}

/// One effect for every CDS feature the change touches: `[{ feature, effect }]`.
pub fn effects_on_doc(doc: &Value, variant: &Change, table: Option<f64>) -> Result<Value, String> {
    let mut out = Vec::new();
    if let Some(Value::Array(features)) = doc.get("features") {
        for f in features {
            if f.get("type") != Some(&json!("CDS")) { continue }
            let e = effect(doc, f, variant, table)?;
            if e.consequence == "outside" { continue }
            out.push(json!({ "feature": f, "effect": e }));
        }
    }
    Ok(Value::Array(out))
}

/// VCF records to changes on a record (0-based). Records on other sequences, symbolic and breakend alleles and `*` are listed in `skipped`.
pub fn from_vcf(records: &Value, chrom: Option<&str>) -> Value {
    let (mut variants, mut skipped) = (Vec::new(), Vec::new());
    for r in records.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let rchrom = r.get("chrom").and_then(|c| c.as_str()).unwrap_or("");
        if let Some(c) = chrom { if !c.is_empty() && rchrom != c { skipped.push(json!({ "record": r, "why": format!("another sequence ({rchrom})") })); continue } }
        for a in r.get("alt").and_then(|a| a.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
            let text = a.get("text").and_then(|t| t.as_str()).unwrap_or("");
            if a.get("kind") != Some(&json!("sequence")) { skipped.push(json!({ "record": r, "why": format!("the allele {text} is not a base string") })); continue }
            let id = r.get("id").and_then(|i| i.as_array()).map(|i| i.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect::<Vec<_>>().join(";")).unwrap_or_default();
            variants.push(json!({ "pos": r.get("pos").and_then(|p| p.as_f64()).unwrap_or(f64::NAN) - 1.0, "ref": r.get("ref"), "alt": text, "id": if id.is_empty() { Value::Null } else { json!(id) }, "source": "vcf" }));
        }
    }
    json!({ "variants": variants, "skipped": skipped })
}
