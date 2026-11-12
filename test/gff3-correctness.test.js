// GFF3 correctness (Wave 1 spec 03, S4: R-G1 to R-G8).
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');

const SEQ = 'ACGT'.repeat(25);
const head = (circ, id) => ['##gff-version 3', '##sequence-region ' + (id || 's') + ' 1 100', [id || 's', 'CloneBio', 'region', 1, 100, '.', '+', '.', 'ID=' + (id || 's') + '_region;Name=' + (id || 's') + (circ ? ';Is_circular=true' : '')].join('\t')];
const gff = (rows, circ) => head(circ).concat(rows.map(r => r.join('\t'))).concat(['##FASTA', '>s' + (circ ? ' circular' : ''), SEQ, '']).join('\n');
const row = (type, a, b, strand, phase, attrs) => ['s', 'src', type, a, b, '.', strand, phase, attrs];
const mk = (type, parts, q, extra) => Object.assign({ type, name: (q && q.label && q.label[0]) || type, strand: parts[0][2] === undefined ? 1 : parts[0][2], locations: parts.map(p => ({ from: p[0], to: p[1], strand: p[2] === undefined ? 1 : p[2] })), qualifiers: q || {} }, extra);
const shape = d => d.features.map(f => ({ type: f.type, strand: f.strand, locations: f.locations.map(l => [l.from, l.to, l.strand, !!l.site, !!l.openFrom, !!l.openTo]) }));
let seed = 12345; const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };

test('R-G1: escaping covers control characters and the reserved set, and any string round trips', () => {
  const pieces = ['a', ' ', ';', '=', '&', ',', '%', '%41', '%zz', '\t', '\n', '\r', '\u0001', '\u007f', 'é', '日本', '😀', 'x'.repeat(20)];
  for (let i = 0; i < 300; i++) {
    let v = ''; for (let k = 0; k < 1 + Math.floor(rnd() * 8); k++) v += pieces[Math.floor(rnd() * pieces.length)];
    v = v.replace(/\n/g, ' ').trim() || 'a';            // a flat-file value has no newline
    const d = F.makeDoc({ name: 's', seq: SEQ, features: [mk('misc_feature', [[0, 5]], { label: [v], note: [v], custom_tag: [v] })] });
    const text = F.writeGff3(d);
    const line = text.split('\n').find(l => /\tregion\t/.test(l) && /ID=feature1/.test(l) || /\tmisc_feature\t/.test(l));
    const col9 = line.split('\t')[8];
    assert.ok(!/[\u0000-\u0008\u000b-\u001f\u007f]/.test(line), 'raw control character in a line');
    assert.strictEqual(line.split('\t').length, 9);
    for (const kv of col9.split(';')) assert.ok(kv.indexOf('=') > 0, 'broken attribute: ' + kv);
    const back = F.parseGff3(text)[0].features[0];
    assert.deepStrictEqual([back.qualifiers.note, back.qualifiers.custom_tag, back.qualifiers.label], [[v], [v], [v]], JSON.stringify(v));
  }
});

test('R-G1: a malformed escape stays literal for that escape only', () => {
  const d = F.parseGff3(gff([row('gene', 1, 5, '+', '.', 'ID=g;Note=100%25 sure %zz and %41')]))[0];
  assert.deepStrictEqual(d.features[0].qualifiers.note, ['100% sure %zz and A']);
});

test('R-G2: a record name with spaces and reserved characters survives; the seqid column is escaped', () => {
  const name = 'my plasmid #1;v=2%';
  const d = F.makeDoc({ name, seq: SEQ, features: [mk('gene', [[0, 9]], { label: ['g'] })] });
  const text = F.writeGff3(d);
  const seqid = text.split('\n').find(l => /\tgene\t/.test(l)).split('\t')[0];
  assert.match(seqid, /^[a-zA-Z0-9.:^*$@!+_?|%-]+$/);
  assert.ok(text.includes('>' + seqid));
  const back = F.parseGff3(text)[0];
  assert.strictEqual(back.name, name);
  assert.strictEqual(back.features.length, 1);
});

