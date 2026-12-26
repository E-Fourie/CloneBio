//! SBOL 2 (Synthetic Biology Open Language 2.x, RDF/XML), read and written: `ComponentDefinition` (title, description, type, topology),
//! its `Sequence`, and `SequenceAnnotation` with `Range` locations (1-based, inclusive; orientation `inline` or `reverseComplement`)
//! with Sequence Ontology roles. SBOL 3 is in `sbol3.rs`; the two share the RDF reader.
//!
//! The identifiers and the shape of the file are those pySBOL2 1.4.1 writes and validates (the oracle, `scripts/fixtures/sbol2_check.py`):
//! namespace `http://sbols.org/v2#`; types BioPAX `DnaRegion`, `RnaRegion`, `Protein`; topology `http://identifiers.org/so/SO:0000987`
//! (linear) and `SO:0000988` (circular); encodings `http://www.chem.qmul.ac.uk/iubmb/misc/naseq.html` (nucleic acid) and
//! `http://www.chem.qmul.ac.uk/iupac/AminoAcid/` (protein); title and description from Dublin Core terms. Cuts, generic locations,
//! components and the rest of SBOL 2 (modules, interactions) are not read; they are counted in the warnings.

use crate::formats::{make_doc, Doc, DocParts, Feature, Meta, Part, Quals};
use crate::rdfxml::{self, Term, Triple, RDF};
use crate::{dna, so};
use std::collections::HashMap;

pub const NS: &str = "http://sbols.org/v2#";
const DCT: &str = "http://purl.org/dc/terms/";
const BIOPAX: &str = "http://www.biopax.org/release/biopax-level3.owl#";
const SO_BASE: &str = "http://identifiers.org/so/";
const ENC_NA: &str = "http://www.chem.qmul.ac.uk/iubmb/misc/naseq.html";
const ENC_AA: &str = "http://www.chem.qmul.ac.uk/iupac/AminoAcid/";

pub fn looks_like_sbol2(text: &str) -> bool { let h: String = text.chars().take(8192).collect(); h.contains(NS) && h.contains("RDF") }

/// What was read: the records, and what was left unread.
#[derive(Debug, Clone, PartialEq)]
pub struct Read { pub docs: Vec<Doc>, pub warnings: Vec<String> }

struct G { order: Vec<Term>, by: HashMap<Term, Vec<(String, Term)>> }
impl G {
    fn new(t: Vec<Triple>) -> G {
        let (mut order, mut by): (Vec<Term>, HashMap<Term, Vec<(String, Term)>>) = (vec![], HashMap::new());
        for x in t { if !by.contains_key(&x.s) { order.push(x.s.clone()) } by.entry(x.s).or_default().push((x.p, x.o)) }
        G { order, by }
    }
    fn all<'a>(&'a self, s: &Term, p: &str) -> Vec<&'a Term> { self.by.get(s).map_or(vec![], |v| v.iter().filter(|(q, _)| q == p).map(|(_, o)| o).collect()) }
    fn one(&self, s: &Term, p: &str) -> Option<&Term> { self.all(s, p).into_iter().next() }
    fn text(&self, s: &Term, p: &str) -> Option<String> { self.one(s, p).and_then(|o| o.text()).map(str::to_string).filter(|t| !t.is_empty()) }
    fn is(&self, s: &Term, ty: &str) -> bool { self.by.get(s).is_some_and(|v| v.iter().any(|(q, o)| q == &format!("{RDF}type") && o.iri() == Some(&format!("{NS}{ty}")))) }
    fn int(&self, s: &Term, p: &str) -> Option<i64> { self.text(s, p)?.trim().parse().ok() }
}

/// `SO:0000167` out of `http://identifiers.org/so/SO:0000167`, `https://identifiers.org/SO:0000167` or an OBO purl `.../SO_0000167`.
fn so_acc(iri: &str) -> Option<String> {
    let t = iri.rsplit(['/', '#']).next()?;
    let t = t.replace('_', ":");
    (t.starts_with("SO:") && t[3..].bytes().all(|b| b.is_ascii_digit()) && t.len() == 10).then_some(t)
}

