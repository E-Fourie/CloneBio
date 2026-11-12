// Runs the performance budgets serially and alone (Wave 0 spec 03, section 6.2): npm run test:perf
// Works the same on macOS, Windows and Linux (no shell syntax). Extra arguments are passed to node --test.
'use strict';
const { spawnSync } = require('node:child_process');
const path = require('node:path');

const env = Object.assign({}, process.env, { CB_PERF: '1' });
const r = spawnSync(process.execPath, ['--test', '--test-concurrency=1', path.join(__dirname, '..', 'test', 'perf')].concat(process.argv.slice(2)), { stdio: 'inherit', env });
process.exit(r.status == null ? 1 : r.status);
