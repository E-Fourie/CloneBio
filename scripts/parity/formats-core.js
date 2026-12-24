// Parity fixtures for coords, location, so, docid and formats (group "formats", main part).
// Writes crates/clonebio-core/tests/fixtures/parity-formats-core-*.json. The Rust test (tests/parity_formats_core.rs) must match every result.
// Big results are pinned by the SHA-256 of their canonical JSON (keys sorted) so that the fixtures stay small; small ones are kept whole.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

module.exports = ({ write, makeRng, core, root }) => {
  const coords = require(path.join(core, 'coords.js'));
  const loc = require(path.join(core, 'location.js'));
  const so = require(path.join(core, 'so.js'));
  const docid = require(path.join(core, 'docid.js'));
  const F = require(path.join(core, 'formats.js'));
  const { rnd, int, pick } = makeRng(0xf0c3);
  const chance = p => rnd() < p;

  const run = f => { try { return { ok: f() }; } catch (e) { return { err: e && e.message !== undefined ? String(e.message) : String(e) }; } };
  const clean = v => JSON.parse(JSON.stringify(v === undefined ? null : v));
  const canon = v => { if (Array.isArray(v)) return '[' + v.map(canon).join(',') + ']'; if (v && typeof v === 'object') return '{' + Object.keys(v).sort().map(k => JSON.stringify(k) + ':' + canon(v[k])).join(',') + '}'; return JSON.stringify(v); };
  const sha = s => crypto.createHash('sha256').update(s, 'utf8').digest('hex');
  // a result pinned by hash of its canonical JSON; kept whole when small
  const pin = (v, keep) => { const c = canon(clean(v)); const o = { sha: sha(c), len: c.length }; if (keep !== false && c.length < 600) o.whole = clean(v); return o; };
  const pinRun = (f, keep) => { try { return { ok: pin(f(), keep) }; } catch (e) { return { err: e && e.message !== undefined ? String(e.message) : String(e) }; } };
  const pinText = s => { const o = { sha: sha(s), len: s.length }; if (s.length < 700) o.text = s; return o; };
  const textRun = f => { try { return { ok: pinText(f()) }; } catch (e) { return { err: String(e.message) }; } };

  // ───────────────────────── coords ─────────────────────────
  const N = [-3, -1, 0, 1, 2, 3, 4, 5, 9, 10, 11, 99, 100, 2700];
  const coordCases = [];
  const addC = (fn, args) => coordCases.push({ fn, args: args.map(a => (a === undefined ? null : a)), expected: run(() => clean(coords[fn](...args))) });
  for (const fn of ['fromOneBased', 'fromGff', 'fromSam', 'fromInsdc', 'fromZeroBasedHalfOpen', 'fromZeroBasedInclusive', 'vcfRefToRange', 'samToRange', 'bamToRange', 'fromUi']) {
    for (let i = 0; i < 25; i++) addC(fn, fn === 'fromUi' ? [pick(N), pick(N), pick([0, 5, 10, 100, 2700]), chance(0.5)] : [pick(N), pick(N)]);
  }
  for (const fn of ['toOneBased', 'toGff', 'toInsdc', 'toZeroBasedHalfOpen', 'toZeroBasedInclusive']) for (let i = 0; i < 20; i++) addC(fn, [{ from: pick(N), to: pick(N) }]);
  for (let i = 0; i < 80; i++) addC('siteFromCaret', [pick(N), pick(N), pick([undefined, 0, 1, 5, 10, 2700]), chance(0.5)]);
  for (let i = 0; i < 40; i++) addC('siteToCaret', [pick(N), pick([0, 1, 5, 10, 2700]), chance(0.5)]);
  for (let i = 0; i < 12; i++) addC('siteToGff', [pick(N)]);
  for (const a of [undefined, '', '5', '0', '-1', '1.5', ' 7 ', '0x10', '0b11', '0o7', '1e2', 'abc', 'Infinity', '  ', '+3', '-0', '5 5', '.5e1', '1e', '0x', '12345678901']) addC('siteFromGff', [1, 2, a]);
  for (let i = 0; i < 12; i++) addC('insertionToVcf', [pick(N)]);
  for (let i = 0; i < 12; i++) addC('insertionFromVcf', [pick(N), pick(['left', 'right', 'x'])]);
  for (let i = 0; i < 40; i++) addC('splitAtOrigin', [{ from: pick(N), to: pick(N) }, pick([0, 10, 100, 2700]), pick([1, -1, 0])]);
  for (let i = 0; i < 60; i++) {
    const n = pick([0, 5, 10, 100]);
    const piece = () => ({ from: pick(N), to: pick(N) });
    const pcs = pick([[piece(), piece()], [{ from: 3, to: n }, { from: 0, to: 4 }], [{ from: 0, to: 4 }, { from: 3, to: n }], [piece()], [], [piece(), piece(), piece()], [{ from: 0, to: 4 }, { from: 0, to: 2 }]]);
    addC('joinAtOrigin', [pcs, n]);
  }
  for (let i = 0; i < 80; i++) addC('normalize', [{ from: pick(N), to: pick(N) }, pick([1, 5, 10, 100]), chance(0.5)]);
  for (let i = 0; i < 40; i++) addC('length', [{ from: pick(N), to: pick(N) }, pick([0, 10, 100])]);
  for (let i = 0; i < 40; i++) addC('toUiText', [{ from: pick(N), to: pick(N) }, pick([0, 10, 100])]);
  write('tests/fixtures/parity-formats-core-coords.json', coordCases);

  // ───────────────────────── location ─────────────────────────
  const num = n => int(1, Math.max(2, n + (chance(0.05) ? 5 : 0)));
  const randPos = n => { const a = num(n); return (chance(0.1) ? '<' : '') + (chance(0.08) ? '(' + a + '.' + (a + int(0, 4)) + ')' : String(a)); };
  const randRange = n => {
    const k = rnd();
    const a = num(n), b = num(n), lo = Math.min(a, b), hi = Math.max(a, b);
    if (k < 0.1) return String(a);
    if (k < 0.15) return a + '^' + (chance(0.8) ? a + 1 : b);
    if (k < 0.2) return a + '.' + (a + int(0, 3));
    if (k < 0.25) return pick(['<', '']) + lo + '..' + pick(['>', '']) + hi;
    if (k < 0.3) return '(' + lo + '.' + (lo + int(0, 3)) + ')..' + hi;
    if (k < 0.35) return lo + '..(' + hi + '.' + (hi + int(0, 3)) + ')';
    if (k < 0.4) return b + '..' + a;                       // maybe backwards
    if (k < 0.43) return 'AB' + int(100, 999) + '.1:' + lo + '..' + hi;
    return lo + '..' + hi;
  };
  const randLoc = (n, depth = 0) => {
    const k = rnd();
    if (depth > 3 || k < 0.45) return randRange(n);
    if (k < 0.65) return 'complement(' + randLoc(n, depth + 1) + ')';
    if (k < 0.9) return pick(['join', 'order']) + '(' + Array.from({ length: int(1, 4) }, () => randLoc(n, depth + 1)).join(pick([',', ',', ', ', ',\n'])) + ')';
    if (k < 0.93) return 'gap(' + int(1, 100) + ')';
    return pick(['join(', 'complement(', '..', '1..', '1..2)', '', ' ', '1..2,3..4', 'x', 'join()', '1.', '1..2 3', '99999999999999..1', '(1.2', '(3.2)..5', 'complement(complement(1..3))', 'order(1..2,join(3..4))']);
  };
  const corrupt = s => {
    if (!s.length || !chance(0.25)) return s;
    const i = int(0, s.length - 1);
    return pick([s.slice(0, i), s.slice(0, i) + s.slice(i + 1), s.slice(0, i) + pick(['(', ')', ',', '.', '<', '>', '^', 'x', '1', ' ', 'é']) + s.slice(i)]);
  };
  const locCases = [];
  const LOC_FIXED = ['1..10', 'complement(1..10)', 'join(1..5,8..10)', 'complement(join(1..5,8..10))', 'join(1..5,complement(8..10))', 'order(1..5,8..10)', 'join(1..5,order(8..10))', '5^6', '10^1', '<1..>20', '(1.5)..20', '1..(5.9)', '5.9',
    'join(1..5,AB123.1:1..5)', 'gap(10)', 'gap(unk10)', '1..2', '1', '', 'join(', 'complement(join(complement(1..2),3..4))', '3..1', '0..5', '1..0', 'join(1..2,gap(3),4..5)', 'AB1:3..4', 'join(10..5,1..2)', '1000000000000..2', '< 1 .. > 5', 'complement(5^6)', '(1.2)^5', '2^4', '7..3'];
  const nPool = [undefined, undefined, 0, 1, 10, 50, 100, 2700];
  const addLoc = (text, n, circular) => locCases.push({ text, n: n === undefined ? null : n, circular, expected: clean(loc.parseInsdc(text, { n, circular })) });
  for (const t of LOC_FIXED) for (const n of [undefined, 10, 100]) for (const c of [false, true]) addLoc(t, n, c);
  for (let i = 0; i < 500; i++) { const n = pick(nPool); addLoc(corrupt(randLoc(n === undefined ? 60 : n || 5)), n, chance(0.4)); }
  // deep nesting, many parts, huge text: pinned by hash, rebuilt in the Rust test from `kind`
  const bigText = kind => ({
    deep20: () => 'join('.repeat(20) + '1..2' + ')'.repeat(20),
    deep16: () => 'join('.repeat(16) + '1..2' + ')'.repeat(16),
    parts10050: () => 'join(' + Array.from({ length: 10050 }, (_, i) => (i + 1) + '..' + (i + 1)).join(',') + ')',
    longdigits: () => '1..' + '9'.repeat(1024) + ' '.repeat(300 * 1024),
    as: () => 'A'.repeat(300 * 1024)
  })[kind]();
  const bigs = [['deep20', 10, false], ['deep16', 10, false], ['parts10050', 20000, false], ['longdigits', 10, false], ['as', 10, false]];
  addLoc('1..\u00e9\u00e9', 10, false);
  addLoc('\u00e91..3', 10, false);
  addLoc('join(1..2,\u{1F600}x:1..2)', 10, true);
  write('tests/fixtures/parity-formats-core-location-parse.json', locCases);
  write('tests/fixtures/parity-formats-core-location-big.json', bigs.map(([kind, n, circular]) => ({ kind, n, circular, expected: pin(loc.parseInsdc(bigText(kind), { n, circular }), false) })));

  // parts for the transformations
  const randPart = (n, circular) => {
    const k = rnd();
    let from = int(0, n), to = int(0, n);
    if (!circular && from > to) [from, to] = [to, from];
    if (k < 0.1) to = from;
    const p = { from, to, strand: pick([1, -1, 0, 1, -1]) };
    if (from === to && chance(0.9)) p.site = true;
    if (chance(0.2)) p.openFrom = true;
    if (chance(0.2)) p.openTo = true;
    if (chance(0.15)) p.fromMax = from + int(-1, 4);
    if (chance(0.15)) p.toMin = to - int(-1, 4);
    if (chance(0.05)) p.pick = true;
    return p;
  };
  const fmtCases = [], valCases = [], tfCases = [];
  for (let i = 0; i < 400; i++) {
    const n = pick([0, 1, 2, 10, 50, 300]), circular = chance(0.5);
    const locations = Array.from({ length: int(0, 4) }, () => randPart(n, circular));
    const f = { locations };
    if (chance(0.3)) f.locOp = pick(['order', 'join', 'x']);
    if (chance(0.1)) f.remote = pick(['join(1..2,X:3..4)', '', 'gap(5)']);
    const warnings = [];
    const text = loc.formatInsdc(f, n, { circular, warnings });
    fmtCases.push({ f, n, circular, expected: { text, warnings } });
    const fv = { locations, remote: f.remote, strand: pick([undefined, 0, 1, -1]) };
    valCases.push({ locations, remote: !!f.remote, strand: fv.strand === undefined ? null : fv.strand, n, circular, expected: loc.validate(fv, n, circular) });
    // transformations
    const p = randPart(n, false), total = n + int(0, 20), d = int(-5, 5);
    const lo = p.from + int(0, 3), hi = Math.max(lo, p.to - int(0, 3));
    tfCases.push({ p, total, d, lo, hi, newFrom: int(0, 10), n,
      flip: loc.flipPart(p, total), shift: loc.shiftPart(p, d), cut: loc.cutPart(p, lo, hi, int(0, 0) + 3), isSite: loc.isSite(p) });
  }
  // fix cut's newFrom to be the value used (3)
  for (const t of tfCases) t.newFrom = 3;
  // physicalParts with parts over the origin
  const physCases = [];
  for (let i = 0; i < 200; i++) {
    const n = pick([5, 10, 100]);
    const ls = Array.from({ length: int(0, 3) }, () => { const p = randPart(n, true); return p; });
    physCases.push({ locations: ls, n, expected: clean(loc.physicalParts(ls, n)) });
  }
  write('tests/fixtures/parity-formats-core-location-format.json', fmtCases);
  write('tests/fixtures/parity-formats-core-location-validate.json', valCases);
  write('tests/fixtures/parity-formats-core-location-transform.json', { tf: tfCases, phys: physCases, limits: loc.LIMITS });

  // ───────────────────────── so ─────────────────────────
  const soCases = [];
  const names = so.ROWS.flatMap(r => r).concat(['', 'x', 'region', 'SO:0000001', 'gene ', 'GENE', 'transcript', 'primary_transcript', 'toString', 'constructor']);
  for (const nm of names) soCases.push({ text: nm, termForKey: so.termForKey(nm), accessionForKey: so.accessionForKey(nm), keyForTerm: so.keyForTerm(nm), isMapped: so.isMapped(nm) });
  write('tests/fixtures/parity-formats-core-so.json', { rows: so.ROWS, status: so.STATUS, cases: soCases });

  // ───────────────────────── docid ─────────────────────────
  const U = () => { const h = () => Math.floor(rnd() * 16).toString(16); const g = n => Array.from({ length: n }, h).join(''); return g(8) + '-' + g(4) + '-7' + g(3) + '-' + pick(['8', '9', 'a', 'b']) + g(3) + '-' + g(12); };
  const idPool = () => pick([U(), U().toUpperCase(), ' ' + U() + ' ', 'not-an-id', '', U().replace('-7', '-9'), U().slice(1)]);
  const docidCases = [];
  for (let i = 0; i < 120; i++) {
    const q = {};
    if (chance(0.6)) q.clonebio_id = pick([[idPool()], [idPool(), idPool()], []]);
    if (chance(0.4)) q.clonebio_parent = pick([[idPool()], [], [idPool(), 'x']]);
    if (chance(0.3)) q.note = ['hello'];
    const meta = pick([{}, { source: { qualifiers: q } }, { source: { qualifiers: q, qOrder: [['note', 0, 0]], location: '1..5' } }, { source: {} }, { history: [{ at: 'a', label: 'b' }] }]);
    const doc = { name: 'd', molecule: 'DNA', seq: 'ACGT', circular: false, features: [], primers: [], meta };
    const o = pick([{}, { id: U() }, { id: U(), parent: U() }, { parent: U() }, { history: [{ at: 't', label: 'x' }] }, { id: '', parent: '' }, { id: U(), history: [] }]);
    const sa = [idPool(), idPool()], sb = [pick([null, 'A', 'a', '']), pick([null, 'a', 'b'])];
    docidCases.push({ doc, opts: o, sameArgs: [sa, sb, ['A', 'a']], read: clean(docid.read(doc)), stamp: clean(docid.stamp(doc, o)), stampRead: clean(docid.read(docid.stamp(doc, o))), same: [docid.same(sa[0], sa[1]), docid.same(sb[0], sb[1]), docid.same('A', 'a')], carried: ['gbk', 'gp', 'embl', 'ddbj', 'gff3', 'fa', 'txt', 'x'].map(docid.carriedBy) });
  }
  write('tests/fixtures/parity-formats-core-docid.json', { consts: [docid.ID_KEY, docid.PARENT_KEY], cases: docidCases });

  // ───────────────────────── formats: random documents ─────────────────────────
  const TYPES = ['CDS', 'gene', 'promoter', 'terminator', 'rep_origin', 'primer_bind', 'misc_feature', 'regulatory', 'protein_bind', 'RBS', 'polyA_signal', 'sig_peptide', 'misc_recomb', 'enhancer', 'mRNA', 'tag', 'exon', 'tRNA', 'rRNA', "5'UTR", 'my feature', 'a_very_long_feature_type', 'x', 'variation', 'source', 'oriT', 'ncRNA'];
  const WORDS = ['alpha', 'beta', 'gamma', 'delta', 'lacZ', 'AmpR', 'ori', 'T7', 'a', 'é', '日本', '"quoted"', 'say "hi"', '/slash', '/label=x', 'x=y', 'tab\there', 'semi;colon', 'comma,comma', '100%', 'a b c d e f g h i j k l m n o p q r s t u v w x y z', ''];
  const longText = () => Array.from({ length: int(1, 40) }, () => pick(WORDS.filter(w => w && !w.includes('\t')))).join(' ');
  const randQualVal = () => {
    const k = rnd();
    if (k < 0.5) return pick(WORDS);
    if (k < 0.65) return longText();
    if (k < 0.7) return 'M' + 'ACDEFGHIKLMNPQRSTVWY'.repeat(int(1, 12));
    if (k < 0.75) return 'line1\nline2';
    if (k < 0.78) return pick(['5', '1', '2', '11', '1..5', '(1..5)', 'a1', "1,2", 'x'.repeat(51), 'x'.repeat(50), '12345']);
    if (k < 0.8) return 'p'.repeat(int(55, 130));
    if (k < 0.82) return ' '.repeat(int(1, 3)) + 'x';
    return pick(['', ' ', 'note', 'ATGC', 'x'.repeat(57), 'x'.repeat(58), 'x'.repeat(59), 'ab cd'.repeat(14)]);
  };
  const QKEYS = ['label', 'gene', 'product', 'note', 'translation', 'codon_start', 'db_xref', 'locus_tag', 'protein_id', 'standard_name', 'transl_table', 'direction', 'citation', 'estimated_length', 'ApEinfo_fwdcolor', 'ApEinfo_revcolor', 'foo_fwdcolor', 'x_REVCOLOUR', 'clonebio_direction', 'clonebio_type', 'bad key', 'é', '', 'a/b', "it's", '1', '2', 'Note', 'rpt_type', 'transl_except'];
  const randQuals = () => {
    const q = {};
    for (let i = int(0, 5); i > 0; i--) { const k = pick(QKEYS); q[k] = (q[k] || []).concat(Array.from({ length: int(1, 2) }, () => (k === 'codon_start' ? pick(['1', '2', '3', 'x', '0', ' 2', '-1']) : k === 'ApEinfo_fwdcolor' || k === 'ApEinfo_revcolor' || k === 'foo_fwdcolor' ? pick(['#ff0000', '#00ff00', 'red']) : randQualVal()))); }
    return q;
  };
  const randSeqText = (len, mol) => {
    if (mol === 'protein') return Array.from({ length: len }, () => pick('ACDEFGHIKLMNPQRSTVWY*X'.split(''))).join('');
    return Array.from({ length: len }, () => (chance(0.03) ? pick('RYSWKMBDHVN'.split('')) : 'ACGT'[int(0, 3)])).join('');
  };
  const randFeature = (n, circular) => {
    const type = pick(TYPES);
    const locText = n > 0 ? randLoc(n) : '1..1';
    let r = loc.parseInsdc(chance(0.8) ? locText : randRange(Math.max(1, n)), { n, circular });
    let locations = r.parts;
    if (!locations.length) locations = n > 0 ? [{ from: 0, to: Math.min(n, 3), strand: 1 }] : [];
    const q = randQuals();
    const strand = chance(0.1) ? 0 : (locations[0] ? locations[0].strand : 1);
    if (strand === 0) locations = locations.map(p => Object.assign({}, p, { strand: 0 }));
    const f = { type, name: pick(['', type, 'nm', 'long name here', 'é', 'x'.repeat(100), 'lac promoter']), strand, locations, qualifiers: q, color: chance(0.5) ? pick(['#a9d6f5', '#112233', '', null, '#dde1e8']) : null };
    if (chance(0.5)) {
      const order = [];
      for (const k of Object.keys(q)) q[k].forEach((v, i) => order.push([k, i, pick([0, 1, 2, 0, 3])]));
      if (chance(0.3)) order.reverse();
      if (chance(0.2)) order.push(['nothere', 0, 0], [Object.keys(q)[0] || 'x', 9, 0]);
      f.qOrder = order;
    }
    if (chance(0.1)) f.nameSetByUser = true;
    if (r.locOp === 'order' || chance(0.05)) f.locOp = 'order';
    if (r.remote && chance(0.8)) f.remote = r.remote;
    if (chance(0.25)) { f.gff = {}; if (chance(0.5)) f.gff.source = pick(['src', 'Ensembl', 'a;b', 'é']); if (chance(0.4)) f.gff.score = pick(['5', '1e-3', '0.5']); if (chance(0.7)) f.gff.id = pick(['g1', 'g2', 'gene:1', 'x y', 'feature1']); if (chance(0.4)) f.gff.parent = pick(['g1', ['g1', 'g2'], 'zzz', 'feature2']); }
    return f;
  };
  const randMeta = (isProt) => {
    const m = {};
    if (chance(0.7)) m.definition = pick(['', '.', longText(), 'Plasmid', 'x'.repeat(130), 'two\nlines', 'a b ' + 'z'.repeat(70)]);
    if (chance(0.5)) m.accession = pick(['', '.', 'U12345', 'AB1; AB2', 'U12345;', 'U1;;', 'x y z ']);
    if (chance(0.4)) m.version = pick(['U12345.1', 'U1', 'U1.12', 'x.y', '.5', '']);
    if (chance(0.4)) m.keywords = pick(['', '.', longText(), 'kw1; kw2']);
    if (chance(0.3)) m.dblink = pick([[], ['BioProject: PRJNA1'], ['BioProject: PRJNA1', 'Assembly: X'], ['nocolon'], ['a: b', ': x', 'k:v']]);
    if (chance(0.3)) m.comment = pick(['', 'one', 'one\ntwo\n\nthree', 'a\r\nb', 'x'.repeat(200), '  lead']);
    if (chance(0.4)) m.organism = pick([{ source: 'E. coli', name: 'Escherichia coli', lineage: 'Bacteria; Proteobacteria; ' + longText() }, { name: 'Homo sapiens' }, { source: 'x' }, { name: '', source: '' }, { name: 'N', lineage: '' }]);
    if (chance(0.3)) m.references = Array.from({ length: int(0, 3) }, () => {
      const r = { n: pick([1, 2, null, 0]) };
      if (chance(0.7)) r.range = pick(['1-100', '(bases 1 to 100)', 'x', '', '5 - 9']);
      for (const k of ['authors', 'consrtm', 'title', 'journal', 'medline', 'pubmed', 'remark']) if (chance(0.5)) r[k] = pick(['', 'A B; C D;', longText(), 'x', '12345']);
      if (chance(0.2)) r.other = [['TAG', longText()], ['X', 'y']];
      return r;
    });
    if (chance(0.3)) m.extra = { format: pick(['genbank', 'embl', 'x']), blocks: Array.from({ length: int(0, 3) }, () => ({ tag: pick(['CONTIG', 'DT', 'PR', 'XX', 'LONGTAG', 'DB']), lines: Array.from({ length: int(0, 3) }, () => pick(['', 'x', longText(), 'join(AB1:1..5)'])) })) };
    if (chance(0.5)) m.locus = { name: 'LN', moleculeType: pick([undefined, 'DNA', 'RNA', 'ss-RNA', 'genomic DNA', '']), topology: pick([undefined, 'circular', 'linear']), division: pick([undefined, 'BCT', 'SYN', 'ABC']), date: pick([undefined, '01-JAN-2020', '9-Feb-1999']), dataClass: pick([undefined, 'STD', 'CON']), sv: pick([undefined, '1', '3']) };
    if (m.locus) for (const k of Object.keys(m.locus)) if (m.locus[k] === undefined) delete m.locus[k];
    if (chance(0.5)) m.source = { qualifiers: pick([{}, { organism: ['E. coli'], mol_type: ['genomic DNA'] }, { clonebio_id: [U()], clonebio_parent: [U()] }, { clonebio_id: ['bad'] }, { note: ['a'], db_xref: ['taxon:1'] }]), qOrder: chance(0.3) ? [['organism', 0, 0]] : undefined, location: pick([undefined, '1..5', '2..9', 'complement(1..4)']), whole: pick([undefined, true]) };
    if (m.source) for (const k of Object.keys(m.source)) if (m.source[k] === undefined) delete m.source[k];
    if (m.source && chance(0.4)) m.sources = [m.source, { qualifiers: { note: ['second'] }, location: '3..4' }];
    if (chance(0.2)) m.unplaced = [{ type: pick(['gene', 'CDS', 'weird type']), location: pick(['join(1..5,AB1:3..4)', 'gap(5)', 'AB1:1..2']), qualifiers: randQuals(), qOrder: chance(0.5) ? [] : undefined }].map(u => { if (u.qOrder === undefined) delete u.qOrder; return u; });
    if (chance(0.2)) m.rna = true;
    if (chance(0.25)) { m.caseStyle = pick(['upper', 'lower', 'mixed', 'x']); if (chance(0.7)) m.caseRuns = [[1, 3], [5, 9], [7, 8], [20, 4000], [0, 0]].slice(0, int(0, 5)); }
    if (chance(0.25)) m.history = Array.from({ length: int(0, 4) }, () => ({ at: '2026-01-0' + int(1, 9) + 'T10:00:00Z', label: pick(['digest', 'two\nlines', 'a|b', 'x']) }));
    if (chance(0.15)) m.gffPragmas = pick([['##species http://x/1'], ['##a', '##a', '##b']]);
    if (chance(0.1)) m.guess = 'low';
    if (chance(0.1)) m.somethingElse = { a: 1 };
    return m;
  };
  const randDoc = () => {
    const molecule = chance(0.12) ? 'protein' : 'DNA';
    const n = pick([0, 1, 5, 12, 30, 59, 60, 61, 120, 181, 400]);
    const circular = molecule === 'DNA' && chance(0.5);
    const doc = { name: pick(['Untitled', 'pUC19', 'my plasmid', 'é-name', 'a'.repeat(300), '', 'x\ty', 'a/b c', '  lead', 'seq%1']), molecule, seq: randSeqText(n, molecule), circular, features: [], primers: [], meta: randMeta(molecule === 'protein') };
    const nf = n === 0 ? 0 : int(0, 6);
    for (let i = 0; i < nf; i++) doc.features.push(randFeature(n, circular));
    doc.features.forEach((f, i) => { f.id = i + 1; if (!f.color) f.color = F.colorForType(f.type); });
    return doc;
  };

  const WRITERS = [['gbk', 'writeGenBank'], ['ddbj', 'writeDdbj'], ['embl', 'writeEmbl'], ['gff3', 'writeGff3'], ['fa', 'writeFasta'], ['txt', 'writePlain']];
  const DATE = new Date(2026, 5, 9);
  const OPTS = { date: DATE };
  const writeAll = doc => {
    const res = {};
    const ids = [...WRITERS.map(w => w[0]), 'gp'];
    for (const id of ids) {
      try {
        const warnings = [];
        const text = F.writeAs(id, JSON.parse(JSON.stringify(doc)), { date: DATE, warnings });
        res[id] = { out: pinText(text), warnings: pin(warnings) };
        // read it back, as the program does
        const rp = (() => { try { const p = F.parse('x.' + ({ gbk: 'gb', gp: 'gp', ddbj: 'ddbj', embl: 'embl', gff3: 'gff3', fa: 'fa', txt: 'txt' })[id], Buffer.from(text, 'utf8')); return { ok: pin(p) }; } catch (e) { return { err: String(e.message) }; } })();
        res[id].reparse = rp;
      } catch (e) { res[id] = { err: String(e.message) }; }
    }
    return res;
  };
  const writerCases = [];
  for (let i = 0; i < 55; i++) { const doc = randDoc(); writerCases.push({ doc, expected: writeAll(doc) }); }
  write('tests/fixtures/parity-formats-core-writers.json', { date: [2026, 6, 9], cases: writerCases });

  // GFF3 with several records
  const multi = [];
  for (let i = 0; i < 30; i++) {
    const docs = Array.from({ length: int(1, 3) }, () => { const d = randDoc(); d.molecule = 'DNA'; d.seq = d.seq.replace(/[^ACGTRYSWKMBDHVN]/g, 'A'); if (chance(0.4)) d.name = 'dup'; return d; });
    if (chance(0.3)) docs.forEach(d => { d.name = 'same'; });
    const warnings = [];
    const exp = (() => { try { const t = F.writeGff3Records(JSON.parse(JSON.stringify(docs)), { warnings }); return { out: pinText(t), warnings: pin(warnings), reparse: (() => { try { return { ok: pin(F.parse('m.gff3', Buffer.from(t))) }; } catch (e) { return { err: e.message }; } })() }; } catch (e) { return { err: e.message }; } })();
    multi.push({ docs, expected: exp });
  }
  multi.push({ docs: [], expected: (() => { try { F.writeGff3Records([]); } catch (e) { return { err: e.message }; } })() });
  write('tests/fixtures/parity-formats-core-gff-multi.json', multi);

  // ───────────────────────── formats: parsing real and mangled files ─────────────────────────
  const SEQ_EXT = /\.(gb|gbk|gp|embl|fa|fasta|faa|gff3?|dna|ab1|txt|seq|prot)$/;
  const walk = d => fs.readdirSync(d, { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]);
  const files = walk(path.join(root, 'test')).filter(f => SEQ_EXT.test(f) && !f.includes('node_modules')).map(f => path.relative(root, f).split(path.sep).join('/')).sort();
  const parseRes = (name, buf, molecule) => { try { return { ok: pin(F.parse(name, buf, molecule ? { molecule } : undefined)) }; } catch (e) { return { err: String(e.message) }; } };
  const fileCases = files.map(rel => {
    const buf = fs.readFileSync(path.join(root, rel));
    const name = path.basename(rel);
    const text = buf.toString('utf8');
    const docs = (() => { try { return F.parse(name, buf).docs; } catch (e) { return []; } })();
    return { file: rel, parse: parseRes(name, buf), asDna: parseRes(name, buf, 'DNA'), asProtein: parseRes(name, buf, 'protein'), writes: docs.length === 1 ? writeAll(docs[0]) : null, size: text.length };
  });
  write('tests/fixtures/parity-formats-core-files.json', { date: [2026, 6, 9], cases: fileCases });

  const mutate = text => {
    const lines = text.split('\n');
    const k = rnd();
    if (k < 0.1) return text.slice(0, int(0, text.length));
    if (k < 0.2 && lines.length > 1) { lines.splice(int(0, lines.length - 1), 1); return lines.join('\n'); }
    if (k < 0.27) { const i = int(0, lines.length - 1); lines.splice(i, 0, lines[i]); return lines.join('\n'); }
    if (k < 0.35) return text.replace(/\n/g, '\r\n');
    if (k < 0.4) return text.replace(/\n/g, '\r');
    if (k < 0.45) return '﻿' + text;
    if (k < 0.55) { const i = int(0, text.length); return text.slice(0, i) + pick(['\n', ' ', '"', '/', '(', ')', ',', '..', '\t', 'é', '日', ' ', ' ', '<', '>', '5', 'N', '-', ';', '=', '%41', '%zz', '\\']) + text.slice(i); }
    if (k < 0.62) { if (!text.length) return text; const i = int(0, text.length - 1); return text.slice(0, i) + text.slice(i + 1); }
    if (k < 0.7) { const i = int(0, lines.length - 1); lines[i] = pick([lines[i].toUpperCase(), lines[i].toLowerCase(), '  ' + lines[i], lines[i].replace(/ +/g, ' '), lines[i] + '   ', lines[i].replace(/^ +/, '')]); return lines.join('\n'); }
    if (k < 0.8 && lines.length > 3) { const i = int(0, lines.length - 2); const t = lines[i]; lines[i] = lines[i + 1]; lines[i + 1] = t; return lines.join('\n'); }
    if (k < 0.9) { const i = int(0, lines.length - 1); lines[i] = lines[i].replace(/(\d+)/, m => String(Number(m) + int(-3, 40))); return lines.join('\n'); }
    return text + pick(['\n//', '\n>x\nACGT', '\nLOCUS       x 5 bp', '\n\n\n', '', '\n##FASTA\n>y\nAC']);
  };
  const exts = { genbank: 'gb', embl: 'embl', gff3: 'gff3', fasta: 'fa', text: 'txt' };
  const mutCases = [];
  const addMut = (name, text, molecule) => {
    const buf = Buffer.from(text, 'utf8');
    mutCases.push({ name, text, molecule: molecule || null, expected: parseRes(name, buf, molecule) });
  };
  const small = files.filter(f => !/\.(dna|ab1)$/.test(f)).map(f => ({ f, t: fs.readFileSync(path.join(root, f), 'utf8') })).filter(x => x.t.length > 0 && x.t.length < 2600);
  for (const { f, t } of small) { const nm = path.basename(f); for (let i = 0; i < 6; i++) { let m = t; for (let j = int(1, 3); j > 0; j--) m = mutate(m); addMut(nm, m, chance(0.15) ? pick(['DNA', 'protein']) : undefined); } }
  // mangled output of the writers: every format, random docs
  for (let i = 0; i < 60; i++) {
    const d = randDoc(); if (d.molecule === 'protein' && chance(0.5)) continue;
    const id = pick(['gbk', 'embl', 'gff3', 'fa', 'txt', 'ddbj']);
    let text; try { text = F.writeAs(id, d, { date: DATE }); } catch (e) { continue; }
    if (text.length > 3500) continue;
    let m = text; for (let j = int(1, 3); j > 0; j--) m = mutate(m);
    addMut({ gbk: 'r.gb', ddbj: 'r.gb', embl: 'r.embl', gff3: 'r.gff3', fa: 'r.fa', txt: 'r.txt' }[id], m);
  }
  // handwritten
  const HAND = [
    ['a.fa', '>x\nACGT\n'], ['a.fa', '>x circular\nACGTACGTACGTAC\n'], ['a.fa', '>NP_123 x\nMKV\n'], ['a.fa', '>NC_1\nAC\n'], ['a.fa', '>a\n;c\nACGT\n>b\nMKVL*\n>c\n'], ['a.fa', ' \n\n>x\nAC-GT.N\n'], ['a.fa', '>\nACGT'], ['a.fa', '>x\nacgtnACGT'], ['a.fa', '>x\nACGU\n'], ['a.fa', '>x\nACGU\nACGT'],
    ['a.txt', 'ACGT ACGT 1 2 3\nacgt'], ['a.txt', 'hello world'], ['a.txt', 'MKVLA'], ['a.txt', ''], ['a.txt', '12 34'], ['a', '12 34 ACGT'], ['a.SEQ', 'ACGTACGTACGTACGT'], ['b.Text', 'ACG'], ['a.b.c.txt', 'ACGTACGTACGTACGTAC'], ['x', 'nothing'], ['', '>x\nAC'], ['.fa', '>y\nAC'], ['a.', '>y\nAC'], ['a.fa', '>'],
    ['a.gb', 'LOCUS       x                 10 bp    DNA     linear   SYN 01-JAN-2020\nORIGIN\n        1 acgtacgtac\n//\n'],
    ['a.gb', 'LOCUS       x 10 bp\nORIGIN\n        1 acgtacgtac\n//'], ['a.gb', 'LOCUS x 10 aa\nORIGIN\n 1 mkvlmkvlmk\n//'], ['a.gb', 'LOCUS x\n//'], ['a.gb', 'LOCUS       x                 10 bp    DNA     circular   SYN 01-JAN-2020\nFEATURES             Location/Qualifiers\n     CDS             join(1..3,5..8)\n                     /note="hi\n                     there"\nORIGIN\n        1 acgtacgtac\n//\n//\nLOCUS       y   3 bp\nORIGIN\n 1 acg\n//'],
    ['a.embl', 'ID   x; SV 1; linear; genomic DNA; STD; SYN; 10 BP.\nSQ   Sequence 10 BP;\n     acgtacgtac                                                        10\n//\n'], ['a.embl', 'ID   x  standard; circular DNA; SYN; 10 BP.\nXX\n//\n'], ['a.embl', 'ID   x;\n//'],
    ['a.gff3', '##gff-version 3\n##sequence-region s 1 10\ns\t.\tgene\t1\t5\t.\t+\t.\tID=g1\n##FASTA\n>s\nACGTACGTAC\n'], ['a.gff3', '##gff-version 3\ns\t.\tgene\t1\t5\t.\t+\t.\tID=g1\n'], ['a.gff3', '##gff-version 3\n'],
    ['a.gff3', '##gff-version 3\ns\t.\tCDS\t1\t3\t.\t+\t0\tID=c;Parent=m\ns\t.\tCDS\t5\t8\t.\t+\t0\tID=c;Parent=m\ns\t.\tmRNA\t1\t9\t.\t+\t.\tID=m;Parent=g\ns\t.\tgene\t1\t10\t.\t+\t.\tID=g;Parent=m\n##FASTA\n>s\nACGTACGTAC\n'],
    ['a.gff3', '##gff-version 3\ns\t.\tgene\t0\t5\t.\t+\t.\tID=g1\ns\t.\tgene\t5\t99\t.\t+\t.\tID=g2\ns\t.\tgene\t3\t4\t.\t-\t.\tID=g3;clonebio_site=2\ns\t.\tCDS\t1\t3\t.\t-\t1\tID=c;Name=n%20x;Note=a%2Cb;color=#fff\ns\t.\tCDS\t6\t8\t.\t-\t0\tID=c\n##FASTA\n>s circular\nACGTACGTAC\n'],
    ['a.gff3', '##gff-version 3\n##sequence-region s 1 99\ns\t.\tgene\t1\t5\t.\t+\t.\tID=g1\ns\t.\tgene\t1\t5\t.\t+\t.\tID=g1\n##FASTA\n>s\nACGTACGTAC\ns\t.\tgene\t1\t5\t.\t+\t.\tID=g1\n>t\nAC\n'],
    ['a.gff3', '# clonebio_id=' + U() + '\n##gff-version 3\n##species x\ns_1\tsrc\tregion\t1\t4\t.\t+\t.\tID=s_1_region;Name=s%201;Is_circular=true;clonebio_id=' + U() + '\n##FASTA\n>s_1\nACGT\n'],
    ['a.gff3', '##gff-version\n3\n##FASTA\n>s\nAC'], ['a.gff3', '##gff-version 4'], ['a.gff3', '##gff-version 3\ns\t.\tgene\t1\t2\t.\t+\t.\tID=a;Parent=b\ns\t.\tgene\t1\t2\t.\t+\t.\tID=b;Parent=a\n##FASTA\n>s\nAC\n'],
  ];
  for (const [n, t] of HAND) addMut(n, t);
  write('tests/fixtures/parity-formats-core-mutated.json', mutCases);

  // ───────────────────────── legacy .dna and invalid UTF-8 ─────────────────────────
  const u32 = v => { const b = Buffer.alloc(4); b.writeUInt32BE(v); return b; };
  const packet = (type, content) => Buffer.concat([Buffer.from([type]), u32(content.length), content]);
  const hdr = () => packet(9, Buffer.from('SNAP\x00\x01\x00\x01\x0f\x00\x00\x00\x01'.padEnd(14, '\x00'), 'latin1'));
  const attr = (k, v) => ' ' + k + '="' + v + '"';
  const xmlEsc = s => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
  const dnaFeature = n => {
    const segs = Array.from({ length: int(0, 3) }, () => { const a = int(1, n + 2), b = a + int(-1, 8); return '<Segment' + attr('range', a + '-' + b) + (chance(0.15) ? attr('type', pick(['standard', 'gap', ''])) : '') + (chance(0.2) ? attr('color', '#ff0000') : '') + (chance(0.5) ? '/>' : '></Segment>'); });
    const qs = Array.from({ length: int(0, 3) }, () => {
      const vs = Array.from({ length: int(0, 2) }, () => '<V' + pick([attr('text', xmlEsc(pick(['hello', 'a &amp; b', 'x&#65;y', 'x&#x42;y', '&lt;tag&gt;', '<html><body><p>Hi&nbsp;there <b>bold</b></p><br/>more&amp;lt;</body></html>', '<p>note</p>', '<head><title>t</title></head><span>s</span>', '<div style="x">y</div>', '', 'é日本', '<headx>q</headx>y</head><p>z</p>']))), attr('int', String(int(0, 9))), attr('predef', 'p'), attr('other', 'o'), '']) + pick(['/>', '></V>']));
      return '<Q' + attr('name', pick(['note', 'label', 'gene', 'translation', 'x y', ''])) + '>' + vs.join('') + '</Q>';
    });
    const t = pick(['CDS', 'gene', 'source', 'promoter', 'misc_feature', '', 'primer_bind']);
    const a = '<Feature' + (t ? attr('type', t) : '') + (chance(0.7) ? attr('name', pick(['nm', 'lacZ', '', 'a&amp;b'])) : '') + (chance(0.8) ? attr('directionality', pick(['0', '1', '2', '3'])) : '');
    return chance(0.1) ? a + '/>' : a + '>' + segs.join('') + qs.join('') + '</Feature>';
  };
  const dnaPrimer = (seq, n) => {
    const p = int(0, seq.length - 20), L = 20, s = seq.slice(p, p + L);
    const sites = Array.from({ length: int(0, 3) }, () => { const a = chance(0.7) ? p : int(0, n - 1), strandBit = pick(['0', '1']); return '<BindingSite' + attr('location', a + '-' + (a + L - 1 + int(-1, 1))) + attr('boundStrand', strandBit) + (chance(0.6) ? attr('annealedBases', pick([s, s.slice(0, 5), 'x'.repeat(L)])) : '') + pick(['/>', '></BindingSite>']) + ''; });
    return '<Primer' + attr('name', pick(['p1', 'fwd', '', 'a&amp;b'])) + attr('sequence', pick([s, s.toLowerCase(), 'NNNN' + s])) + '>' + sites.join('') + '</Primer>';
  };
  const dnaCases = [];
  const addDna = (buf, nm) => { dnaCases.push({ name: nm || 'x.dna', b64: buf.toString('base64'), expected: parseRes(nm || 'x.dna', buf) }); };
  for (let i = 0; i < 70; i++) {
    const n = int(20, 200), seq = randSeqText(n, 'DNA');
    const parts = [hdr()];
    const prot = chance(0.15);
    if (prot) parts.push(packet(0x15, Buffer.from('\x00' + randSeqText(int(5, 40), 'protein'))));
    else parts.push(packet(0, Buffer.from(String.fromCharCode(chance(0.5) ? 1 : 0) + (chance(0.9) ? seq : seq.toLowerCase().replace(/a/g, ' 1 a')))));
    if (chance(0.8)) parts.push(packet(0x0a, Buffer.from('<?xml version="1.0"?><Features nextValidID="3">' + Array.from({ length: int(0, 4) }, () => dnaFeature(prot ? 30 : n)).join('') + '</Features>')));
    if (chance(0.5) && !prot) parts.push(packet(0x05, Buffer.from('<Primers>' + Array.from({ length: int(0, 3) }, () => dnaPrimer(seq, n)).join('') + '</Primers>')));
    if (chance(0.2)) parts.push(packet(pick([1, 2, 6, 0x0a]), Buffer.from(pick(['', 'x', '<Features><Feature type="gene"><Segment range="1-3"/></Feature></Features>']))));
    if (chance(0.1)) parts.push(packet(0, Buffer.from('\x00' + seq)));
    let buf = Buffer.concat(parts);
    addDna(buf);
    if (chance(0.5)) { const cut = int(0, buf.length - 1); addDna(buf.subarray(0, cut)); }
    if (chance(0.3)) { const b2 = Buffer.from(buf); b2[int(0, Math.min(40, b2.length - 1))] = int(0, 255); addDna(b2); }
  }
  // bad entities and edge packets
  const mk = (feat, seq) => Buffer.concat([hdr(), packet(0, Buffer.from('\x00' + (seq || 'ACGTACGTACGTACGTACGT'))), packet(0x0a, Buffer.from(feat))]);
  for (const f of ['<Feature type="gene" name="a&#1114112;b"><Segment range="1-3"/></Feature>', '<Feature type="gene" name="a&#99999999999999999999999;"><Segment range="1-3"/></Feature>', '<Feature type="gene"><Segment range="1-3"/>', '<Feature type="gene" name="x"/><Feature type="gene" name="y"><Segment range="2-4"/></Feature>', '<Features><Feature  type = "gene"   name = "sp" ><Segment range = "1-3" /></Feature></Features>', '<Feature type="CDS"><Segment range="1-3"/><Q name="n"/></Q><Q name="m"><V text="x"/></Q></Feature>', '<FeatureX type="gene"><Segment range="1-3"/></FeatureX>', '<Feature type="source"><Segment range="1-20"/><Q name="organism"><V text="E. coli"/></Q></Feature>']) addDna(mk(f));
  addDna(Buffer.concat([hdr(), packet(0, Buffer.alloc(0))]));
  addDna(Buffer.concat([hdr(), packet(0, Buffer.from('\x01'))]));
  addDna(Buffer.concat([hdr()]));
  addDna(Buffer.from([9, 0, 0, 0, 8, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, 1, 0]));
  addDna(Buffer.concat([hdr(), Buffer.from([0, 0, 0, 0, 255, 1])]));
  addDna(Buffer.concat([hdr(), packet(0x15, Buffer.from('\x00MKVL')), packet(0x0a, Buffer.from('<Feature type="source"><Segment range="1-2"/><Q name="n"><V text="v"/></Q></Feature><Feature type="gene" name="g"><Segment range="1-3"/></Feature>'))]));
  // invalid UTF-8 and a BOM inside text files
  for (const [nm, bytes] of [['a.gb', Buffer.concat([Buffer.from('LOCUS       x 5 bp\nDEFINITION  '), Buffer.from([0xff, 0xfe, 0xc3]), Buffer.from(' end\nORIGIN\n 1 acgta\n//\n')])], ['a.fa', Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), Buffer.from('>x\nAC\n')])], ['a.fa', Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf, 0xef, 0xbb, 0xbf]), Buffer.from('>x\nAC\n')])], ['a.txt', Buffer.from([0x41, 0xc3, 0x28, 0x43])], ['ABIF.ab1', Buffer.from('ABIFxxxx')], ['a', Buffer.alloc(0)], ['a.fa', Buffer.from([0xf0, 0x9f, 0x98, 0x80, 0x3e])]]) addDna(bytes, nm);
  write('tests/fixtures/parity-formats-core-binary.json', dnaCases);

  // detection windows: LOCUS / ID / gff-version beyond the windows
  const win = [];
  const gb = 'LOCUS       x                 10 bp    DNA     linear   SYN 01-JAN-2020\nORIGIN\n        1 acgtacgtac\n//\n';
  for (const pad of [0, 4990, 4995, 5000, 5001]) win.push(['a.gb', ' '.repeat(pad) + '\n' + gb]);
  for (const pad of [0, 2990, 3000]) win.push(['a.embl', '\n'.repeat(pad) + 'ID   x; SV 1; linear; genomic DNA; STD; SYN; 10 BP.\nSQ   Sequence 10 BP;\n     acgtacgtac    10\n//\n']);
  for (const pad of [0, 1980, 1990, 2000]) win.push(['a.gff3', ' '.repeat(pad) + '\n##gff-version 3\n##FASTA\n>s\nACGT\n']);
  win.push(['a.gb', '\r\rLOCUS       x   5 bp\rORIGIN\r 1 acgta\r//']);
  win.push(['a.gb', 'x LOCUS       x   5 bp\nORIGIN\n 1 acgta\n//']);
  win.push(['a.fa', '  >x\nACGT']);
  win.push(['a.fa', 'x\n>y\nACGT']);
  write('tests/fixtures/parity-formats-core-detect.json', win.map(([name, text]) => ({ name, text, expected: parseRes(name, Buffer.from(text, 'utf8')) })));

  // helper exports
  const misc = {
    guess: Array.from({ length: 120 }, () => { const letters = randSeqText(int(0, 30), pick(['DNA', 'protein'])).replace(/\*/g, chance(0.2) ? '*' : 'A'); const header = pick(['', 'x', 'NP_1 a', 'NC_2', 'XM_3', 'WP_9', 'np_1', ' NP_']); return { letters, header, expected: clean(F.guessMolecule(letters, header)) }; }),
    threePrime: Array.from({ length: 200 }, () => { const template = randSeqText(int(0, 40), 'DNA'), primer = pick([randSeqText(int(0, 30), 'DNA'), 'NNRYACGT', 'ACGTN']); const from = int(-5, 45), to = int(-5, 45), strand = pick([1, -1, 0]); return { primer, template, from, to, strand, expected: F.threePrimePairs(primer, template, from, to, strand) }; }),
    saveFormats: F.SAVE_FORMATS.map(f => ({ id: f.id, label: f.label, exts: f.exts, dnaOnly: !!f.dnaOnly, proteinOnly: !!f.proteinOnly })),
    saveFormatsFor: [{ molecule: 'DNA' }, { molecule: 'protein' }].map(d => ({ molecule: d.molecule, ids: F.saveFormatsFor(d).map(f => f.id) })),
    writeAsUnknown: (() => { try { F.writeAs('nope', { seq: '', molecule: 'DNA', features: [], meta: {} }); } catch (e) { return e.message; } })(),
    reparseBad: (() => { try { F.reparseAs('a.fa', Buffer.from('>x\nAC'), 'x'); } catch (e) { return e.message; } })(),
    typeColors: F.TYPE_COLORS,
    colorFor: ['CDS', 'nothing', '', 'gene'].map(t => [t, F.colorForType(t)]),
    makeDoc: [{}, { name: '', molecule: '', seq: 'AC', circular: 1, features: [{ type: 'CDS', name: '', strand: 0, locations: [], qualifiers: {}, color: '' }, { type: 'zzz', name: '', strand: 0, locations: [], qualifiers: {}, color: '#123456' }] }].map(p => ({ p, expected: clean(F.makeDoc(JSON.parse(JSON.stringify(p)))) })),
    parseLocation: ['1..5', 'complement(1..5)', 'AB:1..2', 'join(', ''].map(t => ({ t, expected: clean(F.parseLocation(t, { n: 10, circular: false })) })),
    needs: [{ meta: { guess: 'low' } }, { meta: {} }, {}].map(d => ({ d, expected: F.needsMoleculeAnswer(d) }))
  };
  write('tests/fixtures/parity-formats-core-misc.json', misc);
};
