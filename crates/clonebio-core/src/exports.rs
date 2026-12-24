//! BED and VCF text from a document. Both are written for other tools to read; the CloneBio readers (`readers::parse_bed`,
//! `readers::parse_vcf`) read them back, and the VCF is checked by applying its records to the reference.
//!
//! BED12 (https://genome.ucsc.edu/FAQ/FAQformat.html#format1): chrom, 0-based start, end, name, score, strand, thickStart, thickEnd,
//! itemRgb, blockCount, blockSizes, blockStarts. A feature in several parts is one line with a block per part.
//! VCF 4.3 (https://samtools.github.io/hts-specs/VCFv4.3.pdf): an insertion or deletion is written with the base before it
//! (or, at the very start, the base after it); letters other than ACGT become N.

use crate::align::{self, Options};
use crate::formats::Doc;

fn chrom(name: &str) -> String {
    let t: String = name.chars().map(|c| if c.is_whitespace() || c == ',' || c == '\u{0}' || c.is_control() { '_' } else { c }).collect();
    if t.is_empty() { "sequence".into() } else { t }
}
fn field(s: &str) -> String { s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string() }

/// Every feature of the document as a BED12 line (the whole-molecule `source` feature is left out).
pub fn bed(doc: &Doc) -> Result<String, String> {
    let c = chrom(&doc.name);
    let mut out = String::new();
    for f in doc.features.iter().filter(|f| f.r#type != "source") {
        let mut parts: Vec<(i64, i64)> = f.locations.iter().map(|p| (p.from, p.to)).filter(|(a, b)| a < b).collect();
        if parts.is_empty() { continue }
        parts.sort();
        let (start, end) = (parts[0].0, parts.iter().map(|p| p.1).max().unwrap());
        let strand = match f.strand { 1 => '+', -1 => '-', _ => '.' };
        let name = field(if f.name.is_empty() { &f.r#type } else { &f.name });
        let sizes: Vec<String> = parts.iter().map(|p| (p.1 - p.0).to_string()).collect();
        let starts: Vec<String> = parts.iter().map(|p| (p.0 - start).to_string()).collect();
        out.push_str(&format!("{c}\t{start}\t{end}\t{name}\t0\t{strand}\t{start}\t{end}\t0\t{}\t{},\t{},\n", parts.len(), sizes.join(","), starts.join(",")));
    }
    if out.is_empty() { return Err("This sequence has no features to write.".into()) }
    Ok(out)
}

/// One VCF record: 1-based position, reference and alternate letters.
#[derive(Debug, Clone, PartialEq)]
pub struct Change { pub pos: usize, pub r#ref: String, pub alt: String }

/// The differences between a reference and another sequence, from a global alignment, as VCF-style records.
pub fn changes(reference: &str, other: &str) -> Result<Vec<Change>, String> {
    let (r, o): (String, String) = (reference.to_uppercase(), other.to_uppercase());
    let al = align::pairwise(&r, &o, &Options::default())?;
    let (a, b): (Vec<char>, Vec<char>) = (al.a.chars().collect(), al.b.chars().collect());
    let rc: Vec<char> = r.chars().collect();
    let mut out = vec![];
    let (mut i, mut rpos) = (0usize, 0usize);
    while i < a.len() {
        if a[i] == b[i] { if a[i] != '-' { rpos += 1 } i += 1; continue }
        let (mut rs, mut als) = (String::new(), String::new());
        while i < a.len() && a[i] != b[i] {
            if a[i] != '-' { rs.push(a[i]) }
            if b[i] != '-' { als.push(b[i]) }
            i += 1;
        }
        let at = rpos;
        rpos += rs.chars().count();
        if rs.is_empty() || als.is_empty() {
            if at > 0 { let p = rc[at - 1]; out.push(Change { pos: at, r#ref: format!("{p}{rs}"), alt: format!("{p}{als}") }) }
            else if let Some(&n) = rc.get(at + rs.chars().count()) { out.push(Change { pos: 1, r#ref: format!("{rs}{n}"), alt: format!("{als}{n}") }) }
            else { out.push(Change { pos: 1, r#ref: rs, alt: als }) }
        } else { out.push(Change { pos: at + 1, r#ref: rs, alt: als }) }
    }
    Ok(out)
}

fn vcf_letters(s: &str) -> String { s.chars().map(|c| if "ACGT".contains(c) { c } else { 'N' }).collect() }

/// A VCF 4.3 file of what `other` changes in `reference`.
pub fn vcf(reference: &Doc, other: &Doc) -> Result<String, String> {
    if reference.molecule == "protein" || other.molecule == "protein" { return Err("VCF is for nucleotide sequences.".into()) }
    let c = chrom(&reference.name);
    let ch = changes(&reference.seq, &other.seq)?;
    let mut out = format!("##fileformat=VCFv4.3\n##source=CloneBio\n##reference={}\n##contig=<ID={c},length={}>\n##comment=\"changes needed to turn {} into {}\"\n#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\n",
        field(&reference.name), reference.seq.len(), field(&reference.name).replace('"', "'"), field(&other.name).replace('"', "'"));
    for x in ch { out.push_str(&format!("{c}\t{}\t.\t{}\t{}\t.\t.\t.\n", x.pos, vcf_letters(&x.r#ref), vcf_letters(&x.alt))) }
    Ok(out)
}

/// Applies records to a reference (the check that a VCF means what it says).
pub fn apply(reference: &str, changes: &[Change]) -> Result<String, String> {
    let r: Vec<char> = reference.to_uppercase().chars().collect();
    let (mut out, mut at) = (String::new(), 0usize);
    for c in changes {
        let start = c.pos - 1;
        if start < at || start + c.r#ref.chars().count() > r.len() || r[start..start + c.r#ref.chars().count()].iter().collect::<String>() != c.r#ref { return Err(format!("A record at {} does not match the reference.", c.pos)) }
        out.extend(&r[at..start]);
        out.push_str(&c.alt);
        at = start + c.r#ref.chars().count();
    }
    out.extend(&r[at..]);
    Ok(out)
}
