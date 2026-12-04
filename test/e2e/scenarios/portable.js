// Step 9: a CloneBio.portable marker beside the exe keeps everything on the stick, with paths relative to the exe, and the stick can come back
// under another name (the stand-in for another drive letter). Run on this computer by setting PORTABLE_EXECUTABLE_DIR, the variable the
// Windows portable exe sets; the real exe and a real drive-letter change need a Windows machine.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');
const gb = (name, seq) => F.writeGenBank(F.makeDoc({ name, seq, circular: false }));
const closeWindow = async ctx => { const closed = new Promise(r => ctx.win.once('closed', r)); ctx.win.close(); await Promise.race([closed, ctx.sleep(6000)]); };

module.exports = {
  env: ({ base, phase }) => ({ PORTABLE_EXECUTABLE_DIR: path.join(base, phase === 0 ? 'stick' : 'stick-again', 'tools') }),
  setup({ base }) {
    const exe = path.join(base, 'stick', 'tools'), seqs = path.join(base, 'stick', 'seqs');
    fs.mkdirSync(exe, { recursive: true }); fs.mkdirSync(seqs, { recursive: true });
    fs.writeFileSync(path.join(exe, 'CloneBio.portable'), 'Data\n');
    fs.writeFileSync(path.join(seqs, 'a.gb'), gb('alpha', 'ACGTACGTAC'));
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const base = path.dirname(dirs.userData), exe = path.join(base, 'stick', 'tools'), seqs = path.join(base, 'stick', 'seqs');
      dialogs.open = () => [seqs];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length === 1");
      await run("document.querySelector('.fp-file').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      const data = path.join(exe, 'Data');
      const readDs = () => { try { return JSON.parse(fs.readFileSync(path.join(data, 'device-state.json'), 'utf8')); } catch (_) { return null; } };
      for (let i = 0; i < 60 && !(readDs() && readDs().tabs.some(t => t.kind === 'doc')); i++) await sleep(200);
      assert.deepStrictEqual(fs.readdirSync(exe).sort(), ['CloneBio.portable', 'Data'], 'only the data folder was made beside the exe');
      assert.ok(fs.existsSync(path.join(data, 'Chromium')), 'the browser profile is on the stick');
      assert.ok(!fs.existsSync(path.join(dirs.userData, 'device-state.json')), 'the usual app-data folder was not used');
      const ds = readDs();
      assert.strictEqual(ds.spaces.find(z => z.folders.length).folders[0].path, 'rel:../seqs');
      assert.strictEqual(ds.tabs.find(t => t.kind === 'doc').path, 'rel:../seqs/a.gb');
      assert.strictEqual(JSON.parse(fs.readFileSync(path.join(data, 'roots.json'), 'utf8')).folders[0].path, 'rel:../seqs');
      await closeWindow(ctx);
      // the stick comes back under another name
      fs.renameSync(path.join(base, 'stick'), path.join(base, 'stick-again'));
    },
    async ctx => {
      const { run, waitFor, assert, dirs } = ctx;
      const base = path.dirname(dirs.userData);
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length === 1", 12000);
      assert.strictEqual(await run("document.querySelector('.fp-file').textContent.trim()"), 'a.gb', 'the folder on the stick is found again');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      assert.ok((await run("document.querySelector('#tabbar .sb-item').title")).startsWith(path.join(fs.realpathSync.native(base), 'stick-again', 'seqs')) || (await run("document.querySelector('#tabbar .sb-item').title")).includes('stick-again'), 'and so is the open tab');
    }
  ]
};
