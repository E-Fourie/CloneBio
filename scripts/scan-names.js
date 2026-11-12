// Name guard (Wave 0 spec 03, section 13): fails when a tracked text file, or a file path, contains the name of another software product.
// The list of names is not in the repository in clear: ci/name-hashes.json holds salted SHA-256 hashes only, and ci/name-allow.json lists reviewed factual uses
// (a service, a data source, a file format) by hash, with a neutral label and the exact paths they cover.
// Tokens are joined across spaces, hyphens, underscores and camelCase boundaries only, not across punctuation such as '.' or '(', so code like a.b(c) does not
// join into a name.
//   node scripts/scan-names.js            scan every tracked file (git ls-files); exit 1 with the findings
// Add a name: node scripts/name-hash.js "<name>"  (typed once on the maintainer's terminal; commit only the hash).
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFileSync } = require('node:child_process');

const ROOT = path.join(__dirname, '..');
const SKIP_DIRS = /(^|\/)(node_modules|dist|\.git|\.cache)\//;
// the guard's own data files are not scanned: the allow-list has to name the paths it covers, and some real file paths carry a name
const SKIP_FILES = /(^|\/)package-lock\.json$|^ci\/name-(allow|hashes)\.json$/;
const ALLOWED_KINDS = ['factual-service', 'factual-source', 'factual-format', 'factual-test-source', 'licence-notice'];

const hashKey = (salt, key) => crypto.createHash('sha256').update(salt + ':' + key).digest('hex');

// one alphanumeric run of the original text -> { whole, parts }: parts split at camelCase and letter/digit boundaries
function splitRun(run) {
  const parts = run.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2').replace(/([A-Za-z])(\d)/g, '$1 $2').replace(/(\d)([A-Za-z])/g, '$1 $2').toLowerCase().split(' ');
  return { whole: run.toLowerCase(), parts };
}

// Finds every key (run of 1 to 3 tokens joined with nothing) in `text` whose hash is in `hashes`. Returns [{ hash, line, col, excerpt }].
function scanText(text, cfg) {
  const out = [];
  const { salt, set, minLen, maxLen } = cfg;
  const lines = text.split('\n');
  for (let ln = 0; ln < lines.length; ln++) {
    const line = lines[ln];
    const runs = [];
    const re = /[A-Za-z0-9]+/g;
    let m;
    let prevEnd = -1;
    while ((m = re.exec(line))) { runs.push(Object.assign({ col: m.index, joined: prevEnd >= 0 && /^[ \t_-]*$/.test(line.slice(prevEnd, m.index)) }, splitRun(m[0]))); prevEnd = m.index + m[0].length; }
    if (!runs.length) continue;
    const flat = [];
    for (const r of runs) r.parts.forEach((p, i) => flat.push({ p, col: r.col, joined: i > 0 || r.joined }));
    const check = (key, col) => {
      if (key.length < minLen || key.length > maxLen) return;
      const h = hashKey(salt, key);
      if (set.has(h) && !out.some(o => o.hash === h && o.line === ln + 1 && o.col === col + 1)) out.push({ hash: h, line: ln + 1, col: col + 1, excerpt: line.slice(Math.max(0, col - 20), col + 20).trim() });
    };
    for (let i = 0; i < runs.length; i++) { let k = ''; for (let n = 0; n < 3 && i + n < runs.length; n++) { if (n && !runs[i + n].joined) break; k += runs[i + n].whole; check(k, runs[i].col); } }
    for (let i = 0; i < flat.length; i++) { let k = ''; for (let n = 0; n < 3 && i + n < flat.length; n++) { if (n && !flat[i + n].joined) break; k += flat[i + n].p; check(k, flat[i].col); } }
  }
  return out;
}

function makeConfig(hashFile) {
  const set = new Set(hashFile.entries.map(e => e.hash));
  // names are between 3 and 40 characters once joined; bounds only speed up the scan, they hide nothing
  return { salt: hashFile.salt, set, minLen: 3, maxLen: 40 };
}

