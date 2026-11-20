// Step 6, for real: the previous release (git revision 3e68c55) is run first and leaves its documents in the browser's own storage; then
// this version starts on the same profile. Unsaved and path-less documents must come out as files in Documents/CloneBio/Recovered, the
// person's own file must not change, the old keys must still be there, and a further start must change nothing.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');
const gb = (name, seq) => F.writeGenBank(F.makeDoc({ name, seq, circular: false }));

async function insertBases(ctx, text) {
  ctx.win.webContents.send('menu', 'insert-bases');
  await ctx.waitFor("document.getElementById('dlg-insert') && document.getElementById('dlg-insert').open");
  await ctx.run("(() => { const t = document.getElementById('ins-text'); t.value = " + JSON.stringify(text) + "; t.dispatchEvent(new Event('input', { bubbles: true })); document.getElementById('ins-apply').click(); })()");
  await ctx.sleep(300);
}
const recoveredDir = d => path.join(d.documents, 'CloneBio', 'Recovered');
const recovered = d => { const out = []; const walk = x => { for (const n of fs.existsSync(x) ? fs.readdirSync(x) : []) { const f = path.join(x, n); fs.statSync(f).isDirectory() ? walk(f) : out.push(f); } }; walk(recoveredDir(d)); return out.sort(); };

module.exports = {
  oldApp: '3e68c55',
  oldPhases: [0],
  setup({ base }) {
    fs.mkdirSync(path.join(base, 'lab'), { recursive: true });
    const text = gb('mine', 'ACGTACGTAC');
    fs.writeFileSync(path.join(base, 'lab', 'mine.gb'), text);
    fs.writeFileSync(path.join(base, 'mine.original'), text);
  },
  phases: [
    // the previous release: an unsaved new sequence, and an edited-but-unsaved copy of a file
    async ctx => {
      const { run, waitFor, sleep, dialogs, dirs, electron } = ctx;
      const lab = path.join(path.dirname(dirs.userData), 'lab');
      await run("document.getElementById('btn-new').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await insertBases(ctx, 'GGGGCCCCAAAATTTT');
      dialogs.open = () => [path.join(lab, 'mine.gb')];
      await run("document.getElementById('btn-open').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      await insertBases(ctx, 'TTTT');
      await sleep(2500);                                                   // the old version saves its session a moment after each change
      if (!(await run("localStorage.getItem('clonebio.session')"))) throw new Error('the previous version did not keep a session');
      electron.app.quit();
      await sleep(2500);
    },
    // this version, first start
    async ctx => {
      const { run, waitFor, sleep, assert, dirs } = ctx;
      const lab = path.join(path.dirname(dirs.userData), 'lab');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      assert.strictEqual(await run("localStorage.getItem('clonebio.session') !== null"), true, 'the old keys are kept');
      const files = recovered(dirs);
      assert.strictEqual(files.length, 2, files.join('\n'));
      const texts = files.map(f => fs.readFileSync(f, 'utf8'));
      assert.ok(texts.some(t => /LOCUS\s+Untitled|LOCUS\s+\S+\s+16 bp/.test(t) && /ggggccccaaaatttt/i.test(t.replace(/\s/g, '').replace(/\d/g, ''))), 'the unsaved new sequence is a file');
      assert.ok(texts.some(t => /acgtacgtac/i.test(t) && /tttt/i.test(t)), 'the unsaved edits are a file');
      assert.strictEqual(fs.readFileSync(path.join(lab, 'mine.gb'), 'utf8'), fs.readFileSync(path.join(path.dirname(dirs.userData), 'mine.original'), 'utf8'), 'the person\'s own file is untouched');
      assert.ok(fs.existsSync(path.join(dirs.userData, 'legacy')) && fs.readdirSync(path.join(dirs.userData, 'legacy')).length === 1, 'the raw snapshot exists');
      assert.strictEqual(JSON.parse(fs.readFileSync(path.join(dirs.userData, 'migrations.json'), 'utf8')).legacySession.state, 'done');
      // the familiar picture: the edited file is open again with its edits, unsaved
      const dirty = await run("document.querySelectorAll('#tabbar .dirty-dot').length");
      assert.strictEqual(dirty, 1, 'the edited file is unsaved');
      assert.ok(await run("[...document.querySelectorAll('#tabbar .sb-item')].some(r => r.title.endsWith('mine.gb'))"));
      assert.ok(await run("[...document.querySelectorAll('.sb-dot')].length >= 2"), 'a Recovered bench exists');
      await sleep(1200);
    },
    // and again: nothing changes
    async ctx => {
      const { run, waitFor, assert, dirs } = ctx;
      const before = recovered(dirs).map(f => fs.readFileSync(f, 'utf8'));
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      assert.deepStrictEqual(recovered(dirs).map(f => fs.readFileSync(f, 'utf8')), before);
      assert.strictEqual(fs.readdirSync(path.join(dirs.userData, 'legacy')).length, 1);
      assert.strictEqual(await run("document.querySelectorAll('#tabbar .dirty-dot').length"), 1);
    },
    // the cleanup step: the old copy is described, the recovered files stay, and the removal (answered Delete) takes the old copy and only that
    async ctx => {
      const { run, waitFor, assert, dirs } = ctx;
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      const info = await run("window.CloneBioHost.legacy.cleanup.info().then(i => ({ done: i.done, files: i.files, recovered: i.recovered.length, oldKeys: i.oldKeys }))");
      assert.strictEqual(info.done, true); assert.strictEqual(info.files, 1); assert.ok(info.recovered >= 1, 'the recovered files are listed'); assert.ok(info.oldKeys >= 1, 'the old browser entries are still there');
      const before = recovered(dirs).map(f => fs.readFileSync(f, 'utf8'));
      const r = await run("window.CloneBioHost.legacy.cleanup.run()");
      assert.strictEqual(r.deleted, true);
      assert.ok(!fs.existsSync(path.join(dirs.userData, 'legacy')), 'the safety copy is gone');
      assert.deepStrictEqual(recovered(dirs).map(f => fs.readFileSync(f, 'utf8')), before, 'the recovered files are untouched');
      assert.ok(fs.existsSync(path.join(dirs.userData, 'device-state.json')) && fs.existsSync(path.join(dirs.userData, 'migrations.json')));
      assert.strictEqual(await run("window.CloneBioHost.legacy.cleanup.info().then(i => i.oldKeys)"), 0, 'the old browser entries are gone');
      assert.ok(await run("!!document.querySelector('#tabbar')"), 'the app still works');
    }
  ]
};
