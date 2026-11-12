// Wave 1 spec 02, L2: recognising the extra copies sync tools leave beside a file.
const test = require('node:test');
const assert = require('node:assert');
const CN = require('../app/js/store/conflictnames.js');
const SQ = require('../app/js/store/seqcompare.js');
const DS = require('../app/js/store/diskstamp.js');

const kinds = names => Object.fromEntries([...CN.findConflicts(names)].map(([n, c]) => [n, c.kind + (c.original ? '>' + c.original : '')]));

test('W1-02 L1: names that say they are conflicts are found, with or without the original beside them', () => {
  assert.deepStrictEqual(kinds(['pUC19.gb', 'pUC19 (conflicted copy).gb']), { 'pUC19 (conflicted copy).gb': 'conflicted-copy>pUC19.gb' });
  const ann = "pUC19 (Ann's conflicted copy 2026-11-01).gb";
  assert.deepStrictEqual(kinds([ann]), { [ann]: 'conflicted-copy' });
  assert.deepStrictEqual(kinds(['x.sync-conflict-20261101-120000-ABCDEFG.gb']), { 'x.sync-conflict-20261101-120000-ABCDEFG.gb': 'sync-conflict' });
  assert.deepStrictEqual(kinds(['x.sync-conflict-20261101-120000.gb', 'x.gb']), { 'x.sync-conflict-20261101-120000.gb': 'sync-conflict>x.gb' });
  assert.deepStrictEqual(kinds(['plasmid (conflicted copy 2026-11-01 093000).gbk', 'plasmid.gbk']), { 'plasmid (conflicted copy 2026-11-01 093000).gbk': 'conflicted-copy>plasmid.gbk' });
});

test('W1-02 L2: the quieter patterns are only reported when the original is beside them', () => {
  assert.deepStrictEqual(kinds(['x-DESKTOP-ABC123.gb']), {}, 'no original: just a name');
  assert.deepStrictEqual(kinds(['x.gb', 'x-DESKTOP-ABC123.gb']), { 'x-DESKTOP-ABC123.gb': 'device-suffix>x.gb' });
  assert.deepStrictEqual(kinds(['x.gb', 'x-LAPTOP-9F2.gb']), { 'x-LAPTOP-9F2.gb': 'device-suffix>x.gb' });
  assert.deepStrictEqual(kinds(['x (1).gb']), {});
  assert.deepStrictEqual(kinds(['x.gb', 'x (1).gb', 'x (2).gb']), { 'x (1).gb': 'numbered>x.gb', 'x (2).gb': 'numbered>x.gb' });
  assert.deepStrictEqual(kinds(['x.gb', 'x - Copy.gb', 'x copy 2.gb', 'x - Copy (3).gb']), { 'x - Copy.gb': 'copy>x.gb', 'x copy 2.gb': 'copy>x.gb', 'x - Copy (3).gb': 'copy>x.gb' });
});

test('W1-02 L3: ordinary names are left alone', () => {
  const plain = ['pET-28a.gb', 'pET-28a-LAB.gb', 'pUC19.gb', 'pUC-19-v2.gb', 'copy of notes.gb', 'x-ABC.gb', 'x.gb', 'Gene (1).gb', 'sync-conflict.gb', 'conflict.gb', 'pET.gb'];
  assert.deepStrictEqual(kinds(plain), {});
  // "pET-28a-HIS6.gb" would look like a device suffix of "pET-28a.gb", which is real in this list: that one is a known cost of the rule
  const r = kinds(['pET-28a.gb', 'pET-28a-HIS6.gb']);
  assert.deepStrictEqual(r, { 'pET-28a-HIS6.gb': 'device-suffix>pET-28a.gb' }, 'a finding is only a hint: the person looks at both before anything changes');
});

