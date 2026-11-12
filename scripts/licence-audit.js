#!/usr/bin/env node
// Licence audit (spec 05 section 9.5). Offline and fast: it reads package.json, package-lock.json, licences/inventory.json and the
// repository files, and exits non-zero when
//   - package.json `license` is not Apache-2.0, or LICENSE / RESPONSIBILITIES.md / NOTICE.md / THIRD-PARTY-NOTICES.txt are missing or not in build.files;
//   - a package in the lock file has no licence, or a shipped (production) package has a licence outside the allow-list, or has no
//     inventory item recording it (name, version and licence), or ships no licence text without a recorded exception;
//   - a file under app/js/vendor or app/js/data is not in the inventory, or a vendored file's SHA-256 changed;
//   - a data, matrix or weights item lacks its required fields, is `restricted`, or says `unknown` without a reason (a reasoned `unknown` is a warning);
//   - a model-weight file appears anywhere in the shipped folders without an inventory item;
//   - a development-only package could end up in the installer: it is a direct dependency, the build.files globs would pull in node_modules,
//     or (when a build exists in dist/) it is listed in the built app.asar;
//   - THIRD-PARTY-NOTICES.txt differs from what scripts/gen-notices.js makes (checked when node_modules is installed).
// Usage: node scripts/licence-audit.js [--root <dir>] [--summary]
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

const WEIGHT_EXT = ['.onnx', '.bin', '.safetensors', '.npz', '.pt', '.pth', '.h5', '.gguf'];
const REQUIRED_BUILD_FILES = ['LICENSE', 'RESPONSIBILITIES.md', 'NOTICE.md', 'THIRD-PARTY-NOTICES.txt'];
const DATA_KINDS = new Set(['data', 'matrix', 'weights']);
const KINDS = new Set(['dependency', 'data', 'matrix', 'weights']);

