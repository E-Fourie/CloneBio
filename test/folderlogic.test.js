const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');
const H = require('../app/js/core/fileheader.js');
const R = require('../app/js/core/pathrules.js');
const D = require('../app/js/store/folderdiff.js');
const IC = require('../app/js/store/indexcache.js');
const B = require('../app/js/store/batcher.js');

const feature = { type: 'CDS', name: 'x', strand: 1, locations: [{ from: 0, to: 30, strand: 1 }], qualifiers: { label: ['x'] } };
const docs = [
  F.makeDoc({ name: 'pUC19', seq: 'ACGT'.repeat(50), circular: true, features: [feature], meta: { definition: 'a test plasmid' } }),
  F.makeDoc({ name: 'lin', seq: 'GGGGCCCCAATT', circular: false }),
  F.makeDoc({ name: 'withid', seq: 'ACGTACGTACGT', circular: true, meta: { source: { qualifiers: { organism: ['x'], clonebio_id: ['0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73'], clonebio_parent: ['0192f4a8-0000-7a52-b8d4-5e0c1f2a9b73'] } } } }),
  F.makeDoc({ name: 'prot', molecule: 'protein', seq: 'MKVLAAGIVGLLLAQ' })
];

test('a header-only scan agrees with a full read for every format and style of file', () => {
  const enc = t => Buffer.from(t, 'utf8');
  const variants = [];
  for (const d of docs) {
    const gb = F.writeGenBank(d);
    variants.push(['x.gb', enc(gb), d], ['crlf.gb', enc(gb.replace(/\n/g, '\r\n')), d], ['bom.gb', Buffer.concat([Buffer.from([0xEF, 0xBB, 0xBF]), enc(gb)]), d]);
    if (d.molecule === 'DNA') variants.push(['x.embl', enc(F.writeEmbl(d)), d]);
    variants.push(['x.fa', enc(F.writeFasta(d)), d]);
  }
  for (const [name, bytes, d] of variants) {
    const full = F.parse(name, new Uint8Array(bytes)).docs[0];
    const h = H.scanHead(bytes, name, { size: bytes.length });
    assert.strictEqual(h.name, full.name, name + ' name');
    assert.strictEqual(h.length, full.seq.length, name + ' length');
    assert.strictEqual(h.molecule, full.molecule, name + ' molecule');
    if (full.molecule === 'DNA') assert.strictEqual(h.topology === 'circular', !!full.circular, name + ' topology');
    if (/\.(gb|embl)$/.test(name) && d.meta.source && d.meta.source.qualifiers.clonebio_id) {
      assert.strictEqual(h.id, '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73', name + ' id');
      if (name.endsWith('.gb')) assert.strictEqual(h.parent, '0192f4a8-0000-7a52-b8d4-5e0c1f2a9b73');
    }
  }
});

test('a head cut short still gives the header; a file that cannot be understood is listed by name only', () => {
  const big = Buffer.from(F.writeGenBank(docs[0]).repeat(1));
  const cut = big.subarray(0, 120);
  const h = H.scanHead(cut, 'x.gb', { size: 90000 });
  assert.strictEqual(h.name, 'pUC19');
  assert.strictEqual(h.truncated, true);
  assert.strictEqual(H.scanHead(Buffer.from('hello world'), 'x.gb').format, 'unknown');
  assert.strictEqual(H.scanHead(Buffer.from([0, 1, 2, 3]), 'x.gb').format, 'unknown');
  assert.strictEqual(H.scanHead(Buffer.alloc(10), 'x.dna').format, 'dna');
  const fa = H.scanHead(Buffer.from('>seq1 desc\nACGTACGT'), 'a.fa', { size: 5000 });
  assert.strictEqual(fa.length, null, 'a FASTA longer than the head has no length yet');
});

test('app names and hidden names are never listed, whatever the dot rule', () => {
  assert.ok(!R.listable('.clonebio', true));
  assert.ok(!R.listable('.~clonebio-ab12cd34.tmp', false));
  assert.ok(!R.listable('.hidden.gb', false));
  assert.ok(!R.listable('node_modules', true) && !R.listable('.git', true));
  assert.ok(R.isAppName('.clonebio') && R.isAppName('.~clonebio-x'));
  assert.ok(R.listable('pUC19.gb', false) && R.listable('node_modules.gb', false));
});

test('path rules: awkward names and paths from the page', () => {
  for (const bad of ['../x', 'a/../../x', 'C:\\x', '\\\\server\\share', 'a\\b', 'a\u0000b', '/abs', 'a//b', './a', '.clonebio/../x']) assert.ok(!R.checkRel(bad), bad);
  for (const ok of ['', 'a', 'a/b.gb', 'ü/日本.gb']) assert.ok(R.checkRel(ok), ok);
  assert.strictEqual(R.sanitiseName('CON', { platform: 'win32' }), '_CON');
  assert.strictEqual(R.sanitiseName('lpt1.txt', { platform: 'win32' }), '_lpt1.txt');
  assert.strictEqual(R.sanitiseName('a<b>c:d"e|f?g*h', { platform: 'win32' }), 'a_b_c_d_e_f_g_h');
  assert.strictEqual(R.sanitiseName('name. ', { platform: 'win32' }), 'name');
  assert.strictEqual(R.sanitiseName('a:b/c', { platform: 'darwin' }), 'a_b_c');
  assert.strictEqual(R.sanitiseName('', {}), 'Untitled');
  assert.strictEqual(R.sanitiseName('.hidden', {}), 'hidden');
  assert.ok(R.sanitiseName('x'.repeat(300), {}).length <= 120);
  assert.strictEqual(R.sanitiseName('e\u0301', {}), '\u00e9', 'normalised to NFC');
  assert.strictEqual(R.pathKey('/A/\u00e9.gb', 'darwin'), R.pathKey('/a/e\u0301.GB', 'darwin'));
  assert.strictEqual(R.pathKey('C:/A/b.gb.', 'win32'), R.pathKey('c:\\a\\B.gb', 'win32'));
});

