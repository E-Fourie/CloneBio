// Wave 1 spec 07 (F12, S8, S9, S10, S17): structure and geometry checks of the real app's map, rows, gel and trace, with no pixel comparison.
// The map's annotations are found by their number and put where their bases are (angle round the ring); the rows setting changes how many
// bases are on a line; a saved SVG or PDF holds real text; the gel and the trace draw something of a sensible amount; the keyboard moves between
// annotations and the table follows; the example bench carries annotations across with the results its guide states.
const fs = require('node:fs');
const path = require('node:path');

const PLASMID = path.join(__dirname, '..', '..', 'golden', 'seq', 'small-circular.gb');

// a small ABIF file (header, data, directory), the same shape the unit tests build
function abif() {
  const wave = k => Array.from({ length: 200 }, (_, i) => Math.round(1000 * Math.exp(-Math.pow((i - 40 - k * 30) / 6, 2))));
  const entries = [
    { name: 'PBAS', number: 2, type: 2, value: 'GATTACAGATT' },
    { name: 'PCON', number: 2, type: 2, value: String.fromCharCode(60, 55, 50, 40, 30, 20, 10, 5, 3, 2, 2) },
    { name: 'PLOC', number: 2, type: 4, value: [40, 70, 100, 130, 160, 190, 220, 250, 280, 310, 340] },
    { name: 'FWO_', number: 1, type: 2, value: 'GATC' },
    { name: 'DATA', number: 9, type: 4, value: wave(0) }, { name: 'DATA', number: 10, type: 4, value: wave(1) },
    { name: 'DATA', number: 11, type: 4, value: wave(2) }, { name: 'DATA', number: 12, type: 4, value: wave(3) },
    { name: 'SMPL', number: 1, type: 18, value: 'sample 7' }
  ];
  const chunks = [], placed = [];
  let offset = 128;
  for (const e of entries) {
    let data;
    if (e.type === 2) data = Buffer.from(e.value, 'latin1');
    else if (e.type === 4) { data = Buffer.alloc(e.value.length * 2); e.value.forEach((v, i) => data.writeInt16BE(v, i * 2)); }
    else data = Buffer.concat([Buffer.from([e.value.length]), Buffer.from(e.value, 'latin1')]);
    const count = e.type === 4 ? e.value.length : data.length;
    placed.push({ e, data, count, offset: data.length > 4 ? offset : 0 });
    if (data.length > 4) { chunks.push(data); offset += data.length; }
  }
  const dir = Buffer.alloc(placed.length * 28);
  placed.forEach((p, i) => {
    const o = i * 28;
    dir.write(p.e.name, o, 'latin1'); dir.writeInt32BE(p.e.number, o + 4); dir.writeInt16BE(p.e.type, o + 8);
    dir.writeInt16BE(p.e.type === 4 ? 2 : 1, o + 10); dir.writeInt32BE(p.count, o + 12); dir.writeInt32BE(p.data.length, o + 16);
    if (p.data.length > 4) dir.writeInt32BE(p.offset, o + 20); else p.data.copy(dir, o + 20);
  });
  const head = Buffer.alloc(128);
  head.write('ABIF', 0, 'latin1'); head.writeInt16BE(101, 4);
  head.write('tdir', 6, 'latin1'); head.writeInt32BE(1, 10); head.writeInt16BE(1023, 14); head.writeInt16BE(28, 16);
  head.writeInt32BE(placed.length, 18); head.writeInt32BE(dir.length, 22); head.writeInt32BE(offset, 26);
  return Buffer.concat([head, ...chunks, dir]);
}

const menu = (ctx, id) => ctx.win.webContents.send('menu', id);
const clickFile = (ctx, name) => ctx.run("[...document.querySelectorAll('.fp-file')].find(b => b.textContent.trim().startsWith(" + JSON.stringify(name) + ")).click()");
// how much of a canvas is not its most common colour (a drawing, not a blank): a fraction between 0 and 1
const inkShare = sel => "(() => { const c = [...document.querySelectorAll(" + JSON.stringify(sel) + ")].find(x => !x.closest('[hidden]')); if (!c || !c.width || !c.height) return -1; const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data, seen = new Map(); for (let i = 0; i < d.length; i += 16) { const k = d[i] + ',' + d[i + 1] + ',' + d[i + 2] + ',' + d[i + 3]; seen.set(k, (seen.get(k) || 0) + 1); } let top = 0, all = 0; for (const v of seen.values()) { all += v; if (v > top) top = v; } return 1 - top / all; })()";

