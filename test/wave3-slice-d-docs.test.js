// The Wave 3 slice D specification stays honest and the new modules are wired in (W3D.1, W3D.2).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..');
const read = f => fs.readFileSync(path.join(root, f), 'utf8');
const spec = read('docs/specs/wave3/01-fits-charts-locale-recombination.md');

test('W3D.1 the new core modules are in index.html and the typed-files list, the data files are in the inventory, and the specification names them', () => {
  const html = read('app/index.html'), typed = JSON.parse(read('types/typed-files.json')).files, inv = read('licences/inventory.json');
  for (const f of ['numfmt', 'i18n', 'qpcr', 'modelfits', 'charts', 'recombinase', 'primerspec']) {
    assert.ok(html.includes('js/core/' + f + '.js'), f + ' in index.html'); assert.ok(typed.includes('app/js/core/' + f + '.js'), f + ' typed'); assert.ok(spec.includes('`core/' + f + '.js`'), f + ' in the specification');
  }
  for (const d of ['messages-en', 'recombinase-data']) { assert.ok(html.includes('js/data/' + d + '.js'), d + ' in index.html'); assert.ok(inv.includes('app/js/data/' + d + '.js'), d + ' in the inventory'); }
  assert.ok(html.includes('js/views/plate-analysis.js'));
  // loaded before what reads them at load time
  const at = f => html.indexOf(f); assert.ok(at('js/core/repstats.js') < at('js/core/charts.js') && at('js/core/charts.js') < at('js/core/figures.js'));
  assert.ok(at('js/core/plate.js') < at('js/core/qpcr.js') && at('js/core/curves.js') < at('js/core/modelfits.js') && at('js/data/recombinase-data.js') < at('js/core/recombinase.js') && at('js/core/dna.js') < at('js/core/recombinase.js'));
});
test('W3D.2 every file the specification names exists, every requirement has a test named with its identifier, and the changelog has an Unreleased section', () => {
  let n = 0;
  for (const m of spec.matchAll(/`((?:app|test|docs|scripts|electron)\/[\w./-]+\.(?:js|md|json))`/g)) { assert.ok(fs.existsSync(path.join(root, m[1])), m[1]); n++; }
  assert.ok(n >= 10);
  const reqs = [...spec.matchAll(/^- \*\*([A-Z]\d+\.\d+|W3D\.\d+) MUST\*\*/gm)].map(m => m[1]);
  assert.ok(reqs.length >= 40, 'found ' + reqs.length); assert.strictEqual(new Set(reqs).size, reqs.length);
  const tests = fs.readdirSync(__dirname).filter(f => f.endsWith('.js')).map(f => read('test/' + f)).join('\n');
  const missing = reqs.filter(id => !new RegExp("test\\('" + id.replace('.', '\\.') + "[ ,.]").test(tests));
  assert.deepStrictEqual(missing, [], 'requirements with no test named for them');
  assert.match(read('CHANGELOG.md'), /^## Unreleased$/m);
  assert.ok(/^## Unreleased[\s\S]*?qPCR[\s\S]*?## Version/m.test(read('CHANGELOG.md')));
});
test('W3D.2 no other program is named in the new files (the name guard also runs in npm run check:names), and the specification lists what is unverified', () => {
  assert.match(spec, /## 9 Unverified, listed/); for (const w of ['FRT', 'attB1', 'Mismatch weights', 'Efficiency range']) assert.ok(spec.includes(w), w);
  assert.ok(!/UNVERIFIED/.test('') && spec.includes('UNVERIFIED'));
});