const readJson = f => JSON.parse(fs.readFileSync(f, 'utf8'));
const sha256 = f => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
const exists = f => { try { return fs.existsSync(f); } catch (_) { return false; } };
const pkgName = key => key.replace(/^.*node_modules\//, '');

// An SPDX expression passes when some OR-alternative has every AND-term in `allowed`.
function expressionAllowed(expr, allowed) {
  if (typeof expr !== 'string' || !expr.trim()) return false;
  const set = new Set(allowed);
  return expr.replace(/[()]/g, ' ').split(/\s+OR\s+/i).some(alt => alt.trim().split(/\s+AND\s+/i).every(t => set.has(t.trim())));
}

// Names of the files an Electron app.asar holds (the asar header is JSON after a small pickle prefix).
function asarEntries(file) {
  const fd = fs.openSync(file, 'r');
  try {
    const head = Buffer.alloc(16);
    fs.readSync(fd, head, 0, 16, 0);
    const jsonLen = head.readUInt32LE(12);
    const buf = Buffer.alloc(jsonLen);
    fs.readSync(fd, buf, 0, jsonLen, 16);
    const tree = JSON.parse(buf.toString('utf8'));
    const out = [];
    (function walk(node, prefix) { for (const [k, v] of Object.entries(node.files || {})) { const p = prefix + k; out.push(p); if (v.files) walk(v, p + '/'); } })(tree, '');
    return out;
  } finally { fs.closeSync(fd); }
}
function findAsars(dir, depth = 0, out = []) {
  if (depth > 6 || !exists(dir)) return out;
  let ents; try { ents = fs.readdirSync(dir, { withFileTypes: true }); } catch (_) { return out; }
  for (const e of ents) {
    const p = path.join(dir, e.name);
    if (e.isFile() && e.name === 'app.asar') out.push(p);
    else if (e.isDirectory() && !e.name.endsWith('.asar') && e.name !== 'node_modules') findAsars(p, depth + 1, out);
  }
  return out;
}
function walkFiles(dir, out = []) {
  let ents; try { ents = fs.readdirSync(dir, { withFileTypes: true }); } catch (_) { return out; }
  for (const e of ents) { const p = path.join(dir, e.name); if (e.isDirectory()) walkFiles(p, out); else out.push(p); }
  return out;
}
const slug = h => h.trim().toLowerCase().replace(/[^a-z0-9 -]/g, '').replace(/ /g, '-');

function audit(opts = {}) {
  const root = path.resolve(opts.root || path.join(__dirname, '..'));
  const errors = [], warnings = [], rows = [];
  const err = m => errors.push(m), warn = m => warnings.push(m);
  let pkg, lock, inv;
  try { pkg = readJson(path.join(root, 'package.json')); } catch (e) { return { errors: ['package.json cannot be read: ' + e.message], warnings, rows }; }
  try { lock = readJson(path.join(root, 'package-lock.json')); } catch (e) { return { errors: ['package-lock.json cannot be read: ' + e.message], warnings, rows }; }
  try { inv = readJson(path.join(root, 'licences', 'inventory.json')); } catch (e) { return { errors: ['licences/inventory.json cannot be read: ' + e.message], warnings, rows }; }
  const policy = inv.policy || {};
  const allow = policy.allow || [], devAllow = (policy.devAllow || []).concat(allow);
  const vocab = new Set(policy.termsVocabulary || ['public-domain', 'permissive-attribution', 'author-own', 'restricted', 'unknown']);
  const items = Array.isArray(inv.items) ? inv.items : [];
  if (!Array.isArray(inv.items)) err('inventory.json has no items list');

  // 1. the project's own licence
  if (pkg.license !== 'Apache-2.0') err('package.json "license" must be "Apache-2.0" (it is ' + JSON.stringify(pkg.license) + ')');
  const buildFiles = (pkg.build && pkg.build.files) || [];
  for (const f of REQUIRED_BUILD_FILES) {
    if (!buildFiles.includes(f)) err(f + ' is not listed in package.json build.files, so it would not ship in the installers');
    if (!exists(path.join(root, f))) { if (f === 'THIRD-PARTY-NOTICES.txt') err('THIRD-PARTY-NOTICES.txt is missing: run node scripts/gen-notices.js'); else err(f + ' is missing from the repository'); }
  }

  // 2. inventory items are well formed
  const seen = new Set();
  for (const it of items) {
    if (!it || typeof it !== 'object') { err('an inventory item is not an object'); continue; }
    const id = it.id || '(no id)';
    if (!it.id) err('an inventory item has no id'); else if (seen.has(it.id)) err('inventory id used twice: ' + it.id); else seen.add(it.id);
    if (!KINDS.has(it.kind)) err(id + ': kind must be dependency, data, matrix or weights');
    if (typeof it.bundled !== 'boolean') err(id + ': "bundled" must be true or false');
    if (it.kind === 'weights' && it.bundled) err(id + ': model weights are not allowed (owner decision: no machine learning)');
    if (DATA_KINDS.has(it.kind)) {
      for (const k of ['files', 'source', 'terms', 'attribution']) if (!it[k] || (k === 'files' && !it.files.length)) err(id + ': missing "' + k + '"');
      if (!('checked' in it)) err(id + ': missing "checked" (an ISO date, or null when the terms were not checked)');
      else if (it.checked !== null && !(typeof it.checked === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(it.checked) && !isNaN(Date.parse(it.checked)))) err(id + ': "checked" must be an ISO date or null');
      if (it.terms && !vocab.has(it.terms)) err(id + ': terms "' + it.terms + '" is not in the vocabulary (' + [...vocab].join(', ') + ')');
      if (it.terms === 'restricted' && it.bundled) err(id + ': terms are restricted, so it cannot ship under Apache-2.0');
      if (it.terms === 'unknown') { if (!it.reason) err(id + ': terms are unknown and no reason is recorded'); else warn(id + ': terms unknown (to verify): ' + it.reason.split('. ')[0]); }
      if (it.checked === null && it.terms !== 'author-own' && it.terms !== 'unknown') warn(id + ': terms were never checked against the provider (to verify)');
      if (it.attribution) {
        const m = /^NOTICE\.md(?:#(.+))?$/.exec(it.attribution);
        if (!m) err(id + ': attribution must point into NOTICE.md');
        else if (m[1] && exists(path.join(root, 'NOTICE.md'))) {
          const heads = fs.readFileSync(path.join(root, 'NOTICE.md'), 'utf8').split(/\r?\n/).filter(l => /^#{1,6}\s/.test(l)).map(l => slug(l.replace(/^#+\s*/, '')));
          if (!heads.includes(m[1])) err(id + ': NOTICE.md has no heading "#' + m[1] + '"');
        }
      }
    } else if (it.kind === 'dependency') {
      if (!it.licence) err(id + ': missing "licence"');
      else if (it.licence === 'unknown') { if (!it.reason) err(id + ': licence unknown and no reason recorded'); else warn(id + ': licence unknown (to verify): ' + it.reason.split('. ')[0]); }
      else if (it.bundled && !it.licence.startsWith('LicenseRef-') && !expressionAllowed(it.licence, allow)) err(id + ': licence ' + it.licence + ' is not on the allow-list');
      if (!it.package && !it.files) err(id + ': needs "package" or "files"');
    }
  }

  // 3. the lock file against the policy and the inventory
  const prod = [], dev = [];
  for (const [key, v] of Object.entries(lock.packages || {})) {
    if (!key) continue;
    const name = pkgName(key), ref = name + '@' + v.version;
    const exception = items.find(i => i.kind === 'dependency' && i.package === ref && i.licence);
    let lic = v.license;
    if (!lic && exists(path.join(root, key, 'package.json'))) { try { const j = readJson(path.join(root, key, 'package.json')); lic = typeof j.license === 'string' ? j.license : j.license && j.license.type; } catch (_) { /* ignore */ } }
    if (!lic && exception) lic = exception.licence;
    const isDev = !!v.dev;
    (isDev ? dev : prod).push({ key, name, ref, lic, v, exception });
    if (!lic) { err(ref + ': no licence in the lock file or the package'); continue; }
    if (/^(UNLICENSED|SEE LICENSE)/i.test(lic) && !exception) err(ref + ': licence "' + lic + '" needs an inventory item naming exactly ' + ref);
    else if (!isDev && !expressionAllowed(lic, allow)) err(ref + ' (shipped): licence ' + lic + ' is not on the allow-list');
    else if (isDev && !expressionAllowed(lic, devAllow) && !exception) err(ref + ' (development only): licence ' + lic + ' is not allowed even for development tools');
  }
  for (const p of prod) {
    const it = items.find(i => i.kind === 'dependency' && i.package === p.ref);
    if (!it) { err(p.ref + ' ships in the installer but has no licence record in licences/inventory.json'); rows.push([p.ref, p.lic, 'NOT RECORDED']); continue; }
    if (it.licence !== p.lic) err(p.ref + ': inventory says ' + it.licence + ' but the lock file says ' + p.lic);
    if (it.bundled !== true) err(p.ref + ': it is in the production closure but the inventory says it is not bundled');
    const dir = path.join(root, p.key);
    const hasNm = exists(dir);
    if (it.licenceFile) { if (hasNm && !exists(path.join(dir, it.licenceFile))) err(p.ref + ': inventory names licence file ' + it.licenceFile + ' but it is not in the package'); }
    else {
      if (!it.exception) err(p.ref + ' ships no licence text and the inventory records no exception');
      if (hasNm) { const f = fs.readdirSync(dir).find(n => /^licen[sc]e/i.test(n)); if (f) err(p.ref + ': the package has a licence file (' + f + ') but the inventory says none; update the inventory'); }
    }
    rows.push([p.ref, p.lic, it.licenceFile || 'exception recorded']);
  }
  for (const it of items) if (it.kind === 'dependency' && it.package && it.lockPath && !(lock.packages || {})[it.lockPath]) err(it.id + ': lockPath ' + it.lockPath + ' is not in package-lock.json (inventory out of date)');

  // 4. vendored and data files
  const covered = new Map();
  for (const it of items) for (const f of it.files || []) covered.set(f, it);
  for (const dir of ['app/js/vendor', 'app/js/data']) {
    for (const f of walkFiles(path.join(root, dir))) {
      const rel = path.relative(root, f).split(path.sep).join('/');
      if (!covered.has(rel)) err(rel + ' is not in licences/inventory.json (add an item that lists it in "files")');
    }
  }
  for (const [rel, it] of covered) {
    const f = path.join(root, rel);
    if (!exists(f)) { if (!it.generated) err(it.id + ': listed file ' + rel + ' does not exist'); continue; }
    if (it.sha256 && it.files.length === 1 && sha256(f) !== it.sha256) err(it.id + ': ' + rel + ' changed (SHA-256 differs from the inventory); re-check its licence and update the inventory');
  }
  for (const dir of ['app', 'electron', 'build']) {
    for (const f of walkFiles(path.join(root, dir))) {
      const rel = path.relative(root, f).split(path.sep).join('/');
      if (WEIGHT_EXT.includes(path.extname(f).toLowerCase()) && !covered.has(rel)) err(rel + ' looks like a model-weight file and is not in the inventory (none are planned)');
    }
  }

  // 5. development packages must not reach the installer
  const devNames = new Set(dev.map(d => d.name));
  const prodNames = new Set(prod.map(p => p.name));
  for (const d of Object.keys(pkg.dependencies || {})) if (devNames.has(d) && !prodNames.has(d)) err('"' + d + '" is a development-only package but is listed in dependencies');
  for (const g of buildFiles) {
    if (typeof g === 'string' && /^!?\.?\/?(\*\*|node_modules)(\/|$)/.test(g) && !g.startsWith('!')) err('build.files entry "' + g + '" is broad enough to pull development packages into the installer');
  }
  for (const asar of findAsars(path.join(root, 'dist'))) {
    let names; try { names = asarEntries(asar); } catch (e) { warn('could not read ' + asar + ': ' + e.message); continue; }
    const hit = names.filter(n => /^node_modules\/[^/]+(\/node_modules\/[^/]+)*$/.test(n) || /^node_modules\/@[^/]+\/[^/]+$/.test(n)).map(n => n.replace(/^.*node_modules\//, '')).filter(n => devNames.has(n) && !prodNames.has(n));
    for (const n of hit) err('development-only package ' + n + ' is in ' + path.relative(root, asar));
    rows.push(['asar check', path.relative(root, asar), names.length + ' entries, ' + hit.length + ' dev-only packages']);
  }

  // 6. the generated notices match the inventory (needs the installed packages)
  if (!opts.skipNotices && exists(path.join(root, 'THIRD-PARTY-NOTICES.txt'))) {
    if (!exists(path.join(root, 'node_modules'))) warn('node_modules is not installed: the generated notices were not compared (run npm ci)');
    else {
      try {
        const want = require('./gen-notices.js').generate({ root });
        const have = fs.readFileSync(path.join(root, 'THIRD-PARTY-NOTICES.txt'), 'utf8').replace(/\r\n/g, '\n');
        if (want !== have) err('THIRD-PARTY-NOTICES.txt is out of date: run node scripts/gen-notices.js');
      } catch (e) { err('the notices could not be regenerated: ' + e.message); }
    }
  }
  return { errors, warnings, rows };
}

module.exports = { audit, expressionAllowed, asarEntries, slug };

if (require.main === module) {
  const a = process.argv.slice(2), ri = a.indexOf('--root');
  const r = audit({ root: ri >= 0 ? a[ri + 1] : undefined });
  if (a.includes('--summary')) for (const row of r.rows) console.log(row.join('\t'));
  for (const w of r.warnings) console.warn('warning: ' + w);
  for (const e of r.errors) console.error('FAIL: ' + e);
  console.log(r.errors.length ? 'licence audit failed: ' + r.errors.length + ' problem(s)' : 'licence audit passed (' + r.warnings.length + ' warning(s))');
  process.exit(r.errors.length ? 1 : 0);
}
