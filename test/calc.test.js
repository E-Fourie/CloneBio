// B20: unit-aware calculators and the seeding and passaging planner. Spec W1-06 R-B20.1 to R-B20.6. Every case can be checked by hand.
const test = require('node:test');
const assert = require('node:assert');
const K = require('../app/js/core/calc.js');
const close = (a, b, tol = 1e-9) => assert.ok(Math.abs(a - b) <= tol * Math.max(1, Math.abs(b)), a + ' vs ' + b);

test('R-B20.1 parse reads a number and a unit, with every spelling of micro, and gives the base value', () => {
  close(K.parse('5 mg/mL').base, 5); assert.strictEqual(K.parse('5 mg/mL').dim, 'massconc');            // 5 mg per mL is 5 g per L
  close(K.parse('2 µL').base, 2e-6); close(K.parse('2 uL').base, 2e-6); close(K.parse('2 μL').base, 2e-6);
  close(K.parse('250 mM').base, 0.25); assert.strictEqual(K.parse('250 mM').dim, 'molarity');
  close(K.parse('10 nmol/mL').base, 1e-5, 1e-12); assert.strictEqual(K.parse('10 nmol/mL').dim, 'molarity', 'nmol per mL is 10 uM');
  close(K.parse('1e6 cells/mL').base, 1e9); assert.strictEqual(K.parse('1e6 cells/mL').dim, 'cellconc');
  close(K.parse('  1.5e-3 g ').base, 1.5e-3); close(K.parse('90 min').base, 5400);
});

test('R-B20.1 unknown units and unreadable text are errors, never guesses', () => {
  assert.throws(() => K.parse('5 furlongs'), /Unknown unit/);
  assert.throws(() => K.parse('mg/mL'), /write a number and a unit/);
  assert.throws(() => K.parse('5 mg/kg'), /Unknown unit/);
  assert.throws(() => K.parse('5 mg/g'), /Unknown unit/);
  assert.throws(() => K.quantity(NaN, 'mL'), /not a number/);
});

test('R-B20.2 convert within a dimension: 5 mg/mL is 5,000 ug/mL and 5 ng/uL is 5 ug/mL; 1 mL is 1,000 uL', () => {
  close(K.convert('5 mg/mL', 'ug/mL').value, 5000); close(K.convert('5 ng/uL', 'ug/mL').value, 5);
  close(K.convert('1 mL', 'µL').value, 1000); close(K.convert('250 mM', 'uM').value, 250000); close(K.convert('2 h', 'min').value, 120);
});

test('R-B20.2 across dimensions only with a molar mass: 5.844 g of a 58.44 g/mol salt is 0.1 mol; 58.44 g/L is 1 M', () => {
  close(K.convert('5.844 g', 'mol', { mw: 58.44 }).value, 0.1); close(K.convert('0.1 mol', 'g', { mw: 58.44 }).value, 5.844);
  close(K.convert('58.44 g/L', 'M', { mw: 58.44 }).value, 1); close(K.convert('1 M', 'mg/mL', { mw: 58.44 }).value, 58.44);
  assert.throws(() => K.convert('5 g', 'mol'), /needs the molar mass/);
  assert.throws(() => K.convert('5 g', 'mL'), /Cannot convert mass/);
  assert.throws(() => K.convert('5 mM', 'uL', { mw: 100 }), /Cannot convert/);
});

test('R-B20.3 dilution: 10 mg/mL stock to 1 mg/mL in 500 uL takes 50 uL stock and 450 uL diluent', () => {
  const d = K.dilution({ c1: '10 mg/mL', c2: '1 mg/mL', v2: '500 uL' });
  close(d.stockL, 50e-6); close(d.diluentL, 450e-6); assert.strictEqual(d.stock.unit, 'µL'); close(d.stock.value, 50); close(d.diluent.value, 450); close(d.factor, 10);
  assert.deepStrictEqual(d.warnings, []);
  const m = K.dilution({ c1: '1 M', c2: '250 mM', v2: '2 mL' });                                                // mixed units: 0.5 mL of stock
  close(m.stock.value, 0.5); assert.strictEqual(m.stock.unit, 'mL'); close(m.diluent.value, 1.5);
  const x = K.dilution({ c1: '10 mg/mL', c2: '1 mM', v2: '1 mL', mw: 100 });                                    // 1 mM of 100 g/mol is 0.1 mg/mL, a hundredth of the stock: 10 uL
  close(x.stock.value, 10); assert.strictEqual(x.stock.unit, 'µL');
});

