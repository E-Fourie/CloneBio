// Step 4: a folder opens one level at a time, shows files that other programs add without a refresh, follows a renamed open file,
// reloads a clean tab changed on disk, and viewing the folder creates nothing inside it.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');
const gb = (name, seq) => F.writeGenBank(F.makeDoc({ name, seq, circular: false }));

module.exports = {
  setup({ base }) {
    const dir = path.join(base, 'lib');
    fs.mkdirSync(path.join(dir, 'sub'), { recursive: true });
    fs.writeFileSync(path.join(dir, 'top.gb'), gb('top', 'ACGTACGTAC'));
    fs.writeFileSync(path.join(dir, 'sub', 'deep.gb'), gb('deep', 'GGGG'));
    for (let i = 0; i < 1200; i++) fs.writeFileSync(path.join(dir, 'many' + String(i).padStart(4, '0') + '.gb'), gb('m' + i, 'ACGT'));
  },
  phases: [
    async ({ run, waitFor, sleep, dialogs, assert, dirs }) => {
      const dir = path.join(path.dirname(dirs.userData), 'lib');
      const before = fs.readdirSync(dir).sort().join();
      dialogs.open = () => [dir];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelector('.fp-dirbtn')");
      assert.strictEqual(await run("document.querySelectorAll('.fp-file[data-key]').length"), 999, 'the first page holds 1000 entries: one folder and 999 files');
      assert.ok(await run("!!document.querySelector('.fp-more')"));
      await run("document.querySelector('.fp-more').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length === 1201");
      await run("document.querySelector('.fp-dirbtn').click()");
      await waitFor("[...document.querySelectorAll('.fp-file')].some(b => b.textContent === 'deep.gb')");
      // an open file is followed when another program renames it
      await run("[...document.querySelectorAll('.fp-file')].find(b => b.textContent === 'top.gb').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      fs.writeFileSync(path.join(dir, 'brand-new.gb'), gb('brand', 'TTTT'));
      await waitFor("[...document.querySelectorAll('.fp-file')].some(b => b.textContent === 'brand-new.gb')", 10000);
      fs.renameSync(path.join(dir, 'top.gb'), path.join(dir, 'renamed.gb'));
      await waitFor("document.querySelector('#tabbar .sb-item').title.endsWith('renamed.gb')", 10000);
      // a clean open tab is reloaded when its file changes
      fs.writeFileSync(path.join(dir, 'renamed.gb'), gb('top', 'A'.repeat(33)));
      await waitFor("/33 bp/.test(document.querySelector('#tabbar .sb-meta').textContent)", 10000);
      // searching goes through the index
      await run("(() => { const s = document.querySelector('.fp-search'); s.value = 'deep'; s.dispatchEvent(new Event('input')); })()");
      await waitFor("[...document.querySelectorAll('.fp-file')].length === 1 && document.querySelector('.fp-file').textContent === 'deep.gb'");
      await sleep(1500);
      assert.deepStrictEqual(fs.readdirSync(dir).sort().filter(n => !/brand-new|renamed|top\.gb/.test(n)).join(), before.split(',').filter(n => n !== 'top.gb').join(), 'nothing was created inside the folder');
      assert.ok(!fs.existsSync(path.join(dir, '.clonebio')));
    }
  ]
};
