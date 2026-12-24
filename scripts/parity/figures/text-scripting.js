'use strict';
// scripting: the surface, the version, and calls of the functions Rust wires (dna.* and digest.run), including the failures and their codes.
module.exports = function ({ write, makeRng, load, root }) {
  const S = load('scripting');
  const { rnd, int, pick, randSeq } = makeRng(0xf16a16);
  const j = x => JSON.parse(JSON.stringify(x));
  const fs = require('node:fs'), path = require('node:path');
  const snapshot = JSON.parse(fs.readFileSync(path.join(root, 'test/scripting-surface.snapshot.json'), 'utf8'));
  const out = { apiVersion: S.API_VERSION, describe: S.create().describe(), snapshot, versions: [], calls: [] };
  for (const v of [undefined, { version: '0.9.1' }, { version: '' }, {}, null]) { const c = S.create(v || undefined); out.versions.push({ io: v === undefined ? null : v, version: c.version, apiVersion: c.apiVersion, frozen: Object.isFrozen(c), arity: c.dna.translate.length, name: c.dna.translate.name }); }
  const api = S.create({ version: '1' });
  const run = (ns, fn, args) => { let res; try { res = { ok: api[ns][fn](...args) }; } catch (e) { res = { code: e.code || null, message: e.message }; } out.calls.push({ ns, fn, args: j(args), res: j(res) }); };
  const seqs = ['ACGT', 'acgtn', '', 'AC-GT', 'GATTACAGATTACA', 'ATGAAATAG', 'NNNN', 'ACGTRYSWKMBDHVN', 'S', 'W', 'ATGGCCATTGTAATGGGCCGCTGAAAGGGTGCCCGATAG', randSeq(50), randSeq(200), 'cg'.repeat(20), 'AAUU'];
  for (const s of seqs) { run('dna', 'reverseComplement', [s]); run('dna', 'gcFraction', [s]); for (const f of [undefined, 0, 1, 2]) run('dna', 'translate', f === undefined ? [s] : [s, f]); }
  run('dna', 'reverseComplement', []); run('dna', 'reverseComplement', [null]); run('dna', 'reverseComplement', [123]); run('dna', 'reverseComplement', [['A', 'C', 'G']]); run('dna', 'gcFraction', [{}]); run('dna', 'translate', ['ATGAAA', null]); run('dna', 'translate', [])
  // digest.run
  const sites = ['GAATTC', 'GGATCC', 'AAGCTT', 'CTGCAG', 'GATATC', 'GCGGCCGC'];
  const names = ['EcoRI', 'BamHI', 'HindIII', 'PstI', 'EcoRV', 'NotI', 'NoSuchEnzyme', 'DpnI', 'MboI'];
  for (let i = 0; i < 40; i++) {
    let seq = randSeq(int(20, 60)); for (let k = int(0, 4); k > 0; k--) seq += pick(sites) + randSeq(int(5, 50));
    if (rnd() < 0.3) seq += 'GATC'.repeat(int(1, 3)) + 'CCWGG'.replace('W', 'A');
    const doc = { name: 'd' + i, seq, circular: rnd() < 0.5, molecule: 'DNA' };
    const en = Array.from({ length: int(0, 4) }, () => pick(names));
    const o = pick([undefined, {}, { partial: true }, { dam: false }, { dcm: false, dam: false }, { skipBlocked: true }, { partial: false, skipBlocked: true }]);
    run('digest', 'run', o === undefined ? [doc, en] : [doc, en, o]);
  }
  run('digest', 'run', []); run('digest', 'run', [null, []]); run('digest', 'run', [{ name: 'x' }, []]); run('digest', 'run', [{ seq: 5 }, []]);
  run('digest', 'run', [{ seq: 'ACGT' }, 'EcoRI']); run('digest', 'run', [{ seq: 'ACGT' }]); run('digest', 'run', [{ seq: 'ACGT' }, {}]); run('digest', 'run', [{ seq: '' }, ['EcoRI']]);
  // the rest of the surface. Bytes are recorded as plain arrays (what a script's Uint8Array becomes in JSON); the call itself gets the Uint8Array.
  const runB = (ns, fn, args) => { let res; const real = args.map(a => (Array.isArray(a) && a.__bytes) ? Uint8Array.from(a) : a); try { res = { ok: api[ns][fn](...real) }; } catch (e) { res = { code: e.code || null, message: e.message }; } out.calls.push({ ns, fn, args: j(args.map(a => (a && a.__bytes) ? Array.from(a) : a)), res: j(res) }); };
  const bytes = a => Object.assign(Array.from(a), { __bytes: true });
  const gb = 'LOCUS       T1   30 bp    DNA     linear   01-JAN-2000\nFEATURES             Location/Qualifiers\n     gene            1..9\n                     /gene="a"\nORIGIN\n        1 atgaaatagc atgaaatagc atgaaatagc\n//\n';
  runB('parse', 'sequence', ['x.fa', '>one\nATGAAATAGCATGAAATAGC\n>two\nGGGCCCAAATTT\n']);
  runB('parse', 'sequence', ['t.gb', gb]);
  runB('parse', 'sequence', ['t.gb', bytes(Buffer.from(gb))]);
  runB('parse', 'sequence', ['a.ab1', bytes(Buffer.from('ABIF....'))]);
  runB('parse', 'sequence', ['p.fa', '>prot\nMKVLAAGIVGLLLAQPSWAHHHHHH\n']);
  runB('parse', 'sequence', ['plain.txt', 'ATGCATGCATGCATGCATGC']);
  runB('parse', 'sequence', ['bad.xyz', '']);
  runB('parse', 'sequence', ['bad', 5]);
  const gtf = 'chr1\tsrc\tgene\t10\t100\t.\t+\t.\tgene_id "g1"; gene_name "A";\nchr1\tsrc\texon\t10\t50\t.\t+\t.\tgene_id "g1";\n';
  const bed = 'chr1\t10\t100\tfeat\t0\t+\nchr2\t5\t50\tb\n';
  const vcf = '##fileformat=VCFv4.2\n#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\nchr1\t10\t.\tA\tG\t50\tPASS\tDP=10\n';
  const fq = '@r1\nACGTACGT\n+\nIIIIIIII\n@r2\nACGTTTTT\n+\n#######I\n';
  for (const [fn, t] of [['gtf', gtf], ['bed', bed], ['vcf', vcf], ['fastq', fq], ['gtf', ''], ['bed', 'chr1\tx\t5\n'], ['vcf', 'chr1\t1\n'], ['fastq', '@r1\nACGT\n+\nII\n']]) { run('parse', fn, [t]); run('parse', fn, [t, { maxRecords: 1 }]); }
  run('parse', 'fastq', [fq, { maxRecords: 1 }]);
  for (const sq of ['ATGGCCATTGTAATGGCCATTGTAATGG', 'GCGCGCGCGCGCGCGCGCGC', randSeq(25), 'AT', '']) {
    run('thermo', 'tm', [sq]); run('thermo', 'tm', [sq, {}]); run('thermo', 'tm', [sq, { monovalent: 100, mg: 3, dntp: 0.8, oligo: 250 }]); run('thermo', 'tm', [sq, null]);
  }
  run('thermo', 'tm', [123]);
  const vals = [[1, 2, 3, 4], [5], [], ['1.5', 'x', 3, 4, 7], [10, 10, 10]];
  for (const v of vals) { run('stats', 'summarise', [v]); run('stats', 'summarise', [v, { level: 0.9 }]); }
  run('stats', 'summarise', [[1, 2, 3], { level: 2 }]);
  const groups = [{ name: 'a', values: [1, 2, 3] }, { name: 'b', values: [2, 3, 4, 8] }, { name: 'c', units: [{ values: [1, 2] }, { values: [3, 4] }] }];
  run('stats', 'replicates', [groups]); run('stats', 'replicates', [groups, { kind: 'biological' }]); run('stats', 'replicates', [groups, { kind: 'technical', level: 0.99 }]);
  run('stats', 'compare', [[1, 2, 3, 4], [2, 3, 4, 9]]); run('stats', 'compare', [[1], [2, 3]]); run('stats', 'compare', [[], []]);
  for (const [p, df] of [[0.975, 5], [0.9, 1], [0.5, 10], [0.999, 30], [0, 3], [1.5, 3], [0.9, 0]]) run('stats', 'tQuantile', [p, df]);
  for (const k of [0, 1, 5, 20, -1, 'x']) { run('stats', 'poissonInterval', [k]); run('stats', 'poissonInterval', [k, 0.9]); }
  for (const [k, n] of [[0, 10], [5, 10], [10, 10], [3, 0], [11, 10]]) { run('stats', 'wilson', [k, n]); run('stats', 'wilson', [k, n, 0.9]); }
  run('stats', 'concentration', [{ count: 120, squares: 4, dilution: 2, chamber: 'neubauer' }]); run('stats', 'concentration', [{ count: 120, squares: 4, dilution: 2 }]);
  run('stats', 'concentration', [{ count: 120, squares: 4, dilution: 2, depthMm: 0.1, sideMm: 1 }]); run('stats', 'concentration', [{}]); run('stats', 'concentration', [{ count: -1, squares: 4, dilution: 1, chamber: 'neubauer' }]);
  run('stats', 'concentration', [{ count: 120, squares: 4, dilution: 2, chamber: 'nope' }]);
  run('stats', 'viability', [{ live: 90, dead: 10 }]); run('stats', 'viability', [{ live: 90, dead: 10, chamber: 'neubauer', squares: 4, dilution: 2 }]); run('stats', 'viability', [{ live: 0, dead: 0 }]); run('stats', 'viability', [{ live: 'a' }]);
  run('stats', 'cfu', [{ colonies: [30, 50, 40], volumePlatedMl: 0.1, dilutionFactor: 1e5 }]); run('stats', 'cfu', [{ colonies: [3, 5], volumePlatedMl: 0.1, dilutionFactor: 1e5 }]); run('stats', 'cfu', [{ colonies: [], volumePlatedMl: 0.1, dilutionFactor: 10 }]);
  run('stats', 'cfu', [{ colonies: [30], volumePlatedMl: 0.1, dilutionFactor: 10, range: { lo: 10, hi: 100 } }]);
  run('stats', 'sizeDistribution', [[10, 12, 14, 20, 22, 30]]); run('stats', 'sizeDistribution', [[10, 12, 14, 20], { umPerPixel: 0.5, binWidth: 2 }]); run('stats', 'sizeDistribution', [[]]);
  run('image', 'fromKnownLength', [100, 50, 'um']); run('image', 'fromKnownLength', [100, 5, 'mm']); run('image', 'fromKnownLength', [0, 5, 'um']); run('image', 'fromKnownLength', [100, 5, 'parsec']);
  run('image', 'scaleBar', [0.5, 400]); run('image', 'scaleBar', [0, 400]); run('image', 'scaleBar', [10, 40]);
  runB('image', 'readCalibration', [bytes(Buffer.from('not an image'))]); runB('image', 'readCalibration', [bytes(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))]); runB('image', 'readCalibration', [bytes(Buffer.alloc(0))]);
  run('reads', 'summarise', [fq]); run('reads', 'summarise', [fq, { maxRecords: 1 }]); run('reads', 'summarise', ['']); run('reads', 'summarise', ['@r1\nACGT\n+\nII\n']); run('reads', 'summarise', [5]);
  const bcs = [{ name: 'b1', seq: 'ACGT' }, { name: 'b2', seq: 'TTTT' }];
  run('reads', 'barcodeReport', [fq, bcs]); run('reads', 'barcodeReport', [fq, bcs, { maxMismatch: 0 }]); run('reads', 'barcodeReport', [fq, bcs, { where: 'end', maxMismatch: 2 }]); run('reads', 'barcodeReport', [fq, []]); run('reads', 'barcodeReport', [fq, bcs, { maxMismatch: 9 }]);
  run('reads', 'barcodeReport', [fq, [{ name: 'b1', seq: 'ACGT' }, { name: 'b2', seq: 'TT' }]]);
  run('reads', 'parseBarcodes', ['b1,ACGT\nb2\tTTTT\n# c\n\n']); run('reads', 'parseBarcodes', ['']); run('reads', 'parseBarcodes', ['b1,ACXT']); run('reads', 'parseBarcodes', ['b1,ACGT\nb1,TTTT']);
  write('tests/fixtures/parity-figures-scripting.json', out);
};