test('R-B20.3 a target above the stock is refused; a volume under 1 uL carries a pipetting warning; mixed kinds need a molar mass', () => {
  assert.throws(() => K.dilution({ c1: '1 mM', c2: '2 mM', v2: '1 mL' }), /cannot concentrate/);
  const w = K.dilution({ c1: '1 M', c2: '1 uM', v2: '100 uL' });
  close(w.stockL, 1e-10, 1e-9); assert.match(w.warnings[0], /under 1 µL/);
  assert.throws(() => K.dilution({ c1: '1 M', c2: '1 mg/mL', v2: '1 mL' }), /molar mass/);
  assert.throws(() => K.dilution({ c1: '1 M', c2: '1 mM', v2: '1 mg' }), /must be a volume/);
  assert.throws(() => K.dilution({ c1: '1 mL', c2: '1 mM', v2: '1 mL' }), /Concentrations must be/);
  assert.throws(() => K.dilution({ c1: '1e6 cells/mL', c2: '1 mg/mL', v2: '1 mL', mw: 5 }), /Cannot compare/);
  const cells = K.dilution({ c1: '2e6 cells/mL', c2: '5e5 cells/mL', v2: '10 mL' });
  close(cells.stock.value, 2.5); close(cells.diluent.value, 7.5);
});

test('R-B20.4 1,000 bp at 650 g/mol per bp is 650,000 g/mol: 650 ng is 1 pmol, and back', () => {
  close(K.dsDnaPmol(650, 1000), 1); close(K.dsDnaNg(1, 1000), 650); close(K.dsDnaPmol(100, 3000), 100 * 1000 / (650 * 3000), 1e-12);
  close(K.dsDnaPmol(650, 1000, { massPerBp: 660 }), 650 / 660); assert.strictEqual(K.BP_MASS, 650);
  assert.throws(() => K.dsDnaPmol(10, 0), /above zero/);
});

test('R-B20.5 seeding: 25 cm2 at 2e4 cells per cm2 is 5e5 cells; from 1e6 cells/mL that is 0.5 mL of stock and 4.5 mL of medium in 5 mL', () => {
  const s = K.seeding({ areaCm2: 25, densityPerCm2: 2e4, stock: '1e6 cells/mL', finalVolumeMl: 5 });
  close(s.cells, 5e5); close(s.stockMl, 0.5); close(s.mediumMl, 4.5); assert.deepStrictEqual(s.warnings, []); assert.ok(!s.liveBasis);
  // a number is read as cells per mL; 80% viable means only 8e5 live cells per mL: 0.625 mL
  close(K.seeding({ areaCm2: 25, densityPerCm2: 2e4, stock: 1e6, finalVolumeMl: 5, viabilityPct: 80 }).stockMl, 0.625);
  assert.throws(() => K.seeding({ areaCm2: 25, densityPerCm2: 2e4, stock: '1e4 cells/mL', finalVolumeMl: 5 }), /more than the final volume/);
  assert.match(K.seeding({ areaCm2: 1, densityPerCm2: 1000, stock: '1e9 cells/mL', finalVolumeMl: 1 }).warnings[0], /under 1 µL/);
  assert.throws(() => K.seeding({ areaCm2: 25, densityPerCm2: 2e4, stock: '5 mg/mL', finalVolumeMl: 5 }), /cells per volume/);
  assert.throws(() => K.seeding({ densityPerCm2: 2e4, stock: 1e6, finalVolumeMl: 5 }), /vessel area/);
  assert.throws(() => K.seeding({ areaCm2: 25, densityPerCm2: 2e4, stock: 1e6, finalVolumeMl: 5, viabilityPct: 0 }), /Viability/);
});

test('R-B20.5 passage: 4e6 harvested at 90% is 3.6e6 live; vessels of 75 cm2 at 1e4 per cm2 need 7.5e5, so a split of 1:4.8 and 4 vessels', () => {
  const p = K.passage({ harvested: 4e6, viabilityPct: 90, areaCm2: 75, densityPerCm2: 1e4 });
  close(p.liveCells, 3.6e6); close(p.cellsPerVessel, 7.5e5); close(p.splitRatio, 4.8); assert.strictEqual(p.vessels, 4); close(p.leftover, 6e5);
  assert.strictEqual(K.passage({ harvested: 3e6, areaCm2: 75, densityPerCm2: 1e4 }).vessels, 4, 'exactly 4.0 is 4, not 3 (no float surprise)');
  assert.throws(() => K.passage({ harvested: 0, areaCm2: 1, densityPerCm2: 1 }), /harvested/);
});

test('R-B20.5 growth: 1e5 to 8e5 is 3 doublings, 72 h at 24 h; 48 h from 1e5 is 4e5', () => {
  const a = K.growth({ n0: 1e5, n1: 8e5, doublingHours: 24 }); close(a.hours, 72); close(a.doublings, 3);
  close(K.growth({ n0: 1e5, hours: 48, doublingHours: 24 }).n1, 4e5);
  assert.throws(() => K.growth({ n0: 1e5, n1: 8e5 }), /doubling time/);
  assert.ok(K.growth({ n0: 1e5, n1: 5e4, doublingHours: 24 }).hours < 0, 'a smaller target is a negative time, shown as such');
});

test('R-B20.6 vessel areas are computed or entered, never looked up: a 10 mm round well is pi x 5^2 = 78.54 mm2 = 0.7854 cm2', () => {
  close(K.wellArea(10), Math.PI / 4, 1e-12);
  assert.throws(() => K.wellArea(0), /above zero/);
  assert.strictEqual(K.vessels, undefined, 'no vessel catalogue is shipped');
});
