// Timing helper for the performance budgets (Wave 0 spec 03, section 6). The only test-side file allowed to read a clock.
// Budgets are written in "calibration units" (cu): the time of a fixed workload on the same machine, so a slow runner scales everything alike.
'use strict';
const fs = require('node:fs');

const nowMs = () => Number(process.hrtime.bigint()) / 1e6;

// 30 million steps of an integer LCG, then sorting one million 32-bit integers (the same work every time)
function calibrationWorkload() {
  let s = 12345;
  for (let i = 0; i < 30000000; i++) s = (Math.imul(s, 1664525) + 1013904223) | 0;
  const a = new Uint32Array(1000000);
  for (let i = 0; i < a.length; i++) { s = (Math.imul(s, 1664525) + 1013904223) | 0; a[i] = s >>> 0; }
  a.sort();
  return s ^ a[500000];
}

function timeOnce(fn) { const t = nowMs(); const v = fn(); return { ms: nowMs() - t, value: v }; }
const median = xs => xs.slice().sort((p, q) => p - q)[Math.floor(xs.length / 2)];

// median of `samples` runs, in milliseconds (one warm-up run first)
function calibrate(samples) {
  timeOnce(calibrationWorkload);
  const runs = [];
  for (let i = 0; i < (samples || 3); i++) runs.push(timeOnce(calibrationWorkload).ms);
  return median(runs);
}

// the fastest of n runs: scheduling noise only ever adds time, so the minimum is the stable statistic
function minOfRuns(fn, n) {
  let best = Infinity, value;
  for (let i = 0; i < (n || 3); i++) { const r = timeOnce(fn); if (r.ms < best) best = r.ms; value = r.value; }
  return { ms: best, value };
}

// Writes a line to the job summary file (GitHub step summary) when there is one, and prints an annotation for warnings.
function report(line, level) {
  console.log(line);
  if (level === 'warn' || level === 'fail') console.log('::' + (level === 'warn' ? 'warning' : 'error') + '::' + line);
  const f = process.env.GITHUB_STEP_SUMMARY || process.env.CB_PERF_SUMMARY;
  if (f) try { fs.appendFileSync(f, line + '\n'); } catch (_) { /* a summary is a convenience */ }
}

module.exports = { nowMs, calibrate, calibrationWorkload, minOfRuns, timeOnce, median, report };
