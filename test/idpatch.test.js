// Spec 01 step 7: an identifier goes into a file by adding only the lines it needs; reading and writing carry it in every format that can.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');
const P = require('../app/js/core/idpatch.js');
const D = require('../app/js/core/docid.js');
const H = require('../app/js/core/fileheader.js');
const ids = require('../app/js/core/ids.js');
const idgen = require('./helpers/idgen.js');

const ID = '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73', PARENT = '0192f4a8-0000-7a52-b8d4-5e0c1f2a9b00';
const enc = s => new TextEncoder().encode(s), dec = b => new TextDecoder('utf-8').decode(b);
const bytesOf = s => Buffer.from(s, 'latin1');
const doc = (extra, seq) => F.makeDoc(Object.assign({ name: 'pTest', seq: seq || 'ACGTACGTACGTACGTACGTACGTAGGCTAGCTA', circular: true }, extra));
const withSource = q => ({ meta: { source: { qualifiers: q } } });

// the lines of `after` that are not in `before`, when `before` is `after` with some whole lines removed
function addedLines(before, after) {
  const b = before.split('\n'), a = after.split('\n');
  let i = 0; const added = [];
  for (const l of a) { if (i < b.length && b[i] === l) i++; else added.push(l); }
  assert.strictEqual(i, b.length, 'every original line is still there, in order');
  return added;
}

test('GenBank: the identifier is added as one line at the end of the source feature and nothing else changes', () => {
  const text = F.writeGenBank(doc(withSource({ organism: ['synthetic construct'], mol_type: ['other DNA'] })));
  const out = P.patchRecordText(enc(text), { id: ID });
  const added = addedLines(text, dec(out));
  assert.deepStrictEqual(added, ['                     /clonebio_id="' + ID + '"']);
  assert.ok(dec(out).indexOf('/clonebio_id') > dec(out).indexOf('/mol_type'));
  assert.strictEqual(H.scanHead(out, 'x.gb').id, ID);
  const back = F.parse('x.gb', out).docs[0];
  assert.strictEqual(D.read(back).id, ID);
  assert.deepStrictEqual(back.seq, doc().seq);
});

test('patching twice, or a file that already has the identifier, gives the same bytes back', () => {
  const text = F.writeGenBank(doc(withSource({ organism: ['x'] })));
  const once = P.patchRecordText(enc(text), { id: ID });
  const twice = P.patchRecordText(once, { id: ID });
  assert.deepStrictEqual(Buffer.from(twice), Buffer.from(once));
  assert.strictEqual(twice, once, 'nothing was copied: the same bytes object comes back');
  const upper = P.patchRecordText(enc(text), { id: ID.toUpperCase() });
  assert.ok(upper, 'an identifier in other letters still patches');
});

test('a record with no source feature gets one that spans the whole sequence', () => {
  const text = F.writeGenBank(doc());
  assert.ok(!/ source /.test(text));
  const out = P.patchRecordText(enc(text), { id: ID });
  const added = addedLines(text, dec(out));
  assert.deepStrictEqual(added, ['     source          1..' + doc().seq.length, '                     /clonebio_id="' + ID + '"']);
  assert.strictEqual(D.read(F.parse('x.gb', out).docs[0]).id, ID);
});

