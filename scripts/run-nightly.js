// Nightly runs of the property and fuzz tests with many more cases and a rotating seed (Wave 0 spec 03, sections 9 and 10).
//   node scripts/run-nightly.js property   200 seeds derived from CB_RUN_ID (default: today's date number)
//   node scripts/run-nightly.js fuzz       20,000 cases per target, seed rotating by day, capped at 20 minutes in total; failing inputs go to CB_FUZZ_SAVE (default nightly-failures/)
// No shell syntax, so it runs the same on every platform.
'use strict';
const { spawnSync } = require('node:child_process');
const path = require('node:path');

const what = process.argv[2];
const day = Number(new Date().toISOString().slice(0, 10).replace(/-/g, ''));
const env = Object.assign({}, process.env);
let target;
if (what === 'property') { env.CB_NIGHTLY = env.CB_NIGHTLY || '200'; env.CB_RUN_ID = env.CB_RUN_ID || String(day); target = 'property'; }
else if (what === 'fuzz') {
  env.CB_FUZZ_CASES = env.CB_FUZZ_CASES || '20000'; env.CB_FUZZ_SEED = env.CB_FUZZ_SEED || String(day % 100000);
  env.CB_FUZZ_BUDGET_S = env.CB_FUZZ_BUDGET_S || '120';          // per target: nine targets fit the 20 minute cap
  env.CB_FUZZ_SAVE = env.CB_FUZZ_SAVE || path.join(process.cwd(), 'nightly-failures'); target = 'fuzz';
} else { console.error('usage: node scripts/run-nightly.js property|fuzz'); process.exit(2); }
console.log('nightly ' + what + ' with ' + JSON.stringify(Object.fromEntries(Object.entries(env).filter(([k]) => k.startsWith('CB_')))));
const r = spawnSync(process.execPath, ['--test', '--test-concurrency=1', path.join(__dirname, '..', 'test', target)], { stdio: 'inherit', env });
process.exit(r.status == null ? 1 : r.status);
