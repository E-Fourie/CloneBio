// Wave 3 slice D in the real window: the Plate tool's qPCR analysis (an efficiency-aware ratio and a reference-gene ranking), fits with a decimal comma
// typed into a text box and a figure that draws every point and saves as PDF, the Recombinases card, and the specificity section of the Primers tab.
// Figures are checked by structure (how many points are drawn), never by pixels.
const fs = require('node:fs');
const path = require('node:path');
const PLASMID = path.join(__dirname, '..', '..', 'golden', 'seq', 'small-circular.gb');

// samples ctl and trt; targets T (target), R (reference), R2 (a second candidate); E = 2: T: ctl 24, trt 22; R: both 20 -> ratio 4
const QPCR = ['Well,Sample,Target,Cq'].concat([
  ['ctl', 'T', 24], ['ctl', 'T', 24], ['trt', 'T', 22], ['trt', 'T', 22], ['ctl', 'R', 20], ['ctl', 'R', 20], ['trt', 'R', 20], ['trt', 'R', 20],
  ['ctl', 'R2', 21], ['ctl', 'R2', 21], ['trt', 'R2', 21], ['trt', 'R2', 21], ['neg', 'T', 'Undetermined']
].map((r, i) => String.fromCharCode(65 + (i % 8)) + (Math.floor(i / 8) + 1) + ',' + r.join(','))).join('\n') + '\n';
const MM_COMMA = '0,5\t2\n1\t3,333333333\n2\t5\n4\t6,666666667\n8\t8\n16\t8,888888889\n';

module.exports = {
  phases: [
    async ctx => {
      const { run, sleep, waitFor, dialogs, assert, dirs } = ctx;
      const setVal = (sel, v, ev) => run("(() => { const e = document.querySelector(" + JSON.stringify(sel) + "); e.value = " + JSON.stringify(v) + "; e.dispatchEvent(new Event('" + (ev || 'input') + "', { bubbles: true })); })()");

      // ── Plate: qPCR analysis ──
      await run("document.getElementById('btn-plate').click()");
      await waitFor("!!document.querySelector('.pl')");
      await run("(() => { const input = document.querySelector('.pl [data-f=file]'); const dt = new DataTransfer(); dt.items.add(new File([" + JSON.stringify(QPCR) + "], 'run.csv', { type: 'text/csv' })); input.files = dt.files; input.dispatchEvent(new Event('change', { bubbles: true })); })()");
      await waitFor("/qPCR analysis/.test(document.querySelector('.pl').textContent)");
      await run("(() => { const c = document.querySelector('[data-q=ref][data-g=R]'); c.checked = true; c.dispatchEvent(new Event('change', { bubbles: true })); })()");
      await setVal('[data-q=cal]', 'ctl', 'change');
      await run("document.querySelector('[data-qa=run]').click()");
      await waitFor("document.querySelector('table[aria-label=\"Relative expression\"]')");
      const rows = await run("[...document.querySelectorAll('table[aria-label=\"Relative expression\"] tbody tr')].map(tr => [...tr.children].map(td => td.textContent))");
      const trt = rows.find(r => r[0] === 'trt' && r[1] === 'T'); assert.ok(trt, JSON.stringify(rows));
      assert.strictEqual(trt[2], '4', 'ratio 2^2 / 2^0'); assert.strictEqual((rows.find(r => r[0] === 'neg') || [])[2] || '', '–', 'an undetermined sample has no ratio');
      assert.match(await run("document.querySelector('.pl').textContent"), /assumed/, 'the assumed efficiency is stated');
      // a decimal comma typed as an efficiency is read
      await setVal('[data-q=eff][data-g=T]', '1,9');
      await run("document.querySelector('[data-qa=run]').click()");
      await waitFor("/3\\.61/.test(document.querySelector('table[aria-label=\"Relative expression\"]').textContent)");
      // reference ranking needs three genes
      await run("document.querySelector('[data-qa=stability]').click()");
      await waitFor("document.querySelector('table[aria-label=\"Reference gene stability\"]') || document.querySelector('.pl .bl-error')");

      // ── Plate: a fit with a decimal comma, every point drawn, saved as PDF ──
      await setVal('[data-fit=kind]', 'mm', 'change');
      await setVal('[data-fit=text]', MM_COMMA);
      await run("document.querySelector('[data-fa=run]').click()");
      await waitFor("document.querySelector('.pl .pl-fig svg')");
      assert.match(await run("document.querySelector('.pl').textContent"), /Vmax = 10[\s(]/);
      assert.strictEqual(await run("document.querySelectorAll('.pl .pl-fig svg circle').length"), 6, 'every point is drawn');
      const out = path.join(path.dirname(dirs.userData), 'fit-figure.pdf');
      dialogs.save = () => out;
      await run("document.querySelector('[data-fa=pdf]').click()");
      await sleep(800);
      assert.ok(fs.existsSync(out) && fs.readFileSync(out).slice(0, 5).toString() === '%PDF-', 'the figure was written as a PDF');
      // a line that is not two numbers is refused, not guessed
      await setVal('[data-fit=text]', '1\t2\nx\ty\n3\t4\n');
      await run("document.querySelector('[data-fa=run]').click()");
      await waitFor("/not two numbers/.test(document.querySelector('.pl').textContent)");

      // ── Cloning wizards: the Recombinases card ──
      dialogs.open = () => [PLASMID];
      await run("document.getElementById('btn-open').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length >= 1");
      await run("document.getElementById('btn-cloning').click()");
      await waitFor("[...document.querySelectorAll('.cl-method')].some(b => b.textContent.includes('Recombinases'))");
      await run("[...document.querySelectorAll('.cl-method')].find(b => b.textContent.includes('Recombinases')).click()");
      await waitFor("!!document.querySelector('select[data-n=kind]')");
      assert.match(await run("document.querySelector('.cl-form').textContent"), /UNVERIFIED/, 'sequences that were not checked are marked');
      await run("document.querySelector('[data-run]').click()");
      await waitFor("/No loxP site/.test(document.querySelector('.cl-result').textContent)");
      await setVal('select[data-n=kind]', 'gateway', 'change');
      await waitFor("!!document.querySelector('select[data-n=gw]')");
      await setVal('select[data-n=gw]', 'primers', 'change');
      await waitFor("!!document.querySelector('[data-n=fwd]')");
      await setVal('[data-n=fwd]', 'ATGGCTAGCAAAGGAGAA', 'change'); await setVal('[data-n=rev]', 'TTATTTGTATAGTTCATC', 'change');
      await run("document.querySelector('[data-run]').click()");
      await waitFor("/Primers with attB tails/.test(document.querySelector('.cl-result').textContent)");
      assert.match(await run("document.querySelector('.cl-result').textContent"), /UNVERIFIED/);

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
