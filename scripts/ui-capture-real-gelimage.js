// usage: electron ui-capture-real-gelimage.js <repo root> <out.png> <light|dark> <picture.png> [empty|image|lanes|markup|profile]
// Captures the real Gel Image Editor with a picture dropped on the window; `lanes` also finds lanes and bands and types the labels.
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');
const { app, BrowserWindow, nativeTheme } = require('electron');
const [root, out, theme, pic, state] = process.argv.slice(2);
const ud = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-cap-'));
app.setPath('userData', ud);
app.setPath('documents', path.join(ud, 'Documents'));
fs.mkdirSync(path.join(ud, 'Documents'), { recursive: true });
nativeTheme.themeSource = theme;
require(path.join(root, 'electron', 'main.js'));
setTimeout(() => process.exit(1), 90000);
process.on('unhandledRejection', e => { console.error(e); process.exit(1); });
const sleep = ms => new Promise(r => setTimeout(r, ms));
app.whenReady().then(async () => {
  const win = () => BrowserWindow.getAllWindows().find(w => !w.isDestroyed() && w.webContents.getURL().includes('index.html'));
  for (let i = 0; i < 150 && !win(); i++) await sleep(100);
  const w = win();
  w.setContentSize(1280, 850);
  await sleep(1500);
  const b64 = fs.readFileSync(pic).toString('base64');
  w.webContents.send('menu', 'new-gelimage'); await sleep(1200);
  if (state !== 'empty') await w.webContents.executeJavaScript(`(() => {
    const bin = atob('${b64}'), u8 = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
    const dt = new DataTransfer(); dt.items.add(new File([u8], 'gel-photo.png', { type: 'image/png' }));
    document.dispatchEvent(new DragEvent('drop', { dataTransfer: dt, bubbles: true, cancelable: true })); return 1; })()`);
  await sleep(3000);
  if (state === 'lanes' || state === 'markup' || state === 'profile' || state === 'zoom') {
    await w.webContents.executeJavaScript(`(() => { const vis = s => [...document.querySelectorAll(s)].find(e => e.offsetParent !== null); vis('.tab[data-tab="lanes"]').click(); vis('[id="gi-b-detect"]').click(); return 1; })()`);
    await sleep(2500);
    await w.webContents.executeJavaScript(`(() => { const vis = s => [...document.querySelectorAll(s)].find(e => e.offsetParent !== null); vis('[id="gi-b-bands"]').click(); return 1; })()`);
    await sleep(1500);
    await w.webContents.executeJavaScript(`(() => { const vis = s => [...document.querySelectorAll(s)].find(e => e.offsetParent !== null); const q = vis('[id="gi-t-quick"]'); q.value = 'M, WT, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10'; vis('[id="gi-b-quick"]').click(); return 1; })()`);
    await sleep(800);
    if (state === 'markup') { await w.webContents.executeJavaScript(`(() => { const vis = s => [...document.querySelectorAll(s)].find(e => e.offsetParent !== null); vis('.tab[data-tab="markup"]').click(); return 1; })()`); await sleep(600); }
    if (state === 'zoom') { await w.webContents.executeJavaScript(`(() => { const b = [...document.querySelectorAll('button')].filter(e => e.offsetParent !== null && e.textContent.trim() === '1:1')[0]; b.click(); return 1; })()`); await sleep(700); }
    if (state === 'profile') { await w.webContents.executeJavaScript(`(() => { const vis = s => [...document.querySelectorAll(s)].find(e => e.offsetParent !== null); vis('[id="gi-b-profile"]').click(); return 1; })()`); await sleep(900); }
  }
  await w.webContents.executeJavaScript('(document.activeElement && document.activeElement.blur && document.activeElement.blur(), 1)'); await sleep(300);
  const img = await w.webContents.capturePage();
  fs.writeFileSync(out, img.toPNG());
  console.log('captured', out, img.getSize());
  process.exit(0);
});
