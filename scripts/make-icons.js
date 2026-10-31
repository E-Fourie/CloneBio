// Renders build/icon.svg to build/icon.png (1024); electron-builder derives the app's .icns and .ico from it.
// Also renders the document icon (build/doc.svg: a page carrying the app's logo) that sequence files show in Finder and Explorer, and
// writes it as build/doc.icns and build/doc.ico (PNG-compressed containers, written here so no extra tool is needed on any platform).
const fs = require('node:fs');
const path = require('node:path');
const { Resvg } = require('@resvg/resvg-js');
const dir = path.join(__dirname, '..', 'build');
const render = (svgFile, size) => new Resvg(fs.readFileSync(path.join(dir, svgFile)), { fitTo: { mode: 'width', value: size } }).render().asPng();
fs.writeFileSync(path.join(dir, 'icon.png'), render('icon.svg', 1024));
console.log('wrote build/icon.png');

const SIZES = [16, 32, 48, 64, 128, 256, 512, 1024];
const pngOf = svg => { const m = {}; for (const s of SIZES) m[s] = render(svg, s); return m; };
// .icns: 'icns' + total length, a 'TOC ' table of contents, then one chunk per entry: type + chunk length + PNG.
// Every standard size is written at 1x and at 2x (ic11-ic14 are the Retina variants of 16/32/128/256) so a 1x monitor and a Retina
// screen each find an exact match instead of scaling from a neighbour.
const ICNS = [['icp4', 16], ['icp5', 32], ['icp6', 64], ['ic07', 128], ['ic08', 256], ['ic09', 512], ['ic10', 1024], ['ic11', 32], ['ic12', 64], ['ic13', 256], ['ic14', 512]];
const makeIcns = png => {
  const chunks = ICNS.map(([type, s]) => { const h = Buffer.alloc(8); h.write(type, 0, 'ascii'); h.writeUInt32BE(8 + png[s].length, 4); return Buffer.concat([h, png[s]]); });
  const toc = Buffer.alloc(8 + 8 * chunks.length); toc.write('TOC ', 0, 'ascii'); toc.writeUInt32BE(toc.length, 4);
  chunks.forEach((c, i) => { c.copy(toc, 8 + 8 * i, 0, 8); });
  const body = Buffer.concat([toc, ...chunks]), head = Buffer.alloc(8); head.write('icns', 0, 'ascii'); head.writeUInt32BE(8 + body.length, 4);
  return Buffer.concat([head, body]);
};
// On a Mac, Apple's own iconutil builds the .icns from a standard .iconset, which is the layout macOS itself expects.
// Anywhere else (or if iconutil fails) the hand-written container above is used.
const ICONSET = [['icon_16x16', 16], ['icon_16x16@2x', 32], ['icon_32x32', 32], ['icon_32x32@2x', 64], ['icon_128x128', 128], ['icon_128x128@2x', 256], ['icon_256x256', 256], ['icon_256x256@2x', 512], ['icon_512x512', 512], ['icon_512x512@2x', 1024]];
const writeIcns = (name, pngs) => {
  const out = path.join(dir, name + '.icns');
  if (process.platform === 'darwin') {
    const set = path.join(require('node:os').tmpdir(), `clonebio-${process.pid}-${name}.iconset`);
    try {
      fs.rmSync(set, { recursive: true, force: true }); fs.mkdirSync(set);
      for (const [file, size] of ICONSET) fs.writeFileSync(path.join(set, file + '.png'), pngs[size]);
      require('node:child_process').execFileSync('iconutil', ['-c', 'icns', '-o', out, set], { stdio: 'inherit' });
      console.log(`wrote build/${name}.icns (iconutil)`); return;
    } catch (e) { console.warn(`iconutil failed for ${name} (${e.message}); writing the icns directly`); }
    finally { fs.rmSync(set, { recursive: true, force: true }); }
  }
  fs.writeFileSync(out, makeIcns(pngs));
};
const png = pngOf('doc.svg');
fs.writeFileSync(path.join(dir, 'doc.png'), png[1024]);
writeIcns('doc', png);
// The app icon gets the same treatment, so electron-builder uses build/icon.icns as it is instead of converting icon.png itself.
writeIcns('icon', pngOf('icon.svg'));
console.log('wrote build/icon.icns');
// .ico: header, one 16-byte entry per size, then the PNG images
const ICO = [16, 32, 48, 64, 128, 256];
const hd = Buffer.alloc(6); hd.writeUInt16LE(0, 0); hd.writeUInt16LE(1, 2); hd.writeUInt16LE(ICO.length, 4);
let offset = 6 + 16 * ICO.length; const entries = [];
for (const s of ICO) { const e = Buffer.alloc(16); e.writeUInt8(s === 256 ? 0 : s, 0); e.writeUInt8(s === 256 ? 0 : s, 1); e.writeUInt16LE(1, 4); e.writeUInt16LE(32, 6); e.writeUInt32LE(png[s].length, 8); e.writeUInt32LE(offset, 12); offset += png[s].length; entries.push(e); }
fs.writeFileSync(path.join(dir, 'doc.ico'), Buffer.concat([hd, ...entries, ...ICO.map(s => png[s])]));
console.log('wrote build/doc.png, doc.icns, doc.ico');
// ── installer artwork ──
// The disk image's background (build/dmg-background.svg) at 1x and 2x, combined into one Retina-ready TIFF when macOS's tiffutil is there.
// The Windows installer's side panel (build/installer-sidebar.svg) as the 24-bit BMP that the installer program reads.
const renderAt = (svgFile, w) => new Resvg(fs.readFileSync(path.join(dir, svgFile)), { fitTo: { mode: 'width', value: w }, background: 'white' }).render();
fs.writeFileSync(path.join(dir, 'background.png'), renderAt('dmg-background.svg', 660).asPng());
fs.writeFileSync(path.join(dir, 'background@2x.png'), renderAt('dmg-background.svg', 1320).asPng());
if (process.platform === 'darwin') {
  try {
    require('node:child_process').execFileSync('tiffutil', ['-cathidpicheck', path.join(dir, 'background.png'), path.join(dir, 'background@2x.png'), '-out', path.join(dir, 'background.tiff')], { stdio: 'inherit' });
    console.log('wrote build/background.tiff');
  } catch (e) { console.warn('tiffutil failed (' + e.message + '); the disk image uses build/background.png'); }
}
const bmpOf = img => {
  const w = img.width, h = img.height, rowLen = Math.ceil((w * 3) / 4) * 4, px = img.pixels;
  const out = Buffer.alloc(54 + rowLen * h);
  out.write('BM', 0, 'ascii'); out.writeUInt32LE(out.length, 2); out.writeUInt32LE(54, 10);
  out.writeUInt32LE(40, 14); out.writeInt32LE(w, 18); out.writeInt32LE(h, 22); out.writeUInt16LE(1, 26); out.writeUInt16LE(24, 28); out.writeUInt32LE(rowLen * h, 34);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const s = ((h - 1 - y) * w + x) * 4, d = 54 + y * rowLen + x * 3;      // BMP rows run bottom to top, pixels as blue, green, red
    out[d] = px[s + 2]; out[d + 1] = px[s + 1]; out[d + 2] = px[s];
  }
  return out;
};
fs.writeFileSync(path.join(dir, 'installer-sidebar.bmp'), bmpOf(renderAt('installer-sidebar.svg', 164)));
console.log('wrote build/background.png, background@2x.png, installer-sidebar.bmp');
