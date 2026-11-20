const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const P = require('../app/js/core/primers.js');

test('melting temperature agrees with Primer3 (reference values produced by Primer3 itself)', () => {
  const cases = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'primer3-tm.json'), 'utf8'));
  assert.ok(cases.length >= 60);
  let worst = 0;
  for (const c of cases) worst = Math.max(worst, Math.abs(P.tm(c.seq, Object.assign({ saltModel: 'sl98-vonahsen' }, c.cond)) - c.tm));   // Primer3 uses this salt correction, so it is chosen here
  assert.ok(worst < 0.01, 'worst difference ' + worst + ' °C');
});

test('Tm behaves like a melting temperature', () => {
  assert.ok(P.tm('ACGTACGTAGCTAGCTAGCTA') > P.tm('ACGTACGTAGCTA'));                 // longer is higher
  assert.ok(P.tm('GCGCGCGCGCGCGC') > P.tm('ATATATATATATAT'));                        // GC is higher than AT
  assert.ok(P.tm('GTAAAACGACGGCCAGT', { mono: 100 }) > P.tm('GTAAAACGACGGCCAGT', { mono: 20 }));   // more salt, higher
  assert.ok(P.tm('GTAAAACGACGGCCAGT', { conc: 2000 }) > P.tm('GTAAAACGACGGCCAGT', { conc: 50 }));  // more primer, higher
  assert.ok(Number.isNaN(P.tm('A')));
  assert.strictEqual(P.tm('gtaaaacgacggccagt'), P.tm('GTAAAACGACGGCCAGT'));
});

test('quality checks name the problem in plain words', () => {
  const warn = s => P.describe(s).warnings.join(' | ');
  assert.match(warn('AAAAAATTTTTTAAAAAA'), /run of/);
  assert.match(warn('ACGTACGTAACGATATATAT'), /no G or C/);
  assert.match(warn('ACGTACGTACGGGGCC'), /very strong 3′ end|run of/);
  assert.match(warn('ACGTAC'), /Short/);
  assert.match(warn('GCGCGCGCGCGCGCGCGCGC'), /GC content/);
  assert.deepStrictEqual(P.describe('GTAAAACGACGGCCAGT').warnings, []);            // a well-known good primer
  assert.strictEqual(P.describe('GTAAAACGACGGCCAGT').length, 17);
  assert.ok(Math.abs(P.describe('GTAAAACGACGGCCAGT').gc - 52.94) < 0.01);
});

test('hairpin and dimer estimates track Primer3 (reference values produced by Primer3 itself)', () => {
  const cases = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'primer3-structure.json'), 'utf8'));
  const corr = (a, b) => {
    const ma = a.reduce((x, y) => x + y) / a.length, mb = b.reduce((x, y) => x + y) / b.length;
    let num = 0, da = 0, db = 0;
    for (let i = 0; i < a.length; i++) { num += (a[i] - ma) * (b[i] - mb); da += (a[i] - ma) ** 2; db += (b[i] - mb) ** 2; }
    return num / Math.sqrt(da * db);
  };
  const hp = cases.map(c => P.hairpinEstimate(c.seq).dg), sd = cases.map(c => P.dimerEstimate(c.seq, c.seq).dg);
  const mae = (a, b) => a.reduce((t, v, i) => t + Math.abs(v - b[i]), 0) / a.length;
  assert.ok(corr(hp, cases.map(c => c.hairpin)) > 0.75, 'hairpin correlation');
  assert.ok(corr(sd, cases.map(c => c.homodimer)) > 0.78, 'self-dimer correlation');
  assert.ok(mae(hp, cases.map(c => c.hairpin)) < 0.8, 'hairpin average error');
  assert.ok(mae(sd, cases.map(c => c.homodimer)) < 1.6, 'self-dimer average error');
});

test('hairpins and dimers', () => {
  assert.ok(P.hairpinEstimate('GGGCGCAAAAGCGCCC').dg < -5);                         // a clear stem-loop
  assert.ok(P.hairpinEstimate('ACACACACACACACAC').dg > -1.5);                       // no stem
  const pal = P.dimerEstimate('GAATTCGAATTC', 'GAATTCGAATTC');                      // pairs with itself end to end
  assert.ok(pal.dg < -8 && pal.endsAt3);
  assert.ok(P.dimerEstimate('AAAAAAAAAAAAAAAA', 'AAAAAAAAAAAAAAAA').dg === 0);     // nothing pairs
  // a primer's 3' end pairing with another's is reported as such
  const x = P.dimerEstimate('GGGGGGGGGGACGTCGAC', 'TTTTTTGTCGACGTCC');
  assert.ok(x.dg < 0);
  assert.ok(P.duplexDG('GCGCGCGC') < P.duplexDG('ATATATAT'));
});

test('DNA facts: length, GC and a melting temperature for any piece of DNA', () => {
  const pr = require('../app/js/core/primers.js');
  const short = pr.dnaFacts('ATGCGTACGTTAGC');
  assert.strictEqual(short.length, 14);
  assert.ok(Math.abs(short.gc - 50) < 1e-9);
  assert.strictEqual(short.method, 'nearest-neighbour');
  assert.ok(Math.abs(short.tm - pr.tm('ATGCGTACGTTAGC')) < 1e-9);
  const long = pr.dnaFacts('GC'.repeat(100));
  assert.strictEqual(long.gc, 100);
  assert.match(long.method, /long/);
  assert.ok(long.tm > 80);
  assert.ok(Number.isNaN(pr.dnaFacts('ACG').tm));
});
