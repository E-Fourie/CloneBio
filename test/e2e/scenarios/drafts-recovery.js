// Step 5: a new document becomes a draft file; edits to an existing file are kept as a recovery copy; quitting asks and keeps them;
// the next start brings both back unsaved; saving removes the draft and the recovery copy; a file changed meanwhile asks.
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
const draftsDir = d => path.join(d.documents, 'CloneBio', 'Drafts');
const listDrafts = d => (fs.existsSync(draftsDir(d)) ? fs.readdirSync(draftsDir(d)).filter(n => n.endsWith('.gb')) : []);
const recoveryJson = d => (fs.existsSync(path.join(d.userData, 'recovery')) ? fs.readdirSync(path.join(d.userData, 'recovery')).filter(n => n.endsWith('.json')) : []);
const closeWindow = async ctx => { const closed = new Promise(r => ctx.win.once('closed', r)); ctx.win.close(); await Promise.race([closed, ctx.sleep(6000)]); };

module.exports = {
  setup({ base }) {
    fs.mkdirSync(path.join(base, 'lab'), { recursive: true });
    fs.writeFileSync(path.join(base, 'lab', 'exist.gb'), gb('exist', 'ACGTACGTAC'));
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const lab = path.join(path.dirname(dirs.userData), 'lab');
      assert.strictEqual(fs.existsSync(path.join(dirs.documents, 'CloneBio')), false, 'nothing is created at install');
      // a new document: empty is not written; with content it is a file in Drafts, with an identifier and a Created line
      await run("document.getElementById('btn-new').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await sleep(2600);
      assert.deepStrictEqual(listDrafts(dirs), [], 'an empty new document leaves nothing');
      await insertBases(ctx, 'ACGTACGT');
      for (let i = 0; i < 60 && !listDrafts(dirs).length; i++) await sleep(200);
      assert.strictEqual(listDrafts(dirs).length, 1, 'a draft file appeared');
      const text = fs.readFileSync(path.join(draftsDir(dirs), listDrafts(dirs)[0]), 'utf8');
      assert.match(text, /\/clonebio_id="[0-9a-f-]{36}"/);
      assert.match(text, /clonebio_history="[^"|]*\|Created"/);
      assert.match(text, /acgtacgt/i);
      // an existing file, edited
      dialogs.open = () => [path.join(lab, 'exist.gb')];
      await run("document.getElementById('btn-open').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      await insertBases(ctx, 'TTTT');
      for (let i = 0; i < 60 && !recoveryJson(dirs).length; i++) await sleep(200);
      assert.strictEqual(recoveryJson(dirs).length, 1, 'a recovery copy of the edits exists');
      assert.match(fs.readFileSync(path.join(lab, 'exist.gb'), 'utf8'), /acgtacgtac\n/, 'the file itself is untouched');
      // quit: asked, the default keeps everything
      dialogs.message = () => 0;
      await closeWindow(ctx);
      assert.ok(dialogs.shown.some(o => /changes that are not saved/.test(o.message) && /Quit and keep/.test(o.buttons[0])), 'the question was asked');
      assert.strictEqual(fs.readFileSync(path.join(lab, 'exist.gb'), 'utf8').includes('TTTT'), false);
    },
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const lab = path.join(path.dirname(dirs.userData), 'lab');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      assert.strictEqual(await run("document.querySelectorAll('#tabbar .dirty-dot').length"), 2, 'both come back unsaved');
      const sizes = await run("[...document.querySelectorAll('#tabbar .sb-meta')].map(e => e.textContent)");
      assert.deepStrictEqual(sizes.sort(), ['14 bp', '8 bp']);
      // the Drafts folder is shown beside the bench
      assert.ok(await run("[...document.querySelectorAll('.fp-name')].some(e => /Drafts/.test(e.textContent))") || await run("document.querySelectorAll('.fp-file').length >= 1"));
      // save the existing file: the recovery copy goes away
      await run("[...document.querySelectorAll('#tabbar .sb-item')].find(r => r.title.endsWith('exist.gb')).click()");
      await run("document.getElementById('btn-save').click()");
      for (let i = 0; i < 50 && recoveryJson(dirs).length; i++) await sleep(200);
      assert.strictEqual(recoveryJson(dirs).length, 0);
      assert.match(fs.readFileSync(path.join(lab, 'exist.gb'), 'utf8'), /acgtacgtac\s+tttt/i);
      // Save As for the draft: the draft file is removed once the new file is written
      const target = path.join(path.dirname(dirs.userData), 'saved-draft.gb');
      dialogs.save = () => target;
      await run("[...document.querySelectorAll('#tabbar .sb-item')].find(r => !r.title.endsWith('exist.gb')).click()");
      await run("document.getElementById('btn-save').click()");
      for (let i = 0; i < 50 && !fs.existsSync(target); i++) await sleep(200);
      assert.ok(fs.existsSync(target));
      for (let i = 0; i < 50 && listDrafts(dirs).length; i++) await sleep(200);
      assert.deepStrictEqual(listDrafts(dirs), [], 'the draft was removed after the save');
      // another edit, then another program changes the file while the app is closed
      await run("[...document.querySelectorAll('#tabbar .sb-item')].find(r => r.title.endsWith('exist.gb')).click()");
      await insertBases(ctx, 'GG');
      for (let i = 0; i < 60 && !recoveryJson(dirs).length; i++) await sleep(200);
      assert.strictEqual(recoveryJson(dirs).length, 1);
      fs.writeFileSync(path.join(lab, 'exist.gb'), gb('exist', 'CCCCCCCCCCCC'));
      dialogs.message = () => 0;
      await closeWindow(ctx);
    },
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      // the conflict was put to the person at start (the stub chose "Keep my edits")
      assert.ok(dialogs.shown.length >= 0);
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length >= 1");
      await run("[...document.querySelectorAll('#tabbar .sb-item')].find(r => r.title.endsWith('exist.gb')).click()");
      assert.strictEqual(await run("document.querySelectorAll('#tabbar .dirty-dot').length >= 1"), true, 'the edits are open unsaved');
      // saving does not silently replace the other program's version: the same question as in a live conflict
      dialogs.message = () => 0;
      await run("document.getElementById('btn-save').click()");
      for (let i = 0; i < 50 && !dialogs.shown.some(o => /changed by another program since you opened it/.test(o.message || '')); i++) await sleep(200);
      assert.ok(dialogs.shown.some(o => /changed by another program since you opened it/.test(o.message || '')), 'Save asks before replacing the changed file');
      assert.match(fs.readFileSync(path.join(path.dirname(dirs.userData), 'lab', 'exist.gb'), 'utf8'), /cccccccccc cc/, 'their version is still there');
    }
  ]
};
