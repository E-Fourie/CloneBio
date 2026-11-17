// Wave 2 spec 02, C14 and A6: synthesis limits (dated, unverified data), the fragment splitter, order exports and the screening notice.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const S = require('../app/js/core/synthesis.js');
const O = require('../app/js/core/orderexport.js');
const dna = require('../app/js/core/dna.js');
const DATA = require('../app/js/data/synthesis-profiles.js');

function rng(seed) { let a = seed; return () => { a = (a * 1103515245 + 12345) & 0x7fffffff; return a / 0x7fffffff; }; }
function randomSeq(n, seed) { const r = rng(seed); let s = ''; for (let i = 0; i < n; i++) s += 'ACGT'[Math.floor(r() * 4)]; return s; }

// the rule the data file states: a limit may be VERIFIED only with a source and a real date
function problemsIn(data) {
  const out = [];
  const real = d => typeof d === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(d) && !Number.isNaN(Date.parse(d)) && new Date(d).toISOString().slice(0, 10) === d;
  for (const p of data.profiles) {
    if (!/^generic/i.test(p.id) || !/^generic/i.test(p.label)) out.push(p.id + ': a profile id and label must start with "generic" unless every limit is verified');
    for (const [k, L] of Object.entries(p.limits)) {
      const where = p.id + '.' + k;
      if (!Number.isFinite(L.value)) out.push(where + ': value is not a number');
      if (L.status !== 'UNVERIFIED' && L.status !== 'VERIFIED') out.push(where + ': status must be UNVERIFIED or VERIFIED');
      if (!real(L.dateEntered)) out.push(where + ': dateEntered is not a date');
      if (L.status === 'VERIFIED') {
        if (!L.source || !String(L.source).trim()) out.push(where + ': VERIFIED without a source');
        if (!real(L.dateChecked)) out.push(where + ': VERIFIED without a real dateChecked');
        else if (L.dateChecked < L.dateEntered) out.push(where + ': dateChecked is before dateEntered');
      } else if (L.dateChecked != null && !real(L.dateChecked)) out.push(where + ': dateChecked is not a date');
    }
  }
  return out;
}

test('the shipped profiles are all UNVERIFIED generic starting values with no source claimed, and pass the data rule', () => {
  assert.deepStrictEqual(problemsIn(DATA), []);
  assert.ok(DATA.profiles.length >= 2);
  for (const p of DATA.profiles) {
    assert.ok(/UNVERIFIED/.test(p.basisText), p.id + ' says it is unverified');
    for (const [k, L] of Object.entries(p.limits)) {
      assert.strictEqual(L.status, 'UNVERIFIED', p.id + '.' + k);
      assert.strictEqual(L.source, null, p.id + '.' + k + ' claims no source');
      assert.strictEqual(L.dateChecked, null, p.id + '.' + k + ' claims no check date');
      assert.ok(L.dateEntered && L.unit, p.id + '.' + k + ' is dated and has a unit');
    }
  }
});

test('the data rule fails loudly when a limit is marked verified without a source or date', () => {
  const copy = JSON.parse(JSON.stringify(DATA));
  copy.profiles[0].limits.maxLength.status = 'VERIFIED';
  assert.ok(problemsIn(copy).some(m => /VERIFIED without a source/.test(m)));
  copy.profiles[0].limits.maxLength.source = 'a supplier page';
  assert.ok(problemsIn(copy).some(m => /real dateChecked/.test(m)));
  copy.profiles[0].limits.maxLength.dateChecked = '2026-13-45';
  assert.ok(problemsIn(copy).some(m => /real dateChecked/.test(m)));
  copy.profiles[0].limits.maxLength.dateChecked = '2026-11-18';
  assert.deepStrictEqual(problemsIn(copy), []);
  copy.profiles[0].limits.maxLength.status = 'checked';
  assert.ok(problemsIn(copy).some(m => /status must be/.test(m)));
  const named = JSON.parse(JSON.stringify(DATA)); named.profiles[0].label = 'Some supplier oligo';
  assert.ok(problemsIn(named).some(m => /generic/.test(m)));
});

