// The Inventory window in the real app: "Save QR labels (SVG)" writes a valid SVG sheet, and each label's code reads back (by the
// reader in test/lib/qrread.js, which shares no code with the encoder) as the sequence's name.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');
const { read } = require('../../lib/qrread.js');

const feat = (type, name, from, to) => ({ id: 1, type, name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: {}, color: null });
const withLocation = F.writeGenBank(F.makeDoc({ name: 'pStored', seq: 'ATGAAACCCGGGTTTTAA', circular: true, features: [feat('CDS', 'bla', 0, 18)], meta: { definition: 'plasmid in the freezer', source: { qualifiers: { clonebio_location: ['Freezer 2, box 4, B3'] }, location: '1..18', whole: true } } }));
const plain = F.writeGenBank(F.makeDoc({ name: 'pPlain', seq: 'ATGGCCATTGTAATGGGCCGCTGA', circular: false, features: [feat('promoter', 'T7 promoter', 0, 10)], meta: { definition: 'no location' } }));

module.exports = {
  setup({ base }) {
    const lab = path.join(base, 'lab');
    fs.mkdirSync(lab, { recursive: true });
    fs.writeFileSync(path.join(lab, 'stored.gb'), withLocation);
    fs.writeFileSync(path.join(lab, 'plain.gb'), plain);
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const base = path.dirname(dirs.userData), lab = path.join(base, 'lab');
      dialogs.open = () => [lab];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length >= 2");
      await run("document.querySelector('.fp-btn[data-fp=inventory]').click()");
      await waitFor("!!document.getElementById('dlg-inventory') && document.getElementById('dlg-inventory').querySelectorAll('tbody tr').length === 2");
      await waitFor("!document.getElementById('dlg-inventory').querySelector('[data-act=labels]').disabled");
      const out = path.join(base, 'labels.svg');
      dialogs.save = () => out;
      await run("document.getElementById('dlg-inventory').querySelector('[data-act=labels]').click()");
      for (let i = 0; i < 40 && !(fs.existsSync(out) && fs.readFileSync(out, 'utf8').trimEnd().endsWith('</svg>')); i++) await sleep(200);
      assert.ok(fs.existsSync(out), 'the SVG file was written');
      const svg = fs.readFileSync(out, 'utf8');
      assert.match(svg.slice(0, 300), /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 \d+(\.\d+)? \d+(\.\d+)?" width="\d+(\.\d+)?mm" height="\d+(\.\d+)?mm">/, 'the sheet is an SVG with a size in millimetres');
      assert.ok(svg.trimEnd().endsWith('</svg>'));
      // well-formed: every opened element is closed (the page's own parser is the judge)
      const parsed = await run('(() => { const d = new DOMParser().parseFromString(' + JSON.stringify(svg) + ", 'image/svg+xml'); return d.querySelector('parsererror') ? d.querySelector('parsererror').textContent : 'ok'; })()");
      assert.strictEqual(parsed, 'ok', 'the SVG is well-formed XML: ' + parsed);
      assert.match(await run("document.getElementById('dlg-inventory').querySelector('.inv-status').textContent"), /2 labels saved/);
      // each code reads back as the name of a file (a file with no identifier uses its name)
      const paths = [...svg.matchAll(/<path d="([^"]*)" fill="#000"\/>/g)].map(m => m[1]);
      assert.strictEqual(paths.length, 2, 'one code per file');
      const texts = paths.map(d => {
        const cells = [...d.matchAll(/M(\d+) (\d+)h(\d+)v1h-\d+z/g)].map(m => [Number(m[1]) - 4, Number(m[2]) - 4, Number(m[3])]);
        const size = Math.max(...cells.map(([x, , w]) => x + w));
        const modules = Array.from({ length: size }, () => Array(size).fill(0));
        for (const [x, y, w] of cells) for (let k = 0; k < w; k++) modules[y][x + k] = 1;
        const got = read(modules);
        assert.deepStrictEqual(got.problems, [], 'the code reads without a failed check');
        return got.text;
      });
      assert.deepStrictEqual(texts.sort(), ['pPlain', 'pStored'], 'the codes hold the names');
      assert.ok(!fs.existsSync(path.join(lab, '.clonebio')), 'no hidden folder was made');
      assert.strictEqual(fs.readFileSync(path.join(lab, 'stored.gb'), 'utf8'), withLocation, 'no byte of a file changed');
    }
  ]
};
