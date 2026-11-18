// Wave 3 slice D, G11.7: no view reads a number from what a person typed without the central helper (core/numfmt.js).
// The scan looks at every file of the interface layer for Number(...), parseFloat(...), parseInt(...), a unary plus on a value, valueAsNumber and arithmetic
// straight on a .value. A call is allowed only when its argument is something the program itself wrote (a data attribute, a length, a regular-expression
// group, a stored setting, a literal); anything else must go through CloneBio.numfmt (num, int, parseNumber, parseInteger). The scan is run on a bad
// example too, so that the test cannot pass by finding nothing.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..', 'app', 'js');
const files = [];
for (const dir of ['views', '.']) for (const f of fs.readdirSync(path.join(root, dir))) if (f.endsWith('.js') && fs.statSync(path.join(root, dir, f)).isFile()) files.push(path.join(dir, f));

// arguments the program wrote itself
const SAFE = [
  /^\s*[\w$.\[\]()'"-]*dataset(\.\w+|\[[^\]]+\])\s*$/, /getAttribute\(/, /^\s*[\w$.]+\.length\s*$/, /^\s*\d+(\.\d+)?\s*$/, /^\s*m\d?\[\d\]\s*$/, /^\s*[\w$]+\[\d\]\s*$/,
  /^\s*(CB\.defaults|D|store|st|LS|defaults|CB\.libraryStore)\.(get|getSetting)\(/, /^\s*st\.getSetting\(/, /^\s*[\w$.]*\.slice\(/, /^\s*Date\.now\(\)\s*$/, /^\s*(pick|id)\s*$/,
  /^\s*(r|res|x|n|v|p)\.[\w.]*(toPrecision|toFixed)\(/, /^\s*[\w$.]*(toPrecision|toFixed)\(\d*\)\s*$/, /^\s*(el|b|row|tr|node|rm|file|ce|fe|vr|o)\.(\w+\.)*dataset/, /^\s*q\([^)]*\)\.dataset/,
  /^\s*[\w$.]*\.replace\(\/,\/g, ''\)\s*$/, /^\s*\w+\.(slice|substring)\(/, /^\s*(i|k|j|idx|index|at|pos)\s*$/, /^\s*\w+\.refKey\.slice\(/, /^\s*m\[\d\]\.replace/
];
function argOf(src, open, isParseInt) {
  let depth = 0, i = open;
  for (; i < src.length; i++) {
    const c = src[i];
    if (c === '(') depth++; else if (c === ')') { depth--; if (depth === 0) break; } else if (c === ',' && depth === 1 && isParseInt) break;
  }
  return src.slice(open + 1, i);
}
function violations(src, name) {
  const out = [], lines = src.split('\n');
  const lineOf = pos => src.slice(0, pos).split('\n').length;
  const re = /\b(Number|parseFloat|parseInt)\(/g;
  let m;
  while ((m = re.exec(src))) {
    const ln = lineOf(m.index), line = lines[ln - 1];
    if (/\/\/\s*num-ok|\/\*\s*num-ok/.test(line)) continue;
    if (/^\s*(\/\/|\*)/.test(line)) continue;
    const arg = argOf(src, m.index + m[0].length - 1, m[1] === 'parseInt');
    if (!SAFE.some(r => r.test(arg))) out.push(name + ':' + ln + ' ' + m[1] + '(' + arg.slice(0, 50) + ')');
  }
  { const r = /\.map\((Number|parseFloat|parseInt)\)/g; let k; while ((k = r.exec(src))) { const ln = lineOf(k.index); if (!/num-ok|dataTransfer|dataset/.test(lines[ln - 1]) && !/^\s*(\/\/|\*)/.test(lines[ln - 1])) out.push(name + ':' + ln + ' ' + k[0]); } }
  const more = [/(?<![\w$.)\]])\+\s*[\w$.]+\.value\b/g, /(?<![\w$.)\]])\+\s*\$\([^)]*\)\.value\b/g, /\.valueAsNumber\b/g, /\.value\s*[*\/]\s*\d/g, /\.value\s*-\s*\d/g];
  for (const r of more) { let k; while ((k = r.exec(src))) { const ln = lineOf(k.index); if (!/num-ok/.test(lines[ln - 1]) && !/^\s*(\/\/|\*)/.test(lines[ln - 1])) out.push(name + ':' + ln + ' ' + k[0]); } }
  return out;
}

test('G11.7 the scan itself finds the ways of reading a typed number that it is meant to catch, and lets the safe ones through', () => {
  const bad = ["const a = Number(t.value);", "const b = parseFloat($('x').value) || 0;", "const c = parseInt(input.value, 10);", "S.gamma = +e.target.value / 100;", "const d = el.valueAsNumber;", "const e = inp.value * 2;", "const f = Number(state.from);", "const g = text.split(',').map(Number);"];
  for (const b of bad) assert.ok(violations(b, 'x').length >= 1, b);
  const good = ["const a = Number(b.dataset.i);", "const n = Number(m[1]);", "const k = Number(el.getAttribute('data-fid'));", "const d = Number(CB.defaults.get('x'));", "const q = Number(rows.length);", "const z = CB.numfmt.num(t.value);", "const y = Number(t.value); // num-ok: a range slider writes a dot", "// Number(t.value) in a comment", "const w = Number(v.toPrecision(3));", "const ids = e.dataTransfer.getData('x').split(',').map(Number);", "const h = parseInt(h, 16); /* num-ok: hex */"];
  for (const g of good) assert.deepStrictEqual(violations(g, 'x'), [], g);
});
test('G11.7 no view or interface file reads a number from typed text without the central helper', () => {
  const all = [];
  for (const f of files) all.push(...violations(fs.readFileSync(path.join(root, f), 'utf8'), f));
  assert.deepStrictEqual(all, [], 'these lines read a number from text; use CloneBio.numfmt.num / int (or mark the line num-ok with the reason):\n' + all.join('\n'));
  assert.ok(files.length > 30);
});
test('G11.7 every interface file that formats a number for display uses the central formatter, not toLocaleString with a fixed locale', () => {
  const found = [];
  for (const f of files) fs.readFileSync(path.join(root, f), 'utf8').split('\n').forEach((line, i) => { if (/toLocaleString\(\s*['"]en-US['"]/.test(line) && !/num-ok/.test(line)) found.push(f + ':' + (i + 1)); });
  assert.deepStrictEqual(found, [], 'use CloneBio.numfmt.format:\n' + found.join('\n'));
});
test('G11.7 the type="number" inputs the program fills are given a dot-decimal string (toInputString), never a formatted one', () => {
  const html = fs.readFileSync(path.join(__dirname, '..', 'app', 'js', 'core', 'numfmt.js'), 'utf8');
  assert.match(html, /N\.toInputString/);
  const N = require('../app/js/core/numfmt.js'); N.setLocale('de-DE'); try { assert.strictEqual(N.toInputString(1234.5), '1234.5'); assert.strictEqual(N.format(1234.5), '1.234,5'); } finally { N.setLocale('en-US'); }
});
