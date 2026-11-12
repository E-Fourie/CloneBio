// Hostile and damaged files: nothing may hang, crash with a non-Error, or return a record that breaks the location invariants.
// 200 seeded mutations per file in the normal run; set CLONEBIO_FUZZ_FULL=1 for 2000.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');
const L = require('../app/js/core/location.js');

function rng(seed) { let s = seed; return () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; }; }
const seq = (() => { const r = rng(5); let o = ''; for (let i = 0; i < 400; i++) o += 'ACGT'[Math.floor(r() * 4)]; return o; })();
const base = F.makeDoc({
  name: 'fz', seq, circular: true, meta: { definition: 'fuzz record', accession: 'F1', keywords: 'a; b.', organism: { name: 'x', lineage: 'y.' }, references: [{ n: 1, authors: 'A', title: 'T', journal: 'J' }], comment: 'c1\nc2' },
  features: [
    { type: 'CDS', name: 'a', strand: 1, locations: [{ from: 10, to: 100, strand: 1 }, { from: 120, to: 150, strand: 1 }], qualifiers: { label: ['a'], note: ['x '.repeat(80).trim()], translation: ['M'.repeat(90)], codon_start: ['1'] } },
    { type: 'misc_feature', name: 'w', strand: -1, locations: [{ from: 380, to: 20, strand: -1, openFrom: true }], qualifiers: { label: ['w'] } },
    { type: 'misc_feature', name: 's', strand: 1, locations: [{ from: 200, to: 200, strand: 1, site: true }], qualifiers: { label: ['s'] } }
  ]
});
const GOLDEN = {
  'a.gb': F.writeGenBank(base), 'a.embl': F.writeEmbl(base), 'a.gff3': F.writeGff3(base), 'a.fa': F.writeFasta(base),
  'b.gb': ['LOCUS       t 12 bp DNA linear SYN 01-JAN-2020', 'FEATURES             Location/Qualifiers', '     CDS             join(1..5,AB1.1:3..9,gap(5),(3.5)..8)', '                     /note="q"', 'ORIGIN', '        1 acgt-acgu.xz', '//', ''].join('\n')
};
const enc = new TextEncoder();

function mutate(text, r) {
  const lines = text.split('\n');
  const at = () => Math.floor(r() * lines.length);
  switch (Math.floor(r() * 10)) {
    case 0: { const i = Math.floor(r() * text.length); return text.slice(0, i) + String.fromCharCode(Math.floor(r() * 256)) + text.slice(i + 1); }
    case 1: lines.splice(at(), 1); return lines.join('\n');
    case 2: { const i = at(); lines.splice(i, 0, lines[i]); return lines.join('\n'); }
    case 3: return text.slice(0, Math.floor(r() * text.length));
    case 4: { const i = Math.floor(r() * text.length); return text.slice(0, i) + '\r' + text.slice(i); }
    case 5: { const i = Math.floor(r() * text.length); return text.slice(0, i) + '\u0000' + text.slice(i); }
    case 6: return '﻿' + text;
    case 7: { const i = at(); lines[i] += 'a'.repeat(100000); return lines.join('\n'); }
    case 8: { const i = at(); lines[i] = lines[i].replace(/\d+/, '9'.repeat(30)); return lines.join('\n'); }
    default: { const i = at(); lines[i] = lines[i].replace(/(\d+)\.\.(\d+)/, 'join('.repeat(5000) + '$1..$2'); return lines.join('\n'); }
  }
}

test('hostile files: every mutation gives records that satisfy the location invariants, or a clear error', () => {
  const N = process.env.CLONEBIO_FUZZ_FULL ? 2000 : 200;
  let seed = 1;
  for (const [name, text] of Object.entries(GOLDEN)) {
    const r = rng(seed++ * 7919);
    for (let k = 0; k < N; k++) {
      const m = mutate(text, r), t0 = Date.now();
      let res;
      try { res = F.parse(name, enc.encode(m)); } catch (e) { assert.ok(e instanceof Error && typeof e.message === 'string', 'a non-Error was thrown'); assert.ok(Date.now() - t0 < 2000); continue; }
      assert.ok(Date.now() - t0 < 2000, name + ' mutation ' + k + ' took ' + (Date.now() - t0) + ' ms');
      assert.ok(res && Array.isArray(res.docs));
      for (const d of res.docs) {
        const n = d.seq.length;
        for (const f of d.features) assert.deepStrictEqual(L.validate(f, n, d.circular), [], name + ' mutation ' + k);
        assert.ok(!d.meta.warnings || d.meta.warnings.length <= 200);
      }
    }
  }
});

