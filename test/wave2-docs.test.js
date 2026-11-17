// The Wave 2 slice A specification stays honest: every file it names exists, and every new core module it lists is loaded by the page and opted in to type checking.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..');
const read = f => fs.readFileSync(path.join(root, f), 'utf8');
const spec = read('docs/specs/wave2/01-analysis-and-formats.md');

test('every file the Wave 2 specification names exists', () => {
  let n = 0;
  for (const m of spec.matchAll(/`((?:app|test|docs|scripts|electron)\/[\w./-]+\.(?:js|md|json))`/g)) { assert.ok(fs.existsSync(path.join(root, m[1])), m[1]); n++; }
  assert.ok(n >= 10);
});

test('the new core modules are in index.html and in the typed-files list', () => {
  const html = read('app/index.html'), typed = JSON.parse(read('types/typed-files.json')).files;
  for (const f of ['readers', 'variant', 'records', 'compare', 'gencode', 'codonalign', 'phylo', 'logo', 'protein-heuristics', 'explain']) {
    assert.ok(html.includes('js/core/' + f + '.js'), f + ' in index.html');
    assert.ok(typed.includes('app/js/core/' + f + '.js'), f + ' typed');
    assert.ok(spec.includes('`core/' + f + '.js`') || spec.includes('`' + f + '.js`'), f + ' in the specification');
  }
  assert.ok(html.includes('js/data/genetic-codes.js') && html.includes('js/views/record-picker.js'));
});

test('every requirement heading of the specification is a MUST with an identifier', () => {
  const reqs = [...spec.matchAll(/^- \*\*([A-Z]\d+\.\d+) MUST\*\*/gm)].map(m => m[1]);
  assert.ok(reqs.length >= 25, 'found ' + reqs.length);
  assert.strictEqual(new Set(reqs).size, reqs.length, 'identifiers are unique');
});
