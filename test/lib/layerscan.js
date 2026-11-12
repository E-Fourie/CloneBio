// Layer and import scanner (Wave 0 spec 03, section 4.3). Pure Node plus the dev-only TypeScript package, used for accurate tokens
// (comments and strings are not scanned as code). Used by test/arch/imports.test.js; run `node test/lib/layerscan.js --explain` to print every finding.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '..', '..');

function globToRegex(g) {
  let re = '';
  for (let i = 0; i < g.length; i++) {
    const c = g[i];
    if (c === '*' && g[i + 1] === '*') { re += '.*'; i++; if (g[i + 1] === '/') i++; }
    else if (c === '*') re += '[^/]*';
    else re += c.replace(/[.+^${}()|[\]\\?]/g, '\\$&');
  }
  return new RegExp('^' + re + '$');
}

function walk(dir, out) {
  for (const e of fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true })) {
    const rel = dir + '/' + e.name;
    if (e.isDirectory()) { if (e.name !== 'node_modules' && e.name !== 'vendor') walk(rel, out); }
    else if (/\.js$/.test(e.name)) out.push(rel);
  }
  return out;
}

function listFiles() { return [].concat(walk('app/js', []), walk('electron', []), walk('scripts', [])).sort(); }

function layerOf(file, cfg) {
  for (const [name, l] of Object.entries(cfg.layers)) if (l.globs.some(g => globToRegex(g).test(file))) return name;
  return null;
}

// Names bound anywhere in the file (variables, parameters, functions, classes, catch variables): a free identifier of the same name is a local, not an ambient.
function boundNames(sf) {
  const names = new Set();
  const addBinding = n => {
    if (!n) return;
    if (ts.isIdentifier(n)) names.add(n.text);
    else if (ts.isObjectBindingPattern(n) || ts.isArrayBindingPattern(n)) for (const el of n.elements) if (!ts.isOmittedExpression(el)) addBinding(el.name);
  };
  (function visit(n) {
    if (ts.isVariableDeclaration(n) || ts.isParameter(n) || ts.isBindingElement(n)) addBinding(n.name);
    else if ((ts.isFunctionDeclaration(n) || ts.isClassDeclaration(n) || ts.isFunctionExpression(n)) && n.name) names.add(n.name.text);
    ts.forEachChild(n, visit);
  })(sf);
  return names;
}

const chainText = n => ts.isIdentifier(n) ? n.text : (ts.isPropertyAccessExpression(n) ? (chainText(n.expression) || '') + '.' + n.name.text : '');
const ROOT_NAMES = new Set(['root', 'window', 'self', 'global', 'globalThis']);

