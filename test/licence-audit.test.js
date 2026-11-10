const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { audit, expressionAllowed } = require('../scripts/licence-audit.js');
const { generate: sbom } = require('../scripts/gen-sbom.js');
const { generate: notices } = require('../scripts/gen-notices.js');

const REPO = path.join(__dirname, '..');
const sha = s => require('node:crypto').createHash('sha256').update(s).digest('hex');

// A tiny repository: one shipped package, one development package, one vendored file, one data file.
function fixture(mutate) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-audit-'));
  const w = (f, t) => { fs.mkdirSync(path.dirname(path.join(dir, f)), { recursive: true }); fs.writeFileSync(path.join(dir, f), t); };
  const state = {
    pkg: { name: 'x', version: '1.0.0', license: 'Apache-2.0', dependencies: { shipped: '^1' }, devDependencies: { tool: '^1' }, build: { files: ['app/**', 'LICENSE', 'RESPONSIBILITIES.md', 'NOTICE.md', 'THIRD-PARTY-NOTICES.txt', 'package.json'] } },
    lock: { lockfileVersion: 3, packages: { '': { name: 'x' }, 'node_modules/shipped': { version: '1.0.0', license: 'MIT' }, 'node_modules/tool': { version: '2.0.0', license: 'MPL-2.0', dev: true } } },
    inv: { schema: 1, policy: { allow: ['MIT', 'ISC', 'Apache-2.0'], devAllow: ['MPL-2.0'] }, items: [
      { id: 'shipped', kind: 'dependency', package: 'shipped@1.0.0', lockPath: 'node_modules/shipped', licence: 'MIT', licenceFile: 'LICENSE', bundled: true },
      { id: 'vend', kind: 'dependency', vendored: true, package: 'vend', files: ['app/js/vendor/v.js'], sha256: sha('vendored'), licence: 'MIT', bundled: true },
      { id: 'tbl', kind: 'data', files: ['app/js/data/t.js'], source: 'a paper', terms: 'public-domain', checked: '2026-01-01', attribution: 'NOTICE.md#data', bundled: true }
    ] },
    files: { 'LICENSE': 'x', 'RESPONSIBILITIES.md': 'x', 'NOTICE.md': '# Notices\n\n## Data\n', 'THIRD-PARTY-NOTICES.txt': 'x', 'app/js/vendor/v.js': 'vendored', 'app/js/data/t.js': 'data', 'node_modules/shipped/LICENSE': 'MIT text' }
  };
  if (mutate) mutate(state);
  w('package.json', JSON.stringify(state.pkg)); w('package-lock.json', JSON.stringify(state.lock)); w('licences/inventory.json', JSON.stringify(state.inv));
  for (const [f, t] of Object.entries(state.files)) w(f, t);
  return dir;
}
const run = (mutate, opts) => { const dir = fixture(mutate); try { return audit(Object.assign({ root: dir, skipNotices: true }, opts)); } finally { fs.rmSync(dir, { recursive: true, force: true }); } };
const has = (r, re) => r.errors.some(e => re.test(e));

test('the fixture repository passes', () => { const r = run(); assert.deepEqual(r.errors, []); });

test('the real repository passes the audit', () => {
  const r = audit({ root: REPO });
  assert.deepEqual(r.errors, []);
  assert.ok(r.rows.length >= 16, 'every shipped package is listed');
});

