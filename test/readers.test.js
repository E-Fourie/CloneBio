// Wave 2 slice A, S5: GTF, BED, VCF 4.x and FASTQ readers. Each example is small enough to check by hand.
const test = require('node:test');
const assert = require('node:assert');
const R = require('../app/js/core/readers.js');

const throwsCode = (fn, code, line) => assert.throws(fn, e => { assert.ok(e instanceof R.ReadError, 'a ReadError, got ' + e); assert.strictEqual(e.code, code); if (line) assert.strictEqual(e.line, line); return true; });
const tab = (...c) => c.join('\t');

// ── GTF ──
test('GTF: a nine-column line is read with 1-based inclusive positions and quoted attributes', () => {
  const g = tab('chr1', 'src', 'exon', '11', '20', '.', '-', '.', 'gene_id "G1"; transcript_id "T1"; tag "a;b"; tag "c";');
  const r = R.parseGtf('#comment\n' + g + '\n');
  assert.strictEqual(r.records.length, 1);
  const x = r.records[0];
  assert.deepStrictEqual([x.seqid, x.type, x.start, x.end, x.strand, x.score, x.phase], ['chr1', 'exon', 11, 20, '-', null, null]);
  assert.deepStrictEqual(x.attributes, { gene_id: ['G1'], transcript_id: ['T1'], tag: ['a;b', 'c'] });
});

test('GTF: exon lines of one transcript become one joined feature in reading order, with 0-based half-open parts', () => {
  const lines = [
    tab('s', 'x', 'exon', '1', '5', '.', '-', '.', 'gene_id "G"; transcript_id "T";'),
    tab('s', 'x', 'exon', '11', '16', '.', '-', '.', 'gene_id "G"; transcript_id "T";'),
    tab('s', 'x', 'gene', '1', '16', '.', '-', '.', 'gene_id "G";')
  ].join('\n');
  const { features } = R.gtfToFeatures(R.parseGtf(lines).records, 's', 16);
  const ex = features.find(f => f.type === 'exon');
  assert.strictEqual(ex.strand, -1);
  // minus strand: the exon further along the record comes first. 1..5 is from 0 to 5; 11..16 is from 10 to 16.
  assert.deepStrictEqual(ex.locations.map(l => [l.from, l.to]), [[10, 16], [0, 5]]);
  assert.ok(features.some(f => f.type === 'gene' && f.locations[0].from === 0 && f.locations[0].to === 16));
  assert.strictEqual(R.gtfToFeatures(R.parseGtf(lines).records, 's', 10).skipped.length, 2, 'features past the end of the sequence are skipped, not clipped');
});

test('GTF: bad lines are refused with the line number', () => {
  const ok = tab('s', 'x', 'exon', '1', '5', '.', '+', '.', 'a "b";');
  throwsCode(() => R.parseGtf(ok + '\n' + tab('s', 'x', 'exon', '5', '1', '.', '+', '.', '')), 'GTF_POSITION', 2);
  throwsCode(() => R.parseGtf(tab('s', 'x', 'exon', '0', '1', '.', '+', '.', '')), 'GTF_POSITION', 1);
  throwsCode(() => R.parseGtf(tab('s', 'x', 'exon', '1', '2', '.', '?', '.', '')), 'GTF_STRAND', 1);
  throwsCode(() => R.parseGtf(tab('s', 'x', 'CDS', '1', '3', '.', '+', '.', '')), 'GTF_FRAME', 1);
  throwsCode(() => R.parseGtf('a\tb\tc'), 'GTF_COLUMNS', 1);
  throwsCode(() => R.parseGtf(tab('s', 'x', 'exon', '1', '2', '.', '+', '.', 'a "unclosed;')), 'GTF_ATTRIBUTE', 1);
  throwsCode(() => R.parseGtf(tab('s', 'x', 'exon', '1', '99999999999999999', '.', '+', '.', '')), 'GTF_POSITION', 1);
});

// ── BED ──
test('BED3 and BED6: 0-based half-open positions are kept as written', () => {
  const r = R.parseBed('track name=x\nchr1\t10\t20\tfoo\t500\t-\n');
  assert.deepStrictEqual(r.header, ['track name=x']);
  assert.deepStrictEqual([r.records[0].start, r.records[0].end, r.records[0].name, r.records[0].score, r.records[0].strand], [10, 20, 'foo', 500, '-']);
  assert.strictEqual(R.parseBed('chr1\t0\t5\n').records[0].columns, 3);
  assert.strictEqual(R.parseBed('chr1 0 5 n').records[0].name, 'n', 'space-separated lines are accepted');
});

