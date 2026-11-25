// The Cell Counter in the real window, on a made-up photograph of a counting chamber: round cells with a darker
// rim, some of them touching, bright grid lines across the field, light that falls off to one corner, and specks of
// debris. Checks that the "Round cells on bright field" way of counting finds every cell and nothing else, that the
// settings it does not use are out of the way, and that a cell size can be given instead of worked out.
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');

const CRC = (() => { const t = []; for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
const crc32 = buf => { let c = 0xffffffff; for (const b of buf) c = CRC[(c ^ b) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
function png8(w, h, px) {
  const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type, 'latin1'), data]), crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(td)); return Buffer.concat([len, td, crc]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 0;
  const raw = Buffer.alloc((w + 1) * h); for (let y = 0; y < h; y++) { raw[y * (w + 1)] = 0; for (let x = 0; x < w; x++) raw[y * (w + 1) + 1 + x] = px(x, y); }
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

const W = 660, H = 500, RAD = 18, GRID = 110;
// cells on a loose lattice so none overlaps, plus one touching pair; the exact places are fixed, not random
const CELLS = [];
for (let gy = 0; gy < 4; gy++) for (let gx = 0; gx < 6; gx++) CELLS.push([70 + gx * 100 + (gy % 2) * 24, 72 + gy * 110, RAD]);
CELLS.push([CELLS[8][0] + Math.round(1.9 * RAD), CELLS[8][1], RAD]);                       // a pair that touches
const DEBRIS = [[40, 210, 5], [300, 36, 4], [620, 300, 6], [155, 470, 5]];
const rnd = (() => { let s = 7; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; })();

const picture = png8(W, H, (x, y) => {
  let v = 182 - 26 * (x / W) - 16 * (y / H) + (rnd() - 0.5) * 5;
  if (Math.abs((x % GRID) - GRID / 2) < 1.6 || Math.abs((y % GRID) - GRID / 2) < 1.6) v += 46;
  for (const [cx, cy, r] of CELLS) { const d = Math.hypot(x - cx, y - cy); if (d <= r + 1) v -= d > r - 3.5 ? 55 : 18 - 10 * Math.cos(d * 0.9); }
  for (const [dx, dy, dr] of DEBRIS) if (Math.hypot(x - dx, y - dy) < dr) v -= 60;
  return Math.max(0, Math.min(255, Math.round(v)));
});

module.exports = {
  setup({ base }) { fs.writeFileSync(path.join(base, 'chamber.png'), picture); },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, assert, dirs } = ctx;
      const file = path.join(path.dirname(dirs.userData), 'chamber.png');
      // the counter is opened and kept to hand, the way the window itself holds it
      await run("(() => { const V = CloneBio.views, old = V.createCellCounter; V.createCellCounter = function (el, o) { const t = old(el, o); window.__cc = t; return t; }; })()");
      ctx.win.webContents.send('menu', 'new-cellcount');
      await waitFor("!!document.querySelector('[data-k=preset]') && !!window.__cc");
      // the picture is handed to the tab the way a dropped file is
      const b64 = fs.readFileSync(file).toString('base64');
      await run(`(async () => {
        const bin = atob(${JSON.stringify(b64)}), u8 = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) u8[i] = bin.charCodeAt(i);
        const f = new File([u8], 'chamber.png', { type: 'image/png' });
        const tab = window.__cc;
        await tab.loadFiles([f]);
        return 1;
      })()`);
      await waitFor("document.querySelectorAll('canvas').length > 0");
      await sleep(400);

      // the counter starts on this way of counting, so a chamber photograph is counted properly without being told
      assert.strictEqual(await run("document.querySelector('[data-k=preset]').value"), 'round', 'the counter starts on the round-edge way of counting');
      const pick = async id => {
        await run("(() => { const s = document.querySelector('[data-k=preset]'); s.value = " + JSON.stringify(id) + "; s.dispatchEvent(new Event('change', { bubbles: true })); })()");
        await sleep(200);
      };
      await pick('round');
      assert.strictEqual(await run("document.querySelector('[data-sizefield]').hidden"), false, 'the cell size setting is shown');
      assert.strictEqual(await run("document.querySelector('input[data-k=bg]').closest('label').hidden"), true, 'the background setting is out of the way');
      assert.strictEqual(await run("document.querySelector('[data-v=size]').textContent"), 'worked out from the picture');

      const count = async () => {
        await run("(() => { document.querySelector('.cc-big').textContent = '-'; document.querySelector('button[data-a=count]').click(); })()");
        await waitFor("/\\d/.test(document.querySelector('.cc-big').textContent)", 25000);
        await sleep(200);
        return run("(() => { const t = document.querySelector('.cc-big').textContent.replace(/[\\s,]/g, '').match(/\\d+/); return t ? +t[0] : -1; })()");
      };
      const n = await count();
      assert.strictEqual(n, CELLS.length, 'every cell, counted once (the touching pair as two): ' + n);

      // a size given by hand instead of worked out
      await run("(() => { const i = document.querySelector('input[data-k=size]'); i.value = '36'; i.dispatchEvent(new Event('input', { bubbles: true })); })()");
      await sleep(200);
      assert.strictEqual(await run("document.querySelector('[data-v=size]').textContent"), '36 px across');
      const n2 = await count();
      assert.strictEqual(n2, CELLS.length, 'the same count with the size given: ' + n2);
    }
  ]
};
