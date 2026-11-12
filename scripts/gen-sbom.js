#!/usr/bin/env node
// CycloneDX 1.6 JSON software bill of materials for one release (spec 05 section 9.3), written without any extra dependency.
// It reads package.json, package-lock.json and licences/inventory.json only, so it runs offline and without node_modules.
//   node scripts/gen-sbom.js [--out <file>] [--chromium <version>] [--node <version>]
// Default output: dist/CloneBio-<version>.cdx.json. Chromium and Node.js are fixed by the Electron version but are not in the lock file:
// pass their versions (or run under Electron, where process.versions has them); otherwise the components are listed without a version.
// Only what ships is listed (the production closure, Electron, Chromium, Node.js, vendored files, data); development packages are counted
// in a metadata property but not listed.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

const purl = (name, version) => 'pkg:npm/' + name.replace(/^@/, '%40') + '@' + version;
const hexOfIntegrity = s => { const m = /^(sha\d+)-(.+)$/.exec(s || ''); if (!m) return null; return { alg: m[1].toUpperCase().replace('SHA', 'SHA-'), content: Buffer.from(m[2], 'base64').toString('hex') }; };
const isSpdxId = s => /^[A-Za-z0-9.+-]+$/.test(s) && !/^LicenseRef-|^unknown$/i.test(s);
const licenceOf = lic => {
  if (!lic || /^unknown$/i.test(lic)) return null;
  if (/^LicenseRef-/.test(lic)) return [{ license: { name: lic } }];
  if (isSpdxId(lic)) return [{ license: { id: lic } }];
  return [{ expression: lic }];
};
const sha256File = f => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');

// Where `dep` resolves from `fromKey` in the lock file: the nearest node_modules folder that holds it, as Node does.
function resolveDep(packages, fromKey, dep) {
  let base = fromKey;
  for (;;) {
    const k = (base ? base + '/' : '') + 'node_modules/' + dep;
    if (packages[k]) return k;
    if (!base) return null;
    const i = base.lastIndexOf('/node_modules/');
    base = i >= 0 ? base.slice(0, i) : '';
  }
}

