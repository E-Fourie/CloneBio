// Wave 2 spec 02: the Synthesis check and CRISPR guides cards in the Cloning wizards tab work in the real window:
// the screening notice sits beside an order list, the
// synthesis check shows UNVERIFIED limits, and the guide finder lists guides with a heuristic score.
const fs = require('node:fs');
const path = require('node:path');
const PLASMID = path.join(__dirname, '..', '..', 'golden', 'seq', 'small-circular.gb');
const OTHER = path.join(__dirname, '..', '..', 'golden', 'seq', 'dam-dcm.gb');
const OUT = process.env.SHOT_OUT;

module.exports = {
  phases: [
    async ctx => {
      const { run, sleep, waitFor, dialogs, assert, win } = ctx;
      const shot = async n => { if (!OUT) return; await sleep(500); fs.writeFileSync(path.join(OUT, n + '.png'), (await win.webContents.capturePage()).toPNG()); };
      dialogs.open = () => [PLASMID];
      await run("document.getElementById('btn-open').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      dialogs.open = () => [OTHER];
      await run("document.getElementById('btn-open').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      await run("document.getElementById('btn-cloning').click()");
      const card = name => run("[...document.querySelectorAll('.cl-method')].find(b => b.textContent.includes('" + name + "')).click()");

      await waitFor("[...document.querySelectorAll('.cl-method')].some(b => b.textContent.includes('Synthesis check'))");

      // Synthesis check
      await card('Synthesis check');
      await waitFor("document.querySelector('[data-lim]')");
      const status = await run("[...document.querySelectorAll('.cl-form .wb-flag')].map(x => x.textContent)");
      assert.ok(status.length >= 6 && status.every(x => x === 'UNVERIFIED'), JSON.stringify(status));
      await run("document.querySelector('[data-run]').click()");
      await waitFor("document.querySelector('.cl-result .cl-product')");
      assert.ok(/UNVERIFIED/.test(await run("document.querySelector('.cl-result').textContent")));
      await run("document.querySelector('[data-act=split]').click()");
      await waitFor("document.querySelector('.cl-result h3')");
      await shot('synthesis');

      // CRISPR guides
      await card('CRISPR guides');
      await waitFor("!!document.querySelector('select[data-n=\"pam\"]')");
      await run("document.querySelector('[data-run]').click()");
      await waitFor("document.querySelectorAll('.cl-result table tbody tr').length >= 1");
      assert.ok(/heuristic/i.test(await run("document.querySelector('.cl-result').textContent")));
      await run("document.querySelector('[data-cr-pick]').click()");
      await waitFor("document.querySelector('.cl-result').textContent.includes('Oligos to clone')");
      const scope = await run("document.querySelector('.cl-result').textContent");
      assert.ok(/not a genome/.test(scope) && /Screen before you order/.test(scope));
      await shot('crispr');
      assert.deepStrictEqual(ctx.errors.filter(m => !/ResizeObserver loop/.test(m)), []);
    }
  ]
};