pub fn read(text: &str) -> Result<Read, String> {
    let triples = rdfxml::parse(text)?;
    if !triples.iter().any(|t| t.p.starts_with(NS) || t.o.iri().is_some_and(|i| i.starts_with(NS))) { return Err("This RDF file does not use the SBOL 2 vocabulary.".into()) }
    let g = G::new(triples);
    let (mut warnings, mut docs) = (vec![], vec![]);
    let nsp = |p: &str| format!("{NS}{p}");
    for c in g.order.iter().filter(|s| g.is(s, "ComponentDefinition")) {
        let types: Vec<&str> = g.all(c, &nsp("type")).into_iter().filter_map(|t| t.iri()).collect();
        let protein = types.iter().any(|t| *t == format!("{BIOPAX}Protein"));
        let rna = types.iter().any(|t| *t == format!("{BIOPAX}RnaRegion"));
        let circular = types.iter().filter_map(|t| so_acc(t)).any(|a| a == "SO:0000988");
        let display = g.text(c, &nsp("displayId")).or_else(|| c.iri().map(|i| i.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string())).unwrap_or_default();
        let name = g.text(c, &format!("{DCT}title")).unwrap_or_else(|| display.clone());
        let mut letters = None;
        for s in g.all(c, &nsp("sequence")) { if let Some(e) = g.text(s, &nsp("elements")) { letters = Some(e); break } }
        let Some(letters) = letters else { warnings.push(format!("\"{name}\" has no sequence and was skipped.")); continue };
        let seq = if protein { dna::clean_protein(&letters) } else { dna::clean_dna(&letters.replace(['U', 'u'], "T")).seq };
        let n = seq.len() as i64;
        let mut features = vec![];
        for a in g.all(c, &nsp("sequenceAnnotation")) {
            let mut parts = vec![];
            let mut strand = 0;
            let anno_orient = g.one(a, &nsp("orientation")).and_then(|o| o.iri()).map(|i| if i.ends_with("reverseComplement") { -1 } else { 1 });
            for l in g.all(a, &nsp("location")) {
                if !g.is(l, "Range") { warnings.push(format!("A location of \"{name}\" that is not a Range was skipped.")); continue }
                let (Some(s), Some(e)) = (g.int(l, &nsp("start")), g.int(l, &nsp("end"))) else { continue };
                if s < 1 || e < s || e > n { warnings.push(format!("A range {s}..{e} outside \"{name}\" was skipped.")); continue }
                let st = g.one(l, &nsp("orientation")).and_then(|o| o.iri()).map(|i| if i.ends_with("reverseComplement") { -1 } else { 1 }).or(anno_orient).unwrap_or(0);
                if strand == 0 { strand = st }
                parts.push(Part::new(s - 1, e, st));
            }
            if parts.is_empty() { continue }
            let role = g.all(a, &nsp("role")).into_iter().filter_map(|t| t.iri()).filter_map(so_acc).next();
            let ty = role.as_deref().map(so::key_for_term).filter(|k| so::is_mapped(k)).unwrap_or_else(|| "misc_feature".to_string());
            let comp_name = g.one(a, &nsp("component")).and_then(|k| g.one(k, &nsp("definition"))).and_then(|d| g.text(d, &format!("{DCT}title")));
            let fname = g.text(a, &format!("{DCT}title")).or(g.text(a, &nsp("name"))).or(comp_name).unwrap_or_default();
            let mut q = Quals::new();
            if !fname.is_empty() { q.set("label", vec![fname.clone()]) }
            if let Some(d) = g.text(a, &format!("{DCT}description")) { q.push("note", d) }
            if let Some(r) = role.filter(|_| ty == "misc_feature") { q.push("note", format!("role {r}")) }
            features.push(Feature::new(&ty, &fname, strand, parts, q));
        }
        features.sort_by_key(|f| f.locations.first().map_or(0, |p| p.from));
        let mut meta = Meta::default();
        meta.definition = g.text(c, &format!("{DCT}description"));
        if rna { meta.rna = Some(true) }
        docs.push(make_doc(DocParts { name: Some(name), molecule: Some(if protein { "protein" } else { "DNA" }.into()), seq: Some(seq), circular: circular && !protein, features, meta, ..Default::default() }));
    }
    let _ = ENC_AA;
    let mut other: std::collections::BTreeMap<String, usize> = Default::default();
    let known = ["ComponentDefinition", "Sequence", "SequenceAnnotation", "Range", "Component"];
    for v in g.by.values() { for (p, o) in v { if p == &format!("{RDF}type") { if let Some(i) = o.iri().and_then(|i| i.strip_prefix(NS)) { if !known.contains(&i) { *other.entry(i.to_string()).or_default() += 1 } } } } }
    for (k, n) in other { warnings.push(format!("{n} {k} item{} in the file {} not read.", if n == 1 { "" } else { "s" }, if n == 1 { "was" } else { "were" })) }
    if docs.is_empty() { return Err("No ComponentDefinition with a sequence was found in this SBOL 2 file.".into()) }
    Ok(Read { docs, warnings })
}

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn display_id(s: &str, fallback: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    let t = if t.is_empty() { fallback.to_string() } else { t };
    if t.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("_{t}") } else { t }
}

