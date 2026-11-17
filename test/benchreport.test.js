// Gel and blot report (Wave 2 slice C, B10).
const test = require('node:test');
const assert = require('node:assert');
const blot = require('../app/js/core/blot.js');
const R = require('../app/js/core/benchreport.js');
const figures = require('../app/js/core/figures.js');
const scene = require('../app/js/core/scene.js');

const bytes = Uint8Array.from([1, 2, 3, 4]);          // the file is four bytes; its SHA-256 comes from blot.provenance
function sample() {
  const prov = blot.provenance(bytes, { name: 'blot, "1".tif', width: 100, height: 80, bitDepth: 16, channels: 1 });
  const log = blot.createEditLog();
  log.append('crop', { x0: 0, y0: 0, x1: 90, y1: 70 }, '2026-11-17T10:00:00Z');
  log.append('straighten', { angle: 0.8 }, '2026-11-17T10:01:00Z');
  log.append('gamma', { value: 0.7 }, '2026-11-17T10:02:00Z');
  return R.build({ title: 'Anti-X blot', version: '0.4.0', provenance: prov, log, settings: { polarity: 'bright', background: { method: 'ring-median', width: 4 }, sizeModel: 'loglinear', display: { black: 0, white: 1, gamma: 0.7 } },
    ladder: { name: 'Protein ladder (typed)', unit: 'kDa', source: null, verified: false },
    bands: [{ lane: 1, label: 'ctrl, "wt"', band: 1, rf: 0.41234, size: 52.345, integratedDensity: 12345.6, percentOfLane: 80.123, saturated: false, relative: 1 },
      { lane: 2, label: '=SUM(A1)', band: 1, rf: 0.5, size: 40, sizeOutside: true, integratedDensity: 99, percentOfLane: 100, saturated: true }], notes: ['Exposure 30 s.'] });
}

test('B10.1 the report names the original, the settings, the edit log, the findings and the software', () => {
  const r = sample(), text = R.toText(r);
  assert.strictEqual(r.original.sha256, blot.provenance(bytes, {}).sha256); assert.strictEqual(r.original.bytes, 4);
  assert.ok(text.includes('SHA-256 of the original file: ' + r.original.sha256)); assert.match(text, /Background method: ring-median \(width 4\)/); assert.match(text, /Polarity: bright/);
  assert.strictEqual(r.edits.length, 3); assert.deepStrictEqual(r.edits.map(e => e.n), [1, 2, 3]); assert.match(text, /1\. crop \(geometry\)/); assert.match(text, /at 2026-11-17T10:01:00Z/);
  assert.match(text, /CloneBio version 0\.4\.0/); assert.match(text, /stored pixel values/); assert.match(text, /Exposure 30 s/);
  assert.match(text, /sizes not verified against a source: no source recorded/);
});
test('B10.1 a report without an original or an edit log says so; the module reads no clock', () => {
  const r = R.build({}); const t = R.toText(r);
  assert.match(t, /original file was not recorded/); assert.match(t, /No edits were logged/); assert.match(t, /No bands were measured/); assert.match(t, /version not recorded/);
  const src = require('node:fs').readFileSync(require('node:path').join(__dirname, '../app/js/core/benchreport.js'), 'utf8');
  assert.ok(!/Date\.now|new Date|performance\./.test(src.replace(/\/\/.*$/gm, '')));
});
test('B10.2 CSV: one header, one row per band, SHA-256 and background in every row, every field quoted, formulas neutralised', () => {
  const r = sample(), lines = R.toCsv(r).trim().split('\n');
  assert.strictEqual(lines.length, 3); assert.ok(lines[0].startsWith('"lane","label","band"'));
  for (const l of lines.slice(1)) { assert.ok(l.includes(r.original.sha256)); assert.ok(l.includes('"ring-median"')); assert.ok(l.includes('"0.4.0"')); assert.ok(l.split('","').length >= 14); }
  assert.ok(lines[1].includes('"ctrl, ""wt"""')); assert.ok(lines[2].includes('"\'=SUM(A1)"'), 'a leading = is neutralised');
  assert.ok(lines[2].includes('"yes","","no"') || lines[2].includes('"yes"'));
});
test('B10.3 a resampling step and a non-neutral display are stated', () => {
  const r = sample(), text = R.toText(r);
  assert.match(text, /resampled 1 time \(straighten\)/); assert.match(text, /gamma 0\.7 \(a nonlinear change/);
  assert.strictEqual(r.integrity.resampled, 1); assert.strictEqual(r.integrity.nonlinearDisplay, true);
  assert.match(R.toText(R.build({ log: [], settings: { display: {} } })), /Display not adjusted/);
});
test('B10.4 the report scene holds real text and writes SVG and PDF', () => {
  const r = sample(), sc = figures.reportScene(r), svg = scene.toSvg(sc), pdf = scene.toPdf([sc]);
  assert.ok(sc.items.every(i => i.t === 'text')); assert.ok(sc.height > 200);
  assert.ok(svg.includes('Anti-X blot')); assert.ok(svg.includes(r.original.sha256.slice(0, 20)) || svg.includes('SHA-256')); assert.ok(svg.includes('Integrity findings'));
  assert.ok(sc.items.every(i => scene.textWidth(i.s, i.size, 'sans', i.bold) <= 680 - 28 + 1), 'every line fits the page');
  assert.ok(pdf instanceof Uint8Array || typeof pdf === 'string'); assert.ok(String(pdf.length) > '0');
});
