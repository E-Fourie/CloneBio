// Parser fuzzing harness (Wave 0 spec 03, section 10, requirement R16).
// Mutates seed inputs, runs a target in a worker thread with a heap limit and a per-input time ceiling, and classifies each result:
//   pass: returns a value, or throws an Error with a plain message (a user-readable parse error)
//   fail: hang (time ceiling), heap exceeded or crash of the worker, a TypeError/RangeError/ReferenceError from inside the module, or a non-Error throw
// This file reads a clock on purpose (a hang is a time event); it is the only test-side file besides timing.js that does.
//   CB_FUZZ_CASES=300 (default per commit)  CB_FUZZ_SEED=S  CB_FUZZ_MS=200  CB_FUZZ_HEAP_MB=256  CB_FUZZ_BUDGET_S=900 (stop the run after this long)
'use strict';
const { Worker } = require('node:worker_threads');
const path = require('node:path');
const fs = require('node:fs');
const crypto = require('node:crypto');
const P = require('./prng.js');

const BAD_ERRORS = new Set(['TypeError', 'RangeError', 'ReferenceError', 'SyntaxError']);
const now = () => Number(process.hrtime.bigint()) / 1e6;

// mutation operators over bytes (spec 10): all take (r, buf, others) and return a new Buffer
const OPS = [
  (r, b) => { const o = Buffer.from(b); if (o.length) o[P.int(r, 0, o.length - 1)] ^= 1 << P.int(r, 0, 7); return o; },
  (r, b) => { const o = Buffer.from(b); if (o.length) o[P.int(r, 0, o.length - 1)] = P.pick(r, [0, 255, P.int(r, 0, 255)]); return o; },
  (r, b) => { if (b.length < 2) return b; const i = P.int(r, 0, b.length - 1), n = P.int(r, 1, Math.min(64, b.length - i)); return Buffer.concat([b.subarray(0, i), b.subarray(i + n)]); },
  (r, b) => { if (b.length < 2) return b; const i = P.int(r, 0, b.length - 1), n = P.int(r, 1, Math.min(64, b.length - i)); return Buffer.concat([b.subarray(0, i + n), b.subarray(i, i + n), b.subarray(i + n)]); },
  (r, b) => b.subarray(0, P.int(r, 0, b.length)),
  (r, b) => { const i = P.int(r, 0, b.length), n = P.int(r, 1, 256), ins = Buffer.alloc(n); for (let k = 0; k < n; k++) ins[k] = P.int(r, 0, 255); return Buffer.concat([b.subarray(0, i), ins, b.subarray(i)]); },
  (r, b) => { if (b.length < 8) return b; const i = P.int(r, 0, b.length / 2 - 1), j = P.int(r, b.length / 2, b.length - 1), n = P.int(r, 1, Math.min(16, j - i)); const o = Buffer.from(b); b.copy(o, i, j, j + n); b.copy(o, j, i, i + n); return o; },
  (r, b) => Buffer.from(b.toString('latin1').replace(/\d+/, P.pick(r, ['2147483648', '9007199254740992', '-1', '99999999999'])), 'latin1'),
  (r, b) => { const t = b.toString('latin1').split('\n'); if (!t.length) return b; const i = P.int(r, 0, t.length - 1); return Buffer.from(Array(2000).fill(t[i]).join('\n') + '\n' + t.slice(i + 1).join('\n'), 'latin1'); },
  (r, b) => { const i = P.int(r, 0, b.length); return Buffer.concat([b.subarray(0, i), Buffer.from(P.pick(r, ['\r', '\0']), 'latin1'), b.subarray(i)]); },
  (r, b, others) => { const o = P.pick(r, others); return Buffer.concat([b.subarray(0, P.int(r, 0, b.length)), o.subarray(P.int(r, 0, o.length))]); },
];
const OP_NAMES = ['bit-flip', 'byte-set', 'delete-span', 'duplicate-span', 'truncate', 'insert-span', 'swap-spans', 'big-number', 'repeat-line', 'lone-CR-NUL', 'splice'];

function mutate(r, seed, others) {
  let b = Buffer.from(seed);
  const n = P.int(r, 1, 3), used = [];
  for (let i = 0; i < n; i++) { const k = P.int(r, 0, OPS.length - 1); used.push(OP_NAMES[k]); b = Buffer.from(OPS[k](r, b, others)); }
  return { bytes: b, ops: used };
}

