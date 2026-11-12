// Qualifier layer: defects D12 to D14 and D17, properties P9 and P10.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');

function lcg(seed) { let s = seed; return () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; }; }
function randSeq(n) { const r = lcg(3); let o = ''; for (let i = 0; i < n; i++) o += 'ACGT'[Math.floor(r() * 4)]; return o; }
const mk = features => F.makeDoc({ name: 'd', seq: randSeq(100), circular: true, features });
const feat = (q, extra) => Object.assign({ type: 'misc_feature', name: 'x', strand: 1, locations: [{ from: 0, to: 10, strand: 1 }], qualifiers: q }, extra || {});
const GB = { write: F.writeGenBank, read: F.parseGenBank }, EM = { write: F.writeEmbl, read: F.parseEmbl };
const noteDoc = v => mk([feat({ label: ['x'], note: [v] })]);
const noteOf = (fmt, v) => fmt.read(fmt.write(noteDoc(v)))[0].features[0].qualifiers.note[0];

test('D12: a long unbroken word comes back identical', () => {
  for (const fmt of [GB, EM]) assert.strictEqual(noteOf(fmt, 'a'.repeat(100)), 'a'.repeat(100));
});

test('D13: a wrapped chunk that starts with / is not a new qualifier', () => {
  const v = 'a'.repeat(45) + ' /usr/bin/' + 'x'.repeat(60);
  for (const fmt of [GB, EM]) {
    const back = fmt.read(fmt.write(noteDoc(v)))[0].features[0];
    assert.deepStrictEqual(Object.keys(back.qualifiers), ['label', 'note']);
    assert.strictEqual(back.qualifiers.note[0], v);
  }
});

test('D14: a newline in a value cannot start a new record, a bad key is refused, both with warnings', () => {
  const evil = 'x\n//\nLOCUS evil 4 bp DNA linear\nORIGIN\n 1 acgt';
  const d = noteDoc(evil); d.features[0].qualifiers['k='] = ['y'];
  const w = [], text = F.writeGenBank(d, { warnings: w });
  const back = F.parseGenBank(text);
  assert.strictEqual(back.length, 1);
  assert.ok(!/k==/.test(text));
  assert.deepStrictEqual(w.map(x => x.code).sort(), ['QUAL_KEY', 'QUAL_NEWLINE']);
  assert.strictEqual(back[0].features[0].qualifiers.note[0], evil.replace(/[\r\n]+/g, ' '));
});

test('D17: qualifier order, duplicates and bare forms are kept and nothing is invented', () => {
  const q = { gene: ['a', 'b'], note: ['n'], db_xref: ['X:1'], rpt_type: ['tandem'], pseudo: [''] };
  const d = mk([feat(q, { type: 'CDS', qOrder: [['gene', 0, 0], ['note', 0, 0], ['db_xref', 0, 0], ['gene', 1, 0], ['rpt_type', 0, 1], ['pseudo', 0, 1]] })]);
  const text = F.writeGenBank(d);
  assert.match(text, /\/gene="a"[^]*\/note="n"[^]*\/db_xref="X:1"[^]*\/gene="b"[^]*\/rpt_type=tandem[^]*\/pseudo\n/);
  const back = F.parseGenBank(text)[0];
  assert.deepStrictEqual(back.features[0].qOrder.map(x => x[0]), ['gene', 'note', 'db_xref', 'gene', 'rpt_type', 'pseudo']);
  assert.strictEqual(F.writeGenBank(back).split('FEATURES')[1], text.split('FEATURES')[1]);
  // a feature read from a file with a note only gets no /label, and a single colour qualifier stays single
  const one = F.parseGenBank(F.writeGenBank(mk([feat({ note: ['n'], ApEinfo_fwdcolor: ['#112233'] }, { qOrder: [['note', 0, 0], ['ApEinfo_fwdcolor', 0, 0]], color: '#112233' })])))[0];
  const out = F.writeGenBank(one);
  assert.ok(!/\/label/.test(out));
  assert.ok(!/ApEinfo_revcolor/.test(out));
});

function randomValue(r) {
  const bits = ['a', ' ', '/', '"', 'x'.repeat(1 + Math.floor(r() * 120)), '  ', 'word'];
  let v = ''; const n = 1 + Math.floor(r() * 12);
  for (let i = 0; i < n; i++) v += bits[Math.floor(r() * bits.length)];
  return v;
}

test('P9: no line is longer than 79 (80 for EMBL)', () => {
  const r = lcg(3);
  for (let k = 0; k < 150; k++) {
    const d = noteDoc(randomValue(r));
    for (const [fmt, max] of [[GB, 79], [EM, 80]]) assert.ok(fmt.write(d).split('\n').every(l => l.length <= max));
  }
});

test('P10: qualifier values survive GenBank and EMBL exactly, newline runs become one space', () => {
  const r = lcg(9);
  for (let k = 0; k < 400; k++) {
    const v = randomValue(r);
    if (v.trim() === '' || v !== v.trim()) continue;
    for (const fmt of [GB, EM]) assert.strictEqual(noteOf(fmt, v), v, JSON.stringify(v));
    assert.strictEqual(noteOf(GB, v + '\n\n' + v), v + ' ' + v);
  }
});
