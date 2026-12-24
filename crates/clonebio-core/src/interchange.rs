//! The front door for the file formats beyond GenBank, EMBL, GFF3, FASTA and plain text: what `formats::parse` hands over to, and the
//! list of formats that Export and the command line `convert` write. One place, so the Open filters, the Export menu and `convert`
//! cannot disagree about what exists.
//!
//! Read: gzip and BGZF of any of the below; ZIP archives (`.geneious`, a Benchling export, any zip of sequence files); SBOL 2; Geneious
//! XML; Clustal, Stockholm and PHYLIP alignments; FASTQ; GCG; a CSV table of sequences; and, with a note on how to export, the closed
//! formats of other programs. Write: see `EXPORT_FORMATS`.

use crate::formats::{self, Doc, Parsed, Warning, WriteOpts};
use crate::{alignfmt, ape, archive, geneious, sbol2, sbol3, seqfiles, xdna};

fn warn_first(docs: &mut [Doc], code: &str, msg: String) {
    if let Some(d) = docs.first_mut() {
        let w = d.meta.warnings.get_or_insert_with(Vec::new);
        w.push(Warning { code: code.into(), line: None, message: msg });
        d.meta.warning_count = Some(w.len() as i64);
    }
}

/// What to do with a file of a closed format: the program and how to get a file out of it that CloneBio reads.
pub fn closed_format_hint(ext: &str) -> Option<(&'static str, &'static str)> {
    Some(match ext {
        "clc" => ("QIAGEN CLC Workbench", "In CLC Workbench, select the sequence and choose File > Export > GenBank or FASTA."),
        "sbd" => ("DNASTAR Lasergene SeqBuilder", "In SeqBuilder, choose File > Export Sequence > GenBank."),
        "cx5" | "cm5" => ("Clone Manager", "In Clone Manager, choose File > Save As / Export > GenBank."),
        "mv" | "mvn" => ("MacVector", "In MacVector, choose File > Export > GenBank or FASTA."),
        "cow" => ("Serial Cloner (old format)", "In Serial Cloner, save the sequence as GenBank or as .xdna."),
        "ma5" | "pa5" | "gb4" => ("Vector NTI (binary archive)", "In Vector NTI, export the molecule as GenBank (File > Export)."),
        "alf" => ("Pharmacia ALF trace", "Convert the trace to .ab1 or .scf."),
        _ => return None,
    })
}

fn ext_of(name: &str) -> String { name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default() }
fn stem_of(name: &str) -> &str { name.rsplit_once('.').map_or(name, |x| x.0) }

/// A ZIP: Geneious documents, or a bundle of sequence files (a Benchling export holds GenBank files; each is read).
pub fn parse_zip(file_name: &str, bytes: &[u8], molecule: Option<&str>) -> Result<Parsed, String> {
    let z = archive::read_zip(bytes)?;
    let geneious_like = ext_of(file_name) == "geneious" || z.entries.iter().any(|e| e.path.to_ascii_lowercase().ends_with(".geneious") || (e.path.to_ascii_lowercase().ends_with(".xml") && geneious::looks_like_geneious_xml(&String::from_utf8_lossy(&e.data[..e.data.len().min(4096)]))));
    if geneious_like {
        let docs = geneious::read(bytes)?;
        return Ok(Parsed { format: "geneious".into(), docs });
    }
    let (mut docs, mut unread) = (vec![], z.skipped);
    for e in &z.entries {
        if e.path.starts_with("__MACOSX/") || e.path.rsplit('/').next().is_some_and(|n| n.starts_with("._")) { continue }
        match formats::parse(e.path.rsplit('/').next().unwrap_or(&e.path), &e.data, molecule) {
            Ok(p) if p.format != "trace" => docs.extend(p.docs),
            _ => unread += 1,
        }
    }
    if docs.is_empty() { return Err("This ZIP archive holds no sequence file CloneBio can read.".into()) }
    if unread > 0 { warn_first(&mut docs, "ZIP_SKIPPED", format!("{unread} file{} in the archive {} not sequence files CloneBio reads and {} skipped.", if unread == 1 { "" } else { "s" }, if unread == 1 { "was" } else { "were" }, if unread == 1 { "was" } else { "were" })) }
    Ok(Parsed { format: "zip".into(), docs })
}