test('line ends, a byte-order mark, a Latin-1 comment and unknown header blocks are left exactly as they are', () => {
  const base = F.writeGenBank(doc(withSource({ organism: ['x'] }), 'ACGTACGTACGT'));
  const crlf = base.replace(/\n/g, '\r\n');
  const outCrlf = P.patchRecordText(enc(crlf), { id: ID });
  assert.ok(dec(outCrlf).includes('/clonebio_id="' + ID + '"\r\n'), 'the inserted line has the file\'s own line end');
  assert.ok(!/[^\r]\n/.test(dec(outCrlf)), 'no bare line feed was introduced');
  assert.deepStrictEqual(addedLines(crlf.split('\r\n').join('\n'), dec(outCrlf).split('\r\n').join('\n')).length, 1);

  const bom = Buffer.concat([Buffer.from([0xEF, 0xBB, 0xBF]), Buffer.from(base)]);
  const outBom = P.patchRecordText(bom, { id: ID });
  assert.deepStrictEqual([...outBom.subarray(0, 3)], [0xEF, 0xBB, 0xBF]);

  const withNote = F.writeGenBank(doc(Object.assign(withSource({ organism: ['x'] }), {}), 'ACGTACGTACGT')).replace('FEATURES', 'COMMENT     caf\u00e9 \u00b5g\nFEATURES');
  const latin = bytesOf(withNote);
  assert.ok(latin.includes(0xE9), 'the comment is one Latin-1 byte, not UTF-8');
  const outLatin = Buffer.from(P.patchRecordText(latin, { id: ID }));
  assert.ok(outLatin, 'a file that is not UTF-8 can still be patched');
  // every original byte is present in order: removing the inserted line gives the original back
  const marker = Buffer.from('                     /clonebio_id="' + ID + '"\n');
  const at = outLatin.indexOf(marker);
  assert.ok(at > 0);
  assert.deepStrictEqual(Buffer.concat([outLatin.subarray(0, at), outLatin.subarray(at + marker.length)]), latin);

  const odd = base.replace('FEATURES', 'REFERENCE   1  (bases 1 to 12)\n  AUTHORS   Someone\nFEATURES');
  const outOdd = P.patchRecordText(enc(odd), { id: ID });
  assert.strictEqual(addedLines(odd, dec(outOdd)).length, 1);
});

test('a source feature whose qualifiers run over several lines, and existing history, take the new line at the end', () => {
  const d = doc(withSource({ organism: ['synthetic construct with a long name that has to wrap over more than one line of the table'], note: ['a'.repeat(120)] }));
  d.meta.history = [{ at: '2026-01-01T00:00:00.000Z', label: 'Edited' }];
  const text = F.writeGenBank(d);
  const out = P.patchRecordText(enc(text), { id: ID, parent: PARENT, history: [{ at: '2026-11-10T09:20:41.002Z', label: 'Copied from pOld' }] });
  const back = F.parse('x.gb', out).docs[0];
  assert.deepStrictEqual(D.read(back), { id: ID, parent: PARENT, unreadable: false });
  assert.deepStrictEqual(back.meta.history.map(h => h.label), ['Edited', 'Copied from pOld']);
  assert.strictEqual(back.meta.source.qualifiers.note[0], 'a'.repeat(120));
  assert.strictEqual(H.scanHead(out, 'x.gb').parent, PARENT);
});

test('an identifier that is unreadable or different is replaced on its own line, and a quoted value over several lines refuses the patch', () => {
  const text = F.writeGenBank(doc(withSource({ organism: ['x'], clonebio_id: ['not-an-id'] })));
  const out = P.patchRecordText(enc(text), { id: ID, history: [{ at: 'T', label: 'Replaced an unreadable identifier' }] });
  const t = dec(out);
  assert.ok(!t.includes('not-an-id'));
  assert.strictEqual((t.match(/\/clonebio_id=/g) || []).length, 1);
  assert.strictEqual(D.read(F.parse('x.gb', out).docs[0]).id, ID);
  const odd = text.replace('/clonebio_id="not-an-id"', '/clonebio_id="not\n                     an id"');
  assert.strictEqual(P.patchRecordText(enc(odd), { id: ID }), null);
});

test('files that cannot be patched safely say so: several records, no feature table, nothing to put', () => {
  const one = F.writeGenBank(doc(withSource({ organism: ['x'] })));
  assert.strictEqual(P.patchRecordText(enc(one + one), { id: ID }), null);
  assert.strictEqual(P.patchRecordText(enc(one.replace(/FEATURES[^\n]*\n(?:     .*\n|\s{21}.*\n)*/, '')), { id: ID }), null);
  assert.strictEqual(P.patchRecordText(enc(one), {}), null);
  assert.strictEqual(P.patchRecordText(enc('>x\nACGT\n'), { id: ID }), null, 'FASTA stays plain');
  assert.strictEqual(P.patchRecordText(enc('hello'), { id: ID }), null);
});

