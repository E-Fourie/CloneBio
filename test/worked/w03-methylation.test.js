// WORKED EXAMPLE W03: methylation sensitivity of enzymes at a GATC site.
// Source: Roberts RJ, Vincze T, Posfai J, Macelis D (2015) "REBASE: a database for DNA restriction and modification", Nucleic Acids Res
//   43:D298-D299 (methylation sensitivity notes); Dam methylates the N6 of adenine in GATC (Marinus MG, Morris NR 1973, J Bacteriol 114:1143).
// Derivation: BclI (T^GATCA) and MboI (^GATC) are blocked by Dam methylation of the GATC they contain; Sau3AI (^GATC) is not; DpnI (GA^TC)
//   cuts only when the adenine is methylated. CloneBio leaves blocked sites uncut when asked to, and for DpnI it adds a warning instead of
//   refusing to cut. In unmethylated DNA (a PCR product) BclI and MboI are not blocked.
// Checked: 2026-11-11 by the test author. VERIFY the sensitivity of each enzyme against the database entry before relying on it elsewhere.
//   Tolerance: exact.
const test = require('node:test');
const assert = require('node:assert');
const dig = require('../../app/js/core/digest.js');

const doc = { seq: 'AAAAAAAATGATCAAAAAAAA', circular: false, features: [] };       // one TGATCA, which contains GATC
const run = o => dig.digest(doc, ['BclI', 'MboI', 'Sau3AI', 'DpnI'], o);
const blocked = r => r.perEnzyme.filter(p => p.blocked).map(p => p.name).sort();

test('W03 in Dam-methylated DNA BclI and MboI are blocked and left uncut, Sau3AI is not blocked, and the notes say so', () => {
  const r = run({ dam: true, dcm: true, skipBlocked: true });
  assert.deepStrictEqual(blocked(r), ['BclI', 'MboI']);
  assert.ok(r.notes.some(n => /^BclI is blocked by Dam/.test(n)) && r.notes.some(n => /^MboI is blocked by Dam/.test(n)));
  assert.ok(!r.notes.some(n => /^Sau3AI/.test(n)));
  assert.deepStrictEqual(r.cuts.map(c => c.enzymes.slice().sort()), [['Sau3AI'], ['DpnI']]);
});
test('W03 in unmethylated DNA nothing is blocked, and DpnI, which needs methylation, carries a warning', () => {
  const r = run({ dam: false, dcm: false, skipBlocked: true });
  assert.deepStrictEqual(blocked(r), []);
  assert.ok(r.notes.some(n => /^DpnI cuts only methylated DNA/.test(n)));
  assert.ok(r.cuts.some(c => c.enzymes.includes('BclI')) && r.cuts.some(c => c.enzymes.includes('MboI')));
});
