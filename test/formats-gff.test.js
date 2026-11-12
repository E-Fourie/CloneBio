// GFF3 profile: defects D9, D10, D11, D2 (GFF3 half) and D23, property P11.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');

const SEQ = 'ACGT'.repeat(25);
const gff = (rows, circ) => ['##gff-version 3', '##sequence-region s 1 100', ['s', 'CloneBio', 'region', 1, 100, '.', '+', '.', 'ID=s_region;Name=s' + (circ ? ';Is_circular=true' : '')].join('\t')]
  .concat(rows.map(r => r.join('\t'))).concat(['##FASTA', '>s' + (circ ? ' circular' : ''), SEQ, '']).join('\n');
const row = (type, a, b, strand, phase, attrs) => ['s', 'src', type, a, b, '.', strand, phase, attrs];
const flat = f => f.locations.map(l => [l.from, l.to, l.strand]);

test('D9: parts of a minus-strand CDS written in ascending order are read in reading order, phase from the first part read', () => {
  const d = F.parseGff3(gff([row('CDS', 10, 30, '-', '2', 'ID=c1'), row('CDS', 50, 90, '-', '0', 'ID=c1')]))[0];
  assert.deepStrictEqual(flat(d.features[0]), [[49, 90, -1], [9, 30, -1]]);
  assert.strictEqual(d.features[0].qualifiers.codon_start, undefined);
  const plus = F.parseGff3(gff([row('CDS', 50, 90, '+', '1', 'ID=c2'), row('CDS', 10, 30, '+', '0', 'ID=c2')]))[0];
  assert.deepStrictEqual(flat(plus.features[0]), [[9, 30, 1], [49, 90, 1]]);
  assert.strictEqual(plus.features[0].qualifiers.codon_start, undefined);
  const shifted = F.parseGff3(gff([row('CDS', 10, 30, '+', '1', 'ID=c3'), row('CDS', 50, 90, '+', '1', 'ID=c3')]))[0];
  assert.deepStrictEqual(shifted.features[0].qualifiers.codon_start, ['2']);
});

test('D9: parts over the origin of a circular record are read across it', () => {
  const p = F.parseGff3(gff([row('misc_feature', 1, 5, '+', '.', 'ID=w'), row('misc_feature', 95, 100, '+', '.', 'ID=w')], true))[0];
  assert.deepStrictEqual(flat(p.features[0]), [[94, 100, 1], [0, 5, 1]]);
  const m = F.parseGff3(gff([row('misc_feature', 1, 5, '-', '.', 'ID=w'), row('misc_feature', 95, 100, '-', '.', 'ID=w')], true))[0];
  assert.deepStrictEqual(flat(m.features[0]), [[0, 5, -1], [94, 100, -1]]);
});

test('D10: every part of a CDS gets its own phase', () => {
  const d = F.makeDoc({ name: 's', seq: SEQ, features: [{ type: 'CDS', name: 'c', strand: 1, locations: [{ from: 0, to: 10, strand: 1 }, { from: 20, to: 30, strand: 1 }], qualifiers: { label: ['c'] } }] });
  const lines = F.writeGff3(d).split('\n').filter(l => /\tCDS\t/.test(l));
  assert.deepStrictEqual(lines.map(l => l.split('\t')[7]), ['0', '2']);
  assert.ok(lines.every(l => /clonebio_part=/.test(l)));
});

test('D11: coordinates outside the sequence are refused with a warning, hierarchy data is kept', () => {
  const d = F.parseGff3(gff([row('CDS', 200, 300, '+', '0', 'ID=bad'), row('gene', 3, 20, '+', '.', 'ID=g1'), Object.assign(row('mRNA', 3, 20, '+', '.', 'ID=m1;Parent=g1'), { 5: '7.5' }), row('misc_feature', 0, 4, '+', '.', 'ID=zero'), row('misc_feature', 9, 4, '+', '.', 'ID=rev')]))[0];
  assert.deepStrictEqual(d.features.map(f => f.gff && f.gff.id), ['g1', 'm1']);
  assert.strictEqual(d.features[1].gff.parent, 'g1');
  assert.strictEqual(d.features[1].gff.source, 'src');
  assert.strictEqual(d.features[1].gff.score, '7.5');
  assert.strictEqual(d.meta.warnings.filter(w => w.code === 'LOC_RANGE').length, 3);
  const back = F.parseGff3(F.writeGff3(d))[0];
  assert.deepStrictEqual(back.features.map(f => f.gff), d.features.map(f => f.gff));
  assert.match(F.writeGff3(d), /Parent=g1/);
});

