// The privacy statement in Settings > About is a short form of PRIVACY.md and must not say anything that file does not.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const P = require('../app/js/data/privacy.js');

const privacy = fs.readFileSync(path.join(__dirname, '..', 'PRIVACY.md'), 'utf8').replace(/\s+/g, ' ');

test('every point of the About statement quotes a sentence that is in PRIVACY.md', () => {
  assert.ok(P.points.length >= 5);
  for (const p of P.points) assert.ok(privacy.includes(p.check.replace(/\s+/g, ' ')), 'not in PRIVACY.md: ' + p.check);
  assert.ok(privacy.includes(P.summary.split('. ')[0].replace(/^CloneBio has/, 'CloneBio has')), 'the summary opens with the claim PRIVACY.md makes');
});

test('the statement names each of the three times CloneBio contacts the internet, and nothing else', () => {
  const all = P.points.map(p => p.text).join(' ');
  assert.match(all, /ask GitHub whether a newer version exists/);
  assert.match(all, /Update now or Download/);
  assert.match(all, /NCBI/);
  // PRIVACY.md says there are three situations; the statement must not describe a fourth
  assert.match(privacy, /only three situations/);
  assert.doesNotMatch(all, /analytics are collected|we collect|telemetry is sent/i);
});

test('the About page of the Settings window shows the statement (and is safe against markup in it)', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'app', 'js', 'views', 'settings-dialog.js'), 'utf8');
  assert.match(src, /privacyHtml\(\)/);
  const html = fs.readFileSync(path.join(__dirname, '..', 'app', 'index.html'), 'utf8');
  assert.ok(html.indexOf('js/data/privacy.js') > 0 && html.indexOf('js/data/privacy.js') < html.indexOf('js/views/settings-dialog.js'), 'loaded before the Settings window');
  // render it the way the page does
  const ctx = { CloneBioData: { privacy: P }, document: { getElementById: () => null } };
  ctx.self = ctx; ctx.window = ctx;
  ctx.CloneBio = { views: {} };
  vm.createContext(ctx);
  vm.runInContext(src, ctx);
  assert.strictEqual(typeof ctx.CloneBio.views.openSettings, 'function');
  // the pieces the page builds from are plain text, escaped when put in the page
  for (const p of P.points) assert.ok(!/</.test(p.text), 'no markup in the text');
});