test('EMBL and DDBJ carry the same qualifiers on the source feature', () => {
  const embl = F.writeEmbl(doc(withSource({ organism: ['x'] })));
  const out = P.patchRecordText(enc(embl), { id: ID });
  const added = addedLines(embl, dec(out));
  assert.deepStrictEqual(added, ['FT                   /clonebio_id="' + ID + '"']);
  assert.strictEqual(D.read(F.parse('x.embl', out).docs[0]).id, ID);
  assert.strictEqual(H.scanHead(out, 'x.embl').id, ID);
  const bare = F.writeEmbl(doc());
  const o2 = P.patchRecordText(enc(bare), { id: ID });
  assert.strictEqual(D.read(F.parse('x.embl', o2).docs[0]).id, ID);
  const ddbj = F.writeDdbj(doc(withSource({ organism: ['x'] })));
  const o3 = P.patchRecordText(enc(ddbj), { id: ID });
  assert.strictEqual(D.read(F.parse('x.gb', o3).docs[0]).id, ID);
});

test('GFF3 carries the identifier as a comment line and as an attribute of the region line', () => {
  const text = F.writeGff3(doc());
  const out = P.patchRecordText(enc(text), { id: ID, parent: PARENT });
  const t = dec(out);
  assert.match(t, /^##gff-version 3\n# clonebio_id=0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73\n# clonebio_parent=/);
  assert.match(t, /region\t[^\n]*;clonebio_id=0192f4a8/);
  const back = F.parse('x.gff3', out).docs[0];
  assert.deepStrictEqual(D.read(back), { id: ID, parent: PARENT, unreadable: false });
  assert.deepStrictEqual(Buffer.from(P.patchRecordText(out, { id: ID, parent: PARENT })), Buffer.from(out));
  assert.strictEqual(H.scanHead(out, 'x.gff3').id, ID);
});

test('every writer that can carry an identifier does, in the order id, parent, history', () => {
  const stamped = D.stamp(doc(withSource({ organism: ['x'] })), { id: ID, parent: PARENT, history: [{ at: '2026-01-01T00:00:00.000Z', label: 'Copied from pOld' }] });
  for (const [fmt, name] of [['gbk', 'x.gb'], ['embl', 'x.embl'], ['ddbj', 'x.gb'], ['gff3', 'x.gff3']]) {
    const text = F.writeAs(fmt, stamped);
    const back = F.parse(name, enc(text)).docs[0];
    assert.deepStrictEqual(D.read(back), { id: ID, parent: PARENT, unreadable: false }, fmt);
    assert.ok(D.carriedBy(fmt));
  }
  const gb = F.writeAs('gbk', stamped);
  assert.ok(gb.indexOf('/clonebio_id') < gb.indexOf('/clonebio_parent') && gb.indexOf('/clonebio_parent') < gb.indexOf('/clonebio_history'));
  assert.ok(!D.carriedBy('fa') && !D.carriedBy('txt'));
  assert.ok(!/clonebio/.test(F.writeAs('fa', stamped)) && !/clonebio/.test(F.writeAs('txt', stamped)), 'FASTA and plain text stay plain');
  assert.strictEqual(stamped.meta.source.qualifiers.clonebio_id[0], ID);
});

test('stamping never changes the live document, and a record with no source gets one when it carries an identifier', () => {
  const live = doc();
  const s = D.stamp(live, { id: ID });
  assert.strictEqual(live.meta.source, undefined);
  assert.ok(/\/clonebio_id=/.test(F.writeGenBank(s)));
  assert.deepStrictEqual(D.read(live), { id: null, parent: null, unreadable: false });
  const bad = F.parse('x.gb', enc(F.writeGenBank(doc(withSource({ clonebio_id: ['junk'] }))))).docs[0];
  assert.deepStrictEqual(D.read(bad), { id: null, parent: null, unreadable: true });
  assert.ok(D.same(ID, ID.toUpperCase()));
});

test('opening a file never changes it, and a file without an identifier opens like any other', () => {
  const text = F.writeGenBank(doc(withSource({ organism: ['x'] })));
  const bytes = enc(text);
  const copy = Uint8Array.from(bytes);
  const r = F.parse('x.gb', bytes);
  assert.deepStrictEqual(Buffer.from(bytes), Buffer.from(copy));
  assert.strictEqual(D.read(r.docs[0]).id, null);
  assert.strictEqual(r.docs[0].seq, doc().seq);
});

test('identifiers made by the generator are accepted by the reader', () => {
  const id = idgen().next();
  const out = P.patchRecordText(enc(F.writeGenBank(doc(withSource({ organism: ['x'] })))), { id });
  assert.strictEqual(D.read(F.parse('x.gb', out).docs[0]).id, id);
});
