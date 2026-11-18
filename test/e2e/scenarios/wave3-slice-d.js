// Wave 3 slice D in the real window: the specificity section and the mutagenesis section of the Primers tab.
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
      // ── Primers tab: mutagenesis from the selected bases (ranked methods, saturation of the codons selected) ──
      const mut = await run(`(() => {
        const CB = window.CloneBio, host = document.createElement('div'); document.body.appendChild(host);
        let seq = ''; const U = 'ATGGCTAGCAAAGGAGAAGAACTTTTCACTGGAGTTGTCCCAATTCTTGTTGAATTAGATGGTGATGTTAATGGGCACAAATTTTCTGTCAGTGGAGAGGGTGAAGGTGATGCAACATACGGAAAACTTACC';
        while (seq.length < 600) seq += U + 'GGATCCAAGCTT';
        const doc = { name: 'p', molecule: 'DNA', seq, circular: true, features: [{ id: 1, type: 'CDS', name: 'cds', strand: 1, locations: [{ from: 0, to: 126, strand: 1 }], qualifiers: {}, color: null }], primers: [], meta: {} };
        let sel = { from: 300, to: 303 };
        const pane = CB.views.createPrimersPane(host, { getDoc: () => doc, getSelection: () => sel, select() {}, addFeatures() {}, removeFeature() {}, openDoc() {}, sendSizes() {}, notify() {}, store: CB.libraryStore });
        pane.showSub('mut');
        host.querySelector('[data-m=replacement]').value = 'GCC'; host.querySelector('[data-m=replacement]').dispatchEvent(new Event('input', { bubbles: true }));
        host.querySelector('[data-act=mut-design]').click();
        const first = host.querySelector('.pp-mut').textContent;
        sel = { from: 3, to: 9 }; pane.showSub('mut');
        host.querySelector('[data-m=sat]').click();
        host.querySelector('[data-act=mut-design]').click();
        const second = host.querySelector('.pp-mut').textContent;
        host.remove(); return JSON.stringify({ first, second });
      })()`);
      const mu = JSON.parse(mut);
      assert.match(mu.first, /Methods?|Method/); assert.match(mu.first, /Primers/); assert.match(mu.second, /Codon 2/); assert.match(mu.second, /Codon 3/);
      assert.deepStrictEqual(ctx.errors.filter(m => !/ResizeObserver loop/.test(m)), []);
    }
  ]
};
