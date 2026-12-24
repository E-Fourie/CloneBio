// usage: electron ui-capture-real-cells-align.js <repo root> <out.png> <light|dark> <fixtures dir> <scene>
// Captures the real Cell Counter and Alignment / Sanger / trace / BAM states with the same inputs as the native demo scenes.
// Fixtures come from `AUDIT_DIR=<dir> cargo test -p clonebio-app --test audit_fixtures` (PNG pictures, .ab1 traces, JSON reads).
// Scenes: cells-empty cells-loaded cells cells-more cells-chamber | align-empty align align-global align-paste trace sanger bam bam-empty
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');
const zlib = require('node:zlib');
const { app, BrowserWindow, nativeTheme } = require('electron');
const [root, out, theme, fx, scene] = process.argv.slice(2);
app.commandLine.appendSwitch('force-device-scale-factor', '1');
const ud = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-cap-'));
app.setPath('userData', ud);
app.setPath('documents', path.join(ud, 'Documents'));
fs.mkdirSync(path.join(ud, 'Documents'), { recursive: true });
nativeTheme.themeSource = theme;
require(path.join(root, 'electron', 'main.js'));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const b64 = f => fs.readFileSync(path.join(fx, f)).toString('base64');

// a BAM file of the native demo's reads (positions, strands, mapping quality, mismatches), against the example plasmid
function writeBam(file, plasmid) {
  const { bam } = require(path.join(root, 'test', 'helpers', 'bamwriter.js'));
  const reads = JSON.parse(fs.readFileSync(path.join(fx, 'bamreads.json'), 'utf8'));
  const recs = reads.map((r, i) => {
    const seq = plasmid.slice(r.pos, r.pos + 150).split('');
    for (const [p, b] of r.mism) seq[p - r.pos] = b;
    return { refID: 0, pos: r.pos, cigar: '150M', seq: seq.join(''), flag: r.reverse ? 16 : 0, mapq: r.mapq, name: 'r' + i };
  });
  fs.writeFileSync(file, bam([{ name: 'synPUC', length: plasmid.length }], recs));
}
const { dialog } = require('electron');