const globToRegex = g => new RegExp('^' + g.replace(/[.+^${}()|[\]\\?]/g, '\\$&').replace(/\*/g, '[^/]*') + '$');

// scan({ root, files, hashes, allow }) -> { findings: [{ file, line, col, label, excerpt }], unusedAllow: [entry], badAllow: [string] }
function scan(o) {
  const cfg = makeConfig(o.hashes);
  const allow = (o.allow && o.allow.entries) || [];
  const badAllow = [];
  for (const a of allow) {
    if (!ALLOWED_KINDS.includes(a.kind)) badAllow.push('allow entry "' + a.label + '" has kind "' + a.kind + '"; allowed: ' + ALLOWED_KINDS.join(', '));
    if (!a.reviewed || !a.label) badAllow.push('allow entry needs label and reviewed date: ' + JSON.stringify(a.label));
    for (const p of a.paths || []) if (p.includes('**')) badAllow.push('allow entry "' + a.label + '": ** is not allowed in a path (' + p + ')');
  }
  const kindOf = Object.fromEntries(o.hashes.entries.map(e => [e.hash, e.kind]));
  const used = new Set();
  const findings = [];
  const covered = (hash, file) => {
    let ok = false;
    allow.forEach((a, i) => { if (a.hash === hash && (a.paths || []).some(p => p === file || (p.includes('*') && globToRegex(p).test(file)))) { used.add(i); ok = true; } });
    return ok;
  };
  const labelFor = hash => { const a = allow.find(x => x.hash === hash); return a ? a.label : (kindOf[hash] || 'listed name'); };
  for (const file of o.files) {
    if (SKIP_DIRS.test(file + '/') || SKIP_FILES.test(file)) continue;
    // the path itself, one segment at a time
    for (const seg of file.split('/')) for (const f of scanText(seg, cfg)) if (!covered(f.hash, file)) findings.push({ file, line: 0, col: 0, label: labelFor(f.hash), excerpt: file });
    let buf;
    try { buf = fs.readFileSync(path.join(o.root, file)); } catch (_) { continue; }
    if (buf.subarray(0, 8192).includes(0)) continue;                          // binary
    for (const f of scanText(buf.toString('utf8'), cfg)) if (!covered(f.hash, file)) findings.push({ file, line: f.line, col: f.col, label: labelFor(f.hash), excerpt: f.excerpt });
  }
  const unusedAllow = allow.filter((a, i) => !used.has(i));
  return { findings, unusedAllow, badAllow };
}

function format(f) {
  return 'NAME GUARD: forbidden name (label: ' + f.label + ') in ' + f.file + ':' + f.line + ':' + f.col + '\n  "...' + f.excerpt.slice(0, 40) + '..."\n'
    + 'Fix: remove or reword the reference. If this is a factual file-format, service or\n'
    + 'data-source name, ask the owner to add a reviewed entry to ci/name-allow.json.';
}

function trackedFiles() { return execFileSync('git', ['ls-files', '-z'], { cwd: ROOT, encoding: 'utf8' }).split('\0').filter(Boolean); }
const load = f => JSON.parse(fs.readFileSync(path.join(ROOT, 'ci', f), 'utf8'));

function main() {
  const r = scan({ root: ROOT, files: trackedFiles(), hashes: load('name-hashes.json'), allow: load('name-allow.json') });
  for (const f of r.findings) console.error(format(f) + '\n');
  for (const a of r.unusedAllow) console.error('NAME GUARD: stale allow entry (matches nothing, delete it): ' + a.label + ' (' + a.kind + ')');
  for (const b of r.badAllow) console.error('NAME GUARD: ' + b);
  const bad = r.findings.length + r.unusedAllow.length + r.badAllow.length;
  if (bad) { console.error('NAME GUARD: ' + bad + ' problem(s).'); process.exit(1); }
  console.log('name guard: clean (' + trackedFiles().length + ' files)');
}

module.exports = { scan, scanText, makeConfig, hashKey, splitRun, format, ALLOWED_KINDS };
if (require.main === module) main();
