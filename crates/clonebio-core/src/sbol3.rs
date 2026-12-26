//! SBOL 3 (Synthetic Biology Open Language, https://sbolstandard.org/, specification 3.0/3.1) in RDF/XML: read and write the parts that
//! describe a DNA, RNA or protein record: `Component` (name, description, type, topology), its `Sequence` (elements and encoding),
//! `SequenceFeature` and `SubComponent` features with `Range` locations (1-based, inclusive; orientation `inline` or
//! `reverseComplement`), and roles as Sequence Ontology terms. Anything else in a file (Interface, Constraint, Collection ...)
//! is not read and is counted in the warnings.
//!
//! Identifiers used (as written by pySBOL3 1.2, which the tests use as the oracle): namespace `http://sbols.org/v3#`; types
//! `https://identifiers.org/SBO:0000251` (DNA), `SBO:0000250` (RNA), `SBO:0000252` (protein); topology `SO:0000987` linear and
//! `SO:0000988` circular; encodings `https://identifiers.org/edam:format_1207` (IUPAC DNA/RNA) and `edam:format_1208` (IUPAC protein).
//! Both `http` and `https` forms of an identifiers.org address are read.
//! Roles go through the Sequence Ontology table of `so.rs` (verified there); a role with no row there becomes `misc_feature`.

use crate::formats::{make_doc, Doc, DocParts, Feature, Part, Quals};
use crate::rdfxml::{self, Term, Triple, RDF};
use crate::{dna, so};
use std::collections::{BTreeMap, HashMap};

pub const NS: &str = "http://sbols.org/v3#";
const IDS: &str = "https://identifiers.org/";

/// What was read: the records, and what was left unread.
#[derive(Debug, Clone, PartialEq)]
pub struct Read { pub docs: Vec<Doc>, pub warnings: Vec<String> }

/// Does this text look like SBOL 3 (RDF/XML with the SBOL 3 namespace)?
pub fn looks_like_sbol3(text: &str) -> bool { let h = &text[..text.len().min(8192)]; h.contains("<rdf:RDF") || h.contains("RDF") && h.contains(NS) }

struct G { by: HashMap<Term, Vec<(String, Term)>> }
impl G {
    fn new(t: Vec<Triple>) -> G { let mut by: HashMap<Term, Vec<(String, Term)>> = HashMap::new(); for x in t { by.entry(x.s).or_default().push((x.p, x.o)) } G { by } }
    fn all<'a>(&'a self, s: &Term, p: &str) -> Vec<&'a Term> { self.by.get(s).map_or(vec![], |v| v.iter().filter(|(q, _)| q == &format!("{NS}{p}")).map(|(_, o)| o).collect()) }
    fn one(&self, s: &Term, p: &str) -> Option<&Term> { self.all(s, p).into_iter().next() }
    fn text(&self, s: &Term, p: &str) -> Option<String> { self.one(s, p).and_then(|o| o.text()).map(str::to_string).filter(|t| !t.is_empty()) }
    fn is(&self, s: &Term, ty: &str) -> bool { self.by.get(s).is_some_and(|v| v.iter().any(|(q, o)| q == &format!("{RDF}type") && o.iri() == Some(&format!("{NS}{ty}")))) }
    fn int(&self, s: &Term, p: &str) -> Option<i64> { self.text(s, p)?.trim().parse().ok() }
}

/// The identifier after `identifiers.org/` (`SO:0000167`), whichever scheme was used.
fn ident(iri: &str) -> Option<&str> { iri.strip_prefix("https://identifiers.org/").or_else(|| iri.strip_prefix("http://identifiers.org/")) }