test('W1-02 L4: matching ignores case and accent composition, and never pairs a file with itself', () => {
  assert.deepStrictEqual(kinds(['Plasmid.GB', 'plasmid (conflicted copy).GB']), { 'plasmid (conflicted copy).GB': 'conflicted-copy>Plasmid.GB' });
  assert.deepStrictEqual(kinds(['café.gb', 'café (1).gb']), { 'café (1).gb': 'numbered>café.gb' });
  assert.deepStrictEqual(kinds([]), {});
  assert.deepStrictEqual(kinds(null), {});
  assert.strictEqual(CN.classify('x.gb'), null);
  assert.strictEqual(CN.classify('x (conflicted copy).gb').strong, true);
  assert.ok(/sync tool/.test(CN.describe('conflicted-copy', 'x.gb')));
});

test('W1-02 L5: a folder of 5,000 names gives only the two real findings (its speed is a budget in test/perf)', () => {
  const names = [];
  for (let i = 0; i < 5000; i++) names.push('seq' + i + '.gb');
  names.push('seq7 (conflicted copy).gb', 'seq9-DESKTOP-QQQ1.gb');
  const found = CN.findConflicts(names);
  assert.deepStrictEqual([...found.keys()].sort(), ['seq7 (conflicted copy).gb', 'seq9-DESKTOP-QQQ1.gb']);
});

// ── the choose view's numbers ──
test('W1-02 L6: two versions are compared by sequence, shape and annotations, and described in plain words', () => {
  const a = { name: 'p', seq: 'ACGTACGTAC', circular: true, features: [{ type: 'CDS', start: 1, end: 6, strand: 1, name: 'bla' }, { type: 'rep_origin', start: 7, end: 10, strand: 1, name: 'ori' }] };
  assert.strictEqual(SQ.compareDocs(a, JSON.parse(JSON.stringify(a))).identical, true);
  const b = JSON.parse(JSON.stringify(a)); b.seq = 'ACGTACGGAC'; b.features.pop(); b.features.push({ type: 'misc_feature', start: 2, end: 3, strand: -1, name: 'new' });
  const c = SQ.compareDocs(a, b);
  assert.strictEqual(c.sameSequence, false);
  assert.strictEqual(c.firstDifference, 7);
  assert.deepStrictEqual(c.onlyA.map(f => f.label), ['ori']);
  assert.deepStrictEqual(c.onlyB.map(f => f.label), ['new']);
  const text = SQ.describe(c).join(' ');
  assert.ok(/first differ at position 8/.test(text) && /Only in the original: ori/.test(text) && /Only in the other copy: new/.test(text));
  const lin = Object.assign({}, a, { circular: false });
  assert.strictEqual(SQ.compareDocs(a, lin).sameShape, false);
  assert.ok(/circular and the other is linear/.test(SQ.describe(SQ.compareDocs(a, lin)).join(' ')));
  const renamed = Object.assign({}, a, { name: 'q' });
  assert.deepStrictEqual([SQ.compareDocs(a, renamed).identical, SQ.compareDocs(a, renamed).changedNote], [true, true]);
  const prefix = Object.assign({}, a, { seq: 'ACGTACGTACGG' });
  assert.strictEqual(SQ.compareDocs(a, prefix).firstDifference, 10);
  assert.deepStrictEqual(SQ.compareDocs(null, null).identical, true);
});

test('W1-02 L7: changed-on-disk verdicts', () => {
  const base = { size: 100, mtimeMs: 5, sha256: 'aa' };
  assert.strictEqual(DS.verdict(base, { size: 100, mtimeMs: 5 }), 'same');
  assert.strictEqual(DS.verdict(base, { size: 100, mtimeMs: 6 }), 'unknown', 'the bytes are needed');
  assert.strictEqual(DS.needsHash(base, { size: 100, mtimeMs: 6 }), true);
  assert.strictEqual(DS.needsHash(base, { size: 100, mtimeMs: 5 }), false);
  assert.strictEqual(DS.verdict(base, { size: 100, mtimeMs: 6, sha256: 'aa' }), 'touched');
  assert.strictEqual(DS.verdict(base, { size: 101, mtimeMs: 6, sha256: 'bb' }), 'changed');
  assert.strictEqual(DS.verdict(base, null), 'missing');
  assert.strictEqual(DS.verdict(null, { size: 1, mtimeMs: 1 }), 'unknown');
  assert.strictEqual(DS.verdict(null, null), 'unknown');
});
