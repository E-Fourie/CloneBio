// Every worked example starts with a header that cites its published source (Wave 0 spec 03, section 8, requirement R14).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const files = fs.readdirSync(__dirname).filter(f => /^w\d\d-.*\.test\.js$/.test(f)).sort();

test('there are worked examples W01 to W15, one file each', () => {
  assert.deepStrictEqual(files.map(f => f.slice(0, 3)), Array.from({ length: 15 }, (_, i) => 'w' + String(i + 1).padStart(2, '0')));
});

for (const f of files) {
  test(f + ' has the header block: WORKED EXAMPLE, Source with a year, Derivation, Checked', () => {
    const text = fs.readFileSync(path.join(__dirname, f), 'utf8');
    const header = text.split('\n').filter(l => l.startsWith('//')).slice(0, 14).join('\n');
    assert.ok(text.startsWith('// WORKED EXAMPLE ' + f.slice(0, 3).toUpperCase() + ':'), 'first line names the example');
    assert.match(header, /\/\/ Source: [^\n]*(\n\/\/ [^\n]*)*?\b(19|20)\d\d\b/, 'a Source line with a year');
    assert.match(header, /\/\/ Derivation: /);
    assert.match(header, /\/\/ Checked: /);
  });
}
