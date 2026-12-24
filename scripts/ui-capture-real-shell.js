// usage: electron ui-capture-real-shell.js <repo root> <out dir> <light|dark> [scale] [scene,scene,...]
// Captures the real shell: welcome, workspace, palette, settings pages, help, keys, menu, narrow widths. 1280x850 at `scale` (default 2).
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');
const [root, outDir, theme, scale = '2', only] = process.argv.slice(2);
const { app, BrowserWindow, nativeTheme } = require('electron');
app.commandLine.appendSwitch('force-device-scale-factor', scale);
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
  const w = win(); const wc = w.webContents;
  wc.on('console-message', (e, l, m) => { if (l >= 2) console.log('PAGE:', m.slice(0, 200)); });
  const js = s => wc.executeJavaScript(s);
  const shot = async name => { await sleep(500); const img = await wc.capturePage(); fs.writeFileSync(path.join(outDir, `real-${name}-${theme}.png`), img.toPNG()); console.log(name, img.getSize()); };
  const want = n => !only || only.split(',').includes(n);
  const click = id => js(`document.getElementById('${id}').click(); 1`);
  const closeAll = () => js(`document.querySelectorAll('dialog[open]').forEach(d => d.close()); { const b = document.getElementById('fake-bd'); if (b) b.remove(); } 1`);
  // top-layer modal dialogs are not drawn by capturePage here, so show them as fixed, centred, non-modal boxes over a fake backdrop
  await js(`HTMLDialogElement.prototype.showModal = function () { this.show(); this.style.position = 'fixed'; this.style.inset = '0'; this.style.zIndex = '1000';
    if (!document.getElementById('fake-bd')) { const b = document.createElement('div'); b.id = 'fake-bd'; b.style.cssText = 'position:fixed;inset:0;background:rgba(0,0,0,.45);z-index:999'; document.body.appendChild(b); }
    const c = this.close.bind(this); this.close = (...a) => { c(...a); const b = document.getElementById('fake-bd'); if (b && !document.querySelector('dialog[open]')) b.remove(); }; }; 1`);
  w.setContentSize(1280, 850); await sleep(1500);
  if (want('welcome')) await shot('welcome');
    if (want('menu')) { await js(`document.querySelector('.sb-top .logo, .tb-brand').dispatchEvent(new MouseEvent('click', {bubbles:true})); 1`); await shot('menu'); await js(`document.body.click(); 1`); }
  if (want('settings')) {
    await click('btn-settings'); await sleep(3000);
    console.log(await js(`document.getElementById('st-body').innerText.slice(0,400)`));
    for (let i = 0; i < n; i++) { await js(`document.querySelectorAll('.st-nav button')[${i}].click(); 1`); await shot('settings-' + i); }
    await closeAll();
  }
  if (want('help')) { await click('btn-help'); await sleep(500); await shot('help'); await closeAll(); }
  if (want('keys')) { await click('btn-keys'); await sleep(300); await shot('keys'); await closeAll(); }
  if (want('example') || want('workspace')) {
    await js(`document.getElementById('btn-example-digest') && document.getElementById('btn-example-digest').click(); 1`); await sleep(2500);
    await shot('workspace');
    if (want('palette')) { await click('btn-cmd'); if (0) wc.sendInputEvent({type:'keyDown',keyCode:'K',modifiers:[process.platform==='darwin'?'meta':'control']}); wc.sendInputEvent({type:'keyUp',keyCode:'K',modifiers:[process.platform==='darwin'?'meta':'control']}); await sleep(1000); console.log(await js(`(()=>{const d=document.getElementById('dlg-cmd');return d?[d.open,d.innerHTML.length,getComputedStyle(d).display].join():'none'})()`)); await shot('palette'); await closeAll(); }
    if (want('menu2')) { await click('btn-menu'); }
    if (want('palette2')) { await click('btn-cmd'); await sleep(300); await js(`document.querySelector('.cmd-in').value='di'; document.querySelector('.cmd-in').dispatchEvent(new Event('input')); 1`); await shot('palette-query'); await closeAll(); }
  }
  if (want('narrow')) {
    w.setContentSize(700, 850); await sleep(600); await shot('narrow'); await click('btn-sidebar-open').catch(()=>{}); await shot('narrow-sidebar');
  }
  process.exit(0);
});
