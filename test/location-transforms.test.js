// Edit, copy, assembly and PCR product clipping keep feature locations meaning what they meant (D3, D8, D26 and properties P5 to P8).
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');
const L = require('../app/js/core/location.js');
const edit = require('../app/js/core/edit.js');
const clip = require('../app/js/core/clip.js');
const A = require('../app/js/core/assembly.js');
const pcr = require('../app/js/core/pcr.js');
const dna = require('../app/js/core/dna.js');

function rng(seed) { let s = seed; return () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; }; }
const randSeq = (r, n) => { let o = ''; for (let i = 0; i < n; i++) o += 'ACGT'[Math.floor(r() * 4)]; return o; };
const mkDoc = (seq, circular, features) => F.makeDoc({ name: 'd', seq, circular, features });
const part = (from, to, strand, extra) => Object.assign({ from, to, strand }, extra || {});
const plain = ls => ls.map(l => [l.from, l.to, l.strand]);

// A random feature: 1 to 3 disjoint parts in a random reading order, sometimes over the origin, sometimes a site or partial.
function randFeature(r, n, circular) {
  const k = 1 + Math.floor(r() * 3);
  const cuts = new Set(); while (cuts.size < 2 * k) cuts.add(Math.floor(r() * (n + 1)));
  const c = [...cuts].sort((a, b) => a - b);
  let parts = [];
  for (let i = 0; i < k; i++) parts.push({ from: c[2 * i], to: c[2 * i + 1] });
  // join the last and first part over the origin on a circular record
  if (circular && k > 1 && r() < 0.4) { const last = parts.pop(), first = parts.shift(); parts.push({ from: last.from, to: first.to }); }
  parts = parts.map(p => (p.to === p.from ? { from: p.from, to: p.to + (p.to < n ? 1 : 0) } : p)).filter(p => p.from !== p.to || p.to > 0);
  if (!parts.length) parts = [{ from: 0, to: Math.min(n, 5) }];
  for (let i = parts.length - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [parts[i], parts[j]] = [parts[j], parts[i]]; }
  const strand = [1, -1, 0][Math.floor(r() * 3)];
  parts.forEach(p => { p.strand = strand; });
  if (r() < 0.2) parts[0].openFrom = true;
  if (r() < 0.2) parts[parts.length - 1].openTo = true;
  if (r() < 0.15 && parts[0].from < parts[0].to - 3) parts[0].fromMax = parts[0].from + 2;
  if (r() < 0.25) { const b = 1 + Math.floor(r() * (n - 1)); parts.push({ from: b, to: b, strand, site: true }); }
  return { type: 'misc_feature', name: 'f', strand, locations: parts, qualifiers: { label: ['f'] } };
}
function randDoc(r, circular) {
  const n = 40 + Math.floor(r() * 60);
  return mkDoc(randSeq(r, n), circular, Array.from({ length: Math.floor(r() * 5) }, () => randFeature(r, n, circular)));
}
const clean = ls => ls.map(l => JSON.parse(JSON.stringify(l)));

test('D3: a zero-length site survives every edit', () => {
  const d = mkDoc('A'.repeat(100), false, [{ type: 'misc_feature', name: 's', strand: 1, locations: [{ from: 5, to: 5, strand: 1 }], qualifiers: {} }]);
  const at = x => x.features[0].locations[0];
  assert.deepStrictEqual([at(edit.insert(d, 50, 'AA')).from, at(edit.insert(d, 50, 'AA')).to], [5, 5]);
  assert.strictEqual(at(edit.insert(d, 5, 'AA')).from, 5);      // typed exactly at the site goes after it
  assert.strictEqual(at(edit.insert(d, 2, 'AA')).from, 7);
  assert.strictEqual(at(edit.remove(d, 0, 3)).from, 2);
  assert.strictEqual(at(edit.remove(d, 3, 9)).from, 3);         // inside the removed bases: moves to where they were
  assert.strictEqual(at(edit.remove(d, 5, 9)).from, 5);
  assert.strictEqual(at(edit.insert(d, 50, 'AA')).site, true);
});

test('D8: a whole-record copy keeps parts in reading order and does not merge touching parts', () => {
  const cases = [
    [[part(89, 100, 1), part(0, 10, 1)], 100, true],                    // join(90..100,1..10)
    [[part(0, 3, -1), part(98, 100, -1)], 100, true],                   // complement(join(99..100,1..3))
    [[part(39, 50, 1), part(0, 10, 1)], 100, false],                    // join(40..50,1..10)
    [[part(0, 10, 1), part(10, 20, 1)], 100, false]                     // join(1..10,11..20) is not merged
  ];
  for (const [locations, n, circ] of cases) {
    const d = mkDoc(randSeq(rng(3), n), circ, [{ type: 'CDS', name: 'c', strand: locations[0].strand, locations, qualifiers: {} }]);
    assert.deepStrictEqual(plain(clip.extract(d, { from: 0, to: n }).features[0].locations), plain(locations));
    const frag = A.bluntFragment(d, 0, n);
    assert.deepStrictEqual(plain(A.buildDoc({ frags: [frag], seq: frag.top }).features[0].locations), plain(locations));
  }
});

