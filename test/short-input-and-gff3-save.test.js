// A sequence too short to tell DNA from protein is asked about (the answer is passed to the reader), and several tabs can go into one GFF3 file.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const F = require('../app/js/core/formats.js');
const { main } = require('../bin/clonebio.js');

const bytes = t => new TextEncoder().encode(t);
const io = { readFile: f => (f === 'short.fa' ? Buffer.from('>x\nGAGAGAG\n') : fs.readFileSync(f)), exists: f => f === 'short.fa' || fs.existsSync(f), writeFile: () => {} };

test('a short sequence is flagged as needing an answer, and a long clear one is not', () => {
  assert.ok(F.needsMoleculeAnswer(F.parse('x.fa', bytes('>x\nGAGAGAG\n')).docs[0]));
  assert.ok(!F.needsMoleculeAnswer(F.parse('x.fa', bytes('>x\n' + 'ACGT'.repeat(10) + '\n')).docs[0]));
  assert.ok(!F.needsMoleculeAnswer(F.parse('x.fa', bytes('>x\nMKVLAAGIVG\n')).docs[0]));
});

test('the answer replaces the guess: protein keeps the letters, DNA drops the note', () => {
  const p = F.reparseAs('x.fa', bytes('>x\nGAGAGAG\n'), 'protein').docs[0];
  assert.deepStrictEqual([p.molecule, p.seq, !!(p.meta && p.meta.guess)], ['protein', 'GAGAGAG', false]);
  const d = F.reparseAs('x.fa', bytes('>x\nGAGAGAG\n'), 'DNA').docs[0];
  assert.strictEqual(d.molecule, 'DNA');
  assert.ok(!F.needsMoleculeAnswer(d));
  assert.ok(!((d.meta.warnings || []).some(w => w.code === 'GUESS_MOLECULE')));
  const t = F.reparseAs('s.txt', bytes('GAGAGAG'), 'protein').docs[0];
  assert.strictEqual(t.molecule, 'protein');
  assert.throws(() => F.reparseAs('x.fa', bytes('>x\nGAGAGAG\n'), 'rna'), /DNA or protein/);
});

test('the command line never asks: it keeps the note, and --molecule is the explicit answer', () => {
  const a = JSON.parse(main(['info', 'short.fa'], io).out);
  assert.strictEqual(a.result.items[0].molecule, 'DNA');
  assert.ok(a.warnings.some(w => w.code === 'GUESS_MOLECULE'));
  const b = JSON.parse(main(['info', 'short.fa', '--molecule', 'protein'], io).out);
  assert.strictEqual(b.result.items[0].molecule, 'protein');
  assert.deepStrictEqual(b.warnings, []);
  const c = main(['info', 'short.fa', '--molecule', 'rna'], io);
  assert.strictEqual(c.code, 2);
});

test('the app asks the question and the save-all-as-GFF3 command is wired to the menu, the palette and the picker', () => {
  const root = path.join(__dirname, '..');
  const app = fs.readFileSync(path.join(root, 'app/js/app.js'), 'utf8'), main_ = fs.readFileSync(path.join(root, 'electron/main.js'), 'utf8');
  assert.match(app, /askMolecule/);
  assert.match(app, /writeGff3Records/);
  assert.match(app, /id === 'save-all-gff3'/);
  assert.match(main_, /'save-all-gff3'/);
  assert.match(fs.readFileSync(path.join(root, 'app/js/views/record-picker.js'), 'utf8'), /V\.askMolecule = askMolecule/);
});
