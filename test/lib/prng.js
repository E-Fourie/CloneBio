// Shared seeded generator for tests (Wave 0 spec 03, section 9). No dependency, same output on every machine.
// mulberry32 is a small 32-bit generator by Tommy Ettinger (public domain); good enough for test data, not for anything secret.
'use strict';

function mulberry32(seed) {
  let a = seed >>> 0;
  const next = () => {
    a = (a + 0x6D2B79F5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  return next;
}

const int = (r, lo, hi) => lo + Math.floor(r() * (hi - lo + 1));           // inclusive both ends
const pick = (r, list) => list[Math.floor(r() * list.length)];
const IUPAC = 'ACGTRYSWKMBDHVN';

function dnaString(r, minLen, maxLen, alphabet) {
  const abc = alphabet || 'ACGT';
  const n = maxLen == null ? minLen : int(r, minLen, maxLen);
  let o = '';
  for (let i = 0; i < n; i++) o += abc[Math.floor(r() * abc.length)];
  return o;
}

// copy of s with substitutions at `rate` per base and, for a fifth of those, a one-base insertion or deletion
function mutate(r, s, rate) {
  let o = '';
  for (let i = 0; i < s.length; i++) {
    if (r() >= rate) { o += s[i]; continue; }
    const k = r();
    if (k < 0.8) o += pick(r, 'ACGT'.replace(s[i], '').split(''));
    else if (k < 0.9) { /* deletion */ }
    else o += s[i] + pick(r, 'ACGT'.split(''));
  }
  return o;
}

// a random circular or linear document with simple features, in the shape formats.makeDoc produces
function plasmid(r, opts) {
  const o = Object.assign({ minLen: 300, maxLen: 3000, circular: true, features: [2, 8] }, opts);
  const seq = dnaString(r, o.minLen, o.maxLen);
  const feats = [];
  const n = int(r, o.features[0], o.features[1]);
  for (let i = 0; i < n; i++) {
    const len = int(r, 6, Math.max(7, Math.min(400, seq.length >> 2)));
    const from = int(r, 0, seq.length - len);
    feats.push({ type: pick(r, ['CDS', 'gene', 'misc_feature', 'promoter']), name: 'f' + i, from, to: from + len, strand: pick(r, [1, -1]) });
  }
  return { name: 'rnd', seq, circular: o.circular, features: feats };
}

// k distinct elements of a list, in a random order
function subset(r, list, k) {
  const a = list.slice();
  for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); const t = a[i]; a[i] = a[j]; a[j] = t; }
  return a.slice(0, k);
}
const enzymeSubset = subset;

// FASTA-free GenBank text of about `bases` bases with `features` CDS features, for the performance budgets and fuzz seeds (never committed)
function syntheticGenBank(seed, bases, features) {
  const r = mulberry32(seed);
  const seq = dnaString(r, bases);
  const lines = ['LOCUS       SYNTH' + seed + ' '.repeat(5) + bases + ' bp    DNA     linear   SYN 01-JAN-2000', 'DEFINITION  synthetic test record.', 'ACCESSION   SYN' + seed, 'FEATURES             Location/Qualifiers'];
  for (let i = 0; i < features; i++) {
    const len = 90 + 3 * int(r, 0, 300);
    const from = int(r, 1, Math.max(2, bases - len - 1));
    lines.push('     CDS             ' + (i % 2 ? 'complement(' : '') + from + '..' + (from + len - 1) + (i % 2 ? ')' : ''));
    lines.push('                     /gene="g' + i + '"');
    lines.push('                     /product="synthetic protein ' + i + '"');
  }
  lines.push('ORIGIN');
  for (let i = 0; i < bases; i += 60) {
    const chunk = seq.slice(i, i + 60).toLowerCase().match(/.{1,10}/g).join(' ');
    lines.push(String(i + 1).padStart(9) + ' ' + chunk);
  }
  lines.push('//');
  return lines.join('\n') + '\n';
}

// the same generator under the old name used by older tests: returns a () => [0,1) function
const rng = mulberry32;

module.exports = { mulberry32, rng, int, pick, dnaString, mutate, plasmid, subset, enzymeSubset, syntheticGenBank, IUPAC };
