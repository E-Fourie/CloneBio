// Step 7: opening never changes a file; the first Save adds an identifier by adding one line and nothing else; a second Save writes nothing;
// a copy of a file with the same identifier is marked, asked about at its Save, and given an identifier of its own; a renamed file is followed
// by the open tab, and a file moved to another folder while the app was closed is found again by its identifier (tab and pin).
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const F = require('../../../app/js/core/formats.js');

const OLD = '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73';
const gbText = (name, seq, id) => F.writeGenBank(F.makeDoc({ name, seq, circular: false, meta: { source: { qualifiers: Object.assign({ organism: ['synthetic construct'] }, id ? { clonebio_id: [id] } : {}) } } }));
const sha = p => crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const labs = dirs => ({ lab: path.join(path.dirname(dirs.userData), 'lab'), lab2: path.join(path.dirname(dirs.userData), 'lab2') });
const closeWindow = async ctx => { const closed = new Promise(r => ctx.win.once('closed', r)); ctx.win.close(); await Promise.race([closed, ctx.sleep(6000)]); };
const clickFile = (ctx, name) => ctx.run("[...document.querySelectorAll('.fp-file')].find(b => b.textContent.trim().startsWith(" + JSON.stringify(name) + ")).click()");

module.exports = {
  setup({ base }) {
    const lab = path.join(base, 'lab'), lab2 = path.join(base, 'lab2');
    fs.mkdirSync(lab, { recursive: true }); fs.mkdirSync(lab2, { recursive: true });
    fs.writeFileSync(path.join(lab, 'plain.gb'), gbText('plain', 'ACGTACGTACGTACGT').replace(/\n/g, '\r\n'));       // a Windows file with no identifier
    fs.writeFileSync(path.join(lab, 'has-id.gb'), gbText('hasid', 'GGGGCCCCAATT', OLD));
    fs.writeFileSync(path.join(lab, 'seq.fa'), '>seq\nACGTACGTAC\n');
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const { lab, lab2 } = labs(dirs);
      const plain = path.join(lab, 'plain.gb'), hasId = path.join(lab, 'has-id.gb');
      const original = fs.readFileSync(plain, 'utf8');
      const h0 = sha(plain);
      dialogs.open = () => [lab];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length === 3");

      // opening a file and looking at it changes nothing and creates nothing
      await clickFile(ctx, 'plain.gb');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await sleep(1500);
      assert.strictEqual(sha(plain), h0, 'opening did not change the file');
      assert.ok(!fs.existsSync(path.join(lab, '.clonebio')));
      assert.ok(!/clonebio_id/.test(fs.readFileSync(plain, 'utf8')));

      // the first Save adds the identifier as one line, with the file's own line ends
      await run("document.getElementById('btn-save').click()");
      for (let i = 0; i < 50 && !/clonebio_id/.test(fs.readFileSync(plain, 'utf8')); i++) await sleep(200);
      const saved = fs.readFileSync(plain, 'utf8');
      assert.match(saved, /\/clonebio_id="[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}"\r\n/);
      assert.ok(!/[^\r]\n/.test(saved), 'line ends are still Windows line ends');
      const gone = saved.split('\r\n').filter(l => !/\/clonebio_id=/.test(l)).join('\r\n');
      assert.strictEqual(gone, original, 'everything else in the file is exactly as it was');
      const id = /clonebio_id="([^"]+)"/.exec(saved)[1];
      const m1 = fs.statSync(plain).mtimeMs, h1 = sha(plain);
      // a second Save, with nothing changed, writes nothing
      await sleep(1100);
      await run("document.getElementById('btn-save').click()");
      await sleep(1200);
      assert.deepStrictEqual([sha(plain), fs.statSync(plain).mtimeMs], [h1, m1], 'a second Save did not touch the file');
      assert.ok(!fs.readdirSync(lab).some(n => n.startsWith('.~clonebio-')), 'no temporary file is left behind');
      assert.ok(fs.readdirSync(dirs.userData + '/backups').length >= 1, 'the old version was kept as a backup');

      // a file that already has an identifier is not written at all by Save
      const hh = sha(hasId), hm = fs.statSync(hasId).mtimeMs;
      await clickFile(ctx, 'has-id.gb');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      await sleep(1100);
      await run("document.getElementById('btn-save').click()");
      await sleep(1200);
      assert.deepStrictEqual([sha(hasId), fs.statSync(hasId).mtimeMs], [hh, hm]);

      // a plain FASTA file stays plain
      await clickFile(ctx, 'seq.fa');
      await waitFor("!!document.getElementById('dlg-molecule')");           // ten letters are too few to tell DNA from protein: the person is asked
      await run("document.getElementById('dlg-molecule').querySelector('[data-act=DNA]').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 3");
      await run("document.getElementById('btn-save').click()");
      await sleep(1500);
      assert.ok(!/clonebio/.test(fs.readFileSync(path.join(lab, 'seq.fa'), 'utf8')));

      // another program copies has-id.gb: both are marked, and nothing is changed
      fs.copyFileSync(hasId, path.join(lab, 'has-id copy.gb'));
      await waitFor("document.querySelectorAll('.fp-dup:not(.fp-conflict)').length === 2", 10000);
      assert.strictEqual(sha(hasId), hh);
      await clickFile(ctx, 'has-id copy.gb');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 4");
      dialogs.message = o => (/same identifier as/.test(o.message || '') ? 1 : 0);
      await run("document.getElementById('btn-save').click()");
      const copy = path.join(lab, 'has-id copy.gb');
      for (let i = 0; i < 50 && !/clonebio_parent/.test(fs.readFileSync(copy, 'utf8')); i++) await sleep(200);
      const ct = fs.readFileSync(copy, 'utf8');
      assert.ok(dialogs.shown.some(o => /same identifier as "has-id\.gb"/.test(o.message || '')), 'the copy was asked about');
      assert.match(ct, new RegExp('/clonebio_parent="' + OLD + '"'));
      assert.match(ct, /Copied from has-id copy\.gb|Copied from/);
      assert.notStrictEqual(/clonebio_id="([^"]+)"/.exec(ct)[1], OLD, 'the copy has an identifier of its own');
      assert.strictEqual(sha(hasId), hh, 'the original was never changed');
      await waitFor("document.querySelectorAll('.fp-dup:not(.fp-conflict)').length === 0", 10000);

      // a rename made by another program is followed by the open tab, with the pin
      await run("(() => { const row = [...document.querySelectorAll('#tabbar .sb-item')].find(r => r.title.endsWith('plain.gb')); row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 30, clientY: 30 })); })()");
      await run("[...document.querySelectorAll('.ctx-item')].find(b => /Pin to the top/.test(b.textContent)).click()");
      fs.renameSync(plain, path.join(lab, 'renamed.gb'));
      await waitFor("!!document.querySelector('#sb-pinned [title$=\"renamed.gb\"]')", 10000);
      assert.strictEqual(sha(path.join(lab, 'renamed.gb')), h1, 'the renamed file is the same bytes');
      // a second folder is added, so a move between folders can be found again after a restart
      dialogs.open = () => [lab2];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelector('#sb-space-name').textContent === 'lab2'");
      let rec = null;
      for (let i = 0; i < 100 && !(rec && rec.seqId === id); i++) {   // the device state is written a moment after the change
        await sleep(200);
        try { rec = JSON.parse(fs.readFileSync(path.join(dirs.userData, 'device-state.json'), 'utf8')).tabs.find(t => t.path === path.join(lab, 'renamed.gb')); } catch (_) { rec = null; }
      }
      assert.ok(rec && rec.seqId === id, 'the open tab is remembered with its identifier');
      const ds = JSON.parse(fs.readFileSync(path.join(dirs.userData, 'device-state.json'), 'utf8'));
      assert.ok(ds.pins.some(p => p.path === path.join(lab, 'renamed.gb') && p.seqId === id), 'and so is the pin');
      dialogs.message = () => 0;
      await closeWindow(ctx);
      // while the app is closed, the file is moved into the other folder
      fs.renameSync(path.join(lab, 'renamed.gb'), path.join(lab2, 'moved-away.gb'));
    },
    async ctx => {
      const { assert, sleep, dirs } = ctx;
      const { lab, lab2 } = labs(dirs);
      const moved = path.join(lab2, 'moved-away.gb');
      // the tab belongs to the first bench, which is not the one on show: its place is read from the saved arrangement
      const read = () => { try { return JSON.parse(fs.readFileSync(path.join(dirs.userData, 'device-state.json'), 'utf8')); } catch (_) { return null; } };
      for (let i = 0; i < 75 && !(read() && read().tabs.some(t => t.path === moved)); i++) await sleep(200);
      const ds = read();
      assert.ok(ds.tabs.some(t => t.path === moved && t.seqId), 'the tab follows the moved file');
      assert.ok(ds.pins.some(p => p.path === moved), 'the pin follows it too');
      assert.ok(fs.readFileSync(moved, 'utf8').includes('clonebio_id'));
      for (const d of [lab, lab2]) assert.ok(!fs.existsSync(path.join(d, '.clonebio')), 'nothing was created in the folders');
    }
  ]
};