/// Reads the records of an SBOL 3 file (RDF/XML).
pub fn read(text: &str) -> Result<Read, String> {
    let triples = rdfxml::parse(text)?;
    if !triples.iter().any(|t| t.p.starts_with(NS) || t.o.iri().is_some_and(|i| i.starts_with(NS))) { return Err("This RDF file does not use the SBOL 3 vocabulary.".into()) }
    let g = G::new(triples);
    let mut comps: Vec<&Term> = g.by.keys().filter(|s| g.is(s, "Component")).collect();
    comps.sort_by_key(|t| format!("{t:?}"));
    // order by where the file first mentions them is not kept by RDF; order by name so the result is stable
    let mut warnings = vec![];
    let mut docs = vec![];
    for c in comps {
        let types: Vec<String> = g.all(c, "type").into_iter().filter_map(|t| t.iri()).filter_map(ident).map(str::to_string).collect();
        let protein = types.iter().any(|t| t == "SBO:0000252");
        let rna = types.iter().any(|t| t == "SBO:0000250");
        let circular = types.iter().any(|t| t == "SO:0000988");
        let display = g.text(c, "displayId").or_else(|| c.iri().and_then(|i| i.rsplit('/').next().map(str::to_string))).unwrap_or_default();
        let name = g.text(c, "name").unwrap_or_else(|| display.clone());
        // the sequence: the first hasSequence that has elements
        let mut elements = None;
        for s in g.all(c, "hasSequence") { if let Some(e) = g.text(s, "elements") { elements = Some((e, g.one(s, "encoding").and_then(|t| t.iri()).and_then(ident).map(str::to_string))); break } }
        let Some((letters, _enc)) = elements else { warnings.push(format!("\"{name}\" has no sequence and was skipped.")); continue };
        let seq = if protein { dna::clean_protein(&letters) } else { dna::clean_dna(&letters.replace(['U', 'u'], "T")).seq };
        let n = seq.len() as i64;
        let mut features = vec![];
        for f in g.all(c, "hasFeature") {
            let kind = if g.is(f, "SequenceFeature") { "SequenceFeature" } else if g.is(f, "SubComponent") { "SubComponent" } else { warnings.push(format!("A feature of \"{name}\" that is not a SequenceFeature or SubComponent was skipped.")); continue };
            let mut parts = vec![];
            let mut strand = 0;
            for l in g.all(f, "hasLocation") {
                if !g.is(l, "Range") { warnings.push(format!("A location of \"{name}\" that is not a Range was skipped.")); continue }
                let (Some(a), Some(b)) = (g.int(l, "start"), g.int(l, "end")) else { continue };
                if a < 1 || b < a || b > n { warnings.push(format!("A range {a}..{b} outside \"{name}\" was skipped.")); continue }
                let st = match g.one(l, "orientation").and_then(|o| o.iri()) { Some(i) if i.ends_with("reverseComplement") || ident(i) == Some("SO:0001031") => -1, Some(_) => 1, None => 0 };
                if strand == 0 { strand = st }
                parts.push(Part::new(a - 1, b, st));
            }
            if parts.is_empty() { continue }
            let role = g.all(f, "role").into_iter().filter_map(|t| t.iri()).filter_map(ident).next().map(str::to_string);
            let ty = role.as_deref().map(so::key_for_term).filter(|k| so::is_mapped(k)).unwrap_or_else(|| "misc_feature".to_string());
            let fname = g.text(f, "name").or_else(|| if kind == "SubComponent" { g.one(f, "instanceOf").and_then(|i| g.text(i, "name")) } else { None }).unwrap_or_default();
            let mut q = Quals::new();
            if !fname.is_empty() { q.set("label", vec![fname.clone()]) }
            if let Some(d) = g.text(f, "description") { q.push("note", d) }
            if let Some(r) = role.filter(|_| ty == "misc_feature") { q.push("note", format!("role {r}")) }
            features.push(Feature::new(&ty, &fname, strand, parts, q));
        }
        let mut meta = crate::formats::Meta::default();
        meta.definition = g.text(c, "description");
        if rna { meta.rna = Some(true) }
        docs.push(make_doc(DocParts { name: Some(name), molecule: Some(if protein { "protein" } else { "DNA" }.into()), seq: Some(seq), circular: circular && !protein, features, meta, ..Default::default() }));
    }
    let known = ["Component", "Sequence", "SequenceFeature", "SubComponent", "Range", "Namespace"];
    let mut other: BTreeMap<String, usize> = BTreeMap::new();
    for (s, v) in &g.by { for (p, o) in v { if p == &format!("{RDF}type") { if let Some(i) = o.iri().and_then(|i| i.strip_prefix(NS)) { if !known.contains(&i) { *other.entry(i.to_string()).or_default() += 1 } } } let _ = s; } }
    for (k, n) in other { warnings.push(format!("{n} {k} item{} in the file {} not read.", if n == 1 { "" } else { "s" }, if n == 1 { "was" } else { "were" })) }
    if docs.is_empty() { return Err("No Component with a sequence was found in this SBOL 3 file.".into()) }
    Ok(Read { docs, warnings })
}

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn display_id(s: &str, fallback: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    let t = if t.is_empty() { fallback.to_string() } else { t };
    if t.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("_{t}") } else { t }
}

