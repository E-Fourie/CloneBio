// Step 8: the hidden .clonebio folder is made only by attaching a file or writing a note, never by viewing; an attachment needs an identifier
// (the person is asked, then the file is saved); notes and attachments show in the History tab; a plain FASTA file is tied to its contents;
// the report says what is inside; a note added by another machine appears; deleting the folder loses nothing but the notes.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const F = require('../../../app/js/core/formats.js');

const sha = p => crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const gb = (name, seq) => F.writeGenBank(F.makeDoc({ name, seq, circular: false }));
const clickFile = (ctx, name) => ctx.run("[...document.querySelectorAll('.fp-file')].find(b => b.textContent.trim().startsWith(" + JSON.stringify(name) + ")).click()");
const menu = (ctx, id) => ctx.win.webContents.send('menu', id);
const rows = ctx => ctx.run("[...document.querySelectorAll('.wb-side tbody tr')].map(r => r.textContent.replace(/\\s+/g, ' ').trim())");

module.exports = {
  setup({ base }) {
    const lab = path.join(base, 'lab');
    fs.mkdirSync(lab, { recursive: true });
    fs.writeFileSync(path.join(lab, 'seq.gb'), gb('seq', 'ACGTACGTACGTAGCTAGCTAGGATCC'));
    fs.writeFileSync(path.join(lab, 'plain.fa'), '>plain\nACGTACGTACGGATCC\n');
    fs.writeFileSync(path.join(base, 'gel.png'), Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), crypto.randomBytes(3000)]));
  },
  phases: [
    async ctx => {
      const { run, waitFor, sleep, dialogs, assert, dirs } = ctx;
      const base = path.dirname(dirs.userData), lab = path.join(base, 'lab'), side = path.join(lab, '.clonebio'), gel = path.join(base, 'gel.png');
      const seq = path.join(lab, 'seq.gb'), fa = path.join(lab, 'plain.fa');
      const seqBefore = sha(seq);
      dialogs.open = () => [lab];
      await run("document.getElementById('btn-folder-big').click()");
      await waitFor("document.querySelectorAll('.fp-file[data-key]').length === 2");
      await clickFile(ctx, 'seq.gb');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 1");
      menu(ctx, 'view-history');
      await waitFor("document.querySelector('.wb-side [data-side=\"ident\"]')");
      assert.match(await run("document.querySelector('.wb-side [data-side=\"ident\"]').textContent"), /No identifier yet/, 'the file information says so, and nothing else happens');
      await sleep(1200);
      assert.ok(!fs.existsSync(side), 'viewing never makes the hidden folder');
      assert.strictEqual(sha(seq), seqBefore);
      // the report with nothing there says so and makes nothing
      dialogs.message = () => 0;
      menu(ctx, 'sidecar-report');
      for (let i = 0; i < 40 && !dialogs.shown.some(o => /no hidden folder yet/.test(o.message || '')); i++) await sleep(150);
      assert.ok(dialogs.shown.some(o => /no hidden folder yet/.test(o.message || '')));
      assert.ok(!fs.existsSync(side));

      // attaching asks to add an identifier (Save now), saves the file, then asks which file to attach
      dialogs.message = o => (/needs to add an identifier/.test(o.message || '') ? 1 : 0);
      dialogs.open = () => [gel];
      menu(ctx, 'attach-file');
      for (let i = 0; i < 60 && !(fs.existsSync(path.join(side, 'records', 'attachment')) && fs.readdirSync(path.join(side, 'records', 'attachment')).length); i++) await sleep(200);
      assert.ok(dialogs.shown.some(o => /needs to add an identifier/.test(o.message || '')), 'the person was asked');
      const seqText = fs.readFileSync(seq, 'utf8');
      const id = (/clonebio_id="([^"]+)"/.exec(seqText) || [])[1];
      assert.ok(id, 'the file was saved with an identifier');
      assert.deepStrictEqual(fs.readdirSync(side).filter(n => n !== 'cache').sort(), ['.gitignore', 'README.txt', 'objects', 'records', 'sidecar.json', 'tmp']);          // (cache/ is the folder index, which moves in once the folder exists)
      const attFiles = fs.readdirSync(path.join(side, 'records', 'attachment'));
      assert.strictEqual(attFiles.length, 1);
      const att = JSON.parse(fs.readFileSync(path.join(side, 'records', 'attachment', attFiles[0]), 'utf8'));
      assert.deepStrictEqual([att.owner, att.fileName, att.mime, att.sha256], [{ id }, 'gel.png', 'image/png', sha(gel)]);
      assert.deepStrictEqual(fs.readFileSync(path.join(side, 'objects', att.sha256.slice(0, 2), att.sha256)), fs.readFileSync(gel));
      await waitFor("document.querySelectorAll('.wb-side tbody tr').length === 1");
      assert.match((await rows(ctx))[0], /gel\.png/);
      assert.match(await run("document.querySelector('.wb-side [data-side=\"ident\"]').textContent"), new RegExp(id));

      // a note, written in the History tab
      await run("(() => { const b = document.querySelector('.wb-side [data-side=\"text\"]'); b.value = 'Clone 3 is correct.'; document.querySelector('.wb-side [data-side=\"note\"]').click(); })()");
      await waitFor("document.querySelectorAll('.wb-side tbody tr').length === 2");
      const notes = fs.readdirSync(path.join(side, 'records', 'note'));
      assert.strictEqual(notes.length, 1);
      assert.strictEqual(JSON.parse(fs.readFileSync(path.join(side, 'records', 'note', notes[0]), 'utf8')).text, 'Clone 3 is correct.');
      assert.ok((await rows(ctx)).some(r => /Clone 3 is correct/.test(r)));

      // a copy of the attachment can be saved out, and is the same bytes
      const out = path.join(base, 'gel-copy.png');
      dialogs.save = () => out;
      await run("document.querySelector('.wb-side [data-att]:not([data-act])').click()");
      for (let i = 0; i < 40 && !(fs.existsSync(out) && fs.statSync(out).size === fs.statSync(gel).size); i++) await sleep(150);
      assert.deepStrictEqual(fs.readFileSync(out), fs.readFileSync(gel));

      // a plain FASTA file has no identifier: what is attached is tied to its contents, with a warning, and the file is not changed
      const faBefore = sha(fa);
      await clickFile(ctx, 'plain.fa');
      await waitFor("document.querySelectorAll('#tabbar .sb-item').length === 2");
      dialogs.open = () => [gel];
      menu(ctx, 'attach-file');
      for (let i = 0; i < 60 && fs.readdirSync(path.join(side, 'records', 'attachment')).length < 2; i++) await sleep(200);
      assert.strictEqual(sha(fa), faBefore, 'the FASTA file is untouched');
      const weak = fs.readdirSync(path.join(side, 'records', 'attachment')).map(n => JSON.parse(fs.readFileSync(path.join(side, 'records', 'attachment', n), 'utf8'))).find(r => r.owner.path);
      assert.deepStrictEqual(weak.owner, { path: 'plain.fa', sha256: faBefore });
      assert.strictEqual(fs.readdirSync(path.join(side, 'objects', att.sha256.slice(0, 2))).length, 1, 'the same photo is stored once');

      // another machine adds a note: it appears without a refresh
      await run("[...document.querySelectorAll('#tabbar .sb-item')].find(r => r.title.endsWith('seq.gb')).click()");
      menu(ctx, 'view-history');
      await waitFor("document.querySelectorAll('.wb-side tbody tr').length === 2");
      const other = JSON.parse(fs.readFileSync(path.join(side, 'records', 'note', notes[0]), 'utf8'));
      other.id = '0192f4a8-1234-7a52-b8d4-5e0c1f2a9b11'; other.text = 'Added on another computer'; other.created = '2099-01-01T00:00:00.000Z'; other.modified = other.created;
      fs.writeFileSync(path.join(side, 'records', 'note', other.id + '.json'), JSON.stringify(other, null, 2) + '\n');
      await waitFor("document.querySelectorAll('.wb-side tbody tr').length === 3", 10000);
      assert.ok((await rows(ctx)).some(r => /another computer/.test(r)));
      assert.ok(!(await run("document.querySelectorAll('.fp-file').length > 2")), 'the hidden folder never shows in the file list');

      // the report
      dialogs.message = () => 0;
      menu(ctx, 'sidecar-report');
      for (let i = 0; i < 60 && !dialogs.shown.some(o => /What is in the hidden folder/.test(o.message || '')); i++) await sleep(200);
      const rep = dialogs.shown.find(o => /What is in the hidden folder/.test(o.message || ''));
      assert.ok(rep, 'the report was shown');
      assert.match(rep.detail, /2 attachments/); assert.match(rep.detail, /2 notes/);

      // deleting the folder loses the notes and attachments and nothing else
      const seqNow = sha(seq);
      fs.rmSync(side, { recursive: true, force: true });
      await sleep(600);
      assert.strictEqual(sha(seq), seqNow);
      assert.strictEqual(sha(fa), faBefore);
      // and it is made again by the next note
      dialogs.message = () => 0;
      await run("(() => { const b = document.querySelector('.wb-side [data-side=\"text\"]'); b.value = 'after deleting'; document.querySelector('.wb-side [data-side=\"note\"]').click(); })()");
      for (let i = 0; i < 40 && !fs.existsSync(path.join(side, 'records', 'note')); i++) await sleep(150);
      for (let i = 0; i < 40 && !(fs.existsSync(path.join(side, 'records', 'note')) && fs.readdirSync(path.join(side, 'records', 'note')).length); i++) await sleep(150);
      assert.strictEqual(fs.readdirSync(path.join(side, 'records', 'note')).length, 1);
    }
  ]
};
