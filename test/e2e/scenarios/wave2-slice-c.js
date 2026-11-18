// Wave 2 slice C in the real window: the inventory of a folder (read from the files, location kept in the file), the Plate tool (a plate-reader grid, a template, a
// fitted standard curve and a concentration read off it, the biological-or-technical question), and the Cell Counter's viability and colony sections.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');

// a small ABIF file built byte by byte (as test/abif.test.js does), to open in the trace view
function abifBytes() {
  const entries = [{ name: 'PBAS', number: 2, type: 2, value: 'GATTACAGATT' }, { name: 'PCON', number: 2, type: 2, value: String.fromCharCode(60, 55, 50, 40, 30, 20, 10, 5, 3, 2, 2) }, { name: 'PLOC', number: 2, type: 4, value: [40, 70, 100, 130, 160, 190, 220, 250, 280, 310, 340] }, { name: 'FWO_', number: 1, type: 2, value: 'GATC' }]
    .concat([0, 1, 2, 3].map(k => ({ name: 'DATA', number: 9 + k, type: 4, value: Array.from({ length: 400 }, (_, i) => Math.round(1000 * Math.exp(-Math.pow((i - 40 - k * 30) / 6, 2)))) })));
  const chunks = [], placed = []; let offset = 128;
  for (const e of entries) { let d; if (e.type === 2) d = Buffer.from(e.value, 'latin1'); else { d = Buffer.alloc(e.value.length * 2); e.value.forEach((v, i) => d.writeInt16BE(v, i * 2)); } const count = e.type === 4 ? e.value.length : d.length; placed.push({ e, d, count, offset: d.length > 4 ? offset : 0 }); if (d.length > 4) { chunks.push(d); offset += d.length; } }
  const dir = Buffer.alloc(placed.length * 28);
  placed.forEach((p, i) => { const o = i * 28; dir.write(p.e.name, o, 'latin1'); dir.writeInt32BE(p.e.number, o + 4); dir.writeInt16BE(p.e.type, o + 8); dir.writeInt16BE(p.e.type === 4 ? 2 : 1, o + 10); dir.writeInt32BE(p.count, o + 12); dir.writeInt32BE(p.d.length, o + 16); if (p.d.length > 4) dir.writeInt32BE(p.offset, o + 20); else p.d.copy(dir, o + 20); });
  const head = Buffer.alloc(128); head.write('ABIF', 0, 'latin1'); head.writeInt16BE(101, 4); head.write('tdir', 6, 'latin1'); head.writeInt32BE(1, 10); head.writeInt16BE(1023, 14); head.writeInt16BE(28, 16); head.writeInt32BE(placed.length, 18); head.writeInt32BE(dir.length, 22); head.writeInt32BE(offset, 26);
  return Array.from(Buffer.concat([head, ...chunks, dir]));
}
const feat = (type, name, from, to) => ({ id: 1, type, name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: {}, color: null });
const withLocation = F.writeGenBank(F.makeDoc({ name: 'pStored', seq: 'ATGAAACCCGGGTTTTAA', circular: true, features: [feat('CDS', 'bla', 0, 18)], meta: { definition: 'plasmid in the freezer', source: { qualifiers: { clonebio_location: ['Freezer 2, box 4, B3'] }, location: '1..18', whole: true } } }));
const plain = F.writeGenBank(F.makeDoc({ name: 'pPlain', seq: 'ATGGCCATTGTAATGGGCCGCTGA', circular: false, features: [feat('promoter', 'T7 promoter', 0, 10)], meta: { definition: 'no location' } }));

// a BCA-style plate: the template puts nine standards (2 replicates) in A1:H2 and A3:A4; signal = 0.05 + 0.0004 x concentration; a sample of 600 in E5:E6
const BCA = [2000, 1500, 1000, 750, 500, 250, 125, 25, 0];
function plateText() {
  const v = {};
  BCA.forEach((c, i) => { const r = i % 8, b = Math.floor(i / 8); for (let k = 0; k < 2; k++) v[String.fromCharCode(65 + r) + (b * 2 + k + 1)] = 0.05 + 0.0004 * c; });
  v.E5 = v.E6 = 0.05 + 0.0004 * 600;
  const rows = ['', ...Array.from({ length: 12 }, (_, i) => i + 1)].join(',') + '\n';
  return 'Instrument export\n' + rows + 'ABCDEFGH'.split('').map(L => L + ',' + Array.from({ length: 12 }, (_, i) => { const w = v[L + (i + 1)]; return w === undefined ? '' : Number(w.toFixed(6)); }).join(',')).join('\n') + '\n';
}

