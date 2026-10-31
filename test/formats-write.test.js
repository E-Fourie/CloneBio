const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');

function sample() {
  let seq = ''; let s = 11; for (let i = 0; i < 400; i++) { s = (s * 1103515245 + 12345) & 0x7fffffff; seq += 'ACGT'[s % 4]; }
  return F.makeDoc({
    name: 'pTest', seq, circular: true,
    meta: { definition: 'A test plasmid with a fairly long description that has to wrap over more than one line in the flat file', accession: 'TEST01' },
    features: [
      { type: 'CDS', name: 'geneA', strand: 1, locations: [{ from: 10, to: 100, strand: 1 }], qualifiers: { label: ['geneA'], note: ['x '.repeat(60).trim()], translation: ['M'.repeat(70)], codon_start: ['1'] } },
      { type: 'promoter', name: 'pro', strand: -1, locations: [{ from: 120, to: 160, strand: -1 }], qualifiers: { label: ['pro'] }, color: '#123456' },
      { type: 'misc_feature', name: 'wrap', strand: 1, locations: [{ from: 380, to: 20, strand: 1 }], qualifiers: { label: ['wrap'] } },
      { type: 'CDS', name: 'split', strand: 1, locations: [{ from: 200, to: 230, strand: 1 }, { from: 260, to: 300, strand: 1 }], qualifiers: { label: ['split'] } },
      { type: 'misc_feature', name: 'plain', strand: 0, locations: [{ from: 320, to: 340, strand: 0 }], qualifiers: { label: ['plain'] } },
      { type: 'primer_bind', name: 'M13 fwd', strand: 1, locations: [{ from: 30, to: 47, strand: 1 }], qualifiers: { label: ['M13 fwd'], note: ['primer ' + seq.slice(29, 47)] } }
    ]
  });
}
// a part over the origin is read back as the two parts either side of it, so both sides are compared that way
const split = (l, n) => (l.from > l.to ? [[l.from, n, l.strand], [0, l.to, l.strand]] : [[l.from, l.to, l.strand]]);
const shape = d => ({ name: d.name, seq: d.seq, circular: d.circular, features: d.features.map(f => ({ type: f.type, name: f.name, strand: f.strand, locations: f.locations.flatMap(l => split(l, d.seq.length)), color: f.color })) });

for (const [fmt, write, parse] of [
  ['GenBank', F.writeGenBank, F.parseGenBank],
  ['DDBJ', F.writeDdbj, F.parseGenBank],
  ['EMBL', F.writeEmbl, F.parseEmbl],
  ['GFF3', F.writeGff3, F.parseGff3]
]) {
  test(fmt + ' keeps the sequence, shape and features through a save and an open', () => {
    const d = sample(), text = write(d), back = parse(text);
    assert.equal(back.length, 1);
    assert.deepEqual(shape(back[0]), shape(d));
  });
}

test('EMBL lines are laid out as the format asks', () => {
  const lines = F.writeEmbl(sample()).split('\n');
  assert.match(lines[0], /^ID   pTest; SV 1; circular; genomic DNA; STD; SYN; 400 BP\.$/);
  const sq = lines.findIndex(l => /^SQ   Sequence 400 BP;/.test(l));
  assert.ok(sq > 0);
  for (const l of lines.slice(sq + 1, -2)) assert.equal(l.length, 80);
  assert.match(lines[sq + 1], /^ {5}[acgt]{10} [acgt]{10} .* {1,}60$/);
  assert.ok(lines.every(l => l.length <= 80));
  assert.ok(lines.some(l => /^FT   CDS             join\(201\.\.230,261\.\.300\)$/.test(l)));
  assert.ok(lines.some(l => /^FT   misc_feature    join\(381\.\.400,1\.\.20\)$/.test(l)));
  assert.equal(lines[lines.length - 2], '//');
});

test('EMBL and GFF3 refuse proteins, GenBank, FASTA and plain text take them', () => {
  const p = F.makeDoc({ name: 'prot', molecule: 'protein', seq: 'MKTAYIAKQR' });
  assert.throws(() => F.writeEmbl(p));
  assert.throws(() => F.writeGff3(p));
  assert.deepEqual(F.saveFormatsFor(p).map(f => f.id), ['gp', 'fa', 'txt']);        // a protein's GenBank-layout file is GenPept, .gp
  assert.ok(!F.saveFormatsFor(sample()).some(f => f.id === 'gp'));
  assert.deepEqual(F.SAVE_FORMATS.find(f => f.id === 'gbk').exts, ['gb', 'gbk']);
  assert.equal(F.parseGenBank(F.writeGenBank(p))[0].seq, 'MKTAYIAKQR');
  assert.equal(F.parseFasta(F.writeFasta(p))[0].seq, 'MKTAYIAKQR');
  assert.equal(F.parsePlain(F.writePlain(p), 'prot')[0].seq, 'MKTAYIAKQR');
});