app.whenReady().then(async () => {
  const win = () => BrowserWindow.getAllWindows().find(w => !w.isDestroyed() && w.webContents.getURL().includes('index.html'));
  for (let i = 0; i < 150 && !win(); i++) await sleep(100);
  const w = win();
  w.setContentSize(1280, 850);
  await sleep(1500);
  if (process.env.CAP_DEBUG) w.webContents.on('console-message', (_e, l, m) => console.log('[page]', m));
  const js = s => w.webContents.executeJavaScript(s);
  const waitFor = async (expr, ms = 20000) => { for (let t = 0; t < ms; t += 250) { if (await js(expr).catch(() => false)) return true; await sleep(250); } console.log('timeout waiting for', expr); return false; };
  const drop = (target, files) => js(`(() => { const dt = new DataTransfer();
    for (const [name, data, type] of ${JSON.stringify(files)}) { const bin = atob(data), u8 = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i); dt.items.add(new File([u8], name, { type })); }
    const t = ${target}; t.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true })); return 1; })()`);
  const set = (sel, v) => js(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.value = ${JSON.stringify(String(v))}; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return 1; })()`);
  const click = sel => js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find(x => x.offsetParent !== null); e.click(); return 1; })()`);
  const vis = sel => `[...document.querySelectorAll(${JSON.stringify(sel)})].find(x => x.offsetParent !== null)`;
  const openExample = async () => { await click('#btn-example-digest'); await sleep(2500); };
  const PNG = f => [f, b64(f), 'image/png'];

  if (scene.startsWith('cells')) {
    await click('#btn-cells'); await sleep(800);
    const cc = vis('.cc-root');
    if (scene !== 'cells-empty') {
      if (scene === 'cells-chamber') {
        await drop(cc, ['TC_001.png', 'TC_002.png', 'TC_003.png'].map(PNG)); await sleep(2500);
        await set(vis('[data-c=chamber]') ? '.cc-root [data-c=chamber]' : '', 'neubauer');
        await set('.cc-root [data-c=squares]', '1'); await set('.cc-root [data-c=dilution]', '2');
        await click('.cc-strip [data-a=all]'); await sleep(5000);
        await js(`(() => { const f = document.querySelector('.cc-strip .cc-file'); f.click(); return 1; })()`); await sleep(800);
        await click('.cc-root [data-a=area]');
        await js(`(() => { const c = document.querySelector('.cc-canvas'), r = c.getBoundingClientRect(), z = r.width / 1292, ev = (t, x, y) => c.dispatchEvent(new PointerEvent(t, { pointerId: 1, button: 0, clientX: r.left + x * z, clientY: r.top + y * z, bubbles: true }));
          ev('pointerdown', 0, 0); ev('pointermove', 646, 646); ev('pointerup', 646, 646); return 1; })()`);
        await sleep(1000);
      } else {
        await drop(cc, [PNG('nuclei-dapi.png')]); await sleep(2000);
        if (scene !== 'cells-loaded') {
          await set('.cc-root [data-k=preset]', 'nuclei'); await sleep(300);
          await set('.cc-root [data-c=dilution]', '1');
          await click('.cc-root [data-a=count]'); await sleep(4000);
        }
        if (scene === 'cells-more') await js(`document.querySelectorAll('.cc-root details').forEach(d => d.open = true); 1`);
      }
    }
  } else if (scene.startsWith('align') || scene === 'trace' || scene === 'sanger' || scene.startsWith('bam')) {
    await openExample();
    const pasteSeqs = async list => {
      await click('[data-act=togglepaste]');
      for (const [n, s] of list) {
        await set('[data-paste=name]', n); await set('[data-paste=text]', s); await click('[data-act=paste]');
        await sleep(150); await js(`(() => { const b = document.querySelector('[data-act=togglepaste]'); if (b.getAttribute('aria-expanded') !== 'true' && ${list.indexOf(list.find(x => x[0] === n)) < list.length - 1}) b.click(); return 1; })()`);
      }
    };
    if (scene === 'trace' || scene === 'sanger') {
      await drop('document', [['demo-read-F.ab1', b64('demo-read-F.ab1'), '']].concat(scene === 'sanger' ? [['demo-read-R.ab1', b64('demo-read-R.ab1'), '']] : []));
      await waitFor(`document.body.innerText.includes('demo-read-F')` + (scene === 'sanger' ? ` && document.body.innerText.includes('demo-read-R')` : ''));
      await sleep(1000);
      if (scene === 'sanger') {
        w.webContents.send('menu', 'new-sanger'); await waitFor(`!!document.querySelector('[data-act=all]')`); await sleep(500);
        await click('[data-act=all]'); await sleep(300);
        await js(`(() => { const s = document.querySelector('[data-f=ref]'); const o = [...s.options].find(x => x.value); if (o) { s.value = o.value; s.dispatchEvent(new Event('change', { bubbles: true })); } return 1; })()`);
        await click('[data-act=assemble]'); await sleep(1500);
        await click('[data-act=verify]'); await sleep(2000);
      }
    } else if (scene === 'bam' || scene === 'bam-empty') {
      const bamPath = path.join(ud, 'demo.bam');
      writeBam(bamPath, fs.readFileSync(path.join(fx, 'plasmid.txt'), 'utf8').trim());
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [bamPath] });
      await click('#btn-align'); await waitFor(`!!document.querySelector('[data-top=bam]')`); await click('[data-top=bam]'); await waitFor(`!!document.querySelector('[data-makeref]')`); await sleep(500);
      if (scene === 'bam') { await js(`(() => { const b = document.querySelector('[data-makeref]'); b.click(); return 1; })()`); await waitFor(`!!document.querySelector('.bv-canvas')`); await sleep(1500); }
    } else {
      await click('#btn-align'); await sleep(1200);
      if (scene === 'align' || scene === 'align-global' || scene === 'align-paste') {
        const list = JSON.parse(fs.readFileSync(path.join(fx, scene === 'align-global' ? 'align-global.json' : 'align-reads.json'), 'utf8'));
        if (scene === 'align-global') await set('[data-how]', 'global');
        await js(`window.__list = ${JSON.stringify(list)}; 1`);
        for (let i = 0; i < list.length; i++) {
          if (!await js(`!!document.querySelector('[data-paste=name]')`)) await click('[data-act=togglepaste]');
          await set('[data-paste=name]', list[i][0]); await set('[data-paste=text]', list[i][1]); await click('[data-act=paste]'); await sleep(150);
        }
        if (scene === 'align-paste') { await click('[data-act=togglepaste]'); }
        else {
          if (scene === 'align') await js(`(() => { const c = document.querySelector('[data-pick][data-pick^="t"]'); if (c && !c.checked) c.click(); return 1; })()`);
          await sleep(300); await click('[data-act=run]'); await sleep(3000);
          if (scene === 'align-global') { await click('[data-act=tree]'); await sleep(1500); }
        }
      }
    }
  }
  let img = await w.webContents.capturePage();
  if (img.getSize().width !== 1280) img = img.resize({ width: 1280, height: 850, quality: 'best' });
  fs.writeFileSync(out, img.toPNG());
  console.log('captured', out, img.getSize());
  process.exit(0);
});
