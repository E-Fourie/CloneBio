// Plate geometry, plate maps, and imports of plate-reader and qPCR exports (Wave 2 slice C, B17.1, B17.2, L9, and B17.6 for templates).
const test = require('node:test');
const assert = require('node:assert');
const P = require('../app/js/core/plate.js');
const A = require('../app/js/core/assays.js');

test('B17.1 geometry: 96 and 384 wells', () => {
  assert.strictEqual(P.wells(96).length, 96); assert.strictEqual(P.wells(384).length, 384);
  assert.strictEqual(P.wellName(0, 0, 96), 'A1'); assert.strictEqual(P.wellName(7, 11, 96), 'H12'); assert.strictEqual(P.wellName(15, 23, 384), 'P24');
  assert.throws(() => P.wellName(8, 0, 96), e => e.code === 'BAD_WELL'); assert.throws(() => P.wellName(0, 12, 96), e => e.code === 'BAD_WELL');
  assert.deepStrictEqual(P.parseWell('b07'), { row: 1, col: 6, name: 'B7' });
  assert.throws(() => P.parseWell('I1', 96), e => e.code === 'BAD_WELL'); assert.throws(() => P.parseWell('A0'), e => e.code === 'BAD_WELL'); assert.throws(() => P.parseWell('hello'), e => e.code === 'BAD_WELL');
  assert.throws(() => P.wells(48), e => e.code === 'BAD_FORMAT');
  assert.deepStrictEqual(P.range('A1:B3,H12', 96), ['A1', 'A2', 'A3', 'B1', 'B2', 'B3', 'H12']);
  assert.deepStrictEqual(P.range('B3:A1', 96), ['A1', 'A2', 'A3', 'B1', 'B2', 'B3'], 'corners in either order');
  assert.throws(() => P.range('A1:A2:A3', 96), e => e.code === 'BAD_RANGE'); assert.throws(() => P.range('A1:I2', 96), e => e.code === 'BAD_WELL');
});
test('B17.2 plate map: assign, CSV round trip, replicates', () => {
  let m = P.createMap(96);
  m = P.assign(m, 'A1:A2', { role: 'blank', sample: 'blank' }); m = P.assign(m, 'B1:B2', { role: 'standard', sample: 'std', conc: 100 }); m = P.assign(m, 'C1:C3', { role: 'sample', sample: 'S, "one"' });
  assert.strictEqual(Object.keys(m.wells).length, 7);
  const csv = P.mapToCsv(m); assert.ok(csv.startsWith('"well","role","sample","concentration"\n')); assert.ok(csv.includes('"S, ""one"""'));
  const back = P.mapFromCsv(csv, 96); assert.deepStrictEqual(back.wells, m.wells);
  const g = P.replicateGroups(m, { A1: 0.05, A2: 0.07, B1: 1, B2: 1.2, C1: 2, C2: null, C3: 4 });
  assert.strictEqual(g.length, 3); const std = g.find(x => x.role === 'standard'); assert.deepStrictEqual(std.wells, ['B1', 'B2']); assert.strictEqual(std.summary.mean, 1.1); assert.strictEqual(std.conc, 100);
  const smp = g.find(x => x.role === 'sample'); assert.strictEqual(smp.values.length, 2, 'a missing well is left out');
  assert.throws(() => P.assign(m, 'A1', { role: 'whatever' }), e => e.code === 'BAD_ROLE'); assert.throws(() => P.assign(m, 'A1', { role: 'sample', conc: -1 }), e => e.code === 'BAD_CONC');
  assert.throws(() => P.mapFromCsv('a,b\n1,2'), e => e.code === 'UNKNOWN_HEADER'); assert.throws(() => P.mapFromCsv(''), e => e.code === 'EMPTY');
  assert.strictEqual(P.mapFromCsv('well,role\nP24,sample').format, 384, 'the format follows the wells when it is not given');
});

