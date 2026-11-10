// Metadata for each golden entry: what it is for, how it round-trips, which digests are pinned. Merged with the files from generate.js by scripts/golden-update.js.
// 'roundtrip' names the writer used for the parse -> write -> parse check; null means the entry is not a round-trip subject (for example an error case).
// 'pendingFix' lists behaviour in the expected file that is the reader's current result but not the correct one (see docs/specs/wave0/02): the entry
// stays in the corpus so the fix shows up as a reviewed change to its expected file.
'use strict';

const COMMON = ['EcoRI', 'HindIII', 'BamHI', 'XbaI', 'SalI', 'PstI', 'KpnI', 'SacI', 'NcoI', 'NdeI', 'XhoI', 'NotI'];

module.exports = {
  'gb-small-circular': { kind: 'genbank', properties: ['circular', 'single-record', 'feature-table', 'MCS'], roundtrip: 'gbk', digests: [{ id: 'EcoRI-HindIII', names: ['EcoRI', 'HindIII'] }] },
  'gb-large-features': { kind: 'genbank', properties: ['circular', '35-features', 'join', 'complement', 'complement-join'], roundtrip: 'gbk' },
  'gb-linear-joins': { kind: 'genbank', properties: ['linear', 'join', 'complement-join', 'mixed-strand-join', 'partial-ends', 'between-bases'], roundtrip: 'gbk', pendingFix: ['partial markers < and > are not kept in the parsed location', 'a site between bases (100^101) is read as the range 100..101', 'a join with parts on different strands takes the strand of its first part as the feature strand'] },
  'gb-origin-span': { kind: 'genbank', properties: ['circular', 'spans-origin', 'join', 'complement-join'], roundtrip: 'gbk' },
  'gb-iupac': { kind: 'genbank', properties: ['linear', 'iupac-codes', 'long-N-run'], roundtrip: 'gbk' },
  'gb-lowercase-mixed': { kind: 'genbank', properties: ['linear', 'lowercase-origin', 'mixed-case-line'], roundtrip: 'gbk' },
  'gb-crlf-no-final-newline': { kind: 'genbank', properties: ['linear', 'crlf', 'no-final-newline'], roundtrip: 'gbk' },
  'gb-bom': { kind: 'genbank', properties: ['circular', 'byte-order-mark'], roundtrip: 'gbk' },
  'gb-multirecord': { kind: 'genbank', properties: ['3-records', 'mixed-topology'], roundtrip: 'gbk' },
  'gb-long-qualifiers': { kind: 'genbank', properties: ['linear', 'wrapped-qualifier'], roundtrip: 'gbk' },
  'gb-translation-codon-start': { kind: 'genbank', properties: ['linear', 'translation-qualifier', 'codon_start=2'], roundtrip: 'gbk' },
  'gp-genpept': { kind: 'genbank', properties: ['protein', 'genpept'], roundtrip: 'gp' },
  'fa-single-wrap60': { kind: 'fasta', properties: ['single-record', 'wrapped-60'], roundtrip: 'fa' },
  'fa-multi-wrap80': { kind: 'fasta', properties: ['3-records', 'wrapped-80'], roundtrip: 'fa' },
  'fa-unwrapped': { kind: 'fasta', properties: ['single-record', 'unwrapped'], roundtrip: 'fa' },
  'fa-multi-wrap60': { kind: 'fasta', properties: ['2-records', 'wrapped-60'], roundtrip: 'fa' },
  'fa-protein-star-x': { kind: 'fasta', properties: ['protein', 'terminal-stop', 'unknown-residue-X'], roundtrip: 'fa' },
  'embl-basic': { kind: 'embl', properties: ['linear', 'join', 'complement', 'SQ-header-counts'], roundtrip: 'embl' },
  'gff3-fasta': { kind: 'gff3', properties: ['embedded-FASTA', 'parent-child', 'multi-part-CDS'], roundtrip: 'gff3' },
  'gb-no-sites': { kind: 'genbank', properties: ['circular', 'zero-cut'], roundtrip: 'gbk', digests: [{ id: 'common-12', names: COMMON }] },
  'gb-dam-dcm': { kind: 'genbank', properties: ['linear', 'dam-site', 'dcm-site', 'methylation-notes'], roundtrip: 'gbk', digests: [{ id: 'bcl-dpn-mbo', names: ['BclI', 'EcoRII', 'MboI', 'Sau3AI', 'DpnI', 'DpnII'] }] },
  'gb-repeats': { kind: 'genbank', properties: ['linear', 'homopolymer', 'tandem-repeat'], roundtrip: 'gbk' },
  'fa-empty': { kind: 'fasta', properties: ['empty-file', 'error-case'], roundtrip: null },
  'fa-one-base': { kind: 'fasta', properties: ['one-base'], roundtrip: 'fa' },
};
