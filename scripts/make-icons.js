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

const png = {}; for (const s of [16, 32, 48, 64, 128, 256, 512, 1024]) png[s] = render('doc.svg', s);
fs.writeFileSync(path.join(dir, 'doc.png'), png[1024]);
// .icns: 'icns' + total length, then one chunk per size: type + chunk length + PNG
const ICNS = [['icp4', 16], ['icp5', 32], ['icp6', 64], ['ic07', 128], ['ic08', 256], ['ic09', 512], ['ic10', 1024]];
const chunks = ICNS.map(([type, s]) => { const h = Buffer.alloc(8); h.write(type, 0, 'ascii'); h.writeUInt32BE(8 + png[s].length, 4); return Buffer.concat([h, png[s]]); });
const body = Buffer.concat(chunks), head = Buffer.alloc(8); head.write('icns', 0, 'ascii'); head.writeUInt32BE(8 + body.length, 4);
fs.writeFileSync(path.join(dir, 'doc.icns'), Buffer.concat([head, body]));
// .ico: header, one 16-byte entry per size, then the PNG images
const ICO = [16, 32, 48, 64, 128, 256];
const hd = Buffer.alloc(6); hd.writeUInt16LE(0, 0); hd.writeUInt16LE(1, 2); hd.writeUInt16LE(ICO.length, 4);
let offset = 6 + 16 * ICO.length; const entries = [];
for (const s of ICO) { const e = Buffer.alloc(16); e.writeUInt8(s === 256 ? 0 : s, 0); e.writeUInt8(s === 256 ? 0 : s, 1); e.writeUInt16LE(1, 4); e.writeUInt16LE(32, 6); e.writeUInt32LE(png[s].length, 8); e.writeUInt32LE(offset, 12); offset += png[s].length; entries.push(e); }
fs.writeFileSync(path.join(dir, 'doc.ico'), Buffer.concat([hd, ...entries, ...ICO.map(s => png[s])]));
console.log('wrote build/doc.png, doc.icns, doc.ico');
