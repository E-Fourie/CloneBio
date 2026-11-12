const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const L = require('./helpers/legacy-fixtures.js');
const legacyImport = require('../electron/legacy-import.js');
const rootsLib = require('../electron/roots.js');
const ids = { create: require('./helpers/idgen.js'), isValid: require('../app/js/core/ids.js').isValid };
const LK = require('../app/js/store/legacy-keys.js');
const LP = require('../app/js/store/legacy-plan.js');
const { F } = L;

const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'cb-legacy-'));

// a profile: an app-data folder, a Documents folder, and a folder with the person's own files
function profile() {
  const base = tmp(), userData = path.join(base, 'userData'), documents = path.join(base, 'Documents'), lab = path.join(base, 'lab');
  for (const d of [userData, documents, lab]) fs.mkdirSync(d);
  const gen = ids.create(); let clock = Date.parse('2026-11-12T01:00:00Z');
  const roots = rootsLib.create({ file: path.join(userData, 'roots.json'), mintId: () => gen.next() }).load();
  const opts = snapshot => ({ snapshot, userData, documents, appVersion: '0.2.0', now: () => (clock += 1000), mintId: () => gen.next(), roots, platform: 'darwin', themeFile: path.join(userData, 'theme.json') });
  const hashTree = dir => { const h = crypto.createHash('sha256'); const walk = d => { for (const n of fs.readdirSync(d).sort()) { const p = path.join(d, n), st = fs.statSync(p); h.update(n); if (st.isDirectory()) walk(p); else h.update(fs.readFileSync(p)); } }; walk(dir); return h.digest('hex'); };
  return { base, userData, documents, lab, roots, opts, hashTree, done: () => fs.rmSync(base, { recursive: true, force: true }) };
}
const recoveredFiles = p => { const dir = path.join(p.documents, 'CloneBio', 'Recovered'); const out = []; const walk = d => { for (const n of fs.existsSync(d) ? fs.readdirSync(d) : []) { const f = path.join(d, n); if (fs.statSync(f).isDirectory()) walk(f); else out.push(f); } }; walk(dir); return out.sort(); };
const readDoc = f => F.parse(path.basename(f), new Uint8Array(fs.readFileSync(f))).docs[0];
const statsOf = d => LP.docStats(d, sha);
const SEQ = 'ACGTACGGTCAGTCAGTTTGACCA'.repeat(8);
const withPrimer = () => L.doc('withprimer', SEQ, { circular: true, features: [L.feature('gene1', 0, 60), { type: 'primer_bind', name: 'fwd', strand: 1, locations: [{ from: 0, to: 22, strand: 1 }], qualifiers: { label: ['fwd'] } }] });
const readJson = f => JSON.parse(fs.readFileSync(f, 'utf8'));