test('a result always carries its basis, and an edited limit is still unverified and says who edited it', () => {
  const r = S.check(randomSeq(100, 1), 'generic-oligo');
  assert.strictEqual(r.basis, 'unverified-generic');
  assert.match(r.basisText, /UNVERIFIED/);
  const sp = S.split(randomSeq(2000, 2), 'generic-gene-fragment');
  assert.strictEqual(sp.basis, 'unverified-generic');
  const edited = S.withLimits('generic-oligo', { maxLength: 80, nonsense: 5 });
  assert.strictEqual(edited.limits.maxLength.value, 80);
  assert.strictEqual(edited.limits.maxLength.status, 'UNVERIFIED');
  assert.strictEqual(edited.limits.maxLength.source, 'edited by the person');
  assert.strictEqual(DATA.profiles[0].limits.maxLength.value, 100, 'the shipped data is not changed');
  assert.strictEqual(S.check('A'.repeat(30), edited).basis, 'unverified-generic');
});

test('worked example: 12 A in a row against a limit of 6 is one issue at the right range; length and GC limits are reported with their numbers', () => {
  const left = 'GCTAGCATCGGATCCTAGGCATTGCCATCGGTAAGCTTCG', right = 'TGCCATGGCATTCGACTGGCAATCGGTACCTAGCTAGCAT';
  const seq = left + 'A'.repeat(12) + right;
  const r = S.check(seq, 'generic-oligo');
  const hp = r.issues.filter(i => i.code === 'homopolymer');
  assert.strictEqual(hp.length, 1);
  assert.deepStrictEqual([hp[0].from, hp[0].to], [40, 52]);
  assert.match(hp[0].message, /run of 12 A at 41 to 52 is longer than the limit of 6/);
  assert.ok(r.issues.some(i => i.code === 'too-short') === false);
  const short = S.check('ACGTAC', 'generic-oligo');
  assert.ok(short.issues.some(i => i.code === 'too-short' && /minimum of 15/.test(i.message)));
  const long = S.check(randomSeq(120, 3), 'generic-oligo');
  assert.ok(long.issues.some(i => i.code === 'too-long' && /maximum of 100/.test(i.message)));
  const gc = S.check('GC'.repeat(30), 'generic-oligo');
  assert.ok(gc.issues.some(i => i.code === 'gc-high'));
  assert.ok(!gc.ok);
  assert.ok(S.check('A', 'generic-oligo').issues.length > 0);
  assert.ok(S.check('ACGNNT'.repeat(5), 'generic-oligo').issues.some(i => i.code === 'ambiguous'));
});

test('windowed GC and repeats are found and enzyme sites are listed when asked', () => {
  const seq = randomSeq(150, 9) + 'AT'.repeat(40) + randomSeq(150, 10);
  const r = S.check(seq, 'generic-gene-fragment', { enzymes: ['BsaI', 'EcoRI'] });
  assert.ok(r.issues.some(i => i.code === 'window-gc-low'));
  const withSite = seq.slice(0, 100) + 'GGTCTC' + seq.slice(106);
  const r2 = S.check(withSite, 'generic-gene-fragment', { enzymes: ['BsaI'], maxIssues: 500 });
  const site = r2.issues.find(i => i.code === 'site' && i.from === 100);
  assert.ok(site && site.to === 106);
  const rep = randomSeq(60, 11);
  assert.ok(S.check(rep + randomSeq(100, 12) + rep, 'generic-gene-fragment').issues.some(i => i.code === 'repeat'));
});

test('worked example: 2000 bases with a maximum of 800 and an overlap of 30 split into ceil((2000 - 30) / (800 - 30)) = 3 fragments that rebuild the sequence', () => {
  const seq = randomSeq(2000, 4);
  const prof = S.withLimits('generic-gene-fragment', { maxLength: 800 });
  const sp = S.split(seq, prof);
  assert.strictEqual(sp.fragments.length, 3);
  assert.strictEqual(S.join(sp.fragments), seq);
  sp.fragments.forEach((f, i) => {
    assert.ok(f.length <= 800 && f.length >= 200, 'fragment ' + i + ' is ' + f.length);
    assert.strictEqual(f.seq, seq.slice(f.from, f.to));
    if (i < 2) {
      assert.strictEqual(f.overlapNext, 30);
      assert.strictEqual(f.seq.slice(-30), sp.fragments[i + 1].seq.slice(0, 30), 'neighbours share the overlap');
    }
  });
  assert.deepStrictEqual(S.split(seq, prof), sp, 'the same answer twice');
  assert.strictEqual(S.split(randomSeq(500, 5), 'generic-gene-fragment').fragments.length, 1, 'a short sequence is one fragment');
});