/// The text formats of this module, after GenBank, EMBL, GFF3 and FASTA have not matched. `None` when none matches.
pub fn parse_text_extra(file_name: &str, text: &str, molecule: Option<&str>) -> Result<Option<Parsed>, String> {
    let ext = ext_of(file_name);
    let head: String = text.chars().take(4000).collect();
    if geneious::looks_like_geneious_xml(&head) {
        return Ok(Some(Parsed { format: "geneious".into(), docs: geneious::read_xml(text, file_name)? }));
    }
    if let Some(f) = alignfmt::sniff(text) {
        let a = alignfmt::read(text, f)?;
        return Ok(Some(Parsed { format: f.into(), docs: alignfmt::to_docs(&a) }));
    }
    if seqfiles::looks_like_fastq(text) {
        let (mut docs, w) = seqfiles::read_fastq(text)?;
        for m in w { warn_first(&mut docs, "FASTQ_CAP", m) }
        return Ok(Some(Parsed { format: "fastq".into(), docs }));
    }
    if seqfiles::looks_like_gcg(text) {
        let (d, w) = seqfiles::read_gcg(text)?;
        let mut docs = vec![d];
        for m in w { warn_first(&mut docs, "GCG_CHECK", m) }
        return Ok(Some(Parsed { format: "gcg".into(), docs }));
    }
    if ["phy", "phylip", "ph"].contains(&ext.as_str()) || (alignfmt::looks_like_phylip(text) && ext != "txt" && ext != "seq") {
        if let Ok(a) = alignfmt::read_phylip(text) { return Ok(Some(Parsed { format: "phylip".into(), docs: alignfmt::to_docs(&a) })) }
    }
    if ["csv", "tsv", "txt"].contains(&ext.as_str()) && seqfiles::looks_like_sequence_table(text) {
        return Ok(Some(Parsed { format: "csv".into(), docs: seqfiles::read_sequence_table(text)? }));
    }
    let _ = molecule;
    Ok(None)
}

/// The error for a file of a closed format, or `None` when the extension is not one.
pub fn closed_format_error(file_name: &str) -> Option<String> {
    let (prog, how) = closed_format_hint(&ext_of(file_name))?;
    Some(format!("This is a {prog} file, which CloneBio cannot read (the format is closed). {how} Then open the exported file."))
}

// ───────────────────────── GFF3 with its sequence in another file ─────────────────────────

/// Is this GFF3 text one that has no sequence of its own (no `##FASTA` section)?
pub fn gff3_lacks_sequence(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("##gff-version") && !text.lines().any(|l| l.starts_with("##FASTA"))
}

/// The names (same folder) of the files that may hold the sequence of an annotation file: its own name with a sequence extension.
pub fn companion_names(gff_name: &str) -> Vec<String> {
    let stem = stem_of(gff_name);
    ["fa", "fasta", "fna", "fas", "fa.gz", "fasta.gz", "fna.gz", "gb", "gbk"].iter().map(|e| format!("{stem}.{e}")).collect()
}

/// A GFF3 file read onto the sequences of another file (FASTA, GenBank ...): each sequence whose name is a seqid of the annotations gets
/// the features. Sequences the annotations do not mention are left out.
pub fn parse_gff3_onto(gff_text: &str, sequence_name: &str, sequence_bytes: &[u8]) -> Result<Parsed, String> {
    let seqs = formats::parse(sequence_name, sequence_bytes, None)?;
    let ids: Vec<&str> = {
        let mut v: Vec<&str> = gff_text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).filter_map(|l| l.split('\t').next()).collect();
        v.dedup();
        v
    };
    // a FASTA header may carry the seqid among pipe-separated fields (`sp|P00750|TPA_HUMAN`) or with a version (`NC_1234.1`)
    let matched = |name: &str| -> Option<String> {
        ids.iter().find(|i| **i == name).or_else(|| ids.iter().find(|i| name.split('|').any(|f| f == **i))).or_else(|| ids.iter().find(|i| name.rsplit_once('.').is_some_and(|(b, _)| b == **i))).map(|s| s.to_string())
    };
    let fa: String = seqs.docs.iter().filter_map(|d| matched(&d.name).map(|id| format!(">{id}\n{}\n", d.seq))).collect();
    let docs = formats::parse_gff3_with_sequence(gff_text, &fa);
    if docs.is_empty() { return Err(format!("None of the sequence names in {sequence_name} match the annotation file, so nothing could be placed.")) }
    Ok(Parsed { format: "gff3".into(), docs })
}

// ───────────────────────── export formats ─────────────────────────

/// A format written by Export or by `convert` (the formats of `formats::SAVE_FORMATS` are written by Save and are not repeated).
#[derive(Debug, Clone, Copy)]
pub struct ExportFormat {
    pub id: &'static str,
    pub label: &'static str,
    pub exts: &'static [&'static str],
    /// A binary file (`Out::Bytes`).
    pub binary: bool,
    /// Writes every record given; the others write one.
    pub multi: bool,
    pub nucleotide_only: bool,
}