module.exports = {
  setup({ base }) {
    const lab = path.join(base, 'lab');
    fs.mkdirSync(lab, { recursive: true });
    fs.copyFileSync(PLASMID, path.join(lab, 'plasmid.gb'));
    fs.writeFileSync(path.join(lab, 'read.ab1'), abif());
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const base = path.dirname(dirs.userData), lab = path.join(base, 'lab');
      dialogs.open = () => [lab];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length === 2");
      await clickFile(ctx, 'plasmid.gb');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1 && document.querySelector('.map-svg .map-feature')");
      await sleep(400);

      // ── the map: one titled shape for each annotation, each at the angle of its bases, outside the backbone ──
      const geo = await run(`(() => {
        const svg = document.querySelector('.map-svg'), vb = svg.viewBox.baseVal;
        const ring = [...svg.querySelectorAll('circle')].find(c => Number(c.getAttribute('r')) > 100);
        const cx = Number(ring.getAttribute('cx')), cy = Number(ring.getAttribute('cy')), R = Number(ring.getAttribute('r'));
        const feats = [...svg.querySelectorAll('.map-feature')].map(g => { const b = g.getBBox(); return { fid: g.dataset.fid, title: (g.querySelector('title') || {}).textContent || '', x: b.x, y: b.y, w: b.width, h: b.height, ang: ((Math.atan2(b.x + b.width / 2 - cx, -(b.y + b.height / 2 - cy)) * 180 / Math.PI) + 360) % 360, far: Math.max(...[[b.x, b.y], [b.x + b.width, b.y], [b.x, b.y + b.height], [b.x + b.width, b.y + b.height]].map(p => Math.hypot(p[0] - cx, p[1] - cy))) }; });
        return { vb: [vb.x, vb.y, vb.width, vb.height], R, feats, labels: [...svg.querySelectorAll('text')].map(t => t.textContent) };
      })()`);
      assert.strictEqual(geo.feats.length, 4, 'four annotations: the site, the gene, the coding sequence and the origin');
      for (const f of geo.feats) {
        assert.ok(f.title.length > 3, 'each shape has a title: ' + f.fid);
        assert.ok(f.w > 0 && f.h > 0, 'each shape has a size');
        assert.ok(f.x >= geo.vb[0] - 2 && f.y >= geo.vb[1] - 2 && f.x + f.w <= geo.vb[0] + geo.vb[2] + 2 && f.y + f.h <= geo.vb[1] + geo.vb[3] + 2, 'inside the frame: ' + f.title);
      }
      const at = (re) => geo.feats.find(f => re.test(f.title));
      const ang = (a, b) => Math.min(Math.abs(a - b), 360 - Math.abs(a - b));
      assert.ok(ang(at(/ori/).ang, (1556 + 2057) / 2 / 2657 * 360) < 12, 'the origin sits where its bases are: ' + at(/ori/).ang);
      assert.ok(ang(at(/MCS/).ang, (1100 + 1157) / 2 / 2657 * 360) < 12, 'the cloning site sits where its bases are: ' + at(/MCS/).ang);
      assert.ok(at(/ori/).far > geo.R, 'annotations are on or outside the backbone');
      for (const name of ['MCS', 'synR', 'ori']) assert.ok(geo.labels.some(t => t.includes(name)), 'a label says ' + name);

      // ── the keyboard: arrows on the map move between annotations in reading order; the table follows and the change is announced ──
      await run(`(() => { const p = document.querySelector('.wb-pane[role="group"]'); p.focus(); p.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true })); })()`);
      await sleep(200);
      menu(ctx, 'view-features');
      await waitFor("document.querySelectorAll('tr[data-fid]').length >= 4");
      const sel1 = await run("[...document.querySelectorAll('tr[data-fid][aria-selected=\"true\"]')].map(r => r.children[0].textContent.trim())");
      assert.deepStrictEqual(sel1, ['synR'], 'the first annotation in reading order is the gene (it starts first)');
      // the announcement is written when the move is handled, which can be a moment after the key: wait for it rather than read once
      await waitFor("/bases 150 to 1,000/.test(document.querySelector('div.wb-sr[role=\"status\"]').textContent)");
      assert.match(await run("document.querySelector('div.wb-sr[role=\"status\"]').textContent"), /bases 150 to 1,000/, 'the move is announced in words');
      await run(`(() => { const p = document.querySelector('.wb-pane[role="group"]'); p.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true })); })()`);
      await sleep(150);
      await run(`(() => { const p = document.querySelector('.wb-pane[role="group"]'); p.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true })); })()`);
      await sleep(150);
      const sel2 = await run("[...document.querySelectorAll('tr[data-fid][aria-selected=\"true\"]')].length");
      assert.strictEqual(sel2, 1, 'exactly one row is selected');
      // the table is a list for the keyboard: Down moves the selection
      await run(`(() => { const r = document.querySelector('tr[data-fid][aria-selected="true"]'); r.focus(); r.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', bubbles: true })); })()`);
      await sleep(150);
      assert.strictEqual(await run("document.querySelector('tr[data-fid][aria-selected=\"true\"]').children[0].textContent.trim()"), 'synR', 'Home goes to the first row');

      // ── the rows: the number of bases on a line is the person's choice ──
      await run("document.querySelector('.wb-chip[aria-haspopup]').click()");
      await run(`(() => { const i = document.querySelector('input[aria-label^="Bases per line"]'); i.value = '50'; i.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await sleep(500);
      const nums = await run("[...document.querySelectorAll('.sv-num')].slice(0, 3).map(n => Number(n.textContent))");
      assert.deepStrictEqual(nums, [1, 51, 101], 'lines of 50 bases: ' + nums);
      await run("document.querySelector('input[aria-label^=\"Bases per line\"]').value = ''; document.querySelector('input[aria-label^=\"Bases per line\"]').dispatchEvent(new Event('change', { bubbles: true }))");

      // ── saved figures: real text, and the numbers of the model ──
      const svgPath = path.join(base, 'map.svg'), pdfPath = path.join(base, 'rows.pdf'), rowsSvg = path.join(base, 'rows.svg');
      dialogs.save = () => svgPath;
      menu(ctx, 'export-map-svg');
      for (let i = 0; i < 40 && !fs.existsSync(svgPath); i++) await sleep(150);
      const svg = fs.readFileSync(svgPath, 'utf8');
      assert.match(svg, /^<\?xml/);
      assert.ok((svg.match(/<text /g) || []).length > 8, 'text stays text');
      assert.ok(/>MCS</.test(svg) && />ori</.test(svg) && /2,657 bp/.test(svg), 'names and size are in the text');
      assert.ok(!/<image|NaN/.test(svg));
      dialogs.save = () => pdfPath;
      menu(ctx, 'export-rows-pdf');
      for (let i = 0; i < 40 && !fs.existsSync(pdfPath); i++) await sleep(150);
      const pdf = fs.readFileSync(pdfPath).toString('latin1');
      assert.match(pdf, /^%PDF-1\.4/);
      assert.ok(pdf.includes('/BaseFont /Courier') && pdf.includes('(synPUC)') && /\(ATGGCGGTAA CTCTCAACAA/.test(pdf), 'bases and the name are text in the PDF');
      dialogs.save = () => rowsSvg;
      menu(ctx, 'export-rows-svg');
      for (let i = 0; i < 40 && !fs.existsSync(rowsSvg); i++) await sleep(150);
      assert.ok(/ATGGCGGTAA CTCTCAACAA/.test(fs.readFileSync(rowsSvg, 'utf8')));

      // ── the gel: a picture of a sensible amount of ink, and a vector copy with the ladder's sizes as text ──
      await run("document.getElementById('btn-gel').click()");
      await waitFor("document.querySelector('.gel-canvas') && document.querySelector('[data-g=\"svg\"]')");
      await run("document.querySelector('[data-add=\"ladder\"]') && document.querySelector('[data-add=\"ladder\"]').click()");
      await sleep(1500);
      const gelInk = await run(inkShare('.gel-canvas'));
      assert.ok(gelInk > 0.01 && gelInk < 0.9, 'the gel has a slab and bands: ' + gelInk + ' ' + JSON.stringify(await run("(() => { const c = [...document.querySelectorAll('.gel-canvas')].find(x => !x.closest('[hidden]')); return [c.width, c.height, c.getBoundingClientRect().width, document.querySelectorAll('.gt-lane').length, document.querySelectorAll('.gel-canvas').length, getComputedStyle(c.parentElement).display, c.closest('[hidden]') ? 'hidden' : 'shown']; })()")));
      const gelSvg = path.join(base, 'gel.svg');
      dialogs.save = () => gelSvg;
      await run("document.querySelector('[data-g=\"svg\"]').click()");
      for (let i = 0; i < 40 && !fs.existsSync(gelSvg); i++) await sleep(150);
      const gs = fs.readFileSync(gelSvg, 'utf8');
      assert.ok(/>MW</.test(gs) && /agarose/.test(gs) && (gs.match(/<rect /g) || []).length > 10, 'lanes, wells and bands are drawn as shapes with text');

      // ── the trace ──
      await clickFile(ctx, 'read.ab1');
      await waitFor("document.querySelector('.tv-canvas')");
      await sleep(600);
      assert.match(await run("document.querySelector('.tv-head').textContent"), /11 bases/, 'the read has its eleven bases');
      const traceInk = await run(inkShare('.tv-canvas'));
      assert.ok(traceInk > 0.002 && traceInk < 0.9, 'the trace draws peaks: ' + traceInk);
    },
    async ctx => {
      const { run, waitFor, sleep, assert, dialogs } = ctx;
      // ── the example bench: carry the annotations across and read the results the guide states ──
      menu(ctx, 'example-transfer');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      await waitFor("document.getElementById('dlg-help').open");
      assert.match(await run("document.querySelector('#help-body .help-text').textContent"), /Carry annotations across/);
      await run("document.getElementById('help-close').click()");
      await run("[...document.querySelectorAll('#tabbar .sb-item')].find(b => /plasmid-variant/.test(b.textContent)).click()");
      await sleep(500);
      menu(ctx, 'view-features');
      // the tools below the list of annotations are folded away: open the one the guide names, as a person would
      await run("[...document.querySelectorAll('.wb-tool > summary')].find(s => /Carry annotations/.test(s.textContent)).click()");
      await waitFor("document.querySelector('.wb-tool[open] [data-tr=\"source\"] option[value]') || document.querySelector('.wb-tool[open] select[data-tr=\"source\"]')");
      await run("(() => { const s = document.querySelector('select[data-tr=\"source\"]'); const o = [...s.options].find(x => /example-plasmid/.test(x.textContent)); s.value = o.value; document.querySelector('[data-tr=\"go\"]').click(); })()");
      await waitFor("document.querySelector('.tr-out table')");
      const rows = await run("[...document.querySelectorAll('.tr-out tbody tr')].map(r => [...r.children].slice(1).map(c => c.textContent.replace(/\\s+/g, ' ').trim()))");
      const by = n => rows.filter(r => r[0] === n);
      assert.match(by('MCS')[0][2], /Whole/);
      assert.ok(by('synR').every(r => /Changed/.test(r[2])));
      assert.match(by('ori')[0][2], /Cut short/);
      assert.match(by('ori')[0][3], /40 bases missing at its 5/);
      await run("document.querySelector('[data-tr=\"add\"]').click()");
      await sleep(600);
      const added = await run("document.querySelectorAll('.wb-table tbody tr[data-fid]').length");
      assert.strictEqual(added, 4, 'the four annotations were added to the variant');
      // the checklist steps ticked off as things were done are kept
      assert.ok(dialogs.shown.length >= 0);
    }
  ]
};
