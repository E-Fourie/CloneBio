// Rebuilds app/js/data/feature-library.js, the built-in library of common plasmid features.
//   node scripts/gen-features.js [--min 5] [--records 600]
// It is run by hand, once in a while, not by the app. Sources are public records at NCBI only:
//   1. a short list of features picked by name from public GenBank records (names and extents as those records give them);
//   2. features that recur across public cloning-vector records.
// A mined feature is kept only when the same sequence (either strand, a few base changes allowed) is annotated in at least --min
// different plasmids (default 5), so a one-off annotation never becomes a "common feature". Only the name, type and sequence are
// written: no file names, plasmid names or other details.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const formats = require('../app/js/core/formats.js');
const dna = require('../app/js/core/dna.js');
const F = require('../app/js/core/featuredetect.js');
const rc = dna.reverseComplement;

const arg = (name, fallback) => { const i = process.argv.indexOf('--' + name); return i >= 0 ? process.argv[i + 1] : fallback; };
const MIN_SUPPORT = Number(arg('min', 5)), MAX_RECORDS = Number(arg('records', 600));
const EUTILS = 'https://eutils.ncbi.nlm.nih.gov/entrez/eutils/';
const wait = ms => new Promise(r => setTimeout(r, ms));
const q = (f, k) => String((f.qualifiers[k] || [''])[0]);

// ── 1. picked by name from named records ──
const PICKS = [
  // accession, GenBank feature type, test, name shown, type, orientation ('rc' to turn it round)
  ['J01749', 'CDS', f => q(f, 'gene') === 'bla', 'AmpR (bla, beta-lactamase)', 'CDS'],
  ['J01749', 'CDS', f => q(f, 'gene') === 'tet', 'TetR (tet, tetracycline resistance)', 'CDS'],
  ['J01749', 'CDS', f => q(f, 'product') === 'ROP protein', 'rop', 'CDS'],
  ['X06403', 'rep_origin', f => /p15A origin/.test(q(f, 'note')), 'p15A ori', 'rep_origin'],
  ['X65304', 'regulatory', f => q(f, 'note') === 'T7 promoter', 'T7 promoter', 'promoter'],
  ['X65304', 'regulatory', f => q(f, 'note') === 'SP6 promoter', 'SP6 promoter', 'promoter', 'rc'],   // the record shows it on the other strand from the direction it transcribes
  ['X65304', 'misc_feature', f => q(f, 'note') === 'lac operator', 'lac operator', 'protein_bind'],
  ['X65304', 'primer_bind', f => /forward sequencing primer/.test(q(f, 'note')), 'M13 fwd primer site', 'primer_bind'],
  ['X65304', 'primer_bind', f => /reverse sequencing primer/.test(q(f, 'note')), 'M13 rev primer site', 'primer_bind'],
  ['U13852', 'regulatory', f => q(f, 'standard_name') === 'tac', 'tac promoter', 'promoter'],
  ['U13852', 'CDS', f => q(f, 'product') === 'glutathione S-transferase', 'GST', 'CDS'],
  ['U13852', 'CDS', f => q(f, 'gene') === 'lacIq', 'lacI (lacIq)', 'CDS'],
  ['J02400', 'rep_origin', f => /replication origin core region/.test(q(f, 'note')), 'SV40 ori (core)', 'rep_origin'],
  ['J02400', 'repeat_region', f => /72 bp tandem repeat enhancer sequence A/.test(q(f, 'note')), 'SV40 72 bp repeat', 'enhancer'],
  ['V01146', 'CDS', f => /gene 1, T7 RNA polymerase/.test(q(f, 'note')), 'T7 RNA polymerase', 'CDS'],
  ['V00296', 'CDS', f => /galactosidase/.test(q(f, 'note')), 'lacZ (beta-galactosidase)', 'CDS']
];

async function get(url) {
  const res = await fetch(url, { headers: { 'User-Agent': 'CloneBio-data-build' } });
  if (!res.ok) throw new Error('HTTP ' + res.status + ' for ' + url.slice(0, 90));
  return res.text();
}
const parseText = (name, text) => formats.parse(name, new Uint8Array(Buffer.from(text, 'utf8'))).docs;