test('every real old shape: unsaved and path-less documents are rescued verified, nothing of the person\'s is touched, device state matches the plan', () => {
  const p = profile();
  try {
    // the person's own files: one matches its stored copy, one was changed elsewhere since, one is gone
    const same = L.doc('same', SEQ), differs = L.doc('differs', SEQ), edited = L.doc('edited', SEQ + 'AAAA');
    const sameFile = path.join(p.lab, 'same.gb'), diffFile = path.join(p.lab, 'differs.gb'), editFile = path.join(p.lab, 'edited.gb'), goneFile = path.join(p.lab, 'gone.gb');
    fs.writeFileSync(sameFile, F.writeGenBank(F.makeDoc(same)));
    fs.writeFileSync(diffFile, F.writeGenBank(F.makeDoc(L.doc('differs', SEQ.slice(0, 100)))));      // the file now says something else
    fs.writeFileSync(editFile, F.writeGenBank(F.makeDoc(L.doc('edited', SEQ))));
    const before = p.hashTree(p.lab);
    const items = [
      L.item('Untitled', L.doc('Untitled', 'ACGTAAAA'), { space: 's1' }),                                              // (e) path-less
      L.item('same', same, { path: sameFile, space: 's1' }),                                                              // (h) nothing to recover
      L.item('differs', differs, { path: diffFile, space: 's1' }),                                                        // (g)
      L.item('gone', L.doc('gone', SEQ), { path: goneFile, space: 's17' }),                                               // (f)
      L.item('edited', edited, { path: editFile, dirty: true, space: 's17' }),                                            // (d) dirty
      L.item('withprimer', withPrimer(), { space: 's17' }),
      { k: 'gel', name: 'Simulate Gel', space: 's1' },                                                                    // (d) a gel stub
      { k: 'cellcount', name: 'Cell Counter', space: 's17' },
      L.item('nospace', L.doc('nospace', 'GGGGCCCC'), {})                                                                 // (c) no `space` (first release)
    ];
    const keys = {
      'clonebio.spaces': L.spaces([{ id: 's1', name: 'Bench', hue: 172 }, { id: 's17', name: 'Cloning/2026', color: 'hsl(1 2% 3%)' }]),                      // (a) hue and (b) color together
      'clonebio.session': L.session(items, { active: 4, activeSpace: 's17' }),
      'clonebio.pinned': JSON.stringify([sameFile, 'name:Untitled', 'name:differs', 'name:nothing-matches']),
      'clonebio.clean': '1', 'clonebio.sidebar': 'false', 'clonebio.theme': 'dark',
      'clonebio.mapAbove': '1', 'clonebio.spaced': '0', 'clonebio.layout': 'map', 'clonebio.split': '0.5', 'clonebio.dockH': '220',                        // (j) raw strings
      'clonebio.cellcount': JSON.stringify({ st: { preset: 'dark' } }),                                                                                       // (k) the first shape
      'clonebio.setting.dam': 'true', 'clonebio.setting.enzymeLists': JSON.stringify([{ id: 'x', name: 'Mine', enzymes: ['EcoRI'] }]),
      'clonebio.pcrConditions': JSON.stringify({ naMM: 40 })
    };
    const r = legacyImport.run(p.opts(keys));
    assert.strictEqual(r.state, 'done', JSON.stringify(r));
    // what was rescued: path-less (2), differs, gone, unsaved edits, with-primer
    const files = recoveredFiles(p);
    assert.strictEqual(files.length, 6);
    const reasons = r.report.recovered.map(x => x.reason).sort();
    assert.deepStrictEqual(reasons, ['differs', 'file-missing', 'path-less', 'path-less', 'path-less', 'unsaved-edits']);
    for (const rec of r.report.recovered) {
      const stored = items.find(i => (i.name === rec.name)).doc;
      assert.deepStrictEqual(statsOf(readDoc(rec.file)), statsOf(stored), rec.name + ' matches its stored copy');
      assert.ok(rec.file.startsWith(path.join(p.documents, 'CloneBio', 'Recovered')));
      assert.match(fs.readFileSync(rec.file, 'utf8'), /\/clonebio_id="[0-9a-f-]{36}"/);
    }
    assert.ok(files.some(f => f.includes(path.join('Recovered', 'Cloning_2026'))), 'bench names are made safe and become sub-folders');
    const edited2 = r.report.recovered.find(x => x.reason === 'unsaved-edits');
    assert.match(fs.readFileSync(edited2.file, 'utf8').replace(/\s+/g, ' '), /Recovered from the previous version of CloneBio on 2026-11-12 \(from /, 'the history says where the file was');
    // the person's own files are exactly as they were
    assert.strictEqual(p.hashTree(p.lab), before);
    // the raw old keys are copied first and kept
    const backups = fs.readdirSync(path.join(p.userData, 'legacy'));
    assert.strictEqual(backups.length, 1);
    assert.deepStrictEqual(readJson(path.join(p.userData, 'legacy', backups[0])).keys, keys);
    // device state follows the plan
    const ds = readJson(path.join(p.userData, 'device-state.json'));
    assert.deepStrictEqual(ds.spaces.map(z => z.name), ['Bench', 'Cloning/2026', 'Recovered']);
    assert.strictEqual(ds.spaces[0].color, 'hsl(172 58% 56%)');
    assert.ok(ds.spaces.every(z => ids.isValid(z.id)));
    assert.strictEqual(ds.spaces[2].folders.length, 1);
    assert.strictEqual(ds.window.sidebar, false); assert.strictEqual(ds.window.dockH, 220);
    const tabKinds = ds.tabs.map(t => t.kind + ':' + (t.path ? path.basename(t.path) : t.name));
    assert.ok(tabKinds.includes('doc:same.gb'));
    assert.ok(tabKinds.includes('doc:edited.gb'), 'unsaved edits sit on the original file');
    assert.ok(!ds.tabs.some(t => t.path === diffFile || t.path === goneFile), 'a changed or missing file is not opened in place');
    assert.ok(ds.tabs.some(t => t.path && t.path.startsWith(path.join(p.documents, 'CloneBio', 'Recovered')) && /differs\.gb$/.test(t.path)), 'its recovered copy is');
    assert.ok(tabKinds.includes('gel:Simulate Gel') && tabKinds.includes('cellcount:Cell Counter'));
    assert.strictEqual(ds.tabs.length, 9);
    assert.strictEqual(ds.tabs[ds.activeTab].path, editFile, 'the active tab carries across');
    const recoveredOf = n => ds.tabs.find(t => t.path && t.path.startsWith(path.join(p.documents, 'CloneBio', 'Recovered')) && t.path.endsWith(path.sep + n + '.gb')).path;
    assert.deepStrictEqual(ds.pins.map(x => x.path).sort(), [sameFile, recoveredOf('differs'), recoveredOf('Untitled')].sort(), 'a pin by path stays; a pin by name follows its one matching tab');
    assert.deepStrictEqual(r.report.unmatchedPins, ['nothing-matches']);
    // the edits to the original file wait as a recovery copy, with the file's current state as the base
    const rec = fs.readdirSync(path.join(p.userData, 'recovery')).filter(n => n.endsWith('.json'));
    assert.strictEqual(rec.length, 1);
    const meta = readJson(path.join(p.userData, 'recovery', rec[0]));
    assert.strictEqual(meta.path, editFile);
    assert.strictEqual(meta.base.sha256, sha(fs.readFileSync(editFile)));
    // settings and theme
    const st = readJson(path.join(p.userData, 'settings.json'));
    assert.strictEqual(st.settings.dam, true); assert.deepStrictEqual(st.pcrConditions, { naMM: 40 }); assert.strictEqual(st.cellcount.v, 2); assert.strictEqual(st.ui.spaced, '0');
    assert.deepStrictEqual(readJson(path.join(p.userData, 'theme.json')), { mode: 'dark' });
    // the granted files still open and save after a restart
    assert.ok(p.roots.allows(sameFile) && p.roots.allows(editFile));
    // run again: nothing happens
    const filesBefore = recoveredFiles(p), dsText = fs.readFileSync(path.join(p.userData, 'device-state.json'), 'utf8');
    const again = legacyImport.run(p.opts(keys));
    assert.strictEqual(again.state, 'done'); assert.strictEqual(again.already, true);
    assert.deepStrictEqual(recoveredFiles(p), filesBefore);
    assert.strictEqual(fs.readFileSync(path.join(p.userData, 'device-state.json'), 'utf8'), dsText);
    assert.strictEqual(fs.readdirSync(path.join(p.userData, 'legacy')).length, 1);
    assert.strictEqual(readJson(path.join(p.userData, 'migrations.json')).legacySession.state, 'done');
  } finally { p.done(); }
});

test('a profile with nothing in it is marked done at once; the original keys are never needed again', () => {
  const p = profile();
  try {
    const r = legacyImport.run(p.opts({}));
    assert.strictEqual(r.state, 'done'); assert.strictEqual(r.empty, true);
    assert.strictEqual(readJson(path.join(p.userData, 'migrations.json')).legacySession.state, 'done');
    assert.ok(!fs.existsSync(path.join(p.userData, 'legacy')) && !fs.existsSync(path.join(p.userData, 'device-state.json')));
    assert.deepStrictEqual(recoveredFiles(p), []);
  } finally { p.done(); }
});

test('the earliest release (no benches key, no counter, a clean marker) and a damaged session are read without losing the rest', () => {
  const p = profile();
  try {
    const d = L.doc('first', 'ACGTACGT');
    const r1 = legacyImport.run(p.opts({ 'clonebio.session': L.session([L.item('first', d)]), 'clonebio.clean': '1' }));
    assert.strictEqual(r1.state, 'done');
    assert.strictEqual(recoveredFiles(p).length, 1);
    assert.match(recoveredFiles(p)[0], /Recovered[/\\]Bench[/\\]first\.gb$/, 'with no benches key the default bench name is used');
    const ds = readJson(path.join(p.userData, 'device-state.json'));
    assert.deepStrictEqual(ds.spaces.map(z => z.name), ['Bench', 'Recovered']);
  } finally { p.done(); }
  const q = profile();
  try {
    const r = legacyImport.run(q.opts({ 'clonebio.session': '{"items":[{"k":"doc"', 'clonebio.setting.dam': 'true', 'clonebio.spaces': '[{"id":"s1","name":"Bench"}]' }));
    assert.strictEqual(r.state, 'done');
    assert.ok(r.report.problems.some(x => /clonebio\.session/.test(x)), 'the damaged key is named');
    assert.strictEqual(readJson(path.join(q.userData, 'settings.json')).settings.dam, true);
    assert.deepStrictEqual(recoveredFiles(q), []);
  } finally { q.done(); }
});

test('a 3.9 MB session is rescued whole', () => {
  const p = profile();
  try {
    const big = L.doc('big', 'ACGT'.repeat(950000), { circular: true });
    const text = L.session([L.item('big', big)]);
    assert.ok(text.length > 3.7e6 && text.length < 4e6);
    const r = legacyImport.run(p.opts({ 'clonebio.session': text }));
    assert.strictEqual(r.state, 'done');
    assert.strictEqual(readDoc(recoveredFiles(p)[0]).seq.length, 3800000);
  } finally { p.done(); }
});

test('killed at any point of the rescue, a second run loses nothing, duplicates nothing and deletes nothing', () => {
  const docs = [L.item('a', L.doc('a', SEQ)), L.item('b', L.doc('b', SEQ + 'T')), L.item('c', withPrimer()), L.item('a', L.doc('a', 'GGGGAAAA'))];
  const keys = { 'clonebio.session': L.session(docs), 'clonebio.spaces': L.spaces([{ id: 's1', name: 'Bench', color: 'hsl(1 1% 1%)' }]) };
  for (let kill = 0; kill < docs.length; kill++) {
    const p = profile();
    try {
      assert.throws(() => legacyImport.run(Object.assign(p.opts(keys), { beforeWrite: n => { if (n === kill) throw new Error('killed'); } })), /killed/);
      assert.strictEqual(readJson(path.join(p.userData, 'migrations.json')).legacySession.state, 'in-progress');
      assert.ok(!fs.existsSync(path.join(p.userData, 'device-state.json')), 'the new state is only written after everything is verified');
      const partial = recoveredFiles(p);
      assert.strictEqual(partial.length, kill);
      const hashes = new Map(partial.map(f => [f, sha(fs.readFileSync(f))]));
      const r = legacyImport.run(p.opts(keys));
      assert.strictEqual(r.state, 'done');
      const files = recoveredFiles(p);
      assert.strictEqual(files.length, docs.length, 'exactly one file per document after kill ' + kill);
      for (const [f, h] of hashes) assert.strictEqual(sha(fs.readFileSync(f)), h, 'a file written before the kill is kept as it was');
      assert.deepStrictEqual(files.map(f => path.basename(f)).sort(), ['a (2).gb', 'a.gb', 'b.gb', 'c.gb'], 'names are the same as an uninterrupted run');
    } catch (e) { throw e; } finally { p.done(); }
  }
});

test('a copy that cannot be made aborts with nothing changed anywhere', () => {
  const p = profile();
  try {
    fs.writeFileSync(path.join(p.userData, 'legacy'), 'in the way');       // a file where the folder must go
    const r = legacyImport.run(p.opts({ 'clonebio.session': L.session([L.item('a', L.doc('a', SEQ))]) }));
    assert.strictEqual(r.state, 'aborted');
    assert.deepStrictEqual(recoveredFiles(p), []);
    assert.ok(!fs.existsSync(path.join(p.userData, 'migrations.json')) && !fs.existsSync(path.join(p.userData, 'device-state.json')));
    fs.rmSync(path.join(p.userData, 'legacy'));
    assert.strictEqual(legacyImport.run(p.opts({ 'clonebio.session': L.session([L.item('a', L.doc('a', SEQ))]) })).state, 'done', 'the next start tries again');
  } finally { p.done(); }
});

test('a file in Recovered that the person edited is never overwritten: the re-run takes the next free name', () => {
  const p = profile();
  try {
    const keys = { 'clonebio.session': L.session([L.item('a', L.doc('a', SEQ))]) };
    assert.throws(() => legacyImport.run(Object.assign(p.opts(keys), { beforeWrite: () => { const dir = path.join(p.documents, 'CloneBio', 'Recovered', 'Bench'); fs.mkdirSync(dir, { recursive: true }); fs.writeFileSync(path.join(dir, 'a.gb'), 'MY OWN NOTES'); throw new Error('killed'); } })), /killed/);
    const r = legacyImport.run(p.opts(keys));
    assert.strictEqual(r.state, 'done');
    assert.strictEqual(fs.readFileSync(path.join(p.documents, 'CloneBio', 'Recovered', 'Bench', 'a.gb'), 'utf8'), 'MY OWN NOTES');
    assert.ok(fs.existsSync(path.join(p.documents, 'CloneBio', 'Recovered', 'Bench', 'a (2).gb')));
  } finally { p.done(); }
});

test('the plan is pure and deterministic: the same input gives the same targets and state', () => {
  const keys = { 'clonebio.session': L.session([L.item('x', L.doc('x', SEQ)), L.item('x', L.doc('x', SEQ + 'A'))]) };
  const run = () => { const parsed = LK.parse(keys); const pl = LP.plan(parsed, new Map(), { hash: sha, sanitise: n => n }); return pl.items.map(i => i.target); };
  assert.deepStrictEqual(run(), run());
  assert.deepStrictEqual(run(), ['Bench/x.gb', 'Bench/x (2).gb']);
});
