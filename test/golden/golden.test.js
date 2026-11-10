// Golden corpus test (Wave 0 spec 03, section 7, requirement R13). To change an expected file on purpose: see test/golden/README.md.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const fmt = require('../../app/js/core/formats.js');
const S = require('./summary.js');
const E = require('./generate.js');
const META = require('./entries.js');

const dir = __dirname;
const manifest = JSON.parse(fs.readFileSync(path.join(dir, 'manifest.json'), 'utf8'));
const read = rel => fs.readFileSync(path.join(dir, rel));
const walk = d => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]);
const relFiles = sub => walk(path.join(dir, sub)).map(f => path.relative(dir, f).split(path.sep).join('/')).sort();

test('every corpus file is in the manifest with a matching SHA-256 and size, and every manifest file exists', () => {
  const listed = new Set(manifest.entries.map(e => e.path));
  for (const e of manifest.entries) {
    assert.ok(fs.existsSync(path.join(dir, e.path)), e.id + ': file missing: ' + e.path);
    const b = read(e.path);
    assert.strictEqual(S.sha(b), e.sha256, e.id + ': SHA-256 differs from the manifest (the file changed without update.js)');
    assert.strictEqual(b.length, e.bytes, e.id + ': size');
  }
  for (const f of relFiles('seq')) assert.ok(listed.has(f), 'file not in the manifest: ' + f);
  for (const f of relFiles('expected')) assert.ok(manifest.entries.some(e => e.expected.includes(f)), 'expected file not in the manifest: ' + f);
});

test('manifest entries carry origin, licence and a checked date, and only the allowed sources', () => {
  assert.ok(manifest.entries.length >= 12, 'at least 12 entries');
  const ids = new Set();
  for (const e of manifest.entries) {
    assert.ok(!ids.has(e.id), 'duplicate id ' + e.id); ids.add(e.id);
    assert.match(e.checked, /^\d{4}-\d{2}-\d{2}$/, e.id + ' checked date');
    assert.ok(e.origin && e.licence && Array.isArray(e.properties) && e.properties.length, e.id + ' needs origin, licence and properties');
    assert.match(e.licence, /^(CC0-1\.0|public-domain-data)/, e.id + ': only CC0 or public-domain-data sources are allowed');
    assert.ok(META[e.id], e.id + ' has no entry in entries.js');
  }
});

test('size budget: corpus at most 6 MB in total and at most 1 MB per file; nothing is stored with Git LFS', () => {
  let total = 0;
  for (const f of walk(dir)) { const n = fs.statSync(f).size; total += n; assert.ok(n <= 1048576, f + ' is over 1 MB'); }
  assert.ok(total <= 6 * 1048576, 'corpus is ' + total + ' bytes');
  assert.ok(!fs.existsSync(path.join(dir, '..', '..', '.gitattributes')) || !/lfs/.test(fs.readFileSync(path.join(dir, '..', '..', '.gitattributes'), 'utf8')));
});

test('generated entries are reproduced exactly by the generator (same SHA-256)', () => {
  for (const e of manifest.entries.filter(x => x.generated)) {
    assert.ok(E[e.id], e.id + ': the generator no longer makes it');
    assert.strictEqual(S.sha(E[e.id].bytes), e.sha256, e.id + ': regenerating gives different bytes');
  }
});

test('each expected output is what the code produces now, and was written by update.js (its SHA-256 is in the manifest)', () => {
  for (const e of manifest.entries) {
    const file = e.path.split('/').pop();
    for (const rel of e.expected) {
      const text = read(rel).toString('utf8');
      assert.strictEqual(S.sha(text), e.expectedSha256[rel], rel + ' was edited without update.js (the manifest SHA-256 and checked date were not refreshed)');
      const want = JSON.parse(text);
      const what = rel.replace(/^expected\/[^.]+\./, '').replace(/\.json$/, '');
      let got;
      if (what === 'parse') got = S.parseSummary(file, read(e.path));
      else { const d = META[e.id].digests.find(x => 'digest-' + x.id === what); got = S.digestSummary(file, read(e.path), d.names); }
      assert.deepStrictEqual(JSON.parse(JSON.stringify(got)), want, rel + ' differs from what the code produces now. If the change is intended, run UPDATE_GOLDEN=1 node scripts/golden-update.js and explain it in the pull request.');
    }
  }
});

// parse -> write -> parse must give the same document, as a property of each entry
const writers = { gbk: d => fmt.writeGenBank(d, { date: new Date(2026, 0, 1) }), gp: d => fmt.writeGenBank(d, { date: new Date(2026, 0, 1) }), embl: d => fmt.writeEmbl(d), gff3: d => fmt.writeGff3(d), fa: d => fmt.writeFasta(d) };
const shape = d => { const s = S.docSummary(d); if (s.molecule === undefined) delete s.molecule; return s; };
for (const e of manifest.entries.filter(x => x.roundtrip)) {
  test('round trip ' + e.id + ': parse, write as ' + e.roundtrip + ', parse again gives the same sequence and annotations', () => {
    const file = e.path.split('/').pop();
    const first = fmt.parse(file, new Uint8Array(read(e.path))).docs;
    for (const doc of first) {
      const text = writers[e.roundtrip](doc);
      const ext = { gbk: '.gb', gp: '.gp', embl: '.embl', gff3: '.gff3', fa: '.fa' }[e.roundtrip];
      const back = fmt.parse(file.replace(/\.[^.]+$/, ext), new Uint8Array(Buffer.from(text, 'utf8'))).docs;
      assert.strictEqual(back.length, 1);
      const a = shape(doc), b = shape(back[0]);
      assert.strictEqual(b.seqSha256, a.seqSha256, 'sequence');
      assert.strictEqual(b.circular, a.circular, 'topology');
      if (e.pendingFix) return;                                                 // known reader limits (listed in the manifest): the sequence must still survive
      assert.deepStrictEqual(b.features.map(f => [f.type, f.locations]), a.features.map(f => [f.type, f.locations]), 'feature types and locations');
    }
  });
}

test('an empty file gives a plain error, and a one-base file reads', () => {
  const empty = S.parseSummary('empty.fa', Buffer.alloc(0));
  assert.ok(empty.error && !/undefined|TypeError/.test(empty.error));
  assert.strictEqual(S.parseSummary('one-base.fa', Buffer.from('>one\nA\n')).records[0].length, 1);
});

test('the byte-order mark, CRLF and a missing final newline do not change the record that is read', () => {
  const byId = Object.fromEntries(manifest.entries.map(e => [e.id, e]));
  const plain = fmt.parse('x.gb', new Uint8Array(read(byId['gb-bom'].path))).docs[0];
  assert.strictEqual(plain.name, 'synBOM');
  const crlf = fmt.parse('x.gb', new Uint8Array(read(byId['gb-crlf-no-final-newline'].path))).docs[0];
  assert.strictEqual(crlf.seq.length, 240);
  assert.strictEqual(crlf.features.length, 1);
});
