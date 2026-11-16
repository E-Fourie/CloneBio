// The citation file and the contributor documents are kept honest (Wave 1 spec 07, G5 and G8).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..');
const read = f => fs.readFileSync(path.join(root, f), 'utf8');
const pkg = JSON.parse(read('package.json'));

test('CITATION.cff carries the abstract, the address and the same version as the package, and no DOI that does not exist yet', () => {
  const t = read('CITATION.cff');
  assert.match(t, /^cff-version: 1\.2\.0/m);
  assert.match(t, /^abstract: ".{80,}"/m);
  assert.match(t, /^url: "https:\/\/github\.com\/E-Fourie\/CloneBio"/m);
  assert.match(t, new RegExp('^version: "' + pkg.version.replace(/\./g, '\\.') + '"', 'm'));
  assert.match(t, /^license: "Apache-2\.0"/m);
  assert.ok(!/^doi:|^identifiers:/m.test(t), 'a DOI is added only after a release has been archived');
});

test('the contributor and architecture documents cover the layers, the checks and the clean-room rule, and the layers match the map', () => {
  const arch = read('docs/ARCHITECTURE.md'), contrib = read('CONTRIBUTING.md'), layers = JSON.parse(read('test/arch/layers.json'));
  for (const name of ['data', 'core', 'store', 'ui', 'host']) assert.match(arch, new RegExp('\\| ' + name), name);
  for (const dir of ['app/js/data/', 'app/js/core/', 'app/js/store/', 'app/js/views/', 'electron/']) assert.ok(arch.includes(dir), dir);
  assert.deepStrictEqual(Object.keys(layers.layers), ['data', 'core', 'store', 'host-renderer', 'ui', 'host-main']);
  for (const cmd of ['node --test test/', 'npm run typecheck', 'npm run check:names', 'node scripts/licence-audit.js', 'npm run e2e']) { assert.ok(contrib.includes(cmd), cmd); assert.ok(arch.includes(cmd), cmd + ' in the architecture document'); }
  assert.match(arch, /Clean-room rules/);
  assert.match(contrib, /clean-room rule/i);
  for (const s of Object.keys(pkg.scripts).filter(k => ['typecheck', 'check:names', 'e2e'].includes(k))) assert.ok(contrib.includes('npm run ' + s), s);
});

test('the publication plan says what is not done yet', () => {
  const t = read('docs/publication-plan.md');
  assert.match(t, /no identifier in this file exists yet/i);
  for (const h of ['## 1. A DOI', '## 2. A software paper', '## 3. Funding', '## 4. What the owner has to decide']) assert.ok(t.includes(h), h);
});

test('every file the specification names exists', () => {
  const spec = read('docs/specs/wave1/07-rows-export-provenance-onboarding.md');
  for (const m of spec.matchAll(/`((?:app|test|docs|scripts|electron)\/[\w./-]+\.(?:js|md|json))`/g)) assert.ok(fs.existsSync(path.join(root, m[1])), m[1]);
});
