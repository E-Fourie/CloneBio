const test = require('node:test');
const assert = require('node:assert');
const S = require('../app/js/core/scene.js');

const scene = () => ({
  width: 300, height: 200, title: 'A (test) & <figure>', description: 'desc',
  items: [
    { t: 'rect', x: 10, y: 10, w: 100, h: 30, fill: '#a9d6f5', stroke: '#333333', rx: 4, opacity: 0.5, title: 'a box' },
    { t: 'text', x: 150, y: 100, s: 'Hello 5′ (a) \\ b', size: 14, anchor: 'middle' },
    { t: 'text', x: 20, y: 150, s: 'GATTACA', size: 11, font: 'mono' },
    { t: 'path', d: [['M', 10, 100], ...S.arc(100, 100, 50, 0, 3), ['Z']], fill: '#ff0000' },
    { t: 'line', x1: 0, y1: 0, x2: 50, y2: 50, stroke: '#000000', sw: 2, dash: [3, 2] },
    { t: 'circle', cx: 50, cy: 50, r: 10, fill: 'none', stroke: '#0000ff' }
  ]
});

test('SVG keeps text as text, escapes it, and is well formed', () => {
  const svg = S.toSvg(scene());
  assert.match(svg, /^<\?xml/);
  assert.strictEqual((svg.match(/<text /g) || []).length, 2);
  assert.ok(svg.includes('Hello 5′ (a) \\ b'), 'the text is the real text');
  assert.ok(svg.includes('A (test) &amp; &lt;figure&gt;'), 'titles are escaped');
  assert.ok(!/<image|<foreignObject/.test(svg), 'no pictures stand in for text');
  assert.match(svg, /<title>a box<\/title>/);
  assert.ok(!/NaN|undefined|Infinity/.test(svg));
  for (const tag of ['text', 'title', 'svg']) assert.strictEqual((svg.match(new RegExp('<' + tag + '[ >]', 'g')) || []).length, (svg.match(new RegExp('</' + tag + '>', 'g')) || []).length, tag);
});

test('PDF has a correct cross-reference table, one page per scene, and the text as text', () => {
  const bytes = S.toPdf([scene(), scene()]);
  const text = Buffer.from(bytes).toString('latin1');
  assert.match(text, /^%PDF-1\.4/);
  assert.match(text, /%%EOF\n$/);
  assert.strictEqual((text.match(/\/Type \/Page /g) || []).length, 2);
  assert.match(text, /\/Count 2/);
  const xref = Number(/startxref\n(\d+)/.exec(text)[1]);
  assert.strictEqual(text.slice(xref, xref + 4), 'xref');
  const entries = [...text.slice(xref).matchAll(/^(\d{10}) 00000 n $/gm)].map(m => Number(m[1]));
  assert.ok(entries.length >= 8);
  entries.forEach((off, i) => assert.ok(text.slice(off).startsWith((i + 1) + ' 0 obj'), 'object ' + (i + 1)));
  // text operators carry the words; brackets and the backslash are escaped; the prime has no plain form and is written as an apostrophe
  assert.ok(text.includes("(Hello 5' \\(a\\) \\\\ b) Tj"));
  assert.ok(text.includes('(GATTACA) Tj'));
  assert.ok(text.includes('/BaseFont /Courier'));
  for (const m of text.matchAll(/\/Length (\d+) >>\nstream\n/g)) {
    const start = m.index + m[0].length;
    assert.strictEqual(text.slice(start + Number(m[1]), start + Number(m[1]) + 10), '\nendstream');
  }
  assert.ok(!/NaN|undefined|Infinity/.test(text));
});

test('text widths follow the Helvetica metrics, and colours are made safe', () => {
  assert.strictEqual(S.textWidth('', 10, 'sans'), 0);
  assert.ok(Math.abs(S.textWidth('Hello', 10, 'sans') - (722 + 556 + 222 + 222 + 556) / 100) < 1e-9);
  assert.strictEqual(S.textWidth('ACGT', 10, 'mono'), 24);
  assert.strictEqual(S.safeColour('#abc'), '#aabbcc');
  assert.strictEqual(S.safeColour('url(javascript:1)'), '#b8bec6');
  assert.strictEqual(S.safeColour('none'), 'none');
});

test('an arc starts and ends where it should', () => {
  const d = S.arc(0, 0, 10, 0, Math.PI);
  const last = d[d.length - 1];
  assert.ok(Math.abs(last[5] - 0) < 1e-9 && Math.abs(last[6] - 10) < 1e-9, 'half a turn clockwise from the top ends at the bottom');
  assert.strictEqual(d.length, 2, 'a half turn is two quarter-turn curves');
});