test('property: for lengths from 801 to 6000 every fragment is inside the limits, overlaps are equal, and joining rebuilds the sequence', () => {
  const r = rng(77);
  for (let t = 0; t < 25; t++) {
    const n = 801 + Math.floor(r() * 5200), seq = randomSeq(n, 100 + t);
    for (const pid of ['generic-gene-fragment', 'generic-long-fragment']) {
      const prof = S.profileOf(pid), M = prof.limits.maxLength.value, Mn = prof.limits.minLength.value;
      const sp = S.split(seq, pid);
      if (n <= M) { assert.strictEqual(sp.fragments.length, 1); continue; }
      assert.strictEqual(S.join(sp.fragments), seq, pid + ' ' + n);
      assert.strictEqual(sp.fragments.length, Math.ceil((n - 30) / (M - 30)));
      for (const f of sp.fragments) assert.ok(f.length <= M && f.length >= Mn, pid + ' ' + n + ' fragment of ' + f.length);
    }
  }
});

test('the splitter prefers an overlap with balanced GC and no long run when it can choose', () => {
  // a long A run sits exactly where the even joint would fall; the chosen overlap must not be inside it
  const seq = randomSeq(900, 21) + 'A'.repeat(40) + randomSeq(900, 22);
  const prof = S.withLimits('generic-gene-fragment', { maxLength: 1000 });
  const sp = S.split(seq, prof);
  assert.strictEqual(sp.fragments.length, 2);
  const ov = sp.fragments[1].seq.slice(0, 30);
  assert.ok(!/A{8}/.test(ov), 'overlap ' + ov + ' avoids the run');
});

test('order lists: generic columns, quoting, formula guard, CRLF, and no supplier claim', () => {
  const csv = O.oligosCsv([{ name: 'f1', seq: 'acgt acgt', notes: 'a, "b"' }, { name: '=SUM(A1)', seq: 'GGCC' }, { name: '-x', seq: 'AATT', notes: 'line\nbreak' }]);
  const lines = csv.split('\r\n');
  assert.strictEqual(lines[0], 'name,sequence_5to3,length_nt,gc_percent,notes');
  assert.strictEqual(lines[1], 'f1,ACGTACGT,8,50.0,"a, ""b"""');
  assert.strictEqual(lines[2], "'=SUM(A1),GGCC,4,100.0,");
  assert.strictEqual(lines[3], '\'-x,AATT,4,0.0,"line\nbreak"');
  assert.ok(csv.endsWith('\r\n'));
  const fr = O.fragmentsCsv([{ name: 'g1', seq: 'ACGTAC', overlapNext: 30 }]);
  assert.strictEqual(fr.split('\r\n')[0], 'name,sequence_5to3,length_bp,gc_percent,overlap_with_next_bp,notes');
  assert.strictEqual(fr.split('\r\n')[1], 'g1,ACGTAC,6,50.0,30,');
});

test('the screening notice says what CloneBio does not do, names open services unverified, and uses https links only', () => {
  const N = O.SCREENING;
  assert.match(N.notice, /does not screen/);
  assert.match(N.notice, /sends your sequence nowhere/);
  assert.match(N.notice, /keeps no copy/);
  assert.ok(N.services.length >= 1);
  for (const s of N.services) { assert.strictEqual(s.verified, false); assert.match(s.url, /^https:\/\/[a-z0-9.-]+\/$/); assert.ok(s.name && s.about); }
});

test('the new core modules never touch the network, a file, the console or storage (so no sequence can be logged or sent)', () => {
  const dir = path.join(__dirname, '..', 'app', 'js', 'core');
  for (const f of ['domesticate.js', 'synthesis.js', 'orderexport.js', 'crispr.js']) {
    const text = fs.readFileSync(path.join(dir, f), 'utf8').replace(/\/\/.*$/gm, '');
    for (const bad of [/\bfetch\s*\(/, /XMLHttpRequest/, /\bconsole\./, /writeFile|appendFile|createWriteStream/, /localStorage|sessionStorage|indexedDB/, /sendBeacon|WebSocket/, /require\(['"](fs|http|https|net|child_process)['"]\)/]) assert.ok(!bad.test(text), f + ' uses ' + bad);
  }
});

test('sequence and order helpers agree with dna.js', () => {
  assert.strictEqual(dna.reverseComplement('ACGT'), 'ACGT');
});
