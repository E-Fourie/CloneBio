const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const root = path.join(__dirname, '..');
const EXT = require('../electron/extensions.js');

test('installer file associations match the app extension list', () => {
  const assoc = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')).build.fileAssociations;
  const exts = assoc.flatMap(a => a.ext).sort();
  assert.deepStrictEqual(exts, EXT.ALL.slice().sort());
  for (const a of assoc) assert.strictEqual(a.rank, 'Default');
});

test('browser file picker accepts every extension', () => {
  const host = fs.readFileSync(path.join(root, 'app/js/host.js'), 'utf8');
  for (const e of EXT.ALL) assert.ok(host.includes('.' + e), e);
});

test('a hidden document never overrides to display (the rule that hides inactive tabs wins on specificity)', () => {
  const css = fs.readFileSync(path.join(root, 'app/css/views.css'), 'utf8');
  assert.match(css, /main\.has-doc > \.doc\[hidden\]/);
});

test('index.html loads each core module after the modules it reads', () => {
  const html = require('node:fs').readFileSync(require('node:path').join(__dirname, '../app/index.html'), 'utf8');
  const at = n => html.indexOf('js/core/' + n + '.js');
  const after = { digest: ['enzymes', 'methylation'], methylation: ['dna'], assembly: ['digest'], cloning: ['assembly', 'primers', 'pcr', 'digest'], pcr: ['primers'] };
  for (const [mod, needs] of Object.entries(after)) for (const n of needs) assert.ok(at(n) >= 0 && at(n) < at(mod), mod + ' must come after ' + n);
});
