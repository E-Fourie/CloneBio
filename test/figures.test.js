const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const fmt = require('../app/js/core/formats.js');
const fig = require('../app/js/core/figures.js');
const S = require('../app/js/core/scene.js');
const gel = require('../app/js/core/gel.js');

const golden = path.join(__dirname, 'golden', 'seq', 'small-circular.gb');
const circ = () => fmt.parse('a.gb', fs.readFileSync(golden)).docs[0];
const texts = sc => sc.items.filter(i => i.t === 'text').map(i => i.s);
const SITES = [{ name: 'EcoRI', pos: 200, count: 1 }, { name: 'BamHI', pos: 900, count: 1 }];

function inside(sc, slack) {
  for (const it of sc.items) {
    const pts = it.t === 'rect' ? [[it.x, it.y], [it.x + it.w, it.y + it.h]] : it.t === 'line' ? [[it.x1, it.y1], [it.x2, it.y2]] : it.t === 'text' ? [[it.x, it.y]] : it.t === 'circle' ? [[it.cx - it.r, it.cy - it.r], [it.cx + it.r, it.cy + it.r]] : it.d.filter(c => c.length > 2).map(c => [c[c.length - 2], c[c.length - 1]]);
    for (const [x, y] of pts) { assert.ok(Number.isFinite(x) && Number.isFinite(y), 'finite'); assert.ok(x >= -slack && x <= sc.width + slack && y >= -slack && y <= sc.height + slack, it.t + ' at ' + x + ',' + y + ' outside ' + sc.width + 'x' + sc.height); }
  }
}

test('the circular map names every annotation and enzyme as real text, with a sentence for each shape', () => {
  const d = circ(), sc = fig.mapScene(d, { sites: SITES });
  const t = texts(sc);
  for (const f of d.features.filter(f => f.type !== 'source')) assert.ok(t.includes(f.name), f.name);
  assert.ok(t.includes('EcoRI (200)') && t.includes('BamHI (900)'));
  assert.ok(t.includes(d.name) && t.some(s => /2,657 bp/.test(s)));
  inside(sc, 4);
  assert.strictEqual(sc.items.filter(i => i.t === 'path' && i.title).length, d.features.filter(f => f.type !== 'source').length, 'one titled shape per annotation');
  assert.match(sc.description, /circular, 4 annotations, 2 enzyme sites/);
  assert.match(S.toSvg(sc), /<title>CDS synR, bases 150 to 1,000, reverse strand, 851 bases<\/title>/);
});

test('the linear map puts annotations in lanes that do not overlap, and primers on rows of their own', () => {
  const d = Object.assign(circ(), { circular: false });
  d.features.push({ id: 99, type: 'primer_bind', name: 'fwd1', strand: 1, locations: [{ from: 300, to: 322, strand: 1 }], qualifiers: {}, color: '#e4f1c4' });
  const sc = fig.mapScene(d, { sites: SITES, width: 900 });
  inside(sc, 4);
  assert.strictEqual(sc.width, 900);
  assert.ok(texts(sc).includes('fwd1'));
  const bars = sc.items.filter(i => i.t === 'path' && i.title && /synR/.test(i.title));
  assert.strictEqual(bars.length, 2);
  const ys = bars.map(b => b.d[0][2]);
  assert.notStrictEqual(ys[0], ys[1], 'the gene and the CDS are on different lanes');
  const noPrimers = fig.mapScene(d, { primers: false });
  assert.ok(!texts(noPrimers).includes('fwd1'));
});

