// usage: electron ui-capture-real-seq.js <repo root> <out.png> <light|dark> <state> [WxH]
// Captures the real workbench (map / sequence / dock tabs / display popover / details card / find bar) on the example plasmid.
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');
const { app, BrowserWindow, nativeTheme } = require('electron');
const [root, out, theme, state, size] = process.argv.slice(2);
const [W, H] = (size || '1280x850').split('x').map(Number);
const ud = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-cap-'));
app.setPath('userData', ud);
app.setPath('documents', path.join(ud, 'Documents'));
fs.mkdirSync(path.join(ud, 'Documents'), { recursive: true });
nativeTheme.themeSource = theme;
require(path.join(root, 'electron', 'main.js'));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const STEPS = {
  digest: [],
  cuts: ["tab('enzymes')"],
  features: ["tab('features')"],
  history: ["tab('history')"],
  closed: ["document.querySelector('.wb-dock-x').click()"],
  display: ["document.querySelector('.wb-dock-x').click()", "[...document.querySelectorAll('.wb-chip')].find(b=>/Display/.test(b.textContent)).click()"],
  find: ["document.querySelector('.wb-dock-x').click()", "[...document.querySelectorAll('.wb-chip')].find(b=>/Find/.test(b.textContent)).click()"],
  seqonly: ["[...document.querySelectorAll('.wb-seg button')].find(b=>b.textContent==='Sequence').click()"],
  maponly: ["[...document.querySelectorAll('.wb-seg button')].find(b=>b.textContent==='Map').click()"],
  // a long selection dragged on the ring (and the same on the bar), to compare how `.map-selection` is drawn
  mapsel: ["[...document.querySelectorAll('.wb-seg button')].find(b=>b.textContent==='Map').click()", "drag_map(200, 2400)"],
  mapselshort: ["[...document.querySelectorAll('.wb-seg button')].find(b=>b.textContent==='Map').click()", "drag_map(1200, 1206)"],
  mapsellinear: ["[...document.querySelectorAll('.wb-chip')].find(b=>/Display/.test(b.textContent)).click()", "[...document.querySelectorAll('.wb-pop .wb-seg button')].find(b=>b.textContent==='Linear').click()", "[...document.querySelectorAll('.wb-chip')].find(b=>/Display/.test(b.textContent)).click()", "[...document.querySelectorAll('.wb-seg button')].find(b=>b.textContent==='Map').click()", "drag_map(400, 1600)"],
  linear: ["[...document.querySelectorAll('.wb-chip')].find(b=>/Display/.test(b.textContent)).click()", "[...document.querySelectorAll('.wb-pop .wb-seg button')].find(b=>b.textContent==='Linear').click()", "[...document.querySelectorAll('.wb-chip')].find(b=>/Display/.test(b.textContent)).click()"],
  findq: ["[...document.querySelectorAll('.wb-chip')].find(b=>/Find/.test(b.textContent)).click()", "const i=document.querySelector('.wb-find-input'); i.value='GAATTC'; i.dispatchEvent(new Event('input',{bubbles:true})); i.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}))"],
  insert: ['menu:insert-bases', "const t=document.getElementById('ins-text'); t.value='gaattcggatcc'; t.dispatchEvent(new Event('input',{bubbles:true}))"],
  edit: ['click:850,143', 'char:g'],
  feature: ["window.sizeCloneBio={numfmt:{format:()=>'851'}}; CloneBio.views.editFeature({feature:{id:1,name:'synR',type:'gene',strand:-1,color:'#b9e6d3',locations:[{from:149,to:1000}],qualifiers:{}},length:2657,circular:true,onSave(){},onDelete(){}})"],
  settings: ["document.getElementById('btn-settings').click()"],
  annot: ['menu:new-annotation'],
  annotsel: ['menu:select-all', 'menu:new-annotation'],
  card: ["tab('features')", "document.querySelector('.wb-table tr[data-fid]').click()"],
};
app.whenReady().then(async () => {
  const win = () => BrowserWindow.getAllWindows().find(w => !w.isDestroyed() && w.webContents.getURL().includes('index.html'));
  for (let i = 0; i < 150 && !win(); i++) await sleep(100);
  const w = win();
  w.webContents.on('console-message', (e, l, m) => { if (l >= 2) console.log('PAGE:', m.slice(0, 300)); });
  w.setContentSize(W, H);
  await sleep(1500);
  // capturePage does not draw the top layer, so modal dialogs are shown as fixed, centred, non-modal boxes over a fake backdrop
  await w.webContents.executeJavaScript(`HTMLDialogElement.prototype.showModal = function () { this.show(); this.style.position = 'fixed'; this.style.inset = '0'; this.style.zIndex = '1000';
    if (!document.getElementById('fake-bd')) { const b = document.createElement('div'); b.id = 'fake-bd'; b.style.cssText = 'position:fixed;inset:0;background:rgba(0,0,0,.45);z-index:999'; document.body.appendChild(b); }
    const c = this.close.bind(this); this.close = (...a) => { c(...a); const b = document.getElementById('fake-bd'); if (b && !document.querySelector('dialog[open]')) b.remove(); }; }; 1`);
  await w.webContents.executeJavaScript("document.getElementById('btn-example-digest').click(); 1");
  await sleep(2500);
  await w.webContents.executeJavaScript("document.querySelectorAll('dialog[open]').forEach(d => d.close()); { const b = document.getElementById('fake-bd'); if (b) b.remove(); } 1");
  await sleep(300);
  await w.webContents.executeJavaScript("window.tab = id => document.querySelector('.wb-tab[data-tab=\"'+id+'\"]').click(); 1");
  // drag over the map from one base to another, as a pointer would (the view reads clientX/Y through the SVG's matrix)
  await w.webContents.executeJavaScript(`window.drag_map = (b1, b2) => {
    const svg = document.querySelector('.map-svg');
    svg.setPointerCapture = () => {};
    const n = 2657, m = svg.getScreenCTM();
    const circ = /circular/i.test(svg.innerHTML) || !!svg.querySelector('circle');
    const at = b => { const p = svg.createSVGPoint();
      if (circ) { const a = (b / n) * Math.PI * 2; p.x = 350 + 172 * Math.sin(a); p.y = 358 - 172 * Math.cos(a); }
      else { const line = svg.querySelector('line[stroke-width="4"]'); const M = Number(line.getAttribute('x1')), span = Number(line.getAttribute('x2')) - M; p.x = M + (b / n) * span; p.y = Number(line.getAttribute('y1')); }
      return p.matrixTransform(m); };
    const send = (t, q) => svg.dispatchEvent(new PointerEvent(t, { clientX: q.x, clientY: q.y, bubbles: true, pointerId: 1, button: 0, buttons: 1 }));
    send('pointerdown', at(b1)); send('pointermove', at(b2)); send('pointerup', at(b2));
  }; 1`);
  for (const s of STEPS[state] || []) {
    if (s.startsWith('click:')) { const [x, y] = s.slice(6).split(',').map(Number); for (const type of ['mouseDown', 'mouseUp']) w.webContents.sendInputEvent({ type, x, y, button: 'left', clickCount: 1 }); await sleep(500); continue; }
    if (s.startsWith('dblclick:')) { const [x, y] = s.slice(9).split(',').map(Number); for (const cc of [1, 2]) for (const type of ['mouseDown', 'mouseUp']) w.webContents.sendInputEvent({ type, x, y, button: 'left', clickCount: cc }); await sleep(900); continue; }
    if (s.startsWith('char:')) { w.webContents.sendInputEvent({ type: 'keyDown', keyCode: s.slice(5) }); w.webContents.sendInputEvent({ type: 'char', keyCode: s.slice(5) }); w.webContents.sendInputEvent({ type: 'keyUp', keyCode: s.slice(5) }); await sleep(900); continue; }
    if (s.startsWith('menu:')) { w.webContents.send('menu', s.slice(5)); await sleep(900); continue; } try { await w.webContents.executeJavaScript('(() => { ' + s + '; return 1 })()'); } catch (e) { console.log('STEP FAILED:', String(e).slice(0, 300)); } await sleep(700); }
  await sleep(800);
  const img = await w.webContents.capturePage();
  fs.writeFileSync(out, img.toPNG());
  console.log('captured', out, img.getSize());
  process.exit(0);
});