test('BED12: blocks are checked (start at 0, ordered, end at the end) and become a joined feature', () => {
  // feature 100..130: blocks of 10 at 0 and of 5 at 25 -> 100..110 and 125..130
  const line = tab('c', '100', '130', 'g', '0', '+', '100', '130', '255,0,16', '2', '10,5,', '0,25,');
  const r = R.parseBed(line).records[0];
  assert.deepStrictEqual(r.blocks, [{ from: 100, to: 110 }, { from: 125, to: 130 }]);
  assert.deepStrictEqual(r.rgb, [255, 0, 16]);
  const f = R.bedToFeatures([r], 'c', 200).features[0];
  assert.deepStrictEqual(f.locations.map(l => [l.from, l.to]), [[100, 110], [125, 130]]);
  assert.strictEqual(f.color, '#ff0010');
  const minus = R.bedToFeatures(R.parseBed(line.replace('\t+\t', '\t-\t')).records, 'c', 200).features[0];
  assert.deepStrictEqual(minus.locations.map(l => [l.from, l.to]), [[125, 130], [100, 110]]);
});

test('BED: bad lines are refused', () => {
  throwsCode(() => R.parseBed('c\t5\t1'), 'BED_POSITION', 1);
  throwsCode(() => R.parseBed('c\t1'), 'BED_COLUMNS', 1);
  throwsCode(() => R.parseBed(tab('c', '1', '5', 'n', '0', '+', '0', '9')), 'BED_THICK', 1);
  throwsCode(() => R.parseBed('c\t0\t5\tn\t2000'), 'BED_SCORE', 1);
  throwsCode(() => R.parseBed('c\t0\t5\n' + 'c\t0\t5\tn'), 'BED_COLUMNS', 2);
  throwsCode(() => R.parseBed(tab('c', '0', '10', 'n', '0', '+', '0', '10', '0', '2', '5,5', '1,5')), 'BED_BLOCKS', 1);
  throwsCode(() => R.parseBed(tab('c', '0', '10', 'n', '0', '+', '0', '10', '0', '2', '5,4', '0,5')), 'BED_BLOCKS', 1);
  throwsCode(() => R.parseBed(tab('c', '0', '10', 'n', '0', '+', '0', '20', '0', '1', '10', '0')), 'BED_THICK', 1);
});

// ── VCF ──
const VCF = ['##fileformat=VCFv4.3', '##INFO=<ID=DP,Number=1,Type=Integer,Description="Depth">', tab('#CHROM', 'POS', 'ID', 'REF', 'ALT', 'QUAL', 'FILTER', 'INFO', 'FORMAT', 'S1'),
  tab('chr1', '100', 'rs1;rs2', 'A', 'G,<DEL>', '29.5', 'PASS', 'DP=14;DB;NOTE=a%3Bb', 'GT:DP', '0/1:14'),
  tab('chr1', '200', '.', 'AT', 'A', '.', '.', '.', 'GT', '1/1')].join('\n');

test('VCF 4.3: header, alleles, INFO with percent-decoding, and sample calls are read', () => {
  const v = R.parseVcf(VCF);
  assert.strictEqual(v.version, '4.3'); assert.deepStrictEqual(v.samples, ['S1']); assert.strictEqual(v.records.length, 2);
  const a = v.records[0];
  assert.deepStrictEqual([a.pos, a.id, a.ref, a.qual, a.filter], [100, ['rs1', 'rs2'], 'A', 29.5, ['PASS']]);
  assert.deepStrictEqual(a.alt.map(x => x.kind), ['sequence', 'symbolic']);
  assert.deepStrictEqual(a.info, { DP: '14', DB: true, NOTE: 'a;b' });
  assert.deepStrictEqual(a.calls, [['0/1', '14']]);
  const b = v.records[1];
  assert.deepStrictEqual([b.id, b.qual, b.filter, b.info], [[], null, null, {}]);
});

test('VCF: a sites-only file (8 columns) is accepted; version and header problems are refused', () => {
  const sites = ['##fileformat=VCFv4.2', tab('#CHROM', 'POS', 'ID', 'REF', 'ALT', 'QUAL', 'FILTER', 'INFO'), tab('c', '1', '.', 'A', 'T', '.', '.', '.')].join('\n');
  assert.strictEqual(R.parseVcf(sites).records.length, 1);
  throwsCode(() => R.parseVcf(''), 'VCF_VERSION');
  throwsCode(() => R.parseVcf('#CHROM\tPOS'), 'VCF_VERSION', 1);
  throwsCode(() => R.parseVcf('##fileformat=VCFv5.0'), 'VCF_VERSION', 1);
  throwsCode(() => R.parseVcf('##fileformat=VCFv4.3\n' + tab('c', '1', '.', 'A', 'T', '.', '.', '.')), 'VCF_HEADER', 2);
  throwsCode(() => R.parseVcf(VCF.replace('\t100\t', '\tx\t')), 'VCF_POS', 4);
  throwsCode(() => R.parseVcf(VCF.replace('\tA\tG,<DEL>', '\tA\tG,Q!')), 'VCF_ALT', 4);
  throwsCode(() => R.parseVcf(VCF.replace('\tAT\tA\t', '\tAX\tA\t')), 'VCF_REF', 5);
  throwsCode(() => R.parseVcf(VCF.replace('GT\t1/1', '')), 'VCF_COLUMNS', 5);
});

