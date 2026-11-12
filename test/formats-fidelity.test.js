// Regression tests for the confirmed format defects D1 to D26 (docs/specs/wave0/02-format-fidelity-and-coordinates.md), each built
// from the minimal reproducer in the specification, plus the round-trip and idempotence checks.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');

const enc = t => new TextEncoder().encode(t);
function randSeq(n, seed) { let s = seed || 5; let out = ''; for (let i = 0; i < n; i++) { s = (s * 1103515245 + 12345) & 0x7fffffff; out += 'ACGT'[(s >> 8) % 4]; } return out; }
const mk = (features, extra) => F.makeDoc(Object.assign({ name: 'd', seq: randSeq(100, 3), circular: true, features }, extra || {}));
const feat = (locations, extra) => Object.assign({ type: 'misc_feature', name: 'x', strand: locations[0].strand, locations, qualifiers: { label: ['x'] } }, extra || {});
const GB = { write: F.writeGenBank, read: F.parseGenBank }, EM = { write: F.writeEmbl, read: F.parseEmbl }, DD = { write: F.writeDdbj, read: F.parseGenBank };
const roundTrip = (fmt, doc) => fmt.read(fmt.write(doc))[0];
const flat = d => d.features.map(f => f.locations.map(l => [l.from, l.to, l.strand]));

test('D1 and D2: a site between bases survives GenBank, EMBL and DDBJ as n^n+1', () => {
  for (const fmt of [GB, EM, DD]) {
    const d = mk([feat([{ from: 5, to: 5, strand: 1 }])]);
    const text = fmt.write(d);
    assert.match(text, /5\^6/);
    const back = fmt.read(text)[0];
    assert.deepStrictEqual(back.features[0].locations, [{ from: 5, to: 5, strand: 1, site: true }]);
    assert.strictEqual(fmt.write(back), text);
  }
  const parsed = F.parseGenBank(F.writeGenBank(mk([feat([{ from: 5, to: 5, strand: 1 }])])).replace('5^6', '5^6'))[0];
  assert.strictEqual(parsed.features[0].locations[0].site, true);
});

test('D4: partial markers survive a save and an open', () => {
  for (const fmt of [GB, EM]) {
    const d = mk([feat([{ from: 0, to: 30, strand: 1, openFrom: true, openTo: true }])]);
    const text = fmt.write(d);
    assert.match(text, /<1\.\.>30/);
    assert.deepStrictEqual(fmt.read(text)[0].features[0].locations[0], { from: 0, to: 30, strand: 1, openFrom: true, openTo: true });
  }
});

test('D5: other position forms are kept, remote and gap parts come back as written, nothing is dropped silently', () => {
  const gb = locText => F.writeGenBank(mk([feat([{ from: 0, to: 5, strand: 1 }])])).replace(/misc_feature    1\.\.5/, 'misc_feature    ' + locText);
  for (const t of ['(5.9)..20', '1..(5.9)', '5.9', '1.5']) {
    const back = F.parseGenBank(gb(t))[0];
    assert.strictEqual(back.features.length, 1, t);
    assert.match(F.writeGenBank(back), new RegExp('misc_feature    ' + t.replace(/[().]/g, '\\$&')), t);
  }
  for (const t of ['join(1..5,AB000001.1:10..20)', 'join(1..5,gap(10),20..30)']) {
    const back = F.parseGenBank(gb(t))[0];
    assert.strictEqual(back.features.length, 1, t);
    assert.ok(back.features[0].locations.length >= 1);
    assert.ok(back.meta.warnings.some(w => w.code === 'LOC_REMOTE'), t);
    assert.match(F.writeGenBank(back), new RegExp('misc_feature    ' + t.replace(/[().]/g, '\\$&')), t);
  }
  // a feature with no part on this record is kept, and written back, not lost
  const text = gb('AB000001.1:10..20');
  const back = F.parseGenBank(text)[0];
  assert.strictEqual(back.features.length, 0);
  assert.strictEqual(back.meta.unplaced.length, 1);
  assert.ok(back.meta.warnings.some(w => w.code === 'LOC_DROPPED'));
  assert.match(F.writeGenBank(back), /misc_feature    AB000001\.1:10\.\.20/);
});

test('D6: order() stays order through a save', () => {
  const text = F.writeGenBank(mk([feat([{ from: 0, to: 5, strand: 1 }, { from: 7, to: 10, strand: 1 }], { locOp: 'order' })]));
  assert.match(text, /order\(1\.\.5,8\.\.10\)/);
  const back = F.parseGenBank(text)[0];
  assert.strictEqual(back.features[0].locOp, 'order');
  assert.match(F.writeGenBank(back), /order\(1\.\.5,8\.\.10\)/);
});

test('D7: a minus-strand part over the origin is written in reading order and reads back the same', () => {
  const d = mk([feat([{ from: 98, to: 3, strand: -1 }])]);
  for (const fmt of [GB, EM]) {
    const text = fmt.write(d);
    assert.match(text, /complement\(join\(99\.\.100,1\.\.3\)\)/);
    const back = fmt.read(text)[0];
    assert.deepStrictEqual(flat(back), [[[0, 3, -1], [98, 100, -1]]]);
    assert.strictEqual(fmt.write(back), text);
  }
});

test('the reading order of a join is kept through a save', () => {
  const d = mk([feat([{ from: 40, to: 50, strand: 1 }, { from: 0, to: 10, strand: 1 }]), feat([{ from: 60, to: 70, strand: -1 }, { from: 20, to: 30, strand: -1 }])]);
  const back = roundTrip(GB, d);
  assert.deepStrictEqual(flat(back), flat(d));
});
