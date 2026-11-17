// FASTQ quality summary and per-barcode report (Wave 2 slice C, Q7 and Q10).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const F = require('../app/js/core/fastqreport.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' ' + a + ' vs ' + b);

// 'I' is Phred 40, '5' is 20, '!' is 0, '#' is 2 (Phred+33)
const SMALL = '@r1\nACGT\n+\nIIII\n@r2\nAC\n+\n!5\n@r3\nNNN\n+\n###\n';

test('Q7.1 summary of three reads, by hand', () => {
  const s = F.summarise(SMALL);
  assert.strictEqual(s.reads, 3); assert.strictEqual(s.bases, 9); assert.strictEqual(s.minLength, 2); assert.strictEqual(s.maxLength, 4); near(s.meanLength, 3, 1e-12);
  // quality sum 160 + 20 + 6 = 186 over 9 bases; Q20 or more: four 'I' and the '5' = 5 bases; Q30 or more: 4
  near(s.meanQuality, 186 / 9, 1e-12); near(s.shareQ20, 5 / 9, 1e-12); near(s.shareQ30, 4 / 9, 1e-12);
  // GC among A, C, G and T only: ACGT has 2 of 4, AC has 1 of 2, N is left out -> 3 of 6
  near(s.gc, 0.5, 1e-12); assert.strictEqual(s.allNReads, 1);
  // by position: (40 + 0 + 2)/3, (40 + 20 + 2)/3, (40 + 2)/2, 40
  assert.deepStrictEqual(s.perPosition.map(v => Number(v.toFixed(6))), [14, 20.666667, 21, 40]);
  assert.deepStrictEqual(s.lengthBins.filter(b => b.count), [{ label: '1 to 9', count: 3 }]); assert.strictEqual(s.lengthBins[0].label, '1 to 9'); assert.strictEqual(s.truncated, false); assert.match(s.notes[0], /Phred\+33/);
});
test('Q7.1 length bins add up to the number of reads; positions past the limit are pooled and said', () => {
  const long = '@a\n' + 'A'.repeat(600) + '\n+\n' + 'I'.repeat(600) + '\n@b\n' + 'C'.repeat(15) + '\n+\n' + '5'.repeat(15) + '\n';
  const s = F.summarise(long);
  assert.strictEqual(s.lengthBins.reduce((t, b) => t + b.count, 0), s.reads); assert.deepStrictEqual(s.lengthBins.filter(b => b.count).map(b => b.label), ['10 to 19', '500 to 999']);
  assert.strictEqual(s.perPosition.length, 500); assert.strictEqual(s.positionsPooledAfter, 500); near(s.meanQualityPooled, 40, 1e-12); assert.ok(s.notes.some(n => /pooled/.test(n)));
  near(s.perPosition[0], 30, 1e-12); near(s.perPosition[20], 40, 1e-12);
});
test('Q7.1 memory does not grow with the number of reads: the result is the same size for 1,000 and 100,000 reads', () => {
  const make = n => { const parts = []; for (let i = 0; i < n; i++) parts.push('@r' + i + '\nACGTACGTAC\n+\nIIIIIIIIII\n'); return parts.join(''); };
  const a = F.summarise(make(1000)), b = F.summarise(make(100000));
  assert.strictEqual(b.reads, 100000); assert.strictEqual(a.lengthBins.length, b.lengthBins.length); assert.strictEqual(a.perPosition.length, b.perPosition.length);
  const src = fs.readFileSync(path.join(__dirname, '../app/js/core/fastqreport.js'), 'utf8');
  assert.ok(!/records\.push|reads\.push/.test(src), 'no list of reads is built');
  assert.strictEqual(F.summarise(make(10), { maxRecords: 4 }).reads, 4); assert.strictEqual(F.summarise(make(10), { maxRecords: 4 }).truncated, true);
});
test('Q7.1 a malformed file throws the reader error with its line; an empty file summarises to zero reads', () => {
  assert.throws(() => F.summarise('@r1\nACGT\n+\nII\n'), e => e.code === 'FASTQ_LENGTH' && e.line === 4);
  assert.throws(() => F.summarise('>not fastq\n'), e => e.code === 'FASTQ_HEADER');
  const z = F.summarise(''); assert.strictEqual(z.reads, 0); assert.strictEqual(z.meanQuality, null); assert.deepStrictEqual(z.perPosition, []);
});
test('Q7.2 the worker handler returns the same object as the module and reports errors with their code', () => {
  const got = []; F.handle({ id: 7, type: 'summary', text: SMALL }, m => got.push(m));
  assert.deepStrictEqual(got[0], { id: 7, result: F.summarise(SMALL) });
  F.handle({ id: 8, type: 'summary', text: '@r\nAC\n+\nI\n' }, m => got.push(m)); assert.strictEqual(got[1].id, 8); assert.strictEqual(got[1].code, 'FASTQ_LENGTH'); assert.strictEqual(got[1].line, 4);
  F.handle({ id: 9, type: 'nope' }, m => got.push(m)); assert.strictEqual(got[2].code, 'BAD_REQUEST');
  F.handle({ id: 10, type: 'barcodes', text: SMALL, barcodes: [] }, m => got.push(m)); assert.strictEqual(got[3].code, 'NO_BARCODES');
  const w = fs.readFileSync(path.join(__dirname, '../app/js/workers/fastq-worker.js'), 'utf8'); assert.ok(w.includes('fastqreport.js') && w.includes('handle('));
});