function startWorker(heapMb) {
  return new Worker(path.join(__dirname, 'fuzz-worker.js'), { resourceLimits: { maxOldGenerationSizeMb: heapMb, maxYoungGenerationSizeMb: 32 } });
}

// run(cases): returns { cases, failures: [{ kind, detail, ops, bytes, hash }], hangs, ms }
//
// The time ceiling is here to catch an input the code never finishes, not to measure speed. A shared build machine can
// stall one input for reasons of its own: on the Windows runner a BAM header took more than the 500 ms this allowed, where
// every one of the same 300 cases finishes in under 30 ms on a developer's machine. So the ceiling is looser wherever CI is
// set. An input that truly never finishes still trips it, which is the only thing this measurement is for.
const CEILING_MS = Number(process.env.CB_FUZZ_MS || (process.env.CI ? 2000 : 200));
async function fuzz(o) {
  const opt = Object.assign({ target: null, seeds: [], cases: Number(process.env.CB_FUZZ_CASES || 300), seed: Number(process.env.CB_FUZZ_SEED || 1), timeMs: CEILING_MS, bigTimeMs: Math.max(2000, CEILING_MS), heapMb: Number(process.env.CB_FUZZ_HEAP_MB || 256), budgetS: Number(process.env.CB_FUZZ_BUDGET_S || 0) }, o);
  const r = P.mulberry32(opt.seed * 7919 + opt.target.length);
  const failures = [], t0 = now();
  let worker = startWorker(opt.heapMb), id = 0, done = 0;
  const kill = () => worker.terminate();
  try {
    for (let i = 0; i < opt.cases; i++) {
      if (opt.budgetS && (now() - t0) / 1000 > opt.budgetS) break;
      const seed = P.pick(r, opt.seeds), m = mutate(r, seed, opt.seeds);
      const limit = m.bytes.length < 100000 ? opt.timeMs : opt.bigTimeMs;
      const myId = ++id;
      const res = await new Promise(resolve => {
        const timer = setTimeout(() => { cleanup(); resolve({ kind: 'hang' }); }, limit + 300);   // 300 ms covers the message round trip; the work itself must fit in `limit`
        const t1 = now();
        const onMsg = x => { if (x.id !== myId) return; cleanup(); const took = now() - t1; resolve(x.ok ? (took > limit + 300 ? { kind: 'slow', took } : { kind: 'ok' }) : { kind: x.isError ? (BAD_ERRORS.has(x.name) ? 'crash' : 'ok') : 'non-error-throw', detail: x.name + ': ' + x.message }); };
        const onErr = e => { cleanup(); resolve({ kind: 'worker-died', detail: String(e && e.message) }); };
        const onExit = () => { cleanup(); resolve({ kind: 'worker-died', detail: 'exited' }); };
        function cleanup() { clearTimeout(timer); worker.off('message', onMsg); worker.off('error', onErr); worker.off('exit', onExit); }
        worker.on('message', onMsg); worker.on('error', onErr); worker.on('exit', onExit);
        worker.postMessage({ id: myId, target: opt.target, bytes: m.bytes.buffer.slice(m.bytes.byteOffset, m.bytes.byteOffset + m.bytes.length) });
      });
      done++;
      if (res.kind !== 'ok') {
        failures.push({ kind: res.kind, detail: res.detail || '', ops: m.ops, case: i, bytes: m.bytes, hash: crypto.createHash('sha256').update(m.bytes).digest('hex').slice(0, 12) });
        if (res.kind === 'hang' || res.kind === 'worker-died') { await kill(); worker = startWorker(opt.heapMb); }
      }
    }
  } finally { await kill(); }
  return { cases: done, failures, ms: now() - t0 };
}

// saves a failing input for later study: kilobytes only
function saveFailure(dir, target, f) {
  fs.mkdirSync(dir, { recursive: true });
  const file = path.join(dir, 'fuzz-' + target + '-' + f.hash + '.bin');
  fs.writeFileSync(file, f.bytes.subarray(0, 50000));
  fs.writeFileSync(file.replace(/\.bin$/, '.why.md'), 'target: ' + target + '\nkind: ' + f.kind + '\ndetail: ' + f.detail + '\nmutations: ' + f.ops.join(', ') + '\ncase: ' + f.case + '\n');
  return file;
}

module.exports = { fuzz, mutate, saveFailure, OP_NAMES, BAD_ERRORS };
