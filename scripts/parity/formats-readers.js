// Parity fixtures for readers (GTF, BED, VCF, FASTQ and the feature converters), fileheader and abif (group "formats", fork B).
// Writes crates/clonebio-core/tests/fixtures/parity-formats-readers-*.json. The Rust test (tests/parity_formats_readers.rs) must match every result,
// including the error code, line and message of every refusal.
'use strict';
const fs = require('node:fs');
const path = require('node:path');

module.exports = ({ write, makeRng, core, root }) => {
  const R = require(path.join(core, 'readers.js'));
  const FH = require(path.join(core, 'fileheader.js'));
  const AB = require(path.join(core, 'abif.js'));
  const { rnd, int, pick } = makeRng(0xfb21);
  const err = e => ({ code: e.code === undefined ? null : e.code, message: e.message, line: e.line === undefined ? null : e.line });
  const run = f => { try { return { ok: f() }; } catch (e) { return { err: err(e) }; } };
  const tab = (...c) => c.join('\t');
  const eol = () => pick(['\n', '\n', '\n', '\r\n', '\r']);
  const joinLines = lines => { const e = eol(); return lines.join(e) + (rnd() < 0.7 ? e : ''); };
  const chance = p => rnd() < p;

  // ── GTF ──
  const gtfAttrPool = ['gene_id "G1"; transcript_id "T1";', 'gene_id "G1"; transcript_id "T1"; gene_name "Foo";', 'transcript_id "T2"; exon_number "1";', 'a "b\\"c";', 'a b; c d', 'k;', 'x "unclosed',
    'k "v"; k "w"', '', ' ; ;', 'tag "a;b"; tag "c";', 'é "ü"; w "日本"', 'k  v  ; z', '"q"', 'gene_id "G9"', 'transcript_id ""; gene_id "X"', 'a "b" c "d"', 'q "\\\\"; r "s"', 'k "v\\', 'gene_name "N1"; gene_id "G2"; transcript_id "T3";',
    '1 "x"; 0 "y"; b "z"', 'k\t"v"'];
  const gtfLine = () => tab(pick(['chr1', 's', 'ctg_2', 'chr1', 's', 'a b', 'x:y', 'é', 'a'.repeat(201), '']),
    pick(['x', '.', 'src', 'ens']), pick(['exon', 'CDS', 'gene', 'transcript', 'start_codon', 'exon']),
    pick(['1', '5', '11', '10', '0', 'abc', '99999999999999999', '1.5', ' 3', '100']), pick(['20', '16', '5', '10', '200', '', '3', '15']),
    pick(['.', '.', '1', '-2.5', '1e3', '.5', '5.', 'x', '1e', '+3', '', '1e999', '-.5e-2', '00.5']), pick(['+', '-', '.', '+', '-', '?']),
    pick(['.', '0', '1', '2', '0', '3', '.']), pick(gtfAttrPool));
  const gtfValid = () => { const s = int(1, 200), e = s + int(0, 60); return tab(pick(['s', 'chr1']), pick(['x', 'src']), pick(['exon', 'CDS', 'gene', 'transcript']), s, e, pick(['.', '5', '1.5e2']), pick(['+', '-', '.']), pick(['0', '1', '2']), pick(gtfAttrPool.slice(0, 5).concat(['gene_name "A";', 'transcript_id "T1"; gene_id "G";']))); };
  const gtfText = (valid) => {
    const lines = [];
    for (let i = int(0, 7); i > 0; i--) { const k = rnd(); lines.push(k < 0.1 ? '#comment' : k < 0.2 ? '' : k < 0.25 ? '   ' : valid ? gtfValid() : (chance(0.6) ? gtfLine() : tab(...Array.from({ length: int(1, 11) }, () => pick(['a', '1', '.', '+'])))) ); }
    let t = joinLines(lines);
    if (chance(0.1)) t = '﻿' + t;
    return t;
  };
  const optsPool = () => pick([undefined, undefined, undefined, { maxRecords: 2 }, { maxRecords: 0 }, { maxRecords: 1 }, { maxLineLength: 40 }, { maxLineLength: 100 }, { maxColumns: 8 }, { maxColumns: 3 }, { maxRecords: 3, maxLineLength: 80 }]);
  const gtfCases = [];
  const addGtf = (text, opts) => gtfCases.push({ text, opts: opts || null, expected: run(() => R.parseGtf(text, opts)) });
  const GTF_FIXED = [
    '', '#only comment\n', '\n\n  \n', tab('chr1', 'src', 'exon', '11', '20', '.', '-', '.', 'gene_id "G1"; transcript_id "T1"; tag "a;b"; tag "c";') + '\n',
    tab('s', 'x', 'CDS', '1', '3', '.', '+', '.', ''), tab('s', 'x', 'CDS', '1', '3', '.', '+', '0'), tab('s', 'x', 'exon', '5', '1', '.', '+', '.', ''), tab('s', 'x', 'exon', '0', '1', '.', '+', '.', ''),
    tab('s', 'x', 'exon', '1', '2', '.', '?', '.', ''), 'a\tb\tc', tab('s', 'x', 'exon', '1', '99999999999999999', '.', '+', '.', ''), tab('s', 'x', 'exon', '1', '2', '.', '+', '.', 'a "unclosed;'),
    tab('s', 'x', 'exon', '1', '2', '.', '+', '.', 'a "b";') + '\n' + tab('s', 'x', 'exon', '5', '1', '.', '+', '.', ''), 'x'.repeat(5000), tab('s', 'x', 'exon', '1', '2', '.', '+', '.', 'x\u0000'), tab('s\u0000', 'x', 'exon', '1', '2', '.', '+', '.', 'a "b"'),
    tab('s', 'x', 'exon', '1', '2', '.', '+', '.', Array.from({ length: 201 }, (_, i) => 'k' + i + ' "v"').join('; ')),
    tab('s', 'x', 'exon', '1', '2', '.', '+', '.', Array.from({ length: 200 }, (_, i) => 'k' + i + ' "v"').join('; ') + '; k5 "again"'),
    tab('s', 'x', 'exon', '1', '2', '.', '+', '.', 'a "b"') + '\r\n' + tab('s', 'x', 'gene', '3', '4', '3', '-', '.', 'a b') + '\r', '﻿' + tab('s', 'x', 'exon', '1', '2', '.', '+', '.', 'a "b"'),
    tab('s', 'x', 'exon', '1', '2', '.', '+', '.', 'a "b"') + '\n' + tab('é', 'x', 'exon', '1', '2', '.', '+', '.', 'a "b"')
  ];
  for (const t of GTF_FIXED) addGtf(t);
  addGtf('x'.repeat(1500), { maxLineLength: 1000 });
  addGtf('é'.repeat(600) + '\n', { maxLineLength: 1000 });      // 600 characters but 1200 bytes: the limit counts characters
  addGtf('é'.repeat(1001) + '\n', { maxLineLength: 1000 });
  addGtf('😀'.repeat(600) + '\n', { maxLineLength: 1000 });      // astral characters count as two
  for (let i = 0; i < 260; i++) addGtf(gtfText(chance(0.5)), optsPool());
  write('tests/fixtures/parity-formats-readers-gtf.json', gtfCases);

  const attrCases = [];
  for (const s of gtfAttrPool.concat(['', ';', ' ', 'a', 'a;', 'a "b', 'a "b";;c', '"x" y', 'é', 'k "\\', 'k "v"junk', 'a  "b"  ;  c  d ;', '\tk\t"v"\t', 'k v\\;w'])) attrCases.push({ s, n: int(1, 9), expected: run(() => R.gtfAttributes(s, 7)) });
  write('tests/fixtures/parity-formats-readers-gtfattrs.json', attrCases);

  // ── BED ──
  const bedLine = () => {
    const n = pick([3, 3, 4, 5, 6, 6, 7, 8, 9, 9, 12, 12, 2, 10, 11, 13]);
    const s = int(0, 50), e = s + int(0, 60);
    const f = [pick(['c', 'chr1', 'chr:2', 'a b', '', 'é']), pick([s, s, s, 'x', '-1', '1.5', '']), pick([e, e, e, 'y', s - 1])];
    const rest = [pick(['n1', 'n2', '', 'feat']), pick(['0', '500', '1000', '1001', 'x', '-1', '']), pick(['+', '-', '.', '?']), pick([s, s + 1, 'x', e + 1, s - 1]), pick([e, e - 1, 'y', e + 5]), pick(['0', '.', '255,0,16', '1,2', '256,0,0', '1,2,3,4', 'a,b,c']), pick(['2', '1', '0', '100001', 'x']), pick(['5,5,', '10,5', '1', '5,5', 'x,y']), pick(['0,25,', '0,5', '0', '1,5', '0,5,'])];
    return f.concat(rest).slice(0, n);
  };
  const bed12 = () => { const s = int(0, 100), k = int(1, 4); let at = 0; const sizes = [], starts = []; for (let i = 0; i < k; i++) { const z = int(1, 9); starts.push(at); sizes.push(z); at += z + int(0, 6); } at = starts[k - 1] + sizes[k - 1]; return ['c', s, s + at, 'g', pick(['0', '900']), pick(['+', '-', '.']), s, s + at, pick(['0', '255,0,16', '.']), k, sizes.join(',') + pick(['', ',']), starts.join(',') + pick(['', ','])]; };
  const bedText = valid => {
    const lines = [];
    for (let i = int(0, 6); i > 0; i--) {
      const k = rnd();
      if (k < 0.07) lines.push('#header'); else if (k < 0.12) lines.push('track name=x'); else if (k < 0.15) lines.push('browser position chr1:1-10'); else if (k < 0.2) lines.push('');
      else { const f = valid ? (chance(0.4) ? bed12() : bedLine().slice(0, 3 + int(0, 6))) : (chance(0.4) ? bed12() : bedLine()); lines.push(f.join(chance(0.8) ? '\t' : pick([' ', '  ']))); }
    }
    return (chance(0.08) ? '﻿' : '') + joinLines(lines);
  };
  const bedCases = [];
  const addBed = (text, opts) => bedCases.push({ text, opts: opts || null, expected: run(() => R.parseBed(text, opts)) });
  const bt = (...c) => c.join('\t');
  for (const t of ['', 'chr1\t0\t5\n', 'chr1 0 5 n', 'track name=x\nchr1\t10\t20\tfoo\t500\t-\n', bt('c', '100', '130', 'g', '0', '+', '100', '130', '255,0,16', '2', '10,5,', '0,25,'), bt('c', '100', '130', 'g', '0', '-', '100', '130', '255,0,16', '2', '10,5,', '0,25,'),
    'c\t5\t1', 'c\t1', bt('c', '1', '5', 'n', '0', '+', '0', '9'), 'c\t0\t5\tn\t2000', 'c\t0\t5\n' + 'c\t0\t5\tn', bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '2', '5,5', '1,5'), bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '2', '5,4', '0,5'),
    bt('c', '0', '10', 'n', '0', '+', '0', '20', '0', '1', '10', '0'), 'c\t0\t1\u0000', '  c   0   5   n  ', 'c\t0\t5\t\t\t', 'c 0 5 n 5 + 0 5 1,2', bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '1', '10', '0'), bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '1', '10,', '0,'),
    bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '1', '10', '0,'), bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '2', '', ''), bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '1', '0', '0'), bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '2', '5,5', '5,0'),
    bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '2', '5,5', '0,4'), bt('c', '0', '10', 'n', '0', '+', '0', '10', '0', '2', '5,3', '0,5'), '#h\n#h2\ntrack x\nbrowser y\nc\t0\t1\n', '﻿' + 'c\t0\t1', 'c\t0\t1\r\nc\t1\t2\rc\t2\t3\n',
    'c x\t0\t1', 'c\t0\t1\t n ', ' c 0 1', 'c\t0\t1\n'.repeat(10) + 'c\t0\t1\t' + 'x'.repeat(10), Array.from({ length: 1010 }, (_, i) => '#' + i).join('\n') + '\nc\t0\t1\n'])
    addBed(t);
  addBed('c\t0\t1\n'.repeat(10), { maxRecords: 3 });
  addBed('c\t0\t1\t' + 'n'.repeat(5000), { maxLineLength: 1000 });
  addBed('c\t0\t1\n'.repeat(3), { maxRecords: 3 });
  addBed(bt(...Array.from({ length: 13 }, () => 'a')), { maxColumns: 5 });
  for (let i = 0; i < 300; i++) addBed(bedText(chance(0.5)), optsPool());
  write('tests/fixtures/parity-formats-readers-bed.json', bedCases);

  // ── VCF ──
  const HDR = tab('#CHROM', 'POS', 'ID', 'REF', 'ALT', 'QUAL', 'FILTER', 'INFO', 'FORMAT', 'S1');
  const HDR8 = tab('#CHROM', 'POS', 'ID', 'REF', 'ALT', 'QUAL', 'FILTER', 'INFO');
  const vcfRow = (nSamples) => {
    const c = [pick(['chr1', 'c', 'a:b', '', 'x<y', 'é']), pick(['100', '5', 'x', '0', '12345678901234567', '']), pick(['.', 'rs1', 'rs1;rs2', '']), pick(['A', 'AT', 'acgtn', 'X', '', 'N']),
      pick(['G', 'G,T', '<DEL>', '<DEL', '*', '.', 'a,C', 'A[chr2:5[', ']chr2:5]A', 'Q!', '<>', '<a,b>', '<a<b>', 'A]', 'x[y', ',', 'G,', '[A', 'A[1:2[é', '<DEL>x']),
      pick(['.', '29.5', '-1', '1e3', 'x', '5.', '']), pick(['.', 'PASS', 'q10;s50', '']), pick(['.', 'DP=14;DB;NOTE=a%3Bb', 'A=1;;B', '=x', 'a b=1', 'K=%zz;L=%4', 'M=%C3%A9', 'N=%41%7e', ';', 'X=%', 'P=a=b', 'D=1;D=2', 'P%41=1', 'K =1'])];
    if (nSamples >= 0) { c.push(pick(['GT:DP', 'GT', 'GT:DP:GQ'])); for (let i = 0; i < nSamples; i++) c.push(pick(['0/1:14', '1/1', '.', '0|1:3:9', ''])); }
    return c.join('\t');
  };
  const vcfText = valid => {
    const lines = [pick(['##fileformat=VCFv4.3', '##fileformat=VCFv4.0', '##fileformat=VCFv4.1', '##fileformat=VCFv4.2', '##fileformat=VCFv4.3', '##fileformat=VCFv4.3  ', '##fileformat=VCFv4.4', '##fileformat=VCFv3.3', '##fileformat=VCFv', '#CHROM', '', 'x'])];
    if (valid) lines[0] = pick(['##fileformat=VCFv4.3', '##fileformat=VCFv4.2']);
    const sites = chance(0.3), ns = sites ? -1 : pick([0, 1, 1, 2]);
    for (let i = int(0, 3); i > 0; i--) lines.push(pick(['##INFO=<ID=DP,Number=1,Type=Integer,Description="Depth">', '##source=x', '', '  ']));
    const hdr = valid || chance(0.7) ? (sites ? HDR8 : (ns <= 1 ? HDR : tab(HDR, 'S2'))) : pick([HDR8, tab(HDR8, 'FORMAT'), tab(HDR8, 'X', 'S1'), '#CHROM\tPOS', tab('#CHROM', 'POS', 'ID', 'REF', 'ALT', 'QUAL', 'FILTER', 'INFO', 'FORMAT', 'S1', 'S2'), 'xx']);
    if (chance(0.95)) lines.push(hdr);
    const nCols = sites ? -1 : (hdr.split('\t').length - 9);
    for (let i = int(0, 5); i > 0; i--) {
      if (valid) { const p = int(1, 300); lines.push(tab(pick(['chr1', 'c']), p, pick(['.', 'rs1']), pick(['A', 'AT', 'ACG']), pick(['G', 'G,T', '<DEL>', '*', 'AC']), pick(['.', '5']), pick(['.', 'PASS', 'q']), pick(['.', 'DP=1;X']), ...(nCols >= 0 ? ['GT'].concat(Array.from({ length: nCols }, () => '0/1')) : []))); }
      else lines.push(chance(0.7) ? vcfRow(nCols >= 0 ? nCols : -1) : vcfRow(int(-1, 2)));
    }
    return (chance(0.06) ? '﻿' : '') + joinLines(lines);
  };
  const vcfCases = [];
  const addVcf = (text, opts) => vcfCases.push({ text, opts: opts || null, expected: run(() => R.parseVcf(text, opts)) });
  const VCF = ['##fileformat=VCFv4.3', '##INFO=<ID=DP,Number=1,Type=Integer,Description="Depth">', HDR, tab('chr1', '100', 'rs1;rs2', 'A', 'G,<DEL>', '29.5', 'PASS', 'DP=14;DB;NOTE=a%3Bb', 'GT:DP', '0/1:14'), tab('chr1', '200', '.', 'AT', 'A', '.', '.', '.', 'GT', '1/1')].join('\n');
  for (const t of [VCF, '', '\n', '﻿', '#CHROM\tPOS', '##fileformat=VCFv5.0', '##fileformat=VCFv4.3\n' + tab('c', '1', '.', 'A', 'T', '.', '.', '.'), VCF.replace('\t100\t', '\tx\t'), VCF.replace('\tA\tG,<DEL>', '\tA\tG,Q!'), VCF.replace('\tAT\tA\t', '\tAX\tA\t'), VCF.replace('GT\t1/1', ''),
    ['##fileformat=VCFv4.2', HDR8, tab('c', '1', '.', 'A', 'T', '.', '.', '.')].join('\n'), ['##fileformat=VCFv4.2', HDR8, tab('c', '1', '.', 'A', 'T', '.', '.', '.', 'GT')].join('\n'), ['##fileformat=VCFv4.2', HDR8, tab('c', '1', '.', 'A', 'T', '.', '.', '.', 'GT', 'x')].join('\n'),
    ['##fileformat=VCFv4.2', HDR8, ''].join('\n'), '##fileformat=VCFv4.2', '##fileformat=VCFv4.2\n\n\n', ['##fileformat=VCFv4.2', tab(HDR8, 'FORMAT')].join('\n'), ['##fileformat=VCFv4.2', tab(HDR8, 'X', 'S')].join('\n'), VCF.replace('#CHROM', '#CHRM'),
    VCF.replace('29.5', 'x'), VCF.replace('29.5', '5.'), VCF.replace('PASS', 'a;b').replace('29.5', '1e999'), VCF.replace('DP=14', 'DP=%41%zz%'), VCF.replace('NOTE=a%3Bb', '=x'), VCF.replace('NOTE=a%3Bb', 'a b=3'), VCF.replace('G,<DEL>', 'A[chr2:5['), VCF.replace('G,<DEL>', 'A[é'),
    VCF.replace(/\n/g, '\r\n'), VCF.replace(/\n/g, '\r'), VCF + '\n' + 'x'.repeat(30), '##fileformat=VCFv4.3\x00', '##fileformat=VCFv4.3\n' + HDR + '\nc\t1\t.\tA\tT\t.\t.\t.\tGT\t0\u0000'])
    addVcf(t);
  addVcf(VCF, { maxRecords: 1 }); addVcf(VCF, { maxRecords: 2 }); addVcf(VCF, { maxRecords: 0 }); addVcf(VCF, { maxLineLength: 50 }); addVcf(VCF, { maxColumns: 4 }); addVcf(VCF, { maxColumns: 10 });
  addVcf('##fileformat=VCFv4.3\n' + HDR + '\n' + 'c\t1\t.\tA\tT\t.\t.\t.\tGT\t0\n'.repeat(5), { maxRecords: 5 });
  for (let i = 0; i < 300; i++) addVcf(vcfText(chance(0.5)), chance(0.15) ? optsPool() : undefined);
  write('tests/fixtures/parity-formats-readers-vcf.json', vcfCases);

  // ── FASTQ ──
  const FQ = '@r1 lane=1\nACGTN\n+\nIIII#\n@r2\nGGCC\n+r2\n!!II\n';
  const fqRead = () => {
    const n = int(0, 9), seq = pick(['ACGTNacgtn-.*', 'ACGT', 'GC']);
    const s = Array.from({ length: n }, () => pick(seq.split(''))).join('');
    const q = Array.from({ length: n }, () => String.fromCharCode(int(33, 90))).join('');
    return [pick(['@r' + int(1, 99), '@r1 lane=1', '@r2\tx y', '@', '@ x', '@é name']), s, pick(['+', '+', '+', '+r', '+other', '+ ', '+r\tx', '-', '']), q];
  };
  const mutate = lines => {
    const l = lines.slice();
    const k = rnd();
    if (k < 0.1) l[int(0, l.length - 1)] = pick(['', 'AC1T', '@x', '+', 'II\u0080I', 'a b', 'é', 'AC\u0000']);
    else if (k < 0.2) l.length = int(0, l.length);
    else if (k < 0.25) l.splice(int(0, l.length), 0, '');
    return l;
  };
  const fqCases = [];
  const gen = (text, opts, take) => {
    const out = []; let error = null;
    try { let k = 0; if (take === 0) return { records: out, error }; for (const r of R.fastqRecords(text, opts)) { out.push(r); if (take !== undefined && ++k >= take) break; } } catch (e) { error = err(e); }
    return { records: out, error };
  };
  const addFq = (text, opts, take) => fqCases.push({ text, opts: opts || null, take: take === undefined ? null : take, gen: gen(text, opts, take), parse: run(() => R.parseFastq(text, opts)), summary: run(() => R.fastqSummary(text, opts)) });
  for (const t of [FQ, '', '\n\n', FQ.replace(/\n/g, '\r\n'), FQ.replace(/\n/g, '\r'), '﻿' + FQ, '@r\nACGT\n+\nIII\n', '@r\nACGT\n+\n', 'r\nACGT\n+\nIIII\n', '@r\nAC1T\n+\nIIII\n', '@r\nACGT\nIIII\nIIII\n', '@r\nACGT\n+other\nIIII\n', '@r\nACGT\n+\nII\u0080I\n',
    '@r\nACGT\n+\nII I\n', '@\nACGT\n+\nIIII\n', '@r\n\n+\n\n', '@r\n\n+\n\n@s\nA\n+\nI', '\n\n@r\nA\n+\nI\n\n@s\nC\n+\nI\n', '@r desc here \nA\n+r\nI\n', '@r\nA\n+r x\nI\n', '@r\nA\n+r\tx\nI\n', '@r\nacgt\n+\nIIII\n', '@r\nAC\n+\n~~\n', '@r\nAC\n+\n  \n', '@r\nA-.*\n+\nIIII\n',
    '@r\nA\n+\nI\n@r\nA\n+\nI', '@r\nA\n+\nI\n@r\nA', '@r\nA\n+\nI\n@r', '@' + 'n'.repeat(60) + '\nAC1\n+\nII', '@' + 'n'.repeat(60) + '\nAC\n+\nI', '@é\nAC\n+\nII', '@r\nÀ\n+\nI', '@r\nAC\n+\nÀ\n', '@r\nAC\n+\n😀\n', '@r\nAC\n+\nI😀\n'.replace('I😀', 'I'),
    '@r\nA\n+\nI\n'.repeat(20) + 'bad'])
    addFq(t);
  addFq(FQ, { maxRecords: 1 }); addFq(FQ, { maxRecords: 0 }); addFq(FQ, { maxRecords: 2 }); addFq(FQ, { maxRecords: 5 }); addFq(FQ + 'oops', { maxRecords: 2 }); addFq(FQ + 'oops', { maxRecords: 1 }); addFq(FQ + 'oops', undefined, 2); addFq(FQ + 'oops', undefined, 1);
  addFq(FQ.repeat(50), { maxRecords: 5 }); addFq(FQ, { maxLineLength: 4 }); addFq(FQ, { maxLineLength: 5 }); addFq('@r\n' + 'A'.repeat(300) + '\n+\n' + 'I'.repeat(300) + '\n', { maxLineLength: 100 });
  for (let i = 0; i < 200; i++) {
    const lines = []; for (let k = int(0, 4); k > 0; k--) lines.push(...fqRead());
    const m = chance(0.5) ? mutate(lines) : lines;
    addFq((chance(0.05) ? '﻿' : '') + joinLines(m), optsPool(), chance(0.15) ? int(0, 3) : undefined);
  }
  write('tests/fixtures/parity-formats-readers-fastq.json', fqCases);

  // ── feature converters ──
  const conv = [];
  const probe = R.bedToFeatures([{ chrom: 'x', start: 0, end: 1, strand: '.', blocks: null, name: null, score: null, rgb: null }], '', undefined).features[0].id;
  const base = Number(probe.slice(1));       // the module's counter now stands at `base`; Rust starts at 0, so every id is shifted down by it
  const rebase = x => JSON.parse(JSON.stringify(x), (k, v) => (k === 'id' && typeof v === 'string' && /^r\d+$/.test(v) ? 'r' + (Number(v.slice(1)) - base) : v));
  const addConv = (kind, text, filter, seqLength) => {
    const parsed = kind === 'gtf' ? R.parseGtf(text) : kind === 'bed' ? R.parseBed(text) : R.parseVcf(text);
    const fn = kind === 'gtf' ? R.gtfToFeatures : kind === 'bed' ? R.bedToFeatures : R.vcfToFeatures;
    conv.push({ kind, text, filter: filter === undefined ? null : filter, seqLength: seqLength === undefined ? null : seqLength, expected: rebase(fn(parsed.records, filter, seqLength)) });
  };
  const gtfTx = ['s', 'x', 'exon'];
  addConv('gtf', [tab('s', 'x', 'exon', '1', '5', '.', '-', '.', 'gene_id "G"; transcript_id "T";'), tab('s', 'x', 'exon', '11', '16', '.', '-', '.', 'gene_id "G"; transcript_id "T";'), tab('s', 'x', 'gene', '1', '16', '.', '-', '.', 'gene_id "G";')].join('\n'), 's', 16);
  addConv('gtf', [tab('s', 'x', 'exon', '1', '5', '.', '-', '.', 'gene_id "G"; transcript_id "T";'), tab('s', 'x', 'exon', '11', '16', '.', '-', '.', 'gene_id "G"; transcript_id "T";'), tab('s', 'x', 'gene', '1', '16', '.', '-', '.', 'gene_id "G";')].join('\n'), 's', 10);
  for (let i = 0; i < 120; i++) {
    const lines = [];
    for (let k = int(1, 8); k > 0; k--) {
      const s = int(1, 100), e = s + int(0, 30), t = pick(['exon', 'CDS', 'gene', 'transcript', 'exon', 'CDS']);
      lines.push(tab(pick(['s', 's', 't']), 'x', t, s, e, '.', pick(['+', '-', '.']), t === 'CDS' ? pick(['0', '1', '2']) : '.', pick(['gene_id "G"; transcript_id "T1";', 'gene_id "G"; transcript_id "T2";', 'transcript_id "T1"; gene_name "N";', 'gene_id "G1";', 'gene_name "A"; gene_id "B";', 'transcript_id ""; gene_id "X";', 'x "y"', '', 'transcript_id "T1"; gene_id "G"; gene_name "";', '2 "a"; 1 "b"; z "c";'])));
    }
    addConv('gtf', lines.join('\n'), pick(['s', 't', '', undefined, 'zz']), pick([undefined, 50, 20, 120, 0]));
  }
  for (let i = 0; i < 80; i++) {
    const lines = []; for (let k = int(1, 5); k > 0; k--) lines.push((chance(0.4) ? bed12() : bedLine().slice(0, int(3, 9))).join('\t'));
    let text = lines.join('\n'); try { R.parseBed(text); } catch (e) { text = ['c', 0, 10, 'n', 500, '-', 0, 10, '255,0,16'].join('\t') + '\n' + bed12().join('\t'); try { R.parseBed(text); } catch (e2) { text = 'c\t0\t5'; } }
    addConv('bed', text, pick(['c', '', undefined, 'zz']), pick([undefined, 200, 5, 60]));
  }
  for (let i = 0; i < 80; i++) {
    const rows = []; for (let k = int(1, 5); k > 0; k--) { const p = int(1, 120); rows.push(tab(pick(['chr1', 'c']), p, pick(['.', 'rs1', 'rs1;rs2']), pick(['A', 'AT', 'ACG']), pick(['G', 'G,T', '<DEL>', '*', 'AC', 'G,<DEL>,T']), pick(['.', '5']), pick(['.', 'PASS', 'q10', 'a;b']), '.')); }
    addConv('vcf', ['##fileformat=VCFv4.3', HDR8, ...rows].join('\n'), pick(['chr1', 'c', '', undefined]), pick([undefined, 100, 10, 200]));
  }
  write('tests/fixtures/parity-formats-readers-convert.json', conv);

  // ── fileheader ──
  const b64 = u8 => Buffer.from(u8).toString('base64');
  const fhCases = [];
  const addFh = (bytes, name, size, label) => {
    const u = Uint8Array.from(bytes);
    const opts = size === undefined ? undefined : { size };
    fhCases.push({ bytes: b64(u), name: name === undefined ? null : name, size: size === undefined ? null : size, expected: FH.scanHead(u, name, opts), label: label || '' });
  };
  const files = [];
  const walk = d => { for (const f of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, f.name); if (f.isDirectory()) { if (f.name !== 'node_modules') walk(p); } else if (/\.(gb|gbk|gp|fa|fasta|faa|embl|ddbj|gff|gff3|dna|ab1|txt|seq|fq|bed|vcf|gtf)$/i.test(f.name)) files.push(p); } };
  walk(path.join(root, 'test'));
  files.sort();
  for (const p of files) {
    const buf = fs.readFileSync(p), name = path.basename(p);
    for (const cut of [0, 1, 30, 200, 1000, 5000]) if (cut < buf.length) { addFh(buf.subarray(0, cut), name, buf.length, name + '@' + cut); addFh(buf.subarray(0, cut), name, undefined, name + '@' + cut + ' nosize'); }
    if (buf.length <= 20000) { addFh(buf, name, buf.length, name + ' full'); addFh(buf, name + '.zzz', undefined, name + ' renamed'); addFh(buf, undefined, undefined, name + ' unnamed'); }
  }
  const nameOf = () => pick(['n', 'a.b', 'x_y1', 'é', 'chr:1', 'a;b', 'a;b;c', 'x'.repeat(30), ';', ';;', 'N1;']);
  const idLine = () => 'ID   ' + pick([nameOf(), nameOf() + ' standard', nameOf() + '   x']) + pick([';', ';', '; ', ';\t', ';;']) + pick(['', ' SV 1;', ' SV 12;', '  SV 3 ;', 'SV 2;', ' SV x;', ' sv 1;', ' SV  4;', ' SV 1']) +
    pick(['', ' linear;', ' circular;', ' circular', 'circular;', ' Linear;', ' linearx;', ' circular DNA;', ' genomic DNA;']) + pick(['', ' genomic DNA;', ' STD;', ' SYN;', ' xx 12 BP.', ' 40 BP.', ' 400 BP.', ' 400 bp.', ' 12 AA.', ' 7 BP', ' 9BP.', ' 5 BPX', ' 5 BP_', ' 12\nxx 34 BP.', ' 12 \n 34 BP.', ' circular; DNA; 5 BP.']) + pick(['', ' 99 BP.', ' ; 20 BP.']);
  const gbLocus = () => 'LOCUS' + pick([' ', '   ', '\t', '', '\n']) + pick(['name', 'n1', 'x'.repeat(20), 'é', 'a-b']) + pick([' ', '   ', '\n ', ' ']) + pick(['123', '0', '99999999999999999999', 'x', '5000', '']) + pick([' ', '  ', '\n']) + pick(['bp', 'aa', 'BP', 'bpx', 'bp_', 'bp,', 'AA', 'bp-']) + pick(['', ' DNA', ' ss-DNA circular', ' linear', ' circular SYN 01-JAN-2020', '    circular', ' Circular', ' mRNA   linear   PRI']);
  const qk = pick => pick(['clonebio_id', 'clonebio_parent']);
  const uuid = () => Array.from({ length: 36 }, (_, i) => (i === 8 || i === 13 || i === 18 || i === 23) ? '-' : '0123456789abcdef'[int(0, 15)]).join('');
  const gbText = () => {
    const l = [gbLocus()];
    if (chance(0.8)) l.push('DEFINITION  ' + pick(['A def', '', 'x', '  y']) + pick(['', '\n            continued', '\n  more  ', '\n\n  after blank', '\n \t \n   tabs', '\u2028  ls']));
    if (chance(0.3)) l.push('ACCESSION   X');
    if (chance(0.8)) {
      l.push('FEATURES             Location/Qualifiers');
      const first = pick(['     source          1..100', '     gene            1..5', '     source\t1..5', '    source          1..5', '      source          1..5', '     source', '     source 1..5']);
      l.push(first);
      for (let i = int(0, 3); i > 0; i--) l.push(' '.repeat(pick([21, 21, 21, 20, 22, 5])) + pick(['/organism="x"', '/clonebio_id="' + uuid() + '"', '/clonebio_parent="' + uuid() + '"', '/clonebio_id="' + uuid(), '/clonebio_id=' + uuid(), '/clonebio_id="a\nb"', '/clonebio_id=""', '/x/clonebio_id="q"', '/clonebio_id="' + uuid() + '"/clonebio_parent="' + uuid() + '"']));
      if (chance(0.5)) l.push('     gene            1..5', '                     /clonebio_id="' + uuid() + '"');
    }
    if (chance(0.5)) l.push('ORIGIN', '        1 acgt');
    return (chance(0.05) ? '﻿' : '') + joinLines(l);
  };
  const emblText = () => {
    const l = [idLine()];
    if (chance(0.5)) l.push('XX');
    for (let i = int(0, 3); i > 0; i--) l.push(pick(['DE   desc one', 'DE   second ', 'DE    x', 'DE', 'DEx   no', 'DE   ', 'AC   X;', 'FH   Key', 'SQ   Sequence', 'FT   source          1..9', 'FT   source\t1..9', 'FT   sources', 'FT                   /clonebio_id="' + uuid() + '"', 'FT                   /clonebio_parent="' + uuid() + '"', 'FT                  /clonebio_id="' + uuid() + '"', 'FT   gene   1..2']));
    if (chance(0.5)) l.push('FT   source          1..9', 'FT                   /clonebio_id="' + uuid() + '"');
    return (chance(0.05) ? '﻿' : '') + joinLines(l);
  };
  const faText = () => joinLines(pick([['>' + pick(['seq1', 'seq1 circular', 'p', 'x desc Circular here', '', ' ', 'a\tb', 'circularx', 'xcircular', 'é']), pick(['ACGT', 'MKV', 'ACGTN*', 'acgtu', '', 'ACGTX', 'ACGT'.repeat(60), 'RYKM']), pick(['', '>second', 'ACGT', ' '])], ['\n\n>a', 'ACGT'], ['  >a', 'AC'], ['x', '>a', 'AC']]).concat(chance(0.3) ? ['>b', 'GG'] : []));
  const gffText = () => joinLines(pick([['##gff-version 3'], ['##gff-version 3', '# clonebio_id=' + uuid()], ['##gff-version 3', '#clonebio_id=' + uuid()], ['##gff-version 3', '#\n  clonebio_id=' + uuid()], ['##gff-version 3', '# clonebio_id='], ['  ##gff-version 3'], ['x', '##gff-version 3', '#   clonebio_id=abc def'], ['##gff-version 3', '# clonebio_idx=1', '# clonebio_id=z']]));
  const nameFor = () => pick([undefined, 'a.gb', 'a.dna', 'a.DNA', 'x.ab1', 'x.AB1', 'a.fa', 'noext', 'a.', 'a.b.c', 'a.dna.txt', '.dna', 'dir.dna/x', 'x.d-na', 'é.dna', 'a.gff3']);
  for (let i = 0; i < 420; i++) {
    const text = pick([gbText, emblText, faText, gffText, () => pick(['', '   ', 'hello', ' >x\nAC', ' \n>x\nAC', '\t>x', 'LOCUS', ' LOCUS x 5 bp', 'x LOCUS x 5 bp', '\nLOCUS       a 5 bp\n', 'ID   a; 5 BP.\nDE   x', 'ID   a;\nSQ   x', '##gff-version 3\n', 'LOCUS       a 5 bp\r\nDEFINITION  d\r\n  e\rFEATURES             Location/Qualifiers\r     source          1..5\r                     /clonebio_id="' + uuid() + '"\r'])])();
    let bytes = Buffer.from(text, 'utf8');
    if (chance(0.08)) bytes = Buffer.concat([Buffer.from([0xEF, 0xBB, 0xBF]), bytes]);
    if (chance(0.03)) bytes = Buffer.concat([Buffer.from([0xEF, 0xBB, 0xBF, 0xEF, 0xBB, 0xBF]), bytes]);
    if (chance(0.04)) bytes = Buffer.concat([bytes, Buffer.from([0xE2, 0x82])]);
    if (chance(0.04)) bytes = Buffer.concat([Buffer.from([0xff, 0xfe]), bytes]);
    if (chance(0.2)) bytes = bytes.subarray(0, int(0, bytes.length));
    addFh(bytes, nameFor(), pick([undefined, bytes.length, bytes.length + 10, 0, -1]), 'synthetic ' + i);
  }
  // a head longer than the 8000 / 2000 / 200 windows the code looks at
  addFh(Buffer.from(' '.repeat(7990) + '\nLOCUS       a 5 bp\n'), 'a.gb', undefined, 'locus late');
  addFh(Buffer.from('x\n'.repeat(4100) + 'LOCUS       a 5 bp\n'), 'a.gb', undefined, 'locus late 2');
  addFh(Buffer.from('x\n'.repeat(1100) + 'ID   a; 5 BP.\nDE x'), 'a.embl', undefined, 'id late');
  addFh(Buffer.from('é'.repeat(1990) + '\nID   a; 5 BP.\nDE x'), 'a.embl', undefined, 'id late utf16');
  addFh(Buffer.from('x\n'.repeat(120) + '##gff-version 3\n# clonebio_id=abc\n'), 'a.gff3', undefined, 'gff late');
  write('tests/fixtures/parity-formats-readers-fileheader.json', fhCases);

  // ── abif ──
  const be16 = n => { const b = Buffer.alloc(2); b.writeInt16BE(n); return b; };
  const be32 = n => { const b = Buffer.alloc(4); b.writeInt32BE(n); return b; };
  // entries: { name, number, type, count, data: Buffer, elementSize?, dataSize?, dataOffset? (override) }
  const buildAbif = (entries, o = {}) => {
    const chunks = [], placed = [];
    let offset = 128;
    for (const e of entries) {
      const data = e.data || Buffer.alloc(0), dataSize = e.dataSize === undefined ? data.length : e.dataSize;
      let off = 0;
      if (data.length > 4) { off = offset; chunks.push(data); offset += data.length; }
      placed.push({ e, data, dataSize, off: e.dataOffset === undefined ? off : e.dataOffset });
    }
    const dir = Buffer.alloc(placed.length * 28);
    placed.forEach((p, i) => {
      const at = i * 28;
      dir.write(p.e.name, at, 'latin1'); dir.writeInt32BE(p.e.number, at + 4); dir.writeInt16BE(p.e.type, at + 8); dir.writeInt16BE(p.e.elementSize === undefined ? 1 : p.e.elementSize, at + 10);
      dir.writeInt32BE(p.e.count === undefined ? p.data.length : p.e.count, at + 12); dir.writeInt32BE(p.dataSize, at + 16);
      if (p.data.length > 4 || p.e.dataOffset !== undefined) dir.writeInt32BE(p.off, at + 20); else p.data.copy(dir, at + 20);
    });
    const head = Buffer.alloc(128);
    head.write('ABIF', 0, 'latin1'); head.writeInt16BE(101, 4);
    head.writeInt32BE(o.dirCount === undefined ? placed.length : o.dirCount, 18); head.writeInt32BE(dir.length, 22); head.writeInt32BE(o.dirOffset === undefined ? offset : o.dirOffset, 26);
    return Buffer.concat([Buffer.from(o.prefix || ''), head, ...chunks, dir]);
  };
  const i16s = a => Buffer.concat(a.map(be16)), i32s = a => Buffer.concat(a.map(be32)), u16s = a => { const b = Buffer.alloc(a.length * 2); a.forEach((v, i) => b.writeUInt16BE(v, i * 2)); return b; };
  const txt = s => Buffer.from(s, 'latin1');
  const wave = k => Array.from({ length: 25 }, (_, i) => Math.round(1000 * Math.exp(-Math.pow((i - 5 - k * 4) / 2, 2))) - (i === 3 ? 700 : 0));
  const E = (name, number, type, data, extra = {}) => Object.assign({ name, number, type, data }, extra);
  const pbas = (s, n = 2) => E('PBAS', n, 2, txt(s));
  const std = (bases = 'GATTACA', over = {}) => {
    const q = Array.from(bases, (_, i) => 60 - i * 7);
    const list = [pbas(bases), E('PCON', 2, 2, Buffer.from(q.map(x => Math.max(0, x)))), E('PLOC', 2, 4, i16s(Array.from(bases, (_, i) => 3 + i * 3)), { count: bases.length, elementSize: 2 }), E('FWO_', 1, 2, txt('GATC')),
      ...[0, 1, 2, 3].map(k => E('DATA', 9 + k, 4, i16s(wave(k)), { count: 25, elementSize: 2 })), E('SMPL', 1, 18, Buffer.concat([Buffer.from([8]), txt('sample 7')])), E('MODL', 1, 18, Buffer.concat([Buffer.from([6]), txt(' 3500 ')])), E('RUND', 1, 19, Buffer.concat([txt('2020-01-01'), Buffer.from([0])]), { count: 11 })];
    return list.map(e => over[e.name + e.number] === undefined ? e : over[e.name + e.number]).filter(e => e !== null);
  };
  const abFiles = [], abCases = [];
  const addAb = (buf, label, len) => {
    let idx = abFiles.findIndex(b => b.equals(buf)); if (idx < 0) { abFiles.push(buf); idx = abFiles.length - 1; }
    const u = Uint8Array.from(len === undefined ? buf : buf.subarray(0, len));
    const r = run(() => AB.parse(u));
    abCases.push({ file: idx, len: len === undefined ? null : len, label: label || '', expected: r.ok ? { ok: JSON.parse(JSON.stringify(r.ok, (k, v) => (ArrayBuffer.isView(v) ? Array.from(v) : v))) } : { err: r.err.message } });
  };
  const main = buildAbif(std());
  addAb(main, 'standard');
  for (let n = 0; n <= 60; n++) addAb(main, 'cut', n);
  for (let n = 100; n < main.length; n += 17) addAb(main, 'cut', n);
  addAb(main, 'cut', main.length - 1); addAb(main, 'cut', main.length - 28); addAb(main, 'cut', main.length - 29);
  // variants of the entries
  addAb(buildAbif(std('GATTACA', { PBAS2: null })), 'PBAS1 only (type 2, number 2 missing)');
  addAb(buildAbif(std('GATTACA', { PBAS2: pbas('gattaca', 1) })), 'PBAS1 lower case');
  addAb(buildAbif(std('GATTACA', { PBAS2: null })).subarray(0), 'no PBAS 2');
  addAb(buildAbif(std().filter(e => e.name !== 'PBAS')), 'no bases');
  addAb(buildAbif(std().filter(e => !(e.name === 'DATA' && e.number === 11))), 'a DATA missing');
  addAb(buildAbif(std('GATTACA', { DATA9: E('DATA', 1, 4, i16s(wave(0)), { count: 25 }), DATA10: E('DATA', 2, 4, i16s(wave(1)), { count: 25 }) })), 'DATA 1 and 2 instead of 9 and 10');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 18, Buffer.concat([Buffer.from([4]), txt('gatt')]), { count: 5 }) })), 'PBAS as pascal string');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 19, Buffer.concat([txt('gattaca'), Buffer.from([0])]), { count: 8 }) })), 'PBAS as c string');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 1, Buffer.from([71, 65, 84]), { count: 3 }) })), 'PBAS as bytes (joined with commas)');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 7, Buffer.from([0, 0, 0, 0]), { count: 1 }) })), 'PBAS of an unread type');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 2, txt('ab\xdfc\xb5'), { count: 5 }) })), 'PBAS with sharp s and mu');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 1, Buffer.from([10, 20, 30, 40, 50, 60, 70]), { count: 7 }) })), 'PCON bytes');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 3, u16s([1, 2, 3, 400, 5, 6, 7]), { count: 7 }) })), 'PCON ushort');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 5, i32s([1, -2, 3, 4, 5, 6, 7]), { count: 7 }) })), 'PCON long');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 4, i16s([1, -2, 3, 4, 5, 6, 7]), { count: 7 }) })), 'PCON short');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 2, txt(''), { count: 0 }) })), 'PCON empty text');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 1, Buffer.alloc(0), { count: 0 }) })), 'PCON empty bytes');
  addAb(buildAbif(std('GATTACA', { PCON2: null })), 'no PCON');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 1, 1, Buffer.from([1, 2]), { count: 2 }) })), 'PCON1 short');
  addAb(buildAbif(std('GATTACA', { PLOC2: null })), 'no PLOC');
  addAb(buildAbif(std('GATTACA', { PLOC2: E('PLOC', 2, 3, u16s([5, 6, 7, 8, 9, 10, 11, 12, 13]), { count: 9 }) })), 'PLOC ushort long');
  addAb(buildAbif(std('GATTACA', { PLOC2: E('PLOC', 2, 5, i32s([5, 6]), { count: 2 }) })), 'PLOC long short');
  addAb(buildAbif(std('GATTACA', { PLOC2: E('PLOC', 2, 4, Buffer.alloc(0), { count: 0 }) })), 'PLOC empty');
  for (const fwo of ['GATC', 'gatc', 'ACGT', 'GAT', 'GATCC', 'GGTC', 'GATN', '', 'tcag']) addAb(buildAbif(std('GATTACA', { FWO_1: E('FWO_', 1, 2, txt(fwo), { count: fwo.length }) })), 'FWO ' + fwo);
  addAb(buildAbif(std('GATTACA', { FWO_1: null })), 'no FWO');
  addAb(buildAbif(std('GATTACA', { FWO_1: E('FWO_', 1, 1, Buffer.from([1, 2, 3, 4]), { count: 4 }) })), 'FWO bytes');
  for (const t of [1, 3, 4, 5]) addAb(buildAbif(std('GATTACA', { DATA9: E('DATA', 9, t, Buffer.concat(Array.from({ length: 6 }, (_, i) => t === 1 ? Buffer.from([i + 250]) : t === 5 ? be32(i * 100000 - 5) : t === 3 ? u16s([60000 + i]) : be16(-i * 1000))), { count: 6 }) })), 'DATA type ' + t);
  addAb(buildAbif(std('GATTACA', { DATA9: E('DATA', 9, 2, txt('abcdef'), { count: 6 }) })), 'DATA as text');
  addAb(buildAbif(std('GATTACA', { DATA9: E('DATA', 9, 2, txt(''), { count: 0 }), DATA1: E('DATA', 1, 4, i16s([1, 2, 3]), { count: 3 }) })), 'DATA 9 empty text falls back to DATA 1');
  addAb(buildAbif(std('GATTACA', { DATA9: E('DATA', 9, 7, Buffer.alloc(8), { count: 2 }) })), 'DATA unread type');
  addAb(buildAbif(std('GATTACA', { SMPL1: null })), 'no SMPL');
  addAb(buildAbif(std('GATTACA', { SMPL1: E('LIMS', 1, 2, txt('  lims name  '), { count: 13 }) })), 'LIMS only');
  addAb(buildAbif(std('GATTACA', { SMPL1: E('SMPL', 1, 2, txt(''), { count: 0 }) }).concat([E('LIMS', 1, 18, Buffer.concat([Buffer.from([3]), txt('lm ')]))])), 'SMPL empty then LIMS');
  addAb(buildAbif(std('GATTACA', { SMPL1: E('SMPL', 1, 1, Buffer.from([7, 8]), { count: 2 }) })), 'SMPL bytes');
  addAb(buildAbif(std('GATTACA', { SMPL1: E('SMPL', 1, 2, txt(' x '), { count: 3 }) })), 'SMPL with nbsp (trim)');
  addAb(buildAbif(std('GATTACA', { SMPL1: E('SMPL', 1, 2, txt('0123456789'), { count: 10 }) })), 'SMPL char long');
  addAb(buildAbif(std('GATTACA', { SMPL1: E('SMPL', 1, 2, txt('0123456789'), { count: -5 }) })), 'SMPL negative count');
  addAb(buildAbif(std('GATTACA', { SMPL1: E('SMPL', 1, 18, Buffer.concat([Buffer.from([200]), txt('x')]), { count: 2 }) })), 'pstring longer than data');
  addAb(buildAbif(std('GATTACA', { MODL1: null, RUND1: null })), 'no MODL RUND');
  addAb(buildAbif(std('GATTACA', { RUND1: E('RUND', 1, 19, txt('a'), { count: 0 }) })), 'RUND cstring count 0');
  addAb(buildAbif(std('GATTACA', { RUND1: E('RUND', 1, 19, txt('abc\0'), { count: 4 }) })), 'RUND inline');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 1, Buffer.from([1, 2]), { count: -1 }) })), 'negative count');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 1, Buffer.from([1, 2]), { count: 100 }) })), 'count beyond data');
  addAb(buildAbif(std('GATTACA', { PCON2: E('PCON', 2, 1, Buffer.from([1, 2, 3, 4, 5, 6, 7, 8]), { count: 3, dataSize: 3 }) })), 'dataSize smaller');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 2, txt('GATTACA'), { count: 7, dataOffset: 99999 }) })), 'data offset outside');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 2, txt('GATTACA'), { count: 7, dataOffset: -4 }) })), 'data offset negative');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 2, txt('GA'), { count: 2, dataSize: -3 }) })), 'dataSize negative');
  addAb(buildAbif(std('GATTACA', { PBAS2: E('PBAS', 2, 2, txt('GATTACA'), { count: 9 }) })), 'count over the data (reads on)');
  addAb(buildAbif(std(), { dirCount: 0 }), 'dirCount 0'); addAb(buildAbif(std(), { dirCount: -1 }), 'dirCount negative'); addAb(buildAbif(std(), { dirCount: 1000 }), 'dirCount too large');
  addAb(buildAbif(std(), { dirOffset: -1 }), 'dirOffset negative'); addAb(buildAbif(std(), { dirOffset: 5 }), 'dirOffset 5'); addAb(buildAbif(std(), { dirOffset: 100000 }), 'dirOffset far');
  addAb(buildAbif(std(), { dirOffset: main.length - 28 * 12 - 3 }), 'dirOffset shifted');
  addAb(buildAbif(std(), { prefix: 'some text before ' }), 'prefix text');
  addAb(buildAbif(std(), { prefix: 'x'.repeat(1020) }), 'prefix 1020');
  addAb(buildAbif(std(), { prefix: 'x'.repeat(1024) }), 'prefix 1024');
  addAb(buildAbif(std(), { prefix: 'x'.repeat(2000) }), 'prefix 2000');
  addAb(buildAbif(std(), { prefix: 'ABI' }), 'prefix ABI');
  addAb(buildAbif(std(), { prefix: 'ABIF' }), 'prefix ABIF (two headers)');
  addAb(Buffer.from('ABIF'), 'just ABIF'); addAb(Buffer.from('ABI'), 'ABI'); addAb(Buffer.alloc(0), 'empty'); addAb(Buffer.from([1, 2, 3, 4, 5, 6]), 'six bytes'); addAb(Buffer.from('xxABIF'), 'ABIF at the very end'); addAb(Buffer.from('xxABIFx'), 'ABIF one before the end');
  addAb(fs.readFileSync(path.join(root, 'test', 'regress', 'abif', 'fuzz-abif-truncated-header-cut.ab1')), 'regress file');
  // duplicate entry names: the first is used
  addAb(buildAbif(std().concat([pbas('CCCCCCC')])), 'duplicate PBAS');
  addAb(buildAbif([pbas('AC'), ...std().slice(1)]), 'short bases, longer data');
  addAb(buildAbif(std('')), 'empty bases');
  // random corruption of the standard file
  for (let i = 0; i < 150; i++) {
    const b = Buffer.from(main);
    for (let k = int(1, 4); k > 0; k--) b[chance(0.6) ? int(0, 40) : int(0, b.length - 1)] = chance(0.5) ? int(0, 255) : pick([0, 255, 128]);
    addAb(b, 'corrupt ' + i, chance(0.3) ? int(0, b.length) : undefined);
  }
  write('tests/fixtures/parity-formats-readers-abif.json', { files: abFiles.map(b64), cases: abCases });

  const gr = [];
  const specials = ['NaN', 0, 1, 2, 3, 5, 10, 11, 100, 2.5, 0.5, -3, null];
  for (let i = 0; i < 400; i++) {
    const n = pick([0, 1, 2, 5, 9, 10, 11, 15, 30, 60]);
    const quality = Array.from({ length: n }, () => chance(0.05) ? pick([0.5, -1, 99.5, 'NaN']) : (chance(0.5) ? int(0, 60) : int(15, 45)));
    const toJs = x => (x === 'NaN' ? NaN : x);
    const minQ = pick([null, null, 20, 10, 30, 0, 61, 'NaN', 15.5]), win = pick(specials);
    gr.push({ quality, minQ, window: win, expected: AB.goodRegion(quality.map(toJs), toJs(minQ), toJs(win)) });
    if (i % 7 === 0) gr.push({ quality, minQ: null, window: null, expected: AB.goodRegion(quality.map(toJs)) });
  }
  write('tests/fixtures/parity-formats-readers-goodregion.json', gr);
};