test('the safe palette changes the fills and nothing else', () => {
  const d = circ();
  const a = fig.mapScene(d, {}), b = fig.mapScene(d, { palette: 'safe' });
  assert.strictEqual(a.items.length, b.items.length);
  assert.deepStrictEqual(texts(a), texts(b));
  const fills = sc => sc.items.filter(i => i.t === 'path' && i.title).map(i => i.fill);
  assert.notDeepStrictEqual(fills(a), fills(b));
  assert.ok(fills(b).every(c => /^#[0-9a-f]{6}$/.test(c)));
});

test('an empty sequence and a protein give a figure rather than an error', () => {
  assert.ok(fig.mapScene(fmt.makeDoc({ name: 'e', seq: '', circular: false, features: [] }), {}).items.length);
  const p = fmt.makeDoc({ name: 'prot', molecule: 'protein', seq: 'MKTAYIAKQR', circular: false, features: [] });
  assert.ok(texts(fig.mapScene(p, {})).some(s => /10 aa/.test(s)));
});

test('rows are paginated, every base is in the text, and the font shrinks only when a line is too wide', () => {
  const d = circ();
  const r = fig.rowsPages(d, { perRow: 60, complement: true });
  assert.strictEqual(r.info.rows, 45);
  assert.ok(r.pages.length >= 2 && r.info.pages === r.pages.length);
  assert.strictEqual(r.info.scaled, false);
  const bases = r.pages.map(p => p.items.filter(i => i.t === 'text' && i.font === 'mono' && i.anchor !== 'middle' && /^[ACGTacgt ]+$/.test(i.s) && i.fill === '#1c2430').map(i => i.s.replace(/ /g, '')).join('')).join('');
  assert.strictEqual(bases.toUpperCase(), d.seq.toUpperCase(), 'the top strand reads straight through');
  for (const p of r.pages) { inside(p, 4); assert.strictEqual(p.width, 794); }
  assert.ok(r.pages[0].items.some(i => i.t === 'text' && /page 1 of /.test(i.s)));
  // 200 per line cannot fit at 11 px on an A4 page
  const wide = fig.rowsPages(d, { perRow: 200 });
  assert.strictEqual(wide.info.scaled, true);
  assert.ok(wide.info.fontSize < 11 && wide.info.fontSize >= 3);
  for (const p of wide.pages) inside(p, 4);
  // amino acids are letters on the page
  const aa = r.pages.flatMap(p => p.items).filter(i => i.t === 'text' && i.anchor === 'middle' && /^[A-Z*]$/.test(i.s));
  assert.ok(aa.length > 100);
  const none = fig.rowsPages(d, { perRow: 60, translations: false });
  assert.ok(!none.pages.flatMap(p => p.items).some(i => i.t === 'text' && i.anchor === 'middle' && /^[A-Z*]$/.test(i.s)));
  assert.strictEqual(fig.rowsPages(fmt.makeDoc({ name: 'e', seq: '', circular: false, features: [] }), {}).pages.length, 1);
});

test('a gel figure has a well and a titled band for each fragment, size labels beside the ladder, and a key', () => {
  const ladder = gel.ladderLane(gel.LADDERS[0]);
  const sample = gel.withIntensity(gel.mergeBands([{ size: 2635 }, { size: 51 }, { size: 51 }]));
  const sc = fig.gelScene({ percent: 1, stain: 'white', lanes: [{ label: 'Ladder', kind: 'ladder', bands: ladder }, { label: 'Digest of a very long lane label that has to wrap onto another line of the key below the gel picture', kind: 'sample', bands: sample }] });
  inside(sc, 30);
  const titled = sc.items.filter(i => i.t === 'rect' && i.title);
  assert.strictEqual(titled.length, ladder.length + 2);
  assert.ok(titled.some(i => i.title === '51 bp (x2) · lane 1'));
  const t = texts(sc);
  assert.ok(t.includes('MW') && t.includes('1') && t.includes('15,000'));
  assert.strictEqual(sc.items.filter(i => i.t === 'rect' && i.rx === 3).length, 6, 'six wells at least');
  assert.ok(t.some(s => /simulated/.test(s)));
  assert.ok(t.filter(s => /very long lane|wrap onto|key below|picture/.test(s)).length >= 2, 'a long label wraps');
  assert.ok(Buffer.from(S.toPdf(sc)).length > 1000);
});