const rd = (name, seq) => '@' + name + '\n' + seq + '\n+\n' + 'I'.repeat(seq.length) + '\n';
test('Q10.1 barcodes at the start: exact, one mismatch, unassigned, too short', () => {
  const bcs = [{ name: 'bc1', seq: 'ACGTAC' }, { name: 'bc2', seq: 'TTGGCC' }];
  const text = rd('a', 'ACGTAC' + 'GGGGGGGGGG') + rd('b', 'ACGTAA' + 'GGGG') + rd('c', 'TTGGCC' + 'AAAAAAAA') + rd('d', 'GGGGGG' + 'AAAA') + rd('e', 'AC');
  const r = F.barcodeReport(text, bcs);       // one mismatch allowed
  assert.deepStrictEqual(r.rows.map(x => x.reads), [2, 1]); assert.strictEqual(r.unassigned, 2); assert.strictEqual(r.ambiguous, 0); assert.strictEqual(r.total, 5);
  assert.strictEqual(r.rows[0].reads + r.rows[1].reads + r.ambiguous + r.unassigned, r.total);
  near(r.rows[0].meanLength, 13, 1e-12); near(r.rows[0].meanQuality, 40, 1e-12); near(r.rows[0].share, 0.4, 1e-12);
  const strict = F.barcodeReport(text, bcs, { maxMismatch: 0 }); assert.deepStrictEqual(strict.rows.map(x => x.reads), [1, 1]); assert.strictEqual(strict.unassigned, 3);
});
test('Q10.1 barcodes at the end; a tie within the allowance is ambiguous; close barcodes are warned about', () => {
  const end = F.barcodeReport(rd('a', 'GGGGGGGG' + 'ACGTAC'), [{ name: 'bc1', seq: 'ACGTAC' }, { name: 'bc2', seq: 'TTGGCC' }], { where: 'end' }); assert.strictEqual(end.rows[0].reads, 1);
  const close = F.barcodeReport(rd('a', 'AAACGG') + rd('b', 'AAAAGG') , [{ name: 'x', seq: 'AAAA' }, { name: 'y', seq: 'AAAT' }]);
  // read a starts AAAC: one mismatch from both AAAA and AAAT -> tied -> ambiguous; read b starts AAAA: exact for x (the closer one wins)
  assert.strictEqual(close.ambiguous, 1); assert.strictEqual(close.rows[0].reads, 1); assert.strictEqual(close.rows[1].reads, 0); assert.ok(close.warnings.some(w => /x and y differ in only 1 base/.test(w)));
});
test('Q10.1 bad barcode lists are refused with a code', () => {
  const t = rd('a', 'ACGTACGT');
  for (const [list, code] of [[[], 'NO_BARCODES'], [[{ name: 'a', seq: 'ACG' }], 'BARCODE_TOO_SHORT'], [[{ name: 'a', seq: 'ACGN' }], 'BAD_BARCODE'], [[{ name: 'a', seq: 'ACGT' }, { name: 'b', seq: 'ACGTA' }], 'BARCODE_LENGTH'],
    [[{ name: 'a', seq: 'ACGT' }, { name: 'a', seq: 'TTTT' }], 'DUPLICATE_BARCODE'], [[{ name: 'a', seq: 'ACGT' }, { name: 'b', seq: 'ACGT' }], 'DUPLICATE_BARCODE']]) assert.throws(() => F.barcodeReport(t, list), e => e.code === code, code);
  assert.throws(() => F.barcodeReport(t, [{ name: 'a', seq: 'ACGT' }], { maxMismatch: 9 }), e => e.code === 'BAD_MISMATCH');
});
test('Q10.2 barcodes are typed one per line and the report is a CSV with quoted fields', () => {
  assert.deepStrictEqual(F.parseBarcodes('# barcodes\nbc01,acgtacgt\nbc02\tTTGGCCAA\nbc03 GGCCAATT\n'), [{ name: 'bc01', seq: 'ACGTACGT' }, { name: 'bc02', seq: 'TTGGCCAA' }, { name: 'bc03', seq: 'GGCCAATT' }]);
  assert.throws(() => F.parseBarcodes('onlyone'), e => e.code === 'BAD_BARCODE_LINE' && /Line 1/.test(e.message));
  const r = F.barcodeReport(rd('a', 'ACGTACGTTT') + rd('b', 'CCCCCCCCCC'), [{ name: '=bc,1', seq: 'ACGTACGT' }]), csv = F.barcodeCsv(r).trim().split('\n');
  assert.strictEqual(csv.length, 4); assert.ok(csv[0].startsWith('"barcode","sequence","reads"')); assert.ok(csv[1].startsWith('"\'=bc,1","ACGTACGT","1"')); assert.ok(csv[3].startsWith('"unassigned"'));
});
