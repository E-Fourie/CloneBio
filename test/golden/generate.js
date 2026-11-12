// Makes every file of the golden corpus (Wave 0 spec 03, section 7). All entries are synthetic: built here from a seeded generator and
// hand-written templates, never downloaded, never copied from a vendor. They are declared CC0 in manifest.json. The records are written
// with their own small writers (not with the code under test) so that a writer bug cannot hide itself.
//   node test/golden/generate.js          rewrite the files in seq/ (no manifest change)
// The test regenerates each entry in memory and compares SHA-256 with the manifest, so generated files and generator cannot drift.
'use strict';
const P = require('../lib/prng.js');

const pad = (s, n) => String(s).padEnd(n);
function originBlock(seq, opts) {
  const o = Object.assign({ upper: false, width: 60 }, opts);
  const lines = [];
  for (let i = 0; i < seq.length; i += o.width) {
    const chunk = seq.slice(i, i + o.width).match(/.{1,10}/g).join(' ');
    lines.push(String(i + 1).padStart(9) + ' ' + (o.upper ? chunk : chunk.toLowerCase()));
  }
  return lines;
}
// qualifier lines wrapped at 80 columns with the 21-space indent GenBank uses
function qual(text) {
  const out = [];
  let rest = text;
  while (rest.length > 58) { out.push(rest.slice(0, 58)); rest = rest.slice(58); }
  out.push(rest);
  return out.map(l => ' '.repeat(21) + l);
}
function featureLines(f) {
  const loc = f[1];
  const head = '     ' + pad(f[0], 16) + loc;
  const lines = [head.length > 80 ? head : head];
  for (const q of f[2] || []) lines.push(...qual(q));
  return lines;
}
function genbank(o) {
  const L = [];
  const mol = o.mol || 'DNA';
  L.push('LOCUS       ' + pad(o.name, 16) + String(o.seq.length).padStart(7) + (mol === 'AA' ? ' aa            ' : ' bp    ' + pad(mol, 7)) + pad(o.circular ? 'circular' : 'linear', 9) + 'SYN ' + (o.date || '01-JAN-2026'));
  L.push('DEFINITION  ' + (o.definition || 'synthetic golden-corpus record.'));
  L.push('ACCESSION   ' + (o.accession || o.name));
  L.push('FEATURES             Location/Qualifiers');
  for (const f of o.features || []) L.push(...featureLines(f));
  L.push('ORIGIN');
  L.push(...originBlock(o.seq, { upper: o.upper }));
  L.push('//');
  return L.join(o.eol || '\n') + (o.noFinalNewline ? '' : (o.eol || '\n'));
}
function wrap(seq, n) { if (!n) return seq + '\n'; let o = ''; for (let i = 0; i < seq.length; i += n) o += seq.slice(i, i + n) + '\n'; return o; }
const fasta = (name, seq, n) => '>' + name + '\n' + wrap(seq, n);

const MCS = 'GAATTCGAGCTCGGTACCCGGGGATCCTCTAGAGTCGACCTGCAGGCATGCAAGCTT';          // EcoRI SacI KpnI SmaI BamHI XbaI SalI PstI SphI HindIII
const revcomp = s => s.split('').reverse().map(c => ({ A: 'T', C: 'G', G: 'C', T: 'A' }[c])).join('');
const slice = (s, a, b) => s.slice(a - 1, b);                              // 1-based inclusive, as in a feature table

function translate(dnaSeq) {
  const code = 'FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG';
  let p = '';
  for (let i = 0; i + 3 <= dnaSeq.length; i += 3) {
    const c = dnaSeq.slice(i, i + 3);
    p += code[[...c].reduce((n, ch) => n * 4 + 'TCAG'.indexOf(ch), 0)];
  }
  return p;
}

const E = {};   // id -> { path, bytes (Buffer) }
const put = (id, path, content) => { E[id] = { path, bytes: Buffer.isBuffer(content) ? content : Buffer.from(content, 'utf8') }; };

