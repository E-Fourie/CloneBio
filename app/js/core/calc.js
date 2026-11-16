// Unit-aware bench calculators and a seeding and passaging planner (spec W1-06, B20). Pure functions; every unit is checked, none is guessed.
//
//   calc.parse('5 mg/mL')                 -> { value, unit, dim, base }          base is in the dimension's base unit
//   calc.quantity(5, 'mg/mL')             -> the same from a number and a unit
//   calc.convert(q, 'ug/mL', { mw })      -> { value, unit }                     mw (g/mol) allows mass <-> amount and mass conc. <-> molarity
//   calc.dilution({ c1, c2, v2 })         -> stock volume and diluent volume for C1 V1 = C2 V2
//   calc.dsDnaPmol(ng, bp) / dsDnaNg(pmol, bp)
//   calc.seeding / calc.passage / calc.growth / calc.wellArea
//
// Dimensions and base units: volume L, mass g, amount mol, time s, molarity mol/L, mass concentration g/L, cell concentration cells/mL, cells (a plain count).
// Micro is written µ, μ or u. Compound units are numerator/denominator: mg/mL, ng/uL, nmol/mL, cells/mL.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).calc = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  const K = {};
  const PREFIX = { '': 1, m: 1e-3, u: 1e-6, n: 1e-9, p: 1e-12, f: 1e-15, k: 1e3 };
  const norm = s => String(s).trim().replace(/[µμ]/g, 'u');
  // the simple units: [dimension, factor to the dimension's base unit]
  const SIMPLE = {};
  for (const p of Object.keys(PREFIX)) {
    if (p !== 'k' && p !== 'f') SIMPLE[p + 'L'] = ['volume', PREFIX[p]];
    if (p !== 'f') SIMPLE[p + 'g'] = ['mass', PREFIX[p]];
    SIMPLE[p + 'mol'] = ['amount', PREFIX[p]];
  }
  SIMPLE.pg = ['mass', 1e-12]; SIMPLE.fmol = ['amount', 1e-15]; SIMPLE.l = ['volume', 1]; SIMPLE.kg = ['mass', 1000];
  Object.assign(SIMPLE, { s: ['time', 1], min: ['time', 60], h: ['time', 3600], d: ['time', 86400], cells: ['count', 1] });
  // molarity names: M = mol/L
  const MOLAR = { M: 1, mM: 1e-3, uM: 1e-6, nM: 1e-9, pM: 1e-12 };

  function parseUnit(u) {
    u = norm(u);
    if (Object.prototype.hasOwnProperty.call(MOLAR, u)) return { dim: 'molarity', factor: MOLAR[u], unit: u };
    if (Object.prototype.hasOwnProperty.call(SIMPLE, u)) return { dim: SIMPLE[u][0], factor: SIMPLE[u][1], unit: u };
    const m = /^([A-Za-z]+)\/([A-Za-z]+)$/.exec(u);
    if (m && SIMPLE[m[1]] && SIMPLE[m[2]] && SIMPLE[m[2]][0] === 'volume') {
      const n = SIMPLE[m[1]], f = n[1] / SIMPLE[m[2]][1];
      if (n[0] === 'mass') return { dim: 'massconc', factor: f, unit: u };                    // base g/L
      if (n[0] === 'amount') return { dim: 'molarity', factor: f, unit: u };                  // base mol/L
      if (n[0] === 'count') return { dim: 'cellconc', factor: f, unit: u };                   // base cells/L
    }
    throw new Error('Unknown unit "' + u + '". Use units such as mL, uL, mg, ng, nmol, mM, mg/mL, ng/uL or cells/mL.');
  }

  K.quantity = function (value, unit) {
    if (!Number.isFinite(value)) throw new Error('"' + value + '" is not a number.');
    const u = parseUnit(unit); return { value, unit: u.unit, dim: u.dim, base: value * u.factor };
  };
  K.parse = function (text) {
    const m = /^\s*([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)\s*(.+?)\s*$/.exec(String(text));
    if (!m) throw new Error('Could not read "' + text + '": write a number and a unit, such as 5 mg/mL.');
    return K.quantity(Number(m[1]), m[2]);
  };
  const asQ = q => typeof q === 'string' ? K.parse(q) : (q && q.dim && Number.isFinite(q.base) ? q : (() => { throw new Error('Expected a quantity such as "5 mg/mL".'); })());

  K.convert = function (q, unit, opts) {
    q = asQ(q); const t = parseUnit(unit), mw = opts && opts.mw;
    if (t.dim === q.dim) return { value: q.base / t.factor, unit: t.unit };
    const need = () => { if (!(mw > 0)) throw new Error('Converting ' + q.dim + ' to ' + t.dim + ' needs the molar mass (g/mol).'); return mw; };
    if (q.dim === 'mass' && t.dim === 'amount') return { value: q.base / need() / t.factor, unit: t.unit };
    if (q.dim === 'amount' && t.dim === 'mass') return { value: q.base * need() / t.factor, unit: t.unit };
    if (q.dim === 'massconc' && t.dim === 'molarity') return { value: q.base / need() / t.factor, unit: t.unit };
    if (q.dim === 'molarity' && t.dim === 'massconc') return { value: q.base * need() / t.factor, unit: t.unit };
    throw new Error('Cannot convert ' + q.dim + ' (' + q.unit + ') to ' + t.dim + ' (' + t.unit + ').');
  };

  // a volume in litres written in a sensible unit (mL from half a millilitre up, µL from half a microlitre up)
  K.autoVolume = function (litres) {
    const a = Math.abs(litres) * (1 + 1e-9), u = a >= 1 ? 'L' : a >= 5e-4 ? 'mL' : a >= 5e-7 ? 'uL' : 'nL', f = { L: 1, mL: 1e-3, uL: 1e-6, nL: 1e-9 }[u];
    return { value: litres / f, unit: u === 'uL' ? 'µL' : u };
  };

  // C1 V1 = C2 V2: c1 the stock, c2 the wanted concentration, v2 the final volume
  K.dilution = function (inp) {
    const c1 = asQ(inp.c1), c2 = asQ(inp.c2), v2 = asQ(inp.v2), warnings = [];
    if (v2.dim !== 'volume') throw new Error('The final volume must be a volume (for example 500 uL).');
    const conc = ['molarity', 'massconc', 'cellconc'];
    if (!conc.includes(c1.dim) || !conc.includes(c2.dim)) throw new Error('Concentrations must be given as a molarity, a mass concentration or cells per volume.');
    let c2b = c2.base;
    if (c1.dim !== c2.dim) {
      if (!(inp.mw > 0)) throw new Error('The stock is ' + c1.dim + ' and the target ' + c2.dim + ': give the molar mass (g/mol) to compare them.');
      const pair = [c1.dim, c2.dim].sort().join();
      if (pair !== 'massconc,molarity') throw new Error('Cannot compare ' + c1.dim + ' with ' + c2.dim + '.');
      c2b = c2.dim === 'molarity' ? c2.base * inp.mw : c2.base / inp.mw;
    }
    if (!(c2b > 0) || !(c1.base > 0)) throw new Error('Concentrations must be above zero.');
    if (c2b > c1.base) throw new Error('The wanted concentration is higher than the stock: a dilution cannot concentrate.');
    const v1 = c2b * v2.base / c1.base, diluent = v2.base - v1, minUl = inp.minPipetteUl === undefined ? 1 : inp.minPipetteUl;
    if (v1 < minUl * 1e-6) warnings.push('The stock volume is under ' + minUl + ' µL, too small to pipette accurately: make an intermediate dilution first.');
    return { stockL: v1, diluentL: diluent, stock: K.autoVolume(v1), diluent: K.autoVolume(diluent), factor: c1.base / c2b, warnings };
  };

  // Mass of a base pair of double-stranded DNA, g/mol. 650 is the usual rule of thumb (an approximation: it depends on the base composition); change it if you know better.
  K.BP_MASS = 650;
  K.dsDnaPmol = (ng, bp, o) => { if (!(bp > 0)) throw new Error('The length in base pairs must be above zero.'); return ng * 1e-9 / (bp * ((o && o.massPerBp) || K.BP_MASS)) * 1e12; };
  K.dsDnaNg = (pmol, bp, o) => { if (!(bp > 0)) throw new Error('The length in base pairs must be above zero.'); return pmol * 1e-12 * bp * ((o && o.massPerBp) || K.BP_MASS) * 1e9; };

  /* ---- cell culture planner. Vessel areas are entered, never looked up: no catalogue is shipped, so none can be wrong. ---- */
  K.wellArea = diameterMm => { if (!(diameterMm > 0)) throw new Error('The diameter must be above zero.'); return Math.PI * diameterMm * diameterMm / 4 / 100; };       // cm2

  // stock: cells per mL (a number, or "2e6 cells/mL"); viabilityPct optional: when given, only live cells are counted as seeded
  function perMl(stock) {
    if (typeof stock === 'number') return stock;
    const q = asQ(stock); if (q.dim !== 'cellconc') throw new Error('The stock concentration must be cells per volume, such as 1e6 cells/mL.');
    return q.base / 1000;                                                    // cells/L to cells/mL
  }
  K.seeding = function (inp) {
    const warnings = [];
    if (!(inp.areaCm2 > 0) || !(inp.densityPerCm2 > 0)) throw new Error('Enter the vessel area (cm²) and the seeding density (cells per cm²).');
    if (!(inp.finalVolumeMl > 0)) throw new Error('Enter the final volume of medium in the vessel.');
    let conc = perMl(inp.stock); if (!(conc > 0)) throw new Error('The stock concentration must be above zero.');
    if (inp.viabilityPct !== undefined) { if (!(inp.viabilityPct > 0 && inp.viabilityPct <= 100)) throw new Error('Viability is a percentage above 0 and up to 100.'); conc *= inp.viabilityPct / 100; }
    const cells = inp.areaCm2 * inp.densityPerCm2, stockMl = cells / conc, mediumMl = inp.finalVolumeMl - stockMl;
    if (mediumMl < 0) throw new Error('The stock volume needed (' + stockMl.toPrecision(3) + ' mL) is more than the final volume: spin the cells down and resuspend them more thickly, or use a larger final volume.');
    if (stockMl < 0.001) warnings.push('The stock volume is under 1 µL: dilute the stock first.');
    return { cells, stockMl, mediumMl, finalVolumeMl: inp.finalVolumeMl, liveBasis: inp.viabilityPct !== undefined, warnings };
  };
  K.passage = function (inp) {
    if (!(inp.harvested > 0)) throw new Error('Enter how many cells were harvested.');
    const v = inp.viabilityPct === undefined ? 100 : inp.viabilityPct;
    if (!(v > 0 && v <= 100)) throw new Error('Viability is a percentage above 0 and up to 100.');
    if (!(inp.areaCm2 > 0) || !(inp.densityPerCm2 > 0)) throw new Error('Enter the vessel area (cm²) and the seeding density (cells per cm²).');
    const live = inp.harvested * v / 100, perVessel = inp.areaCm2 * inp.densityPerCm2, ratio = live / perVessel;
    return { liveCells: live, cellsPerVessel: perVessel, splitRatio: ratio, vessels: Math.floor(ratio + 1e-9), leftover: live - Math.floor(ratio + 1e-9) * perVessel };
  };
  // exponential growth: give n1 to get the hours, or hours to get the count
  K.growth = function (inp) {
    if (!(inp.n0 > 0)) throw new Error('Enter the starting number of cells.');
    if (!(inp.doublingHours > 0)) throw new Error('Enter the doubling time in hours.');
    if (inp.n1 !== undefined) { if (!(inp.n1 > 0)) throw new Error('The target number must be above zero.'); return { hours: inp.doublingHours * Math.log2(inp.n1 / inp.n0), doublings: Math.log2(inp.n1 / inp.n0) }; }
    if (!(inp.hours >= 0)) throw new Error('Enter the hours of growth.');
    return { n1: inp.n0 * Math.pow(2, inp.hours / inp.doublingHours), doublings: inp.hours / inp.doublingHours };
  };
  return K;
});
