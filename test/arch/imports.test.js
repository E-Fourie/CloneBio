// Import-boundary and layer test (Wave 0 spec 03, requirements R1 to R4, R7). See test/arch/layers.json and docs/specs/wave0/03.
// To see every finding with the line to add if a reviewer accepts an exception: node test/lib/layerscan.js --explain
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const L = require('../lib/layerscan.js');

const cfg = L.loadConfig();
const result = L.analyse(cfg);
const { bad, unused } = L.applyAllow(result.findings, cfg);

const table = list => list.map(f => '  ' + [f.file, f.what, f.at, f.rule, f.note || ''].filter(Boolean).join(' : ') + '\n    allow-list line if accepted: ' + L.allowLine(f)).join('\n');

test('every file is in exactly one layer, imports follow the layer matrix, and no layer uses a banned ambient (R1 to R3)', () => {
  assert.strictEqual(bad.length, 0, 'layer violations not on the allow-list:\n' + table(bad));
});

test('the allow-list holds no entry that is no longer needed, and every entry has a reason and a step', () => {
  assert.deepStrictEqual(unused, [], 'stale allow entries (delete them): ' + JSON.stringify(unused));
  for (const a of cfg.allow) {
    assert.ok(a.file && a.why && a.until, 'allow entry needs file, why and until: ' + JSON.stringify(a));
    assert.strictEqual(['ident', 'edge', 'what'].filter(k => a[k]).length, 1, 'exactly one of ident, edge or what: ' + JSON.stringify(a));
    assert.ok(fs.existsSync(path.join(L.ROOT, a.file)), 'allow entry names a file that does not exist: ' + a.file);
  }
});

test('the scanner itself finds what it should (guards against a scanner that passes everything)', () => {
  const fake = (layer, text) => L.scanFile('app/js/core/fake.js', cfg, layer, text);
  const has = (r, id) => r.idents.some(i => i.ident === id);
  assert.ok(has(fake('core', 'const t = Date.now();'), 'Date.now'));
  assert.ok(has(fake('core', 'document.title = 1;'), 'document'));
  assert.ok(has(fake('core', "const fs = require('node:fs');"), 'require:node:fs'));
  assert.ok(!has(fake('core', "const dna = require('./dna.js');"), 'require:./dna.js'));
  assert.ok(!has(fake('core', 'function f(window) { return window + 1; }'), 'window'), 'a parameter named like a global is a local');
  assert.ok(!has(fake('core', '// document.title and Date.now() in a comment\nconst s = "localStorage";'), 'document'), 'comments and strings are not code');
  assert.ok(has(fake('ui', 'const x = root.cloneBioHost;'), '.cloneBioHost'));
  assert.ok(fake('ui', 'const CB = root.CloneBio; const d = CB.dna;').globals.some(g => g.ns === 'dna'), 'aliases are followed');
  assert.ok(fake('core', 'const a = root.CloneBio.align;').globals.some(g => g.ns === 'align'));
});

test('the layer matrix flags an edge that points the wrong way', () => {
  // a data file reading core, and core reading ui, must be reported: simulate by checking the matrix directly
  assert.ok(!cfg.may.data.includes('core'));
  assert.ok(!cfg.may.core.includes('ui'));
  assert.ok(!cfg.may.core.includes('store'));
  assert.ok(cfg.may.ui.includes('store') && cfg.may.store.includes('core'));
});

test('index.html lists every shipped script and loads what each file reads at load time earlier; there are no cycles or dead scripts', () => {
  // these rules produce findings through analyse(), so a non-empty bad list above already fails; assert on the facts directly as well
  assert.ok(result.scripts.length > 50);
  for (const s of result.scripts) assert.ok(fs.existsSync(path.join(L.ROOT, s)), 'index.html lists a missing file: ' + s);
  assert.ok(!bad.some(f => f.rule === 'cycle' || f.rule === 'dead' || /^script-order/.test(f.what)));
});

test('shipped files carry no TypeScript and the installer scripts never run tsc (R5)', () => {
  const pkg = JSON.parse(fs.readFileSync(path.join(L.ROOT, 'package.json'), 'utf8'));
  for (const k of Object.keys(pkg.scripts)) if (/^(start|dist)/.test(k)) assert.ok(!/\btsc\b/.test(pkg.scripts[k]), k + ' must not run tsc');
  const walk = d => fs.readdirSync(path.join(L.ROOT, d), { withFileTypes: true }).flatMap(e => e.isDirectory() ? walk(d + '/' + e.name) : [d + '/' + e.name]);
  for (const f of walk('app').concat(walk('electron'))) assert.ok(!/\.tsx?$/.test(f) || /\.d\.ts$/.test(f), 'no TypeScript source in shipped folders: ' + f);
});

test('the content security policy in index.html is the expected one (spec 03 risk: it must not change by accident)', () => {
  const html = fs.readFileSync(path.join(L.ROOT, 'app/index.html'), 'utf8');
  const m = /Content-Security-Policy"\s+content="([^"]+)"/.exec(html);
  assert.ok(m, 'index.html has a CSP meta tag');
  assert.strictEqual(m[1], "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none'");
});