// 1 small circular plasmid, about 2.7 kb, with a multiple cloning site
{
  const r = P.mulberry32(101);
  const clean = x => x.replace(/GAATTC/g, 'GAGTTC').replace(/AAGCTT/g, 'AAGCTG');      // so the cloning site is the only EcoRI and HindIII site
  const left = clean(P.dnaString(r, 1100)), right = clean(P.dnaString(r, 1500));
  const seq = left + MCS + right;
  const m = left.length;
  put('gb-small-circular', 'seq/small-circular.gb', genbank({
    name: 'synPUC', circular: true, seq, definition: 'synthetic 2.7 kb circular vector with a multiple cloning site.', features: [
      ['source', '1..' + seq.length, ['/organism="synthetic construct"', '/mol_type="other DNA"']],
      ['misc_feature', (m + 1) + '..' + (m + MCS.length), ['/label=MCS', '/note="multiple cloning site"']],
      ['gene', 'complement(' + 150 + '..' + 1000 + ')', ['/gene="synR"']],
      ['CDS', 'complement(' + 150 + '..' + 1000 + ')', ['/gene="synR"', '/product="synthetic resistance"', '/codon_start=1']],
      ['rep_origin', (m + MCS.length + 400) + '..' + (m + MCS.length + 900), ['/label=ori']],
    ],
  }));
}
// 2 larger plasmid, about 10 kb, 36 features with joins
{
  const r = P.mulberry32(102);
  const seq = P.dnaString(r, 10000);
  const feats = [['source', '1..10000', ['/organism="synthetic construct"']]];
  for (let i = 0; i < 34; i++) {
    const a = 100 + i * 280, len = 90 + (i % 5) * 30;
    let loc = a + '..' + (a + len);
    if (i % 4 === 1) loc = 'complement(' + loc + ')';
    if (i % 7 === 3) loc = 'join(' + a + '..' + (a + 30) + ',' + (a + 60) + '..' + (a + 150) + ')';
    if (i % 11 === 5) loc = 'complement(join(' + a + '..' + (a + 30) + ',' + (a + 60) + '..' + (a + 150) + '))';
    feats.push([i % 3 ? 'CDS' : 'misc_feature', loc, ['/label=feat' + i, '/note="feature number ' + i + '"']]);
  }
  put('gb-large-features', 'seq/large-features.gb', genbank({ name: 'synBig', circular: true, seq, features: feats }));
}
// 3 linear record, join and complement(join())
{
  const r = P.mulberry32(103);
  const seq = P.dnaString(r, 1200);
  put('gb-linear-joins', 'seq/linear-joins.gb', genbank({
    name: 'synJoin', circular: false, seq, features: [
      ['mRNA', 'join(101..250,401..560,801..1000)', ['/gene="J1"']],
      ['CDS', 'complement(join(101..250,401..560,801..1000))', ['/gene="J2"']],
      ['exon', 'join(complement(11..40),60..90)', ['/note="mixed strands inside one join"']],
      ['misc_feature', '<1..>50', ['/note="partial at both ends"']],
      ['misc_feature', '100^101', ['/note="a site between two bases"']],
    ],
  }));
}
// 4 feature that spans the origin of a circular molecule
{
  const r = P.mulberry32(104);
  const seq = P.dnaString(r, 900);
  put('gb-origin-span', 'seq/origin-span.gb', genbank({
    name: 'synWrap', circular: true, seq, features: [
      ['gene', 'join(850..900,1..120)', ['/gene="wrapF"']],
      ['gene', 'complement(join(870..900,1..60))', ['/gene="wrapR"']],
      ['misc_feature', '300..420', ['/label=plain']],
    ],
  }));
}
// 5 every IUPAC code
put('gb-iupac', 'seq/iupac.gb', genbank({ name: 'synIUPAC', circular: false, seq: 'ACGTRYSWKMBDHVN'.repeat(4) + 'ACGTNNNNNNNNNNACGT', features: [['misc_feature', '1..15', ['/label=every_code']]] }));
// 6 lowercase ORIGIN (the writer above lowercases by default) and a mixed-case line
{
  const r = P.mulberry32(106);
  const seq = P.dnaString(r, 180);
  const text = genbank({ name: 'synCase', circular: false, seq, features: [['misc_feature', '1..30', ['/label=case']]] }).replace(/(\n\s+61 )(\S+)/, (m, a, b) => a + b.toUpperCase().replace(/^(.{3})(.*)$/, (x, y, z) => y + z.toLowerCase()));
  put('gb-lowercase-mixed', 'seq/lowercase-mixed.gb', text);
}
// 7 Windows line endings, last line without a newline
{
  const r = P.mulberry32(107);
  put('gb-crlf-no-final-newline', 'seq/crlf-no-final-newline.gb', genbank({ name: 'synCRLF', circular: false, seq: P.dnaString(r, 240), eol: '\r\n', noFinalNewline: true, features: [['gene', '10..99', ['/gene="crlf1"']]] }));
}
// 8 byte-order mark
{
  const r = P.mulberry32(108);
  const body = Buffer.from(genbank({ name: 'synBOM', circular: true, seq: P.dnaString(r, 240), features: [['gene', '10..99', ['/gene="bom1"']]] }), 'utf8');
  put('gb-bom', 'seq/bom.gb', Buffer.concat([Buffer.from([0xEF, 0xBB, 0xBF]), body]));
}
// 9 three records with different topologies
{
  const r = P.mulberry32(109);
  const a = genbank({ name: 'synMultiA', circular: true, seq: P.dnaString(r, 300), features: [['gene', '10..99', ['/gene="a"']]] });
  const b = genbank({ name: 'synMultiB', circular: false, seq: P.dnaString(r, 200), features: [['gene', 'complement(20..80)', ['/gene="b"']]] });
  const c = genbank({ name: 'synMultiC', circular: true, seq: P.dnaString(r, 150), features: [] });
  put('gb-multirecord', 'seq/multirecord.gb', a + b + c);
}
// 10 long qualifier values wrapped over many lines
{
  const r = P.mulberry32(110);
  const note = 'This note is deliberately long so that it wraps over many lines in the feature table: ' + 'alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu '.repeat(12).trim();
  put('gb-long-qualifiers', 'seq/long-qualifiers.gb', genbank({ name: 'synLong', circular: false, seq: P.dnaString(r, 400), features: [['misc_feature', '1..400', ['/note="' + note + '"', '/label=long']]] }));
}
// 11 translation qualifiers and a codon_start=2 feature
{
  const r = P.mulberry32(111);
  const cds1 = 'ATG' + P.dnaString(r, 60).replace(/T(AA|AG|GA)/g, 'TCA').slice(0, 57) + 'TAA';
  const cds2body = 'C' + 'ATG' + 'GCCATTGTAATGGGCCGCTGA';                       // one base off, so codon_start=2
  const seq = P.dnaString(r, 50) + cds1 + P.dnaString(r, 40) + cds2body + P.dnaString(r, 30);
  const s1 = 51, e1 = 50 + cds1.length, s2 = e1 + 41, e2 = s2 + cds2body.length - 1;
  put('gb-translation-codon-start', 'seq/translation-codon-start.gb', genbank({
    name: 'synTrans', circular: false, seq, features: [
      ['CDS', s1 + '..' + e1, ['/gene="t1"', '/codon_start=1', '/translation="' + translate(cds1).replace(/\*$/, '') + '"']],
      ['CDS', s2 + '..' + e2, ['/gene="t2"', '/codon_start=2', '/translation="' + translate(cds2body.slice(1)).replace(/\*$/, '') + '"']],
    ],
  }));
}
// 12 protein record (GenPept)
put('gp-genpept', 'seq/genpept.gp', genbank({
  name: 'synProt', mol: 'AA', circular: false, upper: true, seq: 'MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQAPILSRVGDGTQDNLSGAEKAVQVKVKALPDAQFEVV', features: [
    ['Protein', '1..70', ['/product="synthetic protein"']],
    ['Region', '10..30', ['/region_name="synthetic region"']],
  ],
}));
// 13 FASTA, five shapes
{
  const r = P.mulberry32(113);
  const s1 = P.dnaString(r, 200), s2 = P.dnaString(r, 130), s3 = P.dnaString(r, 77);
  put('fa-single-wrap60', 'seq/fasta-single-wrap60.fa', fasta('single record', s1, 60));
  put('fa-multi-wrap80', 'seq/fasta-multi-wrap80.fa', fasta('first one', s1, 80) + fasta('second', s2, 80) + fasta('third (short)', s3, 80));
  put('fa-unwrapped', 'seq/fasta-unwrapped.fa', fasta('one long line', s1, 0));
  put('fa-multi-wrap60', 'seq/fasta-multi-wrap60.fa', fasta('a', s2, 60) + fasta('b', s3, 60));
}
// 14 protein FASTA with terminal * and X
put('fa-protein-star-x', 'seq/fasta-protein-star-x.faa', '>prot with X and stop\nMKTAYIAKXXRQISFVKSHFSRQLEERLGLIEVQ*\n');
// 15 EMBL
{
  const r = P.mulberry32(115);
  const seq = P.dnaString(r, 300);
  const L = ['ID   synEMBL; SV 1; linear; genomic DNA; STD; SYN; ' + seq.length + ' BP.', 'XX', 'AC   SYN115;', 'XX', 'DE   synthetic golden-corpus EMBL record.', 'XX', 'FH   Key             Location/Qualifiers', 'FH'];
  L.push('FT   source          1..' + seq.length, 'FT                   /organism="synthetic construct"');
  L.push('FT   CDS             join(10..60,100..150)', 'FT                   /gene="e1"', 'FT   misc_feature    complement(200..250)', 'FT                   /note="reverse feature"');
  L.push('XX');
  const counts = { A: 0, C: 0, G: 0, T: 0 }; for (const ch of seq) counts[ch]++;
  L.push('SQ   Sequence ' + seq.length + ' BP; ' + counts.A + ' A; ' + counts.C + ' C; ' + counts.G + ' G; ' + counts.T + ' T; 0 other;');
  for (let i = 0; i < seq.length; i += 60) {
    const chunk = seq.slice(i, i + 60).toLowerCase();
    const groups = chunk.match(/.{1,10}/g).join(' ');
    L.push('     ' + pad(groups, 66) + String(Math.min(i + 60, seq.length)).padStart(10));
  }
  L.push('//');
  put('embl-basic', 'seq/basic.embl', L.join('\n') + '\n');
}
// 16 GFF3 with an embedded ##FASTA block and a CDS with parent and child lines
{
  const r = P.mulberry32(116);
  const seq = P.dnaString(r, 400);
  const L = ['##gff-version 3', '##sequence-region ctg1 1 400',
    'ctg1\tsyn\tgene\t21\t200\t.\t+\t.\tID=gene1;Name=g1',
    'ctg1\tsyn\tmRNA\t21\t200\t.\t+\t.\tID=mrna1;Parent=gene1',
    'ctg1\tsyn\tCDS\t21\t80\t.\t+\t0\tID=cds1;Parent=mrna1',
    'ctg1\tsyn\tCDS\t121\t200\t.\t+\t0\tID=cds1;Parent=mrna1',
    'ctg1\tsyn\tgene\t251\t350\t.\t-\t.\tID=gene2;Name=g2', '##FASTA', '>ctg1'];
  put('gff3-fasta', 'seq/with-fasta.gff3', L.join('\n') + '\n' + wrap(seq, 60));
}
// 23 a sequence with none of the common 6-cutter sites (only CA, CT and AAT/TTA words: no palindrome of six that these enzymes need)
{
  const r = P.mulberry32(123);
  let seq = '';
  while (seq.length < 600) seq += ['CAC', 'CTC', 'ACA', 'TCT', 'AAC', 'TTC'][Math.floor(r() * 6)];
  put('gb-no-sites', 'seq/no-sites.gb', genbank({ name: 'synNoSites', circular: true, seq, features: [['misc_feature', '1..60', ['/label=plain']]] }));
}
// 24 a Dam site overlapping a BclI site and a Dcm site (CCWGG)
{
  const r = P.mulberry32(124);
  const seq = P.dnaString(r, 80).replace(/TGATCA|CCAGG|CCTGG|GATC/g, 'AAAAAA') + 'AATGATCAAT' + P.dnaString(r, 40).replace(/TGATCA|CCAGG|CCTGG|GATC/g, 'AAAAAA') + 'GCCTGGAC' + P.dnaString(r, 60).replace(/TGATCA|CCAGG|CCTGG|GATC/g, 'AAAAAA');
  put('gb-dam-dcm', 'seq/dam-dcm.gb', genbank({ name: 'synMeth', circular: false, seq, features: [['misc_feature', '81..90', ['/label=dam_bcl']]] }));
}
// 25 homopolymer runs and tandem repeats
put('gb-repeats', 'seq/repeats.gb', genbank({ name: 'synRepeat', circular: false, seq: 'GATTACA' + 'A'.repeat(18) + 'CGCG' + 'GT'.repeat(15) + 'TTTTTTTTTT' + 'GGATCC' + 'ACGTAC'.repeat(8) + 'CCCCCC', features: [['repeat_region', '26..29', ['/rpt_type=tandem']]] }));
// 26 empty and one base
put('fa-empty', 'seq/empty.fa', '');
put('fa-one-base', 'seq/one-base.fa', '>one\nA\n');

module.exports = E;

if (require.main === module) {
  const fs = require('node:fs');
  const path = require('node:path');
  for (const e of Object.values(E)) { fs.mkdirSync(path.dirname(path.join(__dirname, e.path)), { recursive: true }); fs.writeFileSync(path.join(__dirname, e.path), e.bytes); }
  console.log(Object.keys(E).length + ' files written under test/golden/seq');
}
