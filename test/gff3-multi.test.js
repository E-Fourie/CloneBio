// GFF3 writer for several records in one file (Wave 1 spec 03, R-G4 writer side): one ##gff-version, one region per record, one ##FASTA section.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');

const feat = (type, from, to, label) => ({ type, name: label, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: { label: [label] } });
const A = () => F.makeDoc({ name: 'plasmidA', seq: 'ACGT'.repeat(30), circular: true, features: [feat('CDS', 0, 30, 'cdsA'), feat('misc_feature', 40, 60, 'mf')] });
const B = () => F.makeDoc({ name: 'plasmidB', seq: 'TTGCA'.repeat(20), features: [feat('CDS', 5, 35, 'cdsB')] });

test('one version line, one sequence-region per record, one ##FASTA with every sequence', () => {
  const text = F.writeGff3Records([A(), B()]);
  const lines = text.split('\n');
  assert.strictEqual(lines.filter(l => l.startsWith('##gff-version')).length, 1);
  assert.strictEqual(lines.filter(l => l === '##FASTA').length, 1);
  assert.deepStrictEqual(lines.filter(l => l.startsWith('##sequence-region')), ['##sequence-region plasmidA 1 120', '##sequence-region plasmidB 1 100']);
  assert.ok(lines.indexOf('##FASTA') > lines.findIndex(l => /^plasmidB\t/.test(l)), 'every feature line comes before ##FASTA');
  assert.deepStrictEqual(lines.filter(l => l.startsWith('>')), ['>plasmidA circular', '>plasmidB']);
});

test('reading it back gives both documents with their features and topology', () => {
  const back = F.parseGff3(F.writeGff3Records([A(), B()]));
  assert.strictEqual(back.length, 2);
  assert.deepStrictEqual(back.map(d => [d.name, d.seq.length, d.circular, d.features.length]), [['plasmidA', 120, true, 2], ['plasmidB', 100, false, 1]]);
  assert.strictEqual(back[1].features[0].name, 'cdsB');
  assert.deepStrictEqual(back[1].features[0].locations.map(l => [l.from, l.to]), [[5, 35]]);
});

test('a feature ID is unique in the whole file, and a repeated record name is renamed with a warning', () => {
  const w = [];
  const text = F.writeGff3Records([A(), A()], { warnings: w });
  const ids = text.split('\n').filter(l => l && !l.startsWith('#') && l.split('\t').length >= 9).map(l => /ID=([^;]+)/.exec(l.split('\t')[8])[1]);
  assert.strictEqual(new Set(ids).size, ids.length, ids.join());
  assert.ok(w.some(x => x.code === 'GFF_SEQID_RENAMED'));
  assert.strictEqual(F.parseGff3(text).length, 2);
});

test('a single document gives the same text as writeGff3, and an empty list or a protein is refused', () => {
  assert.strictEqual(F.writeGff3Records([A()]), F.writeGff3(A()));
  assert.throws(() => F.writeGff3Records([]), /no record/);
  assert.throws(() => F.writeGff3Records([A(), F.makeDoc({ name: 'p', seq: 'MKV', molecule: 'protein' })]), /nucleotide/);
});
