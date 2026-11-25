// The gel image tab in the real window, with two small synthetic pictures: a blot of six lanes whose band doubles from lane to lane (the
// last two are over-exposed), and a stain picture of the same lanes. Checks the whole-lane (total protein) normalise modes and the
// automatic linear range of a dilution series.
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
const W = 240, H = 100, LANES = 6, PITCH = 40, BG = 10;
// light bands on a dark ground, one band per lane at y = 50
const picture = amps => png8(W, H, (x, y) => {
  const i = Math.floor(x / PITCH), cx = i * PITCH + PITCH / 2;
  if (i >= LANES || Math.abs(x - cx) > 12) return BG;
  return Math.min(255, Math.round(BG + amps[i] * Math.exp(-Math.pow((y - 50) / 3, 2) / 2)));
});
const BLOT = [20, 40, 80, 160, 300, 300];        // doubling for four lanes; the last two are past the top of the range (they read as 245, not 320 and 640)
const STAIN = [60, 120, 60, 60, 60, 60];         // lane 2 carries twice the protein

module.exports = {
  setup({ base }) {
    fs.writeFileSync(path.join(base, 'blot.png'), picture(BLOT));
    fs.writeFileSync(path.join(base, 'stain.png'), picture(STAIN));
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const base = path.dirname(dirs.userData);
      dialogs.open = () => [path.join(base, 'blot.png')];
      await run("document.getElementById('btn-open').click()");
      await waitFor("!!document.getElementById('gi-b-detect')");
      await sleep(800);
      const set = (id, v, ev) => run("(() => { const e = document.getElementById('gi-" + id + "'); e.value = " + JSON.stringify(v) + "; e.dispatchEvent(new Event('" + (ev || 'input') + "', { bubbles: true })); })()");
      await set('sel-pol', 'bright', 'change');
      await set('n-lanes', '6');
      await run("document.getElementById('gi-b-detect').click()");
      await waitFor("document.getElementById('gi-lane-count').textContent === '6'");
      await run("document.getElementById('gi-b-bands').click()");
      await sleep(1500);
      await waitFor("document.querySelectorAll('#gi-btbody tr').length >= 6").catch(async e => { throw new Error(e.message + ' | ' + await run("JSON.stringify([document.getElementById('gi-bt-note').textContent, document.querySelectorAll('#gi-btbody tr').length, [...document.querySelectorAll('#gi-btbody tr')].map(tr => tr.textContent)])")); });
      const rows = () => run("[...document.querySelectorAll('#gi-btbody tr')].map(tr => [...tr.children].map(td => td.textContent.trim()))");
      assert.strictEqual((await rows()).length, 6, 'one band in each of the six lanes: ' + JSON.stringify(await rows()));
      const note = () => run("document.getElementById('gi-bt-note').textContent");
      const rel = async () => (await rows()).map(r => r[r.length - 1]);

      // ── whole-lane signal (total protein) from the bands themselves: one band per lane, so every lane is its own total ──
      await set('sel-nmode', 'total', 'change');
      await waitFor("!document.getElementById('gi-th-rel').classList.contains('hidden')");
      const own = (await rel()).map(Number);
      assert.strictEqual(own.length, 6);
      own.forEach(v => assert.ok(Math.abs(v - 1) < 0.02, 'a lane divided by its own total is 1: ' + own.join(',')));

      // ── the automatic linear range of a dilution series (1, 2, 4, 8, 16, 32 across the lanes) ──
      await set('sel-nmode', 'off', 'change');
      await set('sel-lmode', 'series', 'change');
      await set('n-lfirst', '1'); await set('n-lstep', '2');
      await waitFor("/Linear range picked automatically/.test(document.getElementById('gi-bt-note').textContent)");
      const n1 = await note();
      assert.match(n1, /loads 1 to 8 \(4 points/, 'lanes 1 to 4 are the straight part: ' + n1);
      assert.match(n1, /Left out of the search: load 16 \([^)]*\), load 32 \(/, 'the over-exposed lanes are set aside, with a reason: ' + n1);
      const flagged = await run("[...document.querySelectorAll('#gi-btbody tr')].map(tr => /\\bS\\b|title=\"Outside/.test(tr.innerHTML) || tr.querySelector('b') !== null)");
      assert.ok(flagged[4] && flagged[5], 'the over-exposed bands are marked');
      assert.ok(!flagged.slice(0, 4).some(Boolean), 'the four bands in range carry no mark: ' + JSON.stringify(flagged));
      // a step of 1 is no series: the program says so instead of choosing a range
      await set('n-lstep', '1');
      await waitFor("/Series: A series needs a first load/.test(document.getElementById('gi-bt-note').textContent)");

      // ── total protein from a second picture ──
      await set('n-lstep', '2');
      await set('sel-nmode', 'total-pic', 'change');
      await waitFor("/Open the total-protein picture/.test(document.getElementById('gi-bt-note').textContent)");
      await run(`(async () => {
        const bytes = Uint8Array.from(atob(${JSON.stringify(fs.readFileSync(path.join(base, 'stain.png')).toString('base64'))}), c => c.charCodeAt(0));
        const dt = new DataTransfer(); dt.items.add(new File([bytes], 'stain.png', { type: 'image/png' }));
        const input = document.getElementById('gi-f-tp'); input.files = dt.files; input.dispatchEvent(new Event('change', { bubbles: true }));
      })()`);
      await waitFor("/Stain picture: stain\\.png/.test(document.getElementById('gi-tp-note').textContent)");
      await waitFor("!/Open the total-protein picture/.test(document.getElementById('gi-bt-note').textContent)");
      const r2 = (await rel()).map(Number);
      // the blot doubles lane to lane and the stain is equal except lane 2 (twice): relative to lane 1, lane 2 is 2 / 2 = 1, lane 3 is 4
      assert.ok(Math.abs(r2[0] - 1) < 0.01, 'the reference lane is 1: ' + r2.join(','));
      assert.ok(Math.abs(r2[1] - 1) < 0.1, 'lane 2 carries twice the protein, so its doubled band is 1: ' + r2.join(','));
      assert.ok(Math.abs(r2[2] - 4) < 0.4 && Math.abs(r2[3] - 8) < 0.8, 'lanes 3 and 4 are 4 and 8: ' + r2.join(','));
      // the stain picture is read for numbers only: the blot is not changed
      assert.match(await run("document.getElementById('gi-tp-note').title"), /SHA-256 [0-9a-f]{64}/, 'the stain picture is identified by its hash');
    }
  ]
};
