const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const root = path.join(__dirname, '..');

test('license embeds into the app', () => {
  require('../scripts/gen-license.js');
  const src = fs.readFileSync(path.join(root, 'app/js/data/license.js'), 'utf8');
  assert.match(src, /Apache License/);
});

test('Common Lab Set enzyme preset has 57 enzymes', () => {
  global.window = {};
  require('../app/js/data/enzyme-sets.js');
  const set = global.window.CloneBioData.enzymeSets.find(s => s.id === 'common-lab');
  assert.strictEqual(set.enzymes.length, 57);
  assert.ok(set.enzymes.includes('BsaI') && set.enzymes.includes('BsmBI'));
});
