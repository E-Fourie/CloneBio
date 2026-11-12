// What the views show: stored conditions reach cloning, every Tm header names its part, imperfect sites say "up to" (spec 04, 9.4, 9.5).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const thermo = require('../app/js/core/thermo.js');
const C = require('../app/js/core/cloning.js');
const { randomSeq, doc } = require('./helpers/tm-pins.js');

const viewsDir = path.join(__dirname, '..', 'app', 'js', 'views');
const read = f => fs.readFileSync(path.join(viewsDir, f), 'utf8');

// Run cloning-tab.js the way the page does, with the modules it needs and no document.
function loadCloningTab() {
  const ctx = {};
  ctx.self = ctx;
  ctx.CloneBio = { thermo, dna: require('../app/js/core/dna.js'), enzymes: {}, assembly: {}, cloning: C, codon: {}, methylation: {}, views: {} };
  vm.createContext(ctx);
  vm.runInContext(read('cloning-tab.js'), ctx);
  return ctx.CloneBio.views;
}

test('the Cloning tab passes the stored conditions to the primer design (it used to use built-in defaults)', () => {
  const V = loadCloningTab();
  assert.strictEqual(typeof V.cloningPrimerOptions, 'function');
  const store = { getConditions: () => ({ mono: 200, mg: 0, dntp: 0, conc: 100 }) };
  const o = V.cloningPrimerOptions(30, store);
  assert.strictEqual(o.overlap, 30);
  assert.deepStrictEqual([o.conditions.mono_mM, o.conditions.mg_mM, o.conditions.primer_nM], [200, 0, 100]);
  // and the numbers follow: the same pieces give different Tm values under other conditions
  const vec = doc('vec', randomSeq(1500, 110), true), ins = doc('ins', randomSeq(800, 111), true);
  const pieces = () => [
    { doc: vec, from: 300, to: 1400, flip: false, mode: 'fixed', name: 'vector' },
    { doc: ins, from: 100, to: 500, flip: false, mode: 'pcr', name: 'insert' }];
  const stored = C.designOverlapPrimers(pieces(), o), plain = C.designOverlapPrimers(pieces(), { overlap: 30 });
  assert.notStrictEqual(stored.junctions[0].tm, plain.junctions[0].tm);
  assert.ok(Math.abs(stored.junctions[0].tm - thermo.tm(stored.junctions[0].overlap, o.conditions, { role: 'overlap' }).tm) < 1e-9);
  // no store at all falls back to the defaults rather than failing
  assert.strictEqual(V.cloningPrimerOptions(30, null).conditions.preset, 'generic-taq');
});

test('every Tm column header in the views says which part of the oligo it is for', () => {
  const parts = /pairing part|whole primer|shared overlap|flanks/;
  let seen = 0;
  for (const f of fs.readdirSync(viewsDir)) {
    if (!f.endsWith('.js')) continue;
    for (const m of read(f).matchAll(/<th[^>]*>([^<]*\bTm\b[^<]*)<\/th>/g)) { seen++; assert.match(m[1], parts, f + ': header "' + m[1] + '" has no part label'); }
  }
  assert.ok(seen >= 6, 'expected the Tm headers of the primer and cloning tables, saw ' + seen);
});

test('every view that shows a Tm table also shows the standard note, and imperfect sites say "up to"', () => {
  const pane = read('primers-pane.js'), tab = read('cloning-tab.js');
  assert.ok((pane.match(/tmNote\(/g) || []).length >= 6);
  assert.match(tab, /noteHtml\(cnd, 'binding'\)/);
  assert.match(tab, /noteHtml\(cnd, 'overlap'\)/);
  assert.match(pane, /degSite = s => \(s\.upperBound/);
  assert.match(pane, /'up to '/);
  assert.match(pane, /degSite\(site\)/);                      // site rows
  assert.match(pane, /degSite\(p\.fwd\.site\)/);              // PCR products
});

test('the primer views take their conditions from the one load function and write them through the one save function', () => {
  const pane = read('primers-pane.js'), settings = read('settings-dialog.js'), tab = read('cloning-tab.js');
  for (const src of [pane, settings, tab]) assert.doesNotMatch(src, /store\.(get|set)Conditions|libraryStore\.(get|set)Conditions/);
  assert.match(pane, /thermo\.loadConditions\(store\)/);
  assert.match(settings, /saveConditions\(store/);
});
