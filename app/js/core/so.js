// Sequence Ontology typing for feature types (Wave 1 spec 03, requirements R-O1 to R-O3).
//
// GFF3 names a feature's type with a term of the Sequence Ontology (or its accession). Flat files name it with a key of the
// INSDC feature table. This module is the one small table that connects the two.
//
// Sources, both published and freely usable:
//   - The Sequence Ontology (so.obo; each row's accession and term name are the ontology's own `id` and `name`),
//     Eilbeck K et al. 2005, Genome Biology 6:R44, and the GFF3 specification that points to it.
//   - The INSDC feature table definition (the left column: feature keys), https://www.insdc.org/submitting-standards/feature-table/
// Every row was checked against the ontology's own so.obo on 2026-11-27 (data-version 2026-08-07): each accession exists, is not
// obsolete, and carries exactly the term name written here. `STATUS` says so. Re-run the check against the current so.obo before a
// release; two rows (oriT, iDNA) read as the ontology's short primary names, not the spelled-out synonyms.
//
//   const so = CloneBio.so;
//   so.termForKey('rep_origin')            -> 'origin_of_replication'
//   so.accessionForKey('CDS')              -> 'SO:0000316'
//   so.keyForTerm('SO:0000316')            -> 'CDS'        (a term name, an accession or an INSDC key all work)
//   so.keyForTerm('anything else')         -> 'anything else'  (unknown types pass through unchanged)
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).so = api;
})(typeof self !== 'undefined' ? self : this, function () {
  // [INSDC feature key, SO term name, SO accession]
  const ROWS = [
    // genes and transcripts
    ['gene', 'gene', 'SO:0000704'],
    ['mRNA', 'mRNA', 'SO:0000234'],
    ['CDS', 'CDS', 'SO:0000316'],
    ['exon', 'exon', 'SO:0000147'],
    ['intron', 'intron', 'SO:0000188'],
    ["5'UTR", 'five_prime_UTR', 'SO:0000204'],
    ["3'UTR", 'three_prime_UTR', 'SO:0000205'],
    ['rRNA', 'rRNA', 'SO:0000252'],
    ['tRNA', 'tRNA', 'SO:0000253'],
    ['tmRNA', 'tmRNA', 'SO:0000584'],
    ['ncRNA', 'ncRNA', 'SO:0000655'],
    ['misc_RNA', 'transcript', 'SO:0000673'],
    ['prim_transcript', 'primary_transcript', 'SO:0000185'],
    ['precursor_RNA', 'primary_transcript', 'SO:0000185'],
    ['operon', 'operon', 'SO:0000178'],
    // peptides
    ['sig_peptide', 'signal_peptide', 'SO:0000418'],
    ['mat_peptide', 'mature_protein_region', 'SO:0000419'],
    ['transit_peptide', 'transit_peptide', 'SO:0000725'],
    // regulation and binding
    ['promoter', 'promoter', 'SO:0000167'],
    ['terminator', 'terminator', 'SO:0000141'],
    ['attenuator', 'attenuator', 'SO:0000140'],
    ['enhancer', 'enhancer', 'SO:0000165'],
    ['regulatory', 'regulatory_region', 'SO:0005836'],
    ['polyA_signal', 'polyA_signal_sequence', 'SO:0000551'],
    ['polyA_site', 'polyA_site', 'SO:0000553'],
    ['RBS', 'ribosome_entry_site', 'SO:0000139'],
    ['CAAT_signal', 'CAAT_signal', 'SO:0000172'],
    ['TATA_signal', 'TATA_box', 'SO:0000174'],
    ['GC_signal', 'GC_rich_promoter_region', 'SO:0000173'],
    ['-10_signal', 'minus_10_signal', 'SO:0000175'],
    ['-35_signal', 'minus_35_signal', 'SO:0000176'],
    ['protein_bind', 'protein_binding_site', 'SO:0000410'],
    ['misc_binding', 'binding_site', 'SO:0000409'],
    ['primer_bind', 'primer_binding_site', 'SO:0005850'],
    // replication, recombination, repeats, mobile elements
    ['rep_origin', 'origin_of_replication', 'SO:0000296'],
    ['oriT', 'oriT', 'SO:0000724'],
    ['misc_recomb', 'recombination_feature', 'SO:0000298'],
    ['repeat_region', 'repeat_region', 'SO:0000657'],
    ['LTR', 'long_terminal_repeat', 'SO:0000286'],
    ['mobile_element', 'mobile_genetic_element', 'SO:0001037'],
    ['D-loop', 'D_loop', 'SO:0000297'],
    ['telomere', 'telomere', 'SO:0000624'],
    ['centromere', 'centromere', 'SO:0000577'],
    ['iDNA', 'iDNA', 'SO:0000723'],
    // structure, variation, other
    ['stem_loop', 'stem_loop', 'SO:0000313'],
    ['misc_structure', 'sequence_secondary_structure', 'SO:0000002'],
    ['variation', 'sequence_variant', 'SO:0001060'],
    ['misc_difference', 'sequence_difference', 'SO:0000413'],
    ['modified_base', 'modified_DNA_base', 'SO:0000305'],
    ['STS', 'STS', 'SO:0000331'],
    ['gap', 'gap', 'SO:0000730'],
    ['misc_feature', 'region', 'SO:0000001']
  ];

  const byKey = new Map(), byTerm = new Map(), byAcc = new Map();
  for (const [key, term, acc] of ROWS) {
    byKey.set(key, { key, term, acc });
    if (!byTerm.has(term)) byTerm.set(term, key);      // two keys can share a term; the first row is the one read back
    if (!byAcc.has(acc)) byAcc.set(acc, key);
  }

  const termForKey = key => (byKey.has(key) ? byKey.get(key).term : null);
  const accessionForKey = key => (byKey.has(key) ? byKey.get(key).acc : null);
  // The INSDC key for a GFF3 type column (term name, accession or key); anything unknown comes back unchanged.
  const keyForTerm = t => {
    const s = String(t);
    if (byTerm.has(s)) return byTerm.get(s);
    if (byAcc.has(s)) return byAcc.get(s);
    return s;
  };
  const isMapped = key => byKey.has(key);

  const STATUS = { status: 'verified', checkedOn: '2026-11-27', source: "The Sequence Ontology so.obo, data-version 2026-08-07 (The-Sequence-Ontology/SO-Ontologies)", note: 'Every accession and term name in ROWS was compared with the ontology file; none is obsolete.' };

  return { ROWS, termForKey, accessionForKey, keyForTerm, isMapped, STATUS };
});
