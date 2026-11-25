// Two things in the real window: a sequence too short to tell DNA from protein is asked about (not decided silently), and the open
// sequence tabs, or the ones the person ticks, are saved as one GFF3 file from the File menu.
const fs = require('node:fs');
const path = require('node:path');
const F = require('../../../app/js/core/formats.js');

const feat = (type, name, from, to) => ({ id: 1, type, name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: { label: [name] }, color: null });
const one = F.writeGenBank(F.makeDoc({ name: 'plasmidOne', seq: 'ATGAAACCCGGGTTTTAAGGATCC', circular: true, features: [feat('CDS', 'geneOne', 0, 18)] }));
const two = F.writeGenBank(F.makeDoc({ name: 'plasmidTwo', seq: 'ATGGCCATTGTAATGGGCCGCTGA', circular: false, features: [feat('promoter', 'T7 promoter', 0, 10)] }));
const three = F.writeGenBank(F.makeDoc({ name: 'plasmidThree', seq: 'GGGGATCCAAAATTTTCCCCGGAA', circular: false, features: [] }));

const tabNames = ctx => ctx.run("[...document.querySelectorAll('#tabbar .sb-item .sb-name')].map(n => n.textContent.trim())");

module.exports = {
  setup({ base }) {
    const lab = path.join(base, 'lab');
    fs.mkdirSync(lab, { recursive: true });
    fs.writeFileSync(path.join(lab, 'one.gb'), one);
    fs.writeFileSync(path.join(lab, 'two.gb'), two);
    fs.writeFileSync(path.join(lab, 'three.gb'), three);
    fs.writeFileSync(path.join(lab, 'short.fa'), '>tiny\nGAGAGAG\n');
    fs.writeFileSync(path.join(lab, 'short2.fa'), '>tiny2\nGAGAGAG\n');
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const base = path.dirname(dirs.userData), lab = path.join(base, 'lab');
      const open = async names => { dialogs.open = () => names.map(n => path.join(lab, n)); await run("document.getElementById('btn-open').click()"); };

      // ── a very short sequence: the person is asked, and the answer is used ──
      await open(['short.fa']);
      await waitFor("!!document.getElementById('dlg-molecule')");
      assert.strictEqual(await run("document.querySelectorAll('#tabbar .sb-item').length"), 0, 'nothing opens before the answer');
      assert.match(await run("document.getElementById('dlg-molecule').textContent"), /Is this DNA or protein\?[\s\S]*GAGAGAG/);
      await run("document.getElementById('dlg-molecule').querySelector('[data-act=protein]').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      await waitFor("!document.getElementById('dlg-molecule')");
      assert.match(await run("document.getElementById('tb-meta').textContent"), /7 aa/, 'read as a protein, as answered');
      // DNA is the other answer, and Escape keeps the guess (DNA) with its note
      await open(['short2.fa']);
      await waitFor("!!document.getElementById('dlg-molecule')");
      await run("document.getElementById('dlg-molecule').querySelector('[data-act=DNA]').click()");
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      assert.match(await run("document.getElementById('tb-meta').textContent"), /7 bp/);
      assert.ok(!/guess/.test(await run("document.getElementById('update-text').textContent")), 'an answered question leaves no note about a guess');

      // ── several tabs in one GFF3 file ──
      await open(['one.gb', 'two.gb', 'three.gb']);
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 5");
      const out = path.join(base, 'all.gff3');
      dialogs.save = () => out;
      ctx.win.webContents.send('menu', 'save-all-gff3');
      await waitFor("!!document.getElementById('dlg-save-records') && document.getElementById('dlg-save-records').querySelectorAll('.rp-list input[type=checkbox]').length === 4");
      // all four DNA tabs are ticked to start (the protein is not offered); untick the two-base-pair FASTA one and the plasmidThree
      assert.strictEqual(await run("document.getElementById('dlg-save-records').querySelectorAll('.rp-list input:checked').length"), 4);
      await run("[...document.getElementById('dlg-save-records').querySelectorAll('.rp-list label')].filter(l => /tiny2|plasmidThree/.test(l.textContent)).forEach(l => l.querySelector('input').click())");
      assert.strictEqual(await run("document.getElementById('dlg-save-records').querySelectorAll('.rp-list input:checked').length"), 2);
      await run("document.getElementById('dlg-save-records').querySelector('[data-act=open]').click()");
      for (let i = 0; i < 40 && !fs.existsSync(out); i++) await sleep(200);
      assert.ok(fs.existsSync(out), 'the GFF3 file was written');
      await waitFor("/Saved all\\.gff3 with 2 sequences/.test(document.getElementById('update-text').textContent)");       // the note comes after the file is complete
      const text = fs.readFileSync(out, 'utf8');
      assert.strictEqual(text.split('\n').filter(l => l.startsWith('##gff-version')).length, 1, 'one version line');
      const back = F.parseGff3(text);
      assert.deepStrictEqual(back.map(d => d.name).sort(), ['plasmidOne', 'plasmidTwo'], 'only the ticked tabs are in the file');
      assert.deepStrictEqual(back.map(d => d.features.length), [1, 1]);
      await waitFor("/Saved all\\.gff3 with 2 sequences/.test(document.getElementById('update-text').textContent)");
      assert.match(await run("document.getElementById('update-text').textContent"), /left out|proteins?|Saved all\.gff3 with 2 sequences/);
      // a second time with no question about which (one tab picked in the dialog is enough); Cancel writes nothing
      fs.rmSync(out);
      ctx.win.webContents.send('menu', 'save-all-gff3');
      await waitFor("!!document.getElementById('dlg-save-records')");
      await run("document.getElementById('dlg-save-records').querySelector('[data-act=cancel]').click()");
      await waitFor("!document.getElementById('dlg-save-records')");
      await sleep(400);
      assert.ok(!fs.existsSync(out), 'Cancel writes nothing');
      // the sources are not touched
      assert.strictEqual(fs.readFileSync(path.join(lab, 'one.gb'), 'utf8'), one);
    }
  ]
};
