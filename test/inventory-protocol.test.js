// Inventory over the person's own files (L5) and protocol cards (L4), Wave 2 slice C.
const test = require('node:test');
const assert = require('node:assert');
const F = require('../app/js/core/formats.js');
const I = require('../app/js/core/inventory.js');
const P = require('../app/js/core/protocol.js');
const calc = require('../app/js/core/calc.js');

const feat = (type, name, from, to, q) => ({ id: 1, type, name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: q || {}, color: null });
const doc = (name, extra) => F.makeDoc(Object.assign({ name, seq: 'AAGAATTCCCCCCGGATCCAAAAGAATTCTTTT', circular: true, features: [
  feat('CDS', 'bla', 0, 9), feat('promoter', 'T7 promoter', 10, 20)], meta: { definition: 'Test plasmid for cloning', comment: 'made by hand', source: { qualifiers: { clonebio_location: ['Freezer 2, box 4, B3'], clonebio_id: ['0123456789abcdef0123456789abcdef'] }, location: '1..33', whole: true } } }, extra));

test('L5.1 an entry holds name, size, topology, feature counts and names, notes and the location kept in the file', () => {
  const e = I.entry(doc('pTest'), { rel: 'plasmids/pTest.gb' });
  assert.strictEqual(e.file, 'plasmids/pTest.gb'); assert.strictEqual(e.length, 33); assert.strictEqual(e.topology, 'circular'); assert.strictEqual(e.molecule, 'DNA');
  assert.deepStrictEqual(e.featureTypes, { CDS: 1, promoter: 1 }); assert.deepStrictEqual(e.featureNames, ['bla', 'T7 promoter']);
  assert.strictEqual(e.location, 'Freezer 2, box 4, B3'); assert.strictEqual(e.notes, 'Test plasmid for cloning | made by hand');
  const none = I.entry(F.makeDoc({ name: 'bare', seq: 'ACGT', circular: false, features: [] }), {}); assert.strictEqual(none.location, ''); assert.strictEqual(none.topology, 'linear'); assert.strictEqual(none.identifier, '');
  assert.strictEqual(I.entry(F.makeDoc({ name: 'p', seq: 'MKV', molecule: 'protein', features: [] }), {}).molecule, 'protein');
  assert.throws(() => I.entry(null), e2 => e2.code === 'NOT_A_DOCUMENT');
});
test('L5.1 the location survives a write and a read of the file (it stays in the file)', () => {
  const text = F.writeGenBank(doc('pTest')), back = F.parse('pTest.gb', new TextEncoder().encode(text)).docs[0];
  assert.strictEqual(I.entry(back, {}).location, 'Freezer 2, box 4, B3');
});
test('L5.2 filter by text, feature and location; empty query returns all; the input is not changed', () => {
  const list = [I.entry(doc('pTest')), I.entry(doc('pOther', { features: [feat('CDS', 'GFP', 0, 9)], meta: { definition: 'green' } })), I.entry(F.makeDoc({ name: 'bare', seq: 'ACGT', circular: false, features: [] }))];
  const copy = JSON.stringify(list);
  assert.strictEqual(I.filter(list, {}).length, 3); assert.strictEqual(I.filter(list, { text: '  PTEST ' }).length, 1); assert.strictEqual(I.filter(list, { text: 'green' }).length, 1, 'notes are searched');
  assert.strictEqual(I.filter(list, { text: 't7' }).length, 1, 'feature names are searched'); assert.strictEqual(I.filter(list, { feature: 'CDS' }).length, 2); assert.strictEqual(I.filter(list, { feature: 'gfp' }).length, 1);
  assert.strictEqual(I.filter(list, { location: 'box 4' }).length, 1); assert.strictEqual(I.filter(list, { text: 'zzz' }).length, 0); assert.strictEqual(JSON.stringify(list), copy);
});
test('L5.3 CSV quotes every field and neutralises formulas', () => {
  const e = I.entry(doc('=cmd|x', { meta: { definition: '@home, "quoted"' } }), { rel: 'a,b.gb' }), csv = I.toCsv([e]), lines = csv.trim().split('\n');
  assert.strictEqual(lines.length, 2); assert.ok(lines[0].startsWith('"file","name","length"')); assert.ok(lines[1].includes('"\'=cmd|x"')); assert.ok(lines[1].includes('"\'@home, ""quoted"""')); assert.ok(lines[1].startsWith('"a,b.gb"'));
  assert.ok(lines[1].includes('"CDS x1; promoter x1"'));
});

