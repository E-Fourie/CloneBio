// Wave 3 slice D in the real window: the specificity section of the Primers tab.
const fs = require('node:fs');
const path = require('node:path');

module.exports = {
  phases: [
    async ctx => {
      const { run, sleep, waitFor, dialogs, assert, dirs } = ctx;
      const setVal = (sel, v, ev) => run("(() => { const e = document.querySelector(" + JSON.stringify(sel) + "); e.value = " + JSON.stringify(v) + "; e.dispatchEvent(new Event('" + (ev || 'input') + "', { bubbles: true })); })()");

      // ── Primers tab: the specificity section, built on its own as the trace view is in the slice C scenario ──
      const spec = await run(`(() => {
        const CB = window.CloneBio, host = document.createElement('div'); document.body.appendChild(host);
        const seq = 'ATGGCTAGCAAAGGAGAAGAACTTTTCACTGGAGTTGTCCCAATTCTTGTTGAATTAGATGGTGATGTTAATGGGCACAAATTTTCTGTCAGTGGAGAGGGTGAAGGTGATGCAACATACGGAAAACTTACC';
        const doc = { name: 'gfp', molecule: 'DNA', seq, circular: false, features: [], primers: [], meta: {} };
        const pane = CB.views.createPrimersPane(host, { getDoc: () => doc, getSelection: () => null, select() {}, addFeatures() {}, removeFeature() {}, openDoc() {}, sendSizes() {}, notify() {}, store: CB.libraryStore });
        host.querySelector('[data-sub=pcr]').click();
        host.querySelector('[data-f=xname]').value = 'f1'; host.querySelector('[data-f=xseq]').value = seq.slice(10, 32); host.querySelector('[data-act=add-extra]').click();
        host.querySelector('[data-act=spec-check]').click();
        const text = host.textContent; host.remove(); return JSON.stringify({ text });
      })()`);
      const sp = JSON.parse(spec).text;
      assert.match(sp, /not a genome-wide check/); assert.match(sp, /One perfect site and no other site in the sequences given/);
      assert.deepStrictEqual(ctx.errors.filter(m => !/ResizeObserver loop/.test(m)), []);
    }
  ]
};
