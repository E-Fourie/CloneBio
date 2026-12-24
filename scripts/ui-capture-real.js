// usage: electron capture.js <repo root> <out.png> <light|dark> <welcome|example>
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
app.whenReady().then(async () => {
  const win = () => BrowserWindow.getAllWindows().find(w => !w.isDestroyed() && w.webContents.getURL().includes('index.html'));
  for (let i = 0; i < 150 && !win(); i++) await sleep(100);
  const w = win();
  w.setContentSize(1280, 850);
  await sleep(1500);
  if (state === 'example') {
    await w.webContents.executeJavaScript("document.getElementById('btn-example-digest') && document.getElementById('btn-example-digest').click(); 1");
    await sleep(2500);
  }
  const img = await w.webContents.capturePage();
  fs.writeFileSync(out, img.toPNG());
  console.log('captured', out, img.getSize());
  process.exit(0);
});
