// usage: electron ui-capture-real-gel.js <repo root> <out.png> <light|dark> <default|empty|problem|custom|hover>
// Captures the real Simulate Gel tab (example plasmid cut with EcoRI + HindIII unless the state says otherwise).
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');
const { app, BrowserWindow, nativeTheme } = require('electron');
const [root, out, theme, state] = process.argv.slice(2);
const ud = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-cap-'));
app.setPath('userData', ud);
app.setPath('documents', path.join(ud, 'Documents'));
fs.mkdirSync(path.join(ud, 'Documents'), { recursive: true });
nativeTheme.themeSource = theme;
require(path.join(root, 'electron', 'main.js'));
const sleep = ms => new Promise(r => setTimeout(r, ms));
setTimeout(() => process.exit(1), 60000);
process.on('unhandledRejection', e => { console.error(e); process.exit(1); });
app.whenReady().then(async () => {
  const win = () => BrowserWindow.getAllWindows().find(w => !w.isDestroyed() && w.webContents.getURL().includes('index.html'));
  for (let i = 0; i < 150 && !win(); i++) await sleep(100);
  const w = win();
  const js = s => w.webContents.executeJavaScript(s);
  w.setContentSize(1280, 850);
  await sleep(1500);
  await js("document.getElementById('btn-example-digest').click(); 1");
  await sleep(2500);
  w.webContents.send('menu', 'new-gel');
  await sleep(1500);
  const vis = `const vis = s => [...document.querySelectorAll(s)].find(e => e.offsetParent !== null);`;
  if (state === 'default' || state === 'hover' || state === 'problem') {
    // type the enzymes into the first DNA lane's chip box
    await js(`(() => { ${vis} const i = vis('.gt-lane input.enz-input, .gt-lane .chips input, .gt-lane [data-f=enzymes] input'); if (!i) return 0; i.focus();
      for (const n of ['EcoRI', 'HindIII']) { for (const nm of n.split(', ')) { i.value = nm; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); } } return 1; })()`);
    await sleep(800);
  }
  if (state === 'problem') {
    await js(`(() => { ${vis} vis('[data-add=sizes]').click(); return 1; })()`); await sleep(400);
    await js(`(() => { const i = [...document.querySelectorAll('input[data-f=sizes]')].pop(); i.value = 'abc 2500'; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new Event('change', { bubbles: true })); return 1; })()`); await sleep(600);
    await js(`(() => { ${vis} vis('[data-add=digest]').click(); return 1; })()`); await sleep(400);
  }
  if (state === 'empty') { await js(`(() => { ${vis} vis('[data-g=clear]').click(); return 1; })()`); await sleep(500); }
  if (state === 'custom') { await js(`(() => { ${vis} const s = document.querySelector('select[data-f=ladder]'); s.value = 'custom'; s.dispatchEvent(new Event('change', { bubbles: true })); return 1; })()`); await sleep(500); }
  await js("(document.activeElement && document.activeElement.blur && document.activeElement.blur(), 1)");
  await sleep(500);
  const img = await w.webContents.capturePage();
  fs.writeFileSync(out, img.toPNG());
  // geometry of every control, for measuring against the native app
  const geo = await js(`JSON.stringify([...document.querySelectorAll('.gt-side *, .gt-bar *, .gt-spread, .gt-note, .gt-canvas')].filter(e => e.offsetParent !== null).map(e => { const r = e.getBoundingClientRect(); return [e.tagName.toLowerCase() + (e.className && e.className.baseVal === undefined ? '.' + e.className : ''), Math.round(r.x*10)/10, Math.round(r.y*10)/10, Math.round(r.width*10)/10, Math.round(r.height*10)/10]; }))`);
  fs.writeFileSync(out.replace(/\.png$/, '.geo.json'), geo);
  console.log('captured', out, img.getSize());
  process.exit(0);
});
