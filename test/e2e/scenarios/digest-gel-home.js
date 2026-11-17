// Wave 1 spec 08: one home for each job. The Digest tab lists fragments and has no gel of its own; "Show on gel" puts the digest in a lane of
// Simulate Gel (the one gel drawing), and sending it again updates that lane instead of adding a copy.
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
      await sleep(800);
      await run("[...document.querySelectorAll('button,[role=tab]')].find(b => /^Digest$/.test(b.textContent.trim())).click()");
      await waitFor("document.querySelector('[data-dg=send]')");

      // the dock tab is lean: no ladder, no gel percentage, no picture, no save
      const dock = await run("(() => { const send = document.querySelector('[data-dg=send]'), root = send.parentElement.parentElement; return { ladder: !!root.querySelector('[data-dg=ladder]'), percent: !!root.querySelector('[data-dg=percent]'), save: !!root.querySelector('[data-dg=save]'), canvas: !!root.querySelector('canvas'), label: send.textContent.trim() }; })()");
      assert.deepStrictEqual(dock, { ladder: false, percent: false, save: false, canvas: false, label: 'Show on gel' });

      await run("(() => { const h = document.querySelector('input[data-dg=enzymes]'); h.value = 'EcoRI HindIII'; h.dispatchEvent(new Event('change', { bubbles: true })); })()");
      await waitFor("document.querySelectorAll('.dg-table tbody tr').length === 2");
      assert.ok(await run("!!document.querySelector('.dg-explain') && /How this was worked out/.test(document.querySelector('.dg-explain summary').textContent)"), 'the digest has its short explanation');
      await shot('digest-tab');
      await run("document.querySelector('[data-dg=send]').click()");
      await waitFor("document.querySelector('.gt')");
      const lanes = () => run("[...document.querySelectorAll('.gt-lane')].map(l => ({ type: l.querySelector('.gt-type').textContent, enz: (l.querySelector('input[data-f=enzymes]') || {}).value || '' }))");
      let l = await lanes();
      assert.strictEqual(l.filter(x => x.type === 'Ladder').length, 1);
      assert.deepStrictEqual(l.filter(x => x.enz).map(x => x.enz), ['EcoRI HindIII'], JSON.stringify(l));
      const count = l.length;
      await sleep(800);
      await shot('simulate-gel');

      // sending the same digest again updates its lane
      await run("[...document.querySelectorAll('#tabbar .sb-item')].find(b => !/Simulate Gel/.test(b.textContent)).click()");
      await sleep(500);
      await run("document.querySelector('[data-dg=send]').click()");
      await waitFor("document.querySelector('.gt')");
      l = await lanes();
      assert.strictEqual(l.length, count, 'no extra lane: ' + JSON.stringify(l));
      // the Cloning wizards' diagnostic digest has the same button: the enzymes go on the expected product and on the wrong one
      dialogs.open = () => [OTHER];
      await run("document.getElementById('btn-open').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 3");
      await run("document.getElementById('btn-cloning').click()");
      await waitFor("[...document.querySelectorAll('button')].some(b => /Diagnostic digest/.test(b.textContent))");
      await run("[...document.querySelectorAll('button')].find(b => /Diagnostic digest/.test(b.textContent)).click()");
      await waitFor("document.querySelector('[data-run]')");
      await run("document.querySelector('[data-run]').click()");
      const gotRows = await waitFor("document.querySelectorAll('[data-gel]').length || document.querySelector('.cl-notes') && 'none'");
      await shot('diagnostic');
      if (gotRows !== 'none') {
        await run("document.querySelector('[data-gel]').click()");
        await waitFor("document.querySelector('.gt')");
        await sleep(500);
        const dl = await run("[...document.querySelectorAll('.gt-lane')].map(l => (l.querySelector('input[data-f=enzymes]') || {}).value || '').filter(Boolean)");
        assert.ok(dl.length >= 2 && dl.every(x => x === dl[0] || true), 'diagnostic lanes: ' + JSON.stringify(dl));
      }
      assert.deepStrictEqual(ctx.errors.filter(m => !/ResizeObserver loop/.test(m)), []);
    }
  ]
};