test('D26: a PCR product says which parts of a feature it clipped, as partial ends and the same note as a copy', () => {
  const r = rng(5), t = randSeq(r, 600);
  const d = mkDoc(t, false, [
    { type: 'CDS', name: 'edge', strand: 1, locations: [part(80, 140, 1)], qualifiers: {} },
    { type: 'CDS', name: 'inside', strand: 1, locations: [part(200, 300, 1)], qualifiers: {} },
    { type: 'CDS', name: 'tail', strand: 1, locations: [part(380, 440, 1)], qualifiers: {} }
  ]);
  const prod = pcr.pcr(d, [{ name: 'F', seq: t.slice(100, 122) }, { name: 'R', seq: dna.reverseComplement(t.slice(400, 420)) }])[0];
  const pd = pcr.productDoc(d, prod);
  const by = n => pd.features.find(f => f.name === n);
  assert.strictEqual(by('edge').locations[0].openFrom, true);
  assert.strictEqual(by('edge').locations[0].openTo, undefined);
  assert.match(by('edge').qualifiers.note[0], /^partial/);
  assert.strictEqual(by('tail').locations[0].openTo, true);
  assert.strictEqual(by('inside').qualifiers.note, undefined);
  assert.strictEqual(by('inside').locations[0].openFrom, undefined);
});

test('P5 edit: locations stay valid, untouched features keep their order and length, sites survive, flags stay', () => {
  const r = rng(11);
  for (let k = 0; k < 300; k++) {
    const circ = r() < 0.5, d = randDoc(r, circ), n = d.seq.length;
    const from = Math.floor(r() * (n + 1)), to = Math.min(n, from + Math.floor(r() * 12)), text = randSeq(r, Math.floor(r() * 8));
    const e = edit.replaceRange(d, from, to, text), N = e.seq.length;
    d.features.forEach(f => {
      const sites = f.locations.filter(L.isSite).length;
      const g = e.features.find(x => x.name === f.name && x.id === f.id);
      if (!g) { assert.ok(f.locations.every(p => !L.isSite(p)), 'a feature with a site must survive'); return; }
      assert.deepStrictEqual(L.validate(g, N, circ), [], 'invalid after edit: ' + JSON.stringify([from, to, text.length, f.locations, g.locations]));
      assert.strictEqual(g.locations.filter(L.isSite).length, sites);
      const outside = f.locations.every(p => p.from <= p.to && (L.isSite(p) || p.to <= from || p.from >= to));
      if (outside) {
        assert.deepStrictEqual(g.locations.map(p => p.to - p.from), f.locations.map(p => p.to - p.from));
        assert.deepStrictEqual(g.locations.map(p => p.strand), f.locations.map(p => p.strand));
      }
      if (g.locations.length === f.locations.length) g.locations.forEach((p, i) => {
        const o = f.locations[i];
        if (o.from > o.to) return;
        assert.strictEqual(!!p.openFrom, !!o.openFrom); assert.strictEqual(!!p.openTo, !!o.openTo);
        if (p.to - p.from === o.to - o.from && !L.isSite(o)) assert.strictEqual(p.fromMax === undefined ? undefined : p.fromMax - p.from, o.fromMax === undefined ? undefined : o.fromMax - o.from);
        else assert.strictEqual(p.fromMax, undefined);
      });
    });
  }
});

test('P5 edit: a reading order over the origin stays in reading order when the edit cuts a wrapped part', () => {
  const d = mkDoc('A'.repeat(100), true, [
    { type: 'misc_feature', name: 'plus', strand: 1, locations: [part(90, 10, 1)], qualifiers: {} },
    { type: 'misc_feature', name: 'minus', strand: -1, locations: [part(90, 10, -1)], qualifiers: {} }
  ]);
  const e = edit.remove(d, 20, 30);
  assert.deepStrictEqual(plain(e.features[0].locations), [[90 - 10, 10, 1]]);
  const cut = edit.remove(d, 95, 100);                                    // the end of a wrapped part is shortened, it stays one part
  assert.deepStrictEqual(plain(cut.features[0].locations), [[90, 10, 1]]);
  const mid = edit.remove(d, 0, 5);
  assert.ok(mid.features.every(f => L.validate(f, 95, true).length === 0));
});

test('P6 copy: a copy of the whole record has the same locations, in the same order, forwards and reversed twice', () => {
  const r = rng(13);
  for (let k = 0; k < 200; k++) {
    const circ = r() < 0.5, d = randDoc(r, circ), n = d.seq.length;
    const c = clip.extract(d, { from: 0, to: n });
    assert.strictEqual(c.features.length, d.features.length);
    d.features.forEach((f, i) => assert.deepStrictEqual(c.features[i].locations, clean(L.physicalParts(f.locations, n)), JSON.stringify(f.locations)));
    const rev = clip.extract(d, { from: 0, to: n }, { reverse: true });
    const back = clip.extract({ seq: rev.text, circular: circ, features: rev.features, molecule: 'DNA' }, { from: 0, to: n }, { reverse: true });
    back.features.forEach((f, i) => assert.deepStrictEqual(f.locations, c.features[i].locations));
    assert.strictEqual(back.text, d.seq);
  }
});