test('L4.2 amounts: 3,000 bp at 650 g/mol per bp, 1 pmol is 1,950 ng', () => {
  // 3000 x 650 = 1,950,000 g/mol; 1 pmol = 1e-12 mol x 1.95e6 g/mol = 1.95e-6 g = 1950 ng
  assert.ok(Math.abs(calc.dsDnaNg(1, 3000) - 1950) < 1e-9);
  const d = F.makeDoc({ name: 'big', seq: 'A'.repeat(3000), circular: true, features: [] });
  const r = P.render(P.CARDS.find(c => c.id === 'template'), P.context(d, { ng: 1950 }));
  assert.match(r.text, /1950 ng of big \(3000 bp\) is 1 pmol/); assert.match(r.text, /One picomole of this construct weighs 1950 ng/); assert.match(r.text, /6\.022e\+11 molecules/);
});
test('L4.2 the digest card lists the enzymes and the fragment sizes worked out from the live sequence', () => {
  const d = doc('pTest'), card = P.CARDS.find(c => c.id === 'digest'), r = P.render(card, P.context(d, { enzymes: 'EcoRI', ng: 500 }));
  // the sequence is circular with two EcoRI sites (GAATTC at 2 and 24): fragments 21 and 12 bp
  assert.match(r.text, /Expected fragments .*: 21, 12 bp/); assert.match(r.text, /Cut pTest \(33 bp\) with EcoRI/); assert.match(r.title, /Restriction digest of pTest/);
  const cut = P.context(F.makeDoc({ name: 'x', seq: 'ACGTACGTAC', circular: true, features: [] }), { enzymes: 'EcoRI', ng: 100 }); assert.match(cut.fragments, /do not cut/);
  assert.throws(() => P.context(d, { enzymes: 'NotAnEnzyme' }), e => e.code === 'UNKNOWN_ENZYME');
});
test('L4.2 the ligation card: vector pmol, insert pmol and ng by the ratio', () => {
  // vector 3000 bp, 195 ng = 0.1 pmol; insert 1000 bp at 3:1 -> 0.3 pmol x 650,000 g/mol = 195 ng
  const d = F.makeDoc({ name: 'vec', seq: 'A'.repeat(3000), circular: true, features: [] }), r = P.render(P.CARDS.find(c => c.id === 'ligation'), P.context(d, { vector_ng: 195, ratio: 3, insert_bp: 1000 }));
  assert.match(r.text, /195 ng of 3000 bp is 0\.1 pmol/); assert.match(r.text, /0\.3 pmol, which is 195 ng/);
});
test('L4.1 a field with no value refuses and names the field; nothing is defaulted', () => {
  const d = doc('pTest');
  assert.throws(() => P.render(P.CARDS.find(c => c.id === 'digest'), P.context(d, { enzymes: 'EcoRI' })), e => e.code === 'MISSING_FIELD' && e.field === 'ng' || e.field === 'pmol_from_ng');
  assert.throws(() => P.render(P.CARDS.find(c => c.id === 'ligation'), P.context(d, { vector_ng: 100 })), e => e.code === 'MISSING_FIELD');
  assert.throws(() => P.render(P.CARDS.find(c => c.id === 'template'), P.context(d, { ng: -5 })), e => e.code === 'MISSING_FIELD');
  assert.throws(() => P.context(F.makeDoc({ name: 'p', seq: 'MKV', molecule: 'protein', features: [] })), e => e.code === 'NOT_DNA'); assert.throws(() => P.context(F.makeDoc({ name: 'e', seq: '', features: [] })), e => e.code === 'NO_SEQUENCE');
});
test('L4.3 every card carries the reminder, is VERIFIED against its recorded source, and declares its inputs; units are in the text', () => {
  for (const c of P.CARDS) { assert.strictEqual(c.status, 'VERIFIED'); assert.ok(P.SOURCES[c.id]); assert.ok(c.steps.includes(P.REMINDER)); assert.match(P.REMINDER, /enzyme or kit sheet/); for (const i of c.inputs) assert.ok(i.key && i.label && (i.type === 'text' || i.unit)); }
  for (const c of P.CARDS) for (const k of [...c.steps.join(' ').matchAll(/\{([a-z_]+)\}/g)].map(m => m[1])) assert.ok(['name', 'bp', 'ng_per_pmol', 'pmol_from_ng', 'copies', 'fragments', 'vector_pmol', 'insert_pmol', 'insert_ng'].includes(k) || c.inputs.some(i => i.key === k), c.id + ' ' + k);
});