test('D2: a site is written as one position with a site marker and read back as a site', () => {
  const d = F.makeDoc({ name: 's', seq: SEQ, features: [{ type: 'misc_feature', name: 'x', strand: 1, locations: [{ from: 5, to: 5, strand: 1 }], qualifiers: { label: ['x'] } }] });
  const text = F.writeGff3(d);
  const line = text.split('\n').find(l => /\tmisc_feature\t|\tregion\t.*ID=feature/.test(l) && /clonebio_site/.test(l)).split('\t');
  assert.deepStrictEqual([line[3], line[4]], ['5', '5']);
  assert.match(line[8], /clonebio_site=5/);
  assert.deepStrictEqual(F.parseGff3(text)[0].features[0].locations, [{ from: 5, to: 5, strand: 1, site: true }]);
  // without the marker the same columns are one base
  assert.deepStrictEqual(F.parseGff3(gff([row('misc_feature', 5, 5, '+', '.', 'ID=a')]))[0].features[0].locations, [{ from: 4, to: 5, strand: 1 }]);
});

test('GFF3 keeps partial ends, pragmas and says what it cannot hold', () => {
  const d = F.makeDoc({ name: 's', seq: SEQ, meta: { gffPragmas: ['##species http://example.org/1'], references: [{ n: 1, title: 't' }] }, features: [
    { type: 'misc_feature', name: 'x', strand: 1, locations: [{ from: 0, to: 9, strand: 1, openFrom: true, fromMax: 2 }], qualifiers: {}, remote: 'join(1..9,AB1.1:1..2)' }] });
  const w = [], text = F.writeGff3(d, { warnings: w });
  assert.deepStrictEqual(w.map(x => x.code).sort(), ['FMT_UNSUPPORTED_BY_TARGET', 'HDR_DROPPED', 'LOC_REMOTE']);
  const back = F.parseGff3(text)[0];
  assert.strictEqual(back.features[0].locations[0].openFrom, true);
  assert.deepStrictEqual(back.meta.gffPragmas, ['##species http://example.org/1']);
});

test('D23: a primer site that does not pair is counted in a warning and kept in the file, not lost silently', () => {
  const seq = 'ACGTTGCAAGGCTTACCGGATCCAATTGGCATGCAAATTTGGGCCCAAATTTGGG'.repeat(2);
  const note = seq.slice(30, 49) + (seq[49] === 'A' ? 'C' : 'A');
  const d = F.makeDoc({ name: 'p', seq, features: [{ type: 'primer_bind', name: 'bad', strand: 1, locations: [{ from: 30, to: 50, strand: 1 }], qualifiers: { label: ['bad'], note: ['primer ' + note] } }] });
  const text = F.writeGenBank(d);
  const back = F.parseGenBank(text)[0];
  assert.strictEqual(back.features.length, 0);
  assert.ok(back.meta.warnings.some(w => w.code === 'LOC_DROPPED' && /bad/.test(w.message)));
  assert.match(F.writeGenBank(back), /primer_bind {5}31\.\.50/);
  assert.strictEqual(F.parseGenBank(F.writeGenBank(back))[0].meta.extra.droppedFeatures.length, 1);
});

function rng(seed) { let s = seed; return () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; }; }
test('P11: GFF3 write then read keeps strand, bases, reading order and codon_start; phases follow the formula', () => {
  const r = rng(23);
  for (let k = 0; k < 150; k++) {
    const n = 100, circ = r() < 0.4;
    const count = 1 + Math.floor(r() * 3), cuts = new Set(); while (cuts.size < 2 * count) cuts.add(1 + Math.floor(r() * 98));
    const c = [...cuts].sort((a, b) => a - b);
    let parts = []; for (let i = 0; i < count; i++) parts.push({ from: c[2 * i], to: c[2 * i + 1] });
    const strand = r() < 0.5 ? 1 : -1;
    // reading order: ascending for plus, descending for minus, as a feature table gives it
    parts = strand > 0 ? parts : parts.reverse();
    parts.forEach(p => { p.strand = strand; });
    const cs = 1 + Math.floor(r() * 3);
    const d = F.makeDoc({ name: 's', seq: SEQ, circular: circ, features: [{ type: 'CDS', name: 'c', strand, locations: parts, qualifiers: { label: ['c'], codon_start: [String(cs)] } }] });
    const text = F.writeGff3(d);
    const rows = text.split('\n').filter(l => /\tCDS\t/.test(l)).map(l => l.split('\t'));
    let consumed = 0;
    rows.forEach((row, i) => { assert.strictEqual(Number(row[7]), (3 - (((consumed - (cs - 1)) % 3) + 3) % 3) % 3); consumed += parts[i].to - parts[i].from; });
    const back = F.parseGff3(text)[0].features[0];
    assert.deepStrictEqual(flat(back), flat(d.features[0]));
    assert.strictEqual(back.strand, strand);
    assert.deepStrictEqual(back.qualifiers.codon_start, [String(cs)]);
    assert.strictEqual(F.writeGff3(F.parseGff3(text)[0]).split('\n').filter(l => /\tCDS\t/.test(l)).join('\n'), rows.map(x => x.join('\t')).join('\n'));
  }
});