function scanFile(file, cfg, layer, textOverride) {
  const text = textOverride != null ? textOverride : fs.readFileSync(path.join(ROOT, file), 'utf8');
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.ES2022, true, ts.ScriptKind.JS);
  const locals = boundNames(sf);
  const out = { file, layer, text, requires: [], loads: [], globals: [], idents: [], defines: [], aliases: {} };
  const banned = new Set(cfg.ambient[layer] || []);
  const allowedPlatform = new Set(cfg.platformGlobals || []);
  // aliases: const CB = root.CloneBio
  (function findAlias(n) {
    if (ts.isVariableDeclaration(n) && n.initializer && ts.isIdentifier(n.name)) {
      const parts = chainText(n.initializer).split('.');
      while (parts.length && ROOT_NAMES.has(parts[0])) parts.shift();
      if (parts.length === 1 && (parts[0] === 'CloneBio' || parts[0] === 'CloneBioData')) out.aliases[n.name.text] = parts[0];
    }
    ts.forEachChild(n, findAlias);
  })(sf);
  const pos = n => { const p = sf.getLineAndCharacterOfPosition(n.getStart(sf)); return (p.line + 1) + ':' + (p.character + 1); };

  (function visit(n, depth) {
    const nested = ts.isFunctionLike(n) ? depth + 1 : depth;
    if (ts.isCallExpression(n)) {
      const callee = n.expression, arg = n.arguments[0];
      if (ts.isIdentifier(callee) && callee.text === 'require') out.requires.push({ spec: arg && ts.isStringLiteral(arg) ? arg.text : null, at: pos(n) });
      if (ts.isIdentifier(callee) && callee.text === 'load' && arg && ts.isStringLiteral(arg)) out.loads.push({ name: arg.text, at: pos(n) });
    }
    if (ts.isPropertyAccessExpression(n)) {
      const parts = chainText(n).split('.');
      let kind = null, i = -1;
      const k = parts.findIndex(p => p === 'CloneBio' || p === 'CloneBioData');
      if (k >= 0) { kind = parts[k]; i = k; }
      else if (out.aliases[parts[0]]) { kind = out.aliases[parts[0]]; i = 0; }
      if (kind && parts[i + 1] && n.name.text === parts[i + 1]) {
        out.globals.push({ kind, ns: parts[i + 1], at: pos(n), depth: nested, write: ts.isBinaryExpression(n.parent) && n.parent.left === n && n.parent.operatorToken.kind === ts.SyntaxKind.EqualsToken });
      }
      if (banned.has('.' + n.name.text)) out.idents.push({ ident: '.' + n.name.text, at: pos(n) });
      const full = chainText(n);
      for (const b of banned) if (b.includes('.') && !b.startsWith('.') && full === b) out.idents.push({ ident: b, at: pos(n) });
    }
    if (ts.isIdentifier(n)) {
      const p = n.parent;
      const isPropName = (ts.isPropertyAccessExpression(p) && p.name === n) || (ts.isPropertyAssignment(p) && p.name === n) || (ts.isMethodDeclaration(p) && p.name === n) || (ts.isBindingElement(p) && p.propertyName === n);
      if (!isPropName && !locals.has(n.text) && !allowedPlatform.has(n.text) && banned.has(n.text)) out.idents.push({ ident: n.text, at: pos(n) });
    }
    ts.forEachChild(n, c => visit(c, nested));
  })(sf, 0);

  // banned module specifiers
  const reqBan = [...banned].filter(b => b.startsWith('require:')).map(b => b.slice(8));
  for (const r of out.requires) {
    if (r.spec === null || r.spec.startsWith('.')) continue;
    if (reqBan.some(b => b === '*' || b === r.spec || (b.endsWith('*') && r.spec.startsWith(b.slice(0, -1))))) out.idents.push({ ident: 'require:' + r.spec, at: r.at });
  }
  // UMD export definitions: (root.CloneBio = root.CloneBio || {}).ns = api  /  root.CloneBio.ns = ...  /  CB.ns = ...
  for (const g of out.globals) if (g.write && g.ns !== 'views') out.defines.push({ kind: g.kind, ns: g.ns });
  const re = /\(\s*root\.(CloneBio|CloneBioData)\s*=\s*root\.\1\s*\|\|\s*\{\}\s*\)\.(\w+)\s*=[^=]/g;
  let m;
  while ((m = re.exec(text))) if (!out.defines.some(d => d.kind === m[1] && d.ns === m[2])) out.defines.push({ kind: m[1], ns: m[2] });
  out.nonUmd = /^\s*window\.(CloneBioData|CloneBioLicense)\b/m.test(text);
  out.hasModuleBranch = /typeof module === ['"]object['"] && module\.exports/.test(text);
  return out;
}

function indexScripts() {
  const html = fs.readFileSync(path.join(ROOT, 'app/index.html'), 'utf8');
  const list = [];
  const re = /<script[^>]*\ssrc="([^"]+)"/g;
  let m;
  while ((m = re.exec(html))) list.push('app/' + m[1]);
  return list;
}

