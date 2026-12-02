// Wave 2 slice A in the real window: a file with many records asks which to open (record picker), the Protein pane reads a spliced coding feature
// across its join and works out the effect of a change, the stretches table is labelled as heuristic, and the alignment tab can add to an
// alignment, keep codons together and draw a tree and a logo as SVG text.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');

const many = Array.from({ length: 12 }, (_, i) => '>rec' + (i + 1) + '\nACGTACGTACGT' + 'ACGT'.repeat(i) + '\n').join('');
// exon 1 ATGGC, intron GTAAGT, exon 2 CTAAA: the joined coding sequence is ATGGCCTAAA
const SPLICED = 'ATGGC' + 'GTAAGT' + 'CTAAA';
const gene = F.writeGenBank(F.makeDoc({ name: 'spliced', seq: SPLICED, circular: false, features: [{ id: 1, type: 'CDS', name: 'g', strand: 1, locations: [{ from: 0, to: 5, strand: 1 }, { from: 11, to: 16, strand: 1 }], qualifiers: {}, color: null }] }));

module.exports = {
  setup({ base }) {
    const lab = path.join(base, 'lab');
    fs.mkdirSync(lab, { recursive: true });
    fs.writeFileSync(path.join(lab, 'many.fa'), many);
    fs.writeFileSync(path.join(lab, 'spliced.gb'), gene);
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const lab = path.join(path.dirname(dirs.userData), 'lab');
      dialogs.open = () => [lab];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length === 2");

      // the picker
      await run("[...document.querySelectorAll('.fp-file')].find(b => b.textContent.trim().startsWith('many.fa')).click()");
      await waitFor("!!document.getElementById('dlg-records') && !!document.getElementById('dlg-records').querySelector('.rp-list input')");
      assert.strictEqual(await run("document.getElementById('dlg-records').querySelectorAll('.rp-list input[type=checkbox]').length"), 12, 'twelve records are listed');
      assert.strictEqual(await run("document.querySelectorAll('#tabbar .sb-item').length"), 0, 'nothing opens before the person chooses');
      await run("document.getElementById('dlg-records').querySelector('[data-f=find]').value = 'rec4'; document.getElementById('dlg-records').querySelector('[data-f=find]').dispatchEvent(new Event('input', { bubbles: true }))");
      assert.strictEqual(await run("document.getElementById('dlg-records').querySelectorAll('.rp-list input[type=checkbox]').length"), 1, 'Find narrows the list to rec4');
      await run("document.getElementById('dlg-records').querySelector('.rp-list input').click()");
      await run("document.getElementById('dlg-records').querySelector('[data-act=open]').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      const names = await run("[...document.querySelectorAll('#tabbar .sb-item .sb-name')].map(n => n.textContent.trim())");
      assert.deepStrictEqual(names.sort(), ['rec1', 'rec4'], 'the first record (ticked at the start) and rec4 are open');
      await waitFor("!document.getElementById('dlg-records')"); // the picker closed and was removed

      // the protein pane, in a detached container, on the spliced gene
      const html = await run(`(() => {
        const CB = window.CloneBio, doc = CB.formats.parse('s.gb', new TextEncoder().encode(${JSON.stringify(gene)})).docs[0];
        const host = document.createElement('div'); document.body.appendChild(host);
        const pane = CB.views.createProteinPane(host, { getDoc: () => doc, openDoc() {}, getEnzymeLists: () => [] });
        const first = host.querySelector('.pp').innerHTML;
        const set = (f, v) => { const e = host.querySelector('[data-f=' + f + ']'); e.value = v; e.dispatchEvent(new Event('change', { bubbles: true })); };
        set('vpos', '13'); set('vlen', '1'); set('vbases', 'A');       // the T of TAA (coding base 7) becomes A: the stop is lost
        const after = host.innerHTML;
        return JSON.stringify({ first, after });
      })()`);
      const { first, after } = JSON.parse(html);
      assert.match(first, /1 codon is split across a join/, 'the codon split by the intron is reported');
      assert.match(first, /Effect of a change/);
      assert.match(first, /Stretches found by simple rules/); assert.match(first, /HEURISTIC/); assert.match(first, /not taken from a published source/);
      assert.match(after, /Stop lost: the protein runs on/);
      assert.match(after, /p\.Ter3Lysext/);

      // the alignment tab views: tree and logo as SVG text
      const fig = await run(`(() => {
        const CB = window.CloneBio, rows = ['ATGAAACCCGGG', 'ATGAAACCGGGG', 'ATG---CCCGGG', 'ATGAAATCCGGG'];
        const T = CB.phylo.neighbourJoining(CB.phylo.distances(rows).matrix, ['a', 'b', 'c', 'd']);
        const tree = CB.scene.toSvg(CB.phylo.treeScene(T)), logo = CB.scene.toSvg(CB.logo.logoScene(rows));
        const wrap = document.createElement('div'); wrap.innerHTML = tree.replace(/^<\\?xml[^>]*>\\s*/, '') + logo.replace(/^<\\?xml[^>]*>\\s*/, ''); document.body.appendChild(wrap);
        return JSON.stringify({ svgs: wrap.querySelectorAll('svg').length, treeText: [...wrap.querySelectorAll('svg')[0].querySelectorAll('text')].map(t => t.textContent), logoLetters: wrap.querySelectorAll('svg')[1].querySelectorAll('text[font-weight=bold]').length,
          codon: CB.codonalign.codonAlign(['ATGAAACCCGGG', 'ATGCCCGGG']).rows, errors: 0 });
      })()`);
      const f = JSON.parse(fig);
      assert.strictEqual(f.svgs, 2);
      for (const n of ['a', 'b', 'c', 'd']) assert.ok(f.treeText.includes(n), 'tip ' + n + ' is text in the tree');
      assert.ok(f.logoLetters >= 12, 'the logo has letters');
      assert.deepStrictEqual(f.codon, ['ATGAAACCCGGG', 'ATG---CCCGGG']);

      // the alignment tab: whole sequences, then Compare features, a tree, a logo and "add more ticked sequences"
      await run(`(() => {
        const CB = window.CloneBio, mk = (name, seq, feats) => ({ name, molecule: 'DNA', seq, circular: false, features: feats || [], primers: [], meta: {} });
        const f = (n, a, b) => ({ id: 1, type: 'gene', name: n, strand: 1, locations: [{ from: a, to: b, strand: 1 }], qualifiers: {}, color: null });
        const seqs = [{ tabId: 1, name: 'a', doc: mk('a', 'ATGAAACCCGGGTTTAAA', [f('g', 0, 9)]) }, { tabId: 2, name: 'b', doc: mk('b', 'ATGAAACCGGGGTTTAAA', [f('g', 0, 12)]) }, { tabId: 3, name: 'c', doc: mk('c', 'ATGAAATCCGGGTTTAAC') }];
        const host = document.createElement('div'); host.id = 'e2e-al'; host.style.width = '900px'; document.body.appendChild(host);
        window.__al = CB.views.createAlignmentTab(host, { getSequences: () => seqs, importFiles: async () => [], saveFile: async () => {}, bam: null });
      })()`);
      const al = s => "document.getElementById('e2e-al')" + s;
      await run(al(".querySelector('[data-how]').value = 'global'") + ";" + al(".querySelector('[data-how]').dispatchEvent(new Event('change', { bubbles: true }))"));
      for (const k of ['t1', 't2']) await run(al(".querySelector('[data-pick=" + k + "]').click()"));
      await run(al(".querySelector('[data-act=run]').click()"));
      await waitFor(al(".querySelector('.al-view')") + " !== null");
      assert.ok(await run(al(".querySelector('[data-act=compare]') !== null")), 'two open DNA sequences can be compared with their features');
      await run(al(".querySelector('[data-act=compare]').click()"));
      const cmpText = await run(al(".querySelector('.al-main').textContent"));
      assert.match(cmpText, /Features compared/); assert.match(cmpText, /differs|sits|Only in/, 'the feature that changed length is reported');
      await run(al(".querySelector('[data-act=tree]').click()"));
      assert.ok(await run(al(".querySelector('.al-figure svg text') !== null")), 'the tree is drawn with text');
      await run(al(".querySelector('[data-act=logo]').click()"));
      assert.ok(await run(al(".querySelectorAll('.al-figure svg text[font-weight=bold]').length > 0")), 'the logo letters are text');
      await run(al(".querySelector('[data-pick=t3]').click()"));
      await run(al(".querySelector('[data-act=logo]').click()"));            // draws the result side again, which now offers the third sequence
      assert.ok(await run(al(".querySelector('[data-act=addmore]') !== null")));
      await run(al(".querySelector('[data-act=addmore]').click()"));
      assert.strictEqual(await run(al(".querySelectorAll('.al-view .al-refline, .al-view .al-line:not(.al-rule):not(.al-cons)').length > 0")), true);
      assert.match(await run(al(".querySelector('.al-main').textContent")), /3 sequences|c\s*\d/, 'the third sequence is in the alignment');
      // keeping codons together
      await run(al(".querySelector('.al-adv').open = true"));
      await run(al(".querySelector('[data-codon]').click()"));
      await run(al(".querySelector('[data-act=run]').click()"));
      await waitFor(al(".querySelector('.al-view')") + " !== null");
      assert.match(await run(al(".querySelector('.al-main').textContent")), /Codons were kept whole/);
      assert.deepStrictEqual(ctx.errors.filter(e => !/ResizeObserver/.test(e)), [], 'no page errors');
      await sleep(200);
    }
  ]
};