const GRID = 'Software version,1.2\nPlate 1\n,1,2,3,4,5,6,7,8,9,10,11,12\nA,0.1,0.2,0.3,0.4,0.5,0.6,0.7,0.8,0.9,1.0,1.1,OVRFLW\nB,0.11,0.21,0.31,0.41,0.51,0.61,0.71,0.81,0.91,1.01,1.11,\nC,1,1,1,1,1,1,1,1,1,1,1,1\n';
test('L9.1 a plate-reader grid: values, preamble, over-range and empty wells listed', () => {
  const r = P.parsePlateText(GRID);
  assert.strictEqual(r.layout, 'grid'); assert.strictEqual(r.format, 96); assert.deepStrictEqual(r.preamble, ['Software version,1.2', 'Plate 1']);
  assert.strictEqual(r.values.A1, 0.1); assert.strictEqual(r.values.A12, null); assert.strictEqual(r.values.B12, null); assert.strictEqual(r.values.C7, 1);
  assert.deepStrictEqual(r.flags, [{ well: 'A12', kind: 'overflow' }, { well: 'B12', kind: 'empty' }]);
  assert.strictEqual(Object.keys(r.values).length, 36);
});
test('L9.1 tab and semicolon delimiters, decimal comma only with semicolons, a 384 grid, a byte order mark', () => {
  const tab = P.parsePlateText('﻿\t1\t2\t3\nA\t0.5\t0.6\t0.7\nB\t1\t2\t3\n'); assert.strictEqual(tab.values.A2, 0.6); assert.strictEqual(tab.delimiter, '\t');
  const semi = P.parsePlateText(';1;2;3\nA;0,5;0,6;0,7\n'); assert.strictEqual(semi.values.A1, 0.5);
  const comma = P.parsePlateText(',1,2,3\nA,0,5,0.6\n'); assert.strictEqual(comma.values.A1, 0); assert.strictEqual(comma.values.A2, 5, 'with comma delimiters a comma is a separator, never a decimal point');
  const head = [''].concat(Array.from({ length: 24 }, (_, i) => i + 1)).join(','), body = Array.from({ length: 16 }, (_, r) => String.fromCharCode(65 + r) + ',' + Array(24).fill(r + 1).join(',')).join('\n');
  const big = P.parsePlateText(head + '\n' + body + '\n'); assert.strictEqual(big.format, 384); assert.strictEqual(big.values.P24, 16); assert.strictEqual(Object.keys(big.values).length, 384);
});
test('L9.1 two plates in one file are both returned', () => {
  const one = ',1,2\nA,1,2\nB,3,4\n', r = P.parsePlateText(one + '\n' + ',1,2\nA,5,6\nB,7,8\n');
  assert.strictEqual(r.plates.length, 2); assert.strictEqual(r.plates[1].values.A1, 5);
});
test('L9.1 a list with a well column, optional sample and concentration', () => {
  const r = P.parsePlateText('Instrument,X\nWell,Sample Name,Concentration,OD\nA1,std1,100,1.5\nA2,std2,50,0.8\nB1,unk,,0.4\n');
  assert.strictEqual(r.layout, 'list'); assert.strictEqual(r.values.A2, 0.8); assert.strictEqual(r.wells[0].sample, 'std1'); assert.strictEqual(r.wells[0].conc, 100); assert.strictEqual(r.wells[2].conc, undefined); assert.deepStrictEqual(r.preamble, ['Instrument,X']);
  const wide = P.parsePlateText('Well,A450\nH12,1\n'); assert.strictEqual(wide.format, 96); assert.strictEqual(P.parsePlateText('Well,Value\nP24,1\n').format, 384);
});
test('L9.1 unknown layouts and headers fail loudly and say what was found and what is accepted', () => {
  assert.throws(() => P.parsePlateText('hello world\nthis is not a plate\n'), e => e.code === 'UNKNOWN_LAYOUT' && /hello world/.test(e.message) && /Well headers accepted/.test(e.message));
  assert.throws(() => P.parsePlateText('Well,Colour\nA1,red\n'), e => e.code === 'UNKNOWN_HEADER' && /Headers found: well, colour/.test(e.message) && /Reading columns accepted/.test(e.message) && e.line === 1);
  assert.throws(() => P.parsePlateText('Well,OD\nA1,abc\n'), e => e.code === 'BAD_VALUE' && e.line === 2);
  assert.throws(() => P.parsePlateText('Well,OD\nZ99,1\n'), e => e.code === 'BAD_WELL' && e.line === 2);
  assert.throws(() => P.parsePlateText('Well,OD\nA1,1\nA1,2\n'), e => e.code === 'DUPLICATE_WELL');
  assert.throws(() => P.parsePlateText('Well,OD\n'), e => e.code === 'NO_DATA'); assert.throws(() => P.parsePlateText(',1,2,3\n'), e => e.code === 'NO_DATA');
  assert.throws(() => P.parsePlateText(''), e => e.code === 'UNKNOWN_LAYOUT');
});
test('L9.3 size, zero byte and long-line limits; non-text', () => {
  assert.throws(() => P.parsePlateText('x'.repeat(100), { maxChars: 50 }), e => e.code === 'TOO_BIG');
  assert.throws(() => P.parsePlateText('A\u0000B'), e => e.code === 'NOT_TEXT'); assert.throws(() => P.parsePlateText(new Uint8Array(3)), e => e.code === 'NOT_TEXT');
  assert.throws(() => P.parseQpcrText('x'.repeat(200000)), e => e.code === 'LINE_TOO_LONG' && e.line === 1);
});