/// Writes records as one SBOL 2 RDF/XML file. `namespace` is the base address of the records; it must be an http or https address.
pub fn write(docs: &[Doc], namespace: &str) -> Result<String, String> {
    let ns = namespace.trim_end_matches('/');
    if !(ns.starts_with("http://") || ns.starts_with("https://")) || ns.contains(char::is_whitespace) || ns.contains(['<', '"', '&']) { return Err("The namespace must be an http or https address with no spaces.".into()) }
    if docs.is_empty() { return Err("There is nothing to write.".into()) }
    let mut out = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<rdf:RDF\n   xmlns:rdf=\"{RDF}\"\n   xmlns:dcterms=\"{DCT}\"\n   xmlns:sbol=\"{NS}\"\n>\n");
    let mut used = std::collections::HashSet::new();
    for d in docs {
        let mut id = display_id(&d.name, "record");
        let base = id.clone();
        let mut k = 2;
        while !used.insert(id.clone()) { id = format!("{base}_{k}"); k += 1 }
        let (protein, rna) = (d.molecule == "protein", d.meta.rna == Some(true));
        let seq_id = format!("{id}_seq");
        let seq_text = if rna { d.seq.replace('T', "U") } else { d.seq.clone() };
        out.push_str(&format!("  <sbol:Sequence rdf:about=\"{ns}/{seq_id}/1\">\n    <sbol:persistentIdentity rdf:resource=\"{ns}/{seq_id}\"/>\n    <sbol:displayId>{seq_id}</sbol:displayId>\n    <sbol:version>1</sbol:version>\n    <sbol:elements>{}</sbol:elements>\n    <sbol:encoding rdf:resource=\"{}\"/>\n  </sbol:Sequence>\n", esc(&seq_text), if protein { ENC_AA } else { ENC_NA }));
        let mut c = format!("  <sbol:ComponentDefinition rdf:about=\"{ns}/{id}/1\">\n    <sbol:persistentIdentity rdf:resource=\"{ns}/{id}\"/>\n    <sbol:displayId>{id}</sbol:displayId>\n    <sbol:version>1</sbol:version>\n    <dcterms:title>{}</dcterms:title>\n", esc(&d.name));
        if let Some(t) = d.meta.definition.as_deref().filter(|t| !t.is_empty()) { c.push_str(&format!("    <dcterms:description>{}</dcterms:description>\n", esc(t))) }
        c.push_str(&format!("    <sbol:type rdf:resource=\"{BIOPAX}{}\"/>\n", if protein { "Protein" } else if rna { "RnaRegion" } else { "DnaRegion" }));
        if !protein { c.push_str(&format!("    <sbol:type rdf:resource=\"{SO_BASE}{}\"/>\n", if d.circular { "SO:0000988" } else { "SO:0000987" })) }
        c.push_str(&format!("    <sbol:sequence rdf:resource=\"{ns}/{seq_id}/1\"/>\n"));
        let mut fid = 0;
        for f in d.features.iter().filter(|f| f.r#type != "source") {
            fid += 1;
            let aid = format!("annotation{fid}");
            c.push_str(&format!("    <sbol:sequenceAnnotation>\n      <sbol:SequenceAnnotation rdf:about=\"{ns}/{id}/{aid}/1\">\n        <sbol:persistentIdentity rdf:resource=\"{ns}/{id}/{aid}\"/>\n        <sbol:displayId>{aid}</sbol:displayId>\n        <sbol:version>1</sbol:version>\n"));
            if !f.name.is_empty() { c.push_str(&format!("        <dcterms:title>{}</dcterms:title>\n", esc(&f.name))) }
            if let Some(a) = so::accession_for_key(&f.r#type) { c.push_str(&format!("        <sbol:role rdf:resource=\"{SO_BASE}{a}\"/>\n")) }
            // a part over the origin is two ranges: SBOL 2 wants the start before the end
            let n = d.seq.len() as i64;
            let ranges: Vec<(i64, i64, i64)> = f.locations.iter().flat_map(|p| if p.from > p.to { vec![(p.from + 1, n, p.strand), (1, p.to, p.strand)] } else { vec![(p.from + 1, p.to, p.strand)] }).collect();
            for (i, (rs, re, rst)) in ranges.into_iter().enumerate() {
                let rid = format!("range{}", i + 1);
                c.push_str(&format!("        <sbol:location>\n          <sbol:Range rdf:about=\"{ns}/{id}/{aid}/{rid}/1\">\n            <sbol:persistentIdentity rdf:resource=\"{ns}/{id}/{aid}/{rid}\"/>\n            <sbol:displayId>{rid}</sbol:displayId>\n            <sbol:version>1</sbol:version>\n            <sbol:start>{}</sbol:start>\n            <sbol:end>{}</sbol:end>\n", rs, re));
                match rst { 1 => c.push_str(&format!("            <sbol:orientation rdf:resource=\"{NS}inline\"/>\n")), -1 => c.push_str(&format!("            <sbol:orientation rdf:resource=\"{NS}reverseComplement\"/>\n")), _ => {} }
                c.push_str("          </sbol:Range>\n        </sbol:location>\n");
            }
            c.push_str("      </sbol:SequenceAnnotation>\n    </sbol:sequenceAnnotation>\n");
        }
        c.push_str("  </sbol:ComponentDefinition>\n");
        out.push_str(&c);
    }
    out.push_str("</rdf:RDF>\n");
    Ok(out)
}
