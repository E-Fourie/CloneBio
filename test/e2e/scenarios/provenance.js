// Wave 1 spec 07 (F4): a run record made by the page reaches the hidden folder as a valid record, with no question asked, only for a sequence that
// already has an identifier and a hidden folder; the History tab describes it; "Run again and compare" says the result is the same for a sequence that
// is open and says what is missing for one that is not.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const dna = require('../../../app/js/core/dna.js');

const PLASMID = path.join(__dirname, '..', '..', 'golden', 'seq', 'small-circular.gb');
const menu = (ctx, id) => ctx.win.webContents.send('menu', id);
const clickFile = (ctx, name) => ctx.run("[...document.querySelectorAll('.fp-file')].find(b => b.textContent.trim().startsWith(" + JSON.stringify(name) + ")).click()");

module.exports = {
  setup({ base }) {
    const lab = path.join(base, 'lab');
    fs.mkdirSync(lab, { recursive: true });
    fs.copyFileSync(PLASMID, path.join(lab, 'seq.gb'));
    fs.writeFileSync(path.join(lab, 'plain.fa'), '>plain\nACGTACGTACGGATCC\n');
    fs.writeFileSync(path.join(base, 'photo.png'), Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), crypto.randomBytes(500)]));
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const base = path.dirname(dirs.userData), lab = path.join(base, 'lab'), side = path.join(lab, '.clonebio'), seq = path.join(lab, 'seq.gb'), fa = path.join(lab, 'plain.fa');
      dialogs.open = () => [lab];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length === 2");
      await clickFile(ctx, 'seq.gb');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");

      // nothing exists yet: a quiet record is skipped, and nothing is made or asked
      const quiet = q => run("window.cloneBioHost.sidecarRun(" + JSON.stringify(q) + ")");
      assert.deepStrictEqual(await quiet({ path: seq, id: '0192f4a8-1234-7a52-b8d4-5e0c1f2a9b11', tool: 'pcr', params: {}, result: {}, quiet: true }), { skipped: true });
      assert.ok(!fs.existsSync(side), 'a quiet record never makes the hidden folder');
      assert.strictEqual(dialogs.shown.length, 0, 'and asks nothing');

      // the person makes the hidden folder by attaching a file (the usual way); the file gets its identifier
      dialogs.message = o => (/needs to add an identifier/.test(o.message || '') ? 1 : 0);
      dialogs.open = () => [path.join(base, 'photo.png')];
      menu(ctx, 'attach-file');
      for (let i = 0; i < 60 && !(fs.existsSync(path.join(side, 'records', 'attachment')) && fs.readdirSync(path.join(side, 'records', 'attachment')).length); i++) await sleep(200);
      const text = fs.readFileSync(seq, 'utf8');
      const id = (/clonebio_id="([^"]+)"/.exec(text) || [])[1];
      assert.ok(id, 'the sequence has an identifier now');

      // a PCR run, made the way the primers pane makes it, recorded quietly
      const full = dna.reverseComplement;
      const fa0 = fs.readFileSync(seq, 'utf8');
      const seqLetters = fa0.slice(fa0.indexOf('ORIGIN')).replace(/ORIGIN|[\s\d/]/g, '').toUpperCase();
      const primers = [{ name: 'F', seq: seqLetters.slice(300, 322) }, { name: 'R', seq: full(seqLetters.slice(600, 622)) }];
      const recorded = await run(`(async () => {
        const doc = CloneBio.formats.parse('seq.gb', new TextEncoder().encode(${JSON.stringify(fa0)})).docs[0];
        const runRec = CloneBio.provenance.makeRun({ method: 'pcr', inputs: [{ role: 'template', doc }], settings: { primers: ${JSON.stringify(primers)}, minExact: 12, maxProduct: 20000, conditions: null } }, { version: '0.3.0' });
        return await window.cloneBioHost.sidecarRun({ path: ${JSON.stringify(seq)}, id: ${JSON.stringify(id)}, tool: runRec.tool, params: runRec.params, result: runRec.result, quiet: true });
      })()`);
      assert.ok(recorded && recorded.ok, 'recorded: ' + JSON.stringify(recorded));
      const files = fs.readdirSync(path.join(side, 'records', 'run'));
      assert.strictEqual(files.length, 1);
      const rec = JSON.parse(fs.readFileSync(path.join(side, 'records', 'run', files[0]), 'utf8'));
      assert.strictEqual(rec.tool, 'pcr');
      assert.strictEqual(rec.params.method, 'pcr');
      assert.strictEqual(rec.params.app.version, '0.3.0');
      assert.deepStrictEqual(rec.inputs.map(i => i.id), [id]);
      assert.strictEqual(rec.result.count, 1);
      assert.ok(!JSON.stringify(rec).includes(seqLetters.slice(400, 440).toLowerCase()) && !JSON.stringify(rec).includes(seqLetters.slice(400, 440)), 'the sequence itself is not in the record');
      assert.ok(!dialogs.shown.some(o => /identifier|folder/.test(o.message || '') && !/needs to add an identifier/.test(o.message || '')), 'no question for the quiet record');

      // a file with no identifier is skipped even though the folder now exists
      assert.deepStrictEqual(await quiet({ path: fa, tool: 'pcr', params: {}, result: {}, quiet: true }), { skipped: true });

      // the History tab describes it and runs it again: the sequence is open, so the result is the same
      menu(ctx, 'view-history');
      await waitFor("document.querySelector('[data-replay]')");
      assert.match(await run("document.querySelector('.wb-side tbody').textContent"), /PCR of synPUC · 1 result · CloneBio 0\.3\.0/);
      await run("document.querySelector('[data-replay]').click()");
      await waitFor("/same/.test(document.querySelector('.wb-status').textContent + document.body.textContent)", 5000);
      assert.match(await run("document.body.textContent"), /Running it again gives the same result/);
    }
  ]
};
