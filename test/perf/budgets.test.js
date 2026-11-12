// Performance budgets (Wave 0 spec 03, section 6, requirements R8 to R10). The only tests that may read a clock.
// Run serially and alone: npm run test:perf (sets CB_PERF=1). Without CB_PERF the tests are skipped, so a plain `npm test` never times anything.
//   CB_PERF_PRINT=1   print measured values as JSON lines (to refresh budgets.json by a reviewed change)
//   CB_BASE_BUDGETS   path of the base branch's budgets.json; a fail level that went up is an error (the ratchet)
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const T = require('../lib/timing.js');
const W = require('./workloads.js');
const budgets = require('./budgets.json');

const on = !!process.env.CB_PERF;
const print = !!process.env.CB_PERF_PRINT;
const skip = on ? false : 'set CB_PERF=1 (npm run test:perf) to run the performance budgets';

test('budgets.json is well formed: every budget names a workload, a unit, a warn level and a larger fail level', () => {
  const seen = new Set();
  for (const b of budgets.budgets) {
    assert.ok(!seen.has(b.id), 'duplicate id ' + b.id); seen.add(b.id);
    assert.ok(b.unit === 'cu' || b.unit === 'MB', b.id + ' unit');
    assert.ok(b.warn > 0 && b.fail > b.warn, b.id + ': fail must exceed warn');
    assert.ok(b.runs >= 1, b.id + ' runs');
    if (b.id.startsWith('heap-')) continue;
    assert.ok(W[b.id], b.id + ' has no workload in workloads.js');
    assert.ok(typeof b.measured === 'number', b.id + ' needs a measured value');
    assert.ok(b.warn >= b.measured, b.id + ': warn is below the measured value');
  }
  for (const id of Object.keys(W)) assert.ok(seen.has(id), 'workload without a budget: ' + id);
});

test('a fail level never goes up compared with the base branch (ratchet)', { skip: !process.env.CB_BASE_BUDGETS && 'CB_BASE_BUDGETS not set' }, () => {
  const base = JSON.parse(fs.readFileSync(process.env.CB_BASE_BUDGETS, 'utf8'));
  const now = Object.fromEntries(budgets.budgets.map(b => [b.id, b]));
  for (const b of base.budgets) if (now[b.id]) assert.ok(now[b.id].fail <= b.fail, b.id + ': fail level raised from ' + b.fail + ' to ' + now[b.id].fail);
});

let calMs = null;
const calibration = () => (calMs == null ? (calMs = T.calibrate(budgets.calibration.samples)) : calMs);

test('calibration unit is stable enough to use (two medians within 25% of each other)', { skip }, () => {
  const a = calibration(), b = T.calibrate(3);
  T.report('calibration: 1 cu = ' + a.toFixed(1) + ' ms (second sample ' + b.toFixed(1) + ' ms)');
  assert.ok(Math.abs(a - b) / Math.min(a, b) < 0.25, 'calibration is unstable: ' + a.toFixed(1) + ' vs ' + b.toFixed(1) + ' ms; another process is using the machine');
});

for (const b of budgets.budgets) {
  if (b.id.startsWith('heap-')) continue;
  test('budget ' + b.id + ' (warn ' + b.warn + ' cu, fail ' + b.fail + ' cu)', { skip }, () => {
    const w = W[b.id];
    const input = w.setup();
    const r = T.minOfRuns(() => w.run(input), b.runs);
    assert.ok(w.check(r.value), b.id + ': the workload did not produce the expected result, so its timing means nothing');
    const cu = r.ms / calibration();
    const line = b.id + ': ' + cu.toFixed(2) + ' cu (' + r.ms.toFixed(0) + ' ms), measured baseline ' + b.measured + ', warn ' + b.warn + ', fail ' + b.fail + (b.target ? ', target ' + b.target : '');
    if (print) console.log('PERF ' + JSON.stringify({ id: b.id, cu: +cu.toFixed(2), ms: Math.round(r.ms) }));
    if (cu > b.fail) { T.report(line, 'fail'); assert.fail(line); }
    else if (cu > b.warn) T.report(line, 'warn');
    else T.report(line);
  });
}

test('heap after parsing a 10 Mb record stays within its budget', { skip }, () => {
  const b = budgets.budgets.find(x => x.id === 'heap-parse-10mb-mb');
  let gc = global.gc;
  if (!gc) { require('node:v8').setFlagsFromString('--expose-gc'); gc = require('node:vm').runInNewContext('gc'); }
  const text = W['parse-genbank-10mb'].setup();
  gc();
  const before = process.memoryUsage().heapUsed;
  const doc = require('../../app/js/core/formats.js').parseGenBank(text)[0];      // held alive while the heap is read
  gc();
  const mb = (process.memoryUsage().heapUsed - before) / 1048576;
  assert.strictEqual(doc.features.length, 2000);
  const line = b.id + ': ' + mb.toFixed(0) + ' MB held by the parsed document, warn ' + b.warn + ', fail ' + b.fail;
  if (print) console.log('PERF ' + JSON.stringify({ id: b.id, mb: +mb.toFixed(1) }));
  if (mb > b.fail && !b.warnOnlyUntilMeasured) { T.report(line, 'fail'); assert.fail(line); }
  else if (mb > b.warn) T.report(line, 'warn');
  else T.report(line);
});