test('plain text is the sequence in blocks of ten, sixty to a line, and reads back', () => {
  const d = sample(), text = F.writePlain(d), lines = text.trim().split('\n');
  assert.equal(lines[0].length, 6 * 10 + 5);
  assert.equal(lines.length, Math.ceil(400 / 60));
  assert.equal(F.parsePlain(text, 'x')[0].seq, d.seq);
});

test('parse() recognises every format it writes', () => {
  const d = sample(), enc = t => new TextEncoder().encode(t);
  assert.equal(F.parse('a.embl', enc(F.writeEmbl(d))).format, 'embl');
  assert.equal(F.parse('a.gff3', enc(F.writeGff3(d))).format, 'gff3');
  assert.equal(F.parse('a.ddbj', enc(F.writeDdbj(d))).format, 'genbank');
  assert.equal(F.parse('a.txt', enc(F.writePlain(d))).docs[0].seq, d.seq);
  assert.throws(() => F.parse('a.dat', enc('hello there')));
  assert.equal(F.writeAs('embl', d), F.writeEmbl(d));
});

test('the record of what was done to a sequence is kept in the file and read back', () => {
  const F = require('../app/js/core/formats.js');
  const d = F.makeDoc({ name: 't', molecule: 'DNA', seq: 'ATGC'.repeat(10), circular: true, features: [], meta: { history: [{ at: '2026-10-30T01:02:03.000Z', label: 'Inserted 4 bp' }, { at: '2026-10-30T01:05:00.000Z', label: 'Added "Linker"' }] } });
  for (const [write, read] of [[F.writeGenBank, F.parseGenBank], [F.writeEmbl, F.parseEmbl]]) {
    const back = read(write(d))[0];
    assert.deepStrictEqual(back.meta.history, d.meta.history);
    assert.strictEqual(back.seq, d.seq);
  }
});
test('a feature type that is not a GenBank key survives a save', () => {
  const F = require('../app/js/core/formats.js');
  const d = F.makeDoc({ name: 't', molecule: 'DNA', seq: 'ATGC'.repeat(10), features: [{ type: 'Editing History Replacement', name: 'C', strand: 0, locations: [{ from: 3, to: 4, strand: 0 }], qualifiers: {} }] });
  const back = F.parseGenBank(F.writeGenBank(d))[0];
  assert.strictEqual(back.features.length, 1);
  assert.strictEqual(back.features[0].type, 'Editing History Replacement');
});

test('a primer site whose 3′ end does not pair is not kept as a primer site', () => {
  const d = sample();
  const bad = Object.assign({}, d.features[5], { name: 'bad', locations: [{ from: 200, to: 217, strand: 1 }], qualifiers: { label: ['bad'], note: ['primer ' + d.seq.slice(199, 213) + 'TTTT'.replace(/./g, c => (d.seq[216] === c ? 'A' : c))] } });
  const d2 = Object.assign({}, d, { features: d.features.concat([bad]) });
  const back = F.parseGenBank(F.writeGenBank(d2))[0];
  assert.deepStrictEqual(back.features.filter(f => f.type === 'primer_bind').map(f => f.name), ['M13 fwd']);
});

test('a note that merely mentions a primer is not mistaken for the primer\'s letters', () => {
  const F2 = require('../app/js/core/formats.js');
  const seq = 'ACGT'.repeat(20);
  const d = F2.makeDoc({ name: 't', molecule: 'DNA', seq, features: [
    { type: 'primer_bind', name: 'a', strand: 1, locations: [{ from: 4, to: 20, strand: 1 }], qualifiers: { note: ['primer extension site'] } },
    { type: 'primer_bind', name: 'b', strand: 1, locations: [{ from: 24, to: 40, strand: 1 }], qualifiers: { note: ['primer sequencing reaction'] } }
  ] });
  assert.deepStrictEqual(F2.parseGenBank(F2.writeGenBank(d))[0].features.map(f => f.name), ['a', 'b']);
});
