//! Sequence Ontology typing for feature types. Port of `main:app/js/core/so.js`.
//!
//! GFF3 names a feature's type with a term of the Sequence Ontology (or its accession). Flat files name it with a key of the
//! INSDC feature table. This module is the one small table that connects the two. Every row was checked against the
//! ontology's own so.obo on 2026-11-27 (data-version 2026-08-07).

/// `[INSDC feature key, SO term name, SO accession]`
pub const ROWS: &[[&str; 3]] = &[
    ["gene", "gene", "SO:0000704"],
    ["mRNA", "mRNA", "SO:0000234"],
    ["CDS", "CDS", "SO:0000316"],
    ["exon", "exon", "SO:0000147"],
    ["intron", "intron", "SO:0000188"],
    ["5'UTR", "five_prime_UTR", "SO:0000204"],
    ["3'UTR", "three_prime_UTR", "SO:0000205"],
    ["rRNA", "rRNA", "SO:0000252"],
    ["tRNA", "tRNA", "SO:0000253"],
    ["tmRNA", "tmRNA", "SO:0000584"],
    ["ncRNA", "ncRNA", "SO:0000655"],
    ["misc_RNA", "transcript", "SO:0000673"],
    ["prim_transcript", "primary_transcript", "SO:0000185"],
    ["precursor_RNA", "primary_transcript", "SO:0000185"],
    ["operon", "operon", "SO:0000178"],
    ["sig_peptide", "signal_peptide", "SO:0000418"],
    ["mat_peptide", "mature_protein_region", "SO:0000419"],
    ["transit_peptide", "transit_peptide", "SO:0000725"],
    ["promoter", "promoter", "SO:0000167"],
    ["terminator", "terminator", "SO:0000141"],
    ["attenuator", "attenuator", "SO:0000140"],
    ["enhancer", "enhancer", "SO:0000165"],
    ["regulatory", "regulatory_region", "SO:0005836"],
    ["polyA_signal", "polyA_signal_sequence", "SO:0000551"],
    ["polyA_site", "polyA_site", "SO:0000553"],
    ["RBS", "ribosome_entry_site", "SO:0000139"],
    ["CAAT_signal", "CAAT_signal", "SO:0000172"],
    ["TATA_signal", "TATA_box", "SO:0000174"],
    ["GC_signal", "GC_rich_promoter_region", "SO:0000173"],
    ["-10_signal", "minus_10_signal", "SO:0000175"],
    ["-35_signal", "minus_35_signal", "SO:0000176"],
    ["protein_bind", "protein_binding_site", "SO:0000410"],
    ["misc_binding", "binding_site", "SO:0000409"],
    ["primer_bind", "primer_binding_site", "SO:0005850"],
    ["rep_origin", "origin_of_replication", "SO:0000296"],
    ["oriT", "oriT", "SO:0000724"],
    ["misc_recomb", "recombination_feature", "SO:0000298"],
    ["repeat_region", "repeat_region", "SO:0000657"],
    ["LTR", "long_terminal_repeat", "SO:0000286"],
    ["mobile_element", "mobile_genetic_element", "SO:0001037"],
    ["D-loop", "D_loop", "SO:0000297"],
    ["telomere", "telomere", "SO:0000624"],
    ["centromere", "centromere", "SO:0000577"],
    ["iDNA", "iDNA", "SO:0000723"],
    ["stem_loop", "stem_loop", "SO:0000313"],
    ["misc_structure", "sequence_secondary_structure", "SO:0000002"],
    ["variation", "sequence_variant", "SO:0001060"],
    ["misc_difference", "sequence_difference", "SO:0000413"],
    ["modified_base", "modified_DNA_base", "SO:0000305"],
    ["STS", "STS", "SO:0000331"],
    ["gap", "gap", "SO:0000730"],
    ["misc_feature", "region", "SO:0000001"],
];

/// Where the table was checked.
pub const STATUS_STATUS: &str = "verified";
pub const STATUS_CHECKED_ON: &str = "2026-11-27";
pub const STATUS_SOURCE: &str = "The Sequence Ontology so.obo, data-version 2026-08-07 (The-Sequence-Ontology/SO-Ontologies)";
pub const STATUS_NOTE: &str = "Every accession and term name in ROWS was compared with the ontology file; none is obsolete.";

fn row_of_key(key: &str) -> Option<&'static [&'static str; 3]> { ROWS.iter().find(|r| r[0] == key) }

/// The SO term for an INSDC key, or `None`.
pub fn term_for_key(key: &str) -> Option<&'static str> { row_of_key(key).map(|r| r[1]) }
/// The SO accession for an INSDC key, or `None`.
pub fn accession_for_key(key: &str) -> Option<&'static str> { row_of_key(key).map(|r| r[2]) }
/// The INSDC key for a GFF3 type column (term name, accession or key); anything unknown comes back unchanged.
/// Two keys can share a term; the first row is the one read back.
pub fn key_for_term(t: &str) -> String {
    if let Some(r) = ROWS.iter().find(|r| r[1] == t) { return r[0].to_string() }
    if let Some(r) = ROWS.iter().find(|r| r[2] == t) { return r[0].to_string() }
    t.to_string()
}
pub fn is_mapped(key: &str) -> bool { row_of_key(key).is_some() }