async function picked() {
  const records = {}, out = [];
  for (const [acc, gbType, test, name, type, orient] of PICKS) {
    if (!records[acc]) { records[acc] = parseText(acc + '.gb', await get(EUTILS + 'efetch.fcgi?db=nuccore&id=' + acc + '&rettype=gb&retmode=text&tool=CloneBio'))[0]; await wait(400); }
    const doc = records[acc], hits = doc.features.filter(f => f.type === gbType && test(f));
    if (hits.length !== 1) throw new Error(name + ': expected one feature in ' + acc + ', found ' + hits.length);
    const f = hits[0];
    let seq = '';
    for (const l of f.locations) seq += l.from <= l.to ? doc.seq.slice(l.from, l.to) : doc.seq.slice(l.from) + doc.seq.slice(0, l.to);   // joined parts, one may run over the origin
    if ((f.strand < 0) !== (orient === 'rc')) seq = rc(seq);
    if (!/^[ACGT]+$/.test(seq) || seq.length < 17) throw new Error(name + ': unusable sequence');
    out.push({ name, type, seq, support: 0, curated: true });
  }
  return out;
}

// ── 2. public cloning-vector records ──
async function ncbiDocs() {
  const terms = [
    'cloning vector[Organism] AND 2000:15000[SLEN] AND srcdb_genbank[PROP]',
    'plasmid AND vector AND complete sequence AND 2000:15000[SLEN] AND synthetic construct[Organism]'
  ];
  const ids = [];
  for (const t of terms) {
    const x = await get(EUTILS + 'esearch.fcgi?db=nuccore&retmax=' + MAX_RECORDS + '&tool=CloneBio&term=' + encodeURIComponent(t));
    for (const m of x.matchAll(/<Id>(\d+)<\/Id>/g)) ids.push(m[1]);
    await wait(400);
  }
  const unique = [...new Set(ids)].slice(0, MAX_RECORDS * 2);
  const docs = [];
  for (let i = 0; i < unique.length; i += 40) {
    const batch = unique.slice(i, i + 40);
    try { docs.push(...parseText('batch.gb', await get(EUTILS + 'efetch.fcgi?db=nuccore&rettype=gb&retmode=text&tool=CloneBio&id=' + batch.join(',')))); }
    catch (e) { console.log('  batch skipped:', e.message); }
    await wait(400);
    process.stdout.write('\r  NCBI records: ' + docs.length + '   ');
  }
  console.log();
  return docs;
}

// ── counting ──
const GENERIC = /^(source|misc_feature|feature|unnamed|unknown|hypothetical|conflict|old_sequence|region|repeat|insert|cds|gene|promoter|terminator|primer|mcs|multiple cloning site|vector|backbone|plasmid)\b|^[\d\s.]+$|^[a-z]{1,2}\d{3,}/i;
const KEEP_TYPES = new Set(['CDS', 'promoter', 'terminator', 'rep_origin', 'regulatory', 'enhancer', 'polyA_signal', 'protein_bind', 'RBS', 'sig_peptide', 'misc_recomb', 'tag', 'misc_feature', 'repeat_region', 'LTR', 'mobile_element']);
const keyOf = s => (s < rc(s) ? s : rc(s));
const norm = n => n.replace(/\s+/g, ' ').trim();

// docs -> Map(key -> { seq, names, types, plasmids })
function count(docs, into, tag) {
  const seenPlasmid = new Set();
  let used = 0;
  for (const doc of docs) {
    if (!doc || doc.molecule === 'protein' || doc.seq.length < 500) continue;
    const id = crypto.createHash('sha1').update(keyOf(doc.seq.toUpperCase())).digest('hex');
    if (seenPlasmid.has(id)) continue;           // the same plasmid in two files counts once
    seenPlasmid.add(id); used++;
    const mine = new Set();
    for (const f of doc.features || []) {
      if (!KEEP_TYPES.has(f.type)) continue;
      const name = norm(f.name || '');
      if (!name || name.length > 40 || GENERIC.test(name)) continue;
      let seq = '';
      for (const l of f.locations) seq += l.from <= l.to ? doc.seq.slice(l.from, l.to) : doc.seq.slice(l.from) + doc.seq.slice(0, l.to);
      if (f.strand < 0) seq = rc(seq);
      seq = seq.toUpperCase();
      if (seq.length < 18 || seq.length > 6000 || !/^[ACGT]+$/.test(seq)) continue;
      const key = keyOf(seq);
      if (mine.has(key)) continue;
      mine.add(key);
      let e = into.get(key);
      if (!e) into.set(key, e = { seq, names: new Map(), types: new Map(), plasmids: 0 });
      e.plasmids++;
      e.names.set(name, (e.names.get(name) || 0) + 1);
      e.types.set(f.type, (e.types.get(f.type) || 0) + 1);
    }
  }
  console.log('  ' + tag + ': ' + used + ' distinct plasmids read');
  return used;
}

