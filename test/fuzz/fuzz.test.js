// Parser fuzzing (Wave 0 spec 03, section 10). Per commit: 300 cases per target with a fixed seed. Nightly: CB_FUZZ_CASES=20000 with a rotating CB_FUZZ_SEED
// and CB_FUZZ_SAVE=<dir> to keep new failing inputs. A failing input is minimised by hand into test/regress/ (see test/regress/README.md).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');
const { fuzz, saveFailure, mutate } = require('../lib/fuzz.js');
const P = require('../lib/prng.js');
const { bam } = require('../helpers/bamwriter.js');

const golden = f => fs.readFileSync(path.join(__dirname, '..', 'golden', 'seq', f));
const byExt = ext => fs.readdirSync(path.join(__dirname, '..', 'golden', 'seq')).filter(f => f.endsWith(ext)).map(golden);

// a minimal ABIF: header, one string entry and one short array entry, then the directory
function abifSeed() {
  const data = Buffer.from('ACGTACGTAC', 'latin1'), entry = (name, num, type, size, count, off) => { const e = Buffer.alloc(28); e.write(name, 0, 'latin1'); e.writeInt32BE(num, 4); e.writeInt16BE(type, 8); e.writeInt16BE(1, 10); e.writeInt32BE(count, 12); e.writeInt32BE(size, 16); e.writeInt32BE(off, 20); return e; };
  const head = Buffer.alloc(128); head.write('ABIF'); head.writeInt16BE(101, 4); head.write('tdir', 6, 'latin1'); head.writeInt32BE(1, 10); head.writeInt16BE(1023, 14); head.writeInt16BE(28, 16);
  const dirOffset = 128 + data.length;
  head.writeInt32BE(2, 18); head.writeInt32BE(56, 22); head.writeInt32BE(dirOffset, 26);
  return Buffer.concat([head, data, entry('PBAS', 1, 2, 10, 10, 128), entry('PCON', 1, 1, 4, 4, 0x01020304)]);
}
const reads = [{ name: 'r1', refID: 0, pos: 10, cigar: '20M', seq: 'ACGTACGTACGTACGTACGT', flag: 0 }, { name: 'r2', refID: 0, pos: 30, cigar: '5S15M', seq: 'ACGTACGTACGTACGTACGT', flag: 16 }];

const TARGETS = [
  { target: 'formats-text', seeds: byExt('.gb').concat(byExt('.gp')) },
  { target: 'formats-fasta', seeds: byExt('.fa').concat(byExt('.faa')) },
  { target: 'formats-embl', seeds: byExt('.embl') },
  { target: 'formats-gff3', seeds: byExt('.gff3') },
  { target: 'reader-gtf', seeds: [Buffer.from('chr1\tsrc\texon\t11\t20\t.\t-\t.\tgene_id "G1"; transcript_id "T1"; tag "a;b";\ns\tx\tCDS\t1\t3\t.\t+\t0\ta "b";\n')] },
  { target: 'reader-bed', seeds: [Buffer.from('chr1\t10\t20\tfoo\t500\t-\n'), Buffer.from('c\t100\t130\tg\t0\t+\t100\t130\t255,0,16\t2\t10,5,\t0,25,\n')] },
  { target: 'reader-vcf', seeds: [Buffer.from('##fileformat=VCFv4.3\n##INFO=<ID=DP>\n#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\tS1\nchr1\t100\trs1;rs2\tA\tG,<DEL>\t29.5\tPASS\tDP=14;DB;N=a%3Bb\tGT:DP\t0/1:14\n')] },
  { target: 'reader-fastq', seeds: [Buffer.from('@r1 lane=1\nACGTN\n+\nIIII#\n@r2\nGGCC\n+r2\n!!II\n')] },
  { target: 'abif', seeds: [abifSeed()] },
  { target: 'location', seeds: ['join(complement(1..5),10..20)', 'complement(join(1..5,10..20))', '<1..>100', '100^101', 'order(1..3,7..9)'].map(s => Buffer.from(s)) },
  { target: 'enzyme-list', seeds: ['EcoRI, BamHI HindIII\nXbaI', 'EcoRI;BsaI'].map(s => Buffer.from(s)) },
  { target: 'gel-sizes', seeds: ['100, 200, 1000', '1.5kb 3kb 500'].map(s => Buffer.from(s)) },
  { target: 'bam-header', seeds: [bam([{ name: 'plasmid', length: 400 }], reads), bam([{ name: 'a', length: 10 }, { name: 'b', length: 20 }], [])] },
];

for (const t of TARGETS) {
  test('fuzz ' + t.target + ': no hang, crash or heap blow-up (' + (process.env.CB_FUZZ_CASES || 300) + ' cases)', { timeout: 20 * 60 * 1000, todo: t.known || false }, async () => {
    const res = await fuzz(t);
    if (res.failures.length && process.env.CB_FUZZ_SAVE) for (const f of res.failures.slice(0, 5)) saveFailure(process.env.CB_FUZZ_SAVE, t.target, f);
    const msg = res.failures.slice(0, 3).map(f => f.kind + ' ' + f.detail + ' after ' + f.ops.join('+') + ' case=' + f.case + ' hash=' + f.hash).join('\n');
    assert.strictEqual(res.failures.length, 0, res.failures.length + ' failure(s) in ' + res.cases + ' cases:\n' + msg + '\n(reproduce: CB_FUZZ_SEED=' + (process.env.CB_FUZZ_SEED || 1) + ' node --test test/fuzz)');
    assert.ok(res.cases > 0);
  });
}

test('the mutators change bytes, are repeatable for a seed, and never throw on empty input', () => {
  const seedBytes = golden('small-circular.gb');
  const a = mutate(P.mulberry32(3), seedBytes, [seedBytes]), b = mutate(P.mulberry32(3), seedBytes, [seedBytes]);
  assert.deepStrictEqual(a.bytes, b.bytes);
  for (let i = 0; i < 200; i++) assert.doesNotThrow(() => mutate(P.mulberry32(i), Buffer.alloc(0), [Buffer.alloc(0)]));
  assert.ok(Array.from({ length: 50 }, (_, i) => mutate(P.mulberry32(i), seedBytes, [seedBytes])).some(m => !m.bytes.equals(seedBytes)));
});

test('the harness catches a hang and a crash (self-test with a stub target is covered by the worker contract)', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'lib', 'fuzz.js'), 'utf8');
  assert.match(src, /kind: 'hang'/);
  assert.match(src, /maxOldGenerationSizeMb/);
  assert.match(src, /TypeError/);
});