function generate(opts = {}) {
  const root = path.resolve(opts.root || path.join(__dirname, '..'));
  const pkg = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  const lock = JSON.parse(fs.readFileSync(path.join(root, 'package-lock.json'), 'utf8'));
  const inv = JSON.parse(fs.readFileSync(path.join(root, 'licences', 'inventory.json'), 'utf8'));
  const versions = Object.assign({}, process.versions && process.versions.electron ? { chromium: process.versions.chrome, node: process.versions.node } : {}, opts.versions || {});
  const packages = lock.packages || {};
  const ref = key => 'npm:' + key;

  // the production closure, walked from the app's own dependencies
  const keep = new Set(), stack = [];
  for (const d of Object.keys(pkg.dependencies || {})) { const k = resolveDep(packages, '', d); if (k) stack.push(k); }
  while (stack.length) {
    const k = stack.pop();
    if (keep.has(k)) continue;
    keep.add(k);
    const v = packages[k];
    for (const d of Object.keys(Object.assign({}, v.dependencies, v.optionalDependencies))) { const r = resolveDep(packages, k, d); if (r) stack.push(r); }
  }
  const devCount = Object.entries(packages).filter(([k, v]) => k && v.dev).length;

  const components = [], dependencies = [];
  const appRef = 'application:' + pkg.name + '@' + pkg.version;
  const electronLock = packages['node_modules/electron'];
  const platform = [];
  if (electronLock) {
    components.push({ 'bom-ref': 'platform:electron', type: 'framework', name: 'electron', version: electronLock.version, purl: purl('electron', electronLock.version), licenses: licenceOf(electronLock.license || 'MIT'), description: 'Application runtime packed into every installer. Version from package-lock.json.', externalReferences: [{ type: 'website', url: 'https://www.electronjs.org' }] });
    platform.push('platform:electron');
  }
  const chrom = { 'bom-ref': 'platform:chromium', type: 'framework', name: 'chromium', description: 'Built into Electron, with many third-party components under their own licences (LICENSES.chromium.html in the Electron distribution).', licenses: [{ license: { name: 'Chromium licences (see LICENSES.chromium.html)' } }] };
  const node = { 'bom-ref': 'platform:nodejs', type: 'framework', name: 'nodejs', description: 'Built into Electron.', licenses: licenceOf('MIT') };
  for (const [c, v] of [[chrom, versions.chromium], [node, versions.node]]) {
    if (v) c.version = String(v); else c.properties = [{ name: 'clonebio:version-note', value: 'Fixed by the Electron version; not in package-lock.json. Pass it to scripts/gen-sbom.js or run under Electron to record it.' }];
    components.push(c); platform.push(c['bom-ref']);
  }
  dependencies.push({ ref: 'platform:electron', dependsOn: ['platform:chromium', 'platform:nodejs'] });

  const direct = [];
  for (const k of [...keep].sort()) {
    const v = packages[k], name = k.replace(/^.*node_modules\//, '');
    const item = (inv.items || []).find(i => i.kind === 'dependency' && i.package === name + '@' + v.version);
    const c = { 'bom-ref': ref(k), type: 'library', name, version: v.version, scope: 'required', purl: purl(name, v.version), licenses: licenceOf(v.license || (item && item.licence)) };
    const h = hexOfIntegrity(v.integrity); if (h) c.hashes = [h];
    if (v.resolved) c.externalReferences = [{ type: 'distribution', url: v.resolved }];
    if (item && item.exception) c.properties = [{ name: 'clonebio:licence-note', value: item.exception }];
    components.push(c);
    const deps = [];
    for (const d of Object.keys(Object.assign({}, v.dependencies, v.optionalDependencies))) { const r = resolveDep(packages, k, d); if (r && keep.has(r)) deps.push(ref(r)); }
    dependencies.push({ ref: ref(k), dependsOn: deps.sort() });
    if (!/node_modules\/.*node_modules\//.test(k) && (pkg.dependencies || {})[name]) direct.push(ref(k));
  }

  // vendored files and data
  for (const it of inv.items || []) {
    if (!it.bundled || it.kind === 'dependency' && !it.vendored) continue;
    if (it.id === 'vendor-licences') continue;
    const c = { 'bom-ref': 'inventory:' + it.id, type: it.kind === 'dependency' ? 'library' : 'data', name: it.package || it.id, description: it.source || it.note || undefined };
    if (it.version && it.version !== 'n/a' && it.version !== 'unknown') c.version = it.version;
    const lic = licenceOf(it.licence);
    if (lic) c.licenses = lic;
    if (it.sha256) c.hashes = [{ alg: 'SHA-256', content: it.sha256 }];
    else if (it.files && it.files.length === 1 && fs.existsSync(path.join(root, it.files[0]))) c.hashes = [{ alg: 'SHA-256', content: sha256File(path.join(root, it.files[0])) }];
    const props = [];
    if (it.files) props.push({ name: 'clonebio:files', value: it.files.join(', ') });
    if (it.terms) props.push({ name: 'clonebio:terms', value: it.terms });
    if (it.reason) props.push({ name: 'clonebio:note', value: it.reason });
    if (it.kind !== 'dependency') props.push({ name: 'clonebio:kind', value: it.kind });
    if (props.length) c.properties = props;
    if (c.description === undefined) delete c.description;
    components.push(c);
    direct.push(c['bom-ref']);
  }

  dependencies.unshift({ ref: appRef, dependsOn: [...platform, ...direct].sort() });
  const bom = {
    bomFormat: 'CycloneDX',
    specVersion: '1.6',
    serialNumber: opts.serialNumber || 'urn:uuid:' + crypto.randomUUID(),
    version: 1,
    metadata: {
      timestamp: opts.timestamp || new Date().toISOString(),
      tools: { components: [{ type: 'application', name: 'clonebio-gen-sbom', version: pkg.version }] },
      component: { 'bom-ref': appRef, type: 'application', name: pkg.productName || pkg.name, version: pkg.version, description: pkg.description, licenses: [{ license: { id: pkg.license } }], purl: purl(pkg.name, pkg.version) },
      properties: [{ name: 'clonebio:dev-only-packages-not-listed', value: String(devCount) }]
    },
    components,
    dependencies
  };
  return JSON.parse(JSON.stringify(bom, (k, v) => (v === null ? undefined : v)));   // no nulls: CycloneDX leaves a field out instead
}

module.exports = { generate, purl, resolveDep };

if (require.main === module) {
  const a = process.argv.slice(2), arg = n => { const i = a.indexOf(n); return i >= 0 ? a[i + 1] : undefined; };
  const root = path.join(__dirname, '..');
  const pkg = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  const out = arg('--out') || path.join(root, 'dist', 'CloneBio-' + pkg.version + '.cdx.json');
  const bom = generate({ root, versions: { chromium: arg('--chromium'), node: arg('--node') } });
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, JSON.stringify(bom, null, 2) + '\n');
  console.log('wrote ' + path.relative(process.cwd(), out) + ' (' + bom.components.length + ' components)');
}
