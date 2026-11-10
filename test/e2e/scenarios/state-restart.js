// Step 3: folder benches, pins and settings come back after a restart; a restored tab is read from its file again.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');

const gb = (name, seq) => F.writeGenBank(F.makeDoc({ name, seq, circular: false }));

module.exports = {
  setup({ base }) {
    const dir = path.join(base, 'seqs');
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'alpha.gb'), gb('alpha', 'ACGTACGTAC'));
    fs.writeFileSync(path.join(dir, 'beta.gb'), gb('beta', 'GGGGCCCC'));
  },
  phases: [
    async ({ run, waitFor, sleep, dialogs, assert, dirs }) => {
      const dir = path.join(path.dirname(dirs.userData), 'seqs');
      dialogs.open = () => [dir];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file').length === 2");
      await run("document.querySelector('.fp-file').click()");                       // alpha.gb
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await run("CloneBio.libraryStore.setSetting('dam', true)");
      await sleep(1500);                                                              // the state is written a moment after a change
      const ds = JSON.parse(fs.readFileSync(path.join(dirs.userData, 'device-state.json'), 'utf8'));
      assert.strictEqual(ds.schema, 1);
      assert.strictEqual(ds.spaces.some(z => z.folders.length === 1 && z.folders[0].path === dir), true);
      const st = JSON.parse(fs.readFileSync(path.join(dirs.userData, 'settings.json'), 'utf8'));
      assert.strictEqual(st.settings.dam, true);
      // another program changes the file while the app is closed
      fs.writeFileSync(path.join(dir, 'alpha.gb'), gb('alpha', 'TTTTTTTTTTTTTTTTTTTT'));
    },
    async ({ run, waitFor, assert }) => {
      await waitFor("document.querySelectorAll('.fp-file').length === 2");            // the folder bench is back, listed again
      assert.strictEqual(await run("document.querySelector('#sb-space-name').textContent"), 'seqs');
      assert.strictEqual(await run("CloneBio.libraryStore.getSetting('dam', false)"), true);
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      assert.match(await run("document.querySelector('#tabbar .sb-meta').textContent"), /20 bp/);      // read from the file as it is now, not from a stored copy
    }
  ]
};