module.exports = {
  setup({ base }) {
    const lab = path.join(base, 'lab');
    fs.mkdirSync(path.join(lab, 'sub'), { recursive: true });
    fs.writeFileSync(path.join(lab, 'stored.gb'), withLocation);
    fs.writeFileSync(path.join(lab, 'sub', 'plain.gb'), plain);
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const lab = path.join(path.dirname(dirs.userData), 'lab');

      // ── the inventory ──
      dialogs.open = () => [lab];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length >= 1");
      await run("document.querySelector('.fp-btn[data-fp=inventory]').click()");
      await waitFor("!!document.getElementById('dlg-inventory') && document.getElementById('dlg-inventory').querySelectorAll('tbody tr').length === 2");
      const rows = await run("[...document.getElementById('dlg-inventory').querySelectorAll('tbody tr')].map(tr => [...tr.children].map(td => td.textContent))");
      const stored = rows.find(r => r[1] === 'pStored'); assert.ok(stored, JSON.stringify(rows));
      assert.strictEqual(stored[4], 'Freezer 2, box 4, B3', 'the location is read from the file'); assert.match(stored[5], /CDS 1/); assert.match(stored[6], /plasmid in the freezer/);
      assert.ok(rows.some(r => r[0].replace(/\\/g, '/') === 'sub/plain.gb'), 'a file in a sub-folder is listed');
      await run("(() => { const e = document.getElementById('dlg-inventory').querySelector('[data-f=location]'); e.value = 'freezer'; e.dispatchEvent(new Event('input', { bubbles: true })); })()");
      assert.strictEqual(await run("document.getElementById('dlg-inventory').querySelectorAll('tbody tr').length"), 1, 'the location filter keeps one file');
      assert.match(await run("document.getElementById('dlg-inventory').querySelector('.inv-status').textContent"), /1 of 2 files shown/);
      const saved = [];
      dialogs.save = () => { const p = path.join(path.dirname(dirs.userData), 'inventory.csv'); saved.push(p); return p; };
      await run("document.getElementById('dlg-inventory').querySelector('[data-act=csv]').click()");
      await sleep(600);
      assert.ok(fs.existsSync(saved[0]) && /"Freezer 2, box 4, B3"/.test(fs.readFileSync(saved[0], 'utf8')), 'the CSV holds the location');
      assert.ok(!fs.existsSync(path.join(lab, '.clonebio')), 'the inventory made no hidden folder');
      assert.strictEqual(fs.readFileSync(path.join(lab, 'stored.gb'), 'utf8'), withLocation, 'the inventory changed no byte');
      await run("document.getElementById('dlg-inventory').querySelector('[data-act=close]').click()");
      await waitFor("!document.getElementById('dlg-inventory')");

      // ── a protocol card in the History tab (L4.4 ): amounts from the sequence as it is now ──
      await run("[...document.querySelectorAll('.fp-file')].find(b => b.textContent.trim().startsWith('stored.gb')).click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await sleep(800);
      await run("[...document.querySelectorAll('.wb-tab')].find(x => x.textContent.trim() === 'History').click()");
      await waitFor("!!document.querySelector('[data-side=card]')");
      await run("(() => { const s = document.querySelector('[data-side=card]'); s.value = 'template'; s.dispatchEvent(new Event('change', { bubbles: true })); })()");
      await waitFor("!!document.querySelector('[data-cf=ng]')");
      assert.match(await run("document.querySelector('[data-side=cardtext]').textContent"), /needs \"ng\"|needs .ng./, 'a card with a missing number refuses and names it');
      await run("(() => { const e = document.querySelector('[data-cf=ng]'); e.value = '1170'; e.dispatchEvent(new Event('input', { bubbles: true })); })()");
      // 18 bp x 650 g/mol = 11,700 g/mol: 1 pmol is 11.7 ng, so 1170 ng is 100 pmol
      assert.match(await run("document.querySelector('[data-side=cardtext]').textContent"), /1170 ng of pStored \(18 bp\) is 100 pmol/);
      assert.match(await run("document.querySelector('[data-side=cardtext]').textContent"), /One picomole of this construct weighs 11\.7 ng/);

      // ── the Plate tool ──
      await run("document.getElementById('btn-plate').click()");
      await waitFor("!!document.querySelector('.pl')");
      const text = plateText();
      await run(`(() => { const input = document.querySelector('.pl [data-f=file]'); const dt = new DataTransfer(); dt.items.add(new File([${JSON.stringify(text)}], 'bca.csv', { type: 'text/csv' })); input.files = dt.files; input.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await waitFor("document.querySelector('.pl .pl-grid') && /bca\\.csv: grid of 96 wells/.test(document.querySelector('.pl').textContent)");
      assert.match(await run("document.querySelector('.pl .cl-note').textContent"), /bca\.csv: grid of 96 wells/);
      assert.match(await run("document.querySelector('.pl').textContent"), /Instrument export/, 'lines before the data are shown, not dropped');
      // the template lays out the standards, UNVERIFIED and editable
      await run("(() => { const s = document.querySelector('.pl [data-f=template]'); s.value = 'bca'; s.dispatchEvent(new Event('change', { bubbles: true })); })()");
      await waitFor("/UNVERIFIED/.test(document.querySelector('.pl').textContent)");
      assert.match(await run("document.querySelector('.pl').textContent"), /Generic starting point/);
      // the sample wells
      await run("(() => { const q = n => document.querySelector('.pl [data-f=' + n + ']'); q('wells').value = 'E5:E6'; q('role').value = 'sample'; q('sample').value = 'unk'; document.querySelector('.pl [data-act=assign]').click(); })()");
      await run("document.querySelector('.pl [data-act=fit]').click()");
      await waitFor("document.querySelector('.pl .cl-product')");
      const out = await run("document.querySelector('.pl .cl-product').textContent");
      assert.match(out, /y = a0 \+ a1 x/); assert.match(out, /R² = 1/); assert.match(out, /blank \(mean of 2 wells, 0\.05\) was subtracted/);
      const sample = await run("[...document.querySelectorAll('.pl .cl-product tbody tr')].map(tr => [...tr.children].map(td => td.textContent))");
      assert.strictEqual(sample[0][0], 'unk'); assert.strictEqual(Number(sample[0][3]), 600, 'the sample reads 600');
      // replicates: no statistic until biological or technical is chosen
      assert.match(await run("document.querySelector('.pl').textContent"), /Choose biological or technical above/);
      await run("(() => { const s = document.querySelector('.pl [data-f=kind]'); s.value = 'technical'; s.dispatchEvent(new Event('change', { bubbles: true })); })()");
      await waitFor("/must not be read as an interval for a biological effect/.test(document.querySelector('.pl').textContent)");
      // a file the program does not know is refused loudly
      await run(`(() => { const input = document.querySelector('.pl [data-f=file]'); const dt = new DataTransfer(); dt.items.add(new File(['nothing,useful\\n1,2\\n'], 'x.csv')); input.files = dt.files; input.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await waitFor("document.querySelector('.pl .bl-error')");
      assert.match(await run("document.querySelector('.pl .bl-error').textContent"), /x\.csv: .*(accepted|expected)/i);

      // ── editing a base call in the trace view, with the change log (Q6.4 ) ──
      const tv = await run(`(() => {
        const CB = window.CloneBio, trace = CB.abif.parse(new Uint8Array(${JSON.stringify(abifBytes())}));
        const host = document.createElement('div'); host.style.width = '800px'; document.body.appendChild(host);
        CB.views.createTraceView(host, { trace, name: 'read', openDoc(d) { window.__opened = d; }, getReferences: () => [] });
        const key = (k) => host.querySelector('.tv-scroll').dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
        const tick = host.querySelector('[data-edit]'); tick.checked = true; tick.dispatchEvent(new Event('change', { bubbles: true }));
        key('ArrowRight'); key('t');
        const afterSet = host.querySelector('.tv-edits').textContent;
        host.querySelector('[data-edit-undo]').click();
        const afterUndo = host.querySelector('.tv-edits').textContent;
        key('t'); host.querySelector('[data-act=open-all]').click();
        const out = { afterSet, afterUndo, opened: window.__opened && window.__opened.seq };
        host.remove(); return JSON.stringify(out);
      })()`);
      const tvr = JSON.parse(tv);
      assert.match(tvr.afterSet, /1 change to the base calls/); assert.match(tvr.afterSet, /base 2: A → T/);
      assert.match(tvr.afterUndo, /1 change to the base calls \(1 undone\)/); assert.match(tvr.afterUndo, /undid change 1/);
      assert.strictEqual(tvr.opened, 'GTTTACAGATT', 'the sequence opened uses the edited calls (the second base A is now T)');

      // ── a FASTQ file in the Sanger tab: summary and barcodes, worked in a worker (Q7.2 and Q10.2 ) ──
      ctx.win.webContents.send('menu', 'new-sanger');
      await waitFor("!!document.querySelector('[data-fq=open]')");
      const rd = (n, q) => '@' + n + '\n' + q + '\n+\n' + 'I'.repeat(q.length) + '\n';
      const fq = rd('a', 'ACGTACGTTTTT') + rd('b', 'ACGTACGAAAAA') + rd('c', 'TTGGCCAAGGGG') + rd('d', 'GGGGGGGGGGGG');
      await run(`(() => { const i = document.querySelector('[data-fq=file]'), dt = new DataTransfer(); dt.items.add(new File([${JSON.stringify(fq)}], 'reads.fastq')); i.files = dt.files; i.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await waitFor("/Bases at Q30 or more/.test(document.body.textContent)");
      assert.match(await run("[...document.querySelectorAll('table')].find(t => /Bases at Q20/.test(t.textContent)).textContent"), /Reads4/);
      await run("(() => { const t = document.querySelector('[data-fq=barcodes]'); t.value = 'bc1,ACGTACG\\nbc2,TTGGCCA'; t.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('[data-fq=count]').click(); })()");
      await waitFor("/unassigned/.test(document.body.textContent)");
      const bc = await run("[...document.querySelectorAll('table')].find(t => /Barcode/.test(t.textContent)).textContent");
      assert.match(bc, /bc1ACGTACG2/); assert.match(bc, /bc2TTGGCCA1/); assert.match(bc, /unassigned1/);

      // ── the Cell Counter's new section ──
      await run("document.getElementById('btn-cells').click()");
      await waitFor("!!document.querySelector('.cc-moresec')");
      await run("document.querySelector('.cc-moresec').open = true");
      const type = (k, v) => run(`(() => { const e = document.querySelector('[data-m=${k}]'); e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
      await type('live', '90'); await type('dead', '10');
      assert.match(await run("document.querySelector('.cc-m-via').textContent"), /90\.0% viable/);
      assert.match(await run("document.querySelector('.cc-m-via').textContent"), /interval 82\.6% to 94\.5%/);
      await type('colonies', '40, 60'); await type('vol', '0.1'); await type('cfudil', '10000');
      assert.match(await run("document.querySelector('.cc-m-cfu').textContent"), /5000000 CFU per mL/);
      assert.match(await run("document.querySelector('.cc-m-cite').textContent"), /Wilson/);
      // ── several pictures: nothing counts by itself, Count and Count all do, and the mean of the counts is shown ──
      await run(`(async () => {
        const mk = async (name, n) => { const c = document.createElement('canvas'); c.width = 240; c.height = 160; const x = c.getContext('2d'); x.fillStyle = '#f4f4f4'; x.fillRect(0, 0, 240, 160); x.fillStyle = '#10b030';
          for (let i = 0; i < n; i++) { x.beginPath(); x.arc(30 + (i % 4) * 55, 40 + Math.floor(i / 4) * 60, 14, 0, 7); x.fill(); } return new File([await new Promise(r => c.toBlob(r, 'image/png'))], name, { type: 'image/png' }); };
        const dt = new DataTransfer(); dt.items.add(await mk('one.png', 4)); dt.items.add(await mk('two.png', 6));
        const i = document.querySelector('.cc-root input[type=file]'); i.files = dt.files; i.dispatchEvent(new Event('change', { bubbles: true }));
      })()`);
      await waitFor("document.querySelectorAll('.cc-file').length === 2 && !document.querySelector('[data-a=count]').disabled");
      await new Promise(r => setTimeout(r, 600));
      assert.strictEqual(await run("document.querySelector('.cc-big').textContent"), '–', 'opening a picture does not count it');
      await run("document.querySelector('[data-k=minD]').value = 10; document.querySelector('[data-k=minD]').dispatchEvent(new Event('input', { bubbles: true }))");
      await new Promise(r => setTimeout(r, 300));
      assert.strictEqual(await run("document.querySelector('.cc-big').textContent"), '–', 'a setting does not count either');
      await run("document.querySelector('[data-a=count]').click()");
      await waitFor("document.querySelector('.cc-big').textContent !== '–'");
      await run("document.querySelector('[data-k=minD]').value = 9; document.querySelector('[data-k=minD]').dispatchEvent(new Event('input', { bubbles: true }))");
      assert.match(await run("document.querySelector('.cc-sub').textContent"), /Settings changed, press Count/);
      await run("document.querySelector('.cc-strip [data-a=all]').click()");
      await waitFor("/Mean/.test(document.querySelector('.cc-sumbody').textContent) && !/not counted/.test(document.querySelector('.cc-sumtab').textContent)");
      const sum = await run("document.querySelector('.cc-sumbody').textContent");
      assert.match(sum, /n = 2/); assert.match(sum, /one\.png/); assert.match(sum, /two\.png/);
      const errors = ctx.errors.filter(e => !/Autofill|DevTools/.test(e));
      assert.deepStrictEqual(errors, [], 'no console errors: ' + errors.join(' | '));
    }
  ]
};