/// Writes records as one SBOL 3 RDF/XML file. `namespace` is the base address of the records (SBOL wants one you own, such as
/// `https://yourlab.example/parts`); it must be an http or https address.
pub fn write(docs: &[Doc], namespace: &str) -> Result<String, String> {
    let ns = namespace.trim_end_matches('/');
    if !(ns.starts_with("http://") || ns.starts_with("https://")) || ns.contains(char::is_whitespace) || ns.contains(['<', '"', '&']) { return Err("The namespace must be an http or https address with no spaces.".into()) }
    if docs.is_empty() { return Err("There is nothing to write.".into()) }
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<rdf:RDF\n   xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"\n   xmlns:sbol=\"http://sbols.org/v3#\"\n>\n");
    let mut used = std::collections::HashSet::new();
    for d in docs {
        let mut id = display_id(&d.name, "record");
        let base = id.clone();
        let mut k = 2;
        while !used.insert(id.clone()) { id = format!("{base}_{k}"); k += 1 }
        let (cu, su) = (format!("{ns}/{id}"), format!("{ns}/{id}_seq"));
        let protein = d.molecule == "protein";
        let rna = d.meta.rna == Some(true);
        let seq_text = if rna { d.seq.replace('T', "U") } else { d.seq.clone() };
        let mut c = format!("  <rdf:Description rdf:about=\"{cu}\">\n    <sbol:displayId>{id}</sbol:displayId>\n    <sbol:name>{}</sbol:name>\n", esc(&d.name));
        if let Some(t) = d.meta.definition.as_deref().filter(|t| !t.is_empty()) { c.push_str(&format!("    <sbol:description>{}</sbol:description>\n", esc(t))) }
        c.push_str(&format!("    <rdf:type rdf:resource=\"{NS}Component\"/>\n    <sbol:hasNamespace rdf:resource=\"{ns}\"/>\n    <sbol:type rdf:resource=\"{IDS}{}\"/>\n", if protein { "SBO:0000252" } else if rna { "SBO:0000250" } else { "SBO:0000251" }));
        if !protein { c.push_str(&format!("    <sbol:type rdf:resource=\"{IDS}{}\"/>\n", if d.circular { "SO:0000988" } else { "SO:0000987" })) }
        c.push_str(&format!("    <sbol:hasSequence rdf:resource=\"{su}\"/>\n"));
        let mut extra = String::new();
        let mut fid = 0;
        for f in d.features.iter().filter(|f| f.r#type != "source") {
            fid += 1;
            let fu = format!("{cu}/SequenceFeature{fid}");
            c.push_str(&format!("    <sbol:hasFeature rdf:resource=\"{fu}\"/>\n"));
            let mut x = format!("  <rdf:Description rdf:about=\"{fu}\">\n    <sbol:displayId>SequenceFeature{fid}</sbol:displayId>\n");
            if !f.name.is_empty() { x.push_str(&format!("    <sbol:name>{}</sbol:name>\n", esc(&f.name))) }
            x.push_str(&format!("    <rdf:type rdf:resource=\"{NS}SequenceFeature\"/>\n"));
            if let Some(a) = so::accession_for_key(&f.r#type) { x.push_str(&format!("    <sbol:role rdf:resource=\"{IDS}{a}\"/>\n")) }
            for (i, p) in f.locations.iter().enumerate() {
                let lu = format!("{fu}/Range{}", i + 1);
                x.push_str(&format!("    <sbol:hasLocation rdf:resource=\"{lu}\"/>\n"));
                let o = match p.strand { 1 => "inline", -1 => "reverseComplement", _ => "" };
                extra.push_str(&format!("  <rdf:Description rdf:about=\"{lu}\">\n    <sbol:displayId>Range{}</sbol:displayId>\n    <rdf:type rdf:resource=\"{NS}Range\"/>\n", i + 1));
                if !o.is_empty() { extra.push_str(&format!("    <sbol:orientation rdf:resource=\"{NS}{o}\"/>\n")) }
                extra.push_str(&format!("    <sbol:hasSequence rdf:resource=\"{su}\"/>\n    <sbol:start rdf:datatype=\"http://www.w3.org/2001/XMLSchema#integer\">{}</sbol:start>\n    <sbol:end rdf:datatype=\"http://www.w3.org/2001/XMLSchema#integer\">{}</sbol:end>\n  </rdf:Description>\n", p.from + 1, p.to));
            }
            x.push_str("  </rdf:Description>\n");
            extra.push_str(&x);
        }
        c.push_str("  </rdf:Description>\n");
        out.push_str(&c);
        out.push_str(&extra);
        out.push_str(&format!("  <rdf:Description rdf:about=\"{su}\">\n    <sbol:displayId>{id}_seq</sbol:displayId>\n    <rdf:type rdf:resource=\"{NS}Sequence\"/>\n    <sbol:hasNamespace rdf:resource=\"{ns}\"/>\n    <sbol:elements>{}</sbol:elements>\n    <sbol:encoding rdf:resource=\"{IDS}edam:format_{}\"/>\n  </rdf:Description>\n", esc(&seq_text), if protein { 1208 } else { 1207 }));
    }
    out.push_str("</rdf:RDF>\n");
    Ok(out)
}
