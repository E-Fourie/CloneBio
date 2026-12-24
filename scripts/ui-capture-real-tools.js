// usage: electron ui-capture-real-tools.js <repo root> <out dir> <light|dark> <primers|blast|transfer|cloning>
// one scenario per launch, so no state leaks between them
// Captures the real app's tools panes (Primers, Protein, Features/transfer, BLAST) and the Cloning wizards, one PNG per state.
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');
const { app, BrowserWindow, nativeTheme } = require('electron');
const [root, outDir, theme, scenario] = process.argv.slice(2);
const ud = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-cap-'));
app.setPath('userData', ud);
app.setPath('documents', path.join(ud, 'Documents'));
fs.mkdirSync(path.join(ud, 'Documents'), { recursive: true });
fs.mkdirSync(outDir, { recursive: true });
nativeTheme.themeSource = theme;
require(path.join(root, 'electron', 'main.js'));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const VIS = "const vis = s => [...document.querySelectorAll(s)].find(e => e.offsetParent !== null);";
app.whenReady().then(async () => {
  const win = () => BrowserWindow.getAllWindows().find(w => !w.isDestroyed() && w.webContents.getURL().includes('index.html'));
  for (let i = 0; i < 150 && !win(); i++) await sleep(100);
  const w = win();
  w.setContentSize(1280, 850);
  await sleep(1500);
  const js = code => w.webContents.executeJavaScript('(() => {' + VIS + code + '; return 1; })()');
  const shot = async name => { await sleep(900); const img = await w.webContents.capturePage(); fs.writeFileSync(path.join(outDir, `${name}-${theme}.png`), img.toPNG()); console.log('captured', name); };
  const tab = async id => { for (let i = 0; i < 3; i++) { const on = await w.webContents.executeJavaScript(`(() => { const b = [...document.querySelectorAll('.wb-tab.active')].find(e => e.offsetParent !== null); return b ? b.dataset.tab : '' })()`); if (on === id) return; await js(`vis('.wb-tab[data-tab="${id}"]').click()`); await sleep(400); } };
  const sub = async id => { for (let i = 0; i < 4; i++) { await js(`vis('.pp-subtabs [data-sub="${id}"]').click()`); await sleep(350); const on = await w.webContents.executeJavaScript(`(() => { const b = [...document.querySelectorAll('.pp-subtabs button.active')].find(e => e.offsetParent !== null); return b ? b.dataset.sub : '' })()`); if (on === id) return; } console.log('sub tab did not switch to', id); };
  const tall = () => js("vis('.wb-dock').style.setProperty('--dock-h', '600px')");
  const click = sel => js(`vis(${JSON.stringify(sel)}).click()`);
  const rowClick = key => js(`const r = [...document.querySelectorAll('tr[data-fid]')].find(r => r.cells[0].textContent.trim() === ${JSON.stringify(key)} || r.cells[1].textContent.trim() === ${JSON.stringify(key)}); r.click()`);
  const selectAll = () => js("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', metaKey: true, ctrlKey: true, bubbles: true, cancelable: true }))");
  if (scenario === 'primers') {
    await js("document.getElementById('btn-example-digest').click()"); await sleep(2500);
  await tab('primers'); await shot('primers-short');
  await tall(); await shot('primers');
  await sub('pcr'); await shot('primers-pcr');
  await sub('design'); await shot('primers-design');
  await sub('mut'); await shot('primers-mut');
  await tab('protein'); await shot('protein');
  await tab('features'); await shot('features');
  // selections: the MCS feature (1101..1157) and the synR CDS
  await rowClick('MCS'); await sleep(300);
  await tab('primers'); await sub('design'); await shot('primers-design-sel');
  await click('[data-act="design"]'); await sleep(1500); await shot('primers-design-result');
  await sub('mut'); await shot('primers-mut-sel');
  await sub('design');
  await click('[data-act="use-pair"]'); await sleep(800);
  await sub('list'); await shot('primers-list');
  await sub('pcr'); await shot('primers-pcr-primers');
  await js(`const b = vis('[data-act="spec-check"]'); b && b.click()`); await sleep(800); await shot('primers-pcr-spec');
  await tab('features'); await rowClick('CDS'); await sleep(300);
  await tab('protein'); await shot('protein-sel');
  await js(`const b = vis('.pp'); b && b.scrollBy(0, 500)`); await shot('protein-sel-2');
  await js(`const b = vis('.pp'); b && b.scrollBy(0, 700)`); await shot('protein-sel-3');
  await js(`const b = vis('.pp'); b && b.scrollBy(0, 700)`); await shot('protein-sel-4');
  await js(`const b = vis('.pp'); b && b.scrollBy(0, 700)`); await shot('protein-sel-5');
  } else if (scenario === 'blast') {
    await js("document.getElementById('btn-example-digest').click()"); await sleep(2500);
  // BLAST with a stubbed search
  const fake = fs.readFileSync(path.join(root, 'scripts', 'fixtures', 'blast-fake-hits.json'), 'utf8');
  await tall();
  await js(`const f = ${fake}; f.query = {}; window.CloneBioHost.blast.run = async () => JSON.parse(JSON.stringify(f))`);
  await js(`document.querySelectorAll('.wb-tab[data-tab="blast"]').forEach(b => { b.hidden = false; })`); await tab('blast'); await tall(); await shot('blast');
  await click('[data-bl="run"]'); await sleep(800); await shot('blast-results');
  await js(`vis('.bl-hit').click()`); await sleep(300); await shot('blast-results-open');
  } else if (scenario === 'transfer') {
    await js("document.getElementById('btn-example-transfer').click()"); await sleep(2500);
    await js(`[...document.querySelectorAll('.sb-item')].find(e => /plasmid-variant/.test(e.textContent)).click()`); await sleep(1500);
  await tall(); await tab('features');
  await js(`document.querySelectorAll('.wb-tool').forEach(d => { d.open = true; })`); await sleep(300); await shot('transfer-open');
  await js(`const t = vis('[data-tr="go"]'); t && t.click()`); await sleep(1000); await shot('transfer-compared');
  await js(`const t = vis('.wb-tools'); t && t.scrollTo(0, 10000)`); await shot('transfer-compared-2');
  } else if (scenario === 'cloning') {
    await js("document.getElementById('btn-example-transfer').click()"); await sleep(2500);
  await js(`document.getElementById('btn-cloning').click()`); await sleep(1200);
  const scrollTo = y => js(`const s = vis('.cl-scroll') || vis('.cl'); (vis('.cl-scroll') ? vis('.cl-scroll') : document.scrollingElement).scrollTop = ${y}`);
  const methods = ['restriction', 'golden', 'overlap', 'ends', 'ligation', 'library'];
  for (const [i, m] of methods.entries()) {
    await js(`[...document.querySelectorAll('.cl-method')][${i}].click()`); await sleep(500);
    await scrollTo(0); await shot('cloning-' + m);
    await scrollTo(400); await shot('cloning-' + m + '-form');
    await js(`const b = vis('[data-run="1"]') || vis('[data-run]'); b && b.click()`); await sleep(1500);
    await scrollTo(400); await shot('cloning-' + m + '-result-a');
    await scrollTo(900); await shot('cloning-' + m + '-result-b');
    await scrollTo(1400); await shot('cloning-' + m + '-result-c');
  }
    // restriction with enzymes typed: cutting strips, pieces and products with their ring diagrams
    await js(`[...document.querySelectorAll('.cl-method')][0].click()`); await sleep(500);
    for (const [k, name] of [[0, 'EcoRI'], [1, 'EcoRI']]) {
      await js(`const i = [...document.querySelectorAll('.cl-form input[placeholder="Type an enzyme name"]')][${k}]; i.focus(); i.value = ${JSON.stringify(name)}; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))`); await sleep(300);
    }
    await js(`vis('[data-run="1"]').click()`); await sleep(1500);
    for (const [n, y] of [['a', 700], ['b', 1100], ['c', 1500], ['d', 1900]]) { await scrollTo(y); await shot('cloning-restriction-enz-' + n); }
  }
  process.exit(0);
});
