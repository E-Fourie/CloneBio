// Wave 2 slice A, Q14: sequence logos and conservation. Worked by hand from R = log2(s) - (H + e), e = (s - 1) / (2 ln2 n).
const test = require('node:test');
const assert = require('node:assert');
const L = require('../app/js/core/logo.js');
const S = require('../app/js/core/scene.js');

const near = (a, b, tol) => assert.ok(Math.abs(a - b) <= (tol || 1e-9), 'got ' + a + ' expected ' + b);

test('four identical A: R is 2 bits without the correction and 2 - 3/(2 ln2 4) = 1.4590 with it', () => {
  const rows = ['A', 'A', 'A', 'A'];
  near(L.columns(rows, { correction: false })[0].bits, 2);
  near(L.columns(rows)[0].bits, 2 - 3 / (2 * Math.LN2 * 4), 1e-12);
  near(L.columns(rows)[0].bits, 1.4590, 1e-4);
  near(L.columns(rows)[0].identity, 1);
});

test('two A and two C: H is 1 bit, so R is 1 bit uncorrected and each letter is 0.5 bit tall; letters are listed small to tall', () => {
  const c = L.columns(['A', 'A', 'C', 'C'], { correction: false })[0];
  near(c.bits, 1); assert.deepStrictEqual(c.letters.map(l => [l.ch, l.freq, l.bits]), [['A', 0.5, 0.5], ['C', 0.5, 0.5]]);
  near(c.identity, 0.5);
  // 3 A and 1 C: H = -(0.75 log2 .75 + 0.25 log2 .25) = 0.811278; R = 2 - 0.811278 = 1.188722; A is 0.75 of it
  const d = L.columns(['A', 'A', 'A', 'C'], { correction: false })[0];
  near(d.bits, 2 - 0.8112781244591328, 1e-12);
  assert.deepStrictEqual(d.letters.map(l => l.ch), ['C', 'A']);
  near(d.letters[1].bits, 0.75 * d.bits, 1e-12);
});

test('gaps are left out of the frequencies and scale a mostly empty column down; an empty column is zero; protein uses log2 20', () => {
  const c = L.columns(['A', 'A', '-', '-'], { correction: false })[0];
  near(c.bits, 2 * 0.5); near(c.identity, 0.5); assert.strictEqual(c.n, 2);
  assert.strictEqual(L.columns(['-', '-'])[0].bits, 0);
  near(L.columns(['W', 'W'], { molecule: 'protein', correction: false })[0].bits, Math.log2(20), 1e-12);
  // a very varied small column cannot go below zero with the correction
  assert.strictEqual(L.columns(['A', 'C'])[0].bits, 0);
});

test('conservation lists bits and identity per column and their mean; a column range can be chosen', () => {
  const rows = ['ACGT', 'ACGA', 'ACGC', 'ACGG'];
  const c = L.conservation(rows, { correction: false });
  assert.deepStrictEqual(c.identity, [1, 1, 1, 0.25]);
  near(c.bits[0], 2); near(c.bits[3], 0); near(c.mean, (2 + 2 + 2 + 0) / 4);
  assert.strictEqual(L.columns(rows, { from: 1, to: 3 }).length, 2);
  assert.strictEqual(L.columns(rows, { from: 1, to: 3 })[0].column, 1);
});

test('bad input is refused', () => {
  assert.throws(() => L.columns([]), /at least one/);
  assert.throws(() => L.columns(['AC', 'A']), /not an alignment/);
  assert.throws(() => L.columns(['AC'], { from: 2, to: 1 }), /inside the alignment/);
});

test('the logo is a figure of text: each letter is an SVG text item, tall in proportion to its bits, with bit labels', () => {
  const sc = L.logoScene(['ACGT', 'ACGT', 'ACGT', 'ACGT'], { correction: false });
  const svg = S.toSvg(sc);
  const letters = sc.items.filter(i => i.t === 'text' && i.bold);
  assert.strictEqual(letters.length, 4);
  // 2 bits at 40 per bit = 80 px tall; the font size gives that cap height: size x 0.718 = 80
  near(letters[0].size * 0.718, 80, 1e-9);
  assert.ok(letters.every(l => l.sx > 0));
  assert.match(svg, /<text [^>]*font-weight="bold"[^>]*transform="translate/);
  assert.match(svg, />A<\/text>/); assert.match(svg, />bits<\/text>/);
  assert.ok(S.toPdf(sc).length > 300);
  assert.ok(sc.items.some(i => i.t === 'text' && i.s === '2'), 'the axis is labelled 0 to 2 bits');
});
