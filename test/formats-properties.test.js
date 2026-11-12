// P3 (flat-file identity) and P4 (idempotence) over seeded random documents.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');
const L = require('../app/js/core/location.js');

function rng(seed) { let s = seed; return () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; }; }
const pick = (r, a) => a[Math.floor(r() * a.length)];
function value(r) {
  const bits = ['a', ' b', '/', '"', 'x'.repeat(1 + Math.floor(r() * 90)), '  ', 'word', '//', 'ORIGIN'];
  let v = 'v'; const n = Math.floor(r() * 8);
  for (let i = 0; i < n; i++) v += pick(r, bits);
  return v + 'z';
}
function feature(r, n, circ) {
  const k = 1 + Math.floor(r() * 3), cuts = new Set(); while (cuts.size < 2 * k) cuts.add(1 + Math.floor(r() * (n - 2)));
  const c = [...cuts].sort((a, b) => a - b);
  let parts = []; for (let i = 0; i < k; i++) parts.push({ from: c[2 * i], to: c[2 * i + 1] });
  if (circ && k > 1 && r() < 0.4) { const last = parts.pop(), first = parts.shift(); parts.push({ from: last.from, to: first.to }); }
  for (let i = parts.length - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [parts[i], parts[j]] = [parts[j], parts[i]]; }
  const strand = pick(r, [1, -1, 0]);
  parts.forEach(p => { p.strand = strand; });
  if (r() < 0.2) parts[0].openFrom = true;
  if (r() < 0.2) parts[parts.length - 1].openTo = true;
  if (r() < 0.2) parts.push({ from: 5 + Math.floor(r() * (n - 10)), to: 0, strand, site: true }), parts[parts.length - 1].to = parts[parts.length - 1].from;
  const q = { label: ['f'] };
  const keys = ['note', 'gene', 'product', 'db_xref', 'pseudo', 'rpt_type'];
  for (const key of keys) if (r() < 0.4) q[key] = key === 'pseudo' ? [''] : key === 'rpt_type' ? ['tandem'] : Array.from({ length: 1 + Math.floor(r() * 2) }, () => (key === 'db_xref' ? 'X:' + Math.floor(r() * 99) : value(r)));
  return { type: pick(r, ['misc_feature', 'CDS', 'gene', 'promoter']), name: 'f', strand, locations: parts, qualifiers: q };
}
function doc(r) {
  const n = 80 + Math.floor(r() * 150), circ = r() < 0.5;
  let seq = ''; for (let i = 0; i < n; i++) seq += 'ACGT'[Math.floor(r() * 4)];
  return F.makeDoc({ name: 'p' + Math.floor(r() * 1000), seq, circular: circ, meta: { definition: ('a record ' + value(r)).replace(/\s+/g, ' '), accession: 'A1' }, features: Array.from({ length: Math.floor(r() * 7) }, () => feature(r, n, circ)) });
}
const shape = d => ({ seq: d.seq, circular: d.circular, features: d.features.map(f => ({ type: f.type, strand: f.strand, locations: L.physicalParts(f.locations, d.seq.length), qualifiers: f.qualifiers })) });

for (const [name, write, read] of [['GenBank', F.writeGenBank, F.parseGenBank], ['DDBJ', F.writeDdbj, F.parseGenBank], ['EMBL', F.writeEmbl, F.parseEmbl]]) {
  test('P3 and P4: ' + name + ' read after write gives the same record, and writing again gives the same text', () => {
    const r = rng(41);
    for (let k = 0; k < 120; k++) {
      const d = doc(r), text = write(d), back = read(text);
      assert.strictEqual(back.length, 1);
      assert.deepStrictEqual(shape(back[0]), shape(d), 'record ' + k);
      assert.strictEqual(write(back[0]), text, 'idempotence, record ' + k);
    }
  });
}

test('P4: GFF3 write, read, write gives the same text', () => {
  const r = rng(43);
  for (let k = 0; k < 120; k++) {
    const d = doc(r), text = F.writeGff3(d);
    const back = F.parseGff3(text);
    assert.strictEqual(back.length, 1);
    assert.strictEqual(F.writeGff3(back[0]), text, 'record ' + k);
  }
});