test('R-G3: ##sequence-region is written and checked on reading', () => {
  const d = F.makeDoc({ name: 's', seq: SEQ, features: [] });
  assert.match(F.writeGff3(d), /^##sequence-region s 1 100$/m);
  assert.strictEqual((F.parseGff3(F.writeGff3(d))[0].meta.warnings || []).length, 0);
  const bad = gff([]).replace('##sequence-region s 1 100', '##sequence-region s 1 90');
  const w = F.parseGff3(bad)[0].meta.warnings;
  assert.ok(w.some(x => x.code === 'GFF_REGION'));
});

test('R-G4: two embedded records, ### lines and comments, and feature lines after ##FASTA', () => {
  const text = ['##gff-version 3', '##sequence-region a 1 8', '##sequence-region b 1 6', '# a comment',
    ['a', '.', 'gene', 1, 4, '.', '+', '.', 'ID=ga'].join('\t'), '###', ['b', '.', 'gene', 2, 6, '.', '-', '.', 'ID=gb'].join('\t'), '###',
    '##FASTA', '>a', 'ACGTACGT', '>b', 'TTGGCC', ['a', '.', 'gene', 1, 2, '.', '+', '.', 'ID=late'].join('\t'), ''].join('\n');
  const docs = F.parseGff3(text);
  assert.deepStrictEqual(docs.map(d => [d.name, d.seq.length, d.features.length]), [['a', 8, 1], ['b', 6, 1]]);
  assert.deepStrictEqual(docs[1].features[0].locations, [{ from: 1, to: 6, strand: -1 }]);
  assert.ok(docs[0].meta.warnings.some(x => x.code === 'GFF_AFTER_FASTA'));
});

test('R-G4: written FASTA is 70 letters per line and the file is read again as the same sequence', () => {
  const seq = 'ACGTTGCA'.repeat(40);
  const d = F.makeDoc({ name: 'long', seq, features: [] });
  const lines = F.writeGff3(d).split('\n'), at = lines.indexOf('##FASTA');
  assert.deepStrictEqual(lines.slice(at + 2, at + 6).map(l => l.length), [70, 70, 70, 70]);
  assert.strictEqual(F.parseGff3(F.writeGff3(d))[0].seq, seq);
});

test('R-G5: IDs are unique on writing, so a copied feature does not merge with its original', () => {
  const f1 = mk('gene', [[0, 9]], { label: ['g'] }, { gff: { id: 'dup' } });
  const f2 = mk('gene', [[20, 29]], { label: ['g'] }, { gff: { id: 'dup' } });
  const d = F.makeDoc({ name: 's', seq: SEQ, features: [f1, f2] });
  const back = F.parseGff3(F.writeGff3(d))[0];
  assert.strictEqual(back.features.length, 2);
  assert.deepStrictEqual(back.features.map(f => f.gff.id), ['dup', 'dup_2']);
});

test('R-G5: several parents are kept, a missing parent and a loop are reported', () => {
  const ok = F.parseGff3(gff([row('gene', 1, 50, '+', '.', 'ID=g1'), row('gene', 1, 50, '+', '.', 'ID=g2'), row('mRNA', 5, 20, '+', '.', 'ID=m;Parent=g1,g2')]))[0];
  assert.deepStrictEqual(ok.features[2].gff.parent, ['g1', 'g2']);
  assert.ok(!(ok.meta.warnings || []).some(w => /^GFF_PARENT/.test(w.code)));
  assert.match(F.writeGff3(ok), /ID=m;Name=mRNA;Parent=g1,g2/);
  const missing = F.parseGff3(gff([row('mRNA', 5, 20, '+', '.', 'ID=m;Parent=nope')]))[0];
  assert.ok(missing.meta.warnings.some(w => w.code === 'GFF_PARENT' && /nope/.test(w.message)));
  const loop = F.parseGff3(gff([row('gene', 1, 50, '+', '.', 'ID=a;Parent=b'), row('gene', 1, 50, '+', '.', 'ID=b;Parent=a')]))[0];
  assert.ok(loop.meta.warnings.some(w => w.code === 'GFF_PARENT_LOOP'));
});

test('R-G5: a gene and its mRNA and CDS from a flat file are linked by their tag', () => {
  const tag = { locus_tag: ['LT1'] };
  const d = F.makeDoc({ name: 's', seq: SEQ, features: [
    mk('gene', [[0, 60]], Object.assign({ label: ['g'] }, tag)),
    mk('mRNA', [[0, 20], [30, 60]], Object.assign({ label: ['m'] }, tag)),
    mk('CDS', [[5, 20], [30, 50]], Object.assign({ label: ['c'] }, tag)),
    mk('CDS', [[70, 90]], { label: ['other'], locus_tag: ['LT2'] })] });
  const text = F.writeGff3(d);
  const back = F.parseGff3(text)[0];
  assert.deepStrictEqual(back.features.map(f => f.gff.parent), [undefined, 'feature1', 'feature2', undefined]);
  assert.ok(!(back.meta.warnings || []).some(w => /^GFF_/.test(w.code)));
  // an explicit parent is never replaced
  const keep = F.makeDoc({ name: 's', seq: SEQ, features: [mk('gene', [[0, 60]], { locus_tag: ['LT1'] }), mk('CDS', [[5, 20]], { locus_tag: ['LT1'] }, { gff: { id: 'c', parent: 'elsewhere' } })] });
  assert.match(F.writeGff3(keep), /Parent=elsewhere/);
});

test('R-G6: phases of a joined CDS in reading order, plus the check on reading', () => {
  const plus = F.makeDoc({ name: 's', seq: SEQ, features: [mk('CDS', [[0, 10], [20, 30], [40, 50]], { label: ['c'] })] });
  assert.deepStrictEqual(F.writeGff3(plus).split('\n').filter(l => /\tCDS\t/.test(l)).map(l => l.split('\t')[7]), ['0', '2', '1']);
  const minus = F.makeDoc({ name: 's', seq: SEQ, features: [mk('CDS', [[40, 50, -1], [20, 30, -1], [0, 10, -1]], { label: ['c'] })] });
  const lines = F.writeGff3(minus).split('\n').filter(l => /\tCDS\t/.test(l));
  assert.deepStrictEqual(lines.map(l => l.split('\t').slice(3, 8).join(' ')), ['41 50 . - 0', '21 30 . - 2', '1 10 . - 1']);
  const same = F.parseGff3(F.writeGff3(minus))[0];
  assert.ok(!(same.meta.warnings || []).length);
  const wrong = F.parseGff3(gff([row('CDS', 1, 10, '+', '0', 'ID=c'), row('CDS', 21, 30, '+', '0', 'ID=c')]))[0];
  assert.ok(wrong.meta.warnings.some(w => w.code === 'GFF_PHASE'));
  const shifted = F.parseGff3(gff([row('CDS', 1, 10, '+', '1', 'ID=c'), row('CDS', 21, 30, '+', '0', 'ID=c')]))[0];
  assert.ok(!(shifted.meta.warnings || []).length);
  assert.deepStrictEqual(shifted.features[0].qualifiers.codon_start, ['2']);
});

test('R-G7: joined CDS shapes round trip with parts in reading order (linear and circular)', () => {
  const shapes = [
    [[0, 10], [20, 30]], [[20, 30, -1], [0, 10, -1]], [[90, 100], [0, 10]], [[0, 10, -1], [90, 100, -1]],
    [[0, 10], [10, 20]], [[5, 9], [30, 45], [60, 70]], [[60, 70, -1], [30, 45, -1], [5, 9, -1]], [[50, 60], [20, 30]]
  ];
  for (const circular of [false, true]) {
    for (const parts of shapes) {
      if (!circular && parts.some((p, i) => i && Math.abs(p[0] - parts[i - 1][0]) > 0 && parts[i - 1][0] > p[0] && p[2] === undefined && false)) continue;
      const q = parts.length > 1 ? { label: ['c'], codon_start: ['2'] } : { label: ['c'] };
      const d = F.makeDoc({ name: 's', seq: SEQ, circular, features: [mk('CDS', parts, q)] });
      const back = F.parseGff3(F.writeGff3(d))[0];
      assert.deepStrictEqual(shape(back), shape(d), JSON.stringify([circular, parts]));
      assert.deepStrictEqual(back.features[0].qualifiers.codon_start, q.codon_start);
      assert.ok(!(back.meta.warnings || []).length, JSON.stringify(back.meta.warnings));
    }
  }
});

test('R-G7: random joins round trip, with zero-length and partial parts', () => {
  for (let i = 0; i < 150; i++) {
    const strand = rnd() < 0.5 ? 1 : -1, k = 1 + Math.floor(rnd() * 4);
    // non-overlapping pieces cut from the sequence, in ascending order, then read in reading order
    const cuts = []; for (let j = 0; j < 2 * k; j++) cuts.push(Math.floor(rnd() * 100));
    cuts.sort((a, b) => a - b);
    let pieces = []; for (let j = 0; j < k; j++) if (cuts[2 * j + 1] > cuts[2 * j] && (j === 0 || cuts[2 * j] >= cuts[2 * j - 1])) pieces.push([cuts[2 * j], cuts[2 * j + 1], strand]);
    if (!pieces.length) continue;
    if (strand < 0) pieces.reverse();
    if (pieces.length) { pieces[0] = pieces[0].slice(); }
    const d = F.makeDoc({ name: 's', seq: SEQ, features: [mk('CDS', pieces, { label: ['c'] })] });
    d.features[0].locations[0].openFrom = rnd() < 0.3;
    d.features[0].locations[d.features[0].locations.length - 1].openTo = rnd() < 0.3;
    const back = F.parseGff3(F.writeGff3(d))[0];
    assert.deepStrictEqual(shape(back), shape(d), JSON.stringify(pieces));
  }
});

test('R-G8: defined tags keep their capital letter; Note and Dbxref map to /note and /db_xref', () => {
  const d = F.makeDoc({ name: 's', seq: SEQ, features: [mk('gene', [[0, 9]], { label: ['g'], note: ['hello'], db_xref: ['taxon:1', 'GeneID:2'], zz_custom: ['v'] })] });
  const text = F.writeGff3(d);
  assert.match(text, /;Note=hello;Dbxref=taxon:1,GeneID:2;zz_custom=v/);
  assert.ok(!/;note=/.test(text));
  const back = F.parseGff3(text)[0].features[0];
  assert.deepStrictEqual([back.qualifiers.note, back.qualifiers.db_xref, back.qualifiers.zz_custom], [['hello'], ['taxon:1', 'GeneID:2'], ['v']]);
  // files written by older versions used lower-case tags: still read
  const old = F.parseGff3(gff([row('gene', 1, 9, '+', '.', 'ID=g;note=old;db_xref=a:1')]))[0].features[0];
  assert.deepStrictEqual([old.qualifiers.note, old.qualifiers.db_xref], [['old'], ['a:1']]);
});