pub const EXPORT_FORMATS: &[ExportFormat] = &[
    ExportFormat { id: "ape", label: "ApE (GenBank with colours)", exts: &["ape"], binary: false, multi: false, nucleotide_only: true },
    ExportFormat { id: "sbol2", label: "SBOL 2 (RDF/XML)", exts: &["sbol", "rdf"], binary: false, multi: true, nucleotide_only: false },
    ExportFormat { id: "sbol3", label: "SBOL 3 (RDF/XML)", exts: &["xml"], binary: false, multi: true, nucleotide_only: false },
    ExportFormat { id: "xdna", label: "DNA Strider / Serial Cloner (.xdna, .xprt)", exts: &["xdna", "xprt"], binary: true, multi: false, nucleotide_only: false },
    ExportFormat { id: "gtf", label: "GTF (features)", exts: &["gtf"], binary: false, multi: false, nucleotide_only: true },
    ExportFormat { id: "bed", label: "BED12 (features)", exts: &["bed"], binary: false, multi: false, nucleotide_only: true },
    ExportFormat { id: "features-csv", label: "Feature table (CSV)", exts: &["csv"], binary: false, multi: false, nucleotide_only: true },
    ExportFormat { id: "fastq", label: "FASTQ (quality kept if the sequence came from FASTQ)", exts: &["fastq", "fq"], binary: false, multi: true, nucleotide_only: true },
    ExportFormat { id: "gcg", label: "GCG sequence file", exts: &["gcg"], binary: false, multi: false, nucleotide_only: false },
    ExportFormat { id: "clustal", label: "Clustal alignment", exts: &["aln", "clustal"], binary: false, multi: true, nucleotide_only: false },
    ExportFormat { id: "stockholm", label: "Stockholm alignment", exts: &["sto", "sth"], binary: false, multi: true, nucleotide_only: false },
    ExportFormat { id: "phylip", label: "PHYLIP alignment (10-letter names)", exts: &["phy", "phylip"], binary: false, multi: true, nucleotide_only: false },
    ExportFormat { id: "phylip-relaxed", label: "PHYLIP alignment (relaxed names)", exts: &["phyr"], binary: false, multi: true, nucleotide_only: false },
];

pub fn export_format(id: &str) -> Option<&'static ExportFormat> { EXPORT_FORMATS.iter().find(|f| f.id == id) }
/// The format written for a file extension (the first that lists it).
pub fn export_format_for_ext(ext: &str) -> Option<&'static ExportFormat> { EXPORT_FORMATS.iter().find(|f| f.exts.contains(&ext)) }

#[derive(Debug)]
pub enum Out { Text(String), Bytes(Vec<u8>) }
#[derive(Debug)]
pub struct Exported { pub out: Out, pub notes: Vec<String> }
impl Exported {
    pub fn bytes(&self) -> Vec<u8> { match &self.out { Out::Text(t) => t.clone().into_bytes(), Out::Bytes(b) => b.clone() } }
}

/// Writes `docs` (one for a format that writes one record) in the format with this id. `namespace` is the SBOL base address.
pub fn export(id: &str, docs: &[Doc], namespace: Option<&str>) -> Result<Exported, String> {
    let f = export_format(id).ok_or_else(|| format!("Unknown export format {id}"))?;
    let first = docs.first().ok_or("There is nothing to write.")?;
    if f.nucleotide_only && docs.iter().any(|d| d.molecule == "protein") { return Err(format!("{} holds nucleotide sequences; a protein cannot be written in it.", f.label)) }
    let mut wo = WriteOpts { warnings: Some(vec![]), ..Default::default() };
    let mut notes: Vec<String> = vec![];
    let text = |t: String| Out::Text(t);
    let ns = namespace.unwrap_or("https://example.org/clonebio");
    let out = match id {
        "ape" => text(ape::write(first, &mut wo)),
        "sbol2" => text(sbol2::write(docs, ns)?),
        "sbol3" => text(sbol3::write(docs, ns)?),
        "xdna" => { let w = xdna::write(first)?; notes = w.warnings; Out::Bytes(w.bytes) }
        "gtf" => text(seqfiles::write_gtf(first)?),
        "bed" => text(crate::exports::bed(first)?),
        "features-csv" => text(seqfiles::features_csv(first)?),
        "fastq" => { let (t, n) = seqfiles::write_fastq(docs)?; notes = n; text(t) }
        "gcg" => text(seqfiles::write_gcg(first)),
        "clustal" => text(alignfmt::write_clustal(&alignfmt::from_docs(docs)?)?),
        "stockholm" => text(alignfmt::write_stockholm(&alignfmt::from_docs(docs)?)?),
        "phylip" | "phylip-relaxed" => { let (t, n) = alignfmt::write_phylip(&alignfmt::from_docs(docs)?, id == "phylip-relaxed")?; notes = n; text(t) }
        _ => return Err(format!("Unknown export format {id}")),
    };
    for w in wo.warnings.unwrap_or_default() { notes.push(w.message) }
    if !f.multi && docs.len() > 1 { notes.push(format!("{} writes one record; only \"{}\" was written.", f.label, first.name)) }
    if matches!(id, "sbol2" | "sbol3") && namespace.is_none() { notes.push("The address https://example.org/clonebio stands in for your own; change it before sharing the file.".into()) }
    Ok(Exported { out, notes })
}

/// For ApE's Save As: the ids of Save formats this module adds to `formats::SAVE_FORMATS`.
pub fn is_ape_text(text: &str) -> bool { ape::is_ape(text) }
