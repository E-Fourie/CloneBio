// Runs end-to-end scenarios against the real desktop app on this computer (not part of `node --test`).
//
//   node test/e2e/run.js [scenario name ...]      scenarios are the files in test/e2e/scenarios/ (names without .js)
//
// Each scenario has phases; each phase is one launch of the app with the same temporary app-data and Documents folders, so a restart
// can be tested. Exit code 0 when everything passed. Needs the Electron binary from node_modules (looked for upwards from here).
// `node --test` also walks this folder: these files only run when started on purpose
if (process.env.NODE_TEST_CONTEXT) return;
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync, execSync } = require('node:child_process');

function findElectron() {
  for (let dir = __dirname; ; dir = path.dirname(dir)) {
    const p = path.join(dir, 'node_modules', 'electron');
    if (fs.existsSync(path.join(p, 'index.js'))) return require(p);
    if (path.dirname(dir) === dir) throw new Error('The electron package was not found (run npm install).');
  }
}

const electron = findElectron();
const dir = path.join(__dirname, 'scenarios');
const wanted = process.argv.slice(2);
const names = fs.readdirSync(dir).filter(n => n.endsWith('.js')).map(n => n.slice(0, -3)).filter(n => !wanted.length || wanted.includes(n));
let failed = 0;
for (const name of names) {
  const file = path.join(dir, name + '.js');
  const scenario = require(file);
  const base = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-e2e-'));
  const env = Object.assign({}, process.env, { CLONEBIO_E2E_USER_DATA: path.join(base, 'userData'), CLONEBIO_E2E_DOCUMENTS: path.join(base, 'Documents'), CLONEBIO_E2E_BASE: base, ELECTRON_ENABLE_LOGGING: '' });
  if (scenario.setup) scenario.setup({ base, userData: env.CLONEBIO_E2E_USER_DATA, documents: env.CLONEBIO_E2E_DOCUMENTS });
  fs.mkdirSync(env.CLONEBIO_E2E_DOCUMENTS, { recursive: true });
  // a scenario can name an older version of the app (a git revision) for some phases: it is unpacked once and run on the same profile
  let oldRoot = null;
  if (scenario.oldApp) {
    oldRoot = path.join(base, 'old-app'); fs.mkdirSync(oldRoot);
    execSync('git archive ' + scenario.oldApp + ' electron app package.json | tar -x -C ' + JSON.stringify(oldRoot), { cwd: path.join(__dirname, '..', '..') });
  }
  for (let i = 0; i < scenario.phases.length; i++) {
    const useOld = oldRoot && scenario.oldPhases && scenario.oldPhases.includes(i);
    process.stdout.write('[' + name + ' phase ' + i + (useOld ? ' (old version)' : '') + '] ');
    // a scenario can add environment variables for each phase: scenario.env({ base, phase }) -> { NAME: value }
    const phaseEnv = Object.assign({}, env, scenario.env ? scenario.env({ base, phase: i }) : {});
    const r = spawnSync(electron, [path.join(__dirname, 'driver.js'), file, String(i)], { env: useOld ? Object.assign({}, phaseEnv, { CLONEBIO_E2E_APP_ROOT: oldRoot }) : phaseEnv, encoding: 'utf8', timeout: 120000 });
    const out = (r.stdout || '') + (r.stderr || '');
    const rows = out.split('\n'), fail = rows.findIndex(l => /^E2E FAIL/.test(l));
    // on a failure the whole message is shown (an assertion's difference follows its first line); otherwise only the result
    const line = fail >= 0 ? rows.slice(fail, fail + 30).join('\n') : rows.filter(l => /^E2E (PASS|FAIL)/.test(l) || /^Page errors/.test(l)).slice(0, 12).join('\n');
    process.stdout.write((line || out.slice(-600)) + '\n');
    if (r.status !== 0) { failed++; break; }
  }
  if (!process.env.CLONEBIO_E2E_KEEP) fs.rmSync(base, { recursive: true, force: true }); else console.log('kept ' + base);
}
process.exit(failed ? 1 : 0);
