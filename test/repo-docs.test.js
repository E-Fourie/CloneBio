// Checks that keep the repository's own documents honest (formerly part of the roadmap traceability tests).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..');
const read = f => fs.readFileSync(path.join(root, f), 'utf8');

test('the changelog has an Unreleased section', () => {
  assert.match(read('CHANGELOG.md'), /^## Unreleased$/m);
});

test('G7.1 and G7.3 the accessibility statement exists, names every rule the audit checks, says what was not tested and does not claim conformance', () => {
  const doc = read('docs/ACCESSIBILITY.md'), checks = read('test/e2e/a11y-checks.js');
  for (const rule of new Set([...checks.matchAll(/\b(A[1-9])\b/g)].map(m => m[1]))) assert.ok(doc.includes('| ' + rule + ' |'), 'rule ' + rule + ' in the statement');
  assert.match(doc, /does not claim to meet any accessibility standard/); assert.match(doc, /screen reader has not been used/); assert.match(doc, /## 4 Known findings/);
  assert.ok(!/\bconforms?\b|\bcompli(es|ant)\b|WCAG\s*2\.\d\s*(AA|AAA)\s*(compliant|conform)/i.test(doc.replace(/does not claim[^.]*\./, '')), 'no claim of conformance');
  const known = [...read('test/e2e/scenarios/a11y-audit.js').matchAll(/^\s+'([A-Z]\d [^']+)',?/gm)].map(m => m[1]);
  assert.ok(known.length >= 1); for (const k of known) assert.ok(doc.includes(k.split(' ')[0]), k);
});

test('the verification rule: the countable range and protocol cards carry the status their checks earned', () => {
  const P = require('../app/js/core/protocol.js'), C = require('../app/js/core/cellstats.js');
  assert.strictEqual(C.COUNTABLE_RANGE.status, 'VERIFIED'); for (const c of P.CARDS) { assert.strictEqual(c.status, 'VERIFIED', c.id); assert.ok(P.SOURCES[c.id] && /checked|read|Promega|Invitrogen/.test(P.SOURCES[c.id]), c.id); }
});
