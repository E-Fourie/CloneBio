// Headless command line (Wave 1 spec 03, F8: R-F1 to R-F10). Golden outputs are in test/cli-golden/; to change one on purpose:
//   UPDATE_CLI_GOLDEN=1 node --test test/cli.test.js     and describe the change in the commit.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { main } = require('../bin/clonebio.js');

const ROOT = path.join(__dirname, '..');
const SEQ = path.join(ROOT, 'test', 'golden', 'seq');
const GOLD = path.join(__dirname, 'cli-golden');
const UPDATE = !!process.env.UPDATE_CLI_GOLDEN;
const io = { readFile: f => fs.readFileSync(f), exists: f => { try { return fs.statSync(f).isFile(); } catch (_) { return false; } }, writeFile: (f, t) => fs.writeFileSync(f, t) };
const run = argv => { const r = main(argv, io); return { code: r.code, out: r.out, json: JSON.parse(r.out) }; };

function golden(name, text) {
  const file = path.join(GOLD, name);
  if (UPDATE) { fs.mkdirSync(GOLD, { recursive: true }); fs.writeFileSync(file, text); return; }
  assert.ok(fs.existsSync(file), 'missing golden file ' + name + ' (run with UPDATE_CLI_GOLDEN=1)');
  assert.strictEqual(text, fs.readFileSync(file, 'utf8'), name + ' differs from its golden file');
}

const CASES = [
  ['info-small-circular', ['info', path.join(SEQ, 'small-circular.gb')]],
  ['info-multirecord', ['info', path.join(SEQ, 'multirecord.gb')]],
  ['info-gff3', ['info', path.join(SEQ, 'with-fasta.gff3')]],
  ['features-linear-joins', ['features', path.join(SEQ, 'linear-joins.gb')]],
  ['features-gff3', ['features', path.join(SEQ, 'with-fasta.gff3')]],
  ['digest-ecori-hindiii', ['digest', path.join(SEQ, 'small-circular.gb'), '--enzymes', 'EcoRI,HindIII,NotAnEnzyme']],
  ['digest-partial', ['digest', path.join(SEQ, 'small-circular.gb'), '--enzymes', 'EcoRI,HindIII', '--partial']],
  ['tm-default', ['tm', 'ATGCGTACGTTAGCCTAGG']],
  ['tm-reference', ['tm', 'CGATCGATCGATCG', '--preset', 'reference-1M']],
  ['translate-plus', ['translate', 'ATGGCCATTGTAATGGGCCGCTGA']],
  ['translate-minus-frame1', ['translate', 'ATGGCCATTGTAATGGGCCGCTGAA', '--strand', '-', '--frame', '1']],
  ['formats', ['formats']]
];
for (const [name, argv] of CASES) {
  test('R-F2 golden: ' + name, () => {
    const r = run(argv);
    assert.strictEqual(r.code, 0, r.out);
    golden(name + '.json', r.out);
  });
}

test('R-F2: one JSON document, a newline, fixed keys; failures keep the shape', () => {
  const ok = run(['version']);
  assert.deepStrictEqual(Object.keys(ok.json), ['ok', 'command', 'result', 'warnings']);
  assert.ok(ok.out.endsWith('}\n') && ok.out.split('\n').length === 2);
  const bad = run(['info', path.join(SEQ, 'nonexistent.gb')]);
  assert.deepStrictEqual(Object.keys(bad.json), ['ok', 'command', 'error', 'warnings']);
  assert.strictEqual(bad.json.error.code, 'READ_FAILED');
});

test('R-F3: exit codes: 0 done, 1 unusable input, 2 usage', () => {
  assert.strictEqual(run(['version']).code, 0);
  assert.strictEqual(run([]).code, 0);
  assert.strictEqual(run(['nope']).code, 2);
  assert.strictEqual(run(['info']).code, 2);
  assert.strictEqual(run(['info', 'a', 'b']).code, 2);
  assert.strictEqual(run(['info', 'x', '--bogus']).code, 2);
  assert.strictEqual(run(['digest', path.join(SEQ, 'small-circular.gb')]).code, 2);
  assert.strictEqual(run(['tm', 'ACGT', '--mono-mm', 'lots']).code, 2);
  assert.strictEqual(run(['translate', 'ATG', '--frame', '5']).code, 2);
  assert.strictEqual(run(['info', path.join(SEQ, 'nonexistent.gb')]).code, 1);
  assert.strictEqual(run(['digest', path.join(SEQ, 'small-circular.gb'), '--enzymes', 'Nope']).code, 1);
  assert.strictEqual(run(['tm', 'A']).code, 1);
  assert.strictEqual(run(['digest', path.join(SEQ, 'genpept.gp'), '--enzymes', 'EcoRI']).code, 1);
});

test('R-F5, R-F6: info reports every record; features use 1-based spans and Sequence Ontology terms', () => {
  const i = run(['info', path.join(SEQ, 'multirecord.gb')]).json.result;
  assert.strictEqual(i.records, 3);
  assert.strictEqual(i.items.length, 3);
  const f = run(['features', path.join(SEQ, 'small-circular.gb')]).json.result.items[0].features;
  const origin = f.find(x => x.type === 'rep_origin');
  assert.strictEqual(origin.soTerm, 'origin_of_replication');
  assert.strictEqual(origin.soAccession, 'SO:0000296');
  assert.ok(f.every(x => x.start >= 1 && x.end >= x.start));
});