// fold sequences that differ by a few bases into the commonest one
function cluster(map) {
  const items = [...map.values()].sort((a, b) => b.plasmids - a.plasmids);
  const reps = [];
  for (const it of items) {
    let host = null;
    for (const r of reps) {
      if (r.seq.length !== it.seq.length) continue;
      const maxMis = Math.floor(it.seq.length * 0.03);
      if (F.approximate(r.seq, it.seq, maxMis).size || F.approximate(r.seq, rc(it.seq), maxMis).size) { host = r; break; }
    }
    if (host) {
      host.plasmids += it.plasmids;
      for (const [n, c] of it.names) host.names.set(n, (host.names.get(n) || 0) + c);
      for (const [t, c] of it.types) host.types.set(t, (host.types.get(t) || 0) + c);
    } else reps.push(it);
  }
  return reps;
}
const top = m => [...m.entries()].sort((a, b) => b[1] - a[1])[0];

(async () => {
  console.log('picked features (NCBI)…');
  const lib = await picked();
  const counts = new Map();
  console.log('public cloning-vector records (NCBI)…');
  count(await ncbiDocs(), counts, 'NCBI');
  const reps = cluster(counts);
  let added = 0;
  const have = s => lib.some(c => {
    const tol = Math.floor(s.length * 0.05);
    return (c.seq.length === s.length && (F.approximate(c.seq, s, tol).size || F.approximate(c.seq, rc(s), tol).size)) || c.seq.includes(s) || c.seq.includes(rc(s));
  });
  for (const r of reps) {
    const [name, votes] = top(r.names), [type] = top(r.types);
    if (r.plasmids < MIN_SUPPORT || votes / r.plasmids < 0.5) continue;          // too rare, or no agreed name
    if (have(r.seq)) continue;                                                     // already in the library
    const t = /promoter/i.test(name) ? 'promoter' : /terminator/i.test(name) ? 'terminator' : /\bori\b|origin/i.test(name) ? 'rep_origin' : type;
    lib.push({ name, type: t, seq: r.seq, support: r.plasmids });
    added++;
  }
  lib.sort((a, b) => (b.curated ? 1 : 0) - (a.curated ? 1 : 0) || b.support - a.support || a.name.localeCompare(b.name));
  const out = lib.map(({ name, type, seq, support }) => ({ name, type, seq, support }));
  const js = "// Common plasmid features: picked by name from public GenBank records at NCBI, plus features that recur across many plasmids\n// (see scripts/gen-features.js). Each has a name, a feature type, the sequence in the feature's own direction, and `support`, the\n// number of different plasmids it was seen in (0 for the ones picked by name).\n// Generated by scripts/gen-features.js. Do not edit.\n(function (root) {\n  const features = " + JSON.stringify(out) + ";\n  if (typeof module === 'object' && module.exports) module.exports = features;\n  else (root.CloneBioData = root.CloneBioData || {}).features = features;\n})(typeof self !== 'undefined' ? self : this);\n";
  fs.writeFileSync(path.join(__dirname, '../app/js/data/feature-library.js'), js);
  console.log(out.length + ' features written (' + PICKS.length + ' picked, ' + added + ' mined, at least ' + MIN_SUPPORT + ' plasmids each)');
  if (process.env.FEATURE_REVIEW) fs.writeFileSync(process.env.FEATURE_REVIEW, out.map(x => x.support + '\t' + x.type + '\t' + x.seq.length + '\t' + x.name).join('\n') + '\n');
})().catch(e => { console.error(e.message); process.exit(1); });