const QPCR = '* Instrument export\n* Run 7\nWell,Sample Name,Target Name,Cq,Cq Mean\nA1,ctrl,GAPDH,18.1,18.2\nA2,ctrl,GAPDH,18.3,18.2\nA3,ctrl,GAPDH,Undetermined,18.2\nB1,treat,GAPDH,17.0,17.1\nB2,treat,GAPDH,17.2,17.1\n';
test('L9.2 qPCR export: undetermined is null, never 0 or 40; groups say how many were left out', () => {
  const r = P.parseQpcrText(QPCR);
  assert.strictEqual(r.rows.length, 5); assert.deepStrictEqual(r.columns, { well: 'well', cq: 'cq', sample: 'sample name', target: 'target name' });
  assert.deepStrictEqual(r.preamble, ['* Instrument export', '* Run 7']);
  assert.strictEqual(r.rows[2].cq, null); assert.strictEqual(r.rows[2].undetermined, true); assert.strictEqual(r.rows[0].cq, 18.1);
  const g = P.qpcrGroups(r.rows), c = g.find(x => x.sample === 'ctrl'), t = g.find(x => x.sample === 'treat');
  assert.strictEqual(c.values.length, 2); assert.ok(Math.abs(c.summary.mean - 18.2) < 1e-12); assert.match(c.note, /1 of 3 replicates undetermined/); assert.strictEqual(t.note, null);
});
test('L9.2 qPCR with other header words, tabs and well names with leading zeros', () => {
  const r = P.parseQpcrText('Well Position\tSample\tDetector\tCt\nA01\ts1\tg1\t22.5\nA02\ts1\tg1\tNo Ct\n');
  assert.strictEqual(r.rows[0].well, 'A1'); assert.strictEqual(r.rows[0].cq, 22.5); assert.strictEqual(r.rows[1].undetermined, true);
  const bare = P.parseQpcrText('Well,Cp\nA1,30\n'); assert.strictEqual(bare.rows[0].sample, ''); assert.strictEqual(bare.columns.sample, null);
});
test('L9.2 qPCR unknown headers fail loudly', () => {
  assert.throws(() => P.parseQpcrText('Well,Mean Cq\nA1,20\n'), e => e.code === 'UNKNOWN_HEADER' && /Well headers accepted/.test(e.message) && /mean or a standard deviation/.test(e.message));
  assert.throws(() => P.parseQpcrText('a,b,c\n1,2,3\n'), e => e.code === 'UNKNOWN_HEADER' && /first line/.test(e.message));
  assert.throws(() => P.parseQpcrText('Well,Cq\nA1,twenty\n'), e => e.code === 'BAD_VALUE' && e.line === 2);
  assert.throws(() => P.parseQpcrText('Well,Cq\n'), e => e.code === 'NO_DATA');
});
test('L9.3 fuzz: random text gives a result or a ReadError, nothing else', () => {
  let seed = 12345; const rnd = () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
  const pieces = ['Well', 'A1', 'B12', ',', '\t', ';', '\n', '\r\n', '1', '2.5', 'Cq', 'OD', '"', ' ', 'Undetermined', 'OVRFLW', ',1,2,3', 'A,', '-', '1e5', 'é', 'Sample'];
  for (let i = 0; i < 600; i++) {
    let s = ''; const n = 1 + Math.floor(rnd() * 40); for (let k = 0; k < n; k++) s += pieces[Math.floor(rnd() * pieces.length)];
    for (const f of [P.parsePlateText, P.parseQpcrText, P.mapFromCsv]) { try { f(s); } catch (e) { assert.ok(e instanceof P.ReadError, 'unexpected ' + (e && e.stack) + ' for ' + JSON.stringify(s)); } }
  }
});

test('B17.6 assay templates are editable, generic and UNVERIFIED; A.check fails a verified template with no source', () => {
  const list = A.list(); assert.deepStrictEqual(list.map(t => t.id), ['elisa', 'bradford', 'bca']);
  for (const t of list) { assert.strictEqual(t.status, 'UNVERIFIED'); assert.strictEqual(t.source, null); assert.match(t.note, /set them from the sheet/); assert.ok(['linear', 'quadratic', '4pl', '5pl'].includes(t.model)); }
  assert.deepStrictEqual(A.check(), []);
  const bad = A.get('elisa'); bad.status = 'verified'; assert.strictEqual(A.check([bad]).length, 1);
  bad.source = 'kit sheet, lot 1'; assert.strictEqual(A.check([bad]).length, 1, 'a source without a check date is not enough'); bad.checked = '2026-11-17'; assert.deepStrictEqual(A.check([bad]), []);
  const weird = A.get('bca'); weird.status = 'probably fine'; assert.strictEqual(A.check([weird]).length, 1);
  A.list()[0].standards.push(1); assert.strictEqual(A.get('elisa').standards.length, 7, 'copies: editing one does not change the template');
});
test('B17.6 the template lays its standards on the plate', () => {
  const lay = A.layout(A.get('bca'), 96);
  assert.strictEqual(lay.length, 9 * 2); assert.deepStrictEqual(lay.slice(0, 2).map(x => x.well), ['A1', 'A2']); assert.strictEqual(lay[0].conc, 2000);
  assert.deepStrictEqual(lay.slice(-2).map(x => x.role), ['blank', 'blank']); assert.strictEqual(lay[lay.length - 1].well, 'A4', 'the ninth concentration (the blank) starts the next block of columns: A3 and A4');
  assert.throws(() => A.layout({ standards: Array(9).fill(1), replicates: 7, blank: false }, 96), e => e.code === 'TOO_MANY_STANDARDS');
});
