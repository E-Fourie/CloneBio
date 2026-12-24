// electron egallery.js <root> <out> <light|dark>
const path=require('node:path'),fs=require('node:fs'),os=require('node:os');
const [root,out,theme]=process.argv.slice(2);
const {app,BrowserWindow,nativeTheme}=require('electron');
app.commandLine.appendSwitch('force-device-scale-factor','2');
const ud=fs.mkdtempSync(path.join(os.tmpdir(),'cb-g-'));app.setPath('userData',ud);app.setPath('documents',path.join(ud,'Documents'));fs.mkdirSync(path.join(ud,'Documents'),{recursive:true});
nativeTheme.themeSource=theme;require(path.join(root,'electron','main.js'));
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
app.whenReady().then(async()=>{
 const win=()=>BrowserWindow.getAllWindows().find(w=>!w.isDestroyed()&&w.webContents.getURL().includes('index.html'));
 for(let i=0;i<150&&!win();i++)await sleep(100);
 const w=win(),wc=w.webContents;const js=s=>wc.executeJavaScript(s);
 w.setContentSize(1280,850);await sleep(1500);
 const m=await js(`(()=>{
  const g=document.createElement('div');g.id='gal';g.style.cssText='position:fixed;left:20px;top:20px;z-index:5000;background:var(--bg);padding:12px;display:grid;gap:14px;width:900px;grid-template-columns:repeat(4,max-content);align-items:start';
  const caret='<svg viewBox="0 0 12 12" width="12" height="12"><path d="M2 4l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>';
  g.innerHTML=\`
  <button id="g-btn">Button</button>
  <button id="g-pri" class="primary">Primary</button>
  <button id="g-dis" disabled>Disabled</button>
  <button id="g-link" class="link">Link</button>
  <input id="g-in" type="text" value="Hello world" style="width:160px">
  <input id="g-ph" type="text" placeholder="Search..." style="width:160px">
  <div class="dd" id="g-ddw" style="width:160px"><button class="dd-btn" id="g-dd"><span class="dd-label">Option one</span><span class="dd-caret">\${caret}</span></button></div>
  <button class="icon-btn" id="g-ico"><span>x</span></button>
  <label style="display:flex;align-items:center"><input id="g-cb" type="checkbox">Check</label>
  <label style="display:flex;align-items:center"><input id="g-cb2" type="checkbox" checked>Checked</label>
  <label style="display:flex;align-items:center"><input id="g-rb" type="radio">Radio</label>
  <label style="display:flex;align-items:center"><input id="g-rb2" type="radio" checked>Radio on</label>
  <kbd id="g-kbd" class="cmd" style="font:11px ui-monospace,Menlo,Consolas,monospace;color:var(--muted);border:1px solid var(--line);border-radius:5px;padding:0 5px;background:var(--bg)">⌘ K</kbd>
  <input id="g-rng" type="range" style="width:120px">
  <div class="ctx-menu" id="g-ctx" style="position:static"><button class="ctx-item" id="g-ci1"><span>Copy</span><kbd>⌘ C</kbd></button><button class="ctx-item" id="g-ci2"><span>Paste</span></button><div class="ctx-sep"></div><button class="ctx-item" id="g-ci3" disabled><span>Disabled</span></button></div>
  <div class="dd-menu" id="g-ddm" style="position:static"><div class="dd-group">Group</div><div class="dd-opt" id="g-o1"><span class="dd-tick"></span><span>Option one</span></div><div class="dd-opt sel active" id="g-o2"><span class="dd-tick">✓</span><span>Option two</span></div><div class="dd-opt off" id="g-o3"><span class="dd-tick"></span><span>Option three</span></div></div>
  \`;document.body.appendChild(g);
  const o={};for(const el of g.querySelectorAll('[id]')){const r=el.getBoundingClientRect(),c=getComputedStyle(el);o[el.id]={x:r.x-20,y:r.y-20,w:r.width,h:r.height,bg:c.backgroundColor,fg:c.color,bd:c.borderTopColor+' '+c.borderTopWidth,rad:c.borderTopLeftRadius,fs:c.fontSize,fw:c.fontWeight,pad:c.padding,shadow:c.boxShadow.slice(0,90),op:c.opacity}}
  return o})()`);
 fs.writeFileSync(path.join(out,`egallery-${theme}.json`),JSON.stringify(m,null,1));
 await sleep(300);const img=await wc.capturePage({x:20,y:20,width:940,height:520});fs.writeFileSync(path.join(out,`egallery-${theme}.png`),img.toPNG());process.exit(0)});
