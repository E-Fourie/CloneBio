// Writes the fixtures the Rust port is tested against, by running the JavaScript it replaces.
//   node scripts/rust-parity-gen.js
// Output: crates/clonebio-core/data/enzymes.json (the REBASE table) and crates/clonebio-core/tests/fixtures/parity-*.json.
// The JS stays the reference until the rewrite is accepted; a Rust change that breaks parity must say why.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const dna = require('../app/js/core/dna.js');
const enz = require('../app/js/core/enzymes.js');
const dig = require('../app/js/core/digest.js');
const data = require('../app/js/data/enzymes.js');

const root = path.join(__dirname, '..', 'crates', 'clonebio-core');
// Fixtures are written gzip-compressed (name.json.gz; the Rust tests read them through tests/common/mod.rs); data/ files stay plain.
const zlib = require('node:zlib');
const write = (rel, obj) => {
  const text = JSON.stringify(obj);
  if (rel.startsWith('tests/fixtures/')) fs.writeFileSync(path.join(root, rel + '.gz'), zlib.gzipSync(text, { level: 9, mtime: 0 }));
  else fs.writeFileSync(path.join(root, rel), text);
};

write('data/enzymes.json', data);

// mulberry32: a small seeded generator, so the fixtures are the same every run
let s = 0x5eed1234;
const rnd = () => { s = (s + 0x6D2B79F5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const int = (a, b) => a + Math.floor(rnd() * (b - a + 1));
const pick = a => a[int(0, a.length - 1)];
const randSeq = (n, alphabet = 'ACGT') => Array.from({ length: n }, () => alphabet[int(0, alphabet.length - 1)]).join('');
const concrete = site => site.split('').map(c => pick(dna.IUPAC[c].split(''))).join('');

const names = enz.catalog.map(e => e.name);
const cases = [];
for (let i = 0; i < 160; i++) {
  const n = int(30, 2200);
  const alphabet = i % 9 === 8 ? 'ACGTACGTACGTRYN' : 'ACGT';
  let seq = randSeq(n, alphabet);
  const chosen = Array.from({ length: int(1, 4) }, () => pick(names));
  if (i % 7 === 0) chosen.push('NotAnEnzyme');
  if (i % 5 === 0) chosen.push(pick(['XbaI', 'ClaI', 'BclI', 'StuI', 'ApaI', 'DpnI', 'BamHI', 'MboI']));
  // plant sites (in either orientation, sometimes over the origin) so most digests cut
  const circular = i % 3 !== 0;
  for (const nm of chosen) {
    const e = enz.byName[nm]; if (!e) continue;
    for (let k = int(0, 3); k > 0; k--) {
      let m = concrete(e.site); if (rnd() < 0.5) m = dna.reverseComplement(m);
      const at = circular && rnd() < 0.25 ? n - int(1, m.length - 1 || 1) : int(0, Math.max(0, n - m.length));
      seq = (seq.slice(0, at) + m + seq.slice(at + m.length)).slice(0, n);
      if (at + m.length > n && circular) seq = seq.slice(0, n);
    }
  }
  // Dam/Dcm context for the methylation cases
  if (i % 4 === 0) { const at = int(0, Math.max(0, seq.length - 12)); seq = seq.slice(0, at) + 'TCTAGATCCAGGCCTGG' + seq.slice(at + 17); }
  const opts = { partial: i % 6 === 1, dam: i % 11 !== 3, dcm: i % 13 !== 5, skipBlocked: i % 4 === 0 };
  const doc = { seq, circular };
  cases.push({ seq, circular, names: chosen, opts, expected: dig.digest(doc, chosen, opts) });
}
write('tests/fixtures/parity-digest.json', cases);

// every enzyme against a handful of sequences: sites only
const sitesCases = [];
for (let i = 0; i < 6; i++) {
  const seq = randSeq(int(200, 1500), i === 5 ? 'ACGTRYSWN' : 'ACGT'), circular = i % 2 === 0;
  sitesCases.push({ seq, circular, expected: enz.catalog.map(e => enz.findSites(seq, circular, e)) });
}
write('tests/fixtures/parity-sites.json', sitesCases);

// dna.js basics
const dnaCases = [];
for (let i = 0; i < 80; i++) {
  const raw = randSeq(int(0, 60), 'ACGTUacgtuRYNn-. 123\n*xZ');
  const seq = dna.cleanDna(raw).seq;
  dnaCases.push({
    raw, clean: dna.cleanDna(raw), cleanGapsN: dna.cleanDna(raw, { gaps: 'n', rna: true }), cleanGapsDrop: dna.cleanDna(raw, { gaps: 'drop' }),
    rc: dna.reverseComplement(seq), comp: dna.complement(seq),
    tr: [0, 1, 2].map(f => dna.translate(seq, f)), gc: dna.gcFraction(seq)
  });
}
write('tests/fixtures/parity-dna.json', dnaCases);

// localeCompare on enzyme names decides the order of cuts at one position, so pin it
const sorted = names.slice().sort((a, b) => a.localeCompare(b));
write('tests/fixtures/parity-name-order.json', sorted);
console.log('wrote', cases.length, 'digest cases,', sitesCases.length, 'site cases,', dnaCases.length, 'dna cases,', names.length, 'enzymes');

// Per-group generators: scripts/parity/<group>.js each export (ctx) => {}. ctx gives write(rel, obj) into the core crate,
// makeRng(seed) -> { rnd, int, pick, randSeq }, and `core` (the path to app/js/core). Each group writes its own fixtures.
const pdir = path.join(__dirname, 'parity');
const makeRng = seed => { let s = seed | 0; const rnd = () => { s = (s + 0x6D2B79F5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; const int = (a, b) => a + Math.floor(rnd() * (b - a + 1)); const pick = a => a[int(0, a.length - 1)]; const randSeq = (n, al = 'ACGT') => Array.from({ length: n }, () => al[int(0, al.length - 1)]).join(''); return { rnd, int, pick, randSeq }; };
if (fs.existsSync(pdir)) for (const f of fs.readdirSync(pdir).filter(f => f.endsWith('.js')).sort()) { require(path.join(pdir, f))({ write, makeRng, core: path.join(__dirname, '..', 'app', 'js', 'core'), root: path.join(__dirname, '..') }); console.log('parity group', f); }
