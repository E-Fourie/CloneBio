// The scripting object (Wave 2 slice C, A1): its surface is a snapshot, every function is documented, the object is frozen, errors carry codes, nothing given is changed.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { api, main } = require('../bin/clonebio.js');

const SNAP = path.join(__dirname, 'scripting-surface.snapshot.json');
const surface = () => JSON.parse(JSON.stringify(api.describe()));

test('A1.2 the surface equals the snapshot (UPDATE_SURFACE=1 rewrites it on purpose, with a new apiVersion note in docs/SCRIPTING.md)', () => {
  if (process.env.UPDATE_SURFACE) fs.writeFileSync(SNAP, JSON.stringify(surface(), null, 2) + '\n');
  assert.ok(fs.existsSync(SNAP), 'missing snapshot (run with UPDATE_SURFACE=1)');
  assert.deepStrictEqual(surface(), JSON.parse(fs.readFileSync(SNAP, 'utf8')));
  // and the live object really has what the description says, with those declared lengths
  for (const [ns, fns] of Object.entries(surface().namespaces)) for (const [fn, n] of Object.entries(fns)) { assert.strictEqual(typeof api[ns][fn], 'function', ns + '.' + fn); assert.strictEqual(api[ns][fn].length, n, ns + '.' + fn + ' length'); }
});
test('A1.1 the object has a version, an API version and the listed namespaces', () => {
  assert.strictEqual(api.apiVersion, 1); assert.strictEqual(api.version, require('../package.json').version);
  assert.deepStrictEqual(Object.keys(surface().namespaces), ['parse', 'dna', 'digest', 'thermo', 'stats', 'plate', 'curves', 'image', 'reads', 'inventory']);
});
test('A1.3 every function is documented in docs/SCRIPTING.md, and the document says what is stable, read-only and how errors look', () => {
  const doc = fs.readFileSync(path.join(__dirname, '../docs/SCRIPTING.md'), 'utf8');
  for (const [ns, fns] of Object.entries(surface().namespaces)) for (const fn of Object.keys(fns)) assert.ok(doc.includes('### `' + ns + '.' + fn + '`'), 'documented: ' + ns + '.' + fn);
  assert.match(doc, /## What is stable/); assert.match(doc, /read-mostly/i); assert.match(doc, /`code`/); assert.match(doc, /apiVersion/);
  // no section for something that does not exist
  for (const m of doc.matchAll(/^### `([a-z]+)\.([A-Za-z]+)`/gm)) assert.ok(api[m[1]] && api[m[1]][m[2]], 'documented but missing: ' + m[0]);
});
test('A1.4 the object and its namespaces are frozen', () => {
  assert.ok(Object.isFrozen(api)); for (const ns of Object.keys(surface().namespaces)) { assert.ok(Object.isFrozen(api[ns]), ns); for (const fn of Object.keys(api[ns])) assert.ok(Object.isFrozen(api[ns][fn])); }
  assert.throws(() => { 'use strict'; api.parse = null; }, TypeError); assert.throws(() => { 'use strict'; api.stats.summarise = null; }, TypeError);
});
test('A1.4 a wrong kind of argument is an Error with a code, never a bare TypeError', () => {
  const calls = [() => api.digest.run(null, ['EcoRI']), () => api.digest.run({ seq: 'ACGT' }, 'EcoRI'), () => api.plate.parsePlateText(42), () => api.reads.summarise(null), () => api.curves.predict(null, 1), () => api.curves.inverse(null, 1), () => api.inventory.entry(null), () => api.parse.sequence('x.gb', null), () => api.stats.summarise([1, 2], { level: 5 })];
  for (const f of calls) assert.throws(f, e => !(e instanceof TypeError) && typeof e.code === 'string' && e.message.length > 0, String(f));
});
test('A1.1 read-mostly: inputs are not changed, results are new values', () => {
  const parsed = api.parse.sequence('p.gb', 'LOCUS       p                         12 bp    DNA     circular SYN 17-NOV-2026\nFEATURES             Location/Qualifiers\nORIGIN\n        1 gaattcaagc tt\n//\n');
  const doc = parsed.docs[0], before = JSON.stringify(doc), d = api.digest.run(doc, ['EcoRI']);
  assert.strictEqual(JSON.stringify(doc), before); assert.strictEqual(d.fragments.length >= 1, true);
  const vals = [1, 2, 3], keep = vals.slice(); api.stats.summarise(vals); assert.deepStrictEqual(vals, keep);
  const pts = [0, 1, 2, 3].map(x => ({ x, y: 0.1 + 0.2 * x })), k = JSON.stringify(pts), fit = api.curves.fit('linear', pts); assert.strictEqual(JSON.stringify(pts), k);
  assert.ok(Math.abs(api.curves.inverse(fit, 0.5).x - 2) < 1e-9);
  assert.strictEqual(api.dna.reverseComplement('GAATTC'), 'GAATTC'); assert.strictEqual(api.dna.reverseComplement('AACG'), 'CGTT');
  assert.strictEqual(api.stats.summarise([2, 4, 4, 4, 5, 5, 7, 9]).mean, 5); assert.strictEqual(api.plate.wells(96).length, 96); assert.strictEqual(api.plate.templates().length, 3);
});
test('A1.1 the module touches no file, clock or network', () => {
  const src = fs.readFileSync(path.join(__dirname, '../app/js/core/scripting.js'), 'utf8').replace(/\/\/.*$/gm, '');
  assert.ok(!/require\('(node:)?(fs|http|https|net|child_process)'\)|Date\.now|new Date|fetch\(/.test(src));
});
test('A1.1 the command line exports the object and prints its surface', () => {
  const r = main(['api'], { readFile: () => { throw new Error('no files'); }, exists: () => false, writeFile: () => {} }), j = JSON.parse(r.out);
  assert.strictEqual(r.code, 0); assert.strictEqual(j.ok, true); assert.deepStrictEqual(j.result, surface());
});