// ── FASTQ ──
const FQ = '@r1 lane=1\nACGTN\n+\nIIII#\n@r2\nGGCC\n+r2\n!!II\n';
test('FASTQ: reads, quality strings and the separator are checked; summary arithmetic by hand', () => {
  const { records } = R.parseFastq(FQ);
  assert.deepStrictEqual(records.map(r => [r.name, r.description, r.seq, r.qual]), [['r1', 'lane=1', 'ACGTN', 'IIII#'], ['r2', '', 'GGCC', '!!II']]);
  // I is 73 -> Q40, # is 35 -> Q2, ! is 33 -> Q0. Qualities: 40*4 + 2 + 0 + 0 + 40 + 40 = 242 over 9 bases. G and C: 1 of r1 (C and G: ACGTN has C,G = 2) + 4 of r2 = 6.
  const s = R.fastqSummary(FQ);
  assert.deepStrictEqual([s.reads, s.bases, s.minLength, s.maxLength], [2, 9, 4, 5]);
  assert.ok(Math.abs(s.meanQuality - 242 / 9) < 1e-12);
  assert.ok(Math.abs(s.gc - 6 / 9) < 1e-12);
});

test('FASTQ: truncated, mismatched and malformed reads are refused', () => {
  throwsCode(() => R.parseFastq('@r\nACGT\n+\nIII\n'), 'FASTQ_LENGTH', 4);
  throwsCode(() => R.parseFastq('@r\nACGT\n+\n'), 'FASTQ_TRUNCATED', 1);
  throwsCode(() => R.parseFastq('r\nACGT\n+\nIIII\n'), 'FASTQ_HEADER', 1);
  throwsCode(() => R.parseFastq('@r\nAC1T\n+\nIIII\n'), 'FASTQ_SEQUENCE', 2);
  throwsCode(() => R.parseFastq('@r\nACGT\nIIII\nIIII\n'), 'FASTQ_SEPARATOR', 3);
  throwsCode(() => R.parseFastq('@r\nACGT\n+other\nIIII\n'), 'FASTQ_SEPARATOR', 3);
  throwsCode(() => R.parseFastq('@r\nACGT\n+\nII\u0080I\n'), 'FASTQ_QUALITY', 4);
  assert.deepStrictEqual(R.parseFastq('').records, []);
});

test('bounded memory: the reader streams, caps records and refuses a huge line', () => {
  const big = FQ.repeat(1000);
  const it = R.fastqRecords(big);
  assert.strictEqual(it.next().value.name, 'r1');                    // a generator: nothing past the first read has been parsed
  const p = R.parseFastq(big, { maxRecords: 5 });
  assert.strictEqual(p.records.length, 5); assert.strictEqual(p.truncated, true);
  assert.strictEqual(R.parseFastq(FQ, { maxRecords: 2 }).truncated, false, 'exactly at the limit is not truncated');
  assert.strictEqual(R.fastqSummary(big).reads, 2000);
  assert.strictEqual(R.parseBed('c\t0\t1\n'.repeat(10), { maxRecords: 3 }).truncated, true);
  throwsCode(() => R.parseGtf('x'.repeat(5000), { maxLineLength: 1000 }), 'LINE_TOO_LONG', 1);
  throwsCode(() => R.parseBed('c\t0\t1\t' + 'n'.repeat(5000), { maxLineLength: 1000 }), 'LINE_TOO_LONG', 1);
});

test('line endings: CRLF, lone CR and a byte order mark are all accepted; binary input is refused; bytes are decoded', () => {
  assert.strictEqual(R.parseFastq(FQ.replace(/\n/g, '\r\n')).records.length, 2);
  assert.strictEqual(R.parseFastq(FQ.replace(/\n/g, '\r')).records.length, 2);
  assert.strictEqual(R.parseFastq('﻿' + FQ).records.length, 2);
  assert.strictEqual(R.parseFastq(new TextEncoder().encode(FQ)).records.length, 2);
  throwsCode(() => R.parseBed('c\t0\t1\u0000'), 'BINARY', 1);
  throwsCode(() => R.parseBed(42), 'NOT_TEXT');
});

test('VCF records become variation features: POS is 1-based, the span is the length of REF, symbolic alleles and records past the end are skipped', () => {
  const v = R.parseVcf(VCF);                            // records at 100 (A to G and <DEL>) and 200 (AT to A)
  const r = R.vcfToFeatures(v.records, 'chr1', 1000);
  assert.deepStrictEqual(r.features.map(f => [f.type, f.name, f.locations[0].from, f.locations[0].to, f.qualifiers.note[0]]), [['variation', 'rs1', 99, 100, 'A to G'], ['variation', 'AT>A', 199, 201, 'AT to A']]);
  assert.strictEqual(r.skipped.length, 1);                // the <DEL> allele
  assert.strictEqual(R.vcfToFeatures(v.records, 'chr1', 150).skipped.length, 2, 'the record at 200 lies past a sequence of 150');
  assert.strictEqual(R.vcfToFeatures(v.records, 'other', 1000).features.length, 0);
});
