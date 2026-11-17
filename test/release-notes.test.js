// Plain-language changelog and release notes (Wave 2 slice C, G10).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const { parse, notes, main } = require('../scripts/release-notes.js');

const SAMPLE = '# What changed\n\n## Unreleased\n\n### New\n- A thing\n  that wraps\n\n### Fixed\n- Nothing recorded yet for this version.\n\n## Version 1.2.3 (2026-01-02)\n\n### New\n- One `code` item\n- Two\n\n### Better\n- Faster\n\n## Version 1.0.0 (2025-12-01)\n\n### New\n- First\n';

test('G10.2 parse reads versions, dates, sections and items; a wrapped item is joined', () => {
  const r = parse(SAMPLE);
  assert.deepStrictEqual(r.map(x => x.version), ['Unreleased', '1.2.3', '1.0.0']); assert.strictEqual(r[1].date, '2026-01-02');
  assert.deepStrictEqual(r[1].sections.map(s => s.name), ['New', 'Better']); assert.deepStrictEqual(r[1].sections[0].items, ['One `code` item', 'Two']); assert.deepStrictEqual(r[0].sections[0].items, ['A thing that wraps']);
});
test('G10.2 notes are plain text with headings, bullets and the download reminder; empty sections and placeholders are left out', () => {
  const t = notes(parse(SAMPLE), '1.2.3');
  assert.match(t, /^CloneBio 1\.2\.3 \(2026-01-02\)\n=+\n/); assert.match(t, /What is new\n  - One code item\n  - Two\n/); assert.match(t, /What works better\n  - Faster\n/); assert.match(t, /Download it from the releases page/); assert.ok(!t.includes('`'));
  const u = notes(parse(SAMPLE), 'unreleased'); assert.match(u, /not yet released/); assert.ok(!/What was fixed/.test(u), 'a placeholder is not a fix');
  assert.strictEqual(notes(parse(SAMPLE), 'v1.0.0').includes('CloneBio 1.0.0'), true); assert.strictEqual(notes(parse(SAMPLE), '9.9.9'), null);
});
test('G10.2 main: exit 0 for a known version, 1 for an unknown one or no file, 2 for bad usage', () => {
  const read = () => SAMPLE;
  assert.strictEqual(main(['1.2.3'], read).code, 0); assert.strictEqual(main(['9.9.9'], read).code, 1); assert.match(main(['9.9.9'], read).out, /No section for "9\.9\.9"/);
  assert.strictEqual(main([], read).code, 2); assert.strictEqual(main(['--x'], read).code, 2); assert.strictEqual(main(['1', '2'], read).code, 2);
  assert.strictEqual(main(['1.2.3'], () => { throw new Error('x'); }).code, 1);
});
test('G10.1 the real CHANGELOG.md has a section for the current version or an Unreleased section, newest first, with plain wording', () => {
  const text = fs.readFileSync(path.join(__dirname, '../CHANGELOG.md'), 'utf8'), rel = parse(text), version = require('../package.json').version;
  assert.ok(rel.length >= 4); assert.ok(rel.some(r => r.version === version) || rel[0].version === 'Unreleased', 'a section for ' + version + ' or Unreleased');
  const versions = rel.filter(r => r.version !== 'Unreleased').map(r => r.version.split('.').map(Number));
  for (let i = 1; i < versions.length; i++) assert.ok(cmp(versions[i - 1], versions[i]) > 0, 'newest first');
  for (const r of rel) for (const s of r.sections) assert.ok(['New', 'Better', 'Fixed'].includes(s.name));
  assert.ok(!/\b[0-9a-f]{7,40}\b/.test(text.replace(/\b[0-9]{4}-[0-9]{2}-[0-9]{2}\b/g, '')), 'no commit hashes');
  assert.strictEqual(main([version]).code === 0 || rel[0].version === 'Unreleased', true);
});
function cmp(a, b) { for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] - b[i]; return 0; }
