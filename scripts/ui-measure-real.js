// electron emeasure.js <root> <out> <light|dark> <w> <h> <spaceColor>
const path=require('node:path'),fs=require('node:fs'),os=require('node:os');
const [root,out,theme,W='1280',H='850',spc='hsl(225 62% 62%)']=process.argv.slice(2);
const {app,BrowserWindow,nativeTheme}=require('electron');
app.commandLine.appendSwitch('force-device-scale-factor','2');
const ud=fs.mkdtempSync(path.join(os.tmpdir(),'cb-m-'));app.setPath('userData',ud);app.setPath('documents',path.join(ud,'Documents'));fs.mkdirSync(path.join(ud,'Documents'),{recursive:true});
nativeTheme.themeSource=theme;require(path.join(root,'electron','main.js'));
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
app.whenReady().then(async()=>{
 const win=()=>BrowserWindow.getAllWindows().find(w=>!w.isDestroyed()&&w.webContents.getURL().includes('index.html'));
 for(let i=0;i<150&&!win();i++)await sleep(100);
 const w=win(),wc=w.webContents;const js=s=>wc.executeJavaScript(s);
 w.setContentSize(+W,+H);await sleep(1500);
 await js(`document.getElementById('btn-example-digest').click();1`);await sleep(2500);
 await js(`document.getElementById('sidebar').style.setProperty('--space-c','${spc}');document.activeElement&&document.activeElement.blur();1`);await sleep(600);
 const m=await js(`(()=>{const q=[['sidebar','.sidebar'],['sb-top','.sb-top'],['brand','.tb-brand'],['btn-sidebar','#btn-sidebar'],['sb-cmd','.sb-cmd'],['sb-cmd-text','.sb-cmd-text'],['kbd','#cmd-kbd'],['sb-head','.sb-head'],['sb-label','#sb-space-name'],['btn-new','#btn-new'],['item','.sb-item'],['item-ico','.sb-item .sb-ico'],['item-name','.sb-item .sb-name'],['item-meta','.sb-item .sb-meta'],['item-close','.sb-item .tab-close'],['tools-label','.sb-tools-label'],['tool0','.sb-tool'],['tool0-svg','.sb-tool svg'],['tool-last','#btn-cloning'],['sb-bottom','.sb-bottom'],['dot0','.sb-dot'],['dot-on','.sb-dot.on'],['act0','#btn-open'],['act4','#btn-settings'],['topbar','.topbar'],['tb-doc','.tb-doc'],['tb-meta','.tb-meta'],['btn-save','#btn-save'],['main','.main'],['dock','.wb-dock'],['wbtabs','.wb-tabs'],['wbtab0','.wb-tabs button'],['wbtab1','.wb-tabs button:nth-child(2)'],['wbtab7','.wb-tabs button:nth-child(7)'],['status','.wb-status'],['seg','.seg'],['find','#wb-find, .wb-find'],['wbbar','.wb-bar']];const o={};for(const [k,s] of q){const e=document.querySelector(s);if(!e){o[k]=null;continue}const r=e.getBoundingClientRect(),c=getComputedStyle(e);o[k]={x:r.x,y:r.y,w:r.width,h:r.height,bg:c.backgroundColor,fg:c.color,bd:c.borderTopColor+' '+c.borderTopWidth,fs:c.fontSize,fw:c.fontWeight,ls:c.letterSpacing,rad:c.borderTopLeftRadius,pad:c.padding,font:c.fontFamily.slice(0,40)}}return o})()`);
 fs.writeFileSync(path.join(out,`emeasure-${theme}-${W}x${H}.json`),JSON.stringify(m,null,1));
 const img=await wc.capturePage();fs.writeFileSync(path.join(out,`e-ws-${theme}-${W}x${H}.png`),img.toPNG());console.log('done',img.getSize());process.exit(0)});
