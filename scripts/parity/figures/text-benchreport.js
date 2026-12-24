'use strict';
// benchreport: build, toText and toCsv over varied (JSON-safe) inputs.
module.exports = function ({ write, makeRng, load }) {
  const R = load('benchreport');
  const { rnd, int, pick } = makeRng(0xf16a11);
  const j = x => JSON.parse(JSON.stringify(x));
  const cases = [];
  const ops = [['crop', 'geometry'], ['rotate90', 'geometry'], ['flip', 'geometry'], ['straighten', 'resample'], ['scale', 'resample'], ['gamma', 'display'], ['invert', 'display'], ['paint', 'forbidden']];
  const weird = ['=SUM(A1)', '+1', '-x', '@a', '\tT', '-5', '-5.5', 'plain', 'a"b', 'ünï', '', null, 'x,y'];
  const num = () => pick([0, 1, 0.41234, 52.345, 12345.6, 99.995, 1e21, 1e-7, -0.00004, NaN, Infinity, 0.5, 100, 1234.5678, 0.00012345, 7.005]);
  const mk = i => {
    const input = {};
    if (rnd() < 0.8) input.title = pick(['Anti-X blot', 'Gel "A"', '', 'x'.repeat(70)]);
    if (rnd() < 0.8) input.version = pick(['0.4.0', 1, '', null]);
    if (rnd() < 0.7) input.provenance = { name: pick(['blot, "1".tif', 'g.png', '']), bytes: int(1, 1e6), sha256: 'ab'.repeat(32), width: int(1, 3000), height: int(1, 3000), bitDepth: pick([8, 16, 0]), channels: pick([1, 3]) };
    if (rnd() < 0.7) input.log = Array.from({ length: int(0, 6) }, (_, k) => { const [op, cls] = pick(ops); return Object.assign({ n: k + 1, op, cls }, rnd() < 0.7 ? { params: pick([{ angle: 0.8 }, { value: 0.7 }, {}, { x0: 0, x1: 9 }]) } : {}, rnd() < 0.6 ? { at: '2026-11-17T10:0' + k + ':00Z' } : {}); });
    if (rnd() < 0.8) input.settings = { polarity: pick(['bright', 'dark', undefined, '']), background: pick([{ method: 'none' }, { method: 'ring-median', width: 4 }, { method: 'rolling', radius: 50, extra: 1.5 }, undefined]), sizeModel: pick(['loglinear', undefined]), display: pick([{ black: 0, white: 1, gamma: 0.7 }, { black: 0.1234, white: 0.9, invert: true }, { gamma: 1 }, {}, undefined]) };
    if (rnd() < 0.6) input.ladder = pick([{ name: 'Protein ladder', unit: 'kDa', source: null, verified: false }, { name: 'L', unit: 'bp', source: 'NEB', verified: true }, { name: 'L2', unit: 'bp', source: 'x', verified: false }]);
    if (rnd() < 0.85) input.bands = Array.from({ length: int(0, 5) }, () => ({ lane: int(1, 12), label: pick(weird) || '', band: int(1, 4), rf: num(), size: num(), sizeOutside: rnd() < 0.3, integratedDensity: num(), percentOfLane: num(), saturated: rnd() < 0.3, relative: pick([undefined, null, 1, 0.5, 'n/a', 2.25]) }));
    if (rnd() < 0.5) input.notes = Array.from({ length: int(0, 3) }, () => pick(['Exposure 30 s.', 5, 'x', null]));
    return input;
  };
  cases.push({ input: j({}), report: R.build({}) });
  cases.push({ input: null, report: R.build(null) });
  for (let i = 0; i < 24; i++) cases.push({ input: j(mk(i)) });
  const out = [];
  for (const c of cases) {
    const input = c.input;
    const report = j(R.build(input));
    const text = R.toText(report), csv = R.toCsv(report);
    // the report must round-trip through JSON the same way in Rust, so toText and toCsv read the JSON copy
    out.push({ input, text, csv, json: JSON.stringify(R.build(input)) });
  }
  write('tests/fixtures/parity-figures-benchreport.json', { cases: out, columns: R.CSV_COLUMNS });
};
