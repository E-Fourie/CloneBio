const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const stateFiles = require('../electron/statefiles.js');
const rootsLib = require('../electron/roots.js');

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'cb-state-'));

test('only the fixed names can be read or written, and each write is whole', async () => {
  const dir = tmp();
  try {
    const f = stateFiles.create(dir);
    assert.strictEqual(await f.read('settings.json'), null);
    await f.write('settings.json', '{"a":1}');
    assert.strictEqual(await f.read('settings.json'), '{"a":1}');
    for (const bad of ['../x.json', 'roots.json', 'migrations.json', 'device-state.json/../../x', '']) {
      await assert.rejects(() => f.write(bad, 'x'), /not one the app keeps/, bad);
      await assert.rejects(() => f.read(bad), /not one the app keeps/, bad);
    }
    assert.deepStrictEqual(fs.readdirSync(dir).sort(), ['settings.json']);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('a kill at any instant during a write leaves the old or the new complete file', async () => {
  const dir = tmp(), scriptDir = tmp();
  try {
    const file = path.join(dir, 'device-state.json');
    const OLD = JSON.stringify({ v: 'old', pad: 'x'.repeat(200000) }), NEW = JSON.stringify({ v: 'new', pad: 'y'.repeat(200000) });
    fs.writeFileSync(file, OLD);
    // the script is a file, not a command-line argument: Linux refuses a single argument larger than 128 KiB
    const scriptFile = path.join(scriptDir, 'writer.js');
    fs.writeFileSync(scriptFile, `const {writeFileAtomic}=require(${JSON.stringify(path.join(__dirname, '..', 'electron', 'atomic.js'))});
      const NEW=${JSON.stringify(NEW)}; process.stdout.write('go\\n'); for(;;) writeFileAtomic(${JSON.stringify(file)}, NEW);`);
    for (let i = 0; i < 12; i++) {
      const child = spawn(process.execPath, [scriptFile], { stdio: ['ignore', 'pipe', 'inherit'] });
      await new Promise(r => child.stdout.once('data', r));
      await new Promise(r => setTimeout(r, 5 + i * 7));
      child.kill('SIGKILL');
      await new Promise(r => child.once('exit', r));
      const now = fs.readFileSync(file, 'utf8');
      assert.ok(now === OLD || now === NEW, 'the file is whole after a kill (round ' + i + ')');
      JSON.parse(now);
    }
    for (const n of fs.readdirSync(dir)) assert.ok(n === 'device-state.json' || n.endsWith('.tmp'), n);     // at most a temporary file is left behind
  } finally { fs.rmSync(dir, { recursive: true, force: true }); fs.rmSync(scriptDir, { recursive: true, force: true }); }
});

test('granted folders and files last after a restart; other paths are refused, links out of a folder do not count', () => {
  const dir = tmp(), data = tmp();
  try {
    const folder = path.join(dir, 'lab'), outside = path.join(dir, 'secret.gb');
    fs.mkdirSync(folder); fs.writeFileSync(path.join(folder, 'a.gb'), 'x'); fs.writeFileSync(outside, 'x');
    fs.symlinkSync(outside, path.join(folder, 'link.gb'));
    const picked = path.join(dir, 'single.gb'); fs.writeFileSync(picked, 'x');
    let n = 0;
    const make = () => rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'id' + (++n) }).load();
    const a = make();
    assert.ok(!a.allows(path.join(folder, 'a.gb')));
    const r = a.addFolder(folder); a.addFile(picked);
    const b = make();                                                         // a restart
    assert.strictEqual(b.folders().length, 1);
    assert.strictEqual(b.folders()[0].rootId, r.rootId);
    assert.ok(b.allows(path.join(folder, 'a.gb')));
    assert.ok(b.allows(picked));
    assert.ok(!b.allows(outside), 'a file nobody granted');
    assert.ok(!b.allows(path.join(folder, 'link.gb')), 'a link that leaves the folder');
    assert.ok(!b.allows(path.join(folder, '..', 'secret.gb')));
    assert.ok(!b.allows(path.join(dir, 'lab-extra', 'a.gb')), 'a folder with a similar name');
    assert.strictEqual(b.addFolder(folder).rootId, r.rootId, 'the same folder is not added twice');
    b.removeFolder(r.rootId);
    assert.ok(!make().allows(path.join(folder, 'a.gb')));
  } finally { fs.rmSync(dir, { recursive: true, force: true }); fs.rmSync(data, { recursive: true, force: true }); }
});

test('a damaged roots.json grants nothing', () => {
  const data = tmp();
  try {
    fs.writeFileSync(path.join(data, 'roots.json'), '{ oops');
    const r = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'x' }).load();
    assert.deepStrictEqual(r.folders(), []);
    assert.ok(!r.allows(path.join(data, 'roots.json')));
  } finally { fs.rmSync(data, { recursive: true, force: true }); }
});