function analyse(cfg) {
  const files = listFiles();
  const findings = [];
  const add = (file, rule, what, at, extra) => findings.push(Object.assign({ file, rule, what, at: at || '' }, extra || {}));
  const info = {};
  for (const f of files) {
    const layer = layerOf(f, cfg);
    if (!layer) { add(f, 'R1', 'no-layer'); continue; }
    info[f] = scanFile(f, cfg, layer);
  }
  const owner = {};
  for (const f of Object.keys(info)) for (const d of info[f].defines) if (!owner[d.kind + '.' + d.ns]) owner[d.kind + '.' + d.ns] = f;
  const edges = {};
  const addEdge = (from, to, at, via) => {
    if (from === to) return;
    (edges[from] = edges[from] || new Map()).set(to, at);
    const lf = info[from].layer, lt = info[to] && info[to].layer;
    if (!lt || lt === lf) return;
    if (!(cfg.may[lf] || []).includes(lt)) add(from, 'R2', 'edge:' + to, at, { via });
  };
  for (const f of Object.keys(info)) {
    const x = info[f], dir = path.posix.dirname(f);
    for (const r of x.requires) {
      if (r.spec && r.spec.startsWith('.')) {
        let t = path.posix.normalize(dir + '/' + r.spec);
        if (!/\.js$/.test(t) && info[t + '.js']) t += '.js';
        if (info[t]) addEdge(f, t, r.at, 'require');
      }
    }
    for (const l of x.loads) { const t = dir + '/' + l.name + '.js'; if (info[t]) addEdge(f, t, l.at, 'load'); }
    for (const g of x.globals) {
      if (g.write || g.ns === 'views') continue;
      const t = owner[g.kind + '.' + g.ns];
      if (t) addEdge(f, t, g.at, g.kind + '.' + g.ns);
    }
    for (const i of x.idents) add(f, 'R3', 'ident:' + i.ident, i.at);
    if ((x.layer === 'data' || x.layer === 'core') && x.nonUmd) add(f, 'R4', 'not-umd', '', { note: 'assigns a window global and cannot load in Node' });
    else if ((x.layer === 'data' || x.layer === 'core') && !x.hasModuleBranch) add(f, 'R4', 'not-umd', '', { note: 'no module.exports branch: core and data files must load in Node' });
  }
  // script order: namespaces read while the file loads must come from a file listed earlier in index.html
  const scripts = indexScripts();
  const order = new Map(scripts.map((s, i) => [s, i]));
  for (const f of Object.keys(info)) {
    if (!order.has(f)) continue;
    for (const g of info[f].globals) {
      if (g.write || g.ns === 'views' || g.depth > 1) continue;
      const t = owner[g.kind + '.' + g.ns];
      if (t && t !== f && order.has(t) && order.get(t) > order.get(f)) add(f, 'R4', 'script-order:' + g.kind + '.' + g.ns, g.at, { note: t + ' is listed later in index.html' });
    }
  }
  // cycles
  const state = {}, stack = [];
  const dfs = f => {
    state[f] = 1; stack.push(f);
    for (const t of (edges[f] || new Map()).keys()) {
      if (state[t] === 1) add(f, 'cycle', 'cycle:' + stack.slice(stack.indexOf(t)).concat(t).join(' > '));
      else if (!state[t]) dfs(t);
    }
    stack.pop(); state[f] = 2;
  };
  for (const f of Object.keys(info)) if (!state[f]) dfs(f);
  // dead scripts: loaded by index.html, started as a worker by another file, or listed as unlisted
  const referenced = new Set(scripts);
  for (const f of Object.keys(info)) {
    if (!f.startsWith('app/js/') || referenced.has(f) || (cfg.unlisted || []).some(u => u.file === f)) continue;
    const base = path.posix.basename(f);
    if (!Object.keys(info).some(o => o !== f && info[o].text.includes(base))) add(f, 'dead', 'dead-script');
  }
  return { findings, info, owner, edges, scripts };
}

// Applies the allow-list: returns findings not covered, and allow entries that matched nothing (so the list cannot rot).
function applyAllow(findings, cfg) {
  const used = new Set();
  const bad = [];
  for (const f of findings) {
    const idx = (cfg.allow || []).findIndex(a => a.file === f.file && ((a.ident && f.what === 'ident:' + a.ident) || (a.edge && f.what === 'edge:' + a.edge) || (a.rule === f.rule && a.what === f.what)));
    if (idx >= 0) used.add(idx); else bad.push(f);
  }
  const unused = (cfg.allow || []).filter((a, i) => !used.has(i));
  return { bad, unused };
}

function allowLine(f) {
  const o = { file: f.file };
  if (f.what.startsWith('ident:')) o.ident = f.what.slice(6);
  else if (f.what.startsWith('edge:')) o.edge = f.what.slice(5);
  else { o.rule = f.rule; o.what = f.what; }
  o.why = 'REASON'; o.until = 'STEP';
  return JSON.stringify(o);
}

function loadConfig() { return JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'arch', 'layers.json'), 'utf8')); }

module.exports = { analyse, applyAllow, allowLine, loadConfig, listFiles, layerOf, scanFile, indexScripts, globToRegex, ROOT };

if (require.main === module) {
  const cfg = loadConfig();
  const r = analyse(cfg);
  const { bad, unused } = applyAllow(r.findings, cfg);
  const show = process.argv.includes('--all') ? r.findings : bad;
  for (const f of show) console.log([f.file, r.info[f.file] && r.info[f.file].layer, f.what, f.at, f.rule, f.note || ''].join(' : '));
  for (const u of unused) console.log('STALE allow entry: ' + JSON.stringify(u));
  if (process.argv.includes('--explain')) { console.log('\nAllow-list lines for the findings above, if a reviewer accepts them:'); for (const f of bad) console.log(allowLine(f)); }
  console.log(show.length + ' finding(s), ' + unused.length + ' stale allow entries');
}