test('R-F7: digest positions agree with the digest module', () => {
  const digest = require('../app/js/core/digest.js'), fmt = require('../app/js/core/formats.js');
  const d = fmt.parse('x.gb', fs.readFileSync(path.join(SEQ, 'small-circular.gb'))).docs[0];
  const direct = digest.digest(d, ['EcoRI', 'HindIII']);
  const r = run(['digest', path.join(SEQ, 'small-circular.gb'), '--enzymes', 'ecori hindiii']).json.result;
  assert.deepStrictEqual(r.cuts.map(c => c.after), direct.cuts.map(c => c.pos));
  assert.deepStrictEqual(r.fragments.map(x => x.length), direct.fragments.map(x => x.length));
  assert.strictEqual(r.fragments.reduce((a, x) => a + x.length, 0), d.seq.length);
});

test('R-F10: tm equals thermo.tm and carries the model and its assumptions', () => {
  const thermo = require('../app/js/core/thermo.js');
  const r = run(['tm', 'ATGCGTACGTTAGCCTAGG', '--mg-mm', '2.5', '--primer-nm', '250']).json.result;
  const t = thermo.tm('ATGCGTACGTTAGCCTAGG', { mg_mM: 2.5, primer_nM: 250 });
  assert.strictEqual(r.tm, Math.round(t.tm * 100) / 100);
  assert.strictEqual(r.model, t.model);
  assert.ok(r.assumptions.length >= 3 && /SantaLucia/.test(r.footer));
});

test('R-F4: translate reads letters or a file, with the strand and frame', () => {
  assert.strictEqual(run(['translate', 'ATGGCCTGA']).json.result.protein, 'MA*');
  assert.strictEqual(run(['translate', 'xATGGCCTGA', '--frame', '1']).json.result.protein, 'MA*');
  assert.strictEqual(run(['translate', 'TCAGGCCAT', '--strand', '-']).json.result.protein, 'MA*');
  const w = run(['translate', 'ATGZZZTGA']).json.warnings;
  assert.ok(w.some(x => x.code === 'SEQ_INVALID'));
  assert.strictEqual(run(['translate', path.join(SEQ, 'genpept.gp')]).code, 1);
});

test('R-F8: convert writes with the app writers, reports warnings, refuses the input as output and unknown formats', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-cli-'));
  try {
    const out = path.join(dir, 'out.gff3');
    const r = run(['convert', path.join(SEQ, 'small-circular.gb'), out]);
    assert.strictEqual(r.code, 0, r.out);
    assert.strictEqual(r.json.result.outputFormat, 'gff3');
    golden('convert-small-circular.gff3', fs.readFileSync(out, 'utf8'));
    golden('convert-small-circular.json', r.out);
    // a lossy conversion says so: GFF3 holds no header blocks
    const lossy = run(['convert', path.join(SEQ, 'small-circular.gb'), path.join(dir, 'x.fa')]);
    assert.strictEqual(lossy.code, 0);
    assert.ok(lossy.json.warnings.length > 0, 'the conversion to FASTA should say what it dropped');
    const same = path.join(dir, 'copy.gb'); fs.copyFileSync(path.join(SEQ, 'small-circular.gb'), same);
    assert.strictEqual(run(['convert', same, same]).json.error.code, 'SAME_FILE');
    assert.strictEqual(fs.readFileSync(same, 'utf8'), fs.readFileSync(path.join(SEQ, 'small-circular.gb'), 'utf8'));
    assert.strictEqual(run(['convert', same, path.join(dir, 'y.unknownext')]).json.error.code, 'FORMAT_UNKNOWN');
    assert.strictEqual(run(['convert', same, path.join(dir, 'y.out'), '--format', 'nope']).json.error.code, 'FORMAT_UNKNOWN');
    assert.strictEqual(run(['convert', same, path.join(dir, 'z.out'), '--format', 'embl']).json.result.outputFormat, 'embl');
    assert.ok(fs.readdirSync(dir).every(f => !/\.tmp-/.test(f)), 'no temporary file is left behind');
    // a multi-record file converts the first record and says so
    const multi = run(['convert', path.join(SEQ, 'multirecord.gb'), path.join(dir, 'm.fa')]);
    assert.ok(multi.json.warnings.some(w => w.code === 'RECORDS_SKIPPED'));
    // the written file reads back as the same sequence
    const back = run(['info', out]).json.result.items[0];
    assert.strictEqual(back.length, 2657);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('R-F1, R-F9: the real executable runs under plain Node, prints one JSON document, touches nothing else, and is reproducible', () => {
  const exe = path.join(ROOT, 'bin', 'clonebio.js');
  const a = spawnSync(process.execPath, [exe, 'info', path.join(SEQ, 'small-circular.gb')], { encoding: 'utf8', cwd: os.tmpdir() });
  const b = spawnSync(process.execPath, [exe, 'info', path.join(SEQ, 'small-circular.gb')], { encoding: 'utf8', cwd: os.tmpdir() });
  assert.strictEqual(a.status, 0);
  assert.strictEqual(a.stderr, '');
  assert.strictEqual(a.stdout, b.stdout);
  assert.strictEqual(JSON.parse(a.stdout).ok, true);
  const bad = spawnSync(process.execPath, [exe, 'nope'], { encoding: 'utf8' });
  assert.strictEqual(bad.status, 2);
  assert.strictEqual(JSON.parse(bad.stdout).ok, false);
  // no Electron, no network, no clock: the file requires only the core modules, fs, and path
  const src = fs.readFileSync(exe, 'utf8');
  assert.ok(!/require\(['"]electron|require\(['"]node:(http|https|net|dns)|Date\.now|Math\.random|new Date/.test(src));
});