test('a shipped package with no inventory record fails', () => {
  const r = run(s => { s.lock.packages['node_modules/newpkg'] = { version: '3.0.0', license: 'MIT' }; });
  assert.ok(has(r, /newpkg@3\.0\.0 ships in the installer but has no licence record/));
});
test('a lock-file package without a licence fails', () => {
  const r = run(s => { delete s.lock.packages['node_modules/shipped'].license; s.inv.items = s.inv.items.filter(i => i.id !== 'shipped'); });
  assert.ok(has(r, /no licence in the lock file/));
});
test('a shipped package outside the allow-list fails; an OR expression passes when one side is allowed', () => {
  assert.ok(has(run(s => { s.lock.packages['node_modules/shipped'].license = 'GPL-3.0-only'; s.inv.items[0].licence = 'GPL-3.0-only'; }), /not on the allow-list/));
  assert.deepEqual(run(s => { s.lock.packages['node_modules/shipped'].license = '(WTFPL OR MIT)'; s.inv.items[0].licence = '(WTFPL OR MIT)'; }).errors, []);
  assert.equal(expressionAllowed('MIT AND ISC', ['MIT']), false);
  assert.equal(expressionAllowed('UNLICENSED', ['MIT']), false);
});
test('a shipped package with no licence text needs a recorded exception', () => {
  assert.ok(has(run(s => { s.inv.items[0].licenceFile = null; delete s.files['node_modules/shipped/LICENSE']; }), /ships no licence text/));
  assert.deepEqual(run(s => { s.inv.items[0].licenceFile = null; s.inv.items[0].exception = 'package.json says MIT'; delete s.files['node_modules/shipped/LICENSE']; }).errors, []);
});
test('package.json licence must be Apache-2.0', () => {
  assert.ok(has(run(s => { s.pkg.license = 'MIT'; }), /must be "Apache-2\.0"/));
});
test('RESPONSIBILITIES.md and LICENSE must be in build.files and exist', () => {
  assert.ok(has(run(s => { s.pkg.build.files = s.pkg.build.files.filter(f => f !== 'RESPONSIBILITIES.md'); }), /RESPONSIBILITIES\.md is not listed/));
  assert.ok(has(run(s => { s.pkg.build.files = s.pkg.build.files.filter(f => f !== 'LICENSE'); }), /LICENSE is not listed/));
  assert.ok(has(run(s => { delete s.files['LICENSE']; }), /LICENSE is missing/));
});
test('a vendored or data file missing from the inventory fails, and a changed vendored file fails', () => {
  assert.ok(has(run(s => { s.files['app/js/vendor/other.js'] = 'x'; }), /app\/js\/vendor\/other\.js is not in licences\/inventory\.json/));
  assert.ok(has(run(s => { s.files['app/js/data/new.js'] = 'x'; }), /app\/js\/data\/new\.js is not in licences\/inventory\.json/));
  assert.ok(has(run(s => { s.files['app/js/vendor/v.js'] = 'edited'; }), /changed \(SHA-256 differs/));
});
test('data items: unknown terms need a reason, restricted terms fail, weights fail', () => {
  const unknown = run(s => { s.inv.items[2].terms = 'unknown'; });
  assert.ok(has(unknown, /unknown and no reason/));
  const withReason = run(s => { s.inv.items[2].terms = 'unknown'; s.inv.items[2].reason = 'not confirmed'; });
  assert.deepEqual(withReason.errors, []);
  assert.ok(withReason.warnings.some(w => /terms unknown/.test(w)));
  assert.ok(has(run(s => { s.inv.items[2].terms = 'restricted'; }), /restricted/));
  assert.ok(has(run(s => { s.inv.items[2].terms = 'made-up'; }), /not in the vocabulary/));
  assert.ok(has(run(s => { s.inv.items[2].attribution = 'NOTICE.md#nowhere'; }), /no heading "#nowhere"/));
  assert.ok(has(run(s => { s.files['app/model.onnx'] = 'x'; }), /model-weight file/));
});
test('a development-only package must not be a dependency or be pulled in by a broad build.files glob', () => {
  assert.ok(has(run(s => { s.pkg.dependencies.tool = '^1'; }), /development-only package but is listed in dependencies/));
  assert.ok(has(run(s => { s.pkg.build.files.push('node_modules/**'); }), /broad enough/));
});

// Build a minimal app.asar: 4, header pickle size, payload size, string length, then the JSON header.
function writeAsar(file, tree) {
  const json = Buffer.from(JSON.stringify({ files: tree }));
  const head = Buffer.alloc(16);
  head.writeUInt32LE(4, 0); head.writeUInt32LE(json.length + 8, 4); head.writeUInt32LE(json.length + 4, 8); head.writeUInt32LE(json.length, 12);
  fs.writeFileSync(file, Buffer.concat([head, json]));
}
test('a development-only package inside a built app.asar fails', () => {
  const entry = { size: 1, offset: '0' };
  const dir = fixture();
  try {
    fs.mkdirSync(path.join(dir, 'dist', 'mac', 'CloneBio.app', 'Contents', 'Resources'), { recursive: true });
    const asar = path.join(dir, 'dist', 'mac', 'CloneBio.app', 'Contents', 'Resources', 'app.asar');
    writeAsar(asar, { node_modules: { files: { shipped: { files: { 'index.js': entry } } } } });
    assert.deepEqual(audit({ root: dir, skipNotices: true }).errors, []);
    writeAsar(asar, { node_modules: { files: { shipped: { files: { 'index.js': entry } }, tool: { files: { 'index.js': entry } } } } });
    const r = audit({ root: dir, skipNotices: true });
    assert.ok(has(r, /development-only package tool is in/));
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('SBOM: CycloneDX 1.6 with the app, Electron, Chromium, Node, every shipped package, vendored files and data', () => {
  const bom = sbom({ root: REPO, versions: { chromium: '1.2.3.4', node: '9.9.9' }, timestamp: '2026-01-01T00:00:00.000Z', serialNumber: 'urn:uuid:00000000-0000-4000-8000-000000000000' });
  assert.equal(bom.bomFormat, 'CycloneDX');
  assert.equal(bom.specVersion, '1.6');
  assert.match(bom.serialNumber, /^urn:uuid:[0-9a-f-]{36}$/);
  const lock = JSON.parse(fs.readFileSync(path.join(REPO, 'package-lock.json'), 'utf8'));
  const by = n => bom.components.find(c => c.name === n);
  assert.equal(by('electron').version, lock.packages['node_modules/electron'].version, 'Electron version comes from the lock file');
  assert.equal(by('chromium').version, '1.2.3.4');
  assert.equal(by('nodejs').version, '9.9.9');
  const prod = Object.entries(lock.packages).filter(([k, v]) => k && !v.dev);
  for (const [k, v] of prod) {
    const name = k.replace(/^.*node_modules\//, '');
    const c = bom.components.find(x => x.purl === 'pkg:npm/' + name + '@' + v.version);
    assert.ok(c, name + ' is listed');
    if (v.integrity) assert.equal(c.hashes[0].alg, 'SHA-512');
  }
  assert.ok(!bom.components.some(c => c.name === '@resvg/resvg-js'), 'development tools are not listed');
  assert.ok(bom.components.some(c => c.type === 'data' && c.name === 'enzymes'));
  assert.ok(bom.components.some(c => c.name === 'UTIF.js' && /^[0-9a-f]{64}$/.test(c.hashes[0].content)));
  const refs = bom.components.map(c => c['bom-ref']);
  assert.equal(new Set(refs).size, refs.length, 'bom-refs are unique');
  const known = new Set([...refs, bom.metadata.component['bom-ref']]);
  for (const d of bom.dependencies) { assert.ok(known.has(d.ref), d.ref); for (const t of d.dependsOn) assert.ok(known.has(t), 'dangling ' + t); }
  assert.ok(!JSON.stringify(bom).includes(':null'), 'no null values');
});
test('SBOM: without versions the Chromium and Node components say why', () => {
  const bom = sbom({ root: REPO });
  const c = bom.components.find(x => x.name === 'chromium');
  assert.equal(c.version, undefined);
  assert.match(c.properties[0].value, /Electron version/);
});

test('THIRD-PARTY-NOTICES.txt is current and names every shipped package', { skip: !fs.existsSync(path.join(REPO, 'node_modules', 'electron')) && 'node_modules not installed' }, () => {
  const text = notices({ root: REPO });
  assert.equal(fs.readFileSync(path.join(REPO, 'THIRD-PARTY-NOTICES.txt'), 'utf8').replace(/\r\n/g, '\n'), text);
  const lock = JSON.parse(fs.readFileSync(path.join(REPO, 'package-lock.json'), 'utf8'));
  for (const [k, v] of Object.entries(lock.packages)) if (k && !v.dev) assert.ok(text.includes(k.replace(/^.*node_modules\//, '') + '@' + v.version), k);
  assert.match(text, /Apache License/);
  assert.match(text, /lazy-val@1\.0\.5/);
});