test('targeted hostile input: unbroken words, deep nesting, huge counts, long names', () => {
  const gb = locText => ['LOCUS       t 12 bp DNA linear SYN 01-JAN-2020', 'FEATURES             Location/Qualifiers', '     misc_feature    ' + locText, 'ORIGIN', '        1 acgtacgtacgt', '//', ''].join('\n');
  let t0 = Date.now();
  F.parseGenBank(gb('join(' + 'a'.repeat(80000) + ')'));
  assert.ok(Date.now() - t0 < 200);
  t0 = Date.now();
  const deep = F.parseGenBank(gb('join('.repeat(20000) + '1..2' + ')'.repeat(20000)))[0];
  assert.ok(Date.now() - t0 < 500);
  assert.strictEqual(deep.features.length, 0);
  assert.strictEqual(deep.meta.unplaced.length, 1);
  assert.ok(deep.meta.warnings.length >= 1);
  const wide = F.parseGenBank(gb('join(' + Array.from({ length: 15000 }, () => '1..2').join(',') + ')'))[0];
  assert.strictEqual(wide.features[0].locations.length, 10000);
  const bigQ = ['LOCUS       t 12 bp DNA linear SYN 01-JAN-2020', 'FEATURES             Location/Qualifiers', '     misc_feature    1..2', '                     /note="' + 'x'.repeat(5 * 1024 * 1024) + '"', 'ORIGIN', '        1 acgtacgtacgt', '//', ''].join('\n');
  t0 = Date.now();
  const q = F.parseGenBank(bigQ)[0];
  assert.ok(Date.now() - t0 < 2000);
  assert.strictEqual(q.features[0].qualifiers.note[0].length, 64 * 1024);
  assert.ok(q.meta.warnings.some(w => w.code === 'QUAL_CAP'));
  const longName = F.parseGenBank('LOCUS       ' + 'n'.repeat(10000) + ' 12 bp DNA linear SYN 01-JAN-2020\nORIGIN\n        1 acgtacgtacgt\n//\n')[0];
  assert.strictEqual(longName.name.length, 255);
  assert.ok(longName.meta.warnings.some(w => w.code === 'QUAL_CAP'));
  const many = Array.from({ length: 1001 }, (_, i) => '                     /q' + i + '="v"').join('\n');
  const mq = F.parseGenBank(['LOCUS       t 12 bp DNA linear SYN 01-JAN-2020', 'FEATURES             Location/Qualifiers', '     misc_feature    1..2', many, 'ORIGIN', '        1 acgtacgtacgt', '//', ''].join('\n'))[0];
  assert.strictEqual(Object.keys(mq.features[0].qualifiers).length, 1000);
});

test('the warnings of a record are capped at 200 and counted', () => {
  const rows = Array.from({ length: 500 }, () => '     misc_feature    900..901').join('\n');
  const d = F.parseGenBank(['LOCUS       t 12 bp DNA linear SYN 01-JAN-2020', 'FEATURES             Location/Qualifiers', rows, 'ORIGIN', '        1 acgtacgtacgt', '//', ''].join('\n'))[0];
  assert.strictEqual(d.meta.warnings.length, 200);
  assert.strictEqual(d.meta.warningCount, 1000);
});

test('every regex in the location scanner is applied to bounded input only (no nested quantifiers)', () => {
  const src = require('node:fs').readFileSync(require('node:path').join(__dirname, '../app/js/core/location.js'), 'utf8');
  const res = src.split('\n').filter(l => !/^\s*\/\//.test(l)).join('\n').match(/\/(?![/*])(?:\\.|\[[^\]]*\]|[^/\n\\])+\/[gimsuy]*/g) || [];
  for (const re of res) assert.ok(!/\([^)]*[+*][^)]*\)[+*]/.test(re), 'nested quantifier in ' + re);
});
