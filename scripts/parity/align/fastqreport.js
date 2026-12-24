'use strict';
// fastqreport: the read-file summary, barcode lists and the per-barcode report (with malformed files), the CSV and the worker handler.
const path = require('node:path');
module.exports = function ({ write, makeRng, core }) {
  const F = require(path.join(core, 'fastqreport.js'));
  const { rnd, int, pick, randSeq } = makeRng(0xfa57c);
  const runE = f => { try { return { out: f() }; } catch (e) { return { err: e.message, code: e.code, line: e.line || 0 }; } };
  const out = { summary: [], parse: [], barcodes: [], csv: [], handle: [] };

  const qualOf = n => Array.from({ length: n }, () => String.fromCharCode(33 + int(0, 41))).join('');
  const read = (name, seq, extra) => '@' + name + (extra ? ' ' + extra : '') + '\n' + seq + '\n+\n' + qualOf(seq.length) + '\n';
  const fastq = (n, maxLen, al = 'ACGTN') => Array.from({ length: n }, (_, i) => read('r' + i, randSeq(int(0, maxLen), al), i % 3 === 0 ? 'desc ' + i : '')).join('');

  // ── summary ──
  const summ = (text, max) => out.summary.push(Object.assign({ text, max }, runE(() => F.summarise(text, max === undefined ? undefined : { maxRecords: max }))));
  summ('', undefined); summ('\n\n  \n', undefined); summ('﻿' + read('a', 'ACGT'), undefined); summ(read('a', 'ACGT').replace(/\n/g, '\r\n'), undefined); summ(read('a', 'ACGT').replace(/\n/g, '\r'), undefined);
  summ(read('a', ''), undefined); summ(read('a', 'NNNN') + read('b', 'ACGN') + read('c', 'acgt-.*'), undefined);
  summ(fastq(5, 30), 2); summ(fastq(5, 30), 5); summ(fastq(5, 30), 6); summ(fastq(5, 30), 0); summ(fastq(5, 30), 1);
  summ(fastq(4, 120).replace('@r1', '@r1\t'), undefined);
  // reads longer than 500 positions (pooled) and across the length bins
  summ(read('long', randSeq(700, 'ACGT')) + read('long2', randSeq(520, 'ACGTN')) + read('s', 'ACG'), undefined);
  for (const n of [0, 1, 9, 10, 19, 20, 49, 50, 99, 100, 199, 200, 499, 500, 501, 999, 1000, 1999, 2000, 5000, 10000, 100000]) summ(read('x', 'A'.repeat(n)), undefined);
  // malformed
  const good = read('r1', 'ACGTACGT');
  for (const bad of ['r1\nACGT\n+\nIIII\n', '@\nACGT\n+\nIIII\n', '@r1\nAC1T\n+\nIIII\n', '@r1\nACGT\n-\nIIII\n', '@r1\nACGT\n+r2\nIIII\n', '@r1\nACGT\n+r1\nIII\n', '@r1\nACGT\n+\nII\x7fI\n', '@r1\nACGT\n+\nII I\n', '@r1\nACGT\n+\n', '@r1\nACGT\n', '@r1\n', '@' + 'n'.repeat(60) + '\nAC1T\n+\nIIII\n',
    '@' + 'n'.repeat(60) + '\nACGT\n+\nIII\n', '@r1\nACGT\n+' + 'm'.repeat(60) + '\nIIII\n', '@r1 d\nACGT\n+r1 extra\nIIII\n', '@r1\nACGT\n+r1\tx\nIIII\n', '@r1\nACGT\n+ \nIIII\n', '@r1\nACGT\n\nIIII\n', '@r1\n\n+\n\n', '@r1\nÄCGT\n+\nIIII\n', '@r1\nACGT\n+\nIIIÄ\n'])
    summ(good + bad, undefined), summ(bad, undefined);
  { const long = '@r1\n' + 'A'.repeat(1000001) + '\n+\n' + 'I'.repeat(1000001) + '\n'; const o = runE(() => F.summarise(long)); out.summary.push({ text: '', big: true, max: undefined, err: o.err, code: o.code, line: o.line, out: o.out ? 'ok' : undefined }); }
  // a bad read after the limit is never reached
  summ(good + good.replace('r1', 'r2') + 'junk\n', 1); summ(good + 'junk\n', 1); summ(good + good + 'junk\n', 2);
  for (let i = 0; i < 90; i++) {
    let t = fastq(int(1, 8), i % 10 === 0 ? 700 : 60, i % 4 === 0 ? 'ACGTNacgtn-.*' : 'ACGTN');
    if (i % 3 === 0) { const a = t.split(''); for (let k = int(1, 3); k > 0; k--) { const at = int(0, a.length - 1), op = int(0, 2), ch = pick('@+ \n\r\tAIx!~'.split('')); if (op === 0) a[at] = ch; else if (op === 1) a.splice(at, 0, ch); else a.splice(at, 1); } t = a.join(''); }
    summ(t, i % 7 === 0 ? int(1, 5) : undefined);
  }

  // ── barcode lists ──
  const parse = text => out.parse.push(Object.assign({ text }, runE(() => F.parseBarcodes(text))));
  parse(''); parse('bc01,ACGTACGT\nbc02,TGCATGCA'); parse('bc01\tacgtacgt\r\nbc02 tgcatgca\rbc03,,ACGT'); parse('# note\n\n  bc01 , ACGT  \n'); parse('bc01'); parse('bc01,ACGT,extra'); parse('a,b\nc'); parse(' bc01,ACGT '); parse('bc01,ACGT\n\n\nbad line here');
  parse(',,,'); parse('bc01 ACGT\n#x\nbc02 TTTT'); parse('bc01,ACGT\r\n'); parse(' \t '); parse('bc,aCgT');

  // ── the report ──
  const rep = (text, barcodes, opts) => { const r = Object.assign({ text, barcodes, opts }, runE(() => F.barcodeReport(text, barcodes, opts))); out.barcodes.push(r); return r; };
  const bcs = (k, len) => { const seen = new Set(), list = []; while (list.length < k) { const s = randSeq(len, 'ACGT'); if (seen.has(s)) continue; seen.add(s); list.push({ name: 'bc' + (list.length + 1), seq: s }); } return list; };
  const B1 = [{ name: 'a', seq: 'ACGTACGT' }, { name: 'b', seq: 'TGCATGCA' }, { name: 'c', seq: 'ACGTACGA' }];
  rep('', B1, undefined); rep(read('r', 'ACGTACGTTTTT'), [], undefined); rep(read('r', 'ACGT'), [{ name: 'a', seq: 'ACG' }], undefined);
  for (const bad of [[{ name: 'a', seq: 'ACGTX' }], [{ name: '', seq: 'ACGT' }], [{ name: 'a', seq: 'acgt' }], [{ name: 'a', seq: 'ACGT' }, { name: 'b', seq: 'ACGTA' }], [{ name: 'a', seq: 'ACGT' }, { name: 'a', seq: 'TTTT' }], [{ name: 'a', seq: 'ACGT' }, { name: 'b', seq: 'ACGT' }], [{ name: 'a' }]]) rep(read('r', 'ACGTACGT'), bad, undefined);
  for (const mm of [-1, 4, 1.5, 0, 1, 2, 3]) rep(read('r', 'ACGTACGTAA'), B1, { maxMismatch: mm });
  rep(read('r', 'ACGTACGTAA'), B1, { maxMismatch: '1' }); rep(read('r', 'ACGTACGTAA'), B1, { maxMismatch: null });
  rep('junk', B1, undefined); rep('junk', B1, { maxMismatch: 9 }); rep('junk', [], undefined);
  for (let i = 0; i < 70; i++) {
    const len = int(4, 10), list = bcs(int(1, 6), len);
    let reads = '';
    const k = int(0, 25);
    for (let j = 0; j < k; j++) {
      const b = pick(list).seq.split(''); if (rnd() < 0.4) b[int(0, len - 1)] = pick('ACGTN'.split('')); if (rnd() < 0.15) b[int(0, len - 1)] = pick('ACGT'.split(''));
      const body = randSeq(int(0, 40), 'ACGTN'), end = i % 2 === 0;
      reads += read('r' + j, end ? body + b.join('') : b.join('') + body);
      if (rnd() < 0.06) reads += read('short' + j, randSeq(int(0, len - 1), 'ACGT'));
    }
    const o = {}; if (i % 2 === 0) o.where = 'end'; if (i % 3 === 0) o.maxMismatch = int(0, 3); if (i % 5 === 0) o.maxRecords = int(1, 10);
    rep(reads, list, i % 9 === 0 ? undefined : o);
  }
  rep(read('r', 'ACGTACGT') + read('s', 'ACGTACGT') + read('t', 'TGCATGCA'), [{ name: 'x', seq: 'ACGT' }, { name: 'y', seq: 'ACGA' }], { maxMismatch: 1 });  // ties
  rep(read('r', 'ACGTACGT') + 'junk\n', [{ name: 'x', seq: 'ACGT' }], { maxRecords: 1 }); rep('junk\n', [{ name: 'x', seq: 'ACGT' }], undefined);
  for (const r of out.barcodes) if (r.out) out.csv.push({ report: r.out, out: F.barcodeCsv(r.out) });
  // names that spreadsheets would run as formulas, quotes, numbers
  const weird = { total: 3, where: 'start', maxMismatch: 1, barcodeLength: 4, truncated: false, warnings: [], ambiguous: 1, unassigned: 0, notes: [], rows: [{ name: '=cmd', seq: 'ACGT', reads: 1, share: 0.333333333, bases: 4, meanLength: 4, meanQuality: 30.125 }, { name: '-12.5', seq: 'ACGT', reads: 1, share: 0.5, bases: 8, meanLength: 2.005, meanQuality: null }, { name: 'a"b', seq: 'ACGT', reads: 0, share: 0, bases: 0, meanLength: null, meanQuality: null }, { name: '@x', seq: 'ACGT', reads: 1, share: 0.1, bases: 1, meanLength: 1, meanQuality: 0 }, { name: '+7', seq: 'ACGT', reads: 1, share: 0.0000005, bases: 1, meanLength: 0.005, meanQuality: 2.5 }, { name: '-', seq: 'ACGT', reads: 1, share: 0.2500005, bases: 1, meanLength: 1.125, meanQuality: 1.5 }, { name: '-1.', seq: 'ACGT', reads: 1, share: 1, bases: 1, meanLength: 1, meanQuality: 1 }] };
  out.csv.push({ report: weird, out: F.barcodeCsv(weird) });
  const zero = Object.assign({}, weird, { total: 0, rows: [] }); out.csv.push({ report: zero, out: F.barcodeCsv(zero) });

  // ── the worker handler ──
  const handle = m => { let posted; F.handle(m, x => { posted = x; }); out.handle.push({ msg: m, out: posted }); };
  handle({ id: 1, type: 'summary', text: fastq(3, 20) }); handle({ id: 2, type: 'summary', text: fastq(3, 20), options: { maxRecords: 1 } }); handle({ id: 3, type: 'summary', text: 'junk' }); handle({ id: 4, type: 'summary' }); handle({ id: 5, type: 'summary', text: 12 });
  handle({ id: 6, type: 'barcodes', text: read('r', 'ACGTACGT'), barcodes: [{ name: 'a', seq: 'ACGT' }] }); handle({ id: 7, type: 'barcodes', text: read('r', 'ACGTACGT'), barcodes: [{ name: 'a', seq: 'ACGT' }], options: { where: 'end', maxMismatch: 0 } });
  handle({ id: 8, type: 'barcodes', text: 'x', barcodes: [] }); handle({ id: 9, type: 'barcodes', barcodes: [{ name: 'a', seq: 'ACGT' }] }); handle({ id: 10, type: 'barcodes', text: 'x', barcodes: [{ name: 'a', seq: 'ACGT' }], options: { maxMismatch: 7 } });
  handle({ id: 11, type: 'nope' }); handle({ type: 'summary', text: fastq(1, 10) }); handle({ id: 'x', type: 'barcodes', text: 'x', barcodes: [{ seq: 'ACGT' }] }); handle({ id: 12, type: 'barcodes', text: 'x', barcodes: [{ name: 'a', seq: 1234 }, { name: 'b', seq: 'ACGT' }] });
  handle({ id: 13 }); handle(null); handle({ id: 14, type: 'summary', text: fastq(2, 10), options: { maxRecords: 0 } }); handle({ id: 15, type: 'barcodes', text: fastq(2, 10), barcodes: [{ name: 'a', seq: 'ACGT' }], options: null });
  for (const k of Object.keys(out)) write('tests/fixtures/parity-align-fastq-' + k + '.json', out[k]);
};