test('diffing one folder, and telling a rename from a removal plus an addition', () => {
  const e = (name, size, mtimeMs, extra) => Object.assign({ name, size, mtimeMs, kind: 'file' }, extra);
  const d = D.diffDir([e('a', 1, 1), e('b', 2, 2), e('c', 3, 3)], [e('a', 1, 1), e('b', 9, 2), e('d', 4, 4)]);
  assert.deepStrictEqual([d.added.map(x => x.name), d.removed.map(x => x.name), d.changed.map(x => x.name)], [['d'], ['c'], ['b']]);
  const m = D.matchRenames([e('old.gb', 1, 1, { id: 'AAA', rel: 'old.gb' })], [e('new.gb', 1, 5, { id: 'aaa', rel: 'new.gb' })]);
  assert.strictEqual(m.renamed.length, 1);
  const byFp = D.matchRenames([e('x', 1, 1, { fp: 'f1' })], [e('y', 1, 1, { fp: 'f1' })]);
  assert.strictEqual(byFp.renamed.length, 1);
  const twins = D.matchRenames([e('x', 1, 1, { fp: 'f1' })], [e('y', 1, 1, { fp: 'f1' }), e('z', 1, 1, { fp: 'f1' })]);
  assert.strictEqual(twins.renamed.length, 0, 'two identical candidates are not guessed at');
  assert.strictEqual(twins.added.length, 2);
  const dupId = D.matchRenames([e('x', 1, 1, { id: 'q' })], [e('y', 1, 1, { id: 'q' }), e('z', 1, 1, { id: 'q' })]);
  assert.strictEqual(dupId.renamed.length, 0);
  const idWins = D.matchRenames([e('x', 1, 1, { id: 'q', fp: 'same' })], [e('y', 1, 1, { fp: 'same' })]);
  assert.strictEqual(idWins.renamed.length, 0, 'a file with an identifier is matched by it alone');
});

test('the index text round trips, ignores other devices, newer schemas and damaged lines', () => {
  const entries = [{ rel: 'a/b.gb', size: 10, mtimeMs: 1.5, fp: 'x', name: 'b', len: 3 }, { rel: 'c.gb', size: 11, mtimeMs: 2 }];
  const text = IC.serialise(entries, { device: 'abcd1234', built: 'now' });
  const m = IC.parse(text, 'abcd1234');
  assert.strictEqual(m.size, 2);
  assert.ok(IC.isCurrent(m.get('a/b.gb'), { size: 10, mtimeMs: 1.5 }));
  assert.ok(!IC.isCurrent(m.get('a/b.gb'), { size: 10, mtimeMs: 1.6 }));
  assert.strictEqual(IC.parse(text, 'ffffffff'), null, 'a cache made by another machine is ignored');
  assert.strictEqual(IC.parse(text.replace('"schema":1', '"schema":9'), 'abcd1234'), null);
  assert.strictEqual(IC.parse('garbage', 'abcd1234'), null);
  assert.strictEqual(IC.parse(text + 'not json\n{"rel":5}\n', 'abcd1234').size, 2);
});

test('a burst of hints becomes one pass, after the quiet time or at the longest wait; too many means a full rescan', () => {
  let now = 0; const timers = new Map(); let nextId = 1;
  const fake = { now: () => now, setTimeout: (fn, ms) => { const id = nextId++; timers.set(id, { fn, at: now + ms }); return id; }, clearTimeout: id => timers.delete(id) };
  const advance = ms => { const end = now + ms; for (;;) { const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0]; if (!due) break; now = due[1].at; timers.delete(due[0]); due[1].fn(); } now = end; };
  const out = [];
  const b = B.createBatcher(Object.assign({ delay: 300, maxWait: 2000, overflow: 2000 }, fake), x => out.push(x));
  for (let i = 0; i < 500; i++) { b.add('dir' + (i % 7)); advance(1); }
  assert.strictEqual(out.length, 0);
  advance(300);
  assert.strictEqual(out.length, 1);
  assert.strictEqual(out[0].events, 500);
  assert.strictEqual(out[0].items.size, 7);
  assert.strictEqual(out[0].overflow, false);
  // events that never stop for longer than the quiet time still go out at the longest wait
  for (let i = 0; i < 40; i++) { b.add('x'); advance(100); }
  assert.ok(out.length >= 2 && out.length <= 3, 'flushed during the stream: ' + out.length);
  advance(5000);
  const before = out.length;
  for (let i = 0; i < 2500; i++) b.add('d' + i);
  advance(400);
  assert.strictEqual(out.length, before + 1);
  assert.strictEqual(out[out.length - 1].overflow, true);
});