test('P6 copy: a cut part becomes a partial end on the cut side', () => {
  const d = mkDoc('ACGT'.repeat(25), false, [{ type: 'CDS', name: 'c', strand: 1, locations: [part(10, 60, 1)], qualifiers: {} }]);
  const c = clip.extract(d, { from: 20, to: 40 });
  assert.deepStrictEqual(c.features[0].locations, [{ from: 0, to: 20, strand: 1, openFrom: true, openTo: true }]);
  const rev = clip.extract(d, { from: 20, to: 70 }, { reverse: true });
  assert.deepStrictEqual(rev.features[0].locations, [{ from: 10, to: 50, strand: -1, openTo: true }]);   // the start was cut; turned round it is the end
});

test('P7 assembly: the whole record as one fragment gives the same locations in the same order, and flipping twice is the identity', () => {
  const r = rng(17);
  for (let k = 0; k < 150; k++) {
    const circ = r() < 0.5, d = randDoc(r, circ), n = d.seq.length;
    const frag = A.bluntFragment(d, 0, n);
    const out = A.buildDoc({ frags: [frag], seq: frag.top });
    assert.strictEqual(out.features.length, d.features.length);
    d.features.forEach((f, i) => assert.deepStrictEqual(out.features[i].locations, clean(L.physicalParts(f.locations, n)), JSON.stringify(f.locations)));
    const twice = A.flip(A.flip(frag));
    const out2 = A.buildDoc({ frags: [twice], seq: twice.top });
    out2.features.forEach((f, i) => assert.deepStrictEqual(f.locations, out.features[i].locations));
  }
});

test('P8 PCR: every part of the product is whole, or clipped and marked as partial on the cut side', () => {
  const r = rng(19);
  for (let k = 0; k < 60; k++) {
    const n = 500, t = randSeq(r, n);
    const feats = Array.from({ length: 4 }, () => { const a = Math.floor(r() * 450), b = a + 10 + Math.floor(r() * 50); return { type: 'CDS', name: 'f' + a, strand: 1, locations: [part(a, Math.min(n, b), 1)], qualifiers: {} }; });
    const d = mkDoc(t, false, feats);
    const a = 80 + Math.floor(r() * 40), b = 380 + Math.floor(r() * 40);
    const prod = pcr.pcr(d, [{ name: 'F', seq: t.slice(a, a + 22) }, { name: 'R', seq: dna.reverseComplement(t.slice(b - 20, b)) }])[0];
    if (!prod) continue;
    const pd = pcr.productDoc(d, prod);
    for (const f of feats) {
      const o = f.locations[0], lo = Math.max(o.from, prod.from), hi = Math.min(o.to, prod.from + prod.templateSpan);
      const g = pd.features.find(x => x.name === f.name);
      if (hi <= lo) { assert.strictEqual(g, undefined); continue; }
      const p = g.locations[0];
      assert.deepStrictEqual([p.to - p.from, !!p.openFrom, !!p.openTo], [hi - lo, lo > o.from, hi < o.to]);
      assert.strictEqual(pd.seq.slice(p.from, p.to), t.slice(lo, hi));
      assert.strictEqual(!!g.qualifiers.note, lo > o.from || hi < o.to);
    }
  }
});

test('hints travel with a part that only moves and go from one that is resized', () => {
  const d = mkDoc('A'.repeat(100), false, [{ type: 'misc_feature', name: 'h', strand: 1, locations: [part(10, 30, 1, { fromMax: 12, toMin: 28 })], qualifiers: {} }]);
  assert.deepStrictEqual(edit.insert(d, 0, 'CC').features[0].locations[0], part(12, 32, 1, { fromMax: 14, toMin: 30 }));
  const grown = edit.insert(d, 20, 'CC').features[0].locations[0];
  assert.strictEqual(grown.fromMax, undefined); assert.strictEqual(grown.toMin, undefined);
  assert.deepStrictEqual(edit.insert(d, 80, 'CC').features[0].locations[0], part(10, 30, 1, { fromMax: 12, toMin: 28 }));
});

test('a remote location is given back as written until an edit moves a local part', () => {
  const d = mkDoc('A'.repeat(100), false, [{ type: 'misc_feature', name: 'r', strand: 1, locations: [part(0, 5, 1)], remote: 'join(1..5,AB000001.1:10..20)', qualifiers: {} }]);
  assert.strictEqual(edit.insert(d, 50, 'C').features[0].remote, 'join(1..5,AB000001.1:10..20)');
  assert.strictEqual(edit.insert(d, 0, 'C').features[0].remote, undefined);
});
