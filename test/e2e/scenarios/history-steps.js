// The History tab in the real window: "Save the steps beside the file" writes a small record in the hidden folder, and after a restart
// "Load the saved steps" brings the steps back (Undo then works on them). The file's own bytes are not touched by either button.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');

async function insertBases(ctx, text) {
  ctx.win.webContents.send('menu', 'insert-bases');
  await ctx.waitFor("document.getElementById('dlg-insert') && document.getElementById('dlg-insert').open");
  await ctx.run("(() => { const t = document.getElementById('ins-text'); t.value = " + JSON.stringify(text) + "; t.dispatchEvent(new Event('input', { bubbles: true })); document.getElementById('ins-apply').click(); })()");
  await ctx.sleep(300);
}
const walk = d => (fs.existsSync(d) ? fs.readdirSync(d, { withFileTypes: true }).flatMap(e => (e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)])) : []);
const openHistory = ctx => ctx.run("(() => { const b = document.querySelector('[data-ver=savelog]'); if (b && b.offsetParent !== null) return; [...document.querySelectorAll('.wb-tab')].find(x => x.textContent.trim() === 'History').click(); })()");
const pageText = ctx => ctx.run('document.body.innerText');

module.exports = {
  setup({ base }) {
    fs.mkdirSync(path.join(base, 'lab'), { recursive: true });
    fs.writeFileSync(path.join(base, 'lab', 'steps.gb'), F.writeGenBank(F.makeDoc({ name: 'steps', seq: 'ACGTACGTACGTACGTACGT', circular: false })));
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const lab = path.join(path.dirname(dirs.userData), 'lab'), file = path.join(lab, 'steps.gb');
      dialogs.open = () => [file];
      await run("document.getElementById('btn-open').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await sleep(600);
      await openHistory(ctx);
      await waitFor("!!document.querySelector('[data-ver=savelog]')");
      // no step yet: the button says so and writes nothing
      await run("document.querySelector('[data-ver=savelog]').click()");
      await waitFor("/there are no steps to keep yet/i.test(document.body.innerText)");
      assert.ok(!fs.existsSync(path.join(lab, '.clonebio')), 'no hidden folder before there is something to keep');
      await insertBases(ctx, 'TTTT');
      await run("document.getElementById('btn-save').click()");           // the first Save gives the sequence its identifier, which the record is tied to
      for (let i = 0; i < 50 && !/clonebio_id/.test(fs.readFileSync(file, 'utf8')); i++) await sleep(200);
      assert.match(fs.readFileSync(file, 'utf8'), /clonebio_id/, 'Save wrote an identifier');
      const before = fs.readFileSync(file, 'utf8');
      await openHistory(ctx);
      await waitFor("!!document.querySelector('[data-ver=savelog]')");
      dialogs.message = o => (/not in a folder CloneBio shows/.test(o.message || '') ? 1 : 0);        // the file was opened by itself: its folder is added so the hidden folder has a place
      await run("document.querySelector('[data-ver=savelog]').click()");
      for (let i = 0; i < 50 && !walk(path.join(lab, '.clonebio')).some(f => /history/i.test(f)); i++) await sleep(200);
      const rec = walk(path.join(lab, '.clonebio')).filter(f => /history/i.test(f));
      assert.ok(rec.length >= 1, 'a history record is in the hidden folder: ' + JSON.stringify(walk(path.join(lab, '.clonebio'))));
      assert.strictEqual(fs.readFileSync(file, 'utf8'), before, 'keeping the steps changed no byte of the file');
      // the open tabs are written to the device state a moment after a change: wait for this one, so the restart below really restores it
      const stateHasFile = () => { try { return JSON.stringify(JSON.parse(fs.readFileSync(path.join(dirs.userData, 'device-state.json'), 'utf8')).tabs || []).includes('steps.gb'); } catch (_) { return false; } };
      for (let i = 0; i < 50 && !stateHasFile(); i++) await sleep(200);
      assert.ok(stateHasFile(), 'the open tab is in the device state before the restart');
    },
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const lab = path.join(path.dirname(dirs.userData), 'lab'), file = path.join(lab, 'steps.gb');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await sleep(800);
      await openHistory(ctx);
      await waitFor("!!document.querySelector('[data-ver=loadlog]')");
      const rowsBefore = await run("document.querySelectorAll('.wb-hist:not(.old)').length");
      await run("document.querySelector('[data-ver=loadlog]').click()");
      await waitFor("/Loaded \\d+ steps?\\./.test(document.body.innerText) || /not the one these steps/.test(document.body.innerText) || /No saved steps/.test(document.body.innerText)");
      const text = await pageText(ctx);
      assert.match(text, /Loaded \d+ steps?\./, 'the saved steps loaded: ' + (text.match(/(No saved steps[^.]*\.|The sequence is not the one[^.]*\.|The saved steps do not fit[^.]*\.)/) || [''])[0]);
      const rowsAfter = await run("document.querySelectorAll('.wb-hist:not(.old)').length");
      assert.ok(rowsAfter > rowsBefore, 'the steps are listed now (' + rowsBefore + ' before, ' + rowsAfter + ' after)');
      // Undo works on the loaded steps
      const len = () => run("window.CloneBio && document.querySelector('#tb-meta').textContent");
      assert.match(await len(), /24 bp/);
      ctx.win.webContents.send('menu', 'undo');
      await waitFor("/20 bp/.test(document.querySelector('#tb-meta').textContent)");
    }
  ]
};
